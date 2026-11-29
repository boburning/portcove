//! Reviewed reclamation of superseded managed installation generations.
//!
//! Core decides which registered installation folders of one port are provably
//! unreferenced and superseded, using the authorities that already protect them:
//! the port's active/previous selection, staged state, retained-build references
//! (setups, profiles and their recovery offers), the selected setup, unfinished
//! lifecycle journals, running launch sessions, pending carries, interrupted
//! setup switches, mod-file preservation and managed output-root ownership. It
//! adds no second retention authority and never touches player data, saves,
//! backups, original game files or external registrations.
//!
//! Apply consumes a one-use review authorization bound to the exact plan, holds
//! the port lock and refuses when the state the plan was derived from changed.
//! A small per-port record under the library recovery folder makes it
//! crash-safe: generations are quarantined, their rows are deleted in one
//! transaction that rechecks every protection, and the quarantine is removed. An
//! interrupted apply resumes from the record with the same plan, and replaying a
//! completed plan returns its recorded result without deleting anything else.
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    InstallRecord, Library, PortcoveError, PortcoveService, Result, operation::LifecycleFaultPoint,
    retained_build::RetainedBuildReference,
};

#[cfg(test)]
#[path = "installation_reclamation_tests.rs"]
mod tests;

const ACTION: &str = "reclaim_installations";
const PLAN_DOMAIN: &str = "portcove:installation-reclamation:v1";
const RECORD_DIRECTORY: &str = "installation-reclamation";
const RECORD_FORMAT: u32 = 1;
const MAX_RECORD_BYTES: u64 = 16 * 1024 * 1024;

/// Why one installation generation is kept. Generations without holds are
/// superseded, unreferenced, Portcove-owned folders with no player files.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum InstallationGenerationHold {
    /// The port's active installation.
    Active,
    /// The rollback target that game rollback offers.
    Previous,
    /// A staged installation that has not been activated yet.
    Staged,
    /// A setup or profile currently uses this exact build.
    SetupReference,
    /// A setup still offers this build as a recovery revision.
    RecoveryOffer,
    /// The selected setup's materialized revision names this build.
    SelectedSetup,
    /// A carry of saved files from this build has not finished.
    CarryPending,
    /// Unfinished lifecycle work (install, update, activation, removal and
    /// similar journals) must recover first.
    LifecycleWorkPending,
    /// A game session for this port is still running or collecting.
    LaunchSession,
    /// An interrupted setup switch must finish first.
    SetupSwitchPending,
    /// A mod-file preservation is pending for this port.
    FilePreservationPending,
    /// An interrupted reclamation must finish before another plan.
    ReclamationPending,
    /// The folder is not inside Portcove's managed versions folder or an
    /// owned game output folder, or it overlaps another registered folder.
    NotPortcoveOwned,
    /// The folder holds files the installation did not ship, which may be
    /// player data or saves. Portcove keeps the folder.
    PlayerFilesPresent,
    /// The folder holds preparation recovery data that must be preserved.
    RecoveryDataPresent,
    /// The folder contains links or special files, or cannot be classified.
    UnclassifiedContents,
    /// The registered folder is missing; nothing on disk can be reclaimed.
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InstallationGenerationHoldReason {
    pub hold: InstallationGenerationHold,
    /// Supporting evidence, such as setup IDs or a journal ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// One registered installation generation and what keeps it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstallationGeneration {
    pub install: InstallRecord,
    /// Bytes of regular files in the folder; absent when it cannot be measured.
    pub bytes_on_disk: Option<u64>,
    pub file_count: Option<u64>,
    pub reclaimable: bool,
    pub holds: Vec<InstallationGenerationHoldReason>,
}

/// Read-only inventory of a port's managed installation generations.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstallationGenerationInventory {
    pub port_id: String,
    pub generations: Vec<InstallationGeneration>,
    pub reclaimable_bytes: u64,
    /// An interrupted reclamation. Apply its plan again to finish.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_reclamation: Option<PendingReclamation>,
}

