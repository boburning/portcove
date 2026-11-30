//! Inert chunked listing manifest and chunk format (catalog distribution phase 2).
//!
//! [`docs/design/CATALOG-DISTRIBUTION-SCALING.md`] sections 3.3, 3.4 and 3.9
//! specify this format. Nothing reads or publishes it yet: the Core reader
//! (design PR 4) and the publisher (design PR 6) are separate changes, so this
//! module grants no behavior. Every function is pure.
//!
//! A manifest names two streams and one freshness object:
//!
//! - `listings.descriptive`: every listing without `upstream_observation`;
//! - `listings.observations`: each observation without its three timestamps;
//! - the freshness object: `{id, attempted_at, observed_at, fresh_until}` per
//!   observed listing.
//!
//! Each stream partitions the 32-bit key space (the first 32 bits of the
//! SHA-256 of the UTF-8 listing ID) into chunks. Chunks only ever split, so a
//! record moves only when its own chunk splits.
//!
//! JSON numbers in records are integers only (within `i64` or `u64`). serde_json
//! does not round-trip every `f64` through its own text, so a float could make
//! a canonical line unreadable by this reader. No listing field is a float.
//!
//! An ID is never both listed and withdrawn: the encoder refuses it, and a
//! reader must refuse such a generation, as Core's compact reader does
//! ("invalid or conflicting listing withdrawal").
//!
//! Object digests depend on the gzip encoder: an upgrade of flate2 or
//! miniz_oxide that changes its output rewrites every object once. Readers
//! verify digests and never re-encode, so they are unaffected.
//!
//! [`docs/design/CATALOG-DISTRIBUTION-SCALING.md`]: ../../../docs/design/CATALOG-DISTRIBUTION-SCALING.md

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{MAX_COMPACT_RECORD_BYTES, MAX_LISTING_ENTRIES, bounded_entries, gunzip_exact};

/// The policy target that names a manifest by length and SHA-256.
pub const MANIFEST_TARGET: &str = "policy/official/catalog.manifest.json";
/// The served directory of every chunk and freshness object.
pub const OBJECT_DIRECTORY: &str = "catalog/objects/sha256/";
/// The fixed suffix after an object's digest.
pub const OBJECT_SUFFIX: &str = ".jsonl.gz";
pub const MANIFEST_SCHEMA: u32 = 1;
pub const CHUNK_SCHEMA: u32 = 1;
pub const ENVELOPE_VERSION: u32 = 1;
pub const KEY_SCHEME: &str = "sha256-id-prefix-v1";
/// The only required feature this reader generation supports.
pub const CHUNKED_MANIFEST_FEATURE: &str = "catalog.chunked-manifest-v1";

/// Bits of the record key: the first 32 bits of SHA-256(ID).
pub const KEY_BITS: u8 = 32;
/// Every stream starts with 2^6 = 64 chunks (3.4). At 1× this measured 64
/// chunks per stream with the largest at 155,300 decoded bytes.
pub const START_DEPTH: u8 = 6;

// --- Bounds (design 3.9). Each one is registered in appendix F of
// docs/RESTRICTION-REGISTER.md. ---

/// Split threshold. Rewrite granularity against request count: at the measured
/// gzip ratios of 3.7–4.8, one changed record rewrites at most about 52 KB, and
/// 1× stays at depth 6 (129 objects, 17 rounds of eight cold requests).
pub const CHUNK_SPLIT_THRESHOLD_BYTES: usize = 192 * 1024;
/// Chunk decoded bound. Correctness: the split threshold plus 64 KiB, so a chunk
/// at the threshold plus any record up to 64 KiB is still valid. The largest
/// descriptive record measured 8,517 bytes at 1×.
pub const MAX_CHUNK_DECODED_BYTES: usize = CHUNK_SPLIT_THRESHOLD_BYTES + 64 * 1024;
/// Oversize single-record chunk. Core's existing per-record bound
/// ([`MAX_COMPACT_RECORD_BYTES`]) plus 4 KiB for the header line and the
/// record's `{"id":…,"value":…}` wrapper. A chunk holding one record may reach it.
pub const MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES: usize = MAX_COMPACT_RECORD_BYTES + 4 * 1024;
/// Records per chunk: an independent per-chunk parse-work bound, not derived
/// from the byte bound. The shortest record line is 22 bytes
/// (`{"id":"a","value":{}}`), so the 256 KiB byte bound alone would admit
/// about 11,900 records. 4,096 is over 100× the measured 27 typical at 1× and
/// about 38 at 10×; the publisher splits a chunk that would exceed it.
pub const MAX_CHUNK_RECORDS: usize = 4096;
/// Aggregate objects for this reader generation. It keeps the manifest one page:
/// 4,096 entries × at most 256 bytes per canonical entry. At measured density
/// (129 objects per 1,649 rows) it holds about 52,000 rows, about 32×. A later
/// generation raises it with `continuation`.
pub const MAX_MANIFEST_OBJECTS: usize = 4096;
/// Manifest bytes (2,362,672, about 2.25 MiB), derived from its parts:
/// [`MAX_MANIFEST_OBJECTS`] entries × 256 bytes (a canonical chunk entry with
/// maximum-length fields and its comma is 250), plus
/// [`MAX_MANIFEST_WITHDRAWN_IDS`] × ([`MAX_WITHDRAWN_ID_BYTES`] + 3) for each
/// quoted withdrawn ID and its comma (the ID grammar needs no escapes), plus
/// [`MANIFEST_FIXED_BYTES`] for every other field.
pub const MAX_MANIFEST_BYTES: usize = MAX_MANIFEST_OBJECTS * 256
    + MAX_MANIFEST_WITHDRAWN_IDS * (MAX_WITHDRAWN_ID_BYTES + 3)
    + MANIFEST_FIXED_BYTES;
