use std::{
    fs,
    sync::{Arc, Mutex},
};

use super::*;
use crate::{
    Catalog, Library, Platform, PortDefinition, ReleaseAsset, ReleaseChannel, ReleaseProvider,
    ResolvedRelease,
};

const PORT: &str = "star-wars-x-wing-openxw";

struct Provider(Mutex<ResolvedRelease>);

#[async_trait::async_trait]
impl ReleaseProvider for Provider {
    async fn resolve(
        &self,
        _: &PortDefinition,
        channel: ReleaseChannel,
        platform: Platform,
    ) -> Result<ResolvedRelease> {
        assert_eq!(channel, ReleaseChannel::Stable);
        assert_eq!(platform, Platform::LinuxX86_64);
        Ok(self.0.lock().unwrap().clone())
    }
}

fn release(version: &str) -> (ResolvedRelease, crate::test_http::HttpServer) {
    let mut tar = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_ustar();
    let executable = format!("#!/bin/sh\n# Inert fixture {version}\n");
    header.set_mode(0o755);
    header.set_size(executable.len() as u64);
    tar.append_data(
        &mut header,
        format!("player-{version}/OpenXW"),
        executable.as_bytes(),
    )
    .unwrap();
    for (path, mode) in [
        ("lib/libavcodec.so.62", 0o755),
        ("lib/libavformat.so.62", 0o755),
        ("lib/libavutil.so.60", 0o755),
        ("lib/libspeexdsp.so.1", 0o755),
        ("lib/libswresample.so.6", 0o755),
        ("licenses/fixture.txt", 0o644),
        ("resources/fixture.txt", 0o644),
        ("shaders/fixture.txt", 0o644),
        ("share/fixture.txt", 0o644),
    ] {
        header.set_mode(mode);
        header.set_size(1);
        tar.append_data(&mut header, format!("player-{version}/{path}"), &b"x"[..])
            .unwrap();
    }
    let payload = crate::archive::encode_xz_fixture(&tar.into_inner().unwrap());
    let asset_name = format!("openxw-{version}-linux-x86_64-release.tar.xz");
    let size = payload.len() as u64;
    let digest = crate::signed_catalog::digest(&payload);
    let mut response =
        format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n")
            .into_bytes();
    response.extend(payload);
    let (origin, _, server) = crate::test_http::serve_http_bytes(vec![response]);
    (
        ResolvedRelease {
            version: version.into(),
            channel: ReleaseChannel::Stable,
            published_at: None,
            asset: ReleaseAsset {
                url: format!("{origin}/{asset_name}"),
                name: asset_name,
                size,
                sha256: digest,
            },
            uploader_continuity: None,
        },
        server,
    )
}

