//! Non-owning upstream acquisition and the durable handoff into manual setup.
//! A receipt proves publication of this attempt; it never grants update/delete
//! ownership of the destination or attests the user's subsequent installation.
use super::catalog_download_provider::{CatalogDownloadProvider, CatalogDownloadRepository};
use super::user_selected::managed_overlap_key;
use super::*;

#[cfg(test)]
use crate::GithubReleaseProvider;
use crate::PortListing;
use crate::acquisition_restriction::{
    EffectiveRestrictions, Knowledge, Phase, RestrictedOperation, RestrictionSubject,
    SubjectArtifact,
};
use crate::release::{GithubCatalogDownloadScope, github_listing_release_namespace};
use rusqlite::{TransactionBehavior, params};

const RECORD_LIMIT: usize = 64 * 1024;
const RECORDS_LIMIT: usize = 10_000;
const TOTAL_RECORD_BYTES: usize = 8 * 1024 * 1024;
const RECEIPT_NAME: &str = ".portcove-download.json";

/// One upstream package as a download restriction subject. An offer may judge
/// a provider-reported digest; only the final check on downloaded bytes can
/// let a permit decide.
fn download_artifact_subject<'a>(
    release_tag: &'a str,
    asset_name: &'a str,
    sha256: Option<&'a str>,
    phase: Phase,
) -> RestrictionSubject<'a> {
    let mut subject = RestrictionSubject::deferred(RestrictedOperation::Download).on_current_host();
    subject.release = Knowledge::Known(release_tag);
    if let Some(sha256) = sha256 {
        subject = subject.artifact(SubjectArtifact {
            version: release_tag,
            sha256,
            asset_name: Some(asset_name),
        });
    }
    if phase == Phase::Final {
        subject = subject.final_check();
    }
    subject
}

#[cfg(test)]
#[path = "catalog_download_tests.rs"]
mod tests;

#[path = "pending_setup_stage.rs"]
mod stage;
pub use stage::{
    PendingSetupBinding, PendingSetupInvalidation, PendingSetupMessage, PendingSetupProgress,
    PendingSetupStage, PendingSetupStageKind, RetainedSetupBytes, SelectedSetupResult,
    UpstreamSetupHandoff, pending_setup_message,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogDownloadRequest {
    pub port_id: String,
    pub release_id: CatalogDownloadReleaseId,
    pub asset_id: CatalogDownloadAssetId,
    pub destination_parent: PathBuf,
    pub extract_archive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CatalogDownloadCandidate {
    pub release_id: CatalogDownloadReleaseId,
    pub asset_id: CatalogDownloadAssetId,
    pub release_tag: String,
    pub release_url: String,
    pub name: String,
    pub size: u64,
    pub download_url: String,
    pub sha256: Option<String>,
    pub can_extract: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CatalogDownloadCoverage {
    pub release_limit: usize,
    pub candidate_limit: usize,
    /// Published releases whose dedicated asset inventory was fully inspected.
    pub releases_checked: usize,
    /// A short first page established the end of the visible release history.
    pub release_history_complete: bool,
    /// All assets from the returned published releases are represented.
    pub candidates_complete: bool,
    /// Files that could not enter this provider's qualified download route.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limitations: Vec<String>,
}

impl CatalogDownloadCoverage {
    fn reason(&self, empty: bool) -> Option<String> {
        if !self.limitations.is_empty() {
            let shown = self
                .limitations
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let remaining = self.limitations.len().saturating_sub(3);
            let more = if remaining == 0 {
                String::new()
            } else {
                format!(" {remaining} more files have download limitations.")
            };
            let history = if self.release_history_complete {
                ""
            } else {
                " Older releases may also be available upstream."
            };
            return Some(format!(
                "Some upstream files are unavailable through Portcove. {shown}{more}{history} Open upstream setup for those files."
            ));
        }
        if empty && !self.release_history_complete {
            return Some(format!(
                "No release assets were found in the recent releases checked here (up to {}). Older downloads may be available upstream; open the releases page or attach an existing executable.",
                self.release_limit,
            ));
        }
        if empty {
            return Some("No published release assets are available; open upstream instructions or attach an existing executable.".into());
        }
        match (self.release_history_complete, self.candidates_complete) {
            (true, true) => None,
            (false, true) => Some(format!(
                "This search covers up to {} recent releases. Older downloads may be available upstream.",
                self.release_limit,
            )),
            (true, false) => Some(format!(
                "This search shows at most {} files. More downloads may be available upstream.",
                self.candidate_limit,
            )),
            (false, false) => Some(format!(
                "This search covers up to {} recent releases and shows at most {} files. More downloads may be available upstream.",
                self.release_limit, self.candidate_limit,
            )),
        }
    }
}

/// Why the upstream listing download is not this host's route. Each one leaves
/// existing-installation registration and every installed copy unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CatalogDownloadRefusal {
    /// Portcove's managed integration offers Install for this host.
    ManagedRoute,
}

impl CatalogDownloadRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::ManagedRoute => {
                "Portcove installs and updates this game on your system. Use Install instead of downloading the upstream package."
            }
        }
    }
}

