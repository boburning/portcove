use super::*;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

fn fixture() -> (tempfile::TempDir, PortcoveService, CatalogDownloadRequest) {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let mut service = PortcoveService::new(library).unwrap();
    let listing: PortListing = serde_json::from_value(json!({
        "id":"directory-download-fixture", "name":"Directory download fixture",
        "summary":"An unintegrated upstream project", "project_url":"https://github.com/owner/game",
        "release_url":"https://github.com/owner/game/releases", "platforms":[]
    }))
    .unwrap();
    service.catalog = Catalog::from_json(r#"{"schema_version":1,"source_profiles":[],"ports":[]}"#)
        .unwrap()
        .with_listing_document(crate::CatalogListingDocument {
            format_version: 1,
            listings: vec![listing],
        })
        .unwrap();
    let parent = temporary.path().join("user-games");
    fs::create_dir(&parent).unwrap();
    let request = CatalogDownloadRequest {
        port_id: "directory-download-fixture".into(),
        release_id: 7.into(),
        asset_id: 11.into(),
        destination_parent: fs::canonicalize(parent).unwrap(),
        extract_archive: true,
    };
    (temporary, service, request)
}

fn archive() -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    writer
        .start_file("readme.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    writer
        .write_all(b"Follow the upstream setup instructions.")
        .unwrap();
    writer.finish().unwrap().into_inner()
}

#[test]
fn bulk_listing_status_includes_scoped_launch_behavior_without_granting_play() {
    let (_temporary, mut service, request) = fixture();
    let mut listing = service.catalog.listing(&request.port_id).unwrap().clone();
    listing.compatibility = Some(json!({
        "format_version": 2,
        "records": [{
            "id": "prepare-once",
            "feature": "launch",
            "platform": Platform::current().unwrap(),
            "route": "upstream-setup",
            "release": "v1",
            "artifact_sha256": "a".repeat(64),
            "explanation": "Import the original once to prepare the game.",
            "provenance": "https://example.com/v1/setup",
            "observed_at": 1,
            "evidence": "upstream-reported",
            "launch_behavior": {
                "first_launch": "asks-for-game-files",
                "repeat_launch": "starts-game-directly"
            }
        }]
    }));
    service.catalog = service
        .catalog
        .with_listing_document(crate::CatalogListingDocument {
            format_version: 7,
            listings: vec![listing],
        })
        .unwrap();

    let [status]: [crate::PortListingStatus; 1] =
        service.listing_statuses().unwrap().try_into().unwrap();
    let report = status.capabilities.unwrap();
    assert_eq!(report.advisories.len(), 1);
    let notice = &report.advisories[0];
    assert!(matches!(
        notice.applicability,
        crate::AdvisoryApplicability::ContextRequired
    ));
    assert_eq!(
        notice
            .notice
            .launch_behavior
            .as_ref()
            .unwrap()
            .repeat_launch,
        crate::LaunchEntryBehavior::StartsGameDirectly
    );
    assert!(
        status
            .actions
            .iter()
            .any(|action| action.action == crate::ListingAction::Launch && !action.allowed)
    );
}

#[test]
fn legacy_catalog_artifact_json_keeps_pre_gitlab_numeric_wire_representation() {
    // Candidate field order and numeric IDs at baseline5821d359, independent of
    // the new provider-qualified model and its constructors.
    let original = r#"{"release_id":7,"asset_id":11,"release_tag":"v1","release_url":"https://github.com/owner/game/releases/tag/v1","name":"game.zip","size":1,"download_url":"https://github.com/owner/game/releases/download/v1/game.zip","sha256":null,"can_extract":true}"#;
    let candidate: CatalogDownloadCandidate = serde_json::from_str(original).unwrap();
    assert_eq!(serde_json::to_string(&candidate).unwrap(), original);
}

#[test]
fn pending_catalog_record_formats_preserve_legacy_and_refuse_missing_or_foreign_versions() {
    let (_temporary, service, request) = fixture();
    let (mut record, _stage, _preview) = intent(&service, &request);
    let legacy = serde_json::to_string(&record).unwrap();
    assert!(
        !serde_json::from_str::<Value>(&legacy)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("format_version")
    );
    let decoded: PendingSetupRecord = serde_json::from_str(&legacy).unwrap();
    assert_eq!(decoded.format_version, 1);
    validate_record(&decoded).unwrap();

    record.artifact.release_id =
        CatalogDownloadReleaseId::Foreign(CatalogForeignReleaseId::Gitlab {
            project_id: 42,
            tag: "v1".into(),
        });
    record.artifact.asset_id = CatalogDownloadAssetId::Foreign(CatalogForeignAssetId::Gitlab {
        project_id: 42,
        tag: "v1".into(),
        link_id: 11,
        file_id: 17,
    });
    // Missing foreign format defaults to the old format and must not be adopted.
    assert!(validate_record(&record).is_err());
    record.format_version = 2;
    // Foreign identities cannot relabel a retained GitHub listing or URL.
    assert!(validate_record(&record).is_err());
    record.listing.project_url = "https://gitlab.com/owner/game".into();
    record.listing.release_url = Some("https://gitlab.com/owner/game/-/releases".into());
    record.artifact.release_url = "https://gitlab.com/owner/game/-/releases/v1".into();
    record.artifact.download_url =
        "https://gitlab.com/owner/game/-/package_files/17/download".into();
    record.artifact.sha256 = Some(record.archive_sha256.clone());
    validate_record(&record).unwrap();
    let valid = record.clone();
    for url in [
        "https://gitlab.com/owner/other/-/package_files/17/download",
        "https://gitlab.com/owner/game/-/package_files/18/download",
        "https://gitlab.com/owner/game/-/package_files/17/download?token=secret",
        "https://gitlab.com@attacker.invalid/owner/game/-/package_files/17/download",
        "https://gitlab.com/api/v4/projects/43/packages/generic/game/v1/game.zip",
        "https://gitlab.com/api/v4/projects/42/packages/generic/game/v2/game.zip",
        "https://gitlab.com/api/v4/projects/42/packages/generic/game/v1/other.zip",
        "https://gitlab.com/owner/game/-/uploads/anything/game.zip",
        "http://gitlab.com/owner/game/-/package_files/17/download",
    ] {
        record.artifact.download_url = url.into();
        assert!(validate_record(&record).is_err(), "{url}");
    }
    record = valid.clone();
    for url in [
        "https://gitlab.com/api/v4/projects/42/packages/generic/game/v1/game.zip",
        "https://gitlab.com/api/v4/projects/owner%2Fgame/packages/generic/game/1/game.zip",
    ] {
        record.artifact.download_url = url.into();
        validate_record(&record).unwrap();
    }
    record = valid.clone();
    record.artifact.sha256 = None;
    assert!(validate_record(&record).is_err());
    record = valid.clone();
    record.archive_sha256 = "b".repeat(64);
    assert!(validate_record(&record).is_err());
    record = valid.clone();
    record.artifact.size = 0;
    assert!(validate_record(&record).is_err());
    record = valid;
    let foreign = serde_json::to_value(&record).unwrap();
    assert_eq!(foreign["format_version"], 2);
    // The historical reader requires numeric IDs. It cannot mistake this record
    // for GitHub even if a caller strips the explicit record-format field.
    assert!(serde_json::from_value::<u64>(foreign["artifact"]["release_id"].clone()).is_err());
    assert!(serde_json::from_value::<u64>(foreign["artifact"]["asset_id"].clone()).is_err());
    record.format_version = 3;
    assert!(validate_record(&record).is_err());
    record.format_version = 2;
    record.artifact.release_tag = "different".into();
    assert!(validate_record(&record).is_err());
}

#[tokio::test]
async fn pending_downloads_strip_and_reject_directory_only_artwork() {
    let (_temporary, mut service, request) = fixture();
    let mut directory = service.catalog.listing_document().clone();
    directory.format_version = crate::catalog_media::LANDSCAPE_COVER_LISTING_FORMAT;
    let artwork = serde_json::from_value(json!({
        "game_id":17, "cover_id":31, "image_id":"projectcover",
        "image_sha256":"a".repeat(64), "game_slug":"project", "match_kind":"port",
        "observed_github_repository_id":42
    }))
    .unwrap();
    directory.listings[0].artwork = Some(artwork);
    let landscape: crate::CatalogMediaAsset = serde_json::from_value(json!({
        "id": "project-landscape",
        "role": "landscape_cover",
        "subject": {"kind": "port", "port_id": request.port_id},
        "caption": "Project landscape cover",
        "url": "https://raw.githubusercontent.com/owner/game/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/wide.png",
        "sha256": "b".repeat(64),
        "width": 960,
        "height": 540,
        "attribution": "Example project",
        "source_url": "https://github.com/owner/game",
        "license": "CC-BY-4.0",
        "rights_url": "https://creativecommons.org/licenses/by/4.0/",
    }))
    .unwrap();
    directory.listings[0].media.push(landscape.clone());
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(directory)
        .unwrap();
    assert_eq!(
        service
            .catalog
            .listing(&request.port_id)
            .unwrap()
            .media
            .as_slice(),
        std::slice::from_ref(&landscape)
    );
    let github = GithubFixture::new(archive(), None, None);
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    let encoded = service
        .library
        .connection()
        .unwrap()
        .query_row(
            "SELECT record_json FROM catalog_downloads WHERE port_id=?1",
            [&request.port_id],
            |row| row.get::<_, String>(0),
        )
        .unwrap();
    assert!(super::stage::tests::released_reader_accepts(&encoded));
    let mut decoded: PendingSetupRecord = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.id, pending.id);
    assert_eq!(decoded.format_version, 1);
    assert!(decoded.listing.artwork.is_none());
    assert!(decoded.listing.media.is_empty());
    assert!(!encoded.contains("observed_github_repository_id"));
    validate_record(&decoded).unwrap();

    decoded.listing.media.push(landscape);
    decoded.listing.validate().unwrap();
    assert_eq!(
        validate_record(&decoded).unwrap_err().code,
        crate::ErrorCode::Unsupported
    );
    decoded.listing.media.clear();

    decoded.listing.artwork = service
        .catalog
        .listing(&request.port_id)
        .unwrap()
        .artwork
        .clone();
    assert!(validate_record(&decoded).is_err());
}

#[tokio::test]
async fn catalog_default_candidates_use_recommendation_and_explicit_choices_win() {
    let (_temporary, mut service, request) = fixture();
    assert_eq!(
        service.catalog_download_channel(&request.port_id).unwrap(),
        ReleaseChannel::Stable
    );
    let mut document = service.catalog.listing_document().clone();
    document.listings[0].recommended_download_channel = Some(ReleaseChannel::Beta);
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(document)
        .unwrap();
    assert_eq!(
        service.catalog_download_channel(&request.port_id).unwrap(),
        ReleaseChannel::Beta
    );
    assert!(service.catalog_download_channel("missing-port").is_err());
    let github = GithubFixture::new(archive(), None, None);
    github.releases.lock().unwrap().insert(0, json!({"id":9,"tag_name":"v2-preview","draft":false,"prerelease":true,"published_at":null,"assets":[]}));
    let mut preview_asset = github.assets.lock().unwrap()[0].clone();
    preview_asset["id"] = json!(22);
    github
        .release_assets
        .lock()
        .unwrap()
        .insert(9, vec![preview_asset]);
    let recommended = service
        .catalog_download_options_with_provider(
            &request.port_id,
            None,
            None,
            Some(&github.provider),
        )
        .await
        .unwrap();
    assert_eq!(recommended.selected_release_id, Some(9.into()));
    assert_eq!(recommended.candidates[0].asset_id, 22);
    let explicit = service
        .catalog_download_options_with_provider(
            &request.port_id,
            None,
            Some(ReleaseChannel::Stable),
            Some(&github.provider),
        )
        .await
        .unwrap();
    assert_eq!(explicit.selected_release_id, Some(7.into()));
    let historical = service
        .catalog_download_options_with_provider(
            &request.port_id,
            Some(7),
            None,
            Some(&github.provider),
        )
        .await
        .unwrap();
    assert_eq!(historical.selected_release_id, Some(7.into()));
    assert!(service.pending_setups().unwrap().is_empty());
}