/// Every manifest field other than chunk entries and withdrawn IDs: schema,
/// revision and time at 20 digits, the feature, the aggregate, two stream
/// headers, the freshness entry and `continuation`. At maximum digits they
/// measure under 1 KiB; 4 KiB leaves room for the keys.
const MANIFEST_FIXED_BYTES: usize = 4 * 1024;
/// Aggregate decoded length for this reader generation. Disk and memory: the
/// store, the staged set and the assembled document each hold up to this
/// (about 144 MiB of SQLite worst case), and assembly peaks at about twice it
/// in memory. It covers 4× the measured 12.0 MB; beyond that the typed refusal
/// sends players to the updater.
pub const MAX_MANIFEST_DECODED_BYTES: u64 = 48 * 1024 * 1024;
/// Freshness object decoded bound. One line is at most 256 bytes (an ID plus
/// three RFC 3339 timestamps), times 16,384 rows, the 10× horizon.
pub const MAX_FRESHNESS_DECODED_BYTES: usize = 256 * 16_384;
/// Withdrawn IDs: Core's existing record-count bound, because a withdrawal
/// names a record. Enforced while parsing by [`bounded_entries`].
pub const MAX_MANIFEST_WITHDRAWN_IDS: usize = MAX_LISTING_ENTRIES;
/// One withdrawn ID: Core's listing ID grammar (`valid_listing_id`), at most
/// 128 bytes of `[a-z0-9-]`, because a withdrawal names a listing.
pub const MAX_WITHDRAWN_ID_BYTES: usize = 128;
/// Per-request timeout: the existing transport value.
pub const FETCH_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Concurrent object requests: the existing transport value.
pub const FETCH_CONCURRENCY_LIMIT: usize = 8;
/// Longest wait without progress: the existing 120 s overall transport limit.
pub const FETCH_PROGRESS_TIMEOUT: Duration = Duration::from_secs(120);
/// A 256 kbit/s floor, a slow but usable link, for the overall deadline.
pub const DEADLINE_FLOOR_BYTES_PER_SECOND: u64 = 32 * 1024;
/// Overall deadline cap. It keeps a stalled refresh from holding the library
/// writer indefinitely.
pub const MAX_FETCH_DEADLINE: Duration = Duration::from_secs(30 * 60);

/// Stored length bound: zlib's documented `compressBound`, the reference
/// encoder's worst case for incompressible input, with gzip's 18 bytes of
/// header and trailer in place of zlib's 6. Deflate itself has no maximum (a
/// stream may hold any number of stored blocks), and real encoders use stored
/// blocks far below 65,535 bytes (miniz_oxide about 32 KiB, zlib about 16 KiB),
/// so the design's "5 bytes per 65,535" was too tight for both. A larger stored
/// object is refused before its digest is checked.
pub fn max_stored_length(decoded_length: usize) -> usize {
    decoded_length
        .saturating_add(decoded_length >> 12)
        .saturating_add(decoded_length >> 14)
        .saturating_add(decoded_length >> 25)
        .saturating_add(7 + 18)
}

/// Overall fetch deadline: the 120 s progress window plus the planned stored
/// bytes at [`DEADLINE_FLOOR_BYTES_PER_SECOND`], at most [`MAX_FETCH_DEADLINE`].
pub fn overall_deadline(planned_stored_bytes: u64) -> Duration {
    FETCH_PROGRESS_TIMEOUT
        .saturating_add(Duration::from_secs(
            planned_stored_bytes.div_ceil(DEADLINE_FLOOR_BYTES_PER_SECOND),
        ))
        .min(MAX_FETCH_DEADLINE)
}

/// The served path of an object, derived only from a validated digest. A
/// reader never uses a path or URL string from a manifest.
pub fn object_path(sha256: &str) -> Option<String> {
    is_digest(sha256).then(|| format!("{OBJECT_DIRECTORY}{sha256}{OBJECT_SUFFIX}"))
}

/// The record key: the first 32 bits of SHA-256 of the UTF-8 ID, big-endian.
pub fn record_key(id: &str) -> u32 {
    let digest = Sha256::digest(id.as_bytes());
    u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Stream {
    #[serde(rename = "listings.descriptive")]
    Descriptive,
    #[serde(rename = "listings.observations")]
    Observations,
}

impl Stream {
    pub const ALL: [Stream; 2] = [Stream::Descriptive, Stream::Observations];

    pub fn name(self) -> &'static str {
        match self {
            Stream::Descriptive => "listings.descriptive",
            Stream::Observations => "listings.observations",
        }
    }
}

