//! Upstream releases newer than an externally owned installation.
//!
//! Portcove never replaces a runtime it does not own, but it can say what the
//! signed shared observation shows upstream published since. The comparison is
//! local: nothing about the installation leaves the device.
use super::*;

/// What the player's copy is compared against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExternalUpstreamBasis {
    /// The release the player set up from Portcove's guided download.
    SetUpRelease { tag: String },
    /// No release identity is known; only when the copy was registered.
    Registration { registered_at: i64 },
}

/// A newer upstream release than an externally owned installation's basis.
/// Informational only: it grants no update, replacement or acquisition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExternalUpstreamRelease {
    pub version: String,
    pub published_at: String,
    pub release_url: String,
    pub basis: ExternalUpstreamBasis,
    /// When the shared observation saw these facts, if it said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<String>,
}

fn release_time(value: &str) -> Option<time::OffsetDateTime> {
    time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339).ok()
}

/// Neither a provider prerelease nor a tag that reads as one: GitLab has no
/// prerelease flag, so its listings rely on the tag alone.
fn is_stable(release: &crate::ListingObservedRelease) -> bool {
    !release.provider_prerelease && !crate::gitlab::is_beta_tag(&release.version)
}

fn same_tag(left: &str, right: &str) -> bool {
    let normal = |tag: &str| {
        let tag = tag.trim();
        tag.strip_prefix(['v', 'V'])
            .unwrap_or(tag)
            .to_ascii_lowercase()
    };
    normal(left) == normal(right)
}

