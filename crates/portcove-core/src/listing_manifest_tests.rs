//! Chunked listing manifest reader: T-READ, T-INT and the in-process part of
//! T-ADD (design `docs/design/CATALOG-DISTRIBUTION-SCALING.md` section 8).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use portcove_listing_carrier::manifest::{
    self as carrier, EncodedManifest, Manifest, ManifestInput,
};
use rusqlite::OptionalExtension;
use serde_json::json;

use super::*;
use crate::definition_repository::publisher_policy::{self as policy, listing_delivery};
use listing_delivery::manifest::{self as reader, FetchLimits, ListingManifestFailure, fault};

fn row(id: &str, name: &str) -> Value {
    json!({
        "id": id,
        "name": name,
        "summary": "Descriptive manifest fixture; no executable authority.",
        "project_url": "https://example.invalid/project",
        "availability": "source-only"
    })
}

/// Format 4 rows; the first carries an upstream observation, so assembly
/// joins the descriptive, observation and freshness streams.
const FORMAT: u32 = 4;

fn rows(count: usize) -> Vec<Value> {
    let mut rows: Vec<Value> = (0..count)
        .map(|index| {
            row(
                &format!("manifest-port-{index:03}"),
                &format!("Manifest port {index}"),
            )
        })
        .collect();
    if let Some(first) = rows.first_mut() {
        first["project_url"] = json!("https://github.com/example/game");
        first["availability"] = json!("unknown");
        first["upstream_observation"] = json!({
            "provider":"github","repository":"example/game","repository_id":7,"status":"complete",
            "attempted_at":"2026-10-27T00:01:00Z","observed_at":"2026-10-27T00:00:00Z",
            "fresh_until":"2026-10-27T12:00:00Z","facts_sha256":"a".repeat(64),"release_limit":4,
            "releases":[]
        });
    }
    rows
}

fn encode(revision: u64, listings: &[Value], prior: Option<&Manifest>) -> EncodedManifest {
    carrier::encode_manifest(
        &ManifestInput {
            listing_revision: revision,
            listing_format: FORMAT,
            issued_at: 1,
            withdrawn_ids: &[],
            listings,
        },
        prior,
    )
    .unwrap()
}

/// A manifest edited after encoding, re-serialized canonically.
fn edited(encoded: &EncodedManifest, edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut value: Value = serde_json::from_slice(&encoded.bytes).unwrap();
    edit(&mut value);
    serde_json::to_vec(&value).unwrap()
}

fn compact_carrier(document: &Value) -> Vec<u8> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write as _;

    let bytes = serde_json::to_vec(document).unwrap();
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&bytes).unwrap();
    serde_json::to_vec(&json!({
        "carrier": listing_delivery::COMPACT_CARRIER,
        "decoded_bytes": bytes.len(),
        "decoded_sha256": hex::encode(Sha256::digest(&bytes)),
        "gzip_base64": STANDARD.encode(encoder.finish().unwrap()),
    }))
    .unwrap()
}

fn compact(revision: u64, listings: &[Value]) -> Value {
    json!({"listing_delivery_schema":1,"revision":revision,"withdrawn_ids":[],
        "directory":{"format_version":FORMAT,"listings":listings}})
}

/// A served repository with a policy version counter and an object directory.
struct Served {
    fixture: RepositoryFixture,
    key: Key,
    version: u64,
}

impl Served {
    fn new() -> Self {
        let fixture = authority_provisioning::separated_fixture();
        let key = Key::new(fixture._directory.path());
        Self {
            fixture,
            key,
            version: 0,
        }
    }

    fn objects(&self) -> std::path::PathBuf {
        self.fixture._directory.path().join("objects/sha256")
    }

    fn serve_objects(&self, objects: &BTreeMap<String, Vec<u8>>) {
        fs::create_dir_all(self.objects()).unwrap();
        for (sha256, bytes) in objects {
            fs::write(self.object(sha256), bytes).unwrap();
        }
    }

    fn object(&self, sha256: &str) -> std::path::PathBuf {
        self.objects()
            .join(format!("{sha256}{}", carrier::OBJECT_SUFFIX))
    }

    /// Publish one policy version naming `manifest` and optionally compact.
    async fn publish(&mut self, manifest: Option<&[u8]>, compact: Option<&Value>) -> Vec<u8> {
        self.version += 1;
        let mut targets = Vec::new();
        if let Some(manifest) = manifest {
            targets.push((reader::MANIFEST_TARGET.into(), manifest.to_vec()));
        }
        if let Some(document) = compact {
            targets.push((
                listing_delivery::COMPACT_TARGET.into(),
                compact_carrier(document),
            ));
        }
        self.fixture
            .publish_with_policy(
                &targets,
                true,
                &DEFINITION_ROLE_PATHS,
                later(),
                Some((&self.key, self.version)),
            )
            .await
    }

    async fn publish_encoded(&mut self, encoded: &EncodedManifest) -> Vec<u8> {
        self.serve_objects(&encoded.objects);
        self.publish(Some(&encoded.bytes), None).await
    }
}

/// Records every object read; can stall object reads.
#[derive(Clone, Debug, Default)]
struct ObjectTransport {
    reads: Arc<Mutex<Vec<String>>>,
    stall: bool,
    stalled: Arc<tokio::sync::Notify>,
}

impl ObjectTransport {
    fn stalled() -> Self {
        Self {
            stall: true,
            ..Self::default()
        }
    }

    fn object_reads(&self) -> Vec<String> {
        self.reads
            .lock()
            .unwrap()
            .iter()
            .filter(|url| url.contains("objects/sha256/"))
            .cloned()
            .collect()
    }

