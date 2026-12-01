use super::*;
use crate::tuf_repository::{offline, offline_key};
use serde_json::json;
mod listing_floor_ledger;
fn json_file(root: &Path, name: &str, value: serde_json::Value) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    path
}
struct Fixture {
    directory: tempfile::TempDir,
    context: PathBuf,
    roles: PathBuf,
}

#[tokio::test]
async fn recovery_public_inventory_derives_complete_appointed_keys_without_authority_or_writes() {
    let fixture = Fixture::new_with_profile(InitialRootProfile::SingleOwnerOneOfOneV1).await;
    let root = fixture.root();
    let root_bytes = fs::read(root.join("root.json")).unwrap();
    let top_bytes = fs::read(root.join("targets.json")).unwrap();
    let config = json_file(
        root,
        "inventory.json",
        json!({
            "schema_version":1,"initial_root_profile":"single-owner-one-of-one-v1",
            "trusted_root":"root.json","trusted_root_sha256":sha(&root_bytes),
            "offline_targets":"targets.json","offline_targets_sha256":sha(&top_bytes)
        }),
    );
    let before = fs::read_dir(root).unwrap().count();
    let report = inspect_catalog_key_inventory(&config).unwrap();
    let anchor: Signed<Root> = serde_json::from_slice(&root_bytes).unwrap();
    let top: Signed<Targets> = serde_json::from_slice(&top_bytes).unwrap();
    let expected = anchor
        .signed
        .keys
        .keys()
        .chain(top.signed.delegations.as_ref().unwrap().keys.keys())
        .map(|id| hex::encode(id.as_ref()))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        report
            .keys
            .iter()
            .map(|entry| entry.key_id.clone())
            .collect::<BTreeSet<_>>(),
        expected
    );
    assert_eq!(report.authority, "none");
    assert_eq!(
        report.freshness,
        "not-evaluated-historical-key-bindings-only"
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), before);
    for entry in &report.keys {
        assert_eq!(
            hex::encode(
                serde_json::from_value::<tough::schema::key::Key>(entry.public_key.clone())
                    .unwrap()
                    .key_id()
                    .unwrap()
                    .as_ref()
            ),
            entry.key_id
        );
    }
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    value["trusted_root_sha256"] = json!("0".repeat(64));
    fs::write(&config, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(inspect_catalog_key_inventory(&config).is_err());
    value["trusted_root_sha256"] = json!(sha(&root_bytes));
    value["initial_root_profile"] = json!("legacy-two-of-three-v1");
    fs::write(&config, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(inspect_catalog_key_inventory(&config).is_err());
}
impl Fixture {
    async fn new() -> Self {
        Self::new_with_profile(InitialRootProfile::LegacyTwoOfThreeV1).await
    }

    async fn new_with_profile(profile: InitialRootProfile) -> Self {
        Self::with_root_lifetime(profile, 3600).await
    }
    async fn with_root_lifetime(profile: InitialRootProfile, root_seconds: u64) -> Self {
        let appointed = |mut value: serde_json::Value| {
            if profile == InitialRootProfile::SingleOwnerOneOfOneV1 {
                value["initial_root_profile"] = json!(profile);
            }
            value
        };
        // Offline inputs refuse linked ancestry; macOS temp directories live
        // under the `/var` -> `/private/var` link, so fixtures use the real path.
        let directory = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = directory.path();
        let at = Timestamp::now().to_string();
        let expires = Timestamp::now()
            .checked_add(Duration::from_secs(3600))
            .unwrap()
            .to_string();
        let root_expires = Timestamp::now()
            .checked_add(Duration::from_secs(root_seconds))
            .unwrap()
            .to_string();
        let mut public = vec![];
        for index in 0..8 {
            let config = json_file(
                root,
                &format!("key-{index}.json"),
                json!({"schema_version":1,"output_directory":format!("key-{index}")}),
            );
            offline_key::create_one_key(&config).await.unwrap();
            let bytes = fs::read(root.join(format!("key-{index}/public.json"))).unwrap();
            public.push(json!({"path":format!("key-{index}/public.json"),"sha256":sha(&bytes)}));
        }
        let prepare = json_file(
            root,
            "prepare-root.json",
            appointed(
                json!({"schema_version":1,"generated_at":at,"expires":root_expires,"root_public_keys":public[..profile.root_keys()],"targets_public_key":public[3],"snapshot_public_key":public[4],"timestamp_public_key":public[5],"output":"root-unsigned.json"}),
            ),
        );
        let proposal = offline::prepare_initial_root(&prepare).unwrap();
        let mut previous = "root-unsigned.json".to_owned();
        for index in 0..profile.threshold() {
            let output = format!("root-signed-{index}.json");
            let config = json_file(
                root,
                &format!("root-sign-{index}.json"),
                appointed(
                    json!({"schema_version":1,"generated_at":at,"root":previous,"signed_body_sha256":proposal.signed_body_sha256,"signing_key":format!("key-{index}/private.pk8"),"output":output}),
                ),
            );
            offline::sign_initial_root(&config).await.unwrap();
            previous = output;
        }
        let config = json_file(
            root,
            "final-root.json",
            appointed(
                json!({"schema_version":1,"generated_at":at,"root":previous,"signed_body_sha256":proposal.signed_body_sha256,"output":"root.json"}),
            ),
        );
        offline::finalize_initial_root(&config).unwrap();
        let root_bytes = fs::read(root.join("root.json")).unwrap();
        let top_config = json_file(
            root,
            "top-config.json",
            appointed(
                json!({"schema_version":1,"generated_at":at,"trusted_root":"root.json","trusted_root_sha256":sha(&root_bytes),"delegated_public_keys":{"definitions":public[6],"policy":public[7]},"version":1,"expires":expires,"signing_key":"key-3/private.pk8","output":"targets.json"}),
            ),
        );
        sign_offline_definition_targets(&top_config).await.unwrap();
        let bundle = root.join("bundle");
        fs::create_dir_all(bundle.join("definitions")).unwrap();
        fs::create_dir_all(bundle.join("sha256")).unwrap();
        fs::create_dir_all(bundle.join("policy/official")).unwrap();
        let leaf = b"{\"fixture\":\"inert bytes; not semantic acceptance\"}";
        let leaf_sha = sha(leaf);
        let leaf_target = format!("sha256/{leaf_sha}.json");
        fs::write(bundle.join(&leaf_target), leaf).unwrap();
        let index=serde_json::to_vec(&json!({"index_schema":1,"definitions":[{"namespace":"official","stable_id":"fixture","revision":1,"target":leaf_target}],"contents":[{"target":leaf_target,"sha256":leaf_sha,"length":leaf.len()}]})).unwrap();
        fs::write(bundle.join("definitions/index.json"), &index).unwrap();
        let policy = json!({"policy_schema":2,"namespace":"official","stable_id":"fixture","policy_revision":1,"grant_id":"fixture-grant","decision":{"status":"managed_github","definition_revision":1,"index_sha256":sha(&index),"definition_sha256":leaf_sha}});
        fs::write(
            bundle.join("policy/official/fixture.json"),
            serde_json::to_vec(&policy).unwrap(),
        )
        .unwrap();
        let files = io::tree(&bundle, BUNDLE_FILES, BUNDLE_MAX).unwrap();
        let inspection = json!({"publication_schema":1,"authority":"none","index_sha256":sha(&index),"files":bundle::identities(&files),"definitions":[{"namespace":"official","stable_id":"fixture","revision":1,"definition_target":leaf_target,"policy_target":"policy/official/fixture.json","policy_schema":2,"policy_revision":1,"grant_id":"fixture-grant","launch_target":null,"launch_revision":null}],"scope":"inert-managed-definition-publication-inspection"});
        let manifest = json_file(root, "inspection.json", inspection);
        let top_bytes = fs::read(root.join("targets.json")).unwrap();
        let context = json_file(
            root,
            "context.json",
            appointed(
                json!({"schema_version":1,"generated_at":at,"trusted_root":"root.json","trusted_root_sha256":sha(&root_bytes),"offline_targets":"targets.json","offline_targets_sha256":sha(&top_bytes),"prepared_bundle":"bundle","inspection":"inspection.json","inspection_sha256":sha(&fs::read(manifest).unwrap()),"previous_repository":null,"versions":{"definitions":1,"policy":1,"snapshot":1,"timestamp":1},"expires":{"definitions":expires,"policy":expires,"snapshot":expires,"timestamp":expires}}),
            ),
        );
        let roles = root.join("roles");
        fs::create_dir(&roles).unwrap();
        Self {
            directory,
            context,
            roles,
        }
    }
    fn root(&self) -> &Path {
        self.directory.path()
    }
    fn sign_config(&self, role: DefinitionOnlineRole) -> PathBuf {
        let index = match role {
            DefinitionOnlineRole::Targets => 3,
            DefinitionOnlineRole::Definitions => 6,
            DefinitionOnlineRole::Policy => 7,
            DefinitionOnlineRole::Snapshot => 4,
            DefinitionOnlineRole::Timestamp => 5,
        };
        let mut value = json!({"schema_version":1,"context":"context.json","signing_key":format!("key-{index}/private.pk8"),"output":format!("{}/{}.json",self.roles.file_name().unwrap().to_str().unwrap(),role.name())});
        if matches!(
            role,
            DefinitionOnlineRole::Snapshot | DefinitionOnlineRole::Timestamp
        ) {
            value["signed_roles"] = json!(self.roles.file_name().unwrap().to_str().unwrap());
        }
        json_file(self.root(), &format!("{}-config.json", role.name()), value)
    }
    async fn sign_all(&self) {
        for role in [
            DefinitionOnlineRole::Definitions,
            DefinitionOnlineRole::Policy,
            DefinitionOnlineRole::Snapshot,
            DefinitionOnlineRole::Timestamp,
        ] {
            let report = sign_definition_role(role, &self.sign_config(role))
                .await
                .unwrap();
            assert_eq!(report.authority, "none");
        }
    }
    fn assembly(&self, output: &str) -> PathBuf {
        json_file(
            self.root(),
            "assembly.json",
            json!({"schema_version":1,"context":"context.json","signed_roles":self.roles.file_name().unwrap().to_str().unwrap(),"output":output}),
        )
    }
    fn context_value(&self) -> serde_json::Value {
        serde_json::from_slice(&fs::read(&self.context).unwrap()).unwrap()
    }
    fn set_context(&self, value: serde_json::Value) {
        fs::write(&self.context, serde_json::to_vec(&value).unwrap()).unwrap()
    }
}
#[tokio::test]
async fn appointed_single_owner_catalog_signs_assembles_and_verifies_without_implicit_downgrade() {
    let fixture = Fixture::new_with_profile(InitialRootProfile::SingleOwnerOneOfOneV1).await;
    let context = fixture.context_value();
    let mut implicit = context.clone();
    implicit
        .as_object_mut()
        .unwrap()
        .remove("initial_root_profile");
    fixture.set_context(implicit);
    assert!(
        sign_definition_role(
            DefinitionOnlineRole::Definitions,
            &fixture.sign_config(DefinitionOnlineRole::Definitions)
        )
        .await
        .is_err()
    );
    assert!(!fixture.roles.join("official-definitions.json").exists());
    fixture.set_context(context);
    fixture.sign_all().await;
    let assembled = assemble_definition_repository(&fixture.assembly("published"))
        .await
        .unwrap();
    let mut verification = json!({
        "schema_version":1,
        "trusted_root":"root.json","trusted_root_sha256":assembled.root_sha256,
        "offline_targets":"targets.json","offline_targets_sha256":assembled.offline_targets_sha256,
        "repository":"published"
    });
    let path = json_file(
        fixture.root(),
        "verify-single-owner.json",
        verification.clone(),
    );
    assert!(verify_definition_repository(&path).await.is_err());
    verification["initial_root_profile"] = json!(InitialRootProfile::SingleOwnerOneOfOneV1);
    json_file(fixture.root(), "verify-single-owner.json", verification);
    let verified = verify_definition_repository(&path).await.unwrap();
    assert_eq!(verified.repository_sha256, assembled.repository_sha256);
    assert!(!verified.changed);
}

#[tokio::test]
async fn catalog_four_isolated_roles_and_zero_key_assembly_have_exact_tough_readback() {
    let fixture = Fixture::new().await;
    fixture.sign_all().await;
    let config = fixture.assembly("repository");
    let report = assemble_definition_repository(&config).await.unwrap();
    assert!(report.changed);
    assert_eq!(report.authority, "none");
    assert_eq!(report.versions.len(), 5);
    assert!(report.versions.values().all(|v| v == "1"));
    assert_eq!(report.expires.len(), 5);
    assert_eq!(
        report.root_sha256,
        sha(&fs::read(fixture.root().join("root.json")).unwrap())
    );
    assert_eq!(
        report.offline_targets_sha256,
        sha(&fs::read(fixture.root().join("targets.json")).unwrap())
    );
    assert_eq!(
        report.timestamp_sha256,
        sha(&fs::read(fixture.roles.join("timestamp.json")).unwrap())
    );
    assert_eq!(
        report.snapshot_sha256,
        sha(&fs::read(fixture.roles.join("snapshot.json")).unwrap())
    );
    assert!(
        report
            .files
            .iter()
            .all(|v| !v.target.contains("application") && !v.target.contains("payload"))
    );
    assert!(
        !assemble_definition_repository(&config)
            .await
            .unwrap()
            .changed
    );
    // Assembly remains callable after all private keys are removed from its environment.
    for index in 0..8 {
        fs::rename(
            fixture.root().join(format!("key-{index}/private.pk8")),
            fixture.root().join(format!("retained-private-{index}.pk8")),
        )
        .unwrap();
    }
    assert!(
        !assemble_definition_repository(&config)
            .await
            .unwrap()
            .changed
    );
    let top: Signed<Targets> =
        serde_json::from_slice(&fs::read(fixture.root().join("targets.json")).unwrap()).unwrap();
    let roles = top.signed.delegations.unwrap().roles;
    assert_eq!(
        roles.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
        ["official-definitions", "official-policy"]
    );
}

#[tokio::test]
async fn catalog_online_targets_two_renewals_preserve_authority_history_and_require_explicit_prior()
{
    let mut fixture =
        Fixture::with_root_lifetime(InitialRootProfile::SingleOwnerOneOfOneV1, 300 * 86400).await;
    let original_context = fixture.context_value();
    let refused = sign_definition_role(
        DefinitionOnlineRole::Targets,
        &fixture.sign_config(DefinitionOnlineRole::Targets),
    )
    .await
    .unwrap_err();
    assert!(refused.to_string().contains("explicit online renewal"));
    let mut invalid = original_context.clone();
    invalid["top_level_targets_profile"] = json!("online-unchanged-authority-v1");
    fixture.set_context(invalid);
    assert!(
        sign_definition_role(
            DefinitionOnlineRole::Targets,
            &fixture.sign_config(DefinitionOnlineRole::Targets)
        )
        .await
        .unwrap_err()
        .to_string()
        .contains("authenticated prior")
    );
    fixture.set_context(original_context.clone());
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("generation-1"))
        .await
        .unwrap();
    let old_top = fs::read(fixture.root().join("generation-1/metadata/1.targets.json")).unwrap();
    let old_snapshot =
        fs::read(fixture.root().join("generation-1/metadata/1.snapshot.json")).unwrap();
    let start = original_context["generated_at"]
        .as_str()
        .unwrap()
        .parse::<Timestamp>()
        .unwrap();
    let mut base_top = "targets.json".to_owned();
    for version in 2..=3 {
        let mut context = original_context.clone();
        let at = start.checked_add(Duration::from_secs(version)).unwrap();
        context["generated_at"] = json!(at.to_string());
        context["top_level_targets_profile"] = json!("online-unchanged-authority-v1");
        context["previous_repository"] = json!(format!("generation-{}", version - 1));
        context["offline_targets"] = json!(base_top);
        context["offline_targets_sha256"] =
            json!(sha(&fs::read(fixture.root().join(&base_top)).unwrap()));
        for role in ["definitions", "policy", "snapshot", "timestamp"] {
            context["versions"][role] = json!(version);
            context["expires"][role] = json!(
                at.checked_add(Duration::from_secs(3600))
                    .unwrap()
                    .to_string()
            );
        }
        fixture.set_context(context);
        fixture.roles = fixture.root().join(format!("roles-{version}"));
        fs::create_dir(&fixture.roles).unwrap();
        sign_definition_role(
            DefinitionOnlineRole::Targets,
            &fixture.sign_config(DefinitionOnlineRole::Targets),
        )
        .await
        .unwrap();
        // A correctly signed but altered delegation is not a renewal.
        let top_path = fixture.roles.join("targets.json");
        let exact = fs::read(&top_path).unwrap();
        let mut changed: Signed<Targets> = serde_json::from_slice(&exact).unwrap();
        changed.signed.delegations.as_mut().unwrap().roles[0].terminating = false;
        let root: Signed<Root> =
            serde_json::from_slice(&fs::read(fixture.root().join("root.json")).unwrap()).unwrap();
        let private: Box<dyn tough::key_source::KeySource> =
            Box::new(tough::key_source::LocalKeySource {
                path: fixture.root().join("key-3/private.pk8"),
            });
        let signed = tough::editor::signed::SignedRole::new(
            changed.signed,
            &tough::schema::KeyHolder::Root(root.signed),
            &[private],
            &aws_lc_rs::rand::SystemRandom::new(),
        )
        .await
        .unwrap();
        fs::write(&top_path, signed.buffer()).unwrap();
        assert!(
            signing::roles(
                &load_context(&fixture.context).await.unwrap(),
                &fixture.roles,
                2
            )
            .unwrap_err()
            .to_string()
            .contains("delegation")
        );
        fs::write(&top_path, &exact).unwrap();
        fixture.sign_all().await;
        let output = format!("generation-{version}");
        let report = assemble_definition_repository(&fixture.assembly(&output))
            .await
            .unwrap();
        assert_eq!(report.versions["targets"], version.to_string());
        assert_eq!(report.offline_targets_sha256, sha(&exact));
        let readback = assemble_definition_repository(&fixture.assembly(&output))
            .await
            .unwrap();
        assert!(!readback.changed);
        assert_eq!(readback.repository_sha256, report.repository_sha256);
        assert_eq!(
            fs::read(fixture.root().join(&output).join("metadata/1.targets.json")).unwrap(),
            old_top
        );
        assert_eq!(
            fs::read(
                fixture
                    .root()
                    .join(&output)
                    .join("metadata/1.snapshot.json")
            )
            .unwrap(),
            old_snapshot
        );
        if version == 3 {
            assert_eq!(
                fs::read(fixture.root().join(&output).join("metadata/2.targets.json")).unwrap(),
                fs::read(fixture.root().join("generation-2/metadata/2.targets.json")).unwrap()
            );
        }
        base_top = format!("{output}/metadata/{version}.targets.json");
    }
}

