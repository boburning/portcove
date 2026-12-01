use ed25519_dalek::{Signer, SigningKey};

use super::*;
use crate::{Catalog, CatalogOrigin, ErrorCode, SignedCatalogEnvelope, SignedCatalogPayload};

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

fn fixture(sequence: i64, now: i64) -> SignedCatalogPayload {
    let mut catalog = Catalog::embedded().unwrap().document().clone();
    for port in &mut catalog.ports {
        if port
            .game_settings
            .as_ref()
            .is_some_and(crate::GameSettingsContract::package_only)
        {
            port.game_settings = None;
        }
        port.release.reviewed_package_choices_v2 = None;
        port.mod_provider_bindings = None;
        port.mod_loader = None;
        port.mod_sources.clear();
        port.windows_shipwright_persistence = false;
        port.windows_tracked_handoff = false;
        for pattern in &mut port.persistent_file_patterns {
            pattern.allow_empty_middle = false;
        }
    }
    catalog.ports[0].summary = format!("Synthetic signed metadata {sequence}");
    SignedCatalogPayload {
        sequence,
        issued_at: now - 60,
        expires_at: now + 3600,
        catalog,
    }
}

fn sign(payload: &SignedCatalogPayload) -> Vec<u8> {
    let key = signing_key();
    let key_id = signed_catalog::digest(key.verifying_key().as_bytes());
    let payload = serde_json::to_string(payload).unwrap();
    let signature = key.sign(&signed_catalog::signing_message(&key_id, &payload));
    serde_json::to_vec(&SignedCatalogEnvelope {
        format_version: 1,
        key_id,
        payload,
        signature: hex::encode(signature.to_bytes()),
    })
    .unwrap()
}

fn trusted(library: &Library) {
    library
        .trust_catalog_key(&hex::encode(signing_key().verifying_key().as_bytes()))
        .unwrap();
}

fn append_exact_qualification(payload: &mut SignedCatalogPayload) -> crate::SourceEvidence {
    let source_catalog = payload.catalog.source_catalog.as_mut().unwrap();
    let contract_index = source_catalog
        .contracts
        .iter()
        .position(|contract| !contract.supported_variant_ids.is_empty())
        .unwrap();
    let contract = source_catalog.contracts[contract_index].clone();
    let variant_id = contract.supported_variant_ids[0].clone();
    let representation_id = source_catalog
        .identities
        .iter()
        .find(|profile| profile.id == contract.profile_id)
        .unwrap()
        .variants
        .iter()
        .find(|variant| variant.id == variant_id)
        .unwrap()
        .representations[0]
        .id
        .clone();
    let artifact = "d".repeat(64);
    source_catalog.contracts[contract_index].applicability.push(
        crate::SourceContractApplicability {
            upstream_ref: "qualification-fixture-v1".into(),
            artifact_sha256: Some(artifact.clone()),
        },
    );
    let platform = payload
        .catalog
        .ports
        .iter()
        .find(|port| port.id == contract.port_id)
        .unwrap()
        .platforms[0];
    let qualification_evidence_id = "signed-qualification-fixture";
    let qualification_ref = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    source_catalog.evidence.push(crate::CatalogEvidence {
        id: qualification_evidence_id.into(),
        role: crate::CatalogEvidenceRole::PortcoveQualification,
        authority: "Portcove".into(),
        authority_ref: qualification_ref.into(),
        reviewed_at: "2026-09-05".into(),
        claim: "Records the exact isolated signed-catalog fixture".into(),
        immutable_url: format!(
            "https://github.com/boburning/portcove/blob/{qualification_ref}/qualification.json"
        ),
        live_url: None,
    });
    let record = crate::SourceEvidence {
        scope: crate::SourceEvidenceScope {
            port_id: contract.port_id,
            platform,
            artifact_sha256: Some(artifact),
            upstream_ref: Some("qualification-fixture-v1".into()),
            contract_id: Some(contract.id),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: contract.profile_id,
                    variant_id,
                    representation_id,
                },
            },
            check_version: Some("qualification-check-v1".into()),
        },
        kind: crate::SourceEvidenceKind::AutomatedLifecycle,
        outcome: crate::SourceEvidenceOutcome::Passed,
        observed_at: 1_799_999_900,
        portcove_version: Some("0.1.0-alpha.1".into()),
        portcove_commit: Some("a".repeat(40)),
        method: "isolated signed-catalog fixture".into(),
        evidence_ids: vec![qualification_evidence_id.into()],
        setup_coverage: Vec::new(),
        failure_dimension: None,
    };
    source_catalog.qualification.push(record.clone());
    record
}

fn write_candidate(root: &std::path::Path, sequence: i64) -> CatalogUpdateSource {
    let path = root.join(format!("catalog-{sequence}.json"));
    std::fs::write(&path, sign(&fixture(sequence, Library::now()))).unwrap();
    CatalogUpdateSource::File(path)
}

async fn publish(service: &PortcoveService, source: &CatalogUpdateSource) -> CatalogStatus {
    let plan = service.plan_catalog_update(source).await.unwrap();
    service
        .apply_catalog_update(source, &plan.plan_sha256, |_| {})
        .await
        .unwrap()
}

pub(crate) async fn publish_source_qualification(
    library: &Library,
    root: &std::path::Path,
) -> crate::SourceEvidence {
    let baseline = Catalog::embedded().unwrap();
    let mut payload = fixture(1, Library::now());
    payload.catalog.ports[0]
        .summary
        .clone_from(&baseline.ports()[0].summary);
    let qualification = append_exact_qualification(&mut payload);
    let path = root.join("additional-source-qualification.json");
    std::fs::write(&path, sign(&payload)).unwrap();
    trusted(library);
    publish(
        &PortcoveService::new(library.clone()).unwrap(),
        &CatalogUpdateSource::File(path),
    )
    .await;
    qualification
}