    fn manifest_reads(&self) -> usize {
        self.reads
            .lock()
            .unwrap()
            .iter()
            .filter(|url| url.contains("catalog.manifest.json"))
            .count()
    }
}

#[async_trait::async_trait]
impl tough::Transport for ObjectTransport {
    async fn fetch(
        &self,
        url: Url,
    ) -> std::result::Result<tough::TransportStream, tough::TransportError> {
        self.reads.lock().unwrap().push(url.to_string());
        if self.stall && url.as_str().contains("objects/sha256/") {
            self.stalled.notify_one();
            std::future::pending::<()>().await;
        }
        tough::Transport::fetch(&FilesystemTransport, url).await
    }
}

fn provision(library: &Library, root: &[u8]) {
    let review = policy::provisioning::review_fixture(library, root).unwrap();
    policy::provisioning::apply_fixture(library, root, &review.expected_plan).unwrap();
}

async fn refresh(
    library: &Library,
    served: &Served,
    root: &[u8],
    transport: ObjectTransport,
) -> crate::Result<crate::ListingDeliveryStatus> {
    let service = PortcoveService::new(library.clone()).unwrap();
    let source = DefinitionRepositorySource {
        metadata_base_url: served.fixture.metadata_url(),
        targets_base_url: served.fixture.targets_url(),
    };
    listing_delivery::refresh_fixture(&service, &source, root, transport, |_| {}).await
}

/// Every piece of stored listing state a refusal must leave unchanged.
#[derive(Debug, PartialEq)]
struct Snapshot {
    status_revision: Option<u64>,
    selection: Option<(String, i64)>,
    compact: Option<String>,
    replay_floor: Vec<String>,
    active_objects: BTreeSet<String>,
}

