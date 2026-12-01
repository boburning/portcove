//! Installed-game updates under the shared Preview rule (#9702, #9747): the
//! manual check and every update policy offer the channel's release, and an
//! update is offered only when that release differs from the installed one.
//! On Preview the channel's release is the newer of the newest prerelease and
//! the newest stable release: by version when both tags name one, otherwise
//! the one the provider lists first.
use super::*;

const PORT: &str = "zelda64-recomp";

type Listed = Arc<Mutex<Vec<(&'static str, bool)>>>;

/// A provider whose newest-first release list is resolved by the same shared
/// channel selector and prerelease rule the hosted providers use. Each release
/// carries the package identity `register_zelda_install` records for its tag.
struct ListedReleaseProvider {
    releases: Listed,
}

#[async_trait::async_trait]
impl ReleaseProvider for ListedReleaseProvider {
    async fn resolve(
        &self,
        port: &PortDefinition,
        channel: ReleaseChannel,
        _platform: Platform,
    ) -> Result<ResolvedRelease> {
        let releases = self.releases.lock().unwrap().clone();
        let (version, _) = crate::release::select_channel_candidate(
            &releases,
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

struct Fixture {
    service: PortcoveService,
    library: Library,
    releases: Listed,
}

/// A library with `installed` active on `channel`.
fn fixture(
    root: &Path,
    releases: Vec<(&'static str, bool)>,
    installed: &str,
    channel: ReleaseChannel,
) -> Fixture {
    let library = Library::open(root.join("library")).unwrap();
    register_zelda_install(&library, installed, true);
    let releases = Arc::new(Mutex::new(releases));
    let mut service = PortcoveService::with_provider(
        library.clone(),
        Arc::new(ListedReleaseProvider {
            releases: releases.clone(),
        }),
    )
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
    Fixture {
        service,
        library,
        releases,
    }
}

impl Fixture {
    fn publish(&self, releases: Vec<(&'static str, bool)>) {
        *self.releases.lock().unwrap() = releases;
    }

    /// The manual check, then the notify and automatic policies, agree on
    /// whether an update exists and which release it names. An offered
    /// release is staged locally so the automatic policy can activate it.
    async fn assert_offer(&self, expected: Option<&str>, installed: &str) {
        let service = &self.service;
        service
            .set_update_policy(PORT, UpdatePolicy::Notify)
            .unwrap();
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
        if let Some(expected) = expected {
            register_zelda_install(&self.library, expected, false);
        }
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
}

#[tokio::test]
async fn preview_offers_a_newer_stable_release_above_the_installed_prerelease() {
    // tmcleroy/cps2recomp on 2026-12-01.
    let temporary = tempfile::tempdir().unwrap();
    let fixture = fixture(
        temporary.path(),
        vec![
            ("v2.1.0", false),
            ("v2.0.0", false),
            ("v1.6.0-beta.7", true),
        ],
        "v1.6.0-beta.7",
        ReleaseChannel::Beta,
    );
    fixture.assert_offer(Some("v2.1.0"), "v1.6.0-beta.7").await;
}

#[tokio::test]
async fn preview_never_offers_an_older_stable_release_below_the_installed_prerelease() {
    let temporary = tempfile::tempdir().unwrap();
    let fixture = fixture(
        temporary.path(),
        vec![("v3.0-beta.1", true), ("v2.9", false)],
        "v3.0-beta.1",
        ReleaseChannel::Beta,
    );
    fixture.assert_offer(None, "v3.0-beta.1").await;
}

/// The maintenance-branch pattern: hotfixes on the stable line are listed
/// above the next major's beta. Preview stays on the beta line and offers each
/// new beta, never a hotfix: no downgrade and no flip-flop.
#[tokio::test]
async fn preview_stays_on_the_beta_line_while_hotfixes_ship_on_the_stable_line() {
    let temporary = tempfile::tempdir().unwrap();
    let fixture = fixture(
        temporary.path(),
        vec![("v3.0-beta.2", true), ("v2.9.0", false)],
        "v3.0-beta.2",
        ReleaseChannel::Beta,
    );
    fixture.assert_offer(None, "v3.0-beta.2").await;
    fixture.publish(vec![
        ("v2.9.1", false),
        ("v3.0-beta.2", true),
        ("v2.9.0", false),
    ]);
    fixture.assert_offer(None, "v3.0-beta.2").await;
    fixture.publish(vec![
        ("v3.0-beta.3", true),
        ("v2.9.1", false),
        ("v3.0-beta.2", true),
        ("v2.9.0", false),
    ]);
    fixture
        .assert_offer(Some("v3.0-beta.3"), "v3.0-beta.2")
        .await;
    fixture.publish(vec![
        ("v2.9.2", false),
        ("v3.0-beta.3", true),
        ("v2.9.1", false),
        ("v3.0-beta.2", true),
        ("v2.9.0", false),
    ]);
    fixture.assert_offer(None, "v3.0-beta.3").await;
    // The final release supersedes its prereleases.
    fixture.publish(vec![
        ("v3.0.0", false),
        ("v2.9.2", false),
        ("v3.0-beta.3", true),
    ]);
    fixture.assert_offer(Some("v3.0.0"), "v3.0-beta.3").await;
}

#[tokio::test]
async fn preview_offers_the_final_release_above_its_installed_prerelease() {
    let temporary = tempfile::tempdir().unwrap();
    let fixture = fixture(
        temporary.path(),
        vec![("v3.0.0", false), ("v3.0-beta.2", true)],
        "v3.0-beta.2",
        ReleaseChannel::Beta,
    );
    fixture.assert_offer(Some("v3.0.0"), "v3.0-beta.2").await;
}

/// Without comparable versions Preview keeps provider order.
#[tokio::test]
async fn preview_without_comparable_versions_offers_the_release_listed_first() {
    let temporary = tempfile::tempdir().unwrap();
    let fixture = fixture(
        temporary.path(),
        vec![("test-2026-11-28-windows", true), ("v2.0.0", false)],
        "v2.0.0",
        ReleaseChannel::Beta,
    );
    fixture
        .assert_offer(Some("test-2026-11-28-windows"), "v2.0.0")
        .await;
    fixture.publish(vec![
        ("release-2026-11-30", false),
        ("test-2026-11-28-windows", true),
    ]);
    fixture
        .assert_offer(Some("release-2026-11-30"), "test-2026-11-28-windows")
        .await;
}

/// An old stable release re-created at the top of the list does not displace
/// a newer installed prerelease on Preview. Stable follows provider order only
/// and offers it: an existing limit this change does not alter.
#[tokio::test]
async fn a_recreated_old_stable_release_is_not_a_preview_update() {
    let temporary = tempfile::tempdir().unwrap();
    let listed = vec![("v1.5", false), ("v2.1-beta", true), ("v2.0", false)];
    let preview = fixture(
        temporary.path(),
        listed.clone(),
        "v2.1-beta",
        ReleaseChannel::Beta,
    );
    preview.assert_offer(None, "v2.1-beta").await;
    let stable_root = tempfile::tempdir().unwrap();
    let stable = fixture(stable_root.path(), listed, "v2.0", ReleaseChannel::Stable);
    stable.assert_offer(Some("v1.5"), "v2.0").await;
}

#[tokio::test]
async fn switching_from_stable_to_preview_offers_no_older_prerelease() {
    let temporary = tempfile::tempdir().unwrap();
    let fixture = fixture(
        temporary.path(),
        vec![
            ("v2.1.0", false),
            ("v2.0.0", false),
            ("v1.6.0-beta.7", true),
        ],
        "v2.1.0",
        ReleaseChannel::Stable,
    );
    fixture.assert_offer(None, "v2.1.0").await;
    fixture
        .service
        .set_channel(PORT, ReleaseChannel::Beta)
        .unwrap();
    fixture.assert_offer(None, "v2.1.0").await;
}

#[tokio::test]
async fn preview_still_offers_a_newer_prerelease_above_the_installed_stable_release() {
    let temporary = tempfile::tempdir().unwrap();
    let fixture = fixture(
        temporary.path(),
        vec![("v3.0-beta.1", true), ("v2.9", false)],
        "v2.9",
        ReleaseChannel::Beta,
    );
    fixture.assert_offer(Some("v3.0-beta.1"), "v2.9").await;
}

#[tokio::test]
async fn stable_still_never_offers_a_newer_prerelease() {
    let temporary = tempfile::tempdir().unwrap();
    let fixture = fixture(
        temporary.path(),
        vec![("v3.0-beta.1", true), ("v2.9", false)],
        "v2.9",
        ReleaseChannel::Stable,
    );
    fixture.assert_offer(None, "v2.9").await;
}
