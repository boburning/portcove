//! Backup orchestration behind the stable PortcoveService facade.
//! Manifest decoding and tree-copy machinery are private to this responsibility.
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    AdoptionCopyPlan, BackupAction, BackupActionPreview, PortcoveService, adoption_copy_plan,
    validate_reviewed_fingerprint,
};
use crate::{
    ActivityOperation, ActivityStatus, ActivityTargetKind, AutomaticSnapshotLabel, BackupInventory,
    BackupInventoryState, BackupProblem, BackupProblemKind, BackupRecord, InstallRecord, Library,
    PortAction, PortActionAssessment, PortActionReason, PortcoveError, RestoreResult, Result,
    SavesAndSettingsBehavior, VersionChangeKind,
    durability::{prepare_backup_publication, publish_backup_directory},
    operation::{
        LifecycleFaultPoint, LifecycleOperation, LifecycleOperationKind, LifecyclePhase,
        OperationStore,
    },
    path::refuse_symlink_ancestors,
};

mod guarded_archive;
mod unknown_files;

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
pub(super) use unknown_files::MAX_UNKNOWN_FILE_BYTES;
pub(super) use unknown_files::{
    UnknownFileScope, UnknownRuntimeFile, deduplicate as deduplicate_unknown_files,
    measure as measure_unknown_files, require_space as require_unknown_file_space,
    tree_bytes as unknown_file_tree_bytes,
};

/// The newest this many automatic snapshots per game are kept.
pub(super) const AUTOMATIC_SNAPSHOT_RETENTION: usize = 5;

/// Marks the one `not_found` that means "nothing to back up", so a snapshot skip
/// never swallows an unrelated missing catalog entry, install or directory.
const NO_PERSISTENT_DATA: &str = "no_persistent_data";

pub(super) fn no_persistent_data(port_id: &str) -> PortcoveError {
    PortcoveError::not_found(format!("{port_id} has no persistent data to back up"))
        .detail("backup_state", NO_PERSISTENT_DATA)
}

pub(super) fn is_no_persistent_data(error: &PortcoveError) -> bool {
    error.code == crate::ErrorCode::NotFound
        && error.details.get("backup_state").map(String::as_str) == Some(NO_PERSISTENT_DATA)
}

/// What an automatic snapshot request did.
#[derive(Debug)]
pub(crate) enum SnapshotOutcome {
    Created {
        pruned: usize,
    },
    /// The library setting is off.
    Disabled,
    /// The game's saves are handled outside Portcove.
    ExternalData,
    /// There was no managed saved data yet.
    NoData,
}

impl SnapshotOutcome {
    fn activity_message(
        &self,
        kind: VersionChangeKind,
        from_version: Option<&str>,
        to_version: &str,
    ) -> String {
        let change = match kind {
            VersionChangeKind::Update => "update",
            VersionChangeKind::Activation => "activating a staged version",
            VersionChangeKind::Rollback => "rollback",
        };
        let versions = match from_version {
            Some(from) => format!("{from} to {to_version}"),
            None => format!("to {to_version}"),
        };
        match self {
            Self::Created { pruned: 0, .. } => {
                format!("Automatic snapshot before {change} ({versions}).")
            }
            Self::Created { pruned, .. } => format!(
                "Automatic snapshot before {change} ({versions}). Removed {pruned} older automatic snapshot(s)."
            ),
            Self::NoData => format!(
                "No automatic snapshot before {change} ({versions}): there was no saved data yet."
            ),
            Self::Disabled | Self::ExternalData => String::new(),
        }
    }
}

/// Doctor consumes history diagnostics without probing live save trees.
pub(super) struct BackupHistory {
    pub state: BackupInventoryState,
    pub backups: Vec<BackupRecord>,
    pub problems: Vec<BackupProblem>,
}

#[derive(PartialEq, Eq)]
struct CollectibleDataReview {
    sha256: String,
    files_after_collection: bool,
}

/// Metadata-only existence probe; this is neither a copy plan nor integrity proof.
/// One budget covers the owned tree and every retained persistence entry.
#[derive(Default)]
struct BackupDataScan {
    entries: usize,
}

impl BackupDataScan {
    /// Mirror sync_entry's non-mutating existence semantics. Skipped links and
    /// special source entries retain destination bytes; missing sources do not.
    fn collectible_has_files(
        &mut self,
        source: &Path,
        destination: &Path,
        depth: usize,
    ) -> Result<bool> {
        self.entries += 1;
        if self.entries > 4096 || depth > 32 {
            return Err(PortcoveError::unsupported(
                "bounded backup data assessment limit reached",
            ));
        }
        match fs::metadata(source) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            result => {
                result?;
            }
        }
        let metadata = fs::symlink_metadata(source)?;
        if metadata.file_type().is_symlink() || !(metadata.is_dir() || metadata.is_file()) {
            return self.has_files(destination, &[]);
        }
        refuse_symlink_ancestors(destination)?;
        if metadata.is_file() {
            return Ok(true);
        }
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            if self.collectible_has_files(
                &entry.path(),
                &destination.join(entry.file_name()),
                depth + 1,
            )? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn has_files(&mut self, root: &Path, excluded: &[PathBuf]) -> Result<bool> {
        refuse_symlink_ancestors(root)?;
        self.probe(root, root, excluded, 0)
    }

    fn probe(
        &mut self,
        root: &Path,
        path: &Path,
        excluded: &[PathBuf],
        depth: usize,
    ) -> Result<bool> {
        self.entries += 1;
        if self.entries > 4096 || depth > 32 {
            return Err(PortcoveError::unsupported(
                "bounded backup data assessment limit reached",
            ));
        }
        let metadata = match fs::symlink_metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            result => result?,
        };
        if metadata.file_type().is_symlink() || !(metadata.is_dir() || metadata.is_file()) {
            return Err(PortcoveError::conflict(
                "backup data assessment found a link or special entry",
            ));
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|_| PortcoveError::state("backup data assessment escaped its owned root"))?;
        if excluded.iter().any(|entry| relative.starts_with(entry)) {
            return Ok(false);
        }
        if metadata.is_file() {
            return Ok(true);
        } else {
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                if self.probe(root, &entry.path(), excluded, depth + 1)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

/// Internal interpretation of the released restore envelope, never mutation authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RestorePhase {
    Unverified,
    ReadyToPublish,
    Published,
    Committed,
    CleanupPending,
}

impl RestorePhase {
    fn stored(self) -> LifecyclePhase {
        match self {
            Self::Unverified => LifecyclePhase::Preparing,
            Self::ReadyToPublish => LifecyclePhase::Prepared,
            Self::Published => LifecyclePhase::PayloadPublished,
            Self::Committed => LifecyclePhase::MetadataCommitted,
            Self::CleanupPending => LifecyclePhase::CleanupPending,
        }
    }
}

pub(crate) struct RestoreOperation {
    id: String,
    port_id: String,
    pub(crate) phase: RestorePhase,
    pub(crate) replaces_existing_data: bool,
    pub(crate) recovery_root: PathBuf,
    pub(crate) staged_data: PathBuf,
    pub(crate) user_root: PathBuf,
    pub(crate) previous_data: PathBuf,
    pub(crate) input_manifest: Option<PathBuf>,
}

impl RestoreOperation {
    fn validate_envelope(operation: &LifecycleOperation) -> Result<()> {
        crate::portable_tree::validate_relative_path(&operation.id, false)?;
        let mut identity = Path::new(&operation.id).components();
        if operation.kind != LifecycleOperationKind::Restore
            || !matches!(identity.next(), Some(std::path::Component::Normal(_)))
            || identity.next().is_some()
            || operation.install.is_some()
            || operation.relocation.is_some()
            || operation.source_import.is_some()
            || operation.preparation.is_some()
            || operation.preparation_process_quiesced.is_some()
            || operation.original_paths.len() > 1
        {
            return Err(PortcoveError::state(
                "backup restore journal has an incompatible identity or family payload",
            ));
        }
        Ok(())
    }

    pub(crate) fn advance(
        &mut self,
        next: RestorePhase,
        operation: &mut LifecycleOperation,
        store: &OperationStore,
    ) -> Result<()> {
        Self::validate_envelope(operation)?;
        if guarded_archive::manifest_input(operation, &self.recovery_root)? != self.input_manifest {
            return Err(PortcoveError::verification(
                "restore manifest input changed before phase advancement",
            ));
        }
        if operation.id != self.id
            || operation.port_id != self.port_id
            || operation.activate != self.replaces_existing_data
            || operation.paths.staging.as_ref() != Some(&self.recovery_root)
            || operation.paths.final_path.as_ref() != Some(&self.user_root)
            || operation.paths.quarantine.as_ref() != Some(&self.previous_data)
            || operation.original_paths.as_slice() != self.input_manifest.as_slice()
            || operation.phase != self.phase.stored()
            || !matches!(
                (self.phase, next),
                (RestorePhase::Unverified, RestorePhase::ReadyToPublish)
                    | (RestorePhase::ReadyToPublish, RestorePhase::Published)
                    | (RestorePhase::Published, RestorePhase::Committed)
                    | (RestorePhase::Committed, RestorePhase::CleanupPending)
            )
        {
            return Err(PortcoveError::state(
                "illegal backup restore phase transition",
            ));
        }
        operation.phase = next.stored();
        operation.last_error = None;
        store.put(operation)?;
        self.phase = next;
        Ok(())
    }

    /// Abandon this verified preparation before either publication rename.
    /// This is cancellation, not a reverse successful lifecycle transition.
    fn abandon_before_publication(
        &mut self,
        operation: &mut LifecycleOperation,
        store: &OperationStore,
        reason: &str,
    ) -> Result<()> {
        Self::validate_envelope(operation)?;
        if self.phase != RestorePhase::ReadyToPublish
            || operation.phase != LifecyclePhase::Prepared
            || operation.id != self.id
            || operation.port_id != self.port_id
            || operation.activate != self.replaces_existing_data
            || operation.paths.staging.as_ref() != Some(&self.recovery_root)
            || operation.paths.final_path.as_ref() != Some(&self.user_root)
            || operation.paths.quarantine.as_ref() != Some(&self.previous_data)
            || operation.original_paths.as_slice() != self.input_manifest.as_slice()
        {
            return Err(PortcoveError::state(
                "restore cancellation does not match its prepared identity",
            ));
        }
        refuse_symlink_ancestors(&self.previous_data)?;
        refuse_symlink_ancestors(&self.staged_data)?;
        if self.previous_data.try_exists()? || !fs::symlink_metadata(&self.staged_data)?.is_dir() {
            return Err(PortcoveError::conflict(
                "restore publication may have started; preserve its recovery material",
            ));
        }
        let mut cancelled = operation.clone();
        cancelled.phase = LifecyclePhase::Preparing;
        cancelled.last_error = Some(reason.into());
        // Do not change in-memory state before the durable abort succeeds.
        store.put(&mut cancelled)?;
        *operation = cancelled;
        self.phase = RestorePhase::Unverified;
        Ok(())
    }
}

/// Marks a pending deletion that a later backup action or startup recovery already
/// failed to finish.
pub(super) const RESUME_FAILED: &str = "could not be finished on retry: ";

/// Internal interpretation of the released deletion envelope, never consent or path authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BackupDeletionPhase {
    Unconfirmed,
    Authorized,
    Quarantined,
    Deleted,
    CleanupPending,
}

impl BackupDeletionPhase {
    fn stored(self) -> LifecyclePhase {
        match self {
            Self::Unconfirmed => LifecyclePhase::Preparing,
            Self::Authorized => LifecyclePhase::Prepared,
            Self::Quarantined => LifecyclePhase::PayloadPublished,
            Self::Deleted => LifecyclePhase::MetadataCommitted,
            Self::CleanupPending => LifecyclePhase::CleanupPending,
        }
    }
}