fn restrict_download(service: &mut PortcoveService, reason: &str) {
    let mut document = service.catalog.listing_document().clone();
    document.format_version = 2;
    document.listings[0].download_block_reason = Some(reason.into());
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(document)
        .unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn downloaded_win32_game_is_distinguished_from_converter_without_running_either() {
    let (_temporary, mut service, request) = fixture();
    let mut listings = service.catalog.listing_document().clone();
    listings.listings[0].name = "Classic Game / Reimplementation".into();
    listings.listings[0].original_game_title = Some("Classic Game".into());
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(listings)
        .unwrap();
    let github = GithubFixture::new(archive(), None, None);
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    let mut pe = vec![0_u8; 88];
    pe[..2].copy_from_slice(b"MZ");
    pe[60..64].copy_from_slice(&64_u32.to_le_bytes());
    pe[64..68].copy_from_slice(b"PE\0\0");
    pe[68..70].copy_from_slice(&0x014c_u16.to_le_bytes());
    pe[86..88].copy_from_slice(&2_u16.to_le_bytes());
    for name in ["ClassicGame.exe", "DataConverter.exe"] {
        fs::write(pending.path.join(name), &pe).unwrap();
    }
    let targets = service
        .discover_setup_launch_targets(&request.port_id, &pending.id)
        .unwrap();
    assert!(targets.complete);
    assert_eq!(targets.candidates.len(), 2);
    assert_eq!(
        targets.recommended_executable,
        Some(pending.path.join("ClassicGame.exe"))
    );
    assert!(service.library.all_installs().unwrap().is_empty());
    assert!(
        service
            .library
            .status(&request.port_id, ReleaseChannel::Stable)
            .unwrap()
            .external_runtime
            .is_none()
    );
    fs::write(pending.path.join("ClassicGameAlternate.exe"), &pe).unwrap();
    let ambiguous = service
        .discover_setup_launch_targets(&request.port_id, &pending.id)
        .unwrap();
    assert!(ambiguous.complete);
    assert!(ambiguous.recommended_executable.is_none());
}

#[tokio::test]
async fn extracted_package_manifest_suggests_a_native_program_for_an_unknown_listing() {
    let (temporary, mut service, mut request) = fixture();
    let mut document = service.catalog.listing_document().clone();
    document.format_version = crate::catalog::listings::REPOSITORY_BOUND_LISTING_FORMAT;
    request.port_id = "github-123".into();
    document.listings[0].id = request.port_id.clone();
    document.listings[0].project_url = "https://github.com/owner/game/".into();
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(document)
        .unwrap();
    let probe_root = temporary.path().join("manifest-native-fixture");
    fs::create_dir(&probe_root).unwrap();
    let probe = fs::read(crate::test_fixture::build_probe(&probe_root)).unwrap();
    let first = if cfg!(windows) {
        "bin/FirstPlayer.exe"
    } else {
        "bin/FirstPlayer"
    };
    let second = if cfg!(windows) {
        "bin/SecondPlayer.exe"
    } else {
        "bin/SecondPlayer"
    };
    let fallback = if cfg!(windows) {
        "bin/Game.exe"
    } else {
        "bin/Game"
    };
    let manifest = |format, repo, programs: &[&str]| {
        serde_json::to_vec(&json!({
            "format": format, "repo": repo,
            "start": {"program": programs, "args": ["--upstream-only"]},
        }))
        .unwrap()
    };
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let native = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
    for path in [first, second, fallback] {
        zip.start_file(path, native).unwrap();
        zip.write_all(&probe).unwrap();
    }
    zip.start_file(
        "recomplauncher.json",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(&manifest(1, "new-owner/renamed-game", &[first, second]))
        .unwrap();
    let github = GithubFixture::for_api_repository(
        "repositories/123",
        zip.finish().unwrap().into_inner(),
        None,
        None,
    );
    github.assets.lock().unwrap()[0]["browser_download_url"] =
        json!("https://github.com/new-owner/renamed-game/releases/download/v1.0/game.zip");
    *github.repository_identity.lock().unwrap() =
        Some(json!({"id":123,"full_name":"new-owner/renamed-game"}));
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    assert_eq!(
        pending.listing.project_url,
        "https://github.com/owner/game/"
    );
    assert_eq!(
        pending.artifact.release_url,
        "https://github.com/new-owner/renamed-game/releases/tag/v1.0"
    );
    let inspect = || {
        service
            .discover_setup_launch_targets(&request.port_id, &pending.id)
            .unwrap()
    };
    let declared = inspect();
    assert!(declared.complete);
    assert!(declared.explanation.contains("The setup manifest names"));
    assert_eq!(
        declared.recommended_executable,
        Some(pending.path.join(first))
    );
    assert!(service.catalog.port(&request.port_id).is_err());
    let path = pending.path.join("recomplauncher.json");
    let mut padded = manifest(1, "owner/game", &[first]);
    padded.resize(64 * 1024, b' ');
    fs::write(&path, &padded).unwrap();
    assert_eq!(
        inspect().recommended_executable,
        Some(pending.path.join(first))
    );
    padded.push(b' ');
    for invalid in [
        manifest(2, "owner/game", &[first]),
        manifest(1, "different/game", &[first]),
        manifest(1, "owner/game", &["../FirstPlayer", first]),
        manifest(1, "owner/game", &["bin/NoLongerPresent"]),
        br#"{"format":1,"start":{}}"#.to_vec(),
        padded,
    ] {
        fs::write(&path, invalid).unwrap();
        let resolved = inspect();
        assert!(resolved.complete);
        assert_eq!(
            resolved.recommended_executable,
            Some(pending.path.join(fallback))
        );
    }
    fs::remove_file(&path).unwrap();
    assert_eq!(
        inspect().recommended_executable,
        Some(pending.path.join(fallback))
    );
    fs::write(&path, manifest(1, "OWNER/Game", &[second, first])).unwrap();
    let changed = inspect();
    let chosen = changed.recommended_executable.unwrap();
    assert_eq!(chosen, pending.path.join(second));
    let working = chosen.parent().unwrap();
    assert!(service.library.all_installs().unwrap().is_empty());
    let preview = service
        .preview_user_selected_runtime(&request.port_id, &chosen, working, &[])
        .unwrap();
    let consent = service
        .authorize_user_selected_runtime(
            &request.port_id,
            &chosen,
            working,
            &[],
            &preview.preview_sha256,
        )
        .unwrap();
    let registered = service
        .register_user_selected_runtime(&request.port_id, &chosen, working, &[], &consent.token)
        .unwrap();
    assert_eq!(registered.executable, chosen);
    assert!(registered.user_selected.unwrap().arguments.is_empty());
    assert!(service.library.all_installs().unwrap().is_empty());
}

#[tokio::test]
async fn downloaded_project_named_player_is_suggested_without_overriding_safety_or_progress() {
    let (temporary, mut service, request) = fixture();
    let mut listings = service.catalog.listing_document().clone();
    listings.listings[0].name = "Classic Title / Community Reimplementation".into();
    listings.listings[0].original_game_title = Some("Classic Title".into());
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(listings)
        .unwrap();
    let github = GithubFixture::new(archive(), None, None);
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    let probe_root = temporary.path().join("native-fixture");
    fs::create_dir(&probe_root).unwrap();
    let probe = crate::test_fixture::build_probe(&probe_root);
    let filename = if cfg!(windows) { "Game.exe" } else { "Game" };
    let player_root = pending.path.join("player/bin");
    fs::create_dir_all(&player_root).unwrap();
    let player = player_root.join(filename);
    fs::copy(&probe, &player).unwrap();
    let helper = player_root.join(if cfg!(windows) {
        "Game-updater.exe"
    } else {
        "Game-updater"
    });
    fs::copy(&probe, &helper).unwrap();
    let before = serde_json::to_value(service.pending_setups().unwrap()).unwrap();
    let targets = service
        .discover_setup_launch_targets(&request.port_id, &pending.id)
        .unwrap();
    assert!(targets.complete);
    assert_eq!(targets.recommended_executable, Some(player.clone()));
    assert_eq!(targets.candidates.len(), 2);
    assert!(targets.candidates.iter().any(|candidate| {
        candidate.executable == player && candidate.working_directory == player_root
    }));
    assert!(
        targets
            .candidates
            .iter()
            .any(|candidate| { candidate.executable == helper && candidate.supporting_program })
    );
    let recommend = || {
        service
            .discover_setup_launch_targets(&request.port_id, &pending.id)
            .unwrap()
            .recommended_executable
    };

    let other_root = pending.path.join("alternate");
    fs::create_dir(&other_root).unwrap();
    let duplicate = other_root.join(filename);
    fs::copy(&probe, &duplicate).unwrap();
    assert!(recommend().is_none());
    fs::remove_file(duplicate).unwrap();
    let raw_package = pending.path.join(&pending.artifact.name);
    fs::write(&raw_package, b"retained raw package").unwrap();
    assert!(recommend().is_none());
    fs::remove_file(raw_package).unwrap();
    fs::remove_file(&player).unwrap();
    let prefix_only = player_root.join(if cfg!(windows) {
        "GameEditor.exe"
    } else {
        "GameEditor"
    });
    fs::copy(&probe, &prefix_only).unwrap();
    assert!(recommend().is_none());
    assert_eq!(
        serde_json::to_value(service.pending_setups().unwrap()).unwrap(),
        before
    );
    assert!(service.library.all_installs().unwrap().is_empty());
    assert!(
        service
            .library
            .status(&request.port_id, ReleaseChannel::Stable)
            .unwrap()
            .external_runtime
            .is_none()
    );

    fs::copy(&probe, &player).unwrap();
    let reviewed_player = player_root.join(if cfg!(windows) {
        "ReviewedPlayer.exe"
    } else {
        "ReviewedPlayer"
    });
    fs::copy(&probe, &reviewed_player).unwrap();
    let embedded = Catalog::embedded().unwrap();
    let mut document = embedded.document().clone();
    let mut managed = embedded
        .ports()
        .iter()
        .find(|port| port.adapter == AdapterKind::NativePortable)
        .unwrap()
        .clone();
    let platform = Platform::current().unwrap();
    managed.id = request.port_id.clone();
    managed.platforms = vec![platform];
    managed.executable_hints = std::collections::BTreeMap::from([(
        platform,
        vec![
            reviewed_player
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into(),
        ],
    )]);
    managed.release.asset_hints =
        std::collections::BTreeMap::from([(platform, vec!["runtime.zip".into()])]);
    document.ports.push(managed);
    service.catalog = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap();
    assert_eq!(
        service
            .discover_setup_launch_targets(&request.port_id, &pending.id)
            .unwrap()
            .recommended_executable,
        Some(reviewed_player)
    );
}

#[test]
fn retained_restricted_registration_survives_removal_from_the_current_directory() {
    let (_temporary, mut service, request) = fixture();
    restrict_download(
        &mut service,
        "Fresh acquisition needs upstream permission review.",
    );
    let working = request.destination_parent.join("existing-permitted-copy");
    fs::create_dir(&working).unwrap();
    let executable = crate::test_fixture::build_probe(&working);
    let preview = service
        .preview_user_selected_runtime(&request.port_id, &executable, &working, &[])
        .unwrap();
    let authorization = service
        .authorize_user_selected_runtime(
            &request.port_id,
            &executable,
            &working,
            &[],
            &preview.preview_sha256,
        )
        .unwrap();
    let registered = service
        .register_user_selected_runtime(
            &request.port_id,
            &executable,
            &working,
            &[],
            &authorization.token,
        )
        .unwrap();
    service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#).unwrap();
    let projected = service
        .catalog_with_registered_listings(
            service.catalog.clone(),
            &service.library.connection().unwrap(),
        )
        .unwrap();
    assert_eq!(projected.listing_document().format_version, 2);
    assert!(
        projected
            .listing(&request.port_id)
            .unwrap()
            .download_block_reason
            .is_some()
    );
    assert_eq!(
        service.listing_statuses().unwrap()[0]
            .status
            .external_runtime
            .as_ref()
            .unwrap()
            .id,
        registered.id
    );
    let retained_url = projected
        .listing(&request.port_id)
        .unwrap()
        .project_url
        .clone();
    assert!(service.is_reviewed_resource_url(&retained_url).unwrap());
    let mut current_listing = projected.listing(&request.port_id).unwrap().clone();
    current_listing.project_url = "https://github.com/owner/current-project".into();
    service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
        .unwrap()
        .with_listing_document(crate::CatalogListingDocument {
            format_version: 2,
            listings: vec![current_listing],
        })
        .unwrap();
    assert!(!service.is_reviewed_resource_url(&retained_url).unwrap());
    assert!(
        service
            .is_reviewed_resource_url("https://github.com/owner/current-project")
            .unwrap()
    );
    service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#).unwrap();
    let removal = service.preview_external_removal(&request.port_id).unwrap();
    let authorization = service
        .authorize_external_removal(&request.port_id, &removal.preview_sha256)
        .unwrap();
    service
        .remove_external_runtime(&request.port_id, &authorization.token)
        .unwrap();
    assert!(!service.is_reviewed_resource_url(&retained_url).unwrap());
    assert!(executable.exists());
}

#[test]
fn retained_restricted_pending_setup_survives_a_legacy_current_directory() {
    let (_temporary, mut service, request) = fixture();
    restrict_download(
        &mut service,
        "Fresh acquisition needs upstream permission review.",
    );
    // A retained row can outlive the current catalog that described it. This
    // constructs that accepted row, rather than bypassing the acquisition API.
    let (pending, _stage, _) = intent(&service, &request);
    service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#).unwrap();
    let projected = service
        .catalog_with_registered_listings(
            service.catalog.clone(),
            &service.library.connection().unwrap(),
        )
        .unwrap();
    assert_eq!(projected.listing_document().format_version, 2);
    assert_eq!(
        projected
            .listing(&request.port_id)
            .unwrap()
            .download_block_reason,
        pending.listing.download_block_reason
    );
    assert_eq!(service.listing_statuses().unwrap().len(), 1);
    assert!(
        service
            .is_reviewed_resource_url(&pending.listing.project_url)
            .unwrap()
    );
    let mut current_listing = pending.listing.clone();
    current_listing.project_url = "https://github.com/owner/current-project".into();
    service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
        .unwrap()
        .with_listing_document(crate::CatalogListingDocument {
            format_version: 2,
            listings: vec![current_listing],
        })
        .unwrap();
    assert!(
        !service
            .is_reviewed_resource_url(&pending.listing.project_url)
            .unwrap()
    );
    assert!(
        service
            .is_reviewed_resource_url("https://github.com/owner/current-project")
            .unwrap()
    );
    service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#).unwrap();
    service
        .forget_pending_setup(&pending.port_id, &pending.id)
        .unwrap();
    assert!(
        !service
            .is_reviewed_resource_url(&pending.listing.project_url)
            .unwrap()
    );
}

#[test]
fn catalog_setup_browser_handoff_uses_only_the_matching_retained_record() {
    let (_temporary, mut service, request) = fixture();
    let mut listing = service.catalog.listing(&request.port_id).unwrap().clone();
    let setup = "https://github.com/owner/game/wiki/old-setup";
    let help = "https://github.com/owner/game/blob/v1/guide.md";
    listing.setup_url = Some(setup.into());
    listing.manual_setup = Some(
        serde_json::from_value(json!({
            "steps": [{"title":"Set up the game","instruction":"Keep the data folder."}],
            "warnings": [],
            "help_url":help
        }))
        .unwrap(),
    );
    let set_directory = |service: &mut PortcoveService, listing| {
        service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
            .unwrap()
            .with_listing_document(crate::CatalogListingDocument {
                format_version: 1,
                listings: vec![listing],
            })
            .unwrap();
    };
    set_directory(&mut service, listing.clone());
    let (pending, _stage, _) = intent(&service, &request);
    let replacement = "https://github.com/owner/game/wiki/new-installer";
    listing.setup_url = Some(replacement.into());
    listing.manual_setup = None;
    set_directory(&mut service, listing);

    for url in [setup, help, pending.artifact.release_url.as_str()] {
        assert!(!service.is_reviewed_resource_url(url).unwrap());
        assert_eq!(
            service
                .pending_setup_resource(&pending.port_id, &pending.id, url)
                .unwrap(),
            url,
        );
    }
    for url in [
        replacement,
        &pending.artifact.download_url,
        "https://github.com/owner/game/releases/tag/v2",
        "https://github.com/owner/another/releases/tag/v1",
    ] {
        assert!(
            service
                .pending_setup_resource(&pending.port_id, &pending.id, url)
                .is_err()
        );
    }
    assert!(
        service
            .pending_setup_resource(&pending.port_id, "stale-id", setup)
            .is_err()
    );
    assert!(
        service
            .pending_setup_resource("other-port", &pending.id, setup)
            .is_err()
    );
    service
        .forget_pending_setup(&pending.port_id, &pending.id)
        .unwrap();
    assert!(
        service
            .pending_setup_resource(&pending.port_id, &pending.id, setup)
            .is_err()
    );
}

#[tokio::test]
async fn catalog_setup_browser_handoff_rechecks_the_exact_fresh_package() {
    let (_temporary, service, request) = fixture();
    let upstream = GithubFixture::new(
        archive(),
        Some(format!("sha256:{}", "a".repeat(64))),
        Some(format!("{}  game.zip\n", "b".repeat(64))),
    );
    let provider = CatalogDownloadProvider::Github(upstream.provider.clone());
    let expected = "https://github.com/owner/game/releases/tag/v1.0";
    assert!(!service.is_reviewed_resource_url(expected).unwrap());
    assert_eq!(
        service
            .catalog_download_release_notes_inner(
                &request.port_id,
                &request.release_id,
                &request.asset_id,
                expected,
                Some(&provider),
            )
            .await
            .unwrap(),
        expected,
    );
    assert_eq!(upstream.requests.load(Ordering::SeqCst), 2);
    let preview_error = service
        .catalog_download_preview_with_provider(&request, &upstream.provider)
        .await
        .unwrap_err();
    assert!(
        preview_error
            .message
            .contains("conflicts with its checksum sidecar"),
        "{preview_error}"
    );
    assert!(
        service
            .catalog_download_release_notes_inner(
                &request.port_id,
                &request.release_id,
                &request.asset_id,
                "https://github.com/owner/game/releases/tag/v2",
                Some(&provider),
            )
            .await
            .is_err()
    );
    assert!(
        service
            .catalog_download_release_notes_inner(
                &request.port_id,
                &request.release_id,
                &99.into(),
                expected,
                Some(&provider),
            )
            .await
            .is_err()
    );
}

#[tokio::test]
async fn authored_download_restriction_blocks_options_preview_and_mutation_before_network() {
    let (_temporary, mut service, request) = fixture();
    let upstream = GithubFixture::new(archive(), None, None);
    let reason = "This release needs an attributable upstream component permission.";
    restrict_download(&mut service, reason);
    let options = service
        .catalog_download_candidates(&request.port_id)
        .await
        .unwrap();
    assert!(!options.allowed);
    assert_eq!(options.reason.as_deref(), Some(reason));
    assert!(options.candidates.is_empty());
    assert!(options.coverage.is_none());
    let error = service
        .catalog_download_preview_with_provider(&request, &upstream.provider)
        .await
        .unwrap_err();
    assert_eq!(error.message, reason);
    let error = service
        .download_catalog_package_with_provider(
            &request,
            &"a".repeat(64),
            |_| {},
            &upstream.provider,
        )
        .await
        .unwrap_err();
    assert_eq!(error.message, reason);
    assert_eq!(upstream.requests.load(Ordering::SeqCst), 0);
    assert_eq!(
        fs::read_dir(&request.destination_parent).unwrap().count(),
        0
    );
    assert!(service.pending_setups().unwrap().is_empty());
}

async fn assert_embedded_player_download_holds(ids: &[&str]) {
    assert_embedded_listing_download_holds(ids, true).await;
}

async fn assert_embedded_listing_download_holds(ids: &[&str], expected_manual_setup: bool) {
    assert_embedded_download_holds(ids, expected_manual_setup, None).await;
}

async fn assert_embedded_download_holds(
    ids: &[&str],
    expected_manual_setup: bool,
    expected_provider: Option<crate::ReleaseSource>,
) {
    for &id in ids {
        let (_temporary, mut service, mut request) = fixture();
        service.catalog = Catalog::embedded().unwrap();
        request.port_id = id.into();
        let expected_provider = expected_provider.or_else(|| {
            service
                .catalog
                .assert_generated_registration(id)
                .then_some(crate::ReleaseSource::UserPrepared)
        });
        assert_eq!(
            service
                .catalog
                .port(id)
                .ok()
                .map(|port| port.release.provider),
            expected_provider,
            "{id}"
        );
        assert_eq!(
            service.catalog.listing(id).unwrap().manual_setup.is_some(),
            expected_manual_setup
        );
        let reason = service
            .catalog
            .listing(id)
            .unwrap()
            .download_block_reason
            .clone()
            .unwrap();
        let upstream = GithubFixture::new(archive(), None, None);
        let options = service
            .catalog_download_options_with_provider(id, None, None, Some(&upstream.provider))
            .await
            .unwrap();
        assert!(!options.allowed);
        assert_eq!(options.reason.as_deref(), Some(reason.as_str()));
        assert!(options.candidates.is_empty());
        assert!(options.coverage.is_none());
        let error = service
            .catalog_download_preview_with_provider(&request, &upstream.provider)
            .await
            .unwrap_err();
        assert_eq!(error.message, reason);
        let error = service
            .download_catalog_package_with_provider(
                &request,
                &"a".repeat(64),
                |_| {},
                &upstream.provider,
            )
            .await
            .unwrap_err();
        assert_eq!(error.message, reason);
        assert_eq!(upstream.requests.load(Ordering::SeqCst), 0);
        assert_eq!(
            fs::read_dir(&request.destination_parent).unwrap().count(),
            0
        );
        assert!(service.pending_setups().unwrap().is_empty());
    }
}

/// A held user-prepared listing is refused before any network request. The
/// listings come from the embedded data: a user-prepared integration whose
/// listing has a whole download hold and no permit.
#[tokio::test]
async fn held_user_prepared_listings_refuse_downloads_before_network() {
    let catalog = Catalog::embedded().unwrap();
    let held: Vec<&str> = catalog
        .listings()
        .iter()
        .filter(|listing| {
            catalog
                .port(&listing.id)
                .is_ok_and(|port| port.release.provider == crate::ReleaseSource::UserPrepared)
                && listing.restrictions.iter().any(|restriction| {
                    restriction.effect == crate::RestrictionEffect::Hold
                        && restriction
                            .operations
                            .contains(&crate::RestrictedOperation::Download)
                        && restriction.scope.is_whole()
                })
                && !listing
                    .restrictions
                    .iter()
                    .any(|restriction| restriction.effect == crate::RestrictionEffect::Permit)
        })
        .map(|listing| listing.id.as_str())
        .collect();
    assert!(!held.is_empty());
    assert_embedded_download_holds(&held, true, Some(crate::ReleaseSource::UserPrepared)).await;
}

/// Embedded listings that keep a whole download hold but permit their reviewed
/// files (#8538, #1422): (port, [(host, release tag, SHA-256, asset name)]).
type ReviewedHostFile = (Platform, &'static str, &'static str, &'static str);

const REVIEWED_EMBEDDED_PERMITS: &[(&str, &[ReviewedHostFile])] = &[
    (
        "chameleon-twist-recompiled",
        &[(
            Platform::WindowsX86_64,
            "v0.1",
            "8e705d3826ab413afac92ea753d7f11dbc93be9ea507a3ef86bb6003019b5c56",
            "ChameleonTwistJPRecompiled.zip",
        )],
    ),
    (
        "grand-theft-auto-san-andreas-unity",
        &[
            (
                Platform::WindowsX86_64,
                "v4.0",
                "3cf2f15827d154d172fa259117e0699fc344ab5157a1a134288820361fe27eab",
                "SanAndreasUnity-4.0-windows.zip",
            ),
            (
                Platform::LinuxX86_64,
                "v4.0",
                "fb135b7f080517393af0b17d5c1ced9ae44951b31cfdc907eb7ed851df48859a",
                "SanAndreasUnity-4.0-linux.zip",
            ),
        ],
    ),
    (
        "linewars-ii-sdl3",
        &[
            (
                Platform::WindowsX86_64,
                "v1.0.0",
                "5bfededd432f529ab84780c07ba1f1a970708a9c7817998a52ef0b5e844b5ef8",
                "LineWars2-SDL3-v1.0.0-win64.zip",
            ),
            (
                Platform::LinuxX86_64,
                "v1.0.0",
                "8166787cd8a76cfa349ea35b59c3ef8b7d6624dcabe4c67097149bb9c077ac20",
                "LineWars2-SDL3-v1.0.0-linux-x86_64.tar.gz",
            ),
        ],
    ),
];

/// A reviewed file is offered only when the provider reports its exact
/// SHA-256; other bytes under the same tag and name stay withheld, and the
/// downloaded bytes decide the download.
#[tokio::test]
async fn reviewed_embedded_permits_offer_only_their_exact_files() {
    let Ok(host) = Platform::current() else {
        return;
    };
    for (id, files) in REVIEWED_EMBEDDED_PERMITS {
        let Some((_, tag, reviewed, name)) = files.iter().find(|file| file.0 == host) else {
            continue;
        };
        let catalog = Catalog::embedded().unwrap();
        let listing = catalog.listing(id).unwrap();
        let explanation = listing.download_block_reason.clone().unwrap();
        let repository = crate::release::catalog_download_repository(
            listing
                .release_url
                .as_deref()
                .unwrap_or(&listing.project_url),
        )
        .unwrap();
        let bytes = archive();
        let actual = crate::signed_catalog::digest(&bytes);
        assert_ne!(actual, *reviewed);
        // (provider digest, offered, refusal of these non-reviewed bytes)
        let cases = [
            (
                Some(*reviewed),
                true,
                "downloaded package failed SHA-256 verification",
            ),
            (Some(actual.as_str()), false, ""),
            (None, true, explanation.as_str()),
        ];
        for (digest, offered, refusal) in cases {
            let (_temporary, mut service, mut request) = fixture();
            service.catalog = catalog.clone();
            request.port_id = (*id).into();
            let github = GithubFixture::for_repository(
                &repository,
                bytes.clone(),
                digest.map(|digest| format!("sha256:{digest}")),
                None,
            );
            github.assets.lock().unwrap()[0]["name"] = json!(name);
            github.releases.lock().unwrap()[0]["tag_name"] = json!(tag);
            let options = service
                .catalog_download_options_with_provider(id, None, None, Some(&github.provider))
                .await
                .unwrap();
            assert!(github.requests.load(Ordering::SeqCst) > 0, "{id}");
            let names: Vec<_> = options.candidates.iter().map(|c| c.name.as_str()).collect();
            if !offered {
                assert!(names.is_empty(), "{id}");
                assert!(
                    options
                        .coverage
                        .unwrap()
                        .limitations
                        .contains(&format!("{name}: {explanation}")),
                    "{id}"
                );
                continue;
            }
            assert!(options.allowed, "{id} {:?}", options.reason);
            assert_eq!(names, [*name], "{id}");
            // A provider digest decides only the offer; these bytes are not the
            // reviewed file, so the download is refused before publication.
            let preview = service
                .catalog_download_preview_with_provider(&request, &github.provider)
                .await
                .unwrap();
            let error = service
                .download_catalog_package_with_provider(
                    &request,
                    &preview.preview_sha256,
                    |_| {},
                    &github.provider,
                )
                .await
                .unwrap_err();
            assert_eq!(error.message, refusal, "{id}");
            assert_eq!(
                fs::read_dir(&request.destination_parent).unwrap().count(),
                0,
                "{id}"
            );
        }
    }
}

#[tokio::test]
async fn embedded_cannonball_listing_routes_keep_download_hold_before_network() {
    assert_embedded_player_download_holds(&["cannonball-outrun", "cannonball-dx-outrun"]).await;
}

#[tokio::test]
async fn embedded_psx_permitted_players_keep_download_hold_before_network() {
    assert_embedded_player_download_holds(&[
        "mstan-battle-arena-toshinden-recomp",
        "novapowers0-bloody-roar-ii-recomp",
    ])
    .await;
}

#[tokio::test]
async fn embedded_mmx_source_player_keeps_package_hold_before_network() {
    assert_embedded_player_download_holds(&["mega-man-x-snes-recomp"]).await;
}

#[tokio::test]
async fn embedded_retained_acquisition_holds_refuse_before_network() {
    assert_embedded_listing_download_holds(
        &["pokemon-yellow-recomp", "zelda-link-s-awakening-dx-hd"],
        false,
    )
    .await;
    assert_embedded_player_download_holds(&[
        "star-wars-shadows-of-the-empire-n64-sote-recomp",
        "egg-of-time-chrono-trigger-nds",
        "star-wars-tie-fighter-opentie",
        "destinity13-timesplitters-2-ps2-slus20314-native-linux",
    ])
    .await;
}

#[tokio::test]
async fn gitlab_listings_offer_upstream_release_downloads() {
    let ids = [
        "mario-kart-64-mariokart64recomp",
        "star-fox-64-starfox64recomp",
    ];
    assert_embedded_listing_downloads_offered(&ids);
    // Both now install their managed Windows route from an exactly pinned GitLab package file.
    let catalog = Catalog::embedded().unwrap();
    for id in ids {
        let port = catalog.port(id).unwrap();
        assert_eq!(port.adapter, crate::AdapterKind::NativePortable, "{id}");
        assert_eq!(
            port.release.provider,
            crate::ReleaseSource::DirectManifest,
            "{id}"
        );
        assert!(
            port.release.direct[&Platform::WindowsX86_64]
                .url
                .starts_with("https://gitlab.com/api/v4/projects/"),
            "{id}"
        );
        assert_eq!(port.platforms, vec![Platform::WindowsX86_64], "{id}");
    }
}

#[tokio::test]
async fn embedded_ps1_selected_package_permission_holds_refuse_before_network() {
    assert_embedded_player_download_holds(&[
        "rage-racer-rage-racer-pc",
        "x-men-mutant-academy-2-xmen-mutant-academy-2-pc",
    ])
    .await;
}

#[tokio::test]
async fn embedded_vandal_component_permission_hold_refuses_before_network() {
    assert_embedded_listing_download_holds(&["vandal-hearts-vandalhearts-pcport"], false).await;
}

#[tokio::test]
async fn embedded_skate3_package_use_hold_refuses_before_network() {
    assert_embedded_listing_download_holds(&["skate-3-recomp"], true).await;
}

#[tokio::test]
async fn embedded_dprecomp_shader_component_hold_refuses_before_network() {
    assert_embedded_listing_download_holds(&["deadly-premonition-dprecomp"], true).await;
}

#[tokio::test]
async fn embedded_kameo_linked_binary_permission_hold_refuses_before_network() {
    assert_embedded_listing_download_holds(&["kameo-repowered"], true).await;
}

#[tokio::test]
async fn embedded_ackman_translation_component_hold_refuses_before_network() {
    assert_embedded_listing_download_holds(&["go-go-ackman-go-go-ackman-recompiled"], true).await;
}

#[tokio::test]
async fn newly_restricted_listing_invalidates_an_earlier_download_review_without_publication() {
    let (_temporary, mut service, request) = fixture();
    let upstream = GithubFixture::new(archive(), None, None);
    let preview = service
        .catalog_download_preview_with_provider(&request, &upstream.provider)
        .await
        .unwrap();
    let before = upstream.requests.load(Ordering::SeqCst);
    restrict_download(
        &mut service,
        "Recheck the changed upstream permission before downloading.",
    );
    assert!(
        service
            .download_catalog_package_with_provider(
                &request,
                &preview.preview_sha256,
                |_| {},
                &upstream.provider
            )
            .await
            .is_err()
    );
    assert_eq!(upstream.requests.load(Ordering::SeqCst), before);
    assert!(!preview.destination_path.exists());
    assert!(service.pending_setups().unwrap().is_empty());
}

struct GithubFixture {
    provider: GithubReleaseProvider,
    repository_identity: Arc<Mutex<Option<Value>>>,
    assets: Arc<Mutex<Vec<Value>>>,
    releases: Arc<Mutex<Vec<Value>>>,
    release_assets: Arc<Mutex<HashMap<u64, Vec<Value>>>>,
    requests: Arc<AtomicUsize>,
    stopped: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl GithubFixture {
    fn new(bytes: Vec<u8>, digest: Option<String>, sidecar: Option<String>) -> Self {
        Self::for_repository("owner/game", bytes, digest, sidecar)
    }

    fn for_repository(
        repository: &str,
        bytes: Vec<u8>,
        digest: Option<String>,
        sidecar: Option<String>,
    ) -> Self {
        Self::for_api_repository(&format!("repos/{repository}"), bytes, digest, sidecar)
    }

    fn for_api_repository(
        api_repository: &str,
        bytes: Vec<u8>,
        digest: Option<String>,
        sidecar: Option<String>,
    ) -> Self {
        let repository_path = format!("/{api_repository}");
        let release_path = format!("{repository_path}/releases");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let mut inventory = vec![json!({ "id":11,"name":"game.zip","size":bytes.len(),
            "browser_download_url":format!("{origin}/download/game.zip"),"digest":digest })];
        if let Some(sidecar) = &sidecar {
            inventory.push(
                json!({"id":12,"name":"game.zip.sha256","size":sidecar.len(),
                "browser_download_url":format!("{origin}/download/game.zip.sha256"),"digest":null}),
            );
        }
        let assets = Arc::new(Mutex::new(inventory));
        let repository_identity = Arc::new(Mutex::new(None::<Value>));
        let releases = Arc::new(Mutex::new(vec![
            json!({"id":7,"tag_name":"v1.0","draft":false,"prerelease":false,"published_at":null,"assets":[]}),
        ]));
        let release_assets: Arc<Mutex<HashMap<u64, Vec<Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let stopped = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(AtomicUsize::new(0));
        let (thread_assets, thread_stopped, thread_requests) =
            (assets.clone(), stopped.clone(), requests.clone());
        let (thread_releases, thread_release_assets) = (releases.clone(), release_assets.clone());
        let thread_identity = repository_identity.clone();
        let worker = thread::spawn(move || {
            while !thread_stopped.load(Ordering::SeqCst) {
                let mut stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(error) => panic!("fixture accept: {error}"),
                };
                // Windows accepted sockets can inherit the polling listener's
                // nonblocking mode. Serve each request with bounded blocking I/O.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = [0; 8192];
                let size = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..size]);
                let path = request
                    .lines()
                    .next()
                    .unwrap()
                    .split_whitespace()
                    .nth(1)
                    .unwrap();
                thread_requests.fetch_add(1, Ordering::SeqCst);
                let url = reqwest::Url::parse(&format!("http://fixture.test{path}")).unwrap();
                let query = url.query_pairs().collect::<HashMap<_, _>>();
                let page: usize = query
                    .get("page")
                    .map(|value| value.parse().unwrap())
                    .unwrap_or(1);
                let page_size: usize = query
                    .get("per_page")
                    .map(|value| value.parse().unwrap())
                    .unwrap_or(100);
                let page_bytes = |values: &[Value]| {
                    serde_json::to_vec(
                        &values
                            .iter()
                            .skip((page - 1) * page_size)
                            .take(page_size)
                            .collect::<Vec<_>>(),
                    )
                    .unwrap()
                };
                // Deliberately omit embedded assets: the dedicated, paginated
                // endpoint is the complete checksum authority, including sidecars.
                let body = if path == repository_path {
                    serde_json::to_vec(&*thread_identity.lock().unwrap()).unwrap()
                } else if path.contains("/assets?") {
                    let release_id: u64 = url.path().rsplit('/').nth(1).unwrap().parse().unwrap();
                    let inventory = thread_release_assets
                        .lock()
                        .unwrap()
                        .get(&release_id)
                        .cloned()
                        .unwrap_or_else(|| thread_assets.lock().unwrap().clone());
                    page_bytes(&inventory)
                } else if path == format!("{release_path}/7") {
                    serde_json::to_vec(&thread_releases.lock().unwrap()[0]).unwrap()
                } else if path.starts_with(&format!("{release_path}?")) {
                    page_bytes(&thread_releases.lock().unwrap())
                } else if path == format!("{release_path}/assets/11") {
                    assert!(
                        request
                            .to_ascii_lowercase()
                            .contains("accept: application/octet-stream")
                    );
                    bytes.clone()
                } else if path == format!("{release_path}/assets/12") {
                    assert!(
                        request
                            .to_ascii_lowercase()
                            .contains("accept: application/octet-stream")
                    );
                    sidecar.clone().unwrap().into_bytes()
                } else if path == "/download/game.zip" {
                    assert!(
                        !release_path.starts_with("/repositories/"),
                        "numeric releases must not use a name-based transfer"
                    );

                    bytes.clone()
                } else if path == "/download/game.zip.sha256" {
                    assert!(
                        !release_path.starts_with("/repositories/"),
                        "numeric releases must not use a name-based sidecar"
                    );
                    sidecar.clone().unwrap().into_bytes()
                } else {
                    panic!("unexpected fixture request: {path}")
                };
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                if stream.write_all(header.as_bytes()).is_ok() {
                    let _ = stream.write_all(&body);
                }
            }
        });
        Self {
            provider: GithubReleaseProvider::with_api_root(origin).unwrap(),
            repository_identity,
            assets,
            releases,
            release_assets,
            requests,
            stopped,
            worker: Some(worker),
        }
    }
}

impl Drop for GithubFixture {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}

#[tokio::test]
async fn channel_selection_reaches_beyond_recent_history_without_browsing_every_release() {
    for channel in [
        ReleaseChannel::Stable,
        ReleaseChannel::Beta,
        ReleaseChannel::Rolling,
    ] {
        let github = GithubFixture::new(archive(), None, None);
        *github.releases.lock().unwrap() = (1..=120)
            .map(|id| json!({
                "id":id,
                "tag_name":if channel == ReleaseChannel::Rolling && id == 115 { "nightly".into() } else { format!("v{id}") },
                // Preview's only published release is the prerelease, so it
                // must read the whole history to rule out a newer stable one.
                "draft":channel == ReleaseChannel::Beta && id != 115,
                "prerelease":if channel == ReleaseChannel::Stable { id < 115 } else { channel == ReleaseChannel::Beta && id == 115 },
                "published_at":null,"assets":[]
            }))
            .collect();
        let (candidates, coverage, summaries, selected) = github
            .provider
            .catalog_download_options("owner/game", None, channel, Some("nightly"), &[])
            .await
            .unwrap();
        assert_eq!(selected, Some(115), "{channel:?}");
        assert_eq!(candidates[0].release_id, 115);
        // The recent ten plus the selected channel release; Preview's recent
        // ten are drafts, which are never listed.
        let listed = if channel == ReleaseChannel::Beta {
            1
        } else {
            11
        };
        assert_eq!(summaries.len(), listed, "{channel:?}: listed releases");
        assert_eq!(summaries.last().unwrap().id, 115);
        assert!(
            !coverage.release_history_complete,
            "history browsing stays bounded"
        );
        assert_eq!(coverage.release_limit, 10);
        assert_eq!(coverage.releases_checked, 1);
        assert_eq!(github.requests.load(Ordering::SeqCst), 4);
    }
}

#[tokio::test]
async fn preview_takes_the_stable_release_only_after_reading_history_for_a_prerelease() {
    let github = GithubFixture::new(archive(), None, None);
    *github.releases.lock().unwrap() = (1..=120)
        .map(|id| json!({"id":id,"tag_name":format!("v{id}.0"),"draft":false,"prerelease":false,"published_at":null,"assets":[]}))
        .collect();
    let (_, coverage, summaries, selected) = github
        .provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Beta, None, &[])
        .await
        .unwrap();
    // #9702: an older prerelease could be newer than the window's stable
    // releases, so Preview reads the history (two pages) before offering the
    // newest stable release.
    assert_eq!(selected, Some(1));
    assert_eq!(summaries.len(), 10);
    assert!(!coverage.release_history_complete);
    assert_eq!(github.requests.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn bounded_discovery_does_not_claim_no_assets_when_older_releases_are_unchecked() {
    let github = GithubFixture::new(archive(), None, None);
    let older_asset = github.assets.lock().unwrap()[0].clone();
    github.assets.lock().unwrap().clear();
    *github.releases.lock().unwrap() = (1..=11)
        .map(|id| json!({"id":id,"tag_name":format!("v{id}"),"draft":false,"prerelease":false,"published_at":null,"assets":[]}))
        .collect();
    github
        .release_assets
        .lock()
        .unwrap()
        .insert(11, vec![older_asset]);

    let (candidates, coverage, _, _) = github
        .provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None, &[])
        .await
        .unwrap();
    assert!(candidates.is_empty());
    assert_eq!(coverage.releases_checked, 1);
    assert!(!coverage.release_history_complete);
    assert!(coverage.candidates_complete);
    let reason = coverage.reason(true).unwrap();
    assert!(reason.contains("in the recent releases checked here"));
    assert!(reason.contains("Older downloads may be available"));
    // One release page and the selected complete empty inventory. The older package
    // remains outside the bounded query, not asserted absent.
    assert_eq!(github.requests.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn selection_inspects_one_release_instead_of_combining_packages_across_history() {
    let github = GithubFixture::new(archive(), None, None);
    let asset = github.assets.lock().unwrap()[0].clone();
    *github.assets.lock().unwrap() = (1..=75)
        .map(|id| {
            let mut value = asset.clone();
            value["id"] = json!(id);
            value["name"] = json!(format!("game-{id}.zip"));
            value
        })
        .collect();
    *github.releases.lock().unwrap() = (7..=9)
        .map(|id| json!({"id":id,"tag_name":format!("v{id}"),"draft":false,"prerelease":false,"published_at":null,"assets":[]}))
        .collect();

    let (candidates, coverage, _, _) = github
        .provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None, &[])
        .await
        .unwrap();
    assert_eq!(candidates.len(), 75);
    assert_eq!(coverage.releases_checked, 1);
    assert!(coverage.release_history_complete);
    assert!(coverage.candidates_complete);
    assert!(coverage.reason(false).is_none());
    assert_eq!(candidates.last().unwrap().release_id, 7);
    assert_eq!(github.requests.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn discovery_completeness_requires_the_end_of_each_selected_asset_inventory() {
    for count in [1, 200, 201, 1_000, 1_001] {
        let github = GithubFixture::new(archive(), None, None);
        let asset = github.assets.lock().unwrap()[0].clone();
        *github.assets.lock().unwrap() = (1..=count)
            .map(|id| {
                let mut value = asset.clone();
                value["id"] = json!(id);
                value["name"] = json!(format!("game-{id}.zip"));
                value
            })
            .collect();
        let result = github
            .provider
            .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None, &[])
            .await;
        // GitHub allows at most 1,000 assets per release; more is malformed.
        if count > 1_000 {
            assert!(
                result
                    .unwrap_err()
                    .message
                    .contains("1,000-asset release inventory")
            );
        } else {
            let (candidates, coverage, _, _) = result.unwrap();
            assert_eq!(candidates.len(), count);
            assert_eq!(coverage.releases_checked, 1);
            assert!(coverage.release_history_complete);
            assert!(coverage.candidates_complete);
            assert!(coverage.reason(false).is_none());
        }
    }
}

#[tokio::test]
async fn download_without_published_digest_retains_honest_provenance_and_non_owning_handoff() {
    let (_temporary, mut service, request) = fixture();
    let mut listing = service.catalog.listing(&request.port_id).unwrap().clone();
    listing.original_game = Catalog::embedded()
        .unwrap()
        .listing("chameleon-twist-recompiled")
        .unwrap()
        .original_game
        .clone();
    listing.official_setup_id = Some("chameleon-twist-jp-recompiled".into());
    listing.mod_portals.push(crate::ListingModPortal {
        id: "community".into(),
        site: crate::ModPortalSite::CommunitySite,
        name: "Game mods".into(),
        url: "https://mods.example.com/".into(),
        instructions: "Read the community instructions.".into(),
    });
    service.catalog = service
        .catalog
        .with_listing_document(crate::CatalogListingDocument {
            format_version: 18,
            listings: vec![listing],
        })
        .unwrap();
    assert_eq!(
        service
            .preview_mod_handoff(&request.port_id)
            .unwrap()
            .external_mod_portals
            .len(),
        1
    );
    let bytes = archive();
    let expected = crate::signed_catalog::digest(&bytes);
    let github = GithubFixture::new(bytes, None, None);
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    assert!(preview.artifact.sha256.is_none());
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    assert_eq!(pending.state, PendingSetupState::Downloaded);
    assert_eq!(pending.archive_sha256, expected);
    assert!(pending.artifact.sha256.is_none());
    assert!(pending.path.join("readme.txt").is_file());
    // Publication stores the format earlier releases read: no record format
    // field (format 1) and no stage. `artifact-obtained` is the read-time
    // stage only, so a later rollback to an earlier release keeps working.
    let raw = service
        .library
        .connection()
        .unwrap()
        .query_row(
            "SELECT record_json FROM catalog_downloads WHERE port_id=?1",
            [&pending.port_id],
            |row| row.get::<_, String>(0),
        )
        .unwrap();
    // The released reader's own parse accepts the real publication row.
    assert!(super::stage::tests::released_reader_accepts(&raw), "{raw}");
    let stored: Value = serde_json::from_str(&raw).unwrap();
    assert!(stored.get("format_version").is_none(), "{stored}");
    assert!(stored.get("progress").is_none(), "{stored}");
    assert!(stored["listing"].get("mod_portals").is_none(), "{stored}");
    assert!(
        stored["listing"].get("official_setup_id").is_none(),
        "{stored}"
    );
    let mut invalid = pending.clone();
    invalid.listing.official_setup_id = Some("chameleon-twist-jp-recompiled".into());
    assert!(validate_record(&invalid).is_err());
    assert_eq!(
        pending.stage_kind(),
        Some(crate::PendingSetupStageKind::ArtifactObtained)
    );
    assert_eq!(
        service
            .pending_setup_folder(&pending.port_id, &pending.id)
            .unwrap(),
        pending.path
    );
    assert!(service.library.all_installs().unwrap().is_empty());
    assert!(service.require_no_pending_setup(&pending.port_id).is_err());
    let reopened = PortcoveService::new(service.library.clone()).unwrap();
    assert!(reopened.catalog.listing(&pending.port_id).is_err());
    let handoff = reopened.preview_mod_handoff(&pending.port_id).unwrap();
    assert!(handoff.external_mod_portals.is_empty());
    let local_page = crate::LocalModPage {
        name: "My mod website".into(),
        url: "https://example.org/my-mods".into(),
    };
    let saved = reopened
        .set_mod_portal_preferences(
            &pending.port_id,
            0,
            crate::ModPortalChoices {
                local_page: Some(local_page.clone()),
                hidden_sources: vec![],
            },
        )
        .unwrap();
    assert!(saved.mod_portal_preferences.automatic_sources.is_empty());
    let resumed = PortcoveService::new(service.library.clone()).unwrap();
    let handoff = resumed.preview_mod_handoff(&pending.port_id).unwrap();
    assert!(!handoff.supported);
    let [portal] = handoff.external_mod_portals.as_slice() else {
        panic!("the pending setup should show only the player's mod website");
    };
    assert_eq!(portal.url, local_page.url);
    assert!(!portal.browse_available);
    let reset = resumed
        .set_mod_portal_preferences(
            &pending.port_id,
            saved.mod_portal_preferences.preferences.revision,
            crate::ModPortalChoices::default(),
        )
        .unwrap();
    assert!(reset.external_mod_portals.is_empty());
    let snapshot = reopened.workspace_snapshot(10).unwrap();
    assert_eq!(
        snapshot.pending_setups.as_slice(),
        std::slice::from_ref(&pending)
    );
    assert!(
        snapshot
            .listing_catalog
            .unwrap()
            .listings
            .iter()
            .any(|listing| listing.id == pending.port_id)
    );
    assert!(
        reopened
            .artwork(&pending.port_id, crate::ArtworkSlot::Cover)
            .is_ok()
    );
    fs::write(pending.path.join("player-save.dat"), b"my save").unwrap();
    assert!(
        reopened
            .forget_pending_setup(&pending.port_id, "stale-id")
            .is_err()
    );
    reopened
        .forget_pending_setup(&pending.port_id, &pending.id)
        .unwrap();
    assert!(reopened.pending_setups().unwrap().is_empty());
    assert!(reopened.preview_mod_handoff(&pending.port_id).is_err());
    assert_eq!(
        fs::read(pending.path.join("player-save.dat")).unwrap(),
        b"my save"
    );
    assert!(pending.path.join("readme.txt").exists());
}

#[tokio::test]
async fn sevenz_download_extracts_inert_payload_and_never_publishes_crc_or_cancel_failures() {
    for mode in ["valid", "crc", "cancel"] {
        let (_temporary, service, request) = fixture();
        let bytes = if mode == "crc" {
            crate::archive::sevenz::bad_crc_fixture()
        } else {
            crate::archive::sevenz::inert_fixture()
        };
        // The complete outer digest is authentic even in the damaged-payload
        // case: the inner decoder's integrity failure must still prevent publication.
        let digest = format!("sha256:{}", crate::signed_catalog::digest(&bytes));
        let github = GithubFixture::new(bytes, Some(digest), None);
        github.assets.lock().unwrap()[0]["name"] = json!("player-windows-x64.7z");
        let preview = service
            .catalog_download_preview_with_provider(&request, &github.provider)
            .await
            .unwrap();
        assert!(preview.artifact.can_extract);
        assert_eq!(preview.artifact.name, "player-windows-x64.7z");
        let mut cancelled = false;
        let result = service
            .download_catalog_package_with_provider(
                &request,
                &preview.preview_sha256,
                |event| {
                    if mode == "cancel"
                        && !cancelled
                        && matches!(event.event, crate::OperationEventKind::Progress { .. })
                    {
                        service.request_cancellation(&event.operation_id).unwrap();
                        cancelled = true;
                    }
                },
                &github.provider,
            )
            .await;
        if mode == "valid" {
            let pending = result.unwrap();
            assert_eq!(pending.state, PendingSetupState::Downloaded);
            assert_eq!(
                fs::read(pending.path.join("readme.txt")).unwrap(),
                b"Follow the upstream setup instructions."
            );
            assert!(pending.path.join("assets").is_dir());
            assert!(service.library.all_installs().unwrap().is_empty());
        } else {
            let error = result.unwrap_err();
            assert_eq!(
                error.code,
                if mode == "cancel" {
                    crate::ErrorCode::Cancelled
                } else {
                    crate::ErrorCode::Verification
                }
            );
            assert!(!preview.destination_path.exists());
            assert!(
                service
                    .pending_setups()
                    .unwrap()
                    .iter()
                    .all(|p| p.state != PendingSetupState::Downloaded)
            );
            assert!(
                !fs::read_dir(&request.destination_parent).unwrap().any(|e| e
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".portcove-download-"))
            );
        }
        assert_eq!(cancelled, mode == "cancel");
    }
}

#[tokio::test]
async fn tar_xz_download_publishes_only_a_verified_external_setup() {
    assert_tar_xz_download(false).await;
}

#[tokio::test]
async fn tar_xz_download_retains_failure_without_publication() {
    assert_tar_xz_download(true).await;
}

async fn assert_tar_xz_download(invalid: bool) {
    let (_temporary, service, request) = fixture();
    let mut bytes = crate::archive::xz_fixture();
    if invalid {
        *bytes.last_mut().unwrap() ^= 1;
    }
    let digest = format!("sha256:{}", crate::signed_catalog::digest(&bytes));
    let github = GithubFixture::new(bytes, Some(digest), None);
    github.assets.lock().unwrap()[0]["name"] = json!("player-linux-x86_64.tar.xz");
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    assert!(preview.artifact.can_extract);
    let result = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await;
    assert!(service.library.all_installs().unwrap().is_empty());
    if invalid {
        assert_eq!(result.unwrap_err().code, crate::ErrorCode::Verification);
        assert!(!preview.destination_path.exists());
        let pending = service.pending_setups().unwrap();
        let [pending] = pending.as_slice() else {
            panic!("expected a retained failure record");
        };
        assert_eq!(pending.state, PendingSetupState::AttentionRequired);
        assert_eq!(pending.path, preview.destination_path);
        assert!(
            fs::read_dir(&request.destination_parent)
                .unwrap()
                .next()
                .is_none()
        );
    } else {
        let pending = result.unwrap();
        assert_eq!(pending.state, PendingSetupState::Downloaded);
        assert_eq!(fs::read(pending.path.join("player")).unwrap(), b"player");
    }
}

#[tokio::test]
async fn complete_asset_endpoint_supplies_checksum_and_conflicts_fail_before_publication() {
    let (_temporary, service, request) = fixture();
    let bytes = archive();
    let hash = crate::signed_catalog::digest(&bytes);
    let github = GithubFixture::new(bytes.clone(), None, Some(format!("{hash}  game.zip\n")));
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    assert_eq!(preview.artifact.sha256.as_deref(), Some(hash.as_str()));
    github.assets.lock().unwrap()[0]["digest"] = json!(format!("sha256:{}", "0".repeat(64)));
    assert!(
        service
            .catalog_download_preview_with_provider(&request, &github.provider)
            .await
            .is_err()
    );
    assert!(service.pending_setups().unwrap().is_empty());
    assert!(!preview.destination_path.exists());
}

#[tokio::test]
async fn checksum_mismatch_and_cancellation_never_publish_a_setup_folder() {
    let (_temporary, service, request) = fixture();
    let github = GithubFixture::new(archive(), Some(format!("sha256:{}", "0".repeat(64))), None);
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let error = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, crate::ErrorCode::Verification);
    assert!(!preview.destination_path.exists());
    let pending = service.pending_setups().unwrap().pop().unwrap();
    assert_eq!(pending.state, PendingSetupState::AttentionRequired);
    assert!(
        service
            .pending_setup_folder(&pending.port_id, &pending.id)
            .is_err()
    );
    service
        .forget_pending_setup(&pending.port_id, &pending.id)
        .unwrap();
    github.assets.lock().unwrap()[0]["digest"] = Value::Null;
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let mut requested = false;
    let error = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |event| {
                if !requested && matches!(event.event, crate::OperationEventKind::Progress { .. }) {
                    service.request_cancellation(&event.operation_id).unwrap();
                    requested = true;
                }
            },
            &github.provider,
        )
        .await
        .unwrap_err();
    assert!(requested);
    assert_eq!(error.code, crate::ErrorCode::Cancelled);
    assert!(!preview.destination_path.exists());
    assert!(
        !fs::read_dir(&request.destination_parent)
            .unwrap()
            .any(|entry| entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".portcove-download-"))
    );
}