/// An interrupted reclamation that must finish before this port's versions can
/// be selected, activated, bound or launched again.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PendingReclamation {
    pub plan_sha256: String,
    pub generations: Vec<PendingReclamationGeneration>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PendingReclamationGeneration {
    pub install_id: String,
    /// The folder the installation was registered at.
    pub path: PathBuf,
    /// The folder was moved into the cleanup quarantine.
    pub quarantined: bool,
    /// The installation record was already deleted.
    pub record_removed: bool,
}

/// One exact generation a plan reclaims.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReclaimableGeneration {
    pub install: InstallRecord,
    /// The exact folder that is removed.
    pub path: PathBuf,
    pub bytes: u64,
    pub file_count: u64,
}

/// Reviewed reclamation. `plan_sha256` binds the exact generations, their
/// folders and byte counts, and the protecting state they were derived from.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstallationReclamationPlan {
    pub port_id: String,
    pub reclaim: Vec<ReclaimableGeneration>,
    pub reclaim_bytes: u64,
    /// Every generation, including the kept ones and why.
    pub inventory: InstallationGenerationInventory,
    /// True when this plan finishes an interrupted reclamation.
    pub resumes_interrupted: bool,
    pub plan_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstallationReclamationResult {
    pub port_id: String,
    pub plan_sha256: String,
    pub reclaimed: Vec<ReclaimableGeneration>,
    pub reclaimed_bytes: u64,
    /// True when this call finished an interrupted reclamation.
    pub resumed: bool,
    /// True when this plan was already applied and nothing else changed.
    pub replayed: bool,
    pub completed_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RecordPhase {
    Pending,
    Completed,
}

/// Durable per-port intent and receipt. It is written by Core before any folder
/// moves, so after a crash it, not the quarantined bytes, carries the reviewed
/// identities that bound cleanup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReclamationRecord {
    format: u32,
    operation_id: String,
    port_id: String,
    plan_sha256: String,
    generations: Vec<ReclaimableGeneration>,
    phase: RecordPhase,
    created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    completed_at: Option<i64>,
}

impl ReclamationRecord {
    fn result(&self, resumed: bool, replayed: bool) -> InstallationReclamationResult {
        InstallationReclamationResult {
            port_id: self.port_id.clone(),
            plan_sha256: self.plan_sha256.clone(),
            reclaimed_bytes: total_bytes(&self.generations),
            reclaimed: self.generations.clone(),
            resumed,
            replayed,
            completed_at: self.completed_at.unwrap_or(self.created_at),
        }
    }
}

/// Database facts that protect generations, read in one snapshot.
#[derive(Debug, Serialize)]
struct ProtectingState {
    installs: Vec<InstallRecord>,
    active: Option<String>,
    previous: Option<String>,
    references: Vec<RetainedBuildReference>,
    selected_build: Option<String>,
    lifecycle_operations: Vec<String>,
    launch_session_open: bool,
    carry_sources: Vec<String>,
}

impl ProtectingState {
    fn read(connection: &Connection, port_id: &str) -> Result<Self> {
        let mut installs = Library::installs_for_port_from(connection, port_id)?;
        installs.sort_by(|left, right| left.id.cmp(&right.id));
        let (active, previous) = connection
            .query_row(
                "SELECT active_install_id, previous_install_id FROM port_settings WHERE port_id=?1",
                [port_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .unwrap_or_default();
        let ids = installs
            .iter()
            .map(|install| install.id.as_str())
            .collect::<BTreeSet<_>>();
        let references = crate::retained_build::references_from(connection)?
            .into_iter()
            .filter(|reference| {
                reference.build.port_id == port_id
                    || reference
                        .retained_builds()
                        .any(|build| ids.contains(build.install_id.as_str()))
            })
            .collect();
        let selected_build = match crate::profile::selection(connection, port_id)? {
            Some((profile_id, revision)) => Some(
                crate::profile::revision_by_number(connection, &profile_id, revision)?
                    .build
                    .install_id,
            ),
            None => None,
        };
        let lifecycle_operations = connection
            .prepare("SELECT id FROM lifecycle_operations WHERE port_id=?1 ORDER BY id")?
            .query_map([port_id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        let launch_session_open = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM launch_sessions WHERE port_id=?1 AND outcome IS NULL)",
            [port_id],
            |row| row.get(0),
        )?;
        let mut carry_sources = Vec::new();
        for id in &ids {
            let pending: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM carried_files
                 WHERE source_install_id=?1 AND state='pending')",
                [id],
                |row| row.get(0),
            )?;
            if pending {
                carry_sources.push((*id).to_owned());
            }
        }
        Ok(Self {
            installs,
            active,
            previous,
            references,
            selected_build,
            lifecycle_operations,
            launch_session_open,
            carry_sources,
        })
    }

