//! Chunked listing manifest reader (catalog distribution phase 2, design PR 4).
//!
//! [`docs/design/CATALOG-DISTRIBUTION-SCALING.md`] sections 3.2, 3.6 and 3.8
//! specify this reader. It is inert until signed policy names
//! [`MANIFEST_TARGET`]: with no manifest published, no table here is read for
//! selection and every listing path behaves as before.
//!
//! Trust: the manifest is an `official-policy` target, acquired through the
//! same scoped delegation, length and digest checks as the compact carrier.
//! Objects are outside TUF. Each is named by the manifest by stored length and
//! SHA-256, fetched only from a URL derived from that validated digest, and
//! decoded by `portcove-listing-carrier`. Nothing gains authority until one
//! `Immediate` admission transaction adopts the assembled generation.
//!
//! [`docs/design/CATALOG-DISTRIBUTION-SCALING.md`]: ../../../docs/design/CATALOG-DISTRIBUTION-SCALING.md

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use futures_util::{StreamExt, TryStreamExt, stream};
use portcove_listing_carrier::manifest::{
    self as carrier, Freshness, Manifest, ManifestError, Stream,
};
use reqwest::Url;
use rusqlite::{Connection, OptionalExtension, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tough::{Repository, Transport, TransportError, TransportErrorKind};

use super::{
    AuthenticatedListings, ELEMENT_WORKING_BUDGET, LISTING_WORKING_BYTES, ListingAdmissionProof,
    ListingDeliveryDocument, WITHDRAWAL_WORKING_BYTES,
};
use crate::definition_repository::publisher_policy::PolicyProvenance;
use crate::{ErrorCode, Library, PortcoveError, Result};

pub(crate) use carrier::MANIFEST_TARGET;

/// The capability this reader generation advertises in
/// `listing_delivery_carriers`. The released-reader gate reads it.
pub(crate) const MANIFEST_CARRIER: &str = carrier::CHUNKED_MANIFEST_FEATURE;

/// Largest assembled listing document. Assembly emits each record's value once
/// (its chunk line wrapper and header are dropped) plus the manifest's
/// withdrawals, so a plan within the aggregate decoded bound and the manifest
/// byte bound assembles within their sum. The selection row stores it.
pub(crate) const MAX_ASSEMBLED_DOCUMENT_BYTES: usize =
    carrier::MAX_MANIFEST_DECODED_BYTES as usize + carrier::MAX_MANIFEST_BYTES;

/// Staged objects that no adopted manifest names are collected after this
/// (design 3.8): they cover a refresh interrupted and resumed within a week.
pub(crate) const STAGED_OBJECT_RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Largest stored failure reason. Reasons are fixed Core messages, well
/// below this; the bound protects the diagnostic row.
pub(crate) const MAX_FAILURE_REASON_BYTES: usize = 1024;

const FAILURE_DETAIL: &str = "listing_manifest_failure";

/// The largest decoded object: the freshness object bound exceeds the
/// single-record chunk bound.
fn max_object_stored_bytes() -> usize {
    carrier::max_stored_length(
        carrier::MAX_FRESHNESS_DECODED_BYTES.max(carrier::MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES),
    )
}

/// Why a manifest generation was not adopted (design 3.6 step 8). The stored
/// listing state and every floor are unchanged by each of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ListingManifestFailure {
    /// A named object or the manifest could not be fetched completely.
    Incomplete,
    /// The manifest, an object or the assembled generation failed verification,
    /// replay or revision checks.
    Verification,
    /// Core validation refused the assembled generation as unsupported.
    Unsupported,
    /// A well-formed manifest beyond this release: a newer schema, feature,
    /// listing format or bound. The application updater is the path forward.
    UpdateRequired,
    /// A request, the progress timeout or the overall deadline expired.
    Deadline,
}

impl ListingManifestFailure {
    const ALL: [Self; 5] = [
        Self::Incomplete,
        Self::Verification,
        Self::Unsupported,
        Self::UpdateRequired,
        Self::Deadline,
    ];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Incomplete => "incomplete",
            Self::Verification => "verification",
            Self::Unsupported => "unsupported",
            Self::UpdateRequired => "update_required",
            Self::Deadline => "deadline",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|code| code.as_str() == value)
    }

    /// The typed code of a manifest refusal. Errors raised outside this module
    /// (TUF acquisition, Core validation) are classified by their error code.
    pub(crate) fn of(error: &PortcoveError) -> Self {
        error
            .details
            .get(FAILURE_DETAIL)
            .and_then(|code| Self::parse(code))
            .unwrap_or(match error.code {
                _ if crate::catalog::listings::requires_newer_listing_reader(error) => {
                    Self::UpdateRequired
                }
                ErrorCode::Unsupported => Self::Unsupported,
                ErrorCode::Network => Self::Incomplete,
                _ => Self::Verification,
            })
    }
}