#[tokio::test]
async fn publisher_round_trips_a_projection_above_four_mib() {
    let fixture = Fixture::new().await;
    let root = fixture.root();
    let bundle = root.join("bundle");
    let index_path = bundle.join("definitions/index.json");
    let mut index: serde_json::Value =
        serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
    let mut catalog: serde_json::Value =
        serde_json::from_str(include_str!("../../../portcove-core/catalog/catalog.json")).unwrap();
    catalog["source_catalog"]["evidence"][0]["claim"] =
        json!("Synthetic full graph fixture. ".repeat(75_000));
    let projection = serde_json::to_vec(&json!({
        "contract_schema": 1, "representation": "catalog_projection", "catalog": catalog
    }))
    .unwrap();
    assert!(projection.len() > 4 * 1024 * 1024);
    let digest = sha(&projection);
    let name = format!("sha256/{digest}.json");
    fs::write(bundle.join(&name), &projection).unwrap();
    index["contents"].as_array_mut().unwrap().push(json!({
        "target": name, "sha256": digest, "length": projection.len()
    }));
    let index = serde_json::to_vec(&index).unwrap();
    fs::write(index_path, &index).unwrap();
    let policy_path = bundle.join("policy/official/fixture.json");
    let mut policy: serde_json::Value =
        serde_json::from_slice(&fs::read(&policy_path).unwrap()).unwrap();
    policy["decision"]["index_sha256"] = json!(sha(&index));
    fs::write(policy_path, serde_json::to_vec(&policy).unwrap()).unwrap();

    let inspection_path = root.join("inspection.json");
    let mut inspection: serde_json::Value =
        serde_json::from_slice(&fs::read(&inspection_path).unwrap()).unwrap();
    inspection["index_sha256"] = json!(sha(&index));
    inspection["files"] = json!(bundle::identities(
        &io::tree(&bundle, BUNDLE_FILES, BUNDLE_MAX).unwrap()
    ));
    let raw = serde_json::to_vec(&inspection).unwrap();
    fs::write(inspection_path, &raw).unwrap();
    let mut context = fixture.context_value();
    context["inspection_sha256"] = json!(sha(&raw));
    fixture.set_context(context);

    fixture.sign_all().await;
    let assembled = assemble_definition_repository(&fixture.assembly("published"))
        .await
        .unwrap();
    let config = json_file(
        root,
        "verify-large.json",
        json!({
            "schema_version":1,
            "trusted_root":"root.json","trusted_root_sha256":assembled.root_sha256,
            "offline_targets":"targets.json","offline_targets_sha256":assembled.offline_targets_sha256,
            "repository":"published"
        }),
    );
    let verified = verify_definition_repository(&config).await.unwrap();
    assert_eq!(verified.files, assembled.files);
    let signed_target = root
        .join("published/targets")
        .join(format!("{digest}.{name}"));
    assert_eq!(fs::read(signed_target).unwrap(), projection);
}

