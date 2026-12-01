//! Selection never recommends a held release (#9627 S1). Fixtures follow the
//! real `tmcleroy/cps2recomp` shape: twelve reviewed overlay tags are held, and
//! the fresh test builds and full releases stay offered.
use super::*;
use crate::acquisition_restriction::acquisition_restriction_tests::REVIEWED_LISTING_PERMITS;
use crate::acquisition_restriction::{AcquisitionRestriction, DownloadHoldExtent};
use crate::test_http::serve_http;
use crate::{Catalog, Platform, RestrictionReason};
use serde_json::json;
use std::collections::BTreeSet;

const WINDOWS: Platform = Platform::WindowsX86_64;
const FULL: &[&str] = &[
    "CPS2Recomp-windows-x64.zip",
    "CPS2Recomp-linux-x64.tar.gz",
    "CPS2Recomp-macos-arm64.zip",
];
const OVERLAY: &[&str] = &["CPS2Recomp-windows-x64.zip"];
const MVSC_OVERLAY: &[&str] = &["mvsc-windows-x64-2026-11-22.zip"];

fn digest(seed: u64) -> String {
    format!("sha256:{seed:064x}")
}

/// A provider release whose assets carry provider digests `id * 100 + n`, or
/// none.
fn release(id: u64, tag: &str, prerelease: bool, assets: &[&str], digests: bool) -> GithubRelease {
    serde_json::from_value(json!({
        "id": id, "tag_name": tag, "draft": false, "prerelease": prerelease,
        "published_at": null,
        "assets": assets.iter().enumerate().map(|(index, name)| json!({
            "id": id * 100 + index as u64, "name": name, "size": 1,
            "browser_download_url":
                format!("https://github.com/tmcleroy/cps2recomp/releases/download/{tag}/{name}"),
            "digest": digests.then(|| digest(id * 100 + index as u64)),
        })).collect::<Vec<_>>(),
    }))
    .unwrap()
}

/// Newest first, as upstream lists them on 2026-11-30.
fn cps2_history(digests: bool) -> Vec<GithubRelease> {
    let mut releases = Vec::new();
    let mut add = |tag: &str, prerelease: bool, assets: &[&str]| {
        let id = 1_000 - releases.len() as u64;
        releases.push(release(id, tag, prerelease, assets, digests));
    };
    add("v2.0.0", false, FULL);
    add("test-2026-11-28-windows", true, OVERLAY);
    add("test-2026-11-27-windows-3", true, OVERLAY);
    add("test-2026-11-27-windows-2", true, OVERLAY);
    add("test-2026-11-27-windows", true, OVERLAY);
    add("test-2026-11-26-windows-2", true, OVERLAY);
    add("test-2026-11-26-windows", true, OVERLAY);
    // The provider flag is unset; the tag alone makes it a preview.
    add("v1.6.0-beta.7", false, FULL);
    add("test-2026-11-23-windows", true, OVERLAY);
    add("test-2026-11-22-windows-3", true, MVSC_OVERLAY);
    add("test-2026-11-22-windows-2", true, MVSC_OVERLAY);
    add("test-2026-11-22-windows", true, OVERLAY);
    add("test-2026-11-19-windows-3", true, OVERLAY);
    add("test-2026-11-19-windows-2", true, OVERLAY);
    add("test-2026-11-19-windows", true, OVERLAY);
    add("test-2026-11-18-windows-2", true, OVERLAY);
    add("test-2026-11-18-windows", true, OVERLAY);
    add("v1.6.0-beta.6", false, FULL);
    add("v1.6.0-beta.2", false, FULL);
    add("v1.5.0", false, FULL);
    releases
}

const HELD: [&str; 12] = [
    "test-2026-11-19-windows",
    "test-2026-11-19-windows-2",
    "test-2026-11-19-windows-3",
    "test-2026-11-22-windows",
    "test-2026-11-22-windows-2",
    "test-2026-11-22-windows-3",
    "test-2026-11-26-windows",
    "test-2026-11-26-windows-2",
    "test-2026-11-27-windows",
    "test-2026-11-27-windows-2",
    "test-2026-11-27-windows-3",
    "test-2026-11-28-windows",
];

fn without(releases: &[GithubRelease], tags: &[&str]) -> Vec<GithubRelease> {
    releases
        .iter()
        .filter(|release| !tags.contains(&release.tag_name.as_str()))
        .cloned()
        .collect()
}

fn scope(
    rules: Option<&EffectiveRestrictions>,
    platform: Platform,
) -> GithubCatalogDownloadScope<'_> {
    GithubCatalogDownloadScope {
        listing_rules: rules.map(|rules| (rules, platform)),
        ..Default::default()
    }
}

