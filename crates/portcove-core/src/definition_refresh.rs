//! Ordinary refresh under this release's already provisioned fixed authority.

use schemars::JsonSchema;
use serde::Serialize;
use std::{collections::BTreeSet, time::Duration};
use tokio::time::Instant;
use tough::{Repository, Transport};

use crate::{
    ActivityOperation, ActivityTargetKind, AuthenticatedDefinitionCandidate, DefinitionEligibility,
    DefinitionRepositorySource, DefinitionSelectionStatus, Library, OperationEvent,
    OperationResult, PortcoveError, PortcoveService, Result,
};

use super::{
    AuthenticatedDefinitionPublisherPolicy, PolicyDecision, launch_assessment, provisioning,
    stored_admission,
};

const SCHEDULED_SUBJECT_LIMIT: usize = 32;
const SCHEDULED_SUBJECT_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DefinitionRefreshDisposition {
    Revoked,
    Selected,
    Ineligible,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct DefinitionRefresh {
    pub refresh_schema: u32,
    pub namespace: String,
    pub stable_id: String,
    pub disposition: DefinitionRefreshDisposition,
    pub policy_changed: bool,
    pub launch_assessment_changed: bool,
    pub eligibility: Option<DefinitionEligibility>,
    pub selection: DefinitionSelectionStatus,
}

struct Progress {
    phase: &'static str,
    policy_changed: bool,
    launch_assessment_changed: bool,
}

impl Progress {
    fn error(&self, error: PortcoveError) -> PortcoveError {
        // A definition that needs a newer engine is recorded with the same
        // eligibility its availability assessment reports, so the refusal
        // reads as "needs a newer Portcove" for this subject only.
        let error = if crate::definition_capabilities::requires_newer_engine(&error) {
            let eligibility = crate::DefinitionEligibility::escalate(
                crate::DefinitionEligibilityReason::EngineCapabilityRequired,
            );
            error
                .detail(
                    "definition_eligibility_outcome",
                    wire_name(eligibility.outcome),
                )
                .detail(
                    "definition_eligibility_reason",
                    wire_name(eligibility.reason),
                )
        } else {
            error
        };
        error
            .detail("definition_refresh_phase", self.phase)
            .detail("definition_policy_changed", self.policy_changed.to_string())
            .detail(
                "definition_launch_assessment_changed",
                self.launch_assessment_changed.to_string(),
            )
    }
}

// Unit enum variants always serialize as their snake_case wire name.
fn wire_name(value: impl Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

impl PortcoveService {
    /// Refresh discoverable definitions under the fixed installed authority.
    /// Destinations choose network locations, never roots, grants or operations.
    /// This performs no game installation, update, launch or ownership change.
    /// Existing service instances retain their constructor's catalog snapshot;
    /// construct a new service to consume the resulting durable selection.
    pub async fn refresh_definition(
        &self,
        source: &DefinitionRepositorySource,
        stable_id: &str,
        emit: impl FnMut(OperationEvent),
    ) -> Result<DefinitionRefresh> {
        let root = provisioning::installed_compiled_root(self.library())?;
        let transport = super::super::DefinitionHttpsTransport::new(source)?;
        refresh(self, source, stable_id, None, root, transport, emit).await
    }

    pub(in crate::definition_repository) async fn refresh_definition_for_game(
        &self,
        source: &DefinitionRepositorySource,
        stable_id: &str,
        original_game_id: &str,
        emit: impl FnMut(OperationEvent),
    ) -> Result<DefinitionRefresh> {
        let root = provisioning::installed_compiled_root(self.library())?;
        let transport = super::super::DefinitionHttpsTransport::new(source)?;
        refresh(
            self,
            source,
            stable_id,
            Some(original_game_id),
            root,
            transport,
            emit,
        )
        .await
    }
}

async fn refresh<T: Transport + Send + Sync + 'static>(
    service: &PortcoveService,
    source: &DefinitionRepositorySource,
    stable_id: &str,
    original_game_id: Option<&str>,
    root: &[u8],
    transport: T,
    mut emit: impl FnMut(OperationEvent),
) -> Result<DefinitionRefresh> {
    if !super::valid_identity(stable_id) {
        return Err(PortcoveError::usage(
            "unsupported official definition identity",
        ));
    }
    let (activity, operation) = service.begin_cancellable_activity(
        ActivityOperation::UpdateCatalog,
        ActivityTargetKind::Library,
        None,
    )?;
    emit(operation.started());
    let mut progress = Progress {
        phase: "metadata",
        policy_changed: false,
        launch_assessment_changed: false,
    };
    let result = tokio::time::timeout(super::super::ACQUISITION_TIMEOUT, async {
        let repository = operation
            .interruptible(super::super::load_repository(
                root,
                source.metadata_base_url.clone(),
                source.targets_base_url.clone(),
                transport,
            ))
            .await?;
        progress.phase = "policy_acquisition";
        let policy = operation
            .interruptible(super::acquire_from_repository(
                &repository,
                root,
                "official",
                stable_id,
            ))
            .await?;
        let needs_launch = matches!(
            policy.document.decision,
            PolicyDecision::ManagedGithub {
                launch_checks: Some(1),
                ..
            }
        );
        let revoked = matches!(policy.document.decision, PolicyDecision::Revoked);
        // A missing companion must not discard a separately admissible narrower
        // policy. Settle its acquisition before obtaining the exact candidate;
        // publication then has no remaining network work or cancellation gap.
        let launch = if needs_launch {
            progress.phase = "launch_assessment_acquisition";
            Some(
                operation
                    .interruptible(launch_assessment::acquire_from_repository(
                        &repository,
                        root,
                        "official",
                        stable_id,
                    ))
                    .await,
            )
        } else {
            None
        };
        operation.checkpoint()?;
        let candidate = if revoked {
            None
        } else {
            progress.phase = "candidate_acquisition";
            Some(
                operation
                    .interruptible(super::super::acquire_from_repository(&repository))
                    .await?,
            )
        };
        if let (Some(original_game_id), Some(candidate)) = (original_game_id, &candidate) {
            progress.phase = "listing_setup_identity";
            let projection = candidate.inspect_catalog_projection("official", stable_id)?;
            let port = projection.catalog().port(stable_id)?;
            let original = port
                .presentation
                .as_ref()
                .and_then(|presentation| presentation.original_game.as_ref());
            if !original.is_some_and(|original| original.id == original_game_id) {
                return Err(PortcoveError::verification(
                    "the published setup no longer matches this listing's original game",
                ));
            }
        }
        operation.begin_publication()?;
        admit(
            service.library(),
            stable_id,
            &policy,
            launch,
            candidate.as_ref(),
            &mut progress,
        )
    })
    .await
    .unwrap_or_else(|_| {
        Err(PortcoveError::network(
            "definition refresh acquisition timed out",
        ))
    })
    .map_err(|error| progress.error(error).detail(REFRESH_TRIGGER, "manual"));
    let result = service.finish_activity(activity, result);
    emit(operation.finished(OperationResult::from_result(&result)));
    result
}

/// Admission shared by manual and scheduled refresh. A refusal names what
/// was refused: the subject, its signed policy digest and its indexed entry
/// digest, so a scheduled check can recognise a repeat of the same refusal.
fn admit(
    library: &Library,
    stable_id: &str,
    policy: &AuthenticatedDefinitionPublisherPolicy,
    launch: Option<Result<launch_assessment::AuthenticatedDefinitionLaunchAssessment>>,
    candidate: Option<&AuthenticatedDefinitionCandidate>,
    progress: &mut Progress,
) -> Result<DefinitionRefresh> {
    admit_exact(library, stable_id, policy, launch, candidate, progress).map_err(|error| {
        let entry = candidate.and_then(|candidate| {
            let entry =
                candidate.index().definitions().iter().find(|entry| {
                    entry.namespace() == "official" && entry.stable_id() == stable_id
                })?;
            candidate
                .index()
                .content_digest(entry.target())
                .map(|(sha256, _)| sha256.to_owned())
        });
        error
            .detail("definition_stable_id", stable_id)
            .detail(
                "definition_policy_sha256",
                policy.provenance.target_sha256.clone(),
            )
            .detail(
                "definition_entry_sha256",
                entry.unwrap_or_else(|| "none".into()),
            )
    })
}

fn admit_exact(
    library: &Library,
    stable_id: &str,
    policy: &AuthenticatedDefinitionPublisherPolicy,
    launch: Option<Result<launch_assessment::AuthenticatedDefinitionLaunchAssessment>>,
    candidate: Option<&AuthenticatedDefinitionCandidate>,
    progress: &mut Progress,
) -> Result<DefinitionRefresh> {
    let revoked = matches!(policy.document.decision, PolicyDecision::Revoked);
    progress.phase = "policy_admission";
    progress.policy_changed = library.apply_definition_publisher_policy(policy, candidate)?;
    let mut eligibility = None;
    let mut selected = None;
    let disposition = if revoked {
        DefinitionRefreshDisposition::Revoked
    } else {
        if let Some(launch) = launch {
            progress.phase = "launch_assessment";
            progress.launch_assessment_changed =
                library.apply_definition_launch_assessment(&launch?)?;
        }
        progress.phase = "availability";
        let availability = library.assess_definition_candidate(
            candidate.ok_or_else(|| {
                PortcoveError::state("availability policy lost its authenticated candidate")
            })?,
            "official",
            stable_id,
        )?;
        eligibility = Some(availability.eligibility());
        if let Some(eligible) = availability.into_eligible() {
            progress.phase = "selection";
            selected = Some(library.select_definition_catalog(eligible)?);
            DefinitionRefreshDisposition::Selected
        } else {
            DefinitionRefreshDisposition::Ineligible
        }
    };
    Ok(DefinitionRefresh {
        refresh_schema: 1,
        namespace: "official".into(),
        stable_id: stable_id.into(),
        disposition,
        policy_changed: progress.policy_changed,
        launch_assessment_changed: progress.launch_assessment_changed,
        eligibility,
        selection: match selected {
            Some(status) => status,
            None => library.definition_selection_status_for("official", stable_id)?,
        },
    })
}

/// Consume only exact known authorities named by this snapshot's independent
/// policy role. Missing targets are never interpreted as withdrawals.
pub(super) async fn refresh_known_official_definitions(
    service: &PortcoveService,
    repository: &Repository,
    root: &[u8],
    deadline: Instant,
    emit: &mut impl FnMut(OperationEvent),
) -> Result<bool> {
    let role = super::policy_role(repository)?;
    let metadata = role
        .targets
        .as_ref()
        .ok_or_else(|| PortcoveError::verification("publisher policy delegation was not loaded"))?;
    let library = service.library();
    let (catalog, _) = library.load_catalog()?;
    let retained = library.retained_official_definition_subjects()?;
    let mut known = BTreeSet::new();
    let mut signed_policy = std::collections::BTreeMap::new();
    for (target, signed) in &metadata.signed.targets {
        let Some(id) = target
            .raw()
            .strip_prefix("policy/official/")
            .and_then(|path| path.strip_suffix(".json"))
            .filter(|id| super::valid_identity(id))
        else {
            continue;
        };
        // A launch companion or listing target cannot validate as a stable
        // definition ID. Previously admitted subjects remain known even if a
        // later directory omits their descriptive listing.
        if provisioning::official_catalog::official_definition_id(&catalog, id)
            .is_ok_and(|known| known == id)
            || retained.contains(id)
        {
            known.insert(id);
            signed_policy.insert(id, hex::encode(signed.hashes.sha256.clone().into_vec()));
        }
    }
    if known.is_empty() {
        return Ok(false);
    }

    let known: Vec<_> = known.into_iter().collect();
    let day = Library::now().div_euclid(86_400).unsigned_abs();

    // Read the index once. A missing or unreadable index cannot undo an
    // independently authenticated explicit withdrawal.
    let index = tokio::time::timeout_at(
        deadline.min(Instant::now() + SCHEDULED_SUBJECT_TIMEOUT),
        super::super::acquire_index(repository),
    )
    .await
    .unwrap_or_else(|_| {
        Err(PortcoveError::network(
            "definition index acquisition timed out",
        ))
    });
    // Classify from what this pass already verified: the policy role's signed
    // target digests and the shared index. Ordering only; every visit below
    // still acquires and admits exactly as before.
    // Stored state that cannot be read leaves the pass as the plain rotation.
    let admitted = admitted_official_subjects(library)
        .inspect_err(|error| {
            tracing::info!(error = %error.message, "scheduled definition admissions could not be read");
        })
        .ok();
    let current_index = index
        .as_ref()
        .ok()
        .map(|index| IndexedEntries::new(&index.index, &index.provenance.index_sha256));
    let changed = |stable_id: &&str| {
        admitted.as_ref().is_some_and(|admitted| {
            changed_since_admission(
                stable_id,
                signed_policy.get(stable_id).map(String::as_str),
                admitted.get(*stable_id),
                current_index.as_ref(),
            )
        })
    };
    let mut verified_or_updated = false;
    for &stable_id in scheduled_order(&known, changed, day) {
        if Instant::now() >= deadline {
            break;
        }
        let acquired = tokio::time::timeout_at(
            deadline.min(Instant::now() + SCHEDULED_SUBJECT_TIMEOUT),
            async {
                let policy =
                    super::acquire_from_repository(repository, root, "official", stable_id).await?;
                let revoked = matches!(policy.document.decision, PolicyDecision::Revoked);
                let needs_launch = matches!(
                    policy.document.decision,
                    PolicyDecision::ManagedGithub {
                        launch_checks: Some(1),
                        ..
                    }
                );
                let launch = if needs_launch {
                    Some(
                        launch_assessment::acquire_from_repository(
                            repository, root, "official", stable_id,
                        )
                        .await,
                    )
                } else {
                    None
                };
                let launch_current = launch.as_ref().and_then(|launch| launch.as_ref().ok());
                if (!needs_launch || launch_current.is_some())
                    && exact_scheduled_replay(
                        library,
                        &policy,
                        index.as_ref().ok(),
                        launch_current,
                    )?
                {
                    return Ok(None);
                }
                let candidate = if revoked {
                    None
                } else {
                    Some(
                        index
                            .as_ref()
                            .map_err(|error| PortcoveError::new(error.code, error.message.clone()))?
                            .acquire_subject(repository, "official", stable_id)
                            .await?,
                    )
                };
                Ok::<_, PortcoveError>(Some((policy, launch, candidate)))
            },
        )
        .await
        .unwrap_or_else(|_| {
            Err(PortcoveError::network(
                "scheduled definition acquisition timed out",
            ))
        });
        let (policy, launch, candidate) = match acquired {
            Ok(Some(acquired)) => acquired,
            Ok(None) => {
                verified_or_updated = true;
                continue;
            }
            Err(error) => {
                tracing::info!(stable_id, error = %error.message, "scheduled definition could not be acquired");
                continue;
            }
        };
        let (activity, operation) = match service.begin_cancellable_activity(
            ActivityOperation::UpdateCatalog,
            ActivityTargetKind::Library,
            None,
        ) {
            Ok(activity) => activity,
            Err(error) => {
                tracing::info!(stable_id, error = %error.message, "scheduled definition activity could not start");
                break;
            }
        };
        emit(operation.started());
        let mut progress = Progress {
            phase: "publication",
            policy_changed: false,
            launch_assessment_changed: false,
        };
        let result = operation
            .begin_publication()
            .and_then(|()| {
                admit(
                    library,
                    stable_id,
                    &policy,
                    launch,
                    candidate.as_ref(),
                    &mut progress,
                )
            })
            .map_err(|error| {
                progress
                    .error(error)
                    .detail(REFRESH_TRIGGER, SCHEDULED_TRIGGER)
            });
        verified_or_updated |=
            progress.policy_changed || progress.launch_assessment_changed || result.is_ok();
        let activity_id = activity.id.clone();
        let result = service.finish_activity(activity, result);
        emit(operation.finished(OperationResult::from_result(&result)));
        if let Err(error) = result {
            tracing::info!(stable_id, error = %error.message, "scheduled definition was not selected");
            if error.code == crate::ErrorCode::Cancelled {
                break;
            }
            if let Err(error) = replace_repeated_refusal(library, &activity_id) {
                tracing::info!(stable_id, error = %error.message, "earlier identical refusal was kept");
            }
        }
    }
    Ok(verified_or_updated)
}

/// Which refresh recorded a failure: a player's `manual` refresh or a
/// `scheduled` check. Only scheduled records are ever replaced.
const REFRESH_TRIGGER: &str = "definition_refresh_trigger";
const SCHEDULED_TRIGGER: &str = "scheduled";

/// A subject that stays changed because this reader refuses its signed policy
/// is visited, and refused, on every scheduled check. Keep one scheduled
/// record of each distinct refusal: when this finished scheduled activity
/// failed with exactly the code, message and details (trigger, subject, signed
/// policy digest, indexed entry digest, phase) of an earlier scheduled
/// refusal, delete that earlier terminal row, as the activity retention rule
/// would. The surviving row carries the latest check's time. A manual
/// refresh's record is never deleted and never matches (its trigger differs).
/// A different refusal, or any success, is recorded as before.
fn replace_repeated_refusal(library: &Library, activity_id: &str) -> Result<()> {
    library.connection()?.execute(
        "DELETE FROM activity_history
         WHERE id != ?1
           AND status = 'failed'
           AND id NOT IN (SELECT id FROM lifecycle_operations)
           AND EXISTS (
             SELECT 1 FROM activity_history AS current
             WHERE current.id = ?1
               AND current.status = 'failed'
               AND json_extract(current.failure_json, '$.details.definition_stable_id') IS NOT NULL
               AND json_extract(current.failure_json, '$.details.definition_refresh_trigger') = ?2
               AND current.operation = activity_history.operation
               AND current.message IS activity_history.message
               AND json_extract(current.failure_json, '$.code')
                   = json_extract(activity_history.failure_json, '$.code')
               AND json_extract(current.failure_json, '$.details')
                   = json_extract(activity_history.failure_json, '$.details')
           )",
        rusqlite::params![activity_id, SCHEDULED_TRIGGER],
    )?;
    Ok(())
}

/// An exact local retry is successful only while the current repository floors
/// and effective selection still authorize it in the same read transaction.
fn exact_scheduled_replay(
    library: &Library,
    policy: &AuthenticatedDefinitionPublisherPolicy,
    index: Option<&super::super::AuthenticatedDefinitionIndex>,
    launch: Option<&launch_assessment::AuthenticatedDefinitionLaunchAssessment>,
) -> Result<bool> {
    let connection = library.connection()?;
    let transaction = connection.unchecked_transaction()?;
    let exact_policy = stored_admission(&transaction, "official", &policy.document.stable_id)?
        .is_some_and(|(document, provenance, _)| {
            document == policy.document && provenance == policy.provenance
        });
    if !exact_policy {
        return Ok(false);
    }
    let floor = super::installed_authority_floor(&transaction, &policy.provenance.anchor_sha256)?
        .ok_or_else(|| PortcoveError::state("publisher policy lost its replay floor"))?;
    policy.provenance.check_advance(&floor)?;
    policy.provenance.require_fresh()?;
    if matches!(policy.document.decision, PolicyDecision::Revoked) {
        return Ok(true);
    }
    let Some(index) = index else {
        return Ok(false);
    };
    let stable_id = &policy.document.stable_id;
    let now = Library::now();
    let status = Library::definition_selection_status_from(&transaction, "official", stable_id)?;
    if let Some(floor) = &status.replay_floor {
        floor.evaluate(&index.provenance)?;
    }
    crate::definition_candidate::selection::require_fresh(&index.provenance, now)?;
    let Some(selection) = status
        .selected
        .filter(|selected| selected.provenance == index.provenance)
    else {
        return Ok(false);
    };
    let (catalog, _) = crate::catalog_store::load_catalog_from(&transaction, now)?;
    if catalog.definition_selection(stable_id) != Some(&selection) {
        return Ok(false);
    }
    if let Some(launch) = launch {
        return launch.already_admitted(&transaction);
    }
    Ok(true)
}

/// What this library last admitted for one official subject: the digest of
/// the exact signed policy bytes and, for a positive decision, the indexed
/// entry that policy binds.
struct AdmittedSubject {
    policy_sha256: String,
    binding: Option<AdmittedBinding>,
}

struct AdmittedBinding {
    definition_revision: u64,
    index_sha256: Option<String>,
    definition_sha256: String,
}

/// Read every stored official admission once per pass. `None` marks a row
/// this reader cannot interpret; ordering leaves it to the rotation exactly
/// as before, and its visit reports the stored-state failure as it always has.
fn admitted_official_subjects(
    library: &Library,
) -> Result<std::collections::BTreeMap<String, Option<AdmittedSubject>>> {
    let connection = library.connection()?;
    let mut query = connection.prepare(
        "SELECT stable_id,policy_json FROM definition_publisher_admission WHERE namespace='official'",
    )?;
    let rows = query.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut admitted = std::collections::BTreeMap::new();
    for row in rows {
        let (stable_id, policy) = row?;
        let subject = super::PolicyDocument::parse(policy.as_bytes())
            .ok()
            .map(|document| AdmittedSubject {
                policy_sha256: super::digest(policy.as_bytes()),
                binding: document.decision.binding().map(|binding| AdmittedBinding {
                    definition_revision: binding.definition_revision,
                    index_sha256: binding.index_sha256.map(str::to_owned),
                    definition_sha256: binding.definition_sha256.to_owned(),
                }),
            });
        admitted.insert(stable_id, subject);
    }
    Ok(admitted)
}

/// Whether the signed policy target or this subject's indexed entry differs
/// from what the library last admitted. Only data already verified in this
/// pass is compared: the policy role's signed digest for the subject's target
/// and the shared authenticated index (absent when it could not be read).
fn changed_since_admission(
    stable_id: &str,
    signed_policy_sha256: Option<&str>,
    admitted: Option<&Option<AdmittedSubject>>,
    index: Option<&IndexedEntries<'_>>,
) -> bool {
    let admitted = match admitted {
        // Never admitted here: a new policy for a known subject.
        None => return true,
        // Unreadable stored state keeps its place in the rotation.
        Some(None) => return false,
        Some(Some(admitted)) => admitted,
    };
    if signed_policy_sha256
        .is_some_and(|signed| !signed.eq_ignore_ascii_case(&admitted.policy_sha256))
    {
        return true;
    }
    let (Some(binding), Some(index)) = (&admitted.binding, index) else {
        return false;
    };
    let Some((revision, entry_sha256)) = index.entries.get(stable_id) else {
        return true;
    };
    *revision != binding.definition_revision
        || entry_sha256
            .is_none_or(|sha256| !sha256.eq_ignore_ascii_case(&binding.definition_sha256))
        || binding
            .index_sha256
            .as_deref()
            .is_some_and(|bound| !bound.eq_ignore_ascii_case(index.index_sha256))
}

/// The official entries of the check's one verified index, read once per
/// check: revision and entry digest by stable identity.
struct IndexedEntries<'a> {
    entries: std::collections::HashMap<&'a str, (u64, Option<&'a str>)>,
    index_sha256: &'a str,
}

