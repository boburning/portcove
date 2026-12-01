//! Reuse the existing descriptive directory for preliminary browsing only.
//! Preview and acquisition still read the selected exact upstream artifact.
use super::*;
use crate::{CatalogDownloadCandidate, CatalogDownloadCoverage, CatalogDownloadRelease};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

type ObservedOptions = (
    Vec<CatalogDownloadCandidate>,
    CatalogDownloadCoverage,
    Vec<CatalogDownloadRelease>,
    Option<u64>,
);

impl GithubReleaseProvider {
    pub(crate) fn observed_catalog_download_options(
        &self,
        listing: &crate::PortListing,
        selected: Option<&crate::CatalogDownloadReleaseId>,
        channel: ReleaseChannel,
        rolling_tag: Option<&str>,
        scope: GithubCatalogDownloadScope<'_>,
        now: OffsetDateTime,
    ) -> Option<ObservedOptions> {
        let (observation, _) = fresh_github_observation(listing, now)?;
        let releases = observed_github_releases(observation)?;
        let complete = |release: &GithubRelease| {
            observation
                .releases
                .iter()
                .any(|observed| observed.id.github_id() == release.id && observed.assets_complete)
        };
        let chosen = match selected {
            Some(id) => releases.iter().find(|release| {
                release.id == id.github_id() && scope.matches_listing_namespace(&release.tag_name)
            }),
            // The newest-first window decides a channel only when no older
            // release can change its choice (on Preview: #9702), or when it
            // holds fewer releases than the observer keeps and so is the whole
            // history; otherwise the live read decides.
            None if scope.window_decides(
                &releases,
                observation.releases.len() < observation.release_limit,
                channel,
                rolling_tag,
                complete,
            ) =>
            {
                scope.select(&releases, channel, rolling_tag, complete)
            }
            None => None,
        }?;
        let chosen_observation = observation
            .releases
            .iter()
            .find(|release| release.id.github_id() == chosen.id)?;
        if !chosen_observation.assets_complete {
            return None;
        }
        let candidates = chosen
            .assets
            .iter()
            .map(|asset| self.catalog_candidate(&observation.repository, chosen, asset))
            .collect::<Result<Vec<_>>>()
            .ok()?;
        let summaries = releases
            .iter()
            .zip(&observation.releases)
            .filter(|(release, _)| scope.matches_listing_namespace(&release.tag_name))
            .map(|(release, observed)| CatalogDownloadRelease {
                id: observed.id.clone(),
                tag: release.tag_name.clone(),
                preview: is_beta_release(release),
                assets_complete: observed.assets_complete,
                hold: scope.release_hold(release),
            })
            .collect();
        Some((
            candidates,
            CatalogDownloadCoverage {
                release_limit: observation.release_limit,
                candidate_limit: 32,
                releases_checked: 1,
                // The descriptive window never asserts complete provider history.
                release_history_complete: false,
                candidates_complete: true,
                limitations: Vec::new(),
            },
            summaries,
            chosen.id,
        ))
    }
}

/// The observed releases in the provider shape the release selectors read. Asset
/// digests are the provider's claims, never verified bytes. `None` when an
/// observed release has no GitHub identity.
pub(super) fn observed_github_releases(
    observation: &crate::ListingUpstreamObservation,
) -> Option<Vec<GithubRelease>> {
    observation
        .releases
        .iter()
        .map(|release| {
            Some(GithubRelease {
                id: Some(release.id.github_id()?),
                tag_name: release.version.clone(),
                name: None,
                body: None,
                draft: false,
                prerelease: release.provider_prerelease,
                published_at: Some(release.published_at.clone()),
                assets: release
                    .assets
                    .iter()
                    .map(|asset| GithubAsset {
                        id: Some(asset.id),
                        name: asset.name.clone(),
                        browser_download_url: asset.url.clone(),
                        size: asset.size,
                        digest: asset.sha256.as_ref().map(|hash| format!("sha256:{hash}")),
                        uploader: Default::default(),
                        created_at: None,
                    })
                    .collect(),
            })
        })
        .collect()
}

/// A complete, fresh signed GitHub observation of `listing`, if there is one.
pub(super) fn fresh_github_observation(
    listing: &crate::PortListing,
    now: OffsetDateTime,
) -> Option<(&crate::ListingUpstreamObservation, OffsetDateTime)> {
    fresh_observation(listing, "github", now)
}

/// A complete, fresh signed observation of `listing` from `provider`.
pub(crate) fn fresh_observation<'a>(
    listing: &'a crate::PortListing,
    provider: &str,
    now: OffsetDateTime,
) -> Option<(&'a crate::ListingUpstreamObservation, OffsetDateTime)> {
    // Enrichment cannot make a broken optional observation a new prerequisite.
    listing.validate().ok()?;
    let observation = listing.upstream_observation.as_ref()?;
    if observation.provider != provider
        || observation.status != crate::ListingObservationStatus::Complete
    {
        return None;
    }
    let observed = OffsetDateTime::parse(observation.observed_at.as_ref()?, &Rfc3339).ok()?;
    let expires = OffsetDateTime::parse(observation.fresh_until.as_ref()?, &Rfc3339).ok()?;
    (now >= observed && now < expires).then_some((observation, observed))
}