#[tokio::test]
async fn stale_review_and_occupied_or_library_destination_are_refused() {
    let (_temporary, service, mut request) = fixture();
    let github = GithubFixture::new(archive(), None, None);
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    github.assets.lock().unwrap()[0]["name"] = json!("renamed.zip");
    assert!(
        service
            .download_catalog_package_with_provider(
                &request,
                &preview.preview_sha256,
                |_| {},
                &github.provider
            )
            .await
            .is_err()
    );
    assert!(service.pending_setups().unwrap().is_empty());
    fs::create_dir(&preview.destination_path).unwrap();
    fs::write(preview.destination_path.join("keep.txt"), b"keep").unwrap();
    assert!(
        service
            .catalog_download_preview_with_provider(&request, &github.provider)
            .await
            .is_err()
    );
    assert_eq!(
        fs::read(preview.destination_path.join("keep.txt")).unwrap(),
        b"keep"
    );
    request.destination_parent = service.library.root().to_path_buf();
    let before = github.requests.load(Ordering::SeqCst);
    assert!(
        service
            .catalog_download_preview_with_provider(&request, &github.provider)
            .await
            .is_err()
    );
    assert_eq!(github.requests.load(Ordering::SeqCst), before);
}

fn intent(
    service: &PortcoveService,
    request: &CatalogDownloadRequest,
) -> (PendingSetupRecord, tempfile::TempDir, String) {
    let stage = tempfile::Builder::new()
        .prefix(".portcove-download-")
        .tempdir_in(&request.destination_parent)
        .unwrap();
    let record = PendingSetupRecord {
        format_version: 1,
        id: Uuid::new_v4().to_string(),
        port_id: request.port_id.clone(),
        listing: service.catalog.listing(&request.port_id).unwrap().clone(),
        path: service.download_destination(request).unwrap(),
        state: PendingSetupState::AttentionRequired,
        artifact: CatalogDownloadCandidate {
            release_id: request.release_id.clone(),
            asset_id: request.asset_id.clone(),
            release_tag: "v1".into(),
            release_url: "https://github.com/owner/game/releases/tag/v1".into(),
            name: "game.zip".into(),
            size: 1,
            download_url: "https://github.com/owner/game/releases/download/v1/game.zip".into(),
            sha256: None,
            can_extract: true,
        },
        archive_sha256: "a".repeat(64),
        downloaded_at: "2026-10-22T00:00:00Z".into(),
        reason: None,
        progress: None,
    };
    let review = "b".repeat(64);
    service
        .insert_catalog_download(&record, stage.path(), &review, &Uuid::new_v4().to_string())
        .unwrap();
    service
        .update_catalog_download(&record, "publication-intent", false)
        .unwrap();
    (record, stage, review)
}