/// Manifest delivery state, present only when a manifest was adopted or refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ListingManifestStatus {
    /// Whether the selected listings are an adopted manifest generation.
    pub selected: bool,
    /// The latest refusal since the last adoption. It changed no stored state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_failure: Option<ListingManifestAttempt>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ListingManifestAttempt {
    pub code: ListingManifestFailure,
    pub reason: String,
    pub attempted_at: String,
    /// Whether compact still delivered at this attempt, so catalog updates
    /// keep arriving through it. Always `false` for a refusal of an acquired
    /// manifest generation during admission, which never falls back.
    pub compact_fallback: bool,
}

pub(crate) fn failure(code: ListingManifestFailure, message: impl Into<String>) -> PortcoveError {
    let error = match code {
        ListingManifestFailure::Incomplete | ListingManifestFailure::Deadline => {
            PortcoveError::network(message)
        }
        ListingManifestFailure::Verification => PortcoveError::verification(message),
        ListingManifestFailure::Unsupported => PortcoveError::unsupported(message),
        ListingManifestFailure::UpdateRequired => PortcoveError::unsupported(message)
            .with_known_cause(crate::failure::KnownFailureCause::NewerListingFormat),
    };
    error.detail(FAILURE_DETAIL, code.as_str())
}

fn from_carrier(error: ManifestError) -> PortcoveError {
    match error {
        ManifestError::Invalid(reason) => failure(
            ListingManifestFailure::Verification,
            format!("the listing manifest or one of its objects is invalid: {reason}"),
        ),
        ManifestError::UpdateRequired(reason) => failure(
            ListingManifestFailure::UpdateRequired,
            format!("update Portcove to receive catalog updates: {reason}"),
        ),
    }
}

/// Tag an error from Core validation of the assembled generation.
fn tagged(error: PortcoveError) -> PortcoveError {
    let code = ListingManifestFailure::of(&error);
    error.detail(FAILURE_DETAIL, code.as_str())
}

/// The adoption proof of a manifest generation: the manifest's own policy
/// provenance (its `target_sha256` is the manifest digest) and the digest of
/// the canonical assembled document.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ManifestListingProof {
    pub(super) manifest: PolicyProvenance,
    pub(super) assembled_sha256: String,
}

/// Per-object transport limits. Production uses [`FetchLimits::RELEASE`],
/// the existing transport values of design 3.9.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FetchLimits {
    pub(crate) request: Duration,
    pub(crate) progress: Duration,
    pub(crate) concurrency: usize,
    /// The overall deadline from planned stored bytes.
    pub(crate) deadline: fn(u64) -> Duration,
}

impl FetchLimits {
    pub(crate) const RELEASE: Self = Self {
        request: carrier::FETCH_REQUEST_TIMEOUT,
        progress: carrier::FETCH_PROGRESS_TIMEOUT,
        concurrency: carrier::FETCH_CONCURRENCY_LIMIT,
        deadline: carrier::overall_deadline,
    };
}

/// Where manifest objects are fetched from. The served object directory is the
/// sibling `objects/sha256/` of the targets base: for the official source, the
/// targets base is `…/catalog/targets/` and objects are under
/// `…/catalog/objects/sha256/` (`portcove_listing_carrier::manifest::OBJECT_DIRECTORY`).
#[derive(Clone, Copy)]
pub(crate) struct ObjectSource<'a> {
    pub(crate) transport: &'a dyn Transport,
    pub(crate) base: &'a Url,
}

pub(crate) fn objects_base(targets_base: &Url) -> Result<Url> {
    targets_base
        .join("../objects/sha256/")
        .map_err(|_| PortcoveError::usage("invalid listing object base URL"))
}

pub(crate) fn named(repository: &Repository) -> bool {
    repository
        .all_targets()
        .any(|(name, _)| name.raw() == MANIFEST_TARGET)
}

fn digest(bytes: &[u8]) -> String {
    super::super::digest(bytes)
}

/// The listing format, element budget and every carrier bound are checked
/// before any object is fetched (design 3.6 step 4).
fn check_plan(manifest: &Manifest) -> Result<()> {
    crate::catalog::listings::require_supported_listing_format(u64::from(manifest.listing_format))
        .map_err(tagged)?;
    let charge = manifest
        .stream(Stream::Descriptive)
        .records
        .saturating_mul(LISTING_WORKING_BYTES)
        .saturating_add(
            manifest
                .withdrawn_ids
                .len()
                .saturating_mul(WITHDRAWAL_WORKING_BYTES),
        );
    if charge > ELEMENT_WORKING_BUDGET {
        return Err(failure(
            ListingManifestFailure::UpdateRequired,
            "update Portcove to receive catalog updates: the listing manifest exceeds this release's element budget",
        ));
    }
    Ok(())
}