#[tokio::test]
async fn refused_artwork_only_commit_reopens_prior_mapping_and_local_choice_then_retries() {
    let started = std::time::Instant::now();
    eprintln!("artwork catalog recovery: start");
    let root = tempfile::tempdir().unwrap();
    let library_root = root.path().join("library");
    let library = Library::open(&library_root).unwrap();
    trusted(&library);
    let initial = fixture(1, Library::now());
    let port_id = initial.catalog.ports[0].id.clone();
    let initial_artwork = initial.catalog.ports[0]
        .presentation
        .as_ref()
        .unwrap()
        .artwork
        .clone()
        .unwrap();
    let first_path = root.path().join("first.json");
    std::fs::write(&first_path, sign(&initial)).unwrap();
    publish(
        &PortcoveService::new(library.clone()).unwrap(),
        &CatalogUpdateSource::File(first_path),
    )
    .await;

    eprintln!(
        "artwork catalog recovery: initial catalog committed after {:?}",
        started.elapsed()
    );
    let service = PortcoveService::new(library.clone()).unwrap();
    let image_path = root.path().join("owned-local-choice.png");
    image::RgbImage::from_pixel(12, 24, image::Rgb([24_u8, 80, 160]))
        .save(&image_path)
        .unwrap();
    let original = std::fs::read(&image_path).unwrap();
    let imported = service
        .import_artwork(&port_id, crate::ArtworkSlot::Cover, &image_path, 0)
        .unwrap();
    eprintln!(
        "artwork catalog recovery: local choice imported after {:?}",
        started.elapsed()
    );
    let mut correction = initial.clone();
    correction.sequence = 2;
    let artwork = correction.catalog.ports[0]
        .presentation
        .as_mut()
        .unwrap()
        .artwork
        .as_mut()
        .unwrap();
    artwork.image_id = "portcovetestcorrected".into();
    artwork.image_sha256 = "a".repeat(64);
    // The declaration delta is artwork only; sequence/time are envelope concerns.
    let mut without_correction = correction.catalog.clone();
    without_correction.ports[0]
        .presentation
        .as_mut()
        .unwrap()
        .artwork = Some(initial_artwork.clone());
    assert_eq!(
        serde_json::to_value(&without_correction).unwrap(),
        serde_json::to_value(&initial.catalog).unwrap()
    );
    let corrected_artwork = correction.catalog.ports[0]
        .presentation
        .as_ref()
        .unwrap()
        .artwork
        .clone()
        .unwrap();
    let path = root.path().join("artwork-correction.json");
    std::fs::write(&path, sign(&correction)).unwrap();
    let source = CatalogUpdateSource::File(path);
    let plan = service.plan_catalog_update(&source).await.unwrap();
    library.connection().unwrap().execute_batch("CREATE TRIGGER reject_artwork_commit BEFORE UPDATE OF status ON activity_history WHEN NEW.status='succeeded' BEGIN SELECT RAISE(ABORT,'owned artwork commit refusal'); END;").unwrap();
    assert!(
        service
            .apply_catalog_update(&source, &plan.plan_sha256, |_| {})
            .await
            .is_err()
    );
    eprintln!(
        "artwork catalog recovery: commit refusal observed after {:?}",
        started.elapsed()
    );
    drop(service);
    drop(library);

    let library = Library::open(&library_root).unwrap();
    let service = PortcoveService::new_read_only(library.clone()).unwrap();
    assert_eq!(library.catalog_status().unwrap().highest_sequence, 1);
    assert_eq!(
        service
            .catalog()
            .port(&port_id)
            .unwrap()
            .presentation
            .as_ref()
            .unwrap()
            .artwork,
        Some(initial_artwork)
    );
    let retained = service
        .artwork(&port_id, crate::ArtworkSlot::Cover)
        .unwrap();
    assert_eq!(retained.choice, imported.choice);
    assert_eq!(retained.selection, imported.selection);
    assert_eq!(
        std::fs::read(
            crate::artwork::original_path(&library, imported.choice.asset_sha256.as_ref().unwrap())
                .unwrap()
        )
        .unwrap(),
        original
    );
    assert!(
        library
            .activities(20)
            .unwrap()
            .iter()
            .all(|row| row.status != ActivityStatus::Running)
    );
    library
        .connection()
        .unwrap()
        .execute_batch("DROP TRIGGER reject_artwork_commit")
        .unwrap();
    eprintln!(
        "artwork catalog recovery: prior state verified after {:?}",
        started.elapsed()
    );
    publish(&service, &source).await;
    drop(service);
    drop(library);

    eprintln!(
        "artwork catalog recovery: retry published after {:?}",
        started.elapsed()
    );
    let service = PortcoveService::new_read_only(Library::open(&library_root).unwrap()).unwrap();
    assert_eq!(
        service.library().catalog_status().unwrap().highest_sequence,
        2
    );
    assert_eq!(
        service
            .catalog()
            .port(&port_id)
            .unwrap()
            .presentation
            .as_ref()
            .unwrap()
            .artwork,
        Some(corrected_artwork)
    );
    let retained = service
        .artwork(&port_id, crate::ArtworkSlot::Cover)
        .unwrap();
    assert_eq!(retained.choice, imported.choice);
    assert_eq!(retained.selection, imported.selection);
    assert_eq!(
        std::fs::read(
            crate::artwork::original_path(
                service.library(),
                imported.choice.asset_sha256.as_ref().unwrap()
            )
            .unwrap()
        )
        .unwrap(),
        original
    );
}