/// One chunk of a stream. `length` and `sha256` bind the stored gzip bytes;
/// `decoded_length` and `decoded_sha256` bind the decoded lines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChunkEntry {
    pub prefix: String,
    pub depth: u8,
    pub records: usize,
    pub length: usize,
    pub sha256: String,
    pub decoded_length: usize,
    pub decoded_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StreamEntry {
    pub stream: Stream,
    pub envelope_version: u32,
    pub key: String,
    pub records: usize,
    pub chunks: Vec<ChunkEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FreshnessEntry {
    pub records: usize,
    pub length: usize,
    pub sha256: String,
    pub decoded_length: usize,
    pub decoded_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aggregate {
    pub objects: usize,
    pub decoded_length: u64,
    pub stored_length: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub manifest_schema: u32,
    pub listing_revision: u64,
    /// The listing directory format of every descriptive record (Core's
    /// `CatalogListingDocument::format_version`). A compact body states it in
    /// its directory; a manifest states it here, because each record's meaning
    /// depends on it. Core refuses a format above its own maximum as
    /// `update_required` before any object fetch.
    pub listing_format: u32,
    pub issued_at: u64,
    pub required_features: Vec<String>,
    #[serde(deserialize_with = "bounded_entries")]
    pub withdrawn_ids: Vec<String>,
    pub aggregate: Aggregate,
    pub streams: Vec<StreamEntry>,
    pub freshness: FreshnessEntry,
    #[serde(deserialize_with = "required_continuation")]
    pub continuation: Option<Value>,
}

fn required_continuation<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<Option<Value>, D::Error> {
    Option::deserialize(value)
}

/// A reader refusal. `UpdateRequired` is a well-formed manifest that this
/// reader generation cannot accept (a newer format or a larger catalog); the
/// reader keeps its stored data and the application updater is the path forward.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    #[error("the listing manifest or one of its objects is invalid: {0}")]
    Invalid(&'static str),
    #[error("the listing manifest needs a newer Portcove: {0}")]
    UpdateRequired(&'static str),
}

/// A publication refusal.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EncodeError {
    #[error("the listing directory cannot be chunked: {0}")]
    InvalidInput(&'static str),
    #[error("listing {id} exceeds the single-record chunk bound")]
    RecordTooLarge { id: String },
    #[error("listings sharing all 32 key bits at prefix {prefix} exceed the chunk bound together")]
    KeyCollision { prefix: String },
    #[error("the prior manifest layout cannot be extended: {0}")]
    PriorLayout(ManifestError),
    #[error("the manifest exceeds this reader generation's bound: {0}")]
    ExceedsReaderBound(&'static str),
    #[error("the encoded manifest fails its own reader: {0}")]
    Unreadable(ManifestError),
}

fn invalid<T>(reason: &'static str) -> Result<T, ManifestError> {
    Err(ManifestError::Invalid(reason))
}

fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Core's listing ID grammar, which withdrawals name.
fn valid_withdrawn_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_WITHDRAWN_ID_BYTES
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Whether every JSON number in `value` is an integer within `i64` or `u64`.
fn integers_only(value: &Value) -> bool {
    match value {
        Value::Number(number) => number.is_i64() || number.is_u64(),
        Value::Array(items) => items.iter().all(integers_only),
        Value::Object(fields) => fields.values().all(integers_only),
        Value::Null | Value::Bool(_) | Value::String(_) => true,
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Canonical JSON: object keys sorted, no insignificant whitespace.
fn canonical(value: &Value) -> Vec<u8> {
    // serde_json's map is ordered by key without the `preserve_order`
    // feature, which this workspace does not enable; the tests assert it.
    serde_json::to_vec(value).expect("a JSON value serializes")
}

/// The number of keys a chunk at `depth` covers.
fn span(depth: u8) -> u64 {
    1u64 << (KEY_BITS - depth)
}

fn prefix_text(start: u64) -> String {
    format!("{start:08x}")
}

/// A chunk's key range start, if `prefix` is eight lowercase hex digits whose
/// bits below `depth` are zero.
fn parse_prefix(prefix: &str, depth: u8) -> Option<u64> {
    if depth > KEY_BITS
        || prefix.len() != 8
        || !prefix
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    let start = u64::from(u32::from_str_radix(prefix, 16).ok()?);
    (start % span(depth) == 0).then_some(start)
}

fn contains(start: u64, depth: u8, key: u32) -> bool {
    (start..start + span(depth)).contains(&u64::from(key))
}

/// Check that chunks are in key order and partition the 32-bit key space exactly.
fn check_partition(chunks: &[ChunkEntry]) -> Result<(), ManifestError> {
    let mut next = 0u64;
    for chunk in chunks {
        let Some(start) = parse_prefix(&chunk.prefix, chunk.depth) else {
            return invalid(
                "a chunk prefix is not eight lowercase hex digits aligned to its depth",
            );
        };
        if start != next {
            return invalid("stream chunks do not partition the key space exactly");
        }
        next = start + span(chunk.depth);
    }
    if next != 1u64 << KEY_BITS {
        return invalid("stream chunks do not partition the key space exactly");
    }
    Ok(())
}

fn check_object_identity(
    length: usize,
    sha256: &str,
    decoded_length: usize,
    decoded_sha256: &str,
) -> Result<(), ManifestError> {
    if !is_digest(sha256) || !is_digest(decoded_sha256) {
        return invalid("an object digest is not 64 lowercase hex digits");
    }
    if length > max_stored_length(decoded_length) {
        return invalid("an object's stored length exceeds deflate's worst-case expansion");
    }
    Ok(())
}

fn check_chunk_entry(chunk: &ChunkEntry) -> Result<(), ManifestError> {
    check_object_identity(
        chunk.length,
        &chunk.sha256,
        chunk.decoded_length,
        &chunk.decoded_sha256,
    )?;
    if chunk.records > MAX_CHUNK_RECORDS {
        return invalid("a chunk exceeds the records-per-chunk bound");
    }
    let bound = if chunk.records == 1 {
        MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES
    } else {
        MAX_CHUNK_DECODED_BYTES
    };
    if chunk.decoded_length > bound {
        return invalid("a chunk exceeds its decoded bound");
    }
    Ok(())
}

impl Manifest {
    /// Validate the plan before any object fetch (design 3.6 step 4): format,
    /// this generation's bounds, partitions and the aggregate. It does not
    /// check provenance, freshness or revision floors, which the reader owns.
    pub fn check(&self) -> Result<(), ManifestError> {
        if self.manifest_schema != MANIFEST_SCHEMA {
            return Err(ManifestError::UpdateRequired("unsupported manifest schema"));
        }
        if self
            .required_features
            .iter()
            .any(|feature| feature != CHUNKED_MANIFEST_FEATURE)
        {
            return Err(ManifestError::UpdateRequired(
                "unsupported required feature",
            ));
        }
        if self.required_features != [CHUNKED_MANIFEST_FEATURE] {
            return invalid("required features must name the chunked manifest exactly once");
        }
        if self.listing_format == 0 {
            return invalid("the listing format must be positive");
        }
        if self.continuation.is_some() {
            return Err(ManifestError::UpdateRequired(
                "a continued manifest is defined by a later reader generation",
            ));
        }
        if self.aggregate.objects > MAX_MANIFEST_OBJECTS {
            return Err(ManifestError::UpdateRequired(
                "the aggregate object count exceeds this release's bound",
            ));
        }
        if self.aggregate.decoded_length > MAX_MANIFEST_DECODED_BYTES {
            return Err(ManifestError::UpdateRequired(
                "the aggregate decoded length exceeds this release's bound",
            ));
        }
        if !self.withdrawn_ids.iter().all(|id| valid_withdrawn_id(id))
            || !self.withdrawn_ids.is_sorted_by(|left, right| left < right)
        {
            return invalid("withdrawn IDs must be listing IDs, sorted and unique");
        }
        if self.streams.len() != Stream::ALL.len() {
            return invalid("a manifest names exactly the descriptive and observation streams");
        }
        let freshness = &self.freshness;
        check_object_identity(
            freshness.length,
            &freshness.sha256,
            freshness.decoded_length,
            &freshness.decoded_sha256,
        )?;
        if freshness.decoded_length > MAX_FRESHNESS_DECODED_BYTES {
            return invalid("the freshness object exceeds its decoded bound");
        }
        let overflow = || ManifestError::Invalid("the manifest's object sizes overflow");
        let mut objects = 1usize;
        let mut decoded = u64::try_from(freshness.decoded_length).map_err(|_| overflow())?;
        let mut stored = u64::try_from(freshness.length).map_err(|_| overflow())?;
        for (entry, stream) in self.streams.iter().zip(Stream::ALL) {
            if entry.stream != stream {
                return invalid("streams must be descriptive, then observations");
            }
            if entry.envelope_version != ENVELOPE_VERSION || entry.key != KEY_SCHEME {
                return Err(ManifestError::UpdateRequired(
                    "unsupported stream envelope or key scheme",
                ));
            }
            check_partition(&entry.chunks)?;
            let mut records = 0usize;
            for chunk in &entry.chunks {
                check_chunk_entry(chunk)?;
                records = records.checked_add(chunk.records).ok_or_else(overflow)?;
                objects = objects.checked_add(1).ok_or_else(overflow)?;
                decoded = u64::try_from(chunk.decoded_length)
                    .ok()
                    .and_then(|length| decoded.checked_add(length))
                    .ok_or_else(overflow)?;
                stored = u64::try_from(chunk.length)
                    .ok()
                    .and_then(|length| stored.checked_add(length))
                    .ok_or_else(overflow)?;
            }
            if records != entry.records {
                return invalid("a stream's record count is not the sum of its chunks");
            }
        }
        if freshness.records != self.streams[1].records
            || (freshness.records == 0) != (freshness.decoded_length == 0)
        {
            return invalid("freshness must cover exactly the observed records");
        }
        if self.aggregate
            != (Aggregate {
                objects,
                decoded_length: decoded,
                stored_length: stored,
            })
        {
            return invalid("the aggregate does not equal the sums of the objects");
        }
        Ok(())
    }

    /// The stream's chunk layout as (key range start, depth) leaves.
    fn layout(&self, stream: Stream) -> Vec<(u64, u8)> {
        self.stream(stream)
            .chunks
            .iter()
            .filter_map(|chunk| Some((parse_prefix(&chunk.prefix, chunk.depth)?, chunk.depth)))
            .collect()
    }

    pub fn stream(&self, stream: Stream) -> &StreamEntry {
        &self.streams[stream as usize]
    }

    /// Every object digest the manifest names, chunks then freshness.
    pub fn object_digests(&self) -> impl Iterator<Item = &str> {
        self.streams
            .iter()
            .flat_map(|stream| stream.chunks.iter().map(|chunk| chunk.sha256.as_str()))
            .chain(std::iter::once(self.freshness.sha256.as_str()))
    }

    /// Canonical JSON bytes of this manifest.
    pub fn to_canonical_bytes(&self) -> Vec<u8> {
        canonical(&serde_json::to_value(self).expect("a manifest serializes"))
    }
}

/// Parse and validate manifest bytes: at most [`MAX_MANIFEST_BYTES`], canonical
/// JSON (which also refuses duplicate keys), strict fields, then [`Manifest::check`].
/// An unsupported schema or feature is `UpdateRequired` even when the newer
/// manifest has fields this reader does not know.
pub fn decode_manifest(bytes: &[u8]) -> Result<Manifest, ManifestError> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return invalid("the manifest exceeds its byte bound");
    }
    let value: Value =
        serde_json::from_slice(bytes).map_err(|_| ManifestError::Invalid("malformed JSON"))?;
    match value.get("manifest_schema").and_then(Value::as_u64) {
        Some(schema) if schema == u64::from(MANIFEST_SCHEMA) => {}
        Some(_) => return Err(ManifestError::UpdateRequired("unsupported manifest schema")),
        None => return invalid("the manifest has no schema number"),
    }
    if let Some(features) = value.get("required_features").and_then(Value::as_array)
        && features
            .iter()
            .any(|feature| feature.as_str() != Some(CHUNKED_MANIFEST_FEATURE))
    {
        return Err(ManifestError::UpdateRequired(
            "unsupported required feature",
        ));
    }
    if canonical(&value) != bytes {
        return invalid("the manifest is not canonical JSON");
    }
    let manifest: Manifest = serde_json::from_value(value)
        .map_err(|_| ManifestError::Invalid("unexpected manifest fields"))?;
    manifest.check()?;
    Ok(manifest)
}

/// Verify stored object bytes against their stored and decoded identity, with
/// the gunzip allocation bounded by the declared (already checked) length.
fn open_object(
    stored: &[u8],
    length: usize,
    sha256: &str,
    decoded_length: usize,
    decoded_sha256: &str,
) -> Result<Vec<u8>, ManifestError> {
    if stored.len() != length || sha256_hex(stored) != sha256 {
        return invalid("stored object bytes do not match the manifest");
    }
    let Some((decoded, plain)) = gunzip_exact(stored, decoded_length) else {
        return invalid("an object is not one gzip member of its decoded length");
    };
    if !plain {
        return invalid("an object's gzip header carries metadata");
    }
    if sha256_hex(&decoded) != decoded_sha256 {
        return invalid("decoded object bytes do not match the manifest");
    }
    Ok(decoded)
}

/// Split decoded bytes into lines, each terminated by `\n`.
fn lines(decoded: &[u8]) -> Result<Vec<&[u8]>, ManifestError> {
    let Some(body) = decoded.strip_suffix(b"\n") else {
        return if decoded.is_empty() {
            Ok(Vec::new())
        } else {
            invalid("an object does not end with a newline")
        };
    };
    Ok(body.split(|byte| *byte == b'\n').collect())
}

/// One canonical JSON object line.
fn canonical_line(line: &[u8]) -> Result<Map<String, Value>, ManifestError> {
    let value: Value = serde_json::from_slice(line)
        .map_err(|_| ManifestError::Invalid("malformed object line"))?;
    if !integers_only(&value) {
        return invalid("an object line contains a non-integer number");
    }
    if canonical(&value) != line {
        return invalid("an object line is not canonical JSON");
    }
    match value {
        Value::Object(map) => Ok(map),
        _ => invalid("an object line is not a JSON object"),
    }
}

fn header_line(stream: Stream, start: u64, depth: u8) -> Vec<u8> {
    canonical(&json!({
        "chunk_schema": CHUNK_SCHEMA,
        "stream": stream.name(),
        "envelope_version": ENVELOPE_VERSION,
        "prefix": prefix_text(start),
        "depth": depth,
    }))
}

fn record_line(id: &str, value: &Value) -> Vec<u8> {
    canonical(&json!({ "id": id, "value": value }))
}

const OBSERVATION_TIMESTAMPS: [&str; 3] = ["attempted_at", "observed_at", "fresh_until"];

/// Check that a record value has the shape its stream requires.
fn check_value(stream: Stream, id: &str, value: &Value) -> Result<(), &'static str> {
    let Some(fields) = value.as_object() else {
        return Err("a record value is not an object");
    };
    match stream {
        Stream::Descriptive => {
            if fields.get("id").and_then(Value::as_str) != Some(id) {
                return Err("a descriptive record's value does not carry its ID");
            }
            if fields.contains_key("upstream_observation") {
                return Err("a descriptive record carries an observation");
            }
        }
        Stream::Observations => {
            if OBSERVATION_TIMESTAMPS
                .iter()
                .any(|field| fields.contains_key(*field))
            {
                return Err("an observation record carries a freshness timestamp");
            }
        }
    }
    Ok(())
}

/// Decode and verify one stream chunk: stored and decoded identity, the
/// header, and each record's canonical form, value shape, key prefix, ID
/// order and uniqueness, and the record count.
pub fn decode_chunk(
    stream: Stream,
    chunk: &ChunkEntry,
    stored: &[u8],
) -> Result<Vec<(String, Value)>, ManifestError> {
    check_chunk_entry(chunk)?;
    let Some(start) = parse_prefix(&chunk.prefix, chunk.depth) else {
        return invalid("a chunk prefix is not eight lowercase hex digits aligned to its depth");
    };
    let decoded = open_object(
        stored,
        chunk.length,
        &chunk.sha256,
        chunk.decoded_length,
        &chunk.decoded_sha256,
    )?;
    let lines = lines(&decoded)?;
    let Some((header, body)) = lines.split_first() else {
        return invalid("a chunk has no header line");
    };
    if *header != header_line(stream, start, chunk.depth).as_slice() {
        return invalid("a chunk header does not match its manifest entry");
    }
    if body.len() != chunk.records {
        return invalid("a chunk's record count does not match its manifest entry");
    }
    let mut records: Vec<(String, Value)> = Vec::with_capacity(body.len());
    for line in body {
        let mut fields = canonical_line(line)?;
        let (Some(Value::String(id)), Some(value), true) = (
            fields.remove("id"),
            fields.remove("value"),
            fields.is_empty(),
        ) else {
            return invalid("a record line is not exactly {id, value}");
        };
        if id.is_empty() {
            return invalid("a record has an empty ID");
        }
        if canonical(&value).len() > MAX_COMPACT_RECORD_BYTES {
            return invalid("a record exceeds the per-record bound");
        }
        check_value(stream, &id, &value).map_err(ManifestError::Invalid)?;
        if !contains(start, chunk.depth, record_key(&id)) {
            return invalid("a record's key is outside its chunk prefix");
        }
        if records.last().is_some_and(|(last, _)| *last >= id) {
            return invalid("chunk records are not sorted by unique ID");
        }
        records.push((id, value));
    }
    Ok(records)
}

/// One freshness line: the three observation timestamps of one listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Freshness {
    pub id: String,
    pub attempted_at: String,
    pub observed_at: Option<String>,
    pub fresh_until: Option<String>,
}

impl Freshness {
    fn line(&self) -> Vec<u8> {
        canonical(&json!({
            "id": self.id,
            "attempted_at": self.attempted_at,
            "observed_at": self.observed_at,
            "fresh_until": self.fresh_until,
        }))
    }
}

/// Decode and verify the freshness object: identity, canonical lines sorted by
/// unique ID with all four fields explicit, and the record count.
pub fn decode_freshness(
    entry: &FreshnessEntry,
    stored: &[u8],
) -> Result<Vec<Freshness>, ManifestError> {
    if entry.decoded_length > MAX_FRESHNESS_DECODED_BYTES {
        return invalid("the freshness object exceeds its decoded bound");
    }
    check_object_identity(
        entry.length,
        &entry.sha256,
        entry.decoded_length,
        &entry.decoded_sha256,
    )?;
    let decoded = open_object(
        stored,
        entry.length,
        &entry.sha256,
        entry.decoded_length,
        &entry.decoded_sha256,
    )?;
    let lines = lines(&decoded)?;
    if lines.len() != entry.records {
        return invalid("the freshness record count does not match the manifest");
    }
    let mut records: Vec<Freshness> = Vec::with_capacity(lines.len());
    for line in lines {
        let fields = canonical_line(line)?;
        let text = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
        let nullable = |name: &str| match fields.get(name) {
            Some(Value::Null) => Some(None),
            Some(Value::String(value)) => Some(Some(value.clone())),
            _ => None,
        };
        let (4, Some(id), Some(attempted_at), Some(observed_at), Some(fresh_until)) = (
            fields.len(),
            text("id"),
            text("attempted_at"),
            nullable("observed_at"),
            nullable("fresh_until"),
        ) else {
            return invalid(
                "a freshness line is not exactly {id, attempted_at, observed_at, fresh_until}",
            );
        };
        if id.is_empty() {
            return invalid("a freshness line has an empty ID");
        }
        if records.last().is_some_and(|last| last.id >= id) {
            return invalid("freshness records are not sorted by unique ID");
        }
        records.push(Freshness {
            id,
            attempted_at,
            observed_at,
            fresh_until,
        });
    }
    Ok(records)
}

/// Reassemble listing rows, sorted by ID, from decoded streams and freshness.
/// Every observation needs its descriptive record and exactly one freshness
/// line, and every freshness line an observation.
pub fn assemble_listings(
    descriptive: impl IntoIterator<Item = (String, Value)>,
    observations: impl IntoIterator<Item = (String, Value)>,
    freshness: impl IntoIterator<Item = Freshness>,
) -> Result<Vec<Value>, ManifestError> {
    let mut rows = BTreeMap::new();
    for (id, value) in descriptive {
        if rows.insert(id, value).is_some() {
            return invalid("a listing ID appears in two descriptive chunks");
        }
    }
    let mut indexed = BTreeMap::new();
    for line in freshness {
        if indexed.insert(line.id.clone(), line).is_some() {
            return invalid("a listing ID has two freshness lines");
        }
    }
    let mut freshness: BTreeMap<String, Freshness> = indexed;
    let mut seen = BTreeSet::new();
    for (id, observation) in observations {
        let (Some(row), Some(times), Value::Object(mut observation)) = (
            rows.get_mut(&id).and_then(Value::as_object_mut),
            freshness.remove(&id),
            observation,
        ) else {
            return invalid("an observation has no listing or no freshness line");
        };
        if !seen.insert(id) {
            return invalid("a listing ID appears in two observation chunks");
        }
        observation.insert("attempted_at".into(), Value::String(times.attempted_at));
        observation.insert("observed_at".into(), times.observed_at.into());
        observation.insert("fresh_until".into(), times.fresh_until.into());
        row.insert("upstream_observation".into(), Value::Object(observation));
    }
    if !freshness.is_empty() {
        return invalid("a freshness line has no observation");
    }
    Ok(rows.into_values().collect())
}

// --- Encoding (publisher side). ---

/// The listing directory content of one publication.
pub struct ManifestInput<'a> {
    pub listing_revision: u64,
    /// The directory format of `listings`.
    pub listing_format: u32,
    pub issued_at: u64,
    pub withdrawn_ids: &'a [String],
    /// Format-15+ listing rows, each with a string `id`.
    pub listings: &'a [Value],
}

/// A manifest and every object it names, keyed by stored SHA-256.
pub struct EncodedManifest {
    pub manifest: Manifest,
    pub bytes: Vec<u8>,
    pub objects: BTreeMap<String, Vec<u8>>,
}

/// One record ready for placement: its key, ID and canonical line.
struct Placed {
    key: u32,
    id: String,
    line: Vec<u8>,
}

struct BuiltChunk {
    entry: ChunkEntry,
    stored: Vec<u8>,
}

/// gzip level 9, `mtime` 0, no name, OS byte 255: the same bytes on every host
/// for one flate2/miniz_oxide version. A version whose deflate output differs
/// rewrites every object once; readers check digests, so they are unaffected.
fn gzip(decoded: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::GzBuilder::new()
        .mtime(0)
        .operating_system(255)
        .write(Vec::new(), flate2::Compression::best());
    encoder
        .write_all(decoded)
        .expect("writing to memory succeeds");
    encoder.finish().expect("writing to memory succeeds")
}

fn chunk_size(header: usize, records: &[Placed]) -> usize {
    header
        + 1
        + records
            .iter()
            .map(|record| record.line.len() + 1)
            .sum::<usize>()
}

/// Place a leaf's records (sorted by ID), splitting while the chunk holds more
/// than one record and exceeds the split threshold or the record bound.
/// Splits never merge back, so only this leaf's records can move.
fn place(
    stream: Stream,
    start: u64,
    depth: u8,
    records: Vec<Placed>,
    out: &mut Vec<BuiltChunk>,
) -> Result<(), EncodeError> {
    let header = header_line(stream, start, depth);
    let size = chunk_size(header.len(), &records);
    let over = records.len() > 1
        && (size > CHUNK_SPLIT_THRESHOLD_BYTES || records.len() > MAX_CHUNK_RECORDS);
    if over && depth < KEY_BITS {
        let half = start + span(depth + 1);
        let (low, high) = records
            .into_iter()
            .partition(|record| u64::from(record.key) < half);
        place(stream, start, depth + 1, low, out)?;
        return place(stream, half, depth + 1, high, out);
    }
    if records.len() > 1 && (size > MAX_CHUNK_DECODED_BYTES || records.len() > MAX_CHUNK_RECORDS) {
        return Err(EncodeError::KeyCollision {
            prefix: prefix_text(start),
        });
    }
    if size > MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES {
        return Err(EncodeError::RecordTooLarge {
            id: records[0].id.clone(),
        });
    }
    let mut decoded = Vec::with_capacity(size);
    decoded.extend_from_slice(&header);
    decoded.push(b'\n');
    for record in &records {
        decoded.extend_from_slice(&record.line);
        decoded.push(b'\n');
    }
    let stored = gzip(&decoded);
    out.push(BuiltChunk {
        entry: ChunkEntry {
            prefix: prefix_text(start),
            depth,
            records: records.len(),
            length: stored.len(),
            sha256: sha256_hex(&stored),
            decoded_length: decoded.len(),
            decoded_sha256: sha256_hex(&decoded),
        },
        stored,
    });
    Ok(())
}

/// Build one stream over the given leaves (the prior layout, or depth 6).
fn plan_stream(
    stream: Stream,
    leaves: &[(u64, u8)],
    records: &BTreeMap<String, Value>,
) -> Result<Vec<BuiltChunk>, EncodeError> {
    let mut placed: Vec<Placed> = Vec::with_capacity(records.len());
    for (id, value) in records {
        if canonical(value).len() > MAX_COMPACT_RECORD_BYTES {
            return Err(EncodeError::RecordTooLarge { id: id.clone() });
        }
        placed.push(Placed {
            key: record_key(id),
            id: id.clone(),
            line: record_line(id, value),
        });
    }
    let mut leaf_records: Vec<Vec<Placed>> = leaves.iter().map(|_| Vec::new()).collect();
    for record in placed {
        // Leaves partition the key space in order, so the last leaf starting
        // at or below the key holds it.
        let index = leaves.partition_point(|(start, _)| *start <= u64::from(record.key)) - 1;
        leaf_records[index].push(record);
    }
    let mut out = Vec::new();
    for (&(start, depth), records) in leaves.iter().zip(leaf_records) {
        place(stream, start, depth, records, &mut out)?;
    }
    Ok(out)
}

/// The three streams of a listing directory, keyed by listing ID.
struct Split {
    descriptive: BTreeMap<String, Value>,
    observations: BTreeMap<String, Value>,
    freshness: Vec<Freshness>,
}

fn split_listings(listings: &[Value]) -> Result<Split, EncodeError> {
    let input = EncodeError::InvalidInput;
    let mut split = Split {
        descriptive: BTreeMap::new(),
        observations: BTreeMap::new(),
        freshness: Vec::new(),
    };
    for listing in listings {
        let mut row = listing
            .as_object()
            .ok_or(input("a listing is not an object"))?
            .clone();
        if !integers_only(listing) {
            return Err(input(
                "a listing contains a non-integer number; records allow integers only",
            ));
        }
        let id = match row.get("id") {
            Some(Value::String(id)) if !id.is_empty() => id.clone(),
            _ => return Err(input("a listing has no non-empty string ID")),
        };
        if let Some(observation) = row.remove("upstream_observation") {
            let Value::Object(mut observation) = observation else {
                return Err(input("an upstream observation is not an object"));
            };
            let mut take = |field: &str| observation.remove(field);
            let times = Freshness {
                id: id.clone(),
                attempted_at: match take("attempted_at") {
                    Some(Value::String(value)) => value,
                    _ => return Err(input("an observation has no attempted_at string")),
                },
                observed_at: nullable_text(take("observed_at"))?,
                fresh_until: nullable_text(take("fresh_until"))?,
            };
            split.freshness.push(times);
            split
                .observations
                .insert(id.clone(), Value::Object(observation));
        }
        if split.descriptive.insert(id, Value::Object(row)).is_some() {
            return Err(input("a listing ID appears twice"));
        }
    }
    split
        .freshness
        .sort_by(|left, right| left.id.cmp(&right.id));
    Ok(split)
}

fn nullable_text(value: Option<Value>) -> Result<Option<String>, EncodeError> {
    match value {
        Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        _ => Err(EncodeError::InvalidInput(
            "an observation timestamp is missing or not a string or null",
        )),
    }
}

/// The depth-6 starting layout.
fn start_layout() -> Vec<(u64, u8)> {
    (0..1u64 << START_DEPTH)
        .map(|index| (index * span(START_DEPTH), START_DEPTH))
        .collect()
}

/// The publisher emits nothing its own reader would refuse: the manifest and
/// every object it names are read back through the reader.
fn read_back(bytes: &[u8], objects: &BTreeMap<String, Vec<u8>>) -> Result<(), EncodeError> {
    let manifest = decode_manifest(bytes).map_err(EncodeError::Unreadable)?;
    let object = |sha256: &str| {
        objects
            .get(sha256)
            .ok_or(EncodeError::Unreadable(ManifestError::Invalid(
                "a named object was not built",
            )))
    };
    for stream in Stream::ALL {
        for chunk in &manifest.stream(stream).chunks {
            decode_chunk(stream, chunk, object(&chunk.sha256)?).map_err(EncodeError::Unreadable)?;
        }
    }
    decode_freshness(&manifest.freshness, object(&manifest.freshness.sha256)?)
        .map_err(EncodeError::Unreadable)?;
    Ok(())
}

/// Encode a publication deterministically. With a `prior` manifest its layout
/// is kept and only split further; without one each stream starts at depth 6.
/// The result is decoded again by [`decode_manifest`] before it is returned.
pub fn encode_manifest(
    input: &ManifestInput<'_>,
    prior: Option<&Manifest>,
) -> Result<EncodedManifest, EncodeError> {
    if let Some(prior) = prior {
        prior.check().map_err(EncodeError::PriorLayout)?;
    }
    if input.withdrawn_ids.len() > MAX_MANIFEST_WITHDRAWN_IDS {
        return Err(EncodeError::ExceedsReaderBound("withdrawn IDs"));
    }
    let withdrawn_ids: Vec<String> = input
        .withdrawn_ids
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if withdrawn_ids.len() != input.withdrawn_ids.len()
        || !withdrawn_ids.iter().all(|id| valid_withdrawn_id(id))
    {
        return Err(EncodeError::InvalidInput(
            "withdrawn IDs must be unique listing IDs",
        ));
    }
    let split = split_listings(input.listings)?;
    if withdrawn_ids
        .iter()
        .any(|id| split.descriptive.contains_key(id))
    {
        return Err(EncodeError::InvalidInput("a withdrawn ID is also listed"));
    }
    let mut objects = BTreeMap::new();
    let mut streams = Vec::new();
    for stream in Stream::ALL {
        let leaves = prior.map_or_else(start_layout, |prior| prior.layout(stream));
        let records = match stream {
            Stream::Descriptive => &split.descriptive,
            Stream::Observations => &split.observations,
        };
        let built = plan_stream(stream, &leaves, records)?;
        let mut chunks = Vec::with_capacity(built.len());
        for chunk in built {
            objects.insert(chunk.entry.sha256.clone(), chunk.stored);
            chunks.push(chunk.entry);
        }
        streams.push(StreamEntry {
            stream,
            envelope_version: ENVELOPE_VERSION,
            key: KEY_SCHEME.into(),
            records: records.len(),
            chunks,
        });
    }
    let mut decoded = Vec::new();
    for line in &split.freshness {
        decoded.extend_from_slice(&line.line());
        decoded.push(b'\n');
    }
    if decoded.len() > MAX_FRESHNESS_DECODED_BYTES {
        return Err(EncodeError::ExceedsReaderBound("freshness object"));
    }
    let stored = gzip(&decoded);
    let freshness = FreshnessEntry {
        records: split.freshness.len(),
        length: stored.len(),
        sha256: sha256_hex(&stored),
        decoded_length: decoded.len(),
        decoded_sha256: sha256_hex(&decoded),
    };
    objects.insert(freshness.sha256.clone(), stored);
    let entries = streams.iter().flat_map(|stream| &stream.chunks);
    let aggregate = Aggregate {
        objects: entries.clone().count() + 1,
        decoded_length: entries
            .clone()
            .map(|c| c.decoded_length as u64)
            .sum::<u64>()
            + freshness.decoded_length as u64,
        stored_length: entries.map(|c| c.length as u64).sum::<u64>() + freshness.length as u64,
    };
    if aggregate.objects > MAX_MANIFEST_OBJECTS {
        return Err(EncodeError::ExceedsReaderBound("aggregate objects"));
    }
    if aggregate.decoded_length > MAX_MANIFEST_DECODED_BYTES {
        return Err(EncodeError::ExceedsReaderBound("aggregate decoded length"));
    }
    let manifest = Manifest {
        manifest_schema: MANIFEST_SCHEMA,
        listing_revision: input.listing_revision,
        listing_format: input.listing_format,
        issued_at: input.issued_at,
        required_features: vec![CHUNKED_MANIFEST_FEATURE.into()],
        withdrawn_ids,
        aggregate,
        streams,
        freshness,
        continuation: None,
    };
    let bytes = manifest.to_canonical_bytes();
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(EncodeError::ExceedsReaderBound("manifest bytes"));
    }
    read_back(&bytes, &objects)?;
    Ok(EncodedManifest {
        manifest,
        bytes,
        objects,
    })
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
