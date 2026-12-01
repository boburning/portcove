use super::*;
use serde_json::{Value, json};

fn fixture(schema: u32) -> BTreeMap<String, Vec<u8>> {
    fixture_with_catalog_growth(schema, 0, None)
}

fn fixture_with_catalog_growth(
    schema: u32,
    additional_bytes: usize,
    padded_leaf_bytes: Option<usize>,
) -> BTreeMap<String, Vec<u8>> {
    fixture_with_entry(schema, additional_bytes, padded_leaf_bytes, |_| {})
}

fn fixture_with_entry(
    schema: u32,
    additional_bytes: usize,
    padded_leaf_bytes: Option<usize>,
    change_entry: impl FnOnce(&mut Value),
) -> BTreeMap<String, Vec<u8>> {
    let mut document = crate::test_fixture::indexed_fixture_document_for_port(
        &crate::Catalog::embedded().unwrap(),
        "shipwright",
    );
    document
        .ports
        .iter_mut()
        .find(|port| port.id == "shipwright")
        .unwrap()
        .windows_shipwright_persistence = false;
    if additional_bytes > 0 {
        crate::test_fixture::grow_catalog_evidence(&mut document, additional_bytes);
    }
    let catalog = crate::Catalog::from_document(document).unwrap();
    let port = catalog.port("shipwright").unwrap();
    let loader_schema = if port.mod_loader.is_some() { 3 } else { 1 };
    let mut leaf = serde_json::to_vec(&json!({"contract_schema":loader_schema,"representation":"catalog_projection","catalog":catalog.authoritative_document()})).unwrap();
    if let Some(bytes) = padded_leaf_bytes {
        assert!(leaf.len() < bytes);
        leaf.resize(bytes, b' ');
    }
    let leaf_target = format!("sha256/{}.json", hash(&leaf));
    let mut entry = json!({"definition_schema":loader_schema,"namespace":"official","stable_id":port.id,"revision":1,"port":port,
        "required_capabilities":crate::test_fixture::definition_requirements(port, 1),
        "source_contracts":[leaf_target],"execution_contract":leaf_target,"persistence_contract":leaf_target,"artifact_bindings":[],"evidence_references":[]});
    change_entry(&mut entry);
    let entry = serde_json::to_vec(&entry).unwrap();
    let entry_target = format!("sha256/{}.json", hash(&entry));
    let index = serde_json::to_vec(&json!({"index_schema":1,"definitions":[{"namespace":"official","stable_id":port.id,"revision":1,"target":entry_target}],
        "contents":[{"target":entry_target,"sha256":hash(&entry),"length":entry.len()},{"target":leaf_target,"sha256":hash(&leaf),"length":leaf.len()}]})).unwrap();
    let mut decision = json!({"status":"availability","definition_revision":1,"index_sha256":hash(&index),"definition_sha256":hash(&entry),"template":"libultraship-portable"});
    if schema >= 2 {
        decision["status"] = "managed_github".into();
        decision["repository_id"] = 123.into();
        decision["artifact_hosts"] = json!(["github.com", "release-assets.githubusercontent.com"]);
        decision["max_redirects"] = 2.into();
        decision["operations"] = json!(["install", "update", "prepare", "launch"]);
        if schema >= 3 {
            decision["scoped_launch_checks"] = 1.into();
        }
    }
    let policy = serde_json::to_vec(&json!({"policy_schema":schema,"namespace":"official","stable_id":port.id,"policy_revision":1,
        "grant_id":if schema==1 {"fixture-availability"}else{"managed-github-v1-fixture"},"decision":decision})).unwrap();
    let mut files = BTreeMap::from([
        (INDEX.into(), index),
        (leaf_target, leaf),
        (entry_target, entry),
        ("policy/official/shipwright.json".into(), policy.clone()),
    ]);
    if schema >= 3 {
        files.insert(
            "policy/official/shipwright.launch.json".into(),
            serde_json::to_vec(
                &json!({"assessment_schema":1,"namespace":"official","stable_id":port.id,
            "policy_sha256":hash(&policy),"revision":1,"assessments":[]}),
            )
            .unwrap(),
        );
    }
    files
}

fn replace_policy(files: &mut BTreeMap<String, Vec<u8>>, change: impl FnOnce(&mut Value)) {
    let bytes = files.get_mut("policy/official/shipwright.json").unwrap();
    let mut value: Value = serde_json::from_slice(bytes).unwrap();
    change(&mut value);
    *bytes = serde_json::to_vec(&value).unwrap();
}

