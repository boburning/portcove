use super::*;
use crate::test_http::{HttpServer, serve_routed_http};
use serde_json::json;
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy)]
enum Mode {
    File,
    Sevenz,
    TarXz,
    External,
    Duplicate,
    Ambiguous,
    RepeatedLink,
    OversizedPackages,
    OversizedReleases,
    HeldLatest,
    StableAbovePreview,
    PreviewAboveStable,
}

fn fixture(mode: Mode) -> (GitlabReleaseProvider, Receiver<String>, HttpServer) {
    let (root, requests, server) = serve_routed_http(40, move |request| {
        let path = request
            .split_whitespace()
            .nth(1)
            .unwrap()
            .split('?')
            .next()
            .unwrap();
        let host = request
            .lines()
            .find_map(|line| {
                line.split_once(':')
                    .filter(|(name, _)| name.eq_ignore_ascii_case("host"))
                    .map(|(_, host)| host.trim())
            })
            .unwrap();
        let root = format!("http://{host}");
        let duplicate = matches!(mode, Mode::Duplicate | Mode::Ambiguous);
        let filename = match mode {
            Mode::Sevenz => "player.7z",
            Mode::TarXz => "player.tar.xz",
            _ => "player.zip",
        };
        let link = json!({"id":7,"name":filename, "url": if matches!(mode, Mode::External) {
            "https://pixeldrain.com/u/not-a-registry-file".into()
        } else if duplicate { format!("{root}/api/v4/projects/42/packages/generic/player/v1/player.zip") }
        else { format!("{root}/owner/game/-/package_files/17/download") },
        "direct_asset_url":"https://attacker.invalid/unreviewed", "link_type":"package"});
        let release = json!({"tag_name":"v1", "assets":{"links":[]}});
        if request.starts_with("HEAD ") {
            return format!(
                "HTTP/1.1 200 OK\r\nX-Checksum-Sha256: {}\r\nContent-Length: 1\r\nConnection: close\r\n\r\n",
                "b".repeat(64)
            );
        }
        let body = if path == "/api/v4/projects/owner%2Fgame" {
            json!({"id":42,"path_with_namespace":"owner/game"})
        } else if path.ends_with("/releases") {
            if matches!(mode, Mode::OversizedReleases) {
                json!(vec![release; 101])
            } else if matches!(mode, Mode::HeldLatest) {
                json!([{"tag_name":"v2", "assets":{"links":[]}}, release])
            } else if matches!(mode, Mode::StableAbovePreview) {
                json!([
                    {"tag_name":"v2", "assets":{"links":[]}},
                    {"tag_name":"v1.6.0-beta.7", "assets":{"links":[]}},
                    release
                ])
            } else if matches!(mode, Mode::PreviewAboveStable) {
                json!([{"tag_name":"v1.1.0-beta.1", "assets":{"links":[]}}, release])
            } else {
                json!([release])
            }
        } else if path.ends_with("/releases/v1") {
            release
        } else if path.ends_with("/assets/links/7") {
            link
        } else if path.ends_with("/assets/links") {
            if matches!(mode, Mode::RepeatedLink) {
                json!([link.clone(), link])
            } else {
                json!([link])
            }
        } else if path.ends_with("/packages") {
            if matches!(mode, Mode::OversizedPackages) {
                json!(vec![json!({"id":5,"name":"player","version":"v1"}); 101])
            } else {
                json!([{"id":5,"name":"player","version":"v1"}])
            }
        } else if path.ends_with("/package_files") {
            let first = json!({"id":17,"file_name":filename,"size":1,"file_sha256": if matches!(mode, Mode::Ambiguous) {"b".repeat(64)} else {"a".repeat(64)}});
            if duplicate {
                json!([first, {"id":18,"file_name":"player.zip","size":1,"file_sha256":"b".repeat(64)}])
            } else {
                json!([first])
            }
        } else {
            panic!("unexpected fixture request: {request}")
        };
        let body = body.to_string();
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    });
    (
        GitlabReleaseProvider::with_api_root(format!("{root}/api/v4")).unwrap(),
        requests,
        server,
    )
}

