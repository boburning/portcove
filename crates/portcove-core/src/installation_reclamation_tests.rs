use super::*;
use crate::{
    AdapterKind, Catalog, LaunchOwnerKind, LaunchSessionPhase, LaunchSessionRecord, Platform,
    operation::{
        LifecycleFaultInjector, LifecycleOperation, LifecycleOperationKind, OperationStore,
    },
    retained_build::tests::{install, install_fixture_port},
};
use std::sync::Arc;

const PORT: &str = "starship";

/// Three activations: `first` is superseded, `second` is the rollback target
/// and `third` is active. A save in the port's player folder must survive.
fn three_generations() -> (
    tempfile::TempDir,
    PortcoveService,
    [InstallRecord; 3],
    PathBuf,
) {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let first = install(&library, "first", b"first superseded runtime", true);
    let second = install(&library, "second", b"second rollback runtime", true);
    let third = install(&library, "third", b"third active runtime", true);
    let save = library.user_dir(PORT).join("saves/slot1.sav");
    fs::create_dir_all(save.parent().unwrap()).unwrap();
    fs::write(&save, b"player progress").unwrap();
    let service = PortcoveService::new_read_only(library).unwrap();
    (temporary, service, [first, second, third], save)
}

fn holds_of(
    inventory: &InstallationGenerationInventory,
    id: &str,
) -> Vec<InstallationGenerationHold> {
    inventory
        .generations
        .iter()
        .find(|generation| generation.install.id == id)
        .unwrap()
        .holds
        .iter()
        .map(|reason| reason.hold)
        .collect()
}

fn apply(service: &PortcoveService, plan: &str) -> Result<InstallationReclamationResult> {
    let consent = service.authorize_installation_reclamation(PORT, plan)?;
    service.reclaim_installations(PORT, plan, &consent.token)
}

fn row_exists(service: &PortcoveService, id: &str) -> bool {
    Library::install_by_id(&service.library().connection().unwrap(), Some(id))
        .unwrap()
        .is_some()
}

struct FailAt(LifecycleFaultPoint);
impl LifecycleFaultInjector for FailAt {
    fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
        if point == self.0 {
            Err(PortcoveError::state("fixture interrupted reclamation"))
        } else {
            Ok(())
        }
    }
}

#[test]
fn plan_reclaims_only_the_superseded_unreferenced_generation_and_keeps_player_data() {
    let (_temporary, service, [first, second, third], save) = three_generations();
    let inventory = service.installation_generations(PORT).unwrap();
    assert_eq!(inventory.generations.len(), 3);
    assert!(holds_of(&inventory, &first.id).is_empty());
    assert_eq!(
        holds_of(&inventory, &second.id),
        [InstallationGenerationHold::Previous]
    );
    assert_eq!(
        holds_of(&inventory, &third.id),
        [InstallationGenerationHold::Active]
    );
    let first_bytes = b"first superseded runtime".len() as u64;
    assert!(inventory.reclaimable_bytes >= first_bytes);

    let plan = service.preview_installation_reclamation(PORT).unwrap();
    assert!(!plan.resumes_interrupted);
    assert_eq!(plan.reclaim.len(), 1);
    assert_eq!(plan.reclaim[0].install.id, first.id);
    assert_eq!(plan.reclaim[0].path, first.path.canonicalize().unwrap());
    assert_eq!(plan.reclaim_bytes, plan.reclaim[0].bytes);
    // Review is read-only and deterministic.
    assert_eq!(
        service
            .preview_installation_reclamation(PORT)
            .unwrap()
            .plan_sha256,
        plan.plan_sha256
    );

    let result = apply(&service, &plan.plan_sha256).unwrap();
    assert!(!result.resumed && !result.replayed);
    assert_eq!(result.reclaimed.len(), 1);
    assert!(!first.path.exists());
    assert!(!row_exists(&service, &first.id));
    assert!(second.path.is_dir() && third.path.is_dir());
    assert!(row_exists(&service, &second.id) && row_exists(&service, &third.id));
    assert_eq!(fs::read(save).unwrap(), b"player progress");
    // The quarantine is gone; only the small receipt stays.
    let recovery = service.library().recovery_dir();
    let leftovers = fs::read_dir(&recovery)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    assert_eq!(leftovers, [std::ffi::OsString::from(RECORD_DIRECTORY)]);
    // Rollback still has its target.
    assert!(
        service
            .installation_generations(PORT)
            .unwrap()
            .generations
            .iter()
            .any(|generation| generation.install.id == second.id)
    );
}

#[test]
fn replaying_an_applied_plan_is_idempotent_and_an_old_plan_cannot_delete_more() {
    let (_temporary, service, [first, ..], _) = three_generations();
    let plan = service.preview_installation_reclamation(PORT).unwrap();
    let applied = apply(&service, &plan.plan_sha256).unwrap();
    let replayed = apply(&service, &plan.plan_sha256).unwrap();
    assert!(replayed.replayed && !replayed.resumed);
    assert_eq!(replayed.plan_sha256, applied.plan_sha256);
    assert_eq!(replayed.reclaimed[0].install.id, first.id);
    assert_eq!(replayed.completed_at, applied.completed_at);
    // Nothing else is reclaimable now: an empty plan is refused.
    let empty = service.preview_installation_reclamation(PORT).unwrap();
    assert!(empty.reclaim.is_empty());
    assert!(
        service
            .authorize_installation_reclamation(PORT, &empty.plan_sha256)
            .is_err()
    );
}