#[tokio::test]
async fn review_names_changed_ports_from_the_verified_candidate() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library).unwrap();
    let mut candidate = fixture(1, Library::now());
    let port = &mut candidate.catalog.ports[0];
    let id = port.id.clone();
    port.name = "Renamed candidate port".into();
    let source = CatalogUpdateSource::File(root.path().join("renamed-catalog.json"));
    if let CatalogUpdateSource::File(path) = &source {
        std::fs::write(path, sign(&candidate)).unwrap();
    }

    let plan = service.plan_catalog_update(&source).await.unwrap();
    assert_eq!(plan.changed_ports.len(), 1);
    assert_eq!(plan.changed_port_ids, vec![id.clone()]);
    assert_eq!(plan.changed_ports[0].id, id);
    assert_eq!(plan.changed_ports[0].name, "Renamed candidate port");
}

#[test]
fn signatures_reject_untrusted_tampered_weak_and_invalid_documents() {
    let now = 1_800_000_000;
    let key = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let keys = [key.clone()];
    let valid = sign(&fixture(1, now));
    assert!(signed_catalog::verify(&valid, &keys, now).is_ok());
    assert!(signed_catalog::verify(&valid, &[], now).is_err());
    assert!(crate::CatalogTrustKey::from_public_key(&"00".repeat(32)).is_err());
    let mut envelope: SignedCatalogEnvelope = serde_json::from_slice(&valid).unwrap();
    envelope.payload.push(' ');
    assert!(signed_catalog::verify(&serde_json::to_vec(&envelope).unwrap(), &keys, now).is_err());
    envelope = serde_json::from_slice(&valid).unwrap();
    envelope.format_version = 2;
    assert!(signed_catalog::verify(&serde_json::to_vec(&envelope).unwrap(), &keys, now).is_err());
    envelope.format_version = 1;
    envelope.signature = "00".repeat(64);
    assert!(signed_catalog::verify(&serde_json::to_vec(&envelope).unwrap(), &keys, now).is_err());
    let mut wrong_key = key;
    wrong_key.public_key = hex::encode(SigningKey::from_bytes(&[8; 32]).verifying_key().as_bytes());
    assert!(signed_catalog::verify(&valid, &[wrong_key], now).is_err());
    for change in [0, 1, 2, 3, 4, 5, 6] {
        let mut payload = fixture(1, now);
        match change {
            0 => payload.expires_at = now,
            1 => payload.issued_at = now + 1,
            2 => payload.sequence = 0,
            3 => payload.catalog.schema_version = 4,
            4 => payload.catalog.source_profiles[0].accepted_sha256.clear(),
            5 => payload.catalog.ports[0]
                .persistent_paths
                .push("new-save-owner".into()),
            _ => {
                payload.catalog.ports.pop();
            }
        }
        // The first embedded profile may use SHA-1 only; force an actual identity change.
        if change == 4 {
            payload.catalog.source_profiles[0]
                .accepted_sha1
                .push("00".repeat(20));
        }
        assert!(
            signed_catalog::verify(&sign(&payload), &keys, now).is_err(),
            "case {change}"
        );
    }
    assert!(signed_catalog::verify(&vec![b' '; MAX_CATALOG_BYTES + 1], &keys, now).is_err());
}

#[test]
fn concurrent_reviewed_updates_have_one_atomic_winner() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let mut workers = Vec::new();
    for sequence in [1, 2] {
        let service = PortcoveService::new(library.clone()).unwrap();
        let source = write_candidate(root.path(), sequence);
        let reviewed = runtime
            .block_on(service.plan_catalog_update(&source))
            .unwrap();
        let barrier = barrier.clone();
        workers.push(std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            barrier.wait();
            runtime
                .block_on(service.apply_catalog_update(&source, &reviewed.plan_sha256, |_| {}))
                .is_ok()
        }));
    }
    let successes = workers
        .into_iter()
        .filter_map(|worker| worker.join().unwrap().then_some(()))
        .count();
    assert_eq!(successes, 1);
    let ledger = library.activities(10).unwrap();
    assert_eq!(
        ledger
            .iter()
            .filter(|row| row.status == ActivityStatus::Succeeded)
            .count(),
        1
    );
    assert_eq!(
        ledger
            .iter()
            .filter(|row| row.status == ActivityStatus::Failed)
            .count(),
        1
    );
    let status = library.catalog_status().unwrap();
    assert_eq!(status.provenance.sequence, Some(status.highest_sequence));
}

#[test]
fn signed_runtime_updates_can_change_artifacts_but_not_execution_or_mutable_ownership() {
    let now = 1_800_000_000;
    let key = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let mut payload = fixture(1, now);
    let index = payload
        .catalog
        .ports
        .iter()
        .position(|port| port.id == "severed-chains")
        .unwrap();
    for runtime in payload.catalog.ports[index].bundled_runtime.values_mut() {
        runtime.asset.sha256 = "a".repeat(64);
        runtime.asset.url = "https://example.invalid/next-runtime.zip".into();
        runtime.archive_root = "next-runtime".into();
    }
    assert!(signed_catalog::verify(&sign(&payload), std::slice::from_ref(&key), now).is_ok());
    for case in 0..5 {
        let mut changed = payload.clone();
        let port = &mut changed.catalog.ports[index];
        match case {
            0 => {
                port.bundled_runtime
                    .values_mut()
                    .next()
                    .unwrap()
                    .target_directory = "different-root".into()
            }
            1 => {
                port.bundled_runtime.values_mut().next().unwrap().executable =
                    "different-executable".into()
            }
            2 => port.persistent_paths.push("jdk25".into()),
            3 => port
                .persistent_file_patterns
                .push(crate::PersistentFilePattern {
                    prefix: "profile_".into(),
                    suffix: ".sav".into(),
                    allow_empty_middle: false,
                }),
            _ => port.bundled_runtime.clear(),
        }
        assert!(
            signed_catalog::verify(&sign(&changed), std::slice::from_ref(&key), now).is_err(),
            "case {case}"
        );
    }
}