#[test]
fn exact_managed_bundle_inspection_is_inert_and_binds_all_bytes() {
    for schema in [1, 2, 3] {
        let files = fixture(schema);
        let report = inspect_definition_publication_bytes(&files).unwrap();
        assert_eq!(report.publication_schema, 1);
        assert_eq!(report.authority, "none");
        assert_eq!(report.files.len(), files.len());
        assert_eq!(report.definitions.len(), 1);
        assert_eq!(report.definitions[0].policy_schema, schema);
        assert_eq!(
            report.definitions[0].launch_revision,
            if schema == 3 { Some(1) } else { None }
        );
        for file in report.files {
            assert_eq!(file.sha256, hash(&files[&file.target]));
        }
    }
}

#[test]
fn policy_substitution_unknown_fields_and_wrong_launch_linkage_refuse() {
    let changes: Vec<fn(&mut Value)> = vec![
        |v| v["decision"]["index_sha256"] = "0".repeat(64).into(),
        |v| v["decision"]["definition_sha256"] = "0".repeat(64).into(),
        |v| v["decision"]["definition_revision"] = 2.into(),
        |v| v["stable_id"] = "another".into(),
        |v| v["decision"]["template"] = "staged-source-portable".into(),
        |v| v["approved"] = true.into(),
    ];
    for change in changes {
        let mut files = fixture(1);
        replace_policy(&mut files, change);
        assert!(inspect_definition_publication_bytes(&files).is_err());
    }
    let mut files = fixture(3);
    let launch = files
        .get_mut("policy/official/shipwright.launch.json")
        .unwrap();
    let mut value: Value = serde_json::from_slice(launch).unwrap();
    value["policy_sha256"] = "0".repeat(64).into();
    *launch = serde_json::to_vec(&value).unwrap();
    assert!(inspect_definition_publication_bytes(&files).is_err());
    files.remove("policy/official/shipwright.launch.json");
    assert!(inspect_definition_publication_bytes(&files).is_err());
}

#[test]
fn extra_missing_changed_and_unreferenced_content_refuse() {
    let mut files = fixture(1);
    files.insert("unexpected.json".into(), b"{}".to_vec());
    assert!(inspect_definition_publication_bytes(&files).is_err());
    let mut files = fixture(1);
    files.remove("policy/official/shipwright.json");
    assert!(inspect_definition_publication_bytes(&files).is_err());
    let mut files = fixture(1);
    let name = files
        .keys()
        .find(|p| p.starts_with("sha256/"))
        .unwrap()
        .clone();
    files.get_mut(&name).unwrap().push(b' ');
    assert!(inspect_definition_publication_bytes(&files).is_err());
    let mut files = fixture(1);
    let extra = b"{}".to_vec();
    let target = format!("sha256/{}.json", hash(&extra));
    let mut index: Value = serde_json::from_slice(&files[INDEX]).unwrap();
    index["contents"]
        .as_array_mut()
        .unwrap()
        .push(json!({"target":target,"length":extra.len(),"sha256":hash(&extra)}));
    files.insert(INDEX.into(), serde_json::to_vec(&index).unwrap());
    files.insert(target, extra);
    let index_hash = hash(&files[INDEX]);
    replace_policy(&mut files, |v| {
        v["decision"]["index_sha256"] = index_hash.into()
    });
    assert!(inspect_definition_publication_bytes(&files).is_err());
}