#[tokio::test]
async fn catalog_read_only_public_verification_does_not_reopen_generation_or_keys() {
    let fixture = Fixture::new().await;
    fixture.sign_all().await;
    let assembled = assemble_definition_repository(&fixture.assembly("published"))
        .await
        .unwrap();
    let original = io::tree(&fixture.root().join("published"), 65536, 128 * 1024 * 1024).unwrap();
    let mut historical = fixture.context_value();
    historical["generated_at"] = json!(
        Timestamp::now()
            .checked_sub(Duration::from_secs(601))
            .unwrap()
            .to_string()
    );
    fixture.set_context(historical);
    assert!(
        assemble_definition_repository(&fixture.assembly("forbidden-reassembly"))
            .await
            .is_err()
    );
    assert!(!fixture.root().join("forbidden-reassembly").exists());
    for index in 0..8 {
        fs::remove_dir_all(fixture.root().join(format!("key-{index}"))).unwrap();
    }
    let config_value = json!({
        "schema_version":1,
        "trusted_root":"root.json",
        "trusted_root_sha256":assembled.root_sha256,
        "offline_targets":"targets.json",
        "offline_targets_sha256":assembled.offline_targets_sha256,
        "repository":"published"
    });
    let config = json_file(fixture.root(), "verify-public.json", config_value.clone());
    let verified = verify_definition_repository(&config).await.unwrap();
    assert!(!verified.changed);
    assert_eq!(verified.authority, "none");
    assert_eq!(verified.files, assembled.files);
    assert_eq!(verified.repository_sha256, assembled.repository_sha256);
    assert_eq!(verified.index_sha256, assembled.index_sha256);
    assert_eq!(verified.versions, assembled.versions);
    assert_eq!(verified.expires, assembled.expires);
    assert_eq!(
        io::tree(&fixture.root().join("published"), 65536, 128 * 1024 * 1024).unwrap(),
        original
    );
    for field in ["generated_at", "signing_key", "output"] {
        let mut changed = config_value.clone();
        changed[field] = json!("not-an-admitted-verification-input");
        let invalid = json_file(fixture.root(), "invalid-verify.json", changed);
        assert!(verify_definition_repository(&invalid).await.is_err());
    }
    let target = verified
        .files
        .iter()
        .find(|file| file.target.starts_with("targets/"))
        .unwrap();
    fs::write(
        fixture.root().join("published").join(&target.target),
        b"tampered",
    )
    .unwrap();
    assert!(verify_definition_repository(&config).await.is_err());
}
#[tokio::test]
async fn catalog_manifest_tamper_and_extra_file_refuse_before_missing_key_read() {
    let fixture = Fixture::new().await;
    let path = fixture.sign_config(DefinitionOnlineRole::Definitions);
    let mut config: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    config["signing_key"] = json!("never-present.pk8");
    fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
    fs::write(
        fixture.root().join("bundle/private.pk8"),
        b"not a credential fixture",
    )
    .unwrap();
    let failure = sign_definition_role(DefinitionOnlineRole::Definitions, &path)
        .await
        .unwrap_err()
        .to_string();
    assert!(failure.contains("inspection differs"), "{failure}");
    assert!(!fixture.roles.join("official-definitions.json").exists());
}
#[tokio::test]
async fn catalog_wrong_role_key_and_changed_signed_role_refuse() {
    let fixture = Fixture::new().await;
    let path = fixture.sign_config(DefinitionOnlineRole::Definitions);
    let mut config: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    config["signing_key"] = json!("key-7/private.pk8");
    fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
    assert!(
        sign_definition_role(DefinitionOnlineRole::Definitions, &path)
            .await
            .unwrap_err()
            .to_string()
            .contains("appointed")
    );
    fixture.sign_all().await;
    let target = fixture.roles.join("official-definitions.json");
    let mut signed: serde_json::Value =
        serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
    signed["signed"]["version"] = json!(2);
    fs::write(target, serde_json::to_vec(&signed).unwrap()).unwrap();
    assert!(
        assemble_definition_repository(&fixture.assembly("refused"))
            .await
            .is_err()
    );
    assert!(!fixture.root().join("refused").exists());
}
#[tokio::test]
async fn catalog_prior_floor_expiry_and_equal_version_changed_content_refuse() {
    let fixture = Fixture::new().await;
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("previous"))
        .await
        .unwrap();
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("previous");
    context["versions"]["definitions"] = json!(0);
    fixture.set_context(context.clone());
    assert!(load_context(&fixture.context).await.is_err());
    context["versions"]["definitions"] = json!(1);
    context["expires"]["definitions"] = json!(
        Timestamp::now()
            .checked_add(Duration::from_secs(1800))
            .unwrap()
            .to_string()
    );
    fixture.set_context(context);
    let error = sign_definition_role(
        DefinitionOnlineRole::Definitions,
        &fixture.sign_config(DefinitionOnlineRole::Definitions),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(error.contains("same-version"), "{error}");
    let mut context = fixture.context_value();
    context["expires"]["timestamp"] = json!(
        Timestamp::now()
            .checked_add(Duration::from_secs(86401))
            .unwrap()
            .to_string()
    );
    fixture.set_context(context);
    assert!(load_context(&fixture.context).await.is_err());
}
#[tokio::test]
async fn catalog_output_never_overwrites_and_existing_assembly_remains_exact() {
    let fixture = Fixture::new().await;
    fixture.sign_all().await;
    fs::write(fixture.root().join("collision"), b"retain original").unwrap();
    assert!(
        assemble_definition_repository(&fixture.assembly("collision"))
            .await
            .is_err()
    );
    assert_eq!(
        fs::read(fixture.root().join("collision")).unwrap(),
        b"retain original"
    );
    let mut context = fixture.context_value();
    context
        .as_object_mut()
        .unwrap()
        .remove("previous_repository");
    fixture.set_context(context);
    assert!(load_context(&fixture.context).await.is_err());
}
#[test]
fn catalog_role_parser_rejects_application_roles_and_public_paths_refuse_traversal() {
    for role in [
        "releases",
        "preview",
        "stable",
        "root",
        "official-definitions/../root",
    ] {
        assert!(DefinitionOnlineRole::parse(role).is_err());
    }
    for value in [
        "../private",
        "application/../metadata",
        "keys/payload.json\\secret",
        "/absolute",
        "policy/official/a.json:stream",
    ] {
        assert!(io::relative(value).is_err());
    }
}

#[tokio::test]
async fn expired_published_prior_still_advances_with_fresh_metadata() {
    // A lapsed public timestamp must not strand the publisher: the prior is read as
    // authenticated history, while the new repository is verified with expiry.
    let mut fixture = Fixture::new().await;
    let mut context = fixture.context_value();
    let soon = Timestamp::now()
        .checked_add(Duration::from_secs(20))
        .unwrap()
        .to_string();
    context["expires"]["timestamp"] = json!(soon);
    fixture.set_context(context.clone());
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("lapsing"))
        .await
        .unwrap();
    // Wait until the published timestamp has lapsed.
    let lapse = soon.parse::<Timestamp>().unwrap();
    while Timestamp::now() <= lapse {
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let expires = Timestamp::now()
        .checked_add(Duration::from_secs(3600))
        .unwrap()
        .to_string();
    context["generated_at"] = json!(Timestamp::now().to_string());
    context["previous_repository"] = json!("lapsing");
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(2);
        context["expires"][role] = json!(expires);
    }
    fixture.set_context(context);
    fixture.roles = fixture.root().join("roles-renewed");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    let renewed = assemble_definition_repository(&fixture.assembly("renewed"))
        .await
        .unwrap();
    assert_eq!(renewed.versions["timestamp"], "2");
}

#[tokio::test]
async fn authenticated_catalog_prior_advances_without_erasing_immutable_history() {
    let mut fixture = Fixture::new().await;
    fixture.sign_all().await;
    let first = assemble_definition_repository(&fixture.assembly("generation-one"))
        .await
        .unwrap();
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("generation-one");
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(2);
    }
    fixture.set_context(context);
    fixture.roles = fixture.root().join("roles-two");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    let next = assemble_definition_repository(&fixture.assembly("generation-two"))
        .await
        .unwrap();
    for old in first
        .files
        .iter()
        .filter(|v| v.target != "metadata/timestamp.json")
    {
        assert!(next.files.contains(old));
        assert_eq!(
            fs::read(fixture.root().join("generation-two").join(&old.target)).unwrap(),
            fs::read(fixture.root().join("generation-one").join(&old.target)).unwrap(),
        );
    }
    assert!(
        next.files
            .iter()
            .any(|file| file.target == "metadata/2.snapshot.json")
    );
    assert_ne!(first.repository_sha256, next.repository_sha256);

    // A retry after an ambiguous successful write keeps the exact output.
    let retry = assemble_definition_repository(&fixture.assembly("generation-two"))
        .await
        .unwrap();
    assert!(!retry.changed);
    assert_eq!(retry.repository_sha256, next.repository_sha256);

    // An interrupted output cannot become the new historical baseline.
    let missing = fixture
        .root()
        .join("generation-two/metadata/1.snapshot.json");
    let original = fs::read(&missing).unwrap();
    fs::remove_file(&missing).unwrap();
    let error = assemble_definition_repository(&fixture.assembly("generation-two"))
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("output exists with different bytes"),
        "{error}"
    );
    assert!(!missing.exists());
    fs::write(missing, original).unwrap();

    let extra = fixture
        .root()
        .join("generation-two/metadata/99.snapshot.json");
    fs::write(&extra, b"unplanned retained metadata").unwrap();
    let error = assemble_definition_repository(&fixture.assembly("generation-two"))
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("output exists with different bytes"),
        "{error}"
    );
    assert_eq!(fs::read(extra).unwrap(), b"unplanned retained metadata");
}