#[tokio::test]
async fn native_linux_tar_xz_managed_lifecycle_preserves_declared_and_unclaimed_data() {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let (first_release, first_server) = release("1.0.0");
    let provider = Arc::new(Provider(Mutex::new(first_release.clone())));
    let mut service = PortcoveService::with_provider(library, provider.clone()).unwrap();
    let catalog = Catalog::from_json(
        &serde_json::json!({
            "schema_version": 3,
            "source_catalog": {
                "evidence": [], "identities": [], "contracts": [], "validators": []
            },
            "ports": [service.catalog.port(PORT).unwrap()]
        })
        .to_string(),
    )
    .unwrap();
    service.replace_catalog_for_test(catalog);
    let review = service.plan_game_install(PORT).await.unwrap();
    let stale = service
        .authorize_game_install(PORT, &review.plan_sha256)
        .await
        .unwrap();
    provider.0.lock().unwrap().version = "0.9.0".into();
    assert_eq!(
        service
            .apply_game_install(PORT, &stale.token, |_| {})
            .await
            .unwrap_err()
            .code,
        crate::ErrorCode::Conflict
    );
    *provider.0.lock().unwrap() = first_release;
    let review = service.plan_game_install(PORT).await.unwrap();
    let authorization = service
        .authorize_game_install(PORT, &review.plan_sha256)
        .await
        .unwrap();
    let first = service
        .apply_game_install(PORT, &authorization.token, |_| {})
        .await
        .unwrap();
    first_server.join().unwrap();
    let program = first.path.join(&first.selected_executable);
    assert!(crate::permissions::executable_intent(&program).unwrap());
    let local = program.parent().unwrap().join("config.yaml");
    service.prepare_launch(PORT, None).unwrap();
    fs::write(&local, b"fixture player settings").unwrap();
    let backup = service.create_backup(PORT).unwrap();
    fs::write(&local, b"changed after backup").unwrap();
    let action = crate::BackupAction::Restore;
    let preview = service
        .preview_backup_action(PORT, &backup.id, action)
        .unwrap();
    let authorization = service
        .authorize_backup_action(PORT, &backup.id, action, &preview.preview_sha256)
        .unwrap();
    service
        .restore_backup(PORT, &backup.id, &authorization.token)
        .unwrap();
    assert_eq!(fs::read(&local).unwrap(), b"fixture player settings");

    let (second_release, second_server) = release("2.0.0");
    *provider.0.lock().unwrap() = second_release;
    let review = service.plan_game_update_acquisition(PORT).await.unwrap();
    let authorization = service
        .authorize_game_update_acquisition(PORT, &review.plan_sha256)
        .await
        .unwrap();
    service
        .acquire_game_update(PORT, &authorization.token, |_| {})
        .await
        .unwrap();
    second_server.join().unwrap();
    let review = service.plan_game_update(PORT, true).await.unwrap();
    let authorization = service
        .authorize_game_update(PORT, true, &review.plan_sha256)
        .await
        .unwrap();
    let second = service
        .apply_game_update(PORT, true, &authorization.token, |_| {})
        .await
        .unwrap();
    assert_ne!(first.artifact.sha256, second.artifact.sha256);
    let second_program = second.path.join(&second.selected_executable);
    assert_eq!(
        fs::read(second_program.parent().unwrap().join("config.yaml")).unwrap(),
        b"fixture player settings"
    );
    assert_eq!(service.rollback(PORT).unwrap().id, first.id);
    assert!(backup.path.is_dir());

    // An unrecognized program still holds removal (#5359 Tier 1).
    let unknown = program.parent().unwrap().join("fallback-pilot.so");
    fs::write(&unknown, b"unclaimed library").unwrap();
    assert!(service.preview_removal(PORT).is_err());
    assert_eq!(fs::read(&unknown).unwrap(), b"unclaimed library");
    assert_eq!(service.status(PORT).unwrap().active.unwrap().id, first.id);
    // An unrecognized data file does not; removal backs it up first.
    fs::remove_file(&unknown).unwrap();
    let pilot = program.parent().unwrap().join("fallback-pilot.plt");
    fs::write(&pilot, b"unclaimed pilot").unwrap();
    let preview = service.preview_removal(PORT).unwrap();
    let consent = service
        .authorize_removal(PORT, &preview.preview_sha256)
        .unwrap();
    service.remove(PORT, &consent.token).unwrap();
    assert!(!first.path.exists());
    let relative = pilot.strip_prefix(&first.path).unwrap();
    let kept = service
        .list_backups(PORT)
        .unwrap()
        .backups
        .into_iter()
        .map(|record| unknown_area(&record, &first).join(relative))
        .find(|path| path.is_file())
        .expect("removal safety backup keeps the unknown file");
    assert_eq!(fs::read(kept).unwrap(), b"unclaimed pilot");
}

/// Design slice 5a (#9749): demotion replaces a managed definition with a
/// generated registration route, or removes the definition. An installed
/// managed copy keeps launching, verifying, rolling back, checking for updates
/// and offering removal from its retained contract, also without a definition
/// (owner decision on #9749 for the case without a definition).
///
/// Fixture provenance: the library is created by the current Core public
/// install and update API from inert local archives, not copied from an
/// earlier preview, and no game was observed.
#[tokio::test]
async fn managed_install_across_demotion() {
    demotion_case(false).await;
}

/// The same demotion with versions whose uploader was accepted by the
/// managed definition; the registration route lists no accepted uploaders.
#[tokio::test]
async fn managed_install_with_accepted_uploader_across_demotion() {
    demotion_case(true).await;
}

fn accepted(mut release: ResolvedRelease, accepted_uploader: bool) -> ResolvedRelease {
    if accepted_uploader {
        release.uploader_continuity = Some(crate::UploaderContinuityRecord {
            basis: crate::UploaderContinuityBasis::Accepted,
            uploader_id: Some(7),
            uploaded_at: None,
        });
    }
    release
}