fn pick<'a>(
    scope: &GithubCatalogDownloadScope<'_>,
    releases: &'a [GithubRelease],
    channel: ReleaseChannel,
) -> Option<&'a str> {
    scope
        .select(releases, channel, None, |_| true)
        .map(|release| release.tag_name.as_str())
}

fn rules(value: serde_json::Value) -> EffectiveRestrictions {
    let restrictions: Vec<AcquisitionRestriction> = serde_json::from_value(value).unwrap();
    let mut listing: crate::PortListing = serde_json::from_value(json!({
        "id":"fixture","name":"Fixture","summary":"","project_url":"https://github.com/owner/game",
        "platforms":[]
    }))
    .unwrap();
    listing.restrictions = restrictions;
    EffectiveRestrictions::listing_only(&listing)
}

/// The selection every client made before listing rules reached it: the
/// first published release of the channel in this namespace and stream, with
/// Preview's rule of that time (the newest prerelease, else the newest stable
/// release), which the publication observer's projection still uses (#9702).
fn previous_selection(releases: &[GithubRelease], channel: ReleaseChannel) -> Option<&str> {
    crate::release::select_observation_channel_candidate(
        releases,
        channel,
        None,
        |release| !release.draft,
        is_beta_release,
        |release| &release.tag_name,
    )
    .map(|release| release.tag_name.as_str())
}

#[test]
fn cps2_rows_with_and_without_a_definition_never_recommend_a_held_overlay() {
    let catalog = Catalog::embedded().unwrap();
    // One listing-only row and one row with a user-prepared definition.
    for id in ["final-fight-cps2-recomp", "cps2recomp-street-fighter-alpha"] {
        let listing = catalog.listing(id).unwrap();
        assert_eq!(
            catalog.port(id).is_ok(),
            id.starts_with("cps2recomp-"),
            "{id} definition"
        );
        let restrictions = EffectiveRestrictions::listing_only(listing);
        let scope = GithubCatalogDownloadScope {
            listing_rules: Some((&restrictions, WINDOWS)),
            package_hints: listing
                .download_asset_hints
                .get(&WINDOWS)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            ..Default::default()
        };
        for digests in [true, false] {
            let history = cps2_history(digests);
            // On 2026-11-29: the held overlay is newest and the full beta is
            // further down. Preview recommends the full beta.
            let before_v2 = without(&history, &["v2.0.0"]);
            assert_eq!(
                pick(&scope, &before_v2, ReleaseChannel::Beta),
                Some("v1.6.0-beta.7"),
                "{id}"
            );
            assert_eq!(
                pick(&scope, &before_v2, ReleaseChannel::Stable),
                Some("v1.5.0"),
                "{id}"
            );
            assert_eq!(
                pick(&scope, &history, ReleaseChannel::Stable),
                Some("v2.0.0"),
                "{id}"
            );
            // On 2026-11-30 the newer stable v2.0.0 is the Preview offer too
            // (#9702): Preview takes the newest offerable release of either
            // kind.
            assert_eq!(
                pick(&scope, &history, ReleaseChannel::Beta),
                Some("v2.0.0"),
                "{id}"
            );
            // The three fresh test builds stay offered.
            let fresh = without(&history, &["v2.0.0", "v1.6.0-beta.7"]);
            assert_eq!(
                pick(&scope, &fresh, ReleaseChannel::Beta),
                Some("test-2026-11-23-windows")
            );
            let older = without(&fresh, &["test-2026-11-23-windows"]);
            assert_eq!(
                pick(&scope, &older, ReleaseChannel::Beta),
                Some("test-2026-11-18-windows-2")
            );
            // Holds stay exact: a newer unseen overlay-shaped build is offered
            // until a reviewer adds its tag.
            let mut unseen = history.clone();
            unseen.insert(
                0,
                release(2_000, "test-2026-11-30-windows", true, OVERLAY, digests),
            );
            assert_eq!(
                pick(&scope, &unseen, ReleaseChannel::Beta),
                Some("test-2026-11-30-windows")
            );
            // A window of only held releases selects nothing, so Core reads on.
            assert_eq!(
                pick(&scope, &history[1..7], ReleaseChannel::Beta),
                None,
                "{id}"
            );
            assert_eq!(
                pick(&scope, &history[1..7], ReleaseChannel::Stable),
                None,
                "{id}"
            );
            // No prefix of the history, as a bounded window reads it, ever
            // yields a held release.
            for end in 1..=history.len() {
                for channel in [ReleaseChannel::Beta, ReleaseChannel::Stable] {
                    if let Some(tag) = pick(&scope, &history[..end], channel) {
                        assert!(!HELD.contains(&tag), "{id} {end} {channel:?} {tag}");
                    }
                }
            }
        }
        for release in cps2_history(true) {
            let hold = scope.release_hold(&release);
            if HELD.contains(&release.tag_name.as_str()) {
                let hold = hold.unwrap();
                assert_eq!(hold.extent, DownloadHoldExtent::Releases, "{id}");
                assert_eq!(hold.reason, RestrictionReason::NoUsefulRoute, "{id}");
                assert_eq!(
                    hold.tracking_issue, listing.restrictions[0].tracking_issue,
                    "{id}"
                );
                assert!(hold.tracking_issue.is_some(), "{id}");
                assert!(!hold.offer_withheld, "{id}");
            } else {
                assert_eq!(hold, None, "{id} {}", release.tag_name);
            }
        }
    }
}