    /// Database holds for one generation, including port-wide ones.
    fn holds(&self, install: &InstallRecord) -> Vec<InstallationGenerationHoldReason> {
        let mut holds = Vec::new();
        let mut hold = |hold, detail: Option<String>| {
            holds.push(InstallationGenerationHoldReason { hold, detail })
        };
        if self.active.as_deref() == Some(install.id.as_str()) {
            hold(InstallationGenerationHold::Active, None);
        }
        if self.previous.as_deref() == Some(install.id.as_str()) {
            hold(InstallationGenerationHold::Previous, None);
        }
        if install.staged {
            hold(InstallationGenerationHold::Staged, None);
        }
        let setups = |offered: bool| {
            self.references
                .iter()
                .filter(|reference| {
                    if offered {
                        reference.build.install_id != install.id
                            && reference
                                .history
                                .iter()
                                .any(|entry| entry.build.install_id == install.id)
                    } else {
                        reference.build.install_id == install.id
                    }
                })
                .map(|reference| reference.setup_id.clone())
                .collect::<Vec<_>>()
        };
        let current = setups(false);
        if !current.is_empty() {
            hold(
                InstallationGenerationHold::SetupReference,
                Some(current.join(", ")),
            );
        }
        let offered = setups(true);
        if !offered.is_empty() {
            hold(
                InstallationGenerationHold::RecoveryOffer,
                Some(offered.join(", ")),
            );
        }
        if self.selected_build.as_deref() == Some(install.id.as_str()) {
            hold(InstallationGenerationHold::SelectedSetup, None);
        }
        if self.carry_sources.contains(&install.id) {
            hold(InstallationGenerationHold::CarryPending, None);
        }
        if !self.lifecycle_operations.is_empty() {
            hold(
                InstallationGenerationHold::LifecycleWorkPending,
                Some(self.lifecycle_operations.join(", ")),
            );
        }
        if self.launch_session_open {
            hold(InstallationGenerationHold::LaunchSession, None);
        }
        holds
    }
}

impl PortcoveService {
    /// Every registered generation of `port_id`, its bytes on disk and why it is kept.
    pub fn installation_generations(
        &self,
        port_id: &str,
    ) -> Result<InstallationGenerationInventory> {
        self.observe_generations(port_id)
            .map(|observed| observed.inventory)
    }

    /// Review reclaiming every superseded, unreferenced generation. While an
    /// interrupted reclamation exists, this returns that exact plan to finish.
    pub fn preview_installation_reclamation(
        &self,
        port_id: &str,
    ) -> Result<InstallationReclamationPlan> {
        let observed = self.observe_generations(port_id)?;
        if let Some(record) = read_record(&self.library, port_id)?
            && record.phase == RecordPhase::Pending
        {
            return Ok(InstallationReclamationPlan {
                port_id: port_id.to_owned(),
                reclaim_bytes: total_bytes(&record.generations),
                reclaim: record.generations,
                inventory: observed.inventory,
                resumes_interrupted: true,
                plan_sha256: record.plan_sha256,
            });
        }
        observed.plan()
    }