async fn demotion_case(accepted_uploader: bool) {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let (first_release, first_server) = release("1.0.0");
    let provider = Arc::new(Provider(Mutex::new(accepted(
        first_release,
        accepted_uploader,
    ))));
    let mut service = service(library.clone(), provider.clone());
    if accepted_uploader {
        let mut document = service.catalog.authoritative_document();
        document.ports[0].release.accepted_uploaders = vec![crate::AcceptedUploader {
            id: 7,
            login: "fixture-uploader".into(),
        }];
        service.replace_catalog_for_test(
            Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap(),
        );
    }
    let managed_catalog = service.catalog.clone();
    let first = install(&service).await;
    first_server.join().unwrap();
    let program = first.path.join(&first.selected_executable);
    fs::write(
        program.parent().unwrap().join("config.yaml"),
        b"in-folder settings",
    )
    .unwrap();
    let outside = temporary.path().join("player documents");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("save.dat"), b"outside-folder save").unwrap();
    let (second_release, second_server) = release("2.0.0");
    *provider.0.lock().unwrap() = accepted(second_release, accepted_uploader);
    let second = update(&service).await.unwrap();
    second_server.join().unwrap();
    assert!(
        service
            .supervise_launch(PORT, None, &[], LaunchStdio::Null, |_| {})
            .unwrap()
            .successful
    );
    assert_eq!(service.rollback(PORT).unwrap().id, first.id);
    assert_eq!(service.rollback(PORT).unwrap().id, second.id);

    let registration_catalog = Catalog::from_json(
        &serde_json::json!({"schema_version":1,"source_profiles":[],"ports":[{
            "id":PORT,"name":"Synthetic demoted listing",
            "summary":"Fixture only; generated registration definition shape",
            "project_url":"https://github.com/example/game","support_tier":"beta",
            "channels":["stable"],"platforms":["linux-x86-64"],
            "adapter":"staged-source-portable",
            "release":{"provider":"user-prepared","user_prepared":{"linux-x86-64":{
                "trust":"user-selected","version":"user-managed","archive_name":"",
                "archive_size":0,"archive_sha256":"","immutable_tree_sha256":"",
                "executable":"","mutable_paths":[]
            }}}
        }]})
        .to_string(),
    )
    .unwrap();
    let without_definition = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#).unwrap();
    // The other way a port leaves the catalog: still listed, no definition.
    let listing_only = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
        .unwrap()
        .with_listing_document(Catalog::embedded().unwrap().listing_document().clone())
        .unwrap();
    assert!(listing_only.listing(PORT).is_ok());
    assert!(listing_only.port(PORT).is_err());
    let snapshot = || {
        [&first.path, &second.path, &outside]
            .map(|root| crate::test_fixture::directory_file_snapshot(root))
    };
    let files = snapshot();
    let records = |service: &PortcoveService| {
        let mut installs = service.library.all_installs().unwrap();
        installs.sort_by(|left, right| left.id.cmp(&right.id));
        serde_json::to_value(installs).unwrap()
    };
    let installs = records(&service);
    let library_root = library.root().to_path_buf();
    for (stage, catalog) in [
        ("demotion to registration", &registration_catalog),
        ("demotion after restart", &registration_catalog),
        ("demotion without a definition", &without_definition),
        ("listed without a definition", &listing_only),
        ("promotion again", &managed_catalog),
    ] {
        if stage.ends_with("after restart") {
            drop(service);
            service = PortcoveService::with_provider(
                Library::open(&library_root).unwrap(),
                provider.clone(),
            )
            .unwrap();
        }
        service.replace_catalog_for_test(catalog.clone());
        let status = service.status(PORT).unwrap();
        assert_eq!(status.active.as_ref().unwrap().id, second.id, "{stage}");
        assert!(status.external_runtime.is_none(), "{stage}");
        assert!(status.readiness.unwrap().launchable, "{stage}");
        // Launch and verification read only the retained contract.
        assert!(
            service
                .supervise_launch(PORT, None, &[], LaunchStdio::Null, |_| {})
                .unwrap()
                .successful,
            "{stage}"
        );
        assert!(service.verify(PORT).unwrap().valid, "{stage}");
        let has_definition = catalog.port(PORT).is_ok();
        if accepted_uploader && std::ptr::eq(catalog, &registration_catalog) {
            // 5a conflict (row 5, kept by decision on #9749): an accepted
            // uploader is re-checked against the current definition
            // (release/uploader_continuity.rs:304, `current.unwrap_or(retained)`),
            // and a registration route lists no accepted uploaders, so rollback
            // to the retained version is held. Stated reason: "the catalog may
            // narrow the list after the build was staged, and never widens it".
            let error = service.rollback(PORT).unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::Unsupported, "{stage}");
            assert_eq!(
                error.details["reason"], "provider_uploader_not_continuous",
                "{stage}"
            );
        } else {
            // Rollback in both directions between retained versions, also
            // after the port left the catalog (owner decision on #9749).
            assert_eq!(service.rollback(PORT).unwrap().id, first.id, "{stage}");
            assert_eq!(service.rollback(PORT).unwrap().id, second.id, "{stage}");
        }
        let snapshot_before = service.library.update_snapshot(PORT).unwrap();
        let check = service.check_update(PORT).await.unwrap();
        assert!(!check.update_available, "{stage}");
        if !has_definition {
            // No provider is read: the answer is the installed version itself,
            // not the fixture provider's 2.0.0 release, and nothing is recorded.
            assert_eq!(check.release.version, second.version, "{stage}");
            assert_eq!(
                check.release.asset.sha256, second.artifact.sha256,
                "{stage}"
            );
            assert!(check.release.asset.url.is_empty(), "{stage}");
            assert_eq!(
                serde_json::to_value(service.library.update_snapshot(PORT).unwrap()).unwrap(),
                serde_json::to_value(&snapshot_before).unwrap(),
                "{stage}"
            );
            let bulk = service.check_updates([PORT.to_owned()]).await.unwrap();
            assert!(!bulk[0].1.as_ref().unwrap().update_available, "{stage}");
            let status = service.status(PORT).unwrap();
            for action in [crate::PortAction::Install, crate::PortAction::Update] {
                let assessment = status
                    .port_actions
                    .iter()
                    .find(|item| item.action == action)
                    .unwrap();
                assert_eq!(
                    (assessment.availability, assessment.reason),
                    (
                        crate::PortActionAvailability::NotOffered,
                        crate::PortActionReason::RouteNotOffered
                    ),
                    "{stage}: {action:?}"
                );
            }
        }
        service.preview_removal(PORT).unwrap();
        assert_eq!(snapshot(), files, "{stage}: game and outside files");
        assert_eq!(records(&service), installs, "{stage}: install records");
    }
    // Removal review and removal complete without a definition, and keep the
    // persistent data the review says it preserves.
    service.replace_catalog_for_test(without_definition);
    let persistent = service.library.user_dir(PORT);
    let persistent_files = crate::test_fixture::directory_file_snapshot(&persistent);
    let removal = service.preview_removal(PORT).unwrap();
    assert!(removal.persistent_data_will_be_preserved);
    assert_eq!(removal.persistent_data_path, persistent);
    let consent = service
        .authorize_removal(PORT, &removal.preview_sha256)
        .unwrap();
    service.remove(PORT, &consent.token).unwrap();
    assert!(service.library.all_installs().unwrap().is_empty());
    assert!(!first.path.exists() && !second.path.exists());
    assert!(!persistent_files.is_empty());
    assert_eq!(
        crate::test_fixture::directory_file_snapshot(&persistent),
        persistent_files
    );
    assert_eq!(
        crate::test_fixture::directory_file_snapshot(&outside),
        files[2]
    );
    // An id neither in the catalog nor installed any more stays unknown.
    assert_eq!(
        service.rollback(PORT).unwrap_err().code,
        crate::ErrorCode::NotFound
    );
}