#[test]
fn a_concurrent_activation_makes_the_plan_stale_and_nothing_is_removed() {
    let (_temporary, service, [first, ..], _) = three_generations();
    let plan = service.preview_installation_reclamation(PORT).unwrap();
    let consent = service
        .authorize_installation_reclamation(PORT, &plan.plan_sha256)
        .unwrap();
    // An install and activation lands between consent and apply.
    install(service.library(), "fourth", b"fourth runtime", true);
    let error = service
        .reclaim_installations(PORT, &plan.plan_sha256, &consent.token)
        .unwrap_err();
    assert_eq!(error.code, crate::ErrorCode::Conflict);
    assert!(first.path.is_dir() && row_exists(&service, &first.id));
    assert!(read_record(service.library(), PORT).unwrap().is_none());
    // Reviewing the old fingerprint again is refused too.
    assert!(
        service
            .authorize_installation_reclamation(PORT, &plan.plan_sha256)
            .is_err()
    );
    // A fresh review now also offers the former rollback target.
    let fresh = service.preview_installation_reclamation(PORT).unwrap();
    assert_eq!(
        fresh
            .reclaim
            .iter()
            .map(|generation| generation.install.id.as_str())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
}

#[test]
fn a_staged_install_makes_the_plan_stale() {
    let (_temporary, service, [first, ..], _) = three_generations();
    let plan = service.preview_installation_reclamation(PORT).unwrap();
    let consent = service
        .authorize_installation_reclamation(PORT, &plan.plan_sha256)
        .unwrap();
    let staged = install(service.library(), "staged", b"staged runtime", false);
    assert!(
        service
            .reclaim_installations(PORT, &plan.plan_sha256, &consent.token)
            .is_err()
    );
    assert!(first.path.is_dir());
    let inventory = service.installation_generations(PORT).unwrap();
    assert_eq!(
        holds_of(&inventory, &staged.id),
        [InstallationGenerationHold::Staged]
    );
}

#[test]
fn interrupted_apply_resumes_from_its_record_at_every_checkpoint() {
    for point in [
        LifecycleFaultPoint::ReclamationJournaled,
        LifecycleFaultPoint::ReclamationQuarantined,
        LifecycleFaultPoint::ReclamationMetadataCommitted,
    ] {
        let (temporary, service, [first, second, third], save) = three_generations();
        let plan = service.preview_installation_reclamation(PORT).unwrap();
        let faulty =
            PortcoveService::with_faults(service.library().clone(), Arc::new(FailAt(point)))
                .unwrap();
        let consent = faulty
            .authorize_installation_reclamation(PORT, &plan.plan_sha256)
            .unwrap();
        faulty
            .reclaim_installations(PORT, &plan.plan_sha256, &consent.token)
            .unwrap_err();
        drop(faulty);
        drop(service);
        let service =
            PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
        if point == LifecycleFaultPoint::ReclamationJournaled {
            assert!(first.path.is_dir());
        } else {
            assert!(!first.path.exists(), "{point:?} quarantined the folder");
        }
        assert_eq!(
            row_exists(&service, &first.id),
            point != LifecycleFaultPoint::ReclamationMetadataCommitted
        );

        // The interrupted plan is reported and blocks other cleanup.
        let inventory = service.installation_generations(PORT).unwrap();
        let pending = inventory.pending_reclamation.as_ref().unwrap();
        assert_eq!(
            pending.plan_sha256.as_deref(),
            Some(plan.plan_sha256.as_str())
        );
        assert_eq!(pending.generations[0].install_id, first.id);
        assert_eq!(
            pending.generations[0].quarantined,
            point != LifecycleFaultPoint::ReclamationJournaled
        );
        assert_eq!(
            pending.generations[0].record_removed,
            point == LifecycleFaultPoint::ReclamationMetadataCommitted
        );
        assert!(service.preview_removal(PORT).is_err());
        let pending = service.preview_installation_reclamation(PORT).unwrap();
        assert!(pending.resumes_interrupted);
        assert_eq!(pending.plan_sha256, plan.plan_sha256);
        assert_eq!(pending.reclaim[0].install.id, first.id);

        let resumed = apply(&service, &plan.plan_sha256).unwrap();
        assert!(resumed.resumed, "{point:?}");
        assert!(!first.path.exists() && !row_exists(&service, &first.id));
        assert!(second.path.is_dir() && third.path.is_dir());
        assert_eq!(fs::read(&save).unwrap(), b"player progress");
        assert!(
            service
                .installation_generations(PORT)
                .unwrap()
                .pending_reclamation
                .is_none()
        );
        // Replaying after resume is still idempotent.
        assert!(apply(&service, &plan.plan_sha256).unwrap().replayed);
    }
}

#[test]
fn resume_restores_the_folder_when_a_protection_appeared_after_interruption() {
    let (temporary, service, [first, ..], _) = three_generations();
    let plan = service.preview_installation_reclamation(PORT).unwrap();
    let faulty = PortcoveService::with_faults(
        service.library().clone(),
        Arc::new(FailAt(LifecycleFaultPoint::ReclamationJournaled)),
    )
    .unwrap();
    let consent = faulty
        .authorize_installation_reclamation(PORT, &plan.plan_sha256)
        .unwrap();
    faulty
        .reclaim_installations(PORT, &plan.plan_sha256, &consent.token)
        .unwrap_err();
    drop(faulty);
    drop(service);
    let service =
        PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
    // Guarded Portcove operations refuse while the cleanup is pending, so the
    // protection here is an unfinished journal written by an older client.
    let store = OperationStore::new(service.library().clone());
    let mut operation = LifecycleOperation::new(
        "older-client-install",
        LifecycleOperationKind::Install,
        PORT,
    );
    store.put(&mut operation).unwrap();
    let error = apply(&service, &plan.plan_sha256).unwrap_err();
    assert_eq!(error.code, crate::ErrorCode::Conflict);
    assert_eq!(
        error.failure.mutation_state,
        crate::MutationState::NoChanges
    );
    assert!(first.path.is_dir() && row_exists(&service, &first.id));
    assert!(read_record(service.library(), PORT).unwrap().is_none());
    assert_eq!(
        holds_of(&service.installation_generations(PORT).unwrap(), &first.id),
        [InstallationGenerationHold::LifecycleWorkPending]
    );
}

fn launch_session(install: &InstallRecord) -> LaunchSessionRecord {
    LaunchSessionRecord {
        id: uuid::Uuid::new_v4().to_string(),
        port_id: PORT.into(),
        install_id: install.id.clone(),
        install_root: install.path.clone(),
        owner_kind: LaunchOwnerKind::Managed,
        supervisor_pid: std::process::id(),
        supervisor_identity: None,
        child_pid: None,
        child_identity: None,
        phase: LaunchSessionPhase::Running,
        outcome: None,
        exit_code: None,
        message: None,
        started_at: Library::now(),
        updated_at: Library::now(),
        finished_at: None,
    }
}

#[test]
fn an_interrupted_cleanup_refuses_selection_activation_binding_and_launch_until_resumed() {
    let (temporary, service, [first, second, third], _) = three_generations();
    let plan = service.preview_installation_reclamation(PORT).unwrap();
    let faulty = PortcoveService::with_faults(
        service.library().clone(),
        Arc::new(FailAt(LifecycleFaultPoint::ReclamationQuarantined)),
    )
    .unwrap();
    let consent = faulty
        .authorize_installation_reclamation(PORT, &plan.plan_sha256)
        .unwrap();
    faulty
        .reclaim_installations(PORT, &plan.plan_sha256, &consent.token)
        .unwrap_err();
    drop(faulty);
    drop(service);
    let service =
        PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
    let library = service.library();
    assert!(!first.path.exists() && row_exists(&service, &first.id));
    let refused = |result: Result<()>, what: &str| {
        let error = result.expect_err(what);
        assert_eq!(error.code, crate::ErrorCode::Conflict, "{what}");
        assert_eq!(
            error.details["pending_plan_sha256"], plan.plan_sha256,
            "{what}"
        );
    };

    // Status reports the pending cleanup and the quarantined installation.
    let status = library.status(PORT, crate::ReleaseChannel::Stable).unwrap();
    let pending = status.pending_reclamation.unwrap();
    assert_eq!(
        pending.plan_sha256.as_deref(),
        Some(plan.plan_sha256.as_str())
    );
    assert!(pending.generations[0].quarantined && !pending.generations[0].record_removed);

    refused(library.rollback(PORT).map(drop), "rollback");
    refused(library.activate_staged(PORT).map(drop), "activation");
    let mut update = second.clone();
    update.id = "update".into();
    refused(library.register_install(&update, false), "update staging");
    refused(library.register_install(&update, true), "update activation");
    let preview = service
        .preview_retained_build_binding(PORT, "custom", &second.id)
        .unwrap();
    let bind = service
        .authorize_retained_build_binding(PORT, "custom", &second.id, &preview.preview_sha256)
        .unwrap();
    refused(
        service
            .bind_retained_build(PORT, "custom", &second.id, &bind.token)
            .map(drop),
        "binding",
    );
    refused(
        library.create_launch_session(&launch_session(&first)),
        "launch of the quarantined installation",
    );
    // The active version stays playable.
    let playing = launch_session(&third);
    library.create_launch_session(&playing).unwrap();
    library
        .connection()
        .unwrap()
        .execute("DELETE FROM launch_sessions", [])
        .unwrap();
    // Nothing above changed the planned state.
    assert!(row_exists(&service, &first.id) && !first.path.exists());
    assert!(
        crate::retained_build::references_from(&library.connection().unwrap())
            .unwrap()
            .is_empty()
    );

    let resumed = apply(&service, &plan.plan_sha256).unwrap();
    assert!(resumed.resumed);
    assert!(!row_exists(&service, &first.id));
    assert!(
        library
            .status(PORT, crate::ReleaseChannel::Stable)
            .unwrap()
            .pending_reclamation
            .is_none()
    );
    library.rollback(PORT).unwrap();
    assert!(second.path.is_dir() && third.path.is_dir());
}

#[test]
fn setup_references_recovery_offers_and_profiles_keep_their_generations() {
    let (_temporary, service, [first, second, _third], _) = three_generations();
    // A setup's current build and a setup's recovery offer.
    for (setup, build) in [("pinned", &first), ("custom", &first), ("custom", &second)] {
        let preview = service
            .preview_retained_build_binding(PORT, setup, &build.id)
            .unwrap();
        let consent = service
            .authorize_retained_build_binding(PORT, setup, &build.id, &preview.preview_sha256)
            .unwrap();
        service
            .bind_retained_build(PORT, setup, &build.id, &consent.token)
            .unwrap();
    }
    let inventory = service.installation_generations(PORT).unwrap();
    let first_holds = &inventory
        .generations
        .iter()
        .find(|generation| generation.install.id == first.id)
        .unwrap()
        .holds;
    assert!(first_holds.contains(&InstallationGenerationHoldReason {
        hold: InstallationGenerationHold::SetupReference,
        detail: Some("pinned".into()),
    }));
    assert!(first_holds.contains(&InstallationGenerationHoldReason {
        hold: InstallationGenerationHold::RecoveryOffer,
        detail: Some("custom".into()),
    }));
    assert!(
        service
            .preview_installation_reclamation(PORT)
            .unwrap()
            .reclaim
            .is_empty()
    );
}

#[test]
fn the_default_profile_keeps_superseded_runtimes_it_offers_for_recovery() {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let first = install(&library, "first", b"first runtime", true);
    let service = PortcoveService::new_read_only(library).unwrap();
    let default = service.ensure_default_profile(PORT).unwrap();
    install(service.library(), "second", b"second runtime", true);
    install(service.library(), "third", b"third runtime", true);
    let inventory = service.installation_generations(PORT).unwrap();
    let holds = holds_of(&inventory, &first.id);
    assert_eq!(holds, [InstallationGenerationHold::RecoveryOffer]);
    assert!(
        inventory
            .generations
            .iter()
            .flat_map(|generation| &generation.holds)
            .any(|reason| reason.detail.as_deref() == Some(default.id.as_str()))
    );
    assert!(
        service
            .preview_installation_reclamation(PORT)
            .unwrap()
            .reclaim
            .is_empty()
    );
}

#[test]
fn unfinished_lifecycle_work_and_running_games_keep_every_generation() {
    let (_temporary, service, [first, ..], _) = three_generations();
    let session = LaunchSessionRecord {
        id: uuid::Uuid::new_v4().to_string(),
        port_id: PORT.into(),
        install_id: "third".into(),
        install_root: first.path.clone(),
        owner_kind: LaunchOwnerKind::Managed,
        supervisor_pid: std::process::id(),
        supervisor_identity: None,
        child_pid: None,
        child_identity: None,
        phase: LaunchSessionPhase::Running,
        outcome: None,
        exit_code: None,
        message: None,
        started_at: Library::now(),
        updated_at: Library::now(),
        finished_at: None,
    };
    service.library().create_launch_session(&session).unwrap();
    assert_eq!(
        holds_of(&service.installation_generations(PORT).unwrap(), &first.id),
        [InstallationGenerationHold::LaunchSession]
    );
    service
        .library()
        .connection()
        .unwrap()
        .execute("DELETE FROM launch_sessions", [])
        .unwrap();

    let store = OperationStore::new(service.library().clone());
    let mut operation =
        LifecycleOperation::new("pending-install", LifecycleOperationKind::Install, PORT);
    store.put(&mut operation).unwrap();
    let inventory = service.installation_generations(PORT).unwrap();
    assert_eq!(
        holds_of(&inventory, &first.id),
        [InstallationGenerationHold::LifecycleWorkPending]
    );
    assert!(
        service
            .preview_installation_reclamation(PORT)
            .unwrap()
            .reclaim
            .is_empty()
    );
}

#[test]
fn folders_outside_managed_ownership_are_never_reclaimed() {
    let (temporary, service, [first, ..], _) = three_generations();
    // A registered record whose folder is outside the versions folder and any
    // owned game output folder, such as an external copy.
    let outside = temporary.path().join("player-folder");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("starship"), b"external runtime").unwrap();
    let mut external = first.clone();
    external.id = "outside".into();
    external.path = outside.clone();
    service
        .library()
        .register_install(&external, false)
        .unwrap();
    service
        .library()
        .connection()
        .unwrap()
        .execute("UPDATE installs SET staged=0 WHERE id='outside'", [])
        .unwrap();
    // A second record sharing the superseded folder.
    let mut shared = first.clone();
    shared.id = "shared".into();
    service.library().register_install(&shared, false).unwrap();
    service
        .library()
        .connection()
        .unwrap()
        .execute("UPDATE installs SET staged=0 WHERE id='shared'", [])
        .unwrap();

    let inventory = service.installation_generations(PORT).unwrap();
    for id in ["outside", "shared", "first"] {
        assert_eq!(
            holds_of(&inventory, id),
            [InstallationGenerationHold::NotPortcoveOwned],
            "{id}"
        );
    }
    assert!(
        service
            .preview_installation_reclamation(PORT)
            .unwrap()
            .reclaim
            .is_empty()
    );
    assert!(outside.join("starship").is_file() && first.path.is_dir());
}