#[test]
fn signed_format_one_allows_presentation_and_additive_artifact_qualification() {
    let now = 1_800_000_000;
    let key = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let mut payload = fixture(1, now);
    let record = append_exact_qualification(&mut payload);
    assert!(signed_catalog::verify(&sign(&payload), std::slice::from_ref(&key), now).is_ok());

    let mut presented = fixture(1, now);
    presented.catalog.ports[0]
        .presentation
        .as_mut()
        .unwrap()
        .installation_method = crate::InstallationMethod::GeneratedGameData;
    assert!(signed_catalog::verify(&sign(&presented), std::slice::from_ref(&key), now).is_ok());

    let mut unreferenced = payload.clone();
    unreferenced
        .catalog
        .source_catalog
        .as_mut()
        .unwrap()
        .qualification
        .clear();
    assert!(signed_catalog::verify(&sign(&unreferenced), std::slice::from_ref(&key), now).is_err());

    let mut changed_legacy = fixture(1, now);
    let port = changed_legacy
        .catalog
        .ports
        .iter_mut()
        .find(|port| port.id == record.scope.port_id)
        .unwrap();
    if port
        .automated_tested_platforms
        .contains(&record.scope.platform)
    {
        port.automated_tested_platforms
            .retain(|platform| *platform != record.scope.platform);
        port.manually_validated_platforms
            .retain(|platform| *platform != record.scope.platform);
    } else {
        port.automated_tested_platforms.push(record.scope.platform);
    }
    assert!(
        signed_catalog::verify(&sign(&changed_legacy), std::slice::from_ref(&key), now).is_err()
    );

    let mut baseline = fixture(1, now).catalog.source_catalog.unwrap();
    let mut document = fixture(1, now);
    append_exact_qualification(&mut document);
    let with_record = document.catalog.source_catalog.unwrap();
    baseline.contracts = with_record.contracts.clone();
    baseline.qualification = with_record.qualification.clone();
    let mut removed = baseline.clone();
    removed.qualification.clear();
    assert!(
        signed_catalog::validate_source_update_contract(Some(&removed), Some(&baseline)).is_err()
    );
    let mut removed_binding = baseline.clone();
    removed_binding
        .contracts
        .iter_mut()
        .find(|contract| contract.id == record.scope.contract_id.as_deref().unwrap())
        .unwrap()
        .applicability
        .clear();
    assert!(
        signed_catalog::validate_source_update_contract(Some(&removed_binding), Some(&baseline))
            .is_err()
    );
}

#[test]
fn signed_format_one_freezes_source_meaning_and_identity_evidence() {
    let now = 1_800_000_000;
    let key = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    for case in 0..6 {
        let mut payload = fixture(1, now);
        let source = payload.catalog.source_catalog.as_mut().unwrap();
        match case {
            0 => source.identities[0].id.push_str("-reused"),
            1 => source.identities[0].variants[0].id.push_str("-changed"),
            2 => source.identities[0].variants[0].representations[0]
                .id
                .push_str("-changed"),
            3 => {
                source.contracts[0].admission_mode = match source.contracts[0].admission_mode {
                    crate::CatalogAdmissionMode::Enforced => {
                        crate::CatalogAdmissionMode::Informational
                    }
                    crate::CatalogAdmissionMode::Informational => {
                        crate::CatalogAdmissionMode::Enforced
                    }
                }
            }
            4 => source.evidence[0].claim.push_str(" changed"),
            _ => source.contracts[0].aliases.push("new-meaning".into()),
        }
        assert!(
            signed_catalog::verify(&sign(&payload), std::slice::from_ref(&key), now).is_err(),
            "case {case}"
        );
    }
}

#[tokio::test]
async fn publication_is_offline_snapshot_bound_and_replay_protected() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    assert_eq!(
        library.catalog_status().unwrap().provenance.origin,
        CatalogOrigin::Embedded
    );
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    let first = write_candidate(root.path(), 1);
    let original_catalog = service.catalog().document().ports[0].summary.clone();
    let one = publish(&service, &first).await;
    assert_eq!(one.provenance.sequence, Some(1));
    assert_eq!(
        service.catalog().document().ports[0].summary,
        original_catalog,
        "commands retain their initial snapshot"
    );
    let fresh = PortcoveService::new(library.clone()).unwrap();
    assert_eq!(
        fresh.catalog().document().ports[0].summary,
        "Synthetic signed metadata 1"
    );
    assert_eq!(fresh.doctor().unwrap().catalog_provenance.sequence, Some(1));
    assert_eq!(
        fresh.plan_catalog_update(&first).await.unwrap_err().code,
        ErrorCode::Verification
    );
}

