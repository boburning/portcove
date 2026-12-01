//! Keyless encoding of a signed compact listing into a chunked listing manifest
//! and its digest-named objects (design 3.7, "Prepare"). The output is a
//! proposal: it is signed only through the normal publication path, and the
//! signer and Core inspection check it again.
use super::*;
use portcove_listing_carrier::manifest::{
    EncodedManifest, MANIFEST_TARGET, Manifest, ManifestInput, Stream, assemble_listings,
    decode_chunk, decode_freshness, decode_manifest, encode_manifest, object_path,
};
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    schema_version: u32,
    /// The compact listing carrier whose directory the manifest carries.
    compact: String,
    /// The manifest revision; above the compact revision (design 3.2).
    revision: u64,
    issued_at: u64,
    /// The prior signed manifest, whose layout is kept and only split.
    prior_manifest: Option<String>,
    /// A directory that must not exist yet.
    output: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompactDocument {
    listing_delivery_schema: u32,
    revision: u64,
    withdrawn_ids: Vec<String>,
    directory: CompactDirectory,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompactDirectory {
    format_version: u32,
    listings: Vec<Value>,
}

#[derive(Debug, Serialize)]
pub struct ListingManifestEncoding {
    pub schema_version: u32,
    pub operation: &'static str,
    pub target: &'static str,
    pub revision: u64,
    pub compact_revision: u64,
    pub sha256: String,
    pub bytes: usize,
    pub objects: usize,
    pub stored_bytes: u64,
    /// Objects not named by the prior manifest.
    pub new_objects: usize,
    pub authority: &'static str,
}

/// Decode every object a manifest names and reassemble its listing rows,
/// checking each object's identity on the way.
fn assembled(encoded: &EncodedManifest) -> Result<(Manifest, Vec<Value>)> {
    let manifest = decode_manifest(&encoded.bytes)
        .map_err(|error| TufRepositoryError::Invalid(error.to_string()))?;
    let object = |digest: &str| {
        encoded
            .objects
            .get(digest)
            .ok_or_else(|| TufRepositoryError::Invalid("manifest object absent".into()))
    };
    let mut streams = Vec::new();
    for stream in Stream::ALL {
        let mut records = Vec::new();
        for chunk in &manifest.stream(stream).chunks {
            records.extend(
                decode_chunk(stream, chunk, object(&chunk.sha256)?)
                    .map_err(|error| TufRepositoryError::Invalid(error.to_string()))?,
            );
        }
        streams.push(records);
    }
    let freshness = decode_freshness(&manifest.freshness, object(&manifest.freshness.sha256)?)
        .map_err(|error| TufRepositoryError::Invalid(error.to_string()))?;
    let observations = streams.pop().unwrap_or_default();
    let descriptive = streams.pop().unwrap_or_default();
    let rows = assemble_listings(descriptive, observations, freshness)
        .map_err(|error| TufRepositoryError::Invalid(error.to_string()))?;
    Ok((manifest, rows))
}

/// Encode the compact directory and prove the result reassembles to exactly
/// that directory before anything is written.
pub(super) fn encode_from_compact(
    compact_wire: &[u8],
    revision: u64,
    issued_at: u64,
    prior: Option<&[u8]>,
) -> Result<(EncodedManifest, u64)> {
    let (decoded, _) = portcove_listing_carrier::decode(compact_wire)
        .map_err(|error| TufRepositoryError::Invalid(error.to_string()))?;
    let document: CompactDocument = serde_json::from_slice(&decoded)?;
    if document.listing_delivery_schema != 1 {
        return invalid("compact listing schema differs");
    }
    if revision <= document.revision || revision > 9_007_199_254_740_991 {
        return invalid("manifest revision must be above the compact revision");
    }
    let prior = prior
        .map(|bytes| {
            decode_manifest(bytes).map_err(|error| TufRepositoryError::Invalid(error.to_string()))
        })
        .transpose()?;
    if let Some(prior) = &prior {
        if revision <= prior.listing_revision {
            return invalid("manifest revision must rise above the prior manifest");
        }
        let kept: BTreeSet<&str> = document.withdrawn_ids.iter().map(String::as_str).collect();
        if !prior
            .withdrawn_ids
            .iter()
            .all(|id| kept.contains(id.as_str()))
        {
            return invalid("compact withdrawals omit a prior manifest withdrawal");
        }
    }
    let encoded = encode_manifest(
        &ManifestInput {
            listing_revision: revision,
            listing_format: document.directory.format_version,
            issued_at,
            withdrawn_ids: &document.withdrawn_ids,
            listings: &document.directory.listings,
        },
        prior.as_ref(),
    )
    .map_err(|error| TufRepositoryError::Invalid(error.to_string()))?;
    let (manifest, rows) = assembled(&encoded)?;
    let by_id = |rows: &[Value]| -> Result<BTreeMap<String, Value>> {
        let mut map = BTreeMap::new();
        for row in rows {
            let id = row["id"]
                .as_str()
                .ok_or_else(|| TufRepositoryError::Invalid("listing row has no ID".into()))?;
            if map.insert(id.to_owned(), row.clone()).is_some() {
                return invalid("listing ID repeats");
            }
        }
        Ok(map)
    };
    let mut withdrawn = document.withdrawn_ids.clone();
    withdrawn.sort();
    if by_id(&rows)? != by_id(&document.directory.listings)?
        || manifest.withdrawn_ids != withdrawn
        || manifest.listing_format != document.directory.format_version
    {
        return invalid("manifest does not reassemble to the compact directory");
    }
    Ok((encoded, document.revision))
}

pub fn encode_listing_manifest(path: &Path) -> Result<ListingManifestEncoding> {
    let config: Config = io::parse(path, CONFIG_MAX)?;
    if config.schema_version != 1 {
        return invalid("listing manifest encoding schema differs");
    }
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let compact = io::read(
        &io::resolve(base, &config.compact)?,
        portcove_listing_carrier::MAX_BYTES as u64,
    )?;
    let prior = config
        .prior_manifest
        .as_deref()
        .map(|value| {
            io::read(
                &io::resolve(base, value)?,
                portcove_listing_carrier::manifest::MAX_MANIFEST_BYTES as u64,
            )
        })
        .transpose()?;
    let prior_objects: BTreeSet<String> = match &prior {
        Some(bytes) => decode_manifest(bytes)
            .map_err(|error| TufRepositoryError::Invalid(error.to_string()))?
            .object_digests()
            .map(str::to_owned)
            .collect(),
        None => BTreeSet::new(),
    };
    let (encoded, compact_revision) = encode_from_compact(
        &compact,
        config.revision,
        config.issued_at,
        prior.as_deref(),
    )?;
    let output = io::resolve(base, &config.output)?;
    io::ancestry(output.parent().unwrap_or(base))?;
    // A fresh directory: a stale object can never be published by accident.
    fs::create_dir(&output)?;
    io::create_synced(&output.join("catalog.manifest.json"), &encoded.bytes)?;
    let mut stored_bytes = 0u64;
    for (digest, bytes) in &encoded.objects {
        let relative = object_path(digest)
            .ok_or_else(|| TufRepositoryError::Invalid("object digest invalid".into()))?;
        let file = output.join(&relative);
        fs::create_dir_all(file.parent().unwrap_or(&output))?;
        io::create_synced(&file, bytes)?;
        stored_bytes += bytes.len() as u64;
    }
    Ok(ListingManifestEncoding {
        schema_version: 1,
        operation: "encode-listing-manifest",
        target: MANIFEST_TARGET,
        revision: config.revision,
        compact_revision,
        sha256: sha(&encoded.bytes),
        bytes: encoded.bytes.len(),
        objects: encoded.objects.len(),
        stored_bytes,
        new_objects: encoded
            .objects
            .keys()
            .filter(|digest| !prior_objects.contains(*digest))
            .count(),
        authority: "none",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use flate2::write::GzEncoder;
    use serde_json::json;
    use std::io::Write as _;

    fn compact(revision: u64, withdrawn: &[&str], rows: Value) -> Vec<u8> {
        let decoded = serde_json::to_vec(&json!({
            "listing_delivery_schema":1,"revision":revision,"withdrawn_ids":withdrawn,
            "directory":{"format_version":15,"listings":rows}
        }))
        .unwrap();
        let mut gzip = GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(&decoded).unwrap();
        serde_json::to_vec(&json!({
            "carrier": portcove_listing_carrier::COMPACT_CARRIER,
            "decoded_bytes": decoded.len(),
            "decoded_sha256": sha(&decoded),
            "gzip_base64": STANDARD.encode(gzip.finish().unwrap()),
        }))
        .unwrap()
    }

    fn rows() -> Value {
        json!([{"id":"alpha","name":"Alpha"},{"id":"beta","name":"Beta"}])
    }

    fn refused<T>(result: Result<T>, message: &str) {
        let Err(error) = result else {
            panic!("expected a refusal: {message}")
        };
        let error = error.to_string();
        assert!(error.contains(message), "{error}");
    }

    #[test]
    fn a_manifest_reassembles_to_its_compact_directory_and_keeps_the_prior_layout() {
        let first = compact(4, &["gone"], rows());
        let (encoded, compact_revision) = encode_from_compact(&first, 5, 10, None).unwrap();
        assert_eq!(compact_revision, 4);
        let manifest = decode_manifest(&encoded.bytes).unwrap();
        assert_eq!(manifest.listing_revision, 5);
        assert_eq!(manifest.listing_format, 15);
        assert_eq!(manifest.withdrawn_ids, ["gone"]);
        assert_eq!(assembled(&encoded).unwrap().1.len(), 2);

        // A successor with one changed row keeps the prior layout: only the
        // changed chunk and the aggregate objects are new.
        let changed = json!([{"id":"alpha","name":"Alpha 2"},{"id":"beta","name":"Beta"}]);
        let (next, _) =
            encode_from_compact(&compact(6, &["gone"], changed), 7, 11, Some(&encoded.bytes))
                .unwrap();
        let next_manifest = decode_manifest(&next.bytes).unwrap();
        let layout = |manifest: &Manifest, stream| {
            manifest
                .stream(stream)
                .chunks
                .iter()
                .map(|chunk| (chunk.prefix.clone(), chunk.depth))
                .collect::<Vec<_>>()
        };
        for stream in Stream::ALL {
            assert_eq!(layout(&next_manifest, stream), layout(&manifest, stream));
        }
        let reused = next
            .objects
            .keys()
            .filter(|digest| encoded.objects.contains_key(*digest))
            .count();
        assert!(reused > 0 && reused < next.objects.len());
    }

    #[test]
    fn encoding_refuses_each_revision_and_withdrawal_violation() {
        let wire = compact(4, &["gone"], rows());
        refused(
            encode_from_compact(&wire, 4, 1, None),
            "above the compact revision",
        );
        let (prior, _) = encode_from_compact(&wire, 9, 1, None).unwrap();
        refused(
            encode_from_compact(&compact(6, &["gone"], rows()), 9, 1, Some(&prior.bytes)),
            "rise above the prior manifest",
        );
        refused(
            encode_from_compact(&compact(10, &[], rows()), 11, 1, Some(&prior.bytes)),
            "omit a prior manifest withdrawal",
        );
        let mut legacy_schema: Value =
            serde_json::from_slice(&portcove_listing_carrier::decode(&wire).unwrap().0).unwrap();
        legacy_schema["listing_delivery_schema"] = json!(2);
        let decoded = serde_json::to_vec(&legacy_schema).unwrap();
        let mut gzip = GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(&decoded).unwrap();
        let wire = serde_json::to_vec(&json!({
            "carrier": portcove_listing_carrier::COMPACT_CARRIER,
            "decoded_bytes": decoded.len(),
            "decoded_sha256": sha(&decoded),
            "gzip_base64": STANDARD.encode(gzip.finish().unwrap()),
        }))
        .unwrap();
        refused(encode_from_compact(&wire, 5, 1, None), "schema differs");
    }

    #[test]
    fn the_command_writes_a_fresh_tree_of_digest_named_objects() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("compact.json"), compact(4, &[], rows())).unwrap();
        let config = root.path().join("config.json");
        fs::write(
            &config,
            serde_json::to_vec(&json!({
                "schema_version":1,"compact":"compact.json","revision":5,"issued_at":10,
                "prior_manifest":null,"output":"out"
            }))
            .unwrap(),
        )
        .unwrap();
        let report = encode_listing_manifest(&config).unwrap();
        assert_eq!((report.revision, report.compact_revision), (5, 4));
        assert_eq!(report.new_objects, report.objects);
        let bytes = fs::read(root.path().join("out/catalog.manifest.json")).unwrap();
        assert_eq!(report.sha256, sha(&bytes));
        let manifest = decode_manifest(&bytes).unwrap();
        let mut stored = 0;
        for digest in manifest.object_digests() {
            let object =
                fs::read(root.path().join("out").join(object_path(digest).unwrap())).unwrap();
            assert_eq!(sha(&object), digest);
            stored += object.len() as u64;
        }
        assert_eq!(stored, report.stored_bytes);
        // An existing output is never reused.
        assert!(encode_listing_manifest(&config).is_err());
    }
}