    /// Issue one-use consent for the exact reviewed plan. A plan that finishes
    /// an interrupted reclamation, or one already applied, is also accepted so
    /// that apply can resume or replay it.
    pub fn authorize_installation_reclamation(
        &self,
        port_id: &str,
        expected_plan_sha256: &str,
    ) -> Result<crate::DestructiveAuthorization> {
        crate::retained_build::validate_identifier(port_id, "port ID")?;
        let recorded = read_record(&self.library, port_id)?
            .is_some_and(|record| record.plan_sha256 == expected_plan_sha256);
        if !recorded {
            let plan = self.observe_generations(port_id)?.plan()?;
            if plan.plan_sha256 != expected_plan_sha256 {
                return Err(stale());
            }
            if plan.reclaim.is_empty() {
                return Err(PortcoveError::conflict(
                    "no superseded installation can be reclaimed; nothing was changed",
                ));
            }
        }
        self.library
            .issue_authorization(ACTION, port_id, expected_plan_sha256)
    }

    /// Apply exactly the reviewed plan under the port lock. Refuses when any
    /// protecting state or measured folder changed since review.
    pub fn reclaim_installations(
        &self,
        port_id: &str,
        expected_plan_sha256: &str,
        authorization_token: &str,
    ) -> Result<InstallationReclamationResult> {
        crate::retained_build::validate_identifier(port_id, "port ID")?;
        let _lock = self
            .library
            .try_lock_port(port_id, "reclaim-installations")?;
        self.library.consume_authorization(
            authorization_token,
            ACTION,
            port_id,
            expected_plan_sha256,
        )?;
        match read_record(&self.library, port_id)? {
            Some(record) if record.phase == RecordPhase::Pending => {
                if record.plan_sha256 != expected_plan_sha256 {
                    return Err(PortcoveError::conflict(
                        "an interrupted installation cleanup must finish first; review it again",
                    )
                    .detail("pending_plan_sha256", record.plan_sha256));
                }
                return self.finish_record(record, true);
            }
            Some(record) if record.plan_sha256 == expected_plan_sha256 => {
                return Ok(record.result(false, true));
            }
            _ => {}
        }
        let plan = self.observe_generations(port_id)?.plan()?;
        if plan.plan_sha256 != expected_plan_sha256 {
            return Err(stale());
        }
        if plan.reclaim.is_empty() {
            return Err(PortcoveError::conflict(
                "no superseded installation can be reclaimed; nothing was changed",
            ));
        }
        let record = ReclamationRecord {
            format: RECORD_FORMAT,
            operation_id: uuid::Uuid::new_v4().to_string(),
            port_id: port_id.to_owned(),
            plan_sha256: plan.plan_sha256,
            generations: plan.reclaim,
            phase: RecordPhase::Pending,
            created_at: Library::now(),
            completed_at: None,
        };
        write_record(&self.library, &record)?;
        self.check_lifecycle_fault(LifecycleFaultPoint::ReclamationJournaled)?;
        self.finish_record(record, false)
    }