#[tokio::test]
async fn rollback_keeps_the_replay_floor() {
    let started = std::time::Instant::now();
    eprintln!("catalog rollback: fixture begin {:?}", started.elapsed());
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    eprintln!(
        "catalog rollback: first publication {:?}",
        started.elapsed()
    );
    publish(&service, &write_candidate(root.path(), 1)).await;
    // Snapshot refresh belongs to publication_is_offline_snapshot_bound_and_replay_protected.
    // This case tests two publications and rollback on the same durable library.
    eprintln!(
        "catalog rollback: second publication {:?}",
        started.elapsed()
    );
    let second = write_candidate(root.path(), 2);
    let two = publish(&service, &second).await;
    assert!(two.can_rollback);
    eprintln!("catalog rollback: roll back {:?}", started.elapsed());
    let rollback = library.rollback_catalog(&two.state_sha256).unwrap();
    assert_eq!(rollback.highest_sequence, 2);
    assert_eq!(rollback.provenance.sequence, Some(1));
    assert!(!rollback.can_rollback);
    eprintln!("catalog rollback: reject replay {:?}", started.elapsed());
    assert!(service.plan_catalog_update(&second).await.is_err());
    assert!(
        library
            .activities(20)
            .unwrap()
            .iter()
            .all(|entry| entry.status == ActivityStatus::Succeeded)
    );
    eprintln!(
        "catalog rollback: assertions complete {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn cache_selection_keeps_the_replay_floor() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    publish(&service, &write_candidate(root.path(), 1)).await;
    // Model the durable replay floor after rollback. The public two-publication
    // rollback path is exercised separately; cache selection must not lower it.
    library
        .connection()
        .unwrap()
        .execute(
            "UPDATE catalog_state SET highest_sequence=2 WHERE singleton=1",
            [],
        )
        .unwrap();
    let rolled_back = library.catalog_status().unwrap();
    let embedded = library
        .use_embedded_catalog(&rolled_back.state_sha256)
        .unwrap();
    assert_eq!(embedded.provenance.origin, CatalogOrigin::Embedded);
    assert_eq!(embedded.highest_sequence, 2);
    let resumed = library.use_cached_catalog(&embedded.state_sha256).unwrap();
    assert_eq!(resumed.provenance.sequence, Some(1));
    assert_eq!(resumed.highest_sequence, 2);
    assert!(
        library
            .activities(20)
            .unwrap()
            .iter()
            .all(|entry| entry.status == ActivityStatus::Succeeded)
    );
}

#[tokio::test]
async fn corruption_and_expiry_fall_back_without_trusting_bad_metadata() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    publish(&service, &write_candidate(root.path(), 1)).await;
    publish(&service, &write_candidate(root.path(), 2)).await;
    let mut corrupt: SignedCatalogEnvelope =
        serde_json::from_slice(&sign(&fixture(2, Library::now()))).unwrap();
    corrupt.signature = "00".repeat(64);
    library
        .connection()
        .unwrap()
        .execute(
            "UPDATE catalog_state SET active=?1",
            [serde_json::to_vec(&corrupt).unwrap()],
        )
        .unwrap();
    signed_catalog::reset_verify_invocations();
    let fallback = library.catalog_status().unwrap();
    assert_eq!(signed_catalog::verify_invocations(), 2);
    assert_eq!(fallback.provenance.origin, CatalogOrigin::SignedPrevious);
    assert_eq!(fallback.provenance.sequence, Some(1));
    assert_eq!(
        fallback.provenance.fallback_codes,
        vec![crate::CatalogFallbackCode::SignatureInvalid]
    );
    let repeated = library.catalog_status().unwrap();
    assert_eq!(signed_catalog::verify_invocations(), 4);
    assert_eq!(repeated, fallback);
    let now = Library::now();
    let state = CatalogState::read(&library.connection().unwrap()).unwrap();
    signed_catalog::reset_verify_invocations();
    let expired = state.status(now + 7200).unwrap();
    assert_eq!(signed_catalog::verify_invocations(), 2);
    assert_eq!(expired.provenance.origin, CatalogOrigin::Embedded);
    assert_eq!(
        expired.provenance.fallback_codes,
        vec![
            crate::CatalogFallbackCode::SignatureInvalid,
            crate::CatalogFallbackCode::InvalidValidity,
        ]
    );
    assert!(!expired.can_use_cached);
    assert!(!expired.can_rollback);
}

#[tokio::test]
async fn catalog_status_verifies_each_cached_candidate_once_per_snapshot() {
    let observed_at = std::time::Instant::now();
    let phase = |label: &str| {
        eprintln!(
            "cached candidate snapshot phase={label} elapsed={:?}",
            observed_at.elapsed()
        );
    };
    phase("fixture begin");
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    phase("fixture complete; first publication begin");
    publish(&service, &write_candidate(root.path(), 1)).await;
    phase("first publication complete; second publication begin");
    publish(&service, &write_candidate(root.path(), 2)).await;
    phase("second publication complete");

    signed_catalog::reset_verify_invocations();
    phase("active snapshot begin");
    let current = library.catalog_status().unwrap();
    phase("active snapshot complete");
    assert_eq!(signed_catalog::verify_invocations(), 2);
    assert_eq!(current.provenance.origin, CatalogOrigin::SignedActive);
    assert_eq!(current.provenance.sequence, Some(2));
    assert!(current.can_use_cached);
    assert!(current.can_rollback);

    library
        .connection()
        .unwrap()
        .execute(
            "UPDATE catalog_state SET highest_sequence=1 WHERE singleton=1",
            [],
        )
        .unwrap();
    signed_catalog::reset_verify_invocations();
    phase("replay-floor snapshot begin");
    let replay_bounded = library.catalog_status().unwrap();
    phase("replay-floor snapshot complete");
    assert_eq!(signed_catalog::verify_invocations(), 2);
    assert_eq!(
        replay_bounded.provenance.origin,
        CatalogOrigin::SignedPrevious
    );
    assert_eq!(replay_bounded.provenance.sequence, Some(1));
    assert_eq!(
        replay_bounded.provenance.fallback_reasons,
        vec!["cached catalog exceeds the recorded replay floor"]
    );
    phase("assertions complete");
}