#[test]
fn pending_record_writers_bound_utf8_bytes_and_preserve_readable_rows() {
    let (_temporary, service, request) = fixture();
    let (record, stage, review) = intent(&service, &request);
    let mut oversized = record.clone();
    let unicode = "界".repeat(1300);
    oversized.listing.summary = unicode.clone();
    oversized.listing.manual_setup = Some(
        serde_json::from_value(json!({
            "steps": (0..8).map(|_| json!({"title":"Setup", "instruction":unicode})).collect::<Vec<_>>(),
            "warnings": vec![unicode; 8]
        }))
        .unwrap(),
    );
    validate_record(&oversized).unwrap();
    let json = serde_json::to_string(&oversized).unwrap();
    assert!(json.len() > RECORD_LIMIT);
    assert!(json.chars().count() < RECORD_LIMIT);
    assert!(
        service
            .insert_catalog_download(
                &oversized,
                stage.path(),
                &review,
                &Uuid::new_v4().to_string()
            )
            .unwrap_err()
            .message
            .contains("UTF-8 byte limit")
    );
    assert!(
        service
            .update_catalog_download(&oversized, "attention-required", false)
            .is_err()
    );
    // The schema uses byte length too, rather than SQLite's character count.
    assert!(
        service
            .library
            .connection()
            .unwrap()
            .execute(
                "UPDATE catalog_downloads SET record_json=?1 WHERE port_id=?2",
                params![json, record.port_id],
            )
            .is_err()
    );
    assert_eq!(service.pending_setups().unwrap(), vec![record.clone()]);

    let mut boundary = oversized;
    boundary.listing.summary = "s".repeat(3900);
    let guide = boundary.listing.manual_setup.as_mut().unwrap();
    for step in &mut guide.steps {
        step.instruction = "i".repeat(3500);
    }
    guide.warnings = vec!["w".repeat(3500); 8];
    boundary.reason = Some(String::new());
    let remaining = RECORD_LIMIT - serde_json::to_string(&boundary).unwrap().len();
    assert!(remaining < 8192);
    boundary.reason = Some("r".repeat(remaining));
    assert_eq!(
        encoded_download_record(&boundary).unwrap().len(),
        RECORD_LIMIT
    );
    service
        .update_catalog_download(&boundary, "attention-required", false)
        .unwrap();
    assert_eq!(service.pending_setups().unwrap(), vec![boundary.clone()]);
    let mut one_byte_more = boundary.clone();
    one_byte_more.reason.as_mut().unwrap().push('r');
    assert!(
        service
            .update_catalog_download(&one_byte_more, "attention-required", false)
            .is_err()
    );
    assert_eq!(service.pending_setups().unwrap(), vec![boundary]);
}

#[test]
fn pending_storage_capacity_counts_insertions_and_replacements_in_bytes() {
    // Exercise the storage inventory bounds independently of the semantic record
    // validator, with one writer transaction for each projected replacement.
    let mut connection = rusqlite::Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE TABLE catalog_downloads(port_id TEXT PRIMARY KEY, record_json TEXT NOT NULL)",
        )
        .unwrap();
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let full = format!("\"{}\"", "x".repeat(RECORD_LIMIT - 2));
    for index in 0..TOTAL_RECORD_BYTES / RECORD_LIMIT {
        transaction
            .execute(
                "INSERT INTO catalog_downloads VALUES(?1,?2)",
                params![index.to_string(), full],
            )
            .unwrap();
    }
    assert!(require_download_record_capacity(&transaction, "another", "{}").is_err());
    assert!(require_download_record_capacity(&transaction, "0", &full).is_ok());
    transaction
        .execute("DELETE FROM catalog_downloads WHERE port_id='0'", [])
        .unwrap();
    assert!(require_download_record_capacity(&transaction, "another", &full).is_ok());
    assert!(
        require_download_record_capacity(&transaction, "another", &(full.clone() + " ")).is_err()
    );
    transaction
        .execute("DELETE FROM catalog_downloads", [])
        .unwrap();
    for index in 0..RECORDS_LIMIT {
        transaction
            .execute(
                "INSERT INTO catalog_downloads VALUES(?1,'{}')",
                [index.to_string()],
            )
            .unwrap();
    }
    assert!(require_download_record_capacity(&transaction, "another", "{}").is_err());
    assert!(require_download_record_capacity(&transaction, "0", "{}").is_ok());
}

#[test]
fn restart_finishes_proven_handoff_but_never_adopts_or_deletes_a_collision() {
    let (_temporary, service, request) = fixture();
    let (record, stage, review) = intent(&service, &request);
    let payload = stage.path().join("payload");
    fs::create_dir(&payload).unwrap();
    fs::write(payload.join("game.dat"), b"downloaded").unwrap();
    crate::durability::write_json_atomically(
        &payload.join(RECEIPT_NAME),
        &PublicationReceipt {
            format_version: 1,
            pending_id: record.id.clone(),
            port_id: record.port_id.clone(),
            preview_sha256: review,
            archive_sha256: record.archive_sha256.clone(),
        },
        false,
    )
    .unwrap();
    crate::durability::rename_noreplace(&payload, &record.path).unwrap();
    drop(stage);
    let reopened = PortcoveService::new(service.library.clone()).unwrap();
    let completed = reopened.pending_setups().unwrap().pop().unwrap();
    assert_eq!(completed.state, PendingSetupState::Downloaded);
    assert_eq!(completed.archive_sha256, record.archive_sha256);
    reopened
        .forget_pending_setup(&record.port_id, &record.id)
        .unwrap();
    // A different operation with an occupied destination cannot interpret those
    // existing user bytes as its own published folder, even on restart.
    let mut another = request.clone();
    another.asset_id = 22.into();
    let (other, stage, _) = intent(&service, &another);
    fs::create_dir(&other.path).unwrap();
    fs::write(other.path.join("keep.dat"), b"mine").unwrap();
    drop(stage);
    let reopened = PortcoveService::new(service.library.clone()).unwrap();
    let held = reopened.pending_setups().unwrap().pop().unwrap();
    assert_eq!(held.state, PendingSetupState::AttentionRequired);
    assert!(
        reopened
            .pending_setup_folder(&other.port_id, &other.id)
            .is_err()
    );
    reopened
        .forget_pending_setup(&other.port_id, &other.id)
        .unwrap();
    assert_eq!(fs::read(other.path.join("keep.dat")).unwrap(), b"mine");
    assert_eq!(
        fs::read(record.path.join("game.dat")).unwrap(),
        b"downloaded"
    );
}