/// One object the manifest names: its stored length and how it decodes.
#[derive(Clone, Copy)]
enum Named<'a> {
    Chunk(Stream, &'a carrier::ChunkEntry),
    Freshness(&'a carrier::FreshnessEntry),
}

impl Named<'_> {
    fn length(self) -> usize {
        match self {
            Self::Chunk(_, chunk) => chunk.length,
            Self::Freshness(entry) => entry.length,
        }
    }
}

fn decoded_digest(named: Named<'_>) -> &str {
    match named {
        Named::Chunk(_, chunk) => &chunk.decoded_sha256,
        Named::Freshness(entry) => &entry.decoded_sha256,
    }
}

enum Decoded {
    Chunk(Vec<(String, serde_json::Value)>),
    Freshness(Vec<Freshness>),
}

fn decode(named: Named<'_>, stored: &[u8]) -> Result<Decoded> {
    match named {
        Named::Chunk(stream, chunk) => {
            carrier::decode_chunk(stream, chunk, stored).map(Decoded::Chunk)
        }
        Named::Freshness(entry) => carrier::decode_freshness(entry, stored).map(Decoded::Freshness),
    }
    .map_err(from_carrier)
}

fn inventory(manifest: &Manifest) -> Result<BTreeMap<&str, Named<'_>>> {
    let mut named = BTreeMap::new();
    for stream in Stream::ALL {
        for chunk in &manifest.stream(stream).chunks {
            if named
                .insert(chunk.sha256.as_str(), Named::Chunk(stream, chunk))
                .is_some()
            {
                return Err(failure(
                    ListingManifestFailure::Verification,
                    "the listing manifest names one object twice",
                ));
            }
        }
    }
    if named
        .insert(
            manifest.freshness.sha256.as_str(),
            Named::Freshness(&manifest.freshness),
        )
        .is_some()
    {
        return Err(failure(
            ListingManifestFailure::Verification,
            "the listing manifest names one object twice",
        ));
    }
    Ok(named)
}

/// Cached stored bytes for `digests`. A row whose bytes no longer match its
/// key is deleted and fetched again.
fn cached(connection: &Connection, digests: &[&str]) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut select = connection.prepare("SELECT stored FROM catalog_object WHERE sha256=?1")?;
    let mut corrupt = Vec::new();
    for sha256 in digests {
        let stored: Option<Vec<u8>> = select.query_row([sha256], |row| row.get(0)).optional()?;
        match stored {
            Some(stored) if digest(&stored) == *sha256 => {
                found.insert((*sha256).to_owned(), stored);
            }
            Some(_) => corrupt.push(*sha256),
            None => {}
        }
    }
    for sha256 in corrupt {
        // Re-check the state: another process may have adopted this object since
        // the select, and collection must never remove an active object.
        connection.execute(
            "DELETE FROM catalog_object WHERE sha256=?1 AND state='staged'",
            [sha256],
        )?;
    }
    Ok(found)
}

/// A local storage error while caching objects is retryable, not a
/// verification refusal: the next attempt can succeed (for example after
/// SQLite reports the library busy).
fn storage_failure(error: impl Into<PortcoveError>) -> PortcoveError {
    let error = error.into();
    failure(
        ListingManifestFailure::Incomplete,
        format!(
            "listing objects could not be stored locally: {}",
            error.message
        ),
    )
}

/// Drop staged objects that this plan does not name (design 3.9 bounds the
/// staged set to one generation): a newer manifest supersedes an abandoned
/// attempt. Staged objects the plan names stay for reuse.
fn collect_unplanned(connection: &Connection, planned: &BTreeSet<&str>) -> Result<()> {
    let mut select =
        connection.prepare("SELECT sha256 FROM catalog_object WHERE state='staged'")?;
    let unplanned: Vec<String> = select
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|sha256| !planned.contains(sha256.as_str()))
        .collect();
    drop(select);
    for sha256 in unplanned {
        // Re-check the state: another process may have adopted this object since
        // the select, and collection must never remove an active object.
        connection.execute(
            "DELETE FROM catalog_object WHERE sha256=?1 AND state='staged'",
            [sha256],
        )?;
    }
    Ok(())
}

/// Stage one verified object. It gains no authority: only an adoption marks
/// it active, and collection removes it if no adoption names it.
fn stage(connection: &Connection, sha256: &str, stored: &[u8], decoded_sha256: &str) -> Result<()> {
    connection.execute(
        "INSERT INTO catalog_object(sha256,stored,decoded_sha256,state,staged_at)
         VALUES(?1,?2,?3,'staged',?4) ON CONFLICT(sha256) DO NOTHING",
        params![sha256, stored, decoded_sha256, Library::now()],
    )?;
    Ok(())
}

fn transport_failure(error: &TransportError) -> PortcoveError {
    failure(
        ListingManifestFailure::Incomplete,
        if error.kind() == TransportErrorKind::FileNotFound {
            "a listing object named by the manifest is missing"
        } else {
            "a listing object could not be fetched"
        },
    )
}