pub(crate) struct BackupDeletionOperation {
    id: String,
    port_id: String,
    pub(crate) phase: BackupDeletionPhase,
    pub(crate) original: PathBuf,
    pub(crate) quarantine: PathBuf,
    pub(crate) backup_id: String,
}

impl BackupDeletionOperation {
    pub(crate) fn validate_envelope(operation: &LifecycleOperation) -> Result<()> {
        crate::portable_tree::validate_relative_path(&operation.id, false)?;
        let mut identity = Path::new(&operation.id).components();
        if operation.kind != LifecycleOperationKind::DeleteBackup
            || !matches!(identity.next(), Some(std::path::Component::Normal(_)))
            || identity.next().is_some()
            || operation.install.is_some()
            || operation.relocation.is_some()
            || operation.source_import.is_some()
            || operation.preparation.is_some()
            || operation.preparation_process_quiesced.is_some()
            || !operation.original_paths.is_empty()
            || operation.paths.staging.is_some()
            || operation.activate
        {
            return Err(PortcoveError::state(
                "backup deletion journal has an incompatible identity or family payload",
            ));
        }
        Ok(())
    }

    pub(crate) fn from_validated_paths(
        operation: &LifecycleOperation,
        original: PathBuf,
        quarantine: PathBuf,
        backup_id: String,
    ) -> Self {
        Self {
            id: operation.id.clone(),
            port_id: operation.port_id.clone(),
            phase: match operation.phase {
                LifecyclePhase::Preparing => BackupDeletionPhase::Unconfirmed,
                LifecyclePhase::Prepared => BackupDeletionPhase::Authorized,
                LifecyclePhase::PayloadPublished => BackupDeletionPhase::Quarantined,
                LifecyclePhase::MetadataCommitted => BackupDeletionPhase::Deleted,
                LifecyclePhase::CleanupPending => BackupDeletionPhase::CleanupPending,
            },
            original,
            quarantine,
            backup_id,
        }
    }

    pub(crate) fn advance(
        &mut self,
        next: BackupDeletionPhase,
        operation: &mut LifecycleOperation,
        store: &OperationStore,
    ) -> Result<()> {
        Self::validate_envelope(operation)?;
        if operation.id != self.id
            || operation.port_id != self.port_id
            || operation.paths.final_path.as_ref() != Some(&self.original)
            || operation.paths.quarantine.as_ref() != Some(&self.quarantine)
            || operation.phase != self.phase.stored()
            || !matches!(
                (self.phase, next),
                (
                    BackupDeletionPhase::Authorized,
                    BackupDeletionPhase::Quarantined
                ) | (
                    BackupDeletionPhase::Quarantined,
                    BackupDeletionPhase::Deleted
                )
            )
        {
            return Err(PortcoveError::state(
                "illegal backup deletion phase transition",
            ));
        }
        operation.phase = next.stored();
        operation.last_error = None;
        store.put(operation)?;
        self.phase = next;
        Ok(())
    }
}

pub(super) const BACKUP_MANIFEST_MAX_BYTES: u64 = 64 * 1024;
const BACKUP_PREPARATION_MARKER: &str = "preparation.json";

#[derive(Debug, Serialize, Deserialize)]
struct BackupManifest {
    id: String,
    port_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    staging_name: Option<String>,
    created_at: i64,
    file_count: u64,
    size: u64,
    sha256: String,
    /// Older snapshots retain their original byte-only integrity contract.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    metadata_sha256: Option<String>,
    /// Versioned build identity, also framed into the content-integrity stream.
    /// Earlier verifiers cannot silently ignore it and restore the raw tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    guarded_archive_v1: Option<String>,
    /// Included in content framing so earlier unpartitioned readers refuse it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    partitioned_data_v1: Option<String>,
    /// Advisory label for a snapshot Portcove took before a version change. It is
    /// not part of content integrity: an older reader ignores it and lists the
    /// snapshot as a manual one, which is only ever the safe direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    automatic_v1: Option<crate::AutomaticSnapshotLabel>,
    /// Unknown player-side files copied to `unknown-files/` (#5359). Restore
    /// never reads that area, so it stays outside the content digest and an
    /// older reader that ignores it still restores exactly `data/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unknown_files_v1: Option<unknown_files::UnknownFilesArea>,
    /// A removal backup's unknown files, stored once per distinct copy with
    /// `unknown-files/index.json` listing every installation's copy. Outside
    /// the content digest for the same reason as `unknown_files_v1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unknown_files_v2: Option<unknown_files::UnknownFilesArea>,
    /// How many unknown files an automatic snapshot left in the game folder
    /// because they exceeded the caps. Advisory, like `automatic_v1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unknown_files_left_in_place_v1: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupPreparationMarker {
    schema_version: u32,
    backup_id: String,
    port_id: String,
    staging_name: String,
}

#[derive(Debug, Default)]
struct BackupStats {
    file_count: u64,
    size: u64,
    hasher: Sha256,
    metadata_hasher: Sha256,
}

/// A reviewed change applied to a private copy of canonical data.
pub(super) type SnapshotOverlay<'a> = dyn Fn(&Path) -> Result<()> + 'a;

impl PortcoveService {
    /// Bind the same retained selection and omission rules used by collection.
    /// This observation never creates canonical directories or copies save data.
    fn collectible_data_review(&self, port_id: &str) -> Result<CollectibleDataReview> {
        self.require_generated_cache_outputs_unchanged(port_id)?;
        let mut installs = self
            .library
            .all_installs()?
            .into_iter()
            .filter(|row| row.port_id == port_id)
            .collect::<Vec<_>>();
        installs.sort_by(|a, b| a.id.cmp(&b.id));
        let user = self.library.user_dir(port_id);
        let mut review = crate::runtime_data_policy::DataReview::default();
        let canonical = review.canonical(&user)?;
        let is_file = |entry: &crate::runtime_data_policy::ReviewedEntry| {
            matches!(
                entry,
                crate::runtime_data_policy::ReviewedEntry::File { .. }
            )
        };
        let Some(active) = self.collectible_active_install(port_id)? else {
            return Ok(CollectibleDataReview {
                sha256: crate::signed_catalog::digest(&serde_json::to_vec(&installs)?),
                files_after_collection: canonical.values().any(is_file),
            });
        };
        let contract = self.persistence_contract_for_install(&active)?;
        let port = &contract.port;
        let root = self.persistence_root(port, &active.path)?;
        let launched = active.path.join(super::LAUNCH_MARKER).is_file();
        let data_initialized = if crate::persistence::requires_restore_receipt(port) {
            super::psx_mod_data::initialized(&active)?
        } else {
            false
        };
        let mut entries = std::collections::BTreeMap::new();
        if !contract.writes_directly {
            // Canonical-only pattern names are bound by canonical_data_review.
            // Normal collection can delete them without changing runtime facts.
            let mut paths = crate::persistence::entries(port, &[&root])?;
            if contract.regaiden_graphics_exports {
                paths.push(crate::managed_shared_preferences::GRAPHICS_EXPORTS.into());
            }
            for relative in paths {
                entries.insert(
                    relative.clone(),
                    review.entry(port, &root.join(relative), &user)?,
                );
            }
        }
        let additive =
            crate::persistence::requires_restore_receipt(port) && !launched && !data_initialized;
        let replaced = if contract.writes_directly || additive {
            Vec::new()
        } else {
            crate::archive_data::entries(port, contract.archive_sha256.as_deref(), &root, &user)?
                .into_iter()
                .map(|entry| {
                    let path = entry.canonical;
                    let relative = path
                        .strip_prefix(&user)
                        .map_err(|_| PortcoveError::state("data mapping escaped canonical root"))?
                        .to_path_buf();
                    refuse_symlink_ancestors(&path)?;
                    match fs::canonicalize(&path) {
                        Ok(actual) => actual
                            .strip_prefix(fs::canonicalize(&user)?)
                            .map(std::path::Path::to_path_buf)
                            .map_err(|_| {
                                PortcoveError::conflict(
                                    "reviewed player-data coordinate escaped its canonical root",
                                )
                            }),
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(relative),
                        Err(error) => Err(error.into()),
                    }
                })
                .collect::<Result<Vec<_>>>()?
        };
        // Ordinary mirror removes canonical-only entries beneath its selected
        // coordinates. Direct-root and conservative PSX collection retain them.
        // Resolve existing spelling so Windows case aliases match the observed
        // tree, while distinct names on a case-sensitive filesystem stay distinct.
        // This is a read-only consequence summary; collection remains the owner.
        let files_after_collection = entries.values().any(|tree| tree.values().any(is_file))
            || canonical.iter().any(|(path, entry)| {
                is_file(entry) && !replaced.iter().any(|relative| path.starts_with(relative))
            });
        Ok(CollectibleDataReview {
            sha256: crate::signed_catalog::digest(&serde_json::to_vec(&(
                &installs,
                &active,
                port,
                &root,
                contract.writes_directly,
                launched,
                data_initialized,
                entries,
            ))?),
            files_after_collection,
        })
    }

    /// Combined read-only player-data state used by other reviewed operations
    /// that must refuse when canonical or collectible runtime data changes.
    pub(super) fn player_data_review_sha256(&self, port_id: &str) -> Result<String> {
        Ok(crate::signed_catalog::digest(&serde_json::to_vec(&(
            self.collectible_data_review(port_id)?.sha256,
            self.canonical_data_review(port_id)?,
        ))?))
    }

    /// Whether restore would find files to protect in a safety backup.
    pub(super) fn safety_backup_would_be_created(&self, port_id: &str) -> Result<bool> {
        Ok(self
            .collectible_data_review(port_id)?
            .files_after_collection)
    }

    fn canonical_data_review(&self, port_id: &str) -> Result<String> {
        let tree = crate::runtime_data_policy::DataReview::default()
            .canonical(&self.library.user_dir(port_id))?;
        Ok(crate::signed_catalog::digest(&serde_json::to_vec(&tree)?))
    }
    pub fn create_backup(&self, port_id: &str) -> Result<BackupRecord> {
        let activity = self.library.begin_activity(
            ActivityOperation::Backup,
            ActivityTargetKind::Port,
            Some(port_id),
        )?;
        let result: Result<BackupRecord> = (|| {
            self.catalog.port(port_id)?;
            let _operation = self.library.try_lock_port(port_id, "backup")?;
            crate::profile_file_preservation::require_idle(&self.library, port_id)?;
            // An interrupted retention prune must not block a player's own backup.
            self.resume_pending_backup_deletions(port_id);
            self.require_completed_backup_deletion(port_id)?;
            self.collect_active_user_data_if_launched(port_id)?;
            let backup = self.create_backup_locked(port_id)?;
            self.record_native_settings_backup(&backup)?;
            Ok(backup)
        })();
        self.finish_activity(activity, result)
    }

    pub(super) fn create_backup_locked(&self, port_id: &str) -> Result<BackupRecord> {
        self.create_backup_snapshot(port_id, None, None, UnknownFileScope::Explicit, None)
    }

    /// A safety snapshot before a recovery that sizes its capacity review for
    /// the caps: past one it holds, as explicit backups did before the owner
    /// decision of November 15, 2026.
    pub(super) fn create_capped_safety_backup_locked(&self, port_id: &str) -> Result<BackupRecord> {
        self.create_backup_snapshot(port_id, None, None, UnknownFileScope::CappedSafety, None)
    }

    /// The safety backup before a restore replaces canonical data. Restore
    /// deletes no unknown file, so past a cap this copies none of them.
    pub(super) fn create_restore_safety_backup_locked(
        &self,
        port_id: &str,
    ) -> Result<BackupRecord> {
        self.create_backup_snapshot(port_id, None, None, UnknownFileScope::Automatic, None)
    }