fn service(library: Library, provider: Arc<Provider>) -> PortcoveService {
    let mut service = PortcoveService::with_provider(library, provider).unwrap();
    let catalog = Catalog::from_json(
        &serde_json::json!({
            "schema_version": 3,
            "source_catalog": {
                "evidence": [], "identities": [], "contracts": [], "validators": []
            },
            "ports": [service.catalog.port(PORT).unwrap()]
        })
        .to_string(),
    )
    .unwrap();
    service.replace_catalog_for_test(catalog);
    service
}

async fn install(service: &PortcoveService) -> InstallRecord {
    let review = service.plan_game_install(PORT).await.unwrap();
    let authorization = service
        .authorize_game_install(PORT, &review.plan_sha256)
        .await
        .unwrap();
    service
        .apply_game_install(PORT, &authorization.token, |_| {})
        .await
        .unwrap()
}

async fn update(service: &PortcoveService) -> Result<InstallRecord> {
    let review = service.plan_game_update_acquisition(PORT).await?;
    let authorization = service
        .authorize_game_update_acquisition(PORT, &review.plan_sha256)
        .await?;
    service
        .acquire_game_update(PORT, &authorization.token, |_| {})
        .await?;
    let review = service.plan_game_update(PORT, true).await?;
    let authorization = service
        .authorize_game_update(PORT, true, &review.plan_sha256)
        .await?;
    service
        .apply_game_update(PORT, true, &authorization.token, |_| {})
        .await
}

fn unknown_area(backup: &crate::BackupRecord, install: &InstallRecord) -> std::path::PathBuf {
    backup.path.join("unknown-files").join(&install.id)
}