/// Fetch one object, bounded by its stored length, from its digest-derived URL.
async fn fetch_object(
    source: ObjectSource<'_>,
    sha256: &str,
    length: usize,
    timeout: Duration,
) -> Result<Vec<u8>> {
    // The URL is derived only from a validated digest and the fixed suffix.
    if carrier::object_path(sha256).is_none() {
        return Err(failure(
            ListingManifestFailure::Verification,
            "a listing object digest is not 64 lowercase hex digits",
        ));
    }
    let url = source
        .base
        .join(&format!("{sha256}{}", carrier::OBJECT_SUFFIX))
        .map_err(|_| PortcoveError::usage("invalid listing object URL"))?;
    let read = async {
        let mut body = source
            .transport
            .fetch(url)
            .await
            .map_err(|error| transport_failure(&error))?;
        let mut bytes = Vec::with_capacity(length);
        while let Some(chunk) = body
            .try_next()
            .await
            .map_err(|error| transport_failure(&error))?
        {
            if chunk.len() > length - bytes.len() {
                return Err(failure(
                    ListingManifestFailure::Verification,
                    "a listing object exceeds its stored length",
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    };
    tokio::time::timeout(timeout, read)
        .await
        .unwrap_or_else(|_| {
            Err(failure(
                ListingManifestFailure::Deadline,
                "a listing object request timed out",
            ))
        })
}

/// A test hook that fails the reader at one step (T-INT). Outside tests every
/// check passes.
pub(crate) mod fault {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) enum Step {
        /// After the plan is checked, before any object fetch.
        Planned,
        /// After this many objects were fetched, verified and staged.
        Staged(usize),
        /// After every object is present, before assembly.
        Fetched,
        /// After assembly and Core validation, before adoption.
        Assembled,
        /// Inside the adoption transaction, after every write, before commit.
        Adopting,
        /// After the adoption transaction committed. Only a process kill
        /// observes this point; an injected error here would misreport a commit.
        Adopted,
    }

    #[cfg(test)]
    impl Step {
        /// The process-kill name: `planned`, `staged:N`, `fetched`,
        /// `assembled`, `adopting` or `adopted`.
        pub(crate) fn name(self) -> String {
            match self {
                Self::Planned => "planned".into(),
                Self::Staged(count) => format!("staged:{count}"),
                Self::Fetched => "fetched".into(),
                Self::Assembled => "assembled".into(),
                Self::Adopting => "adopting".into(),
                Self::Adopted => "adopted".into(),
            }
        }
    }

    /// The process-kill harness variable: the test child aborts at the named
    /// step, as a kill would, without unwinding or closing the library. Every
    /// in-process listing test passes these points too, so a shell that sets
    /// it aborts the whole test binary; the parent sets it only for its child.
    #[cfg(test)]
    pub(crate) const ABORT_AT: &str = "PORTCOVE_TEST_LISTING_ABORT_AT";

    /// Abort the test process when the harness names this step. Outside
    /// tests it does nothing.
    #[cfg_attr(not(test), inline)]
    pub(crate) fn kill_point(step: Step) {
        #[cfg(test)]
        if std::env::var(ABORT_AT).is_ok_and(|name| name == step.name()) {
            std::process::abort();
        }
        let _ = step;
    }

    #[cfg(test)]
    thread_local! {
        static FAULT: std::cell::Cell<Option<Step>> = const { std::cell::Cell::new(None) };
        static LIMITS: std::cell::Cell<Option<super::FetchLimits>> = const { std::cell::Cell::new(None) };
    }

    #[cfg(test)]
    pub(crate) fn inject(step: Option<Step>) {
        FAULT.with(|fault| fault.set(step));
    }

    /// Replace the release transport limits on this thread (deadline tests).
    #[cfg(test)]
    pub(crate) fn limit(limits: Option<super::FetchLimits>) {
        LIMITS.with(|cell| cell.set(limits));
    }

    pub(crate) fn limits() -> super::FetchLimits {
        #[cfg(test)]
        if let Some(limits) = LIMITS.with(std::cell::Cell::get) {
            return limits;
        }
        super::FetchLimits::RELEASE
    }

    #[cfg_attr(not(test), inline)]
    pub(crate) fn check(step: Step) -> crate::Result<()> {
        kill_point(step);
        #[cfg(test)]
        if FAULT.with(std::cell::Cell::get) == Some(step) {
            return Err(crate::PortcoveError::network(
                "injected listing manifest fault",
            ));
        }
        let _ = step;
        Ok(())
    }
}

/// Design 3.6 steps 3 to 6: acquire the named manifest, check it, fetch only
/// absent objects, then assemble and validate the generation. Every check that
/// admission makes, except the final projection, runs before any fetch.
pub(super) async fn acquire(
    library: &Library,
    repository: &Repository,
    root: &[u8],
    source: ObjectSource<'_>,
    limits: FetchLimits,
    metadata_deadline: tokio::time::Instant,
) -> Result<AuthenticatedListings> {
    if let Some(unchanged) = unchanged(library, repository, root)? {
        return Ok(unchanged);
    }
    let (manifest_bytes, provenance) = tokio::time::timeout_at(
        metadata_deadline,
        super::super::acquire_target_with_limit(
            repository,
            root,
            MANIFEST_TARGET,
            carrier::MAX_MANIFEST_BYTES as u64,
        ),
    )
    .await
    .unwrap_or_else(|_| {
        Err(failure(
            ListingManifestFailure::Deadline,
            "the listing manifest did not arrive within the acquisition limit",
        ))
    })?;
    let manifest = carrier::decode_manifest(&manifest_bytes).map_err(from_carrier)?;
    check_plan(&manifest)?;
    library
        .check_listing_revision(
            &provenance,
            manifest.listing_revision,
            Some(&provenance.target_sha256),
            None,
        )
        .map_err(tagged)?;
    let named = inventory(&manifest)?;
    fault::check(fault::Step::Planned)?;

    let digests: Vec<&str> = named.keys().copied().collect();
    let connection = library.connection().map_err(storage_failure)?;
    collect_unplanned(&connection, &named.keys().copied().collect()).map_err(storage_failure)?;
    let mut stored = cached(&connection, &digests).map_err(storage_failure)?;
    // Owned items: a stream closure over borrowed parameters is not general
    // enough for the Send bound the Desktop command wrapper requires.
    let missing: Vec<(String, usize)> = named
        .iter()
        .filter(|(sha256, _)| !stored.contains_key(**sha256))
        .map(|(sha256, object)| ((*sha256).to_owned(), object.length()))
        .collect();
    let planned: u64 = missing.iter().map(|(_, length)| *length as u64).sum();
    let deadline = tokio::time::Instant::now() + (limits.deadline)(planned);
    let mut decoded: BTreeMap<String, Decoded> = BTreeMap::new();
    let mut fetches = stream::iter(missing)
        .map(|(sha256, length): (String, usize)| async move {
            let fetched = fetch_object(source, &sha256, length, limits.request).await;
            (sha256, fetched)
        })
        .buffer_unordered(limits.concurrency.max(1));
    let mut staged = 0usize;
    loop {
        let wait = deadline.min(tokio::time::Instant::now() + limits.progress);
        let next = match tokio::time::timeout_at(wait, fetches.next()).await {
            Ok(next) => next,
            Err(_) if tokio::time::Instant::now() >= deadline => {
                return Err(failure(
                    ListingManifestFailure::Deadline,
                    "the listing manifest objects did not arrive by the overall deadline",
                ));
            }
            Err(_) => {
                return Err(failure(
                    ListingManifestFailure::Deadline,
                    "the listing manifest objects made no progress within the progress timeout",
                ));
            }
        };
        let Some((sha256, bytes)) = next else { break };
        let bytes = bytes?;
        let object = named[sha256.as_str()];
        let records = decode(object, &bytes)?;
        stage(&connection, &sha256, &bytes, decoded_digest(object)).map_err(storage_failure)?;
        staged += 1;
        fault::check(fault::Step::Staged(staged))?;
        decoded.insert(sha256.clone(), records);
        stored.insert(sha256, bytes);
    }
    drop(fetches);
    fault::check(fault::Step::Fetched)?;

    let mut take = |sha256: &str| -> Result<Decoded> {
        match decoded.remove(sha256) {
            Some(records) => Ok(records),
            None => decode(named[sha256], &stored[sha256]),
        }
    };
    let mut descriptive = Vec::with_capacity(manifest.stream(Stream::Descriptive).records);
    let mut observations = Vec::with_capacity(manifest.stream(Stream::Observations).records);
    for stream in Stream::ALL {
        for chunk in &manifest.stream(stream).chunks {
            let Decoded::Chunk(records) = take(&chunk.sha256)? else {
                unreachable!("a chunk digest names a chunk");
            };
            match stream {
                Stream::Descriptive => descriptive.extend(records),
                Stream::Observations => observations.extend(records),
            }
        }
    }
    let Decoded::Freshness(freshness) = take(&manifest.freshness.sha256)? else {
        unreachable!("the freshness digest names the freshness object");
    };
    drop(stored);
    let rows =
        carrier::assemble_listings(descriptive, observations, freshness).map_err(from_carrier)?;
    let assembled = serde_json::to_vec(&serde_json::json!({
        "listing_delivery_schema": 1,
        "revision": manifest.listing_revision,
        "withdrawn_ids": manifest.withdrawn_ids,
        "directory": {"format_version": manifest.listing_format, "listings": rows},
    }))?;
    // Core's own validators: strict records, the listing format, the element
    // budget and "invalid or conflicting listing withdrawal".
    let document =
        ListingDeliveryDocument::parse_compact_within(&assembled, MAX_ASSEMBLED_DOCUMENT_BYTES)
            .map_err(tagged)?;
    fault::check(fault::Step::Assembled)?;
    let assembled_sha256 = digest(&assembled);
    Ok(AuthenticatedListings {
        bytes: assembled,
        document,
        proof: ListingAdmissionProof::Manifest(ManifestListingProof {
            manifest: provenance,
            assembled_sha256,
        }),
        manifest: Some(manifest_bytes),
        manifest_refusal: None,
    })
}

/// The adopted generation under freshly authenticated metadata, without
/// reading the manifest or any object, when signed policy still names exactly
/// the adopted manifest digest: an exact retry (design 3.6 step 3).
fn unchanged(
    library: &Library,
    repository: &Repository,
    root: &[u8],
) -> Result<Option<AuthenticatedListings>> {
    let connection = library.connection()?;
    let Some(stored) = stored_selection(&connection)? else {
        return Ok(None);
    };
    let ListingAdmissionProof::Manifest(proof) = &stored.proof else {
        return Ok(None);
    };
    let Some(renewed) = super::super::unchanged_target_provenance(
        repository,
        root,
        MANIFEST_TARGET,
        carrier::MAX_MANIFEST_BYTES as u64,
        &proof.manifest.target_sha256,
    )?
    else {
        return Ok(None);
    };
    if renewed.anchor_sha256 != proof.manifest.anchor_sha256 {
        return Ok(None);
    }
    let assembled_sha256 = proof.assembled_sha256.clone();
    Ok(Some(AuthenticatedListings {
        proof: ListingAdmissionProof::Manifest(ManifestListingProof {
            manifest: renewed,
            assembled_sha256,
        }),
        ..stored
    }))
}

fn table_exists(connection: &Connection) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='listing_manifest_selection')",
        [],
        |row| row.get(0),
    )?)
}

