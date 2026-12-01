//! What a provider last said about the projects behind installed provider
//! packages: display name and listing (artwork, categories, description).
//! Recorded when Core plans an install and when browsing refreshes a project
//! that is already installed; merely viewing a project records nothing.
//!
//! Presentation only. Package identity, revision digests, eligibility and
//! updates never read this file; deleting it only drops names and artwork, and
//! older builds ignore it. Writes are best effort and never fail an operation.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::mod_provider::ProviderListing;
use crate::profile_deploy::Layout;
use crate::{ProfileInventory, ProviderProject};

const FILE: &str = "provider-listings.json";
const FORMAT_VERSION: u32 = 1;
/// Bounds the sidecar; the least recently observed projects go first.
const MAX_ENTRIES: usize = 4096;
const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// Observed Unix timestamps stay within the portable date range.
const LATEST_TIMESTAMP: i64 = 253_402_300_799;

/// The provider's presentation of one project, as last observed by Core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProviderListingSnapshot {
    pub provider: String,
    pub project: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listing: Option<ProviderListing>,
    pub observed_at: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Store {
    format_version: u32,
    entries: Vec<ProviderListingSnapshot>,
}

fn path(layout: &Layout) -> PathBuf {
    layout.store().join(FILE)
}

fn read(path: &Path) -> Vec<ProviderListingSnapshot> {
    if std::fs::symlink_metadata(path)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    {
        return Vec::new();
    }
    crate::path::read_bounded_regular(path, MAX_BYTES)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Store>(&bytes).ok())
        .filter(|store| store.format_version == FORMAT_VERSION)
        .map(|store| {
            store
                .entries
                .into_iter()
                .filter(|entry| (0..=LATEST_TIMESTAMP).contains(&entry.observed_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Serializes read-modify-write across this process, so concurrent planning
/// and browsing cannot drop each other's entries.
static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Records the given projects, replacing older observations of the same
/// project. A newer observation already on disk is kept.
pub(crate) fn record<'a>(
    layout: &Layout,
    projects: impl IntoIterator<Item = &'a ProviderProject>,
    observed_at: i64,
) {
    let _writer = WRITER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let path = path(layout);
    let mut entries: BTreeMap<(String, String), ProviderListingSnapshot> = read(&path)
        .into_iter()
        .map(|entry| ((entry.provider.clone(), entry.project.clone()), entry))
        .collect();
    let mut changed = false;
    for project in projects {
        let key = (project.provider.clone(), project.project_id.clone());
        if entries
            .get(&key)
            .is_some_and(|known| known.observed_at > observed_at)
        {
            continue;
        }
        let mut listing = project.listing.clone();
        // A catalog page can omit what a project read supplied; keep that.
        if let (Some(listing), Some(known)) = (
            listing.as_mut(),
            entries.get(&key).and_then(|known| known.listing.as_ref()),
        ) && listing.description.is_none()
        {
            listing.description.clone_from(&known.description);
        }
        let snapshot = ProviderListingSnapshot {
            provider: project.provider.clone(),
            project: project.project_id.clone(),
            name: project.name.clone(),
            listing,
            observed_at,
        };
        if entries.get(&key) != Some(&snapshot) {
            entries.insert(key, snapshot);
            changed = true;
        }
    }
    if !changed {
        return;
    }
    let mut entries: Vec<_> = entries.into_values().collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.observed_at));
    entries.truncate(MAX_ENTRIES);
    let mut store = Store {
        format_version: FORMAT_VERSION,
        entries,
    };
    let Some(bytes) = encode_within(&mut store, MAX_BYTES) else {
        return;
    };
    if std::fs::create_dir_all(layout.store()).is_ok() {
        let _ = crate::durability::write_bytes_atomically(&path, &bytes, true);
    }
}

/// Keeps the file readable: drops the oldest entries (the store is sorted newest
/// first) until it fits the read bound.
fn encode_within(store: &mut Store, max_bytes: u64) -> Option<Vec<u8>> {
    loop {
        let bytes = serde_json::to_vec_pretty(&*store).ok()?;
        if bytes.len() as u64 <= max_bytes || store.entries.is_empty() {
            return Some(bytes);
        }
        let keep = store.entries.len() * 9 / 10;
        store.entries.truncate(keep);
    }
}

/// Provider packages referenced by any setup's current revision.
pub(crate) fn installed_projects(inventory: &ProfileInventory) -> BTreeSet<(String, String)> {
    inventory
        .profiles
        .iter()
        .flat_map(|view| &view.revision.packages)
        .filter_map(|package| package.provider.as_ref())
        .map(|provider| (provider.provider.clone(), provider.project.clone()))
        .collect()
}

/// Snapshots for the provider packages in these setups.
pub(crate) fn for_inventory(
    layout: &Layout,
    inventory: &ProfileInventory,
) -> Vec<ProviderListingSnapshot> {
    select(layout, &installed_projects(inventory))
}

fn select(layout: &Layout, installed: &BTreeSet<(String, String)>) -> Vec<ProviderListingSnapshot> {
    if installed.is_empty() {
        return Vec::new();
    }
    read(&path(layout))
        .into_iter()
        .filter(|entry| installed.contains(&(entry.provider.clone(), entry.project.clone())))
        .collect()
}

#[cfg(test)]
#[path = "provider_listing_snapshots_tests.rs"]
mod tests;