#[tokio::test]
async fn bootstrap_checkpoint_is_bound_by_the_existing_signed_policy_role() {
    let mut fixture = Fixture::new().await;
    replace_listing_directory(&fixture, 1);
    fixture.sign_all().await;
    let original = assemble_definition_repository(&fixture.assembly("history-base"))
        .await
        .unwrap();
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("history-base");
    context["bootstrap_history"] = json!(true);
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(2);
    }
    fixture.set_context(context);
    select_compact(&fixture, 1, true, false);
    assert!(load_context(&fixture.context).await.is_err());
    select_compact(&fixture, 1, false, false);
    fixture.roles = fixture.root().join("history-roles");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    let assembly = fixture.assembly("history-next");
    let mut assembly_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&assembly).unwrap()).unwrap();
    assembly_json["history_output"] = json!("HISTORY-NEXT");
    fs::write(&assembly, serde_json::to_vec(&assembly_json).unwrap()).unwrap();
    assert!(
        assemble_definition_repository(&assembly)
            .await
            .unwrap_err()
            .to_string()
            .contains("assembly outputs overlap")
    );
    let published = fixture.root().join("history-next");
    let checkpoint = fixture.root().join("checkpoint-objects");
    let store = checkpoint.join("sha256");
    assembly_json["history_output"] = json!("checkpoint-objects");
    fs::write(&assembly, serde_json::to_vec(&assembly_json).unwrap()).unwrap();

    fs::write(&published, b"retain wrong-kind publication root").unwrap();
    assert!(assemble_definition_repository(&assembly).await.is_err());
    assert!(!checkpoint.exists());
    assert_eq!(
        fs::read(&published).unwrap(),
        b"retain wrong-kind publication root"
    );
    fs::remove_file(&published).unwrap();

    fs::write(&checkpoint, b"retain wrong-kind history root").unwrap();
    assert!(assemble_definition_repository(&assembly).await.is_err());
    assert!(!published.exists());
    assert_eq!(
        fs::read(&checkpoint).unwrap(),
        b"retain wrong-kind history root"
    );
    fs::remove_file(&checkpoint).unwrap();

    fs::create_dir(&checkpoint).unwrap();
    fs::write(&store, b"retain wrong-kind history store").unwrap();
    assert!(assemble_definition_repository(&assembly).await.is_err());
    assert!(!published.exists());
    assert_eq!(
        fs::read(&store).unwrap(),
        b"retain wrong-kind history store"
    );
    fs::remove_file(&store).unwrap();

    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), &store).unwrap();
        assert!(assemble_definition_repository(&assembly).await.is_err());
        assert!(!published.exists());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        fs::remove_file(&store).unwrap();

        fs::remove_dir(&checkpoint).unwrap();
        std::os::unix::fs::symlink(outside.path(), &checkpoint).unwrap();
        assert!(assemble_definition_repository(&assembly).await.is_err());
        assert!(!published.exists());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        fs::remove_file(&checkpoint).unwrap();
    }

    fs::create_dir_all(&store).unwrap();
    let context = load_context(&fixture.context).await.unwrap();
    let (object, _) = context
        .history
        .as_ref()
        .unwrap()
        .objects
        .iter()
        .next()
        .unwrap();
    let retained = checkpoint.join(object);
    fs::create_dir(&retained).unwrap();
    assert!(assemble_definition_repository(&assembly).await.is_err());
    assert!(!published.exists());
    assert!(retained.is_dir());
    fs::remove_dir(&retained).unwrap();
    fs::remove_dir(&store).unwrap();
    fs::remove_dir(&checkpoint).unwrap();

    let assembled = assemble_definition_repository(&assembly).await.unwrap();
    assert!(
        assembled
            .files
            .iter()
            .any(|row| row.target.ends_with(history_checkpoint::TARGET))
    );
    // Existing input directories must not prevent creating a distinct Unicode sibling.
    assembly_json["history_output"] = json!("checkpoint-objécts");
    fs::write(&assembly, serde_json::to_vec(&assembly_json).unwrap()).unwrap();
    let reapplied = assemble_definition_repository(&assembly).await.unwrap();
    assert_eq!(reapplied.repository_sha256, assembled.repository_sha256);
    assert!(
        fixture
            .root()
            .join("checkpoint-objécts")
            .join("sha256")
            .is_dir()
    );
    assembly_json["history_output"] = json!("checkpoint-objects");
    fs::write(&assembly, serde_json::to_vec(&assembly_json).unwrap()).unwrap();

    assert!(
        original
            .files
            .iter()
            .filter(|row| row.target != "metadata/timestamp.json")
            .all(|row| assembled.files.contains(row))
    );

    let mut verify = json!({
        "schema_version":1,
        "trusted_root":"root.json","trusted_root_sha256":original.root_sha256,
        "offline_targets":"targets.json","offline_targets_sha256":original.offline_targets_sha256,
        "repository":"history-next"
    });
    let config = json_file(fixture.root(), "history-verification.json", verify.clone());
    verify_definition_repository(&config).await.unwrap();
    verify["history_store"] = json!("checkpoint-objects");
    let config = json_file(fixture.root(), "history-verification.json", verify);
    verify_definition_repository(&config).await.unwrap();
    assert!(
        !assemble_definition_repository(&assembly)
            .await
            .unwrap()
            .changed
    );
    let thin = fixture.root().join("history-thin");
    let root = fixture.root().to_path_buf();
    let mut active = BTreeSet::from([
        "metadata/timestamp.json".to_owned(),
        "metadata/1.root.json".to_owned(),
        format!("metadata/{}.snapshot.json", assembled.versions["snapshot"]),
        format!("metadata/{}.targets.json", assembled.versions["targets"]),
    ]);
    for (role, label) in [
        ("official-definitions", "definitions"),
        ("official-policy", "policy"),
    ] {
        let path = format!("metadata/{}.{role}.json", assembled.versions[label]);
        let role: Signed<Targets> =
            io::parse(&root.join("history-next").join(&path), ROLE_MAX).unwrap();
        active.insert(path);
        for (name, info) in &role.signed.targets {
            active.insert(format!(
                "targets/{}.{}",
                hex::encode(&info.hashes.sha256),
                name.raw()
            ));
        }
    }
    for name in &active {
        let destination = thin.join(name);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(root.join("history-next").join(name), destination).unwrap();
    }
    assert!(!thin.join("metadata/1.snapshot.json").exists());
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("history-thin");
    context["bootstrap_history"] = json!(false);
    context["history_store"] = json!("checkpoint-objects");
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(3);
    }
    fixture.set_context(context.clone());
    select_compact(&fixture, 1, true, false);
    assert!(load_context_mode(&fixture.context, true).await.is_err());
    let compact_path = root
        .join("bundle")
        .join(portcove_listing_carrier::COMPACT_TARGET);
    select_compact(&fixture, 1, false, false);
    let first_wire = fs::read(&compact_path).unwrap();
    select_compact_with_compression(&fixture, 1, false, false, flate2::Compression::fast());
    assert_ne!(fs::read(&compact_path).unwrap(), first_wire);
    assert!(load_context_mode(&fixture.context, true).await.is_ok());
    fs::remove_file(thin.join("metadata/2.official-policy.json")).unwrap();
    assert!(load_context_mode(&fixture.context, true).await.is_err());
    fs::copy(
        root.join("history-next/metadata/2.official-policy.json"),
        thin.join("metadata/2.official-policy.json"),
    )
    .unwrap();
    select_compact(&fixture, 2, false, true);
    fixture.roles = fixture.root().join("history-roles-three");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("history-next");
    fixture.set_context(context);
    let assembly = fixture.assembly("history-third");
    let mut assembly_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&assembly).unwrap()).unwrap();
    assembly_json["history_output"] = json!("checkpoint-third");
    fs::write(&assembly, serde_json::to_vec(&assembly_json).unwrap()).unwrap();
    let third = assemble_definition_repository(&assembly).await.unwrap();
    assert!(
        assembled
            .files
            .iter()
            .filter(|file| file.target != "metadata/timestamp.json")
            .all(|file| third.files.contains(file))
    );
    let legacy = fs::read(
        root.join("bundle")
            .join(portcove_listing_carrier::LEGACY_TARGET),
    )
    .unwrap();
    let legacy_path = format!(
        "targets/{}.{}",
        sha(&legacy),
        portcove_listing_carrier::LEGACY_TARGET
    );
    assert_eq!(
        fs::read(root.join("history-third").join(legacy_path)).unwrap(),
        legacy
    );
    let path = fs::read_dir(fixture.root().join("checkpoint-objects/sha256"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::remove_file(path).unwrap();
    assert!(verify_definition_repository(&config).await.is_err());
}

#[tokio::test]
async fn physical_root_key_alias_cannot_supply_a_second_catalog_quorum_member() {
    use aws_lc_rs::signature::Ed25519KeyPair;
    use tough::schema::Role;
    let fixture = Fixture::new().await;
    let mut root: Signed<Root> =
        serde_json::from_slice(&fs::read(fixture.root().join("root.json")).unwrap()).unwrap();
    let original = root.signed.roles[&tough::schema::RoleType::Root].keyids[0].clone();
    let removed = root.signed.roles[&tough::schema::RoleType::Root].keyids[1].clone();
    let mut alias = serde_json::to_value(&root.signed.keys[&original]).unwrap();
    alias["alias"] = json!("same physical key, different TUF id");
    let alias: tough::schema::key::Key = serde_json::from_value(alias).unwrap();
    let alias_id = alias.key_id().unwrap();
    assert_ne!(original, alias_id);
    root.signed.keys.remove(&removed);
    root.signed.keys.insert(alias_id.clone(), alias);
    root.signed
        .roles
        .get_mut(&tough::schema::RoleType::Root)
        .unwrap()
        .keyids[1] = alias_id.clone();
    let key =
        Ed25519KeyPair::from_pkcs8(&fs::read(fixture.root().join("key-0/private.pk8")).unwrap())
            .unwrap();
    let sig = hex::encode(key.sign(&root.signed.canonical_form().unwrap()).as_ref());
    root.signatures=serde_json::from_value(json!([{"keyid":hex::encode(original.as_ref()),"sig":sig},{"keyid":hex::encode(alias_id.as_ref()),"sig":sig}])).unwrap();
    // Control: ordinary signature verification sees two distinct valid TUF IDs.
    root.signed.verify_role(&root).unwrap();
    let error = policy::root(
        &root,
        Timestamp::now(),
        InitialRootProfile::LegacyTwoOfThreeV1,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("without aliases"), "{error}");
}
#[tokio::test]
async fn physical_delegated_key_alias_cannot_cross_catalog_roles() {
    use tough::{
        editor::signed::SignedRole,
        key_source::LocalKeySource,
        schema::{KeyHolder, RoleType},
    };
    let fixture = Fixture::new().await;
    let root: Signed<Root> =
        serde_json::from_slice(&fs::read(fixture.root().join("root.json")).unwrap()).unwrap();
    let mut top: Signed<Targets> =
        serde_json::from_slice(&fs::read(fixture.root().join("targets.json")).unwrap()).unwrap();
    let d = top.signed.delegations.as_mut().unwrap();
    let original = d.roles[0].keyids[0].clone();
    let removed = d.roles[1].keyids[0].clone();
    let mut alias = serde_json::to_value(&d.keys[&original]).unwrap();
    alias["keyval"]["alias"] = json!("cross-role same physical key");
    let alias: tough::schema::key::Key = serde_json::from_value(alias).unwrap();
    let alias_id = alias.key_id().unwrap();
    assert_ne!(original, alias_id);
    d.keys.remove(&removed);
    d.keys.insert(alias_id.clone(), alias);
    d.roles[1].keyids = vec![alias_id];
    let signed = SignedRole::new(
        top.signed,
        &KeyHolder::Root(root.signed.clone()),
        &[Box::new(LocalKeySource {
            path: fixture.root().join("key-3/private.pk8"),
        }) as Box<dyn tough::key_source::KeySource>],
        &aws_lc_rs::rand::SystemRandom::new(),
    )
    .await
    .unwrap();
    root.signed.verify_role(signed.signed()).unwrap();
    assert_eq!(
        signed.signed().signatures[0].keyid,
        root.signed.roles[&RoleType::Targets].keyids[0]
    );
    let error = policy::top(&root.signed, signed.signed(), Timestamp::now())
        .unwrap_err()
        .to_string();
    assert!(error.contains("without aliases"), "{error}");
}
#[tokio::test]
async fn same_version_valid_offline_targets_reencoding_preserves_prior_history() {
    let fixture = Fixture::new().await;
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("original-repository"))
        .await
        .unwrap();
    let original = fs::read(
        fixture
            .root()
            .join("original-repository/metadata/1.targets.json"),
    )
    .unwrap();
    let mut reencoded = original.clone();
    reencoded.extend_from_slice(b" \n");
    let parsed: Signed<Targets> = serde_json::from_slice(&reencoded).unwrap();
    let root: Signed<Root> =
        serde_json::from_slice(&fs::read(fixture.root().join("root.json")).unwrap()).unwrap();
    root.signed.verify_role(&parsed).unwrap();
    fs::write(fixture.root().join("targets.json"), &reencoded).unwrap();
    let mut context = fixture.context_value();
    context["offline_targets_sha256"] = json!(sha(&reencoded));
    context["previous_repository"] = json!("original-repository");
    fixture.set_context(context);
    let error = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("raw envelope replacement"), "{error}");
    assert_eq!(
        fs::read(
            fixture
                .root()
                .join("original-repository/metadata/1.targets.json")
        )
        .unwrap(),
        original
    );
}

fn replace_bundle_revision(fixture: &Fixture, revision: u64) {
    let bundle = fixture.root().join("bundle");
    let mut index: serde_json::Value =
        serde_json::from_slice(&fs::read(bundle.join("definitions/index.json")).unwrap()).unwrap();
    index["definitions"][0]["revision"] = json!(revision);
    let index = serde_json::to_vec(&index).unwrap();
    fs::write(bundle.join("definitions/index.json"), &index).unwrap();
    let policy_path = bundle.join("policy/official/fixture.json");
    let mut policy: serde_json::Value =
        serde_json::from_slice(&fs::read(&policy_path).unwrap()).unwrap();
    policy["policy_revision"] = json!(revision);
    policy["decision"]["definition_revision"] = json!(revision);
    policy["decision"]["index_sha256"] = json!(sha(&index));
    fs::write(policy_path, serde_json::to_vec(&policy).unwrap()).unwrap();
    let mut report: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.root().join("inspection.json")).unwrap()).unwrap();
    report["index_sha256"] = json!(sha(&index));
    report["definitions"][0]["revision"] = json!(revision);
    report["definitions"][0]["policy_revision"] = json!(revision);
    report["files"] = serde_json::to_value(bundle::identities(
        &io::tree(&bundle, BUNDLE_FILES, BUNDLE_MAX).unwrap(),
    ))
    .unwrap();
    let raw = serde_json::to_vec(&report).unwrap();
    fs::write(fixture.root().join("inspection.json"), &raw).unwrap();
    let mut context = fixture.context_value();
    context["inspection_sha256"] = json!(sha(&raw));
    fixture.set_context(context);
}
#[tokio::test]
async fn successor_support_fails_at_protected_context_before_opening_role_key() {
    let fixture = Fixture::new().await;
    let bundle = fixture.root().join("bundle");
    let index_path = bundle.join("definitions/index.json");
    let mut index: serde_json::Value =
        serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
    let leaf = br#"{"catalog":{"source_catalog":{"qualification":[{"successor_support":{}}]}}}"#;
    let digest = sha(leaf);
    let target = format!("sha256/{digest}.json");
    fs::remove_file(bundle.join(index["definitions"][0]["target"].as_str().unwrap())).unwrap();
    fs::write(bundle.join(&target), leaf).unwrap();
    index["definitions"][0]["target"] = json!(target);
    index["contents"][0] = json!({"target":target,"sha256":digest,"length":leaf.len()});
    let index = serde_json::to_vec(&index).unwrap();
    fs::write(index_path, &index).unwrap();

    let policy_path = bundle.join("policy/official/fixture.json");
    let mut policy: serde_json::Value =
        serde_json::from_slice(&fs::read(&policy_path).unwrap()).unwrap();
    policy["decision"]["index_sha256"] = json!(sha(&index));
    policy["decision"]["definition_sha256"] = json!(digest);
    fs::write(policy_path, serde_json::to_vec(&policy).unwrap()).unwrap();

    let report_path = fixture.root().join("inspection.json");
    let mut report: serde_json::Value =
        serde_json::from_slice(&fs::read(&report_path).unwrap()).unwrap();
    report["index_sha256"] = json!(sha(&index));
    report["definitions"][0]["definition_target"] = json!(target);
    report["files"] = json!(bundle::identities(
        &io::tree(&bundle, BUNDLE_FILES, BUNDLE_MAX).unwrap()
    ));
    let report = serde_json::to_vec(&report).unwrap();
    fs::write(report_path, &report).unwrap();
    let mut context = fixture.context_value();
    context["inspection_sha256"] = json!(sha(&report));
    fixture.set_context(context);

    let role = DefinitionOnlineRole::Definitions;
    let config = json_file(
        fixture.root(),
        "absent-key.json",
        json!({"schema_version":1,"context":"context.json",
            "signing_key":"absent-key.pk8","output":"roles/definitions.json"}),
    );
    let error = sign_definition_role(role, &config)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("successor support requires independently verified evidence"),
        "{error}"
    );
    assert_eq!(fs::read_dir(&fixture.roles).unwrap().count(), 0);
}