    /// Roll a pending record forward: quarantine, recheck and delete rows in
    /// one transaction, then remove the quarantine. If any protection appeared
    /// before the rows were deleted, restore every folder and drop the record.
    fn finish_record(
        &self,
        mut record: ReclamationRecord,
        resumed: bool,
    ) -> Result<InstallationReclamationResult> {
        let port_id = record.port_id.clone();
        let mut paths = Vec::new();
        {
            let connection = self.library.connection()?;
            for generation in &record.generations {
                let located = crate::output_root::removal_paths(
                    &self.library,
                    &port_id,
                    &record.operation_id,
                    &generation.path,
                )?;
                let row = Library::install_by_id(&connection, Some(&generation.install.id))?;
                if let Some(row) = &row
                    && serde_json::to_value(row)? != serde_json::to_value(&generation.install)?
                {
                    return Err(PortcoveError::conflict(
                        "a reclaimed installation record changed; its folder and the cleanup record were kept for review",
                    )
                    .detail("install_id", &generation.install.id));
                }
                if row.is_some() {
                    match (
                        located.live.try_exists()?,
                        located.quarantined.try_exists()?,
                    ) {
                        (true, false) => {
                            if let Some(parent) = located.quarantined.parent() {
                                fs::create_dir_all(parent)?;
                            }
                            crate::durability::rename_noreplace(
                                &located.live,
                                &located.quarantined,
                            )?;
                        }
                        (false, true) => {}
                        _ => {
                            return Err(PortcoveError::conflict(
                                "a reclaimed installation folder is missing or present twice; it was kept for review",
                            )
                            .detail("install_id", &generation.install.id));
                        }
                    }
                }
                paths.push(located);
            }
        }
        self.check_lifecycle_fault(LifecycleFaultPoint::ReclamationQuarantined)?;
        let mut connection = self.library.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let state = ProtectingState::read(&transaction, &port_id)?;
        let mut changed = Vec::new();
        let mut present = Vec::new();
        for generation in &record.generations {
            let Some(row) = state
                .installs
                .iter()
                .find(|install| install.id == generation.install.id)
            else {
                continue;
            };
            let mut holds = state.holds(row);
            holds.extend(port_holds(&self.library, &port_id)?);
            if !holds.is_empty() {
                changed.push(generation.install.id.clone());
            }
            present.push(generation.install.id.clone());
        }
        if !changed.is_empty() {
            drop(transaction);
            for (generation, located) in record.generations.iter().zip(&paths) {
                if present.contains(&generation.install.id) && located.quarantined.try_exists()? {
                    crate::durability::rename_noreplace(&located.quarantined, &located.live)?;
                }
            }
            remove_cleanup_roots(&paths)?;
            fs::remove_file(record_path(&self.library, &port_id))?;
            return Err(stale().detail("install_ids", changed.join(", ")));
        }
        for id in &present {
            transaction.execute(
                "DELETE FROM installs WHERE id=?1 AND port_id=?2",
                params![id, port_id],
            )?;
        }
        transaction.commit()?;
        self.check_lifecycle_fault(LifecycleFaultPoint::ReclamationMetadataCommitted)
            .map_err(|error| error.with_mutation_state(crate::MutationState::RecoveryRequired))?;
        remove_cleanup_roots(&paths)
            .map_err(|error| error.with_mutation_state(crate::MutationState::RecoveryRequired))?;
        record.phase = RecordPhase::Completed;
        record.completed_at = Some(Library::now());
        write_record(&self.library, &record)?;
        Ok(record.result(resumed, false))
    }

    fn observe_generations(&self, port_id: &str) -> Result<ObservedGenerations> {
        crate::retained_build::validate_identifier(port_id, "port ID")?;
        let connection = self.library.connection()?;
        let state = ProtectingState::read(&connection, port_id)?;
        drop(connection);
        let mut port_wide = port_holds(&self.library, port_id)?;
        let pending = pending_reclamation(&self.library, port_id)?;
        if let Some(pending) = &pending {
            port_wide.push(InstallationGenerationHoldReason {
                hold: InstallationGenerationHold::ReclamationPending,
                detail: Some(pending.plan_sha256.clone()),
            });
        }
        let registered = self
            .library
            .all_installs()?
            .into_iter()
            .filter(|install| install.port_id != port_id)
            .map(|install| install.path)
            .chain(
                self.library
                    .sources()?
                    .into_iter()
                    .map(|source| source.path),
            )
            .collect::<Vec<_>>();
        let mut generations = Vec::new();
        let mut reclaim = Vec::new();
        for install in &state.installs {
            let mut holds = state.holds(install);
            holds.extend(port_wide.iter().cloned());
            let measured = self.inspect_folder(install, &state.installs, &registered);
            let (bytes, files) = match measured {
                Ok(Folder::Measured { bytes, files, live }) => {
                    if holds.is_empty() {
                        reclaim.push(ReclaimableGeneration {
                            install: install.clone(),
                            path: live,
                            bytes,
                            file_count: files,
                        });
                    }
                    (Some(bytes), Some(files))
                }
                Ok(Folder::Held { hold, detail, size }) => {
                    holds.push(InstallationGenerationHoldReason { hold, detail });
                    (size.map(|size| size.0), size.map(|size| size.1))
                }
                Err(error) => {
                    holds.push(InstallationGenerationHoldReason {
                        hold: InstallationGenerationHold::UnclassifiedContents,
                        detail: Some(error.message),
                    });
                    (None, None)
                }
            };
            generations.push(InstallationGeneration {
                install: install.clone(),
                bytes_on_disk: bytes,
                file_count: files,
                reclaimable: holds.is_empty(),
                holds,
            });
        }
        let state_sha256 = crate::signed_catalog::digest(&serde_json::to_vec(&state)?);
        Ok(ObservedGenerations {
            inventory: InstallationGenerationInventory {
                port_id: port_id.to_owned(),
                reclaimable_bytes: total_bytes(&reclaim),
                generations,
                pending_reclamation: pending,
            },
            reclaim,
            state_sha256,
        })
    }