fn with_gitlab_identity(mut record: PendingSetupRecord) -> PendingSetupRecord {
    record.format_version = 2;
    record.listing.project_url = "https://gitlab.com/owner/game".into();
    record.listing.release_url = Some("https://gitlab.com/owner/game/-/releases".into());
    record.artifact.release_id =
        CatalogDownloadReleaseId::Foreign(CatalogForeignReleaseId::Gitlab {
            project_id: 42,
            tag: "v1".into(),
        });
    record.artifact.asset_id = CatalogDownloadAssetId::Foreign(CatalogForeignAssetId::Gitlab {
        project_id: 42,
        tag: "v1".into(),
        link_id: 11,
        file_id: 17,
    });
    record.artifact.release_url = "https://gitlab.com/owner/game/-/releases/v1".into();
    record.artifact.download_url =
        "https://gitlab.com/owner/game/-/package_files/17/download".into();
    record.artifact.sha256 = Some(record.archive_sha256.clone());
    record
}

#[test]
fn gitlab_pending_restart_preserves_retained_provider_at_each_publication_phase() {
    for phase in ["preparing", "publication-intent", "downloaded"] {
        let (_temporary, service, request) = fixture();
        let (mut record, stage, review) = intent(&service, &request);
        record = with_gitlab_identity(record);
        let request = CatalogDownloadRequest {
            release_id: record.artifact.release_id.clone(),
            asset_id: record.artifact.asset_id.clone(),
            ..request
        };
        record.path = service.download_destination(&request).unwrap();
        assert!(
            record
                .path
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .contains("gitlab-")
        );
        if phase != "preparing" {
            let payload = stage.path().join("payload");
            fs::create_dir(&payload).unwrap();
            fs::write(payload.join("keep.dat"), b"user handoff").unwrap();
            crate::durability::write_json_atomically(
                &payload.join(RECEIPT_NAME),
                &PublicationReceipt {
                    format_version: 1,
                    pending_id: record.id.clone(),
                    port_id: record.port_id.clone(),
                    preview_sha256: review,
                    archive_sha256: record.archive_sha256.clone(),
                },
                false,
            )
            .unwrap();
            crate::durability::rename_noreplace(&payload, &record.path).unwrap();
        }
        if phase == "downloaded" {
            record.state = PendingSetupState::Downloaded;
        }
        service
            .update_catalog_download(&record, phase, phase == "downloaded")
            .unwrap();
        drop(stage);
        // Startup has an unrelated embedded catalog. Only the retained snapshot
        // can interpret this record; it must not refresh or relabel its source.
        let reopened = PortcoveService::new(service.library.clone()).unwrap();
        let pending = reopened.pending_setups().unwrap().pop().unwrap();
        assert_eq!(pending.format_version, 2);
        assert_eq!(pending.artifact, record.artifact);
        assert_eq!(pending.listing, record.listing);
        assert_eq!(pending.path, record.path);
        assert_eq!(
            pending.state,
            if phase == "preparing" {
                PendingSetupState::AttentionRequired
            } else {
                PendingSetupState::Downloaded
            }
        );
        assert!(reopened.library.all_installs().unwrap().is_empty());
        assert!(
            reopened
                .library
                .external_runtime_with_port(&record.port_id)
                .unwrap()
                .is_none()
        );
        reopened
            .forget_pending_setup(&record.port_id, &record.id)
            .unwrap();
        if phase != "preparing" {
            assert_eq!(
                fs::read(record.path.join("keep.dat")).unwrap(),
                b"user handoff"
            );
        }
    }
}

#[test]
fn continuation_registration_uses_retained_listing_and_consumes_only_matching_pending_identity() {
    for foreign in [false, true] {
        let (_temporary, mut service, request) = fixture();
        let (mut record, stage, _) = intent(&service, &request);
        if foreign {
            record = with_gitlab_identity(record);
            service
                .update_catalog_download(&record, "publication-intent", false)
                .unwrap();
        }
        // Upstream's native installer can place the executable elsewhere. The
        // explicit user intent binds that exact executable and CWD, not an inferred
        // relationship to the downloaded package's folder.
        let working = request.destination_parent.join("upstream-installed");
        fs::create_dir(&working).unwrap();
        let executable = crate::test_fixture::build_probe(&working);
        fs::write(working.join("save.dat"), b"mine").unwrap();
        let preview = service
            .preview_user_selected_runtime(&record.port_id, &executable, &working, &[])
            .unwrap();
        let authorization = service
            .authorize_user_selected_runtime(
                &record.port_id,
                &executable,
                &working,
                &[],
                &preview.preview_sha256,
            )
            .unwrap();
        service
            .forget_pending_setup(&record.port_id, &record.id)
            .unwrap();
        let (mut replacement, replacement_stage, _) = intent(&service, &request);
        if foreign {
            replacement = with_gitlab_identity(replacement);
            service
                .update_catalog_download(&replacement, "publication-intent", false)
                .unwrap();
        }
        assert!(
            service
                .register_user_selected_runtime(
                    &record.port_id,
                    &executable,
                    &working,
                    &[],
                    &authorization.token
                )
                .is_err()
        );
        assert_eq!(service.pending_setups().unwrap()[0].id, replacement.id);
        service.catalog =
            Catalog::from_json(r#"{"schema_version":1,"source_profiles":[],"ports":[]}"#).unwrap();
        let preview = service
            .preview_user_selected_runtime(&record.port_id, &executable, &working, &[])
            .unwrap();
        let authorization = service
            .authorize_user_selected_runtime(
                &record.port_id,
                &executable,
                &working,
                &[],
                &preview.preview_sha256,
            )
            .unwrap();
        let selected = service
            .register_user_selected_runtime(
                &record.port_id,
                &executable,
                &working,
                &[],
                &authorization.token,
            )
            .unwrap();
        assert_eq!(selected.port_id, record.port_id);
        let retained = selected.setup_download.as_ref().unwrap();
        assert_eq!(retained.release_id, replacement.artifact.release_id);
        assert_eq!(retained.asset_id, replacement.artifact.asset_id);
        assert_eq!(retained.release_tag, replacement.artifact.release_tag);
        assert_eq!(retained.filename, replacement.artifact.name);
        assert_eq!(retained.download_sha256, replacement.archive_sha256);
        assert_eq!(
            service
                .library
                .status(&record.port_id, ReleaseChannel::Stable)
                .unwrap()
                .external_runtime
                .unwrap()
                .setup_download
                .as_ref(),
            Some(retained),
        );
        assert!(service.pending_setups().unwrap().is_empty());
        assert!(service.library.all_installs().unwrap().is_empty());
        assert_eq!(fs::read(working.join("save.dat")).unwrap(), b"mine");
        assert!(executable.exists());
        assert!(stage.path().exists() && replacement_stage.path().exists());
    }
}

#[test]
fn workspace_retains_legacy_registered_description_without_new_listing_revalidation() {
    let (_temporary, service, request) = fixture();
    let platform = serde_json::to_value(Platform::current().unwrap())
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    let legacy = Catalog::from_json(&json!({
        "schema_version":1,"source_profiles":[],"ports":[{
            "id":"retained-legacy-listing","name":"Legacy selected runtime","summary":"",
            "project_url":"https://example.com/upstream","support_tier":"beta","channels":["stable"],
            "platforms":[Platform::current().unwrap()],"adapter":"staged-source-portable",
            "release":{"provider":"user-prepared","user_prepared":{
                (platform):{"trust":"user-selected","version":"user-managed","archive_name":"","archive_size":0,
                    "archive_sha256":"","immutable_tree_sha256":"","executable":"","mutable_paths":[]}
            }}
        }]
    }).to_string()).unwrap();
    let record = ExternalRuntimeRecord {
        setup_download: None,
        id: Uuid::new_v4().to_string(),
        port_id: "retained-legacy-listing".into(),
        path: request.destination_parent,
        executable: std::env::current_exe().unwrap(),
        version: "user-managed".into(),
        platform: Platform::current().unwrap(),
        archive_sha256: String::new(),
        immutable_tree_sha256: String::new(),
        registered_at: Library::now(),
        retained_definition: None,
        shared_preferences: None,
        user_selected: Some(crate::UserSelectedLaunch { arguments: vec![] }),
    };
    service
        .library
        .register_external_runtime(&record, &legacy)
        .unwrap();
    assert!(service.catalog().listing(&record.port_id).is_err());
    let choice = service
        .set_mod_portal_preferences(
            &record.port_id,
            0,
            crate::ModPortalChoices {
                local_page: Some(crate::LocalModPage {
                    name: "My legacy game mods".into(),
                    url: "https://mods.example.net/legacy".into(),
                }),
                hidden_sources: vec![],
            },
        )
        .unwrap();
    let reopened = PortcoveService::new_read_only(service.library.clone()).unwrap();
    let mods = reopened.preview_mod_handoff(&record.port_id).unwrap();
    assert_eq!(mods.external_mod_portals, choice.external_mod_portals);
    assert!(!mods.supported);
    assert!(
        mods.mod_portal_preferences
            .unwrap()
            .automatic_sources
            .is_empty()
    );
    let snapshot = service.workspace_snapshot(10).unwrap();
    assert!(
        snapshot
            .listing_catalog
            .unwrap()
            .listings
            .iter()
            .find(|listing| listing.id == record.port_id)
            .unwrap()
            .summary
            .is_empty()
    );
    assert!(
        snapshot
            .listing_statuses
            .iter()
            .any(|status| status.port_id == record.port_id
                && status.status.external_runtime.is_some())
    );
}

#[tokio::test]
async fn replacement_download_keeps_current_registration_until_reviewed_relink() {
    let started = std::time::Instant::now();
    let (temporary, service, request) = fixture();
    let old_root = temporary.path().join("current-copy");
    fs::create_dir(&old_root).unwrap();
    let old_executable = crate::test_fixture::build_probe(&old_root);
    fs::write(old_root.join("player-save.dat"), b"current progress").unwrap();
    let preview = service
        .preview_user_selected_runtime(&request.port_id, &old_executable, &old_root, &[])
        .unwrap();
    let authorization = service
        .authorize_user_selected_runtime(
            &request.port_id,
            &old_executable,
            &old_root,
            &[],
            &preview.preview_sha256,
        )
        .unwrap();
    let original = service
        .register_user_selected_runtime(
            &request.port_id,
            &old_executable,
            &old_root,
            &[],
            &authorization.token,
        )
        .unwrap();
    let legacy_json = serde_json::to_value(&original).unwrap();
    assert!(legacy_json.get("setup_download").is_none());
    assert!(
        serde_json::from_value::<ExternalRuntimeRecord>(legacy_json)
            .unwrap()
            .setup_download
            .is_none()
    );
    eprintln!("replacement fixture: registered at {:?}", started.elapsed());
    let before_download = service
        .preview_user_selected_runtime_relink(&request.port_id, &old_executable, &old_root, &[])
        .unwrap();
    let github = GithubFixture::new(archive(), None, None);
    let download = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &download.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(
            service
                .library
                .status(&request.port_id, ReleaseChannel::Stable)
                .unwrap()
                .external_runtime
        )
        .unwrap(),
        serde_json::to_value(Some(&original)).unwrap()
    );
    assert!(
        service
            .authorize_user_selected_runtime_relink(
                &request.port_id,
                &old_executable,
                &old_root,
                &[],
                &before_download.preview_sha256,
            )
            .is_err(),
        "a preview predating the pending download cannot consume it"
    );
    eprintln!(
        "replacement fixture: downloaded and stale review refused at {:?}",
        started.elapsed()
    );
    let new_executable = crate::test_fixture::build_probe(&pending.path);
    let replacement = service
        .preview_user_selected_runtime_relink(&request.port_id, &new_executable, &pending.path, &[])
        .unwrap();
    let state = service
        .library
        .external_runtime_relink_state(&request.port_id)
        .unwrap()
        .unwrap();
    assert!(
        service
            .library
            .relink_user_selected_runtime(
                &request.port_id,
                &state.row_sha256,
                &replacement.proposed,
                Some((&pending.id, "wrong pending preimage")),
            )
            .is_err()
    );
    assert_eq!(
        service.pending_setups().unwrap().as_slice(),
        std::slice::from_ref(&pending)
    );
    assert_eq!(
        serde_json::to_value(
            service
                .library
                .status(&request.port_id, ReleaseChannel::Stable)
                .unwrap()
                .external_runtime
        )
        .unwrap(),
        serde_json::to_value(Some(&original)).unwrap()
    );
    let authorization = service
        .authorize_user_selected_runtime_relink(
            &request.port_id,
            &new_executable,
            &pending.path,
            &[],
            &replacement.preview_sha256,
        )
        .unwrap();
    let changed = service
        .relink_user_selected_runtime(
            &request.port_id,
            &new_executable,
            &pending.path,
            &[],
            &authorization.token,
        )
        .unwrap();
    eprintln!("replacement fixture: committed at {:?}", started.elapsed());
    assert_eq!(changed.id, original.id);
    assert_eq!(changed.registered_at, original.registered_at);
    assert_eq!(changed.executable, new_executable);
    assert_eq!(
        changed.setup_download,
        Some(pending.clone().into_setup_download()),
    );
    assert_eq!(
        service
            .library
            .status(&request.port_id, ReleaseChannel::Stable)
            .unwrap()
            .external_runtime
            .unwrap()
            .setup_download,
        changed.setup_download,
    );
    assert!(service.pending_setups().unwrap().is_empty());
    assert_eq!(
        fs::read(old_root.join("player-save.dat")).unwrap(),
        b"current progress"
    );
    assert!(old_executable.is_file());
    assert!(pending.path.join("readme.txt").is_file());
    assert!(
        changed.archive_sha256.is_empty(),
        "external replacement is not authenticated ownership"
    );

    let manual_review = service
        .preview_user_selected_runtime_relink(&request.port_id, &old_executable, &old_root, &[])
        .unwrap();
    let authorization = service
        .authorize_user_selected_runtime_relink(
            &request.port_id,
            &old_executable,
            &old_root,
            &[],
            &manual_review.preview_sha256,
        )
        .unwrap();
    let manual_relink = service
        .relink_user_selected_runtime(
            &request.port_id,
            &old_executable,
            &old_root,
            &[],
            &authorization.token,
        )
        .unwrap();
    assert_eq!(manual_relink.id, changed.id);
    assert_eq!(manual_relink.executable, original.executable);
    assert_eq!(manual_relink.setup_download, changed.setup_download);
}

#[tokio::test]
async fn ambermoon_bundled_content_acquisition_hold_keeps_permitted_copy_guide_before_network() {
    assert_embedded_player_download_holds(&["ambermoon-ambermoon-net"]).await;
}

