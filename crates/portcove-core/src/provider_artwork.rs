//! Native retrieval and caching of mod-provider listing thumbnails.
//!
//! Provider artwork is descriptive only. The webview never loads it from the
//! provider: Core re-checks the URL against the image hosts the provider's own
//! adapter admits, fetches it with the credential-free artwork client (no
//! cookies, no API keys, no redirects, no Portcove-added query or headers),
//! decodes it under the shared image bounds and keeps a small PNG derivative on
//! this device. A cached thumbnail is served without network access, so a
//! player who turns artwork downloads off keeps the thumbnails already here.

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::{ArtworkThumbnail, Library, PortcoveError, PortcoveService, Result};

/// Display bounds of a mod catalog card; providers serve about 530 by 300.
const THUMBNAIL_WIDTH: u32 = 530;
const THUMBNAIL_HEIGHT: u32 = 300;
/// Thumbnails kept for revisits; the oldest are removed past either bound.
const PROVIDER_ARTWORK_CACHE_MAX_BYTES: u64 = 48 * 1024 * 1024;
const PROVIDER_ARTWORK_CACHE_MAX_ENTRIES: usize = 2048;
const MAX_ARTWORK_URL_BYTES: usize = 1024;
const CACHE_DIRECTORY: &str = "provider-artwork-v1";

/// Image hosts each provider adapter admits for listing artwork. Adding a
/// provider with artwork adds its own adapter constant here; a host is never
/// accepted for a provider that did not admit it.
pub(crate) fn artwork_hosts(provider: &str) -> &'static [&'static str] {
    match provider {
        crate::gamebanana::PROVIDER => &[crate::gamebanana::ARTWORK_HOST],
        crate::thunderstore::PROVIDER => &[crate::thunderstore::ARTWORK_HOST],
        crate::jakmods::ARTWORK_PROVIDER => crate::jakmods::ARTWORK_HOSTS,
        _ => &[],
    }
}

/// The exact image request: HTTPS on the default port to a host the provider
/// admits, without credentials or a fragment.
pub(crate) fn artwork_fetch_url(provider: &str, value: &str) -> Result<reqwest::Url> {
    let refused = || PortcoveError::usage("this mod image is not from its provider's image host");
    if value.len() > MAX_ARTWORK_URL_BYTES || value.chars().any(char::is_control) {
        return Err(refused());
    }
    let url = reqwest::Url::parse(value).map_err(|_| refused())?;
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https"
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !artwork_hosts(provider).contains(&host)
    {
        return Err(refused());
    }
    Ok(url)
}

fn cache_root(library: &Library) -> Result<PathBuf> {
    let root = library.downloads_dir().join(CACHE_DIRECTORY);
    crate::path::refuse_symlink_ancestors(&root)?;
    Ok(root)
}

fn cache_key(provider: &str, url: &reqwest::Url) -> String {
    crate::signed_catalog::digest(format!("{provider}\n{url}").as_bytes())
}

impl PortcoveService {
    /// A provider listing thumbnail from this device's cache, downloading it
    /// first when artwork downloads are allowed for this read.
    pub fn provider_artwork_thumbnail(
        &self,
        provider: &str,
        url: &str,
    ) -> Result<ArtworkThumbnail> {
        let url = artwork_fetch_url(provider, url)?;
        thumbnail_with_fetch(
            self.library(),
            provider,
            &url,
            self.remote_artwork.allow_download,
            || fetch_original(&url),
        )
    }
}