/// #5359 Tier 2: an edit made in the newer version comes back on rollback,
/// while a file edited in both versions is kept in each.
#[tokio::test]
async fn carried_files_follow_edits_back_and_forth_and_keep_both_when_both_changed() {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let (first_release, first_server) = release("1.0.0");
    let provider = Arc::new(Provider(Mutex::new(first_release)));
    let service = service(library.clone(), provider.clone());
    let first = install(&service).await;
    first_server.join().unwrap();
    service.prepare_launch(PORT, None).unwrap();
    let folder = |install: &InstallRecord| {
        install
            .path
            .join(&install.selected_executable)
            .parent()
            .unwrap()
            .to_path_buf()
    };
    fs::write(folder(&first).join("settings.ini"), b"one").unwrap();
    fs::write(folder(&first).join("notes.txt"), b"first notes").unwrap();

    let (second_release, second_server) = release("2.0.0");
    *provider.0.lock().unwrap() = second_release;
    let second = update(&service).await.unwrap();
    second_server.join().unwrap();
    let observed = service.status(PORT).unwrap().carried_files.unwrap();
    assert_eq!(observed.from_install_id, first.id);
    assert_eq!(observed.to_install_id, second.id);
    assert_eq!(observed.outcome.counts.unwrap().carried, 2);
    assert_eq!(observed.outcome.carried_bytes, Some(14));
    assert_eq!(
        fs::read(folder(&second).join("settings.ini")).unwrap(),
        b"one"
    );

    // Played in 2.0.0: the settings changed there. Both versions edit notes.
    fs::write(folder(&second).join("settings.ini"), b"two").unwrap();
    fs::write(folder(&second).join("notes.txt"), b"second notes").unwrap();
    fs::write(folder(&first).join("notes.txt"), b"first notes, edited").unwrap();
    assert_eq!(service.rollback(PORT).unwrap().id, first.id);
    let observed = service.status(PORT).unwrap().carried_files.unwrap();
    assert_eq!(observed.from_install_id, second.id);
    assert_eq!(observed.to_install_id, first.id);
    assert_eq!(observed.outcome.counts.as_ref().unwrap().kept_separately, 1);
    assert_eq!(observed.outcome.counts.unwrap().carried, 1);
    // The edit came back: 1.0.0 held Portcove's recorded earlier copy.
    assert_eq!(
        fs::read(folder(&first).join("settings.ini")).unwrap(),
        b"two"
    );
    // Both changed notes: each version keeps its own.
    assert_eq!(
        fs::read(folder(&first).join("notes.txt")).unwrap(),
        b"first notes, edited"
    );
    assert_eq!(
        fs::read(folder(&second).join("notes.txt")).unwrap(),
        b"second notes"
    );
    let connection = library.connection().unwrap();
    let (from, to, outcome) = crate::carry_ledger::outcome(&connection, PORT)
        .unwrap()
        .unwrap();
    assert_eq!(
        (from.as_str(), to.as_str()),
        (second.id.as_str(), first.id.as_str())
    );
    let named = |value: &serde_json::Value| {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|path| path.as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert!(
        named(&outcome["carried"])
            .iter()
            .any(|path| path.ends_with("settings.ini"))
    );
    assert!(
        named(&outcome["kept_separately"])
            .iter()
            .any(|path| path.ends_with("notes.txt"))
    );
    // No staging is left behind.
    for install in [&first, &second] {
        assert_eq!(crate::carry_step::sweep(&install.path).unwrap(), 0);
    }
}

/// #5359 Tier 2: a modified active version carries nothing and never holds
/// the switch away from it (design L5).
#[tokio::test]
async fn a_modified_active_version_carries_nothing_and_does_not_hold() {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let (first_release, first_server) = release("1.0.0");
    let provider = Arc::new(Provider(Mutex::new(first_release)));
    let service = service(library.clone(), provider.clone());
    let first = install(&service).await;
    first_server.join().unwrap();
    service.prepare_launch(PORT, None).unwrap();
    let (second_release, second_server) = release("2.0.0");
    *provider.0.lock().unwrap() = second_release;
    let second = update(&service).await.unwrap();
    second_server.join().unwrap();
    let folder = second.path.join(&second.selected_executable);
    let folder = folder.parent().unwrap();
    fs::write(folder.join("settings.ini"), b"two").unwrap();
    fs::write(folder.join("helper.exe"), b"MZ unrecognized program").unwrap();
    let outcome = service
        .carry_unknown_files(&second, &first)
        .unwrap()
        .unwrap();
    assert!(outcome.source_modified);
    assert!(outcome.carried.is_empty());
    let first_folder = first.path.join(&first.selected_executable);
    assert!(!first_folder.parent().unwrap().join("settings.ini").exists());
    assert!(!first_folder.parent().unwrap().join("helper.exe").exists());
}

/// #5359 Tier 1: a settings file the game writes beside itself no longer
/// holds update, rollback, removal or backup, and backups keep it apart.
#[tokio::test]
async fn harmless_unknown_files_do_not_hold_and_are_backed_up_separately() {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let (first_release, first_server) = release("1.0.0");
    let provider = Arc::new(Provider(Mutex::new(first_release)));
    let service = service(library.clone(), provider.clone());
    let first = install(&service).await;
    first_server.join().unwrap();
    service.prepare_launch(PORT, None).unwrap();
    let folder = first.path.join(&first.selected_executable);
    let folder = folder.parent().unwrap();
    let relative = folder.strip_prefix(&first.path).unwrap().to_path_buf();
    fs::write(folder.join("config.yaml"), b"declared settings").unwrap();
    fs::create_dir_all(folder.join("settings")).unwrap();
    fs::write(folder.join("settings/easy-access.ini"), b"lives=9").unwrap();
    fs::create_dir_all(folder.join("logs")).unwrap();
    fs::write(folder.join("logs/replay.txt"), b"replay").unwrap();

    let report = service.verify(PORT).unwrap();
    assert!(!report.valid, "an exact match still excludes unknown files");
    assert!(!report.has_hazards(), "{:?}", report.failures);
    assert_eq!(report.unknown_file_count, 2);
    let named = |name: &str| format!("{}/{name}", relative.display());
    assert_eq!(
        report.unknown_files,
        [named("logs/replay.txt"), named("settings/easy-access.ini")]
    );
    // Unknown data does not hold launch either.
    service.prepare_launch(PORT, None).unwrap();

    let backup = service.create_backup(PORT).unwrap();
    assert_eq!(backup.unknown_file_count, 2);
    assert_eq!(backup.file_count, 1);
    let area = unknown_area(&backup, &first).join(&relative);
    assert_eq!(
        fs::read(area.join("settings/easy-access.ini")).unwrap(),
        b"lives=9"
    );
    assert_eq!(fs::read(area.join("logs/replay.txt")).unwrap(), b"replay");
    assert_eq!(
        fs::read(backup.path.join("data/config.yaml")).unwrap(),
        b"declared settings"
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(backup.path.join("backup.json")).unwrap()).unwrap();
    assert_eq!(manifest["unknown_files_v1"]["file_count"], 2);
    assert_eq!(
        manifest["file_count"], 1,
        "declared data count is unchanged"
    );

    let (second_release, second_server) = release("2.0.0");
    *provider.0.lock().unwrap() = second_release;
    let second = update(&service).await.unwrap();
    second_server.join().unwrap();
    assert_ne!(second.id, first.id);
    // Tier 2 carries the harmless files to the new version and leaves the
    // old version's copies in place (#5359).
    assert_eq!(
        fs::read(folder.join("settings/easy-access.ini")).unwrap(),
        b"lives=9"
    );
    let second_folder = second.path.join(&second.selected_executable);
    let second_folder = second_folder.parent().unwrap();
    assert_eq!(
        fs::read(second_folder.join("settings/easy-access.ini")).unwrap(),
        b"lives=9"
    );
    assert_eq!(
        fs::read(second_folder.join("logs/replay.txt")).unwrap(),
        b"replay"
    );
    assert_eq!(
        fs::read(second_folder.join("config.yaml")).unwrap(),
        b"declared settings"
    );

    assert_eq!(service.rollback(PORT).unwrap().id, first.id);

    // Restore publishes only declared data; the unknown area stays put.
    fs::write(folder.join("config.yaml"), b"changed after backup").unwrap();
    let action = crate::BackupAction::Restore;
    let preview = service
        .preview_backup_action(PORT, &backup.id, action)
        .unwrap();
    let authorization = service
        .authorize_backup_action(PORT, &backup.id, action, &preview.preview_sha256)
        .unwrap();
    service
        .restore_backup(PORT, &backup.id, &authorization.token)
        .unwrap();
    assert_eq!(
        fs::read(folder.join("config.yaml")).unwrap(),
        b"declared settings"
    );
    assert!(
        !library
            .user_dir(PORT)
            .join("settings/easy-access.ini")
            .exists()
    );
    assert!(!library.user_dir(PORT).join("logs").exists());
    assert_eq!(
        fs::read(folder.join("settings/easy-access.ini")).unwrap(),
        b"lives=9"
    );

    // As Tier 2 would leave it: the same settings in both versions, and a
    // log that differs.
    let second_relative = second_folder.strip_prefix(&second.path).unwrap();
    fs::create_dir_all(second_folder.join("settings")).unwrap();
    fs::write(second_folder.join("settings/easy-access.ini"), b"lives=9").unwrap();
    fs::create_dir_all(second_folder.join("logs")).unwrap();
    fs::write(second_folder.join("logs/replay.txt"), b"second replay").unwrap();

    let before = service.list_backups(PORT).unwrap().backups;
    let preview = service.preview_removal(PORT).unwrap();
    assert_eq!(
        preview.unknown_file_count, 4,
        "every version's copy is listed"
    );
    // The backup stores the shared settings once: 6 + 7 + 13 of the 33 listed bytes.
    assert_eq!(preview.unknown_file_bytes, 26);
    assert!(
        preview
            .unknown_files
            .contains(&named("settings/easy-access.ini"))
    );
    let consent = service
        .authorize_removal(PORT, &preview.preview_sha256)
        .unwrap();
    service.remove(PORT, &consent.token).unwrap();
    assert!(!first.path.exists() && !second.path.exists());
    let after = service.list_backups(PORT).unwrap().backups;
    assert_eq!(after.len(), before.len() + 1, "one removal safety backup");
    let safety = after
        .iter()
        .find(|record| before.iter().all(|old| old.id != record.id))
        .unwrap();
    assert!(safety.automatic.is_none());
    let area = unknown_area(safety, &first).join(&relative);
    assert_eq!(fs::read(area.join("logs/replay.txt")).unwrap(), b"replay");
    // D6: the identical settings file is stored once, under the installation
    // with the lower id; the differing log is stored twice.
    let second_area = unknown_area(safety, &second).join(second_relative);
    assert_eq!(
        fs::read(second_area.join("logs/replay.txt")).unwrap(),
        b"second replay"
    );
    let (stored_in, kept, duplicate) = if first.id < second.id {
        (&first, &area, &second_area)
    } else {
        (&second, &second_area, &area)
    };
    assert_eq!(
        fs::read(kept.join("settings/easy-access.ini")).unwrap(),
        b"lives=9"
    );
    assert!(!duplicate.join("settings/easy-access.ini").exists());
    assert_eq!(safety.unknown_file_count, 4);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(safety.path.join("backup.json")).unwrap()).unwrap();
    assert!(manifest.get("unknown_files_v1").is_none());
    assert_eq!(manifest["unknown_files_v2"]["file_count"], 4);
    assert_eq!(manifest["unknown_files_v2"]["stored_file_count"], 3);
    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(safety.path.join("unknown-files/index.json")).unwrap())
            .unwrap();
    let files = index["files"].as_array().unwrap();
    assert_eq!(files.len(), 4);
    let settings = files
        .iter()
        .filter(|copy| {
            copy["path"]
                .as_str()
                .unwrap()
                .ends_with("settings/easy-access.ini")
        })
        .collect::<Vec<_>>();
    assert_eq!(settings.len(), 2);
    assert!(
        settings
            .iter()
            .all(|copy| copy["stored_in"] == stored_in.id.as_str())
    );
    assert_eq!(settings[0]["sha256"], settings[1]["sha256"]);
}

