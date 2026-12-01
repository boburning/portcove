//! T-ADD (#9659): a `portcove` binary built once receives listing additions
//! published after it was built, first through the compact carrier and then
//! through the chunked manifest, fetching only the objects it lacks.

use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use portcove_core::qualification_listing::{ListingRepository, ROOT_VARIABLE, row};

use super::{json_stdout, portcove_with};

/// Serves the published `metadata/`, `targets/` and `objects/` of a fixture
/// directory at a loopback HTTP origin and records each request path.
struct Origin {
    origin: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Origin {
    fn serve(directory: PathBuf) -> Self {
        let directory = directory.canonicalize().unwrap();
        let published = ["metadata", "targets", "objects"].map(|name| directory.join(name));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                // Drain the request headers.
                let mut header = String::new();
                while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
                    header.clear();
                }
                // Request paths are recorded relative to the origin.
                let path = line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .trim_start_matches('/')
                    .to_owned();
                recorded.lock().unwrap().push(path.clone());
                let file = directory.join(&path);
                let response = match file
                    .canonicalize()
                    .ok()
                    .filter(|file| published.iter().any(|root| file.starts_with(root)))
                    .and_then(|file| std::fs::read(file).ok())
                {
                    Some(body) => {
                        let mut response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .into_bytes();
                        response.extend(body);
                        response
                    }
                    None => {
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_vec()
                    }
                };
                let _ = stream.write_all(&response);
            }
        });
        Self { origin, requests }
    }

    /// The object paths requested since the last call, each at most once.
    fn take_object_requests(&self) -> BTreeSet<String> {
        let mut requests = self.requests.lock().unwrap();
        let objects: Vec<String> = requests
            .drain(..)
            .filter(|path| path.starts_with("objects/sha256/"))
            .collect();
        let unique: BTreeSet<String> = objects.iter().cloned().collect();
        assert_eq!(unique.len(), objects.len(), "an object was fetched twice");
        unique
    }
}

fn refresh(library: &Path, root: &Path, origin: &Origin) -> serde_json::Value {
    let metadata = format!("{}/metadata/", origin.origin);
    let targets = format!("{}/targets/", origin.origin);
    let output = portcove_with(
        library,
        (ROOT_VARIABLE, root),
        &[
            "--json",
            "catalog",
            "listing-refresh",
            "--metadata-base-url",
            &metadata,
            "--targets-base-url",
            &targets,
        ],
    );
    assert!(output.status.success(), "{output:?}");
    json_stdout(&output)["data"].clone()
}

fn rows(count: usize) -> Vec<serde_json::Value> {
    (0..count)
        .map(|index| {
            row(
                &format!("frozen-port-{index:03}"),
                &format!("Frozen port {index}"),
            )
        })
        .collect()
}

#[test]
fn a_frozen_binary_receives_later_additions_through_compact_then_the_manifest() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let mut repository = ListingRepository::new();
    runtime
        .block_on(repository.publish_compact(1, &rows(2)))
        .unwrap();
    repository
        .provision(&portcove_core::Library::open(&library).unwrap())
        .unwrap();
    let root = repository.root_path().to_owned();
    let origin = Origin::serve(repository.directory().to_owned());

    // Compact: the first publication, then a later addition. No manifest is
    // selected and no object is fetched.
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["revision"], 1);
    assert_eq!(status["listing_count"], 2);
    assert_ne!(status["listing_manifest"]["selected"], true);
    runtime
        .block_on(repository.publish_compact(2, &rows(3)))
        .unwrap();
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["revision"], 2);
    assert_eq!(status["listing_count"], 3);
    assert_ne!(status["listing_manifest"]["selected"], true);
    assert!(origin.take_object_requests().is_empty());

    // The manifest: every object once, then exactly the objects a later
    // addition changed.
    let first = runtime
        .block_on(repository.publish_manifest(3, &rows(3)))
        .unwrap();
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["revision"], 3);
    assert_eq!(status["listing_manifest"]["selected"], true);
    assert_eq!(origin.take_object_requests(), first.new_objects);
    assert_eq!(first.new_objects.len(), first.objects);
    let next = runtime
        .block_on(repository.publish_manifest(4, &rows(4)))
        .unwrap();
    assert!(
        !next.new_objects.is_empty() && next.new_objects.len() < next.objects,
        "{next:?}"
    );
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["revision"], 4);
    assert_eq!(status["listing_count"], 4);
    assert_eq!(status["listing_manifest"]["selected"], true);
    assert_eq!(origin.take_object_requests(), next.new_objects);
}