#[cfg(unix)]
#[test]
fn links_inside_a_generation_keep_it() {
    let (temporary, service, [first, ..], _) = three_generations();
    let target = temporary.path().join("elsewhere");
    fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, first.path.join("link")).unwrap();
    assert_eq!(
        holds_of(&service.installation_generations(PORT).unwrap(), &first.id),
        [InstallationGenerationHold::UnclassifiedContents]
    );
    assert!(target.is_dir());
}

fn player_file_hold(inventory: &InstallationGenerationInventory, id: &str) -> String {
    let generation = inventory
        .generations
        .iter()
        .find(|generation| generation.install.id == id)
        .unwrap();
    assert!(!generation.reclaimable);
    let [reason] = generation.holds.as_slice() else {
        panic!("expected exactly one hold: {:?}", generation.holds);
    };
    assert_eq!(
        reason.hold,
        InstallationGenerationHold::PlayerFilesPresent,
        "{reason:?}"
    );
    reason.detail.clone().unwrap()
}

#[test]
fn player_files_inside_a_portable_generation_keep_it() {
    let catalog = Catalog::embedded().unwrap();
    let platform = Platform::current().unwrap();
    let port = catalog
        .ports()
        .iter()
        .find(|port| {
            port.adapter == AdapterKind::NativePortable
                && port
                    .executable_hints
                    .get(&platform)
                    .is_some_and(|hints| !hints.is_empty())
                && crate::InstallQualification::from_catalog(&catalog, &port.id, platform).is_ok()
        })
        .expect("the embedded catalog has a native-portable port for this platform");
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let first = install_fixture_port(&library, &catalog, &port.id, "first", "v1", b"one", true);
    install_fixture_port(&library, &catalog, &port.id, "second", "v2", b"two", true);
    install_fixture_port(&library, &catalog, &port.id, "third", "v3", b"three", true);
    let service = PortcoveService::new_read_only(library).unwrap();
    // The untouched fixture is reclaimable, so the hold below is the save's.
    assert!(
        service
            .installation_generations(&port.id)
            .unwrap()
            .generations
            .iter()
            .any(|generation| generation.install.id == first.id && generation.reclaimable)
    );
    let saved = first.path.join("player-save.dat");
    fs::write(&saved, b"portable progress").unwrap();
    let detail = player_file_hold(
        &service.installation_generations(&port.id).unwrap(),
        &first.id,
    );
    assert!(detail.contains("player-save.dat"), "{detail}");
    assert_eq!(fs::read(saved).unwrap(), b"portable progress");
}