#[test]
fn local_adapter_uses_fixed_exact_set_and_refuses_aliases() {
    let root = tempfile::tempdir().unwrap();
    let files = fixture(1);
    for (target, bytes) in &files {
        let path = root.path().join(target);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let report = inspect_definition_publication(root.path()).unwrap();
    assert_eq!(report.files.len(), 4);
    fs::write(root.path().join("extra.json"), b"{}").unwrap();
    assert!(inspect_definition_publication(root.path()).is_err());
    fs::remove_file(root.path().join("extra.json")).unwrap();
    let aliases = tempfile::tempdir().unwrap();
    fs::hard_link(
        root.path().join(INDEX),
        aliases.path().join("retained-link"),
    )
    .unwrap();
    assert!(inspect_definition_publication(root.path()).is_err());
}

#[test]
fn unsupported_engine_is_not_reported_as_accepted_or_malformed() {
    let mut files = fixture(1);
    let index: Value = serde_json::from_slice(&files[INDEX]).unwrap();
    let old_target = index["definitions"][0]["target"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut entry: Value = serde_json::from_slice(&files[&old_target]).unwrap();
    entry["required_capabilities"][0]["minimum_version"] = 999.into();
    entry["required_capabilities"][0]["maximum_version"] = 999.into();
    let bytes = serde_json::to_vec(&entry).unwrap();
    let target = format!("sha256/{}.json", hash(&bytes));
    let mut index = index;
    index["definitions"][0]["target"] = target.clone().into();
    for item in index["contents"].as_array_mut().unwrap() {
        if item["target"] == old_target {
            item["target"] = target.clone().into();
            item["sha256"] = hash(&bytes).into();
            item["length"] = bytes.len().into();
        }
    }
    files.remove(&old_target);
    files.insert(target, bytes);
    files.insert(INDEX.into(), serde_json::to_vec(&index).unwrap());
    let error = inspect_definition_publication_bytes(&files).unwrap_err();
    assert_eq!(error.code, crate::ErrorCode::Unsupported);
}

#[test]
fn producer_bounds_and_duplicate_json_refuse_without_extra_authority() {
    let mut files = fixture(1);
    files.insert(
        "policy/official/shipwright.json".into(),
        vec![b' '; MAX_POLICY + 1],
    );
    assert!(inspect_definition_publication_bytes(&files).is_err());
    let mut files = fixture(1);
    files.insert(
        INDEX.into(),
        br#"{"index_schema":1,"index_schema":1,"definitions":[],"contents":[]}"#.to_vec(),
    );
    assert!(inspect_definition_publication_bytes(&files).is_err());
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("definitions")).unwrap();
    let file = fs::File::create(root.path().join(INDEX)).unwrap();
    file.set_len((MAX_LEAF + 1) as u64).unwrap();
    assert!(inspect_definition_publication(root.path()).is_err());
}

#[test]
fn descriptive_directory_publication_is_exact_and_separate_from_managed_grants() {
    let mut files = BTreeMap::from([(
        INDEX.into(),
        br#"{"index_schema":1,"definitions":[],"contents":[]}"#.to_vec(),
    )]);
    let target = crate::definition_repository::publisher_policy::listing_delivery::TARGET;
    let bytes = serde_json::to_vec(&json!({"listing_delivery_schema":1,"revision":1,"withdrawn_ids":[],"directory":{"format_version":1,"listings":[]}})).unwrap();
    files.insert(target.into(), bytes.clone());
    let report = inspect_definition_publication_bytes(&files).unwrap();
    assert_eq!(report.publication_schema, 2);
    assert!(report.definitions.is_empty());
    assert_eq!(report.listings.unwrap().sha256, hash(&bytes));
    files.insert("policy/official/other.listings.json".into(), bytes);
    assert!(inspect_definition_publication_bytes(&files).is_err());
}

#[test]
fn full_catalog_projection_above_four_mib_uses_the_indexed_publication_path() {
    let files = fixture_with_catalog_growth(1, 2 * 1024 * 1024, None);
    assert!(files.values().any(|bytes| bytes.len() > 4 * 1024 * 1024));
    let report = inspect_definition_publication_bytes(&files).unwrap();
    assert_eq!(report.definitions.len(), 1);
    assert!(
        report
            .files
            .iter()
            .any(|target| target.bytes > 4 * 1024 * 1024)
    );
}

#[test]
fn publication_refuses_a_valid_leaf_that_cannot_fit_the_escaped_selection() {
    let files = fixture_with_catalog_growth(1, 0, Some(MAX_LEAF));
    let error = inspect_definition_publication_bytes(&files).unwrap_err();
    assert!(
        error
            .message
            .contains("escaped definition snapshot exceeds selection storage capacity")
    );
}

#[test]
fn publication_inspects_named_advice_without_changing_report_or_authority() {
    let build = |features| {
        fixture_with_entry(2, 0, None, |entry| {
            entry["definition_schema"] = 4.into();
            entry["required_features"] = features;
            entry["advisory"] = json!({"future-advice": "inert"});
        })
    };
    let files = build(json!([
        "mods.native-loader-binding-v1",
        "mods.provider-bindings-v1"
    ]));
    let missing_loader = build(json!(["mods.provider-bindings-v1"]));
    assert!(
        inspect_definition_publication_bytes(&missing_loader)
            .unwrap_err()
            .message
            .contains("mods.native-loader-binding-v1"),
    );
    let report = inspect_definition_publication_bytes(&files).unwrap();
    assert_eq!(report.publication_schema, 1);
    assert_eq!(report.authority, "none");
    let files = build(json!(["native.future-layout-v7"]));
    assert_eq!(
        inspect_definition_publication_bytes(&files)
            .unwrap_err()
            .code,
        crate::ErrorCode::Unsupported,
    );
}

#[test]
fn publication_inspects_the_compact_producer_body_and_retained_legacy_together() {
    let mut files = BTreeMap::from([(
        INDEX.into(),
        br#"{"index_schema":1,"definitions":[],"contents":[]}"#.to_vec(),
    )]);
    let old = portcove_listing_carrier::LEGACY_TARGET;
    let new = portcove_listing_carrier::COMPACT_TARGET;
    let wire = include_bytes!("testdata/compact-listing-delivery.generated.json");
    files.insert(new.into(), wire.to_vec());
    assert!(inspect_definition_publication_bytes(&files).is_err());
    let legacy = include_bytes!("testdata/listing-observation-delivery.generated.json");
    files.insert(old.into(), legacy.to_vec());
    let report = inspect_definition_publication_bytes(&files).unwrap();
    let summary = report.listings.unwrap();
    assert_eq!(summary.target, new);
    assert_eq!(summary.sha256, hash(wire));
    assert_eq!(summary.revision, 1);
    assert_eq!(summary.listing_count, 1);
    assert!(report.definitions.is_empty());
    let mut revised = legacy.to_vec();
    revised.push(b' ');
    files.insert(old.into(), revised);
    assert!(inspect_definition_publication_bytes(&files).is_err());
}

#[test]
fn cover_checkpoint_inspection_binds_the_exact_active_compact_directory() {
    use portcove_listing_carrier::{COMPACT_TARGET, COVER_CHECKPOINT_TARGET, LEGACY_TARGET};
    let index =
        serde_json::to_vec(&json!({"index_schema":1,"definitions":[],"contents":[]})).unwrap();
    let wire = include_bytes!("testdata/compact-listing-delivery.generated.json");
    let legacy = include_bytes!("testdata/listing-observation-delivery.generated.json");
    let (_, listing_digest) = portcove_listing_carrier::decode(wire).unwrap();
    let mut files = BTreeMap::from([
        ("definitions/index.json".into(), index),
        (LEGACY_TARGET.into(), legacy.to_vec()),
        (COMPACT_TARGET.into(), wire.to_vec()),
    ]);
    assert_eq!(
        inspect_definition_publication_bytes(&files)
            .unwrap()
            .publication_schema,
        2
    );
    let mut checkpoint = json!({
        "checkpoint_schema": 1,
        "listing_sha256": listing_digest,
        "prior_checkpoint_sha256": null,
        "entries": [{
            "id": "new-unmanaged-port",
            "scope": "a".repeat(64),
            "image_id": "cover",
            "prior_sha256": "b".repeat(64),
            "observed_at": "2026-11-26T14:00:00.000Z",
            "receipt": format!("sha256:{}", "c".repeat(64)),
            "state": "gone",
        }],
    });
    let bytes = serde_json::to_vec(&checkpoint).unwrap();
    files.insert(COVER_CHECKPOINT_TARGET.into(), bytes.clone());
    let report = inspect_definition_publication_bytes(&files).unwrap();
    assert_eq!(report.publication_schema, 3);
    let identity = report.cover_checkpoint.unwrap();
    assert_eq!(identity.target, COVER_CHECKPOINT_TARGET);
    assert_eq!(identity.sha256, hash(&bytes));
    assert_eq!(identity.listing_decoded_sha256, listing_digest);
    files.remove(COMPACT_TARGET);
    assert!(inspect_definition_publication_bytes(&files).is_err());
    files.insert(COMPACT_TARGET.into(), wire.to_vec());
    checkpoint["listing_sha256"] = json!(hash(wire));
    files.insert(
        COVER_CHECKPOINT_TARGET.into(),
        serde_json::to_vec(&checkpoint).unwrap(),
    );
    assert!(inspect_definition_publication_bytes(&files).is_err());
}

#[test]
fn a_refused_listing_target_is_a_verification_refusal_for_either_carrier() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use flate2::{Compression, write::GzEncoder};
    use sha2::Digest as _;
    use std::io::Write as _;
    let index = br#"{"index_schema":1,"definitions":[],"contents":[]}"#.to_vec();
    let legacy = include_bytes!("testdata/listing-observation-delivery.generated.json");
    let mut refused: Value = serde_json::from_slice(legacy).unwrap();
    // Core's observation schema refuses an unknown field.
    refused["directory"]["listings"][0]["upstream_observation"]["unexpected_field"] = json!(true);
    let refused = serde_json::to_vec(&refused).unwrap();
    let code = |files: &BTreeMap<String, Vec<u8>>| {
        inspect_definition_publication_bytes(files)
            .unwrap_err()
            .code
    };
    for bytes in [refused.clone(), b"{".to_vec()] {
        let files = BTreeMap::from([
            (INDEX.into(), index.clone()),
            (portcove_listing_carrier::LEGACY_TARGET.into(), bytes),
        ]);
        assert_eq!(code(&files), crate::ErrorCode::Verification);
    }
    // The same refusal inside a well-formed compact carrier, beside a control
    // carrier that differs only by the refused field.
    let wire = include_bytes!("testdata/compact-listing-delivery.generated.json");
    let (decoded, _) = portcove_listing_carrier::decode(wire).unwrap();
    let carrier = |document: &Value| {
        let bytes = serde_json::to_vec(document).unwrap();
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&bytes).unwrap();
        serde_json::to_vec(&json!({
            "carrier": portcove_listing_carrier::COMPACT_CARRIER,
            "decoded_bytes": bytes.len(),
            "decoded_sha256": hex::encode(sha2::Sha256::digest(&bytes)),
            "gzip_base64": STANDARD.encode(encoder.finish().unwrap()),
        }))
        .unwrap()
    };
    let mut document: Value = serde_json::from_slice(&decoded).unwrap();
    // Above the retained legacy revision, so re-encoded bytes are no equivocation.
    document["revision"] = json!(2);
    let mut files = BTreeMap::from([
        (INDEX.into(), index),
        (
            portcove_listing_carrier::LEGACY_TARGET.into(),
            legacy.to_vec(),
        ),
        (
            portcove_listing_carrier::COMPACT_TARGET.into(),
            carrier(&document),
        ),
    ]);
    inspect_definition_publication_bytes(&files).unwrap();
    let listing = &mut document["directory"]["listings"][0];
    assert!(listing["upstream_observation"].is_object());
    listing["upstream_observation"]["unexpected_field"] = json!(true);
    files.insert(
        portcove_listing_carrier::COMPACT_TARGET.into(),
        carrier(&document),
    );
    assert_eq!(code(&files), crate::ErrorCode::Verification);
}