#[test]
fn the_fallback_applies_only_where_listing_rules_exist() {
    // Unrestricted listings keep today's selection exactly, including a held
    // tag's absence of meaning and packages that do not suit this host.
    let mut histories = vec![cps2_history(true), cps2_history(false)];
    histories.push(vec![
        release(3, "v3", false, &["source.tar.gz"], true),
        release(2, "v2-beta.1", true, &["game-windows-x64.zip"], false),
        release(1, "v1", false, &["game-linux.tar.gz"], true),
    ]);
    let mut draft = release(4, "v4", false, FULL, true);
    draft.draft = true;
    histories.push(vec![draft, release(1, "v1", false, FULL, true)]);
    for platform in [WINDOWS, Platform::LinuxX86_64, Platform::MacosAarch64] {
        let unrestricted = scope(None, platform);
        for history in &histories {
            assert_eq!(
                pick(&unrestricted, history, ReleaseChannel::Stable),
                previous_selection(history, ReleaseChannel::Stable),
                "{platform:?}"
            );
            // Preview offers the newest published release of either kind
            // (#9702) whether or not listing rules exist.
            assert_eq!(
                pick(&unrestricted, history, ReleaseChannel::Beta),
                history
                    .iter()
                    .find(|release| !release.draft)
                    .map(|release| release.tag_name.as_str()),
                "{platform:?}"
            );
            for release in history {
                assert_eq!(unrestricted.release_hold(release), None);
            }
        }
    }
    // Before this repair, the newest release was recommended on CPS-2 rows
    // whose listing rules did not reach selection.
    assert_eq!(
        previous_selection(&cps2_history(true), ReleaseChannel::Beta),
        Some("test-2026-11-28-windows")
    );
}

#[test]
fn preview_offers_the_newest_offerable_release_of_either_kind() {
    // An exact-package hold on each prerelease's only Windows package.
    let releases = [
        release(5, "v3.0.0-beta.1", true, &["game-windows-x64.zip"], true),
        release(4, "v2.1.0", false, &["game-windows-x64.zip"], true),
        release(3, "v2.0.0", false, &["game-windows-x64.zip"], true),
        release(2, "v2.0.0-beta.1", true, &["game-windows-x64.zip"], true),
        release(1, "v1.0.0", false, &["game-windows-x64.zip"], true),
    ];
    let held =
        |id: u64, tag: &str| json!({"version":tag,"sha256":digest(id * 100)[7..].to_owned()});
    let all_previews = rules(json!([{
        "id":"defective","effect":"hold","operations":["download"],
        "scope":{"artifacts":[held(5, "v3.0.0-beta.1"), held(2, "v2.0.0-beta.1")]},
        "reason":"known-defective-artifact","explanation":"Defective."
    }]));
    let scoped = scope(Some(&all_previews), WINDOWS);
    assert_eq!(
        pick(&scoped, &releases, ReleaseChannel::Beta),
        Some("v2.1.0")
    );
    assert_eq!(
        pick(&scoped, &releases, ReleaseChannel::Stable),
        Some("v2.1.0")
    );
    // A newer offerable stable release wins over an older offerable
    // prerelease (#9702).
    let newest_preview = rules(json!([{
        "id":"defective","effect":"hold","operations":["download"],
        "scope":{"artifacts":[held(5, "v3.0.0-beta.1")]},
        "reason":"known-defective-artifact","explanation":"Defective."
    }]));
    let scoped = scope(Some(&newest_preview), WINDOWS);
    assert_eq!(
        pick(&scoped, &releases, ReleaseChannel::Beta),
        Some("v2.1.0")
    );
    // With the newer stable releases also held, the older offerable
    // prerelease is the newest offerable release.
    let newer = rules(json!([{
        "id":"defective","effect":"hold","operations":["download"],
        "scope":{"artifacts":[held(5, "v3.0.0-beta.1")]},
        "reason":"known-defective-artifact","explanation":"Defective."
    }, {
        "id":"withdrawn","effect":"hold","operations":["download"],
        "scope":{"releases":["v2.1.0","v2.0.0"]},
        "reason":"known-defective-artifact","explanation":"Defective."
    }]));
    let scoped = scope(Some(&newer), WINDOWS);
    assert_eq!(
        pick(&scoped, &releases, ReleaseChannel::Beta),
        Some("v2.0.0-beta.1")
    );
    assert_eq!(
        pick(&scoped, &releases, ReleaseChannel::Stable),
        Some("v1.0.0")
    );
    // Stable steps over a held stable release to the newest offerable one.
    let stable = rules(json!([{
        "id":"defective","effect":"hold","operations":["download"],
        "scope":{"releases":["v2.1.0"]},
        "reason":"known-defective-artifact","explanation":"Defective."
    }]));
    let scoped = scope(Some(&stable), WINDOWS);
    assert_eq!(
        pick(&scoped, &releases, ReleaseChannel::Stable),
        Some("v2.0.0")
    );
    assert_eq!(
        pick(&scoped, &releases, ReleaseChannel::Beta),
        Some("v3.0.0-beta.1")
    );
}