#[test]
fn unshipped_files_keep_a_generation_for_every_adapter() {
    // `starship` is not a portable adapter; its unshipped files still count.
    let (_temporary, service, [first, ..], _) = three_generations();
    let config = first.path.join("saves/slot2.sav");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, b"progress the game wrote next to itself").unwrap();
    let detail = player_file_hold(&service.installation_generations(PORT).unwrap(), &first.id);
    assert!(detail.contains("saves/slot2.sav"), "{detail}");
    assert!(
        service
            .preview_installation_reclamation(PORT)
            .unwrap()
            .reclaim
            .is_empty()
    );
}

/// Four activations: `first` and `second` are superseded and reclaimable.
fn four_generations() -> (tempfile::TempDir, PortcoveService, [InstallRecord; 4]) {
    let temporary = tempfile::tempdir().unwrap();
    let library = Library::open(temporary.path().join("library")).unwrap();
    let first = install(&library, "first", b"first superseded runtime", true);
    let second = install(&library, "second", b"second superseded runtime", true);
    let third = install(&library, "third", b"third rollback runtime", true);
    let fourth = install(&library, "fourth", b"fourth active runtime", true);
    let service = PortcoveService::new_read_only(library).unwrap();
    (temporary, service, [first, second, third, fourth])
}

/// Interrupts apply after the first planned folder moved, then reopens.
fn interrupted_after_first_move(
    temporary: &tempfile::TempDir,
    service: PortcoveService,
) -> (PortcoveService, String) {
    let plan = service.preview_installation_reclamation(PORT).unwrap();
    assert_eq!(plan.reclaim.len(), 2);
    let faulty = PortcoveService::with_faults(
        service.library().clone(),
        Arc::new(FailAt(
            LifecycleFaultPoint::ReclamationGenerationQuarantined,
        )),
    )
    .unwrap();
    let consent = faulty
        .authorize_installation_reclamation(PORT, &plan.plan_sha256)
        .unwrap();
    let error = faulty
        .reclaim_installations(PORT, &plan.plan_sha256, &consent.token)
        .unwrap_err();
    assert_eq!(
        error.failure.mutation_state,
        crate::MutationState::RecoveryRequired
    );
    drop(faulty);
    drop(service);
    let service =
        PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
    (service, plan.plan_sha256)
}