    /// Publish an ordinary snapshot of current canonical data with a reviewed
    /// change applied to a private copy inside the unpublished backup stage.
    /// Canonical data is not modified; an interrupted stage keeps the existing
    /// unpublished-stage recovery semantics and is never restorable.
    pub(super) fn create_overlay_backup_locked(
        &self,
        port_id: &str,
        overlay: &SnapshotOverlay<'_>,
    ) -> Result<BackupRecord> {
        self.create_backup_snapshot(
            port_id,
            None,
            Some(overlay),
            UnknownFileScope::Automatic,
            None,
        )
    }

    /// Before removal, keep the unknown player-side files of every version,
    /// which removal would otherwise delete with the version folders. Returns
    /// `None` when there are none; declared data is preserved by removal itself.
    pub(super) fn create_removal_safety_backup_locked(
        &self,
        port_id: &str,
    ) -> Result<Option<BackupRecord>> {
        // One selection, so identical copies are hashed once more, not twice.
        let selection = self.backup_unknown_files(port_id, UnknownFileScope::Removal)?;
        if selection.files.is_empty() {
            return Ok(None);
        }
        self.create_backup_snapshot(
            port_id,
            None,
            None,
            UnknownFileScope::Removal,
            Some(selection),
        )
        .map(Some)
    }

