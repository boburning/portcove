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
    /// Absent when the cleanup record cannot be read.
    pub plan_sha256: Option<String>,
    pub generations: Vec<PendingReclamationGeneration>,
    /// Why the cleanup record cannot be read. Versions of this game stay held
    /// until the cleanup is cancelled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// The outcome of cancelling an interrupted reclamation.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstallationReclamationAbandonment {
    pub port_id: String,
    /// Absent when the cleanup record could not be read.
    pub plan_sha256: Option<String>,
    /// Installations whose folders are back at their registered location.
    pub restored: Vec<String>,
    /// Installations Portcove could not put back, with where their files are.
    pub unrestored: Vec<UnrestoredGeneration>,
    /// An unreadable cleanup record, moved aside for review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preserved_record: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct UnrestoredGeneration {
    pub install_id: String,
    /// Where the folder's files are now, when known.
    pub path: Option<PathBuf>,
    pub reason: String,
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

/// Database facts that protect generations. They are read without a shared
/// transaction; apply recomputes them under the port lock and rechecks them in
/// its immediate transaction.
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

/// What a port's cleanup record says now. An unreadable record is a per-port
/// hold, never a library-wide failure.
enum RecordState {
    Absent,
    Pending(ReclamationRecord),
    Completed(ReclamationRecord),
    Unreadable(String),
}

fn record_state(library: &Library, port_id: &str) -> RecordState {
    match read_record(library, port_id) {
        Ok(None) => RecordState::Absent,
        Ok(Some(record)) if record.phase == RecordPhase::Pending => RecordState::Pending(record),
        Ok(Some(record)) => RecordState::Completed(record),
        Err(error) => RecordState::Unreadable(error.message),
    }
}