#[test]
fn a_rename_failing_partway_is_reported_and_resumes_cleanly() {
    let (temporary, service, [first, second, third, fourth]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    // Doctor attributes the moved folder to the cleanup, not to stale metadata.
    let repair = service.repair_plan().unwrap();
    let item = repair
        .items
        .iter()
        .find(|item| item.path.as_deref() == Some(first.path.as_path()))
        .unwrap();
    assert_eq!(item.kind, crate::RepairItemKind::CleanupPending);
    assert!(item.proposed_action.contains(&plan));
    let pending = service
        .installation_generations(PORT)
        .unwrap()
        .pending_reclamation
        .unwrap();
    let moved = pending
        .generations
        .iter()
        .map(|generation| (generation.install_id.as_str(), generation.quarantined))
        .collect::<Vec<_>>();
    assert_eq!(moved, [("first", true), ("second", false)]);
    assert!(!first.path.exists() && second.path.is_dir());
    let resumed = apply(&service, &plan).unwrap();
    assert!(resumed.resumed);
    assert!(!first.path.exists() && !second.path.exists());
    assert!(third.path.is_dir() && fourth.path.is_dir());
}

#[test]
fn resume_moves_everything_back_when_contents_changed_after_interruption() {
    let (temporary, service, [first, second, ..]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    // The game kept running from the unmoved version and saved into it.
    let save = second.path.join("save.dat");
    fs::write(&save, b"progress written after the interruption").unwrap();
    let error = apply(&service, &plan).unwrap_err();
    assert_eq!(error.code, crate::ErrorCode::Conflict);
    assert_eq!(
        error.failure.mutation_state,
        crate::MutationState::NoChanges
    );
    assert_eq!(error.details["install_ids"], "second");
    assert!(first.path.is_dir(), "the moved folder is back");
    assert_eq!(
        fs::read(&save).unwrap(),
        b"progress written after the interruption"
    );
    assert!(row_exists(&service, &first.id) && row_exists(&service, &second.id));
    assert!(read_record(service.library(), PORT).unwrap().is_none());
    let inventory = service.installation_generations(PORT).unwrap();
    assert!(inventory.pending_reclamation.is_none());
    assert!(
        inventory
            .generations
            .iter()
            .any(|g| g.install.id == first.id && g.reclaimable)
    );
}

#[test]
fn a_missing_folder_strands_the_resume_until_the_cleanup_is_cancelled() {
    let (temporary, service, [first, second, ..]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    fs::remove_dir_all(&second.path).unwrap();
    let error = apply(&service, &plan).unwrap_err();
    assert_eq!(
        error.failure.mutation_state,
        crate::MutationState::RecoveryRequired
    );
    assert!(error.details["next_step"].contains("reclaim-abandon"));
    assert!(read_record(service.library(), PORT).unwrap().is_some());

    // A cancel for another plan is refused; the pending plan cancels.
    assert!(
        service
            .abandon_installation_reclamation(PORT, Some("other"), false)
            .is_err()
    );
    let abandoned = service
        .abandon_installation_reclamation(PORT, Some(&plan), false)
        .unwrap();
    assert_eq!(abandoned.restored, ["first"]);
    assert_eq!(abandoned.unrestored.len(), 1);
    assert_eq!(abandoned.unrestored[0].install_id, "second");
    assert!(first.path.is_dir() && row_exists(&service, &first.id));
    assert!(
        service
            .library()
            .status(PORT, crate::ReleaseChannel::Stable)
            .unwrap()
            .pending_reclamation
            .is_none()
    );
    assert!(
        !fs::read_dir(service.library().recovery_dir())
            .unwrap()
            .any(|entry| entry.unwrap().file_name() != RECORD_DIRECTORY),
        "empty quarantine folders are removed"
    );
    // The port works again.
    service.library().rollback(PORT).unwrap();
}

#[test]
fn cancelling_after_quarantine_restores_every_folder_and_deletes_nothing() {
    let (temporary, service, [first, second, ..]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    let abandoned = service
        .abandon_installation_reclamation(PORT, None, false)
        .unwrap();
    assert_eq!(abandoned.plan_sha256.as_deref(), Some(plan.as_str()));
    assert_eq!(abandoned.restored, ["first", "second"]);
    assert!(abandoned.unrestored.is_empty());
    assert!(first.path.is_dir() && second.path.is_dir());
    assert!(
        service
            .abandon_installation_reclamation(PORT, None, false)
            .is_err(),
        "nothing left to cancel"
    );
}

#[test]
fn relocation_rollback_and_removal_wait_for_an_interrupted_cleanup() {
    let (temporary, service, _) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    let refused = |error: PortcoveError| {
        assert_eq!(error.code, crate::ErrorCode::Conflict);
        assert_eq!(error.details["pending_plan_sha256"], plan);
    };
    refused(
        service
            .plan_output_relocation(PORT, &temporary.path().join("elsewhere"))
            .unwrap_err(),
    );
    refused(service.library().rollback(PORT).unwrap_err());
    refused(service.preview_removal(PORT).unwrap_err());
    refused(service.library().remove_port(PORT).unwrap_err());
    assert!(apply(&service, &plan).unwrap().resumed);
}

#[test]
fn an_unreadable_record_holds_only_its_port_and_can_be_cancelled() {
    let (_temporary, service, [first, ..], _) = three_generations();
    let path = record_path(service.library(), PORT);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"{ not a record").unwrap();
    // Library status still works and reports the problem for this port.
    let status = service
        .library()
        .status(PORT, crate::ReleaseChannel::Stable)
        .unwrap();
    let pending = status.pending_reclamation.unwrap();
    assert!(pending.plan_sha256.is_none() && pending.problem.is_some());
    assert!(
        service
            .library()
            .status("shipwright", crate::ReleaseChannel::Stable)
            .unwrap()
            .pending_reclamation
            .is_none()
    );
    assert!(
        holds_of(&service.installation_generations(PORT).unwrap(), &first.id)
            .contains(&InstallationGenerationHold::ReclamationPending)
    );
    assert!(service.library().rollback(PORT).is_err());
    assert!(
        service
            .library()
            .create_launch_session(&launch_session(&first))
            .is_err()
    );
    let abandoned = service
        .abandon_installation_reclamation(PORT, None, false)
        .unwrap();
    let preserved = abandoned.preserved_record.unwrap();
    assert_eq!(fs::read(&preserved).unwrap(), b"{ not a record");
    assert!(
        service
            .library()
            .status(PORT, crate::ReleaseChannel::Stable)
            .unwrap()
            .pending_reclamation
            .is_none()
    );
    service.library().rollback(PORT).unwrap();
}

#[test]
fn pending_carries_setup_switches_and_file_preservation_keep_generations() {
    let (_temporary, service, [first, ..], _) = three_generations();
    let connection = service.library().connection().unwrap();
    connection
        .execute(
            "INSERT INTO carried_files(install_id, path, state, sha256, source_install_id, lineage, format)
             VALUES ('third', 'saves/slot1.sav', 'pending', ?1, 'first', 'lineage', 1)",
            ["a".repeat(64)],
        )
        .unwrap();
    assert_eq!(
        holds_of(&service.installation_generations(PORT).unwrap(), &first.id),
        [InstallationGenerationHold::CarryPending]
    );
    connection.execute("DELETE FROM carried_files", []).unwrap();

    let layout = crate::profile_deploy::Layout::for_user(&service.library().user_dir(PORT));
    fs::create_dir_all(layout.journal().parent().unwrap()).unwrap();
    fs::write(layout.journal(), b"{}").unwrap();
    assert_eq!(
        holds_of(&service.installation_generations(PORT).unwrap(), &first.id),
        [InstallationGenerationHold::SetupSwitchPending]
    );
    fs::remove_file(layout.journal()).unwrap();

    let preservation = layout.store().join("file-preservation.json");
    fs::create_dir_all(preservation.parent().unwrap()).unwrap();
    fs::write(&preservation, b"{}").unwrap();
    assert_eq!(
        holds_of(&service.installation_generations(PORT).unwrap(), &first.id),
        [InstallationGenerationHold::FilePreservationPending]
    );
    fs::remove_file(preservation).unwrap();
    assert!(holds_of(&service.installation_generations(PORT).unwrap(), &first.id).is_empty());
}

#[test]
fn a_registered_folder_nested_inside_a_generation_keeps_both() {
    let (_temporary, service, [first, ..], _) = three_generations();
    let mut nested = first.clone();
    nested.id = "nested".into();
    nested.path = first.path.join("nested");
    fs::create_dir_all(&nested.path).unwrap();
    service.library().register_install(&nested, false).unwrap();
    service
        .library()
        .connection()
        .unwrap()
        .execute("UPDATE installs SET staged=0 WHERE id='nested'", [])
        .unwrap();
    let inventory = service.installation_generations(PORT).unwrap();
    for id in ["first", "nested"] {
        assert_eq!(
            holds_of(&inventory, id),
            [InstallationGenerationHold::NotPortcoveOwned],
            "{id}"
        );
    }
}

#[test]
fn cancelling_keeps_the_record_while_a_registered_version_cannot_move_back() {
    let (temporary, service, [first, ..]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    // Something now occupies the original location, so the move back fails.
    fs::create_dir_all(&first.path).unwrap();
    let error = service
        .abandon_installation_reclamation(PORT, Some(&plan), false)
        .unwrap_err();
    assert_eq!(
        error.failure.mutation_state,
        crate::MutationState::RecoveryRequired
    );
    assert!(error.details["unrestored"].contains("first"));
    assert!(read_record(service.library(), PORT).unwrap().is_some());
    // Once the location is free, cancelling again restores the version.
    fs::remove_dir(&first.path).unwrap();
    let abandoned = service
        .abandon_installation_reclamation(PORT, Some(&plan), false)
        .unwrap();
    assert!(abandoned.restored.contains(&"first".to_owned()));
    assert!(first.path.is_dir() && row_exists(&service, &first.id));
    assert!(read_record(service.library(), PORT).unwrap().is_none());
}

#[test]
fn a_cleanup_whose_rows_are_already_removed_finishes_instead_of_cancelling() {
    let (temporary, service, [first, ..], save) = three_generations();
    let plan = service.preview_installation_reclamation(PORT).unwrap();
    let faulty = PortcoveService::with_faults(
        service.library().clone(),
        Arc::new(FailAt(LifecycleFaultPoint::ReclamationMetadataCommitted)),
    )
    .unwrap();
    let consent = faulty
        .authorize_installation_reclamation(PORT, &plan.plan_sha256)
        .unwrap();
    faulty
        .reclaim_installations(PORT, &plan.plan_sha256, &consent.token)
        .unwrap_err();
    drop(faulty);
    drop(service);
    let service =
        PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
    assert!(!row_exists(&service, &first.id));
    let error = service
        .abandon_installation_reclamation(PORT, None, false)
        .unwrap_err();
    assert_eq!(error.code, crate::ErrorCode::Conflict);
    assert!(error.details["next_step"].contains("installation reclaim starship"));
    assert!(read_record(service.library(), PORT).unwrap().is_some());
    assert!(apply(&service, &plan.plan_sha256).unwrap().resumed);
    assert!(
        !fs::read_dir(service.library().recovery_dir())
            .unwrap()
            .any(|entry| entry.unwrap().file_name() != RECORD_DIRECTORY),
        "finishing removed the moved-aside folder"
    );
    assert_eq!(fs::read(&save).unwrap(), b"player progress");
}

#[test]
fn a_record_with_a_non_uuid_operation_is_unreadable_and_never_drives_deletion() {
    let (temporary, service, [first, second, ..]) = four_generations();
    let (service, _plan) = interrupted_after_first_move(&temporary, service);
    let path = record_path(service.library(), PORT);
    for operation in [
        "",
        ".",
        "..",
        "../..",
        "00000000-0000-0000-0000-00000000000G",
    ] {
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        record["operation_id"] = serde_json::Value::from(operation);
        fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
        let pending = service
            .library()
            .status(PORT, crate::ReleaseChannel::Stable)
            .unwrap()
            .pending_reclamation
            .unwrap();
        assert!(pending.problem.is_some(), "{operation:?}");
        let consent = service.authorize_installation_reclamation(PORT, "a".repeat(64).as_str());
        assert!(consent.is_err(), "{operation:?}");
    }
    let abandoned = service
        .abandon_installation_reclamation(PORT, None, false)
        .unwrap();
    assert!(abandoned.preserved_record.is_some());
    // The moved-aside folder is untouched; nothing was deleted.
    assert!(!first.path.exists() && second.path.is_dir());
    assert!(
        fs::read_dir(service.library().recovery_dir())
            .unwrap()
            .any(|entry| entry.unwrap().file_name() != RECORD_DIRECTORY)
    );
}

#[test]
fn a_folder_at_both_locations_can_be_released_without_deleting_either_copy() {
    let (temporary, service, [first, ..]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    fs::create_dir_all(&first.path).unwrap();
    fs::write(first.path.join("new.txt"), b"placed later").unwrap();
    let refused = service
        .abandon_installation_reclamation(PORT, Some(&plan), false)
        .unwrap_err();
    assert!(refused.details["unrestored"].contains("both"));
    assert!(refused.details["next_step"].contains("--release-unrestored"));
    // Releasing needs the exact plan.
    assert!(
        service
            .abandon_installation_reclamation(PORT, None, true)
            .is_err()
    );
    assert!(read_record(service.library(), PORT).unwrap().is_some());
    let released = service
        .abandon_installation_reclamation(PORT, Some(&plan), true)
        .unwrap();
    let kept = released
        .unrestored
        .iter()
        .find(|generation| generation.install_id == first.id)
        .unwrap();
    let moved = kept.path.clone().unwrap();
    assert!(moved.is_dir(), "the moved copy is kept and reported");
    assert_eq!(
        fs::read(first.path.join("new.txt")).unwrap(),
        b"placed later"
    );
    assert!(
        !row_exists(&service, &first.id),
        "the released version is no longer registered to the unrelated folder"
    );
    assert!(read_record(service.library(), PORT).unwrap().is_none());
    // The port works again, including removal.
    service.library().rollback(PORT).unwrap();
    let removal = service.preview_removal(PORT).unwrap();
    assert!(!removal.managed_paths.contains(&first.path));
}

#[test]
fn an_unavailable_location_holds_the_cleanup_until_it_is_released() {
    let (temporary, service, [first, ..]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    let path = record_path(service.library(), PORT);
    let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let unavailable = temporary.path().join("unmounted-drive/first");
    for generation in record["generations"].as_array_mut().unwrap() {
        if generation["install"]["id"] == first.id.as_str() {
            generation["path"] = serde_json::Value::from(unavailable.display().to_string());
        }
    }
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let refused = service
        .abandon_installation_reclamation(PORT, Some(&plan), false)
        .unwrap_err();
    assert_eq!(
        refused.failure.mutation_state,
        crate::MutationState::RecoveryRequired
    );
    assert!(read_record(service.library(), PORT).unwrap().is_some());
    let released = service
        .abandon_installation_reclamation(PORT, Some(&plan), true)
        .unwrap();
    assert!(
        released
            .unrestored
            .iter()
            .any(|generation| generation.install_id == first.id && generation.path.is_none())
    );
    assert!(read_record(service.library(), PORT).unwrap().is_none());
    assert!(
        fs::read_dir(service.library().recovery_dir())
            .unwrap()
            .any(|entry| entry.unwrap().file_name() != RECORD_DIRECTORY),
        "the moved folder is never deleted"
    );
    assert!(!row_exists(&service, &first.id));
}

#[test]
fn a_committed_cleanup_with_an_unavailable_location_can_be_released() {
    let (temporary, service, [first, ..], save) = three_generations();
    let plan = service.preview_installation_reclamation(PORT).unwrap();
    let faulty = PortcoveService::with_faults(
        service.library().clone(),
        Arc::new(FailAt(LifecycleFaultPoint::ReclamationMetadataCommitted)),
    )
    .unwrap();
    let consent = faulty
        .authorize_installation_reclamation(PORT, &plan.plan_sha256)
        .unwrap();
    faulty
        .reclaim_installations(PORT, &plan.plan_sha256, &consent.token)
        .unwrap_err();
    drop(faulty);
    drop(service);
    let service =
        PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
    let path = record_path(service.library(), PORT);
    let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record["generations"][0]["path"] = serde_json::Value::from(
        temporary
            .path()
            .join("unmounted-drive/first")
            .display()
            .to_string(),
    );
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    // Finishing cannot resolve the location and plain cancel points to finish.
    assert!(apply(&service, &plan.plan_sha256).is_err());
    assert!(
        service
            .abandon_installation_reclamation(PORT, Some(&plan.plan_sha256), false)
            .is_err()
    );
    let released = service
        .abandon_installation_reclamation(PORT, Some(&plan.plan_sha256), true)
        .unwrap();
    assert_eq!(released.unrestored[0].install_id, first.id);
    assert!(read_record(service.library(), PORT).unwrap().is_none());
    assert!(!row_exists(&service, &first.id));
    assert_eq!(fs::read(&save).unwrap(), b"player progress");
    service.library().rollback(PORT).unwrap();
}

#[test]
fn release_keeps_a_row_another_client_changed_after_review() {
    let (temporary, service, [first, ..]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    fs::create_dir_all(&first.path).unwrap();
    service
        .library()
        .connection()
        .unwrap()
        .execute(
            "UPDATE installs SET version='rewritten' WHERE id=?1",
            [&first.id],
        )
        .unwrap();
    let released = service
        .abandon_installation_reclamation(PORT, Some(&plan), true)
        .unwrap();
    let kept = released
        .unrestored
        .iter()
        .find(|generation| generation.install_id == first.id)
        .unwrap();
    assert!(kept.reason.contains("changed after review"));
    assert!(row_exists(&service, &first.id));
    assert!(read_record(service.library(), PORT).unwrap().is_none());
}

#[test]
fn release_forgets_unchanged_rows_and_keeps_changed_ones_in_one_pass() {
    let (temporary, service, [first, second, ..]) = four_generations();
    let (service, plan) = interrupted_after_first_move(&temporary, service);
    // Neither version can move back: the first has a folder at both
    // locations and the second, still in place, has lost its folder.
    fs::create_dir_all(&first.path).unwrap();
    fs::remove_dir_all(&second.path).unwrap();
    let path = record_path(service.library(), PORT);
    let record: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(record["generations"].as_array().unwrap().len() >= 2);
    service
        .library()
        .connection()
        .unwrap()
        .execute(
            "UPDATE installs SET version='rewritten' WHERE id=?1",
            [&second.id],
        )
        .unwrap();
    let released = service
        .abandon_installation_reclamation(PORT, Some(&plan), true)
        .unwrap();
    // The unchanged, unrestored version is forgotten; its moved copy stays.
    let forgotten = released
        .unrestored
        .iter()
        .find(|generation| generation.install_id == first.id)
        .unwrap();
    assert!(forgotten.reason.contains("no longer lists"));
    assert!(forgotten.path.as_ref().is_some_and(|path| path.is_dir()));
    assert!(!row_exists(&service, &first.id));
    // The changed version stays listed and says so.
    let kept = released
        .unrestored
        .iter()
        .find(|generation| generation.install_id == second.id)
        .unwrap();
    assert!(kept.reason.contains("changed after review"));
    assert!(row_exists(&service, &second.id));
    assert!(read_record(service.library(), PORT).unwrap().is_none());
}
