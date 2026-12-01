use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use directories::ProjectDirs;
use rusqlite::{
    Connection, OptionalExtension, TransactionBehavior, limits::Limit, params, params_from_iter,
};
use sha2::{Digest, Sha256};

use crate::{
    ActivityOperation, ActivityRecord, ActivityStatus, ActivityTargetKind, ArtifactIdentity,
    Catalog, ExternalRuntimeRecord, InstallRecord, LaunchOwnerKind, LaunchSessionOutcome,
    LaunchSessionPhase, LaunchSessionRecord, PortStatus, PortcoveError, ReleaseChannel, Result,
    SourceRecord, StorageSummary, UpdateCheck, UpdatePolicy, UpdateSnapshot,
    authorization::{AuthorizationStore, DestructiveAuthorization},
    database,
};

/// The files recognized during a read-only library selection check.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySelectionContents {
    EmptyDirectory,
    ExistingDatabase,
    RecoveryRecords,
    NewDefaultDirectory,
}

/// Read-only evidence about a candidate. Compatibility is checked when it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySelectionTarget {
    pub root: PathBuf,
    pub contents: LibrarySelectionContents,
    pub relocated_to: Option<PathBuf>,
}

struct StoredSourceRow {
    profile_id: String,
    path: String,
    sha256: String,
    size: u64,
    storage_sha256: String,
    storage_size: u64,
    updated_at: i64,
    observed_identity_json: Option<String>,
}

/// One SQLite observation, including the exact retained authority bytes. This
/// ephemeral binding is not an authorization or proof of files at either path.
pub(crate) struct ExternalRuntimeRelinkState {
    pub record: ExternalRuntimeRecord,
    pub catalog: Catalog,
    pub row_sha256: String,
}

/// Distinct from both a raw legacy catalog and the managed InstalledContract.
/// Historic clients must refuse this launch-intent authority instead of guessing
/// a package contract from missing operational fields.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RetainedUserSelectedListing {
    format: String,
    format_version: u32,
    listing: crate::PortListing,
}

// Retained registrations can include the escaped catalog and a separate record.
pub(crate) const MAX_RETAINED_REGISTRATION_BYTES: u64 = 32 * 1024 * 1024;
const USER_SELECTED_LISTING_FORMAT: &str = "portcove-user-selected-listing";

fn external_runtime_row_sha256(port_id: &str, record: &str, catalog: &str) -> Result<String> {
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(&(
        "portcove-external-runtime-row-v1",
        port_id,
        record,
        catalog,
    ))?)))
}

/// Old external readers expect a raw CatalogDocument and must refuse retained
/// semantics they cannot preserve. Reuse the existing strict retained-contract
/// envelope for opt-in selectors; legacy registrations keep their original shape.
fn encode_external_catalog(catalog: &Catalog, port_id: &str) -> Result<String> {
    if catalog.is_user_selected_listing(port_id) {
        let mut listing = catalog.listing(port_id)?.clone();
        // The first-listed date is directory-level recency, not part of what a retained
        // selection must preserve. Keeping it would put a field that earlier strict readers
        // do not know inside an envelope version they still accept.
        listing.listed_at = None;
        // Funding links are directory descriptions for the same reason; the current
        // directory supplies them again while it lists the project.
        listing.funding_urls = None;
        // Implementation explanations are directory-only too. Keep earlier strict
        // retained-listing readers compatible without changing their launch contract.
        listing.implementation = None;
        crate::catalog::listings::strip_directory_only_retained_fields(&mut listing);
        return Ok(serde_json::to_string(&RetainedUserSelectedListing {
            format: USER_SELECTED_LISTING_FORMAT.into(),
            format_version: if listing.collection_covers.is_some() {
                4
            } else if listing.compatibility.is_some() {
                3
            } else if listing
                .manual_setup
                .as_ref()
                .is_some_and(|guide| !guide.references.is_empty())
            {
                2
            } else {
                1
            },
            listing,
        })?);
    }
    let port = catalog.port(port_id)?;
    if port.release.user_prepared.values().any(|runtime| {
        runtime.trust == crate::ExternalRuntimeTrust::UserSelected
            || !runtime.required_mutable_files.is_empty()
            || runtime.shared_preferences.is_some()
            || runtime.source_directory_environment
    }) {
        return Ok(serde_json::to_string(
            &crate::installed_contract::InstalledContract::capture(catalog, port_id)?,
        )?);
    }
    let mut document = crate::installed_contract::legacy_retained_document(catalog, port_id, None);
    if let Some(port) = document.ports.iter_mut().find(|port| port.id == port_id)
        && port
            .game_settings
            .as_ref()
            .is_some_and(crate::GameSettingsContract::package_only)
    {
        port.game_settings = None;
    }
    Ok(serde_json::to_string(&document)?)
}

fn decode_external_catalog(content: &str, port_id: &str) -> Result<Catalog> {
    let _: crate::definition_entry::strict_json::UniqueValue = serde_json::from_str(content)?;
    let value: serde_json::Value = serde_json::from_str(content)?;
    if value.get("format").and_then(serde_json::Value::as_str) == Some(USER_SELECTED_LISTING_FORMAT)
    {
        let retained: RetainedUserSelectedListing = serde_json::from_value(value)?;
        let has_references = retained
            .listing
            .manual_setup
            .as_ref()
            .is_some_and(|guide| !guide.references.is_empty());
        if !matches!(retained.format_version, 1..=4)
            || (retained.format_version == 4 && retained.listing.collection_covers.is_none())
            || (retained.format_version < 4 && retained.listing.collection_covers.is_some())
            || (retained.format_version == 3 && retained.listing.compatibility.is_none())
            || (retained.format_version < 3 && retained.listing.compatibility.is_some())
            || (retained.format_version == 1 && has_references)
            || retained
                .listing
                .media
                .iter()
                .any(crate::CatalogMediaAsset::is_directory_only)
            || crate::catalog::listings::has_verified_source_editions(&retained.listing)
            || !retained.listing.mod_portals.is_empty()
            || retained.listing.official_setup_id.is_some()
            || crate::catalog::listings::has_observed_project_cover(&retained.listing)
            || retained.listing.id != port_id
        {
            return Err(PortcoveError::verification(
                "retained listing version or port identity is not supported",
            ));
        }
        return Catalog::for_user_selected_listing(retained.listing);
    }
    if value.get("format").is_some() {
        // Never fall back to a raw catalog after an envelope decoding failure.
        // deny_unknown_fields also refuses a mixed envelope/catalog shape.
        let retained: crate::installed_contract::InstalledContract = serde_json::from_value(value)?;
        return retained.catalog(port_id);
    }
    Catalog::from_json(content)
}

fn check_external_preferences_binding(
    record: &ExternalRuntimeRecord,
    catalog: &Catalog,
) -> Result<()> {
    if catalog.is_user_selected_listing(&record.port_id) {
        if record.retained_definition.is_some() {
            return Err(PortcoveError::verification(
                "user-selected listing cannot adopt managed definition authority",
            ));
        }
        return crate::external_runtime::check_user_selected_identity(record);
    }
    if let Some(spec) = catalog
        .port(&record.port_id)?
        .release
        .user_prepared
        .get(&record.platform)
    {
        if (spec.trust == crate::ExternalRuntimeTrust::UserSelected)
            != record.user_selected.is_some()
        {
            return Err(PortcoveError::verification(
                "external runtime trust differs from its retained contract",
            ));
        }
        crate::external_runtime::shared_preferences::check_binding(record, spec)?;
    } else if record.shared_preferences.is_some() {
        return Err(PortcoveError::verification(
            "shared consent has no retained runtime contract",
        ));
    }
    Ok(())
}

impl StoredSourceRow {
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            profile_id: row.get(0)?,
            path: row.get(1)?,
            sha256: row.get(2)?,
            size: row.get(3)?,
            storage_sha256: row.get(4)?,
            storage_size: row.get(5)?,
            updated_at: row.get(6)?,
            observed_identity_json: row.get(7)?,
        })
    }

    fn into_record(self) -> Result<SourceRecord> {
        let observed_identity = self
            .observed_identity_json
            .map(|json| serde_json::from_str::<crate::ObservedSourceIdentity>(&json))
            .transpose()
            .map_err(|error| {
                PortcoveError::state("stored observed source identity is invalid")
                    .detail("profile_id", &self.profile_id)
                    .detail("cause", error.to_string())
            })?;
        let record = SourceRecord {
            profile_id: self.profile_id,
            path: PathBuf::from(self.path),
            sha256: self.sha256,
            size: self.size,
            storage_sha256: self.storage_sha256,
            storage_size: self.storage_size,
            updated_at: self.updated_at,
            observed_identity,
        };
        if let Some(identity) = &record.observed_identity {
            identity.validate_for_record(&record)?;
        }
        Ok(record)
    }
}

struct StoredInstallRow {
    id: String,
    port_id: String,
    version: String,
    path: String,
    channel: String,
    installed_at: i64,
    verified: i64,
    staged: i64,
    artifact_name: String,
    artifact_sha256: String,
    artifact_size: u64,
    manifest_sha256: String,
    selected_executable: String,
    runtime_json: Option<String>,
}