/// The adopted listing directory, exported by the same reader.
fn export(library: &Path, root: &Path) -> serde_json::Value {
    let output = portcove_with(
        library,
        (ROOT_VARIABLE, root),
        &["--json", "catalog", "listings"],
    );
    assert!(output.status.success(), "{output:?}");
    json_stdout(&output)["data"].clone()
}

/// Activation rehearsal (#9700): a built reader adopts the live compact body,
/// then the manifest the release-tools encoder produced for it, and exports the
/// identical directory through both carriers, fetching every object once.
///
/// Inputs: `PORTCOVE_REHEARSAL_COMPACT`, a signed compact body copied from the
/// live publication, and `PORTCOVE_REHEARSAL_MANIFEST_DIR`, the output
/// directory of `portcove-release-tools encode-listing-manifest` for it.
#[test]
#[ignore = "explicit acceptance: listing manifest activation rehearsal over a live compact body; see docs/SIGNED-CATALOG.md"]
fn listing_manifest_activation_rehearsal_over_a_live_compact_body() {
    const COMPACT_TARGET: &str = "policy/official/catalog.listings.compact.json";
    const MANIFEST_TARGET: &str = "policy/official/catalog.manifest.json";
    let input = |name: &str| {
        PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name} is required")))
    };
    let compact = std::fs::read(input("PORTCOVE_REHEARSAL_COMPACT")).unwrap();
    let encoded = input("PORTCOVE_REHEARSAL_MANIFEST_DIR");
    let manifest = std::fs::read(encoded.join("catalog.manifest.json")).unwrap();
    let revision =
        serde_json::from_slice::<serde_json::Value>(&manifest).unwrap()["listing_revision"]
            .as_u64()
            .unwrap();
    let objects = encoded.join("catalog/objects/sha256");
    let expected: BTreeSet<String> = std::fs::read_dir(&objects)
        .unwrap()
        .map(|entry| {
            format!(
                "objects/sha256/{}",
                entry.unwrap().file_name().to_str().unwrap()
            )
        })
        .collect();

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let mut repository = ListingRepository::new();
    runtime
        .block_on(repository.publish_prebuilt(vec![(COMPACT_TARGET.into(), compact.clone())], None))
        .unwrap();
    repository
        .provision(&portcove_core::Library::open(&library).unwrap())
        .unwrap();
    let root = repository.root_path().to_owned();
    let origin = Origin::serve(repository.directory().to_owned());

    let status = refresh(&library, &root, &origin);
    assert_ne!(status["listing_manifest"]["selected"], true);
    let rows = status["listing_count"].as_u64().unwrap();
    assert!(rows > 0);
    let through_compact = export(&library, &root);
    // The export is the live directory, not a compiled-baseline fallback: it
    // carries the live listing format (the encoder's manifest states it) and
    // every adopted row.
    let live_format =
        serde_json::from_slice::<serde_json::Value>(&manifest).unwrap()["listing_format"].clone();
    assert_eq!(through_compact["format_version"], live_format);
    assert_eq!(
        through_compact["listings"].as_array().map(Vec::len),
        Some(rows as usize)
    );
    assert!(origin.take_object_requests().is_empty());

    runtime
        .block_on(repository.publish_prebuilt(
            vec![
                (COMPACT_TARGET.into(), compact),
                (MANIFEST_TARGET.into(), manifest),
            ],
            Some(&objects),
        ))
        .unwrap();
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["listing_manifest"]["selected"], true, "{status}");
    assert_eq!(status["revision"], revision);
    assert_eq!(status["listing_count"].as_u64(), Some(rows));
    assert_eq!(origin.take_object_requests(), expected);
    assert_eq!(export(&library, &root), through_compact);
    eprintln!(
        "rehearsal: {rows} rows adopted through compact and manifest revision {revision}, {} objects",
        expected.len()
    );
}