impl<'a> IndexedEntries<'a> {
    fn new(index: &'a crate::DefinitionContentIndex, index_sha256: &'a str) -> Self {
        let entries = index
            .definitions()
            .iter()
            .filter(|entry| entry.namespace() == "official")
            .map(|entry| {
                let digest = index
                    .content_digest(entry.target())
                    .map(|(sha256, _)| sha256);
                (entry.stable_id(), (entry.revision(), digest))
            })
            .collect();
        Self {
            entries,
            index_sha256,
        }
    }
}

/// One scheduled pass. Subjects whose policy or indexed entry changed since
/// their last admission and the day's rotation window of unchanged subjects
/// alternate, a changed subject first, until both are exhausted or the
/// deadline ends the pass. Changed subjects have no count bound; both queues
/// start at the day's rotated position. So a changed subject is visited by the
/// first pass that reaches its turn, any pass that completes two visits also
/// re-verifies an unchanged one, and a subject that stays changed (for example
/// a policy this reader refuses) cannot keep others from either queue. Nothing
/// is persisted: an interrupted pass leaves unvisited changes classified as
/// changed for the next one. Each subject is visited at most once.
fn scheduled_order<T>(known: &[T], changed: impl Fn(&T) -> bool, day: u64) -> Vec<&T> {
    let start = rotation_start(known.len(), day);
    let (early, late) = known.split_at(start);
    let rotated = || late.iter().chain(early);
    let mut changed_queue = rotated().filter(|subject| changed(subject));
    let mut rotation = scheduled_subjects(known, day).filter(|subject| !changed(subject));
    let mut order = Vec::new();
    loop {
        let next_changed = changed_queue.next();
        let next_rotation = rotation.next();
        if next_changed.is_none() && next_rotation.is_none() {
            break order;
        }
        order.extend(next_changed);
        order.extend(next_rotation);
    }
}