#[tokio::test]
async fn registry_sevenz_candidate_keeps_exact_integrity_and_enables_generic_extraction() {
    let (provider, _requests, server) = fixture(Mode::Sevenz);
    let (candidates, coverage, _, _) = provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
        .await
        .unwrap();
    assert!(coverage.candidates_complete);
    assert_eq!(candidates.len(), 1);
    let candidate = &candidates[0];
    assert_eq!(candidate.name, "player.7z");
    assert!(candidate.can_extract);
    assert_eq!(candidate.sha256.as_deref(), Some("a".repeat(64).as_str()));
    let refreshed = provider
        .catalog_download_candidate("owner/game", &candidate.release_id, &candidate.asset_id)
        .await
        .unwrap();
    assert_eq!(refreshed, *candidate);
    server.join().unwrap();
}

#[tokio::test]
async fn registry_tar_xz_candidate_supports_checked_setup() {
    let (provider, _requests, server) = fixture(Mode::TarXz);
    let (candidates, coverage, _, _) = provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
        .await
        .unwrap();
    assert!(coverage.candidates_complete);
    let [candidate] = candidates.as_slice() else {
        panic!("expected one registry candidate");
    };
    assert_eq!(candidate.name, "player.tar.xz");
    assert!(candidate.can_extract);
    assert_eq!(candidate.sha256.as_deref(), Some("a".repeat(64).as_str()));
    server.join().unwrap();
}

#[tokio::test]
async fn registry_catalog_rejects_oversized_shared_inventory_pages() {
    let (provider, _requests, server) = fixture(Mode::OversizedPackages);
    assert!(
        provider
            .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
            .await
            .unwrap_err()
            .message
            .contains("package registry page exceeds")
    );
    server.join().unwrap();
    let (provider, _requests, server) = fixture(Mode::OversizedReleases);
    let project = provider.project_url("owner/game").unwrap();
    assert!(
        provider
            .releases(&project)
            .await
            .unwrap_err()
            .message
            .contains("release history page exceeds")
    );
    server.join().unwrap();
}

#[tokio::test]
async fn registry_catalog_binds_project_tag_link_file_and_published_integrity() {
    let (provider, requests, server) = fixture(Mode::File);
    let (candidates, coverage, releases, selected) = provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
        .await
        .unwrap();
    assert_eq!(selected, Some(release_id(42, "v1")));
    assert_eq!(candidates.len(), 1);
    assert!(coverage.candidates_complete && coverage.release_history_complete);
    assert!(releases[0].assets_complete);
    let candidate = &candidates[0];
    assert_eq!(candidate.sha256.as_deref(), Some("a".repeat(64).as_str()));
    assert_eq!(candidate.size, 1);
    assert_eq!(
        candidate.release_url,
        "https://gitlab.com/owner/game/-/releases/v1"
    );
    assert!(candidate.can_extract);
    assert!(
        matches!(&candidate.asset_id, CatalogDownloadAssetId::Foreign(CatalogForeignAssetId::Gitlab { project_id:42, link_id:7, file_id:17, tag }) if tag == "v1")
    );
    let exact = provider
        .catalog_download_candidate("owner/game", &candidate.release_id, &candidate.asset_id)
        .await
        .unwrap();
    assert_eq!(exact, *candidate);
    server.join().unwrap();
    let requests = requests.try_iter().collect::<Vec<_>>();
    // Each read asks the registry for the tag's two version spellings only.
    assert_eq!(requests.len(), 12);
    assert!(
        requests
            .iter()
            .filter(|request| request.contains("/packages?"))
            .all(|request| request.contains("package_version="))
    );
    assert!(
        requests
            .iter()
            .all(|request| !request.contains("attacker.invalid"))
    );
}

#[tokio::test]
async fn unsupported_gitlab_files_remain_explicit_incomplete_coverage() {
    let (provider, requests, server) = fixture(Mode::External);
    let (candidates, coverage, releases, _) = provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
        .await
        .unwrap();
    assert!(candidates.is_empty());
    assert!(!coverage.candidates_complete);
    assert_eq!(coverage.limitations.len(), 1);
    assert!(coverage.limitations[0].contains("outside supported"));
    assert!(!releases[0].assets_complete);
    server.join().unwrap();
    assert_eq!(requests.try_iter().count(), 3);
}