#[tokio::test]
async fn removal_without_unknown_files_takes_no_extra_backup() {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let (first_release, first_server) = release("1.0.0");
    let service = service(library, Arc::new(Provider(Mutex::new(first_release))));
    install(&service).await;
    first_server.join().unwrap();
    let preview = service.preview_removal(PORT).unwrap();
    let consent = service
        .authorize_removal(PORT, &preview.preview_sha256)
        .unwrap();
    service.remove(PORT, &consent.token).unwrap();
    assert!(service.list_backups(PORT).unwrap().backups.is_empty());
}

#[tokio::test]
async fn unknown_programs_libraries_links_and_changed_files_still_hold() {
    for case in [
        "helper.exe",
        "tools/setup.ps1",
        "plugin.dll",
        "lib/libmod.so.1",
        "mode-bit",
        "link",
        "changed",
        "missing",
    ] {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let (first_release, first_server) = release("1.0.0");
        let provider = Arc::new(Provider(Mutex::new(first_release)));
        let service = service(library, provider.clone());
        let first = install(&service).await;
        first_server.join().unwrap();
        service.prepare_launch(PORT, None).unwrap();
        let (second_release, second_server) = release("2.0.0");
        *provider.0.lock().unwrap() = second_release;
        let second = update(&service).await.unwrap();
        second_server.join().unwrap();
        service.prepare_launch(PORT, None).unwrap();
        let hazard = |install: &InstallRecord| {
            let program = install.path.join(&install.selected_executable);
            let root = program.parent().unwrap();
            // A harmless file beside the hazard must not change the outcome.
            fs::write(root.join("easy-access.ini"), b"lives=9").unwrap();
            match case {
                "changed" => fs::write(root.join("resources/fixture.txt"), b"edited").unwrap(),
                "missing" => fs::remove_file(root.join("resources/fixture.txt")).unwrap(),
                "link" => std::os::unix::fs::symlink(
                    root.join("resources/fixture.txt"),
                    root.join("settings-link.ini"),
                )
                .unwrap(),
                "mode-bit" => {
                    use std::os::unix::fs::PermissionsExt;
                    let path = root.join("run-me");
                    fs::write(&path, b"#!/bin/true").unwrap();
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
                }
                name => {
                    let path = root.join(name);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, b"unreviewed code").unwrap();
                }
            }
        };
        hazard(&first);
        assert!(service.rollback(PORT).is_err(), "{case}: rollback");
        assert!(service.preview_removal(PORT).is_err(), "{case}: removal");
        hazard(&second);
        assert!(service.create_backup(PORT).is_err(), "{case}: backup");
        assert!(
            service.collect_active_user_data_if_launched(PORT).is_err(),
            "{case}: collection"
        );
        let (third_release, _third_server) = release("3.0.0");
        *provider.0.lock().unwrap() = third_release;
        assert!(update(&service).await.is_err(), "{case}: update");
        assert_eq!(service.status(PORT).unwrap().active.unwrap().id, second.id);
        if case != "link" {
            let report = service.verify(PORT).unwrap();
            assert!(report.has_hazards(), "{case}: {report:?}");
            assert_eq!(report.unknown_file_count, 1, "{case}: {report:?}");
        }
    }
}