/// The adopted selection's revision and anchor, without parsing its document.
pub(super) fn stored_identity(connection: &Connection) -> Result<Option<(u64, String)>> {
    if !table_exists(connection)? {
        return Ok(None);
    }
    let row: Option<(i64, String)> = connection
        .query_row(
            "SELECT revision, provenance_json FROM listing_manifest_selection WHERE singleton=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    row.map(|(revision, provenance)| {
        let ListingAdmissionProof::Manifest(proof) = serde_json::from_str(&provenance)? else {
            return Err(PortcoveError::state(
                "stored listing carrier does not match its table",
            ));
        };
        let revision = u64::try_from(revision)
            .map_err(|_| PortcoveError::state("invalid stored listing manifest revision"))?;
        Ok((revision, proof.manifest.anchor_sha256))
    })
    .transpose()
}

/// The adopted generation, re-checked against its admitted digests (design 3.8:
/// every read re-checks the assembled document's digest; nothing reassembles).
pub(super) fn stored_selection(connection: &Connection) -> Result<Option<AuthenticatedListings>> {
    if !table_exists(connection)? {
        return Ok(None);
    }
    type Row = (Vec<u8>, String, Vec<u8>, String, String, i64);
    let row: Option<Row> = connection
        .query_row(
            "SELECT manifest_bytes, manifest_sha256, assembled_document, assembled_sha256,
                    provenance_json, revision
             FROM listing_manifest_selection WHERE singleton=1",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .optional()?;
    let Some((manifest_bytes, manifest_sha256, assembled, assembled_sha256, provenance, revision)) =
        row
    else {
        return Ok(None);
    };
    let proof: ListingAdmissionProof = serde_json::from_str(&provenance)?;
    let ListingAdmissionProof::Manifest(manifest) = &proof else {
        return Err(PortcoveError::state(
            "stored listing carrier does not match its table",
        ));
    };
    manifest.manifest.validate()?;
    if digest(&manifest_bytes) != manifest_sha256
        || manifest_sha256 != manifest.manifest.target_sha256
        || digest(&assembled) != assembled_sha256
        || assembled_sha256 != manifest.assembled_sha256
    {
        return Err(PortcoveError::state(
            "stored listing bytes differ from admission",
        ));
    }
    let document =
        ListingDeliveryDocument::parse_compact_within(&assembled, MAX_ASSEMBLED_DOCUMENT_BYTES)?;
    if i64::try_from(document.revision).ok() != Some(revision) {
        return Err(PortcoveError::state(
            "stored listing manifest revision differs from its document",
        ));
    }
    Ok(Some(AuthenticatedListings {
        bytes: assembled,
        document,
        proof,
        manifest: Some(manifest_bytes),
        manifest_refusal: None,
    }))
}

/// Design 3.6 step 7, inside the caller's `Immediate` admission transaction
/// (which already re-checked the floors and advances the replay floor): upsert
/// the selection, mark its objects active, collect unnamed objects and clear
/// the recorded refusal.
pub(super) fn adopt(
    transaction: &rusqlite::Transaction<'_>,
    candidate: &AuthenticatedListings,
    proof: &ManifestListingProof,
    provenance_json: &str,
) -> Result<()> {
    let manifest_bytes = candidate
        .manifest
        .as_deref()
        .ok_or_else(|| PortcoveError::state("a manifest candidate has no manifest bytes"))?;
    let manifest = carrier::decode_manifest(manifest_bytes).map_err(from_carrier)?;
    let previous: Option<(String, Vec<u8>, Option<String>)> = transaction
        .query_row(
            "SELECT manifest_sha256, manifest_bytes, previous_manifest_sha256
             FROM listing_manifest_selection WHERE singleton=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let manifest_sha256 = &proof.manifest.target_sha256;
    // An exact retry keeps the earlier previous generation, whose objects are
    // still active: the retry collects no active object.
    let retry = previous
        .as_ref()
        .is_some_and(|(sha256, _, _)| sha256 == manifest_sha256);
    let (previous_sha256, previous_objects) = match previous {
        Some((_, _, earlier)) if retry => (earlier, BTreeSet::new()),
        Some((sha256, bytes, _)) => {
            let objects = carrier::decode_manifest(&bytes)
                .map(|prior| prior.object_digests().map(str::to_owned).collect())
                .unwrap_or_default();
            (Some(sha256), objects)
        }
        None => (None, BTreeSet::new()),
    };
    transaction.execute(
        "INSERT INTO listing_manifest_selection(singleton,manifest_sha256,manifest_bytes,
             assembled_document,assembled_sha256,provenance_json,revision,previous_manifest_sha256)
         VALUES(1,?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(singleton) DO UPDATE SET manifest_sha256=excluded.manifest_sha256,
             manifest_bytes=excluded.manifest_bytes,assembled_document=excluded.assembled_document,
             assembled_sha256=excluded.assembled_sha256,provenance_json=excluded.provenance_json,
             revision=excluded.revision,previous_manifest_sha256=excluded.previous_manifest_sha256",
        params![
            manifest_sha256,
            manifest_bytes,
            candidate.bytes,
            proof.assembled_sha256,
            provenance_json,
            i64::try_from(candidate.document.revision)
                .map_err(|_| PortcoveError::verification("invalid listing delivery revision"))?,
            previous_sha256,
        ],
    )?;
    let current: BTreeSet<String> = manifest.object_digests().map(str::to_owned).collect();
    let mut activate =
        transaction.prepare("UPDATE catalog_object SET state='active' WHERE sha256=?1")?;
    for sha256 in &current {
        activate.execute([sha256])?;
    }
    drop(activate);
    // Collection (design 3.8): keep objects named by the active or the previous
    // manifest and staged objects within their retention.
    let keep: BTreeSet<&String> = current.iter().chain(&previous_objects).collect();
    let mut rows = transaction.prepare("SELECT sha256, state, staged_at FROM catalog_object")?;
    let stale_before = Library::now() - STAGED_OBJECT_RETENTION.as_secs() as i64;
    let collected: Vec<String> = rows
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?
        .filter_map(std::result::Result::ok)
        .filter(|(sha256, state, staged_at)| {
            !keep.contains(sha256)
                && ((state == "active" && !retry)
                    || (state == "staged" && *staged_at < stale_before))
        })
        .map(|(sha256, _, _)| sha256)
        .collect();
    drop(rows);
    for sha256 in collected {
        transaction.execute("DELETE FROM catalog_object WHERE sha256=?1", [sha256])?;
    }
    transaction.execute("DELETE FROM listing_manifest_attempt", [])?;
    fault::check(fault::Step::Adopting)
}

/// The recorded form of a refusal: its typed code and a bounded reason.
pub(super) fn refusal(error: &PortcoveError) -> (ListingManifestFailure, String) {
    let mut reason = error.message.clone();
    if reason.len() > MAX_FAILURE_REASON_BYTES {
        let mut end = MAX_FAILURE_REASON_BYTES;
        while !reason.is_char_boundary(end) {
            end -= 1;
        }
        reason.truncate(end);
    }
    (ListingManifestFailure::of(error), reason)
}

/// Replace the recorded refusal. It is diagnostic only and changes no
/// listing, object authority or floor.
pub(super) fn write_refusal(
    connection: &Connection,
    (code, reason): &(ListingManifestFailure, String),
    compact_fallback: bool,
) -> Result<()> {
    connection.execute(
        "INSERT INTO listing_manifest_attempt(singleton,code,reason,attempted_at,compact_fallback)
         VALUES(1,?1,?2,?3,?4)
         ON CONFLICT(singleton) DO UPDATE SET code=excluded.code,reason=excluded.reason,
             attempted_at=excluded.attempted_at,compact_fallback=excluded.compact_fallback",
        params![code.as_str(), reason, Library::now(), compact_fallback],
    )?;
    Ok(())
}

/// Record a refusal for `catalog listing-status`. Best effort: a recording
/// failure never replaces the refusal.
pub(super) fn record_failure(library: &Library, error: &PortcoveError, compact_fallback: bool) {
    let recorded = library
        .connection()
        .and_then(|connection| write_refusal(&connection, &refusal(error), compact_fallback));
    if let Err(recording) = recorded {
        tracing::info!(error = %recording.message, "listing manifest refusal was not recorded");
    }
}

pub(super) fn last_failure(connection: &Connection) -> Result<Option<ListingManifestAttempt>> {
    if !table_exists(connection)? {
        return Ok(None);
    }
    let row: Option<(String, String, i64, bool)> = connection
        .query_row(
            "SELECT code, reason, attempted_at, compact_fallback FROM listing_manifest_attempt WHERE singleton=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    row.map(|(code, reason, attempted_at, compact_fallback)| {
        let code = ListingManifestFailure::parse(&code)
            .ok_or_else(|| PortcoveError::state("invalid stored listing manifest refusal"))?;
        let attempted_at = time::OffsetDateTime::from_unix_timestamp(attempted_at)
            .ok()
            .and_then(|at| {
                at.format(&time::format_description::well_known::Rfc3339)
                    .ok()
            })
            .ok_or_else(|| PortcoveError::state("invalid stored listing manifest refusal"))?;
        Ok(ListingManifestAttempt {
            code,
            reason,
            attempted_at,
            compact_fallback,
        })
    })
    .transpose()
}

pub(crate) fn migrate(transaction: &rusqlite::Transaction<'_>) -> Result<()> {
    transaction.execute_batch(&format!(
        "CREATE TABLE catalog_object(
            sha256 TEXT PRIMARY KEY CHECK(length(sha256)=64),
            stored BLOB NOT NULL CHECK(length(stored)<={object}),
            decoded_sha256 TEXT NOT NULL CHECK(length(decoded_sha256)=64),
            state TEXT NOT NULL CHECK(state IN ('staged','active')),
            staged_at INTEGER NOT NULL) STRICT;
         CREATE TABLE listing_manifest_selection(
            singleton INTEGER PRIMARY KEY CHECK(singleton=1),
            manifest_sha256 TEXT NOT NULL CHECK(length(manifest_sha256)=64),
            manifest_bytes BLOB NOT NULL CHECK(length(manifest_bytes)<={manifest}),
            assembled_document BLOB NOT NULL CHECK(length(assembled_document)<={assembled}),
            assembled_sha256 TEXT NOT NULL CHECK(length(assembled_sha256)=64),
            provenance_json TEXT NOT NULL CHECK(length(CAST(provenance_json AS BLOB))<=16384),
            revision INTEGER NOT NULL CHECK(revision>0),
            previous_manifest_sha256 TEXT CHECK(previous_manifest_sha256 IS NULL OR length(previous_manifest_sha256)=64)) STRICT;
         CREATE TABLE listing_manifest_attempt(
            singleton INTEGER PRIMARY KEY CHECK(singleton=1),
            code TEXT NOT NULL CHECK(code IN ('incomplete','verification','unsupported','update_required','deadline')),
            reason TEXT NOT NULL CHECK(length(CAST(reason AS BLOB))<={reason}),
            attempted_at INTEGER NOT NULL) STRICT;",
        object = max_object_stored_bytes(),
        manifest = carrier::MAX_MANIFEST_BYTES,
        assembled = MAX_ASSEMBLED_DOCUMENT_BYTES,
        reason = MAX_FAILURE_REASON_BYTES,
    ))?;
    verify(transaction)
}