#[tokio::test]
async fn duplicate_generic_uploads_require_unique_published_header_join_and_reject_stale_file() {
    let (provider, _requests, server) = fixture(Mode::Duplicate);
    let (candidates, _, _, _) = provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
        .await
        .unwrap();
    assert!(matches!(
        &candidates[0].asset_id,
        CatalogDownloadAssetId::Foreign(CatalogForeignAssetId::Gitlab { file_id: 18, .. })
    ));
    assert_eq!(candidates[0].sha256, Some("b".repeat(64)));
    let stale = CatalogDownloadAssetId::Foreign(CatalogForeignAssetId::Gitlab {
        project_id: 42,
        tag: "v1".into(),
        link_id: 7,
        file_id: 17,
    });
    let error = provider
        .catalog_download_candidate("owner/game", &release_id(42, "v1"), &stale)
        .await
        .unwrap_err();
    assert!(error.message.contains("registry file changed"));
    server.join().unwrap();
    let (provider, _requests, server) = fixture(Mode::Ambiguous);
    let error = provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
        .await
        .unwrap_err();
    assert!(error.message.contains("uniquely identify"));
    server.join().unwrap();
}

#[tokio::test]
async fn repeated_gitlab_link_identity_and_foreign_project_are_refused() {
    let (provider, _requests, server) = fixture(Mode::RepeatedLink);
    assert!(
        provider
            .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
            .await
            .unwrap_err()
            .message
            .contains("link identity")
    );
    server.join().unwrap();
    let (provider, _requests, server) = fixture(Mode::File);
    assert!(
        provider
            .catalog_download_options(
                "owner/game",
                Some(&release_id(43, "v1")),
                ReleaseChannel::Stable,
                None
            )
            .await
            .unwrap_err()
            .message
            .contains("project changed")
    );
    server.join().unwrap();
}

#[tokio::test]
async fn constrained_catalog_transport_follows_only_the_selected_registry_file() {
    for (redirect, allowed) in [
        ("/owner/game/-/package_files/17/download", true),
        ("/owner/game/-/package_files/18/download", false),
        ("/owner/other/-/package_files/17/download", false),
        (
            "/owner/game/-/package_files/17/download?token=unexpected",
            false,
        ),
        (
            "https://attacker.invalid/owner/game/-/package_files/17/download",
            false,
        ),
    ] {
        let (root, requests, server) = serve_routed_http(4, move |request| {
            if request.starts_with("GET /api/v4/projects/42/packages/generic/player/v1/player.zip ")
            {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: {redirect}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
            } else {
                assert!(
                    allowed,
                    "refused redirect reached a second request: {request}"
                );
                assert!(request.starts_with("GET /owner/game/-/package_files/17/download "));
                "HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx".into()
            }
        });
        let provider = GitlabReleaseProvider::with_api_root(format!("{root}/api/v4")).unwrap();
        let candidate = CatalogDownloadCandidate {
            release_id: release_id(42, "v1"),
            asset_id: CatalogDownloadAssetId::Foreign(CatalogForeignAssetId::Gitlab {
                project_id: 42,
                tag: "v1".into(),
                link_id: 7,
                file_id: 17,
            }),
            release_tag: "v1".into(),
            release_url: "https://gitlab.com/owner/game/-/releases/v1".into(),
            name: "player.zip".into(),
            size: 1,
            download_url: format!(
                "{root}/api/v4/projects/42/packages/generic/player/v1/player.zip"
            ),
            sha256: Some(crate::signed_catalog::digest(b"x")),
            can_extract: true,
        };
        let client = provider
            .catalog_download_client("owner/game", &candidate)
            .unwrap();
        let result = client.get(&candidate.download_url).send().await;
        if allowed {
            assert_eq!(result.unwrap().bytes().await.unwrap().as_ref(), b"x");
        } else {
            assert!(result.unwrap_err().is_redirect());
        }
        server.join().unwrap();
        assert_eq!(requests.try_iter().count(), if allowed { 2 } else { 1 });
    }
}

/// A neutral link label cannot carry a wrong-role registry file through the
/// non-owning exact catalog download: the final filename is role-gated with a
/// typed hold, while another host's decoy is refused by host (#8602).
#[test]
fn exact_registry_filename_refuses_a_wrong_role_package() {
    let catalog = crate::Catalog::embedded().unwrap();
    let port = catalog.port("extreme-g-recompiled").unwrap();
    for file_name in [
        "ExtremeGRecompiled-v1.0.0-Windows-RelWithDebInfo-source.zip",
        "ExtremeGRecompiled-v1.0.0-Windows-RelWithDebInfo-debug.zip",
        "ExtremeGRecompiled-v1.0.0-Windows-RelWithDebInfo-setup.exe",
    ] {
        let error =
            exact_registry_file_admitted(port, Platform::WindowsX86_64, file_name).unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::Verification, "{file_name}");
        assert_eq!(
            error.details.get("route_hold").map(String::as_str),
            Some("wrong-role"),
            "{file_name}"
        );
    }
    exact_registry_file_admitted(
        port,
        Platform::WindowsX86_64,
        "ExtremeGRecompiled-v1.0.0-Windows-RelWithDebInfo.zip",
    )
    .unwrap();
    let error = exact_registry_file_admitted(
        port,
        Platform::WindowsX86_64,
        "ExtremeGRecompiled-v1.0.0-Linux-X64-Release-source.zip",
    )
    .unwrap_err();
    assert!(!error.details.contains_key("route_hold"), "{error:?}");
}