#[test]
fn provider_digests_decide_offerable_packages_as_specified() {
    let with = [
        release(2, "v2", false, &["game-windows-x64.zip"], true),
        release(1, "v1", false, &["game-windows-x64.zip"], true),
    ];
    let without_digests = [
        release(2, "v2", false, &["game-windows-x64.zip"], false),
        release(1, "v1", false, &["game-windows-x64.zip"], false),
    ];
    let sha = |id: u64| digest(id * 100)[7..].to_owned();
    // An artifact-scoped hold: a digest decides the package; without one it
    // stays offerable, and the final check on its bytes refuses it.
    let artifact_hold = rules(json!([{
        "id":"defective","effect":"hold","operations":["download"],
        "scope":{"artifacts":[{"version":"v2","sha256":sha(2)}]},
        "reason":"known-defective-artifact","explanation":"Defective."
    }]));
    let scoped = scope(Some(&artifact_hold), WINDOWS);
    assert_eq!(pick(&scoped, &with, ReleaseChannel::Stable), Some("v1"));
    assert_eq!(
        pick(&scoped, &without_digests, ReleaseChannel::Stable),
        Some("v2")
    );
    assert_eq!(scoped.release_hold(&without_digests[0]), None);
    // A whole hold with an exact permit for v1's package: with digests only
    // the permitted package is offerable. Without them a package is held
    // unless a permit names its release.
    let reviewed = |version: &str, id: u64| {
        rules(json!([
            {"id":"review","effect":"hold","operations":["download"],
             "reason":"package-facts-unresolved","explanation":"Not reviewed."},
            {"id":"reviewed","effect":"permit","operations":["download"],
             "scope":{"artifacts":[{"version":version,"sha256":sha(id),"asset_name":"game-windows-x64.zip"}]}}
        ]))
    };
    let v1 = reviewed("v1", 1);
    let scoped = scope(Some(&v1), WINDOWS);
    assert_eq!(pick(&scoped, &with, ReleaseChannel::Stable), Some("v1"));
    assert_eq!(
        pick(&scoped, &without_digests, ReleaseChannel::Stable),
        Some("v1")
    );
    let v2 = reviewed("v2", 2);
    let scoped = scope(Some(&v2), WINDOWS);
    assert_eq!(
        pick(&scoped, &without_digests, ReleaseChannel::Stable),
        Some("v2")
    );
    // A digest that differs from the permitted one is held.
    let mismatched = [release(2, "v2", false, &["game-windows-x64.zip"], true)];
    let other = reviewed("v2", 7);
    assert_eq!(
        pick(
            &scope(Some(&other), WINDOWS),
            &mismatched,
            ReleaseChannel::Stable
        ),
        None
    );
}