fn snapshot(library: &Library) -> Snapshot {
    let connection = library.connection().unwrap();
    let selection = connection
        .query_row(
            "SELECT manifest_sha256, revision FROM listing_manifest_selection",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .unwrap();
    let compact = connection
        .query_row(
            "SELECT document_json FROM compact_listing_delivery",
            [],
            |row| row.get(0),
        )
        .optional()
        .unwrap_or(None);
    let mut floors = connection
        .prepare(
            "SELECT replay_floor_json FROM definition_publisher_authority ORDER BY anchor_sha256",
        )
        .unwrap();
    let replay_floor = floors
        .query_map([], |row| row.get::<_, Option<String>>(0))
        .unwrap()
        .map(|floor| floor.unwrap().unwrap_or_default())
        .collect();
    let mut active = connection
        .prepare("SELECT sha256 FROM catalog_object WHERE state='active'")
        .unwrap();
    let active_objects = active
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(std::result::Result::unwrap)
        .collect();
    Snapshot {
        status_revision: library.listing_delivery_status().unwrap().revision,
        selection,
        compact,
        replay_floor,
        active_objects,
    }
}

fn staged(library: &Library) -> usize {
    library
        .connection()
        .unwrap()
        .query_row(
            "SELECT count(*) FROM catalog_object WHERE state='staged'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap() as usize
}

fn stored_objects(library: &Library) -> BTreeSet<String> {
    let connection = library.connection().unwrap();
    let mut select = connection
        .prepare("SELECT sha256 FROM catalog_object")
        .unwrap();
    select
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(std::result::Result::unwrap)
        .collect()
}

fn last_failure(library: &Library) -> Option<ListingManifestFailure> {
    library
        .listing_delivery_status()
        .unwrap()
        .listing_manifest
        .and_then(|manifest| manifest.last_failure)
        .map(|failure| failure.code)
}

fn has_listing(library: &Library, id: &str) -> bool {
    library.load_catalog().unwrap().0.listing(id).is_ok()
}

fn code(error: &PortcoveError) -> ListingManifestFailure {
    ListingManifestFailure::of(error)
}

/// A library with manifest generation 10 (40 rows) adopted.
async fn adopted() -> (TempDir, Library, Served, EncodedManifest) {
    let (temp, library) = library();
    let mut served = Served::new();
    let encoded = encode(10, &rows(40), None);
    let root = served.publish_encoded(&encoded).await;
    provision(&library, &root);
    let status = refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap();
    assert_eq!(status.revision, Some(10));
    (temp, library, served, encoded)
}

/// Without a published manifest, nothing here is read or written and the
/// status keeps its earlier shape exactly.
#[tokio::test]
async fn without_a_manifest_compact_delivery_is_unchanged() {
    let (_temp, library) = library();
    let mut served = Served::new();
    let root = served.publish(None, Some(&compact(3, &rows(2)))).await;
    provision(&library, &root);
    let transport = ObjectTransport::default();
    let status = refresh(&library, &served, &root, transport.clone())
        .await
        .unwrap();
    assert_eq!(status.revision, Some(3));
    assert!(status.listing_manifest.is_none());
    let reported = serde_json::to_value(library.listing_delivery_status().unwrap()).unwrap();
    assert!(reported.get("listing_manifest").is_none(), "{reported}");
    assert_eq!(transport.manifest_reads(), 0);
    assert!(transport.object_reads().is_empty());
    assert_eq!(count(&library, "catalog_object"), 0);
    assert_eq!(count(&library, "listing_manifest_selection"), 0);
    assert_eq!(count(&library, "listing_manifest_attempt"), 0);
    // The capability is advertised without changing the existing carriers.
    assert_eq!(
        crate::CapabilityDocument::current().listing_delivery_carriers,
        [
            "json-v1",
            "gzip-base64-json-v1",
            "catalog.chunked-manifest-v1"
        ]
    );
}

/// T-ADD (in process): a reader receives later additions through the manifest,
/// fetching only objects it does not hold; an exact retry reads nothing;
/// collection keeps the active and previous generations' objects.
#[tokio::test]
async fn later_additions_arrive_and_unchanged_objects_are_never_refetched() {
    let (_temp, library, mut served, first) = adopted().await;
    let status = library.listing_delivery_status().unwrap();
    assert!(status.selected);
    assert_eq!(
        status
            .listing_manifest
            .as_ref()
            .map(|manifest| manifest.selected),
        Some(true)
    );
    assert_eq!(
        status.transport_target_sha256.as_deref(),
        Some(hex::encode(Sha256::digest(&first.bytes)).as_str())
    );
    assert!(has_listing(&library, "manifest-port-039"));
    assert_eq!(
        count(&library, "catalog_object"),
        first.objects.len() as i64
    );

    let mut grown = rows(40);
    grown.push(row("manifest-port-late", "A later addition"));
    let second = encode(11, &grown, Some(&first.manifest));
    let root = served.publish_encoded(&second).await;
    let transport = ObjectTransport::default();
    assert_eq!(
        refresh(&library, &served, &root, transport.clone())
            .await
            .unwrap()
            .revision,
        Some(11)
    );
    let held: BTreeSet<&String> = first.objects.keys().collect();
    let changed: BTreeSet<String> = second
        .objects
        .keys()
        .filter(|sha256| !held.contains(sha256))
        .cloned()
        .collect();
    // One descriptive chunk and nothing else in the stream changes.
    assert!(!changed.is_empty() && changed.len() < second.objects.len());
    let fetched: BTreeSet<String> = transport
        .object_reads()
        .iter()
        .map(|url| {
            url.rsplit('/')
                .next()
                .unwrap()
                .trim_end_matches(carrier::OBJECT_SUFFIX)
                .to_owned()
        })
        .collect();
    assert_eq!(fetched, changed);
    assert!(has_listing(&library, "manifest-port-late"));

    // An exact retry under fresh metadata reads neither the manifest nor objects.
    let root = served.publish(Some(&second.bytes), None).await;
    let retry = ObjectTransport::default();
    assert_eq!(
        refresh(&library, &served, &root, retry.clone())
            .await
            .unwrap()
            .revision,
        Some(11)
    );
    assert_eq!(retry.manifest_reads(), 0);
    assert!(retry.object_reads().is_empty());
    // The retry keeps the previous generation's objects (it collects nothing).
    let both: BTreeSet<String> = first
        .objects
        .keys()
        .chain(second.objects.keys())
        .cloned()
        .collect();
    assert_eq!(stored_objects(&library), both);

    // Collection keeps the active and previous generations only.
    grown.push(row("manifest-port-later", "Another addition"));
    let third = encode(12, &grown, Some(&second.manifest));
    let root = served.publish_encoded(&third).await;
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap();
    let kept: BTreeSet<String> = second
        .objects
        .keys()
        .chain(third.objects.keys())
        .cloned()
        .collect();
    assert_eq!(stored_objects(&library), kept);

    // The read path uses the stored assembled document after reopening.
    let reopened = Library::open(library.root()).unwrap();
    assert!(has_listing(&reopened, "manifest-port-later"));
    assert_eq!(
        reopened.listing_delivery_status().unwrap().revision,
        Some(12)
    );
}

/// T-READ: every refusal before any object fetch. State, floors and the cache
/// are unchanged, and the typed code is recorded for `listing-status`.
#[tokio::test]
async fn refusals_before_any_fetch_change_nothing() {
    let (_temp, library, mut served, first) = adopted().await;
    let next = encode(11, &rows(41), Some(&first.manifest));
    let equal = encode(10, &rows(41), Some(&first.manifest));
    let older = encode(9, &rows(41), Some(&first.manifest));
    use ListingManifestFailure::{UpdateRequired, Verification};
    let cases: Vec<(&str, Vec<u8>, ListingManifestFailure)> = vec![
        (
            "aggregate objects",
            edited(&next, |value| {
                value["aggregate"]["objects"] = json!(carrier::MAX_MANIFEST_OBJECTS + 1);
            }),
            UpdateRequired,
        ),
        (
            "aggregate decoded length",
            edited(&next, |value| {
                value["aggregate"]["decoded_length"] =
                    json!(carrier::MAX_MANIFEST_DECODED_BYTES + 1);
            }),
            UpdateRequired,
        ),
        (
            "manifest schema",
            edited(&next, |value| value["manifest_schema"] = json!(2)),
            UpdateRequired,
        ),
        (
            "required feature",
            edited(&next, |value| {
                value["required_features"] = json!(["catalog.chunked-manifest-v2"]);
            }),
            UpdateRequired,
        ),
        (
            "continuation",
            edited(&next, |value| value["continuation"] = json!({"page": 2})),
            UpdateRequired,
        ),
        (
            "listing format",
            edited(&next, |value| value["listing_format"] = json!(999)),
            UpdateRequired,
        ),
        (
            "non-hex digest",
            edited(&next, |value| {
                value["streams"][0]["chunks"][0]["sha256"] = json!("z".repeat(64));
            }),
            Verification,
        ),
        (
            "aggregate sums",
            edited(&next, |value| {
                let stored = value["aggregate"]["stored_length"].as_u64().unwrap();
                value["aggregate"]["stored_length"] = json!(stored + 1);
            }),
            Verification,
        ),
        (
            "equal revision, other manifest",
            equal.bytes.clone(),
            Verification,
        ),
        ("lower revision", older.bytes.clone(), Verification),
    ];
    for (case, bytes, expected) in cases {
        let before = snapshot(&library);
        served.serve_objects(&next.objects);
        let root = served.publish(Some(&bytes), None).await;
        let transport = ObjectTransport::default();
        let error = refresh(&library, &served, &root, transport.clone())
            .await
            .unwrap_err();
        assert_eq!(code(&error), expected, "{case}: {}", error.message);
        assert!(
            transport.object_reads().is_empty(),
            "{case} fetched objects"
        );
        assert_eq!(snapshot(&library), before, "{case} changed state");
        assert_eq!(staged(&library), 0, "{case} staged objects");
        let status = library.listing_delivery_status().unwrap();
        let manifest = status.listing_manifest.unwrap();
        assert!(manifest.selected, "{case}");
        assert_eq!(manifest.last_failure.unwrap().code, expected, "{case}");
    }
}

/// The equal-revision rule across carriers, in both directions.
#[tokio::test]
async fn an_equal_revision_on_another_carrier_is_refused() {
    let (_temp, library) = library();
    let mut served = Served::new();
    let root = served.publish(None, Some(&compact(10, &rows(2)))).await;
    provision(&library, &root);
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap();
    let manifest = encode(10, &rows(2), None);
    served.serve_objects(&manifest.objects);
    let root = served.publish(Some(&manifest.bytes), None).await;
    let transport = ObjectTransport::default();
    let error = refresh(&library, &served, &root, transport.clone())
        .await
        .unwrap_err();
    assert_eq!(code(&error), ListingManifestFailure::Verification);
    assert!(transport.object_reads().is_empty());

    // A later manifest is adopted; compact cannot then return at or below it.
    let manifest = encode(11, &rows(3), None);
    let root = served.publish_encoded(&manifest).await;
    assert_eq!(
        refresh(&library, &served, &root, ObjectTransport::default())
            .await
            .unwrap()
            .revision,
        Some(11)
    );
    for revision in [10, 11] {
        let root = served
            .publish(None, Some(&compact(revision, &rows(4))))
            .await;
        assert!(
            refresh(&library, &served, &root, ObjectTransport::default())
                .await
                .is_err(),
            "compact revision {revision}"
        );
    }
    let root = served.publish(None, Some(&compact(12, &rows(4)))).await;
    assert_eq!(
        refresh(&library, &served, &root, ObjectTransport::default())
            .await
            .unwrap()
            .revision,
        Some(12)
    );
    assert!(has_listing(&library, "manifest-port-003"));
}

/// T-READ: object refusals after fetch. Verified objects stay staged without
/// authority; a corrected publication fetches only what is still missing.
#[tokio::test]
async fn object_refusals_keep_the_last_good_generation() {
    let (_temp, library, mut served, first) = adopted().await;
    let mut grown = rows(41);
    grown.push(row("manifest-port-late", "A later addition"));
    let next = encode(11, &grown, Some(&first.manifest));
    let changed: Vec<&String> = next
        .objects
        .keys()
        .filter(|sha256| !first.objects.contains_key(*sha256))
        .collect();
    let victim = changed[0].clone();

    for (case, expected) in [
        ("tampered", ListingManifestFailure::Verification),
        ("missing", ListingManifestFailure::Incomplete),
        ("oversized", ListingManifestFailure::Verification),
    ] {
        let before = snapshot(&library);
        served.serve_objects(&next.objects);
        let mut bytes = next.objects[&victim].clone();
        match case {
            "tampered" => {
                let last = bytes.len() - 1;
                bytes[last] ^= 1;
                fs::write(served.object(&victim), bytes).unwrap();
            }
            "missing" => fs::remove_file(served.object(&victim)).unwrap(),
            _ => {
                bytes.push(0);
                fs::write(served.object(&victim), bytes).unwrap();
            }
        }
        let root = served.publish(Some(&next.bytes), None).await;
        let error = refresh(&library, &served, &root, ObjectTransport::default())
            .await
            .unwrap_err();
        assert_eq!(code(&error), expected, "{case}: {}", error.message);
        assert_eq!(snapshot(&library), before, "{case}");
        assert!(!has_listing(&library, "manifest-port-late"));
    }

    served.serve_objects(&next.objects);
    let root = served.publish(Some(&next.bytes), None).await;
    let transport = ObjectTransport::default();
    refresh(&library, &served, &root, transport.clone())
        .await
        .unwrap();
    // Only objects not staged by the refused attempts are fetched; the
    // refused object was never staged.
    let reads = transport.object_reads();
    assert!(reads.iter().any(|url| url.contains(victim.as_str())));
    assert!(
        reads
            .iter()
            .all(|url| changed.iter().any(|sha256| url.contains(sha256.as_str())))
    );
    assert!(has_listing(&library, "manifest-port-late"));
    let status = library.listing_delivery_status().unwrap();
    assert!(status.listing_manifest.unwrap().last_failure.is_none());
}

/// A generation that both lists and withdraws one ID is refused, as compact is.
#[tokio::test]
async fn a_generation_that_lists_and_withdraws_one_id_is_refused() {
    let (_temp, library, mut served, first) = adopted().await;
    let next = encode(11, &rows(40), Some(&first.manifest));
    let conflicting = edited(&next, |value| {
        value["withdrawn_ids"] = json!(["manifest-port-001"]);
    });
    served.serve_objects(&next.objects);
    let before = snapshot(&library);
    let root = served.publish(Some(&conflicting), None).await;
    let error = refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap_err();
    assert_eq!(code(&error), ListingManifestFailure::Verification);
    assert!(
        error
            .message
            .contains("invalid or conflicting listing withdrawal"),
        "{}",
        error.message
    );
    assert_eq!(snapshot(&library), before);

    // A withdrawal of an unlisted ID is adopted.
    let mut kept = rows(40);
    kept.remove(1);
    let withdrawn = ["manifest-port-001".to_owned()];
    let next = carrier::encode_manifest(
        &ManifestInput {
            listing_revision: 12,
            listing_format: FORMAT,
            issued_at: 1,
            withdrawn_ids: &withdrawn,
            listings: &kept,
        },
        Some(&first.manifest),
    )
    .unwrap();
    let root = served.publish_encoded(&next).await;
    let status = refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap();
    assert_eq!(status.withdrawn_ids, withdrawn);
    assert!(!has_listing(&library, "manifest-port-001"));
}

/// Design 3.6 step 2: an unsupported manifest falls back to compact while it is
/// named. Without compact, the typed `update_required` keeps stored data.
#[tokio::test]
async fn an_unsupported_manifest_falls_back_to_compact_while_it_is_named() {
    let (_temp, library) = library();
    let mut served = Served::new();
    let manifest = encode(20, &rows(3), None);
    let newer = edited(&manifest, |value| {
        value["required_features"] = json!(["catalog.chunked-manifest-v2"]);
    });
    served.serve_objects(&manifest.objects);
    let root = served
        .publish(Some(&newer), Some(&compact(5, &rows(2))))
        .await;
    provision(&library, &root);
    let transport = ObjectTransport::default();
    let status = refresh(&library, &served, &root, transport.clone())
        .await
        .unwrap();
    assert_eq!(status.revision, Some(5));
    assert!(transport.object_reads().is_empty());
    let status = library.listing_delivery_status().unwrap();
    let manifest_status = status.listing_manifest.unwrap();
    assert!(!manifest_status.selected);
    let attempt = manifest_status.last_failure.unwrap();
    assert_eq!(attempt.code, ListingManifestFailure::UpdateRequired);
    // Compact delivered this attempt, so updates are still arriving.
    assert!(attempt.compact_fallback);

    let root = served.publish(Some(&newer), None).await;
    let before = snapshot(&library);
    let error = refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap_err();
    assert_eq!(code(&error), ListingManifestFailure::UpdateRequired);
    assert_eq!(error.code, crate::ErrorCode::Unsupported);
    // The player is told to update Portcove, and automatic refresh records
    // that state rather than an authentication failure.
    assert_eq!(
        error.presentation().presentation_key,
        "listing_format_newer"
    );
    assert_eq!(
        crate::definition_repository::publisher_policy::provisioning::official_catalog::delivery_serving(&error),
        crate::DefinitionDeliveryServing::RequiresNewerPortcove
    );
    assert_eq!(snapshot(&library), before);
    assert!(has_listing(&library, "manifest-port-001"));
    // The stored compact selection is no longer published, so nothing arrives.
    let attempt = library
        .listing_delivery_status()
        .unwrap()
        .listing_manifest
        .and_then(|manifest| manifest.last_failure)
        .unwrap();
    assert_eq!(attempt.code, ListingManifestFailure::UpdateRequired);
    assert!(!attempt.compact_fallback);
}

/// T-READ: the per-request timeout, the progress timeout and the overall
/// deadline each refuse as `deadline` without adopting anything.
#[tokio::test]
async fn request_progress_and_overall_deadlines_refuse_as_deadline() {
    let (_temp, library, mut served, first) = adopted().await;
    let next = encode(11, &rows(45), Some(&first.manifest));
    let root = served.publish_encoded(&next).await;
    let long = Duration::from_secs(30);
    let short = Duration::from_millis(50);
    let cases = [
        (
            "request",
            FetchLimits {
                request: short,
                progress: long,
                ..FetchLimits::RELEASE
            },
            "request timed out",
        ),
        (
            "progress",
            FetchLimits {
                request: long,
                progress: short,
                ..FetchLimits::RELEASE
            },
            "no progress",
        ),
        (
            "overall",
            FetchLimits {
                request: long,
                progress: long,
                deadline: |_| Duration::from_millis(50),
                ..FetchLimits::RELEASE
            },
            "overall deadline",
        ),
    ];
    for (case, limits, message) in cases {
        let before = snapshot(&library);
        fault::limit(Some(limits));
        let error = refresh(&library, &served, &root, ObjectTransport::stalled())
            .await
            .unwrap_err();
        fault::limit(None);
        assert_eq!(code(&error), ListingManifestFailure::Deadline, "{case}");
        assert!(error.message.contains(message), "{case}: {}", error.message);
        assert_eq!(snapshot(&library), before, "{case}");
    }
}

/// T-INT: a failure injected at each step adopts nothing: no mixed generation,
/// unchanged floors. The next attempt fetches only what was not staged.
#[tokio::test]
async fn interruption_at_each_step_adopts_nothing() {
    let (_temp, library, mut served, first) = adopted().await;
    // Rewrite most chunks so several objects are fetched.
    let renamed: Vec<Value> = (0..40)
        .map(|index| {
            row(
                &format!("manifest-port-{index:03}"),
                &format!("Renamed {index}"),
            )
        })
        .chain([row("manifest-port-late", "A later addition")])
        .collect();
    let next = encode(11, &renamed, Some(&first.manifest));
    let missing = next
        .objects
        .keys()
        .filter(|sha256| !first.objects.contains_key(*sha256))
        .count();
    assert!(missing > 3, "{missing}");
    let root = served.publish_encoded(&next).await;
    for step in [
        fault::Step::Planned,
        fault::Step::Staged(1),
        fault::Step::Staged(missing - 1),
        fault::Step::Fetched,
        fault::Step::Assembled,
        fault::Step::Adopting,
    ] {
        let before = snapshot(&library);
        fault::inject(Some(step));
        let error = refresh(&library, &served, &root, ObjectTransport::default())
            .await
            .unwrap_err();
        fault::inject(None);
        assert!(error.message.contains("injected"), "{step:?}");
        assert_eq!(snapshot(&library), before, "{step:?}");
        // No row of the new generation is visible, and every old row is.
        let (catalog, _) = library.load_catalog().unwrap();
        assert!(catalog.listing("manifest-port-late").is_err(), "{step:?}");
        assert_eq!(
            catalog.listing("manifest-port-000").unwrap().name,
            "Manifest port 0",
            "{step:?}"
        );
    }
    assert_eq!(staged(&library), missing);
    let transport = ObjectTransport::default();
    refresh(&library, &served, &root, transport.clone())
        .await
        .unwrap();
    assert!(transport.object_reads().is_empty());
    let (catalog, _) = library.load_catalog().unwrap();
    assert_eq!(
        catalog.listing("manifest-port-000").unwrap().name,
        "Renamed 0"
    );
    assert!(catalog.listing("manifest-port-late").is_ok());
    assert_eq!(staged(&library), 0);
}

/// T-INT: a refresh cancelled mid-fetch changes no listing state, and the
/// next refresh completes.
#[tokio::test]
async fn a_cancelled_refresh_changes_nothing() {
    let (_temp, library, mut served, first) = adopted().await;
    let next = encode(11, &rows(48), Some(&first.manifest));
    let root = served.publish_encoded(&next).await;
    let before = snapshot(&library);
    let service = PortcoveService::new(library.clone()).unwrap();
    let source = DefinitionRepositorySource {
        metadata_base_url: served.fixture.metadata_url(),
        targets_base_url: served.fixture.targets_url(),
    };
    let transport = ObjectTransport::stalled();
    let stalled = transport.stalled.clone();
    let events = Arc::new(Mutex::new(Vec::<crate::OperationEvent>::new()));
    let operation =
        listing_delivery::refresh_fixture(&service, &source, &root, transport, |event| {
            events.lock().unwrap().push(event);
        });
    let cancel = async {
        tokio::time::timeout(Duration::from_secs(10), stalled.notified())
            .await
            .unwrap();
        let id = events.lock().unwrap()[0].operation_id.clone();
        service.request_cancellation(&id).unwrap();
    };
    let (result, ()) = tokio::join!(operation, cancel);
    assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled);
    assert_eq!(snapshot(&library), before);
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap();
    assert!(has_listing(&library, "manifest-port-047"));
}

/// The stored selection is re-checked on every read; corruption falls back
/// visibly instead of loading altered rows.
#[tokio::test]
async fn a_corrupt_selection_is_not_loaded() {
    let (_temp, library, _served, _first) = adopted().await;
    library
        .connection()
        .unwrap()
        .execute(
            "UPDATE listing_manifest_selection SET assembled_document=CAST(replace(CAST(assembled_document AS TEXT),'Manifest port 1','Altered port 1') AS BLOB)",
            [],
        )
        .unwrap();
    let status = library.listing_delivery_status().unwrap();
    assert!(!status.selected);
    assert!(status.fallback_reason.is_some());
    assert!(!has_listing(&library, "manifest-port-001"));
}

#[test]
fn objects_are_served_beside_the_official_targets_base() {
    let targets = Url::parse("https://boburning.github.io/portcove/catalog/targets/").unwrap();
    assert_eq!(
        reader::objects_base(&targets).unwrap().as_str(),
        format!(
            "https://boburning.github.io/portcove/{}",
            carrier::OBJECT_DIRECTORY
        )
    );
    assert_eq!(
        reader::MAX_ASSEMBLED_DOCUMENT_BYTES,
        48 * 1024 * 1024 + 2_362_672
    );
}

/// N2: an adoption on another carrier supersedes a recorded manifest refusal,
/// except the compact fallback from that refusal, which keeps it.
#[tokio::test]
async fn another_carrier_adoption_supersedes_a_recorded_refusal() {
    let (_temp, library, mut served, first) = adopted().await;
    let older = encode(9, &rows(3), Some(&first.manifest));
    served.serve_objects(&older.objects);
    let root = served.publish(Some(&older.bytes), None).await;
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap_err();
    assert_eq!(
        last_failure(&library),
        Some(ListingManifestFailure::Verification)
    );

    // Return to compact above the manifest revision clears the stale refusal.
    let root = served.publish(None, Some(&compact(11, &rows(4)))).await;
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap();
    assert_eq!(last_failure(&library), None);
    assert!(
        library
            .listing_delivery_status()
            .unwrap()
            .listing_manifest
            .is_none()
    );

    // The fallback from an unsupported manifest keeps `update_required`.
    let newer = edited(&encode(20, &rows(3), None), |value| {
        value["required_features"] = json!(["catalog.chunked-manifest-v2"]);
    });
    let root = served
        .publish(Some(&newer), Some(&compact(12, &rows(5))))
        .await;
    assert_eq!(
        refresh(&library, &served, &root, ObjectTransport::default())
            .await
            .unwrap()
            .revision,
        Some(12)
    );
    assert_eq!(
        last_failure(&library),
        Some(ListingManifestFailure::UpdateRequired)
    );
    // A later compact-only publication clears it.
    let root = served.publish(None, Some(&compact(13, &rows(5)))).await;
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap();
    assert_eq!(last_failure(&library), None);
}

/// N4: staged objects of an abandoned attempt are dropped when a later plan
/// does not name them, so the staged set stays within one generation.
#[tokio::test]
async fn an_abandoned_attempt_does_not_accumulate_staged_objects() {
    let (_temp, library, mut served, first) = adopted().await;
    let renamed = |label: &str| -> Vec<Value> {
        (0..40)
            .map(|index| {
                row(
                    &format!("manifest-port-{index:03}"),
                    &format!("{label} {index}"),
                )
            })
            .collect()
    };
    let abandoned = encode(11, &renamed("Abandoned"), Some(&first.manifest));
    let root = served.publish_encoded(&abandoned).await;
    fault::inject(Some(fault::Step::Staged(3)));
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap_err();
    fault::inject(None);
    assert_eq!(staged(&library), 3);

    let superseding = encode(12, &renamed("Superseding"), Some(&first.manifest));
    let root = served.publish_encoded(&superseding).await;
    fault::inject(Some(fault::Step::Staged(1)));
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap_err();
    fault::inject(None);
    // Only objects the superseding plan names remain staged. Identical empty
    // chunks may be shared between the two plans and are reused.
    let connection = library.connection().unwrap();
    let mut select = connection
        .prepare("SELECT sha256 FROM catalog_object WHERE state='staged'")
        .unwrap();
    let remaining: Vec<String> = select
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(std::result::Result::unwrap)
        .collect();
    assert!(
        !remaining.is_empty() && remaining.len() <= 4,
        "{remaining:?}"
    );
    assert!(
        remaining
            .iter()
            .all(|sha256| superseding.objects.contains_key(sha256)),
        "{remaining:?}"
    );
    // Collecting unplanned staged objects never touches the adopted
    // generation: every object the first manifest names is still active.
    for sha256 in first.objects.keys() {
        let state: String = connection
            .query_row(
                "SELECT state FROM catalog_object WHERE sha256=?1",
                [sha256],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(state, "active", "{sha256}");
    }
}

/// N5: a local storage error while staging is retryable (`incomplete`), and a
/// refusal inside the adoption transaction is recorded with nothing adopted.
#[tokio::test]
async fn storage_errors_are_retryable_and_admission_refusals_are_recorded() {
    let (_temp, library, mut served, first) = adopted().await;
    let next = encode(11, &rows(44), Some(&first.manifest));
    let root = served.publish_encoded(&next).await;
    library
        .connection()
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER busy_stage BEFORE INSERT ON catalog_object
             BEGIN SELECT RAISE(ABORT, 'database is locked'); END;",
        )
        .unwrap();
    let error = refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap_err();
    assert_eq!(
        code(&error),
        ListingManifestFailure::Incomplete,
        "{}",
        error.message
    );
    library
        .connection()
        .unwrap()
        .execute_batch("DROP TRIGGER busy_stage;")
        .unwrap();

    let before = snapshot(&library);
    fault::inject(Some(fault::Step::Adopting));
    let error = refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap_err();
    fault::inject(None);
    assert!(error.message.contains("injected"));
    assert_eq!(snapshot(&library), before);
    assert_eq!(
        last_failure(&library),
        Some(ListingManifestFailure::Incomplete)
    );
    refresh(&library, &served, &root, ObjectTransport::default())
        .await
        .unwrap();
    assert_eq!(last_failure(&library), None);
}

const KILL_CHILD: &str = "definition_repository::tests::publisher_policy_tests::listing_manifest_delivery::process_kill_refresh_child";
const KILL_LIBRARY: &str = "PORTCOVE_TEST_LISTING_KILL_LIBRARY";
const KILL_ROOT: &str = "PORTCOVE_TEST_LISTING_KILL_ROOT";
const KILL_METADATA: &str = "PORTCOVE_TEST_LISTING_KILL_METADATA";
const KILL_TARGETS: &str = "PORTCOVE_TEST_LISTING_KILL_TARGETS";

/// One listing refresh in its own process, against the parent's library and
/// served repository. The parent may name a step at which it aborts.
#[tokio::test]
#[ignore = "owned child entrypoint; run only through the process-kill parent"]
async fn process_kill_refresh_child() {
    let variable = |name| std::env::var_os(name).unwrap();
    let library = Library::open(std::path::Path::new(&variable(KILL_LIBRARY))).unwrap();
    let root = fs::read(variable(KILL_ROOT)).unwrap();
    let url = |name| Url::parse(variable(name).to_str().unwrap()).unwrap();
    let service = PortcoveService::new(library.clone()).unwrap();
    let source = DefinitionRepositorySource {
        metadata_base_url: url(KILL_METADATA),
        targets_base_url: url(KILL_TARGETS),
    };
    listing_delivery::refresh_fixture(&service, &source, &root, FilesystemTransport, |_| {})
        .await
        .unwrap();
}

/// Run the child refresh, aborting at `step` when one is named. Its output is
/// kept in a log that a failed assertion prints, since unwinding removes the
/// temporary directory.
fn refresh_in_child(
    library: &std::path::Path,
    served: &Served,
    root: &std::path::Path,
    step: Option<fault::Step>,
) -> (std::process::ExitStatus, std::path::PathBuf) {
    let label = step.map_or_else(
        || "recover".to_owned(),
        |step| step.name().replace(':', "-"),
    );
    let log = root.with_file_name(format!("child-{label}.log"));
    let output = fs::File::create(&log).unwrap();
    // The reviewed policy starts from a cleared environment, so a developer's
    // shell cannot name an abort step for the recovery run.
    let mut command = crate::ChildProcessPolicy::native_command(
        crate::ChildProcessClass::HostTool,
        std::env::current_exe().unwrap(),
    )
    .unwrap();
    command
        .args(["--exact", KILL_CHILD, "--ignored", "--nocapture"])
        .env(KILL_LIBRARY, library)
        .env(KILL_ROOT, root)
        .env(KILL_METADATA, served.fixture.metadata_url().as_str())
        .env(KILL_TARGETS, served.fixture.targets_url().as_str())
        .env_remove(fault::ABORT_AT)
        .stdin(std::process::Stdio::null())
        .stdout(output.try_clone().unwrap())
        .stderr(output);
    if let Some(step) = step {
        command.env(fault::ABORT_AT, step.name());
    }
    (command.status().unwrap(), log)
}

/// Whether the child ended by `std::process::abort`, not a panic or an error.
fn aborted(status: std::process::ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        status.signal() == Some(libc::SIGABRT)
    }
    #[cfg(windows)]
    {
        // Rust's abort is `__fastfail`: STATUS_STACK_BUFFER_OVERRUN.
        status.code() == Some(0xC000_0409_u32 as i32)
    }
}