fn thumbnail_with_fetch(
    library: &Library,
    provider: &str,
    url: &reqwest::Url,
    allow_download: bool,
    fetch: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<ArtworkThumbnail> {
    let key = cache_key(provider, url);
    let root = cache_root(library)?;
    let path = root.join(format!("{key}.png"));
    let result = |png| ArtworkThumbnail {
        asset_sha256: key.clone(),
        choice_revision: 0,
        png,
    };
    {
        let _permit = crate::artwork::admit_cached_image_work()?;
        if let Ok(png) =
            crate::path::read_bounded_regular(&path, crate::artwork_image::MAX_THUMBNAIL_BYTES)
            && crate::artwork_image::decode_with_thumbnail_bounds(
                &png,
                THUMBNAIL_WIDTH,
                THUMBNAIL_HEIGHT,
            )
            .is_ok()
        {
            touch(&path);
            return Ok(result(png));
        }
    }
    if !allow_download {
        return Err(crate::artwork::artwork_cache_miss());
    }
    let _permit = crate::artwork::admit_image_work()?;
    let original = fetch()?;
    let png = crate::artwork_image::decode_with_thumbnail_bounds(
        &original,
        THUMBNAIL_WIDTH,
        THUMBNAIL_HEIGHT,
    )?
    .thumbnail;
    if let Err(error) = publish(&root, &path, &png) {
        // The image is still shown; a later view downloads it again.
        tracing::warn!(code = ?error.code, "mod image cache could not keep a thumbnail");
    }
    Ok(result(png))
}

fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

fn publish(root: &Path, path: &Path, png: &[u8]) -> Result<()> {
    fs::create_dir_all(root)?;
    crate::path::refuse_symlink_ancestors(path)?;
    evict(root, png.len() as u64)?;
    let pending = root.join(format!("pending-{}", uuid::Uuid::new_v4()));
    let written = (|| {
        let mut file = fs::File::options()
            .write(true)
            .create_new(true)
            .open(&pending)?;
        file.write_all(png)?;
        file.sync_all()?;
        fs::rename(&pending, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&pending);
    }
    Ok(written?)
}

/// Keeps the cache under its bounds by removing the least recently used
/// thumbnails. Only regular files this cache names are counted or removed.
fn evict(root: &Path, incoming: u64) -> Result<()> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !metadata.is_file() {
            continue;
        }
        if name.starts_with("pending-") {
            // An interrupted write from an earlier session.
            let _ = fs::remove_file(entry.path());
            continue;
        }
        if name.strip_suffix(".png").is_some_and(|stem| {
            stem.len() == 64 && stem.bytes().all(|byte| byte.is_ascii_hexdigit())
        }) {
            entries.push((metadata.modified().ok(), metadata.len(), entry.path()));
        }
    }
    entries.sort_by_key(|(modified, _, _)| *modified);
    let mut total: u64 = entries.iter().map(|(_, size, _)| *size).sum::<u64>() + incoming;
    let mut count = entries.len() + 1;
    for (_, size, path) in entries {
        if total <= PROVIDER_ARTWORK_CACHE_MAX_BYTES && count <= PROVIDER_ARTWORK_CACHE_MAX_ENTRIES
        {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
            count -= 1;
        }
    }
    Ok(())
}