#[test]
fn an_artifact_permit_counts_at_selection_only_when_it_names_the_known_release() {
    let restrictions = rules(json!([
        {"id":"review","effect":"hold","operations":["download"],
         "reason":"package-facts-unresolved","explanation":"Not reviewed."},
        {"id":"reviewed","effect":"permit","operations":["download"],
         "scope":{"artifacts":[{"version":"v1","sha256":"1".repeat(64)}]}}
    ]));
    let scoped = scope(Some(&restrictions), WINDOWS);
    let named = release(1, "v1", false, &["game-windows-x64.zip"], false);
    let other = release(2, "v2", false, &["game-windows-x64.zip"], false);
    assert_eq!(scoped.release_hold(&named), None);
    let hold = scoped.release_hold(&other).unwrap();
    assert_eq!(hold.extent, DownloadHoldExtent::ReviewedPackagesOnly);
    assert_eq!(hold.reason, RestrictionReason::PackageFactsUnresolved);
    // The offer itself is unchanged: a deferred package of another release
    // still waits for its bytes, which the final check decides.
    let mut offer = RestrictionSubject::deferred(RestrictedOperation::Download).on(WINDOWS);
    offer.release = Knowledge::Known("v2");
    assert!(!restrictions.evaluate(&offer).is_held());
    assert!(restrictions.evaluate(&offer.at_selection()).is_held());
    // Exact holds are unaffected by the selection precision.
    let exact = rules(json!([{
        "id":"defective","effect":"hold","operations":["download"],
        "scope":{"artifacts":[{"version":"v1","sha256":"1".repeat(64)}]},
        "reason":"known-defective-artifact","explanation":"Defective."
    }]));
    assert_eq!(scope(Some(&exact), WINDOWS).release_hold(&named), None);
}

#[test]
fn a_host_without_an_offerable_package_keeps_an_unheld_release_to_explain() {
    // CPS-2 ships Windows-only overlays and full releases for every system;
    // a host with no suitable package anywhere still never gets a held tag.
    let catalog = Catalog::embedded().unwrap();
    let restrictions =
        EffectiveRestrictions::listing_only(catalog.listing("final-fight-cps2-recomp").unwrap());
    let history: Vec<_> = cps2_history(true)
        .into_iter()
        .filter(|release| release.tag_name.starts_with("test-"))
        .collect();
    let linux = scope(Some(&restrictions), Platform::LinuxX86_64);
    assert_eq!(pick(&linux, &history, ReleaseChannel::Beta), None);
    assert_eq!(
        linux
            .select_unoffered(&history, ReleaseChannel::Beta, None)
            .map(|release| release.tag_name.as_str()),
        Some("test-2026-11-23-windows")
    );
    assert!(
        scope(None, Platform::LinuxX86_64)
            .select_unoffered(&history, ReleaseChannel::Beta, None)
            .is_none()
    );
}