/// Refuse the listing download only when Install is a usable next step: allowed,
/// or waiting only for the player's game files. A held, not-offered or already
/// registered Install keeps the download, so neither route is a dead end.
pub(crate) fn managed_route_refusal(
    port_actions: &[crate::PortActionAssessment],
) -> Option<CatalogDownloadRefusal> {
    port_actions
        .iter()
        .any(|assessment| {
            assessment.action == PortAction::Install
                && matches!(
                    assessment.availability,
                    crate::PortActionAvailability::Allowed | crate::PortActionAvailability::Waiting
                )
        })
        .then_some(CatalogDownloadRefusal::ManagedRoute)
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CatalogDownloadCandidates {
    pub port_id: String,
    pub allowed: bool,
    pub reason: Option<String>,
    /// Present when the listing download is refused because another route
    /// serves this host; `reason` carries the same player explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<CatalogDownloadRefusal>,
    /// The download hold that applies on this device. When it withholds the
    /// offer, `reason` carries its authored explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_hold: Option<crate::DownloadHoldSummary>,
    pub candidates: Vec<CatalogDownloadCandidate>,
    /// Absent when an availability or provider refusal prevented discovery.
    pub coverage: Option<CatalogDownloadCoverage>,
    pub default_destination_parent: Option<PathBuf>,
    pub upstream_url: String,
    pub releases: Vec<crate::CatalogDownloadRelease>,
    pub selected_release_id: Option<CatalogDownloadReleaseId>,
    pub recommended_asset_id: Option<CatalogDownloadAssetId>,
    pub packages: Vec<crate::CatalogPackageAssessment>,
    pub recommendation_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CatalogDownloadPreview {
    pub request: CatalogDownloadRequest,
    pub artifact: CatalogDownloadCandidate,
    pub destination_path: PathBuf,
    pub preview_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PendingSetupState {
    Downloaded,
    AttentionRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PendingSetupRecord {
    #[serde(
        default = "legacy_record_format",
        skip_serializing_if = "is_legacy_record_format"
    )]
    pub format_version: u8,
    pub id: String,
    pub port_id: String,
    pub listing: PortListing,
    pub path: PathBuf,
    pub state: PendingSetupState,
    pub artifact: CatalogDownloadCandidate,
    /// Observed archive bytes, not a curated acceptance or executable identity.
    pub archive_sha256: String,
    pub downloaded_at: String,
    pub reason: Option<String>,
    /// Where the player is in the upstream setup that follows the download.
    /// Publication writes format 1 or 2 without it, which earlier releases
    /// read; Core maps a finished download to `artifact-obtained` on read
    /// without writing it back. Format 3 persists it only once the player
    /// moves the setup past that stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<PendingSetupProgress>,
}

impl PendingSetupRecord {
    pub(crate) fn into_setup_download(self) -> crate::SetupDownloadSelection {
        crate::SetupDownloadSelection {
            release_id: self.artifact.release_id,
            asset_id: self.artifact.asset_id,
            release_tag: self.artifact.release_tag,
            filename: self.artifact.name,
            download_sha256: self.archive_sha256,
        }
    }
}

fn legacy_record_format() -> u8 {
    1
}

fn is_legacy_record_format(version: &u8) -> bool {
    *version == 1
}

#[derive(Debug)]
struct StoredDownload {
    record: PendingSetupRecord,
    record_json: String,
    stage_path: Option<PathBuf>,
    phase: String,
    preview_sha256: String,
    activity_id: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicationReceipt {
    format_version: u32,
    pending_id: String,
    port_id: String,
    preview_sha256: String,
    archive_sha256: String,
}

fn is_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn github_release_page_matches(expected: &str, displayed: &str) -> bool {
    fn parts(url: &str) -> Option<(&str, &str)> {
        let project = url.strip_prefix("https://github.com/")?;
        let (owner, remaining) = project.split_once('/')?;
        let (repository, route) = remaining.split_once('/')?;
        let slug = &project[..owner.len() + 1 + repository.len()];
        Some((slug, route.strip_prefix("releases/tag/")?))
    }
    match (parts(expected), parts(displayed)) {
        (Some((repository, tag)), Some((shown_repository, shown_tag))) => {
            repository.eq_ignore_ascii_case(shown_repository) && tag == shown_tag
        }
        _ => false,
    }
}

fn validate_record(record: &PendingSetupRecord) -> Result<()> {
    record.listing.validate()?;
    record
        .artifact
        .asset_id
        .validate_for(&record.artifact.release_id)?;
    record
        .artifact
        .release_id
        .require_tag(&record.artifact.release_tag)?;
    // Format 3 carries a bound setup stage for either provider; the typed
    // release identity names the provider. Formats 1 and 2 have no stage.
    let expected_format = if record.progress.is_some() {
        stage::STAGED_RECORD_FORMAT
    } else if record.artifact.release_id.github_id().is_some() {
        1
    } else {
        2
    };
    if record.format_version != expected_format
        || crate::catalog::listings::has_verified_source_editions(&record.listing)
        || record
            .listing
            .media
            .iter()
            .any(crate::CatalogMediaAsset::is_directory_only)
        || !record.listing.mod_portals.is_empty()
        || record.listing.official_setup_id.is_some()
        || crate::catalog::listings::has_observed_project_cover(&record.listing)
    {
        return Err(PortcoveError::unsupported(
            "pending setup record format does not match its provider or listing fields",
        ));
    }
    if let CatalogDownloadAssetId::Foreign(CatalogForeignAssetId::Gitlab {
        project_id,
        tag,
        file_id,
        ..
    }) = &record.artifact.asset_id
    {
        validate_retained_gitlab_source(record, *project_id, tag, *file_id)?;
    }
    stage::validate_progress(record)?;
    if record.port_id != record.listing.id
        || Uuid::parse_str(&record.id).is_err()
        || !record.path.is_absolute()
        || record.artifact.name.len() > 255
        || record.artifact.name.contains(['/', '\\'])
        || record.artifact.release_tag.len() > 512
        || record.artifact.download_url.len() > 4096
        || record.artifact.release_url.len() > 4096
        || record.downloaded_at.len() > 128
        || record
            .reason
            .as_ref()
            .is_some_and(|reason| reason.len() > 8192)
        || (!record.archive_sha256.is_empty() && !is_digest(&record.archive_sha256))
        || (record.state == PendingSetupState::Downloaded && !is_digest(&record.archive_sha256))
        || record
            .artifact
            .sha256
            .as_ref()
            .is_some_and(|digest| !is_digest(digest))
    {
        return Err(PortcoveError::verification(
            "pending setup identity is invalid",
        ));
    }
    crate::path::unicode(&record.path, "pending setup")?;
    crate::archive::validate_relative_path(&record.artifact.name, false)?;
    crate::archive::validate_download_progress(0, record.artifact.size)?;
    Ok(())
}

// Recovery uses the retained listing, never a newly edited catalog entry. This
// validates the original provider boundary without refreshing or downloading it.
fn validate_retained_gitlab_source(
    record: &PendingSetupRecord,
    project_id: u64,
    tag: &str,
    file_id: u64,
) -> Result<()> {
    let source = record
        .listing
        .release_url
        .as_deref()
        .unwrap_or(&record.listing.project_url);
    let CatalogDownloadRepository::Gitlab(repository) = CatalogDownloadRepository::parse(source)?
    else {
        return Err(PortcoveError::verification(
            "GitLab pending setup has a different retained upstream provider",
        ));
    };
    let mut release_url =
        reqwest::Url::parse(&format!("https://gitlab.com/{repository}/-/releases/"))
            .map_err(|_| PortcoveError::verification("invalid retained GitLab repository"))?;
    release_url
        .path_segments_mut()
        .map_err(|_| PortcoveError::verification("invalid retained GitLab release"))?
        .pop_if_empty()
        .push(tag);
    let download = reqwest::Url::parse(&record.artifact.download_url)
        .map_err(|_| PortcoveError::verification("invalid retained GitLab download URL"))?;
    let mut project_url = reqwest::Url::parse("https://gitlab.com/api/v4/projects/")
        .map_err(|_| PortcoveError::state("invalid GitLab API origin"))?;
    project_url
        .path_segments_mut()
        .map_err(|_| PortcoveError::state("invalid GitLab API path"))?
        .pop_if_empty()
        .push(&repository);
    let immutable = format!("/{repository}/-/package_files/{file_id}/download");
    let registry_url = crate::gitlab::generic_package_url(
        project_url.as_str(),
        "https://gitlab.com/api/v4",
        project_id,
        &record.artifact.download_url,
    )?;
    let generic_file_matches = registry_url.as_ref().is_some_and(|url| {
        [tag, tag.strip_prefix('v').unwrap_or(tag)]
            .into_iter()
            .any(|version| {
                let mut expected = release_url.clone();
                if let Ok(mut segments) = expected.path_segments_mut() {
                    segments.clear().extend([version, &record.artifact.name]);
                } else {
                    return false;
                }
                url.path().ends_with(expected.path())
            })
    });
    if record.artifact.release_url != release_url.as_str()
        || download.origin() != release_url.origin()
        || !download.username().is_empty()
        || download.password().is_some()
        || download.query().is_some()
        || download.fragment().is_some()
        || (download.path() != immutable && !generic_file_matches)
        || record.artifact.size == 0
        || !record.artifact.sha256.as_deref().is_some_and(is_digest)
        || (!record.archive_sha256.is_empty()
            && !record
                .artifact
                .sha256
                .as_ref()
                .is_some_and(|expected| expected.eq_ignore_ascii_case(&record.archive_sha256)))
    {
        return Err(PortcoveError::verification(
            "GitLab pending setup lost its retained source, registry identity or integrity metadata",
        ));
    }
    Ok(())
}

fn encoded_download_record(record: &PendingSetupRecord) -> Result<String> {
    let record = stage::storage_form(record);
    validate_record(&record)?;
    let json = serde_json::to_string(&*record)?;
    if json.len() > RECORD_LIMIT {
        return Err(PortcoveError::conflict(
            "pending setup record exceeds its UTF-8 byte limit",
        ));
    }
    Ok(json)
}

// Called under the same immediate writer transaction as the following insert
// or replacement, so concurrent downloads cannot each spend the same capacity.
fn require_download_record_capacity(
    connection: &rusqlite::Connection,
    port_id: &str,
    json: &str,
) -> Result<()> {
    let (other_count, other_bytes): (usize, usize) = connection.query_row(
        "SELECT count(*),coalesce(sum(length(CAST(record_json AS BLOB))),0)
         FROM (SELECT record_json FROM catalog_downloads WHERE port_id<>?1 LIMIT 10001)",
        [port_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if json.len() > RECORD_LIMIT
        || other_count >= RECORDS_LIMIT
        || other_bytes.saturating_add(json.len()) > TOTAL_RECORD_BYTES
    {
        return Err(PortcoveError::conflict(
            "pending setup records exceed their storage capacity; forget a completed setup before adding another",
        ));
    }
    Ok(())
}

fn stored_downloads_from(connection: &rusqlite::Connection) -> Result<Vec<StoredDownload>> {
    let mut statement = connection.prepare(
        "SELECT port_id,pending_id,record_json,stage_path,phase,preview_sha256,activity_id
         FROM catalog_downloads ORDER BY port_id LIMIT 10001",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
        ))
    })?;
    let mut total = 0_usize;
    let mut result = Vec::new();
    for row in rows {
        let (port_id, id, record_json, stage, phase, preview_sha256, activity_id) = row?;
        total = total.saturating_add(record_json.len());
        if record_json.len() > RECORD_LIMIT
            || total > TOTAL_RECORD_BYTES
            || result.len() >= RECORDS_LIMIT
        {
            return Err(PortcoveError::verification(
                "pending setup records exceed their read bound",
            ));
        }
        let _: crate::definition_entry::strict_json::UniqueValue =
            serde_json::from_str(&record_json)?;
        let mut record: PendingSetupRecord = serde_json::from_str(&record_json)?;
        validate_record(&record)?;
        stage::map_legacy_stage(&mut record);
        if record.port_id != port_id
            || record.id != id
            || !is_digest(&preview_sha256)
            || Uuid::parse_str(&activity_id).is_err()
            || !matches!(
                phase.as_str(),
                "preparing" | "publication-intent" | "downloaded" | "attention-required"
            )
        {
            return Err(PortcoveError::verification(
                "pending setup row differs from its retained identity",
            ));
        }
        result.push(StoredDownload {
            record,
            record_json,
            stage_path: stage.map(PathBuf::from),
            phase,
            preview_sha256,
            activity_id,
        });
    }
    Ok(result)
}

impl PortcoveService {
    pub fn pending_setups(&self) -> Result<Vec<PendingSetupRecord>> {
        Self::pending_setups_from(&self.library.connection()?)
    }

    pub(crate) fn pending_setups_from(
        connection: &rusqlite::Connection,
    ) -> Result<Vec<PendingSetupRecord>> {
        Ok(stored_downloads_from(connection)?
            .into_iter()
            .map(|stored| stored.record)
            .collect())
    }

    pub(super) fn pending_setup_registration(
        &self,
        port_id: &str,
    ) -> Result<Option<(PendingSetupRecord, String)>> {
        Ok(stored_downloads_from(&self.library.connection()?)?
            .into_iter()
            .find(|stored| stored.record.port_id == port_id)
            .map(|stored| (stored.record, stored.record_json)))
    }

    /// Ports that have a pending manual setup row, optionally for one port.
    /// A read observation only; mutations recheck inside their transactions.
    pub(crate) fn pending_download_port_ids_from(
        connection: &rusqlite::Connection,
        port_id: Option<&str>,
    ) -> Result<std::collections::HashSet<String>> {
        let mut statement = connection.prepare(
            "SELECT DISTINCT port_id FROM catalog_downloads WHERE ?1 IS NULL OR port_id=?1",
        )?;
        let ports = statement
            .query_map([port_id], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ports)
    }

    pub(crate) fn require_no_pending_setup(&self, port_id: &str) -> Result<()> {
        let exists: bool = self.library.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM catalog_downloads WHERE port_id=?1)",
            [port_id],
            |row| row.get(0),
        )?;
        if exists {
            return Err(PortcoveError::conflict(
                "finish or forget this port's pending setup before choosing another installation route",
            ));
        }
        Ok(())
    }

    /// One fresh route per host: when this library's own Install assessment for
    /// the host is allowed or waiting only for the player's game files, Install
    /// replaces the upstream download. That assessment already folds in the
    /// library's registrations and installations, acquisition holds, pending
    /// setup and the definition's Install eligibility, and Desktop uses the same
    /// test to prefer Install. Descriptive listing platforms never refuse a host.
    pub(crate) fn listing_download_refusal(
        &self,
        port_id: &str,
    ) -> Result<Option<CatalogDownloadRefusal>> {
        self.catalog.listing(port_id)?;
        if self.catalog.port(port_id).is_err() {
            return Ok(None);
        }
        // An unreadable status offers no Install to point at, so it keeps the
        // download; the download path repeats its own state checks.
        let Ok(status) = self.status(port_id) else {
            return Ok(None);
        };
        Ok(managed_route_refusal(&status.port_actions))
    }

    fn require_download_artifact(
        &self,
        port_id: &str,
        release_tag: &str,
        asset_name: &str,
        sha256: Option<&str>,
        phase: Phase,
    ) -> Result<()> {
        let listing = self.catalog.listing(port_id)?;
        let namespace = self.listing_download_namespace(port_id, listing)?;
        let scope = GithubCatalogDownloadScope {
            listing_namespace: namespace.as_deref(),
            ..Default::default()
        };
        if !scope.matches_listing_namespace(release_tag) {
            return Err(PortcoveError::verification(
                "selected release does not belong to the listing's release namespace",
            ));
        }
        EffectiveRestrictions::of(&self.catalog, port_id).require(&download_artifact_subject(
            release_tag,
            asset_name,
            sha256,
            phase,
        ))
    }

    fn listing_download_namespace(
        &self,
        port_id: &str,
        listing: &PortListing,
    ) -> Result<Option<String>> {
        match listing.release_url.as_deref() {
            Some(url) if self.catalog.port(port_id).is_err() => {
                github_listing_release_namespace(url)
            }
            _ => Ok(None),
        }
    }

    /// Held sibling assets leave the offer and are explained as limitations. A
    /// provider-reported digest decides the offer only; the downloaded bytes
    /// are checked again before anything is moved into place. The offer is
    /// refused outright only when no release or package of this listing could
    /// be permitted, so a permitted older release stays reachable.
    fn withhold_restricted_candidates(
        &self,
        port_id: &str,
        candidates: Vec<CatalogDownloadCandidate>,
        mut coverage: CatalogDownloadCoverage,
    ) -> (
        Vec<CatalogDownloadCandidate>,
        CatalogDownloadCoverage,
        Option<String>,
    ) {
        let restrictions = EffectiveRestrictions::of(&self.catalog, port_id);
        let mut kept = Vec::with_capacity(candidates.len());
        let mut first = None;
        let mut scoped = false;
        for candidate in candidates {
            let subject = download_artifact_subject(
                &candidate.release_tag,
                &candidate.name,
                candidate.sha256.as_deref(),
                Phase::Offer,
            );
            let outcome = restrictions.evaluate(&subject);
            match outcome.explanation() {
                Some(explanation) => {
                    coverage
                        .limitations
                        .push(format!("{}: {explanation}", candidate.name));
                    scoped |= outcome.artifact_scoped() || outcome.release_scoped();
                    if first.is_none() {
                        first = Some(explanation);
                    }
                }
                None => kept.push(candidate),
            }
        }
        let refused = kept.is_empty()
            && !scoped
            && !restrictions.has_scoped_permit(RestrictedOperation::Download);
        (kept, coverage, if refused { first } else { None })
    }

    fn require_download_available(&self, port_id: &str) -> Result<()> {
        self.catalog.listing(port_id)?;
        // Both carriers; a hold that a scoped permit may still cancel is
        // decided per artifact in the offer and again on the actual bytes.
        crate::acquisition_restriction::require(
            &self.catalog,
            port_id,
            &RestrictionSubject::deferred(RestrictedOperation::Download).on_current_host(),
        )?;
        if let Some(refusal) = self.listing_download_refusal(port_id)? {
            return Err(PortcoveError::unsupported(refusal.message())
                .detail("refusal", enum_value(refusal)?));
        }
        self.require_no_pending_setup(port_id)?;
        let state = self.library.status(port_id, ReleaseChannel::Stable)?;
        if state.external_runtime.is_none() {
            let connection = self.library.connection()?;
            Library::require_no_associated_personal_runtime(&connection, &self.catalog, port_id)?;
        }
        if state
            .external_runtime
            .as_ref()
            .is_some_and(|record| record.user_selected.is_none())
            || self
                .library
                .all_installs()?
                .iter()
                .any(|install| install.port_id == port_id)
            || self
                .library
                .launch_sessions()?
                .iter()
                .any(|session| session.port_id == port_id && session.outcome.is_none())
        {
            return Err(PortcoveError::conflict(
                "This retained installation cannot change routes here. Keep using it, or review an upstream package separately; no existing files will be adopted or removed.",
            ));
        }
        Ok(())
    }

    fn require_download_destination(&self, path: &Path) -> Result<()> {
        if !path.is_absolute() {
            return Err(PortcoveError::usage(
                "download destination must be absolute",
            ));
        }
        crate::path::unicode(path, "download destination")?;
        refuse_symlink_ancestors(path)?;
        let path_key = managed_overlap_key(path)?;
        let library = managed_overlap_key(&fs::canonicalize(self.library.root())?)?;
        if path_key.starts_with(&library) || library.starts_with(&path_key) {
            return Err(PortcoveError::conflict(
                "self-service downloads must be outside the entire Portcove Library folder",
            ));
        }
        self.require_user_selected_path_ownership(path, path)
    }

    fn download_destination(&self, request: &CatalogDownloadRequest) -> Result<PathBuf> {
        if !request.destination_parent.is_absolute() {
            return Err(PortcoveError::usage(
                "choose an absolute existing destination folder",
            ));
        }
        refuse_symlink_ancestors(&request.destination_parent)?;
        let parent = fs::canonicalize(&request.destination_parent)?;
        if !parent.is_dir() {
            return Err(PortcoveError::usage(
                "download parent must be an existing folder",
            ));
        }
        let identity = super::catalog_download_identity::destination_identity(
            &request.release_id,
            &request.asset_id,
        )?;
        let destination = parent.join(format!("{}-{identity}", request.port_id));
        self.require_download_destination(&destination)?;
        match fs::symlink_metadata(&destination) {
            Ok(_) => Err(PortcoveError::conflict(
                "download destination already exists; choose another parent folder, or use the existing files",
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(destination),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn catalog_download_candidates(
        &self,
        port_id: &str,
    ) -> Result<CatalogDownloadCandidates> {
        self.catalog_download_options_inner(port_id, None, None, None, None)
            .await
    }

    pub fn catalog_download_channel(&self, port_id: &str) -> Result<ReleaseChannel> {
        Ok(self
            .catalog
            .listing(port_id)?
            .recommended_download_channel
            .unwrap_or(ReleaseChannel::Stable))
    }

    pub async fn catalog_download_options(
        &self,
        port_id: &str,
        selected_release_id: Option<CatalogDownloadReleaseId>,
        channel: ReleaseChannel,
    ) -> Result<CatalogDownloadCandidates> {
        self.catalog_download_options_inner(port_id, selected_release_id, Some(channel), None, None)
            .await
    }

    /// As `catalog_download_options`, listing the newest `release_window`
    /// releases (10 to 1,000) so older releases can be chosen in the workflow.
    pub async fn catalog_download_options_window(
        &self,
        port_id: &str,
        selected_release_id: Option<CatalogDownloadReleaseId>,
        channel: ReleaseChannel,
        release_window: usize,
    ) -> Result<CatalogDownloadCandidates> {
        self.catalog_download_options_inner(
            port_id,
            selected_release_id,
            Some(channel),
            None,
            Some(release_window),
        )
        .await
    }

    #[cfg(test)]
    async fn catalog_download_options_with_provider(
        &self,
        port_id: &str,
        selected_release_id: Option<u64>,
        channel: Option<ReleaseChannel>,
        provider: Option<&GithubReleaseProvider>,
    ) -> Result<CatalogDownloadCandidates> {
        let provider = provider.map(|provider| CatalogDownloadProvider::Github(provider.clone()));
        self.catalog_download_options_inner(
            port_id,
            selected_release_id.map(Into::into),
            channel,
            provider.as_ref(),
            None,
        )
        .await
    }

    async fn catalog_download_options_inner(
        &self,
        port_id: &str,
        selected_release_id: Option<CatalogDownloadReleaseId>,
        channel: Option<ReleaseChannel>,
        provider: Option<&CatalogDownloadProvider>,
        release_window: Option<usize>,
    ) -> Result<CatalogDownloadCandidates> {
        let channel = channel.unwrap_or(self.catalog_download_channel(port_id)?);
        let listing = self.catalog.listing(port_id)?;
        let github_repository_id = listing.admitted_github_repository_id();
        let upstream_url = listing
            .release_url
            .as_ref()
            .unwrap_or(&listing.project_url)
            .clone();
        let mut result = CatalogDownloadCandidates {
            port_id: port_id.into(),
            allowed: false,
            reason: None,
            refusal: None,
            download_hold: EffectiveRestrictions::of(&self.catalog, port_id)
                .download_hold_on(Platform::current().ok()),
            candidates: Vec::new(),
            coverage: None,
            default_destination_parent: None,
            upstream_url: upstream_url.clone(),
            releases: Vec::new(),
            selected_release_id: None,
            recommended_asset_id: None,
            packages: Vec::new(),
            recommendation_reason: String::new(),
        };
        if let Err(error) = self.require_download_available(port_id) {
            result.refusal = error.details.get("refusal").and_then(|refusal| {
                serde_json::from_value(serde_json::Value::String(refusal.clone())).ok()
            });
            result.reason = Some(error.message);
            return Ok(result);
        }
        let repository = match CatalogDownloadRepository::parse(&upstream_url) {
            Ok(repository) => repository,
            Err(error) => {
                result.reason = Some(error.message);
                return Ok(result);
            }
        };
        let default_provider;
        let provider = match provider {
            Some(provider) => provider,
            None => {
                default_provider =
                    CatalogDownloadProvider::for_repository(&self.library, &repository)?;
                &default_provider
            }
        };
        provider.require_repository(&repository)?;
        let definition = self.catalog.port(port_id).ok().filter(|port| {
            port.release
                .repository
                .eq_ignore_ascii_case(repository.name())
        });
        let rolling_tag = definition.and_then(|port| port.release.rolling_tag.as_deref());
        let platform = Platform::current()?;
        let github_other_stream_prefixes = definition
            .filter(|port| port.release.provider == crate::ReleaseSource::Github)
            .map(|port| port.release.github_stream_exclusions(platform))
            .unwrap_or_default();
        let hints = definition
            .and_then(|port| port.release.asset_hints.get(&platform))
            .or_else(|| listing.download_asset_hints.get(&platform))
            .map(Vec::as_slice)
            .unwrap_or_default();
        let listing_only = self.catalog.port(port_id).is_err();
        let listing_namespace = self.listing_download_namespace(port_id, listing)?;
        let restrictions = EffectiveRestrictions::listing_only(listing);
        let github_scope = GithubCatalogDownloadScope {
            other_stream_prefixes: github_other_stream_prefixes,
            listing_namespace: listing_namespace.as_deref(),
            package_hints: hints,
            // Every restricted listing, with or without a definition: a held
            // release is never the recommended download.
            listing_rules: (!listing.restrictions.is_empty()).then_some((&restrictions, platform)),
        };
        // Shared observations only serve the non-managed browse window. They never
        // enter the managed release resolver or the exact preview/download path.
        let observed = match provider {
            CatalogDownloadProvider::Github(provider)
                if listing_only
                    && release_window.is_none()
                    && github_repository_id.is_none_or(|expected| {
                        listing
                            .upstream_observation
                            .as_ref()
                            .and_then(|row| row.repository_id)
                            == Some(expected)
                    }) =>
            {
                provider
                    .observed_catalog_download_options(
                        listing,
                        selected_release_id.as_ref(),
                        channel,
                        rolling_tag,
                        github_scope,
                        time::OffsetDateTime::now_utc(),
                    )
                    .map(|(candidates, coverage, releases, selected)| {
                        (candidates, coverage, releases, selected.map(Into::into))
                    })
            }
            _ => None,
        };
        let reused_observation = observed.is_some();
        let (candidates, coverage, releases, selected) = match observed {
            Some(options) => options,
            None => {
                provider
                    .options(
                        (repository.name(), github_repository_id),
                        selected_release_id.as_ref(),
                        channel,
                        rolling_tag,
                        github_scope,
                        release_window,
                    )
                    .await?
            }
        };
        let (candidates, coverage, refused) =
            self.withhold_restricted_candidates(port_id, candidates, coverage);
        if let Some(reason) = refused {
            result.reason = Some(reason);
            return Ok(result);
        }
        result.releases = releases;
        result.selected_release_id = selected.clone();
        let (packages, recommended, any_suitable) = super::package_selection::recommend_packages(
            &candidates,
            platform,
            hints,
            coverage.candidates_complete,
        );
        result.packages = packages;
        result.recommended_asset_id = recommended.clone();
        result.recommendation_reason = if selected.is_none() {
            "No release for this channel was found in the recent history. Choose a release or open upstream releases.".into()
        } else if recommended.is_some() {
            "Recommended for this host. Suitability is not authenticity or gameplay verification."
                .into()
        } else if !coverage.candidates_complete {
            "Some upstream files could not be assessed. Review the available downloads or open upstream setup.".into()
        } else if any_suitable {
            "Several plausible packages remain. Choose the build you want from this release.".into()
        } else {
            "No native package could be recommended. Check other downloads or follow upstream setup instructions.".into()
        };
        result.candidates = candidates;
        result.allowed = true;
        result.reason = coverage.reason(result.candidates.is_empty());
        if reused_observation {
            let observation = listing
                .upstream_observation
                .as_ref()
                .expect("reused observation");
            result.reason = Some(format!(
                "Upstream metadata observed at {} (fresh until {}). Preview checks the selected file upstream before download. {}",
                observation.observed_at.as_deref().unwrap_or_default(),
                observation.fresh_until.as_deref().unwrap_or_default(),
                result.reason.as_deref().unwrap_or_default(),
            ));
        }
        result.coverage = Some(coverage);
        result.default_destination_parent = directories::UserDirs::new().and_then(|directories| {
            let mut choices = vec![directories.home_dir().join("Games")];
            choices.extend(directories.document_dir().map(|path| path.join("Games")));
            choices.extend(directories.download_dir().map(Path::to_path_buf));
            choices.push(directories.home_dir().to_path_buf());
            choices.into_iter().find(|parent| {
                parent.is_dir()
                    && self
                        .require_download_destination(&parent.join("portcove-self-service"))
                        .is_ok()
            })
        });
        Ok(result)
    }

    pub async fn preview_catalog_download(
        &self,
        request: &CatalogDownloadRequest,
    ) -> Result<CatalogDownloadPreview> {
        self.catalog_download_preview_inner(request, None).await
    }

    /// Recheck the exact offered package before handing its notes to the browser.
    pub async fn catalog_download_release_notes(
        &self,
        port_id: &str,
        release_id: &CatalogDownloadReleaseId,
        asset_id: &CatalogDownloadAssetId,
        displayed_url: &str,
    ) -> Result<String> {
        self.catalog_download_release_notes_inner(
            port_id,
            release_id,
            asset_id,
            displayed_url,
            None,
        )
        .await
    }

    async fn catalog_download_release_notes_inner(
        &self,
        port_id: &str,
        release_id: &CatalogDownloadReleaseId,
        asset_id: &CatalogDownloadAssetId,
        displayed_url: &str,
        provider: Option<&CatalogDownloadProvider>,
    ) -> Result<String> {
        let listing = self.catalog.listing(port_id)?;
        listing.validate()?;
        self.require_download_available(port_id)?;
        let (repository, provider) = self.catalog_download_source(listing, provider)?;
        let repository_id = listing.admitted_github_repository_id();
        let (release_url, previous_release_url) = provider
            .candidate_release_notes_url(repository.name(), release_id, asset_id, repository_id)
            .await?;
        if let Some(namespace) = self.listing_download_namespace(port_id, listing)?
            && github_listing_release_namespace(&release_url)?.as_deref()
                != Some(namespace.as_str())
        {
            return Err(PortcoveError::verification(
                "selected release does not belong to the listing's release namespace",
            ));
        }
        let numeric_page_matches = repository_id.is_some()
            && (github_release_page_matches(&release_url, displayed_url)
                || previous_release_url
                    .as_deref()
                    .is_some_and(|previous| github_release_page_matches(previous, displayed_url)));
        if release_url != displayed_url && !numeric_page_matches {
            return Err(PortcoveError::conflict(
                "The selected release page changed. Check downloads again.",
            ));
        }
        Ok(release_url)
    }

    fn catalog_download_source(
        &self,
        listing: &PortListing,
        provider: Option<&CatalogDownloadProvider>,
    ) -> Result<(CatalogDownloadRepository, CatalogDownloadProvider)> {
        let repository = CatalogDownloadRepository::parse(
            listing
                .release_url
                .as_deref()
                .unwrap_or(&listing.project_url),
        )?;
        let provider = match provider {
            Some(provider) => provider.clone(),
            None => CatalogDownloadProvider::for_repository(&self.library, &repository)?,
        };
        provider.require_repository(&repository)?;
        Ok((repository, provider))
    }

    #[cfg(test)]
    async fn catalog_download_preview_with_provider(
        &self,
        request: &CatalogDownloadRequest,
        provider: &GithubReleaseProvider,
    ) -> Result<CatalogDownloadPreview> {
        self.catalog_download_preview_inner(
            request,
            Some(&CatalogDownloadProvider::Github(provider.clone())),
        )
        .await
    }

    async fn catalog_download_preview_inner(
        &self,
        request: &CatalogDownloadRequest,
        provider: Option<&CatalogDownloadProvider>,
    ) -> Result<CatalogDownloadPreview> {
        let listing = self.catalog.listing(&request.port_id)?;
        listing.validate()?;
        self.require_download_available(&request.port_id)?;
        let destination_path = self.download_destination(request)?;
        let (repository, provider) = self.catalog_download_source(listing, provider)?;
        let artifact = provider
            .candidate(
                repository.name(),
                &request.release_id,
                &request.asset_id,
                listing.admitted_github_repository_id(),
            )
            .await?;
        if request.extract_archive && !artifact.can_extract {
            return Err(PortcoveError::unsupported(
                "this package cannot be safely extracted by Portcove; download it for upstream/native setup",
            ));
        }
        let expected = self.known_catalog_artifact_hash(&request.port_id, &artifact)?;
        if let (Some(expected), Some(published)) = (&expected, &artifact.sha256)
            && !expected.eq_ignore_ascii_case(published)
        {
            return Err(PortcoveError::verification(
                "upstream digest conflicts with this exact artifact's known checksum; self-service cannot bypass that failure",
            ));
        }
        self.require_download_artifact(
            &request.port_id,
            &artifact.release_tag,
            &artifact.name,
            artifact.sha256.as_deref().or(expected.as_deref()),
            Phase::Offer,
        )?;
        let preview_sha256 = crate::signed_catalog::digest(&serde_json::to_vec(&(
            1_u32,
            request,
            &artifact,
            &destination_path,
            listing,
            expected,
        ))?);
        Ok(CatalogDownloadPreview {
            request: request.clone(),
            artifact,
            destination_path,
            preview_sha256,
        })
    }

    fn known_catalog_artifact_hash(
        &self,
        port_id: &str,
        candidate: &CatalogDownloadCandidate,
    ) -> Result<Option<String>> {
        self.known_catalog_artifact_hash_from(&self.library.connection()?, port_id, candidate)
    }

    fn known_catalog_artifact_hash_from(
        &self,
        connection: &rusqlite::Connection,
        port_id: &str,
        candidate: &CatalogDownloadCandidate,
    ) -> Result<Option<String>> {
        let mut hashes = Vec::new();
        let known_github = match (
            candidate.release_id.github_id(),
            candidate.asset_id.github_id(),
        ) {
            (Some(release_id), Some(asset_id)) => {
                crate::curated_acquisition::known_download_identity(
                    connection,
                    asset_id,
                    release_id,
                    &candidate.download_url,
                    candidate.size,
                )?
                .map(|known| (asset_id, known))
            }
            _ => None,
        };
        if let Some((asset_id, (repository_id, sha256))) = known_github {
            let assessment = crate::definition_repository::publisher_policy::assess_known_artifact_operation(
                connection, repository_id, asset_id, &sha256,
                crate::definition_repository::publisher_policy::CuratedArtifactOperation::Acquisition)?;
            if assessment.outcome != crate::DefinitionEligibilityOutcome::Eligible {
                return Err(PortcoveError::conflict("this exact artifact has a retained acquisition hold; self-service cannot bypass its revocation or withdrawn distribution")
                    .detail("reason", enum_value(assessment.reason)?));
            }
            hashes.push(sha256);
        }
        if let Ok(port) = self.catalog.port(port_id) {
            hashes.extend(
                port.release
                    .curated
                    .values()
                    .filter(|entry| {
                        entry.release_id == candidate.release_id
                            && entry.asset_id == candidate.asset_id
                            && entry.acquisition_url == candidate.download_url
                    })
                    .map(|entry| entry.sha256.clone()),
            );
            hashes.extend(
                port.release
                    .direct
                    .values()
                    .filter(|entry| entry.url == candidate.download_url)
                    .map(|entry| entry.sha256.clone()),
            );
        }
        hashes.sort();
        hashes.dedup();
        if hashes.len() > 1 {
            return Err(PortcoveError::verification(
                "known checksums for this artifact conflict",
            ));
        }
        Ok(hashes.pop())
    }

    pub async fn download_catalog_package<F>(
        &self,
        request: &CatalogDownloadRequest,
        expected_preview_sha256: &str,
        on_event: F,
    ) -> Result<PendingSetupRecord>
    where
        F: FnMut(OperationEvent),
    {
        self.download_catalog_package_inner(request, expected_preview_sha256, on_event, None)
            .await
    }

    #[cfg(test)]
    async fn download_catalog_package_with_provider<F>(
        &self,
        request: &CatalogDownloadRequest,
        expected_preview_sha256: &str,
        on_event: F,
        provider: &GithubReleaseProvider,
    ) -> Result<PendingSetupRecord>
    where
        F: FnMut(OperationEvent),
    {
        self.download_catalog_package_inner(
            request,
            expected_preview_sha256,
            on_event,
            Some(&CatalogDownloadProvider::Github(provider.clone())),
        )
        .await
    }

    async fn download_catalog_package_inner<F>(
        &self,
        request: &CatalogDownloadRequest,
        expected_preview_sha256: &str,
        mut on_event: F,
        provider: Option<&CatalogDownloadProvider>,
    ) -> Result<PendingSetupRecord>
    where
        F: FnMut(OperationEvent),
    {
        let (activity, operation) = self.begin_cancellable_activity(
            ActivityOperation::DownloadPackage,
            ActivityTargetKind::Port,
            Some(&request.port_id),
        )?;
        on_event(operation.started());
        let result = async {
            let _lock = self
                .library
                .try_lock_port(&request.port_id, "download-package")?;
            self.require_download_available(&request.port_id)?;
            let listing = self.catalog.listing(&request.port_id)?;
            let github_repository_id = listing.admitted_github_repository_id();
            let repository = CatalogDownloadRepository::parse(
                listing
                    .release_url
                    .as_deref()
                    .unwrap_or(&listing.project_url),
            )?;
            let default_provider;
            let provider = match provider {
                Some(provider) => provider,
                None => {
                    default_provider =
                        CatalogDownloadProvider::for_repository(&self.library, &repository)?;
                    &default_provider
                }
            };
            provider.require_repository(&repository)?;
            let preview = operation
                .interruptible(self.catalog_download_preview_inner(request, Some(provider)))
                .await?;
            if preview.preview_sha256 != expected_preview_sha256 {
                return Err(PortcoveError::conflict(
                    "selected package or destination changed after review",
                ));
            }
            let parent = preview
                .destination_path
                .parent()
                .ok_or_else(|| PortcoveError::state("download destination has no parent"))?;
            let stage = tempfile::Builder::new()
                .prefix(".portcove-download-")
                .tempdir_in(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(stage.path(), fs::Permissions::from_mode(0o700))?;
            }
            self.require_download_destination(stage.path())?;
            let mut listing = self.catalog.listing(&request.port_id)?.clone();
            crate::catalog::listings::strip_directory_only_retained_fields(&mut listing);
            let mut record = PendingSetupRecord {
                format_version: if preview.artifact.release_id.github_id().is_some() {
                    1
                } else {
                    2
                },
                id: Uuid::new_v4().to_string(),
                port_id: request.port_id.clone(),
                listing,
                path: preview.destination_path.clone(),
                state: PendingSetupState::AttentionRequired,
                artifact: preview.artifact.clone(),
                archive_sha256: String::new(),
                downloaded_at: String::new(),
                reason: Some("Package download is in progress.".into()),
                progress: None,
            };
            self.insert_catalog_download(
                &record,
                stage.path(),
                &preview.preview_sha256,
                &activity.id,
            )?;
            let transfer_result = async {
                // Either digest is verified below, so either may enable resume.
                let expected_sha256 = match &record.artifact.sha256 {
                    Some(digest) => digest.clone(),
                    None => self
                        .known_catalog_artifact_hash(&request.port_id, &record.artifact)?
                        .unwrap_or_default(),
                };
                let (client, url) = provider.transport(
                    repository.name(),
                    &record.artifact,
                    github_repository_id,
                )?;
                let artifact = crate::ReleaseAsset {
                    name: record.artifact.name.clone(),
                    url,
                    size: record.artifact.size,
                    sha256: expected_sha256,
                };
                let source = stage.path().join("artifact.download");
                Installer::download_with_client(
                    &client,
                    &artifact,
                    &source,
                    &operation,
                    &mut on_event,
                )
                .await?;
                let (archive_sha256, _) = crate::adapter::hash_file_bounded_with_checkpoint(
                    &source,
                    artifact.size,
                    || operation.checkpoint(),
                )?;
                let expected =
                    self.known_catalog_artifact_hash(&request.port_id, &record.artifact)?;
                for digest in record.artifact.sha256.iter().chain(expected.iter()) {
                    if !digest.eq_ignore_ascii_case(&archive_sha256) {
                        return Err(PortcoveError::verification(
                            "downloaded package failed SHA-256 verification",
                        )
                        .detail("expected", digest)
                        .detail("actual", &archive_sha256));
                    }
                }
                // The downloaded bytes, not the provider report, decide a permit.
                self.require_download_artifact(
                    &request.port_id,
                    &record.artifact.release_tag,
                    &record.artifact.name,
                    Some(&archive_sha256),
                    Phase::Final,
                )?;
                record.archive_sha256 = archive_sha256;
                record.downloaded_at = time::OffsetDateTime::now_utc()
                    .format(&time::format_description::well_known::Rfc3339)
                    .map_err(|error| PortcoveError::state(error.to_string()))?;
                let payload = stage.path().join("payload");
                fs::create_dir(&payload)?;
                if request.extract_archive {
                    // The worker holds the private directory and cancellation
                    // scope if the caller is dropped; no cleanup races extraction.
                    let worker_operation = operation.clone();
                    let name = artifact.name.clone();
                    let expected_size = artifact.size;
                    let worker_payload = payload.clone();
                    let (returned_stage, extracted) = tokio::task::spawn_blocking(move || {
                        let result = crate::archive::extract_download_archive_with_checkpoint(
                            &source,
                            &worker_payload,
                            &name,
                            expected_size,
                            &|| worker_operation.checkpoint(),
                        );
                        (stage, result)
                    })
                    .await
                    .map_err(|error| PortcoveError::install(error.to_string()))?;
                    extracted?;
                    // Keep the owner until the final handoff; only its private
                    // parent is cleaned after payload is moved out.
                    self.publish_catalog_download(
                        record,
                        returned_stage,
                        &payload,
                        &preview.preview_sha256,
                        &operation,
                    )
                } else {
                    let target = payload.join(&artifact.name);
                    fs::rename(&source, &target)?;
                    let lower = artifact.name.to_ascii_lowercase();
                    crate::permissions::normalize_archive_entry(
                        &target,
                        false,
                        lower.ends_with(".appimage") || lower.ends_with(".exe"),
                    )?;
                    self.publish_catalog_download(
                        record,
                        stage,
                        &payload,
                        &preview.preview_sha256,
                        &operation,
                    )
                }
            }
            .await;
            if let Err(error) = &transfer_result {
                self.mark_catalog_download_attention(
                    &request.port_id,
                    &activity.id,
                    &error.message,
                )?;
            }
            transfer_result
        }
        .await;
        let result = self.finish_activity(activity, result);
        on_event(operation.finished(OperationResult::from_result(&result)));
        result
    }

    fn insert_catalog_download(
        &self,
        record: &PendingSetupRecord,
        stage: &Path,
        preview: &str,
        activity_id: &str,
    ) -> Result<()> {
        let json = encoded_download_record(record)?;
        let mut connection = self.library.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // A download can prepare a replacement for an existing user-selected
        // registration with this exact key. Only prevent a new second entry.
        let has_existing_registration: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM external_runtime_registrations WHERE port_id=?1)",
            [&record.port_id],
            |row| row.get(0),
        )?;
        if !has_existing_registration {
            Library::require_no_associated_personal_runtime_from_current(
                &transaction,
                &record.port_id,
            )?;
        }
        let occupied: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM installs WHERE port_id=?1)
            OR EXISTS(SELECT 1 FROM catalog_downloads WHERE port_id=?1)",
            [&record.port_id],
            |row| row.get(0),
        )?;
        if occupied {
            return Err(PortcoveError::conflict(
                "this port acquired another installation or pending setup",
            ));
        }
        require_download_record_capacity(&transaction, &record.port_id, &json)?;
        transaction.execute("INSERT INTO catalog_downloads(port_id,pending_id,record_json,stage_path,phase,preview_sha256,activity_id)
            VALUES(?1,?2,?3,?4,'preparing',?5,?6)", params![record.port_id,record.id,json,crate::path::unicode(stage,"download staging")?,preview,activity_id])?;
        transaction.commit()?;
        Ok(())
    }

    fn update_catalog_download(
        &self,
        record: &PendingSetupRecord,
        phase: &str,
        clear_stage: bool,
    ) -> Result<()> {
        let json = encoded_download_record(record)?;
        let mut connection = self.library.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        require_download_record_capacity(&transaction, &record.port_id, &json)?;
        let changed = transaction.execute("UPDATE catalog_downloads SET record_json=?3,phase=?4,
            stage_path=CASE WHEN ?5 THEN NULL ELSE stage_path END WHERE port_id=?1 AND pending_id=?2",
            params![record.port_id,record.id,json,phase,clear_stage])?;
        if changed != 1 {
            return Err(PortcoveError::conflict(
                "pending setup changed during publication",
            ));
        }
        transaction.commit()?;
        Ok(())
    }

    fn update_catalog_download_diagnostic(
        &self,
        record: &PendingSetupRecord,
        phase: &str,
    ) -> Result<()> {
        match self.update_catalog_download(record, phase, false) {
            Err(error) if error.code == crate::ErrorCode::Conflict && record.reason.is_some() => {
                // Diagnostics may grow after an interruption. The already stored
                // identity must remain recoverable even when its bounded journal
                // has no room for the extra explanation.
                let mut compact = record.clone();
                compact.reason = None;
                self.update_catalog_download(&compact, phase, false)
            }
            result => result,
        }
    }

    fn publish_catalog_download(
        &self,
        mut record: PendingSetupRecord,
        stage: tempfile::TempDir,
        payload: &Path,
        preview_sha256: &str,
        operation: &OperationCoordinator,
    ) -> Result<PendingSetupRecord> {
        operation.checkpoint()?;
        self.require_download_destination(&record.path)?;
        self.require_download_destination(stage.path())?;
        let receipt = PublicationReceipt {
            format_version: 1,
            pending_id: record.id.clone(),
            port_id: record.port_id.clone(),
            preview_sha256: preview_sha256.into(),
            archive_sha256: record.archive_sha256.clone(),
        };
        crate::durability::write_json_atomically(&payload.join(RECEIPT_NAME), &receipt, false)?;
        // The extracted tree is already bounded and contains no links. Flush
        // its ordinary files before committing the publication receipt/intent.
        for path in crate::adapter::walk_files(payload)? {
            operation.checkpoint()?;
            // Windows FlushFileBuffers requires a writable handle. This is
            // still the private payload, opened without truncation or creation.
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)?
                .sync_all()?;
        }
        // This committed intent precedes the external folder becoming visible.
        // If the process stops after rename, the receipt identifies that attempt.
        record.reason = Some("Package is ready for folder handoff.".into());
        self.update_catalog_download(&record, "publication-intent", false)?;
        operation.begin_publication()?;
        // Policy admission uses an immediate transaction too. Serialize the
        // final exact-artifact check and handoff with any new revocation; long
        // transfer/extraction/fsync work happened before this short boundary.
        let mut connection = self.library.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let expected =
            self.known_catalog_artifact_hash_from(&transaction, &record.port_id, &record.artifact)?;
        if expected
            .as_ref()
            .is_some_and(|digest| !digest.eq_ignore_ascii_case(&record.archive_sha256))
        {
            return Err(PortcoveError::verification(
                "artifact integrity authority changed before folder handoff",
            ));
        }
        let still_pending: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM catalog_downloads
            WHERE port_id=?1 AND pending_id=?2 AND phase='publication-intent')",
            params![record.port_id, record.id],
            |row| row.get(0),
        )?;
        if !still_pending {
            return Err(PortcoveError::conflict(
                "pending setup changed before folder handoff",
            ));
        }
        record.state = PendingSetupState::Downloaded;
        record.reason = None;
        // Publication keeps the format earlier releases read; its stage is
        // `artifact-obtained` on read. Format 3 waits for a later stage.
        record.progress = None;
        let json = encoded_download_record(&record)?;
        require_download_record_capacity(&transaction, &record.port_id, &json)?;
        crate::durability::rename_noreplace(payload, &record.path)?;
        crate::durability::sync_publication(
            record
                .path
                .parent()
                .ok_or_else(|| PortcoveError::state("download folder has no parent"))?,
        )?;
        let changed = transaction.execute(
            "UPDATE catalog_downloads SET record_json=?3,phase='downloaded',stage_path=NULL
            WHERE port_id=?1 AND pending_id=?2 AND phase='publication-intent'",
            params![record.port_id, record.id, json],
        )?;
        if changed != 1 {
            return Err(PortcoveError::conflict(
                "pending setup changed during folder handoff",
            ));
        }
        transaction.commit()?;
        drop(stage);
        // Report the stage a reader of the stored record sees.
        stage::map_legacy_stage(&mut record);
        Ok(record)
    }

    fn mark_catalog_download_attention(
        &self,
        port_id: &str,
        activity_id: &str,
        reason: &str,
    ) -> Result<()> {
        if let Some(mut stored) = stored_downloads_from(&self.library.connection()?)?
            .into_iter()
            .find(|stored| stored.record.port_id == port_id && stored.activity_id == activity_id)
        {
            // Preserve a publication intent after a failed final DB write/sync.
            // Recovery can then prove the handoff through its exact receipt.
            stored.record.state = PendingSetupState::AttentionRequired;
            stored.record.reason = Some(reason.chars().take(2048).collect());
            let phase = if stored.phase == "publication-intent" {
                "publication-intent"
            } else {
                "attention-required"
            };
            self.update_catalog_download_diagnostic(&stored.record, phase)?;
        }
        Ok(())
    }

    fn publication_receipt_matches(&self, stored: &StoredDownload) -> Result<bool> {
        self.require_download_destination(&stored.record.path)?;
        let path = stored.record.path.join(RECEIPT_NAME);
        refuse_symlink_ancestors(&path)?;
        let bytes = match crate::path::read_bounded_regular(&path, 4096) {
            Ok(bytes) => bytes,
            Err(_) => return Ok(false),
        };
        Ok(receipt_bytes_match(stored, &bytes))
    }

    /// Whether the published folder still holds this attempt's receipt. Only
    /// a missing, non-file, oversized, unreadable-as-a-receipt or different
    /// receipt is `false`; a failure to read an existing receipt is returned
    /// so the caller can retry instead of treating it as changed.
    fn publication_receipt_still_matches(&self, stored: &StoredDownload) -> Result<bool> {
        self.require_download_destination(&stored.record.path)?;
        let path = stored.record.path.join(RECEIPT_NAME);
        refuse_symlink_ancestors(&path)?;
        match stage::retained_metadata(&path) {
            Ok(metadata) if metadata.is_file() && metadata.len() <= 4096 => {}
            Ok(_) => return Ok(false),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        }
        let bytes = match crate::path::read_bounded_regular(&path, 4096) {
            Ok(bytes) => bytes,
            // The bounded reader refuses a non-file or grown receipt.
            Err(error) if error.code == crate::ErrorCode::Verification => return Ok(false),
            Err(error) => return Err(error),
        };
        Ok(receipt_bytes_match(stored, &bytes))
    }

    pub(super) fn recover_catalog_downloads(&self) -> Result<()> {
        for mut stored in stored_downloads_from(&self.library.connection()?)? {
            if !matches!(stored.phase.as_str(), "preparing" | "publication-intent") {
                continue;
            }
            let _activity = match self.library.try_lock_activity(&stored.activity_id) {
                Ok(lock) => lock,
                Err(error) if error.code == crate::ErrorCode::Conflict => continue,
                Err(error) => return Err(error),
            };
            let _port = match self
                .library
                .try_lock_port(&stored.record.port_id, "recover-catalog-download")
            {
                Ok(lock) => lock,
                Err(error) if error.code == crate::ErrorCode::Conflict => continue,
                Err(error) => return Err(error),
            };
            // The inventory was read before the locks. Another process may have
            // completed or forgotten this attempt in between; never overwrite
            // that newer result using the earlier recovery observation.
            let Some(current) = stored_downloads_from(&self.library.connection()?)?
                .into_iter()
                .find(|current| {
                    current.record.port_id == stored.record.port_id
                        && current.record.id == stored.record.id
                })
            else {
                continue;
            };
            stored = current;
            if !matches!(stored.phase.as_str(), "preparing" | "publication-intent") {
                continue;
            }
            if stored.phase == "publication-intent"
                && self.publication_receipt_matches(&stored).unwrap_or(false)
            {
                stored.record.state = PendingSetupState::Downloaded;
                stored.record.reason = None;
                self.update_catalog_download(&stored.record, "downloaded", true)?;
            } else {
                stored.record.state = PendingSetupState::AttentionRequired;
                stored.record.reason = Some(match &stored.stage_path {
                    Some(path) => format!("Download was interrupted before a proven folder handoff. Any private preparation at {} has been preserved; inspect it or forget this setup before retrying.", path.display()),
                    None => "Download was interrupted before a proven folder handoff; inspect its destination before retrying.".into(),
                });
                self.update_catalog_download_diagnostic(&stored.record, "attention-required")?;
            }
        }
        Ok(())
    }

    pub fn forget_pending_setup(&self, port_id: &str, pending_id: &str) -> Result<()> {
        let _lock = self
            .library
            .try_lock_port(port_id, "forget-pending-setup")?;
        let stored = stored_downloads_from(&self.library.connection()?)?
            .into_iter()
            .find(|stored| stored.record.port_id == port_id && stored.record.id == pending_id)
            .ok_or_else(|| PortcoveError::conflict("pending setup changed or no longer exists"))?;
        let _activity = self.library.try_lock_activity(&stored.activity_id)?;
        let changed = self.library.connection()?.execute(
            "DELETE FROM catalog_downloads WHERE port_id=?1 AND pending_id=?2 AND record_json=?3",
            params![port_id, pending_id, stored.record_json],
        )?;
        if changed != 1 {
            return Err(PortcoveError::conflict(
                "pending setup changed after review",
            ));
        }
        // The destination and any retained private staging are deliberately not
        // traversed or deleted by this bookkeeping operation.
        self.retry_personal_aliases_after_operation(Some(port_id));
        Ok(())
    }

    pub fn pending_setup_folder(&self, port_id: &str, pending_id: &str) -> Result<PathBuf> {
        let stored = stored_downloads_from(&self.library.connection()?)?
            .into_iter()
            .find(|stored| stored.record.port_id == port_id && stored.record.id == pending_id)
            .ok_or_else(|| PortcoveError::conflict("pending setup changed or no longer exists"))?;
        self.require_download_destination(&stored.record.path)?;
        if stored.record.state != PendingSetupState::Downloaded
            && !self.publication_receipt_matches(&stored)?
        {
            return Err(PortcoveError::state(
                "this attempt has no proven published setup folder",
            ));
        }
        if !stored.record.path.is_dir()
            || fs::canonicalize(&stored.record.path)? != stored.record.path
        {
            return Err(PortcoveError::conflict(
                "downloaded setup folder is missing or redirected",
            ));
        }
        Ok(stored.record.path)
    }

    /// Read-only browser handoff from the exact saved setup and its retained guide.
    pub fn pending_setup_resource(
        &self,
        port_id: &str,
        pending_id: &str,
        url: &str,
    ) -> Result<String> {
        let (record, _) = self
            .pending_setup_registration(port_id)?
            .filter(|(record, _)| record.id == pending_id)
            .ok_or_else(|| PortcoveError::conflict("pending setup changed or no longer exists"))?;
        let listing = &record.listing;
        let retains_guide = [
            listing.setup_url.as_deref(),
            listing
                .manual_setup
                .as_ref()
                .and_then(|guide| guide.help_url.as_deref()),
        ]
        .contains(&Some(url));
        let retains_release = url == record.artifact.release_url
            && CatalogDownloadRepository::parse(
                listing
                    .release_url
                    .as_deref()
                    .unwrap_or(&listing.project_url),
            )
            .ok()
            .and_then(|repository| repository.release_notes_url(&record.artifact.release_tag))
            .is_some_and(|expected| expected == url);
        if url.len() <= 4096
            && url.trim() == url
            && !url.chars().any(char::is_control)
            && (retains_guide || retains_release)
            && reqwest::Url::parse(url).is_ok_and(|parsed| {
                parsed.scheme() == "https"
                    && parsed.host_str().is_some()
                    && parsed.username().is_empty()
                    && parsed.password().is_none()
            })
        {
            return Ok(url.to_owned());
        }
        Err(PortcoveError::usage(
            "This link does not belong to the saved setup.",
        ))
    }
}

fn receipt_bytes_match(stored: &StoredDownload, bytes: &[u8]) -> bool {
    serde_json::from_slice::<PublicationReceipt>(bytes).is_ok_and(|receipt| {
        receipt
            == PublicationReceipt {
                format_version: 1,
                pending_id: stored.record.id.clone(),
                port_id: stored.record.port_id.clone(),
                preview_sha256: stored.preview_sha256.clone(),
                archive_sha256: stored.record.archive_sha256.clone(),
            }
    })
}
