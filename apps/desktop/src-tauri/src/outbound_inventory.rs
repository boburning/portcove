//! Keeps `docs/NETWORK-REQUESTS.md` true as the application changes. These
//! checks only read repository files. They find new network paths for review;
//! they are not proof that no telemetry exists.

use std::path::{Path, PathBuf};

/// Code that starts an outbound HTTP or socket client.
const NETWORK_CLIENT_MARKERS: [&str; 12] = [
    "reqwest::Client::builder",
    "reqwest::Client::new",
    "reqwest::blocking::Client::builder",
    "reqwest::blocking::Client::new",
    "reqwest::get(",
    "reqwest::blocking::get(",
    "ClientBuilder::new(",
    "ureq::",
    "hyper::client",
    "TcpStream::connect",
    "UdpSocket::bind",
    "updater_builder(",
];

/// Code that hands a URL to the system browser or another program.
const HANDOFF_MARKERS: [&str; 1] = ["open_host_target("];

/// HTTP client crates; a shipped crate that depends on one is a network owner.
const HTTP_CLIENT_CRATES: [&str; 8] = [
    "reqwest",
    "ureq",
    "hyper",
    "isahc",
    "surf",
    "attohttpc",
    "curl",
    "minreq",
];

/// Shipped crates whose manifests may name an HTTP client crate.
const NETWORK_OWNING_MANIFESTS: [&str; 1] = ["crates/portcove-core/Cargo.toml"];

/// Package-name fragments of analytics, telemetry, crash-report and
/// remote-logging libraries. A match needs review and an inventory entry; an
/// empty match is not proof of absence.
const REPORTING_PACKAGE_MARKERS: [&str; 22] = [
    "sentry",
    "opentelemetry",
    "otlp",
    "datadog",
    "newrelic",
    "bugsnag",
    "rollbar",
    "honeybadger",
    "segment-analytics",
    "mixpanel",
    "posthog",
    "amplitude",
    "appcenter",
    "app-insights",
    "applicationinsights",
    "google-analytics",
    "firebase",
    "crashpad",
    "breakpad",
    "minidump",
    "logrocket",
    "telemetry",
];

/// Shipped Rust sources: every crate except maintainer-only tooling, plus the
/// Desktop adapter. Test-only files are excluded.
const SHIPPED_SOURCE_ROOTS: [&str; 5] = [
    "crates/portcove-core/src",
    "crates/portcove-cli/src",
    "crates/portcove-diagnostics/src",
    "crates/portcove-listing-carrier/src",
    "apps/desktop/src-tauri/src",
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn rust_sources(root: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if path.is_dir() {
            if name != "tests" {
                rust_sources(&path, found);
            }
        } else if name.ends_with(".rs")
            && !name.ends_with("_tests.rs")
            && name != "tests.rs"
            && name != "test_http.rs"
            && name != "outbound_inventory.rs"
        {
            found.push(path);
        }
    }
}

/// Production text only: everything before the first `#[cfg(test)]` module.
fn production_text(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    match text.find("#[cfg(test)]\nmod tests") {
        Some(end) => text[..end].to_owned(),
        None => text,
    }
}

fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Files that contain any marker and are not cited by their repository path
/// or their path below `src/` in the inventory.
fn uncited(markers: &[&str], inventory: &str) -> Vec<String> {
    let root = repository();
    let mut sources = Vec::new();
    for source in SHIPPED_SOURCE_ROOTS {
        rust_sources(&root.join(source), &mut sources);
    }
    let mut missing = sources
        .iter()
        .filter(|path| {
            let text = production_text(path);
            markers.iter().any(|marker| text.contains(marker))
        })
        .map(|path| relative(path, &root))
        .filter(|path| {
            let short = path
                .split_once("/src/")
                .map_or(path.as_str(), |(_, rest)| rest);
            let file = path.rsplit('/').next().unwrap_or(path);
            !(inventory.contains(path.as_str())
                || inventory.contains(&format!("`{short}`"))
                || inventory.contains(&format!("`{file}`")))
        })
        .collect::<Vec<_>>();
    missing.sort();
    missing
}