    fn create_backup_snapshot(
        &self,
        port_id: &str,
        label: Option<crate::AutomaticSnapshotLabel>,
        overlay: Option<&SnapshotOverlay<'_>>,
        unknown_scope: UnknownFileScope,
        selection: Option<unknown_files::UnknownFileSelection>,
    ) -> Result<BackupRecord> {
        self.require_generated_cache_outputs_unchanged(port_id)?;
        let source = self.library.user_dir(port_id);
        let source_exists = source.is_dir();
        let selection = match selection {
            Some(selection) => selection,
            None => self.backup_unknown_files(port_id, unknown_scope)?,
        };
        let unknown = selection.files;
        let unknown_duplicates = selection.duplicates;
        if !unknown.is_empty()
            && matches!(
                unknown_scope,
                UnknownFileScope::Explicit | UnknownFileScope::Removal
            )
        {
            // Uncapped unknown files need room: the whole backup must fit,
            // saves and settings as well as the unknown files it stores. A
            // backup of saves alone keeps its earlier behaviour.
            let data_bytes = if source_exists {
                unknown_files::tree_bytes(&source)?
            } else {
                0
            };
            unknown_files::require_space(self.library.root(), &unknown, data_bytes)?;
        }
        let unknown_files_left_in_place_v1 =
            (selection.left_in_place > 0).then_some(selection.left_in_place);
        if !source_exists && unknown.is_empty() {
            return Err(no_persistent_data(port_id));
        }
        // Both callers have successfully collected the active runtime under the
        // port lock. A catalog pin cannot supply this producer observation.
        let producer = self.guarded_backup_producer(port_id)?;
        let partitioned_policy = crate::archive_data::snapshot_policy(&source)?;

        let parent = self.library.backups_dir().join(port_id);
        refuse_symlink_ancestors(&parent)?;
        fs::create_dir_all(&parent)?;
        refuse_symlink_ancestors(&parent)?;
        let temporary = tempfile::Builder::new()
            .prefix(".backup-")
            .tempdir_in(&parent)?;
        let staging_path = temporary.path().to_path_buf();
        let mut temporary = Some(temporary);
        let result = (|| {
            let staging_name = staging_path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| PortcoveError::state("private backup staging name is not Unicode"))?
                .to_owned();
            let backup_id = Uuid::new_v4().to_string();
            let marker_path = staging_path.join(BACKUP_PREPARATION_MARKER);
            let mut marker_file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&marker_path)?;
            serde_json::to_writer_pretty(
                &mut marker_file,
                &BackupPreparationMarker {
                    schema_version: 1,
                    backup_id: backup_id.clone(),
                    port_id: port_id.into(),
                    staging_name: staging_name.clone(),
                },
            )?;
            marker_file.write_all(b"\n")?;
            marker_file.sync_all()?;
            drop(marker_file);
            self.faults
                .check(LifecycleFaultPoint::BackupStagingCreated)?;
            let mut stats = BackupStats::default();
            if let Some(overlay) = overlay {
                let merged = staging_path.join("overlay");
                copy_backup_tree(&source, &merged, &source, &mut BackupStats::default())?;
                overlay(&merged)?;
                copy_backup_tree(&merged, &staging_path.join("data"), &merged, &mut stats)?;
                fs::remove_dir_all(&merged)?;
            } else if !source_exists {
                // Only unknown files remain to protect; restore sees no saves.
                fs::create_dir(staging_path.join("data"))?;
            } else {
                copy_backup_tree(&source, &staging_path.join("data"), &source, &mut stats)?;
            }
            // Only a backup where copies collapsed needs the v2 index; any
            // other keeps the layout older readers count (T2-1b review L1).
            let (unknown_files_v1, unknown_files_v2) = if !unknown_duplicates.is_empty() {
                (
                    None,
                    unknown_files::copy_removal_area(&staging_path, &unknown, &unknown_duplicates)?,
                )
            } else {
                (unknown_files::copy_area(&staging_path, &unknown)?, None)
            };
            self.faults.check(LifecycleFaultPoint::BackupDataCopied)?;
            if self.guarded_backup_producer(port_id)? != producer
                || crate::archive_data::snapshot_policy(&source)? != partitioned_policy
            {
                return Err(PortcoveError::conflict(
                    "backup producing installation changed while copying",
                ));
            }
            if stats.file_count == 0 && unknown_files_v1.is_none() && unknown_files_v2.is_none() {
                return Err(no_persistent_data(port_id));
            }
            // Publish only data that the existing restore review can interpret.
            crate::runtime_data_policy::DataReview::default()
                .canonical(&staging_path.join("data"))?;

            let BackupStats {
                file_count,
                size,
                hasher,
                metadata_hasher,
            } = stats;
            let now = Library::now();
            // Order against the recorded backup history only: a version change
            // of an install whose port left the catalog still takes its
            // automatic snapshot (#9749), and ordering needs no current port.
            let operations = OperationStore::new(self.library.clone()).all()?;
            let created_at = self
                .backup_history_with_operations(port_id, &operations)?
                .backups
                .first()
                .map_or(now, |latest| now.max(latest.created_at.saturating_add(1)));
            let manifest = BackupManifest {
                id: backup_id,
                port_id: port_id.into(),
                staging_name: Some(staging_name),
                created_at,
                file_count,
                size,
                sha256: guarded_archive::content_digest(
                    hasher,
                    producer.as_ref().map(|p| p.archive_sha256.as_str()),
                    partitioned_policy.as_deref(),
                )?,
                metadata_sha256: Some(hex::encode(metadata_hasher.finalize())),
                partitioned_data_v1: partitioned_policy.clone(),
                automatic_v1: label,
                guarded_archive_v1: producer.map(|p| p.archive_sha256),
                unknown_files_v1,
                unknown_files_v2,
                unknown_files_left_in_place_v1,
            };
            let final_path = parent.join(&manifest.id);
            let manifest_path = staging_path.join("backup.json");
            let mut manifest_file = fs::File::create(&manifest_path)?;
            serde_json::to_writer_pretty(&mut manifest_file, &manifest)?;
            manifest_file.write_all(b"\n")?;
            manifest_file.sync_all()?;
            drop(manifest_file);
            self.faults
                .check(LifecycleFaultPoint::BackupManifestSynced)?;
            crate::runtime_data_policy::refuse_sensitive_tree(&staging_path)?;
            fs::remove_file(marker_path)?;
            let directory_sync = prepare_backup_publication(
                self.library.root(),
                &self.library.backups_dir(),
                &parent,
                &staging_path,
            )?;
            let staging_path = temporary.take().expect("owned backup stage").keep();
            self.faults.check(LifecycleFaultPoint::BackupStagingKept)?;
            crate::runtime_data_policy::refuse_sensitive_tree(&staging_path)?;
            publish_backup_directory(&staging_path, &final_path, &parent, directory_sync)?;
            self.faults.check(LifecycleFaultPoint::BackupPublished)?;
            let record = backup_record(manifest, final_path);
            self.qualify_legacy_backup(&record)?;
            Ok(record)
        })();
        if result.is_err()
            && crate::runtime_data_policy::refuse_sensitive_tree(&staging_path).is_err()
            && let Some(temporary) = temporary.take()
        {
            let _ = temporary.keep();
        }
        result
    }

    pub fn list_backups(&self, port_id: &str) -> Result<BackupInventory> {
        self.catalog.port(port_id)?;
        let operations = OperationStore::new(self.library.clone()).all()?;
        self.list_backups_with_operations(port_id, &operations)
    }

    pub(super) fn list_backups_with_operations(
        &self,
        port_id: &str,
        operations: &[LifecycleOperation],
    ) -> Result<BackupInventory> {
        let port = self.catalog.port(port_id)?;
        let status = self.library.status(port_id, super::default_channel(port))?;
        let mut history = self.backup_history_with_operations(port_id, operations)?;
        self.project_legacy_backup_reviews(&status, &mut history.backups)?;
        Ok(BackupInventory {
            port_id: port_id.into(),
            protection: Some(self.player_data_protection(port, &status, &history.backups)?),
            restore_assessment: self.backup_restore_assessment(port_id, operations, &history),
            create_assessment: self.backup_create_assessment(
                port_id,
                operations,
                status.active.as_ref(),
            ),
            state: history.state,
            backups: history.backups,
            problems: history.problems,
        })
    }

    pub(super) fn backup_history_with_operations(
        &self,
        port_id: &str,
        operations: &[LifecycleOperation],
    ) -> Result<BackupHistory> {
        let parent = self.library.backups_dir().join(port_id);
        let pending_deletions = operations
            .iter()
            .filter(|operation| {
                operation.port_id == port_id
                    && operation.kind == LifecycleOperationKind::DeleteBackup
            })
            .collect::<Vec<_>>();
        let pending_paths = pending_deletions
            .iter()
            .filter_map(|operation| operation.paths.quarantine.as_ref())
            .collect::<HashSet<_>>();
        let mut problems = pending_deletions
            .iter()
            .filter(|operation| !self.deletion_finishes_on_next_action(operation))
            .map(|operation| BackupProblem {
                kind: BackupProblemKind::RecoveryRequired,
                backup_id: operation
                    .paths
                    .final_path
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .and_then(|name| name.to_str())
                    .map(str::to_owned),
                operation_id: Some(operation.id.clone()),
                path: operation
                    .paths
                    .quarantine
                    .clone()
                    .or_else(|| operation.paths.final_path.clone())
                    .unwrap_or_else(|| parent.clone()),
                message: operation
                    .last_error
                    .clone()
                    .unwrap_or_else(|| format!("backup deletion is paused at {}", operation.phase)),
                proposed_action:
                    "restart Portcove to retry recovery; review doctor output if it remains".into(),
            })
            .collect::<Vec<_>>();
        if let Err(error) = refuse_symlink_ancestors(&parent) {
            problems.push(BackupProblem {
                kind: BackupProblemKind::RecoveryRequired,
                backup_id: None,
                operation_id: None,
                path: parent.clone(),
                message: error.message,
                proposed_action: "restore the owned backup directory after review".into(),
            });
            return Ok(BackupHistory {
                state: BackupInventoryState::RecoveryRequired,
                backups: Vec::new(),
                problems,
            });
        }
        let parent_metadata = match fs::symlink_metadata(&parent) {
            Ok(metadata) => Some(metadata),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                problems.push(backup_problem(
                    BackupProblemKind::UnreadableManifest,
                    None,
                    parent.clone(),
                    format!("backup directory could not be read: {error}"),
                ));
                return Ok(BackupHistory {
                    state: backup_inventory_state(&problems),
                    backups: Vec::new(),
                    problems,
                });
            }
        };
        if parent_metadata.is_none() {
            let state = backup_inventory_state(&problems);
            return Ok(BackupHistory {
                state,
                backups: Vec::new(),
                problems,
            });
        }
        if !parent_metadata.is_some_and(|metadata| metadata.is_dir()) {
            problems.push(backup_problem(
                BackupProblemKind::UnsupportedEntry,
                None,
                parent.clone(),
                "backup root is not an owned directory".into(),
            ));
            return Ok(BackupHistory {
                state: backup_inventory_state(&problems),
                backups: Vec::new(),
                problems,
            });
        }
        let mut backups = Vec::new();
        let entries = match fs::read_dir(&parent) {
            Ok(entries) => entries,
            Err(error) => {
                problems.push(backup_problem(
                    BackupProblemKind::UnreadableManifest,
                    None,
                    parent.clone(),
                    format!("backup directory could not be listed: {error}"),
                ));
                return Ok(BackupHistory {
                    state: backup_inventory_state(&problems),
                    backups,
                    problems,
                });
            }
        };
        // Only an idle port lock can establish that a private stage is no
        // longer being written. Keep the probe guard through the scan so a
        // new backup cannot start between classification and readback.
        let mut staging_lock = None;
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    problems.push(backup_problem(
                        BackupProblemKind::UnreadableManifest,
                        None,
                        parent.clone(),
                        format!("backup entry could not be read: {error}"),
                    ));
                    continue;
                }
            };
            let path = entry.path();
            let directory_id = match entry.file_name().into_string() {
                Ok(directory_id) => directory_id,
                Err(_) => {
                    problems.push(backup_problem(
                        BackupProblemKind::UnsupportedEntry,
                        None,
                        path,
                        "backup path is not valid Unicode".into(),
                    ));
                    continue;
                }
            };
            if directory_id.starts_with(".backup-") {
                if staging_lock.is_none() {
                    staging_lock = Some(self.library.try_probe_port_lock(port_id));
                }
                let lock = staging_lock.as_ref().expect("probe state was just set");
                match lock {
                    Ok(Some(_guard)) => problems.push(staged_backup_problem(port_id, &path)),
                    Ok(None) => {} // Live port work may still own this stage.
                    Err(error) => problems.push(BackupProblem {
                        kind: BackupProblemKind::RecoveryRequired,
                        backup_id: None,
                        operation_id: None,
                        path,
                        message: format!(
                            "private backup preparation ownership could not be checked: {}",
                            error.message
                        ),
                        proposed_action:
                            "preserve this path and inspect the port lock before any recovery"
                                .into(),
                    }),
                }
                continue;
            }
            if directory_id.starts_with('.') {
                if !pending_paths.contains(&path) {
                    problems.push(BackupProblem {
                        kind: BackupProblemKind::RecoveryRequired,
                        backup_id: None,
                        operation_id: None,
                        path,
                        message: "private backup recovery data has no matching lifecycle record"
                            .into(),
                        proposed_action: "review with portcove doctor; do not delete it manually"
                            .into(),
                    });
                }
                continue;
            }
            if !matches!(
                Uuid::parse_str(&directory_id),
                Ok(parsed) if parsed.to_string() == directory_id
            ) {
                problems.push(backup_problem(
                    BackupProblemKind::IdentityMismatch,
                    Some(directory_id),
                    path,
                    "backup directory name is not a canonical backup ID".into(),
                ));
                continue;
            }
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(error) => {
                    problems.push(backup_problem(
                        BackupProblemKind::UnreadableManifest,
                        Some(directory_id),
                        path,
                        format!("backup entry metadata could not be read: {error}"),
                    ));
                    continue;
                }
            };
            if !file_type.is_dir() || file_type.is_symlink() {
                problems.push(backup_problem(
                    BackupProblemKind::UnsupportedEntry,
                    Some(directory_id),
                    path,
                    "backup entry is not an owned directory".into(),
                ));
                continue;
            }
            match read_backup_manifest(&path, port_id, &directory_id) {
                Ok(manifest) => backups.push(backup_record(manifest, path)),
                Err(error) => {
                    let kind = backup_problem_kind(&error);
                    problems.push(backup_problem(
                        kind,
                        Some(directory_id),
                        path,
                        error.message,
                    ));
                }
            }
        }
        backups.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        problems.sort_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then_with(|| left.operation_id.cmp(&right.operation_id))
        });
        Ok(BackupHistory {
            state: backup_inventory_state(&problems),
            backups,
            problems,
        })
    }

    fn backup_restore_assessment(
        &self,
        port_id: &str,
        operations: &[LifecycleOperation],
        history: &BackupHistory,
    ) -> PortActionAssessment {
        use crate::PortActionAvailability as Availability;
        use PortActionReason as Reason;
        let decision = |availability, reason| PortActionAssessment {
            action: PortAction::BackupRestore,
            availability,
            reason,
            definition: None,
            restriction: None,
        };
        if operations.iter().any(|operation| {
            operation.port_id == port_id
                && ((operation.kind == LifecycleOperationKind::DeleteBackup
                    && !self.deletion_finishes_on_next_action(operation))
                    || (operation.kind == LifecycleOperationKind::Restore
                        && operation.phase != LifecyclePhase::Preparing))
        }) {
            return decision(Availability::Held, Reason::RecoveryRequired);
        }
        if history.state == BackupInventoryState::RecoveryRequired {
            return decision(Availability::Held, Reason::UnsafeData);
        }
        let backup_root = self.library.backups_dir().join(port_id);
        if history.problems.iter().any(|problem| {
            problem.backup_id.is_none()
                && problem.path == backup_root
                && problem.kind == BackupProblemKind::UnsupportedEntry
        }) {
            return decision(Availability::Held, Reason::UnsafeData);
        }
        // A backup holding only unknown player-side files has no saves to
        // restore (#5359); it is not a usable restore source.
        if history.backups.iter().all(|backup| backup.file_count == 0) {
            // A failed root/entry read cannot establish that no usable backup
            // exists. Damaged identified snapshots remain separate evidence.
            if history.problems.iter().any(|problem| {
                problem.backup_id.is_none() && problem.kind == BackupProblemKind::UnreadableManifest
            }) {
                return decision(Availability::Held, Reason::UnreadableData);
            }
            return decision(Availability::Waiting, Reason::MissingBackup);
        }
        let user_root = self.library.user_dir(port_id);
        if refuse_symlink_ancestors(&user_root).is_err() {
            return decision(Availability::Held, Reason::UnsafeData);
        }
        match fs::symlink_metadata(&user_root) {
            Ok(metadata) if !metadata.is_dir() => decision(Availability::Held, Reason::UnsafeData),
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                decision(Availability::Held, Reason::UnreadableData)
            }
            _ => decision(Availability::Allowed, Reason::Available),
        }
    }

    fn backup_create_assessment(
        &self,
        port_id: &str,
        operations: &[LifecycleOperation],
        active: Option<&InstallRecord>,
    ) -> PortActionAssessment {
        use crate::PortActionAvailability as Availability;
        use PortActionReason as Reason;
        let decision = |availability, reason| PortActionAssessment {
            action: PortAction::BackupCreate,
            availability,
            reason,
            definition: None,
            restriction: None,
        };
        if operations.iter().any(|operation| {
            operation.port_id == port_id
                && operation.kind == LifecycleOperationKind::DeleteBackup
                && !self.deletion_finishes_on_next_action(operation)
        }) {
            return decision(Availability::Held, Reason::RecoveryRequired);
        }
        let result: Result<bool> = (|| {
            let backup_root = self.library.backups_dir().join(port_id);
            refuse_symlink_ancestors(&backup_root)?;
            if backup_root.exists() && !backup_root.is_dir() {
                return Err(PortcoveError::conflict(
                    "owned backup root is not a directory",
                ));
            }
            let user_root = self.library.user_dir(port_id);
            refuse_symlink_ancestors(&user_root)?;
            if user_root.exists() && !user_root.is_dir() {
                return Err(PortcoveError::conflict(
                    "owned data root is not a directory",
                ));
            }
            let mut replaced = Vec::new();
            let mut scan = BackupDataScan::default();
            if let Some(active) = active {
                let marker = active.path.join(super::LAUNCH_MARKER);
                refuse_symlink_ancestors(&marker)?;
                if marker.is_file() {
                    if operations.iter().any(|operation| {
                        operation.port_id == port_id
                            && operation.kind == LifecycleOperationKind::Restore
                            && operation.phase != LifecyclePhase::Preparing
                    }) {
                        return Err(PortcoveError::conflict(
                            "save collection awaits restore recovery",
                        )
                        .detail("backup_assessment", "recovery_required"));
                    }
                    let contract = self.persistence_contract_for_install(active)?;
                    let port = contract.port;
                    let persistent_root = self.persistence_root(&port, &active.path)?;
                    if contract.regaiden_graphics_exports {
                        let relative = crate::managed_shared_preferences::GRAPHICS_EXPORTS;
                        if scan.collectible_has_files(
                            &persistent_root.join(relative),
                            &user_root.join(relative),
                            0,
                        )? {
                            return Ok(true);
                        }
                    }
                    let entries = crate::archive_data::entries(
                        &port,
                        contract.archive_sha256.as_deref(),
                        &persistent_root,
                        &user_root,
                    )?;
                    if !contract.writes_directly {
                        for entry in entries {
                            let relative = entry.relative;
                            crate::archive::validate_relative_path(&relative, false)?;
                            replaced.push(
                                entry
                                    .canonical
                                    .strip_prefix(&user_root)
                                    .map_err(|_| {
                                        PortcoveError::state("data mapping escaped canonical root")
                                    })?
                                    .to_path_buf(),
                            );
                            if scan.collectible_has_files(
                                &persistent_root.join(&relative),
                                &entry.canonical,
                                0,
                            )? {
                                return Ok(true);
                            }
                        }
                    }
                }
            }
            scan.has_files(&user_root, &replaced)
        })();
        match result {
            Ok(true) => decision(Availability::Allowed, Reason::Available),
            Ok(false) => decision(Availability::Waiting, Reason::MissingData),
            Err(error)
                if error
                    .details
                    .get("backup_assessment")
                    .is_some_and(|reason| reason == "recovery_required") =>
            {
                decision(Availability::Held, Reason::RecoveryRequired)
            }
            Err(error)
                if matches!(
                    error.code,
                    crate::ErrorCode::Conflict
                        | crate::ErrorCode::Usage
                        | crate::ErrorCode::Verification
                ) =>
            {
                decision(Availability::Held, Reason::UnsafeData)
            }
            Err(error) if error.code == crate::ErrorCode::Unsupported => {
                decision(Availability::Held, Reason::AssessmentIncomplete)
            }
            Err(_) => decision(Availability::Held, Reason::UnreadableData),
        }
    }

    fn restore_target_sha256(&self, port_id: &str) -> Result<String> {
        let mut connection = self.library.connection()?;
        let snapshot = connection.transaction()?;
        let roles: Option<(Option<String>, Option<String>)> = snapshot
            .query_row(
                "SELECT active_install_id, previous_install_id FROM port_settings WHERE port_id=?1",
                [port_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let mut installs = Library::installs_for_port_from(&snapshot, port_id)?;
        installs.sort_by(|left, right| left.id.cmp(&right.id));
        let external = Library::external_runtime_with_port_from(&snapshot, port_id)?
            .map(|(runtime, _)| runtime);
        let setup = crate::profile::selection(&snapshot, port_id)?;
        Ok(crate::signed_catalog::digest(&serde_json::to_vec(&(
            port_id,
            self.library.user_dir(port_id),
            roles.unwrap_or_default(),
            installs,
            external,
            setup,
        ))?))
    }

    pub fn preview_backup_action(
        &self,
        port_id: &str,
        backup_id: &str,
        action: BackupAction,
    ) -> Result<BackupActionPreview> {
        self.catalog.port(port_id)?;
        let mut restore_target_sha256 = None;
        if action == BackupAction::Restore {
            crate::profile_file_preservation::require_idle(&self.library, port_id)?;
            self.require_completed_restore(port_id)?;
            // Read-only: a deletion the restore itself finishes under its port lock
            // does not stop the review; any other one still does.
            if self.has_unfinishable_backup_deletion(port_id)? {
                self.require_completed_backup_deletion(port_id)?;
            }
            restore_target_sha256 = Some(self.restore_target_sha256(port_id)?);
        }
        let backup = self.load_backup(port_id, backup_id)?;
        if action == BackupAction::Restore {
            require_restorable(&backup)?;
        }
        let backup_data = backup.path.join("data");
        let backup_plan = adoption_copy_plan(&backup_data)?;
        if action == BackupAction::Restore {
            let installs = self.retained_persistence_contracts(port_id)?;
            if installs
                .iter()
                .any(|(_, contract)| contract.regaiden_graphics_exports)
            {
                crate::managed_shared_preferences::require_graphics_export_directory(&backup_data)?;
            }
        }
        let user_root = self.library.user_dir(port_id);
        let current_user_data_exists = user_root.exists();
        if current_user_data_exists && !user_root.is_dir() {
            return Err(PortcoveError::conflict(format!(
                "persistent data root is not a directory: {}",
                user_root.display()
            )));
        }
        let user_plan = if action == BackupAction::Restore && current_user_data_exists {
            Some(adoption_copy_plan(&user_root)?)
        } else {
            None
        };
        let mut preview_sha256 =
            backup_action_fingerprint(action, &backup, &backup_plan, user_plan.as_ref())?;
        let collectible = if let Some(target) = &restore_target_sha256 {
            let runtime = self.collectible_data_review(port_id)?;
            let canonical = self.canonical_data_review(port_id)?;
            if self.restore_target_sha256(port_id)? != *target {
                return Err(PortcoveError::conflict(
                    "the installation or setup changed during backup review",
                ));
            }
            preview_sha256 = crate::signed_catalog::digest(&serde_json::to_vec(&(
                &preview_sha256,
                &runtime.sha256,
                canonical,
                target,
            ))?);
            Some(runtime)
        } else {
            None
        };
        let runtime_safety = if action == BackupAction::Delete {
            self.runtime_safety_binding(&backup)?
        } else {
            None
        };
        if let Some(binding) = &runtime_safety {
            preview_sha256 =
                crate::signed_catalog::digest(&serde_json::to_vec(&(&preview_sha256, binding))?);
        }
        Ok(BackupActionPreview {
            action,
            backup,
            current_user_data_exists: current_user_data_exists
                || collectible
                    .as_ref()
                    .is_some_and(|review| review.files_after_collection),
            safety_backup_will_be_created: action == BackupAction::Restore
                && collectible
                    .as_ref()
                    .is_some_and(|review| review.files_after_collection),
            retained_runtime_copy_will_be_deleted: action == BackupAction::Delete
                && runtime_safety.is_some(),
            preview_sha256,
            restore_target_sha256,
        })
    }

    pub fn authorize_backup_action(
        &self,
        port_id: &str,
        backup_id: &str,
        action: BackupAction,
        expected_preview_sha256: &str,
    ) -> Result<crate::DestructiveAuthorization> {
        validate_reviewed_fingerprint("backup action", expected_preview_sha256)?;
        self.library.issue_authorization(
            action.authorization_action(),
            &backup_authorization_target(port_id, backup_id),
            expected_preview_sha256,
        )
    }

    pub(crate) fn validate_restore_operation(
        &self,
        operation: &LifecycleOperation,
    ) -> Result<RestoreOperation> {
        self.catalog.port(&operation.port_id)?;
        RestoreOperation::validate_envelope(operation)?;
        let recovery = self.library.recovery_dir().join(&operation.id);
        let user = self.library.user_dir(&operation.port_id);
        let previous = recovery.join("previous-data");
        if operation.paths.staging.as_ref() != Some(&recovery)
            || operation.paths.final_path.as_ref() != Some(&user)
            || operation.paths.quarantine.as_ref() != Some(&previous)
        {
            return Err(PortcoveError::conflict(
                "backup restore paths do not match the recorded library and operation identity",
            ));
        }
        let input_manifest = guarded_archive::manifest_input(operation, &recovery)?;
        for path in [&recovery, &user, &previous, &recovery.join("staged-data")] {
            refuse_symlink_ancestors(path)?;
            crate::runtime_data_policy::refuse_sensitive_tree(path)?;
            match fs::symlink_metadata(path) {
                Ok(metadata) if !metadata.is_dir() => {
                    return Err(PortcoveError::conflict(
                        "backup restore path is not a directory",
                    ));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(RestoreOperation {
            id: operation.id.clone(),
            port_id: operation.port_id.clone(),
            phase: match operation.phase {
                LifecyclePhase::Preparing => RestorePhase::Unverified,
                LifecyclePhase::Prepared => RestorePhase::ReadyToPublish,
                LifecyclePhase::PayloadPublished => RestorePhase::Published,
                LifecyclePhase::MetadataCommitted => RestorePhase::Committed,
                LifecyclePhase::CleanupPending => RestorePhase::CleanupPending,
            },
            replaces_existing_data: operation.activate,
            staged_data: recovery.join("staged-data"),
            recovery_root: recovery,
            user_root: user,
            previous_data: previous,
            input_manifest,
        })
    }

    /// Finishes only operation-owned cleanup after the published snapshot and
    /// setup have been checked and synchronized.
    pub(crate) fn finish_restore_cleanup(
        &self,
        store: &OperationStore,
        operation: &mut LifecycleOperation,
    ) -> Result<()> {
        let mut restore = self.validate_restore_operation(operation)?;
        let previous_exists = restore.previous_data.try_exists()?;
        // Legacy unbound committed journals can omit the replacement flag.
        let can_remove_previous = restore.phase == RestorePhase::Committed
            && (restore.replaces_existing_data || restore.input_manifest.is_none());
        if !matches!(
            restore.phase,
            RestorePhase::Committed | RestorePhase::CleanupPending
        ) || !restore.user_root.try_exists()?
            || restore.staged_data.try_exists()?
            || (previous_exists && !can_remove_previous)
        {
            return Err(PortcoveError::conflict(
                "restore cleanup paths do not match the committed operation",
            ));
        }

        if restore.phase == RestorePhase::Committed {
            if previous_exists {
                fs::remove_dir_all(&restore.previous_data)?;
                crate::durability::sync_publication(&restore.recovery_root)?;
            }
            restore.advance(RestorePhase::CleanupPending, operation, store)?;
        } else {
            // Cleanup could already have removed the receipt. The durable phase
            // authorizes finishing private cleanup, never another publication.
            if let Some(input) = &restore.input_manifest
                && input.try_exists()?
            {
                self.require_restore_snapshot_authority(operation, &restore.user_root)?;
            }
            self.require_restore_profile_projection(&operation.port_id, &restore.user_root)?;
        }
        if restore.recovery_root.try_exists()? {
            fs::remove_dir_all(&restore.recovery_root)?;
        }
        store.remove(&operation.id)?;
        Ok(())
    }

    pub fn restore_backup(
        &self,
        port_id: &str,
        backup_id: &str,
        authorization_token: &str,
    ) -> Result<RestoreResult> {
        let activity = self.library.begin_activity(
            ActivityOperation::Restore,
            ActivityTargetKind::Port,
            Some(port_id),
        )?;
        let store = OperationStore::new(self.library.clone());
        let mut lifecycle =
            LifecycleOperation::new(&activity.id, LifecycleOperationKind::Restore, port_id);
        let recovery_root = self.library.recovery_dir().join(&activity.id);
        let staged_data = recovery_root.join("staged-data");
        let previous_data = recovery_root.join("previous-data");
        let user_root = self.library.user_dir(port_id);
        lifecycle.paths.staging = Some(recovery_root.clone());
        lifecycle.paths.final_path = Some(user_root.clone());
        lifecycle.paths.quarantine = Some(previous_data.clone());
        if let Err(error) = self.validate_restore_operation(&lifecycle) {
            return self.finish_activity(activity, Err(error));
        }
        store.put(&mut lifecycle)?;
        let mut abort_uncertain = false;
        let result = (|| {
            self.catalog.port(port_id)?;
            let _operation = self.library.try_lock_port(port_id, "restore-backup")?;
            crate::profile_file_preservation::require_idle(&self.library, port_id)?;
            self.require_completed_restore(port_id)?;
            // An interrupted retention prune must not block restoring saves.
            self.resume_pending_backup_deletions(port_id);
            self.require_completed_backup_deletion(port_id)?;
            let reviewed_runtime = self.collectible_data_review(port_id)?;
            let reviewed_canonical = self.canonical_data_review(port_id)?;
            let reviewed_backup = self.load_backup(port_id, backup_id)?;
            require_restorable(&reviewed_backup)?;
            self.faults
                .check(LifecycleFaultPoint::RestoreManifestRecordLoaded)?;
            let manifest_path = reviewed_backup.path.join("backup.json");
            let reviewed_manifest =
                crate::path::read_bounded_regular(&manifest_path, BACKUP_MANIFEST_MAX_BYTES)?;
            let manifest: BackupManifest = serde_json::from_slice(&reviewed_manifest)?;
            if manifest.id != reviewed_backup.id
                || manifest.port_id != reviewed_backup.port_id
                || manifest.created_at != reviewed_backup.created_at
                || manifest.file_count != reviewed_backup.file_count
                || manifest.size != reviewed_backup.size
                || manifest.sha256 != reviewed_backup.sha256
            {
                return Err(PortcoveError::conflict(
                    "backup manifest changed while preparing review; preserve it and review the restore again",
                ));
            }
            let require_reviewed_manifest = || -> Result<()> {
                if crate::path::read_bounded_regular(&manifest_path, BACKUP_MANIFEST_MAX_BYTES)?
                    != reviewed_manifest
                {
                    return Err(PortcoveError::conflict(
                        "backup manifest changed after review; preserve it and review the restore again",
                    ));
                }
                Ok(())
            };
            self.library.consume_authorization_with_state(
                authorization_token,
                BackupAction::Restore.authorization_action(),
                &backup_authorization_target(port_id, backup_id),
                || {
                    let current = self
                        .preview_backup_action(port_id, backup_id, BackupAction::Restore)?
                        .preview_sha256;
                    require_reviewed_manifest()?;
                    Ok(current)
                },
            )?;
            // This exact manifest participated in the accepted read-only review.
            // A later removal of metadata_sha256 cannot grant historical semantics.
            let restored_backup = reviewed_backup;

            if user_root.exists() && !user_root.is_dir() {
                return Err(PortcoveError::conflict(format!(
                    "persistent data root is not a directory: {}",
                    user_root.display()
                )));
            }
            let user_parent = user_root.parent().ok_or_else(|| {
                PortcoveError::state(format!(
                    "persistent data root has no parent: {}",
                    user_root.display()
                ))
            })?;
            fs::create_dir_all(user_parent)?;
            let source_data = restored_backup.path.join("data");
            let mut stats = BackupStats::default();
            self.faults.check(LifecycleFaultPoint::RestoreAuthorized)?;
            require_reviewed_manifest()?;
            copy_backup_tree(&source_data, &staged_data, &source_data, &mut stats)?;
            verify_backup_stats(
                &restored_backup,
                stats,
                manifest.metadata_sha256.as_deref(),
                manifest.guarded_archive_v1.as_deref(),
                manifest.partitioned_data_v1.as_deref(),
            )?;
            require_reviewed_manifest()?;
            if self.collectible_data_review(port_id)? != reviewed_runtime
                || self.canonical_data_review(port_id)? != reviewed_canonical
            {
                return Err(PortcoveError::conflict(
                    "player data changed while validating the backup; review the restore again",
                ));
            }
            self.preflight_psx_mod_restores(port_id, &staged_data)?;
            self.require_restore_profile_projection(port_id, &staged_data)?;
            self.require_direct_backup_snapshot(
                port_id,
                &staged_data,
                manifest.guarded_archive_v1.as_deref(),
                manifest.partitioned_data_v1.as_deref(),
            )?;
            self.collect_active_user_data_if_launched(port_id)?;
            let collected_canonical = self.canonical_data_review(port_id)?;

            let safety_backup = if user_root.exists() {
                match self.create_restore_safety_backup_locked(port_id) {
                    Ok(backup) => Some(backup),
                    Err(error) if error.code == crate::ErrorCode::NotFound => None,
                    Err(error) => return Err(error),
                }
            } else {
                None
            };
            lifecycle.activate = user_root.exists();
            let settings_deletion = self.prepare_restore_settings_deletion(
                &lifecycle,
                &staged_data,
                &user_root,
                manifest.partitioned_data_v1.as_deref(),
                &restored_backup,
                &reviewed_manifest,
            )?;
            self.retain_restore_manifest(&mut lifecycle, &reviewed_manifest, settings_deletion)?;
            let mut restore = self.validate_restore_operation(&lifecycle)?;
            let require_reviewed_data = |operation: &LifecycleOperation| -> Result<()> {
                require_reviewed_manifest()?;
                self.require_restore_snapshot_authority(operation, &staged_data)?;
                self.preflight_psx_mod_restores(port_id, &staged_data)?;
                self.require_restore_profile_projection(port_id, &staged_data)?;
                if user_root.try_exists()? {
                    self.require_restore_profile_projection(port_id, &user_root)?;
                }
                if self.collectible_data_review(port_id)? != reviewed_runtime
                    || self.canonical_data_review(port_id)? != collected_canonical
                {
                    return Err(PortcoveError::conflict(
                        "Player data changed while preparing the restore. Current files and the safety backup remain recoverable; review the restore again.",
                    ));
                }
                Ok(())
            };
            require_reviewed_data(&lifecycle)?;
            restore.advance(RestorePhase::ReadyToPublish, &mut lifecycle, &store)?;
            self.faults.check(LifecycleFaultPoint::RestorePrepared)?;
            let final_review = self
                .validate_restore_operation(&lifecycle)
                .and_then(|_| require_reviewed_data(&lifecycle));
            if let Err(refusal) = final_review {
                if let Err(error) =
                    restore.abandon_before_publication(&mut lifecycle, &store, &refusal.message)
                {
                    abort_uncertain = true;
                    return Err(error
                        .detail("recovery_directory", recovery_root.display().to_string())
                        .detail("restore_cancellation", "not_confirmed")
                        .detail("refusal", refusal.message));
                }
                return Err(refusal);
            }
            if restore.replaces_existing_data {
                fs::rename(&user_root, &previous_data)?;
            }
            if let Err(error) = fs::rename(&staged_data, &user_root) {
                if restore.replaces_existing_data {
                    let _ = fs::rename(&previous_data, &user_root);
                }
                return Err(error.into());
            }
            restore.advance(RestorePhase::Published, &mut lifecycle, &store)?;
            self.faults.check(LifecycleFaultPoint::RestorePublished)?;
            self.validate_restore_operation(&lifecycle)?;
            self.require_restore_snapshot_authority(&lifecycle, &user_root)?;
            self.require_restore_profile_projection(port_id, &user_root)?;
            if previous_data.try_exists()? {
                self.require_restore_profile_projection(port_id, &previous_data)?;
            }
            self.synchronize_restored_user_data(port_id)?;
            self.finish_restore_settings_deletion(
                &lifecycle,
                &previous_data,
                &user_root,
                restore.input_manifest.as_deref(),
            )?;
            restore.advance(RestorePhase::Committed, &mut lifecycle, &store)?;
            self.finish_restore_cleanup(&store, &mut lifecycle)?;
            Ok(RestoreResult {
                restored_backup,
                safety_backup,
            })
        })();
        // An ambiguous abort must never be overwritten by a stale in-memory
        // Prepared envelope or cleaned up as confirmed.
        if let Err(error) = &result
            && !abort_uncertain
        {
            if lifecycle.phase == LifecyclePhase::Preparing
                && self.validate_restore_operation(&lifecycle).is_ok()
            {
                let _ = fs::remove_dir_all(&recovery_root);
                let _ = store.remove(&lifecycle.id);
            } else {
                lifecycle.last_error = Some(error.message.clone());
                let _ = store.put(&mut lifecycle);
            }
        }
        self.finish_activity(activity, result)
    }

    pub fn delete_backup(
        &self,
        port_id: &str,
        backup_id: &str,
        authorization_token: &str,
    ) -> Result<BackupRecord> {
        self.delete_backup_inner(port_id, backup_id, Some(authorization_token))
    }

    /// Retention only. The caller holds the port lock, and only a snapshot that
    /// carries the automatic label can be removed this way, so a manual one is
    /// never pruned even if its identifier is supplied by mistake.
    pub(super) fn delete_automatic_backup_locked(
        &self,
        port_id: &str,
        backup_id: &str,
    ) -> Result<BackupRecord> {
        self.delete_backup_inner(port_id, backup_id, None)
    }

    fn delete_backup_inner(
        &self,
        port_id: &str,
        backup_id: &str,
        authorization_token: Option<&str>,
    ) -> Result<BackupRecord> {
        let activity = self.library.begin_activity(
            ActivityOperation::DeleteBackup,
            ActivityTargetKind::Port,
            Some(port_id),
        )?;
        let store = OperationStore::new(self.library.clone());
        let mut lifecycle =
            LifecycleOperation::new(&activity.id, LifecycleOperationKind::DeleteBackup, port_id);
        let mut result: Result<BackupRecord> = (|| {
            self.catalog.port(port_id)?;
            // Retention runs under the version change's own port lock.
            let _operation = match authorization_token {
                Some(_) => Some(self.library.try_lock_port(port_id, "delete-backup")?),
                None => None,
            };
            if authorization_token.is_some() {
                // Retention already finished pending deletions before its snapshot.
                self.resume_pending_backup_deletions(port_id);
            }
            self.require_completed_backup_deletion(port_id)?;
            let candidate = self.load_backup(port_id, backup_id)?;
            if authorization_token.is_none() && candidate.automatic.is_none() {
                return Err(PortcoveError::state(
                    "only an automatic snapshot can be removed by retention",
                ));
            }
            let deletion_binding = self.runtime_safety_binding(&candidate)?;
            if let Some(token) = authorization_token {
                let locked_preview =
                    self.preview_backup_action(port_id, backup_id, BackupAction::Delete)?;
                self.library.consume_authorization(
                    token,
                    BackupAction::Delete.authorization_action(),
                    &backup_authorization_target(port_id, backup_id),
                    &locked_preview.preview_sha256,
                )?;
            }
            let backup = self.load_backup(port_id, backup_id)?;
            let parent = backup.path.parent().ok_or_else(|| {
                PortcoveError::state(format!(
                    "backup path has no parent: {}",
                    backup.path.display()
                ))
            })?;
            refuse_symlink_ancestors(parent)?;
            refuse_symlink_ancestors(&backup.path)?;
            let deleting = parent.join(format!(".deleting-{}", activity.id));
            lifecycle.paths.final_path = Some(backup.path.clone());
            lifecycle.paths.quarantine = Some(deleting.clone());
            lifecycle.phase = LifecyclePhase::Prepared;
            if serde_json::to_value(self.runtime_safety_binding(&backup)?)?
                != serde_json::to_value(&deletion_binding)?
            {
                return Err(PortcoveError::conflict(
                    "runtime safety copy changed after its deletion preview",
                ));
            }
            lifecycle.backup_deletion = deletion_binding;
            let mut deletion = self.validate_backup_deletion_operation(&lifecycle)?;
            store.put(&mut lifecycle)?;
            self.faults
                .check(LifecycleFaultPoint::DeleteBackupPrepared)?;
            self.require_backup_deletion_preimage(
                &backup.path,
                lifecycle.backup_deletion.as_ref(),
            )?;
            crate::durability::rename_noreplace(&backup.path, &deleting)?;
            self.faults
                .check(LifecycleFaultPoint::DeleteBackupQuarantined)?;
            deletion.advance(BackupDeletionPhase::Quarantined, &mut lifecycle, &store)?;
            self.faults
                .check(LifecycleFaultPoint::DeleteBackupDeleting)?;
            refuse_symlink_ancestors(&deleting)?;
            self.delete_backup_owned_tree(&deleting, lifecycle.backup_deletion.as_ref())?;
            self.faults
                .check(LifecycleFaultPoint::DeleteBackupDeleted)?;
            deletion.advance(BackupDeletionPhase::Deleted, &mut lifecycle, &store)?;
            self.faults
                .check(LifecycleFaultPoint::DeleteBackupMetadataCommitted)?;
            self.retire_ghostship_backup_authority(port_id, backup_id)?;
            store.remove(&lifecycle.id)?;
            Ok(backup)
        })();
        if let Err(error) = &mut result
            && lifecycle.phase != LifecyclePhase::Preparing
        {
            let recovery_path = lifecycle
                .paths
                .quarantine
                .as_ref()
                .map_or_else(|| self.library.backups_dir(), PathBuf::from);
            error
                .details
                .insert("backup_state".into(), "recovery_required".into());
            error
                .details
                .insert("recovery_action".into(), "restart_then_doctor".into());
            error
                .details
                .insert("recovery_path".into(), recovery_path.display().to_string());
            error.message = format!(
                "{}; backup recovery is required at {}. Restart Portcove to retry, then review doctor output if it remains",
                error.message,
                recovery_path.display()
            );
            lifecycle.last_error = Some(error.message.clone());
            let _ = store.put(&mut lifecycle);
        }
        self.finish_activity(activity, result)
    }

    /// Takes the automatic snapshot a version change promises, or explains why none
    /// is needed. The caller holds the port lock; `collect_first` gathers the
    /// active version's latest saves when the caller has not already. A snapshot
    /// failure returns an error, so the caller stops before it mutates anything.
    pub(super) fn snapshot_before_version_change(
        &self,
        kind: VersionChangeKind,
        contract_install: &InstallRecord,
        from_version: Option<&str>,
        to_version: &str,
        collect_first: bool,
        overlay: Option<&SnapshotOverlay<'_>>,
    ) -> Result<SnapshotOutcome> {
        let port_id = &contract_install.port_id;
        if !self.library.automatic_snapshots_enabled()? {
            return Ok(SnapshotOutcome::Disabled);
        }
        // The retained definition decides ownership, not today's catalog. If it
        // cannot be read, treat the data as managed: copying Portcove's own saved-data
        // folder is harmless, whereas refusing here could block a rollback, which is
        // the recovery path.
        if self.installed_port(contract_install).is_ok_and(|port| {
            port.presentation.as_ref().is_some_and(|p| {
                p.saves_and_settings == SavesAndSettingsBehavior::ExternalUserOwned
            }) && !crate::Platform::current().is_ok_and(|platform| {
                crate::native_external_profile::z2rs::owns_fallback(&port, platform)
            })
        }) {
            return Ok(SnapshotOutcome::ExternalData);
        }
        let activity = self.library.begin_activity(
            ActivityOperation::Backup,
            ActivityTargetKind::Port,
            Some(port_id),
        )?;
        let result = (|| {
            // A retention prune that was interrupted must not block the player's
            // version change until restart: finish it here, under the same port lock.
            self.resume_pending_backup_deletions(port_id);
            self.require_completed_backup_deletion(port_id)?;
            if collect_first {
                // The snapshot must include what the game wrote most recently.
                self.collect_active_user_data_if_launched(port_id)?;
            }
            let label = AutomaticSnapshotLabel {
                operation: kind,
                from_version: from_version.map(str::to_owned),
                to_version: to_version.to_owned(),
            };
            match self.create_backup_snapshot(
                port_id,
                Some(label),
                overlay,
                UnknownFileScope::Automatic,
                None,
            ) {
                Ok(_) => {
                    let pruned = self.prune_automatic_snapshots(port_id);
                    Ok(SnapshotOutcome::Created { pruned })
                }
                // Nothing to protect yet; this is a recorded skip, not a failure.
                Err(error) if is_no_persistent_data(&error) => Ok(SnapshotOutcome::NoData),
                Err(error) => Err(explain_snapshot_failure(error)),
            }
        })();
        match result {
            Ok(outcome) => {
                self.library.finish_activity_report(
                    &activity.id,
                    ActivityStatus::Succeeded,
                    Some(&outcome.activity_message(kind, from_version, to_version)),
                    None,
                )?;
                Ok(outcome)
            }
            Err(error) => self.finish_activity(activity, Err(error)),
        }
    }

    /// Read-only: whether this pending deletion has already moved its backup out of
    /// view and is expected to be finished, without a judgement call, by the next
    /// backup, restore, deletion or version change. Such a deletion does not hold
    /// those actions. One that a later attempt already failed to finish, and every
    /// other pending deletion, still requires recovery.
    pub(super) fn deletion_finishes_on_next_action(&self, operation: &LifecycleOperation) -> bool {
        operation.kind == LifecycleOperationKind::DeleteBackup
            && operation.backup_deletion.is_none()
            && !operation
                .last_error
                .as_deref()
                .is_some_and(|error| error.starts_with(RESUME_FAILED))
            && self
                .library
                .require_no_ghostship_recovery(&operation.port_id)
                .is_ok()
            && self
                .validate_backup_deletion_operation(operation)
                .is_ok_and(|deletion| {
                    matches!(
                        deletion.phase,
                        BackupDeletionPhase::Quarantined
                            | BackupDeletionPhase::Deleted
                            | BackupDeletionPhase::CleanupPending
                    ) && fs::symlink_metadata(&deletion.original)
                        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
                        // Recovery refuses a quarantine holding an unauthorized
                        // runtime-safety companion; so must this prediction.
                        && (fs::symlink_metadata(&deletion.quarantine).is_err_and(|error| {
                            error.kind() == std::io::ErrorKind::NotFound
                        }) || self
                            .require_backup_deletion_preimage(&deletion.quarantine, None)
                            .is_ok())
                })
    }

    /// Whether any pending deletion of this port still requires recovery.
    fn has_unfinishable_backup_deletion(&self, port_id: &str) -> Result<bool> {
        Ok(OperationStore::new(self.library.clone())
            .all()?
            .iter()
            .any(|operation| {
                operation.port_id == port_id
                    && operation.kind == LifecycleOperationKind::DeleteBackup
                    && !self.deletion_finishes_on_next_action(operation)
            }))
    }

    /// Best-effort completion of this port's unfinished backup deletions through the
    /// existing recovery. A deletion that cannot be completed stays pending and the
    /// caller's `require_completed_backup_deletion` still refuses with its clear message.
    fn resume_pending_backup_deletions(&self, port_id: &str) {
        let store = OperationStore::new(self.library.clone());
        let Ok(operations) = store.all() else {
            return;
        };
        for mut operation in operations.into_iter().filter(|operation| {
            operation.port_id == port_id && operation.kind == LifecycleOperationKind::DeleteBackup
        }) {
            let outcome = crate::recovery::recover_backup_deletion(self, &store, &mut operation);
            if let Err(error) = &outcome {
                // Stop predicting that the next action finishes it: history shows
                // recovery as required again, with the cause.
                operation.last_error = Some(format!("{RESUME_FAILED}{}", error.message));
                let _ = store.put(&mut operation);
            }
            let _ = self.library.finish_activity(
                &operation.id,
                if outcome.is_ok() {
                    ActivityStatus::Succeeded
                } else {
                    ActivityStatus::Failed
                },
                Some(match outcome {
                    Ok(()) => "completed by a later backup, restore, deletion or version change",
                    Err(_) => "could not be completed; restart Portcove to retry recovery",
                }),
            );
        }
    }

    /// Keeps the newest automatic snapshots and removes older automatic ones.
    /// Manual snapshots are never candidates. Best effort: the version change
    /// must not fail because an old snapshot could not be removed. Returns how
    /// many were removed.
    fn prune_automatic_snapshots(&self, port_id: &str) -> usize {
        let Ok(inventory) = self.list_backups(port_id) else {
            return 0;
        };
        // `list_backups` is newest first.
        inventory
            .backups
            .iter()
            .filter(|backup| backup.automatic.is_some())
            .skip(AUTOMATIC_SNAPSHOT_RETENTION)
            .filter(|backup| {
                self.delete_automatic_backup_locked(port_id, &backup.id)
                    .is_ok()
            })
            .count()
    }

    pub(super) fn load_backup(&self, port_id: &str, backup_id: &str) -> Result<BackupRecord> {
        let parsed = Uuid::parse_str(backup_id).map_err(|_| {
            PortcoveError::not_found(format!("backup {backup_id} was not found for {port_id}"))
        })?;
        if parsed.to_string() != backup_id {
            return Err(PortcoveError::not_found(format!(
                "backup {backup_id} was not found for {port_id}"
            )));
        }
        let path = self.library.backups_dir().join(port_id).join(backup_id);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(PortcoveError::not_found(format!(
                    "backup {backup_id} was not found for {port_id}"
                )));
            }
            Err(error) => return Err(error.into()),
        };
        if metadata.file_type().is_symlink() {
            return Err(PortcoveError::verification(format!(
                "backup path is a symbolic link: {}",
                path.display()
            )));
        }
        if !metadata.is_dir() {
            return Err(PortcoveError::not_found(format!(
                "backup {backup_id} was not found for {port_id}"
            )));
        }
        refuse_symlink_ancestors(&path)?;
        let manifest = read_backup_manifest(&path, port_id, backup_id)?;
        Ok(backup_record(manifest, path))
    }

    pub(crate) fn validate_backup_directory_identity(
        &self,
        path: &Path,
        port_id: &str,
        backup_id: &str,
    ) -> Result<()> {
        read_backup_manifest(path, port_id, backup_id).map(|_| ())
    }
}

/// Restoring a backup with no saves would empty current saves (#5359). Such a
/// backup holds only unknown player-side files, which restore never publishes.
fn require_restorable(backup: &BackupRecord) -> Result<()> {
    if backup.file_count == 0 {
        return Err(PortcoveError::conflict(
            "This backup has no saves or settings to restore. It only keeps files Portcove didn't install, in its unknown-files folder. Choose another backup.",
        )
        .detail("backup_id", &backup.id)
        .detail("unknown_file_count", backup.unknown_file_count.to_string()));
    }
    Ok(())
}

fn backup_record(manifest: BackupManifest, path: PathBuf) -> BackupRecord {
    BackupRecord {
        recovery_review: None,
        automatic: manifest.automatic_v1,
        id: manifest.id,
        port_id: manifest.port_id,
        path,
        created_at: manifest.created_at,
        file_count: manifest.file_count,
        size: manifest.size,
        sha256: manifest.sha256,
        unknown_file_count: manifest
            .unknown_files_v1
            .as_ref()
            .or(manifest.unknown_files_v2.as_ref())
            .map_or(0, |area| area.file_count),
    }
}

fn read_backup_manifest(path: &Path, port_id: &str, backup_id: &str) -> Result<BackupManifest> {
    let manifest_path = path.join("backup.json");
    let metadata = match fs::symlink_metadata(&manifest_path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(backup_manifest_error(
                BackupProblemKind::MissingManifest,
                format!("backup manifest is missing: {}", manifest_path.display()),
                &manifest_path,
            ));
        }
        Err(error) => {
            return Err(backup_manifest_error(
                BackupProblemKind::UnreadableManifest,
                format!("backup manifest metadata could not be read: {error}"),
                &manifest_path,
            ));
        }
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(backup_manifest_error(
            BackupProblemKind::UnreadableManifest,
            format!(
                "backup manifest is not an owned regular file: {}",
                manifest_path.display()
            ),
            &manifest_path,
        ));
    }
    let bytes = crate::path::read_bounded_regular(&manifest_path, BACKUP_MANIFEST_MAX_BYTES)
        .map_err(|error| {
            backup_manifest_error(
                BackupProblemKind::UnreadableManifest,
                format!("backup manifest could not be read: {}", error.message),
                &manifest_path,
            )
        })?;
    let manifest: BackupManifest = serde_json::from_slice(&bytes).map_err(|error| {
        backup_manifest_error(
            BackupProblemKind::MalformedManifest,
            format!("backup manifest is malformed: {error}"),
            &manifest_path,
        )
    })?;
    if manifest.id != backup_id || manifest.port_id != port_id {
        return Err(backup_manifest_error(
            BackupProblemKind::IdentityMismatch,
            format!("backup manifest identity does not match {}", path.display()),
            &manifest_path,
        ));
    }
    guarded_archive::validate_binding(manifest.guarded_archive_v1.as_deref())?;
    guarded_archive::validate_binding(manifest.partitioned_data_v1.as_deref())?;
    Ok(manifest)
}

fn backup_manifest_error(kind: BackupProblemKind, message: String, path: &Path) -> PortcoveError {
    let error = match kind {
        BackupProblemKind::MissingManifest => PortcoveError::not_found(message),
        BackupProblemKind::IdentityMismatch
        | BackupProblemKind::MalformedManifest
        | BackupProblemKind::UnsupportedEntry => PortcoveError::verification(message),
        BackupProblemKind::UnreadableManifest | BackupProblemKind::RecoveryRequired => {
            PortcoveError::state(message)
        }
    };
    error
        .detail("backup_problem", backup_problem_name(kind))
        .detail("path", path.display().to_string())
}

fn backup_problem_name(kind: BackupProblemKind) -> &'static str {
    match kind {
        BackupProblemKind::MissingManifest => "missing_manifest",
        BackupProblemKind::UnreadableManifest => "unreadable_manifest",
        BackupProblemKind::MalformedManifest => "malformed_manifest",
        BackupProblemKind::IdentityMismatch => "identity_mismatch",
        BackupProblemKind::UnsupportedEntry => "unsupported_entry",
        BackupProblemKind::RecoveryRequired => "recovery_required",
    }
}

