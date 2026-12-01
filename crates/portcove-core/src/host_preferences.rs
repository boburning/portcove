//! Host-owned preferences. No operation opens, initializes, or moves a library.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, Weak},
};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{PortcoveError, Result};

const FORMAT_VERSION: u32 = 1;
const MAX_BYTES: u64 = 64 * 1024;
const INVALID_DOCUMENT_DETAIL: &str = "invalid_host_preference_document";
const FAVORITES_KEY: &str = "favorites_by_library";
/// Host-wide choice; absent means on (owner decision on #534, 2026-11-15).
const OFFICIAL_CATALOG_AUTOMATIC_UPDATES_KEY: &str = "official_catalog_automatic_updates";
const ARTWORK_DOWNLOADS_KEY: &str = "artwork_downloads";
/// Host-wide choice to check installed games for updates in the background;
/// absent means on. It never grants permission to download or install.
const AUTOMATIC_INSTALLED_UPDATE_CHECKS_KEY: &str = "automatic_installed_update_checks";

mod dat_references;
mod organization;
pub(crate) mod recommendations;
pub use organization::{
    CollectionPreference, InstallationContext, LibraryOrganization, OrganizationChange,
    SetupConfirmation, UpdateNoticeChoice, UpdateNoticeRelease,
};

fn library_choice_changed() -> PortcoveError {
    PortcoveError::conflict("the saved library choice changed after review; check it again")
}

fn invalid_document(error: PortcoveError) -> PortcoveError {
    error.detail(INVALID_DOCUMENT_DETAIL, "true")
}

type ProcessPreferenceLock = Arc<Mutex<()>>;
type ProcessPreferenceLockRegistry = Mutex<HashMap<PathBuf, Weak<Mutex<()>>>>;