#[tokio::test]
async fn deletion_then_reintroduction_cannot_erase_authenticated_catalog_revision_floor() {
    let mut fixture = Fixture::new().await;
    replace_bundle_revision(&fixture, 5);
    let original_bundle =
        io::tree(&fixture.root().join("bundle"), BUNDLE_FILES, BUNDLE_MAX).unwrap();
    let original_manifest = fs::read(fixture.root().join("inspection.json")).unwrap();
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("revision-five"))
        .await
        .unwrap();
    for name in original_bundle.keys() {
        fs::remove_file(fixture.root().join("bundle").join(name)).unwrap();
    }
    let empty_index =
        serde_json::to_vec(&json!({"index_schema":1,"definitions":[],"contents":[]})).unwrap();
    fs::write(
        fixture.root().join("bundle/definitions/index.json"),
        &empty_index,
    )
    .unwrap();
    let files = io::tree(&fixture.root().join("bundle"), BUNDLE_FILES, BUNDLE_MAX).unwrap();
    let empty_manifest=serde_json::to_vec(&json!({"publication_schema":1,"authority":"none","index_sha256":sha(&empty_index),"files":bundle::identities(&files),"definitions":[],"scope":"inert-managed-definition-publication-inspection"})).unwrap();
    fs::write(fixture.root().join("inspection.json"), &empty_manifest).unwrap();
    let mut context = fixture.context_value();
    context["inspection_sha256"] = json!(sha(&empty_manifest));
    context["previous_repository"] = json!("revision-five");
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(2);
    }
    fixture.set_context(context);
    fixture.roles = fixture.root().join("roles-empty");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("removed-current"))
        .await
        .unwrap();
    for (name, bytes) in original_bundle {
        fs::write(fixture.root().join("bundle").join(name), bytes).unwrap();
    }
    fs::write(fixture.root().join("inspection.json"), original_manifest).unwrap();
    replace_bundle_revision(&fixture, 1);
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("removed-current");
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(3);
    }
    fixture.set_context(context);
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("historical definition revision rollback"),
        "{failure}"
    );
    assert!(!fixture.root().join("reintroduced").exists());
}

fn replace_listing_directory(fixture: &Fixture, revision: u64) {
    let target = "policy/official/catalog.listings.json";
    let listings = (0..40).map(|index| json!({"id":format!("listing-{index}"),"name":format!("Listing {index} revision {revision}"),"summary":"x".repeat(2000),"project_url":"https://example.invalid/project","availability":"source-only"})).collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&json!({"listing_delivery_schema":1,"revision":revision,"withdrawn_ids":[],"directory":{"format_version":1,"listings":listings}})).unwrap();
    assert!(bytes.len() > 65536);
    fs::write(fixture.root().join("bundle").join(target), &bytes).unwrap();
    let files = io::tree(&fixture.root().join("bundle"), BUNDLE_FILES, BUNDLE_MAX).unwrap();
    let mut report: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.root().join("inspection.json")).unwrap()).unwrap();
    report["publication_schema"] = json!(2);
    report["scope"] = json!("inert-catalog-publication-inspection");
    report["listings"] = json!({"target":target,"revision":revision,"sha256":sha(&bytes),"listing_count":40,"withdrawn_count":0});
    report["files"] = json!(bundle::identities(&files));
    let report = serde_json::to_vec(&report).unwrap();
    fs::write(fixture.root().join("inspection.json"), &report).unwrap();
    let mut context = fixture.context_value();
    context["inspection_sha256"] = json!(sha(&report));
    fixture.set_context(context);
}

#[tokio::test]
async fn descriptive_directory_large_targets_correct_and_read_back_without_revision_reset() {
    let mut fixture = Fixture::new().await;
    replace_listing_directory(&fixture, 1);
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("listing-first"))
        .await
        .unwrap();
    replace_listing_directory(&fixture, 2);
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("listing-first");
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(2);
    }
    fixture.set_context(context);
    fixture.roles = fixture.root().join("listing-roles-two");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("listing-second"))
        .await
        .unwrap();
    replace_listing_directory(&fixture, 1);
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("listing-second");
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(3);
    }
    fixture.set_context(context);
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("historical policy/launch rollback"),
        "{failure}"
    );
}

#[tokio::test]
async fn descriptive_inspection_rejects_extra_or_false_summaries() {
    let fixture = Fixture::new().await;
    replace_listing_directory(&fixture, 1);
    let manifest = fs::read(fixture.root().join("inspection.json")).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    for (field, value) in [
        ("sha256", json!("0".repeat(64))),
        ("listing_count", json!(39)),
        ("operations", json!(["install"])),
    ] {
        let mut changed = report.clone();
        changed["listings"][field] = value;
        assert!(
            bundle::inspect(
                &fixture.root().join("bundle"),
                &serde_json::to_vec(&changed).unwrap()
            )
            .is_err()
        );
    }
}

/// A decoded compact directory carrying `rows` (format 15) with `withdrawn`.
fn compact_document(withdrawn: &[&str], rows: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "listing_delivery_schema":1,"revision":20,"withdrawn_ids":withdrawn,
        "directory":{"format_version":15,"listings":rows}
    }))
    .unwrap()
}

#[test]
fn explicit_legacy_withdrawal_preserves_other_rows_and_cannot_clear_a_withdrawal() {
    let older = json!({
        "listing_delivery_schema":1,"revision":3,"withdrawn_ids":["older-removed"],
        "directory":{"format_version":11,"listings":[{"id":"newly-removed"},{"id":"retained","a":1}]}
    });
    let newer = json!({
        "listing_delivery_schema":1,"revision":7,"withdrawn_ids":["older-removed","newly-removed"],
        "directory":{"format_version":11,"listings":[{"id":"retained","a":1}]}
    });
    let compact = compact_document(
        &["older-removed", "newly-removed"],
        json!([{"id":"retained","a":1}]),
    );
    let bytes = serde_json::to_vec(&older).unwrap();
    bundle::check_legacy_successor(&bytes, &serde_json::to_vec(&newer).unwrap(), &compact).unwrap();

    let mut replaced = newer.clone();
    replaced["directory"]["listings"][0]["a"] = json!(2);
    let refusal =
        bundle::check_legacy_successor(&bytes, &serde_json::to_vec(&replaced).unwrap(), &compact);
    assert!(
        refusal
            .unwrap_err()
            .to_string()
            .contains("changes other facts")
    );
    let mut resurrected = newer;
    resurrected["withdrawn_ids"] = json!(["newly-removed"]);
    assert!(
        bundle::check_legacy_successor(
            &bytes,
            &serde_json::to_vec(&resurrected).unwrap(),
            &compact
        )
        .is_err()
    );
}

#[test]
fn legacy_safety_successor_cannot_add_a_repository_bound_listing() {
    let prior = json!({
        "listing_delivery_schema":1,"revision":3,"withdrawn_ids":[],
        "directory":{"format_version":11,"listings":[{"id":"existing"}]}
    });
    let bound = json!({
        "id":"github-123","project_url":"https://github.com/example/new-port",
        "download_block_reason":"The package is held."
    });
    let mut next = prior.clone();
    next["revision"] = json!(9);
    next["directory"]["listings"][0]["download_block_reason"] = json!("Reviewed hold");
    let compact = json!({
        "listing_delivery_schema":1,"revision":20,"withdrawn_ids":[],
        "directory":{"format_version":17,"listings":[
            next["directory"]["listings"][0].clone(),bound.clone()
        ]}
    });
    let prior = serde_json::to_vec(&prior).unwrap();
    let compact = serde_json::to_vec(&compact).unwrap();
    bundle::check_legacy_successor(&prior, &serde_json::to_vec(&next).unwrap(), &compact).unwrap();
    next["directory"]["listings"]
        .as_array_mut()
        .unwrap()
        .push(bound);
    let refusal =
        bundle::check_legacy_successor(&prior, &serde_json::to_vec(&next).unwrap(), &compact)
            .unwrap_err();
    assert!(refusal.to_string().contains("repository-bound listing"));

    let refusal = bundle::listing_revision(
        portcove_listing_carrier::LEGACY_TARGET,
        &serde_json::to_vec(&next).unwrap(),
    )
    .expect_err("plain legacy recovery must also reject repository-bound rows");
    assert!(refusal.to_string().contains("repository-bound listing"));
}