fn backup_problem_kind(error: &PortcoveError) -> BackupProblemKind {
    match error.details.get("backup_problem").map(String::as_str) {
        Some("missing_manifest") => BackupProblemKind::MissingManifest,
        Some("unreadable_manifest") => BackupProblemKind::UnreadableManifest,
        Some("malformed_manifest") => BackupProblemKind::MalformedManifest,
        Some("identity_mismatch") => BackupProblemKind::IdentityMismatch,
        Some("recovery_required") => BackupProblemKind::RecoveryRequired,
        _ => BackupProblemKind::UnsupportedEntry,
    }
}

fn backup_problem(
    kind: BackupProblemKind,
    backup_id: Option<String>,
    path: PathBuf,
    message: String,
) -> BackupProblem {
    BackupProblem {
        kind,
        backup_id,
        operation_id: None,
        path,
        message,
        proposed_action: match kind {
            BackupProblemKind::RecoveryRequired => {
                "restart Portcove to retry recovery; review doctor output if it remains"
            }
            _ => "repair or remove this backup entry after review",
        }
        .into(),
    }
}

fn staged_backup_problem(port_id: &str, path: &Path) -> BackupProblem {
    let stage_name = path.file_name().and_then(|name| name.to_str());
    let stage_is_directory = fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink());
    let (marker, manifest_present, manifest) = if stage_is_directory {
        let marker = crate::path::read_bounded_regular(
            &path.join(BACKUP_PREPARATION_MARKER),
            BACKUP_MANIFEST_MAX_BYTES,
        )
        .ok()
        .and_then(|bytes| serde_json::from_slice::<BackupPreparationMarker>(&bytes).ok());
        let manifest_path = path.join("backup.json");
        let manifest_present = fs::symlink_metadata(&manifest_path).is_ok();
        let manifest = crate::path::read_bounded_regular(&manifest_path, BACKUP_MANIFEST_MAX_BYTES)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<BackupManifest>(&bytes).ok());
        (marker, manifest_present, manifest)
    } else {
        (None, false, None)
    };
    let marker_present = stage_is_directory
        && !matches!(
            fs::symlink_metadata(path.join(BACKUP_PREPARATION_MARKER)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound
        );
    let marker_owned = marker.as_ref().is_some_and(|marker| {
        marker.schema_version == 1
            && marker.port_id == port_id
            && Some(marker.staging_name.as_str()) == stage_name
            && Uuid::parse_str(&marker.backup_id).is_ok_and(|id| id.to_string() == marker.backup_id)
    });
    let manifest_owned = manifest.as_ref().is_some_and(|manifest| {
        manifest.port_id == port_id
            && manifest.staging_name.as_deref() == stage_name
            && Uuid::parse_str(&manifest.id).is_ok_and(|id| id.to_string() == manifest.id)
    });
    let identities_conflict = matches!(
        (&marker, &manifest),
        (Some(marker), Some(manifest))
            if marker_owned && manifest_owned && marker.backup_id != manifest.id
    );
    let owned = stage_is_directory
        && (marker_owned || manifest_owned)
        && (!marker_present || marker_owned)
        && !identities_conflict;
    let description = if !owned {
        "the entry has no consistent Portcove preparation identity; preserve it as ambiguous private data"
    } else if manifest_owned {
        "a complete-looking manifest remains unpublished; its data is unverified and cannot be restored from this stage"
    } else if manifest_present {
        "the staged manifest is unreadable or has mismatched identity; no restorable backup was published"
    } else {
        "the owned preparation has no manifest; copied bytes are not a restorable backup"
    };
    BackupProblem {
        kind: BackupProblemKind::RecoveryRequired,
        backup_id: None,
        operation_id: None,
        path: path.to_path_buf(),
        message: if owned {
            format!("unpublished backup preparation remains while the port is idle; {description}")
        } else {
            format!("backup staging-shaped entry remains while the port is idle; {description}")
        },
        proposed_action:
            "preserve this staging path and use doctor to review its exact identity; do not restore or delete it as a backup"
                .into(),
    }
}