fn reporting_package(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    REPORTING_PACKAGE_MARKERS
        .into_iter()
        .find(|marker| name.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory() -> String {
        std::fs::read_to_string(repository().join("docs/NETWORK-REQUESTS.md")).unwrap()
    }

    #[test]
    fn every_shipped_network_client_is_in_the_outbound_inventory() {
        let missing = uncited(&NETWORK_CLIENT_MARKERS, &inventory());
        assert!(
            missing.is_empty(),
            "classify these network clients in docs/NETWORK-REQUESTS.md: {missing:?}"
        );
    }

    #[test]
    fn every_browser_handoff_is_in_the_outbound_inventory() {
        let missing = uncited(&HANDOFF_MARKERS, &inventory());
        assert!(
            missing.is_empty(),
            "classify these browser handoffs in docs/NETWORK-REQUESTS.md: {missing:?}"
        );
    }

    #[test]
    fn only_reviewed_shipped_crates_depend_on_an_http_client() {
        let root = repository();
        let mut owners = Vec::new();
        for manifest in SHIPPED_SOURCE_ROOTS
            .iter()
            .map(|source| source.trim_end_matches("/src").to_owned() + "/Cargo.toml")
        {
            let text = std::fs::read_to_string(root.join(&manifest)).unwrap();
            // Only build and runtime dependencies are shipped.
            let shipped = text
                .split("\n[")
                .filter(|section| !section.starts_with("dev-dependencies"))
                .collect::<Vec<_>>()
                .join("\n[");
            if shipped.lines().any(|line| {
                let name = line.split(['=', ' ', '.']).next().unwrap_or_default();
                HTTP_CLIENT_CRATES.contains(&name)
            }) {
                owners.push(manifest);
            }
        }
        assert_eq!(owners, NETWORK_OWNING_MANIFESTS);
    }

    #[test]
    fn the_lockfile_has_no_analytics_telemetry_or_crash_reporting_package() {
        let lock = std::fs::read_to_string(repository().join("Cargo.lock")).unwrap();
        let flagged = lock
            .lines()
            .filter_map(|line| line.strip_prefix("name = \""))
            .map(|name| name.trim_end_matches('"'))
            .filter(|name| reporting_package(name).is_some())
            .collect::<Vec<_>>();
        assert!(
            flagged.is_empty(),
            "review these packages and classify them in docs/NETWORK-REQUESTS.md: {flagged:?}"
        );
    }

    #[test]
    fn reporting_markers_find_known_libraries_and_not_ordinary_ones() {
        for name in [
            "sentry",
            "sentry-core",
            "opentelemetry-otlp",
            "tracing-opentelemetry",
            "minidump-writer",
        ] {
            assert!(reporting_package(name).is_some(), "{name}");
        }
        for name in ["tracing", "tracing-subscriber", "reqwest", "serde", "image"] {
            assert!(reporting_package(name).is_none(), "{name}");
        }
    }

    #[test]
    fn the_webview_has_no_remote_resource_permission() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = config["app"]["security"]["csp"].as_str().unwrap();
        let local = ["http://ipc.localhost", "http://asset.localhost"];
        let remote = csp
            .split(';')
            .flat_map(str::split_whitespace)
            .filter(|source| {
                (source.starts_with("http:")
                    || source.starts_with("https:")
                    || source.starts_with("ws"))
                    && !local.contains(source)
                    || *source == "*"
            })
            .collect::<Vec<_>>();
        assert!(
            remote.is_empty(),
            "the CSP grants remote origins {remote:?}; fetch them natively instead"
        );
    }

    #[test]
    fn the_inventory_marks_detection_as_review_aid_not_proof() {
        let text = inventory();
        assert!(text.contains("do not prove the absence of telemetry"));
    }
}
