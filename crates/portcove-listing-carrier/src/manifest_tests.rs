//! T-CHUNK (design section 8): exact cover, prefix, determinism, split-only,
//! the oversize single-record chunk, the collision refusal and every bound in
//! section 3.9, plus a measurement of real transitions (ignored by default).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::*;

/// Two IDs whose SHA-256 values share their first 32 bits (`45560c60`), found
/// by a birthday search over `collision-N`.
const COLLIDING_IDS: [&str; 2] = ["collision-55045", "collision-70885"];

/// Deterministic incompressible text of `len` bytes.
fn noise(seed: &str, len: usize) -> String {
    let mut out = String::with_capacity(len + 64);
    let mut block = Sha256::digest(seed.as_bytes());
    while out.len() < len {
        out.push_str(&hex::encode(block));
        block = Sha256::digest(block);
    }
    out.truncate(len);
    out
}

/// Deterministic incompressible bytes.
fn random_bytes(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 32);
    let mut block = Sha256::digest(b"random");
    while out.len() < len {
        out.extend_from_slice(&block);
        block = Sha256::digest(block);
    }
    out.truncate(len);
    out
}

/// The first `n<k>` ID that shares `id`'s chunk at `depth`.
fn neighbour(id: &str, depth: u8) -> String {
    let shift = KEY_BITS - depth;
    (0..)
        .map(|n| format!("n{n}"))
        .find(|candidate| record_key(candidate) >> shift == record_key(id) >> shift)
        .unwrap()
}

fn listing(id: &str, summary: usize, observed: bool) -> Value {
    let fresh_until = if id.ends_with('7') {
        Value::Null
    } else {
        json!("2026-11-29T12:00:00Z")
    };
    let mut row = json!({
        "id": id,
        "name": format!("Port {id}"),
        "summary": noise(id, summary),
        "platforms": ["windows"],
    });
    if observed {
        row["upstream_observation"] = json!({
            "provider": "github",
            "repository": format!("owner/{id}"),
            "repository_id": 7,
            "status": "complete",
            "attempted_at": "2026-11-29T00:01:00Z",
            "observed_at": "2026-11-29T00:00:00Z",
            "fresh_until": fresh_until,
            "facts_sha256": null,
            "release_limit": 3,
            "releases": [{"version": format!("v{}", id.len())}],
        });
    }
    row
}

fn catalog(rows: usize, summary: usize) -> Vec<Value> {
    (0..rows)
        .map(|index| listing(&format!("port-{index:05}"), summary, index % 3 != 0))
        .collect()
}

fn encode(listings: &[Value], prior: Option<&Manifest>) -> EncodedManifest {
    encode_manifest(
        &ManifestInput {
            listing_revision: 50,
            listing_format: 15,
            issued_at: 1_764_000_000,
            withdrawn_ids: &["gone".to_owned()],
            listings,
        },
        prior,
    )
    .expect("encodes")
}

fn decode_all(encoded: &EncodedManifest) -> Vec<Value> {
    let manifest = decode_manifest(&encoded.bytes).expect("manifest decodes");
    let mut streams = Vec::new();
    for stream in Stream::ALL {
        let mut records = Vec::new();
        for chunk in &manifest.stream(stream).chunks {
            records.extend(
                decode_chunk(stream, chunk, &encoded.objects[&chunk.sha256]).expect("chunk"),
            );
        }
        streams.push(records);
    }
    let freshness = decode_freshness(
        &manifest.freshness,
        &encoded.objects[&manifest.freshness.sha256],
    )
    .expect("freshness");
    let observations = streams.pop().unwrap();
    let descriptive = streams.pop().unwrap();
    assemble_listings(descriptive, observations, freshness).expect("assembles")
}

fn by_id(rows: &[Value]) -> BTreeMap<String, Value> {
    rows.iter()
        .map(|row| (row["id"].as_str().unwrap().to_owned(), row.clone()))
        .collect()
}

fn chunk_digests(manifest: &Manifest, stream: Stream) -> BTreeMap<(String, u8), String> {
    manifest
        .stream(stream)
        .chunks
        .iter()
        .map(|chunk| ((chunk.prefix.clone(), chunk.depth), chunk.sha256.clone()))
        .collect()
}

/// Re-encode a manifest after `edit`, without re-running the check.
fn edited(manifest: &Manifest, edit: impl FnOnce(&mut Manifest)) -> Vec<u8> {
    let mut manifest = manifest.clone();
    edit(&mut manifest);
    manifest.to_canonical_bytes()
}

fn fixture() -> EncodedManifest {
    encode(&catalog(400, 600), None)
}

#[test]
fn canonical_json_sorts_object_keys() {
    // The canonical form relies on serde_json's ordered map.
    assert_eq!(
        canonical(&json!({"b": 1, "a": {"d": 2, "c": 3}})),
        br#"{"a":{"c":3,"d":2},"b":1}"#
    );
}

#[test]
fn exact_cover_round_trips_every_listing_and_partitions_each_stream() {
    let listings = catalog(400, 600);
    let encoded = encode(&listings, None);
    let manifest = &encoded.manifest;
    assert_eq!(
        decode_all(&encoded),
        listings,
        "assembly is the sorted input"
    );
    for stream in Stream::ALL {
        let entry = manifest.stream(stream);
        assert_eq!(entry.chunks.len(), 64, "depth 6 start");
        assert!(entry.chunks.iter().all(|chunk| chunk.depth == START_DEPTH));
        check_partition(&entry.chunks).unwrap();
    }
    assert_eq!(manifest.stream(Stream::Descriptive).records, 400);
    assert_eq!(manifest.stream(Stream::Observations).records, 266);
    assert_eq!(manifest.freshness.records, 266);
    assert_eq!(manifest.aggregate.objects, 129);
    assert_eq!(encoded.objects.len(), 129, "every named object is distinct");
    assert_eq!(manifest.withdrawn_ids, ["gone"]);
    assert_eq!(
        manifest.object_digests().collect::<BTreeSet<_>>(),
        encoded.objects.keys().map(String::as_str).collect()
    );
    let paths: Vec<_> = manifest.object_digests().filter_map(object_path).collect();
    assert_eq!(paths.len(), 129);
    assert!(paths[0].starts_with("catalog/objects/sha256/") && paths[0].ends_with(".jsonl.gz"));
    assert_eq!(object_path("../../etc"), None);
    assert_eq!(object_path(&"A".repeat(64)), None);

    // An observation whose freshness line is missing, a duplicated ID and a
    // freshness line without an observation are refused at assembly.
    let freshness = |id: &str| Freshness {
        id: id.into(),
        attempted_at: "t".into(),
        observed_at: None,
        fresh_until: None,
    };
    let row = || ("a".to_owned(), json!({"id": "a"}));
    assert!(assemble_listings([row()], [("a".to_owned(), json!({}))], []).is_err());
    assert!(assemble_listings([row(), row()], [], []).is_err());
    assert!(assemble_listings([row()], [], [freshness("a")]).is_err());
    assert!(assemble_listings([row()], [("b".to_owned(), json!({}))], [freshness("b")]).is_err());
    // Two freshness lines for one ID are refused, never silently replaced.
    assert!(
        assemble_listings(
            [row()],
            [("a".to_owned(), json!({}))],
            [freshness("a"), freshness("a")]
        )
        .is_err()
    );
    assert_eq!(
        assemble_listings([row()], [("a".to_owned(), json!({}))], [freshness("a")]).unwrap(),
        [json!({"id": "a", "upstream_observation": {
            "attempted_at": "t", "observed_at": null, "fresh_until": null}})]
    );
}