fn backup_inventory_state(problems: &[BackupProblem]) -> BackupInventoryState {
    if problems
        .iter()
        .any(|problem| problem.kind == BackupProblemKind::RecoveryRequired)
    {
        BackupInventoryState::RecoveryRequired
    } else if problems.is_empty() {
        BackupInventoryState::Healthy
    } else {
        BackupInventoryState::Degraded
    }
}

fn verify_backup_stats(
    backup: &BackupRecord,
    stats: BackupStats,
    expected_metadata_sha256: Option<&str>,
    guarded_archive_v1: Option<&str>,
    partitioned_data_v1: Option<&str>,
) -> Result<()> {
    let BackupStats {
        file_count,
        size,
        hasher,
        metadata_hasher,
    } = stats;
    let sha256 = guarded_archive::content_digest(hasher, guarded_archive_v1, partitioned_data_v1)?;
    if let Some(expected) = expected_metadata_sha256 {
        let actual = hex::encode(metadata_hasher.finalize());
        if actual != expected {
            return Err(PortcoveError::verification(
                "backup file modification times failed their integrity check",
            )
            .detail("backup_id", &backup.id)
            .detail("expected_metadata_sha256", expected)
            .detail("actual_metadata_sha256", actual));
        }
    }
    if file_count != backup.file_count || size != backup.size || sha256 != backup.sha256 {
        return Err(PortcoveError::verification(format!(
            "backup {} failed its integrity check",
            backup.id
        ))
        .detail("expected_files", backup.file_count.to_string())
        .detail("actual_files", file_count.to_string())
        .detail("expected_size", backup.size.to_string())
        .detail("actual_size", size.to_string())
        .detail("expected_sha256", &backup.sha256)
        .detail("actual_sha256", sha256));
    }
    Ok(())
}