/// Launch refuses only the reviewed loader-read names beside the executable
/// (PCV-REAUD-003, narrowed by owner decision for #5359). Ordinary settings
/// there, and loader names elsewhere, launch; maintenance treats every one of
/// them as unknown data.
#[tokio::test]
async fn configuration_beside_the_program_holds_launch_only_for_loader_names() {
    const LOADER_NAMES: [&str; 4] = [
        "dinput8.ini",
        "ReShade.ini",
        "dxvk.conf",
        "OpenXW.exe.config",
    ];
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let (first_release, first_server) = release("1.0.0");
    let provider = Arc::new(Provider(Mutex::new(first_release)));
    let service = service(library, provider.clone());
    let first = install(&service).await;
    first_server.join().unwrap();
    service.prepare_launch(PORT, None).unwrap();
    let program = first.path.join(&first.selected_executable);
    let folder = program.parent().unwrap();
    fs::write(folder.join("config.yaml"), b"declared settings").unwrap();
    for name in ["settings.ini", "config.toml", "profile.json"] {
        fs::write(folder.join(name), b"player settings").unwrap();
    }
    fs::create_dir_all(folder.join("mods")).unwrap();
    for name in LOADER_NAMES {
        fs::write(folder.join("mods").join(name), b"not beside the program").unwrap();
    }
    service.prepare_launch(PORT, None).unwrap();
    for name in LOADER_NAMES {
        fs::write(folder.join(name), b"loader input").unwrap();
        let error = service.prepare_launch(PORT, None).unwrap_err();
        assert!(
            error.details["failures"].contains(&format!("launch-sensitive file: {}", {
                let relative = folder.strip_prefix(&first.path).unwrap();
                format!("{}/{name}", relative.display())
            })),
            "{name}: {error:?}"
        );
        fs::remove_file(folder.join(name)).unwrap();
    }
    for name in LOADER_NAMES {
        fs::write(folder.join(name), b"loader input").unwrap();
    }
    assert_eq!(service.create_backup(PORT).unwrap().unknown_file_count, 11);
    let (second_release, second_server) = release("2.0.0");
    *provider.0.lock().unwrap() = second_release;
    let second = update(&service).await.unwrap();
    second_server.join().unwrap();
    // The three ordinary settings files carry; loader-read names never do.
    let second_folder = second.path.join(&second.selected_executable);
    let second_folder = second_folder.parent().unwrap();
    for name in ["settings.ini", "config.toml", "profile.json"] {
        assert_eq!(
            fs::read(second_folder.join(name)).unwrap(),
            b"player settings",
            "{name}"
        );
    }
    for name in LOADER_NAMES {
        assert!(!second_folder.join(name).exists(), "{name}");
        assert!(!second_folder.join("mods").join(name).exists(), "{name}");
    }
    assert_eq!(service.rollback(PORT).unwrap().id, first.id);
    assert_eq!(
        service.preview_removal(PORT).unwrap().unknown_file_count,
        14
    );
    assert!(service.prepare_launch(PORT, None).is_err());
}

