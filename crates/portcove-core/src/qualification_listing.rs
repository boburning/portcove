//! A signed listing repository for the frozen-binary T-ADD harness (#9659).
//!
//! Qualification builds only. A built `portcove` binary reads this repository
//! over a loopback HTTP origin when [`ROOT_VARIABLE`] names its trusted root;
//! TUF signatures, delegations, digests and floors still authenticate every
//! byte. Only `qualification-fixtures` builds contain this module or either
//! hook. Release builds compile the CLI and Desktop without that feature
//! (`cargo build --release -p portcove-cli`, Tauri's Desktop build).

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::definition_repository::fixture::{Key, RepositoryFixture, later};
use crate::{Library, PortcoveError, Result};
use portcove_listing_carrier::manifest::{self as carrier, EncodedManifest, ManifestInput};

/// Names the trusted root file a qualification build accepts in place of the
/// compiled definition root. While it is set, a repository source may also be
/// a canonical literal loopback HTTP origin.
pub const ROOT_VARIABLE: &str = "PORTCOVE_QUALIFICATION_DEFINITION_ROOT";

/// The listing directory format of [`row`].
pub const LISTING_FORMAT: u32 = 4;

/// A descriptive row with no executable authority.
pub fn row(id: &str, name: &str) -> Value {
    json!({
        "id": id,
        "name": name,
        "summary": "Descriptive frozen-binary fixture; no executable authority.",
        "project_url": "https://example.invalid/project",
        "availability": "source-only"
    })
}

/// What one manifest publication served.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestPublication {
    /// Every object the manifest names.
    pub objects: usize,
    /// Served paths, relative to the origin, of the objects the previous
    /// manifest publication did not name: `objects/sha256/<digest>.jsonl.gz`.
    pub new_objects: BTreeSet<String>,
}

/// A served repository: `metadata/`, `targets/` and `objects/sha256/` under
/// [`ListingRepository::directory`].
pub struct ListingRepository {
    fixture: RepositoryFixture,
    key: Key,
    version: u64,
    prior: Option<EncodedManifest>,
}

impl ListingRepository {
    pub fn new() -> Self {
        let mut fixture = RepositoryFixture::new();
        fixture.separated_roles = Some([
            Key::new(fixture._directory.path()),
            Key::new(fixture._directory.path()),
            Key::new(fixture._directory.path()),
        ]);
        let key = Key::new(fixture._directory.path());
        Self {
            fixture,
            key,
            version: 0,
            prior: None,
        }
    }

    /// The directory to serve at the origin's root.
    pub fn directory(&self) -> &Path {
        self.fixture._directory.path()
    }

    /// The trusted root, written by the first publication.
    pub fn root_path(&self) -> &Path {
        &self.fixture.root_path
    }

    /// Install this repository's root as the library's fixed authority, as
    /// `catalog definition-authority --apply` does for the compiled root.
    pub fn provision(&self, library: &Library) -> Result<()> {
        let root = std::fs::read(self.root_path())?;
        let review = crate::definition_repository::publisher_policy::provisioning::review_fixture(
            library, &root,
        )?;
        crate::definition_repository::publisher_policy::provisioning::apply_fixture(
            library,
            &root,
            &review.expected_plan,
        )?;
        Ok(())
    }

    /// Publish a compact carrier at `revision`, and no manifest.
    pub async fn publish_compact(&mut self, revision: u64, listings: &[Value]) -> Result<()> {
        let document = json!({"listing_delivery_schema":1,"revision":revision,"withdrawn_ids":[],
            "directory":{"format_version":LISTING_FORMAT,"listings":listings}});
        let carrier = compact_carrier(&document)?;
        self.publish(vec![(
            portcove_listing_carrier::COMPACT_TARGET.into(),
            carrier,
        )])
        .await;
        Ok(())
    }

    /// Publish a manifest at `revision`, laid out after the previous manifest
    /// publication so unchanged objects keep their digests.
    pub async fn publish_manifest(
        &mut self,
        revision: u64,
        listings: &[Value],
    ) -> Result<ManifestPublication> {
        let encoded = carrier::encode_manifest(
            &ManifestInput {
                listing_revision: revision,
                listing_format: LISTING_FORMAT,
                issued_at: 1,
                withdrawn_ids: &[],
                listings,
            },
            self.prior.as_ref().map(|prior| &prior.manifest),
        )
        .map_err(|error| PortcoveError::usage(error.to_string()))?;
        let objects = self.directory().join("objects/sha256");
        std::fs::create_dir_all(&objects)?;
        for (sha256, bytes) in &encoded.objects {
            std::fs::write(
                objects.join(format!("{sha256}{}", carrier::OBJECT_SUFFIX)),
                bytes,
            )?;
        }
        let publication = ManifestPublication {
            objects: encoded.objects.len(),
            new_objects: encoded
                .objects
                .keys()
                .filter(|sha256| {
                    self.prior
                        .as_ref()
                        .is_none_or(|prior| !prior.objects.contains_key(*sha256))
                })
                .map(|sha256| format!("objects/sha256/{sha256}{}", carrier::OBJECT_SUFFIX))
                .collect(),
        };
        self.publish(vec![(
            carrier::MANIFEST_TARGET.into(),
            encoded.bytes.clone(),
        )])
        .await;
        self.prior = Some(encoded);
        Ok(publication)
    }