#[test]
fn records_carry_their_key_prefix_and_misplaced_records_are_refused() {
    let encoded = fixture();
    for stream in Stream::ALL {
        for chunk in &encoded.manifest.stream(stream).chunks {
            let start = parse_prefix(&chunk.prefix, chunk.depth).unwrap();
            for (id, _) in decode_chunk(stream, chunk, &encoded.objects[&chunk.sha256]).unwrap() {
                assert!(contains(start, chunk.depth, record_key(&id)));
                assert_eq!(
                    record_key(&id) >> (32 - chunk.depth),
                    (start >> (32 - chunk.depth)) as u32
                );
            }
        }
    }
    // A record placed under another chunk's header is refused.
    let id = "port-00001";
    let key = u64::from(record_key(id));
    let wrong = (key / span(START_DEPTH) + 1) % 64 * span(START_DEPTH);
    let mut decoded = header_line(Stream::Descriptive, wrong, START_DEPTH);
    decoded.push(b'\n');
    decoded.extend(record_line(id, &json!({"id": id})));
    decoded.push(b'\n');
    let (entry, stored) = entry_for(&decoded, wrong, START_DEPTH, 1);
    assert_eq!(
        decode_chunk(Stream::Descriptive, &entry, &stored),
        Err(ManifestError::Invalid(
            "a record's key is outside its chunk prefix"
        ))
    );
    assert_eq!(record_key(COLLIDING_IDS[0]), record_key(COLLIDING_IDS[1]));
    assert_eq!(record_key(COLLIDING_IDS[0]), 0x4556_0c60);
}

fn entry_for(decoded: &[u8], start: u64, depth: u8, records: usize) -> (ChunkEntry, Vec<u8>) {
    let stored = gzip(decoded);
    (
        ChunkEntry {
            prefix: prefix_text(start),
            depth,
            records,
            length: stored.len(),
            sha256: sha256_hex(&stored),
            decoded_length: decoded.len(),
            decoded_sha256: sha256_hex(decoded),
        },
        stored,
    )
}