    /// Ownership, player-file and size observation for one generation folder.
    fn inspect_folder(
        &self,
        install: &InstallRecord,
        port_installs: &[InstallRecord],
        registered: &[PathBuf],
    ) -> Result<Folder> {
        let held = |hold, detail: Option<String>| Folder::Held {
            hold,
            detail,
            size: None,
        };
        let located = match crate::output_root::removal_paths(
            &self.library,
            &install.port_id,
            "reclamation-review",
            &install.path,
        ) {
            Ok(located) => located,
            Err(error) => {
                return Ok(held(
                    InstallationGenerationHold::NotPortcoveOwned,
                    Some(error.message),
                ));
            }
        };
        let live = located.live;
        let overlapping = port_installs
            .iter()
            .filter(|other| other.id != install.id)
            .map(|other| other.path.as_path())
            .chain(registered.iter().map(PathBuf::as_path))
            .any(|other| {
                let other = crate::path::resolve_existing_ancestor(other)
                    .unwrap_or_else(|_| other.to_path_buf());
                other.starts_with(&live) || live.starts_with(&other)
            });
        if overlapping {
            return Ok(held(
                InstallationGenerationHold::NotPortcoveOwned,
                Some("the folder overlaps another registered folder".into()),
            ));
        }
        let metadata = match fs::symlink_metadata(&live) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(held(InstallationGenerationHold::Missing, None));
            }
            other => other?,
        };
        if !metadata.is_dir() {
            return Ok(held(
                InstallationGenerationHold::UnclassifiedContents,
                Some("the registered installation is not a folder".into()),
            ));
        }
        let size = match measure(&live)? {
            Ok(size) => size,
            Err(path) => {
                return Ok(held(
                    InstallationGenerationHold::UnclassifiedContents,
                    Some(format!("link or special file: {}", path.display())),
                ));
            }
        };
        let held_sized = |hold, detail: Option<String>| Folder::Held {
            hold,
            detail,
            size: Some(size),
        };
        if let Err(error) = crate::managed_tfe::require_no_recovery_data(&live) {
            return Ok(held_sized(
                InstallationGenerationHold::RecoveryDataPresent,
                Some(error.message),
            ));
        }
        if crate::Installer::owns_regaiden_graphics_exports(install).unwrap_or(true) {
            return Ok(held_sized(
                InstallationGenerationHold::PlayerFilesPresent,
                Some("graphics exports the player owns".into()),
            ));
        }
        // The same classification port removal backs up first. Reclamation
        // never deletes those files, so any unknown file keeps the folder.
        match self.removal_unknown_files(std::slice::from_ref(install)) {
            Ok(unknown) if unknown.is_empty() => Ok(Folder::Measured {
                bytes: size.0,
                files: size.1,
                live,
            }),
            Ok(unknown) => Ok(held_sized(
                InstallationGenerationHold::PlayerFilesPresent,
                Some(
                    unknown
                        .iter()
                        .take(crate::install::REPORTED_UNKNOWN_FILES)
                        .map(|(file, _)| file.relative.clone())
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            )),
            Err(error) => Ok(held_sized(
                InstallationGenerationHold::UnclassifiedContents,
                Some(error.message),
            )),
        }
    }
}