fn copy_backup_tree(
    source: &Path,
    destination: &Path,
    source_root: &Path,
    stats: &mut BackupStats,
) -> Result<()> {
    crate::runtime_data_policy::refuse_sensitive_entry(source)?;
    crate::runtime_data_policy::refuse_sensitive_entry(destination)?;
    if source == source_root {
        crate::runtime_data_policy::refuse_sensitive_tree(source)?;
        crate::runtime_data_policy::refuse_sensitive_tree(destination)?;
    }
    let metadata = fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        return Err(PortcoveError::conflict(format!(
            "backup source contains a symbolic link: {}",
            source.display()
        )));
    }
    if metadata.is_file() {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let relative = source.strip_prefix(source_root).map_err(|_| {
            PortcoveError::state(format!(
                "backup source escaped its root: {}",
                source.display()
            ))
        })?;
        let relative = backup_relative_path(relative)?;
        stats.hasher.update(b"file\0");
        stats.hasher.update(relative.as_bytes());
        stats.hasher.update(b"\0");
        let mut input = crate::external_runtime::open_single_link_file(source)?;
        let before = input.metadata()?;
        if before.len() != metadata.len() || before.modified()? != metadata.modified()? {
            return Err(PortcoveError::conflict(
                "backup source changed before copying",
            ));
        }
        stats.metadata_hasher.update(relative.as_bytes());
        stats.metadata_hasher.update(b"\0");
        stats
            .metadata_hasher
            .update(crate::runtime_data_policy::modified_stamp(&before)?.as_bytes());
        stats.metadata_hasher.update(b"\0");
        refuse_symlink_ancestors(destination)?;
        let parent = destination
            .parent()
            .ok_or_else(|| PortcoveError::state("backup target has no parent"))?;
        let publication = crate::durability::tempfile_destination(destination)?;
        let mut output = tempfile::NamedTempFile::new_in(publication.parent().unwrap_or(parent))?;
        // Keep the existing bounded copy buffer off each recursive stack frame.
        // Empty deep directories must not consume 64 KiB per ancestor.
        let mut buffer = vec![0_u8; 64 * 1024];
        let mut copied = 0_u64;
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            copied += read as u64;
            if copied > before.len() {
                return Err(PortcoveError::conflict("backup source grew during copying"));
            }
            output.write_all(&buffer[..read])?;
            stats.hasher.update(&buffer[..read]);
            stats.size += read as u64;
        }
        let after = input.metadata()?;
        if copied != before.len()
            || after.len() != before.len()
            || after.modified()? != before.modified()?
        {
            return Err(PortcoveError::conflict(
                "backup source changed during copying",
            ));
        }
        crate::runtime_data_policy::preserve_modified_time(output.as_file(), &before)?;
        output.as_file().sync_all()?;
        refuse_symlink_ancestors(destination)?;
        output.persist(&publication).map_err(|error| {
            PortcoveError::from(error.error)
                .detail("backup_copy_phase", "atomic_file_publication")
                .detail("destination", destination.display().to_string())
        })?;
        stats.file_count += 1;
        return Ok(());
    }
    if !metadata.is_dir() {
        return Err(PortcoveError::conflict(format!(
            "backup source contains an unsupported entry: {}",
            source.display()
        )));
    }
    let relative = source.strip_prefix(source_root).map_err(|_| {
        PortcoveError::state(format!(
            "backup source escaped its root: {}",
            source.display()
        ))
    })?;
    stats.hasher.update(b"dir\0");
    stats
        .hasher
        .update(backup_relative_path(relative)?.as_bytes());
    stats.hasher.update(b"\0");
    fs::create_dir_all(destination)?;
    let mut entries = fs::read_dir(source)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        copy_backup_tree(
            &entry.path(),
            &destination.join(entry.file_name()),
            source_root,
            stats,
        )?;
    }
    Ok(())
}