#[test]
fn reviewed_legacy_successor_adds_or_keeps_holds_and_never_loosens_one() {
    let older = json!({
        "listing_delivery_schema":1,"revision":3,"withdrawn_ids":[],
        "directory":{"format_version":11,"listings":[
            {"id":"held","download_block_reason":"Held","a":1},
            {"id":"open","a":2}
        ]}
    });
    // The compact row of the same publication: format-15 facts that a format-11
    // row cannot carry, plus its legacy hold string.
    let absent_compact = json!({
        "id":"absent","name":"Absent","summary":"S","project_url":"https://example.invalid/absent",
        "download_block_reason":"Absent hold",
        "download_asset_hints":{"windows-x86-64":["win"]},
        "restrictions":[{"id":"h","effect":"hold","operations":["download"],"explanation":"Absent hold"}],
        "implementation":{"methods":[]},
        "upstream_observation":{"provider":"github"},
        "original_game":{"id":"g","source_editions":[{"id":"e","verified_sources":[{"x":1}]}]},
        "media":[
            {"id":"scene","role":"screenshot","igdb":{"kind":"screenshot"}},
            {"id":"logo","role":"logo","sha256":"0"}
        ]
    });
    let absent_legacy = json!({
        "id":"absent","name":"Absent","summary":"S","project_url":"https://example.invalid/absent",
        "download_block_reason":"Absent hold",
        "download_asset_hints":{"windows-x86-64":["win"]},
        "original_game":{"id":"g","source_editions":[{"id":"e"}]},
        "media":[{"id":"logo","role":"logo","sha256":"0"}]
    });
    let compact_rows = |held: &str, open: Option<&str>, absent: serde_json::Value| {
        let mut open_row = json!({"id":"open","a":2});
        if let Some(reason) = open {
            open_row["download_block_reason"] = json!(reason);
        }
        compact_document(
            &[],
            json!([{"id":"held","download_block_reason":held,"a":1}, open_row, absent]),
        )
    };
    let compact = compact_rows("Held, revised", Some("New hold"), absent_compact.clone());
    let bytes = serde_json::to_vec(&older).unwrap();
    let check_with = |value: &serde_json::Value, compact: &[u8]| {
        bundle::check_legacy_successor(&bytes, &serde_json::to_vec(value).unwrap(), compact)
            .map_err(|error| error.to_string())
    };
    let check = |value: &serde_json::Value| check_with(value, &compact);
    let mut added = older.clone();
    added["revision"] = json!(9);
    added["directory"]["listings"][1]["download_block_reason"] = json!("New hold");
    check(&added).unwrap();
    // A hold may be retold only with the compact row's current legacy text.
    let mut retold = added.clone();
    retold["directory"]["listings"][0]["download_block_reason"] = json!("Held, revised");
    check(&retold).unwrap();
    // A held row absent from the frozen legacy target may be added when it is
    // exactly the compact row's format-11 projection.
    let with_row = |row: serde_json::Value| {
        let mut value = older.clone();
        value["directory"]["listings"]
            .as_array_mut()
            .unwrap()
            .push(row);
        value
    };
    check(&with_row(absent_legacy.clone())).unwrap();

    let changed = |field: &str, value: serde_json::Value| {
        let mut row = absent_legacy.clone();
        row[field] = value;
        with_row(row)
    };
    let refusals = [
        (
            {
                let mut v = older.clone();
                v["directory"]["listings"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("download_block_reason");
                v
            },
            "may not clear a download hold",
        ),
        (
            {
                let mut v = older.clone();
                v["directory"]["listings"][0]["download_block_reason"] = json!("");
                v
            },
            "may not clear a download hold",
        ),
        (
            {
                let mut v = older.clone();
                v["directory"]["listings"].as_array_mut().unwrap().remove(0);
                v
            },
            "may not clear a download hold",
        ),
        (
            {
                let mut v = added.clone();
                v["directory"]["listings"][1]["a"] = json!(3);
                v
            },
            "changes other facts",
        ),
        (with_row(json!({"id":"absent"})), "may add only a held row"),
        (
            {
                let mut v = added.clone();
                v["directory"]["format_version"] = json!(15);
                v
            },
            "changes other facts",
        ),
        (
            older.clone(),
            "must add a safety withdrawal or download hold",
        ),
        // Arbitrary hold text, on a delivered row or as a retold hold.
        (
            {
                let mut v = added.clone();
                v["directory"]["listings"][1]["download_block_reason"] = json!("Arbitrary");
                v
            },
            "hold differs from the compact listing",
        ),
        (
            {
                let mut v = retold.clone();
                v["directory"]["listings"][0]["download_block_reason"] = json!("Arbitrary");
                v
            },
            "hold differs from the compact listing",
        ),
        // A new id the compact directory does not deliver.
        (
            with_row(json!({"id":"invented","name":"Invented","download_block_reason":"Hold"})),
            "no unwithdrawn compact row",
        ),
        // Changed facts on an otherwise exact added row.
        (
            changed("project_url", json!("https://attacker.invalid/")),
            "added row differs",
        ),
        (changed("name", json!("Renamed")), "added row differs"),
        (changed("summary", json!("Replaced")), "added row differs"),
        (changed("media", json!([])), "added row differs"),
        (
            changed(
                "original_game",
                json!({"id":"g","source_editions":[{"id":"other"}]}),
            ),
            "added row differs",
        ),
        (
            changed("download_asset_hints", json!({"windows-x86-64":["evil"]})),
            "added row differs",
        ),
        (
            changed("download_block_reason", json!("Arbitrary")),
            "added row differs",
        ),
        (
            changed("upstream_observation", json!({"provider":"github"})),
            "added row differs",
        ),
        // Duplicate identities are refused, never collapsed: a repeated held
        // row, and an exact added row delivered twice.
        (
            {
                let mut v = added.clone();
                let open = v["directory"]["listings"][1].clone();
                v["directory"]["listings"]
                    .as_array_mut()
                    .unwrap()
                    .push(open);
                v
            },
            "listing withdrawal directory differs",
        ),
        (
            {
                let mut v = with_row(absent_legacy.clone());
                v["directory"]["listings"]
                    .as_array_mut()
                    .unwrap()
                    .push(absent_legacy.clone());
                v
            },
            "listing withdrawal directory differs",
        ),
    ];
    for (index, (proposal, expected)) in refusals.into_iter().enumerate() {
        let failure = check(&proposal).expect_err(&format!("refusal {index}"));
        assert!(failure.contains(expected), "{index}: {failure}");
    }
    // A compact withdrawal of the id leaves no row to bind a hold to.
    let withdrawn = compact_document(
        &["absent", "open"],
        json!([{"id":"held","download_block_reason":"Held, revised","a":1}]),
    );
    for proposal in [with_row(absent_legacy.clone()), added.clone()] {
        let failure = check_with(&proposal, &withdrawn).unwrap_err();
        assert!(failure.contains("no unwithdrawn compact row"), "{failure}");
    }
    // A compact directory that repeats an identity binds nothing.
    let repeated = compact_document(
        &[],
        json!([
            {"id":"held","download_block_reason":"Held, revised","a":1},
            {"id":"open","a":2,"download_block_reason":"New hold"},
            absent_compact.clone(),
            absent_compact.clone()
        ]),
    );
    let failure = check_with(&with_row(absent_legacy.clone()), &repeated).unwrap_err();
    assert!(
        failure.contains("listing withdrawal directory differs"),
        "{failure}"
    );
    // A prior legacy target that repeats an identity cannot be succeeded.
    let mut repeated_prior = older.clone();
    repeated_prior["directory"]["listings"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"open","a":2}));
    let failure = bundle::check_legacy_successor(
        &serde_json::to_vec(&repeated_prior).unwrap(),
        &serde_json::to_vec(&added).unwrap(),
        &compact,
    )
    .unwrap_err()
    .to_string();
    assert!(
        failure.contains("listing withdrawal directory differs"),
        "{failure}"
    );
    // A compact row without the hold cannot authorize one.
    let unheld = compact_rows("Held", None, absent_compact);
    let failure = check_with(&added, &unheld).unwrap_err();
    assert!(
        failure.contains("hold differs from the compact listing"),
        "{failure}"
    );
}

/// Main's `check_listings` before compact recovery and bound legacy holds,
/// kept verbatim (with the then-current successor rule) as the reference for
/// every proposal that has no prior compact target.
fn main_check_listings(
    proposal: &Files,
    prior_legacy: Option<(&super::history_checkpoint::ListingFloor, &[u8])>,
) -> std::result::Result<(), String> {
    let next = bundle::listing_targets(proposal).map_err(|error| error.to_string())?;
    let floor = prior_legacy.map(|(legacy, _)| legacy);
    if let Some(next_legacy) = next.legacy.as_ref().filter(|_| next.compact.is_some()) {
        let Some((legacy, _)) = prior_legacy else {
            return Err("catalog compact publication needs authenticated legacy history".into());
        };
        if legacy.decoded_sha256 != next_legacy.decoded_sha256 {
            return Err(
                "catalog compact publication must preserve its last legacy listing bytes".into(),
            );
        }
    }
    if let Some(floor) = floor
        && next
            .compact
            .as_ref()
            .or(next.legacy.as_ref())
            .is_some_and(|next| {
                next.revision < floor.revision
                    || (next.revision == floor.revision
                        && next.decoded_sha256 != floor.decoded_sha256)
            })
    {
        return Err(if next.compact.is_none() {
            "catalog historical policy/launch rollback or equal-revision replacement".into()
        } else {
            "catalog historical listing revision rollback/equivocation".into()
        });
    }
    Ok(())
}

#[test]
fn without_a_prior_compact_target_listing_admission_matches_main() {
    use super::history_checkpoint::{ListingFloor, check_listings};
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use flate2::write::GzEncoder;
    use std::io::Write as _;
    let legacy = |revision: u64, withdrawn: &[&str], hold: Option<&str>| {
        let mut row = json!({"id":"row","name":"Row"});
        if let Some(reason) = hold {
            row["download_block_reason"] = json!(reason);
        }
        serde_json::to_vec(&json!({
            "listing_delivery_schema":1,"revision":revision,"withdrawn_ids":withdrawn,
            "directory":{"format_version":11,"listings":[row]}
        }))
        .unwrap()
    };
    let compact = |decoded: &[u8]| {
        let mut gzip = GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(decoded).unwrap();
        serde_json::to_vec(&json!({
            "carrier": portcove_listing_carrier::COMPACT_CARRIER,
            "decoded_bytes": decoded.len(),
            "decoded_sha256": sha(decoded),
            "gzip_base64": STANDARD.encode(gzip.finish().unwrap()),
        }))
        .unwrap()
    };
    let prior = legacy(5, &["gone"], None);
    let prior_floor = ListingFloor {
        revision: 5,
        decoded_sha256: sha(&prior),
        withdrawn_ids: ["gone".to_owned()].into(),
    };
    // Each proposal: its legacy target and, when present, its decoded compact body.
    type Proposal = (Option<Vec<u8>>, Option<Vec<u8>>);
    let candidates: Vec<Proposal> = vec![
        (Some(prior.clone()), None),
        (Some(legacy(6, &["gone"], None)), None),
        (Some(legacy(6, &["gone"], Some("Held"))), None),
        (Some(legacy(5, &["gone"], Some("Held"))), None),
        (Some(legacy(4, &["gone"], None)), None),
        (Some(legacy(6, &[], None)), None),
        (None, None),
        // First compact publication: legacy bytes kept, changed, or held.
        (Some(prior.clone()), Some(legacy(6, &["gone"], None))),
        (Some(prior.clone()), Some(legacy(5, &["gone"], None))),
        (Some(prior.clone()), Some(legacy(4, &["gone"], None))),
        (Some(prior.clone()), Some(legacy(6, &[], None))),
        (
            Some(legacy(6, &["gone"], Some("Held"))),
            Some(legacy(7, &["gone"], Some("Held"))),
        ),
        (
            Some(legacy(6, &["gone", "row"], None)),
            Some(legacy(7, &["gone", "row"], None)),
        ),
        (None, Some(legacy(6, &["gone"], None))),
    ];
    let mut compared = 0;
    for (legacy_bytes, decoded) in candidates {
        let mut files = Files::new();
        if let Some(bytes) = legacy_bytes {
            files.insert(portcove_listing_carrier::LEGACY_TARGET.to_owned(), bytes);
        }
        if let Some(decoded) = decoded {
            files.insert(
                portcove_listing_carrier::COMPACT_TARGET.to_owned(),
                compact(&decoded),
            );
        }
        for prior_legacy in [None, Some((&prior_floor, prior.as_slice()))] {
            let actual =
                check_listings(&files, prior_legacy, None, None).map_err(|error| error.to_string());
            let expected = main_check_listings(&files, prior_legacy);
            assert_eq!(
                actual.is_ok(),
                expected.is_ok(),
                "{actual:?} != {expected:?}"
            );
            if let (Err(actual), Err(expected)) = (&actual, &expected) {
                assert!(actual.contains(expected.as_str()), "{actual} != {expected}");
            }
            compared += 1;
        }
    }
    assert_eq!(compared, 28);
}

