//! Installed-game updates under the shared Preview rule (#9702, #9747): the
//! manual check and every update policy offer the channel's newest release in
//! provider order, and an update is offered only when that release differs from
//! the installed one.
use super::*;

const PORT: &str = "zelda64-recomp";

/// A provider whose newest-first release list is resolved by the same shared
/// channel selector and prerelease rule the hosted providers use. Each release
/// carries the package identity `register_zelda_install` records for its tag.
struct ListedReleaseProvider {
    releases: Vec<(&'static str, bool)>,
}

#[async_trait::async_trait]
impl ReleaseProvider for ListedReleaseProvider {
    async fn resolve(
        &self,
        port: &PortDefinition,
        channel: ReleaseChannel,
        _platform: Platform,
    ) -> Result<ResolvedRelease> {
        let (version, _) = crate::release::select_channel_candidate(
            &self.releases,
            channel,
            port.release.rolling_tag.as_deref(),
            |_| true,
            |(tag, prerelease)| crate::release::is_prerelease(*prerelease, tag),
            |(tag, _)| *tag,
        )
        .ok_or_else(|| PortcoveError::not_found("no published release in this channel"))?;
        Ok(ResolvedRelease {
            version: (*version).into(),
            channel,
            published_at: None,
            asset: crate::ReleaseAsset {
                name: format!("{}-{version}.zip", port.id),
                url: "https://invalid.example/test.zip".into(),
                size: 4,
                sha256: hex::encode(Sha256::digest(format!("{}:{version}", port.id))),
            },
            uploader_continuity: None,
        })
    }
}

/// A library with `installed` active (and `retained` registered but inactive,
/// so an automatic update can activate it without a download) on `channel`.
fn fixture(
    root: &Path,
    releases: Vec<(&'static str, bool)>,
    installed: &str,
    retained: &[&str],
    channel: ReleaseChannel,
) -> PortcoveService {
    let library = Library::open(root.join("library")).unwrap();
    register_zelda_install(&library, installed, true);
    for version in retained {
        register_zelda_install(&library, version, false);
    }
    let mut service =
        PortcoveService::with_provider(library, Arc::new(ListedReleaseProvider { releases }))
            .unwrap();
    let mut document = service.catalog.authoritative_document();
    document
        .ports
        .iter_mut()
        .find(|port| port.id == PORT)
        .unwrap()
        .channels = vec![ReleaseChannel::Stable, ReleaseChannel::Beta];
    service.replace_catalog_for_test(
        Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap(),
    );
    service.set_channel(PORT, channel).unwrap();
    service
}

/// The manual check, then the notify and automatic policies, agree on whether
/// an update exists and which release it names.
async fn assert_offer(service: &PortcoveService, expected: Option<&str>, installed: &str) {
    let check = service.check_update(PORT).await.unwrap();
    assert_eq!(check.installed_version.as_deref(), Some(installed));
    assert_eq!(check.update_available, expected.is_some(), "{check:?}");
    if let Some(expected) = expected {
        assert_eq!(check.release.version, expected);
    }
    let notify = service.reconcile(PORT, |_| {}).await.unwrap();
    assert_eq!(
        notify.action,
        if expected.is_some() {
            ReconcileAction::Notify
        } else {
            ReconcileAction::UpToDate
        }
    );
    assert_eq!(notify.check.release.version, check.release.version);
    service
        .set_update_policy(PORT, UpdatePolicy::Automatic)
        .unwrap();
    let automatic = service.reconcile(PORT, |_| {}).await.unwrap();
    assert_eq!(automatic.check.release.version, check.release.version);
    let active = service.status(PORT).unwrap().active.unwrap().version;
    match expected {
        Some(expected) => {
            assert_eq!(automatic.action, ReconcileAction::Activated);
            assert_eq!(active, expected);
            // The activated release is the channel's release: no loop.
            let again = service.check_update(PORT).await.unwrap();
            assert!(!again.update_available, "{again:?}");
            assert_eq!(
                service.reconcile(PORT, |_| {}).await.unwrap().action,
                ReconcileAction::UpToDate
            );
        }
        None => {
            assert_eq!(automatic.action, ReconcileAction::UpToDate);
            assert_eq!(active, installed);
        }
    }
}

#[tokio::test]
async fn preview_offers_a_newer_stable_release_above_the_installed_prerelease() {
    // tmcleroy/cps2recomp on 2026-12-01.
    let temporary = tempfile::tempdir().unwrap();
    let service = fixture(
        temporary.path(),
        vec![
            ("v2.1.0", false),
            ("v2.0.0", false),
            ("v1.6.0-beta.7", true),
        ],
        "v1.6.0-beta.7",
        &["v2.1.0"],
        ReleaseChannel::Beta,
    );
    assert_offer(&service, Some("v2.1.0"), "v1.6.0-beta.7").await;
}

#[tokio::test]
async fn preview_never_offers_an_older_stable_release_below_the_installed_prerelease() {
    let temporary = tempfile::tempdir().unwrap();
    let service = fixture(
        temporary.path(),
        vec![("v3.0-beta.1", true), ("v2.9", false)],
        "v3.0-beta.1",
        &["v2.9"],
        ReleaseChannel::Beta,
    );
    assert_offer(&service, None, "v3.0-beta.1").await;
}

#[tokio::test]
async fn preview_still_offers_a_newer_prerelease_above_the_installed_stable_release() {
    let temporary = tempfile::tempdir().unwrap();
    let service = fixture(
        temporary.path(),
        vec![("v3.0-beta.1", true), ("v2.9", false)],
        "v2.9",
        &["v3.0-beta.1"],
        ReleaseChannel::Beta,
    );
    assert_offer(&service, Some("v3.0-beta.1"), "v2.9").await;
}

#[tokio::test]
async fn stable_still_never_offers_a_newer_prerelease() {
    let temporary = tempfile::tempdir().unwrap();
    let service = fixture(
        temporary.path(),
        vec![("v3.0-beta.1", true), ("v2.9", false)],
        "v2.9",
        &["v3.0-beta.1"],
        ReleaseChannel::Stable,
    );
    assert_offer(&service, None, "v2.9").await;
}