impl PortcoveService {
    /// The newest stable upstream release a complete signed observation shows
    /// after this installation's basis. Only for externally owned runtimes; a
    /// managed installation uses the update check. Releases whose packages are
    /// hinted only for other platforms, previews, and anything the observation
    /// cannot date are ignored, so an unknown answer shows nothing.
    pub(crate) fn external_upstream_release(
        &self,
        status: &PortStatus,
    ) -> Option<ExternalUpstreamRelease> {
        if status.active.is_some() {
            return None;
        }
        let runtime = status.external_runtime.as_ref()?;
        let listing = self.catalog.listing(&status.port_id).ok()?;
        listing.validate().ok()?;
        let observation = listing
            .upstream_observation
            .as_ref()
            .filter(|observation| {
                observation.status == crate::ListingObservationStatus::Complete
            })?;
        let applies = |release: &crate::ListingObservedRelease| {
            // Authored hints that name only other platforms rule a release out;
            // no hints at all leave it in.
            release
                .assets
                .iter()
                .all(|asset| asset.platform_hints.is_empty())
                || release
                    .assets
                    .iter()
                    .any(|asset| asset.platform_hints.contains(&runtime.platform))
        };
        let set_up = runtime.setup_download.as_ref().and_then(|download| {
            observation
                .releases
                .iter()
                .find(|release| release.id == download.release_id)
                .filter(|release| is_stable(release))
                .and_then(|release| Some((release_time(&release.published_at)?, download)))
        });
        let (since, basis, set_up_tag) = match set_up {
            Some((at, download)) => (
                at,
                ExternalUpstreamBasis::SetUpRelease {
                    tag: download.release_tag.clone(),
                },
                Some(download.release_tag.as_str()),
            ),
            // A guided download older than the observed window, or a copy
            // registered without one: compare with the registration time.
            None => (
                time::OffsetDateTime::from_unix_timestamp(runtime.registered_at).ok()?,
                ExternalUpstreamBasis::Registration {
                    registered_at: runtime.registered_at,
                },
                runtime
                    .setup_download
                    .as_ref()
                    .map(|download| download.release_tag.as_str()),
            ),
        };
        let newest = observation
            .releases
            .iter()
            .filter(|release| is_stable(release) && applies(release))
            .filter(|release| set_up_tag.is_none_or(|tag| !same_tag(&release.version, tag)))
            .filter_map(|release| Some((release_time(&release.published_at)?, release)))
            .filter(|(at, _)| *at > since)
            .max_by_key(|(at, _)| *at)?
            .1;
        Some(ExternalUpstreamRelease {
            version: newest.version.clone(),
            published_at: newest.published_at.clone(),
            release_url: newest.release_url.clone(),
            basis,
            observed_at: observation.observed_at.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO_ID: u64 = 123_456_789;

    fn unix(value: &str) -> i64 {
        release_time(value).unwrap().unix_timestamp()
    }

    fn release(
        id: u64,
        tag: &str,
        published: &str,
        preview: bool,
        repository: &str,
    ) -> crate::ListingObservedRelease {
        crate::ListingObservedRelease {
            id: crate::CatalogDownloadReleaseId::Github(id),
            version: tag.into(),
            release_url: format!("https://github.com/{repository}/releases/tag/{tag}"),
            published_at: published.into(),
            provider_prerelease: preview,
            assets_complete: true,
            assets: Vec::new(),
        }
    }

    /// A user-prepared port with its listing observed showing four releases.
    fn fixture() -> (PortcoveService, PortStatus, tempfile::TempDir) {
        let temporary = tempfile::tempdir().unwrap();
        let library = crate::Library::open(temporary.path().join("library")).unwrap();
        let mut service = PortcoveService::new(library.clone()).unwrap();
        let port = service
            .catalog()
            .ports()
            .iter()
            .find(|port| port.release.provider == ReleaseSource::UserPrepared)
            .expect("the catalog has user-prepared ports")
            .clone();
        let mut listing = service.catalog().listing(&port.id).unwrap().clone();
        let source = listing
            .release_url
            .clone()
            .unwrap_or(listing.project_url.clone());
        let repository = crate::service::CatalogDownloadRepository::parse(&source)
            .unwrap()
            .name()
            .to_owned();
        listing.upstream_observation = Some(crate::ListingUpstreamObservation {
            provider: "github".into(),
            repository: repository.clone(),
            repository_id: Some(REPO_ID),
            status: crate::ListingObservationStatus::Complete,
            attempted_at: "2026-11-28T10:00:00Z".into(),
            observed_at: Some("2026-11-28T10:00:00Z".into()),
            fresh_until: Some("2026-11-28T22:00:00Z".into()),
            facts_sha256: Some("c".repeat(64)),
            release_limit: 4,
            releases: vec![
                release(3, "v3.0.0-rc1", "2026-11-27T00:00:00Z", true, &repository),
                // A beta by tag alone, as GitLab listings always are.
                release(
                    4,
                    "v2.1.0-beta.1",
                    "2026-11-24T00:00:00Z",
                    false,
                    &repository,
                ),
                release(2, "v2.0.0", "2026-11-20T00:00:00Z", false, &repository),
                release(1, "v1.0.0", "2026-10-01T00:00:00Z", false, &repository),
            ],
        });
        listing
            .validate()
            .expect("the fixture observation is valid");
        let catalog = service.catalog().with_listing_for_test(listing);
        service.replace_catalog_for_test(catalog);
        let mut status = service.status(&port.id).unwrap();
        status.active = None;
        status.external_runtime = Some(crate::ExternalRuntimeRecord {
            user_selected: None,
            setup_download: None,
            id: "external".into(),
            port_id: port.id.clone(),
            path: temporary.path().join("game"),
            executable: temporary.path().join("game").join("game.exe"),
            version: "user-managed".into(),
            platform: crate::Platform::current().unwrap(),
            archive_sha256: String::new(),
            immutable_tree_sha256: String::new(),
            registered_at: unix("2026-10-15T00:00:00Z"),
            retained_definition: None,
            shared_preferences: None,
        });
        (service, status, temporary)
    }

    #[test]
    fn a_user_selected_registration_carries_the_notice_through_its_readiness_path() {
        let (service, mut status, _temporary) = fixture();
        // "Use an existing installation" and the guided-setup handoff record a
        // user selection; their status takes the user-selected readiness path.
        status.external_runtime.as_mut().unwrap().user_selected = Some(crate::UserSelectedLaunch {
            arguments: Vec::new(),
        });
        let status = service.with_user_selected_readiness(status);
        assert_eq!(
            status
                .external_upstream_release
                .map(|notice| notice.version),
            Some("v2.0.0".into())
        );
    }

    #[test]
    fn a_registered_copy_learns_of_a_later_stable_release() {
        let (service, status, _temporary) = fixture();
        let notice = service.external_upstream_release(&status).unwrap();
        // Both previews are ignored; v2.0.0 was published after registration.
        assert_eq!(notice.version, "v2.0.0");
        assert!(matches!(
            notice.basis,
            ExternalUpstreamBasis::Registration { .. }
        ));
        // Registered after every stable release: nothing to say.
        let mut later = status.clone();
        later.external_runtime.as_mut().unwrap().registered_at = unix("2026-11-25T00:00:00Z");
        assert_eq!(service.external_upstream_release(&later), None);
        // A managed installation uses the update check instead.
        let mut managed = status.clone();
        managed.active = Some(crate::InstallRecord {
            id: "managed".into(),
            port_id: status.port_id.clone(),
            version: "v1.0.0".into(),
            path: std::path::PathBuf::new(),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact: crate::ArtifactIdentity {
                asset_name: "a.zip".into(),
                sha256: "0".repeat(64),
                size: 1,
            },
            manifest_sha256: String::new(),
            selected_executable: std::path::PathBuf::new(),
            runtime: None,
        });
        assert_eq!(service.external_upstream_release(&managed), None);
    }

    #[test]
    fn a_guided_setup_is_compared_with_the_release_it_came_from() {
        let (service, mut status, _temporary) = fixture();
        let runtime = status.external_runtime.as_mut().unwrap();
        // Registered late, but set up from v1.0.0: v2.0.0 is still newer.
        runtime.registered_at = unix("2026-11-25T00:00:00Z");
        runtime.setup_download = Some(crate::SetupDownloadSelection {
            release_id: crate::CatalogDownloadReleaseId::Github(1),
            asset_id: crate::CatalogDownloadAssetId::Github(10),
            release_tag: "v1.0.0".into(),
            filename: "game.zip".into(),
            download_sha256: "1".repeat(64),
        });
        let notice = service.external_upstream_release(&status).unwrap();
        assert_eq!(notice.version, "v2.0.0");
        assert_eq!(
            notice.basis,
            ExternalUpstreamBasis::SetUpRelease {
                tag: "v1.0.0".into()
            }
        );
        // Set up from the newest stable release: nothing newer.
        let runtime = status.external_runtime.as_mut().unwrap();
        let download = runtime.setup_download.as_mut().unwrap();
        download.release_id = crate::CatalogDownloadReleaseId::Github(2);
        download.release_tag = "v2.0.0".into();
        assert_eq!(service.external_upstream_release(&status), None);
    }
}