/// The caps bound only the automatic snapshot, which copies none past one.
/// An explicit backup and removal copy every file when there is space, and
/// update and rollback, which delete nothing, are never held.
#[tokio::test]
async fn unknown_files_past_a_cap_are_copied_by_backup_and_removal_only() {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let (first_release, first_server) = release("1.0.0");
    let provider = Arc::new(Provider(Mutex::new(first_release)));
    let service = service(library, provider.clone());
    let first = install(&service).await;
    first_server.join().unwrap();
    service.prepare_launch(PORT, None).unwrap();
    let folder = first.path.join(&first.selected_executable);
    let folder = folder.parent().unwrap();
    fs::write(folder.join("config.yaml"), b"declared settings").unwrap();
    // A sparse file reports its full length without using that disk space.
    let oversized = first.path.join("replay.dat");
    fs::File::create(&oversized)
        .unwrap()
        .set_len(super::backups::MAX_UNKNOWN_FILE_BYTES + 1)
        .unwrap();
    let backup = service.create_backup(PORT).unwrap();
    assert_eq!(backup.unknown_file_count, 1);
    assert_eq!(
        fs::metadata(unknown_area(&backup, &first).join("replay.dat"))
            .unwrap()
            .len(),
        super::backups::MAX_UNKNOWN_FILE_BYTES + 1
    );
    assert_eq!(service.preview_removal(PORT).unwrap().unknown_file_count, 1);
    service.collect_active_user_data_if_launched(PORT).unwrap();
    service.prepare_launch(PORT, None).unwrap();
    // A safety snapshot (here the one restore takes) copies none past a cap
    // and records what it left in place.
    let snapshot = service.create_restore_safety_backup_locked(PORT).unwrap();
    assert_eq!(snapshot.unknown_file_count, 0);
    assert_eq!(snapshot.file_count, 1);
    assert!(!snapshot.path.join("unknown-files").exists());
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(snapshot.path.join("backup.json")).unwrap()).unwrap();
    assert_eq!(manifest["unknown_files_left_in_place_v1"], 1);
    let (second_release, second_server) = release("2.0.0");
    *provider.0.lock().unwrap() = second_release;
    let second = update(&service).await.unwrap();
    second_server.join().unwrap();
    assert_ne!(second.id, first.id);
    assert_eq!(service.rollback(PORT).unwrap().id, first.id);
    assert!(oversized.is_file());
}