#[test]
fn legacy_only_return_exceeds_both_floors_and_keeps_compact_withdrawals() {
    use super::history_checkpoint::{ListingFloor, check_listings};
    let legacy = |revision: u64, withdrawn: &[&str]| {
        serde_json::to_vec(&json!({
            "listing_delivery_schema":1,"revision":revision,"withdrawn_ids":withdrawn,
            "directory":{"format_version":11,"listings":[{"id":"held","download_block_reason":"Held"}]}
        }))
        .unwrap()
    };
    let floor = |revision: u64, bytes: &[u8], withdrawn: &[&str]| ListingFloor {
        revision,
        decoded_sha256: sha(bytes),
        withdrawn_ids: withdrawn.iter().map(|id| (*id).to_owned()).collect(),
    };
    let prior_legacy = legacy(3, &[]);
    let legacy_floor = floor(3, &prior_legacy, &[]);
    let compact_floor = floor(7, b"compact", &["gone"]);
    let proposal =
        |bytes: Vec<u8>| Files::from([(portcove_listing_carrier::LEGACY_TARGET.to_owned(), bytes)]);
    let check = |bytes: Vec<u8>| {
        check_listings(
            &proposal(bytes),
            Some((&legacy_floor, prior_legacy.as_slice())),
            Some(&compact_floor),
            None,
        )
        .map_err(|error| error.to_string())
    };
    check(legacy(8, &["gone"])).unwrap();
    // A legacy successor at or below the compact revision would be a replay for
    // every compact reader, which would then stop refreshing.
    for revision in [4, 7] {
        let failure = check(legacy(revision, &["gone"])).unwrap_err();
        assert!(
            failure.contains("must exceed the compact revision"),
            "{failure}"
        );
    }
    let failure = check(legacy(8, &[])).unwrap_err();
    assert!(
        failure.contains("removed an authenticated compact withdrawal"),
        "{failure}"
    );
    let failure = check_listings(
        &Files::new(),
        Some((&legacy_floor, prior_legacy.as_slice())),
        Some(&compact_floor),
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(failure.contains("without a carrier"), "{failure}");
    // After the return the retained legacy floor is above the compact floor.
    let returned = legacy(8, &["gone"]);
    let returned_floor = floor(8, &returned, &["gone"]);
    let failure = check_listings(
        &proposal(legacy(8, &["gone", "other"])),
        Some((&returned_floor, returned.as_slice())),
        Some(&compact_floor),
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(
        failure.contains("must exceed the compact revision"),
        "{failure}"
    );
}

fn select_compact(fixture: &Fixture, revision: u64, altered: bool, retain_tombstone: bool) {
    select_compact_with_compression(
        fixture,
        revision,
        altered,
        retain_tombstone,
        flate2::Compression::default(),
    );
}

fn select_compact_with_compression(
    fixture: &Fixture,
    revision: u64,
    altered: bool,
    retain_tombstone: bool,
    compression: flate2::Compression,
) {
    select_compact_payload(fixture, revision, compression, |payload| {
        if altered {
            payload["directory"]["listings"][0]["name"] = json!("alternate equal revision");
        }
        if retain_tombstone {
            payload["withdrawn_ids"]
                .as_array_mut()
                .unwrap()
                .push(json!("compact-only-withdrawal"));
        }
    });
}

fn select_compact_payload(
    fixture: &Fixture,
    revision: u64,
    compression: flate2::Compression,
    edit: impl FnOnce(&mut serde_json::Value),
) {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use flate2::write::GzEncoder;
    use std::io::Write as _;
    let name = portcove_listing_carrier::COMPACT_TARGET;
    let root = fixture.root().join("bundle");
    let mut payload: serde_json::Value = serde_json::from_slice(
        &fs::read(root.join(portcove_listing_carrier::LEGACY_TARGET)).unwrap(),
    )
    .unwrap();
    payload["revision"] = json!(revision);
    edit(&mut payload);
    let decoded = serde_json::to_vec(&payload).unwrap();
    let mut gzip = GzEncoder::new(Vec::new(), compression);
    gzip.write_all(&decoded).unwrap();
    let body = serde_json::to_vec(&json!({
        "carrier": portcove_listing_carrier::COMPACT_CARRIER,
        "decoded_bytes": decoded.len(),
        "decoded_sha256": sha(&decoded),
        "gzip_base64": STANDARD.encode(gzip.finish().unwrap()),
    }))
    .unwrap();
    fs::write(root.join(name), &body).unwrap();
    let files = io::tree(&root, BUNDLE_FILES, BUNDLE_MAX).unwrap();
    let manifest_path = fixture.root().join("inspection.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    let listings = payload["directory"]["listings"].as_array().unwrap();
    let withdrawals = payload["withdrawn_ids"].as_array().unwrap();
    manifest["listings"] = json!({
        "target": name,
        "revision": revision,
        "sha256": sha(&body),
        "listing_count": listings.len(),
        "withdrawn_count": withdrawals.len(),
    });
    manifest["files"] = json!(bundle::identities(&files));
    let bytes = serde_json::to_vec(&manifest).unwrap();
    fs::write(manifest_path, &bytes).unwrap();
    let mut context = fixture.context_value();
    context["inspection_sha256"] = json!(sha(&bytes));
    fixture.set_context(context);
}

#[tokio::test]
async fn full_catalog_history_keeps_signed_cover_withdrawals_across_publications() {
    use portcove_listing_carrier::{COMPACT_TARGET, COVER_CHECKPOINT_TARGET};

    let mut fixture = Fixture::new().await;
    replace_listing_directory(&fixture, 1);
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("legacy"))
        .await
        .unwrap();

    fn advance(fixture: &mut Fixture, previous: &str, version: u64) {
        let mut context = fixture.context_value();
        context["previous_repository"] = json!(previous);
        for role in ["definitions", "policy", "snapshot", "timestamp"] {
            context["versions"][role] = json!(version);
        }
        fixture.set_context(context);
        fixture.roles = fixture.root().join(format!("roles-{version}"));
        fs::create_dir(&fixture.roles).unwrap();
    }
    advance(&mut fixture, "legacy", 2);
    select_compact(&fixture, 2, false, true);
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("compact"))
        .await
        .unwrap();

    let bundle_path = fixture.root().join("bundle");
    let compact = fs::read(bundle_path.join(COMPACT_TARGET)).unwrap();
    let (_, listing_digest) = portcove_listing_carrier::decode(&compact).unwrap();
    let mut checkpoint = json!({
        "checkpoint_schema": 1,
        "listing_sha256": listing_digest,
        "prior_checkpoint_sha256": null,
        "entries": [{
            "id": "fixture", "scope": "a".repeat(64), "image_id": "cofixture",
            "prior_sha256": "b".repeat(64), "observed_at": "2026-11-21T12:00:00.000Z",
            "receipt": format!("sha256:{}", "c".repeat(64)), "state": "gone",
        }],
    });
    let set_checkpoint = |fixture: &Fixture, value: Option<&serde_json::Value>| {
        let inspection_path = fixture.root().join("inspection.json");
        let mut inspection: serde_json::Value =
            serde_json::from_slice(&fs::read(&inspection_path).unwrap()).unwrap();
        let checkpoint_path = bundle_path.join(COVER_CHECKPOINT_TARGET);
        if let Some(value) = value {
            let raw = serde_json::to_vec(value).unwrap();
            fs::write(checkpoint_path, &raw).unwrap();
            inspection["publication_schema"] = json!(3);
            inspection["cover_checkpoint"] = json!({
                "target": COVER_CHECKPOINT_TARGET, "sha256": sha(&raw),
                "listing_decoded_sha256": listing_digest,
            });
        } else {
            fs::remove_file(checkpoint_path).unwrap();
            inspection["publication_schema"] = json!(2);
            inspection
                .as_object_mut()
                .unwrap()
                .remove("cover_checkpoint");
        }
        inspection["files"] = json!(bundle::identities(
            &io::tree(&bundle_path, BUNDLE_FILES, BUNDLE_MAX).unwrap()
        ));
        let raw = serde_json::to_vec(&inspection).unwrap();
        fs::write(inspection_path, &raw).unwrap();
        let mut context = fixture.context_value();
        context["inspection_sha256"] = json!(sha(&raw));
        fixture.set_context(context);
    };

    advance(&mut fixture, "compact", 3);
    set_checkpoint(&fixture, Some(&checkpoint));
    fixture.sign_all().await;
    let published = assemble_definition_repository(&fixture.assembly("cover"))
        .await
        .unwrap();
    let verify = json_file(
        fixture.root(),
        "verify-cover.json",
        json!({
            "schema_version":1, "repository":"cover", "verify_cover_history": true,
            "trusted_root":"root.json", "trusted_root_sha256":published.root_sha256,
            "offline_targets":"targets.json", "offline_targets_sha256":published.offline_targets_sha256,
        }),
    );
    assert_eq!(
        verify_definition_repository(&verify).await.unwrap().files,
        published.files
    );

    advance(&mut fixture, "cover", 4);
    load_context(&fixture.context).await.unwrap();

    set_checkpoint(&fixture, None);
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("cover observation checkpoint"),
        "{failure}"
    );
    // Rewind the live timestamp while retaining the newer signed policy. The
    // full history must still remember that the cover checkpoint was present.
    let timestamp_path = fixture.root().join("cover/metadata/timestamp.json");
    let signed_timestamp = fs::read(&timestamp_path).unwrap();
    fs::copy(
        fixture.root().join("compact/metadata/timestamp.json"),
        &timestamp_path,
    )
    .unwrap();
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("omitted an authenticated historical cover checkpoint"),
        "{failure}"
    );
    fs::write(timestamp_path, signed_timestamp).unwrap();
    checkpoint["entries"][0]["observed_at"] = json!("2026-11-22T12:00:00.000Z");
    checkpoint["entries"][0]["state"] = json!("restored");
    set_checkpoint(&fixture, Some(&checkpoint));
    assert!(load_context(&fixture.context).await.is_err());
    let actual_prior = published
        .files
        .iter()
        .find(|file| file.target.ends_with(COVER_CHECKPOINT_TARGET))
        .unwrap();
    checkpoint["prior_checkpoint_sha256"] = json!(actual_prior.sha256);
    set_checkpoint(&fixture, Some(&checkpoint));
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("restored-cover"))
        .await
        .unwrap();
    let mut verification: serde_json::Value =
        serde_json::from_slice(&fs::read(&verify).unwrap()).unwrap();
    verification["repository"] = json!("restored-cover");
    fs::write(&verify, serde_json::to_vec(&verification).unwrap()).unwrap();
    verify_definition_repository(&verify).await.unwrap();

    let restored_repository = fixture.root().join("restored-cover");
    let timestamp_path = restored_repository.join("metadata/timestamp.json");
    let restored_timestamp = fs::read(&timestamp_path).unwrap();
    fs::copy(
        fixture.root().join("cover/metadata/timestamp.json"),
        &timestamp_path,
    )
    .unwrap();
    let failure = verify_definition_repository(&verify)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("selected an older cover checkpoint"),
        "{failure}"
    );
    fs::write(timestamp_path, restored_timestamp).unwrap();
    fs::remove_file(restored_repository.join(&actual_prior.target)).unwrap();
    let failure = verify_definition_repository(&verify)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("historical cover checkpoint body is missing"),
        "{failure}"
    );
}

#[tokio::test]
async fn compact_activation_beside_its_legacy_target_must_bump_the_revision() {
    let fixture = Fixture::new().await;
    replace_listing_directory(&fixture, 1);
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("legacy"))
        .await
        .unwrap();
    let mut context = fixture.context_value();
    context["previous_repository"] = json!("legacy");
    for role in ["definitions", "policy", "snapshot", "timestamp"] {
        context["versions"][role] = json!(2);
    }
    fixture.set_context(context);
    // A newer compact directory format at the legacy revision is a different
    // decoded document under one shared revision floor.
    let compact_format = |payload: &mut serde_json::Value| {
        payload["directory"]["format_version"] = json!(15);
    };
    select_compact_payload(&fixture, 1, flate2::Compression::default(), compact_format);
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("listing carrier revision or equivalent decoded identity differs"),
        "{failure}"
    );
    select_compact_payload(&fixture, 2, flate2::Compression::default(), compact_format);
    load_context(&fixture.context).await.unwrap();
}