enum Folder {
    Measured {
        bytes: u64,
        files: u64,
        live: PathBuf,
    },
    Held {
        hold: InstallationGenerationHold,
        detail: Option<String>,
        size: Option<(u64, u64)>,
    },
}

struct ObservedGenerations {
    inventory: InstallationGenerationInventory,
    reclaim: Vec<ReclaimableGeneration>,
    state_sha256: String,
}

impl ObservedGenerations {
    fn plan(self) -> Result<InstallationReclamationPlan> {
        let plan_sha256 = crate::signed_catalog::digest(&serde_json::to_vec(&(
            PLAN_DOMAIN,
            &self.inventory.port_id,
            &self.state_sha256,
            &self.reclaim,
        ))?);
        Ok(InstallationReclamationPlan {
            port_id: self.inventory.port_id.clone(),
            reclaim_bytes: total_bytes(&self.reclaim),
            reclaim: self.reclaim,
            inventory: self.inventory,
            resumes_interrupted: false,
            plan_sha256,
        })
    }
}

/// Port-wide holds that live outside the library database.
fn port_holds(library: &Library, port_id: &str) -> Result<Vec<InstallationGenerationHoldReason>> {
    let mut holds = Vec::new();
    let layout = crate::profile_deploy::Layout::for_user(&library.user_dir(port_id));
    if layout.journal().try_exists()? {
        holds.push(InstallationGenerationHoldReason {
            hold: InstallationGenerationHold::SetupSwitchPending,
            detail: None,
        });
    }
    if let Err(error) = crate::profile_file_preservation::require_idle(library, port_id) {
        holds.push(InstallationGenerationHoldReason {
            hold: InstallationGenerationHold::FilePreservationPending,
            detail: Some(error.message),
        });
    }
    Ok(holds)
}

/// Bytes and count of regular files. `Err(path)` names the first link or
/// special file, which keeps the folder out of any plan.
fn measure(root: &Path) -> Result<std::result::Result<(u64, u64), PathBuf>> {
    let (mut bytes, mut files) = (0_u64, 0_u64);
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let path = entry?.path();
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.is_dir() {
                pending.push(path);
            } else if metadata.is_file() {
                bytes = bytes.saturating_add(metadata.len());
                files += 1;
            } else {
                return Ok(Err(path));
            }
        }
    }
    Ok(Ok((bytes, files)))
}

fn remove_cleanup_roots(paths: &[crate::output_root::RemovalPaths]) -> Result<()> {
    let roots = paths
        .iter()
        .map(|path| &path.cleanup_root)
        .collect::<BTreeSet<_>>();
    for root in roots {
        crate::path::refuse_symlink_ancestors(root)?;
        if root.try_exists()? {
            fs::remove_dir_all(root)?;
        }
    }
    Ok(())
}

fn total_bytes(generations: &[ReclaimableGeneration]) -> u64 {
    generations.iter().fold(0, |total, generation| {
        total.saturating_add(generation.bytes)
    })
}

fn stale() -> PortcoveError {
    PortcoveError::conflict(
        "installations changed after review; nothing was removed. Review the cleanup again",
    )
    .with_mutation_state(crate::MutationState::NoChanges)
}

fn record_path(library: &Library, port_id: &str) -> PathBuf {
    library
        .recovery_dir()
        .join(RECORD_DIRECTORY)
        .join(format!("{port_id}.json"))
}