#[test]
fn encoding_is_deterministic_and_independent_of_input_order() {
    let listings = catalog(300, 400);
    let first = encode(&listings, None);
    let mut reversed = listings.clone();
    reversed.reverse();
    let second = encode(&reversed, None);
    assert_eq!(first.bytes, second.bytes);
    assert_eq!(first.objects, second.objects);
    for stored in first.objects.values() {
        // gzip magic, deflate, no flags, mtime 0, best compression, OS 255.
        assert_eq!(&stored[..10], &[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 255]);
    }
    let manifest = std::str::from_utf8(&first.bytes).unwrap();
    assert!(manifest.starts_with(r#"{"aggregate":{"decoded_length":"#));
    assert!(manifest.contains(r#""continuation":null"#));
    assert!(!manifest.contains(' ') && !manifest.contains('\n'));
}

#[test]
fn chunks_only_split_and_records_move_only_when_their_chunk_splits() {
    let small = catalog(200, 300);
    let base = encode(&small, None);
    // Grow every record in the fullest depth-6 chunk past the split threshold.
    let fullest = base
        .manifest
        .stream(Stream::Descriptive)
        .chunks
        .iter()
        .max_by_key(|c| c.records)
        .unwrap();
    assert!(fullest.records >= 2);
    let target = u32::from_str_radix(&fullest.prefix, 16).unwrap() >> 26;
    let grown: Vec<Value> = small
        .iter()
        .map(|row| {
            let id = row["id"].as_str().unwrap();
            if record_key(id) >> 26 == target {
                listing(id, 120_000, row.get("upstream_observation").is_some())
            } else {
                row.clone()
            }
        })
        .collect();
    let split = encode(&grown, Some(&base.manifest));
    let before = chunk_digests(&base.manifest, Stream::Descriptive);
    let after = chunk_digests(&split.manifest, Stream::Descriptive);
    let target_prefix = prefix_text(u64::from(target) << 26);
    let changed: Vec<_> = before
        .iter()
        .filter(|(leaf, digest)| after.get(*leaf) != Some(digest))
        .collect();
    assert_eq!(changed.len(), 1, "only the grown chunk is rewritten");
    assert_eq!(changed[0].0, &(target_prefix.clone(), START_DEPTH));
    assert!(after.len() > before.len(), "the grown chunk split");
    assert!(
        after
            .keys()
            .filter(|(_, depth)| *depth > START_DEPTH)
            .all(
                |(prefix, _)| u64::from(u32::from_str_radix(prefix, 16).unwrap()) >> 26
                    == u64::from(target)
            )
    );
    assert_eq!(decode_all(&split), grown);
    for chunk in &split.manifest.stream(Stream::Descriptive).chunks {
        assert!(chunk.records <= 1 || chunk.decoded_length <= CHUNK_SPLIT_THRESHOLD_BYTES);
    }
    // Shrinking back keeps the split layout: chunks never merge.
    let shrunk = encode(&small, Some(&split.manifest));
    assert_eq!(
        chunk_digests(&shrunk.manifest, Stream::Descriptive)
            .keys()
            .collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>()
    );
    assert_eq!(decode_all(&shrunk), small);
    // The observation stream kept its own layout.
    assert_eq!(split.manifest.stream(Stream::Observations).chunks.len(), 64);
}

#[test]
fn a_chunk_also_splits_past_the_record_bound() {
    let records: BTreeMap<String, Value> = (0..MAX_CHUNK_RECORDS + 1)
        .map(|index| (format!("r{index}"), json!({})))
        .collect();
    let built = plan_stream(Stream::Observations, &[(0, 0)], &records).unwrap();
    assert!(built.len() > 1);
    assert!(
        built
            .iter()
            .all(|chunk| chunk.entry.records <= MAX_CHUNK_RECORDS)
    );
    assert_eq!(
        built.iter().map(|chunk| chunk.entry.records).sum::<usize>(),
        records.len()
    );
}

#[test]
fn an_oversize_record_gets_a_single_record_chunk_up_to_its_bound() {
    let mut listings = catalog(50, 200);
    listings.push(listing("huge", 600 * 1024, true));
    listings.push(listing(&neighbour("huge", START_DEPTH), 200, false));
    let encoded = encode(&listings, None);
    let chunk = encoded
        .manifest
        .stream(Stream::Descriptive)
        .chunks
        .iter()
        .find(|chunk| chunk.decoded_length > MAX_CHUNK_DECODED_BYTES)
        .expect("an oversize chunk");
    assert_eq!(chunk.records, 1);
    assert!(chunk.decoded_length <= MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES);
    assert!(chunk.depth > START_DEPTH, "its neighbours were split away");
    assert_eq!(by_id(&decode_all(&encoded)), by_id(&listings));

    // A record over Core's per-record bound is refused for publication.
    let too_large = vec![listing("huge", MAX_COMPACT_RECORD_BYTES, false)];
    assert!(matches!(
        encode_manifest(
            &ManifestInput { listing_revision: 1, listing_format: 15, issued_at: 1, withdrawn_ids: &[], listings: &too_large },
            None
        ),
        Err(EncodeError::RecordTooLarge { id }) if id == "huge"
    ));
}

#[test]
fn records_sharing_all_key_bits_split_to_full_depth_then_refuse_past_the_chunk_bound() {
    let pair = |summary| -> Vec<Value> {
        COLLIDING_IDS
            .iter()
            .map(|id| listing(id, summary, false))
            .collect()
    };
    // Together over the threshold but within the chunk bound: one full-depth chunk.
    let encoded = encode(&pair(110 * 1024), None);
    let chunk = encoded
        .manifest
        .stream(Stream::Descriptive)
        .chunks
        .iter()
        .find(|chunk| chunk.records == 2)
        .unwrap();
    assert_eq!((chunk.prefix.as_str(), chunk.depth), ("45560c60", 32));
    assert!(chunk.decoded_length > CHUNK_SPLIT_THRESHOLD_BYTES);
    assert!(chunk.decoded_length <= MAX_CHUNK_DECODED_BYTES);
    assert_eq!(decode_all(&encoded).len(), 2);
    // Together over the chunk bound: publication refuses.
    assert_eq!(
        encode_manifest(
            &ManifestInput {
                listing_revision: 1,
                listing_format: 15,
                issued_at: 1,
                withdrawn_ids: &[],
                listings: &pair(140 * 1024)
            },
            None
        )
        .err(),
        Some(EncodeError::KeyCollision {
            prefix: "45560c60".into()
        })
    );
}

#[test]
fn bound_values_follow_their_justifications() {
    assert_eq!(CHUNK_SPLIT_THRESHOLD_BYTES, 196_608);
    assert_eq!(MAX_CHUNK_DECODED_BYTES, 262_144);
    assert_eq!(MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES, 1024 * 1024 + 4096);
    assert_eq!(MAX_CHUNK_RECORDS, 4096);
    assert_eq!(MAX_MANIFEST_OBJECTS, 4096);
    assert_eq!(MAX_MANIFEST_BYTES, 2_362_672);
    assert_eq!(MAX_MANIFEST_DECODED_BYTES, 48 * 1024 * 1024);
    assert_eq!(MAX_FRESHNESS_DECODED_BYTES, 4 * 1024 * 1024);
    assert_eq!(MAX_MANIFEST_WITHDRAWN_IDS, 10_000);
    assert_eq!(FETCH_REQUEST_TIMEOUT.as_secs(), 20);
    assert_eq!(FETCH_CONCURRENCY_LIMIT, 8);
    assert_eq!(FETCH_PROGRESS_TIMEOUT.as_secs(), 120);
    assert_eq!(MAX_FETCH_DEADLINE.as_secs(), 1800);
    // Overall deadline: 120 s + stored bytes at 32 KiB/s, capped at 30 minutes.
    assert_eq!(overall_deadline(0).as_secs(), 120);
    assert_eq!(
        overall_deadline(2_832_768).as_secs(),
        207,
        "1× set, 3.9 rounds to 206 s"
    );
    assert_eq!(overall_deadline(u64::MAX), MAX_FETCH_DEADLINE);
    // Stored length: zlib's compressBound with gzip framing.
    assert_eq!(max_stored_length(0), 25);
    assert_eq!(max_stored_length(65_536), 65_536 + 16 + 4 + 25);
    assert_eq!(max_stored_length(usize::MAX), usize::MAX);
    for len in [
        0,
        1,
        1000,
        4095,
        32_767,
        32_768,
        65_535,
        200_000,
        MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES,
    ] {
        assert!(
            gzip(&random_bytes(len)).len() <= max_stored_length(len),
            "{len}"
        );
    }
}

/// The manifest refusals a reader applies before any fetch.
#[test]
fn manifest_bounds_and_format_refuse_before_any_fetch() {
    let base = fixture().manifest;
    let check = |bytes: Vec<u8>| decode_manifest(&bytes).err();
    let update = |reason| Some(ManifestError::UpdateRequired(reason));
    assert_eq!(check(base.to_canonical_bytes()), None);

    // Aggregate bounds are UpdateRequired, checked before the sums.
    assert_eq!(
        check(edited(&base, |m| m.aggregate.objects = MAX_MANIFEST_OBJECTS + 1)),
        update("the aggregate object count exceeds this release's bound")
    );
    assert_eq!(
        check(edited(&base, |m| m.aggregate.decoded_length =
            MAX_MANIFEST_DECODED_BYTES + 1)),
        update("the aggregate decoded length exceeds this release's bound")
    );
    assert_eq!(
        check(edited(&base, |m| m.aggregate.objects = MAX_MANIFEST_OBJECTS)),
        Some(ManifestError::Invalid(
            "the aggregate does not equal the sums of the objects"
        ))
    );
    assert_eq!(
        check(edited(&base, |m| m.aggregate.stored_length += 1)),
        Some(ManifestError::Invalid(
            "the aggregate does not equal the sums of the objects"
        ))
    );
    // Newer formats.
    assert_eq!(
        check(edited(&base, |m| m.manifest_schema = 2)),
        update("unsupported manifest schema")
    );
    let mut newer: Value = serde_json::from_slice(&base.to_canonical_bytes()).unwrap();
    newer["manifest_schema"] = json!(2);
    newer["new_field"] = json!(true);
    assert_eq!(
        check(canonical(&newer)),
        update("unsupported manifest schema")
    );
    assert_eq!(
        check(edited(&base, |m| m
            .required_features
            .push("catalog.chunked-manifest-v2".into()))),
        update("unsupported required feature")
    );
    assert_eq!(
        check(edited(&base, |m| m.continuation = Some(json!({"page": 2})))),
        update("a continued manifest is defined by a later reader generation")
    );
    assert_eq!(
        check(edited(&base, |m| m.streams[0].envelope_version = 2)),
        update("unsupported stream envelope or key scheme")
    );
    assert_eq!(
        check(edited(&base, |m| m.streams[1].key = "sha256-id-prefix-v2".into())),
        update("unsupported stream envelope or key scheme")
    );
    // Byte bound, canonical form and strict fields.
    let mut padded = base.to_canonical_bytes();
    padded.resize(MAX_MANIFEST_BYTES + 1, b' ');
    assert_eq!(
        check(padded),
        Some(ManifestError::Invalid(
            "the manifest exceeds its byte bound"
        ))
    );
    let mut spaced = base.to_canonical_bytes();
    spaced.push(b' ');
    assert_eq!(
        check(spaced),
        Some(ManifestError::Invalid("the manifest is not canonical JSON"))
    );
    let text = String::from_utf8(base.to_canonical_bytes()).unwrap();
    let duplicated = text.replacen(r#"{"aggregate":"#, r#"{"issued_at":1,"aggregate":"#, 1);
    assert!(check(duplicated.into_bytes()).is_some());
    let mut unknown: Value = serde_json::from_str(&text).unwrap();
    unknown["extra"] = json!(1);
    assert_eq!(
        check(canonical(&unknown)),
        Some(ManifestError::Invalid("unexpected manifest fields"))
    );
    let mut missing: Value = serde_json::from_str(&text).unwrap();
    missing.as_object_mut().unwrap().remove("continuation");
    assert_eq!(
        check(canonical(&missing)),
        Some(ManifestError::Invalid("unexpected manifest fields"))
    );
    assert_eq!(
        check(b"[]".to_vec()),
        Some(ManifestError::Invalid("the manifest has no schema number"))
    );
    // Withdrawn IDs: sorted, unique and at most 10,000.
    assert!(check(edited(&base, |m| m.withdrawn_ids = vec!["b".into(), "a".into()])).is_some());
    assert!(check(edited(&base, |m| m.withdrawn_ids = vec!["a".into(), "a".into()])).is_some());
    let many = |count: usize| {
        edited(&base, |m| {
            m.withdrawn_ids = (0..count).map(|i| format!("w{i:05}")).collect()
        })
    };
    assert_eq!(check(many(MAX_MANIFEST_WITHDRAWN_IDS)), None);
    assert_eq!(
        check(many(MAX_MANIFEST_WITHDRAWN_IDS + 1)),
        Some(ManifestError::Invalid("unexpected manifest fields"))
    );
    // Streams and partitions.
    assert!(check(edited(&base, |m| m.streams.swap(0, 1))).is_some());
    assert!(
        check(edited(&base, |m| {
            m.streams.pop();
        }))
        .is_some()
    );
    assert!(
        check(edited(&base, |m| {
            m.streams[0].chunks.pop();
        }))
        .is_some()
    );
    assert!(check(edited(&base, |m| m.streams[0].chunks.swap(0, 1))).is_some());
    assert!(check(edited(&base, |m| m.streams[0].chunks[1].prefix = "04000001".into())).is_some());
    assert!(check(edited(&base, |m| m.streams[0].chunks[1].prefix = "0400000A".into())).is_some());
    assert!(check(edited(&base, |m| m.streams[0].chunks[0].depth = 33)).is_some());
    assert!(check(edited(&base, |m| m.streams[0].records += 1)).is_some());
    assert!(check(edited(&base, |m| m.freshness.records += 1)).is_some());
    assert!(check(edited(&base, |m| m.streams[0].chunks[0].sha256 = "../x".into())).is_some());
}

/// Per-object bounds in the manifest (records, decoded and stored lengths).
#[test]
fn object_bounds_are_enforced_in_the_manifest_and_on_decode() {
    let encoded = fixture();
    let base = &encoded.manifest;
    let invalid = |reason| Some(ManifestError::Invalid(reason));
    let with_chunk = |edit: &dyn Fn(&mut ChunkEntry)| {
        let bytes = edited(base, |m| {
            let chunk = &mut m.streams[0].chunks[0];
            let before = (chunk.records, chunk.decoded_length, chunk.length);
            edit(chunk);
            let after = (chunk.records, chunk.decoded_length, chunk.length);
            // Keep the sums consistent so the per-object bound is what refuses.
            m.streams[0].records = m.streams[0].records + after.0 - before.0;
            m.aggregate.decoded_length =
                m.aggregate.decoded_length + after.1 as u64 - before.1 as u64;
            m.aggregate.stored_length =
                m.aggregate.stored_length + after.2 as u64 - before.2 as u64;
        });
        decode_manifest(&bytes).err()
    };
    assert_eq!(
        with_chunk(&|c| c.records = MAX_CHUNK_RECORDS + 1),
        invalid("a chunk exceeds the records-per-chunk bound")
    );
    assert_eq!(with_chunk(&|c| c.records = MAX_CHUNK_RECORDS), None);
    assert_eq!(
        with_chunk(&|c| {
            c.records = 2;
            c.decoded_length = MAX_CHUNK_DECODED_BYTES + 1;
        }),
        invalid("a chunk exceeds its decoded bound")
    );
    assert_eq!(
        with_chunk(&|c| {
            c.records = 2;
            c.decoded_length = MAX_CHUNK_DECODED_BYTES;
        }),
        None
    );
    assert_eq!(
        with_chunk(&|c| {
            c.records = 1;
            c.decoded_length = MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES;
        }),
        None
    );
    assert_eq!(
        with_chunk(&|c| {
            c.records = 1;
            c.decoded_length = MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES + 1;
        }),
        invalid("a chunk exceeds its decoded bound")
    );
    assert_eq!(
        with_chunk(&|c| c.length = max_stored_length(c.decoded_length) + 1),
        invalid("an object's stored length exceeds deflate's worst-case expansion")
    );
    let freshness = |decoded_length: usize| {
        decode_manifest(&edited(base, |m| {
            m.aggregate.decoded_length = m.aggregate.decoded_length + decoded_length as u64
                - m.freshness.decoded_length as u64;
            m.freshness.decoded_length = decoded_length;
        }))
        .err()
    };
    assert_eq!(freshness(MAX_FRESHNESS_DECODED_BYTES), None);
    assert_eq!(
        freshness(MAX_FRESHNESS_DECODED_BYTES + 1),
        invalid("the freshness object exceeds its decoded bound")
    );

    // On decode, each object is bound to its declared identity.
    let chunk = &base.streams[0].chunks[3];
    let stored = &encoded.objects[&chunk.sha256];
    let refuse =
        |entry: &ChunkEntry, bytes: &[u8]| decode_chunk(Stream::Descriptive, entry, bytes).err();
    assert_eq!(refuse(chunk, stored), None);
    assert!(refuse(chunk, &stored[..stored.len() - 1]).is_some());
    assert!(
        refuse(
            &ChunkEntry {
                decoded_length: chunk.decoded_length - 1,
                ..chunk.clone()
            },
            stored
        )
        .is_some()
    );
    assert!(
        refuse(
            &ChunkEntry {
                decoded_sha256: "0".repeat(64),
                ..chunk.clone()
            },
            stored
        )
        .is_some()
    );
    assert!(
        refuse(
            &ChunkEntry {
                records: chunk.records + 1,
                ..chunk.clone()
            },
            stored
        )
        .is_some()
    );
    assert!(
        decode_chunk(Stream::Observations, chunk, stored).is_err(),
        "the header names its stream"
    );
    let freshness_entry = &base.freshness;
    let freshness_stored = &encoded.objects[&freshness_entry.sha256];
    assert!(decode_freshness(freshness_entry, freshness_stored).is_ok());
    assert!(decode_freshness(freshness_entry, stored).is_err());
}

#[test]
fn object_contents_are_strict() {
    let id = "port-00002";
    let start = u64::from(record_key(id)) / span(START_DEPTH) * span(START_DEPTH);
    let header = header_line(Stream::Descriptive, start, START_DEPTH);
    let decode = |lines: &[&[u8]], records: usize, trailing_newline: bool| {
        let mut decoded = lines.join(&b'\n');
        if trailing_newline {
            decoded.push(b'\n');
        }
        let (entry, stored) = entry_for(&decoded, start, START_DEPTH, records);
        decode_chunk(Stream::Descriptive, &entry, &stored)
    };
    let good = record_line(id, &json!({"id": id}));
    assert!(decode(&[&header, &good], 1, true).is_ok());
    assert!(
        decode(&[&header, &good], 1, false).is_err(),
        "lines end with a newline"
    );
    assert!(decode(&[&good], 0, true).is_err(), "header first");
    assert!(
        decode(&[&header, &good, &good], 2, true).is_err(),
        "unique IDs"
    );
    let spaced = br#"{"id": "port-00002","value":{"id":"port-00002"}}"#;
    assert!(decode(&[&header, spaced], 1, true).is_err(), "canonical");
    let extra = br#"{"extra":1,"id":"port-00002","value":{"id":"port-00002"}}"#;
    assert!(decode(&[&header, extra], 1, true).is_err(), "exact fields");
    let other_id = record_line(id, &json!({"id": "other"}));
    assert!(
        decode(&[&header, &other_id], 1, true).is_err(),
        "value carries its ID"
    );
    let observed = record_line(id, &json!({"id": id, "upstream_observation": {}}));
    assert!(
        decode(&[&header, &observed], 1, true).is_err(),
        "no observation in descriptive"
    );

    // Two IDs in the same depth-6 chunk must be sorted.
    let neighbour = neighbour(id, START_DEPTH);
    let (low, high) = if neighbour.as_str() < id {
        (neighbour.as_str(), id)
    } else {
        (id, neighbour.as_str())
    };
    let low_line = record_line(low, &json!({"id": low}));
    let high_line = record_line(high, &json!({"id": high}));
    assert!(decode(&[&header, &low_line, &high_line], 2, true).is_ok());
    assert!(
        decode(&[&header, &high_line, &low_line], 2, true).is_err(),
        "sorted by ID"
    );

    // An observation record never carries a freshness timestamp.
    let observation_header = header_line(Stream::Observations, start, START_DEPTH);
    let timed = record_line(id, &json!({"attempted_at": "t"}));
    let mut decoded = [observation_header.as_slice(), timed.as_slice()].join(&b'\n');
    decoded.push(b'\n');
    let (entry, stored) = entry_for(&decoded, start, START_DEPTH, 1);
    assert!(decode_chunk(Stream::Observations, &entry, &stored).is_err());

    // gzip framing: one member, no metadata, nothing trailing.
    let mut decoded = [header.as_slice(), good.as_slice()].join(&b'\n');
    decoded.push(b'\n');
    let (entry, stored) = entry_for(&decoded, start, START_DEPTH, 1);
    let rebind = |stored: Vec<u8>| {
        let entry = ChunkEntry {
            length: stored.len(),
            sha256: sha256_hex(&stored),
            ..entry.clone()
        };
        decode_chunk(Stream::Descriptive, &entry, &stored)
    };
    assert!(rebind(stored.clone()).is_ok());
    let mut two_members = stored.clone();
    two_members.extend(gzip(b""));
    assert!(rebind(two_members).is_err());
    let mut trailing = stored.clone();
    trailing.push(0);
    assert!(rebind(trailing).is_err());
    let mut named = Vec::new();
    {
        let mut encoder = flate2::GzBuilder::new()
            .filename("chunk")
            .write(&mut named, flate2::Compression::best());
        encoder.write_all(&decoded).unwrap();
        encoder.finish().unwrap();
    }
    assert_eq!(
        rebind(named).err(),
        Some(ManifestError::Invalid(
            "an object's gzip header carries metadata"
        ))
    );
    let mut dated = stored;
    dated[4] = 1;
    assert!(rebind(dated).is_err());

    // Freshness lines are exact and sorted.
    let freshness = |lines: &[&str]| {
        let decoded: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let stored = gzip(decoded.as_bytes());
        let entry = FreshnessEntry {
            records: lines.len(),
            length: stored.len(),
            sha256: sha256_hex(&stored),
            decoded_length: decoded.len(),
            decoded_sha256: sha256_hex(decoded.as_bytes()),
        };
        decode_freshness(&entry, &stored)
    };
    let a = r#"{"attempted_at":"t","fresh_until":null,"id":"a","observed_at":"o"}"#;
    let b = r#"{"attempted_at":"t","fresh_until":"f","id":"b","observed_at":null}"#;
    assert_eq!(freshness(&[a, b]).unwrap().len(), 2);
    assert!(freshness(&[b, a]).is_err());
    assert!(freshness(&[a, a]).is_err());
    assert!(freshness(&[r#"{"attempted_at":"t","id":"a","observed_at":"o"}"#]).is_err());
    assert!(
        freshness(&[r#"{"attempted_at":null,"fresh_until":null,"id":"a","observed_at":null}"#])
            .is_err()
    );
    assert!(freshness(&[]).unwrap().is_empty());
}

#[test]
fn invalid_publication_input_is_refused() {
    let refuse = |listings: Vec<Value>, withdrawn: Vec<String>| {
        encode_manifest(
            &ManifestInput {
                listing_revision: 1,
                listing_format: 15,
                issued_at: 1,
                withdrawn_ids: &withdrawn,
                listings: &listings,
            },
            None,
        )
        .err()
    };
    assert!(matches!(
        refuse(vec![json!({"id": 1})], vec![]),
        Some(EncodeError::InvalidInput(_))
    ));
    assert!(matches!(
        refuse(vec![json!({"id": ""})], vec![]),
        Some(EncodeError::InvalidInput(_))
    ));
    let row = listing("a", 10, true);
    assert!(matches!(
        refuse(vec![row.clone(), row.clone()], vec![]),
        Some(EncodeError::InvalidInput(_))
    ));
    let mut untimed = row.clone();
    untimed["upstream_observation"]
        .as_object_mut()
        .unwrap()
        .remove("fresh_until");
    assert!(matches!(
        refuse(vec![untimed], vec![]),
        Some(EncodeError::InvalidInput(_))
    ));
    let mut null_observation = row;
    null_observation["upstream_observation"] = Value::Null;
    assert!(matches!(
        refuse(vec![null_observation], vec![]),
        Some(EncodeError::InvalidInput(_))
    ));
    assert!(matches!(
        refuse(vec![], vec!["x".into(), "x".into()]),
        Some(EncodeError::InvalidInput(_))
    ));
    assert_eq!(
        refuse(
            vec![],
            (0..=MAX_MANIFEST_WITHDRAWN_IDS)
                .map(|i| format!("w{i}"))
                .collect()
        ),
        Some(EncodeError::ExceedsReaderBound("withdrawn IDs"))
    );
    // A freshness object over its bound refuses publication.
    let wide: Vec<Value> = (0..16_385)
        .map(|index| {
            let id = format!("{index:0>200}");
            let mut row = listing(&id, 0, true);
            row["upstream_observation"]["fresh_until"] = json!("2026-11-29T12:00:00.000000000Z");
            row
        })
        .collect();
    assert_eq!(
        refuse(wide, vec![]),
        Some(EncodeError::ExceedsReaderBound("freshness object"))
    );
    // An empty directory is a valid manifest with empty chunks.
    let empty = encode_manifest(
        &ManifestInput {
            listing_revision: 1,
            listing_format: 15,
            issued_at: 1,
            withdrawn_ids: &[],
            listings: &[],
        },
        None,
    )
    .unwrap();
    assert_eq!(empty.manifest.freshness.decoded_length, 0);
    assert_eq!(decode_all(&empty), Vec::<Value>::new());
}

/// A deterministic mutation sweep in place of a fuzz target (this crate has no
/// fuzz workspace): corrupted manifests and objects never panic, and any
/// change to a stored object is refused.
#[test]
fn corrupted_manifests_and_objects_never_panic() {
    let encoded = encode(&catalog(40, 100), None);
    let manifest = &encoded.bytes;
    for index in (0..manifest.len()).step_by(97) {
        for byte in [b'0', b'"', b'{', b'9', 0xff] {
            let mut mutated = manifest.clone();
            mutated[index] = byte;
            let _ = decode_manifest(&mutated);
        }
        let _ = decode_manifest(&manifest[..index]);
    }
    let chunk = encoded.manifest.streams[0]
        .chunks
        .iter()
        .max_by_key(|chunk| chunk.records)
        .unwrap();
    assert!(chunk.records >= 2);
    let stored = &encoded.objects[&chunk.sha256];
    for index in 0..stored.len() {
        let mut mutated = stored.clone();
        mutated[index] ^= 0x5a;
        // The stored digest refuses any change; rebinding it reaches the gunzip
        // checks, which must refuse or accept without panicking.
        assert!(decode_chunk(Stream::Descriptive, chunk, &mutated).is_err());
        let rebound = ChunkEntry {
            sha256: sha256_hex(&mutated),
            ..chunk.clone()
        };
        let _ = decode_chunk(Stream::Descriptive, &rebound, &mutated);
    }
    // Mutate the decoded text, re-gzip it and rebind all four identities, so
    // the line, header, record and freshness parsers see every corruption.
    let variants = [b'0', b'"', b'{', b'}', b'\n', b'.', b'e', b'-', b' ', 0xff];
    let decoded = gunzip_exact(stored, chunk.decoded_length).unwrap().0;
    let header_length = decoded.iter().position(|byte| *byte == b'\n').unwrap();
    for index in 0..decoded.len() {
        for byte in variants {
            let mut mutated = decoded.clone();
            mutated[index] = byte;
            let regzipped = gzip(&mutated);
            let rebound = ChunkEntry {
                length: regzipped.len(),
                sha256: sha256_hex(&regzipped),
                decoded_length: mutated.len(),
                decoded_sha256: sha256_hex(&mutated),
                ..chunk.clone()
            };
            let result = decode_chunk(Stream::Descriptive, &rebound, &regzipped);
            // A change inside string content can stay valid; a change to
            // the header line or its newline never can.
            if index <= header_length && byte != decoded[index] {
                assert!(result.is_err(), "header mutation at {index} accepted");
            }
        }
    }
    let entry = &encoded.manifest.freshness;
    let decoded = gunzip_exact(&encoded.objects[&entry.sha256], entry.decoded_length)
        .unwrap()
        .0;
    for index in (0..decoded.len()).step_by(3) {
        for byte in variants {
            let mut mutated = decoded.clone();
            mutated[index] = byte;
            let regzipped = gzip(&mutated);
            let rebound = FreshnessEntry {
                length: regzipped.len(),
                sha256: sha256_hex(&regzipped),
                decoded_length: mutated.len(),
                decoded_sha256: sha256_hex(&mutated),
                ..entry.clone()
            };
            let _ = decode_freshness(&rebound, &regzipped);
        }
    }
}

#[test]
fn records_allow_integers_only_on_encode_and_decode() {
    // serde_json does not round-trip every f64 through its own text; the
    // review's reproduction must now be refused at input.
    let floats = vec![
        json!({"id": "a", "score": 1.0715660391465826e-75}),
        json!({"id": "b"}),
    ];
    assert_eq!(
        encode_manifest(
            &ManifestInput {
                listing_revision: 1,
                listing_format: 15,
                issued_at: 1,
                withdrawn_ids: &[],
                listings: &floats
            },
            None
        )
        .err(),
        Some(EncodeError::InvalidInput(
            "a listing contains a non-integer number; records allow integers only"
        ))
    );
    let mut observed = listing("a", 10, true);
    observed["upstream_observation"]["releases"][0]["weight"] = json!(0.5);
    assert!(matches!(
        encode_manifest(
            &ManifestInput {
                listing_revision: 1,
                listing_format: 15,
                issued_at: 1,
                withdrawn_ids: &[],
                listings: &[observed]
            },
            None
        ),
        Err(EncodeError::InvalidInput(_))
    ));
    // Integers at both ends of i64 and u64 round-trip.
    let wide =
        vec![json!({"id": "a", "low": i64::MIN, "high": u64::MAX, "zero": 0, "list": [-1, 2]})];
    assert_eq!(decode_all(&encode(&wide, None)), wide);
    // The reader refuses a fraction or an exponent even in otherwise canonical text.
    let id = "a";
    let start = u64::from(record_key(id)) / span(START_DEPTH) * span(START_DEPTH);
    for number in ["1.5", "1e5", "-0.0", "1.0715660391465826e-75"] {
        let mut decoded = header_line(Stream::Descriptive, start, START_DEPTH);
        decoded.push(b'\n');
        decoded.extend(format!(r#"{{"id":"a","value":{{"id":"a","n":{number}}}}}"#).bytes());
        decoded.push(b'\n');
        let (entry, stored) = entry_for(&decoded, start, START_DEPTH, 1);
        assert_eq!(
            decode_chunk(Stream::Descriptive, &entry, &stored),
            Err(ManifestError::Invalid(
                "an object line contains a non-integer number"
            )),
            "{number}"
        );
    }
    let line = r#"{"attempted_at":"t","fresh_until":null,"id":"a","n":1.5,"observed_at":null}"#;
    let decoded = format!("{line}\n");
    let stored = gzip(decoded.as_bytes());
    let entry = FreshnessEntry {
        records: 1,
        length: stored.len(),
        sha256: sha256_hex(&stored),
        decoded_length: decoded.len(),
        decoded_sha256: sha256_hex(decoded.as_bytes()),
    };
    assert_eq!(
        decode_freshness(&entry, &stored),
        Err(ManifestError::Invalid(
            "an object line contains a non-integer number"
        ))
    );
}

#[test]
fn the_encoder_reads_every_object_back_before_returning() {
    let encoded = fixture();
    assert_eq!(read_back(&encoded.bytes, &encoded.objects), Ok(()));
    for victim in [
        encoded.manifest.streams[0].chunks[5].sha256.clone(),
        encoded.manifest.streams[1].chunks[5].sha256.clone(),
        encoded.manifest.freshness.sha256.clone(),
    ] {
        let mut objects = encoded.objects.clone();
        objects.get_mut(&victim).unwrap().push(0);
        assert!(matches!(
            read_back(&encoded.bytes, &objects),
            Err(EncodeError::Unreadable(ManifestError::Invalid(_)))
        ));
        objects.remove(&victim);
        assert!(matches!(
            read_back(&encoded.bytes, &objects),
            Err(EncodeError::Unreadable(_))
        ));
    }
}

#[test]
fn empty_record_ids_are_refused_by_the_reader() {
    let start = 0;
    let mut decoded = header_line(Stream::Observations, start, 0);
    decoded.push(b'\n');
    decoded.extend(record_line("", &json!({})));
    decoded.push(b'\n');
    let (entry, stored) = entry_for(&decoded, start, 0, 1);
    assert_eq!(
        decode_chunk(Stream::Observations, &entry, &stored),
        Err(ManifestError::Invalid("a record has an empty ID"))
    );
    let decoded =
        "{\"attempted_at\":\"t\",\"fresh_until\":null,\"id\":\"\",\"observed_at\":null}\n";
    let stored = gzip(decoded.as_bytes());
    let entry = FreshnessEntry {
        records: 1,
        length: stored.len(),
        sha256: sha256_hex(&stored),
        decoded_length: decoded.len(),
        decoded_sha256: sha256_hex(decoded.as_bytes()),
    };
    assert_eq!(
        decode_freshness(&entry, &stored),
        Err(ManifestError::Invalid("a freshness line has an empty ID"))
    );
}

/// The largest canonical chunk entry the reader accepts.
fn largest_chunk_entry(start: u64) -> ChunkEntry {
    ChunkEntry {
        prefix: prefix_text(start),
        depth: KEY_BITS,
        records: 1,
        length: max_stored_length(MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES),
        sha256: "f".repeat(64),
        decoded_length: MAX_SINGLE_RECORD_CHUNK_DECODED_BYTES,
        decoded_sha256: "f".repeat(64),
    }
}

#[test]
fn the_manifest_byte_bound_is_derived_from_its_parts() {
    assert_eq!(MAX_WITHDRAWN_ID_BYTES, 128);
    assert_eq!(MAX_MANIFEST_BYTES, 4096 * 256 + 10_000 * 131 + 4096);
    assert_eq!(MAX_MANIFEST_BYTES, 2_362_672);
    // A chunk entry with maximum-length fields, plus its comma, fits 256 bytes.
    let mut entry = largest_chunk_entry(0);
    entry.records = MAX_CHUNK_RECORDS;
    let bytes = canonical(&serde_json::to_value(&entry).unwrap()).len() + 1;
    assert!(bytes <= 256, "{bytes}");
    // Everything else, with 20-digit numbers, fits the fixed allowance.
    let fixed = Manifest {
        manifest_schema: MANIFEST_SCHEMA,
        listing_revision: u64::MAX,
        listing_format: 15,
        issued_at: u64::MAX,
        required_features: vec![CHUNKED_MANIFEST_FEATURE.into()],
        withdrawn_ids: Vec::new(),
        aggregate: Aggregate {
            objects: usize::MAX,
            decoded_length: u64::MAX,
            stored_length: u64::MAX,
        },
        streams: Stream::ALL
            .map(|stream| StreamEntry {
                stream,
                envelope_version: u32::MAX,
                key: KEY_SCHEME.into(),
                records: usize::MAX,
                chunks: Vec::new(),
            })
            .to_vec(),
        freshness: FreshnessEntry {
            records: usize::MAX,
            length: usize::MAX,
            sha256: "f".repeat(64),
            decoded_length: usize::MAX,
            decoded_sha256: "f".repeat(64),
        },
        continuation: None,
    };
    let fixed_bytes = fixed.to_canonical_bytes().len();
    assert!(fixed_bytes <= 1024, "{fixed_bytes}");
    assert!(fixed_bytes <= MANIFEST_FIXED_BYTES);
}

/// 10,000 maximum-length withdrawals plus the maximum objects decode, and the
/// encoder accepts 10,000 maximum-length withdrawals.
#[test]
fn maximum_withdrawals_and_maximum_objects_fit_the_manifest() {
    let withdrawn: Vec<String> = (0..MAX_MANIFEST_WITHDRAWN_IDS)
        .map(|index| format!("{index:0>128}"))
        .collect();
    assert!(
        withdrawn
            .iter()
            .all(|id| id.len() == MAX_WITHDRAWN_ID_BYTES)
    );
    let encoded = encode_manifest(
        &ManifestInput {
            listing_revision: u64::MAX,
            listing_format: 15,
            issued_at: u64::MAX,
            withdrawn_ids: &withdrawn,
            listings: &catalog(40, 100),
        },
        None,
    )
    .expect("maximum withdrawals encode");
    assert_eq!(
        decode_manifest(&encoded.bytes).unwrap().withdrawn_ids.len(),
        10_000
    );

    // 4,095 chunks plus freshness: 2,048 descriptive leaves at depth 11 and
    // 2,047 observation leaves (the last two depth-11 leaves merged). Each
    // entry keeps the aggregate within 48 MiB.
    let leaves = |count: usize| -> Vec<ChunkEntry> {
        let mut leaves: Vec<(u64, u8)> = (0..2048).map(|index| (index * span(11), 11)).collect();
        if count == 2047 {
            leaves.truncate(2046);
            leaves.push((2046 * span(11), 10));
        }
        leaves
            .into_iter()
            .map(|(start, depth)| ChunkEntry {
                prefix: prefix_text(start),
                depth,
                records: MAX_CHUNK_RECORDS,
                length: max_stored_length(12_000),
                sha256: "f".repeat(64),
                decoded_length: 12_000,
                decoded_sha256: "f".repeat(64),
            })
            .collect()
    };
    let mut manifest = encoded.manifest.clone();
    manifest.streams[0].chunks = leaves(2048);
    manifest.streams[1].chunks = leaves(2047);
    manifest.streams[0].records = 2048 * MAX_CHUNK_RECORDS;
    manifest.streams[1].records = 2047 * MAX_CHUNK_RECORDS;
    manifest.freshness.records = manifest.streams[1].records;
    manifest.freshness.decoded_length = 1_000_000;
    manifest.freshness.length = max_stored_length(1_000_000);
    manifest.aggregate = Aggregate {
        objects: MAX_MANIFEST_OBJECTS,
        decoded_length: 4095 * 12_000 + 1_000_000,
        stored_length: 4095 * max_stored_length(12_000) as u64
            + max_stored_length(1_000_000) as u64,
    };
    let bytes = manifest.to_canonical_bytes();
    assert!(
        bytes.len() > 2 * 1024 * 1024 && bytes.len() <= MAX_MANIFEST_BYTES,
        "{}",
        bytes.len()
    );
    assert_eq!(decode_manifest(&bytes), Ok(manifest));
}

#[test]
fn withdrawn_ids_follow_the_listing_id_grammar() {
    let base = fixture().manifest;
    let check = |ids: Vec<String>| decode_manifest(&edited(&base, |m| m.withdrawn_ids = ids)).err();
    let refused = Some(ManifestError::Invalid(
        "withdrawn IDs must be listing IDs, sorted and unique",
    ));
    assert_eq!(check(vec!["a".repeat(128)]), None);
    assert_eq!(check(vec!["a".repeat(129)]), refused);
    assert_eq!(check(vec!["Upper".into()]), refused);
    assert_eq!(check(vec!["quote\"".into()]), refused);
    assert_eq!(check(vec![String::new()]), refused);
    let encode_withdrawn = |ids: Vec<String>| {
        encode_manifest(
            &ManifestInput {
                listing_revision: 1,
                listing_format: 15,
                issued_at: 1,
                withdrawn_ids: &ids,
                listings: &[],
            },
            None,
        )
        .err()
    };
    let input = Some(EncodeError::InvalidInput(
        "withdrawn IDs must be unique listing IDs",
    ));
    assert_eq!(encode_withdrawn(vec!["a".repeat(129)]), input);
    assert_eq!(encode_withdrawn(vec!["a_b".into()]), input);
    assert_eq!(encode_withdrawn(vec!["a".repeat(128)]), None);
}

/// Apply the format to real transitions and report the rewrite fraction.
///
/// Set `PORTCOVE_MANIFEST_MEASURE` to a comma-separated list of decoded compact
/// listing documents (`{"directory":{"listings":[…]},"withdrawn_ids":[…]}`) in
/// publication order, then run with `--ignored --nocapture`. The data is not
/// committed. Section 3.4 of the design records the results.
#[test]
#[ignore = "measurement against published data supplied by the operator"]
fn measure_rewrite_fraction_of_real_transitions() {
    let paths = std::env::var("PORTCOVE_MANIFEST_MEASURE").expect("PORTCOVE_MANIFEST_MEASURE");
    let documents: Vec<(String, Value)> = paths
        .split(',')
        .map(|path| {
            let text = std::fs::read(path).expect("readable document");
            (
                path.to_owned(),
                serde_json::from_slice(&text).expect("JSON document"),
            )
        })
        .collect();
    let encode_document = |document: &Value, prior: Option<&Manifest>| {
        let listings = document["directory"]["listings"].as_array().unwrap();
        let withdrawn: Vec<String> = document["withdrawn_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_owned())
            .collect();
        encode_manifest(
            &ManifestInput {
                listing_revision: document["revision"].as_u64().unwrap(),
                listing_format: u32::try_from(
                    document["directory"]["format_version"].as_u64().unwrap(),
                )
                .unwrap(),
                issued_at: 0,
                withdrawn_ids: &withdrawn,
                listings,
            },
            prior,
        )
        .unwrap()
    };
    let mut prior = encode_document(&documents[0].1, None);
    report_set(&documents[0].0, &prior);
    for (path, document) in &documents[1..] {
        let next = encode_document(document, Some(&prior.manifest));
        assert_eq!(
            by_id(&decode_all(&next)),
            by_id(document["directory"]["listings"].as_array().unwrap())
        );
        report_set(path, &next);
        let changed = |stream: Stream| -> (usize, usize, usize, usize) {
            let old = chunk_digests(&prior.manifest, stream);
            let entries = &next.manifest.stream(stream).chunks;
            let rewritten: Vec<_> = entries
                .iter()
                .filter(|chunk| {
                    old.get(&(chunk.prefix.clone(), chunk.depth)) != Some(&chunk.sha256)
                })
                .collect();
            (
                rewritten.len(),
                entries.len(),
                rewritten.iter().map(|chunk| chunk.length).sum(),
                entries.iter().map(|chunk| chunk.length).sum(),
            )
        };
        let old_rows = by_id(prior_rows(&documents, path));
        let new_rows = by_id(document["directory"]["listings"].as_array().unwrap());
        let mut descriptive_changes = 0;
        let mut observation_changes = 0;
        for (id, row) in &new_rows {
            let old = old_rows.get(id);
            let strip = |row: &Value| {
                let mut row = row.clone();
                row.as_object_mut().unwrap().remove("upstream_observation");
                row
            };
            let facts = |row: Option<&Value>| {
                row.and_then(|row| row.get("upstream_observation"))
                    .map(|observation| {
                        let mut observation = observation.clone();
                        for field in OBSERVATION_TIMESTAMPS {
                            observation.as_object_mut().unwrap().remove(field);
                        }
                        observation
                    })
            };
            descriptive_changes += usize::from(old.map(strip) != Some(strip(row)));
            observation_changes += usize::from(facts(old) != facts(Some(row)));
        }
        let freshness = next.manifest.freshness.length;
        let freshness_rewritten = next.manifest.freshness.sha256 != prior.manifest.freshness.sha256;
        let (d, dn, db, dt) = changed(Stream::Descriptive);
        let (o, on, ob, ot) = changed(Stream::Observations);
        let rewritten = db + ob + if freshness_rewritten { freshness } else { 0 };
        let set = dt + ot + freshness;
        // 3.4's model: k changes placed uniformly over n chunks touch
        // n·(1 − (1 − 1/n)^k) chunks.
        let model = |k: usize, n: usize| n as f64 * (1.0 - (1.0 - 1.0 / n as f64).powi(k as i32));
        println!(
            "{path}: descriptive {descriptive_changes} changed rows -> {d} of {dn} chunks ({db} B, model {:.1}); \
             observations {observation_changes} changed rows -> {o} of {on} chunks ({ob} B, model {:.1}); \
             freshness {freshness} B rewritten {freshness_rewritten}; total {rewritten} of {set} B = {:.2}%",
            model(descriptive_changes, dn),
            model(observation_changes, on),
            100.0 * rewritten as f64 / set as f64,
        );
        prior = next;
    }
}

fn prior_rows<'a>(documents: &'a [(String, Value)], path: &str) -> &'a [Value] {
    let index = documents
        .iter()
        .position(|(candidate, _)| candidate == path)
        .unwrap();
    documents[index - 1].1["directory"]["listings"]
        .as_array()
        .unwrap()
}

fn report_set(path: &str, encoded: &EncodedManifest) {
    let manifest = &encoded.manifest;
    let largest = manifest
        .streams
        .iter()
        .flat_map(|stream| &stream.chunks)
        .map(|chunk| chunk.decoded_length)
        .max()
        .unwrap_or(0);
    println!(
        "{path}: rows {} observed {} chunks {} + {} set {} B stored, {} B decoded, largest chunk {largest} B, manifest {} B",
        manifest.streams[0].records,
        manifest.streams[1].records,
        manifest.streams[0].chunks.len(),
        manifest.streams[1].chunks.len(),
        manifest.aggregate.stored_length,
        manifest.aggregate.decoded_length,
        encoded.bytes.len(),
    );
}

#[test]
fn oversized_lengths_are_typed_refusals_never_overflow() {
    let encoded = fixture();
    for edit in [
        |manifest: &mut Manifest| manifest.freshness.length = usize::MAX,
        |manifest: &mut Manifest| manifest.freshness.decoded_length = usize::MAX,
        |manifest: &mut Manifest| manifest.streams[0].chunks[0].length = usize::MAX,
        |manifest: &mut Manifest| manifest.streams[0].chunks[0].decoded_length = usize::MAX,
        |manifest: &mut Manifest| manifest.streams[1].chunks[0].records = usize::MAX,
    ] {
        let bytes = edited(&encoded.manifest, edit);
        assert!(matches!(
            decode_manifest(&bytes),
            Err(ManifestError::Invalid(_) | ManifestError::UpdateRequired(_))
        ));
    }
}

#[test]
fn a_withdrawn_id_that_is_also_listed_is_refused() {
    let listings = catalog(3, 10);
    let listed = listings[0]["id"].as_str().unwrap().to_owned();
    let refused = encode_manifest(
        &ManifestInput {
            listing_revision: 1,
            listing_format: 15,
            issued_at: 1,
            withdrawn_ids: &[listed],
            listings: &listings,
        },
        None,
    );
    assert!(matches!(refused, Err(EncodeError::InvalidInput(_))));
}

/// The manifest states its records' listing format; zero is refused. Core
/// refuses a format above its own maximum as `update_required`.
#[test]
fn the_listing_format_is_stated_and_positive() {
    let encoded = fixture();
    assert_eq!(decode_manifest(&encoded.bytes).unwrap().listing_format, 15);
    let zero = edited(&encoded.manifest, |manifest| manifest.listing_format = 0);
    assert_eq!(
        decode_manifest(&zero),
        Err(ManifestError::Invalid(
            "the listing format must be positive"
        ))
    );
}