/// Design PR 6: a chunked manifest is publishable only beside compact,
/// canonical, in a supported listing format and above compact's revision.
#[test]
fn publication_inspects_a_manifest_only_beside_and_above_compact() {
    use portcove_listing_carrier::manifest::{MANIFEST_TARGET, ManifestInput, encode_manifest};
    let mut files = BTreeMap::from([(
        INDEX.into(),
        br#"{"index_schema":1,"definitions":[],"contents":[]}"#.to_vec(),
    )]);
    files.insert(
        portcove_listing_carrier::LEGACY_TARGET.into(),
        include_bytes!("testdata/listing-observation-delivery.generated.json").to_vec(),
    );
    files.insert(
        portcove_listing_carrier::COMPACT_TARGET.into(),
        include_bytes!("testdata/compact-listing-delivery.generated.json").to_vec(),
    );
    let rows = [json!({"id": "manifest-row", "name": "Manifest row"})];
    let manifest = |revision: u64, format: u32| {
        encode_manifest(
            &ManifestInput {
                listing_revision: revision,
                listing_format: format,
                issued_at: 1,
                withdrawn_ids: &[],
                listings: &rows,
            },
            None,
        )
        .unwrap()
        .bytes
    };
    let format = crate::catalog::listings::MAX_LISTING_FORMAT;
    let staged = manifest(2, format);
    files.insert(MANIFEST_TARGET.into(), staged.clone());
    let report = inspect_definition_publication_bytes(&files).unwrap();
    let identity = report.listing_manifest.unwrap();
    assert_eq!(identity.target, MANIFEST_TARGET);
    assert_eq!(identity.revision, 2);
    assert_eq!(identity.sha256, hash(&staged));
    assert!(identity.object_count > 0);
    assert!(
        report
            .files
            .iter()
            .any(|file| file.target == MANIFEST_TARGET)
    );

    // Not above compact (revision 1), a newer listing format, or non-canonical.
    for refused in [manifest(1, format), manifest(2, format + 1), {
        let mut padded = staged.clone();
        padded.push(b' ');
        padded
    }] {
        files.insert(MANIFEST_TARGET.into(), refused);
        assert!(inspect_definition_publication_bytes(&files).is_err());
    }
    // Every compact withdrawal must stay withdrawn in the manifest.
    let withdrawn_compact = {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use flate2::{Compression, write::GzEncoder};
        use std::io::Write as _;
        let (decoded, _) =
            portcove_listing_carrier::decode(&files[portcove_listing_carrier::COMPACT_TARGET])
                .unwrap();
        let mut document: Value = serde_json::from_slice(&decoded).unwrap();
        document["withdrawn_ids"] = json!(["withdrawn-row"]);
        // Above legacy's revision, so only the manifest rule decides.
        document["revision"] = json!(2);
        let bytes = serde_json::to_vec(&document).unwrap();
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&bytes).unwrap();
        serde_json::to_vec(&json!({
            "carrier": portcove_listing_carrier::COMPACT_CARRIER,
            "decoded_bytes": bytes.len(),
            "decoded_sha256": hash(&bytes),
            "gzip_base64": STANDARD.encode(encoder.finish().unwrap()),
        }))
        .unwrap()
    };
    let compact = files
        .insert(
            portcove_listing_carrier::COMPACT_TARGET.into(),
            withdrawn_compact,
        )
        .unwrap();
    let above = |withdrawn: &[String]| {
        encode_manifest(
            &ManifestInput {
                listing_revision: 3,
                listing_format: format,
                issued_at: 1,
                withdrawn_ids: withdrawn,
                listings: &rows,
            },
            None,
        )
        .unwrap()
        .bytes
    };
    // Control: a manifest that keeps the compact withdrawal is accepted.
    files.insert(MANIFEST_TARGET.into(), above(&["withdrawn-row".to_owned()]));
    inspect_definition_publication_bytes(&files).unwrap();
    // The same manifest without it is refused by the withdrawal rule alone.
    files.insert(MANIFEST_TARGET.into(), above(&[]));
    assert!(inspect_definition_publication_bytes(&files).is_err());
    files.insert(portcove_listing_carrier::COMPACT_TARGET.into(), compact);
    // Never without compact.
    files.insert(MANIFEST_TARGET.into(), staged);
    files.remove(portcove_listing_carrier::COMPACT_TARGET);
    assert!(inspect_definition_publication_bytes(&files).is_err());
}