#[test]
fn catalog_status_does_not_verify_absent_cached_candidates() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();

    signed_catalog::reset_verify_invocations();
    let status = library.catalog_status().unwrap();

    assert_eq!(signed_catalog::verify_invocations(), 0);
    assert_eq!(status.provenance.origin, CatalogOrigin::Embedded);
    assert!(!status.can_use_cached);
    assert!(!status.can_rollback);
}

#[tokio::test]
async fn revoked_catalog_keys_preserve_the_replay_floor() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    let next = publish(&service, &write_candidate(root.path(), 3)).await;
    let revoked = library
        .revoke_catalog_key(&next.trusted_keys[0].key_id, &next.state_sha256)
        .unwrap();
    assert_eq!(revoked.provenance.origin, CatalogOrigin::Embedded);
    assert_eq!(revoked.highest_sequence, 3);
    trusted(&library);
    assert!(
        service
            .plan_catalog_update(&write_candidate(root.path(), 3))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn stale_review_cancel_and_failed_commit_never_activate_a_candidate() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    let source = write_candidate(root.path(), 1);
    let plan = service.plan_catalog_update(&source).await.unwrap();
    library
        .trust_catalog_key(&hex::encode(
            SigningKey::from_bytes(&[9; 32]).verifying_key().as_bytes(),
        ))
        .unwrap();
    assert_eq!(
        service
            .apply_catalog_update(&source, &plan.plan_sha256, |_| {})
            .await
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    let plan = service.plan_catalog_update(&source).await.unwrap();
    let cancelled = service
        .apply_catalog_update(&source, &plan.plan_sha256, |event| {
            if matches!(event.event, crate::OperationEventKind::Started) {
                assert!(service.request_cancellation(&event.operation_id).is_ok());
            }
        })
        .await
        .unwrap_err();
    assert_eq!(cancelled.code, ErrorCode::Cancelled);
    assert!(
        library
            .activities(10)
            .unwrap()
            .iter()
            .any(|row| row.status == ActivityStatus::Cancelled)
    );
    library.connection().unwrap().execute_batch("CREATE TRIGGER reject_catalog_commit BEFORE UPDATE OF status ON activity_history WHEN NEW.status='succeeded' BEGIN SELECT RAISE(ABORT,'synthetic disk failure'); END;").unwrap();
    assert!(
        service
            .apply_catalog_update(&source, &plan.plan_sha256, |_| {})
            .await
            .is_err()
    );
    let status = library.catalog_status().unwrap();
    assert_eq!(status.highest_sequence, 0);
    assert_eq!(status.provenance.origin, CatalogOrigin::Embedded);
    assert!(
        library
            .activities(20)
            .unwrap()
            .iter()
            .all(|row| row.status != ActivityStatus::Running)
    );
}

#[tokio::test]
async fn candidate_changes_and_insecure_delivery_fail_before_publication() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    let source = write_candidate(root.path(), 1);
    let plan = service.plan_catalog_update(&source).await.unwrap();
    let CatalogUpdateSource::File(path) = &source else {
        panic!()
    };
    std::fs::write(path, sign(&fixture(2, Library::now()))).unwrap();
    assert_eq!(
        service
            .apply_catalog_update(&source, &plan.plan_sha256, |_| {})
            .await
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    for url in [
        "http://127.0.0.1/catalog",
        "https://user:secret@example.com/catalog",
        "https://example.com/catalog#fragment",
    ] {
        let error = service
            .plan_catalog_update(&CatalogUpdateSource::Https(url.into()))
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Usage);
        assert!(!error.message.contains("secret"));
    }
    let file = std::fs::File::create(path).unwrap();
    file.set_len((MAX_CATALOG_BYTES + 1) as u64).unwrap();
    assert!(service.plan_catalog_update(&source).await.is_err());
    assert_eq!(library.catalog_status().unwrap().highest_sequence, 0);
}

#[test]
fn format_one_growth_at_the_exact_envelope_bound_preserves_verification_and_refuses_overflow() {
    let now = 1_800_000_000;
    let original = fixture(1, now);
    let mut envelope: SignedCatalogEnvelope = serde_json::from_slice(&sign(&original)).unwrap();
    let padding = MAX_CATALOG_BYTES - serde_json::to_vec(&envelope).unwrap().len();
    envelope.payload.push_str(&" ".repeat(padding));
    let key = signing_key();
    envelope.signature = hex::encode(
        key.sign(&signed_catalog::signing_message(
            &envelope.key_id,
            &envelope.payload,
        ))
        .to_bytes(),
    );
    let bytes = serde_json::to_vec(&envelope).unwrap();
    assert_eq!(bytes.len(), MAX_CATALOG_BYTES);
    let trust =
        crate::CatalogTrustKey::from_public_key(&hex::encode(key.verifying_key().as_bytes()))
            .unwrap();
    let verified = signed_catalog::verify(&bytes, std::slice::from_ref(&trust), now).unwrap();
    assert_eq!(verified.payload.sequence, original.sequence);
    assert_eq!(verified.payload.expires_at, original.expires_at);
    assert_eq!(verified.catalog.ports().len(), original.catalog.ports.len());
    assert_eq!(verified.envelope.payload, envelope.payload);
    envelope.payload.push(' ');
    let overflow = serde_json::to_vec(&envelope).unwrap();
    assert_eq!(overflow.len(), MAX_CATALOG_BYTES + 1);
    assert!(signed_catalog::verify(&overflow, &[trust], now).is_err());
}