    /// Publish targets produced elsewhere, such as the release-tools encoder's
    /// manifest for a live compact body (the activation rehearsal), and serve
    /// every object file in `objects` (`<digest>.jsonl.gz`).
    pub async fn publish_prebuilt(
        &mut self,
        targets: Vec<(String, Vec<u8>)>,
        objects: Option<&Path>,
    ) -> Result<()> {
        if let Some(source) = objects {
            let served = self.directory().join("objects/sha256");
            std::fs::create_dir_all(&served)?;
            for entry in std::fs::read_dir(source)? {
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_str().ok_or_else(|| {
                    PortcoveError::usage("a prebuilt listing object name is not UTF-8")
                })?;
                let digest = name
                    .strip_suffix(carrier::OBJECT_SUFFIX)
                    .unwrap_or_default();
                if carrier::object_path(digest).is_none() {
                    return Err(PortcoveError::usage(
                        "a prebuilt listing object is not named by its digest",
                    ));
                }
                std::fs::copy(entry.path(), served.join(name))?;
            }
        }
        self.publish(targets).await;
        Ok(())
    }

    async fn publish(&mut self, targets: Vec<(String, Vec<u8>)>) {
        self.version += 1;
        self.fixture
            .publish_with_policy(
                &targets,
                true,
                &crate::definition_repository::DEFINITION_ROLE_PATHS,
                later(),
                Some((&self.key, self.version)),
            )
            .await;
    }
}

impl Default for ListingRepository {
    fn default() -> Self {
        Self::new()
    }
}

fn compact_carrier(document: &Value) -> Result<Vec<u8>> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write as _;

    let bytes = serde_json::to_vec(document)?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&bytes)?;
    Ok(serde_json::to_vec(&json!({
        "carrier": portcove_listing_carrier::COMPACT_CARRIER,
        "decoded_bytes": bytes.len(),
        "decoded_sha256": hex::encode(Sha256::digest(&bytes)),
        "gzip_base64": STANDARD.encode(encoder.finish()?),
    }))?)
}

/// A fixture root is a signed TUF root document; this bounds its read.
const MAX_FIXTURE_ROOT_BYTES: u64 = 1024 * 1024;

/// The fixture root when [`ROOT_VARIABLE`] names one: read once, kept for
/// the process, as the compiled root is. A named root that cannot be read is
/// an error, never a silent fallback to the compiled root.
pub(crate) fn fixture_root() -> Result<Option<&'static [u8]>> {
    static ROOT: std::sync::OnceLock<std::result::Result<Option<Vec<u8>>, String>> =
        std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let Some(path) = std::env::var_os(ROOT_VARIABLE) else {
            return Ok(None);
        };
        let read = || -> std::io::Result<Vec<u8>> {
            use std::io::Read as _;
            let mut bytes = Vec::new();
            std::fs::File::open(&path)?
                .take(MAX_FIXTURE_ROOT_BYTES + 1)
                .read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        match read() {
            Ok(bytes) if bytes.len() as u64 <= MAX_FIXTURE_ROOT_BYTES => Ok(Some(bytes)),
            Ok(_) => Err(format!("{ROOT_VARIABLE} names a root over its byte bound")),
            Err(error) => Err(format!("{ROOT_VARIABLE} names an unreadable root: {error}")),
        }
    })
    .as_ref()
    .map(Option::as_deref)
    .map_err(|message| PortcoveError::usage(message.clone()))
}

/// Whether `url` is a canonical literal loopback HTTP base this fixture mode
/// accepts in place of HTTPS.
pub(crate) fn loopback_http(url: &reqwest::Url) -> bool {
    matches!(fixture_root(), Ok(Some(_)))
        && url.scheme() == "http"
        && url.port().is_some_and(|port| port != 0)
        && url.host_str().is_some_and(|host| {
            host.trim_start_matches('[')
                .trim_end_matches(']')
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback())
        })
}