static PROCESS_PREFERENCE_LOCKS: OnceLock<ProcessPreferenceLockRegistry> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostPreferences {
    pub format_version: u32,
    pub library_root: Option<PathBuf>,
    #[serde(default)]
    pub locale: Option<String>,
    #[serde(default)]
    pub host_tool_paths: BTreeMap<String, HostToolPreference>,
    #[serde(flatten)]
    extensions: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostToolPreference {
    pub path: PathBuf,
    pub sha256: String,
}

impl Default for HostPreferences {
    fn default() -> Self {
        Self {
            format_version: FORMAT_VERSION,
            library_root: None,
            locale: None,
            host_tool_paths: BTreeMap::new(),
            extensions: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySelectionSource {
    Invocation,
    Saved,
    PlatformDefault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LibrarySelection {
    pub root: PathBuf,
    pub source: LibrarySelectionSource,
}

/// Adapters supply a dedicated configuration file outside library and credential
/// storage. The parent must already exist; inspecting a missing file writes nothing.
#[derive(Debug, Clone)]
pub struct HostPreferenceStore {
    path: PathBuf,
    process_lock: ProcessPreferenceLock,
}

struct HostPreferenceLock<'a> {
    _file: fs::File,
    _process_guard: MutexGuard<'a, ()>,
}

impl HostPreferenceStore {
    pub fn default_path() -> Result<PathBuf> {
        let project = directories::ProjectDirs::from("io.github", "Portcove", "Portcove")
            .ok_or_else(|| {
                PortcoveError::state("could not determine the Portcove configuration directory")
            })?;
        Ok(project.config_local_dir().join("preferences.json"))
    }

    pub fn open_default() -> Result<Self> {
        Self::new(Self::default_path()?)
    }

    pub fn open_configured() -> Result<Self> {
        std::env::var_os("PORTCOVE_PREFERENCES")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .map(Self::new)
            .unwrap_or_else(Self::open_default)
    }

    /// Host diagnostics remain available independently of the selected library.
    /// This is a sibling directory, never the preference file or its contents.
    pub fn diagnostics_directory(&self) -> PathBuf {
        self.path.with_file_name("diagnostics")
    }

    /// User-scoped lock shared by CLI and Desktop process lifetimes. The
    /// explicit override supports isolated development and qualification.
    pub fn application_runtime_lock_path() -> Result<PathBuf> {
        if let Some(path) =
            std::env::var_os("PORTCOVE_APPLICATION_RUNTIME_LOCK").filter(|value| !value.is_empty())
        {
            return Ok(PathBuf::from(path));
        }
        crate::application_runtime::sibling_lock_path(&Self::default_path()?)
    }

    pub fn new(path: PathBuf) -> Result<Self> {
        validate_absolute(&path)?;
        if path.file_name().is_none() {
            return Err(PortcoveError::usage(
                "host preference path must name a file",
            ));
        }
        let process_lock = process_preference_lock(&path)?;
        Ok(Self { path, process_lock })
    }

    pub fn load(&self) -> Result<HostPreferences> {
        let bytes = crate::runtime_diagnostics::observe_host_result(
            "preference_read",
            self.read_preferences(),
        )?;
        let Some(bytes) = bytes else {
            return Ok(HostPreferences::default());
        };
        crate::runtime_diagnostics::observe_host_result(
            "preference_decode",
            Self::decode_preferences(&bytes),
        )
    }

    fn read_preferences(&self) -> Result<Option<Vec<u8>>> {
        crate::path::refuse_symlink_ancestors(&self.path)?;
        match fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        crate::path::read_bounded_regular(&self.path, MAX_BYTES)
            .map(Some)
            .map_err(|error| {
                if error.details.contains_key("bounded_regular_oversize") {
                    invalid_document(error)
                } else {
                    error
                }
            })
    }

    fn decode_preferences(bytes: &[u8]) -> Result<HostPreferences> {
        let preferences: HostPreferences = serde_json::from_slice(bytes).map_err(|error| {
            invalid_document(
                PortcoveError::state(
                    "host preferences are malformed; explicitly reset or repair them",
                )
                .detail("cause", error.to_string()),
            )
        })?;
        if preferences.format_version != FORMAT_VERSION {
            return Err(invalid_document(
                PortcoveError::unsupported("unsupported host preference format")
                    .detail("format_version", preferences.format_version.to_string()),
            ));
        }
        if let Some(root) = &preferences.library_root {
            validate_absolute(root).map_err(invalid_document)?;
        }
        if let Some(locale) = &preferences.locale {
            validate_locale_preference(locale).map_err(invalid_document)?;
        }
        for (id, selection) in &preferences.host_tool_paths {
            crate::host_tools::definition(id).map_err(invalid_document)?;
            validate_absolute(&selection.path).map_err(invalid_document)?;
            if selection.sha256.len() != 64
                || !selection
                    .sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            {
                return Err(invalid_document(PortcoveError::state(format!(
                    "saved host-tool fingerprint is invalid: {id}"
                ))));
            }
        }
        Ok(preferences)
    }

    /// An invocation override permits recovery even when saved preferences are
    /// damaged. An invalid selected path is never replaced by a lower priority path.
    pub fn resolve(
        &self,
        invocation: Option<&Path>,
        platform_default: &Path,
    ) -> Result<LibrarySelection> {
        let (root, source) = if let Some(root) = invocation {
            (root.to_path_buf(), LibrarySelectionSource::Invocation)
        } else if let Some(root) = self.load()?.library_root {
            (root, LibrarySelectionSource::Saved)
        } else {
            (
                platform_default.to_path_buf(),
                LibrarySelectionSource::PlatformDefault,
            )
        };
        validate_absolute(&root)?;
        Ok(LibrarySelection { root, source })
    }

    pub fn set_library(&self, root: &Path) -> Result<()> {
        self.set_library_if(root, None)
    }

    /// Save a library only while the stored startup choice still matches the review.
    pub fn set_reviewed_library(&self, root: &Path, previous: Option<&Path>) -> Result<()> {
        self.set_library_if(root, Some(previous))
    }

    fn set_library_if(&self, root: &Path, expected: Option<Option<&Path>>) -> Result<()> {
        let root = crate::Library::validate_selection_target(root)
            .map_err(|error| selection_phase(error, "selected-target-validation"))?;
        let process_guard = self
            .process_guard()
            .map_err(|error| selection_phase(error, "process-lock"))?;
        let preference_path = crate::path::resolve_existing_ancestor(&self.path)
            .map_err(|error| selection_phase(error, "preference-path-resolution"))?;
        if preference_path.starts_with(&root) {
            return Err(PortcoveError::conflict(
                "host preferences must remain outside the selected library",
            ));
        }
        let _lock = self
            .lock_with_process_guard(process_guard)
            .map_err(|error| selection_phase(error, "sibling-file-lock"))?;
        let mut preferences = self
            .load()
            .map_err(|error| selection_phase(error, "load"))?;
        if let Some(previous) = expected
            && preferences.library_root.as_deref() != previous
        {
            return Err(library_choice_changed());
        }
        preferences.library_root = Some(root);
        self.publish(&preferences)
            .map_err(|error| selection_phase(error, "publication"))
    }

    /// Clear only the library choice while retaining other compatible settings.
    pub fn clear_library(&self) -> Result<()> {
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        preferences.library_root = None;
        self.publish(&preferences)
    }

    /// True only for the document failures covered by explicit reset.
    pub fn can_reset_invalid_document(error: &PortcoveError) -> bool {
        error.details.contains_key(INVALID_DOCUMENT_DETAIL)
    }

    /// Select the default library without erasing other valid settings. Explicit
    /// recovery replaces only a document that fails parsing or validation; path,
    /// lock, and publication errors remain failures.
    pub fn clear_library_or_reset_invalid(&self) -> Result<()> {
        let _lock = self.lock()?;
        match self.load() {
            Ok(mut preferences) => {
                preferences.library_root = None;
                self.publish(&preferences)
            }
            Err(error) if Self::can_reset_invalid_document(&error) => {
                self.publish(&HostPreferences::default())
            }
            Err(error) => Err(error),
        }
    }

    /// Clear the reviewed saved choice, or replace an invalid document only if that
    /// broader reset was explicitly reviewed and the document is still invalid.
    pub fn clear_reviewed_library(&self, expected: Option<Option<&Path>>) -> Result<()> {
        let _lock = self.lock()?;
        match (self.load(), expected) {
            (Ok(mut preferences), Some(root)) if preferences.library_root.as_deref() == root => {
                preferences.library_root = None;
                self.publish(&preferences)
            }
            (Err(error), None) if Self::can_reset_invalid_document(&error) => {
                self.publish(&HostPreferences::default())
            }
            (Err(error), _) if !Self::can_reset_invalid_document(&error) => Err(error),
            _ => Err(library_choice_changed()),
        }
    }

    pub fn locale_preference(&self) -> Result<Option<String>> {
        Ok(self.load()?.locale)
    }

    /// `None` follows the operating-system preference. Canonicalization and the
    /// supported-locale decision stay with the presentation adapter.
    pub fn set_locale_preference(&self, locale: Option<&str>) -> Result<()> {
        if let Some(locale) = locale {
            validate_locale_preference(locale)?;
        }
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        preferences.locale = locale.map(str::to_owned);
        self.publish(&preferences)
    }

    /// Whether the official catalog is refreshed automatically. On unless the
    /// player turned it off; a saved value that is not a boolean is reported
    /// rather than silently treated as either choice.
    pub fn official_catalog_automatic_updates(&self) -> Result<bool> {
        match self
            .load()?
            .extensions
            .get(OFFICIAL_CATALOG_AUTOMATIC_UPDATES_KEY)
        {
            None => Ok(true),
            Some(serde_json::Value::Bool(enabled)) => Ok(*enabled),
            Some(_) => Err(PortcoveError::state(
                "the saved official catalog update choice is malformed; repair or reset preferences",
            )),
        }
    }

    /// Whether covers, catalog images and mod thumbnails may be downloaded. On
    /// unless the player turned it off; artwork already on this device is shown
    /// either way. A malformed saved value is reported, never guessed.
    pub fn artwork_downloads(&self) -> Result<bool> {
        match self.load()?.extensions.get(ARTWORK_DOWNLOADS_KEY) {
            None => Ok(true),
            Some(serde_json::Value::Bool(enabled)) => Ok(*enabled),
            Some(_) => Err(PortcoveError::state(
                "the saved artwork download choice is malformed; repair or reset preferences",
            )),
        }
    }

    /// Records the player's choice; turning downloads on restores the default.
    pub fn set_artwork_downloads(&self, enabled: bool) -> Result<()> {
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        if enabled {
            preferences.extensions.remove(ARTWORK_DOWNLOADS_KEY);
        } else {
            preferences.extensions.insert(
                ARTWORK_DOWNLOADS_KEY.to_owned(),
                serde_json::Value::Bool(false),
            );
        }
        self.publish(&preferences)
    }

    /// Records the player's choice. Turning updates on removes the saved value,
    /// so the default applies again; turning them off is retained explicitly.
    pub fn set_official_catalog_automatic_updates(&self, enabled: bool) -> Result<()> {
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        if enabled {
            preferences
                .extensions
                .remove(OFFICIAL_CATALOG_AUTOMATIC_UPDATES_KEY);
        } else {
            preferences.extensions.insert(
                OFFICIAL_CATALOG_AUTOMATIC_UPDATES_KEY.to_owned(),
                serde_json::Value::Bool(false),
            );
        }
        self.publish(&preferences)
    }

    /// Whether Portcove checks installed games for updates while it runs. On unless
    /// the player turned it off. Checking never downloads or installs anything.
    pub fn automatic_installed_update_checks(&self) -> Result<bool> {
        match self
            .load()?
            .extensions
            .get(AUTOMATIC_INSTALLED_UPDATE_CHECKS_KEY)
        {
            None => Ok(true),
            Some(serde_json::Value::Bool(enabled)) => Ok(*enabled),
            Some(_) => Err(PortcoveError::state(
                "the saved automatic update check choice is malformed; repair or reset preferences",
            )),
        }
    }

    /// Records the player's choice. Turning checks on removes the saved value, so
    /// the default applies again; turning them off is retained explicitly.
    pub fn set_automatic_installed_update_checks(&self, enabled: bool) -> Result<()> {
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        if enabled {
            preferences
                .extensions
                .remove(AUTOMATIC_INSTALLED_UPDATE_CHECKS_KEY);
        } else {
            preferences.extensions.insert(
                AUTOMATIC_INSTALLED_UPDATE_CHECKS_KEY.to_owned(),
                serde_json::Value::Bool(false),
            );
        }
        self.publish(&preferences)
    }

    /// Private independent port IDs for the selected library's canonical identity.
    /// Reading favorites never opens a library or discards IDs absent from a catalog.
    pub fn favorite_ports(&self, library_id: &str) -> Result<BTreeSet<String>> {
        validate_favorite_library_id(library_id)?;
        Ok(favorite_libraries(&self.load()?)?
            .get(library_id)
            .cloned()
            .unwrap_or_default())
    }

    /// Change one choice under the existing preference lock and atomic publication.
    /// Callers obtain the library ID from Core, rather than its path or display name.
    pub fn set_favorite(&self, library_id: &str, port_id: &str, favorite: bool) -> Result<()> {
        validate_favorite_library_id(library_id)?;
        validate_favorite_port_id(port_id)?;
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        let mut favorites = favorite_libraries(&preferences)?;
        if favorite {
            favorites
                .entry(library_id.to_owned())
                .or_default()
                .insert(port_id.to_owned());
        } else if let Some(ports) = favorites.get_mut(library_id) {
            ports.remove(port_id);
            if ports.is_empty() {
                favorites.remove(library_id);
            }
        }
        if favorites.is_empty() {
            preferences.extensions.remove(FAVORITES_KEY);
        } else {
            preferences
                .extensions
                .insert(FAVORITES_KEY.to_owned(), serde_json::to_value(favorites)?);
        }
        self.publish(&preferences)
    }

    pub fn host_tool_path(&self, id: &str) -> Result<Option<PathBuf>> {
        crate::host_tools::definition(id)?;
        Ok(self
            .load()?
            .host_tool_paths
            .get(id)
            .map(|selection| selection.path.clone()))
    }

    pub(crate) fn host_tool_preference(&self, id: &str) -> Result<Option<HostToolPreference>> {
        crate::host_tools::definition(id)?;
        Ok(self.load()?.host_tool_paths.get(id).cloned())
    }

    #[cfg(test)]
    pub(crate) fn set_host_tool_path(&self, id: &str, path: &Path, sha256: &str) -> Result<()> {
        self.validate_host_tool_selection(id, path, sha256)?;
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        preferences.host_tool_paths.insert(
            id.to_owned(),
            HostToolPreference {
                path: path.to_path_buf(),
                sha256: sha256.to_owned(),
            },
        );
        self.publish(&preferences)
    }

    pub(crate) fn replace_host_tool_path_if_unchanged(
        &self,
        id: &str,
        expected: Option<&HostToolPreference>,
        path: &Path,
        sha256: &str,
    ) -> Result<bool> {
        self.validate_host_tool_selection(id, path, sha256)?;
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        if preferences.host_tool_paths.get(id) != expected {
            return Ok(false);
        }
        preferences.host_tool_paths.insert(
            id.to_owned(),
            HostToolPreference {
                path: path.to_path_buf(),
                sha256: sha256.to_owned(),
            },
        );
        self.publish(&preferences)?;
        Ok(true)
    }

    fn validate_host_tool_selection(&self, id: &str, path: &Path, sha256: &str) -> Result<()> {
        crate::host_tools::definition(id)?;
        validate_absolute(path)?;
        if sha256.len() != 64
            || !sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return Err(PortcoveError::usage(
                "host-tool fingerprint must be a lowercase SHA-256 digest",
            ));
        }
        Ok(())
    }

    pub fn clear_host_tool_path(&self, id: &str) -> Result<()> {
        crate::host_tools::definition(id)?;
        let _lock = self.lock()?;
        let mut preferences = self.load()?;
        preferences.host_tool_paths.remove(id);
        self.publish(&preferences)
    }

    /// Explicit recovery replaces corrupt or future-format preferences with an
    /// empty current document. It does not delete or inspect the selected library.
    pub fn reset(&self) -> Result<()> {
        let _lock = self.lock()?;
        self.publish(&HostPreferences::default())
    }

    fn process_guard(&self) -> Result<MutexGuard<'_, ()>> {
        self.process_lock
            .lock()
            .map_err(|_| PortcoveError::state("host preference process lock poisoned"))
    }

    fn lock(&self) -> Result<HostPreferenceLock<'_>> {
        self.lock_with_process_guard(self.process_guard()?)
    }

    fn lock_with_process_guard<'a>(
        &'a self,
        process_guard: MutexGuard<'a, ()>,
    ) -> Result<HostPreferenceLock<'a>> {
        crate::path::refuse_symlink_ancestors(&self.path)?;
        let parent = self
            .path
            .parent()
            .ok_or_else(|| PortcoveError::usage("host preference path needs a parent directory"))?;
        fs::create_dir_all(parent)?;
        crate::path::refuse_symlink_ancestors(parent)?;
        let name = self
            .path
            .file_name()
            .ok_or_else(|| PortcoveError::usage("missing preference filename"))?;
        let mut lock_name = name.to_os_string();
        lock_name.push(".lock");
        let lock_path = self.path.with_file_name(lock_name);
        crate::path::refuse_symlink_ancestors(&lock_path)?;
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path)?;
        file.lock()?;
        Ok(HostPreferenceLock {
            _file: file,
            _process_guard: process_guard,
        })
    }

    fn publish(&self, preferences: &HostPreferences) -> Result<()> {
        crate::path::refuse_symlink_ancestors(&self.path)?;
        let bytes = serde_json::to_vec_pretty(preferences)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(PortcoveError::state(
                "host preferences exceed their size limit",
            ));
        }
        crate::durability::write_bytes_atomically(&self.path, &bytes, true)
    }
}