fn padded_envelope(payload: &SignedCatalogPayload, length: usize) -> Vec<u8> {
    let mut envelope: SignedCatalogEnvelope = serde_json::from_slice(&sign(payload)).unwrap();
    let padding = length - serde_json::to_vec(&envelope).unwrap().len();
    envelope.payload.push_str(&" ".repeat(padding));
    let key = signing_key();
    envelope.signature = hex::encode(
        key.sign(&signed_catalog::signing_message(
            &envelope.key_id,
            &envelope.payload,
        ))
        .to_bytes(),
    );
    let bytes = serde_json::to_vec(&envelope).unwrap();
    assert_eq!(bytes.len(), length);
    bytes
}

#[tokio::test]
async fn catalog_above_the_legacy_bound_is_applied_stored_and_refused_only_past_the_new_bound() {
    use signed_catalog::LEGACY_MAX_CATALOG_BYTES;
    let root = tempfile::tempdir().unwrap();
    let library = Library::open(root.path().join("library")).unwrap();
    trusted(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    let larger = root.path().join("larger.json");
    let mut payload = fixture(1, Library::now());
    append_exact_qualification(&mut payload);
    let evidence = payload
        .catalog
        .source_catalog
        .as_mut()
        .unwrap()
        .evidence
        .last_mut()
        .unwrap();
    evidence
        .claim
        .push_str(&" Synthetic reviewed qualification evidence.".repeat(50_000));
    let bytes = sign(&payload);
    assert!(serde_json::to_vec(&payload.catalog).unwrap().len() > LEGACY_MAX_CATALOG_BYTES);
    assert!(bytes.len() > 5 * 1024 * 1024);
    std::fs::write(&larger, &bytes).unwrap();
    let status = publish(&service, &CatalogUpdateSource::File(larger)).await;
    assert_eq!(status.highest_sequence, 1);
    assert_eq!(status.provenance.sequence, Some(1));
    let stored: Vec<u8> = library
        .connection()
        .unwrap()
        .query_row("SELECT active FROM catalog_state", [], |row| row.get(0))
        .unwrap();
    assert_eq!(stored, bytes);

    payload.sequence = 2;
    let latest_path = root.path().join("latest.json");
    std::fs::write(&latest_path, sign(&payload)).unwrap();
    let latest = publish(&service, &CatalogUpdateSource::File(latest_path)).await;
    assert!(latest.can_rollback);
    let previous: Vec<u8> = library
        .connection()
        .unwrap()
        .query_row("SELECT previous FROM catalog_state", [], |row| row.get(0))
        .unwrap();
    assert_eq!(previous, bytes);
    library.rollback_catalog(&latest.state_sha256).unwrap();
    let reopened = Library::open(root.path().join("library")).unwrap();
    assert_eq!(
        reopened.catalog_status().unwrap().provenance.sequence,
        Some(1)
    );

    // Past the new bound the candidate is refused whole, before any parse or
    // selection change; nothing is truncated to fit.
    let oversized = root.path().join("oversized.json");
    let overflow = padded_envelope(&fixture(3, Library::now()), MAX_CATALOG_BYTES + 1);
    std::fs::write(&oversized, &overflow).unwrap();
    assert!(
        service
            .plan_catalog_update(&CatalogUpdateSource::File(oversized))
            .await
            .is_err()
    );
    let Err(error) = signed_catalog::verify(&overflow, &[], Library::now()) else {
        panic!("an envelope past the bound must be refused");
    };
    assert_eq!(error.message, signed_catalog::MAX_CATALOG_LIMIT_MESSAGE);
    let status = library.catalog_status().unwrap();
    assert_eq!(status.highest_sequence, 2);
    assert_eq!(status.provenance.sequence, Some(1));
}

#[test]
fn legacy_signed_catalog_cannot_supply_reviewed_package_choices() {
    let now = 1_800_000_000;
    let mut payload = fixture(1, now);
    let trust = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let trust = std::slice::from_ref(&trust);
    let embedded = Catalog::embedded().unwrap();
    let accepted = signed_catalog::verify(&sign(&payload), trust, now).unwrap();
    for port in accepted.catalog.ports() {
        assert_eq!(
            port.release.reviewed_package_choices_v2,
            embedded
                .port(&port.id)
                .unwrap()
                .release
                .reviewed_package_choices_v2,
        );
    }
    let choices = crate::ReviewedPackageChoicesV2 {
        repository_id: 51_711_866,
        prefix: "ja2-stracciatella_".into(),
        choices: [
            ("mingw64-cross".into(), "_win-mingw64-cross.zip".into()),
            ("msvc64-142".into(), "_win-msvc64-142.zip".into()),
        ]
        .into(),
    };
    let port = payload
        .catalog
        .ports
        .iter_mut()
        .find(|port| port.id == "jagged-alliance-2-ja2-stracciatella")
        .unwrap();
    port.release.reviewed_package_choices_v2 = Some(choices);
    crate::ManagedPackageVariant::validate_explicit_choices(port).unwrap();
    assert!(matches!(
        signed_catalog::verify(&sign(&payload), trust, now),
        Err(error) if error.code == ErrorCode::Verification
            && error.message.contains("cannot deliver reviewed package choices")
    ));
}

#[test]
fn legacy_signed_catalog_keeps_compiled_provider_scopes() {
    let now = 1_800_000_000;
    let mut payload = fixture(1, now);
    let key = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let trust = std::slice::from_ref(&key);
    let embedded = Catalog::embedded().unwrap();
    let verified = signed_catalog::verify(&sign(&payload), trust, now).unwrap();
    for id in ["shipwright", "zelda64-recomp"] {
        let compiled = embedded.port(id).unwrap();
        assert!(compiled.mod_provider_bindings.is_some());
        assert_eq!(
            verified.catalog.port(id).unwrap().mod_provider_bindings,
            compiled.mod_provider_bindings,
        );
    }

    // The compiled bindings are available to old readers via the fallback. The
    // legacy envelope still cannot appoint an explicit scope, even if it echoes
    // a compiled value.
    payload
        .catalog
        .ports
        .iter_mut()
        .find(|port| port.id == "shipwright")
        .unwrap()
        .mod_provider_bindings
        .clone_from(&embedded.port("shipwright").unwrap().mod_provider_bindings);
    assert!(matches!(
        signed_catalog::verify(&sign(&payload), trust, now),
        Err(error) if error.message.contains("cannot deliver mod provider bindings")
    ));
}

#[test]
fn legacy_signed_catalog_keeps_compiled_package_only_settings() {
    let now = 1_800_000_000;
    let mut payload = fixture(1, now);
    let trust = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let verified =
        signed_catalog::verify(&sign(&payload), std::slice::from_ref(&trust), now).unwrap();
    let compiled = verified
        .catalog
        .port("super-mario-world-recomp")
        .unwrap()
        .game_settings
        .clone();
    assert!(compiled.as_ref().unwrap().package_only());

    payload
        .catalog
        .ports
        .iter_mut()
        .find(|port| port.id == "super-mario-world-recomp")
        .unwrap()
        .game_settings = compiled;
    let rejected = signed_catalog::verify(&sign(&payload), &[trust], now);
    assert!(
        matches!(rejected, Err(error) if error.message.contains("cannot deliver package-only settings"))
    );
}

#[test]
fn legacy_signed_catalog_cannot_supply_shipwright_persistence() {
    let now = 1_800_000_000;
    let mut payload = fixture(1, now);
    let trust = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let verified =
        signed_catalog::verify(&sign(&payload), std::slice::from_ref(&trust), now).unwrap();
    assert!(
        verified
            .catalog
            .port("shipwright")
            .unwrap()
            .windows_shipwright_persistence
    );
    payload
        .catalog
        .ports
        .iter_mut()
        .find(|port| port.id == "shipwright")
        .unwrap()
        .windows_shipwright_persistence = true;
    let result = signed_catalog::verify(&sign(&payload), &[trust], now);
    assert!(
        matches!(result, Err(error) if error.message.contains("legacy signed catalogs cannot deliver"))
    );
}

#[test]
fn legacy_signed_catalog_cannot_supply_a_windows_tracked_handoff() {
    let now = 1_800_000_000;
    let mut payload = fixture(1, now);
    let trust = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let verified =
        signed_catalog::verify(&sign(&payload), std::slice::from_ref(&trust), now).unwrap();
    // The payload cannot carry the field; each port keeps the compiled value.
    let compiled = Catalog::embedded().unwrap();
    for port in verified.catalog.ports() {
        assert_eq!(
            port.windows_tracked_handoff,
            compiled.port(&port.id).unwrap().windows_tracked_handoff,
            "{}",
            port.id
        );
    }
    assert!(!payload.catalog.ports[0].windows_tracked_handoff);
    payload.catalog.ports[0].windows_tracked_handoff = true;
    let result = signed_catalog::verify(&sign(&payload), &[trust], now);
    assert!(matches!(
        result,
        Err(error) if error.message.contains("cannot deliver a Windows tracked handoff")
    ));
}

#[test]
fn legacy_signed_catalog_keeps_compiled_empty_middle_patterns() {
    let now = 1_800_000_000;
    let mut payload = fixture(1, now);
    let trust = crate::CatalogTrustKey::from_public_key(&hex::encode(
        signing_key().verifying_key().as_bytes(),
    ))
    .unwrap();
    let trust = std::slice::from_ref(&trust);
    let verified = signed_catalog::verify(&sign(&payload), trust, now).unwrap();
    let installed = verified.catalog.port("opentyrian-opentyrian").unwrap();
    assert!(installed.persistent_file_patterns.iter().any(|pattern| {
        pattern.prefix == "demorec." && pattern.suffix == "1" && pattern.allow_empty_middle
    }));

    let port = payload
        .catalog
        .ports
        .iter_mut()
        .find(|port| port.id == "opentyrian-opentyrian")
        .unwrap();
    port.persistent_file_patterns[0].allow_empty_middle = true;
    let result = signed_catalog::verify(&sign(&payload), trust, now);
    assert!(matches!(result, Err(error) if error.message.contains("cannot deliver empty-middle")));

    let port = payload
        .catalog
        .ports
        .iter_mut()
        .find(|port| port.id == "opentyrian-opentyrian")
        .unwrap();
    port.persistent_file_patterns[0].allow_empty_middle = false;
    port.persistent_file_patterns[0].suffix.push('0');
    assert!(signed_catalog::verify(&sign(&payload), trust, now).is_err());
}