fn response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Releases `v{last}` down to `v{first}`, newest first, each with one Windows
/// package whose provider digest is `id * 100`.
fn page(last: u64, first: u64) -> String {
    serde_json::to_string(
        &(first..=last)
            .rev()
            .map(|id| {
                json!({
                    "id": id, "tag_name": format!("v{id}"), "draft": false, "prerelease": false,
                    "published_at": null,
                    "assets": [{"id": id * 100, "name": "game-windows-x64.zip", "size": 1,
                        "browser_download_url":
                            format!("https://github.com/owner/game/releases/download/v{id}/game-windows-x64.zip"),
                        "digest": digest(id * 100)}],
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn assets(id: u64) -> String {
    serde_json::to_string(
        &json!([{"id": id * 100, "name": "game-windows-x64.zip", "size": 1,
        "browser_download_url":
            format!("https://github.com/owner/game/releases/download/v{id}/game-windows-x64.zip"),
        "digest": digest(id * 100)}]),
    )
    .unwrap()
}

#[tokio::test]
async fn the_live_window_counts_choosable_releases_and_lists_held_ones_as_unavailable() {
    let restrictions = rules(json!([{
        "id":"overlays","effect":"hold","operations":["download"],
        "scope":{"releases":["v16","v15","v13","v12"]},
        "reason":"no-useful-route","explanation":"Needs an existing copy.","tracking_issue":7385
    }]));
    let (root, requests, server) = serve_http(vec![response(&page(16, 1)), response(&assets(14))]);
    let provider = GithubReleaseProvider::with_api_root(root).unwrap();
    let (candidates, coverage, summaries, selected) = provider
        .catalog_download_options_window(
            ("owner/game", None),
            None,
            ReleaseChannel::Stable,
            None,
            scope(Some(&restrictions), WINDOWS),
            0,
        )
        .await
        .unwrap();
    server.join().unwrap();
    assert_eq!(selected, Some(14));
    assert_eq!(candidates.len(), 1);
    let listed: Vec<_> = summaries
        .iter()
        .map(|release| (release.tag.clone(), release.hold.is_some()))
        .collect();
    // Ten choosable releases, with the four held ones among them in addition.
    let expected: Vec<_> = (3..=16)
        .rev()
        .map(|id| (format!("v{id}"), [16, 15, 13, 12].contains(&id)))
        .collect();
    assert_eq!(listed, expected);
    let hold = summaries[0].hold.as_ref().unwrap();
    assert_eq!(hold.extent, DownloadHoldExtent::Releases);
    assert_eq!(hold.tracking_issue, Some(7385));
    // Two older releases lie beyond the window.
    assert!(!coverage.release_history_complete);
    assert_eq!(coverage.release_limit, RELEASE_LIMIT);
    let paths = requests.try_iter().collect::<Vec<_>>();
    assert!(paths[0].contains("per_page=100"), "{}", paths[0]);
}

#[tokio::test]
async fn a_window_of_stable_releases_reads_on_for_a_prerelease_to_compare() {
    // Ten choosable stable releases fill the window, but no prerelease is in
    // it. Preview takes the newer of the latest prerelease and stable release
    // by version (#9702), so Core reads the history for the prerelease: an
    // older version leaves the newest stable release offered, a newer one
    // (the next major's beta below a run of hotfixes) is offered instead.
    let restrictions = unrelated_hold();
    // Two-part tags: a single number such as `v200` has no comparable version.
    let mut window: Vec<serde_json::Value> = serde_json::from_str(&page(200, 101)).unwrap();
    for release in &mut window {
        release["tag_name"] = format!("v{}.0", release["id"]).into();
    }
    let window = serde_json::to_string(&window).unwrap();
    for (tag, expected) in [("v100.0-beta.1", 200), ("v300.0-beta.1", 100)] {
        let preview = json!([{"id":100,"tag_name":tag,"draft":false,"prerelease":true,
            "published_at":null,"assets":[{"id":10_000,"name":"game-windows-x64.zip","size":1,
                "digest":digest(10_000),
                "browser_download_url":
                    format!("https://github.com/owner/game/releases/download/{tag}/game-windows-x64.zip")}]}])
        .to_string();
        let (root, requests, server) = serve_http(vec![
            response(&window),
            response(&window),
            response(&preview),
            response(&assets(expected)),
        ]);
        let provider = GithubReleaseProvider::with_api_root(root).unwrap();
        let (candidates, _, _, selected) = provider
            .catalog_download_options_window(
                ("owner/game", None),
                None,
                ReleaseChannel::Beta,
                None,
                scope(Some(&restrictions), WINDOWS),
                0,
            )
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(selected, Some(expected), "{tag}");
        assert_eq!(candidates.len(), 1);
        assert_eq!(requests.try_iter().count(), 4);
    }
}

/// The selection restricted listing-only rows made before #9627, kept here to
/// show which listings' recommendations change.
fn previous_listing_selection<'a>(
    restrictions: &EffectiveRestrictions,
    platform: Platform,
    hints: &[String],
    releases: &'a [GithubRelease],
    channel: ReleaseChannel,
) -> Option<&'a str> {
    let selectable = |release: &GithubRelease| {
        let mut subject = RestrictionSubject::deferred(RestrictedOperation::Download).on(platform);
        subject.release = Knowledge::Known(&release.tag_name);
        !release.draft && !restrictions.evaluate(&subject).is_held()
    };
    let ordinary = crate::release::select_channel_candidate(
        releases,
        channel,
        None,
        selectable,
        is_beta_release,
        |release| &release.tag_name,
    );
    if restrictions.prefers_reviewed_listing_downloads() {
        let requires_preview =
            channel == ReleaseChannel::Beta && ordinary.is_some_and(is_beta_release);
        let permitted = |release: &GithubRelease| {
            selectable(release)
                && (!requires_preview || is_beta_release(release))
                && release.assets.iter().any(|asset| {
                    let Some(sha256) = asset.digest.as_deref().and_then(parse_digest) else {
                        return false;
                    };
                    let subject = RestrictionSubject::deferred(RestrictedOperation::Download)
                        .on(platform)
                        .artifact(SubjectArtifact {
                            version: &release.tag_name,
                            sha256: &sha256,
                            asset_name: Some(&asset.name),
                        })
                        .final_check();
                    restrictions.evaluate(&subject).state == RestrictionState::Permitted
                        && assess_package_name(
                            &asset.name,
                            crate::archive::can_extract_download_archive(&asset.name),
                            platform,
                            hints,
                        )
                        .0 == PackageSuitability::Suitable
                })
        };
        if let Some(preferred) = crate::release::select_channel_candidate(
            releases,
            channel,
            None,
            permitted,
            is_beta_release,
            |release| &release.tag_name,
        ) {
            return Some(preferred.tag_name.as_str());
        }
    }
    ordinary.map(|release| release.tag_name.as_str())
}

#[test]
fn listings_with_reviewed_permits_keep_their_recommended_release() {
    // The appendix rows with artifact permits: a newer unreviewed release is
    // published above the reviewed ones.
    let catalog = Catalog::embedded().unwrap();
    let mut checked = BTreeSet::new();
    for listing in catalog.listings() {
        let restrictions = EffectiveRestrictions::listing_only(listing);
        if !restrictions.prefers_reviewed_listing_downloads() {
            continue;
        }
        checked.insert(listing.id.as_str());
        let channel = listing
            .recommended_download_channel
            .unwrap_or(ReleaseChannel::Stable);
        for platform in [WINDOWS, Platform::LinuxX86_64] {
            let hints = listing
                .download_asset_hints
                .get(&platform)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let permitted: Vec<_> = restrictions
                .permitted_artifacts(RestrictedOperation::Download, Knowledge::Known(platform))
                .collect();
            for digests in [true, false] {
                let mut releases: Vec<GithubRelease> = Vec::new();
                let unreviewed = permitted.iter().map(|artifact| {
                    artifact
                        .asset_name
                        .clone()
                        .unwrap_or_else(|| "package.zip".into())
                        .replace(&artifact.version, "v99")
                });
                releases.push(serde_json::from_value(json!({
                    "id": 99, "tag_name": "v99", "draft": false, "prerelease": false,
                    "assets": unreviewed.enumerate().map(|(index, name)| json!({
                        "id": 9_900 + index, "name": name, "size": 1, "browser_download_url": "unused",
                        "digest": digests.then(|| digest(9_900 + index as u64)),
                    })).collect::<Vec<_>>(),
                })).unwrap());
                let mut versions: Vec<&str> = Vec::new();
                for artifact in &permitted {
                    if !versions.contains(&artifact.version.as_str()) {
                        versions.push(&artifact.version);
                    }
                }
                for (index, version) in versions.iter().enumerate() {
                    let assets: Vec<_> = permitted
                        .iter()
                        .filter(|artifact| artifact.version == *version)
                        .enumerate()
                        .map(|(asset, artifact)| json!({
                            "id": index * 100 + asset, "name":
                                artifact.asset_name.clone().unwrap_or_else(|| "package.zip".into()),
                            "size": 1, "browser_download_url": "unused",
                            "digest": digests.then(|| format!("sha256:{}", artifact.sha256)),
                        }))
                        .collect();
                    releases.push(serde_json::from_value(json!({
                        "id": index + 1, "tag_name": version, "draft": false, "prerelease": false,
                        "assets": assets,
                    })).unwrap());
                }
                let scoped = GithubCatalogDownloadScope {
                    listing_rules: Some((&restrictions, platform)),
                    package_hints: hints,
                    ..Default::default()
                };
                let selected = pick(&scoped, &releases, channel);
                // Never the unreviewed release.
                assert_ne!(
                    selected,
                    Some("v99"),
                    "{} {platform:?} digests={digests}",
                    listing.id
                );
                assert!(
                    scoped.release_hold(&releases[0]).is_some(),
                    "{}",
                    listing.id
                );
                if digests && listing.project_url == "https://github.com/Cytlan/openbgi" {
                    assert_eq!(selected, Some("v1.0"), "{} {platform:?}", listing.id);
                }
                if digests && selected.is_some() {
                    assert_eq!(
                        selected,
                        previous_listing_selection(
                            &restrictions,
                            platform,
                            hints,
                            &releases,
                            channel
                        ),
                        "{} {platform:?}",
                        listing.id
                    );
                }
            }
        }
    }
    assert_eq!(
        checked,
        REVIEWED_LISTING_PERMITS
            .iter()
            .map(|(id, _)| *id)
            .collect::<BTreeSet<_>>()
    );
}

fn unrelated_hold() -> EffectiveRestrictions {
    rules(json!([{
        "id":"overlay","effect":"hold","operations":["download"],"scope":{"releases":["v99"]},
        "reason":"no-useful-route","explanation":"Needs an existing copy."
    }]))
}

#[test]
fn an_authoritative_empty_inventory_never_displaces_an_offerable_release() {
    let restrictions = unrelated_hold();
    let scoped = scope(Some(&restrictions), WINDOWS);
    let releases = [
        release(2, "v2", false, &[], true),
        release(1, "v1", false, &["game-windows-x64.zip"], true),
    ];
    // A complete observation that lists no asset has nothing to offer.
    assert_eq!(pick(&scoped, &releases, ReleaseChannel::Stable), Some("v1"));
    // An omitted inline list is unknown; the asset read decides.
    assert_eq!(
        scoped
            .select(&releases, ReleaseChannel::Stable, None, |release| {
                !release.assets.is_empty()
            })
            .map(|release| release.tag_name.as_str()),
        Some("v2")
    );
}

#[tokio::test]
async fn an_asset_read_without_an_offerable_package_moves_on_to_the_next_release() {
    let restrictions = unrelated_hold();
    let history = json!([
        {"id":3,"tag_name":"v3","draft":false,"prerelease":false,"published_at":null,"assets":[]},
        {"id":2,"tag_name":"v2","draft":false,"prerelease":false,"published_at":null,
         "assets":[{"id":200,"name":"game-windows-x64.zip","size":1,"digest":digest(200),
            "browser_download_url":"https://github.com/owner/game/releases/download/v2/game-windows-x64.zip"}]},
    ])
    .to_string();
    let source = json!([{"id":300,"name":"source.tar.gz","size":1,"digest":digest(300),
        "browser_download_url":"https://github.com/owner/game/releases/download/v3/source.tar.gz"}])
    .to_string();
    let (root, requests, server) = serve_http(vec![
        response(&history),
        response(&source),
        response(&assets(2)),
    ]);
    let provider = GithubReleaseProvider::with_api_root(root).unwrap();
    let (candidates, _, summaries, selected) = provider
        .catalog_download_options_window(
            ("owner/game", None),
            None,
            ReleaseChannel::Stable,
            None,
            scope(Some(&restrictions), WINDOWS),
            0,
        )
        .await
        .unwrap();
    server.join().unwrap();
    assert_eq!(selected, Some(2));
    assert_eq!(candidates.len(), 1);
    assert_eq!(summaries.len(), 2);
    let paths = requests.try_iter().collect::<Vec<_>>();
    assert!(paths[1].contains("/releases/3/assets"), "{}", paths[1]);
    assert!(paths[2].contains("/releases/2/assets"), "{}", paths[2]);
}

#[tokio::test]
async fn the_live_window_reads_on_until_it_holds_enough_choosable_releases() {
    // 99 held releases fill most of the first page.
    let held: Vec<_> = (102..=200).map(|id| format!("v{id}")).collect();
    let restrictions = rules(json!([{
        "id":"overlays","effect":"hold","operations":["download"],"scope":{"releases":held},
        "reason":"no-useful-route","explanation":"Needs an existing copy."
    }]));
    let (root, requests, server) = serve_http(vec![
        response(&page(200, 101)),
        response(&page(100, 1)),
        response(&assets(101)),
    ]);
    let provider = GithubReleaseProvider::with_api_root(root).unwrap();
    let (_, coverage, summaries, selected) = provider
        .catalog_download_options_window(
            ("owner/game", None),
            None,
            ReleaseChannel::Stable,
            None,
            scope(Some(&restrictions), WINDOWS),
            0,
        )
        .await
        .unwrap();
    server.join().unwrap();
    assert_eq!(selected, Some(101));
    let choosable: Vec<_> = summaries
        .iter()
        .filter(|release| release.hold.is_none())
        .map(|release| release.tag.as_str())
        .collect();
    assert_eq!(
        choosable,
        [
            "v101", "v100", "v99", "v98", "v97", "v96", "v95", "v94", "v93", "v92"
        ]
    );
    assert_eq!(summaries.len(), 109);
    assert!(!coverage.release_history_complete);
    let paths = requests.try_iter().collect::<Vec<_>>();
    assert!(paths[1].contains("page=2"), "{}", paths[1]);
}

#[tokio::test]
async fn extra_asset_reads_for_unknown_inventories_stop_at_their_bound() {
    // Six releases whose inline asset lists are omitted and whose own reads
    // hold only source archives: Core reads three, then keeps the newest
    // unheld release to explain instead of reading on.
    let restrictions = unrelated_hold();
    let history = serde_json::to_string(
        &(1..=6)
            .rev()
            .map(|id| {
                json!({"id":id,"tag_name":format!("v{id}"),"draft":false,"prerelease":false,
                    "published_at":null,"assets":[]})
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let source = |id: u64| {
        json!([{"id":id * 100,"name":"source.tar.gz","size":1,"digest":digest(id * 100),
            "browser_download_url":
                format!("https://github.com/owner/game/releases/download/v{id}/source.tar.gz")}])
        .to_string()
    };
    // `serve_http` fails the join unless exactly these requests arrive.
    let (root, requests, server) = serve_http(vec![
        response(&history),
        response(&source(6)),
        response(&source(5)),
        response(&source(4)),
    ]);
    let provider = GithubReleaseProvider::with_api_root(root).unwrap();
    let (candidates, _, _, selected) = provider
        .catalog_download_options_window(
            ("owner/game", None),
            None,
            ReleaseChannel::Stable,
            None,
            scope(Some(&restrictions), WINDOWS),
            0,
        )
        .await
        .unwrap();
    server.join().unwrap();
    assert_eq!(selected, Some(6));
    assert_eq!(candidates.len(), 1);
    assert_eq!(
        requests.try_iter().count(),
        1 + MAX_UNKNOWN_INVENTORY_EXCLUSIONS
    );
}
