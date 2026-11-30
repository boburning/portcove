//! T-ADD (#9659): a `portcove` binary built once receives listing additions
//! published after it was built, first through the compact carrier and then
//! through the chunked manifest, fetching only the objects it lacks.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use portcove_core::qualification_listing::{ListingRepository, ROOT_VARIABLE, row};

use super::{cli_binary, json_stdout};

/// Serves a directory at a loopback HTTP origin and records each request path.
struct Origin {
    origin: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Origin {
    fn serve(directory: PathBuf) -> Self {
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
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
                recorded.lock().unwrap().push(path.clone());
                let file = directory.join(path.trim_start_matches('/'));
                let response = match file
                    .canonicalize()
                    .ok()
                    .filter(|file| file.starts_with(directory.canonicalize().unwrap()))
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

    /// Object requests since the last call.
    fn take_object_requests(&self) -> usize {
        let mut requests = self.requests.lock().unwrap();
        let count = requests
            .iter()
            .filter(|path| path.starts_with("/objects/sha256/"))
            .count();
        requests.clear();
        count
    }
}

fn refresh(library: &Path, root: &Path, origin: &Origin) -> serde_json::Value {
    let output = Command::new(cli_binary())
        .env(ROOT_VARIABLE, root)
        .arg("--library")
        .arg(library)
        .args([
            "--json",
            "catalog",
            "listing-refresh",
            "--metadata-base-url",
            &format!("{}/metadata/", origin.origin),
            "--targets-base-url",
            &format!("{}/targets/", origin.origin),
        ])
        .output()
        .unwrap();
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

    // Compact: the first publication, then a later addition.
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["revision"], 1);
    assert_eq!(status["listing_count"], 2);
    runtime
        .block_on(repository.publish_compact(2, &rows(3)))
        .unwrap();
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["revision"], 2);
    assert_eq!(status["listing_count"], 3);
    assert_eq!(origin.take_object_requests(), 0);

    // The manifest: every object once, then only what a later addition changed.
    let first = runtime
        .block_on(repository.publish_manifest(3, &rows(3)))
        .unwrap();
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["revision"], 3);
    assert_eq!(status["listing_manifest"]["selected"], true);
    assert_eq!(origin.take_object_requests(), first.objects);
    let next = runtime
        .block_on(repository.publish_manifest(4, &rows(4)))
        .unwrap();
    assert!(
        next.new_objects > 0 && next.new_objects < next.objects,
        "{next:?}"
    );
    let status = refresh(&library, &root, &origin);
    assert_eq!(status["revision"], 4);
    assert_eq!(status["listing_count"], 4);
    assert_eq!(origin.take_object_requests(), next.new_objects);
}