fn selection_phase(error: PortcoveError, phase: &'static str) -> PortcoveError {
    error
        .detail("host_preference_operation", "set_library")
        .detail("host_preference_phase", phase)
}

fn process_preference_lock(path: &Path) -> Result<ProcessPreferenceLock> {
    let registry = PROCESS_PREFERENCE_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut locks = registry
        .lock()
        .map_err(|_| PortcoveError::state("host preference lock registry poisoned"))?;
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(path).and_then(Weak::upgrade) {
        return Ok(lock);
    }
    let lock = Arc::new(Mutex::new(()));
    locks.insert(path.to_path_buf(), Arc::downgrade(&lock));
    Ok(lock)
}

fn validate_absolute(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(PortcoveError::usage(
            "host preference paths must be absolute without parent traversal",
        ));
    }
    crate::path::unicode(path, "host preference")?;
    Ok(())
}

fn validate_locale_preference(locale: &str) -> Result<()> {
    if locale.len() > 35
        || locale.split('-').any(|subtag| {
            subtag.is_empty()
                || subtag.len() > 8
                || !subtag.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
    {
        return Err(PortcoveError::usage(
            "locale preference must be a bounded BCP 47 language tag",
        ));
    }
    Ok(())
}

fn favorite_libraries(preferences: &HostPreferences) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let Some(value) = preferences.extensions.get(FAVORITES_KEY) else {
        return Ok(BTreeMap::new());
    };
    let favorites: BTreeMap<String, BTreeSet<String>> = serde_json::from_value(value.clone())
        .map_err(|_| {
            PortcoveError::state("saved favorites are malformed; repair or reset preferences")
        })?;
    for (library_id, ports) in &favorites {
        validate_favorite_library_id(library_id).map_err(|_| {
            PortcoveError::state("saved favorites contain an invalid library identity")
        })?;
        for port_id in ports {
            validate_favorite_port_id(port_id).map_err(|_| {
                PortcoveError::state("saved favorites contain an invalid independent port identity")
            })?;
        }
    }
    Ok(favorites)
}

fn validate_favorite_library_id(id: &str) -> Result<()> {
    if id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        Ok(())
    } else {
        Err(PortcoveError::usage(
            "favorites require the selected library's canonical identity",
        ))
    }
}

fn validate_favorite_port_id(id: &str) -> Result<()> {
    if !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        Ok(())
    } else {
        Err(PortcoveError::usage(
            "favorites require a canonical independent port ID",
        ))
    }
}

#[cfg(test)]
#[path = "host_preferences_tests.rs"]
mod tests;