/// T-INT by process kill: a process killed at each step leaves no mixed
/// generation and unchanged floors. The next process either adopts the new
/// generation or, after a kill past the commit, finds it already adopted.
#[tokio::test]
async fn a_process_killed_at_each_step_leaves_one_whole_generation() {
    let (temp, library, mut served, mut prior) = adopted().await;
    let library_path = library.root().to_path_buf();
    let root_path = temp.path().join("trusted-root.json");
    fs::write(&root_path, fs::read(&served.fixture.root_path).unwrap()).unwrap();
    let mut listings = rows(40);
    for (index, step) in [
        fault::Step::Planned,
        fault::Step::Staged(1),
        fault::Step::Fetched,
        fault::Step::Assembled,
        fault::Step::Adopting,
        fault::Step::Adopted,
    ]
    .into_iter()
    .enumerate()
    {
        // Each step gets its own later generation: renamed rows and an addition.
        let revision = 11 + index as u64;
        for row in listings.iter_mut().step_by(3) {
            row["name"] = json!(format!("Generation {revision}"));
        }
        let added = format!("manifest-port-added-{revision}");
        listings.push(row(&added, "A later addition"));
        let next = encode(revision, &listings, Some(&prior.manifest));
        served.publish_encoded(&next).await;
        let before = snapshot(&library);

        let (killed, log) = refresh_in_child(&library_path, &served, &root_path, Some(step));
        assert!(
            aborted(killed),
            "{step:?} was not killed at its step: {killed:?}\n{}",
            fs::read_to_string(&log).unwrap_or_default()
        );
        // A new handle reads what the killed process left on disk.
        let reopened = Library::open(&library_path).unwrap();
        let after = snapshot(&reopened);
        let (catalog, _) = reopened.load_catalog().unwrap();
        if step == fault::Step::Adopted {
            // Killed after the commit: the whole new generation, nothing
            // mixed, with its floor advanced in the same transaction.
            assert_eq!(after.status_revision, Some(revision), "{step:?}");
            assert_eq!(
                after.selection.as_ref().map(|(_, revision)| *revision),
                Some(revision as i64),
                "{step:?}"
            );
            assert_ne!(after.replay_floor, before.replay_floor, "{step:?}");
            for row in &listings {
                assert_eq!(
                    catalog.listing(row["id"].as_str().unwrap()).unwrap().name,
                    row["name"].as_str().unwrap(),
                    "{step:?}"
                );
            }
        } else {
            // Killed before the commit: the previous generation, whole.
            assert_eq!(after, before, "{step:?}");
            assert!(catalog.listing(&added).is_err(), "{step:?}");
            if matches!(step, fault::Step::Staged(_)) {
                // The kill landed after staging: staged rows exist, yet no
                // listing, selection, floor or active object changed.
                assert!(staged(&reopened) >= 1, "{step:?}");
            }
        }
        assert_eq!(
            listings
                .iter()
                .filter(|row| catalog.listing(row["id"].as_str().unwrap()).is_ok())
                .count(),
            listings.len() - usize::from(step != fault::Step::Adopted),
            "{step:?}"
        );

        // The next process adopts, or finds the generation already adopted.
        let (recovered, log) = refresh_in_child(&library_path, &served, &root_path, None);
        assert!(
            recovered.success(),
            "{step:?}: {recovered:?}\n{}",
            fs::read_to_string(&log).unwrap_or_default()
        );
        let reopened = Library::open(&library_path).unwrap();
        assert_eq!(
            reopened.listing_delivery_status().unwrap().revision,
            Some(revision),
            "{step:?}"
        );
        let (catalog, _) = reopened.load_catalog().unwrap();
        assert!(catalog.listing(&added).is_ok(), "{step:?}");
        assert_eq!(
            catalog
                .listing(listings[0]["id"].as_str().unwrap())
                .unwrap()
                .name,
            listings[0]["name"].as_str().unwrap(),
            "{step:?}"
        );
        assert_eq!(staged(&reopened), 0, "{step:?}");
        prior = next;
    }
}