impl StoredInstallRow {
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            port_id: row.get(1)?,
            version: row.get(2)?,
            path: row.get(3)?,
            channel: row.get(4)?,
            installed_at: row.get(5)?,
            verified: row.get(6)?,
            staged: row.get(7)?,
            artifact_name: row.get(8)?,
            artifact_sha256: row.get(9)?,
            artifact_size: row.get(10)?,
            manifest_sha256: row.get(11)?,
            selected_executable: row.get(12)?,
            runtime_json: row.get(13)?,
        })
    }

    fn into_record(self) -> Result<InstallRecord> {
        Ok(InstallRecord {
            id: self.id,
            port_id: self.port_id,
            version: self.version,
            path: PathBuf::from(self.path),
            channel: self.channel.parse()?,
            installed_at: self.installed_at,
            verified: self.verified != 0,
            staged: self.staged != 0,
            artifact: ArtifactIdentity {
                asset_name: self.artifact_name,
                sha256: self.artifact_sha256,
                size: self.artifact_size,
            },
            manifest_sha256: self.manifest_sha256,
            selected_executable: PathBuf::from(self.selected_executable),
            runtime: self
                .runtime_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
    authorizations: AuthorizationStore,
    pub(crate) artwork_catalog:
        std::sync::Arc<std::sync::Mutex<Option<crate::catalog_store::ArtworkCatalogCache>>>,
    pub(crate) github_mod_backoff: crate::provider_http::ProviderBackoff,
    pub(crate) quaddicted_backoff: crate::provider_http::ProviderBackoff,
    pub(crate) moddb_backoff: crate::provider_http::ProviderBackoff,
    pub(crate) jakmods: crate::jakmods::JakModsProviderState,
    pub(crate) thunderstore_listings: crate::thunderstore::ListingSnapshots,
    _lease: std::sync::Arc<crate::library_access::LibraryLease>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LockMode {
    /// Probes and non-port locks refuse at once on any contention.
    Exclusive,
    /// Port writers wait briefly for read-only views before refusing.
    ExclusiveYieldingToReaders,
    Shared,
}

/// Longest a writer waits for read-only views that hold a port lock. A single
/// settings view holds its shared lock across status, retained-catalog and
/// critical-file verification reads, which took several seconds on the hosted
/// Windows debug build while capability reads ran 12-16 s (#4879); two seconds
/// refused uninstall as busy. Player writers show progress while they wait, so
/// waiting is preferred to refusal, and the wait stays bounded.
#[cfg(not(test))]
const READER_YIELD_BUDGET: std::time::Duration = std::time::Duration::from_secs(30);
/// Unit tests exercise the same waiting and refusal paths on a short budget.
#[cfg(test)]
const READER_YIELD_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);

/// Port writers in this process currently waiting for read-only views, by lock
/// file. New shared readers in this process hold off while one waits, so a
/// stream of overlapping reads cannot keep a player action refused as busy.
/// Readers in other processes are not ordered; they still drain or refuse as
/// before. Every wait remains bounded by [`READER_YIELD_BUDGET`].
static WAITING_PORT_WRITERS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<PathBuf, usize>>,
> = std::sync::LazyLock::new(Default::default);

fn waiting_port_writers()
-> std::sync::MutexGuard<'static, std::collections::HashMap<PathBuf, usize>> {
    // The map holds only counters, so a panicked holder leaves nothing to repair.
    WAITING_PORT_WRITERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Registers one waiting writer until dropped.
struct WaitingPortWriter(PathBuf);

impl WaitingPortWriter {
    fn register(path: PathBuf) -> Self {
        *waiting_port_writers().entry(path.clone()).or_default() += 1;
        Self(path)
    }
}

impl Drop for WaitingPortWriter {
    fn drop(&mut self) {
        let mut waiting = waiting_port_writers();
        if let Some(count) = waiting.get_mut(&self.0) {
            *count -= 1;
            if *count == 0 {
                waiting.remove(&self.0);
            }
        }
    }
}

fn port_writer_waiting(path: &Path) -> bool {
    waiting_port_writers().contains_key(path)
}

#[derive(Debug)]
pub struct PortOperationGuard {
    file: File,
}

/// Exclusive current-library proof retained by the host across its final
/// application-update checks and native replacement operation.
#[derive(Debug)]
pub struct ApplicationUpdateQuiescenceGuard {
    root: PathBuf,
    _lease: crate::library_access::LibraryLease,
}

/// Connection-scoped observer for durable writes committed by another Portcove client.
///
/// SQLite's `data_version` is meaningful only when successive values come from
/// this same connection. Replacing the observer establishes a new baseline.
pub struct LibraryChangeObserver {
    connection: Connection,
    observed_version: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct StatusReadMetrics {
    pub sqlite_query_count: usize,
    pub settings_row_count: usize,
    pub install_row_count: usize,
    pub external_runtime_row_count: usize,
    pub launch_history_row_count: usize,
    pub update_snapshot_row_count: usize,
}

impl StatusReadMetrics {
    fn record_query(&mut self) {
        self.sqlite_query_count += 1;
    }
}

const PREFERRED_STATUS_PORTS_PER_QUERY: usize = 4_000;

fn sql_placeholders(count: usize) -> String {
    std::iter::repeat_n("?", count)
        .collect::<Vec<_>>()
        .join(", ")
}

fn status_ports_per_query(connection: &Connection) -> Result<usize> {
    let variable_limit = usize::try_from(connection.limit(Limit::SQLITE_LIMIT_VARIABLE_NUMBER)?)
        .map_err(|_| PortcoveError::state("SQLite reported an invalid variable limit"))?;
    Ok((variable_limit / 3).clamp(1, PREFERRED_STATUS_PORTS_PER_QUERY))
}

impl Drop for PortOperationGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

impl ApplicationUpdateQuiescenceGuard {
    /// Acquires the current library's exclusive lifetime lease and rejects
    /// unfinished durable work. This proves library quiescence only; it grants
    /// no candidate, installation, ownership, permission, or replacement authority.
    pub fn acquire(root: &Path) -> Result<Self> {
        let root = Library::validate_selection_target(root)?;
        require_current_application_update_library(&root)?;
        let lease = crate::library_access::LibraryLease::with_access(
            &root,
            crate::library_access::LibraryAccess::Exclusive,
        )?;
        let locked_root = Library::validate_selection_target(&root)?;
        if locked_root != root {
            return Err(PortcoveError::conflict(
                "the current library identity changed before application-update admission",
            )
            .detail("expected_library_root", root.display().to_string())
            .detail("actual_library_root", locked_root.display().to_string())
            .detail("application_update_held", "true"));
        }
        require_current_application_update_library(&root)?;
        require_application_update_idle(&root)?;
        Ok(Self {
            root,
            _lease: lease,
        })
    }

    /// Returns the canonical library root protected for this guard's lifetime.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl LibraryChangeObserver {
    pub fn changed(&mut self) -> Result<bool> {
        let current = data_version(&self.connection)?;
        let changed = current != self.observed_version;
        self.observed_version = current;
        Ok(changed)
    }
}

pub(crate) fn data_version(connection: &Connection) -> Result<i64> {
    Ok(connection.query_row("PRAGMA data_version", [], |row| row.get(0))?)
}

fn require_application_update_idle(root: &Path) -> Result<()> {
    let connection = database::connect(root)?;
    let active_launch: Option<(String, String, String)> = connection
        .query_row(
            "SELECT id, port_id, phase FROM launch_sessions
             WHERE outcome IS NULL ORDER BY started_at, id LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    if let Some((id, port_id, phase)) = active_launch {
        return Err(PortcoveError::conflict(
            "an unfinished game launch requires recovery before applying an application update",
        )
        .detail("library_root", root.display().to_string())
        .detail("launch_session_id", id)
        .detail("port_id", port_id)
        .detail("launch_phase", phase)
        .detail("application_update_held", "true"));
    }
    let running_activity: Option<(String, String, Option<String>)> = connection
        .query_row(
            "SELECT id, operation, target_id FROM activity_history
             WHERE status='running' ORDER BY started_at, id LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    if let Some((id, activity_operation, target_id)) = running_activity {
        let mut error = PortcoveError::conflict(
            "an unfinished Portcove operation requires recovery before applying an application update",
        )
        .detail("library_root", root.display().to_string())
        .detail("activity_id", id)
        .detail("activity_operation", activity_operation)
        .detail("application_update_held", "true");
        if let Some(target_id) = target_id {
            error = error.detail("activity_target_id", target_id);
        }
        return Err(error);
    }
    Ok(())
}

fn require_current_application_update_library(root: &Path) -> Result<()> {
    if let Some(destination) = crate::library_authority::open_target(root)? {
        return Err(PortcoveError::conflict(
            "the selected library has relocated; reopen its current destination before applying an application update",
        )
        .detail("library_root", root.display().to_string())
        .detail("library_destination", destination.display().to_string())
        .detail("application_update_held", "true"));
    }
    if database::requires_migration(root)? {
        return Err(PortcoveError::conflict(
            "the current library requires recovery or migration before applying an application update",
        )
        .detail("library_root", root.display().to_string())
        .detail("application_update_held", "true"));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub(crate) struct HttpCacheEntry {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub body: String,
    /// Unix seconds when the provider last confirmed this response.
    pub updated_at: i64,
}

// Account for the actual response and its key/index/validator metadata instead
// of evicting small responses at a catalog-size-derived row count. The fixed
// per-row reserve bounds empty/tiny records and leaves conservative SQLite
// overhead headroom; this is a charged-record budget, not a whole database cap.
const HTTP_CACHE_MAX_RECORD_BYTES: u64 = 64 * 1024 * 1024;
const HTTP_CACHE_RECORD_RESERVE_BYTES: u64 = 4096;
const HTTP_CACHE_MAX_AGE_SECONDS: i64 = 7 * 24 * 60 * 60;
const HTTP_CACHE_RECORD_BYTES_SQL: &str = "length(CAST(body AS BLOB)) + 2 * length(CAST(url AS BLOB)) + COALESCE(length(CAST(etag AS BLOB)), 0) + COALESCE(length(CAST(last_modified AS BLOB)), 0) + ?1";

/// Keys of saved walk progress (such as a GitLab release-history walk) kept
/// in the conditional-request table. They are tiny, are removed when their
/// walk finishes, and are not responses: response traffic never evicts them,
/// so a long walk's continuation does not depend on the 64 MiB response
/// budget. Age pruning still removes abandoned progress after seven days, and
/// at most [`CONTINUATION_MAX_ROWS`] (newest first) are kept.
pub(crate) const CONTINUATION_KEY_PREFIX: &str = "portcove-continuation:";
const CONTINUATION_MAX_ROWS: i64 = 1024;
const NOT_CONTINUATION_SQL: &str = "substr(url, 1, 22) <> 'portcove-continuation:'";

fn prune_http_cache(connection: &Connection) -> Result<()> {
    prune_http_cache_with_limits(
        connection,
        HTTP_CACHE_MAX_RECORD_BYTES,
        HTTP_CACHE_MAX_AGE_SECONDS,
    )
}

fn prune_http_cache_with_limits(
    connection: &Connection,
    max_record_bytes: u64,
    max_age_seconds: i64,
) -> Result<()> {
    connection.execute(
        "DELETE FROM github_http_cache WHERE updated_at < unixepoch() - ?1",
        [max_age_seconds],
    )?;
    connection.execute(
        &format!(
            "DELETE FROM github_http_cache WHERE NOT ({NOT_CONTINUATION_SQL}) AND rowid NOT IN (
                SELECT rowid FROM github_http_cache WHERE NOT ({NOT_CONTINUATION_SQL})
                ORDER BY updated_at DESC, rowid DESC LIMIT ?1
            )"
        ),
        [CONTINUATION_MAX_ROWS],
    )?;
    let retained_bytes: u64 = connection.query_row(
        &format!(
            "SELECT COALESCE(SUM({HTTP_CACHE_RECORD_BYTES_SQL}), 0) FROM github_http_cache WHERE {NOT_CONTINUATION_SQL}"
        ),
        [HTTP_CACHE_RECORD_RESERVE_BYTES],
        |row| row.get(0),
    )?;
    if retained_bytes <= max_record_bytes {
        return Ok(());
    }
    // A single uncacheable response must not evict smaller useful responses.
    connection.execute(
        &format!(
            "DELETE FROM github_http_cache WHERE {NOT_CONTINUATION_SQL} AND {HTTP_CACHE_RECORD_BYTES_SQL} > ?2"
        ),
        params![HTTP_CACHE_RECORD_RESERVE_BYTES, max_record_bytes],
    )?;
    connection.execute(
        &format!(
            "DELETE FROM github_http_cache WHERE rowid IN (
            SELECT rowid FROM (
                SELECT rowid, SUM({HTTP_CACHE_RECORD_BYTES_SQL}) OVER (
                    ORDER BY updated_at DESC, rowid DESC ROWS UNBOUNDED PRECEDING
                ) AS retained_bytes FROM github_http_cache WHERE {NOT_CONTINUATION_SQL}
            ) WHERE retained_bytes > ?2
        )"
        ),
        params![HTTP_CACHE_RECORD_RESERVE_BYTES, max_record_bytes],
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutputRootRecord {
    pub path: PathBuf,
    pub port_id: String,
    pub marker_id: String,
    pub volume_identity: String,
}

fn validate_source_inbox_profile_id(profile_id: &str) -> Result<()> {
    let (relative, key) =
        crate::archive::validate_relative_path(profile_id, true).map_err(|_| {
            PortcoveError::usage("Source Inbox profile IDs must be portable path components")
                .detail("profile_id", profile_id)
        })?;
    if relative.components().count() != 1
        || key != profile_id
        || profile_id.starts_with('-')
        || profile_id.ends_with('-')
        || profile_id.contains("--")
        || !profile_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(PortcoveError::usage(
            "Source Inbox profile IDs must be portable path components",
        )
        .detail("profile_id", profile_id));
    }
    Ok(())
}

impl Library {
    /// Validate a user-selected library directory without initializing it.
    /// Empty directories and recognizable Portcove roots are accepted; unrelated
    /// nonempty directories are left untouched.
    pub fn validate_selection_target(root: &Path) -> Result<PathBuf> {
        Ok(Self::inspect_selection_target(root)?.root)
    }

    /// Read the same bounded directory evidence used by validation, without
    /// opening or initializing a library.
    pub fn inspect_selection_target(root: &Path) -> Result<LibrarySelectionTarget> {
        crate::path::unicode(root, "library root")?;
        if !root.is_absolute() {
            return Err(PortcoveError::usage("library root must be absolute"));
        }
        crate::path::refuse_symlink_ancestors(root)?;
        let metadata = fs::symlink_metadata(root).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                PortcoveError::not_found("selected library directory does not exist")
                    .detail("library_root", root.display().to_string())
            } else {
                error.into()
            }
        })?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(
                PortcoveError::usage("selected library path must be a real directory")
                    .detail("library_root", root.display().to_string()),
            );
        }
        let canonical = fs::canonicalize(root)?;
        if canonical.parent().is_none() {
            return Err(PortcoveError::conflict(
                "a filesystem root cannot be used as the Portcove library",
            ));
        }
        let mut entries = fs::read_dir(&canonical)?;
        let nonempty = entries.next().transpose()?.is_some();
        let database = canonical.join("portcove.sqlite3");
        let database_recognized = if database.exists() {
            use std::io::Read;
            let metadata = fs::symlink_metadata(&database)?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                false
            } else {
                let mut header = [0_u8; 16];
                fs::File::open(&database)?.read_exact(&mut header).is_ok()
                    && &header == b"SQLite format 3\0"
            }
        } else {
            false
        };
        let recovery_present = [".portcove-authority.json", ".portcove-import.json"]
            .iter()
            .any(|name| canonical.join(name).exists());
        let relocated_to = if recovery_present {
            crate::library_authority::open_target(&canonical)?
        } else {
            None
        };
        if nonempty && !database_recognized && !recovery_present {
            return Err(PortcoveError::conflict(
                "selected directory is nonempty and is not a recognizable Portcove library",
            )
            .detail("library_root", canonical.display().to_string()));
        }
        let contents = if recovery_present {
            LibrarySelectionContents::RecoveryRecords
        } else if database_recognized {
            LibrarySelectionContents::ExistingDatabase
        } else {
            LibrarySelectionContents::EmptyDirectory
        };
        Ok(LibrarySelectionTarget {
            root: canonical,
            contents,
            relocated_to,
        })
    }

    /// After the adapter drops its current state, an exclusive lease proves that
    /// no already-dispatched operation still owns the previous library.
    pub fn confirm_idle_for_switch(root: &Path) -> Result<()> {
        let _lease = crate::library_access::LibraryLease::with_access(
            root,
            crate::library_access::LibraryAccess::Exclusive,
        )?;
        Ok(())
    }

    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        Self::open_with_relocation(root.into(), true)
    }

    /// Open the selected directory without following a relocation discovered
    /// after the player reviewed the target.
    pub fn open_reviewed_selection(root: impl Into<PathBuf>) -> Result<Self> {
        Self::open_with_relocation(root.into(), false)
    }

    fn open_with_relocation(mut root: PathBuf, follow_relocation: bool) -> Result<Self> {
        let target = |root: &Path| -> Result<Option<PathBuf>> {
            let destination = crate::library_authority::open_target(root)?;
            if !follow_relocation && let Some(moved) = &destination {
                return Err(PortcoveError::conflict(
                    "the selected library moved after review; choose its current folder",
                )
                .detail("current_library_root", moved.display().to_string()));
            }
            Ok(destination)
        };
        for _ in 0..8 {
            crate::path::unicode(&root, "library root")?;
            let lease = std::sync::Arc::new(crate::library_access::LibraryLease::acquire(&root)?);
            if let Some(destination) = target(&root)? {
                root = destination;
            } else if database::requires_migration(&root)? {
                // A previously opened client holds a shared lease for its whole
                // lifetime. Do not change the writer protocol beneath it.
                drop(lease);
                let exclusive =
                    std::sync::Arc::new(crate::library_access::LibraryLease::with_access(
                        &root,
                        crate::library_access::LibraryAccess::Exclusive,
                    )?);
                if let Some(destination) = target(&root)? {
                    root = destination;
                } else {
                    drop(Self::initialize(root.clone(), exclusive)?);
                }
                // Reacquire and recheck authority after releasing exclusivity;
                // a completed library move may have won that interval.
            } else {
                return Self::initialize(root, lease);
            }
        }
        Err(PortcoveError::state(
            "library relocation chain is cyclic or too long",
        ))
    }

    pub(crate) fn open_exclusive(root: &Path) -> Result<Self> {
        crate::path::unicode(root, "library root")?;
        let lease = std::sync::Arc::new(crate::library_access::LibraryLease::with_access(
            root,
            crate::library_access::LibraryAccess::Exclusive,
        )?);
        Self::initialize(root.to_path_buf(), lease)
    }

    /// Open an existing initialized library for read-only qualification without migration.
    pub fn open_current_for_observation(root: &Path) -> Result<Self> {
        Self::open_current(root, crate::library_access::LibraryAccess::Shared)
    }

    pub(crate) fn open_current_for_recovery_bundle(root: &Path) -> Result<Self> {
        Self::open_current(root, crate::library_access::LibraryAccess::Exclusive)
    }

    fn open_current(root: &Path, access: crate::library_access::LibraryAccess) -> Result<Self> {
        fn require_current(root: &Path) -> Result<()> {
            if crate::library_authority::authority(root)?.is_some() {
                return Err(PortcoveError::conflict(
                    "finish library relocation or recovery before creating a bundle",
                ));
            }
            crate::import_journal::check_open(root)?;
            if database::requires_migration(root)? {
                return Err(PortcoveError::conflict(
                    "open and update the library before creating a recovery bundle",
                ));
            }
            Ok(())
        }

        crate::path::unicode(root, "recovery source library")?;
        require_current(root)?;
        let lease = std::sync::Arc::new(crate::library_access::LibraryLease::with_access(
            root, access,
        )?);
        require_current(root)?;
        Ok(Self {
            root: root.to_path_buf(),
            authorizations: AuthorizationStore::default(),
            artwork_catalog: Default::default(),
            github_mod_backoff: Default::default(),
            quaddicted_backoff: Default::default(),
            moddb_backoff: Default::default(),
            jakmods: Default::default(),
            thunderstore_listings: Default::default(),
            _lease: lease,
        })
    }

    pub(crate) fn initialize(
        root: PathBuf,
        lease: std::sync::Arc<crate::library_access::LibraryLease>,
    ) -> Result<Self> {
        let root = std::path::absolute(root)?;
        let library = Self {
            root,
            authorizations: AuthorizationStore::default(),
            artwork_catalog: Default::default(),
            github_mod_backoff: Default::default(),
            quaddicted_backoff: Default::default(),
            moddb_backoff: Default::default(),
            jakmods: Default::default(),
            thunderstore_listings: Default::default(),
            _lease: lease,
        };
        library.create_layout()?;
        library.migrate()?;
        Ok(library)
    }

    pub fn open_default() -> Result<Self> {
        Self::open(Self::default_root()?)
    }

    pub fn default_root() -> Result<PathBuf> {
        let project = ProjectDirs::from("io.github", "Portcove", "Portcove").ok_or_else(|| {
            PortcoveError::state("could not determine the default Portcove data directory")
        })?;
        Ok(project.data_local_dir().join("library"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Preflights the durable idle conditions required before the desktop
    /// installs an explicit application update. This read alone proves nothing
    /// lasting: the desktop then closes its own library, releases its shared
    /// lease and acquires [`ApplicationUpdateQuiescenceGuard`], which repeats
    /// this check under the exclusive library lease held across the install.
    pub fn require_application_update_idle(&self) -> Result<()> {
        require_current_application_update_library(&self.root)?;
        require_application_update_idle(&self.root)
    }

    pub(crate) fn issue_authorization(
        &self,
        action: &str,
        target: &str,
        fingerprint: &str,
    ) -> Result<DestructiveAuthorization> {
        self.authorizations.issue(action, target, fingerprint)
    }
    pub(crate) fn consume_authorization(
        &self,
        token: &str,
        action: &str,
        target: &str,
        fingerprint: &str,
    ) -> Result<()> {
        self.authorizations
            .consume(token, action, target, fingerprint)
    }
    pub(crate) fn consume_authorization_with_state(
        &self,
        token: &str,
        action: &str,
        target: &str,
        current_fingerprint: impl FnOnce() -> Result<String>,
    ) -> Result<()> {
        self.authorizations
            .consume_with_state(token, action, target, current_fingerprint)
    }

    pub fn storage_summary(&self) -> Result<StorageSummary> {
        Ok(StorageSummary {
            library_root: self.root.clone(),
            volume_total_bytes: fs4::total_space(&self.root)?,
            volume_available_bytes: fs4::available_space(&self.root)?,
        })
    }
    pub fn versions_dir(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn staging_dir(&self) -> PathBuf {
        self.root.join("staging")
    }
    pub fn downloads_dir(&self) -> PathBuf {
        self.root.join("downloads")
    }
    pub fn source_inbox_dir(&self) -> PathBuf {
        self.root.join("source-inbox")
    }
    pub fn source_inbox_profile_dir(&self, profile_id: &str) -> Result<PathBuf> {
        validate_source_inbox_profile_id(profile_id)?;
        let root = self.source_inbox_dir();
        crate::path::refuse_symlink_ancestors(&root)?;
        let root_metadata = fs::symlink_metadata(&root)?;
        if !root_metadata.is_dir() || root_metadata.file_type().is_symlink() {
            return Err(PortcoveError::conflict(
                "the Source Inbox root must be a real directory",
            ));
        }
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if name.eq_ignore_ascii_case(profile_id) && name != profile_id {
                return Err(PortcoveError::conflict(
                    "the Source Inbox contains a case-alias for this profile",
                )
                .detail("profile_id", profile_id)
                .detail("conflicting_name", name));
            }
        }
        let profile = root.join(profile_id);
        crate::path::refuse_symlink_ancestors(&profile)?;
        if let Ok(metadata) = fs::symlink_metadata(&profile)
            && (!metadata.is_dir() || metadata.file_type().is_symlink())
        {
            return Err(PortcoveError::conflict(
                "the profile Source Inbox path must be a real directory",
            )
            .detail("profile_id", profile_id));
        }
        Ok(profile)
    }
    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }
    pub fn toolchains_dir(&self) -> PathBuf {
        self.root.join("toolchains")
    }
    pub(crate) fn runtime_sources_dir(&self) -> PathBuf {
        self.root.join("runtime-sources")
    }
    pub fn user_dir(&self, port_id: &str) -> PathBuf {
        self.root.join("user").join(port_id)
    }

    /// Prepare only the validated port directory. Never follow links or recreate
    /// a missing library parent, and never replace existing private state.
    pub(crate) fn prepare_user_directory(
        &self,
        port_id: &str,
        checkpoint: &dyn Fn() -> Result<()>,
    ) -> Result<PathBuf> {
        if !matches!(
            Path::new(port_id).components().next(),
            Some(std::path::Component::Normal(_))
        ) || Path::new(port_id).components().count() != 1
        {
            return Err(PortcoveError::usage(
                "private user-data port ID must be one path component",
            ));
        }
        let directory = self.user_dir(port_id);
        crate::path::unicode(&directory, "private user data")?;
        let check = |allow_missing: bool| -> Result<()> {
            for ancestor in directory.ancestors() {
                match fs::symlink_metadata(ancestor) {
                    Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
                    Err(error)
                        if allow_missing
                            && error.kind() == std::io::ErrorKind::NotFound
                            && ancestor == directory => {}
                    Err(error) => return Err(error.into()),
                    _ => {
                        return Err(PortcoveError::conflict(
                            "private user-data ancestry is not a real directory",
                        ));
                    }
                }
            }
            Ok(())
        };
        checkpoint()?;
        check(true)?;
        match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        checkpoint()?;
        check(false)?;
        Ok(directory)
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub(crate) fn recovery_dir(&self) -> PathBuf {
        self.root.join("recovery")
    }
    pub(crate) fn locks_dir(&self) -> PathBuf {
        self.root.join("locks")
    }

    pub fn try_lock_port(&self, port_id: &str, operation: &str) -> Result<PortOperationGuard> {
        self.lock_port(port_id, operation, None, None)
    }

    /// Hold a shared port lock while a read-only view reads durable state. It
    /// blocks writers for the read, admits other readers, and never replaces
    /// the owner record, so a writer arriving meanwhile waits briefly instead
    /// of refusing a player action.
    pub fn try_read_lock_port(&self, port_id: &str, operation: &str) -> Result<PortOperationGuard> {
        let key = hex::encode(Sha256::digest(port_id.as_bytes()));
        let file = self
            .acquire_lock_mode(&key, port_id, operation, LockMode::Shared)
            .map_err(|error| error.detail("port_id", port_id))?;
        self.require_port_unowned_by_recovery_or_launch(port_id, operation, None, None)?;
        Ok(PortOperationGuard { file })
    }

    /// Hold the port lock while an inventory classifies private paths. The
    /// lock file may be created so a new writer cannot race this scan, but its
    /// owner payload is never replaced. `None` means another operation owns it.
    pub(crate) fn try_probe_port_lock(&self, port_id: &str) -> Result<Option<PortOperationGuard>> {
        let key = hex::encode(Sha256::digest(port_id.as_bytes()));
        let lock_path = self.locks_dir().join(format!("{key}.lock"));
        crate::path::refuse_symlink_ancestors(&lock_path)?;
        match self.acquire_lock(&key, port_id, "inspect-backup-preparation") {
            Ok(file) => {
                crate::path::refuse_symlink_ancestors(&lock_path)?;
                Ok(Some(PortOperationGuard { file }))
            }
            Err(error) if error.code == crate::ErrorCode::Conflict => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn try_lock_source(&self, profile_id: &str) -> Result<PortOperationGuard> {
        let key = format!(
            "source-{}",
            hex::encode(Sha256::digest(profile_id.as_bytes()))
        );
        let file = self.acquire_lock(&key, profile_id, "change-source-reference")?;
        Ok(PortOperationGuard { file })
    }

    /// Serializes immutable update-byte ownership, independently of runtime mutation/launch.
    pub(crate) fn try_lock_update_acquisition(&self, port_id: &str) -> Result<PortOperationGuard> {
        let key = format!(
            "update-acquisition-{}",
            hex::encode(Sha256::digest(port_id.as_bytes()))
        );
        Ok(PortOperationGuard {
            file: self.acquire_lock(&key, port_id, "acquire-update-bytes")?,
        })
    }

    pub(crate) fn try_lock_activity(&self, id: &str) -> Result<PortOperationGuard> {
        let key = format!("activity-{}", hex::encode(Sha256::digest(id.as_bytes())));
        Ok(PortOperationGuard {
            file: self.acquire_lock(&key, id, "activity-owner")?,
        })
    }

    pub(crate) fn try_lock_artwork(&self) -> Result<PortOperationGuard> {
        crate::path::refuse_symlink_ancestors(&self.locks_dir().join("artwork.lock"))?;
        Ok(PortOperationGuard {
            file: self.acquire_lock("artwork", "local artwork", "change-artwork")?,
        })
    }

    /// One SteamGridDB listing check at a time across Portcove processes, so two
    /// checks never double the request rate. Separate from the artwork lock.
    pub(crate) fn try_lock_listing_check(&self) -> Result<PortOperationGuard> {
        crate::path::refuse_symlink_ancestors(
            &self.locks_dir().join("artwork-listing-check.lock"),
        )?;
        Ok(PortOperationGuard {
            file: self.acquire_lock(
                "artwork-listing-check",
                "SteamGridDB listing check",
                "check-artwork-listings",
            )?,
        })
    }

    pub(crate) fn try_lock_curated_cache(&self) -> Result<PortOperationGuard> {
        crate::path::refuse_symlink_ancestors(&self.locks_dir().join("curated-cache.lock"))?;
        Ok(PortOperationGuard {
            file: self.acquire_lock("curated-cache", "curated artifact cache", "verify-cache")?,
        })
    }

    pub(crate) fn try_lock_psx_toolchain_publication(&self) -> Result<PortOperationGuard> {
        crate::path::refuse_symlink_ancestors(&self.locks_dir().join("psx-toolchain.lock"))?;
        Ok(PortOperationGuard {
            file: self.acquire_lock("psx-toolchain", "PS1 toolchain", "publish-toolchain")?,
        })
    }

    pub(crate) fn try_lock_psx_toolchain_acquisition(&self) -> Result<PortOperationGuard> {
        crate::path::refuse_symlink_ancestors(
            &self.locks_dir().join("psx-toolchain-acquire.lock"),
        )?;
        Ok(PortOperationGuard {
            file: self.acquire_lock(
                "psx-toolchain-acquire",
                "PS1 toolchain",
                "acquire-toolchain",
            )?,
        })
    }

    pub(crate) fn try_lock_port_for_launch_recovery(
        &self,
        port_id: &str,
        session_id: &str,
    ) -> Result<PortOperationGuard> {
        self.lock_port(port_id, "launch-recovery", Some(session_id), None)
    }

    pub(crate) fn try_lock_port_for_ghostship_recovery(
        &self,
        operation_id: &str,
    ) -> Result<PortOperationGuard> {
        self.lock_port(
            "ghostship",
            "legacy-data-recovery",
            None,
            Some(operation_id),
        )
    }

    pub(crate) fn require_no_ghostship_recovery(&self, port_id: &str) -> Result<()> {
        self.require_ghostship_recovery_owner(port_id, None)
    }

    pub(crate) fn try_lock_port_for_settings_recovery(
        &self,
        port_id: &str,
        operation_id: &str,
    ) -> Result<PortOperationGuard> {
        let owned: bool = self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM lifecycle_operations WHERE id=?1 AND port_id=?2
             AND (kind='settings_change' OR (kind='activate' AND game_settings_json IS NOT NULL)))",
            rusqlite::params![operation_id, port_id],
            |row| row.get(0),
        )?;
        if !owned {
            return Err(PortcoveError::verification(
                "settings recovery has no matching owner",
            ));
        }
        self.lock_port(port_id, "settings-recovery", None, Some(operation_id))
    }

    pub(crate) fn require_no_settings_recovery(&self, port_id: &str) -> Result<()> {
        self.require_settings_recovery_owner(port_id, None)
    }

    pub(crate) fn require_no_archive_data_transition(&self, port_id: &str) -> Result<()> {
        self.require_archive_data_transition_owner(port_id, None)
    }

    fn require_archive_data_transition_owner(
        &self,
        port_id: &str,
        allowed: Option<&str>,
    ) -> Result<()> {
        let blocked: bool = self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM lifecycle_operations WHERE port_id=?1 AND kind='archive_data_transition' AND (?2 IS NULL OR id<>?2))",
            rusqlite::params![port_id, allowed], |row| row.get(0),
        )?;
        if blocked {
            return Err(PortcoveError::conflict(
                "player-data transition recovery must finish before another operation; preserve its runtime, receipts and recovery directory",
            ));
        }
        Ok(())
    }

    pub(crate) fn try_lock_port_for_archive_data_transition(
        &self,
        port_id: &str,
        operation_id: &str,
    ) -> Result<PortOperationGuard> {
        let owned: bool = self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM lifecycle_operations WHERE id=?1 AND port_id=?2 AND kind='archive_data_transition')",
            rusqlite::params![operation_id, port_id], |row| row.get(0),
        )?;
        if !owned {
            return Err(PortcoveError::verification(
                "data transition recovery has no matching owner",
            ));
        }
        self.lock_port(
            port_id,
            "archive-data-transition-recovery",
            None,
            Some(operation_id),
        )
    }

    fn require_settings_recovery_owner(&self, port_id: &str, allowed: Option<&str>) -> Result<()> {
        let blocked: bool = self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM lifecycle_operations WHERE port_id=?1 AND (?2 IS NULL OR id<>?2)
             AND (kind='settings_change' OR (kind='activate' AND game_settings_json IS NOT NULL)))",
            rusqlite::params![port_id, allowed], |row| row.get(0),
        )?;
        if blocked {
            return Err(PortcoveError::conflict(
                "configuration recovery must finish before another operation",
            ));
        }
        Ok(())
    }

    fn require_ghostship_recovery_owner(
        &self,
        port_id: &str,
        allowed_operation: Option<&str>,
    ) -> Result<()> {
        let blocked: bool = self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM lifecycle_operations WHERE port_id=?1
             AND kind='ghostship_recovery' AND (?2 IS NULL OR id<>?2))",
            rusqlite::params![port_id, allowed_operation],
            |row| row.get(0),
        )?;
        if blocked {
            return Err(PortcoveError::conflict(
                "Ghostship legacy data recovery must finish before another mutation",
            ));
        }
        Ok(())
    }

    fn lock_port(
        &self,
        port_id: &str,
        operation: &str,
        allowed_session_id: Option<&str>,
        allowed_operation_id: Option<&str>,
    ) -> Result<PortOperationGuard> {
        let key = hex::encode(Sha256::digest(port_id.as_bytes()));
        let mut file = self
            .acquire_lock_mode(
                &key,
                port_id,
                operation,
                LockMode::ExclusiveYieldingToReaders,
            )
            .map_err(|error| error.detail("port_id", port_id))?;
        self.require_port_unowned_by_recovery_or_launch(
            port_id,
            operation,
            allowed_session_id,
            allowed_operation_id,
        )?;
        let owner = serde_json::json!({
            "operation": operation,
            "pid": std::process::id(),
            "port_id": port_id,
            "started_at": Self::now(),
        });
        file.set_len(0)?;
        serde_json::to_writer(&mut file, &owner)?;
        file.write_all(b"\n")?;
        file.sync_data()?;
        // Windows denies other processes reads of a locked file, so a refused
        // writer could not name the owner. Publish the same record beside it.
        self.publish_lock_owner(&key, &owner);
        Ok(PortOperationGuard { file })
    }

    fn require_port_unowned_by_recovery_or_launch(
        &self,
        port_id: &str,
        operation: &str,
        allowed_session_id: Option<&str>,
        allowed_operation_id: Option<&str>,
    ) -> Result<()> {
        self.require_ghostship_recovery_owner(port_id, allowed_operation_id)?;
        self.require_settings_recovery_owner(port_id, allowed_operation_id)?;
        self.require_archive_data_transition_owner(port_id, allowed_operation_id)?;
        if let Some(session) = self.launch_session_for_port(port_id)?
            && Some(session.id.as_str()) != allowed_session_id
        {
            return Err(PortcoveError::conflict(format!(
                "{port_id} has an unfinished launch session"
            ))
            .detail("port_id", port_id)
            .detail("operation", operation)
            .detail("launch_session_id", session.id)
            .detail("launch_phase", session.phase.to_string()));
        }
        Ok(())
    }

    /// Best effort: the owner record only explains a later busy refusal and
    /// never grants lock or recovery authority.
    fn publish_lock_owner(&self, key: &str, owner: &serde_json::Value) {
        let target = self.locks_dir().join(format!("{key}.owner"));
        if crate::path::refuse_symlink_ancestors(&target).is_err()
            || std::fs::symlink_metadata(&target).is_ok_and(|metadata| !metadata.is_file())
        {
            return;
        }
        let _ = crate::durability::write_json_atomically(&target, owner, true);
    }

    /// The most recent port writer's record, when it is a small regular file.
    fn last_lock_owner(&self, key: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
        let path = self.locks_dir().join(format!("{key}.owner"));
        let bytes = crate::external_runtime::read_stable_metadata(&path, 4096).ok()?;
        match serde_json::from_slice(&bytes).ok()? {
            serde_json::Value::Object(owner) => Some(owner),
            _ => None,
        }
    }

    fn acquire_lock(&self, key: &str, target: &str, operation: &str) -> Result<File> {
        self.acquire_lock_mode(key, target, operation, LockMode::Exclusive)
    }

    fn open_lock_file(&self, key: &str) -> Result<File> {
        Ok(OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.locks_dir().join(format!("{key}.lock")))?)
    }

    /// Whether every current holder is a shared reader. A second handle's
    /// shared lock is admitted only beside other shared locks.
    fn lock_held_only_by_readers(&self, key: &str) -> bool {
        let Ok(probe) = self.open_lock_file(key) else {
            return false;
        };
        let admitted = probe.try_lock_shared().is_ok();
        if admitted {
            // Release now rather than on close, which Windows may defer.
            let _ = probe.unlock();
        }
        admitted
    }

    fn acquire_lock_mode(
        &self,
        key: &str,
        target: &str,
        operation: &str,
        mode: LockMode,
    ) -> Result<File> {
        let file = self.open_lock_file(key)?;
        let deadline = std::time::Instant::now() + READER_YIELD_BUDGET;
        let mut refused_by_readers = false;
        let lock_path = self.locks_dir().join(format!("{key}.lock"));
        if mode == LockMode::Shared {
            // Let a waiting writer in this process acquire before admitting
            // another reader. A reader nested inside one the writer waits for
            // is delayed at most until that writer's own budget ends.
            while port_writer_waiting(&lock_path) && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        let mut waiting_writer = None;
        let attempt = loop {
            let attempt = match mode {
                LockMode::Exclusive | LockMode::ExclusiveYieldingToReaders => file.try_lock(),
                LockMode::Shared => file.try_lock_shared(),
            };
            // Read-only views usually finish quickly; wait them out rather
            // than refuse. Another writer or probe still refuses at once.
            if matches!(attempt, Err(std::fs::TryLockError::WouldBlock))
                && mode == LockMode::ExclusiveYieldingToReaders
            {
                refused_by_readers = self.lock_held_only_by_readers(key);
                if refused_by_readers && std::time::Instant::now() < deadline {
                    waiting_writer
                        .get_or_insert_with(|| WaitingPortWriter::register(lock_path.clone()));
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
            }
            break attempt;
        };
        drop(waiting_writer);
        if let Err(error) = attempt {
            if matches!(error, std::fs::TryLockError::WouldBlock) {
                let mut refusal = PortcoveError::conflict(format!(
                    "{target} is busy in another Portcove process"
                ))
                .with_known_cause(crate::failure::KnownFailureCause::Busy)
                .detail("resource_id", target)
                .detail("operation", operation);
                // Readers publish no record, so naming the last writer would
                // misattribute a refusal they caused.
                if refused_by_readers {
                    refusal = refusal.detail("held_by", "read_only_views");
                } else if let Some(owner) = self.last_lock_owner(key) {
                    for (field, detail) in [
                        ("operation", "last_owner_operation"),
                        ("pid", "last_owner_pid"),
                        ("started_at", "last_owner_started_at"),
                    ] {
                        if let Some(value) = owner.get(field) {
                            let value = value
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| value.to_string());
                            refusal = refusal.detail(detail, value);
                        }
                    }
                }
                return Err(refusal);
            }
            return Err(std::io::Error::from(error).into());
        }
        Ok(file)
    }

    fn create_layout(&self) -> Result<()> {
        crate::path::refuse_symlink_ancestors(&self.source_inbox_dir())?;
        for directory in [
            self.versions_dir(),
            self.staging_dir(),
            self.downloads_dir(),
            self.source_inbox_dir(),
            self.backups_dir(),
            self.toolchains_dir(),
            self.root.join("user"),
            self.logs_dir(),
            self.recovery_dir(),
            self.locks_dir(),
        ] {
            fs::create_dir_all(directory)?;
        }
        Ok(())
    }

    pub(crate) fn connection(&self) -> Result<Connection> {
        database::connect(&self.root)
    }

    pub fn change_observer(&self) -> Result<LibraryChangeObserver> {
        let connection = self.connection()?;
        let observed_version = data_version(&connection)?;
        Ok(LibraryChangeObserver {
            connection,
            observed_version,
        })
    }

    fn migrate(&self) -> Result<()> {
        database::migrate(&self.root)
    }

    pub(crate) fn begin_activity(
        &self,
        operation: ActivityOperation,
        target_kind: ActivityTargetKind,
        target_id: Option<&str>,
    ) -> Result<ActivityRecord> {
        self.begin_identified_activity(uuid::Uuid::new_v4(), operation, target_kind, target_id)
    }

    pub(crate) fn begin_identified_activity(
        &self,
        id: uuid::Uuid,
        operation: ActivityOperation,
        target_kind: ActivityTargetKind,
        target_id: Option<&str>,
    ) -> Result<ActivityRecord> {
        self.begin_identified_activity_with_receipt(id, operation, target_kind, target_id, None)
    }

    pub(crate) fn begin_identified_import_activity(
        &self,
        id: uuid::Uuid,
        receipt_sha256: &str,
    ) -> Result<ActivityRecord> {
        self.begin_identified_activity_with_receipt(
            id,
            ActivityOperation::ImportLibrary,
            ActivityTargetKind::Library,
            None,
            Some(receipt_sha256),
        )
    }

    fn begin_identified_activity_with_receipt(
        &self,
        id: uuid::Uuid,
        operation: ActivityOperation,
        target_kind: ActivityTargetKind,
        target_id: Option<&str>,
        import_receipt_sha256: Option<&str>,
    ) -> Result<ActivityRecord> {
        let activity = ActivityRecord {
            liveness: None,
            id: id.to_string(),
            operation,
            target_kind,
            target_id: target_id.map(str::to_owned),
            status: ActivityStatus::Running,
            message: None,
            failure: None,
            started_at: Self::now(),
            finished_at: None,
            cancellation: None,
        };
        self.connection()?.execute(
            "INSERT INTO activity_history(
               id, operation, target_kind, target_id, status, message, started_at, finished_at,
               import_receipt_sha256
             ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, NULL, ?7)",
            params![
                activity.id,
                activity.operation.to_string(),
                activity.target_kind.to_string(),
                activity.target_id,
                activity.status.to_string(),
                activity.started_at,
                import_receipt_sha256,
            ],
        )?;
        Ok(activity)
    }

    pub(crate) fn finish_activity(
        &self,
        id: &str,
        status: ActivityStatus,
        message: Option<&str>,
    ) -> Result<()> {
        Self::finish_activity_on(&self.connection()?, id, status, message)
    }

    pub(crate) fn finish_activity_on(
        connection: &Connection,
        id: &str,
        status: ActivityStatus,
        message: Option<&str>,
    ) -> Result<()> {
        Self::finish_activity_report_on(connection, id, status, message, None)
    }

    pub(crate) fn finish_activity_report(
        &self,
        id: &str,
        status: ActivityStatus,
        message: Option<&str>,
        failure: Option<&crate::FailureReport>,
    ) -> Result<()> {
        Self::finish_activity_report_on(&self.connection()?, id, status, message, failure)
    }

    fn finish_activity_report_on(
        connection: &Connection,
        id: &str,
        status: ActivityStatus,
        message: Option<&str>,
        failure: Option<&crate::FailureReport>,
    ) -> Result<()> {
        if status == ActivityStatus::Running {
            return Err(PortcoveError::usage(
                "an activity cannot be finished with running status",
            ));
        }
        let changed = connection.execute(
            "UPDATE activity_history
             SET status=?2, message=?3, finished_at=?4, failure_json=?5, cancellation_phase=NULL, cancellation_owner=NULL
             WHERE id=?1 AND status='running'",
            params![id, status.to_string(), message, Self::now(), failure.map(serde_json::to_string).transpose()?],
        )?;
        if changed == 0 {
            return Err(PortcoveError::state(format!(
                "running activity {id} was not found"
            )));
        }
        connection.execute(
            "DELETE FROM activity_history
             WHERE status != 'running'
               AND id NOT IN (SELECT id FROM lifecycle_operations)
               AND id NOT IN (
                 SELECT id FROM activity_history
                 WHERE status != 'running'
                   AND id NOT IN (SELECT id FROM lifecycle_operations)
                 ORDER BY started_at DESC, rowid DESC
                 LIMIT 1000
               )",
            [],
        )?;
        Ok(())
    }

    pub(crate) fn finish_activity_once(
        &self,
        id: &str,
        status: ActivityStatus,
        message: &str,
    ) -> Result<()> {
        self.finish_activity_once_with_report(id, status, message, None)
    }

    pub(crate) fn finish_activity_once_with_report(
        &self,
        id: &str,
        status: ActivityStatus,
        message: &str,
        failure: Option<&crate::FailureReport>,
    ) -> Result<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let recorded: String = transaction.query_row(
            "SELECT status FROM activity_history WHERE id=?1",
            [id],
            |row| row.get(0),
        )?;
        if recorded == "running" {
            Self::finish_activity_report_on(&transaction, id, status, Some(message), failure)?;
        } else if recorded != status.to_string() {
            return Err(PortcoveError::conflict(
                "activity has a conflicting terminal outcome",
            ));
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn activities(&self, limit: usize) -> Result<Vec<ActivityRecord>> {
        let connection = self.connection()?;
        Self::activities_from(&connection, limit)
    }

    pub fn activity_feed(&self, terminal_history_limit: usize) -> Result<crate::ActivityFeed> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let mut feed = Self::activity_feed_from(&transaction, terminal_history_limit)?;
        transaction.commit()?;
        self.observe_activity_liveness(&mut feed.records);
        Ok(feed)
    }

    /// Probe the existing exact activity lock without creating or rewriting it.
    /// Only cancellable activities declare continuous ownership of this lock.
    pub(crate) fn observe_activity_liveness(&self, records: &mut [ActivityRecord]) {
        for record in records {
            record.liveness = None;
            if record.status != ActivityStatus::Running {
                continue;
            }
            record.liveness = Some(if record.cancellation.is_none() {
                crate::ActivityLiveness::Unknown
            } else {
                self.probe_activity_owner(&record.id)
                    .unwrap_or(crate::ActivityLiveness::Unknown)
            });
        }
    }

    fn probe_activity_owner(&self, id: &str) -> Result<crate::ActivityLiveness> {
        let key = format!("activity-{}", hex::encode(Sha256::digest(id.as_bytes())));
        let path = self.locks_dir().join(format!("{key}.lock"));
        crate::path::refuse_symlink_ancestors(&path)?;
        let file = OpenOptions::new().read(true).write(true).open(&path)?;
        match file.try_lock() {
            Ok(()) => {
                file.unlock()?;
                Ok(crate::ActivityLiveness::Interrupted)
            }
            Err(std::fs::TryLockError::WouldBlock) => Ok(crate::ActivityLiveness::Active),
            Err(std::fs::TryLockError::Error(error)) => Err(error.into()),
        }
    }

    pub(crate) fn activity_feed_from(
        connection: &Connection,
        terminal_history_limit: usize,
    ) -> Result<crate::ActivityFeed> {
        let terminal_history_limit = terminal_history_limit.clamp(1, 200);
        let terminal_total = connection.query_row(
            "SELECT count(*) FROM activity_history WHERE status != 'running'",
            [],
            |row| row.get::<_, usize>(0),
        )?;
        let terminal_history_count = terminal_total.min(terminal_history_limit);
        let mut statement = connection.prepare(
            "WITH terminal_history AS (
               SELECT rowid
               FROM activity_history
               WHERE status != 'running'
               ORDER BY started_at DESC, rowid DESC
               LIMIT ?1
             )
             SELECT a.id, a.operation, a.target_kind, a.target_id, a.status, a.message,
                    a.started_at, a.finished_at, a.cancellation_phase, a.cancel_requested,
                    a.failure_json,
                    a.status = 'running' AS is_current,
                    -- A check a provider rate limit stopped is not checked: it
                    -- resumes after the reset and needs nothing from the player.
                    a.status = 'failed' AND NOT (
                      a.operation = 'check_update'
                      AND CASE WHEN json_valid(a.failure_json)
                        THEN json_extract(a.failure_json, '$.presentation.presentation_key') END
                        = 'provider_rate_limited'
                    ) AS needs_attention,
                    EXISTS(SELECT 1 FROM lifecycle_operations AS lifecycle WHERE lifecycle.id = a.id
                      AND (lifecycle.kind <> 'acquire_update' OR json_extract(lifecycle.update_acquisition_json,'$.view.phase') <> 'acquired'))
                      AS recovery_required
             FROM activity_history AS a
             WHERE a.status = 'running'
                OR (a.status = 'failed' AND NOT (
                      a.operation = 'check_update'
                      AND CASE WHEN json_valid(a.failure_json)
                        THEN json_extract(a.failure_json, '$.presentation.presentation_key') END
                        = 'provider_rate_limited'
                    ))
                OR EXISTS(SELECT 1 FROM lifecycle_operations AS lifecycle WHERE lifecycle.id = a.id)
                OR a.rowid IN (SELECT rowid FROM terminal_history)
             ORDER BY a.started_at DESC, a.rowid DESC",
        )?;
        let rows = statement.query_map([terminal_history_limit as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, bool>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, bool>(11)?,
                row.get::<_, bool>(12)?,
                row.get::<_, bool>(13)?,
            ))
        })?;
        let mut records = Vec::new();
        let mut current_activity_ids = Vec::new();
        let mut attention_required_activity_ids = Vec::new();
        let mut recovery_required_activity_ids = Vec::new();
        for row in rows {
            let (
                id,
                operation,
                target_kind,
                target_id,
                status,
                message,
                started_at,
                finished_at,
                phase,
                requested,
                failure_json,
                is_current,
                needs_attention,
                recovery_required,
            ) = row?;
            let failure = failure_json.map(|json| {
                serde_json::from_str::<crate::FailureReport>(&json).unwrap_or_else(|_| {
                    PortcoveError::state("Stored failure details could not be read")
                        .detail("activity_id", &id)
                        .detail("report_state", "unreadable")
                        .report()
                })
            });
            if is_current {
                current_activity_ids.push(id.clone());
            }
            if needs_attention {
                attention_required_activity_ids.push(id.clone());
            }
            if recovery_required {
                recovery_required_activity_ids.push(id.clone());
            }
            records.push(ActivityRecord {
                liveness: None,
                id,
                operation: operation.parse()?,
                target_kind: target_kind.parse()?,
                target_id,
                status: status.parse()?,
                message,
                failure,
                started_at,
                finished_at,
                cancellation: crate::CancellationState::from_columns(phase, requested)?,
            });
        }
        Ok(crate::ActivityFeed {
            records,
            current_activity_ids,
            attention_required_activity_ids,
            recovery_required_activity_ids,
            active_and_actionable_complete: true,
            terminal_history_limit,
            terminal_history_count,
            terminal_history_complete: terminal_total <= terminal_history_limit,
        })
    }

    pub(crate) fn activities_from(
        connection: &Connection,
        limit: usize,
    ) -> Result<Vec<ActivityRecord>> {
        let mut statement = connection.prepare(
            "SELECT id, operation, target_kind, target_id, status, message, started_at, finished_at, cancellation_phase, cancel_requested, failure_json
             FROM activity_history
             ORDER BY started_at DESC, rowid DESC
             LIMIT ?1",
        )?;
        let rows = statement.query_map([limit.clamp(1, 200) as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, bool>(9)?,
                row.get::<_, Option<String>>(10)?,
            ))
        })?;
        rows.map(|row| {
            let (
                id,
                operation,
                target_kind,
                target_id,
                status,
                message,
                started_at,
                finished_at,
                phase,
                requested,
                failure_json,
            ) = row?;
            let failure = failure_json.map(|json| {
                serde_json::from_str::<crate::FailureReport>(&json).unwrap_or_else(|_| {
                    PortcoveError::state("Stored failure details could not be read")
                        .detail("activity_id", &id)
                        .detail("report_state", "unreadable")
                        .report()
                })
            });
            Ok(ActivityRecord {
                liveness: None,
                id,
                operation: operation.parse()?,
                target_kind: target_kind.parse()?,
                target_id,
                status: status.parse()?,
                message,
                failure,
                started_at,
                finished_at,
                cancellation: crate::CancellationState::from_columns(phase, requested)?,
            })
        })
        .collect()
    }

    #[cfg(test)]
    pub(crate) fn store_update_snapshot(&self, check: &UpdateCheck) -> Result<UpdateSnapshot> {
        Self::store_update_snapshot_from(&self.connection()?, check)
    }

    pub(crate) fn store_update_snapshot_from(
        connection: &Connection,
        check: &UpdateCheck,
    ) -> Result<UpdateSnapshot> {
        let snapshot = UpdateSnapshot {
            checked_at: Self::now(),
            check: check.clone(),
        };
        let encoded_pin = check
            .exact_release
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let changed = connection.execute(
            "INSERT INTO update_snapshots(port_id, check_json, checked_at)
             SELECT ?1, ?2, ?3
             WHERE (SELECT exact_release_json FROM port_settings WHERE port_id=?1) IS ?4
             ON CONFLICT(port_id) DO UPDATE SET
               check_json=excluded.check_json,
               checked_at=excluded.checked_at",
            params![
                check.port_id,
                serde_json::to_string(check)?,
                snapshot.checked_at,
                encoded_pin,
            ],
        )?;
        if changed != 1 {
            return Err(PortcoveError::conflict(
                "the saved release changed while checking for updates",
            ));
        }
        Ok(snapshot)
    }

    /// When each port's update check last succeeded, from the durable snapshots.
    pub(crate) fn update_checked_at(&self) -> Result<HashMap<String, i64>> {
        let connection = self.connection()?;
        let mut statement =
            connection.prepare("SELECT port_id, checked_at FROM update_snapshots")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// When each port's update check last reached a verdict (it succeeded, or failed
    /// for a reason other than a provider rate limit), from the retained activity
    /// history. A rate-limited or deferred attempt, a listing read only in part, a
    /// cancellation and an interruption learned nothing, so they do not move the
    /// game back in the order.
    pub(crate) fn update_check_attempted_at(&self) -> Result<HashMap<String, i64>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT target_id, started_at, failure_json FROM activity_history
             WHERE operation='check_update' AND status IN ('succeeded', 'failed')
               AND target_id IS NOT NULL",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        let mut attempted = HashMap::<String, i64>::new();
        for row in rows {
            let (port_id, started_at, failure) = row?;
            let no_verdict = failure
                .as_deref()
                .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok())
                .is_some_and(|failure| {
                    failure
                        .get("presentation")
                        .and_then(|presentation| presentation.get("presentation_key"))
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|key| {
                            matches!(
                                key,
                                "provider_rate_limited"
                                    | "inventory_incomplete"
                                    | "operation_interrupted"
                            )
                        })
                });
            if !no_verdict {
                let latest = attempted.entry(port_id).or_insert(started_at);
                *latest = (*latest).max(started_at);
            }
        }
        Ok(attempted)
    }

    pub fn update_snapshot(&self, port_id: &str) -> Result<Option<UpdateSnapshot>> {
        let connection = self.connection()?;
        let stored: Option<(String, i64)> = connection
            .query_row(
                "SELECT check_json, checked_at FROM update_snapshots WHERE port_id=?1",
                [port_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        stored
            .map(|(json, checked_at)| {
                Ok(UpdateSnapshot {
                    checked_at,
                    check: serde_json::from_str(&json)?,
                })
            })
            .transpose()
    }

    pub fn record_successful_launch(&self, port_id: &str) -> Result<()> {
        self.connection()?.execute(
            "INSERT INTO launch_history(port_id, last_launched_at, successful_launches)
             VALUES (?1, ?2, 1)
             ON CONFLICT(port_id) DO UPDATE SET
               last_launched_at=excluded.last_launched_at,
               successful_launches=launch_history.successful_launches + 1",
            params![port_id, Self::now()],
        )?;
        Ok(())
    }

    /// Successful-launch history, newest first, for ports that still have an
    /// active Portcove-managed installation or a registered external runtime.
    /// Ties order by port ID so the read is deterministic.
    pub(crate) fn recently_played_installed_ports(
        &self,
        limit: usize,
    ) -> Result<Vec<(String, i64)>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT history.port_id, history.last_launched_at FROM launch_history AS history
             WHERE EXISTS (
                     SELECT 1 FROM port_settings AS settings
                     WHERE settings.port_id = history.port_id
                       AND settings.active_install_id IS NOT NULL
                   )
                OR EXISTS (
                     SELECT 1 FROM external_runtime_registrations AS external
                     WHERE external.port_id = history.port_id
                   )
             ORDER BY history.last_launched_at DESC, history.port_id
             LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    pub(crate) fn create_launch_session(&self, session: &LaunchSessionRecord) -> Result<()> {
        crate::installation_reclamation::require_not_pending_reclamation(
            self,
            &session.port_id,
            &session.install_id,
        )?;
        let install_root = crate::path::unicode(&session.install_root, "install")?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        crate::ghostship_data_store::invalidate(&transaction, &session.port_id)?;
        transaction.execute(
            "INSERT INTO launch_sessions(
               id, port_id, install_id, install_root, supervisor_pid, supervisor_identity,
               child_pid, child_identity, phase, outcome, exit_code, message,
               started_at, updated_at, finished_at, owner_kind
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, NULL, NULL, ?10, ?11, NULL, ?12)",
            params![
                session.id,
                session.port_id,
                session.install_id,
                install_root,
                session.supervisor_pid,
                session.supervisor_identity,
                session.child_pid,
                session.child_identity,
                session.phase.to_string(),
                session.started_at,
                session.updated_at,
                session.owner_kind.to_string(),
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub(crate) fn update_launch_session(
        &self,
        id: &str,
        child_pid: Option<u32>,
        child_identity: Option<&str>,
        phase: LaunchSessionPhase,
    ) -> Result<()> {
        let changed = self.connection()?.execute(
            "UPDATE launch_sessions
             SET child_pid=COALESCE(?2, child_pid),
                 child_identity=COALESCE(?3, child_identity), phase=?4, updated_at=?5
             WHERE id=?1 AND outcome IS NULL",
            params![
                id,
                child_pid,
                child_identity,
                phase.to_string(),
                Self::now()
            ],
        )?;
        if changed == 0 {
            return Err(PortcoveError::state(format!(
                "launch session {id} was not found"
            )));
        }
        Ok(())
    }

    /// Replaces the explanation of an unfinished session, for example the game
    /// processes a tracked handoff still waits for. Finishing replaces it.
    pub(crate) fn note_active_launch_session(&self, id: &str, message: &str) -> Result<()> {
        let changed = self.connection()?.execute(
            "UPDATE launch_sessions SET message=?2, updated_at=?3
             WHERE id=?1 AND outcome IS NULL",
            params![id, message, Self::now()],
        )?;
        if changed == 0 {
            return Err(PortcoveError::state(format!(
                "launch session {id} was not found"
            )));
        }
        Ok(())
    }

    pub(crate) fn finish_launch_session(
        &self,
        id: &str,
        outcome: LaunchSessionOutcome,
        exit_code: Option<i32>,
        message: Option<&str>,
    ) -> Result<()> {
        self.finish_launch_session_with_legacy_seal(id, outcome, exit_code, message, None)
    }

    pub(crate) fn finish_launch_session_with_legacy_seal(
        &self,
        id: &str,
        outcome: LaunchSessionOutcome,
        exit_code: Option<i32>,
        message: Option<&str>,
        seal: Option<&crate::ghostship_data_store::LegacyDataSeal>,
    ) -> Result<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let now = Self::now();
        let port_id: Option<String> = transaction
            .query_row(
                "UPDATE launch_sessions
                 SET outcome=?2, exit_code=?3, message=?4, updated_at=?5, finished_at=?5
                 WHERE id=?1 AND outcome IS NULL RETURNING port_id",
                params![id, outcome.to_string(), exit_code, message, now],
                |row| row.get(0),
            )
            .optional()?;
        let Some(port_id) = port_id else {
            return Err(PortcoveError::state(format!(
                "active launch session {id} was not found"
            )));
        };
        let activity_status = match outcome {
            LaunchSessionOutcome::Succeeded => ActivityStatus::Succeeded,
            LaunchSessionOutcome::Failed => ActivityStatus::Failed,
            LaunchSessionOutcome::Cancelled => ActivityStatus::Cancelled,
        };
        Self::finish_activity_on(&transaction, id, activity_status, message)?;
        if let Some(seal) = seal {
            if seal.session.id != id
                || outcome != LaunchSessionOutcome::Succeeded
                || exit_code != Some(0)
                || message.is_some()
            {
                return Err(PortcoveError::verification(
                    "legacy seal cannot complete another or unsuccessful session",
                ));
            }
            crate::ghostship_data_store::finish_consumption(&transaction, seal)?;
        }
        if let Err(error) =
            crate::PortcoveService::settle_deferred_personal_aliases(&transaction, Some(&port_id))
        {
            tracing::warn!(
                component = "catalog",
                error_code = crate::runtime_diagnostics::code_label(error.code),
                "Retry of a deferred personal catalog association after launch failed",
            );
        }
        transaction.execute(
            "DELETE FROM launch_sessions
             WHERE outcome IS NOT NULL
               AND id NOT IN (
                 SELECT id FROM launch_sessions
                 WHERE outcome IS NOT NULL
                 ORDER BY finished_at DESC, rowid DESC
                 LIMIT 1000
               )",
            [],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn launch_sessions(&self) -> Result<Vec<LaunchSessionRecord>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT id, port_id, install_id, install_root, supervisor_pid,
                    supervisor_identity, child_pid, child_identity, phase, outcome,
                    exit_code, message, started_at, updated_at, finished_at, owner_kind
             FROM launch_sessions WHERE outcome IS NULL ORDER BY started_at, id",
        )?;
        let rows = statement.query_map([], launch_session_row)?;
        rows.map(|row| parse_launch_session(row?)).collect()
    }

    pub fn launch_request(&self, id: &str) -> Result<Option<LaunchSessionRecord>> {
        let row = self
            .connection()?
            .query_row(
                "SELECT id, port_id, install_id, install_root, supervisor_pid,
                        supervisor_identity, child_pid, child_identity, phase, outcome,
                        exit_code, message, started_at, updated_at, finished_at, owner_kind
                 FROM launch_sessions WHERE id=?1",
                [id],
                launch_session_row,
            )
            .optional()?;
        row.map(parse_launch_session).transpose()
    }

    /// Whether the request is an active launch session whose recorded supervisor no longer
    /// exists. Read-only: recovery stays an explicit action, and a session with no recorded
    /// supervisor identity counts as lost, as it does for `stale_launch_sessions`. A request
    /// that is unknown or already finished is not lost.
    pub fn launch_supervisor_lost(&self, id: &str) -> Result<bool> {
        let Some(session) = self.launch_request(id)? else {
            return Ok(false);
        };
        if session.outcome.is_some() {
            return Ok(false);
        }
        Ok(match session.supervisor_identity.as_deref() {
            Some(identity) => !crate::launch::process_matches(session.supervisor_pid, identity)?,
            None => true,
        })
    }

    /// The most recently finished launch session for a port, if any. Callers
    /// decide whether its outcome is worth showing. Insertion order breaks
    /// ties because launches for a port are serialized and timestamps are seconds.
    pub fn latest_finished_launch_session(
        &self,
        port_id: &str,
    ) -> Result<Option<LaunchSessionRecord>> {
        let row = self
            .connection()?
            .query_row(
                "SELECT id, port_id, install_id, install_root, supervisor_pid,
                        supervisor_identity, child_pid, child_identity, phase, outcome,
                        exit_code, message, started_at, updated_at, finished_at, owner_kind
                 FROM launch_sessions WHERE port_id=?1 AND outcome IS NOT NULL
                 ORDER BY finished_at DESC, started_at DESC, rowid DESC LIMIT 1",
                [port_id],
                launch_session_row,
            )
            .optional()?;
        row.map(parse_launch_session).transpose()
    }

    pub(crate) fn active_launch_session(&self, id: &str) -> Result<Option<LaunchSessionRecord>> {
        Ok(self
            .launch_request(id)?
            .filter(|session| session.outcome.is_none()))
    }

    pub(crate) fn launch_session_for_port(
        &self,
        port_id: &str,
    ) -> Result<Option<LaunchSessionRecord>> {
        let row = self
            .connection()?
            .query_row(
                "SELECT id, port_id, install_id, install_root, supervisor_pid,
                        supervisor_identity, child_pid, child_identity, phase, outcome,
                        exit_code, message, started_at, updated_at, finished_at, owner_kind
                 FROM launch_sessions WHERE port_id=?1 AND outcome IS NULL",
                [port_id],
                launch_session_row,
            )
            .optional()?;
        row.map(parse_launch_session).transpose()
    }

    pub(crate) fn http_cache(&self, url: &str) -> Result<Option<HttpCacheEntry>> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        prune_http_cache(&transaction)?;
        let cached = transaction
            .query_row(
                "SELECT etag, last_modified, body, updated_at FROM github_http_cache WHERE url=?1",
                [url],
                |row| {
                    Ok(HttpCacheEntry {
                        etag: row.get(0)?,
                        last_modified: row.get(1)?,
                        body: row.get(2)?,
                        updated_at: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(PortcoveError::from)?;
        transaction.commit()?;
        Ok(cached)
    }

    pub(crate) fn remove_http_cache(&self, url: &str) -> Result<()> {
        self.connection()?
            .execute("DELETE FROM github_http_cache WHERE url=?1", [url])?;
        Ok(())
    }

    pub(crate) fn store_http_cache(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
        body: &str,
    ) -> Result<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO github_http_cache(url, etag, last_modified, body, updated_at)
             VALUES (?1, ?2, ?3, ?4, unixepoch())
             ON CONFLICT(url) DO UPDATE SET
               etag=excluded.etag,
               last_modified=excluded.last_modified,
               body=excluded.body,
               updated_at=excluded.updated_at",
            params![url, etag, last_modified, body],
        )?;
        prune_http_cache(&transaction)?;
        transaction.commit()?;
        Ok(())
    }

    pub(crate) fn register_source(&self, source: &SourceRecord) -> Result<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::write_source(&transaction, source)?;
        transaction.commit()?;
        Ok(())
    }

    pub(crate) fn write_source(connection: &Connection, source: &SourceRecord) -> Result<()> {
        let path = crate::path::unicode(&source.path, "source")?;
        if let Some(identity) = &source.observed_identity {
            identity.validate_for_record(source)?;
        }
        let observed_identity_json = source
            .observed_identity
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        connection.execute(
            "INSERT INTO sources(profile_id, path, sha256, size, storage_sha256, storage_size, updated_at, observed_identity_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(profile_id) DO UPDATE SET path=excluded.path, sha256=excluded.sha256,
                size=excluded.size, storage_sha256=excluded.storage_sha256,
                storage_size=excluded.storage_size, updated_at=excluded.updated_at,
                observed_identity_json=excluded.observed_identity_json",
            params![
                source.profile_id,
                path,
                source.sha256,
                source.size,
                source.storage_sha256,
                source.storage_size,
                source.updated_at,
                observed_identity_json
            ],
        )?;
        crate::source_instances::record(connection, source)
    }

    pub fn source(&self, profile_id: &str) -> Result<Option<SourceRecord>> {
        let connection = self.connection()?;
        Self::source_from(&connection, profile_id)
    }

    pub(crate) fn source_from(
        connection: &Connection,
        profile_id: &str,
    ) -> Result<Option<SourceRecord>> {
        let stored = connection.query_row(
            "SELECT profile_id, path, sha256, size, storage_sha256, storage_size, updated_at, observed_identity_json FROM sources WHERE profile_id=?1",
            [profile_id],
            StoredSourceRow::from_row,
        ).optional()?;
        stored.map(StoredSourceRow::into_record).transpose()
    }

    pub fn sources(&self) -> Result<Vec<SourceRecord>> {
        let connection = self.connection()?;
        Self::sources_from(&connection)
    }

    pub(crate) fn sources_from(connection: &Connection) -> Result<Vec<SourceRecord>> {
        let mut statement = connection.prepare(
            "SELECT profile_id, path, sha256, size, storage_sha256, storage_size, updated_at, observed_identity_json FROM sources ORDER BY profile_id",
        )?;
        let rows = statement.query_map([], StoredSourceRow::from_row)?;
        rows.map(|row| row?.into_record()).collect()
    }

    pub(crate) fn sources_for(&self, profile_ids: &[String]) -> Result<Vec<SourceRecord>> {
        if profile_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut profile_ids = profile_ids.to_vec();
        profile_ids.sort_unstable();
        profile_ids.dedup();
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let mut records = Vec::new();
        for batch in profile_ids.chunks(256) {
            let sql = format!(
                "SELECT profile_id, path, sha256, size, storage_sha256, storage_size, updated_at, observed_identity_json
                 FROM sources
                 WHERE profile_id IN ({})
                 ORDER BY profile_id",
                sql_placeholders(batch.len())
            );
            let mut statement = transaction.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(batch), StoredSourceRow::from_row)?;
            for row in rows {
                records.push(row?.into_record()?);
            }
        }
        transaction.commit()?;
        Ok(records)
    }

    pub(crate) fn remove_source(&self, profile_id: &str) -> Result<bool> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(source) = Self::source_from(&transaction, profile_id)? else {
            return Ok(false);
        };
        crate::source_instances::forget(&transaction, &source)?;
        transaction.execute("DELETE FROM sources WHERE profile_id=?1", [profile_id])?;
        transaction.commit()?;
        Ok(true)
    }

    pub fn ensure_settings(&self, port_id: &str, default_channel: ReleaseChannel) -> Result<()> {
        self.connection()?.execute(
            "INSERT OR IGNORE INTO port_settings(port_id, channel, update_policy)
             VALUES (?1, ?2, 'notify')",
            params![port_id, default_channel.to_string()],
        )?;
        Ok(())
    }

    pub fn set_channel(&self, port_id: &str, channel: ReleaseChannel) -> Result<()> {
        self.ensure_settings(port_id, channel)?;
        self.connection()?.execute(
            "UPDATE port_settings SET
                 exact_release_json=CASE WHEN channel=?2 THEN exact_release_json ELSE NULL END,
                 channel=?2
             WHERE port_id=?1",
            params![port_id, channel.to_string()],
        )?;
        Ok(())
    }

    pub(crate) fn set_exact_release(
        &self,
        port_id: &str,
        channel: ReleaseChannel,
        pin: Option<&crate::ExactReleaseSelection>,
    ) -> Result<()> {
        if let Some(pin) = pin {
            pin.require_persisted(port_id, channel)?;
        }
        let encoded = pin.map(serde_json::to_string).transpose()?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "INSERT INTO port_settings(port_id, channel, update_policy, exact_release_json)
             VALUES (?1, ?2, 'notify', ?3)
             ON CONFLICT(port_id) DO UPDATE SET exact_release_json=excluded.exact_release_json
             WHERE port_settings.channel=excluded.channel",
            params![port_id, channel.to_string(), encoded],
        )?;
        if changed != 1 {
            return Err(PortcoveError::conflict(
                "the release channel changed; review the release preference again",
            ));
        }
        transaction.execute("DELETE FROM update_snapshots WHERE port_id=?1", [port_id])?;
        transaction.commit()?;
        Ok(())
    }

    pub fn set_update_policy(
        &self,
        port_id: &str,
        policy: UpdatePolicy,
        default_channel: ReleaseChannel,
    ) -> Result<()> {
        self.ensure_settings(port_id, default_channel)?;
        self.connection()?.execute(
            "UPDATE port_settings SET update_policy=?2 WHERE port_id=?1",
            params![port_id, policy.to_string()],
        )?;
        Ok(())
    }

    pub(crate) fn output_directory(&self, port_id: &str) -> Result<Option<PathBuf>> {
        Ok(self
            .connection()?
            .query_row(
                "SELECT output_directory FROM port_settings WHERE port_id=?1",
                [port_id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten()
            .map(PathBuf::from))
    }

    pub(crate) fn set_output_directory(
        &self,
        port_id: &str,
        output_directory: Option<&Path>,
        default_channel: ReleaseChannel,
    ) -> Result<()> {
        let output_directory = output_directory
            .map(|path| crate::path::normalized_absolute(path, "port output directory"))
            .transpose()?;
        let output_directory = output_directory
            .as_deref()
            .map(|path| crate::path::unicode(path, "port output directory"))
            .transpose()?;
        self.connection()?.execute(
            "INSERT INTO port_settings(port_id, channel, update_policy, output_directory)
             VALUES (?1, ?2, 'notify', ?3)
             ON CONFLICT(port_id) DO UPDATE SET output_directory=excluded.output_directory",
            params![port_id, default_channel.to_string(), output_directory],
        )?;
        Ok(())
    }

    /// Read the existing durable identity and effective root under this library's lease.
    pub fn identity_record(&self) -> Result<crate::LibraryIdentity> {
        Ok(crate::LibraryIdentity {
            id: self.identity()?,
            root: fs::canonicalize(self.root())?,
        })
    }

    pub(crate) fn identity(&self) -> Result<String> {
        self.connection()?
            .query_row(
                "SELECT id FROM library_identity WHERE singleton=1",
                [],
                |row| row.get(0),
            )
            .map_err(Into::into)
    }

    /// Whether Portcove snapshots managed saved data before a version change.
    /// Per library, on by default, and it travels with the library.
    pub fn automatic_snapshots_enabled(&self) -> Result<bool> {
        let enabled: i64 = self.connection()?.query_row(
            "SELECT automatic_snapshots FROM library_identity WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        Ok(enabled != 0)
    }

    pub fn set_automatic_snapshots(&self, enabled: bool) -> Result<()> {
        let changed = self.connection()?.execute(
            "UPDATE library_identity SET automatic_snapshots=?1 WHERE singleton=1",
            [i64::from(enabled)],
        )?;
        if changed != 1 {
            return Err(PortcoveError::state("library identity is missing"));
        }
        Ok(())
    }

    pub(crate) fn output_roots(&self) -> Result<Vec<OutputRootRecord>> {
        let connection = self.connection()?;
        Self::output_roots_from(&connection)
    }

    pub(crate) fn output_roots_from(connection: &Connection) -> Result<Vec<OutputRootRecord>> {
        let mut statement = connection.prepare(
            "SELECT path, port_id, marker_id, volume_identity
             FROM output_roots ORDER BY path",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(OutputRootRecord {
                path: PathBuf::from(row.get::<_, String>(0)?),
                port_id: row.get(1)?,
                marker_id: row.get(2)?,
                volume_identity: row.get(3)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub(crate) fn output_root(&self, path: &Path) -> Result<Option<OutputRootRecord>> {
        let path = crate::path::unicode(path, "game output root")?;
        self.connection()?
            .query_row(
                "SELECT path, port_id, marker_id, volume_identity
                 FROM output_roots WHERE path=?1",
                [path],
                |row| {
                    Ok(OutputRootRecord {
                        path: PathBuf::from(row.get::<_, String>(0)?),
                        port_id: row.get(1)?,
                        marker_id: row.get(2)?,
                        volume_identity: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub(crate) fn register_output_root(&self, root: &OutputRootRecord) -> Result<()> {
        let path = crate::path::unicode(&root.path, "game output root")?;
        self.connection()?.execute(
            "INSERT INTO output_roots(path, port_id, marker_id, volume_identity, created_at)
             VALUES (?1, ?2, ?3, ?4, unixepoch())",
            params![path, root.port_id, root.marker_id, root.volume_identity],
        )?;
        Ok(())
    }

    pub(crate) fn write_install(
        connection: &Connection,
        install: &InstallRecord,
        staged: bool,
    ) -> Result<()> {
        let pending: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM catalog_downloads WHERE port_id=?1)",
            [&install.port_id],
            |row| row.get(0),
        )?;
        if pending {
            return Err(PortcoveError::conflict(
                "port has a pending manual setup; it cannot acquire a managed installation",
            ));
        }
        crate::retained_build::require_unchanged_install(connection, install)?;
        let path = crate::path::unicode(&install.path, "install")?;
        let selected_executable =
            crate::path::unicode(&install.selected_executable, "selected executable")?;
        connection.execute(
            "INSERT INTO installs(
               id, port_id, version, path, channel, installed_at, verified, staged,
               artifact_name, artifact_sha256, artifact_size, manifest_sha256, selected_executable, runtime_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET
               port_id=excluded.port_id,
               version=excluded.version,
               path=excluded.path,
               channel=excluded.channel,
               installed_at=excluded.installed_at,
               verified=excluded.verified,
               staged=excluded.staged,
               artifact_name=excluded.artifact_name,
               artifact_sha256=excluded.artifact_sha256,
               artifact_size=excluded.artifact_size,
               manifest_sha256=excluded.manifest_sha256,
               selected_executable=excluded.selected_executable,
               runtime_json=excluded.runtime_json",
            params![
                install.id,
                install.port_id,
                install.version,
                path,
                install.channel.to_string(),
                install.installed_at,
                install.verified as i64,
                staged as i64,
                install.artifact.asset_name,
                install.artifact.sha256,
                install.artifact.size,
                install.manifest_sha256,
                selected_executable,
                install.runtime.as_ref().map(serde_json::to_string).transpose()?,
            ],
        )?;
        Ok(())
    }

    pub fn register_install(&self, install: &InstallRecord, activate: bool) -> Result<()> {
        self.register_install_with_external_replacement(install, activate, None)
    }

    /// Publish a separately prepared managed runtime and retire only the exact
    /// reviewed registration in the same transaction. No external path is touched.
    pub(crate) fn register_install_replacing_external(
        &self,
        install: &InstallRecord,
        expected_external_row_sha256: &str,
    ) -> Result<()> {
        self.register_install_with_external_replacement(
            install,
            true,
            Some(expected_external_row_sha256),
        )
    }

    fn register_install_with_external_replacement(
        &self,
        install: &InstallRecord,
        activate: bool,
        expected_external_row_sha256: Option<&str>,
    ) -> Result<()> {
        // Staging or activating while folders are quarantined would select a
        // version the interrupted cleanup may still remove.
        crate::installation_reclamation::require_no_pending_reclamation(self, &install.port_id)?;
        if activate {
            crate::profile_file_preservation::require_idle(self, &install.port_id)?;
        }
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(expected) = expected_external_row_sha256 {
            if !activate || !install.verified {
                return Err(PortcoveError::conflict(
                    "a replacement must be verified and become active at publication",
                ));
            }
            let conflicting_state: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM installs WHERE port_id=?1)
                    OR EXISTS(SELECT 1 FROM catalog_downloads WHERE port_id=?1)
                    OR EXISTS(SELECT 1 FROM launch_sessions WHERE port_id=?1 AND outcome IS NULL)",
                [&install.port_id],
                |row| row.get(0),
            )?;
            if conflicting_state {
                return Err(PortcoveError::conflict(
                    "the current installation, pending setup or running game changed; keep the external copy and review the replacement again",
                ));
            }
            let current: Option<(String, String)> = transaction.query_row(
                "SELECT record_json, retained_catalog_json FROM external_runtime_registrations WHERE port_id=?1",
                [&install.port_id], |row| Ok((row.get(0)?, row.get(1)?)),
            ).optional()?;
            let (record, catalog) = current.ok_or_else(|| {
                PortcoveError::conflict("the reviewed external registration no longer exists")
            })?;
            if external_runtime_row_sha256(&install.port_id, &record, &catalog)? != expected {
                return Err(PortcoveError::conflict(
                    "the external registration changed after review; its files and registration have been preserved",
                ));
            }
            transaction.execute(
                "DELETE FROM external_runtime_registrations WHERE port_id=?1",
                [&install.port_id],
            )?;
        }
        let external_exists: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM external_runtime_registrations WHERE port_id=?1)
                OR EXISTS(SELECT 1 FROM catalog_downloads WHERE port_id=?1)",
            [&install.port_id],
            |row| row.get(0),
        )?;
        if external_exists {
            return Err(PortcoveError::conflict(
                "port has an external runtime registration or pending setup; it cannot acquire a managed install",
            ));
        }
        Self::write_install(&transaction, install, !activate)?;
        transaction.execute(
            "INSERT OR IGNORE INTO port_settings(port_id, channel, update_policy) VALUES (?1, ?2, 'notify')",
            params![install.port_id, install.channel.to_string()],
        )?;
        if activate {
            crate::profile::follow_active_install(self, &transaction, install)?;
            transaction.execute(
                // A pin is bound to its channel; activation that changes the
                // channel ends it, exactly as choosing another channel does.
                "UPDATE port_settings SET
                   previous_install_id = CASE WHEN active_install_id = ?2 THEN previous_install_id ELSE active_install_id END,
                   active_install_id = ?2,
                   exact_release_json = CASE WHEN channel = ?3 THEN exact_release_json ELSE NULL END,
                   channel = ?3
                 WHERE port_id = ?1",
                params![install.port_id, install.id, install.channel.to_string()],
            )?;
            transaction.execute(
                "UPDATE installs SET staged=0 WHERE port_id=?1",
                [install.port_id.as_str()],
            )?;
        } else {
            transaction.execute(
                "UPDATE installs SET staged = CASE WHEN id=?2 THEN 1 ELSE 0 END WHERE port_id=?1",
                params![install.port_id, install.id],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub(crate) fn update_install_manifest(&self, install: &InstallRecord) -> Result<()> {
        let mut connection = self.connection()?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        crate::retained_build::require_unchanged_install(&transaction, install)?;
        let path = crate::path::unicode(&install.path, "install")?;
        let selected_executable =
            crate::path::unicode(&install.selected_executable, "selected executable")?;
        let changed = transaction.execute(
            "UPDATE installs SET
               verified=?1, manifest_sha256=?2, selected_executable=?3, runtime_json=?4
             WHERE id=?5 AND port_id=?6 AND path=?7 AND artifact_sha256=?8",
            params![
                install.verified as i64,
                install.manifest_sha256,
                selected_executable,
                install
                    .runtime
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()?,
                install.id,
                install.port_id,
                path,
                install.artifact.sha256,
            ],
        )?;
        if changed != 1 {
            return Err(PortcoveError::conflict(
                "install changed while its setup manifest was being committed",
            )
            .detail("install_id", &install.id));
        }
        transaction.commit()?;
        Ok(())
    }

    /// Publish a prepared derivative without discarding a separately staged update.
    ///
    /// Rollback must keep reaching the last working version. When the replaced
    /// active installation is the preparation's own unprepared source
    /// (`source_unprepared`) and a rollback version already exists, that version
    /// stays the rollback target: the unprepared source is superseded by its own
    /// prepared copy and stays tracked like any other superseded installation.
    /// With no earlier version, the source becomes the rollback target as before.
    pub(crate) fn register_prepared_install(
        &self,
        install: &InstallRecord,
        original_id: &str,
        source_unprepared: bool,
    ) -> Result<()> {
        crate::profile_file_preservation::require_idle(self, &install.port_id)?;
        crate::installation_reclamation::require_no_pending_reclamation(self, &install.port_id)?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let current: Option<String> = transaction.query_row(
            "SELECT active_install_id FROM port_settings WHERE port_id=?1",
            [&install.port_id],
            |row| row.get(0),
        )?;
        if !current
            .as_deref()
            .is_some_and(|id| id == original_id || id == install.id)
        {
            return Err(PortcoveError::conflict(
                "active installation changed before preparation publication",
            ));
        }
        Self::write_install(&transaction, install, false)?;
        crate::profile::follow_active_install(self, &transaction, install)?;
        transaction.execute(
            "UPDATE port_settings SET
               previous_install_id=CASE
                 WHEN active_install_id=?2 THEN previous_install_id
                 WHEN ?4 AND active_install_id=?3 AND previous_install_id IS NOT NULL
                   THEN previous_install_id
                 ELSE active_install_id END,
               active_install_id=?2 WHERE port_id=?1",
            params![install.port_id, install.id, original_id, source_unprepared],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn status(&self, port_id: &str, default_channel: ReleaseChannel) -> Result<PortStatus> {
        self.statuses_with_metrics(&[(port_id.to_owned(), default_channel)])?
            .0
            .into_iter()
            .next()
            .ok_or_else(|| PortcoveError::state("status read model returned no row"))
    }

    pub(crate) fn external_runtime_with_port(
        &self,
        port_id: &str,
    ) -> Result<Option<(ExternalRuntimeRecord, Catalog)>> {
        Self::external_runtime_with_port_from(&self.connection()?, port_id)
    }

    pub(crate) fn external_runtime_with_port_from(
        connection: &Connection,
        port_id: &str,
    ) -> Result<Option<(ExternalRuntimeRecord, Catalog)>> {
        let row = connection
            .query_row(
                "SELECT record_json, retained_catalog_json FROM external_runtime_registrations
             WHERE port_id=?1",
                [port_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        row.map(|(record, catalog)| {
            let record: ExternalRuntimeRecord = serde_json::from_str(&record)?;
            let catalog = decode_external_catalog(&catalog, port_id)?;
            if record.port_id != port_id || catalog.listing(port_id).is_err() {
                return Err(PortcoveError::state(
                    "retained external runtime has a mismatched port identity",
                ));
            }
            check_external_preferences_binding(&record, &catalog)?;
            Ok((record, catalog))
        })
        .transpose()
    }

    pub(crate) fn external_runtime_port_ids_from(connection: &Connection) -> Result<Vec<String>> {
        let mut statement = connection.prepare(
            "SELECT port_id FROM external_runtime_registrations ORDER BY port_id LIMIT 10001",
        )?;
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if ids.len() > 10_000 {
            return Err(PortcoveError::unsupported(
                "registered listing directory exceeds its entry limit",
            ));
        }
        Ok(ids)
    }

    pub(crate) fn external_runtime_relink_state(
        &self,
        port_id: &str,
    ) -> Result<Option<ExternalRuntimeRelinkState>> {
        let row = self.connection()?.query_row(
            "SELECT record_json, retained_catalog_json FROM external_runtime_registrations WHERE port_id=?1",
            [port_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        ).optional()?;
        row.map(|(record_json, catalog_json)| {
            let row_sha256 = external_runtime_row_sha256(port_id, &record_json, &catalog_json)?;
            let record: ExternalRuntimeRecord = serde_json::from_str(&record_json)?;
            let catalog = decode_external_catalog(&catalog_json, port_id)?;
            if record.port_id != port_id || catalog.listing(port_id).is_err() {
                return Err(PortcoveError::state(
                    "retained external runtime has a mismatched port identity",
                ));
            }
            check_external_preferences_binding(&record, &catalog)?;
            Ok(ExternalRuntimeRelinkState {
                record,
                catalog,
                row_sha256,
            })
        })
        .transpose()
    }

    /// Read retained browsing metadata without allocating an oversized SQLite
    /// value in Rust. This is not runtime verification or registration authority.
    pub(crate) fn external_runtime_with_port_bounded(
        &self,
        port_id: &str,
        budget: &mut u64,
    ) -> Result<Option<(ExternalRuntimeRecord, Catalog)>> {
        if *budget == 0 {
            return Err(PortcoveError::unsupported(
                "browsing metadata budget reached",
            ));
        }
        let connection = self.connection().inspect_err(|_| {
            *budget = budget.saturating_sub((*budget).min(MAX_RETAINED_REGISTRATION_BYTES));
        })?;
        Self::external_runtime_with_port_bounded_from(&connection, port_id, budget)
    }

    pub(crate) fn external_runtime_with_port_bounded_from(
        connection: &Connection,
        port_id: &str,
        budget: &mut u64,
    ) -> Result<Option<(ExternalRuntimeRecord, Catalog)>> {
        let ceiling = (*budget).min(MAX_RETAINED_REGISTRATION_BYTES);
        if ceiling == 0 {
            return Err(PortcoveError::unsupported(
                "browsing metadata budget reached",
            ));
        }
        let row = connection.query_row(
            "SELECT CASE WHEN length(CAST(record_json AS BLOB)) + length(CAST(retained_catalog_json AS BLOB)) <= ?2 THEN record_json END,
                    CASE WHEN length(CAST(record_json AS BLOB)) + length(CAST(retained_catalog_json AS BLOB)) <= ?2 THEN retained_catalog_json END
             FROM external_runtime_registrations WHERE port_id=?1",
            rusqlite::params![port_id, ceiling as i64],
            |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, Option<String>>(1)?)),
        ).optional();
        let row = match row {
            Ok(row) => row,
            Err(error) => {
                // A prior column may already have been copied before a later
                // column's storage-type conversion or query fails.
                *budget = budget.saturating_sub(ceiling);
                return Err(error.into());
            }
        };
        let (record, catalog) = match row {
            Some((Some(record), Some(catalog))) => (record, catalog),
            Some(_) => {
                *budget = budget.saturating_sub(ceiling);
                return Err(PortcoveError::unsupported(
                    "retained browsing metadata is oversized",
                ));
            }
            None => return Ok(None),
        };
        *budget = budget.saturating_sub((record.len() + catalog.len()) as u64);
        let record: ExternalRuntimeRecord = serde_json::from_str(&record)?;
        let catalog = decode_external_catalog(&catalog, port_id)?;
        if record.port_id != port_id || catalog.listing(port_id).is_err() {
            return Err(PortcoveError::state(
                "retained browsing metadata has a mismatched port identity",
            ));
        }
        check_external_preferences_binding(&record, &catalog)?;
        Ok(Some((record, catalog)))
    }

    pub(crate) fn has_personal_registration_candidates_from(
        connection: &Connection,
    ) -> Result<bool> {
        Ok(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM external_runtime_registrations
                WHERE port_id GLOB 'github-[0-9]*')",
            [],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn personal_runtime_for_canonical_from(
        connection: &Connection,
        catalog: &Catalog,
        port_id: &str,
        budget: &mut u64,
    ) -> Result<Option<String>> {
        let Some(repository_id) = catalog
            .listing(port_id)
            .ok()
            .and_then(crate::PortListing::observed_github_repository_id)
        else {
            return Ok(None);
        };
        let personal_id = format!("github-{repository_id}");
        if personal_id == port_id {
            return Ok(None);
        }
        let Some((record, retained)) =
            Self::external_runtime_with_port_bounded_from(connection, &personal_id, budget)?
        else {
            return Ok(None);
        };
        let same_port = record.user_selected.is_some()
            && catalog
                .canonical_for_private_github_listing(retained.listing(&personal_id)?)
                .is_some_and(|canonical| canonical.id == port_id);
        Ok(same_port.then_some(personal_id))
    }

    pub(crate) fn require_no_associated_personal_runtime(
        connection: &Connection,
        catalog: &Catalog,
        port_id: &str,
    ) -> Result<()> {
        let mut budget = MAX_RETAINED_REGISTRATION_BYTES;
        if let Some(personal_id) =
            Self::personal_runtime_for_canonical_from(connection, catalog, port_id, &mut budget)?
        {
            return Err(PortcoveError::conflict(
                "This port already has a personal registration. Use it or remove the registration before selecting another installation.",
            )
            .detail("existing_port_id", personal_id));
        }
        Ok(())
    }

    pub(crate) fn require_no_associated_personal_runtime_from_current(
        connection: &Connection,
        port_id: &str,
    ) -> Result<()> {
        if Self::has_personal_registration_candidates_from(connection)? {
            let (catalog, _) = crate::catalog_store::load_catalog_from(connection, Self::now())?;
            Self::require_no_associated_personal_runtime(connection, &catalog, port_id)?;
        }
        Ok(())
    }

    pub(crate) fn register_external_runtime(
        &self,
        record: &ExternalRuntimeRecord,
        retained_catalog: &Catalog,
    ) -> Result<()> {
        self.register_external_runtime_finishing_setup(record.clone(), retained_catalog, None)
            .map(|_| ())
    }

    pub(crate) fn register_external_runtime_finishing_setup(
        &self,
        record: ExternalRuntimeRecord,
        retained_catalog: &Catalog,
        pending: Option<(&str, &str)>,
    ) -> Result<ExternalRuntimeRecord> {
        self.register_external_runtime_from_selection(record, retained_catalog, pending, false)
    }

    pub(crate) fn register_personal_runtime(
        &self,
        record: ExternalRuntimeRecord,
        retained_catalog: &Catalog,
    ) -> Result<ExternalRuntimeRecord> {
        self.register_external_runtime_from_selection(record, retained_catalog, None, true)
    }

    fn register_external_runtime_from_selection(
        &self,
        mut record: ExternalRuntimeRecord,
        retained_catalog: &Catalog,
        pending: Option<(&str, &str)>,
        personal: bool,
    ) -> Result<ExternalRuntimeRecord> {
        let retained_listing = retained_catalog.listing(&record.port_id).map_err(|_| {
            PortcoveError::state("external runtime and retained port identities differ")
        })?;
        check_external_preferences_binding(&record, retained_catalog)?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if personal {
            let (catalog, _) = crate::catalog_store::load_catalog_from(&transaction, Self::now())?;
            catalog.require_personal_project_unlisted(retained_listing)?;
            Self::require_no_legacy_personal_project_registration(&transaction, retained_listing)?;
        } else if pending.is_none() {
            Self::require_no_associated_personal_runtime_from_current(
                &transaction,
                &record.port_id,
            )?;
        }
        let existing: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM external_runtime_registrations WHERE port_id=?1)
                    OR EXISTS(SELECT 1 FROM installs WHERE port_id=?1)",
            [&record.port_id],
            |row| row.get(0),
        )?;
        if existing {
            return Err(PortcoveError::conflict(
                "port already has a managed install or external runtime registration",
            ));
        }
        let pending_row: Option<(String, String)> = transaction
            .query_row(
                "SELECT pending_id,record_json FROM catalog_downloads WHERE port_id=?1",
                [&record.port_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        record.setup_download = match (pending, pending_row.as_ref()) {
            (None, None) => None,
            (Some((expected_id, expected_json)), Some((id, json)))
                if id == expected_id && json == expected_json && record.user_selected.is_some() =>
            {
                Some(serde_json::from_str::<crate::PendingSetupRecord>(json)?.into_setup_download())
            }
            _ => {
                return Err(PortcoveError::conflict(
                    "pending setup changed after the selected executable was reviewed",
                ));
            }
        };
        transaction.execute(
            "INSERT INTO external_runtime_registrations
             (port_id, record_json, retained_catalog_json, registered_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                record.port_id,
                serde_json::to_string(&record)?,
                encode_external_catalog(retained_catalog, &record.port_id)?,
                record.registered_at,
            ],
        )?;
        if let Some((id, json)) = pending {
            let changed = transaction.execute(
                "DELETE FROM catalog_downloads WHERE port_id=?1 AND pending_id=?2 AND record_json=?3",
                params![record.port_id, id, json],
            )?;
            if changed != 1 {
                return Err(PortcoveError::conflict(
                    "pending setup changed during registration",
                ));
            }
        }
        transaction.commit()?;
        Ok(record)
    }

    pub(crate) fn require_no_legacy_personal_project_registration(
        connection: &Connection,
        proposed: &crate::PortListing,
    ) -> Result<()> {
        let repository_id = proposed.admitted_github_repository_id().ok_or_else(|| {
            PortcoveError::verification("personal registration requires a stable repository ID")
        })?;
        let mut budget = MAX_RETAINED_REGISTRATION_BYTES;
        for id in Self::external_runtime_port_ids_from(connection)? {
            if id == proposed.id
                || portcove_listing_carrier::admitted_github_repository_id(&id).is_some()
            {
                continue;
            }
            if let Some((_, retained)) =
                Self::external_runtime_with_port_bounded_from(connection, &id, &mut budget)?
                && retained.listing(&id)?.observed_github_repository_id() == Some(repository_id)
            {
                return Err(PortcoveError::conflict(
                    "This project already has a registration in this library. Keep or review that existing entry.",
                ));
            }
        }
        Ok(())
    }

    /// Replace location and freshly acknowledged preferences only. Preserve the
    /// registration identity, admitted artifact, original admission time, and
    /// exact retained catalog/envelope bytes, including historical reader fences.
    pub(crate) fn relink_external_runtime(
        &self,
        port_id: &str,
        expected_row_sha256: &str,
        proposed: &crate::ExternalRuntimePreview,
    ) -> Result<ExternalRuntimeRecord> {
        self.relink_external_runtime_selection(port_id, expected_row_sha256, proposed, false, None)
    }

    /// Publish a reviewed replacement launch target and consume only its exact
    /// setup reminder in the same transaction. Both external trees stay untouched.
    pub(crate) fn relink_user_selected_runtime(
        &self,
        port_id: &str,
        expected_row_sha256: &str,
        proposed: &crate::ExternalRuntimePreview,
        pending: Option<(&str, &str)>,
    ) -> Result<ExternalRuntimeRecord> {
        self.relink_external_runtime_selection(
            port_id,
            expected_row_sha256,
            proposed,
            true,
            pending,
        )
    }

    fn relink_external_runtime_selection(
        &self,
        port_id: &str,
        expected_row_sha256: &str,
        proposed: &crate::ExternalRuntimePreview,
        user_selected: bool,
        pending: Option<(&str, &str)>,
    ) -> Result<ExternalRuntimeRecord> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row: Option<(String, String)> = transaction.query_row(
            "SELECT record_json, retained_catalog_json FROM external_runtime_registrations WHERE port_id=?1",
            [port_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?;
        let (record_json, catalog_json) = row.ok_or_else(|| {
            PortcoveError::not_found("external runtime registration no longer exists")
        })?;
        if external_runtime_row_sha256(port_id, &record_json, &catalog_json)? != expected_row_sha256
        {
            return Err(PortcoveError::conflict(
                "external runtime registration changed after review",
            ));
        }
        let mut record: ExternalRuntimeRecord = serde_json::from_str(&record_json)?;
        let catalog = decode_external_catalog(&catalog_json, port_id)?;
        check_external_preferences_binding(&record, &catalog)?;
        if user_selected {
            crate::external_runtime::check_user_selected_identity(&record)?;
            if record.port_id != port_id
                || proposed.port_id != port_id
                || proposed.version != record.version
                || !proposed.archive_sha256.is_empty()
                || !proposed.immutable_tree_sha256.is_empty()
                || proposed.shared_preferences.is_some()
                || proposed.user_selected.is_none()
                || !proposed.path.is_absolute()
                || !proposed.executable.is_absolute()
            {
                return Err(PortcoveError::verification(
                    "selected-runtime relinking cannot change ownership or trust",
                ));
            }
        } else {
            let port = catalog.port(port_id)?;
            let spec = port
                .release
                .user_prepared
                .get(&record.platform)
                .ok_or_else(|| {
                    PortcoveError::verification(
                        "retained external runtime has no platform contract",
                    )
                })?;
            if record.port_id != port_id
                || proposed.port_id != port_id
                || port.release.provider != crate::ReleaseSource::UserPrepared
                || record.version != spec.version
                || proposed.version != record.version
                || !record
                    .archive_sha256
                    .eq_ignore_ascii_case(&spec.archive_sha256)
                || !record
                    .immutable_tree_sha256
                    .eq_ignore_ascii_case(&spec.immutable_tree_sha256)
                || !proposed
                    .archive_sha256
                    .eq_ignore_ascii_case(&record.archive_sha256)
                || !proposed
                    .immutable_tree_sha256
                    .eq_ignore_ascii_case(&record.immutable_tree_sha256)
                || !proposed.path.is_absolute()
            {
                return Err(PortcoveError::verification(
                    "folder relinking cannot change the retained runtime identity",
                ));
            }
            crate::external_runtime::require_retained_executable_path(
                &record.path,
                &record.executable,
                &spec.executable,
            )?;
            crate::external_runtime::require_retained_executable_path(
                &proposed.path,
                &proposed.executable,
                &spec.executable,
            )?;
            if record.user_selected.is_some() || proposed.user_selected.is_some() {
                return Err(PortcoveError::verification(
                    "accepted-package relinking cannot change execution trust",
                ));
            }
        }
        let (active_launch, managed_install): (bool, bool) = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM launch_sessions WHERE port_id=?1 AND outcome IS NULL),
                    EXISTS(SELECT 1 FROM installs WHERE port_id=?1)",
            [port_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if active_launch {
            return Err(PortcoveError::conflict(
                "close the game and resolve its pending launch before changing its folder",
            ));
        }
        if managed_install {
            return Err(PortcoveError::conflict(
                "port already has a managed installation",
            ));
        }
        let pending_row: Option<(String, String)> = transaction
            .query_row(
                "SELECT pending_id,record_json FROM catalog_downloads WHERE port_id=?1",
                [port_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match (pending, pending_row.as_ref()) {
            (None, None) => {}
            (Some((expected_id, expected_json)), Some((id, json)))
                if user_selected && id == expected_id && json == expected_json =>
            {
                record.setup_download = Some(
                    serde_json::from_str::<crate::PendingSetupRecord>(json)?.into_setup_download(),
                );
            }
            _ => {
                return Err(PortcoveError::conflict(
                    "pending setup changed after the replacement was reviewed",
                ));
            }
        }
        record.path = proposed.path.clone();
        record.executable = proposed.executable.clone();
        record.user_selected = proposed.user_selected.clone();
        record.shared_preferences = proposed
            .shared_preferences
            .as_ref()
            .map(|review| review.binding.clone());
        check_external_preferences_binding(&record, &catalog)?;
        let changed = transaction.execute(
            "UPDATE external_runtime_registrations SET record_json=?2 WHERE port_id=?1",
            params![port_id, serde_json::to_string(&record)?],
        )?;
        if changed != 1 {
            return Err(PortcoveError::conflict(
                "external runtime registration changed before publication",
            ));
        }
        if let Some((id, json)) = pending {
            let changed = transaction.execute(
                "DELETE FROM catalog_downloads WHERE port_id=?1 AND pending_id=?2 AND record_json=?3",
                params![port_id, id, json],
            )?;
            if changed != 1 {
                return Err(PortcoveError::conflict(
                    "pending setup changed during replacement",
                ));
            }
        }
        transaction.commit()?;
        Ok(record)
    }

    pub(crate) fn remove_external_runtime(&self, expected: &ExternalRuntimeRecord) -> Result<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current: Option<String> = transaction
            .query_row(
                "SELECT record_json FROM external_runtime_registrations WHERE port_id=?1",
                [&expected.port_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(current) = current else {
            return Err(PortcoveError::not_found(
                "external runtime registration no longer exists",
            ));
        };
        if serde_json::from_str::<ExternalRuntimeRecord>(&current)?.id != expected.id
            || current != serde_json::to_string(expected)?
        {
            return Err(PortcoveError::conflict(
                "external runtime registration changed after review",
            ));
        }
        let active_launch: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM launch_sessions
             WHERE port_id=?1 AND outcome IS NULL)",
            [&expected.port_id],
            |row| row.get(0),
        )?;
        if active_launch {
            return Err(PortcoveError::conflict(
                "external runtime has an active launch session",
            ));
        }
        transaction.execute(
            "DELETE FROM external_runtime_registrations WHERE port_id=?1",
            [&expected.port_id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    // Missing active pointers do not make retained files or setup progress fresh.
    pub(crate) fn port_state_footprints(
        connection: &Connection,
        port_ids: &[String],
    ) -> Result<(HashSet<String>, usize)> {
        let mut occupied = HashSet::new();
        let mut queries = 0;
        for ids in port_ids.chunks(status_ports_per_query(connection)?) {
            let values = std::iter::repeat_n("(?)", ids.len())
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "WITH requested(port_id) AS (VALUES {values})
                 SELECT port_id FROM requested AS request
                 WHERE EXISTS (SELECT 1 FROM port_settings WHERE port_id=request.port_id)
                    OR EXISTS (SELECT 1 FROM installs WHERE port_id=request.port_id)
                    OR EXISTS (SELECT 1 FROM external_runtime_registrations WHERE port_id=request.port_id)
                    OR EXISTS (SELECT 1 FROM catalog_downloads WHERE port_id=request.port_id)"
            );
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(ids), |row| row.get::<_, String>(0))?;
            for row in rows {
                occupied.insert(row?);
            }
            queries += 1;
        }
        Ok((occupied, queries))
    }

    pub(crate) fn statuses_with_metrics(
        &self,
        ports: &[(String, ReleaseChannel)],
    ) -> Result<(Vec<PortStatus>, StatusReadMetrics)> {
        let connection = self.connection()?;
        self.statuses_from_with_metrics(&connection, ports)
    }

    pub(crate) fn statuses_from_with_metrics(
        &self,
        connection: &Connection,
        ports: &[(String, ReleaseChannel)],
    ) -> Result<(Vec<PortStatus>, StatusReadMetrics)> {
        self.statuses_from_with_metrics_and_barrier(connection, ports, || {})
    }

    pub(crate) fn statuses_from_with_metrics_and_barrier(
        &self,
        connection: &Connection,
        ports: &[(String, ReleaseChannel)],
        after_settings: impl FnOnce(),
    ) -> Result<(Vec<PortStatus>, StatusReadMetrics)> {
        self.statuses_from_with_archive_inventory(connection, ports, after_settings, false)
    }

    pub(crate) fn statuses_from_with_acquisitions_and_barrier(
        &self,
        connection: &Connection,
        ports: &[(String, ReleaseChannel)],
        after_settings: impl FnOnce(),
    ) -> Result<(Vec<PortStatus>, StatusReadMetrics)> {
        self.statuses_from_with_archive_inventory(connection, ports, after_settings, true)
    }

    fn statuses_from_with_archive_inventory(
        &self,
        connection: &Connection,
        ports: &[(String, ReleaseChannel)],
        after_settings: impl FnOnce(),
        include_acquisition_owners: bool,
    ) -> Result<(Vec<PortStatus>, StatusReadMetrics)> {
        let mut metrics = StatusReadMetrics::default();
        if ports.is_empty() && !include_acquisition_owners {
            return Ok((Vec::new(), metrics));
        }
        metrics.record_query();
        let acquisitions = crate::operation::acquisition::views_from(connection)?;
        let mut ports = ports.to_vec();
        if include_acquisition_owners {
            let mut missing = acquisitions
                .values()
                .filter(|view| !ports.iter().any(|(id, _)| id == &view.port_id))
                .map(|view| (view.port_id.clone(), view.release.channel))
                .collect::<Vec<_>>();
            missing.sort_by(|left, right| left.0.cmp(&right.0));
            ports.extend(missing);
        }
        let mut port_ids = ports
            .iter()
            .map(|(port_id, _)| port_id.clone())
            .collect::<Vec<_>>();
        port_ids.sort_unstable();
        port_ids.dedup();
        let ports_per_query = status_ports_per_query(connection)?;

        let mut settings = HashMap::new();
        let mut carry_outcomes = HashMap::new();
        for port_ids in port_ids.chunks(ports_per_query) {
            metrics.record_query();
            let sql = format!(
                "SELECT s.port_id, s.channel, s.update_policy, s.active_install_id,
                        s.previous_install_id, s.exact_release_json, c.from_install_id, c.outcome
                 FROM port_settings s
                 LEFT JOIN carried_file_outcomes c ON c.port_id=s.port_id
                    AND c.to_install_id=s.active_install_id AND c.format={}
                    AND typeof(c.outcome)='text'
                    AND typeof(c.from_install_id)='text'
                    AND length(CAST(c.outcome AS BLOB)) <= 65536
                    AND length(CAST(c.from_install_id AS BLOB)) BETWEEN 1 AND 4096
                 WHERE s.port_id IN ({})",
                crate::carry_ledger::ROW_FORMAT,
                sql_placeholders(port_ids.len()),
            );
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(port_ids), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    (
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                    ),
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                ))
            })?;
            for row in rows {
                let (port_id, setting, from, outcome) = row?;
                metrics.settings_row_count += 1;
                if let (Some(from), Some(outcome)) = (from, outcome)
                    && let Some(outcome) = crate::carried_files::decode_outcome(&outcome)
                {
                    carry_outcomes.insert(port_id.clone(), (from, outcome));
                }
                settings.insert(port_id, setting);
            }
        }
        after_settings();

        let mut installs = HashMap::new();
        let mut staged = HashMap::new();
        for port_ids in port_ids.chunks(ports_per_query) {
            metrics.record_query();
            let placeholders = sql_placeholders(port_ids.len());
            let sql = format!(
                "SELECT id, port_id, version, path, channel, installed_at, verified, staged,
                        artifact_name, artifact_sha256, artifact_size, manifest_sha256,
                        selected_executable, runtime_json
                 FROM installs
                 WHERE port_id IN ({placeholders})
                    OR id IN (
                        SELECT active_install_id FROM port_settings
                        WHERE port_id IN ({placeholders})
                        UNION
                        SELECT previous_install_id FROM port_settings
                        WHERE port_id IN ({placeholders})
                    )
                 ORDER BY installed_at DESC, rowid DESC"
            );
            let mut statement = connection.prepare(&sql)?;
            let parameters = port_ids
                .iter()
                .chain(port_ids.iter())
                .chain(port_ids.iter());
            let rows =
                statement.query_map(params_from_iter(parameters), StoredInstallRow::from_row)?;
            for row in rows {
                let install = row?.into_record()?;
                metrics.install_row_count += 1;
                let id = install.id.clone();
                let port_id = install.port_id.clone();
                if install.staged {
                    staged.entry(port_id).or_insert_with(|| id.clone());
                }
                installs.insert(id, install);
            }
        }

        let mut launch_history = HashMap::new();
        let mut external_runtimes = HashMap::new();
        for port_ids in port_ids.chunks(ports_per_query) {
            metrics.record_query();
            let sql = format!(
                "SELECT port_id, record_json FROM external_runtime_registrations
                 WHERE port_id IN ({})",
                sql_placeholders(port_ids.len())
            );
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(port_ids), |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (port_id, json) = row?;
                let record: ExternalRuntimeRecord = serde_json::from_str(&json)?;
                if record.port_id != port_id {
                    return Err(PortcoveError::state(
                        "external runtime record has a mismatched port identity",
                    ));
                }
                metrics.external_runtime_row_count += 1;
                external_runtimes.insert(port_id, record);
            }
        }

        for port_ids in port_ids.chunks(ports_per_query) {
            metrics.record_query();
            let sql = format!(
                "SELECT port_id, last_launched_at, successful_launches FROM launch_history
                 WHERE port_id IN ({})",
                sql_placeholders(port_ids.len())
            );
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(port_ids), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    (row.get::<_, i64>(1)?, row.get::<_, i64>(2)?),
                ))
            })?;
            for row in rows {
                let (port_id, history) = row?;
                metrics.launch_history_row_count += 1;
                launch_history.insert(port_id, history);
            }
        }

        let mut update_snapshots = HashMap::new();
        for port_ids in port_ids.chunks(ports_per_query) {
            metrics.record_query();
            let sql = format!(
                "SELECT port_id, check_json, checked_at FROM update_snapshots
                 WHERE port_id IN ({})",
                sql_placeholders(port_ids.len())
            );
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(port_ids), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?;
            for row in rows {
                let (port_id, json, checked_at) = row?;
                metrics.update_snapshot_row_count += 1;
                update_snapshots.insert(
                    port_id,
                    UpdateSnapshot {
                        checked_at,
                        check: serde_json::from_str(&json)?,
                    },
                );
            }
        }

        let statuses = ports
            .iter()
            .map(|(port_id, default_channel)| {
                let stored = settings.get(port_id);
                let channel = stored
                    .map(|value| value.0.parse())
                    .transpose()?
                    .unwrap_or(*default_channel);
                let update_policy = stored
                    .map(|value| value.1.parse())
                    .transpose()?
                    .unwrap_or(UpdatePolicy::Notify);
                let active = stored
                    .and_then(|value| value.2.as_ref())
                    .and_then(|id| installs.get(id))
                    .cloned();
                let previous = stored
                    .and_then(|value| value.3.as_ref())
                    .and_then(|id| installs.get(id))
                    .cloned();
                let staged = staged.get(port_id).and_then(|id| installs.get(id)).cloned();
                let history = launch_history.get(port_id).copied();
                let carried_files = active.as_ref().and_then(|target| {
                    let (from_id, outcome) = carry_outcomes.get(port_id)?;
                    if target.port_id != *port_id || from_id == &target.id {
                        return None;
                    }
                    let source = installs
                        .get(from_id)
                        .filter(|source| source.port_id == *port_id);
                    Some(crate::CarriedFilesStatus {
                        from_install_id: from_id.clone(),
                        to_install_id: target.id.clone(),
                        from_version: source.map(|source| source.version.clone()),
                        from_path: source.map(|source| source.path.clone()),
                        to_version: target.version.clone(),
                        to_path: target.path.clone(),
                        outcome: outcome.clone(),
                    })
                });
                // One unusable pin holds only its own port.
                let (exact_release, exact_release_hold) =
                    match crate::ExactReleaseSelection::decode_or_hold(
                        port_id,
                        channel,
                        stored.and_then(|settings| settings.4.as_deref()),
                    ) {
                        Ok(pin) => (pin, None),
                        Err(hold) => (None, Some(hold)),
                    };
                Ok(PortStatus {
                    pending_reclamation: crate::installation_reclamation::pending_reclamation(
                        self, port_id,
                    )?,
                    carried_files,
                    acquisition: acquisitions.get(port_id).cloned(),
                    port_id: port_id.clone(),
                    user_data_root: Some(self.user_dir(port_id)),
                    channel,
                    exact_release,
                    exact_release_hold,
                    update_policy,
                    active,
                    external_runtime: external_runtimes.get(port_id).cloned(),
                    previous,
                    staged,
                    last_launched_at: history.map(|value| value.0),
                    successful_launches: history.map_or(0, |value| value.1.max(0) as u64),
                    readiness: None,
                    last_update_check: update_snapshots.get(port_id).cloned(),
                    external_upstream_release: None,
                    definition_operations: Vec::new(),
                    port_actions: Vec::new(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok((statuses, metrics))
    }

    pub(crate) fn install_by_id(
        connection: &Connection,
        id: Option<&str>,
    ) -> Result<Option<InstallRecord>> {
        let Some(id) = id else { return Ok(None) };
        let raw = connection
            .query_row(
                "SELECT id, port_id, version, path, channel, installed_at, verified, staged,
                    artifact_name, artifact_sha256, artifact_size, manifest_sha256,
                    selected_executable, runtime_json
             FROM installs WHERE id=?1",
                [id],
                StoredInstallRow::from_row,
            )
            .optional()?;
        raw.map(StoredInstallRow::into_record).transpose()
    }

    pub fn install_by_version(
        &self,
        port_id: &str,
        version: &str,
    ) -> Result<Option<InstallRecord>> {
        let connection = self.connection()?;
        let id: Option<String> = connection
            .query_row(
                "SELECT id FROM installs
                 WHERE port_id=?1 AND version=?2
                 ORDER BY installed_at DESC LIMIT 1",
                params![port_id, version],
                |row| row.get(0),
            )
            .optional()?;
        Self::install_by_id(&connection, id.as_deref())
    }

    pub fn install_by_artifact(
        &self,
        port_id: &str,
        artifact_sha256: &str,
        runtime: Option<&crate::RuntimeIdentity>,
    ) -> Result<Option<InstallRecord>> {
        let connection = self.connection()?;
        let id: Option<String> = connection
            .query_row(
                "SELECT id FROM installs
                 WHERE port_id=?1 AND lower(artifact_sha256)=lower(?2) AND runtime_json IS ?3
                 ORDER BY installed_at DESC LIMIT 1",
                params![
                    port_id,
                    artifact_sha256,
                    runtime.map(serde_json::to_string).transpose()?
                ],
                |row| row.get(0),
            )
            .optional()?;
        Self::install_by_id(&connection, id.as_deref())
    }

    pub(crate) fn all_installs(&self) -> Result<Vec<InstallRecord>> {
        let connection = self.connection()?;
        let (installs, metrics) = Self::installs_from_with_metrics(&connection)?;
        tracing::debug!(
            install_count = installs.len(),
            sqlite_query_count = metrics.sqlite_query_count,
            "loaded install inventory"
        );
        Ok(installs)
    }

    pub(crate) fn installs_from(connection: &Connection) -> Result<Vec<InstallRecord>> {
        Ok(Self::installs_from_with_metrics(connection)?.0)
    }

    fn installs_from_with_metrics(
        connection: &Connection,
    ) -> Result<(Vec<InstallRecord>, StatusReadMetrics)> {
        let mut metrics = StatusReadMetrics::default();
        metrics.record_query();
        let mut statement = connection.prepare(
            "SELECT id, port_id, version, path, channel, installed_at, verified, staged,
                    artifact_name, artifact_sha256, artifact_size, manifest_sha256,
                    selected_executable, runtime_json
             FROM installs
             ORDER BY rowid",
        )?;
        let rows = statement.query_map([], StoredInstallRow::from_row)?;
        let installs = rows
            .map(|row| {
                row.map_err(Into::into)
                    .and_then(StoredInstallRow::into_record)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok((installs, metrics))
    }

    pub(crate) fn installs_for_port(&self, port_id: &str) -> Result<Vec<InstallRecord>> {
        Self::installs_for_port_from(&self.connection()?, port_id)
    }

    pub(crate) fn installs_for_port_from(
        connection: &Connection,
        port_id: &str,
    ) -> Result<Vec<InstallRecord>> {
        let mut statement = connection.prepare(
            "SELECT id, port_id, version, path, channel, installed_at, verified, staged,
                    artifact_name, artifact_sha256, artifact_size, manifest_sha256,
                    selected_executable, runtime_json
             FROM installs WHERE port_id=?1 ORDER BY rowid",
        )?;
        let rows = statement.query_map([port_id], StoredInstallRow::from_row)?;
        rows.map(|row| {
            row.map_err(Into::into)
                .and_then(StoredInstallRow::into_record)
        })
        .collect()
    }

    pub(crate) fn port_install_paths(&self, port_id: &str) -> Result<Vec<PathBuf>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT path FROM installs
             WHERE port_id=?1
             ORDER BY rowid",
        )?;
        let rows = statement.query_map([port_id], |row| row.get::<_, String>(0))?;
        rows.map(|row| row.map(PathBuf::from).map_err(Into::into))
            .collect()
    }

    pub fn rollback(&self, port_id: &str) -> Result<InstallRecord> {
        crate::profile_file_preservation::require_idle(self, port_id)?;
        crate::installation_reclamation::require_no_pending_reclamation(self, port_id)?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let (active_id, previous_id): (Option<String>, Option<String>) = transaction
            .query_row(
                "SELECT active_install_id, previous_install_id FROM port_settings WHERE port_id=?1",
                [port_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| PortcoveError::not_found(format!("{port_id} is not installed")))?;
        let previous_id = previous_id.ok_or_else(|| {
            PortcoveError::not_found(format!("{port_id} has no rollback version"))
        })?;
        let previous = Self::install_by_id(&transaction, Some(&previous_id))?
            .ok_or_else(|| PortcoveError::state("rollback target disappeared"))?;
        crate::profile::follow_active_install(self, &transaction, &previous)?;
        transaction.execute(
            "UPDATE port_settings SET active_install_id=?2, previous_install_id=?3 WHERE port_id=?1",
            params![port_id, previous_id, active_id],
        )?;
        transaction.commit()?;
        Ok(previous)
    }

    pub fn activate_staged(&self, port_id: &str) -> Result<InstallRecord> {
        self.activate_staged_with_identity(port_id, None)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn activate_staged_exact(
        &self,
        previous: &InstallRecord,
        target: &InstallRecord,
    ) -> Result<InstallRecord> {
        self.activate_staged_with_identity(&target.port_id, Some((previous, target)))
    }

    fn activate_staged_with_identity(
        &self,
        port_id: &str,
        expected: Option<(&InstallRecord, &InstallRecord)>,
    ) -> Result<InstallRecord> {
        crate::profile_file_preservation::require_idle(self, port_id)?;
        crate::installation_reclamation::require_no_pending_reclamation(self, port_id)?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let staged_id: String = transaction
            .query_row(
                "SELECT id FROM installs WHERE port_id=?1 AND staged=1 ORDER BY installed_at DESC LIMIT 1",
                [port_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| PortcoveError::not_found(format!("{port_id} has no staged version")))?;
        let staged = Self::install_by_id(&transaction, Some(&staged_id))?
            .ok_or_else(|| PortcoveError::state("staged version disappeared during activation"))?;
        if let Some((previous, target)) = expected {
            let active_id: Option<String> = transaction.query_row(
                "SELECT active_install_id FROM port_settings WHERE port_id=?1",
                [port_id],
                |row| row.get(0),
            )?;
            let active = Self::install_by_id(&transaction, active_id.as_deref())?;
            if !active
                .as_ref()
                .is_some_and(|active| crate::recovery::same_activation_install(active, previous))
                || !crate::recovery::same_activation_install(&staged, target)
                || !staged.verified
            {
                return Err(PortcoveError::conflict(
                    "the active or staged install changed before the settings activation commit",
                ));
            }
        }
        crate::profile::follow_active_install(self, &transaction, &staged)?;
        transaction.execute(
            "UPDATE port_settings SET
               previous_install_id = CASE WHEN active_install_id=?2 THEN previous_install_id ELSE active_install_id END,
               active_install_id=?2
             WHERE port_id=?1",
            params![port_id, staged_id],
        )?;
        transaction.execute("UPDATE installs SET staged=0 WHERE port_id=?1", [port_id])?;
        transaction.commit()?;
        Self::install_by_id(&connection, Some(&staged_id))?
            .ok_or_else(|| PortcoveError::state("staged version disappeared during activation"))
    }

    pub fn remove_port(&self, port_id: &str) -> Result<Vec<PathBuf>> {
        crate::profile_file_preservation::require_idle(self, port_id)?;
        crate::installation_reclamation::require_no_pending_reclamation(self, port_id)?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        crate::retained_build::require_no_references(&transaction, port_id)?;
        let paths = {
            let mut statement =
                transaction.prepare("SELECT path FROM installs WHERE port_id=?1")?;
            let rows = statement
                .query_map([port_id], |row| Ok(PathBuf::from(row.get::<_, String>(0)?)))?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        transaction.execute("DELETE FROM port_settings WHERE port_id=?1", [port_id])?;
        // A reinstalled port starts without retirement history from before.
        crate::retained_build::delete_retirements(&transaction, port_id, None)?;
        transaction.execute("DELETE FROM installs WHERE port_id=?1", [port_id])?;
        transaction.commit()?;
        Ok(paths)
    }

    pub fn now() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64
    }
}

type StoredLaunchSession = (
    String,
    String,
    String,
    String,
    u32,
    Option<String>,
    Option<u32>,
    Option<String>,
    String,
    Option<String>,
    Option<i32>,
    Option<String>,
    i64,
    i64,
    Option<i64>,
    String,
);

fn launch_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredLaunchSession> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
        row.get(8)?,
        row.get(9)?,
        row.get(10)?,
        row.get(11)?,
        row.get(12)?,
        row.get(13)?,
        row.get(14)?,
        row.get(15)?,
    ))
}

fn parse_launch_session(row: StoredLaunchSession) -> Result<LaunchSessionRecord> {
    Ok(LaunchSessionRecord {
        id: row.0,
        port_id: row.1,
        install_id: row.2,
        install_root: PathBuf::from(row.3),
        owner_kind: row.15.parse::<LaunchOwnerKind>()?,
        supervisor_pid: row.4,
        supervisor_identity: row.5,
        child_pid: row.6,
        child_identity: row.7,
        phase: row.8.parse()?,
        outcome: row.9.map(|value| value.parse()).transpose()?,
        exit_code: row.10,
        message: row.11,
        started_at: row.12,
        updated_at: row.13,
        finished_at: row.14,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_selected_listing_envelope_fences_old_readers_and_unknown_semantics() {
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":"inert-project", "name":"Inert project", "summary":"No operational integration.",
            "project_url":"https://example.com/upstream"
        }))
        .unwrap();
        let catalog = Catalog::for_user_selected_listing(listing).unwrap();
        let content = encode_external_catalog(&catalog, "inert-project").unwrap();
        assert!(serde_json::from_str::<crate::CatalogDocument>(&content).is_err());
        assert!(
            serde_json::from_str::<crate::installed_contract::InstalledContract>(&content).is_err()
        );
        let retained = decode_external_catalog(&content, "inert-project").unwrap();
        assert!(retained.port("inert-project").is_err());
        assert!(retained.is_user_selected_listing("inert-project"));
        assert!(decode_external_catalog(&content, "another-project").is_err());
        let value: serde_json::Value = serde_json::from_str(&content).unwrap();
        for (field, changed) in [
            ("format_version", serde_json::json!(3)),
            ("ports", serde_json::json!([])),
            ("trusted", serde_json::json!(true)),
        ] {
            let mut invalid = value.clone();
            invalid[field] = changed;
            assert!(decode_external_catalog(&invalid.to_string(), "inert-project").is_err());
        }
    }

    #[test]
    fn a_retained_selection_does_not_carry_the_directory_first_listed_date() {
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":"dated-project", "name":"Dated project", "summary":"No operational integration.",
            "project_url":"https://example.com/upstream", "listed_at":"2026-11-09"
        }))
        .unwrap();
        let catalog = Catalog::for_user_selected_listing(listing).unwrap();
        let content = encode_external_catalog(&catalog, "dated-project").unwrap();
        // An earlier strict reader must still be able to read the retained entry.
        assert!(!content.contains("listed_at"), "{content}");
        let retained = decode_external_catalog(&content, "dated-project").unwrap();
        assert!(
            retained
                .listing("dated-project")
                .unwrap()
                .listed_at
                .is_none()
        );
    }

    #[test]
    fn a_retained_selection_does_not_carry_directory_funding_links() {
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":"funded-project", "name":"Funded project", "summary":"No operational integration.",
            "project_url":"https://example.com/upstream",
            "funding_urls":["https://github.com/sponsors/example"]
        }))
        .unwrap();
        let catalog = Catalog::for_user_selected_listing(listing).unwrap();
        let content = encode_external_catalog(&catalog, "funded-project").unwrap();
        // An earlier strict reader must still be able to read the retained entry.
        assert!(!content.contains("funding_urls"), "{content}");
        let retained = decode_external_catalog(&content, "funded-project").unwrap();
        assert!(
            retained
                .listing("funded-project")
                .unwrap()
                .funding_urls
                .is_none()
        );
    }

    #[test]
    fn a_retained_selection_does_not_carry_current_mod_portals() {
        let id = "mod-portal-project";
        let links = serde_json::json!([{
            "id":"community", "site":"community_site", "name":"Game mods",
            "url":"https://mods.example.com/", "instructions":"Read the community instructions."
        }]);
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":id, "name":"Mod portal project", "summary":"No operational integration.",
            "project_url":"https://example.com/upstream", "mod_portals":links.clone()
        }))
        .unwrap();
        let catalog = Catalog::for_user_selected_listing(listing).unwrap();
        let content = encode_external_catalog(&catalog, id).unwrap();
        assert!(!content.contains("mod_portals"), "{content}");
        let retained = decode_external_catalog(&content, id).unwrap();
        assert!(retained.listing(id).unwrap().mod_portals.is_empty());

        let mut invalid: serde_json::Value = serde_json::from_str(&content).unwrap();
        invalid["listing"]["mod_portals"] = links;
        assert!(decode_external_catalog(&invalid.to_string(), id).is_err());
    }

    #[test]
    fn a_retained_selection_leaves_observed_covers_to_the_signed_directory() {
        let id = "observed-cover-project";
        let artwork = serde_json::json!({
            "game_id":17, "cover_id":31, "image_id":"projectcover",
            "image_sha256":"a".repeat(64), "game_slug":"project", "match_kind":"port",
            "observed_github_repository_id":42
        });
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":id, "name":"Observed project", "summary":"External registration fixture.",
            "project_url":"https://github.com/owner/game", "artwork":artwork
        }))
        .unwrap();
        let catalog = Catalog::for_user_selected_listing(listing.clone()).unwrap();
        assert_eq!(
            catalog.listing_document().format_version,
            crate::catalog::listings::OBSERVED_PROJECT_COVER_LISTING_FORMAT
        );
        let content = encode_external_catalog(&catalog, id).unwrap();
        let decoded = decode_external_catalog(&content, id).unwrap();
        assert!(decoded.listing(id).unwrap().artwork.is_none());
        assert!(!content.contains("observed_github_repository_id"));

        let mut invalid: serde_json::Value = serde_json::from_str(&content).unwrap();
        invalid["listing"]["artwork"] = artwork;
        assert!(decode_external_catalog(&invalid.to_string(), id).is_err());

        let mut authored = listing;
        authored
            .artwork
            .as_mut()
            .unwrap()
            .observed_github_repository_id = None;
        let catalog = Catalog::for_user_selected_listing(authored.clone()).unwrap();
        let kept = encode_external_catalog(&catalog, id).unwrap();
        let decoded = decode_external_catalog(&kept, id).unwrap();
        assert_eq!(decoded.listing(id).unwrap().artwork, authored.artwork);
    }

    #[test]
    fn retained_external_selection_omits_and_refuses_current_official_setup_link() {
        let embedded = Catalog::embedded().unwrap();
        let id = "chameleon-twist-recompiled";
        let target = "chameleon-twist-jp-recompiled";
        let listing = embedded.listing(id).unwrap().clone();
        let plain = Catalog::for_user_selected_listing(listing.clone()).unwrap();
        let before = encode_external_catalog(&plain, id).unwrap();
        let mut listing = listing;
        listing.official_setup_id = Some(target.into());
        let catalog = Catalog::for_user_selected_listing(listing).unwrap();
        let content = encode_external_catalog(&catalog, id).unwrap();
        assert_eq!(content, before);
        assert!(
            decode_external_catalog(&content, id)
                .unwrap()
                .listing(id)
                .unwrap()
                .official_setup_id
                .is_none()
        );
        let mut invalid: serde_json::Value = serde_json::from_str(&content).unwrap();
        invalid["listing"]["official_setup_id"] = serde_json::json!(target);
        assert!(decode_external_catalog(&invalid.to_string(), id).is_err());
    }

    #[test]
    fn a_retained_selection_does_not_carry_directory_implementation_descriptions() {
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":"described-project", "name":"Described project", "summary":"No operational integration.",
            "project_url":"https://example.com/upstream",
            "implementation":{"format_version":1,"methods":[{"kind":"source-port","evidence_urls":["https://example.com/source"]}],"dependencies":[]}
        })).unwrap();
        let catalog = Catalog::for_user_selected_listing(listing).unwrap();
        let content = encode_external_catalog(&catalog, "described-project").unwrap();
        assert!(!content.contains("implementation"), "{content}");
        let envelope: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert_eq!(envelope["format_version"], 1);
        let retained = decode_external_catalog(&content, "described-project").unwrap();
        assert!(
            retained
                .listing("described-project")
                .unwrap()
                .implementation
                .is_none()
        );
        assert!(retained.ports().is_empty());
    }

    #[test]
    fn referenced_listing_retains_notes_with_an_explicit_reader_fence() {
        let listing = Catalog::embedded()
            .unwrap()
            .listing("syphon-filter-sf-pc-port")
            .unwrap()
            .clone();
        let expected = listing.manual_setup.clone();
        let catalog = Catalog::for_user_selected_listing(listing).unwrap();
        let content = encode_external_catalog(&catalog, "syphon-filter-sf-pc-port").unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert_eq!(value["format_version"], 2);
        let restored = decode_external_catalog(&content, "syphon-filter-sf-pc-port").unwrap();
        assert_eq!(
            restored
                .listing("syphon-filter-sf-pc-port")
                .unwrap()
                .manual_setup,
            expected
        );
        value["format_version"] = 1.into();
        assert!(decode_external_catalog(&value.to_string(), "syphon-filter-sf-pc-port").is_err());
    }

    #[test]
    fn advisory_listing_retains_inert_payload_with_an_explicit_reader_fence() {
        let mut listing = Catalog::embedded()
            .unwrap()
            .listing("shipwright")
            .unwrap()
            .clone();
        listing.compatibility = Some(serde_json::json!({"format_version": 99, "future": true}));
        let catalog = Catalog::for_user_selected_listing(listing.clone()).unwrap();
        let content = encode_external_catalog(&catalog, "shipwright").unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert_eq!(value["format_version"], 3);
        let restored = decode_external_catalog(&content, "shipwright").unwrap();
        assert_eq!(
            restored.listing("shipwright").unwrap().compatibility,
            listing.compatibility
        );
        for version in [1, 2, 4] {
            value["format_version"] = version.into();
            assert!(decode_external_catalog(&value.to_string(), "shipwright").is_err());
        }
    }

    #[test]
    fn retained_gitlab_listings_preserve_legacy_envelopes_and_combined_advice() {
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":"retained-gitlab", "name":"Retained GitLab fixture", "summary":"Descriptive evidence only.",
            "project_url":"https://gitlab.com/example/game", "platforms":[],
            "upstream_observation":crate::test_fixture::gitlab_listing_observation()
        })).unwrap();
        for version in [1, 2, 3] {
            let mut listing = listing.clone();
            if version == 2 {
                listing.manual_setup = Some(serde_json::from_value(serde_json::json!({
                    "steps":[{"title":"Prepare", "instruction":"Follow upstream instructions."}], "warnings":[],
                    "references":[{"title":"Historical context", "instruction":"Keep release-specific evidence scoped."}]
                })).unwrap());
            }
            if version == 3 {
                listing.compatibility =
                    Some(serde_json::json!({"format_version":99,"future":true}));
            }
            let catalog = Catalog::for_user_selected_listing(listing.clone()).unwrap();
            let encoded = encode_external_catalog(&catalog, &listing.id).unwrap();
            let mut value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
            assert_eq!(value["format_version"], version);
            let restored = decode_external_catalog(&encoded, &listing.id).unwrap();
            assert_eq!(restored.listing_document().format_version, 8);
            assert_eq!(restored.listing(&listing.id).unwrap(), &listing);
            assert!(restored.port(&listing.id).is_err());
            if version == 3 {
                for older in [1, 2] {
                    value["format_version"] = older.into();
                    assert!(decode_external_catalog(&value.to_string(), &listing.id).is_err());
                }
            }
        }
    }

    #[test]
    fn prepared_source_directory_retained_envelope_refuses_prior_readers() {
        let input = include_str!("../tests/fixtures/prepared-source-directory.json");
        let catalog = Catalog::from_json(input).unwrap();
        let id = "prepared-directory-fixture";
        let encoded = encode_external_catalog(&catalog, id).unwrap();
        // The prior raw external reader has no schema_version/ports at this level.
        assert!(serde_json::from_str::<crate::CatalogDocument>(&encoded).is_err());
        let restored = decode_external_catalog(&encoded, id).unwrap();
        assert_eq!(
            serde_json::to_value(restored.authoritative_document()).unwrap(),
            serde_json::to_value(catalog.authoritative_document()).unwrap()
        );
        assert!(decode_external_catalog(&encoded, "other-port").is_err());
        let mut value: serde_json::Value = serde_json::from_str(input).unwrap();
        value["ports"][0]["release"]["user_prepared"]["windows-x86-64"]["source_directory_environment"] =
            false.into();
        let legacy = Catalog::from_json(&value.to_string()).unwrap();
        let raw = encode_external_catalog(&legacy, id).unwrap();
        assert!(serde_json::from_str::<crate::CatalogDocument>(&raw).is_ok());
        assert!(!raw.contains("source_directory_environment"));
        assert!(decode_external_catalog(&raw, id).is_ok());
        let mut envelope: serde_json::Value = serde_json::from_str(&encoded).unwrap();
        let mut inner: serde_json::Value =
            serde_json::from_str(envelope["catalog_json"].as_str().unwrap()).unwrap();
        inner["ports"][0]["release"]["user_prepared"]["windows-x86-64"]["unknown_directory_constraint"] =
            true.into();
        envelope["catalog_json"] = inner.to_string().into();
        assert!(decode_external_catalog(&envelope.to_string(), id).is_err());
        let mut envelope: serde_json::Value = serde_json::from_str(&encoded).unwrap();
        envelope["future_constraint"] = true.into();
        assert!(decode_external_catalog(&envelope.to_string(), id).is_err());
    }

    use tempfile::tempdir;

    #[test]
    fn required_mutable_retained_envelope_refuses_old_readers_and_mixed_shapes() {
        let legacy = Catalog::from_json(include_str!(
            "../tests/fixtures/dkc3-006-prepared-historical.json"
        ))
        .unwrap();
        let port_id = "dkc3-recomp";
        let raw = encode_external_catalog(&legacy, port_id).unwrap();
        assert_eq!(
            raw,
            serde_json::to_string(&legacy.authoritative_document()).unwrap()
        );
        assert!(Catalog::from_json(&raw).is_ok());
        assert!(decode_external_catalog(&raw, port_id).is_ok());

        let mut document = legacy.authoritative_document();
        let port = document.ports.iter_mut().find(|p| p.id == port_id).unwrap();
        for runtime in port.release.user_prepared.values_mut() {
            runtime.required_mutable_files.push("keybinds.ini".into());
        }
        let guarded = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap();
        let encoded = encode_external_catalog(&guarded, port_id).unwrap();
        // The previous external reader takes this exact raw CatalogDocument
        // decoder path. Required schema_version/ports are absent in an envelope.
        assert!(Catalog::from_json(&encoded).is_err());
        let restored = decode_external_catalog(&encoded, port_id).unwrap();
        assert_eq!(
            serde_json::to_value(restored.authoritative_document()).unwrap(),
            serde_json::to_value(guarded.authoritative_document()).unwrap()
        );
        assert!(decode_external_catalog(&encoded, "another-port").is_err());

        let value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
        for (field, replacement) in [
            ("format", serde_json::json!(99)),
            ("future_constraint", serde_json::json!(true)),
            ("schema_version", serde_json::json!(2)),
        ] {
            let mut changed = value.clone();
            changed[field] = replacement;
            assert!(decode_external_catalog(&changed.to_string(), port_id).is_err());
        }
    }

    #[test]
    fn retained_browsing_sql_guard_counts_bytes_before_copying_values() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        library.connection().unwrap().execute(
            "INSERT INTO external_runtime_registrations (port_id, record_json, retained_catalog_json, registered_at) VALUES (?1, ?2, ?3, 1)",
            params!["bounded-browsing-fixture", "é".repeat(128), "é".repeat(128)],
        ).unwrap();
        let mut budget = 300;
        let error = library
            .external_runtime_with_port_bounded("bounded-browsing-fixture", &mut budget)
            .unwrap_err();
        assert!(error.to_string().contains("oversized"));
        assert_eq!(budget, 0);
        let mut zero = 0;
        assert!(
            library
                .external_runtime_with_port_bounded("bounded-browsing-fixture", &mut zero)
                .is_err()
        );
        assert_eq!(zero, 0);
    }

    #[test]
    fn malformed_retained_browsing_json_still_spends_the_shared_allowance() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        library.connection().unwrap().execute(
            "INSERT INTO external_runtime_registrations (port_id, record_json, retained_catalog_json, registered_at) VALUES (?1, ?2, ?3, 1)",
            params!["malformed-browsing-fixture", "x".repeat(32), "y".repeat(32)],
        ).unwrap();
        let mut budget = 100;
        assert!(
            library
                .external_runtime_with_port_bounded("malformed-browsing-fixture", &mut budget)
                .is_err()
        );
        assert_eq!(budget, 36);
    }

    #[test]
    fn retained_browsing_row_conversion_failure_spends_the_ceiling() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        library.connection().unwrap().execute(
            "INSERT INTO external_runtime_registrations (port_id, record_json, retained_catalog_json, registered_at) VALUES (?1, ?2, ?3, 1)",
            params!["wrong-storage-browsing-fixture", "first-column-copied", vec![b'x'; 32]],
        ).unwrap();
        let mut budget = 100;
        assert!(
            library
                .external_runtime_with_port_bounded("wrong-storage-browsing-fixture", &mut budget)
                .is_err()
        );
        assert_eq!(budget, 0);
    }

    #[test]
    fn prepared_private_directory_cancellation_and_disappearance_fail_closed() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let directory = library.user_dir("prepared-probe");
        assert!(
            library
                .prepare_user_directory("prepared-probe", &|| Err(PortcoveError::state(
                    "cancelled fixture"
                )))
                .is_err()
        );
        assert!(!directory.exists());
        let count = std::cell::Cell::new(0);
        let result = library.prepare_user_directory("prepared-probe", &|| {
            count.set(count.get() + 1);
            if count.get() == 2 {
                fs::remove_dir(&directory)?;
            }
            Ok(())
        });
        assert!(result.is_err());
        assert!(!directory.exists());
        fs::remove_dir(library.root().join("user")).unwrap();
        assert!(
            library
                .prepare_user_directory("prepared-probe", &|| Ok(()))
                .is_err()
        );
        assert!(!directory.exists());
        assert!(!library.root().join("user").exists());
    }

    #[cfg(windows)]
    #[test]
    fn prepared_private_directory_refuses_junction_leaf_and_ancestry() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let outside = temporary.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("retained"), b"preserve").unwrap();
        let create_junction = |link: &Path| {
            let output = crate::ChildProcessPolicy::native_command(
                crate::ChildProcessClass::HostTool,
                Path::new("cmd.exe"),
            )
            .unwrap()
            .args(["/d", "/c", "mklink", "/J"])
            .arg(link)
            .arg(&outside)
            .output()
            .unwrap();
            assert!(
                output.status.success(),
                "owned junction fixture creation failed"
            );
        };
        let directory = library.user_dir("prepared-probe");
        create_junction(&directory);
        assert!(
            library
                .prepare_user_directory("prepared-probe", &|| Ok(()))
                .is_err()
        );
        fs::remove_dir(&directory).unwrap();
        fs::remove_dir(library.root().join("user")).unwrap();
        create_junction(&library.root().join("user"));
        assert!(
            library
                .prepare_user_directory("prepared-probe", &|| Ok(()))
                .is_err()
        );
        assert_eq!(fs::read(outside.join("retained")).unwrap(), b"preserve");
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
        fs::remove_dir(library.root().join("user")).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn prepared_private_directory_refuses_linked_leaf_and_ancestry() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let outside = temporary.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let directory = library.user_dir("prepared-probe");
        std::os::unix::fs::symlink(&outside, &directory).unwrap();
        assert!(
            library
                .prepare_user_directory("prepared-probe", &|| Ok(()))
                .is_err()
        );
        fs::remove_file(&directory).unwrap();
        fs::remove_dir(library.root().join("user")).unwrap();
        std::os::unix::fs::symlink(&outside, library.root().join("user")).unwrap();
        assert!(
            library
                .prepare_user_directory("prepared-probe", &|| Ok(()))
                .is_err()
        );
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    }

    #[test]
    fn a_rate_limited_update_check_is_not_checked_rather_than_needing_attention() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let finish = |operation, port: &str, error: PortcoveError| {
            let activity = library
                .begin_activity(operation, ActivityTargetKind::Port, Some(port))
                .unwrap();
            library
                .finish_activity_report(
                    &activity.id,
                    ActivityStatus::Failed,
                    Some(&error.message),
                    Some(&error.report()),
                )
                .unwrap();
            activity.id
        };
        let limited = || {
            PortcoveError::network("GitHub API returned 403").with_known_cause(
                crate::failure::KnownFailureCause::ProviderRequest {
                    provider: crate::failure::FailureProvider::Github,
                    status: 403,
                    rate_limited: true,
                    resets_at: Some(1_900_000_000),
                },
            )
        };
        let rate_limited_check = finish(ActivityOperation::CheckUpdate, "limited", limited());
        // A listing a rate limit cut short reads as that rate limit.
        let limited_listing = finish(
            ActivityOperation::CheckUpdate,
            "limited-listing",
            crate::failure::inventory_incomplete_after(
                crate::failure::FailureProvider::Gitlab,
                "release history",
                1,
                None,
                limited(),
            ),
        );
        // A listing that stopped for another reason (a list that never ends)
        // stays visible: it may keep happening and needs a look.
        let incomplete = finish(
            ActivityOperation::CheckUpdate,
            "incomplete",
            crate::failure::inventory_incomplete(
                crate::failure::FailureProvider::Gitlab,
                "release history",
                3,
                Some(2),
            ),
        );
        let ordinary_failure = finish(
            ActivityOperation::CheckUpdate,
            "gone",
            PortcoveError::network("the repository is gone"),
        );
        // The same rate limit on another operation is still that operation's failure.
        let limited_install = finish(ActivityOperation::Install, "install", limited());

        let feed = library.activity_feed(50).unwrap();
        for not_attention in [&rate_limited_check, &limited_listing] {
            assert!(
                !feed.attention_required_activity_ids.contains(not_attention),
                "{not_attention}"
            );
            // Still in the history, presented as the rate limit.
            let record = feed
                .records
                .iter()
                .find(|record| &record.id == not_attention)
                .unwrap();
            assert_eq!(
                record
                    .failure
                    .as_ref()
                    .unwrap()
                    .presentation
                    .presentation_key,
                "provider_rate_limited"
            );
        }
        for attention in [&incomplete, &ordinary_failure, &limited_install] {
            assert!(
                feed.attention_required_activity_ids.contains(attention),
                "{attention}"
            );
        }
    }

    #[test]
    fn activity_feed_keeps_old_current_attention_and_recovery_rows_beyond_history() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let running = library
            .begin_activity(
                ActivityOperation::Install,
                ActivityTargetKind::Port,
                Some("running-port"),
            )
            .unwrap();
        let failed = library
            .begin_activity(
                ActivityOperation::Prepare,
                ActivityTargetKind::Port,
                Some("failed-port"),
            )
            .unwrap();
        library
            .finish_activity_report(
                &failed.id,
                ActivityStatus::Failed,
                Some("retained failure"),
                Some(&PortcoveError::state("retained failure").report()),
            )
            .unwrap();
        library
            .connection()
            .unwrap()
            .execute(
                "UPDATE activity_history SET started_at=0, finished_at=0 WHERE id=?1",
                [&failed.id],
            )
            .unwrap();
        let recovery = library
            .begin_activity(
                ActivityOperation::Update,
                ActivityTargetKind::Port,
                Some("recovery-port"),
            )
            .unwrap();
        library
            .finish_activity(&recovery.id, ActivityStatus::Succeeded, None)
            .unwrap();
        library
            .connection()
            .unwrap()
            .execute(
                "INSERT INTO lifecycle_operations(
                   id, kind, port_id, phase, created_at, updated_at
                 ) VALUES (?1, 'update', 'recovery-port', 'prepared', 1, 1)",
                [&recovery.id],
            )
            .unwrap();
        let mut connection = library.connection().unwrap();
        let transaction = connection.transaction().unwrap();
        let terminal_started_at = Library::now() + 1;
        for index in 0..55 {
            transaction
                .execute(
                    "INSERT INTO activity_history(
                       id, operation, target_kind, target_id, status, started_at, finished_at
                     ) VALUES (?1, 'check_update', 'port', ?2, 'succeeded', ?3, ?3)",
                    params![
                        format!("terminal-{index:02}"),
                        format!("terminal-port-{index:02}"),
                        terminal_started_at + index,
                    ],
                )
                .unwrap();
        }
        transaction.commit().unwrap();
        library
            .connection()
            .unwrap()
            .execute(
                "UPDATE activity_history SET failure_json='not-json' WHERE id=?1",
                [&failed.id],
            )
            .unwrap();

        let reopened = Library::open(temporary.path()).unwrap();
        let feed = reopened.activity_feed(50).unwrap();

        assert_eq!(feed.terminal_history_limit, 50);
        assert_eq!(feed.terminal_history_count, 50);
        assert!(!feed.terminal_history_complete);
        assert!(feed.active_and_actionable_complete);
        assert_eq!(
            feed.current_activity_ids.as_slice(),
            std::slice::from_ref(&running.id)
        );
        assert_eq!(
            feed.attention_required_activity_ids.as_slice(),
            std::slice::from_ref(&failed.id)
        );
        assert_eq!(
            feed.recovery_required_activity_ids.as_slice(),
            std::slice::from_ref(&recovery.id)
        );
        assert_eq!(feed.records.len(), 53);
        assert!(feed.records.iter().any(|record| record.id == running.id));
        assert!(feed.records.iter().any(|record| record.id == failed.id));
        assert!(feed.records.iter().any(|record| record.id == recovery.id));
        assert_eq!(
            feed.records
                .iter()
                .map(|record| record.id.as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            feed.records.len()
        );
        let retained_failure = feed
            .records
            .iter()
            .find(|record| record.id == failed.id)
            .unwrap()
            .failure
            .as_ref()
            .unwrap();
        assert_eq!(
            retained_failure
                .details
                .get("report_state")
                .map(String::as_str),
            Some("unreadable")
        );
    }

    #[test]
    fn activity_retention_bounds_failed_attention_and_ordinary_terminal_history() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let failed = library
            .begin_activity(
                ActivityOperation::Prepare,
                ActivityTargetKind::Port,
                Some("failed-port"),
            )
            .unwrap();
        library
            .finish_activity_report(
                &failed.id,
                ActivityStatus::Failed,
                Some("needs attention"),
                Some(&PortcoveError::state("needs attention").report()),
            )
            .unwrap();
        library
            .connection()
            .unwrap()
            .execute(
                "UPDATE activity_history SET started_at=0, finished_at=0 WHERE id=?1",
                [&failed.id],
            )
            .unwrap();
        let mut connection = library.connection().unwrap();
        let transaction = connection.transaction().unwrap();
        for index in 0..1_001 {
            transaction
                .execute(
                    "INSERT INTO activity_history(
                       id, operation, target_kind, target_id, status, message, failure_json,
                       started_at, finished_at
                     ) VALUES (?1, 'check_update', 'port', ?2, 'failed', 'ordinary failure',
                               ?3, ?4, ?4)",
                    params![
                        format!("failed-{index:04}"),
                        format!("port-{index:04}"),
                        serde_json::to_string(&PortcoveError::network("ordinary failure").report())
                            .unwrap(),
                        index + 1,
                    ],
                )
                .unwrap();
        }
        transaction.commit().unwrap();
        let pruning_trigger = library
            .begin_activity(
                ActivityOperation::CheckUpdate,
                ActivityTargetKind::Library,
                None,
            )
            .unwrap();
        library
            .finish_activity(&pruning_trigger.id, ActivityStatus::Succeeded, None)
            .unwrap();

        let feed = library.activity_feed(1).unwrap();
        assert_eq!(feed.records.len(), 1_000);
        assert_eq!(feed.attention_required_activity_ids.len(), 999);
        assert!(!feed.records.iter().any(|record| record.id == failed.id));
        assert_eq!(
            feed.records.len(),
            feed.attention_required_activity_ids.len() + 1
        );
        assert_eq!(
            library
                .connection()
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM activity_history WHERE status != 'running' AND id NOT IN (SELECT id FROM lifecycle_operations)",
                    [],
                    |row| row.get::<_, usize>(0),
                )
                .unwrap(),
            1_000
        );
    }

    #[test]
    fn http_cache_pruning_enforces_age_and_charged_record_limits() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let connection = library.connection().unwrap();
        for (url, body, updated_at) in [
            ("https://example.test/expired", "old", 1_i64),
            ("https://example.test/a", "aaaa", 2_000_000_000_i64),
            ("https://example.test/b", "bbbb", 2_000_000_001_i64),
            ("https://example.test/c", "cccc", 2_000_000_002_i64),
        ] {
            connection
                .execute(
                    "INSERT INTO github_http_cache(url, body, updated_at) VALUES (?1, ?2, ?3)",
                    params![url, body, updated_at],
                )
                .unwrap();
        }
        let two_records =
            2 * (HTTP_CACHE_RECORD_RESERVE_BYTES + 2 * "https://example.test/b".len() as u64 + 4);
        prune_http_cache_with_limits(&connection, two_records, 1_000_000_000).unwrap();
        let urls = connection
            .prepare("SELECT url FROM github_http_cache ORDER BY url")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            urls,
            vec![
                "https://example.test/b".to_owned(),
                "https://example.test/c".to_owned(),
            ]
        );
    }

    #[test]
    fn saved_walk_progress_survives_response_pressure_but_not_age() {
        // A walk's continuation must not depend on the response budget: newer
        // responses filling the budget evict older responses, never progress.
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let connection = library.connection().unwrap();
        let progress = format!("{CONTINUATION_KEY_PREFIX}v1:walk");
        let abandoned = format!("{CONTINUATION_KEY_PREFIX}v1:abandoned");
        for (url, body, updated_at) in [
            (abandoned.as_str(), "{}", 1_i64),
            (progress.as_str(), "{\"next_page\":7}", 2_000_000_000_i64),
            ("https://example.test/a", "aaaa", 2_000_000_001_i64),
            ("https://example.test/b", "bbbb", 2_000_000_002_i64),
        ] {
            connection
                .execute(
                    "INSERT INTO github_http_cache(url, body, updated_at) VALUES (?1, ?2, ?3)",
                    params![url, body, updated_at],
                )
                .unwrap();
        }
        let one_record =
            HTTP_CACHE_RECORD_RESERVE_BYTES + 2 * "https://example.test/b".len() as u64 + 4;
        prune_http_cache_with_limits(&connection, one_record, 1_000_000_000).unwrap();
        let urls = connection
            .prepare("SELECT url FROM github_http_cache ORDER BY url")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(urls, vec!["https://example.test/b".to_owned(), progress]);
    }

    #[test]
    fn http_cache_keeps_a_thousand_small_responses_within_the_existing_resource_envelope() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let connection = library.connection().unwrap();
        for index in 0..1000 {
            connection.execute("INSERT INTO github_http_cache(url, etag, last_modified, body, updated_at) VALUES (?1, ?2, ?3, ?4, unixepoch())",
                params![format!("https://api.github.com/repos/example/port-{index}/releases"), "observed-etag", "Tue, 27 Oct 2026 00:00:00 GMT", "{\"id\":1,\"releases\":[]}"]).unwrap();
        }
        prune_http_cache(&connection).unwrap();
        let rows: u64 = connection
            .query_row("SELECT COUNT(*) FROM github_http_cache", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(rows, 1000);
        let charged: u64 = connection
            .query_row(
                &format!("SELECT SUM({HTTP_CACHE_RECORD_BYTES_SQL}) FROM github_http_cache"),
                [HTTP_CACHE_RECORD_RESERVE_BYTES],
                |row| row.get(0),
            )
            .unwrap();
        assert!(charged < HTTP_CACHE_MAX_RECORD_BYTES);
        let cached = library
            .http_cache("https://api.github.com/repos/example/port-0/releases")
            .unwrap()
            .unwrap();
        assert_eq!(cached.etag.as_deref(), Some("observed-etag"));
        assert_eq!(
            cached.last_modified.as_deref(),
            Some("Tue, 27 Oct 2026 00:00:00 GMT")
        );
        assert_eq!(cached.body, "{\"id\":1,\"releases\":[]}");
    }

    #[test]
    fn http_cache_charges_utf8_metadata_and_excludes_oversized_rows_without_collateral_eviction() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let connection = library.connection().unwrap();
        for (url, etag, body) in [
            ("small", "é", "é".to_owned()),
            ("oversized", "", "x".repeat(8192)),
        ] {
            connection.execute("INSERT INTO github_http_cache(url, etag, body, updated_at) VALUES (?1, ?2, ?3, unixepoch())", params![url, etag, body]).unwrap();
        }
        let cost: u64 = connection
            .query_row(
                &format!(
                    "SELECT {HTTP_CACHE_RECORD_BYTES_SQL} FROM github_http_cache WHERE url='small'"
                ),
                [HTTP_CACHE_RECORD_RESERVE_BYTES],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(cost, HTTP_CACHE_RECORD_RESERVE_BYTES + 2 * 5 + 2 + 2);
        prune_http_cache_with_limits(&connection, cost, HTTP_CACHE_MAX_AGE_SECONDS).unwrap();
        assert!(library.http_cache("small").unwrap().is_some());
        assert!(library.http_cache("oversized").unwrap().is_none());
        assert_eq!(
            connection
                .query_row("SELECT count(*) FROM github_http_cache", [], |row| row
                    .get::<_, u64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn automatic_snapshots_default_on_and_the_choice_survives_reopen() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        assert!(library.automatic_snapshots_enabled().unwrap());
        library.set_automatic_snapshots(false).unwrap();
        assert!(!library.automatic_snapshots_enabled().unwrap());
        drop(library);
        let reopened = Library::open(temporary.path()).unwrap();
        assert!(!reopened.automatic_snapshots_enabled().unwrap());
        reopened.set_automatic_snapshots(true).unwrap();
        assert!(reopened.automatic_snapshots_enabled().unwrap());
    }

    #[test]
    fn latest_finished_launch_session_is_per_port_newest_and_ignores_unfinished() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let session = |id: &str, port: &str, started: i64| -> LaunchSessionRecord {
            serde_json::from_value(serde_json::json!({
                "id": id, "port_id": port, "install_id": "install",
                "install_root": temporary.path().join("install"),
                "supervisor_pid": 1, "phase": "running",
                "started_at": started, "updated_at": started,
            }))
            .unwrap()
        };
        let finish = |id: &str, outcome: &str, code: i32, at: i64| {
            library
                .connection()
                .unwrap()
                .execute(
                    "UPDATE launch_sessions SET outcome=?2, exit_code=?3, finished_at=?4 WHERE id=?1",
                    params![id, outcome, code, at],
                )
                .unwrap();
        };
        assert!(
            library
                .latest_finished_launch_session("alpha")
                .unwrap()
                .is_none()
        );
        library
            .create_launch_session(&session("old", "alpha", 1))
            .unwrap();
        finish("old", "failed", 3, 11);
        library
            .create_launch_session(&session("other", "beta", 5))
            .unwrap();
        finish("other", "failed", 9, 12);
        assert_eq!(
            library
                .latest_finished_launch_session("alpha")
                .unwrap()
                .unwrap()
                .id,
            "old"
        );
        library
            .create_launch_session(&session("running", "alpha", 6))
            .unwrap();
        assert_eq!(
            library
                .latest_finished_launch_session("alpha")
                .unwrap()
                .unwrap()
                .id,
            "old",
            "an unfinished session must not hide the last finished one"
        );
        finish("running", "succeeded", 0, 13);
        let latest = library
            .latest_finished_launch_session("alpha")
            .unwrap()
            .unwrap();
        assert_eq!(latest.id, "running");
        assert_eq!(latest.outcome, Some(LaunchSessionOutcome::Succeeded));

        library
            .create_launch_session(&session("z-failed", "alpha", 14))
            .unwrap();
        finish("z-failed", "failed", 7, 14);
        library
            .create_launch_session(&session("a-succeeded", "alpha", 14))
            .unwrap();
        finish("a-succeeded", "succeeded", 0, 14);
        let latest = library
            .latest_finished_launch_session("alpha")
            .unwrap()
            .unwrap();
        assert_eq!(latest.id, "a-succeeded");
        assert_eq!(latest.outcome, Some(LaunchSessionOutcome::Succeeded));
    }

    #[test]
    fn structured_failure_survives_restart_and_corrupt_details_do_not_hide_activity() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let activity = library
            .begin_activity(
                ActivityOperation::Prepare,
                ActivityTargetKind::Port,
                Some("ghostship"),
            )
            .unwrap();
        let report = PortcoveError::source("owned setup exit 23")
            .detail("exit_code", "23")
            .with_mutation_state(crate::MutationState::RecoveryRequired)
            .during("preparation.setup")
            .report();
        library
            .finish_activity_report(
                &activity.id,
                ActivityStatus::Failed,
                Some(&report.message),
                Some(&report),
            )
            .unwrap();
        let reopened = Library::open(temporary.path()).unwrap();
        let stored = reopened.activities(10).unwrap();
        assert_eq!(stored[0].status, ActivityStatus::Failed);
        assert_eq!(stored[0].failure.as_ref(), Some(&report));
        reopened
            .connection()
            .unwrap()
            .execute(
                "UPDATE activity_history SET failure_json='invalid' WHERE id=?1",
                [&activity.id],
            )
            .unwrap();
        let damaged = reopened.activities(10).unwrap();
        assert_eq!(damaged[0].id, activity.id);
        assert_eq!(damaged[0].status, ActivityStatus::Failed);
        assert_eq!(
            damaged[0].failure.as_ref().unwrap().details["report_state"],
            "unreadable"
        );
        assert_eq!(
            damaged[0]
                .failure
                .as_ref()
                .unwrap()
                .presentation
                .mutation_state,
            crate::MutationState::Unknown
        );
        assert!(reopened.status("ghostship", ReleaseChannel::Stable).is_ok());
    }

    #[test]
    fn relative_library_roots_store_absolute_managed_paths() {
        let temporary = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let relative = temporary.path().file_name().unwrap();
        let library = Library::open(relative).unwrap();

        assert_eq!(library.root(), temporary.path());
        assert!(library.versions_dir().is_absolute());
        assert!(library.user_dir("lighthouse").is_absolute());
        assert!(
            library
                .storage_summary()
                .unwrap()
                .library_root
                .is_absolute()
        );
        let reopened = Library::open(temporary.path()).unwrap();
        assert_eq!(reopened.root(), library.root());
    }

    #[cfg(unix)]
    #[test]
    fn opening_a_non_unicode_library_root_is_rejected_without_side_effects() {
        use std::{ffi::OsString, os::unix::ffi::OsStringExt};

        let temporary = tempdir().unwrap();
        let root = temporary.path().join(OsString::from_vec(vec![b'l', 0xff]));

        let error = Library::open(&root).unwrap_err();

        assert_eq!(error.code, crate::ErrorCode::Unsupported);
        assert!(!root.exists());
    }

    #[test]
    fn storage_summary_reports_the_library_volume_capacity() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();

        let summary = library.storage_summary().unwrap();

        assert_eq!(summary.library_root, library.root());
        assert!(summary.volume_total_bytes > 0);
        assert!(summary.volume_available_bytes <= summary.volume_total_bytes);
    }

    #[test]
    fn activation_and_rollback_are_transactional() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        for (id, version) in [("first", "1.0.0"), ("second", "2.0.0")] {
            library
                .register_install(
                    &InstallRecord {
                        id: id.into(),
                        port_id: "lighthouse".into(),
                        version: version.into(),
                        path: temporary.path().join(version),
                        channel: ReleaseChannel::Stable,
                        installed_at: Library::now(),
                        verified: true,
                        staged: false,
                        artifact: ArtifactIdentity::default(),
                        manifest_sha256: String::new(),
                        selected_executable: PathBuf::new(),
                        runtime: None,
                    },
                    true,
                )
                .unwrap();
        }
        let status = library
            .status("lighthouse", ReleaseChannel::Stable)
            .unwrap();
        assert_eq!(status.active.unwrap().version, "2.0.0");
        assert_eq!(library.rollback("lighthouse").unwrap().version, "1.0.0");
    }

    #[test]
    fn staged_activation_is_transactional_and_becomes_rollback_target() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        for (id, version, activate) in [("first", "1.0.0", true), ("second", "2.0.0", false)] {
            library
                .register_install(
                    &InstallRecord {
                        id: id.into(),
                        port_id: "lighthouse".into(),
                        version: version.into(),
                        path: temporary.path().join(version),
                        channel: ReleaseChannel::Stable,
                        installed_at: Library::now(),
                        verified: true,
                        staged: !activate,
                        artifact: ArtifactIdentity::default(),
                        manifest_sha256: String::new(),
                        selected_executable: PathBuf::new(),
                        runtime: None,
                    },
                    activate,
                )
                .unwrap();
        }

        let activated = library.activate_staged("lighthouse").unwrap();
        let status = library
            .status("lighthouse", ReleaseChannel::Stable)
            .unwrap();
        assert_eq!(activated.id, "second");
        assert_eq!(status.active.unwrap().id, "second");
        assert_eq!(status.previous.unwrap().id, "first");
        assert!(status.staged.is_none());
    }

    #[test]
    fn manifest_refresh_preserves_active_previous_and_staged_pointers() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let make_install = |id: &str, version: &str| InstallRecord {
            id: id.into(),
            port_id: "lighthouse".into(),
            version: version.into(),
            path: temporary.path().join(version),
            channel: ReleaseChannel::Stable,
            installed_at: Library::now(),
            verified: true,
            staged: false,
            artifact: ArtifactIdentity::default(),
            manifest_sha256: String::new(),
            selected_executable: PathBuf::new(),
            runtime: None,
        };
        let previous = make_install("previous", "1.0.0");
        let mut active = make_install("active", "2.0.0");
        let staged = make_install("staged", "3.0.0");
        library.register_install(&previous, true).unwrap();
        library.register_install(&active, true).unwrap();
        library.register_install(&staged, false).unwrap();
        active.manifest_sha256 = "a".repeat(64);
        active.selected_executable = PathBuf::from("Lighthouse.exe");

        library.update_install_manifest(&active).unwrap();

        let status = library
            .status("lighthouse", ReleaseChannel::Stable)
            .unwrap();
        assert_eq!(status.active.as_ref().unwrap().id, "active");
        assert_eq!(status.active.unwrap().manifest_sha256, "a".repeat(64));
        assert_eq!(status.previous.unwrap().id, "previous");
        assert_eq!(status.staged.unwrap().id, "staged");
    }

    #[test]
    fn bulk_status_read_query_count_is_bounded_at_scale() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let mut connection = library.connection().unwrap();
        let transaction = connection.transaction().unwrap();
        let mut prior_count = 0;
        for record_count in [250, 500, 1_000, 5_000] {
            for index in prior_count..record_count {
                let port_id = format!("port-{index:04}");
                transaction
                    .execute(
                        "INSERT INTO port_settings(port_id, channel, update_policy)
                         VALUES (?1, 'stable', 'notify')",
                        [&port_id],
                    )
                    .unwrap();
                transaction
                    .execute(
                        "INSERT INTO launch_history(port_id, last_launched_at, successful_launches)
                         VALUES (?1, ?2, ?3)",
                        params![port_id, index as i64, index as i64],
                    )
                    .unwrap();
            }
            prior_count = record_count;
            let ports = (0..record_count)
                .map(|index| (format!("port-{index:04}"), ReleaseChannel::Stable))
                .collect::<Vec<_>>();

            let (statuses, metrics) = library
                .statuses_from_with_metrics(&transaction, &ports)
                .unwrap();

            assert_eq!(statuses.len(), record_count);
            assert_eq!(
                metrics.sqlite_query_count,
                5 * record_count.div_ceil(status_ports_per_query(&transaction).unwrap()) + 1
            );
            assert_eq!(metrics.settings_row_count, record_count);
            assert_eq!(metrics.install_row_count, 0);
            assert_eq!(metrics.external_runtime_row_count, 0);
            assert_eq!(metrics.launch_history_row_count, record_count);
            assert_eq!(metrics.update_snapshot_row_count, 0);
            assert_eq!(statuses.first().unwrap().port_id, "port-0000");
            assert_eq!(
                statuses.last().unwrap().successful_launches,
                (record_count - 1) as u64
            );
        }
        transaction.commit().unwrap();
    }

    #[test]
    fn status_reads_chunk_to_the_connection_variable_limit_and_preserve_order() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let connection = library.connection().unwrap();
        connection
            .set_limit(Limit::SQLITE_LIMIT_VARIABLE_NUMBER, 9)
            .unwrap();
        for index in 0..10 {
            connection
                .execute(
                    "INSERT INTO port_settings(port_id, channel, update_policy)
                     VALUES (?1, 'stable', 'notify')",
                    [format!("port-{index:02}")],
                )
                .unwrap();
        }
        let ports = (0..10)
            .rev()
            .map(|index| (format!("port-{index:02}"), ReleaseChannel::Stable))
            .collect::<Vec<_>>();

        let (statuses, metrics) = library
            .statuses_from_with_metrics(&connection, &ports)
            .unwrap();

        assert_eq!(metrics.sqlite_query_count, 21);
        assert_eq!(statuses.len(), 10);
        assert_eq!(statuses[0].port_id, "port-09");
        assert_eq!(statuses[9].port_id, "port-00");
    }

    #[test]
    fn single_status_read_decodes_only_requested_port_rows() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let target_install = InstallRecord {
            id: "target-install".into(),
            port_id: "target-port".into(),
            version: "1.0.0".into(),
            path: temporary.path().join("target-port"),
            channel: ReleaseChannel::Stable,
            installed_at: Library::now(),
            verified: true,
            staged: false,
            artifact: ArtifactIdentity::default(),
            manifest_sha256: String::new(),
            selected_executable: PathBuf::from("game.exe"),
            runtime: None,
        };
        library.register_install(&target_install, true).unwrap();
        library
            .connection()
            .unwrap()
            .execute(
                "INSERT INTO launch_history(port_id, last_launched_at, successful_launches)
                 VALUES ('target-port', 7, 3)",
                [],
            )
            .unwrap();
        library
            .store_update_snapshot(&UpdateCheck {
                exact_release: None,
                channel_latest_version: None,
                port_id: "target-port".into(),
                channel: ReleaseChannel::Stable,
                installed_version: Some("1.0.0".into()),
                installed_artifact: None,
                installed_runtime: None,
                required_runtime: None,
                update_available: false,
                release: crate::ResolvedRelease {
                    version: "1.0.0".into(),
                    channel: ReleaseChannel::Stable,
                    published_at: None,
                    asset: crate::ReleaseAsset {
                        name: "archive.zip".into(),
                        url: "https://example.invalid/archive.zip".into(),
                        size: 1,
                        sha256: "a".repeat(64),
                    },
                    uploader_continuity: None,
                },
                upstream_activity: None,
            })
            .unwrap();

        let mut connection = library.connection().unwrap();
        let transaction = connection.transaction().unwrap();
        let mut prior_count = 0;
        for unrelated_count in [1, 250, 1_000, 5_000] {
            for index in prior_count..unrelated_count {
                let port_id = format!("unrelated-{index:04}");
                transaction
                    .execute(
                        "INSERT INTO port_settings(port_id, channel, update_policy)
                         VALUES (?1, 'not-a-channel', 'notify')",
                        [&port_id],
                    )
                    .unwrap();
                transaction
                    .execute(
                        "INSERT INTO installs(
                            id, port_id, version, path, channel, installed_at, verified, staged,
                            artifact_name, artifact_sha256, artifact_size, manifest_sha256,
                            selected_executable, runtime_json
                         ) VALUES (?1, ?2, '1.0.0', 'C:/unrelated', 'stable', 0, 1, 0,
                                   'archive.zip', ?3, 1, ?3, 'game.exe', 'not-json')",
                        params![
                            format!("unrelated-install-{index:04}"),
                            port_id,
                            "b".repeat(64)
                        ],
                    )
                    .unwrap();
                transaction
                    .execute(
                        "INSERT INTO launch_history(port_id, last_launched_at, successful_launches)
                         VALUES (?1, 0, 0)",
                        [&port_id],
                    )
                    .unwrap();
                transaction
                    .execute(
                        "INSERT INTO update_snapshots(port_id, check_json, checked_at)
                         VALUES (?1, 'not-json', 0)",
                        [&port_id],
                    )
                    .unwrap();
            }
            prior_count = unrelated_count;

            let (statuses, metrics) = library
                .statuses_from_with_metrics(
                    &transaction,
                    &[("target-port".into(), ReleaseChannel::Stable)],
                )
                .unwrap();
            assert_eq!(statuses.len(), 1);
            assert_eq!(statuses[0].active.as_ref().unwrap().id, "target-install");
            assert_eq!(statuses[0].successful_launches, 3);
            assert_eq!(metrics.sqlite_query_count, 6);
            assert_eq!(metrics.settings_row_count, 1);
            assert_eq!(metrics.install_row_count, 1);
            assert_eq!(metrics.launch_history_row_count, 1);
            assert_eq!(metrics.update_snapshot_row_count, 1);
        }
        transaction.commit().unwrap();
    }

    #[test]
    fn scoped_status_read_still_rejects_relevant_corruption() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        library
            .connection()
            .unwrap()
            .execute(
                "INSERT INTO port_settings(port_id, channel, update_policy)
                 VALUES ('target-port', 'not-a-channel', 'notify')",
                [],
            )
            .unwrap();

        let error = library
            .status("target-port", ReleaseChannel::Stable)
            .unwrap_err();

        assert_eq!(error.code, crate::ErrorCode::Usage);
        assert!(error.message.contains("unknown release channel"));
    }

    #[test]
    fn scoped_source_read_does_not_decode_unrelated_records() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let connection = library.connection().unwrap();
        connection
            .execute(
                "INSERT INTO sources(
                    profile_id, path, sha256, size, storage_sha256, storage_size,
                    updated_at, observed_identity_json
                 ) VALUES ('target-source', 'target.bin', ?1, 1, ?1, 1, 7, NULL)",
                ["a".repeat(64)],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO sources(
                    profile_id, path, sha256, size, storage_sha256, storage_size,
                    updated_at, observed_identity_json
                 ) VALUES ('unrelated-source', 'other.bin', ?1, 1, ?1, 1, 7, 'not-json')",
                ["b".repeat(64)],
            )
            .unwrap();

        let sources = library.sources_for(&["target-source".into()]).unwrap();

        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].profile_id, "target-source");
        assert!(library.sources().is_err());
    }

    #[test]
    fn change_observer_compares_data_version_on_one_persistent_connection() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let mut observer = library.change_observer().unwrap();

        assert!(!observer.changed().unwrap());
        library
            .ensure_settings("target-port", ReleaseChannel::Stable)
            .unwrap();
        assert!(observer.changed().unwrap());
        assert!(!observer.changed().unwrap());

        let mut replacement = library.change_observer().unwrap();
        assert!(!replacement.changed().unwrap());
        library
            .set_update_policy(
                "target-port",
                UpdatePolicy::Automatic,
                ReleaseChannel::Stable,
            )
            .unwrap();
        assert!(replacement.changed().unwrap());
    }

    #[test]
    fn complete_install_inventory_uses_one_query_at_scale() {
        for record_count in [250, 500, 1_000] {
            let temporary = tempdir().unwrap();
            let library = Library::open(temporary.path()).unwrap();
            let mut connection = library.connection().unwrap();
            let transaction = connection.transaction().unwrap();
            for index in 0..record_count {
                transaction
                    .execute(
                        "INSERT INTO installs(
                            id, port_id, version, path, channel, installed_at, verified, staged,
                            artifact_name, artifact_sha256, artifact_size, manifest_sha256,
                            selected_executable, runtime_json
                         ) VALUES (?1, ?2, '1.0.0', ?3, 'stable', ?4, 1, 0,
                                   'archive.zip', ?5, 1, ?5, 'game.exe', NULL)",
                        params![
                            format!("install-{index:04}"),
                            format!("port-{index:04}"),
                            format!("C:/library/port-{index:04}"),
                            index as i64,
                            "a".repeat(64),
                        ],
                    )
                    .unwrap();
            }
            transaction.commit().unwrap();

            let (installs, metrics) = Library::installs_from_with_metrics(&connection).unwrap();

            assert_eq!(installs.len(), record_count);
            assert_eq!(metrics.sqlite_query_count, 1);
            assert_eq!(installs.first().unwrap().id, "install-0000");
            assert_eq!(
                installs.last().unwrap().id,
                format!("install-{:04}", record_count - 1)
            );
        }
    }

    #[test]
    fn port_install_paths_do_not_decode_unrelated_install_rows() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        for port_id in ["target", "unrelated"] {
            library
                .register_install(
                    &InstallRecord {
                        id: format!("{port_id}-install"),
                        port_id: port_id.into(),
                        version: "1.0.0".into(),
                        path: temporary.path().join(port_id),
                        channel: ReleaseChannel::Stable,
                        installed_at: Library::now(),
                        verified: true,
                        staged: false,
                        artifact: ArtifactIdentity::default(),
                        manifest_sha256: "a".repeat(64),
                        selected_executable: PathBuf::from("game.exe"),
                        runtime: None,
                    },
                    false,
                )
                .unwrap();
        }
        library
            .connection()
            .unwrap()
            .execute(
                "UPDATE installs SET channel='invalid' WHERE port_id='unrelated'",
                [],
            )
            .unwrap();

        assert_eq!(
            library.port_install_paths("target").unwrap(),
            [temporary.path().join("target")]
        );
        let installs = library.installs_for_port("target").unwrap();
        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].id, "target-install");
        assert!(library.installs_for_port("absent").unwrap().is_empty());
        assert!(library.installs_for_port("unrelated").is_err());
        assert!(library.all_installs().is_err());
    }

    #[test]
    fn connections_wait_for_short_lived_cross_process_contention() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let connection = library.connection().unwrap();
        let timeout_ms: u64 = connection
            .pragma_query_value(None, "busy_timeout", |row| row.get(0))
            .unwrap();

        assert_eq!(timeout_ms, 10_000);
    }

    #[test]
    fn successful_launch_history_is_monotonic_and_visible_in_status() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();

        library.record_successful_launch("lighthouse").unwrap();
        library.record_successful_launch("lighthouse").unwrap();

        let status = library
            .status("lighthouse", ReleaseChannel::Stable)
            .unwrap();
        assert_eq!(status.successful_launches, 2);
        assert!(status.last_launched_at.is_some());
    }

    #[test]
    fn activity_history_persists_typed_successes_and_failures_newest_first() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let installed = library
            .begin_activity(
                ActivityOperation::Install,
                ActivityTargetKind::Port,
                Some("lighthouse"),
            )
            .unwrap();
        library
            .finish_activity(&installed.id, ActivityStatus::Succeeded, None)
            .unwrap();
        let verified = library
            .begin_activity(
                ActivityOperation::VerifySource,
                ActivityTargetKind::Source,
                Some("star-fox-64"),
            )
            .unwrap();
        library
            .finish_activity(&verified.id, ActivityStatus::Failed, Some("source changed"))
            .unwrap();

        let activities = library.activities(50).unwrap();
        assert_eq!(activities.len(), 2);
        assert_eq!(activities[0].id, verified.id);
        assert_eq!(activities[0].status, ActivityStatus::Failed);
        assert_eq!(activities[0].message.as_deref(), Some("source changed"));
        assert!(activities[0].finished_at.is_some());
        assert_eq!(activities[1].operation, ActivityOperation::Install);
        assert_eq!(activities[1].target_kind, ActivityTargetKind::Port);
        assert_eq!(activities[1].target_id.as_deref(), Some("lighthouse"));
    }

    #[test]
    fn port_locks_isolate_ports_and_release_on_drop() {
        let temporary = tempdir().unwrap();
        let first = Library::open(temporary.path()).unwrap();
        let second = Library::open(temporary.path()).unwrap();
        let lighthouse = first.try_lock_port("lighthouse", "launch").unwrap();

        let conflict = second.try_lock_port("lighthouse", "update").unwrap_err();
        assert_eq!(conflict.code, crate::ErrorCode::Conflict);
        assert_eq!(conflict.details["port_id"], "lighthouse");
        assert_eq!(conflict.details["operation"], "update");
        let other = second.try_lock_port("starship", "update").unwrap();

        drop(other);
        drop(lighthouse);
        second.try_lock_port("lighthouse", "update").unwrap();
    }

    #[test]
    fn busy_port_refusal_names_the_last_mutating_owner() {
        let temporary = tempdir().unwrap();
        let first = Library::open(temporary.path()).unwrap();
        let second = Library::open(temporary.path()).unwrap();
        let held = first
            .try_lock_port("lighthouse", "relocate-output")
            .unwrap();

        let conflict = second.try_lock_port("lighthouse", "adopt").unwrap_err();
        assert_eq!(conflict.details["operation"], "adopt");
        assert_eq!(conflict.details["last_owner_operation"], "relocate-output");
        assert_eq!(
            conflict.details["last_owner_pid"],
            std::process::id().to_string()
        );
        assert!(conflict.details.contains_key("last_owner_started_at"));

        // A read-only probe never replaces the record or adds one of its own.
        drop(held);
        let probe = second.try_probe_port_lock("starship").unwrap().unwrap();
        let refused = first.try_lock_port("starship", "update").unwrap_err();
        assert!(!refused.details.contains_key("last_owner_operation"));
        drop(probe);

        // A record that is not a regular file is ignored, not followed.
        let key = hex::encode(Sha256::digest("lighthouse".as_bytes()));
        let owner = temporary.path().join("locks").join(format!("{key}.owner"));
        std::fs::remove_file(&owner).unwrap();
        std::fs::create_dir(&owner).unwrap();
        let held = first.try_lock_port("lighthouse", "launch").unwrap();
        let refused = second.try_lock_port("lighthouse", "update").unwrap_err();
        assert!(!refused.details.contains_key("last_owner_operation"));
        drop(held);
    }

    #[test]
    fn overlapping_in_process_reads_cannot_starve_a_waiting_writer() {
        let temporary = tempdir().unwrap();
        let library = Library::open(temporary.path()).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        // Two readers alternate so a shared lock is always held unless new
        // readers hold off for the waiting writer.
        let readers = (0..2)
            .map(|offset| {
                let library = library.clone();
                let stop = stop.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(offset * 30));
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        if let Ok(guard) =
                            library.try_read_lock_port("lighthouse", "read-capabilities")
                        {
                            std::thread::sleep(std::time::Duration::from_millis(60));
                            drop(guard);
                        }
                    }
                })
            })
            .collect::<Vec<_>>();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let result = library.try_lock_port("lighthouse", "remove");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let result = result.map(drop);
        for reader in readers {
            reader.join().unwrap();
        }
        result.expect("a waiting writer must acquire between overlapping reads");
        assert!(!port_writer_waiting(&temporary.path().join("locks").join(
            format!(
                "{}.lock",
                hex::encode(Sha256::digest("lighthouse".as_bytes()))
            )
        )));
    }

    #[test]
    fn writers_wait_out_read_only_views_but_refuse_other_writers() {
        let temporary = tempdir().unwrap();
        let first = Library::open(temporary.path()).unwrap();
        let second = Library::open(temporary.path()).unwrap();

        // Readers admit each other and never publish an owner record.
        let key = hex::encode(Sha256::digest("lighthouse".as_bytes()));
        let owner = temporary.path().join("locks").join(format!("{key}.owner"));
        let reader = first
            .try_read_lock_port("lighthouse", "read-game-settings")
            .unwrap();
        let other_reader = second
            .try_read_lock_port("lighthouse", "read-game-settings")
            .unwrap();
        drop(other_reader);
        assert!(!owner.exists());

        // A writer arriving during a read waits for it instead of refusing.
        let started = std::time::Instant::now();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(reader);
        });
        let writer = second.try_lock_port("lighthouse", "adopt").unwrap();
        release.join().unwrap();
        assert!(started.elapsed() >= std::time::Duration::from_millis(150));

        // While a writer holds the lock, readers and writers refuse at once.
        let started = std::time::Instant::now();
        let refused = first
            .try_read_lock_port("lighthouse", "read-game-settings")
            .unwrap_err();
        assert_eq!(refused.code, crate::ErrorCode::Conflict);
        let refused = first.try_lock_port("lighthouse", "update").unwrap_err();
        assert_eq!(refused.details["last_owner_operation"], "adopt");
        assert!(started.elapsed() < READER_YIELD_BUDGET);
        drop(writer);

        // A read that outlasts the budget still ends in an actionable refusal.
        let reader = first
            .try_read_lock_port("lighthouse", "read-game-settings")
            .unwrap();
        let started = std::time::Instant::now();
        let refused = second.try_lock_port("lighthouse", "update").unwrap_err();
        assert_eq!(refused.code, crate::ErrorCode::Conflict);
        assert_eq!(refused.details["held_by"], "read_only_views");
        assert!(!refused.details.contains_key("last_owner_operation"));
        assert!(started.elapsed() >= READER_YIELD_BUDGET);
        // Probes never wait for readers.
        let started = std::time::Instant::now();
        assert!(second.try_probe_port_lock("lighthouse").unwrap().is_none());
        assert!(started.elapsed() < READER_YIELD_BUDGET);
        drop(reader);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&std::fs::read(&owner).unwrap()).unwrap()["operation"],
            "adopt"
        );
    }
}