#[tokio::test]
async fn n64hub_super_smash_bros_n64_usa_recomp_upstream_release_download_4337() {
    assert_embedded_resolved_frontend_download(
        "n64hub-super-smash-bros-n64-usa-recomp",
        "v0.1.12",
        "SmashBrosRecompiled-v0.1.12-windows-x64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}
#[tokio::test]
async fn n64hub_rayman_2_recomp_n64_usa_upstream_release_download_4335() {
    assert_embedded_resolved_frontend_download(
        "n64hub-rayman-2-recomp-n64-usa",
        "v0.1.15",
        "Rayman2Recompiled-v0.1.15-windows-x64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn tekrantgaming_muppet_racemania_recompiled_upstream_release_download_4130() {
    assert_embedded_resolved_frontend_download(
        "tekrantgaming-muppet-racemania-recompiled",
        "v1.0.0",
        "MuppetRaceManiaRecompiled-v1.0.0-windows-x64.zip",
        None,
        &[],
    )
    .await;
}

#[tokio::test]
async fn tomba_2_disc_derived_cache_hold_keeps_prepared_guide_before_network() {
    assert_embedded_player_download_holds(&["tomba-2-recompiled"]).await;
}

#[tokio::test]
async fn wetrix_bundled_content_acquisition_hold_keeps_permitted_copy_guide_before_network() {
    assert_embedded_player_download_holds(&["scottjco-wetrix-n64-usa-rev0-recomp"]).await;
}

#[tokio::test]
async fn embedded_metroid_prime_excluded_game_sdk_hold_keeps_prepared_guide_before_network() {
    assert_embedded_player_download_holds(&["odrannnn-metroidprimeport"]).await;
}

#[tokio::test]
async fn embedded_re_cherry_selected_component_hold_keeps_prepared_guide_before_network() {
    assert_embedded_player_download_holds(&["lollipop-chainsaw-re-cherry"]).await;
}

#[tokio::test]
async fn embedded_nxengine_and_head_coach_hold_fresh_download_before_network() {
    assert_embedded_player_download_holds(&[
        "cave-story-nxengine-evo",
        "nfl-head-coach-09-nfl-head-coach-09-static-recomp",
    ])
    .await;
}

// Synthetic first-party bytes exercise the real listing/provider contracts;
// they are not an upstream package, permission or gameplay observation.
async fn assert_embedded_resolved_frontend_download(
    id: &str,
    tag: &str,
    asset_name: &str,
    expected_adapter: Option<crate::AdapterKind>,
    managed_hosts: &[Platform],
) {
    let (_temporary, mut service, mut request) = fixture();
    service.catalog = Catalog::embedded().unwrap();
    request.port_id = id.into();
    let expected_adapter = expected_adapter.or_else(|| {
        service
            .catalog
            .assert_generated_registration(id)
            .then_some(crate::AdapterKind::StagedSourcePortable)
    });
    assert_eq!(
        service.catalog.port(id).ok().map(|port| port.adapter),
        expected_adapter
    );
    let listing = service.catalog.listing(id).unwrap();
    assert!(listing.manual_setup.is_some());
    assert!(listing.download_block_reason.is_none());
    let repository = crate::release::catalog_download_repository(
        listing
            .release_url
            .as_deref()
            .unwrap_or(&listing.project_url),
    )
    .unwrap();
    let expected_channel = if matches!(
        id,
        "danielgomesvieira2000-beetle-adventure-racing-recomp" | "snowboard-kids"
    ) {
        ReleaseChannel::Beta
    } else {
        ReleaseChannel::Stable
    };
    assert_eq!(
        service.catalog_download_channel(id).unwrap(),
        expected_channel
    );
    let bytes = archive();
    let expected = crate::signed_catalog::digest(&bytes);
    let github =
        GithubFixture::for_repository(&repository, bytes, Some(format!("sha256:{expected}")), None);
    github.assets.lock().unwrap()[0]["name"] = json!(asset_name);
    // The actual Beetle release is labelled alpha but is not API-prerelease.
    github.releases.lock().unwrap()[0]["tag_name"] = json!(tag);
    let options = service
        .catalog_download_options_with_provider(id, None, None, Some(&github.provider))
        .await
        .unwrap();
    // A managed Install on this host replaces the listing download route.
    if managed_hosts.contains(&Platform::current().unwrap()) {
        assert!(!options.allowed, "{id}");
        assert_eq!(
            options.refusal,
            Some(CatalogDownloadRefusal::ManagedRoute),
            "{id}"
        );
        assert_eq!(github.requests.load(Ordering::SeqCst), 0, "{id}");
        return;
    }
    assert_eq!(options.refusal, None, "{id}");
    assert!(options.allowed);
    assert_eq!(options.selected_release_id, Some(7.into()));
    assert_eq!(options.candidates.len(), 1);
    assert_eq!(options.candidates[0].name, asset_name);
    assert_eq!(
        options.candidates[0].sha256.as_deref(),
        Some(expected.as_str())
    );
    let coverage = options.coverage.unwrap();
    assert!(coverage.release_history_complete && coverage.candidates_complete);
    assert_eq!(
        options.recommended_asset_id,
        (Platform::current().unwrap() == Platform::WindowsX86_64).then_some(11.into())
    );
    assert!(service.pending_setups().unwrap().is_empty());
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    assert_eq!(preview.artifact.name, asset_name);
    assert_eq!(preview.artifact.sha256.as_deref(), Some(expected.as_str()));
    assert!(!preview.destination_path.exists());
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    assert_eq!(pending.port_id, id);
    assert_eq!(pending.state, PendingSetupState::Downloaded);
    assert_eq!(pending.archive_sha256, expected);
    assert_eq!(pending.artifact.sha256.as_deref(), Some(expected.as_str()));
    assert_eq!(
        fs::read(pending.path.join("readme.txt")).unwrap(),
        b"Follow the upstream setup instructions."
    );
    assert_eq!(
        service.pending_setups().unwrap().as_slice(),
        std::slice::from_ref(&pending)
    );
    assert!(service.library.all_installs().unwrap().is_empty());
    assert!(
        service
            .library
            .status(id, expected_channel)
            .unwrap()
            .external_runtime
            .is_none()
    );
    assert!(service.require_no_pending_setup(id).is_err());
    assert!(github.requests.load(Ordering::SeqCst) > 0);
}

#[tokio::test]
async fn dahsidiabdallah_conkerbfdreloaded_resolved_frontend_download_1806() {
    assert_embedded_resolved_frontend_download(
        "dahsidiabdallah-conkerbfdreloaded",
        "v1.4.7",
        "ConkerBFDReloaded-v1.4.7-Windows.zip",
        None,
        &[],
    )
    .await;
}

#[tokio::test]
async fn danielgomesvieira2000_beetle_adventure_racing_recomp_resolved_frontend_download_1800() {
    assert_embedded_resolved_frontend_download(
        "danielgomesvieira2000-beetle-adventure-racing-recomp",
        "v0.4.2-alpha",
        "beetle-adventure-racing-recomp-v0.4.2-alpha-windows-x64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn body_harvest_recompiled_resolved_frontend_download_1448() {
    assert_embedded_resolved_frontend_download(
        "body-harvest-recompiled",
        "v1.0.0",
        "BodyHarvestRecompiled-v1.0.0-Windows.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64, Platform::LinuxX86_64],
    )
    .await;
}

#[tokio::test]
async fn cbfd_recompiled_sciaschi_original_code_hold_before_network_1216() {
    assert_embedded_player_download_holds(&["cbfd-recompiled-sciaschi"]).await;
}

#[tokio::test]
async fn snowboard_kids_upstream_release_download_1354() {
    assert_embedded_resolved_frontend_download(
        "snowboard-kids",
        "v0.9.0-beta.1",
        "SnowboardKidsRecompiled-0.9.0-beta.1-Windows-x86_64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64, Platform::LinuxX86_64],
    )
    .await;
}

#[tokio::test]
async fn cdlewis_snowboardkids_recomp_upstream_release_download_1886() {
    assert_embedded_resolved_frontend_download(
        "cdlewis-snowboardkids-recomp",
        "v1.0.9",
        "SnowboardKidsRecompiled-Windows.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn vidanox_banjotooierecompiled_upstream_release_download_1795() {
    assert_embedded_resolved_frontend_download(
        "vidanox-banjotooierecompiled",
        "v1.0.1",
        "BanjoTooieRecompiled-windows-x64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64, Platform::LinuxX86_64],
    )
    .await;
}

#[tokio::test]
async fn blast_corps_blastcorps_recompiled_upstream_release_download_2558() {
    assert_embedded_resolved_frontend_download(
        "blast-corps-blastcorps-recompiled",
        "1.1.1",
        "BlastCorpsRecompiled-1.1.1-Windows-RelWithDebInfo.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn final_fantasy_tactics_finfantacrecomp_component_hold_before_network_327() {
    assert_embedded_player_download_holds(&["final-fantasy-tactics-finfantacrecomp"]).await;
}

#[tokio::test]
async fn silent_hill_silent_hill_decomp_pc_branch_component_hold_before_network_351() {
    assert_embedded_player_download_holds(&["silent-hill-silent-hill-decomp-pc-branch"]).await;
}

#[tokio::test]
async fn tenchu_stealth_assassins_tenchu_sa_recomp_offers_upstream_release_download_353() {
    assert_embedded_listing_downloads_offered(&["tenchu-stealth-assassins-tenchu-sa-recomp"]);
}

#[tokio::test]
async fn dead_rising_2_case_west_recomp_libxlive_hold_before_network_1122() {
    assert_embedded_player_download_holds(&["dead-rising-2-case-west-recomp"]).await;
}

#[tokio::test]
async fn exit_shared_release_keeps_title_recommendations_distinct_362_363() {
    for (id, expected_id) in [
        ("exit-rexglue-exit-exit1", 11),
        ("exit-2-rexglue-exit-exit2", 12),
    ] {
        let (_temporary, mut service, _request) = fixture();
        service.catalog = Catalog::embedded().unwrap();
        let repository = "FluffyQuack/ReXGlue-EXIT";
        let bytes = archive();
        let expected = crate::signed_catalog::digest(&bytes);
        let github = GithubFixture::for_repository(
            repository,
            bytes,
            Some(format!("sha256:{expected}")),
            None,
        );
        let template = github.assets.lock().unwrap()[0].clone();
        let names = [
            "EXIT1-Recomp.zip",
            "EXIT2-Recomp.zip",
            "rexglue-sdk-0.9.1-linux-amd64.zip",
            "rexglue-sdk-0.9.1-win-amd64.zip",
        ];
        *github.assets.lock().unwrap() = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let mut asset = template.clone();
                asset["id"] = json!(11 + index);
                asset["name"] = json!(name);
                asset
            })
            .collect();
        github.releases.lock().unwrap()[0]["tag_name"] = json!("v0.9.1");
        let options = service
            .catalog_download_options_with_provider(id, None, None, Some(&github.provider))
            .await
            .unwrap();
        // A listing-only title has no managed Install, so its download stays.
        assert_eq!(options.refusal, None, "{id}");
        assert!(options.allowed);
        assert_eq!(options.candidates.len(), 4);
        if Platform::current().unwrap() == Platform::WindowsX86_64 {
            assert_eq!(options.recommended_asset_id, Some(expected_id.into()));
        }
        // Recommendations do not filter the explicit generic-download choices.
        for name in names {
            assert!(options.candidates.iter().any(|asset| asset.name == name));
        }
        assert!(service.pending_setups().unwrap().is_empty());
    }
}

#[tokio::test]
async fn dead_rising_2_case_zero_recomp_libxlive_hold_before_network_1121() {
    assert_embedded_player_download_holds(&["dead-rising-2-case-zero-recomp"]).await;
}

#[tokio::test]
async fn condemned_2_bloodshot_condemned2recomp_component_hold_before_network_361() {
    assert_embedded_player_download_holds(&["condemned-2-bloodshot-condemned2recomp"]).await;
}

#[tokio::test]
async fn silent_hill_downpour_downpourrecomp_component_hold_before_network_358() {
    assert_embedded_player_download_holds(&["silent-hill-downpour-downpourrecomp"]).await;
}

// Tier-3 rights policy: these upstream releases bundle only code, so the
// listing download route is offered again (synthetic bytes, real contracts).
#[tokio::test]
async fn tony_hawks_project_8_recomp_upstream_release_download_1125() {
    assert_embedded_resolved_frontend_download(
        "tony-hawks-project-8-recomp",
        "v0.3.0",
        "Project8Recomp-v0.3.0-windows-x86_64.zip",
        None,
        &[],
    )
    .await;
}

#[tokio::test]
async fn pilotwings_64_dgv_recomp_upstream_release_download_1275() {
    assert_embedded_resolved_frontend_download(
        "pilotwings-64-dgv-recomp",
        "v0.1.1",
        "Pilotwings64Recomp-0.1.1-windows-x64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64, Platform::LinuxX86_64],
    )
    .await;
}

#[tokio::test]
async fn darkuni_afterburner_climax_recomp_upstream_release_download_4134() {
    assert_embedded_resolved_frontend_download(
        "darkuni-afterburner-climax-recomp",
        "v1.1.0",
        "AfterBurnerClimax-v1.1.0-win64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn darkuni_lode_runner_2009_xbla_rexglue_upstream_release_download_4216() {
    assert_embedded_resolved_frontend_download(
        "darkuni-lode-runner-2009-xbla-rexglue",
        "v1.0.1",
        "lode_runner-v1.0.1-win-amd64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn darkuni_outrun_arcade_recomp_upstream_release_download_4133() {
    assert_embedded_resolved_frontend_download(
        "darkuni-outrun-arcade-recomp",
        "v1.0.1",
        "outrun_arcade-v1.0.1-win-amd64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn darkuni_poker_smash_recomp_upstream_release_download_4122() {
    assert_embedded_resolved_frontend_download(
        "darkuni-poker-smash-recomp",
        "v1.0.0",
        "PokerSmash-v1.0.0-win64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn mgrayd_fable2pubgames_recomp_upstream_release_download_3995() {
    assert_embedded_resolved_frontend_download(
        "mgrayd-fable2pubgames-recomp",
        "v0.1.0",
        "Fable2PubGames-Recomp-v0.1.0-win-x64.zip",
        // User-selected registration is not a managed Install, so the
        // upstream package download stays offered on every host.
        Some(crate::AdapterKind::StagedSourcePortable),
        &[],
    )
    .await;
}

#[tokio::test]
async fn sonic_free_riders_recompiled_component_hold_before_network_1450() {
    assert_embedded_player_download_holds(&["sonic-free-riders-recompiled"]).await;
}

#[tokio::test]
async fn unchiga_yu_gi_oh_forbidden_memories_recompiled_component_hold_before_network_1910() {
    assert_embedded_player_download_holds(&["unchiga-yu-gi-oh-forbidden-memories-recompiled"])
        .await;
}

#[tokio::test]
async fn james2doyle_ffta_recomp_upstream_release_download_2824() {
    assert_embedded_resolved_frontend_download(
        "james2doyle-ffta-recomp",
        "v2.1",
        "FFTARecomp-v2.1-windows-x64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn kingdom_hearts_chain_of_memories_gba_rekhcom_component_hold_before_network_2586() {
    assert_embedded_player_download_holds(&["kingdom-hearts-chain-of-memories-gba-rekhcom"]).await;
}

#[tokio::test]
async fn vibecodekun_shantaerecomp_upstream_release_download_1881() {
    assert_embedded_resolved_frontend_download(
        "vibecodekun-shantaerecomp",
        "v0.2.0",
        "shantae-recomp-0.2.0-windows-x64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn x_men_mutant_academy_2_xmen_mutant_academy_2_pc_component_hold_before_network_356() {
    assert_embedded_player_download_holds(&["x-men-mutant-academy-2-xmen-mutant-academy-2-pc"])
        .await;
}

#[tokio::test]
async fn eternal_darkness_sanity_s_requiem_eternal_darkness_recomp_component_hold_before_network_2570()
 {
    assert_embedded_player_download_holds(&[
        "eternal-darkness-sanity-s-requiem-eternal-darkness-recomp",
    ])
    .await;
}

#[tokio::test]
async fn geometry_wars_retro_evolved_2_geometry_wars_2_recompiled_upstream_release_download_2577() {
    assert_embedded_resolved_frontend_download(
        "geometry-wars-retro-evolved-2-geometry-wars-2-recompiled",
        "v0.6.1",
        "GeometryWarsRetroEvolved2-v0.6.1-windows-x64.zip",
        None,
        &[],
    )
    .await;
}

#[tokio::test]
async fn hard_corps_uprising_hard_corps_uprising_recompiled_upstream_release_download_2581() {
    assert_embedded_resolved_frontend_download(
        "hard-corps-uprising-hard-corps-uprising-recompiled",
        "v0.7.1",
        "HardCorpsUprising-v0.7.1-windows-x64.zip",
        None,
        &[],
    )
    .await;
}

#[tokio::test]
async fn crackdown_crackdown_recompiled_upstream_release_download_2559() {
    assert_embedded_resolved_frontend_download(
        "crackdown-crackdown-recompiled",
        "v0.6.2",
        "Crackdown-v0.6.2-windows-x64.zip",
        None,
        &[],
    )
    .await;
}

#[tokio::test]
async fn crazyriddler_finesthourremastered_component_hold_before_network_2785() {
    assert_embedded_player_download_holds(&["crazyriddler-finesthourremastered"]).await;
}

#[tokio::test]
async fn elmasas_lcs_recomp_component_hold_before_network_1836() {
    assert_embedded_player_download_holds(&["elmasas-lcs-recomp"]).await;
}

#[tokio::test]
async fn kirby1237_parappatherapperrecomp_upstream_release_download_1864() {
    assert_embedded_resolved_frontend_download(
        "kirby1237-parappatherapperrecomp",
        "v0.1.1",
        "prtr-v0.1.1-windows-x64.zip",
        None,
        &[],
    )
    .await;
}

#[tokio::test]
async fn nevercookfirst_dimensionsrecomp_component_hold_before_network_1817() {
    assert_embedded_player_download_holds(&["nevercookfirst-dimensionsrecomp"]).await;
}

#[tokio::test]
async fn eandis_sdoj_recomp_upstream_release_download_1880() {
    assert_embedded_resolved_frontend_download(
        "eandis-sdoj-recomp",
        "v1.51.4",
        "sdoj.recomp.1.51.4.win-amd64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}

#[tokio::test]
async fn mercenaries_playground_of_destruction_kraftmacandchee_component_hold_before_network_1672()
{
    assert_embedded_listing_download_holds(
        &["mercenaries-playground-of-destruction-kraftmacandchee"],
        false,
    )
    .await;
}

#[tokio::test]
async fn jhdev2006_super_mario_world_remastered_public_component_hold_before_network_1891() {
    assert_embedded_player_download_holds(&["jhdev2006-super-mario-world-remastered-public"]).await;
}

#[tokio::test]
async fn def_jam_vendetta_playstation_2_def_jam_vendetta_recompiled_upstream_release_download_2561()
{
    assert_embedded_resolved_frontend_download(
        "def-jam-vendetta-playstation-2-def-jam-vendetta-recompiled",
        "v0.6.2",
        "Def-Jam-Vendetta-Recompiled-Windows.zip",
        None,
        &[],
    )
    .await;
}

#[tokio::test]
async fn gran_turismo_4_playstation_2_gt4recomp_offers_upstream_release_download_2579() {
    assert_embedded_listing_downloads_offered(&["gran-turismo-4-playstation-2-gt4recomp"]);
}

#[tokio::test]
async fn djultra64_clayfighter64_component_hold_before_network_2830() {
    assert_embedded_player_download_holds(&["djultra64-clayfighter64"]).await;
}

// Rights model (2026-11-13): these listings offer the upstream's own release
// again. Synthetic bytes exercise the real listing/provider contracts.
#[tokio::test]
async fn darkuni_chocobo_dungeon_recomp_upstream_release_download_4131() {
    assert_embedded_resolved_frontend_download(
        "darkuni-chocobo-dungeon-recomp",
        "v1.1",
        "ChocoboDungeon-v1.1-win64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}
#[tokio::test]
async fn darkuni_mylifedarklord_recomp_upstream_release_download_4121() {
    assert_embedded_resolved_frontend_download(
        "darkuni-mylifedarklord-recomp",
        "v0.2",
        "MyLifeAsADarklord-v0.2-win64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}
#[tokio::test]
async fn darkuni_mylifeking_recomp_upstream_release_download_4120() {
    assert_embedded_resolved_frontend_download(
        "darkuni-mylifeking-recomp",
        "v0.5",
        "MyLifeAsAKing-v0.5-win64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}
#[tokio::test]
async fn darkuni_target_terror_wii_recomp_upstream_release_download_4178() {
    assert_embedded_resolved_frontend_download(
        "darkuni-target-terror-wii-recomp",
        "v1.0",
        "TargetTerror-v1.0-win64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64],
    )
    .await;
}
#[tokio::test]
async fn hybrid_heaven_ogdanimal_upstream_release_download_2546() {
    assert_embedded_resolved_frontend_download(
        "hybrid-heaven-ogdanimal",
        "v1.0.1",
        "HybridHeaven-1.0.1-windows-x64.zip",
        Some(crate::AdapterKind::NativePortable),
        &[Platform::WindowsX86_64, Platform::LinuxX86_64],
    )
    .await;
}

/// Listings whose upstream route cannot use the GitHub synthetic fixture
/// (Linux-only, GitLab-hosted or installer packages) still offer downloads.
fn assert_embedded_listing_downloads_offered(ids: &[&str]) {
    let catalog = Catalog::embedded().unwrap();
    for &id in ids {
        let listing = catalog.listing(id).unwrap();
        assert!(listing.download_block_reason.is_none(), "{id}");
        assert!(listing.release_url.is_some(), "{id}");
        assert!(!listing.download_asset_hints.is_empty(), "{id}");
    }
}

#[tokio::test]
async fn pokeplatinum_copied_cartridge_header_hold_before_network_373() {
    assert_embedded_player_download_holds(&["pokemon-platinum-pokeplatinum-pc-port-lead"]).await;
}

fn embedded_service() -> (tempfile::TempDir, PortcoveService, CatalogDownloadRequest) {
    let (temporary, mut service, request) = fixture();
    service.catalog = Catalog::embedded().unwrap();
    (temporary, service, request)
}

fn install_assessment(
    availability: crate::PortActionAvailability,
    reason: crate::PortActionReason,
) -> crate::PortActionAssessment {
    crate::PortActionAssessment {
        action: PortAction::Install,
        availability,
        reason,
        definition: None,
        restriction: None,
    }
}

#[test]
fn only_a_usable_install_assessment_replaces_the_listing_download() {
    use crate::PortActionAvailability as Availability;
    use crate::PortActionReason as Reason;
    let managed = Some(CatalogDownloadRefusal::ManagedRoute);
    for (assessment, expected) in [
        (
            install_assessment(Availability::Allowed, Reason::Available),
            managed,
        ),
        (
            install_assessment(Availability::Waiting, Reason::MissingSource),
            managed,
        ),
        // A definition held for Install (revoked, stale, withdrawn) keeps the download.
        (
            install_assessment(Availability::Held, Reason::DefinitionIneligible),
            None,
        ),
        (
            install_assessment(Availability::Held, Reason::RouteNotOffered),
            None,
        ),
        (
            install_assessment(Availability::NotOffered, Reason::AlreadyRegistered),
            None,
        ),
        (
            install_assessment(Availability::NotOffered, Reason::UnsupportedPlatform),
            None,
        ),
    ] {
        assert_eq!(
            managed_route_refusal(std::slice::from_ref(&assessment)),
            expected,
            "{assessment:?}"
        );
    }
    assert_eq!(managed_route_refusal(&[]), None);
}

#[test]
fn managed_install_hosts_refuse_the_listing_download_and_others_keep_it() {
    let (_temporary, service, _) = embedded_service();
    let host = Platform::current().unwrap();
    let managed = Some(CatalogDownloadRefusal::ManagedRoute);
    let refusal = |id: &str| service.listing_download_refusal(id).unwrap();
    // Operational declarations own managed host coverage; descriptive listings may cover more.
    for id in [
        "wave-race-64-recomp",
        "diddy-kong-racing-golden-balloon",
        "road-rash-64-recompiled",
    ] {
        let port = service.catalog.port(id).expect("managed fixture port");
        let expected = if port.platforms.contains(&host) {
            managed
        } else {
            None
        };
        assert_eq!(refusal(id), expected, "{id} on {host:?}");
    }
    // Managed on every desktop platform.
    assert_eq!(refusal("sssv-recompiled"), managed);
    // A prepared-player integration offers no Install, so it keeps the download.
    assert_eq!(refusal("dkc2-recomp"), None);
    // A reviewed acquisition hold withdraws Install; its own hold explains the download.
    for held in ["open-nectar-pikmin", "djultra64-blocksphere"] {
        assert!(
            crate::managed_runtime_policy::acquisition_hold_reason(&service.catalog, held)
                .is_some()
        );
        assert_eq!(refusal(held), None);
    }
    // Listing-only titles have no managed route.
    assert_eq!(refusal("exit-rexglue-exit-exit1"), None);
}

#[test]
fn listings_with_unknown_platforms_keep_the_download() {
    let (_temporary, service, request) = fixture();
    assert!(
        service
            .catalog
            .listing(&request.port_id)
            .unwrap()
            .platforms
            .is_empty()
    );
    assert_eq!(
        service.listing_download_refusal(&request.port_id).unwrap(),
        None
    );
}

#[tokio::test]
async fn unlisted_host_keeps_the_upstream_download_for_a_newly_published_package() {
    let (_temporary, mut service, request) = fixture();
    let host = Platform::current().unwrap();
    let other = [Platform::WindowsX86_64, Platform::LinuxX86_64]
        .into_iter()
        .find(|platform| *platform != host)
        .unwrap();
    // Descriptive platforms can lag behind upstream; they never refuse a host.
    let mut document = service.catalog.listing_document().clone();
    document.listings[0].platforms = vec![other];
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(document)
        .unwrap();
    assert_eq!(
        service.listing_download_refusal(&request.port_id).unwrap(),
        None
    );
    let upstream = GithubFixture::new(archive(), None, None);
    let options = service
        .catalog_download_options_with_provider(
            &request.port_id,
            None,
            None,
            Some(&upstream.provider),
        )
        .await
        .unwrap();
    assert!(options.allowed);
    assert_eq!(options.refusal, None);
    assert_eq!(options.candidates.len(), 1);
    let preview = service
        .catalog_download_preview_with_provider(&request, &upstream.provider)
        .await
        .unwrap();
    assert_eq!(preview.artifact.asset_id, request.asset_id);
    assert!(service.pending_setups().unwrap().is_empty());
}

#[tokio::test]
async fn managed_host_refuses_the_download_but_keeps_existing_installation_routes() {
    let (_temporary, service, mut request) = embedded_service();
    // Managed on every desktop platform, so this holds on any host.
    let id = "sssv-recompiled";
    request.port_id = id.into();
    let upstream = GithubFixture::new(archive(), None, None);
    let options = service
        .catalog_download_options_with_provider(id, None, None, Some(&upstream.provider))
        .await
        .unwrap();
    assert!(!options.allowed);
    assert_eq!(options.refusal, Some(CatalogDownloadRefusal::ManagedRoute));
    assert_eq!(
        options.reason.as_deref(),
        Some(CatalogDownloadRefusal::ManagedRoute.message())
    );
    let error = service
        .download_catalog_package_with_provider(
            &request,
            &"a".repeat(64),
            |_| {},
            &upstream.provider,
        )
        .await
        .unwrap_err();
    assert_eq!(error.details["refusal"], "managed-route");
    assert_eq!(upstream.requests.load(Ordering::SeqCst), 0);
    // Registering a prepared copy is a separate route and stays available.
    let status = service.listing_status(id).unwrap();
    assert!(
        status
            .actions
            .iter()
            .any(|action| action.action == crate::ListingAction::AttachExisting && action.allowed)
    );
    assert!(service.pending_setups().unwrap().is_empty());
}

// A user-selected copy makes Install report AlreadyRegistered, so pointing at
// Install would be a dead end. The upstream download stays available, and the
// managed NativePortable title runs the full download, preview and pending path.
#[tokio::test]
async fn user_selected_registration_on_a_managed_host_keeps_the_download() {
    let (temporary, service, mut request) = embedded_service();
    let id = "body-harvest-recompiled";
    request.port_id = id.into();
    assert_eq!(
        service.catalog.port(id).unwrap().adapter,
        crate::AdapterKind::NativePortable
    );
    let working = temporary.path().join("prepared body harvest");
    fs::create_dir(&working).unwrap();
    let executable = crate::test_fixture::build_probe(&working);
    let arguments: Vec<String> = Vec::new();
    let preview = service
        .preview_user_selected_runtime(id, &executable, &working, &arguments)
        .unwrap();
    let authorization = service
        .authorize_user_selected_runtime(
            id,
            &executable,
            &working,
            &arguments,
            &preview.preview_sha256,
        )
        .unwrap();
    let record = service
        .register_user_selected_runtime(id, &executable, &working, &arguments, &authorization.token)
        .unwrap();
    assert!(record.user_selected.is_some());
    assert_eq!(service.listing_download_refusal(id).unwrap(), None);

    let listing = service.catalog.listing(id).unwrap();
    let repository = crate::release::catalog_download_repository(
        listing
            .release_url
            .as_deref()
            .unwrap_or(&listing.project_url),
    )
    .unwrap();
    let bytes = archive();
    let expected = crate::signed_catalog::digest(&bytes);
    let github =
        GithubFixture::for_repository(&repository, bytes, Some(format!("sha256:{expected}")), None);
    github.assets.lock().unwrap()[0]["name"] = json!("BodyHarvestRecompiled-v1.0.0-Windows.zip");
    github.releases.lock().unwrap()[0]["tag_name"] = json!("v1.0.0");
    let options = service
        .catalog_download_options_with_provider(id, None, None, Some(&github.provider))
        .await
        .unwrap();
    assert!(options.allowed, "{:?}", options.reason);
    assert_eq!(options.refusal, None);
    assert_eq!(options.candidates.len(), 1);
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    assert_eq!(preview.artifact.sha256.as_deref(), Some(expected.as_str()));
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    assert_eq!(pending.port_id, id);
    assert_eq!(pending.state, PendingSetupState::Downloaded);
    assert_eq!(pending.archive_sha256, expected);
    assert_eq!(
        service.pending_setups().unwrap().as_slice(),
        std::slice::from_ref(&pending)
    );
    // The registration and its external files stay exactly as the player left them.
    let status = service.library.status(id, ReleaseChannel::Stable).unwrap();
    assert_eq!(status.external_runtime.unwrap().id, record.id);
    assert!(executable.exists());
    assert!(service.library.all_installs().unwrap().is_empty());
}

fn shared_browse_observation(listing: &mut PortListing, status: &str, age_hours: i64) {
    let now = time::OffsetDateTime::now_utc();
    let observed = now - time::Duration::hours(age_hours) - time::Duration::seconds(1);
    let stamp = |value: time::OffsetDateTime| {
        value
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    };
    listing.upstream_observation = Some(serde_json::from_value(json!({
        "provider":"github","repository":"owner/game","repository_id":42,"status":status,
        "attempted_at":stamp(now),"observed_at":stamp(observed),"fresh_until":stamp(observed + time::Duration::hours(1)),
        "facts_sha256":"a".repeat(64),"release_limit":4,"releases":[{
            "id":7,"version":"v1.0","release_url":"https://github.com/owner/game/releases/tag/v1.0",
            "published_at":"2026-01-01T00:00:00Z","provider_prerelease":false,"assets_complete":true,
            "assets":[{"id":11,"name":"game.zip","url":"https://github.com/owner/game/releases/download/v1.0/game.zip",
                "size":42,"sha256":null,"platform_hints":[]}]
        }]
    })).unwrap());
}

#[tokio::test]
async fn admitted_github_listing_browses_and_acquires_only_from_its_numeric_repository() {
    for (with_sidecar, renamed) in [(false, false), (true, false), (false, true), (true, true)] {
        let (_temporary, mut service, mut request) = fixture();
        let mut listing = service.catalog.listing(&request.port_id).unwrap().clone();
        listing.id = "github-123".into();
        request.port_id = listing.id.clone();
        shared_browse_observation(&mut listing, "complete", 0);
        let format_version = crate::catalog::listings::REPOSITORY_BOUND_LISTING_FORMAT;
        assert!(
            service
                .catalog
                .clone()
                .with_listing_document(crate::CatalogListingDocument {
                    format_version,
                    listings: vec![listing.clone()],
                })
                .is_err(),
            "an observation from repository 42 must not belong to the listing for repository 123"
        );
        listing.upstream_observation = None;
        service.catalog = service
            .catalog
            .with_listing_document(crate::CatalogListingDocument {
                format_version,
                listings: vec![listing],
            })
            .unwrap();

        // The only available release API is repository 123. A name-based
        // request would reach an unrelated route.
        let bytes = archive();
        let expected = crate::signed_catalog::digest(&bytes);
        let github = GithubFixture::for_api_repository(
            "repositories/123",
            bytes,
            None,
            with_sidecar.then(|| format!("{expected}  game.zip\n")),
        );
        if renamed {
            for asset in github.assets.lock().unwrap().iter_mut() {
                let name = asset["name"].as_str().unwrap();
                asset["browser_download_url"] = json!(format!(
                    "https://github.com/new-owner/renamed-game/releases/download/v1.0/{name}"
                ));
            }
            *github.repository_identity.lock().unwrap() =
                Some(json!({"id":42,"full_name":"new-owner/renamed-game"}));
            assert!(
                service
                    .catalog_download_options_with_provider(
                        &request.port_id,
                        None,
                        None,
                        Some(&github.provider),
                    )
                    .await
                    .is_err()
            );
            *github.repository_identity.lock().unwrap() =
                Some(json!({"id":123,"full_name":"new-owner/renamed-game"}));
        }
        let options = service
            .catalog_download_options_with_provider(
                &request.port_id,
                None,
                None,
                Some(&github.provider),
            )
            .await
            .unwrap();
        assert!(options.allowed);
        assert_eq!(options.candidates.len(), 1 + usize::from(with_sidecar));
        assert!(options.candidates[0].sha256.is_none());
        if renamed {
            assert_eq!(
                options.candidates[0].release_url,
                "https://github.com/new-owner/renamed-game/releases/tag/v1.0"
            );
            let provider = CatalogDownloadProvider::Github(github.provider.clone());
            let notes = service
                .catalog_download_release_notes_inner(
                    &request.port_id,
                    &request.release_id,
                    &request.asset_id,
                    &options.candidates[0].release_url,
                    Some(&provider),
                )
                .await
                .unwrap();
            assert_eq!(notes, options.candidates[0].release_url);

            let mut listing = service.catalog.listing(&request.port_id).unwrap().clone();
            shared_browse_observation(&mut listing, "complete", 0);
            let observation = listing.upstream_observation.as_mut().unwrap();
            observation.repository_id = Some(123);
            observation.repository = "Owner/Game".into();
            observation.releases[0].release_url =
                "https://github.com/Owner/Game/releases/tag/v1.0".into();
            observation.releases[0].assets[0].url =
                "https://github.com/Owner/Game/releases/download/v1.0/game.zip".into();
            service.catalog = service
                .catalog
                .with_listing_document(crate::CatalogListingDocument {
                    format_version,
                    listings: vec![listing],
                })
                .unwrap();
            let before = github.requests.load(Ordering::SeqCst);
            let observed = service
                .catalog_download_options_with_provider(
                    &request.port_id,
                    None,
                    None,
                    Some(&github.provider),
                )
                .await
                .unwrap();
            assert_eq!(github.requests.load(Ordering::SeqCst), before);
            assert_eq!(
                observed.candidates[0].release_url,
                "https://github.com/Owner/Game/releases/tag/v1.0"
            );
            assert_eq!(
                service
                    .catalog_download_release_notes_inner(
                        &request.port_id,
                        &request.release_id,
                        &request.asset_id,
                        &observed.candidates[0].release_url,
                        Some(&provider),
                    )
                    .await
                    .unwrap(),
                notes
            );
            assert!(
                service
                    .catalog_download_release_notes_inner(
                        &request.port_id,
                        &request.release_id,
                        &request.asset_id,
                        "https://github.com/Owner/Game/releases/tag/V1.0",
                        Some(&provider),
                    )
                    .await
                    .is_err()
            );
        }

        let preview = service
            .catalog_download_preview_with_provider(&request, &github.provider)
            .await
            .unwrap();
        assert_eq!(
            preview.artifact.sha256.as_deref(),
            with_sidecar.then_some(expected.as_str())
        );
        let downloaded = service
            .download_catalog_package_with_provider(
                &request,
                &preview.preview_sha256,
                |_| {},
                &github.provider,
            )
            .await
            .unwrap();
        assert_eq!(downloaded.archive_sha256, expected);
    }
}

#[tokio::test]
async fn shared_observation_browse_counts_requests_and_keeps_exact_preview_live() {
    for size in [1, 20, 100] {
        let (_temporary, mut service, request) = fixture();
        let github = GithubFixture::new(archive(), None, None);
        let listing = service.catalog.listing(&request.port_id).unwrap().clone();
        // The measured workflow opens the upstream package chooser for each
        // distinct game, including games sharing a repository. No payload reads.
        let mut listings = (0..size)
            .map(|index| {
                let mut listing = listing.clone();
                listing.id = format!("browse-measurement-{index}");
                listing
            })
            .collect::<Vec<_>>();
        service.catalog = service
            .catalog
            .clone()
            .with_listing_document(crate::CatalogListingDocument {
                format_version: 4,
                listings: listings.clone(),
            })
            .unwrap();
        for listing in &listings {
            service
                .catalog_download_options_with_provider(
                    &listing.id,
                    None,
                    None,
                    Some(&github.provider),
                )
                .await
                .unwrap();
        }
        assert_eq!(github.requests.load(Ordering::SeqCst), size * 2);
        for listing in &mut listings {
            shared_browse_observation(listing, "complete", 0);
        }
        service.catalog = service
            .catalog
            .clone()
            .with_listing_document(crate::CatalogListingDocument {
                format_version: 4,
                listings,
            })
            .unwrap();
        let before = github.requests.load(Ordering::SeqCst);
        for _ in 0..2 {
            for index in 0..size {
                let result = service
                    .catalog_download_options_with_provider(
                        &format!("browse-measurement-{index}"),
                        None,
                        None,
                        Some(&github.provider),
                    )
                    .await
                    .unwrap();
                assert!(result.allowed);
                assert_eq!(result.selected_release_id, Some(7.into()));
                assert_eq!(result.candidates.len(), 1);
                assert!(
                    result
                        .reason
                        .unwrap()
                        .contains("Upstream metadata observed at")
                );
                assert!(!result.coverage.unwrap().release_history_complete);
                assert!(service.catalog.port(&result.port_id).is_err());
            }
        }
        assert_eq!(github.requests.load(Ordering::SeqCst), before);
        let mut exact = request.clone();
        exact.port_id = "browse-measurement-0".into();
        let preview = service
            .catalog_download_preview_with_provider(&exact, &github.provider)
            .await
            .unwrap();
        assert_ne!(
            preview.artifact.download_url,
            "https://github.com/owner/game/releases/download/v1.0/game.zip"
        );
        assert!(
            github.requests.load(Ordering::SeqCst) > before,
            "exact preview must contact the selected upstream artifact"
        );
    }
}

#[tokio::test]
async fn stale_failed_and_incomplete_browse_observations_fall_back_without_retiming() {
    for (status, age) in [
        ("complete", 2),
        ("failed", 0),
        ("incomplete", 0),
        ("unavailable", 0),
    ] {
        let (_temporary, mut service, request) = fixture();
        let github = GithubFixture::new(archive(), None, None);
        let mut listing = service.catalog.listing(&request.port_id).unwrap().clone();
        shared_browse_observation(&mut listing, status, age);
        let original = listing.upstream_observation.clone();
        service.catalog = service
            .catalog
            .clone()
            .with_listing_document(crate::CatalogListingDocument {
                format_version: 4,
                listings: vec![listing],
            })
            .unwrap();
        let result = service
            .catalog_download_options_with_provider(
                &request.port_id,
                None,
                None,
                Some(&github.provider),
            )
            .await
            .unwrap();
        assert!(result.allowed);
        assert_eq!(github.requests.load(Ordering::SeqCst), 2);
        assert_eq!(
            service
                .catalog
                .listing(&request.port_id)
                .unwrap()
                .upstream_observation,
            original
        );
    }
}

#[tokio::test]
async fn fresh_browse_observation_works_offline_but_unknown_release_and_preview_use_provider() {
    let (_temporary, mut service, request) = fixture();
    let github = GithubFixture::new(archive(), None, None);
    let provider = github.provider.clone();
    drop(github);
    let mut listing = service.catalog.listing(&request.port_id).unwrap().clone();
    shared_browse_observation(&mut listing, "complete", 0);
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(crate::CatalogListingDocument {
            format_version: 4,
            listings: vec![listing.clone()],
        })
        .unwrap();
    assert!(
        service
            .catalog_download_options_with_provider(&request.port_id, None, None, Some(&provider))
            .await
            .unwrap()
            .allowed
    );
    assert!(
        service
            .catalog_download_preview_with_provider(&request, &provider)
            .await
            .is_err()
    );
    assert!(
        provider
            .observed_catalog_download_options(
                &listing,
                Some(&999.into()),
                ReleaseChannel::Stable,
                None,
                Default::default(),
                time::OffsetDateTime::now_utc()
            )
            .is_none()
    );
    // One release in a four-release window is the whole history, so it is
    // the Preview offer too (#9702).
    assert_eq!(
        provider
            .observed_catalog_download_options(
                &listing,
                None,
                ReleaseChannel::Beta,
                None,
                Default::default(),
                time::OffsetDateTime::now_utc()
            )
            .map(|options| options.3),
        Some(Some(7))
    );
    // A full window holding only a versioned stable release cannot settle
    // Preview: an older prerelease could be newer, so the provider decides.
    let mut full = listing.clone();
    full.upstream_observation.as_mut().unwrap().release_limit = 1;
    assert!(
        provider
            .observed_catalog_download_options(
                &full,
                None,
                ReleaseChannel::Beta,
                None,
                Default::default(),
                time::OffsetDateTime::now_utc()
            )
            .is_none()
    );
    listing.upstream_observation.as_mut().unwrap().releases[0].assets[0].url =
        "https://foreign.invalid/game.zip".into();
    assert!(
        provider
            .observed_catalog_download_options(
                &listing,
                None,
                ReleaseChannel::Stable,
                None,
                Default::default(),
                time::OffsetDateTime::now_utc()
            )
            .is_none()
    );
}

#[tokio::test]
async fn browse_observation_offers_the_newest_release_of_either_kind_on_preview() {
    let (_temporary, service, request) = fixture();
    let github = GithubFixture::new(archive(), None, None);
    let provider = github.provider.clone();
    drop(github);
    let base = service.catalog.listing(&request.port_id).unwrap().clone();
    let release = |id: u64, version: &str, prerelease: bool| {
        json!({
            "id":id,"version":version,
            "release_url":format!("https://github.com/owner/game/releases/tag/{version}"),
            "published_at":"2026-01-01T00:00:00Z","provider_prerelease":prerelease,
            "assets_complete":true,
            "assets":[{"id":id * 10,"name":"game.zip",
                "url":format!("https://github.com/owner/game/releases/download/{version}/game.zip"),
                "size":42,"sha256":null,"platform_hints":[]}]
        })
    };
    for (releases, beta, stable) in [
        // tmcleroy/cps2recomp on 2026-11-30.
        (
            vec![
                release(9, "v2.0.0", false),
                release(8, "v1.6.0-beta.7", true),
            ],
            9,
            9,
        ),
        (
            vec![
                release(9, "v2.1.0-beta.1", true),
                release(8, "v2.0.0", false),
            ],
            9,
            8,
        ),
    ] {
        let mut listing = base.clone();
        shared_browse_observation(&mut listing, "complete", 0);
        listing.upstream_observation.as_mut().unwrap().releases =
            serde_json::from_value(json!(releases)).unwrap();
        for (channel, expected) in [
            (ReleaseChannel::Beta, beta),
            (ReleaseChannel::Stable, stable),
        ] {
            assert_eq!(
                provider
                    .observed_catalog_download_options(
                        &listing,
                        None,
                        channel,
                        None,
                        Default::default(),
                        time::OffsetDateTime::now_utc()
                    )
                    .map(|options| options.3),
                Some(Some(expected)),
                "{channel:?}"
            );
        }
    }
}

const SCOPED_HOLD: &str = "Sibling packages bundle original game data.";

#[tokio::test]
async fn listing_download_uses_its_namespace_in_mixed_observations_and_at_offer() {
    let (_temporary, mut service, request) = fixture();
    let github = GithubFixture::new(archive(), None, None);
    let provider = github.provider.clone();
    drop(github);
    let mut listing = service.catalog.listing(&request.port_id).unwrap().clone();
    let root = "https://github.com/owner/game/releases";
    listing.release_url = Some(format!("{root}/tag/client%2Fv1"));
    shared_browse_observation(&mut listing, "complete", 0);
    let releases = &mut listing.upstream_observation.as_mut().unwrap().releases;
    releases[0].version = "client/v1".into();
    releases[0].release_url = format!("{root}/tag/client%2Fv1");
    releases[0].assets[0].url = format!("{root}/download/client%2Fv1/game.zip");
    let mut server = releases[0].clone();
    server.id = 8.into();
    server.version = "server/v2".into();
    server.release_url = format!("{root}/tag/server%2Fv2");
    server.published_at = "2026-01-02T00:00:00Z".into();
    server.assets.clear();
    releases.insert(0, server);
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(crate::CatalogListingDocument {
            format_version: 4,
            listings: vec![listing],
        })
        .unwrap();
    let result = service
        .catalog_download_options_with_provider(&request.port_id, None, None, Some(&provider))
        .await
        .unwrap();
    assert_eq!(result.selected_release_id, Some(7.into()));
    assert_eq!(result.releases.len(), 1);
    assert_eq!(result.releases[0].tag, "client/v1");
    assert_eq!(result.candidates[0].release_tag, "client/v1");
    assert!(
        service
            .require_download_artifact(
                &request.port_id,
                "server/v2",
                "game.zip",
                None,
                Phase::Offer
            )
            .is_err()
    );
    service
        .require_download_artifact(
            &request.port_id,
            "client/v1",
            "game.zip",
            None,
            Phase::Offer,
        )
        .unwrap();
}

/// A whole download hold with one reviewed package permitted through data alone.
fn permit_reviewed_package(service: &mut PortcoveService, sha256: &str) {
    let mut document = service.catalog.listing_document().clone();
    document.format_version = 15;
    let listing = &mut document.listings[0];
    listing.download_block_reason = Some(SCOPED_HOLD.into());
    listing.restrictions = serde_json::from_value(json!([
        {"id":"download","effect":"hold","operations":["download"],
         "reason":"bundled-game-data","explanation":SCOPED_HOLD},
        {"id":"reviewed-package","effect":"permit","operations":["download"],
         "scope":{"artifacts":[{"version":"v1.0","sha256":sha256,"asset_name":"game.zip"}]}}
    ]))
    .unwrap();
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(document)
        .unwrap();
}

#[tokio::test]
async fn a_shared_feed_respects_held_and_permitted_packages_without_changing_an_explicit_release() {
    for (signed, release_hold, held_only_observation) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, false),
        (true, true, true),
    ] {
        let (_temporary, mut service, request) = fixture();
        let bytes = archive();
        let sha256 = crate::signed_catalog::digest(&bytes);
        let github = GithubFixture::new(bytes, Some(format!("sha256:{sha256}")), None);
        permit_reviewed_package(&mut service, &sha256);
        let mut sibling_asset = github.assets.lock().unwrap()[0].clone();
        sibling_asset["id"] = json!(12);
        sibling_asset["digest"] = json!(format!("sha256:{}", "4".repeat(64)));
        {
            let mut releases = github.releases.lock().unwrap();
            releases[0]["assets"] = json!(github.assets.lock().unwrap().clone());
            releases.insert(
                0,
                json!({
                    "id":8,"tag_name":"v2.0","draft":false,"prerelease":false,
                    "published_at":null,"assets":[sibling_asset.clone()],
                }),
            );
        }
        github
            .release_assets
            .lock()
            .unwrap()
            .insert(8, vec![sibling_asset]);

        let mut document = service.catalog.listing_document().clone();
        let listing = &mut document.listings[0];
        if release_hold {
            listing.restrictions = serde_json::from_value(json!([{
                "id":"test-build","effect":"hold","operations":["download"],
                "scope":{"releases":["v2.0"]},"reason":"no-useful-route","explanation":SCOPED_HOLD
            }]))
            .unwrap();
        }
        listing
            .download_asset_hints
            .insert(Platform::current().unwrap(), vec!["game.zip".into()]);
        if signed {
            shared_browse_observation(listing, "complete", 0);
            let observation = listing.upstream_observation.as_mut().unwrap();
            observation.releases[0].assets[0].sha256 = Some(sha256.clone());
            let mut sibling = observation.releases[0].clone();
            sibling.id = 8.into();
            sibling.version = "v2.0".into();
            sibling.release_url = "https://github.com/owner/game/releases/tag/v2.0".into();
            sibling.published_at = "2026-01-02T00:00:00Z".into();
            sibling.assets[0].id = 12;
            sibling.assets[0].url =
                "https://github.com/owner/game/releases/download/v2.0/game.zip".into();
            sibling.assets[0].sha256 = Some("4".repeat(64));
            observation.releases.insert(0, sibling);
            if held_only_observation {
                observation.releases.truncate(1);
            }
        }
        service.catalog = service
            .catalog
            .clone()
            .with_listing_document(document)
            .unwrap();

        let options = service
            .catalog_download_options_with_provider(
                &request.port_id,
                None,
                None,
                Some(&github.provider),
            )
            .await
            .unwrap();
        assert!(options.allowed);
        assert_eq!(options.selected_release_id, Some(7.into()));
        assert_eq!(options.candidates.len(), 1);
        assert_eq!(options.candidates[0].asset_id, 11_u64);
        assert_eq!(options.recommended_asset_id, Some(11.into()));
        assert_eq!(options.releases.len(), 2);

        let explicit = service
            .catalog_download_options_with_provider(
                &request.port_id,
                Some(8),
                None,
                Some(&github.provider),
            )
            .await
            .unwrap();
        assert!(explicit.allowed);
        assert_eq!(explicit.selected_release_id, Some(8.into()));
        assert!(explicit.candidates.is_empty());
        assert_eq!(
            github.requests.load(Ordering::SeqCst),
            if held_only_observation {
                2
            } else if signed {
                0
            } else {
                4
            }
        );
    }
}

#[tokio::test]
async fn a_reviewed_package_is_offered_while_its_held_siblings_stay_withheld() {
    let (_temporary, mut service, request) = fixture();
    let bytes = archive();
    let sha256 = crate::signed_catalog::digest(&bytes);
    let github = GithubFixture::new(bytes, Some(format!("sha256:{sha256}")), None);
    {
        let mut assets = github.assets.lock().unwrap();
        let url = assets[0]["browser_download_url"]
            .as_str()
            .unwrap()
            .replace("game.zip", "other.zip");
        assets.push(json!({
            "id":13,"name":"other.zip","size":1,"browser_download_url":url,
            "digest":format!("sha256:{}", "1".repeat(64))
        }));
    }
    permit_reviewed_package(&mut service, &sha256);
    let options = service
        .catalog_download_options_with_provider(
            &request.port_id,
            None,
            None,
            Some(&github.provider),
        )
        .await
        .unwrap();
    assert!(options.allowed, "{:?}", options.reason);
    let names: Vec<_> = options.candidates.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["game.zip"]);
    assert!(
        options
            .coverage
            .unwrap()
            .limitations
            .contains(&format!("other.zip: {SCOPED_HOLD}"))
    );
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let pending = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap();
    assert_eq!(pending.archive_sha256, sha256);
    // Older readers keep the whole legacy hold.
    let legacy = service
        .catalog
        .listing_document()
        .export_format(14)
        .unwrap();
    assert!(legacy.listings[0].restrictions.is_empty());
    assert_eq!(
        legacy.listings[0].download_block_reason.as_deref(),
        Some(SCOPED_HOLD)
    );
}

#[tokio::test]
async fn a_permitted_package_whose_downloaded_digest_differs_is_refused() {
    let (_temporary, mut service, request) = fixture();
    // No published digest: the offer cannot prove the identity, so the actual
    // bytes decide, and they are not the reviewed package.
    let github = GithubFixture::new(archive(), None, None);
    permit_reviewed_package(&mut service, &"2".repeat(64));
    let options = service
        .catalog_download_options_with_provider(
            &request.port_id,
            None,
            None,
            Some(&github.provider),
        )
        .await
        .unwrap();
    assert!(options.allowed);
    let preview = service
        .catalog_download_preview_with_provider(&request, &github.provider)
        .await
        .unwrap();
    let error = service
        .download_catalog_package_with_provider(
            &request,
            &preview.preview_sha256,
            |_| {},
            &github.provider,
        )
        .await
        .unwrap_err();
    assert_eq!(error.message, SCOPED_HOLD);
    assert_eq!(
        fs::read_dir(&request.destination_parent).unwrap().count(),
        0
    );
    // As for any failed download, nothing is published; the attempt stays
    // visible as needing attention.
    assert!(
        service
            .pending_setups()
            .unwrap()
            .iter()
            .all(|pending| pending.state != PendingSetupState::Downloaded)
    );
}

#[tokio::test]
async fn a_release_whose_packages_are_all_held_still_lists_the_reachable_releases() {
    let (_temporary, mut service, request) = fixture();
    // The selected release's only package is held; a permitted package may be
    // in another release, so the release list stays reachable.
    let github = GithubFixture::new(archive(), Some(format!("sha256:{}", "3".repeat(64))), None);
    permit_reviewed_package(&mut service, &"2".repeat(64));
    let options = service
        .catalog_download_options_with_provider(
            &request.port_id,
            None,
            None,
            Some(&github.provider),
        )
        .await
        .unwrap();
    assert!(options.candidates.is_empty());
    assert!(!options.releases.is_empty());
    assert!(options.selected_release_id.is_some());
    assert!(
        options
            .coverage
            .unwrap()
            .limitations
            .contains(&format!("game.zip: {SCOPED_HOLD}"))
    );
}

/// Every host has a package in a full CPS-2 release; overlays are Windows-only.
fn cps2_release(id: u64, tag: &str, prerelease: bool, names: &[&str]) -> Value {
    json!({
        "id":id,"tag_name":tag,"draft":false,"prerelease":prerelease,"published_at":null,
        "assets":names.iter().enumerate().map(|(index, name)| json!({
            "id":id * 100 + index as u64,"name":name,"size":1,"digest":null,
            "browser_download_url":format!("https://github.com/tmcleroy/cps2recomp/releases/download/{tag}/{name}"),
        })).collect::<Vec<_>>(),
    })
}

#[tokio::test]
async fn a_cps2_row_with_a_definition_never_recommends_a_held_overlay() {
    // #9627: listing rules now reach selection for rows with a definition.
    // #9702: the listing recommends Stable since upstream's v2.0.0.
    let (_temporary, mut service, _request) = fixture();
    service.catalog = Catalog::embedded().unwrap();
    let id = "cps2recomp-street-fighter-alpha";
    assert!(service.catalog.port(id).is_ok());
    let github = GithubFixture::for_repository("tmcleroy/cps2recomp", archive(), None, None);
    *github.releases.lock().unwrap() = vec![
        cps2_release(
            9,
            "v2.0.0",
            false,
            &[
                "CPS2Recomp-windows-x64.zip",
                "CPS2Recomp-linux-x64.tar.gz",
                "CPS2Recomp-macos-x64.zip",
                "CPS2Recomp-macos-arm64.zip",
            ],
        ),
        cps2_release(
            8,
            "test-2026-11-28-windows",
            true,
            &["CPS2Recomp-windows-x64.zip"],
        ),
        cps2_release(
            7,
            "v1.6.0-beta.7",
            false,
            &[
                "CPS2Recomp-windows-x64.zip",
                "CPS2Recomp-linux-x64.tar.gz",
                "CPS2Recomp-macos-x64.zip",
                "CPS2Recomp-macos-arm64.zip",
            ],
        ),
    ];
    let options = service
        .catalog_download_options_with_provider(id, None, None, Some(&github.provider))
        .await
        .unwrap();
    assert!(options.allowed, "{:?}", options.reason);
    assert_eq!(options.selected_release_id, Some(9.into()));
    let held: Vec<_> = options
        .releases
        .iter()
        .map(|release| {
            (
                release.tag.as_str(),
                release.hold.as_ref().map(|hold| hold.extent),
            )
        })
        .collect();
    assert_eq!(
        held,
        [
            ("v2.0.0", None),
            (
                "test-2026-11-28-windows",
                Some(crate::acquisition_restriction::DownloadHoldExtent::Releases)
            ),
            ("v1.6.0-beta.7", None),
        ]
    );
}

#[tokio::test]
async fn an_observed_window_of_held_releases_falls_back_to_the_live_read() {
    let (_temporary, mut service, request) = fixture();
    let github = GithubFixture::new(archive(), None, None);
    let held = ["v4", "v3", "v2", "v1.5"];
    {
        let mut releases = github.releases.lock().unwrap();
        for (index, tag) in held.iter().enumerate() {
            releases.insert(
                index,
                json!({"id":11 - index as u64,"tag_name":tag,"draft":false,"prerelease":false,
                    "published_at":null,"assets":[]}),
            );
        }
    }
    let mut document = service.catalog.listing_document().clone();
    document.format_version = 15;
    let listing = &mut document.listings[0];
    listing.download_block_reason = Some(SCOPED_HOLD.into());
    listing.restrictions = serde_json::from_value(json!([{
        "id":"overlays","effect":"hold","operations":["download"],
        "scope":{"releases":held},"reason":"no-useful-route","explanation":SCOPED_HOLD
    }]))
    .unwrap();
    // The signed browse window holds only the four held releases.
    shared_browse_observation(listing, "complete", 0);
    let observation = listing.upstream_observation.as_mut().unwrap();
    let template = observation.releases[0].clone();
    observation.releases = held
        .iter()
        .enumerate()
        .map(|(index, tag)| {
            let mut release = template.clone();
            release.id = (11 - index as u64).into();
            release.version = (*tag).into();
            release.release_url = format!("https://github.com/owner/game/releases/tag/{tag}");
            release.assets[0].id = 20 + index as u64;
            release.assets[0].url =
                format!("https://github.com/owner/game/releases/download/{tag}/game.zip");
            release
        })
        .collect();
    service.catalog = service
        .catalog
        .clone()
        .with_listing_document(document)
        .unwrap();
    let options = service
        .catalog_download_options_with_provider(
            &request.port_id,
            None,
            None,
            Some(&github.provider),
        )
        .await
        .unwrap();
    assert!(options.allowed, "{:?}", options.reason);
    assert_eq!(options.selected_release_id, Some(7.into()));
    // The live read, not the observation, supplied the offer.
    assert!(github.requests.load(Ordering::SeqCst) > 0);
    let listed: Vec<_> = options
        .releases
        .iter()
        .map(|release| (release.tag.as_str(), release.hold.is_some()))
        .collect();
    assert_eq!(
        listed,
        [
            ("v4", true),
            ("v3", true),
            ("v2", true),
            ("v1.5", true),
            ("v1.0", false)
        ]
    );
}