pub(crate) fn verify(connection: &Connection) -> Result<()> {
    crate::database::require_columns(
        connection,
        "catalog_object",
        &["sha256", "stored", "decoded_sha256", "state", "staged_at"],
    )?;
    crate::database::require_columns(
        connection,
        "listing_manifest_selection",
        &[
            "singleton",
            "manifest_sha256",
            "manifest_bytes",
            "assembled_document",
            "assembled_sha256",
            "provenance_json",
            "revision",
            "previous_manifest_sha256",
        ],
    )?;
    crate::database::require_columns(
        connection,
        "listing_manifest_attempt",
        &["singleton", "code", "reason", "attempted_at"],
    )
}

/// Schema 82: whether the compact carrier was still published when the
/// manifest was refused, so status copy can say updates still arrive.
pub(crate) fn migrate_compact_fallback(transaction: &rusqlite::Transaction<'_>) -> Result<()> {
    transaction.execute_batch(
        "ALTER TABLE listing_manifest_attempt ADD COLUMN compact_fallback INTEGER NOT NULL
            DEFAULT 0 CHECK(compact_fallback IN (0,1));",
    )?;
    verify_compact_fallback(transaction)
}

pub(crate) fn verify_compact_fallback(connection: &Connection) -> Result<()> {
    crate::database::require_columns(
        connection,
        "listing_manifest_attempt",
        &[
            "singleton",
            "code",
            "reason",
            "attempted_at",
            "compact_fallback",
        ],
    )
}