#[tokio::test]
async fn compact_directory_successor_keeps_legacy_bytes_and_one_decompressed_floor() {
    fn advance(fixture: &Fixture, previous: &str, version: u64) {
        let mut context = fixture.context_value();
        context["previous_repository"] = json!(previous);
        for role in ["definitions", "policy", "snapshot", "timestamp"] {
            context["versions"][role] = json!(version);
        }
        fixture.set_context(context);
    }

    let mut fixture = Fixture::new().await;
    replace_listing_directory(&fixture, 1);
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("legacy"))
        .await
        .unwrap();
    advance(&fixture, "legacy", 2);
    // The activation publication must keep the signed legacy bytes exactly,
    // even to add a hold: there is no compact floor to bind it to yet.
    let legacy_path = fixture
        .root()
        .join("bundle")
        .join(portcove_listing_carrier::LEGACY_TARGET);
    let signed_legacy = fs::read(&legacy_path).unwrap();
    let mut held: serde_json::Value = serde_json::from_slice(&signed_legacy).unwrap();
    held["directory"]["listings"][1]["download_block_reason"] = json!("Held");
    fs::write(&legacy_path, serde_json::to_vec(&held).unwrap()).unwrap();
    select_compact(&fixture, 2, false, true);
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("must preserve its last legacy listing bytes"),
        "{failure}"
    );
    fs::write(&legacy_path, &signed_legacy).unwrap();
    select_compact(&fixture, 2, false, true);
    fixture.roles = fixture.root().join("compact-roles");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    let published = assemble_definition_repository(&fixture.assembly("compact"))
        .await
        .unwrap();
    let old_target_suffix = format!(".{}", portcove_listing_carrier::LEGACY_TARGET);
    assert_eq!(
        published
            .files
            .iter()
            .filter(|file| file.target.ends_with(old_target_suffix.as_str()))
            .count(),
        1
    );

    advance(&fixture, "compact", 3);
    select_compact(&fixture, 2, true, true);
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("historical listing revision rollback/equivocation"),
        "{failure}"
    );
    select_compact(&fixture, 1, false, true);
    assert!(load_context(&fixture.context).await.is_err());

    select_compact(&fixture, 3, false, false);
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("removed an authenticated historical withdrawal"),
        "{failure}"
    );

    fs::remove_file(
        fixture
            .root()
            .join("bundle")
            .join(portcove_listing_carrier::COMPACT_TARGET),
    )
    .unwrap();
    replace_listing_directory(&fixture, 1);
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        // A legacy-only return is reviewed recovery, never a replay below
        // the compact floor that every compact reader already admitted.
        failure.contains("legacy-only listing return must exceed the compact revision"),
        "{failure}"
    );

    let path = fixture
        .root()
        .join("bundle")
        .join(portcove_listing_carrier::LEGACY_TARGET);
    let old_legacy = fs::read(&path).unwrap();
    let mut legacy: serde_json::Value = serde_json::from_slice(&old_legacy).unwrap();
    legacy["revision"] = json!(3);
    legacy["withdrawn_ids"] = json!(["listing-0"]);
    legacy["directory"]["listings"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let new_legacy = serde_json::to_vec(&legacy).unwrap();
    fs::write(&path, &new_legacy).unwrap();
    select_compact(&fixture, 4, false, true);
    fixture.roles = fixture.root().join("withdrawal-roles");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    let published = assemble_definition_repository(&fixture.assembly("withdrawal"))
        .await
        .unwrap();
    for bytes in [old_legacy, new_legacy.clone()] {
        let target = format!(
            "targets/{}.{}",
            sha(&bytes),
            portcove_listing_carrier::LEGACY_TARGET
        );
        assert!(published.files.iter().any(|file| file.target == target));
        assert_eq!(
            fs::read(fixture.root().join("withdrawal").join(target)).unwrap(),
            bytes
        );
    }

    // After activation a legacy hold is admitted only with the hold the same
    // publication's compact row carries.
    advance(&fixture, "withdrawal", 5);
    let mut held = legacy.clone();
    held["revision"] = json!(5);
    held["directory"]["listings"][0]["download_block_reason"] = json!("Held");
    fs::write(&path, serde_json::to_vec(&held).unwrap()).unwrap();
    select_compact_payload(&fixture, 6, flate2::Compression::default(), |payload| {
        payload["directory"]["listings"][0]["download_block_reason"] = json!("Other text");
        payload["withdrawn_ids"]
            .as_array_mut()
            .unwrap()
            .push(json!("compact-only-withdrawal"));
    });
    let failure = load_context(&fixture.context)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        failure.contains("hold differs from the compact listing"),
        "{failure}"
    );
    select_compact(&fixture, 6, false, true);
    fixture.roles = fixture.root().join("hold-roles");
    fs::create_dir(&fixture.roles).unwrap();
    fixture.sign_all().await;
    assemble_definition_repository(&fixture.assembly("hold"))
        .await
        .unwrap();
}

/// Phase 2 (design 3.2, 3.7): while compact still serves released readers the
/// manifest carries the higher, distinct revision and every compact
/// withdrawal; its floor then rises, and a return to compact must exceed it
/// and keep every manifest withdrawal.
#[test]
fn manifest_carrier_rises_above_compact_and_a_return_keeps_its_floor() {
    use super::history_checkpoint::{ListingFloor, check_listings};
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use flate2::write::GzEncoder;
    use portcove_listing_carrier::manifest::{MANIFEST_TARGET, ManifestInput, encode_manifest};
    use std::io::Write as _;

    let legacy = serde_json::to_vec(&json!({
        "listing_delivery_schema":1,"revision":3,"withdrawn_ids":[],
        "directory":{"format_version":11,"listings":[{"id":"kept"}]}
    }))
    .unwrap();
    let compact = |revision: u64, withdrawn: &[&str]| {
        let decoded = serde_json::to_vec(&json!({
            "listing_delivery_schema":1,"revision":revision,"withdrawn_ids":withdrawn,
            "directory":{"format_version":11,"listings":[{"id":"kept"}]}
        }))
        .unwrap();
        let mut gzip = GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(&decoded).unwrap();
        serde_json::to_vec(&json!({
            "carrier": portcove_listing_carrier::COMPACT_CARRIER,
            "decoded_bytes": decoded.len(),
            "decoded_sha256": sha(&decoded),
            "gzip_base64": STANDARD.encode(gzip.finish().unwrap()),
        }))
        .unwrap()
    };
    let rows = [json!({"id":"kept","name":"Kept"})];
    let manifest = |revision: u64, withdrawn: &[&str]| {
        let withdrawn = withdrawn
            .iter()
            .map(|id| (*id).to_owned())
            .collect::<Vec<_>>();
        encode_manifest(
            &ManifestInput {
                listing_revision: revision,
                listing_format: 15,
                issued_at: 1,
                withdrawn_ids: &withdrawn,
                listings: &rows,
            },
            None,
        )
        .unwrap()
        .bytes
    };
    let files = |compact_body: Option<Vec<u8>>, manifest_body: Option<Vec<u8>>| {
        let mut files = Files::from([(
            portcove_listing_carrier::LEGACY_TARGET.to_owned(),
            legacy.clone(),
        )]);
        if let Some(body) = compact_body {
            files.insert(portcove_listing_carrier::COMPACT_TARGET.to_owned(), body);
        }
        if let Some(body) = manifest_body {
            files.insert(MANIFEST_TARGET.to_owned(), body);
        }
        files
    };
    let targets = |files: &Files| {
        bundle::listing_targets(files)
            .map(|targets| targets.manifest.map(|manifest| manifest.revision))
            .map_err(|error| error.to_string())
    };

    // Coexistence: the manifest is above compact and keeps its withdrawals.
    let both = targets(&files(
        Some(compact(7, &["gone"])),
        Some(manifest(9, &["gone"])),
    ))
    .unwrap();
    assert_eq!(both, Some(9));
    for (revision, withdrawn) in [(7, &["gone"][..]), (6, &["gone"][..]), (9, &[][..])] {
        let failure = targets(&files(
            Some(compact(7, &["gone"])),
            Some(manifest(revision, withdrawn)),
        ))
        .unwrap_err();
        assert!(
            failure.contains("must exceed the compact revision"),
            "{failure}"
        );
    }
    let failure = targets(&files(None, Some(manifest(9, &["gone"])))).unwrap_err();
    assert!(
        failure.contains("requires its compact carrier"),
        "{failure}"
    );
    // A non-canonical manifest is refused before any floor is compared.
    let mut padded = manifest(9, &["gone"]);
    padded.push(b' ');
    assert!(targets(&files(Some(compact(7, &["gone"])), Some(padded))).is_err());

    // Floors after a published manifest at revision 9.
    let floor = |revision: u64, identity: &[u8], withdrawn: &[&str]| ListingFloor {
        revision,
        decoded_sha256: sha(identity),
        withdrawn_ids: withdrawn.iter().map(|id| (*id).to_owned()).collect(),
    };
    let legacy_floor = floor(3, &legacy, &[]);
    // The compact floor is the published compact's real decoded identity, so
    // an unchanged compact can be told apart from a changed one.
    let published_compact = compact(7, &["gone"]);
    let compact_floor = ListingFloor {
        revision: 7,
        decoded_sha256: bundle::listing_revision(
            portcove_listing_carrier::COMPACT_TARGET,
            &published_compact,
        )
        .unwrap()
        .decoded_sha256,
        withdrawn_ids: ["gone".to_owned()].into(),
    };
    let published = manifest(9, &["gone", "later"]);
    let manifest_floor = floor(9, &published, &["gone", "later"]);
    let check = |files: Files| {
        check_listings(
            &files,
            Some((&legacy_floor, legacy.as_slice())),
            Some(&compact_floor),
            Some(&manifest_floor),
        )
        .map_err(|error| error.to_string())
    };
    // The manifest rises over an unchanged compact; an exact retry of the
    // published manifest is accepted.
    check(files(
        Some(published_compact.clone()),
        Some(manifest(10, &["gone", "later"])),
    ))
    .unwrap();
    check(files(
        Some(published_compact.clone()),
        Some(published.clone()),
    ))
    .unwrap();
    // A changed compact takes a revision above every carrier (design 3.2),
    // and the manifest stays above it.
    check(files(
        Some(compact(10, &["gone", "later"])),
        Some(manifest(11, &["gone", "later"])),
    ))
    .unwrap();
    for revision in [8, 9] {
        let failure = check(files(
            Some(compact(revision, &["gone"])),
            Some(manifest(12, &["gone", "later"])),
        ))
        .unwrap_err();
        assert!(
            failure.contains("changed compact listing must exceed the manifest revision"),
            "{failure}"
        );
    }
    let failure = check(files(
        Some(published_compact.clone()),
        Some(manifest(9, &["gone", "later", "x"])),
    ))
    .unwrap_err();
    assert!(
        failure.contains("manifest revision rollback/equivocation"),
        "{failure}"
    );
    let failure = check(files(
        Some(published_compact.clone()),
        Some(manifest(8, &["gone", "later"])),
    ))
    .unwrap_err();
    assert!(failure.contains("rollback"), "{failure}");
    // `--return-to-compact`: above the manifest revision, with its withdrawals.
    check(files(Some(compact(10, &["gone", "later"])), None)).unwrap();
    let failure = check(files(Some(compact(9, &["gone", "later"])), None)).unwrap_err();
    assert!(
        failure.contains("must exceed the manifest revision"),
        "{failure}"
    );
    let failure = check(files(Some(compact(10, &["gone"])), None)).unwrap_err();
    assert!(
        failure.contains("removed an authenticated manifest withdrawal"),
        "{failure}"
    );
    // Dropping both compact and the manifest is refused before the manifest
    // rule: the retained legacy body does not exceed the compact revision.
    let failure = check(files(None, None)).unwrap_err();
    assert!(
        failure.contains("legacy-only listing return must exceed the compact revision"),
        "{failure}"
    );
}

/// Design PR 6: the signer allows the manifest target only as Core inspected
/// it: exact digest, revision and withdrawal count, beside compact.
#[tokio::test]
async fn signer_allows_a_manifest_only_as_core_inspected_it() {
    use portcove_listing_carrier::manifest::{MANIFEST_TARGET, ManifestInput, encode_manifest};
    let fixture = Fixture::new().await;
    replace_listing_directory(&fixture, 1);
    select_compact(&fixture, 2, false, false);
    let root = fixture.root().join("bundle");
    let payload: serde_json::Value = serde_json::from_slice(
        &fs::read(root.join(portcove_listing_carrier::LEGACY_TARGET)).unwrap(),
    )
    .unwrap();
    let withdrawn = payload["withdrawn_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    let rows = [json!({"id": "manifest-row", "name": "Manifest row"})];
    let bytes = encode_manifest(
        &ManifestInput {
            listing_revision: 3,
            listing_format: 15,
            issued_at: 1,
            withdrawn_ids: &withdrawn,
            listings: &rows,
        },
        None,
    )
    .unwrap()
    .bytes;
    let path = root.join(MANIFEST_TARGET);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, &bytes).unwrap();
    let files = io::tree(&root, BUNDLE_FILES, BUNDLE_MAX).unwrap();
    let mut report: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.root().join("inspection.json")).unwrap()).unwrap();
    report["files"] = json!(bundle::identities(&files));
    // Core's report without the manifest identity: the target is unreferenced.
    assert!(bundle::inspect(&root, &serde_json::to_vec(&report).unwrap()).is_err());
    report["listing_manifest"] = json!({
        "target": MANIFEST_TARGET,
        "revision": 3,
        "sha256": sha(&bytes),
        "object_count": portcove_listing_carrier::manifest::decode_manifest(&bytes)
            .unwrap()
            .aggregate
            .objects,
        "withdrawn_count": withdrawn.len(),
    });
    let (signed, _) = bundle::inspect(&root, &serde_json::to_vec(&report).unwrap()).unwrap();
    assert!(signed.contains_key(MANIFEST_TARGET));
    for (field, value) in [
        ("sha256", json!("0".repeat(64))),
        ("revision", json!(4)),
        ("withdrawn_count", json!(withdrawn.len() + 1)),
        ("object_count", json!(99)),
        ("target", json!("policy/official/other.json")),
    ] {
        let mut changed = report.clone();
        changed["listing_manifest"][field] = value;
        assert!(
            bundle::inspect(&root, &serde_json::to_vec(&changed).unwrap()).is_err(),
            "{field}"
        );
    }
}