#[tokio::test]
async fn a_held_latest_tag_is_listed_but_never_recommended() {
    // #9627: an exact-tag listing hold applies to GitLab selection and picker.
    let mut listing: crate::PortListing = serde_json::from_value(json!({
        "id":"fixture","name":"Fixture","summary":"","project_url":"https://gitlab.com/owner/game",
        "platforms":[]
    }))
    .unwrap();
    listing.restrictions = serde_json::from_value(json!([{
        "id":"overlay","effect":"hold","operations":["download"],"scope":{"releases":["v2"]},
        "reason":"no-useful-route","explanation":"Needs an existing copy.","tracking_issue":7385
    }]))
    .unwrap();
    let rules = crate::acquisition_restriction::EffectiveRestrictions::listing_only(&listing);
    let (provider, _requests, server) = fixture(Mode::HeldLatest);
    let (candidates, _, releases, selected) = provider
        .catalog_download_options_held(
            "owner/game",
            None,
            ReleaseChannel::Stable,
            None,
            Some((&rules, crate::Platform::WindowsX86_64)),
        )
        .await
        .unwrap();
    assert_eq!(selected, Some(release_id(42, "v1")));
    assert_eq!(candidates.len(), 1);
    let listed: Vec<_> = releases
        .iter()
        .map(|release| {
            (
                release.tag.as_str(),
                release.hold.as_ref().map(|hold| hold.extent),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (
                "v2",
                Some(crate::acquisition_restriction::DownloadHoldExtent::Releases)
            ),
            ("v1", None),
        ]
    );
    server.join().unwrap();
    // Without listing rules the newest release stays the recommendation.
    let (provider, _requests, server) = fixture(Mode::HeldLatest);
    let (_, _, releases, selected) = provider
        .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None)
        .await
        .unwrap();
    assert_eq!(selected, Some(release_id(42, "v2")));
    assert!(releases.iter().all(|release| release.hold.is_none()));
    server.join().unwrap();
}

#[tokio::test]
async fn preview_offers_the_newest_unheld_release_of_either_kind() {
    // #9702: a newer stable release is offered above an older prerelease; a
    // newer prerelease stays the Preview offer; Stable never offers one.
    let mut listing: crate::PortListing = serde_json::from_value(json!({
        "id":"fixture","name":"Fixture","summary":"","project_url":"https://gitlab.com/owner/game",
        "platforms":[]
    }))
    .unwrap();
    listing.restrictions = serde_json::from_value(json!([{
        "id":"overlay","effect":"hold","operations":["download"],"scope":{"releases":["v2"]},
        "reason":"no-useful-route","explanation":"Needs an existing copy.","tracking_issue":7385
    }]))
    .unwrap();
    let held = crate::acquisition_restriction::EffectiveRestrictions::listing_only(&listing);
    for (mode, channel, holds, expected) in [
        (Mode::StableAbovePreview, ReleaseChannel::Beta, false, "v2"),
        (
            Mode::StableAbovePreview,
            ReleaseChannel::Stable,
            false,
            "v2",
        ),
        // The held newer stable steps down to the newest unheld release.
        (
            Mode::StableAbovePreview,
            ReleaseChannel::Beta,
            true,
            "v1.6.0-beta.7",
        ),
        (Mode::StableAbovePreview, ReleaseChannel::Stable, true, "v1"),
        (
            Mode::PreviewAboveStable,
            ReleaseChannel::Beta,
            false,
            "v1.1.0-beta.1",
        ),
        (
            Mode::PreviewAboveStable,
            ReleaseChannel::Stable,
            false,
            "v1",
        ),
    ] {
        let (provider, _requests, server) = fixture(mode);
        let (_, _, _, selected) = provider
            .catalog_download_options_held(
                "owner/game",
                None,
                channel,
                None,
                holds.then_some((&held, crate::Platform::WindowsX86_64)),
            )
            .await
            .unwrap();
        assert_eq!(
            selected,
            Some(release_id(42, expected)),
            "{channel:?} holds={holds}"
        );
        server.join().unwrap();
    }
}