/// Consecutive days start a whole window apart, so daily windows tile the set
/// instead of overlapping: each cycle of `c = ceil(n / limit)` days covers
/// every stable subject (447 subjects: 14 days, not 416), and any `2c`
/// consecutive full windows do too. Each completed
/// cycle shifts the phase by one subject, so even when the deadline always
/// cuts the window short, every subject eventually gets the first slot. The
/// split visits each at most once. This window bounds only the re-verification
/// of unchanged subjects; changed subjects are ordered by `scheduled_order`.
fn scheduled_subjects<T>(known: &[T], day: u64) -> impl Iterator<Item = &T> {
    let (early, late) = known.split_at(rotation_start(known.len(), day));
    late.iter().chain(early).take(SCHEDULED_SUBJECT_LIMIT)
}

fn rotation_start(count: usize, day: u64) -> usize {
    let count = count as u64;
    if count == 0 {
        return 0;
    }
    let limit = SCHEDULED_SUBJECT_LIMIT as u64;
    let cycle = count.div_ceil(limit);
    (((day % cycle) * limit + (day / cycle) % count) % count) as usize
}

#[cfg(test)]
pub(crate) async fn refresh_fixture<T: Transport + Send + Sync + 'static>(
    service: &PortcoveService,
    source: &DefinitionRepositorySource,
    stable_id: &str,
    root: &[u8],
    transport: T,
    emit: impl FnMut(OperationEvent),
) -> Result<DefinitionRefresh> {
    provisioning::installed_fixture_root(service.library(), root)?;
    refresh(service, source, stable_id, None, root, transport, emit).await
}