/// Where a still-registered planned folder is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Live,
    Quarantined,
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
        if let RecordState::Pending(record) = record_state(&self.library, port_id) {
            return Ok(recorded_plan(record, observed.inventory, true));
        }
        observed.plan()
    }

    /// The plan `expected_plan_sha256` names when it is the recorded
    /// interrupted or completed plan, otherwise the current review. Lets a
    /// client show what a resume or replay will report.
    pub fn review_installation_reclamation(
        &self,
        port_id: &str,
        expected_plan_sha256: &str,
    ) -> Result<InstallationReclamationPlan> {
        match record_state(&self.library, port_id) {
            RecordState::Pending(record) | RecordState::Completed(record)
                if record.plan_sha256 == expected_plan_sha256 =>
            {
                let pending = record.phase == RecordPhase::Pending;
                let inventory = self.observe_generations(port_id)?.inventory;
                Ok(recorded_plan(record, inventory, pending))
            }
            _ => self.preview_installation_reclamation(port_id),
        }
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
        match record_state(&self.library, port_id) {
            RecordState::Unreadable(problem) => return Err(unreadable_refusal(port_id, &problem)),
            RecordState::Pending(record) | RecordState::Completed(record)
                if record.plan_sha256 == expected_plan_sha256 => {}
            _ => {
                let plan = self.observe_generations(port_id)?.plan()?;
                if plan.plan_sha256 != expected_plan_sha256 {
                    return Err(stale());
                }
                if plan.reclaim.is_empty() {
                    return Err(nothing_to_reclaim());
                }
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
        match record_state(&self.library, port_id) {
            RecordState::Unreadable(problem) => return Err(unreadable_refusal(port_id, &problem)),
            RecordState::Pending(record) => {
                if record.plan_sha256 != expected_plan_sha256 {
                    return Err(pending_refusal(port_id, &record));
                }
                return self
                    .finish_record(record, true)
                    .map_err(recovery_required_if_unknown);
            }
            RecordState::Completed(record) if record.plan_sha256 == expected_plan_sha256 => {
                return Ok(record.result(false, true));
            }
            _ => {}
        }
        let plan = self.observe_generations(port_id)?.plan()?;
        if plan.plan_sha256 != expected_plan_sha256 {
            return Err(stale());
        }
        if plan.reclaim.is_empty() {
            return Err(nothing_to_reclaim());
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
        // From here on the record exists: an unexpected failure needs recovery.
        self.check_lifecycle_fault(LifecycleFaultPoint::ReclamationJournaled)
            .and_then(|()| self.finish_record(record, false))
            .map_err(recovery_required_if_unknown)
    }

    /// Cancel an interrupted reclamation: move every quarantined folder whose
    /// installation is still registered back, report what cannot be put back,
    /// and clear the record. Never deletes files. An unreadable record is moved
    /// aside for review.
    ///
    /// When a still-registered version cannot be moved back and its files may
    /// remain, the record is kept so cancelling can be retried. With
    /// `release_unrestored` and the exact pending plan, the record is dropped
    /// anyway: nothing is deleted and every unrestored version is reported with
    /// where its files are, so a permanently unavailable location or a folder
    /// at both locations cannot hold the game forever.
    pub fn abandon_installation_reclamation(
        &self,
        port_id: &str,
        expected_plan_sha256: Option<&str>,
        release_unrestored: bool,
    ) -> Result<InstallationReclamationAbandonment> {
        crate::retained_build::validate_identifier(port_id, "port ID")?;
        let _lock = self
            .library
            .try_lock_port(port_id, "abandon-installation-reclamation")?;
        match record_state(&self.library, port_id) {
            RecordState::Absent | RecordState::Completed(_) => Err(PortcoveError::not_found(
                "there is no interrupted cleanup of old versions to cancel",
            )),
            RecordState::Unreadable(problem) => {
                let path = record_path(&self.library, port_id);
                let aside = path.with_file_name(format!(
                    "{port_id}.unreadable-{}.json",
                    uuid::Uuid::new_v4()
                ));
                crate::durability::rename_noreplace(&path, &aside)?;
                sync_record_directory(&self.library)?;
                Ok(InstallationReclamationAbandonment {
                    port_id: port_id.to_owned(),
                    plan_sha256: None,
                    restored: Vec::new(),
                    unrestored: vec![UnrestoredGeneration {
                        install_id: String::new(),
                        path: Some(self.library.recovery_dir()),
                        reason: format!(
                            "the cleanup record could not be read ({problem}); any moved folders stay in the recovery folder"
                        ),
                    }],
                    preserved_record: Some(aside),
                })
            }
            RecordState::Pending(record) => {
                if let Some(expected) = expected_plan_sha256
                    && expected != record.plan_sha256
                {
                    return Err(pending_refusal(port_id, &record));
                }
                if release_unrestored && expected_plan_sha256 != Some(record.plan_sha256.as_str()) {
                    return Err(PortcoveError::conflict(
                        "Releasing an interrupted cleanup needs its exact plan, so nothing was changed.",
                    )
                    .with_mutation_state(crate::MutationState::NoChanges)
                    .detail("pending_plan_sha256", &record.plan_sha256)
                    .detail("next_step", next_steps(port_id, Some(&record.plan_sha256))));
                }
                if !release_unrestored && self.every_planned_row_removed(&record)? {
                    return Err(already_committed(port_id, &record));
                }
                let (restored, mut unrestored) = self.restore_generations(&record, true)?;
                if !release_unrestored && self.any_registered(&unrestored)? {
                    return Err(not_restored(port_id, &record, &unrestored));
                }
                if release_unrestored {
                    self.forget_unrestored(&record, &mut unrestored)?;
                }
                drop_record(&self.library, port_id)?;
                Ok(InstallationReclamationAbandonment {
                    port_id: port_id.to_owned(),
                    plan_sha256: Some(record.plan_sha256),
                    restored,
                    unrestored,
                    preserved_record: None,
                })
            }
        }
    }

    /// Roll a pending record forward. A resume first re-verifies every folder
    /// still registered against the record and moves everything back when any
    /// differs. Then it quarantines, rechecks and deletes rows in one
    /// transaction (moving everything back if a protection appeared), and
    /// removes the quarantine.
    fn finish_record(
        &self,
        mut record: ReclamationRecord,
        resumed: bool,
    ) -> Result<InstallationReclamationResult> {
        let port_id = record.port_id.clone();
        let located = record
            .generations
            .iter()
            .map(|generation| {
                crate::output_root::removal_paths(
                    &self.library,
                    &port_id,
                    &record.operation_id,
                    &generation.path,
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let mut places = Vec::new();
        {
            let connection = self.library.connection()?;
            for (generation, located) in record.generations.iter().zip(&located) {
                let Some(row) = Library::install_by_id(&connection, Some(&generation.install.id))?
                else {
                    places.push(None);
                    continue;
                };
                if serde_json::to_value(&row)? != serde_json::to_value(&generation.install)? {
                    return Err(stranded(
                        &port_id,
                        &record,
                        "a planned version's record changed",
                        &generation.install.id,
                    ));
                }
                places.push(Some(
                    match (
                        located.live.try_exists()?,
                        located.quarantined.try_exists()?,
                    ) {
                        (true, false) => Place::Live,
                        (false, true) => Place::Quarantined,
                        _ => {
                            return Err(stranded(
                                &port_id,
                                &record,
                                "a planned version's folder is missing or present twice",
                                &generation.install.id,
                            ));
                        }
                    },
                ));
            }
        }
        if resumed {
            let mut changed = Vec::new();
            for ((generation, located), place) in
                record.generations.iter().zip(&located).zip(&places)
            {
                let (at, place) = match place {
                    Some(Place::Live) => (&located.live, Place::Live),
                    Some(Place::Quarantined) => (&located.quarantined, Place::Quarantined),
                    None => continue,
                };
                if !self.contents_match(generation, at, place) {
                    changed.push(generation.install.id.clone());
                }
            }
            if !changed.is_empty() {
                return Err(self.restore_and_drop(&record, &changed)?);
            }
        }
        for ((generation, located), place) in record.generations.iter().zip(&located).zip(&places) {
            if *place != Some(Place::Live) {
                continue;
            }
            if let Some(parent) = located.quarantined.parent() {
                fs::create_dir_all(parent)?;
            }
            crate::durability::rename_noreplace(&located.live, &located.quarantined)
                .map_err(|error| error.detail("install_id", &generation.install.id))?;
            self.check_lifecycle_fault(LifecycleFaultPoint::ReclamationGenerationQuarantined)?;
        }
        self.check_lifecycle_fault(LifecycleFaultPoint::ReclamationQuarantined)?;
        let mut connection = self.library.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let state = ProtectingState::read(&transaction, &port_id)?;
        let port_wide = port_holds(&self.library, &port_id)?;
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
            if !state.holds(row).is_empty() || !port_wide.is_empty() {
                changed.push(generation.install.id.clone());
            }
            present.push(generation.install.id.clone());
        }
        if !changed.is_empty() {
            drop(transaction);
            return Err(self.restore_and_drop(&record, &changed)?);
        }
        for id in &present {
            transaction.execute(
                "DELETE FROM installs WHERE id=?1 AND port_id=?2",
                params![id, port_id],
            )?;
        }
        transaction.commit()?;
        self.check_lifecycle_fault(LifecycleFaultPoint::ReclamationMetadataCommitted)?;
        remove_cleanup_roots(&located)?;
        record.phase = RecordPhase::Completed;
        record.completed_at = Some(Library::now());
        write_record(&self.library, &record)?;
        Ok(record.result(resumed, false))
    }

    /// Whether the folder at `at` still holds exactly what the record measured,
    /// with no unshipped or recovery files.
    fn contents_match(&self, generation: &ReclaimableGeneration, at: &Path, place: Place) -> bool {
        let mut located = generation.install.clone();
        located.path = at.to_path_buf();
        let depth = match place {
            Place::Live => Depth::Full,
            Place::Quarantined => Depth::Manifest,
        };
        matches!(
            self.inspect_contents(&located, depth),
            Ok(Folder::Measured { bytes, files, .. })
                if bytes == generation.bytes && files == generation.file_count
        )
    }

    /// Put back every quarantined folder whose installation is still
    /// registered and drop the record, then return the refusal to report.
    /// A folder that cannot be put back keeps the record for cancellation.
    fn restore_and_drop(
        &self,
        record: &ReclamationRecord,
        changed: &[String],
    ) -> Result<PortcoveError> {
        let (_, unrestored) = self.restore_generations(record, false)?;
        if !unrestored.is_empty() {
            return Ok(stranded(
                &record.port_id,
                record,
                "a planned version's folder could not be moved back",
                &unrestored[0].install_id,
            ));
        }
        drop_record(&self.library, &record.port_id)?;
        Ok(stale().detail("install_ids", changed.join(", ")))
    }

    /// Release: the reviewed versions that could not be moved back stop being
    /// registered, so no installation row points at a folder Portcove no
    /// longer tracks. Their rows are deleted in one immediate transaction that
    /// rechecks every protection, as apply does; no file is deleted, and each
    /// version's reported location tells the player where its files are.
    ///
    /// Only a row still equal to the reviewed installation is forgotten; a row
    /// another client rewrote since review stays listed and is reported.
    fn forget_unrestored(
        &self,
        record: &ReclamationRecord,
        unrestored: &mut [UnrestoredGeneration],
    ) -> Result<()> {
        let port_id = record.port_id.as_str();
        let mut connection = self.library.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let state = ProtectingState::read(&transaction, port_id)?;
        let port_wide = port_holds(&self.library, port_id)?;
        let mut forget = Vec::new();
        let mut changed = Vec::new();
        let mut held = Vec::new();
        for generation in unrestored.iter() {
            let Some(row) = state
                .installs
                .iter()
                .find(|install| install.id == generation.install_id)
            else {
                continue;
            };
            let reviewed = record
                .generations
                .iter()
                .find(|planned| planned.install.id == generation.install_id);
            let same = match reviewed {
                Some(planned) => {
                    serde_json::to_value(row)? == serde_json::to_value(&planned.install)?
                }
                None => false,
            };
            if !same {
                changed.push(generation.install_id.clone());
                continue;
            }
            if !state.holds(row).is_empty() || !port_wide.is_empty() {
                held.push(generation.install_id.clone());
                continue;
            }
            forget.push(generation.install_id.clone());
        }
        if !held.is_empty() {
            return Err(PortcoveError::conflict(
                "A version this cleanup could not move back is in use again, so nothing was released. Finish what is using it, then release the cleanup again.",
            )
            .with_mutation_state(crate::MutationState::NoChanges)
            .detail("install_ids", held.join(", ")));
        }
        for id in &forget {
            transaction.execute(
                "DELETE FROM installs WHERE id=?1 AND port_id=?2",
                params![id, port_id],
            )?;
        }
        transaction.commit()?;
        for generation in unrestored.iter_mut() {
            if forget.contains(&generation.install_id) {
                generation.reason = format!(
                    "{}; Portcove no longer lists this version, and its files stay where reported",
                    generation.reason
                );
            } else if changed.contains(&generation.install_id) {
                generation.reason = format!(
                    "{}; its record changed after review, so Portcove still lists it, but its listed folder may not hold this version's files; they are at the reported path",
                    generation.reason
                );
            }
        }
        Ok(())
    }

    /// After the transaction commits, every planned row is gone and finishing
    /// only removes the moved-aside folders, so cancelling would orphan them.
    fn every_planned_row_removed(&self, record: &ReclamationRecord) -> Result<bool> {
        let connection = self.library.connection()?;
        for generation in &record.generations {
            if Library::install_by_id(&connection, Some(&generation.install.id))?.is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether a still-registered version could not be moved back while its
    /// files may still exist: its location is unknown (for example an offline
    /// drive) or a folder remains there. Dropping the record then would leave
    /// those files with nothing pointing at them. A folder missing from both
    /// locations has nothing left to lose.
    fn any_registered(&self, unrestored: &[UnrestoredGeneration]) -> Result<bool> {
        let connection = self.library.connection()?;
        for generation in unrestored {
            let files_may_remain = match &generation.path {
                None => true,
                Some(path) => path.try_exists().unwrap_or(true),
            };
            if files_may_remain
                && !generation.install_id.is_empty()
                && Library::install_by_id(&connection, Some(&generation.install_id))?.is_some()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Move quarantined folders of still-registered installations back. With
    /// `collect`, failures are reported instead of returned.
    fn restore_generations(
        &self,
        record: &ReclamationRecord,
        collect: bool,
    ) -> Result<(Vec<String>, Vec<UnrestoredGeneration>)> {
        let connection = self.library.connection()?;
        let mut restored = Vec::new();
        let mut unrestored = Vec::new();
        let mut cleanup_roots = BTreeSet::new();
        for generation in &record.generations {
            let id = generation.install.id.clone();
            let mut unrestorable = |path: Option<PathBuf>, reason: String| {
                unrestored.push(UnrestoredGeneration {
                    install_id: id.clone(),
                    path,
                    reason,
                })
            };
            let located = match crate::output_root::removal_paths(
                &self.library,
                &record.port_id,
                &record.operation_id,
                &generation.path,
            ) {
                Ok(located) => located,
                Err(error) if collect => {
                    unrestorable(None, error.message);
                    continue;
                }
                Err(error) => return Err(error),
            };
            cleanup_roots.insert(located.cleanup_root.clone());
            let observed = (|| -> Result<(bool, bool, bool)> {
                Ok((
                    Library::install_by_id(&connection, Some(&id))?.is_some(),
                    located.live.try_exists()?,
                    located.quarantined.try_exists()?,
                ))
            })();
            let observed = match observed {
                Ok(observed) => observed,
                Err(error) if collect => {
                    unrestorable(Some(located.quarantined), error.message);
                    continue;
                }
                Err(error) => return Err(error),
            };
            match observed {
                (true, true, false) => restored.push(id),
                (true, false, true) => {
                    match crate::durability::rename_noreplace(&located.quarantined, &located.live)
                    {
                        Ok(()) => restored.push(id),
                        Err(error) if collect => {
                            unrestorable(Some(located.quarantined), error.message)
                        }
                        Err(error) => return Err(error),
                    }
                }
                (false, _, quarantined) => unrestorable(
                    quarantined.then_some(located.quarantined),
                    "its record was already removed, so the folder is not an installed version any more".into(),
                ),
                (true, true, true) => unrestorable(
                    Some(located.quarantined),
                    "a folder exists at both the original and the moved location".into(),
                ),
                (true, false, false) => unrestorable(
                    Some(located.live),
                    "the folder is missing from both locations".into(),
                ),
            }
        }
        for root in cleanup_roots {
            // Tidying empty folders is best effort when collecting; a failure
            // leaves only empty directories behind.
            match remove_empty_directories(&root) {
                Err(_) if collect => {}
                other => other?,
            }
        }
        Ok((restored, unrestored))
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
                detail: pending.plan_sha256.clone().or(pending.problem.clone()),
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
            // Hashing a kept version proves nothing, so only candidates get
            // the full content check.
            let depth = if holds.is_empty() {
                Depth::Full
            } else {
                Depth::Size
            };
            let measured = self.inspect_folder(install, &state.installs, &registered, depth);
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

    /// Ownership, overlap and content observation for one registered folder.
    fn inspect_folder(
        &self,
        install: &InstallRecord,
        port_installs: &[InstallRecord],
        registered: &[PathBuf],
        depth: Depth,
    ) -> Result<Folder> {
        let located = match crate::output_root::removal_paths(
            &self.library,
            &install.port_id,
            "reclamation-review",
            &install.path,
        ) {
            Ok(located) => located,
            Err(error) => {
                return Ok(Folder::held(
                    InstallationGenerationHold::NotPortcoveOwned,
                    Some(error.message),
                    None,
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
            return Ok(Folder::held(
                InstallationGenerationHold::NotPortcoveOwned,
                Some("the folder overlaps another registered folder".into()),
                None,
            ));
        }
        let mut at = install.clone();
        at.path = live;
        self.inspect_contents(&at, depth)
    }

    /// Size and, beyond `Depth::Size`, proof that the folder holds only what
    /// its verified manifest ships: no unshipped or changed files for any
    /// adapter, no recovery data and no player-owned exports. `Depth::Full`
    /// adds the path-bound managed verification and portable classification.
    fn inspect_contents(&self, install: &InstallRecord, depth: Depth) -> Result<Folder> {
        let root = &install.path;
        let metadata = match fs::symlink_metadata(root) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Folder::held(
                    InstallationGenerationHold::Missing,
                    None,
                    None,
                ));
            }
            other => other?,
        };
        if !metadata.is_dir() {
            return Ok(Folder::held(
                InstallationGenerationHold::UnclassifiedContents,
                Some("the registered installation is not a folder".into()),
                None,
            ));
        }
        let size = match measure(root)? {
            Ok(size) => size,
            Err(path) => {
                return Ok(Folder::held(
                    InstallationGenerationHold::UnclassifiedContents,
                    Some(format!("link or special file: {}", path.display())),
                    None,
                ));
            }
        };
        let held = |hold, detail: String| Ok(Folder::held(hold, Some(detail), Some(size)));
        if let Err(error) = crate::managed_tfe::require_no_recovery_data(root) {
            return held(
                InstallationGenerationHold::RecoveryDataPresent,
                error.message,
            );
        }
        if depth == Depth::Size {
            return Ok(Folder::Measured {
                bytes: size.0,
                files: size.1,
                live: root.clone(),
            });
        }
        if crate::Installer::owns_regaiden_graphics_exports(install).unwrap_or(true) {
            return held(
                InstallationGenerationHold::PlayerFilesPresent,
                "graphics exports the player owns".into(),
            );
        }
        let listed = |files: &[String]| {
            files
                .iter()
                .take(crate::install::REPORTED_UNKNOWN_FILES)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        // Every adapter: anything the manifest does not ship may be progress,
        // settings or other player files, and the cleanup never deletes those.
        match crate::Installer::manifest_differences(install) {
            Ok((unshipped, _)) if !unshipped.is_empty() => {
                return held(
                    InstallationGenerationHold::PlayerFilesPresent,
                    listed(&unshipped),
                );
            }
            Ok((_, changed)) if !changed.is_empty() => {
                return held(
                    InstallationGenerationHold::UnclassifiedContents,
                    listed(&changed),
                );
            }
            Ok(_) => {}
            Err(error) => {
                return held(
                    InstallationGenerationHold::UnclassifiedContents,
                    error.message,
                );
            }
        }
        if depth == Depth::Manifest {
            return Ok(Folder::Measured {
                bytes: size.0,
                files: size.1,
                live: root.clone(),
            });
        }
        let verified = self
            .installed_mutability_qualification(install)
            .and_then(|qualification| {
                crate::Installer::new(self.library.clone())?
                    .verify_managed_with_unknown(install, &qualification)
            });
        match verified {
            Ok((_, unknown)) if !unknown.is_empty() => {
                return held(
                    InstallationGenerationHold::PlayerFilesPresent,
                    listed(&unknown),
                );
            }
            Ok((report, _)) if !report.failures.is_empty() => {
                return held(
                    InstallationGenerationHold::UnclassifiedContents,
                    listed(&report.failures),
                );
            }
            Ok(_) => {}
            Err(error) => {
                return held(
                    InstallationGenerationHold::UnclassifiedContents,
                    error.message,
                );
            }
        }
        // The portable classification port removal backs up first.
        match self.removal_unknown_files(std::slice::from_ref(install)) {
            Ok(unknown) if unknown.is_empty() => Ok(Folder::Measured {
                bytes: size.0,
                files: size.1,
                live: root.clone(),
            }),
            Ok(unknown) => held(
                InstallationGenerationHold::PlayerFilesPresent,
                listed(
                    &unknown
                        .into_iter()
                        .map(|(file, _)| file.relative)
                        .collect::<Vec<_>>(),
                ),
            ),
            Err(error) => held(
                InstallationGenerationHold::UnclassifiedContents,
                error.message,
            ),
        }
    }
}

/// How much a folder inspection proves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Depth {
    /// Size and recovery data only, for versions another protection keeps.
    Size,
    /// Exact manifest contents; works wherever the folder is.
    Manifest,
    /// Manifest plus path-bound managed verification and portable checks.
    Full,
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

impl Folder {
    fn held(
        hold: InstallationGenerationHold,
        detail: Option<String>,
        size: Option<(u64, u64)>,
    ) -> Self {
        Self::Held { hold, detail, size }
    }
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

fn recorded_plan(
    record: ReclamationRecord,
    inventory: InstallationGenerationInventory,
    resumes_interrupted: bool,
) -> InstallationReclamationPlan {
    InstallationReclamationPlan {
        port_id: record.port_id,
        reclaim_bytes: total_bytes(&record.generations),
        reclaim: record.generations,
        inventory,
        resumes_interrupted,
        plan_sha256: record.plan_sha256,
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

/// Remove `root` and the folders under it only where they hold no files.
fn remove_empty_directories(root: &Path) -> Result<()> {
    let metadata = match fs::symlink_metadata(root) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    if !metadata.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        remove_empty_directories(&entry?.path())?;
    }
    if fs::read_dir(root)?.next().is_none() {
        fs::remove_dir(root)?;
    }
    Ok(())
}

fn total_bytes(generations: &[ReclaimableGeneration]) -> u64 {
    generations.iter().fold(0, |total, generation| {
        total.saturating_add(generation.bytes)
    })
}

fn recovery_required_if_unknown(error: PortcoveError) -> PortcoveError {
    if error.failure.mutation_state == crate::MutationState::Unknown {
        error.with_mutation_state(crate::MutationState::RecoveryRequired)
    } else {
        error
    }
}

fn stale() -> PortcoveError {
    PortcoveError::conflict(
        "Installed versions changed after review, so nothing was removed. Review the cleanup again.",
    )
    .with_mutation_state(crate::MutationState::NoChanges)
}

fn nothing_to_reclaim() -> PortcoveError {
    PortcoveError::conflict("No old version can be removed, so nothing was changed.")
        .with_mutation_state(crate::MutationState::NoChanges)
}

/// Supported next steps for clients that drive the CLI; player-facing text
/// stays in the message.
fn next_steps(port_id: &str, plan: Option<&str>) -> String {
    let plan = plan.unwrap_or("PLAN_SHA256");
    format!(
        "finish: portcove installation reclaim {port_id} --expected-plan {plan}; cancel: portcove installation reclaim-abandon {port_id} --expected-plan {plan}; release without moving back: portcove installation reclaim-abandon {port_id} --expected-plan {plan} --release-unrestored"
    )
}

fn pending_refusal(port_id: &str, record: &ReclamationRecord) -> PortcoveError {
    PortcoveError::conflict(
        "An earlier cleanup of old versions of this game was interrupted. Finish or cancel it before you change, switch, launch or remove versions.",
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
    .detail("next_step", next_steps(port_id, Some(&record.plan_sha256)))
}

fn unreadable_refusal(port_id: &str, problem: &str) -> PortcoveError {
    PortcoveError::conflict(
        "An earlier cleanup of old versions of this game left a record Portcove cannot read. Cancel that cleanup before you change, switch, launch or remove versions.",
    )
    .with_mutation_state(crate::MutationState::NoChanges)
    .detail("problem", problem)
    .detail("next_step", next_steps(port_id, None))
}

fn already_committed(port_id: &str, record: &ReclamationRecord) -> PortcoveError {
    PortcoveError::conflict(
        "This cleanup already removed the old versions from your library, so it cannot be cancelled. Finish it to free their space.",
    )
    .with_mutation_state(crate::MutationState::NoChanges)
    .detail("pending_plan_sha256", &record.plan_sha256)
    .detail("next_step", next_steps(port_id, Some(&record.plan_sha256)))
}

/// Cancelling stopped because a still-registered version could not be moved
/// back; the record stays so cancelling can be retried.
fn not_restored(
    port_id: &str,
    record: &ReclamationRecord,
    unrestored: &[UnrestoredGeneration],
) -> PortcoveError {
    PortcoveError::conflict(
        "Some old versions could not be moved back, so the cleanup stays recorded. Fix the problem listed for each version and cancel again, or release the cleanup to leave their files where they are.",
    )
    .with_mutation_state(crate::MutationState::RecoveryRequired)
    .detail(
        "unrestored",
        unrestored
            .iter()
            .map(|generation| format!("{}: {}", generation.install_id, generation.reason))
            .collect::<Vec<_>>()
            .join("; "),
    )
    .detail("pending_plan_sha256", &record.plan_sha256)
    .detail("next_step", next_steps(port_id, Some(&record.plan_sha256)))
}

/// The interrupted cleanup cannot continue; the record stays until cancelled.
fn stranded(
    port_id: &str,
    record: &ReclamationRecord,
    cause: &str,
    install_id: &str,
) -> PortcoveError {
    PortcoveError::conflict(
        "The interrupted cleanup of old versions cannot continue because a planned version changed. Cancel the cleanup to move its folders back.",
    )
    .with_mutation_state(crate::MutationState::RecoveryRequired)
    .detail("cause", cause)
    .detail("install_id", install_id)
    .detail("pending_plan_sha256", &record.plan_sha256)
    .detail("next_step", next_steps(port_id, Some(&record.plan_sha256)))
}

fn record_directory(library: &Library) -> PathBuf {
    library.recovery_dir().join(RECORD_DIRECTORY)
}

fn record_path(library: &Library, port_id: &str) -> PathBuf {
    record_directory(library).join(format!("{port_id}.json"))
}

fn read_record(library: &Library, port_id: &str) -> Result<Option<ReclamationRecord>> {
    let path = record_path(library, port_id);
    // Activation, launch and status read this on every call, so only the
    // Portcove-owned folder and file are checked, not the library's ancestors.
    match fs::symlink_metadata(record_directory(library)) {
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
        PortcoveError::verification("the cleanup record is not valid")
            .detail("cause", error.to_string())
    })?;
    if record.format != RECORD_FORMAT || record.port_id != port_id {
        return Err(PortcoveError::verification(
            "the cleanup record belongs to another format or game",
        ));
    }
    // The operation ID names the quarantine folder that cleanup deletes, so a
    // record may only carry the canonical UUID Core wrote.
    if uuid::Uuid::parse_str(&record.operation_id).map_or(true, |id| {
        id.hyphenated().to_string() != record.operation_id
    }) {
        return Err(PortcoveError::verification(
            "the cleanup record names an invalid operation",
        ));
    }
    Ok(Some(record))
}

fn unsafe_record() -> PortcoveError {
    PortcoveError::verification("the cleanup record is not a regular file in its own folder")
}

fn write_record(library: &Library, record: &ReclamationRecord) -> Result<()> {
    let directory = record_directory(library);
    fs::create_dir_all(&directory)?;
    if fs::symlink_metadata(&directory)?.file_type().is_symlink() {
        return Err(unsafe_record());
    }
    crate::durability::write_json_atomically(&record_path(library, &record.port_id), record, true)
}

fn sync_record_directory(library: &Library) -> Result<()> {
    crate::durability::sync_publication(&record_directory(library))
}

/// Remove the record and flush its folder so a crash cannot revive it.
fn drop_record(library: &Library, port_id: &str) -> Result<()> {
    fs::remove_file(record_path(library, port_id))?;
    sync_record_directory(library)
}

/// The interrupted reclamation of `port_id`, with each planned installation's
/// current location, or `None`. An unreadable record is reported with its
/// problem instead of failing.
pub(crate) fn pending_reclamation(
    library: &Library,
    port_id: &str,
) -> Result<Option<PendingReclamation>> {
    let record = match record_state(library, port_id) {
        RecordState::Absent | RecordState::Completed(_) => return Ok(None),
        RecordState::Unreadable(problem) => {
            return Ok(Some(PendingReclamation {
                plan_sha256: None,
                generations: Vec::new(),
                problem: Some(problem),
            }));
        }
        RecordState::Pending(record) => record,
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
        plan_sha256: Some(record.plan_sha256),
        generations,
        problem: None,
    }))
}

/// Selecting, activating, binding, staging, relocating or removing any
/// version of the port waits while an interrupted reclamation may have
/// folders quarantined.
pub(crate) fn require_no_pending_reclamation(library: &Library, port_id: &str) -> Result<()> {
    match record_state(library, port_id) {
        RecordState::Pending(record) => Err(pending_refusal(port_id, &record)),
        RecordState::Unreadable(problem) => Err(unreadable_refusal(port_id, &problem)),
        RecordState::Absent | RecordState::Completed(_) => Ok(()),
    }
}

/// Launching waits when the launched installation is in the interrupted plan,
/// or when the record cannot be read to tell.
pub(crate) fn require_not_pending_reclamation(
    library: &Library,
    port_id: &str,
    install_id: &str,
) -> Result<()> {
    match record_state(library, port_id) {
        RecordState::Pending(record)
            if record
                .generations
                .iter()
                .any(|generation| generation.install.id == install_id) =>
        {
            Err(pending_refusal(port_id, &record))
        }
        RecordState::Unreadable(problem) => Err(unreadable_refusal(port_id, &problem)),
        _ => Ok(()),
    }
}

/// Whole-library moves rewrite every installation path, so they wait for
/// every port's interrupted cleanup.
pub(crate) fn require_no_pending_reclamations(library: &Library) -> Result<()> {
    let directory = record_directory(library);
    let entries = match fs::read_dir(&directory) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    for entry in entries {
        let name = entry?.file_name();
        let name = name.to_string_lossy();
        if let Some(port_id) = name.strip_suffix(".json")
            && !port_id.contains(".unreadable-")
        {
            require_no_pending_reclamation(library, port_id)?;
        }
    }
    Ok(())
}