fn read_record(library: &Library, port_id: &str) -> Result<Option<ReclamationRecord>> {
    let path = record_path(library, port_id);
    // Activation, launch and status read this on every call, so only the
    // Portcove-owned folder and file are checked, not the library's ancestors.
    match fs::symlink_metadata(path.parent().unwrap_or(&path)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
        Ok(metadata) if !metadata.is_dir() => return Err(unsafe_record()),
        Ok(_) => {}
    }
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
        Ok(_) => {}
    }
    let bytes =
        crate::path::read_bounded_regular(&path, MAX_RECORD_BYTES).map_err(|_| unsafe_record())?;
    let record: ReclamationRecord = serde_json::from_slice(&bytes).map_err(|error| {
        PortcoveError::verification(
            "the installation cleanup record is unreadable; it was kept for review",
        )
        .detail("cause", error.to_string())
    })?;
    if record.format != RECORD_FORMAT || record.port_id != port_id {
        return Err(PortcoveError::verification(
            "the installation cleanup record belongs to another format or game; it was kept for review",
        ));
    }
    Ok(Some(record))
}

fn unsafe_record() -> PortcoveError {
    PortcoveError::verification(
        "the installation cleanup record is not a regular file in its own folder; it was kept for review",
    )
}

fn write_record(library: &Library, record: &ReclamationRecord) -> Result<()> {
    let path = record_path(library, &record.port_id);
    let parent = path
        .parent()
        .ok_or_else(|| PortcoveError::state("cleanup record has no folder"))?;
    fs::create_dir_all(parent)?;
    if fs::symlink_metadata(parent)?.file_type().is_symlink() {
        return Err(unsafe_record());
    }
    crate::durability::write_json_atomically(&path, record, true)
}

/// The interrupted reclamation of `port_id`, with each planned installation's
/// current location, or `None`.
pub(crate) fn pending_reclamation(
    library: &Library,
    port_id: &str,
) -> Result<Option<PendingReclamation>> {
    let Some(record) =
        read_record(library, port_id)?.filter(|record| record.phase == RecordPhase::Pending)
    else {
        return Ok(None);
    };
    let connection = library.connection()?;
    let mut generations = Vec::new();
    for generation in &record.generations {
        let quarantined = crate::output_root::removal_paths(
            library,
            port_id,
            &record.operation_id,
            &generation.path,
        )
        .and_then(|paths| Ok(paths.quarantined.try_exists()?))
        .unwrap_or(false);
        generations.push(PendingReclamationGeneration {
            install_id: generation.install.id.clone(),
            path: generation.path.clone(),
            quarantined,
            record_removed: Library::install_by_id(&connection, Some(&generation.install.id))?
                .is_none(),
        });
    }
    Ok(Some(PendingReclamation {
        plan_sha256: record.plan_sha256,
        generations,
    }))
}

fn pending_refusal(record: &ReclamationRecord) -> PortcoveError {
    PortcoveError::conflict(
        "An interrupted cleanup of superseded versions must finish first. Run `installation reclaim` with its plan to resume it.",
    )
    .with_mutation_state(crate::MutationState::NoChanges)
    .detail("pending_plan_sha256", &record.plan_sha256)
    .detail(
        "install_ids",
        record
            .generations
            .iter()
            .map(|generation| generation.install.id.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// Selecting, activating, binding, staging or removing any version of the port
/// waits while an interrupted reclamation may have folders quarantined.
pub(crate) fn require_no_pending_reclamation(library: &Library, port_id: &str) -> Result<()> {
    match read_record(library, port_id)? {
        Some(record) if record.phase == RecordPhase::Pending => Err(pending_refusal(&record)),
        _ => Ok(()),
    }
}

/// Launching waits only when the launched installation is in the interrupted plan.
pub(crate) fn require_not_pending_reclamation(
    library: &Library,
    port_id: &str,
    install_id: &str,
) -> Result<()> {
    match read_record(library, port_id)? {
        Some(record)
            if record.phase == RecordPhase::Pending
                && record
                    .generations
                    .iter()
                    .any(|generation| generation.install.id == install_id) =>
        {
            Err(pending_refusal(&record))
        }
        _ => Ok(()),
    }
}