#[cfg(test)]
pub(crate) async fn refresh_linked_fixture<T: Transport + Send + Sync + 'static>(
    service: &PortcoveService,
    source: &DefinitionRepositorySource,
    stable_id: &str,
    original_game_id: &str,
    root: &[u8],
    transport: T,
) -> Result<DefinitionRefresh> {
    provisioning::installed_fixture_root(service.library(), root)?;
    refresh(
        service,
        source,
        stable_id,
        Some(original_game_id),
        root,
        transport,
        |_| {},
    )
    .await
}

#[cfg(test)]
mod scheduled_subject_tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Design slice 11's catalog scale.
    const CATALOG: usize = 1_450;

    fn sha(seed: usize) -> String {
        format!("{seed:064x}")
    }

    /// A signed index naming `count` official subjects; subject `n` is at
    /// revision `n + 1` with entry digest `sha(n)`.
    fn index(count: usize, revised: Option<usize>) -> crate::DefinitionContentIndex {
        let (definitions, contents): (Vec<_>, Vec<_>) = (0..count)
            .map(|n| {
                let (revision, digest) = if revised == Some(n) {
                    (n as u64 + 2, sha(n + count))
                } else {
                    (n as u64 + 1, sha(n))
                };
                let target = format!("sha256/{digest}.json");
                (
                    serde_json::json!({"namespace": "official", "stable_id": format!("subject-{n}"), "revision": revision, "target": target}),
                    serde_json::json!({"target": target, "sha256": digest, "length": 64}),
                )
            })
            .unzip();
        let bytes = serde_json::to_vec(&serde_json::json!({
            "index_schema": 1, "definitions": definitions, "contents": contents,
        }))
        .unwrap();
        crate::DefinitionContentIndex::parse(&bytes).unwrap()
    }

    fn admitted(n: usize, index_sha256: Option<&str>) -> Option<AdmittedSubject> {
        Some(AdmittedSubject {
            policy_sha256: sha(10_000 + n),
            binding: Some(AdmittedBinding {
                definition_revision: n as u64 + 1,
                index_sha256: index_sha256.map(str::to_owned),
                definition_sha256: sha(n),
            }),
        })
    }

    #[test]
    fn a_change_is_what_differs_from_the_stored_admission_in_verified_metadata() {
        let current = index(CATALOG, None);
        let index_sha256 = sha(99);
        let current = IndexedEntries::new(&current, &index_sha256);
        let verified = Some(&current);
        let id = |n: usize| format!("subject-{n}");
        let policy = |n: usize| sha(10_000 + n);
        // Unchanged, at every one of the 1,450 subjects, compared in any case.
        for n in 0..CATALOG {
            assert!(!changed_since_admission(
                &id(n),
                Some(&policy(n).to_uppercase()),
                Some(&admitted(n, None)),
                verified,
            ));
        }
        let n = 1_337;
        // A new signed policy target.
        assert!(changed_since_admission(
            &id(n),
            Some(&sha(1)),
            Some(&admitted(n, None)),
            verified
        ));
        // A subject this library never admitted.
        assert!(changed_since_admission(
            &id(n),
            Some(&policy(n)),
            None,
            verified
        ));
        // A revised indexed entry, with the policy target not yet changed.
        let revised = index(CATALOG, Some(n));
        assert!(changed_since_admission(
            &id(n),
            Some(&policy(n)),
            Some(&admitted(n, None)),
            Some(&IndexedEntries::new(&revised, &index_sha256)),
        ));
        assert!(!changed_since_admission(
            &id(n + 1),
            Some(&policy(n + 1)),
            Some(&admitted(n + 1, None)),
            Some(&IndexedEntries::new(&revised, &index_sha256)),
        ));
        // Removed from the index while a positive admission is retained.
        let shorter = index(n, None);
        assert!(changed_since_admission(
            &id(n),
            Some(&policy(n)),
            Some(&admitted(n, None)),
            Some(&IndexedEntries::new(&shorter, &index_sha256)),
        ));
        // Decision schema 1 binds the whole index.
        assert!(changed_since_admission(
            &id(n),
            Some(&policy(n)),
            Some(&admitted(n, Some(&sha(98)))),
            verified,
        ));
        assert!(!changed_since_admission(
            &id(n),
            Some(&policy(n)),
            Some(&admitted(n, Some(&index_sha256))),
            verified,
        ));
        // A revocation binds no entry; only its policy target can change it.
        let revoked = Some(AdmittedSubject {
            policy_sha256: policy(n),
            binding: None,
        });
        assert!(!changed_since_admission(
            &id(n),
            Some(&policy(n)),
            Some(&revoked),
            Some(&IndexedEntries::new(&shorter, &index_sha256)),
        ));
        // An unreadable index leaves only the signed policy comparison.
        assert!(!changed_since_admission(
            &id(n),
            Some(&policy(n)),
            Some(&admitted(n, None)),
            None
        ));
        assert!(changed_since_admission(
            &id(n),
            Some(&sha(1)),
            Some(&admitted(n, None)),
            None
        ));
        // Unreadable stored state keeps the subject in the plain rotation.
        assert!(!changed_since_admission(
            &id(n),
            Some(&sha(1)),
            Some(&None),
            verified
        ));
    }

    /// Today's behavior, measured: the daily window alone reaches a changed
    /// subject only when the rotation does. A pass runs about every twelve
    /// hours but the window changes once a day, so the worst case is the
    /// rotation cycle in days: 15 at 452 definitions and 46 at 1,450.
    #[test]
    fn rotation_alone_delivers_a_change_only_when_its_window_arrives() {
        for (count, expected) in [(452_usize, 15_u64), (CATALOG, 46)] {
            let subjects: Vec<_> = (0..count).collect();
            let cycle = count.div_ceil(SCHEDULED_SUBJECT_LIMIT) as u64;
            assert_eq!(cycle, expected);
            let mut worst = 0;
            for changed_on in 0..cycle {
                for subject in &subjects {
                    let wait = (changed_on..)
                        .find(|day| scheduled_subjects(&subjects, *day).any(|s| s == subject))
                        .unwrap()
                        - changed_on;
                    worst = worst.max(wait + 1);
                }
            }
            assert_eq!(worst, expected, "{count}");
        }
    }

    #[test]
    fn every_changed_subject_leads_or_alternates_without_a_count_bound() {
        let subjects: Vec<_> = (0..CATALOG).collect();
        for day in [0_u64, 1, 45, 46, 20_000] {
            let window: Vec<_> = scheduled_subjects(&subjects, day).copied().collect();
            // One change anywhere is the first visit of the next pass.
            for changed in 0..CATALOG {
                let order = scheduled_order(&subjects, |s| *s == changed, day);
                assert_eq!(*order[0], changed);
                let rest: Vec<_> = order[1..].iter().map(|s| **s).collect();
                let expected: Vec<_> = window.iter().copied().filter(|s| *s != changed).collect();
                assert_eq!(rest, expected, "day {day} changed {changed}");
            }
            // Far more than 32 changes: all are in the pass, alternating with
            // the unchanged part of the day's window, each visited once.
            let changed = |s: &usize| s.is_multiple_of(3);
            let order = scheduled_order(&subjects, changed, day);
            let unchanged_window: Vec<_> = window.iter().copied().filter(|s| !changed(s)).collect();
            assert_eq!(order.len(), CATALOG.div_ceil(3) + unchanged_window.len());
            assert_eq!(order.iter().collect::<BTreeSet<_>>().len(), order.len());
            for (slot, subject) in order.iter().enumerate() {
                let alternating = slot < 2 * unchanged_window.len();
                if alternating && slot % 2 == 1 {
                    assert_eq!(**subject, unchanged_window[slot / 2]);
                } else {
                    assert!(changed(subject), "slot {slot}");
                }
            }
        }
    }

    /// Simulated passes over 1,450 subjects, two a day, with a visit budget
    /// standing in for the deadline. A visit admits a change (it becomes
    /// unchanged) unless the subject is in `refused`, which a reader keeps
    /// refusing so it stays changed. `arrivals` new changes arrive before
    /// every pass. Returns the subjects re-verified while unchanged and the
    /// longest wait, in days, of any admitted change.
    fn simulate(
        budget: usize,
        arrivals: usize,
        refused: &BTreeSet<usize>,
        days: u64,
    ) -> (BTreeSet<usize>, u64) {
        let subjects: Vec<_> = (0..CATALOG).collect();
        let mut pending: BTreeMap<usize, u64> = BTreeMap::new();
        let mut reverified = BTreeSet::new();
        let mut longest = 0;
        for day in 0..days {
            for pass in 0..2 {
                for k in 0..arrivals {
                    let subject = (day as usize * 97 + pass * 31 + k * 13) % CATALOG;
                    if !refused.contains(&subject) {
                        pending.entry(subject).or_insert(day);
                    }
                }
                let is_changed = |s: &usize| pending.contains_key(s) || refused.contains(s);
                let changed_count = subjects.iter().filter(|s| is_changed(s)).count();
                let unchanged_window = scheduled_subjects(&subjects, day)
                    .filter(|s| !is_changed(s))
                    .count();
                let visited: Vec<_> = scheduled_order(&subjects, is_changed, day)
                    .into_iter()
                    .take(budget)
                    .copied()
                    .collect();
                // Each queue keeps its share of every cut-short pass.
                let changed_slots = visited.iter().filter(|s| is_changed(s)).count();
                assert!(changed_slots >= budget.div_ceil(2).min(changed_count));
                assert!(visited.len() - changed_slots >= (budget / 2).min(unchanged_window));
                for subject in visited {
                    if let Some(arrived) = pending.remove(&subject) {
                        longest = longest.max(day - arrived);
                    } else if !refused.contains(&subject) {
                        reverified.insert(subject);
                    }
                }
            }
        }
        (reverified, longest)
    }

    #[test]
    fn a_change_is_admitted_by_the_next_pass_that_has_room_for_it() {
        // Every pass gets ceil(budget / 2) new changes, and they all fit: each
        // is admitted the day it arrives, while the window keeps rotating.
        for budget in [2_usize, 9, 64] {
            let (reverified, longest) = simulate(budget, budget.div_ceil(2), &BTreeSet::new(), 3);
            assert_eq!(longest, 0, "budget {budget}");
            assert!(!reverified.is_empty(), "budget {budget}");
        }
    }

    #[test]
    fn refused_changes_and_a_change_stream_cannot_starve_either_queue() {
        let cycle = CATALOG.div_ceil(SCHEDULED_SUBJECT_LIMIT) as u64;
        // One subject in seven stays changed for ever; with whole windows
        // every unchanged subject is still re-verified within two cycles,
        // and every admissible change waits at most one cycle.
        let refused: BTreeSet<_> = (0..CATALOG).filter(|s| s.is_multiple_of(7)).collect();
        let (reverified, longest) = simulate(2 * SCHEDULED_SUBJECT_LIMIT, 4, &refused, 2 * cycle);
        assert_eq!(reverified.len() + refused.len(), CATALOG);
        assert!(longest < cycle, "{longest}");
        // Shorter passes: both queues start at the day's rotated position,
        // and that position reaches every subject, so no refused or unchanged
        // subject can hold the first slot of its queue for ever.
        let starts: BTreeSet<_> = (0..CATALOG as u64 * cycle)
            .map(|day| rotation_start(CATALOG, day))
            .collect();
        assert_eq!(starts.len(), CATALOG);
    }

    #[test]
    fn short_daily_budget_eventually_visits_each_subject() {
        for count in [1, 6, 32, 33, 64, 81] {
            let subjects: Vec<_> = (0..count).collect();
            let cycle = (count as usize).div_ceil(SCHEDULED_SUBJECT_LIMIT) as u64;
            for budget in [1, 4] {
                let visited: BTreeSet<_> = (0..count as u64 * cycle)
                    .flat_map(|day| scheduled_subjects(&subjects, day).take(budget).copied())
                    .collect();
                assert_eq!(
                    visited,
                    subjects.iter().copied().collect(),
                    "{count}/{budget}"
                );
            }
        }
    }

    #[test]
    fn daily_window_wraps_within_the_bound_without_duplicates_or_overflow() {
        let subjects: Vec<_> = (0..40).collect();
        let selected: Vec<_> = scheduled_subjects(&subjects, u64::MAX).copied().collect();
        assert_eq!(selected.len(), SCHEDULED_SUBJECT_LIMIT);
        assert_eq!(
            selected.iter().collect::<BTreeSet<_>>().len(),
            SCHEDULED_SUBJECT_LIMIT
        );
        let none = scheduled_subjects::<u32>(&[], u64::MAX).count();
        assert_eq!(none, 0);
    }

    #[test]
    fn full_daily_windows_cover_a_large_stable_set_within_one_cycle() {
        for count in [33_usize, 64, 96, 128, 447, 1_000] {
            let subjects: Vec<_> = (0..count).collect();
            let cycle = count.div_ceil(SCHEDULED_SUBJECT_LIMIT) as u64;
            let covers = |first: u64, days: u64| {
                (first..first + days)
                    .flat_map(|day| scheduled_subjects(&subjects, day).copied())
                    .collect::<BTreeSet<_>>()
                    .len()
                    == count
            };
            for aligned in [0_u64, 7] {
                assert!(covers(aligned * cycle, cycle), "{count} cycle {aligned}");
            }
            for first in 0..3 * cycle {
                assert!(covers(first, 2 * cycle), "{count} from day {first}");
            }
        }
    }
}
