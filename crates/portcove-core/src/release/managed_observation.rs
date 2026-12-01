//! Compare a signed shared observation with an installed managed package.
//!
//! The observation identifies its publisher, not the package: it can only ask
//! for an earlier exact check of one game. It never offers, selects, downloads
//! or installs anything, and it never stands in for the live resolution and
//! verification that a check, review or acquisition performs.
use super::catalog_download_observation::{fresh_github_observation, observed_github_releases};
use super::*;
use time::OffsetDateTime;

/// The package the managed selection rules pick from a fresh signed observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ObservedManagedPackage {
    pub(crate) version: String,
    pub(crate) asset_name: String,
    pub(crate) size: u64,
    /// The provider's digest claim for that asset.
    pub(crate) sha256: String,
    /// Unix seconds when the observer saw these facts.
    pub(crate) observed_at: i64,
}

/// Applies the managed release and asset rules of `port` to the releases a fresh,
/// complete GitHub observation of `listing` recorded. `None` whenever the
/// observation cannot establish a package: another repository, a curated or
/// unsupported route, an incomplete asset list (for a Preview-only port the
/// observer may not collect a chosen stable release's assets), a Preview choice
/// the bounded window cannot settle, an ambiguous asset, or no provider digest.
pub(crate) fn observed_managed_package(
    port: &PortDefinition,
    listing: &crate::PortListing,
    channel: ReleaseChannel,
    platform: Platform,
    now: OffsetDateTime,
) -> Option<ObservedManagedPackage> {
    // Holds and reviewed fallbacks make the live resolver offer something other
    // than the newest release; the observation cannot reproduce that choice.
    if port.release.provider != crate::ReleaseSource::Github
        || port.release.curated.contains_key(&platform)
        || port.managed_acquisition_hold.is_some()
        || EffectiveRestrictions::managed_only(port)
            .has_artifact_holds(RestrictedOperation::Install)
    {
        return None;
    }
    let (observation, observed_at) = fresh_github_observation(listing, now)?;
    // A signed observation of another repository never describes this port.
    if !observation
        .repository
        .eq_ignore_ascii_case(&port.release.repository)
    {
        return None;
    }
    let releases = observed_github_releases(observation)?;
    // The same platform-stream predicate the live resolver applies. An incomplete
    // chosen release cannot establish its package, so it gives no signal rather
    // than falling back to an older complete one.
    let applies =
        |release: &GithubRelease| native_release_applies_to_platform(port, platform, release);
    // A bounded window settles Preview only when it holds both kinds, or one
    // kind whose tag names no comparable version, or when it holds fewer
    // releases than the observer keeps, so it is the whole history (#9702).
    let whole_history = observation.releases.len() < observation.release_limit;
    let index =
        decided_github_release_index(&releases, whole_history, port, channel, platform, applies)?;
    let release = &releases[index];
    if !observation
        .releases
        .iter()
        .any(|observed| observed.id.github_id() == release.id && observed.assets_complete)
    {
        return None;
    }
    let asset = choose_asset(port, platform, &release.assets).ok()?;
    Some(ObservedManagedPackage {
        version: release.tag_name.clone(),
        asset_name: asset.name.clone(),
        size: asset.size,
        sha256: asset.digest.as_deref().and_then(parse_digest)?,
        observed_at: observed_at.unix_timestamp(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn at(value: &str) -> OffsetDateTime {
        OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339).unwrap()
    }

    fn now() -> OffsetDateTime {
        at("2026-11-28T12:00:00Z")
    }
    pub(crate) const DIGEST: &str =
        "1111111111111111111111111111111111111111111111111111111111111111";

    /// A managed GitHub port this platform's selection rules accept with one of
    /// a few ordinary package names, and its descriptive listing.
    pub(crate) fn fixture() -> (PortDefinition, crate::PortListing, String) {
        let platform = Platform::current().unwrap();
        let catalog = crate::Catalog::embedded().unwrap();
        let names = [
            "Game-windows-x64.zip",
            "Game-Windows.zip",
            "Game-win64.zip",
            "Game-linux-x86_64.AppImage",
            "Game-x86_64.AppImage",
            "Game-linux-x64.tar.xz",
            "Game-Linux.zip",
            "Game-linux.tar.gz",
            "Game-macos.zip",
            "Game-macOS.dmg",
        ];
        for port in catalog.ports() {
            if port.release.provider != crate::ReleaseSource::Github
                || port.release.curated.contains_key(&platform)
                || port.release.rolling_tag.is_some()
                || port.managed_acquisition_hold.is_some()
                || !port.platforms.contains(&platform)
                || !port.channels.contains(&ReleaseChannel::Stable)
            {
                continue;
            }
            let Ok(listing) = catalog.listing(&port.id) else {
                continue;
            };
            for name in names {
                let asset = GithubAsset {
                    id: Some(7),
                    name: name.into(),
                    browser_download_url: String::new(),
                    size: 4,
                    digest: Some(format!("sha256:{DIGEST}")),
                    uploader: Default::default(),
                    created_at: None,
                };
                if choose_asset(port, platform, std::slice::from_ref(&asset)).is_err() {
                    continue;
                }
                let mut listing = listing.clone();
                listing.upstream_observation = Some(observation(port, name, Some(DIGEST), true));
                if listing.validate().is_ok()
                    && observed_managed_package(
                        port,
                        &listing,
                        ReleaseChannel::Stable,
                        platform,
                        now(),
                    )
                    .is_some()
                {
                    return (port.clone(), listing, name.into());
                }
            }
        }
        panic!("the embedded catalog has a managed GitHub port for this platform");
    }

    pub(crate) fn observation(
        port: &PortDefinition,
        asset: &str,
        digest: Option<&str>,
        complete: bool,
    ) -> crate::ListingUpstreamObservation {
        let repository = &port.release.repository;
        let tag = "v99.0.0";
        crate::ListingUpstreamObservation {
            provider: "github".into(),
            repository: repository.clone(),
            repository_id: Some(472_575_717),
            status: crate::ListingObservationStatus::Complete,
            attempted_at: "2026-11-28T10:00:00Z".into(),
            observed_at: Some("2026-11-28T10:00:00Z".into()),
            fresh_until: Some("2026-11-28T22:00:00Z".into()),
            facts_sha256: Some("a".repeat(64)),
            release_limit: 4,
            releases: vec![crate::ListingObservedRelease {
                id: crate::CatalogDownloadReleaseId::Github(42),
                version: tag.into(),
                release_url: format!("https://github.com/{repository}/releases/tag/{tag}"),
                published_at: "2026-11-28T09:00:00Z".into(),
                provider_prerelease: false,
                assets_complete: complete,
                assets: vec![crate::ListingObservedAsset {
                    platform_hints: Vec::new(),
                    id: 7,
                    name: asset.into(),
                    url: format!("https://github.com/{repository}/releases/download/{tag}/{asset}"),
                    size: 4,
                    sha256: digest.map(str::to_owned),
                }],
            }],
        }
    }

    #[test]
    fn a_fresh_observation_selects_the_managed_package_and_its_digest() {
        let (port, listing, name) = fixture();
        let platform = Platform::current().unwrap();
        let package =
            observed_managed_package(&port, &listing, ReleaseChannel::Stable, platform, now())
                .unwrap();
        assert_eq!(package.version, "v99.0.0");
        assert_eq!(package.asset_name, name);
        assert_eq!(package.size, 4);
        assert_eq!(package.sha256, DIGEST);
        assert_eq!(
            package.observed_at,
            at("2026-11-28T10:00:00Z").unix_timestamp()
        );
    }

    #[test]
    fn an_observation_that_cannot_establish_the_package_gives_nothing() {
        let (port, listing, name) = fixture();
        let platform = Platform::current().unwrap();
        let observed = |listing: &crate::PortListing, now| {
            observed_managed_package(&port, listing, ReleaseChannel::Stable, platform, now)
        };
        // Expired, or not yet observed.
        assert!(observed(&listing, at("2026-11-28T22:00:00Z")).is_none());
        assert!(observed(&listing, at("2026-11-28T09:59:00Z")).is_none());
        // An incomplete asset list, or no provider digest.
        let mut incomplete = listing.clone();
        incomplete.upstream_observation = Some(observation(&port, &name, Some(DIGEST), false));
        assert!(observed(&incomplete, now()).is_none());
        let mut undigested = listing.clone();
        undigested.upstream_observation = Some(observation(&port, &name, None, true));
        assert!(observed(&undigested, now()).is_none());
        // A signed observation of another repository never describes this port.
        let mut moved = port.clone();
        moved.release.repository = "SomeoneElse/Fork".into();
        assert!(
            observed_managed_package(&moved, &listing, ReleaseChannel::Stable, platform, now())
                .is_none()
        );
        // Failed or partial observations are not used.
        let mut failed = listing.clone();
        failed.upstream_observation.as_mut().unwrap().status =
            crate::ListingObservationStatus::Incomplete;
        assert!(observed(&failed, now()).is_none());
    }

    /// #9702: on Preview the observed window gives a package only when it
    /// settles the choice between the newest prerelease and stable release,
    /// and only when the chosen release's assets were collected.
    #[test]
    fn a_preview_observation_compares_the_newest_prerelease_and_stable_release() {
        let (port, listing, name) = fixture();
        let platform = Platform::current().unwrap();
        let release = |id: u64, tag: &str, prerelease: bool, complete: bool| {
            let mut observed =
                observation(&port, &name, Some(DIGEST), complete).releases[0].clone();
            let repository = &port.release.repository;
            observed.id = crate::CatalogDownloadReleaseId::Github(id);
            observed.version = tag.into();
            observed.release_url = format!("https://github.com/{repository}/releases/tag/{tag}");
            observed.provider_prerelease = prerelease;
            observed.assets[0].id = id * 10;
            observed.assets[0].url =
                format!("https://github.com/{repository}/releases/download/{tag}/{name}");
            observed
        };
        let preview = |releases: Vec<crate::ListingObservedRelease>| {
            let mut listing = listing.clone();
            listing.upstream_observation.as_mut().unwrap().releases = releases;
            observed_managed_package(&port, &listing, ReleaseChannel::Beta, platform, now())
                .map(|package| package.version)
        };
        // A newer stable release above the prerelease is the package.
        assert_eq!(
            preview(vec![
                release(42, "v99.0.0", false, true),
                release(41, "v98.0.0-beta.1", true, true),
            ])
            .as_deref(),
            Some("v99.0.0")
        );
        // An older hotfix above a newer prerelease is not.
        assert_eq!(
            preview(vec![
                release(42, "v98.0.1", false, true),
                release(41, "v99.0.0-beta.1", true, true),
            ])
            .as_deref(),
            Some("v99.0.0-beta.1")
        );
        // For a Preview-only port the observer may not collect the stable
        // release's assets: no signal.
        assert_eq!(
            preview(vec![
                release(42, "v99.0.0", false, false),
                release(41, "v98.0.0-beta.1", true, true),
            ]),
            None
        );
        // Fewer releases than the observer keeps (four) are the whole
        // history, so a prerelease-only window settles Preview.
        assert_eq!(
            preview(vec![release(41, "v99.0.0-beta.1", true, true)]).as_deref(),
            Some("v99.0.0-beta.1")
        );
        // A full window of one kind with comparable versions cannot settle
        // Preview: an older release of the other kind could be newer.
        let full_prereleases = (0..4)
            .map(|index| release(41 - index, &format!("v99.0.{index}-beta.1"), true, true))
            .collect::<Vec<_>>();
        assert_eq!(preview(full_prereleases), None);
        let full_stable = (0..4)
            .map(|index| release(42 - index, &format!("v99.0.{index}"), false, true))
            .collect::<Vec<_>>();
        assert_eq!(preview(full_stable), None);
    }
}