/// A manifest above the 65,536-byte bound of other policy targets is read
/// under its own bound when inspection walks a staged directory (#9700).
#[test]
fn directory_inspection_reads_a_manifest_above_the_policy_bound() {
    use portcove_listing_carrier::manifest::{MANIFEST_TARGET, ManifestInput, encode_manifest};
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::from([(
        INDEX.into(),
        br#"{"index_schema":1,"definitions":[],"contents":[]}"#.to_vec(),
    )]);
    files.insert(
        portcove_listing_carrier::LEGACY_TARGET.into(),
        include_bytes!("testdata/listing-observation-delivery.generated.json").to_vec(),
    );
    files.insert(
        portcove_listing_carrier::COMPACT_TARGET.into(),
        include_bytes!("testdata/compact-listing-delivery.generated.json").to_vec(),
    );
    let withdrawn: Vec<String> = (0..8_000).map(|n| format!("withdrawn-{n:05}")).collect();
    let manifest = encode_manifest(
        &ManifestInput {
            listing_revision: 2,
            listing_format: crate::catalog::listings::MAX_LISTING_FORMAT,
            issued_at: 1,
            withdrawn_ids: &withdrawn,
            listings: &[json!({"id": "manifest-row", "name": "Manifest row"})],
        },
        None,
    )
    .unwrap()
    .bytes;
    assert!(manifest.len() > 65_536, "{}", manifest.len());
    files.insert(MANIFEST_TARGET.into(), manifest.clone());
    let root = tempfile::tempdir().unwrap();
    for (target, bytes) in &files {
        let path = root.path().join(target);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let report = inspect_definition_publication(root.path()).unwrap();
    let identity = report.listing_manifest.unwrap();
    assert_eq!(identity.sha256, hash(&manifest));
    assert_eq!(identity.withdrawn_count, 8_000);
}