/// Removes every cached mod thumbnail; returns the files and bytes removed.
pub(crate) fn clear_cache(library: &Library) -> Result<(u64, u64)> {
    let root = cache_root(library)?;
    let Ok(entries) = fs::read_dir(&root) else {
        return Ok((0, 0));
    };
    let (mut files, mut bytes) = (0, 0_u64);
    for entry in entries {
        let entry = entry?;
        // A concurrent eviction or publication may already have removed it.
        let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let name = entry.file_name();
        let ours = name.to_str().is_some_and(|name| {
            name.starts_with("pending-")
                || name.strip_suffix(".png").is_some_and(|stem| {
                    stem.len() == 64 && stem.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        });
        if ours && metadata.is_file() {
            match fs::remove_file(entry.path()) {
                Ok(()) => {
                    files += 1;
                    bytes = bytes.saturating_add(metadata.len());
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok((files, bytes))
}

fn fetch_original(url: &reqwest::Url) -> Result<Vec<u8>> {
    // The shared artwork client sends no credentials, keeps no cookies and
    // refuses redirects, so a provider cannot move the request elsewhere.
    let response = crate::artwork::igdb_http_client()
        .map_err(|failure| failure.error)?
        .get(url.clone())
        .send()
        .map_err(|error| {
            let failure = PortcoveError::network(format!("mod image request failed: {error}"));
            if error.is_timeout() || error.is_connect() {
                failure.detail(crate::artwork::ARTWORK_RETRY, "30")
            } else {
                failure
            }
        })?;
    if !response.status().is_success() {
        let status = response.status();
        let failure = PortcoveError::network(format!("mod image unavailable (HTTP {status})"));
        return Err(if crate::artwork::igdb_status_retryable(status) {
            failure.detail(crate::artwork::ARTWORK_RETRY, "30")
        } else {
            failure
        });
    }
    if response
        .content_length()
        .is_some_and(|length| length > crate::artwork_image::MAX_ORIGINAL_BYTES)
    {
        return Err(PortcoveError::verification("mod image is too large"));
    }
    let mut bytes = Vec::new();
    response
        .take(crate::artwork_image::MAX_ORIGINAL_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > crate::artwork_image::MAX_ORIGINAL_BYTES {
        return Err(PortcoveError::verification("mod image is too large"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn png() -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(4, 3)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    fn library() -> (tempfile::TempDir, Library) {
        let directory = tempfile::tempdir().unwrap();
        let library = Library::open(directory.path().join("library")).unwrap();
        (directory, library)
    }

    #[test]
    fn only_hosts_the_provider_admits_are_requested() {
        for (provider, url) in [
            (
                "gamebanana",
                "https://images.gamebanana.com/img/ss/mods/530-90_a.jpg",
            ),
            (
                "thunderstore",
                "https://ccdn.thunderstore.io/live/repository/icons/a.png",
            ),
            ("jakmods", "https://jakmods.dev/covers/a.png"),
            (
                "jakmods",
                "https://raw.githubusercontent.com/o/r/main/a.png",
            ),
        ] {
            assert!(artwork_fetch_url(provider, url).is_ok(), "{provider} {url}");
        }
        for (provider, url) in [
            ("gamebanana", "https://ccdn.thunderstore.io/live/a.png"),
            ("thunderstore", "https://images.gamebanana.com/a.jpg"),
            ("gamebanana", "http://images.gamebanana.com/a.jpg"),
            ("gamebanana", "https://images.gamebanana.com:8443/a.jpg"),
            (
                "gamebanana",
                "https://user:secret@images.gamebanana.com/a.jpg",
            ),
            (
                "gamebanana",
                "https://images.gamebanana.com.example.org/a.jpg",
            ),
            ("gamebanana", "https://images.gamebanana.com/a.jpg#fragment"),
            ("github", "https://raw.githubusercontent.com/o/r/main/a.png"),
            ("unknown", "https://images.gamebanana.com/a.jpg"),
        ] {
            assert!(
                artwork_fetch_url(provider, url).is_err(),
                "{provider} {url}"
            );
        }
        let long = format!("https://images.gamebanana.com/{}.jpg", "a".repeat(1024));
        assert!(artwork_fetch_url("gamebanana", &long).is_err());
    }

    #[test]
    fn cached_thumbnails_stay_usable_when_downloads_are_off() {
        let (_directory, library) = library();
        let url =
            artwork_fetch_url("thunderstore", "https://ccdn.thunderstore.io/i/a.png").unwrap();
        let fetched = Cell::new(0);
        let miss = thumbnail_with_fetch(&library, "thunderstore", &url, false, || {
            fetched.set(fetched.get() + 1);
            Ok(png())
        })
        .unwrap_err();
        assert!(
            miss.details
                .contains_key(crate::artwork::ARTWORK_CACHE_MISS)
        );
        assert_eq!(fetched.get(), 0, "no request while downloads are off");

        let first = thumbnail_with_fetch(&library, "thunderstore", &url, true, || {
            fetched.set(fetched.get() + 1);
            Ok(png())
        })
        .unwrap();
        assert_eq!(fetched.get(), 1);
        let cached = thumbnail_with_fetch(&library, "thunderstore", &url, false, || {
            fetched.set(fetched.get() + 1);
            Ok(png())
        })
        .unwrap();
        assert_eq!(fetched.get(), 1, "a cached thumbnail needs no request");
        assert_eq!(cached.png, first.png);
        assert_eq!(cached.asset_sha256, first.asset_sha256);
        // Different providers never share an entry, even for one URL.
        assert_ne!(
            cache_key("thunderstore", &url),
            cache_key("gamebanana", &url)
        );
    }

    #[test]
    fn clearing_the_cache_removes_only_cached_thumbnails() {
        let (_directory, library) = library();
        let root = cache_root(&library).unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(format!("{:064x}.png", 1)), vec![0; 8]).unwrap();
        fs::write(root.join("unrelated.txt"), b"kept").unwrap();
        assert_eq!(clear_cache(&library).unwrap(), (1, 8));
        assert!(root.join("unrelated.txt").exists());
    }

    #[test]
    fn unreadable_images_are_not_cached_and_eviction_keeps_the_bound() {
        let (_directory, library) = library();
        let url = artwork_fetch_url("gamebanana", "https://images.gamebanana.com/a.jpg").unwrap();
        assert!(
            thumbnail_with_fetch(
                &library,
                "gamebanana",
                &url,
                true,
                || Ok(b"<html>".to_vec())
            )
            .is_err()
        );
        let root = cache_root(&library).unwrap();
        assert!(
            !root
                .join(format!("{}.png", cache_key("gamebanana", &url)))
                .exists()
        );

        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("pending-stale"), b"x").unwrap();
        fs::write(root.join("unrelated.txt"), b"kept").unwrap();
        for index in 0..3 {
            fs::write(root.join(format!("{:064x}.png", index)), vec![0; 8]).unwrap();
        }
        evict(&root, PROVIDER_ARTWORK_CACHE_MAX_BYTES - 16).unwrap();
        let remaining = fs::read_dir(&root).unwrap().count();
        assert!(!root.join("pending-stale").exists());
        assert!(root.join("unrelated.txt").exists());
        // 24 cached bytes plus the incoming entry exceed the bound by 8 bytes.
        assert_eq!(remaining, 3, "one thumbnail was evicted");
    }
}