fn backup_relative_path(path: &Path) -> Result<String> {
    let mut components = Vec::new();
    for component in path.components() {
        let component = component.as_os_str().to_str().ok_or_else(|| {
            PortcoveError::unsupported("Portcove V1 requires backup paths to be valid Unicode")
                .detail("path_role", "backup")
        })?;
        components.push(component);
    }
    Ok(components.join("/"))
}

fn backup_authorization_target(port_id: &str, backup_id: &str) -> String {
    format!("{port_id}\n{backup_id}")
}

fn backup_action_fingerprint(
    action: BackupAction,
    backup: &BackupRecord,
    backup_plan: &AdoptionCopyPlan,
    user_plan: Option<&AdoptionCopyPlan>,
) -> Result<String> {
    let modified = backup_plan
        .files
        .iter()
        .map(|file| {
            let path = backup.path.join("data").join(&file.relative_path);
            refuse_symlink_ancestors(&path)?;
            let input = crate::external_runtime::open_single_link_file(&path)?;
            let metadata = input.metadata()?;
            if metadata.len() != file.size {
                return Err(PortcoveError::conflict("backup changed during review"));
            }
            Ok((
                &file.relative_path,
                crate::runtime_data_policy::modified_stamp(&metadata)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let manifest = crate::path::read_bounded_regular(
        &backup.path.join("backup.json"),
        BACKUP_MANIFEST_MAX_BYTES,
    )?;
    let encoded =
        serde_json::to_vec(&(action, backup, backup_plan, user_plan, modified, manifest))?;
    Ok(hex::encode(Sha256::digest(encoded)))
}

/// Tells the player that a failed automatic snapshot stopped the version change
/// before anything changed, and how to continue. The cause stays in the message and
/// the error keeps its code and details. It is applied only to the backup copy itself;
/// every other kind carries its own guidance and passes through unchanged.
pub(super) fn explain_snapshot_failure(mut error: PortcoveError) -> PortcoveError {
    // Only a copy that failed (file-system errors are `State`; a credential-scan limit
    // is `Unsupported`) is reworded. Conflicts and verification refusals, such as a
    // changed producer, a modified retained runtime or a recovery hold, carry their
    // own remedy, and turning snapshots off would point away from it.
    if !matches!(
        error.code,
        crate::ErrorCode::State | crate::ErrorCode::Unsupported
    ) {
        return error;
    }
    error.message = format!(
        "Portcove could not back up this game's saves first, so the version was not changed. {} Try again once that is fixed, or turn off automatic snapshots in Settings > Library to continue without one.",
        sentence(&error.message)
    );
    error.details.insert(
        "recovery_action".into(),
        "retry_or_disable_snapshots".into(),
    );
    error
}

fn sentence(cause: &str) -> String {
    let cause = cause.trim();
    if cause.ends_with(['.', '!', '?']) {
        cause.to_owned()
    } else {
        format!("{cause}.")
    }
}

#[cfg(test)]
mod assessment_tests {
    use super::*;
    #[test]
    fn backup_restore_assessment_unreadable_history_is_unknown() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let service = PortcoveService::new(library.clone()).unwrap();
        let port_id = "zelda64-recomp";
        let root = library.backups_dir().join(port_id);
        // Deterministic classification control for the existing failed-root-read
        // history branch; this does not claim a host permission observation.
        let mut history = BackupHistory {
            state: BackupInventoryState::Degraded,
            backups: Vec::new(),
            problems: vec![BackupProblem {
                kind: BackupProblemKind::UnreadableManifest,
                backup_id: None,
                operation_id: None,
                path: root,
                message: "backup directory could not be listed".into(),
                proposed_action: "review the owned directory".into(),
            }],
        };
        assert_eq!(
            service
                .backup_restore_assessment(port_id, &[], &history)
                .reason,
            PortActionReason::UnreadableData
        );
        history.problems[0].backup_id = Some("identified-damaged-snapshot".into());
        assert_eq!(
            service
                .backup_restore_assessment(port_id, &[], &history)
                .reason,
            PortActionReason::MissingBackup
        );
    }
}
