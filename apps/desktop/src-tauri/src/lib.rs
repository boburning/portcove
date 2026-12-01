// The transport inventory in desktop_contract is one large json! literal.
#![recursion_limit = "256"]
mod adoption;
mod application_update;
mod application_update_admission;
mod artwork;
mod atomic_files;
mod automatic_snapshots;
mod backup_review;
mod bug_report;
mod catalog;
mod catalog_download;
mod cli_context;
mod dat_commands;
#[doc(hidden)]
pub mod desktop_contract;
mod diagnostics;
mod diagnostics_events;
mod diagnostics_writer;
mod external_runtime_commands;
mod favorite_commands;
mod frontend_diagnostics;
mod game_settings_commands;
mod game_updates;
mod ghostship_recovery;
mod host_startup;
mod installed_update_checks;
mod library_recovery_bundle;
mod library_selection;
mod library_transfer;
mod managed_install_review;
mod mod_file_commands;
mod mod_original_commands;
mod mod_setup_commands;
mod organization_commands;
#[cfg(test)]
mod outbound_inventory;
mod output_location;
mod portable_saves_commands;
mod preparation;
mod ready_notices;
mod recent_play_shortcuts;
mod removal;
#[cfg(any(windows, target_os = "linux"))]
mod runtime_support;
mod source_removal;
mod startup_context;
pub mod steam_artwork;
pub mod steam_entries;
pub mod steam_entry_commands;
mod steamgriddb;
mod transport;
mod webview_boundary;
#[cfg(feature = "native-compatibility-qualification")]
mod webview_boundary_qualification;
mod webview_environment;
mod windows_installation;

use transport::{
    BootstrapStatus, DesktopError, DesktopWorkspaceSnapshot, InstallInput, LaunchResult,
    SourceBatchOutcome, UpdateCheckOutcome,
};

use std::{
    fs,
    future::Future,
    path::{Path, PathBuf},
    process::Stdio,
    thread,
    time::Duration,
};

use portcove_core::{
    ApplicationRuntimeGuard, BackupInventory, BackupRecord, CatalogDocument, ChildProcessClass,
    ChildProcessPolicy, CompositeReleaseProvider, DoctorReport, GithubAuthStatus,
    GithubDeviceLogin, GithubDeviceLoginResult, GithubReleaseProvider, HostPreferenceStore,
    HostToolProbeResult, HostToolStatus, IdentifiedLaunchRequest, InstallPlan, InstallRecord,
    LaunchSessionView, LaunchStdio, Library, LibraryChangeObserver, LibraryMetadataFile,
    LibrarySelection, LibrarySelectionSource, OperationCoordinator, OperationEvent,
    OperationResult, PortStatus, PortcoveError, PortcoveService, ReleaseChannel, ReleaseProvider,
    SourceDiscoveryLimits, SourceImportMode, SourceImportPlan, SourceImportResult,
    SourceInboxPaths, SourceInboxResolution, SourceInspectionReport, SourceIntakeInspection,
    SourceRecord, SourceRelinkPlan, UpdateCheck, UpdatePolicy, VerificationReport,
};
use serde::{Deserialize, Serialize};
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use transport::{
    DESKTOP_EVENT_LIBRARY_CHANGED, DESKTOP_EVENT_OPERATION, MAIN_WINDOW_LABEL, emit_desktop_event,
};

type LaunchObservation = (Library, String);
type LaunchObserver =
    std::sync::Arc<std::sync::Mutex<Option<std::sync::mpsc::Sender<LaunchObservation>>>>;
const LAUNCH_ACCEPTANCE_POLL_INTERVAL: Duration = Duration::from_millis(25);

/// A launch being followed: its library, request id, the last relayed progress sequence and the
/// stamp (modification time, length) of the progress file when it was last read, and whether
/// recovery of its session was already started.
type ObservedLaunch = (
    Library,
    String,
    std::cell::Cell<Option<u64>>,
    std::cell::Cell<Option<(std::time::SystemTime, u64)>>,
    std::cell::Cell<bool>,
);

fn new_launch_observation(library: Library, request_id: String) -> ObservedLaunch {
    // A supervisor already gone when observation begins (Desktop restarted mid-launch) is what
    // startup recovery handles; only one that ends later is recovered by the observer.
    let already_lost = library.launch_supervisor_lost(&request_id).unwrap_or(false);
    (
        library,
        request_id,
        std::cell::Cell::new(None),
        std::cell::Cell::new(None),
        std::cell::Cell::new(already_lost),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LaunchObservationState {
    Active,
    Complete,
    Retry,
}

#[derive(Clone)]
struct ReadyDesktopState {
    library: Library,
    workspace_observer: std::sync::Arc<std::sync::Mutex<LibraryChangeObserver>>,
    selection: LibrarySelection,
    github: std::sync::Arc<GithubReleaseProvider>,
    releases: std::sync::Arc<CompositeReleaseProvider>,
}

#[derive(Clone)]
struct DesktopState {
    initialization: std::sync::Arc<std::sync::Mutex<DesktopResult<ReadyDesktopState>>>,
    preferences: DesktopResult<HostPreferenceStore>,
    generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    launch_observer: LaunchObserver,
}

type DesktopResult<T> = std::result::Result<T, DesktopError>;

#[derive(Default)]
pub(crate) struct BlockingWorkerState {
    active: usize,
    restart_pending: bool,
}

impl BlockingWorkerState {
    fn begin_worker(&mut self) -> Result<(), ()> {
        if self.restart_pending {
            return Err(());
        }
        self.active = self.active.checked_add(1).ok_or(())?;
        Ok(())
    }

    fn finish_worker(&mut self) {
        self.active = self.active.saturating_sub(1);
    }

    fn begin_restart(&mut self) -> Result<(), ()> {
        if self.active != 0 || self.restart_pending {
            return Err(());
        }
        self.restart_pending = true;
        Ok(())
    }
}

static BLOCKING_WORKERS: std::sync::LazyLock<BlockingWorkerGate> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(BlockingWorkerState::default()));

pub(crate) type BlockingWorkerGate = std::sync::Mutex<BlockingWorkerState>;

struct ActiveBlockingWorker {
    gate: &'static BlockingWorkerGate,
}

impl ActiveBlockingWorker {
    fn begin() -> DesktopResult<Self> {
        Self::begin_in(&BLOCKING_WORKERS)
    }

    fn begin_in(gate: &'static BlockingWorkerGate) -> DesktopResult<Self> {
        let mut state = gate.lock().map_err(|_| {
            DesktopError::from(PortcoveError::state("Desktop worker state is unavailable."))
        })?;
        state.begin_worker().map_err(|_| {
            DesktopError::from(PortcoveError::conflict(
                "Portcove is installing an application update.",
            ))
        })?;
        Ok(Self { gate })
    }
}

impl Drop for ActiveBlockingWorker {
    fn drop(&mut self) {
        if let Ok(mut state) = self.gate.lock() {
            state.finish_worker();
        }
    }
}

/// Refuses new backend workers (including game launches) until it is dropped
/// uncommitted, or for the rest of the process once committed.
pub(crate) struct BlockingWorkerRestartGuard {
    gate: &'static BlockingWorkerGate,
    committed: bool,
}

impl BlockingWorkerRestartGuard {
    pub(crate) fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for BlockingWorkerRestartGuard {
    fn drop(&mut self) {
        if !self.committed
            && let Ok(mut state) = self.gate.lock()
        {
            state.restart_pending = false;
        }
    }
}

pub(crate) fn block_workers_for_restart_in(
    gate: &'static BlockingWorkerGate,
) -> DesktopResult<BlockingWorkerRestartGuard> {
    let mut state = gate.lock().map_err(|_| {
        DesktopError::from(PortcoveError::state("Desktop worker state is unavailable."))
    })?;
    state.begin_restart().map_err(|_| {
        DesktopError::from(PortcoveError::conflict(
            "Portcove is finishing active work. Wait for it to complete before updating.",
        ))
    })?;
    Ok(BlockingWorkerRestartGuard {
        gate,
        committed: false,
    })
}

/// The diagnostics producer, shared so both normal exit and the updater's
/// Windows `process::exit` path can close it.
#[derive(Clone)]
pub(crate) struct ExitDiagnostics(
    std::sync::Arc<std::sync::Mutex<Option<crate::diagnostics_writer::Guard>>>,
);

/// Completes this process's diagnostics session when Tauri clears its resource
/// table, which `cleanup_before_exit` does before a later launch that forwarded
/// its arguments to the running instance exits.
#[cfg_attr(not(all(windows, not(test))), allow(dead_code))]
struct DiagnosticsCloser(ExitDiagnostics);

impl tauri::Resource for DiagnosticsCloser {}

impl Drop for DiagnosticsCloser {
    fn drop(&mut self) {
        self.0.shutdown();
    }
}

impl ExitDiagnostics {
    fn new(guard: Option<crate::diagnostics_writer::Guard>) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(guard)))
    }

    pub(crate) fn shutdown(&self) {
        if let Ok(mut guard) = self.0.lock() {
            diagnostics::shutdown(&mut guard);
        }
    }
}

fn initialization_snapshot(state: &DesktopState) -> (DesktopResult<ReadyDesktopState>, u64) {
    match state.initialization.lock() {
        Ok(initialization) => (initialization.clone(), state_generation(state)),
        Err(_) => (
            Err(PortcoveError::state("desktop state lock was poisoned").into()),
            state_generation(state),
        ),
    }
}

fn ready(state: &DesktopState) -> DesktopResult<ReadyDesktopState> {
    initialization_snapshot(state).0
}

fn github_status_observation(
    state: &DesktopState,
) -> DesktopResult<
    impl std::future::Future<Output = portcove_core::Result<GithubAuthStatus>> + Send + 'static + use<>,
> {
    Ok(ready(state)?.github.auth_status())
}

/// Detail marking the placeholder held while the startup worker opens the
/// library. Commands that need a library see an ordinary `state` refusal.
const LIBRARY_INITIALIZING: &str = "library_initializing";

/// Wakes `get_bootstrap_status` callers once the startup worker settles.
static STARTUP_SETTLED: tokio::sync::Notify = tokio::sync::Notify::const_new();

fn startup_pending() -> DesktopError {
    PortcoveError::state("Portcove is still opening the library")
        .detail(LIBRARY_INITIALIZING, "true")
        .into()
}

fn is_startup_pending(initialization: &DesktopResult<ReadyDesktopState>) -> bool {
    initialization
        .as_ref()
        .err()
        .is_some_and(|error| error.details.contains_key(LIBRARY_INITIALIZING))
}

fn require_no_library_handoff(
    initialization: &DesktopResult<ReadyDesktopState>,
) -> DesktopResult<()> {
    if is_startup_pending(initialization) {
        return Err(PortcoveError::conflict("Portcove is still opening the library").into());
    }
    if initialization.as_ref().err().is_some_and(|error| {
        error.details.contains_key("transfer_in_progress")
            || error.details.contains_key("library_switch_in_progress")
            || error
                .details
                .contains_key(application_update::UPDATE_IN_PROGRESS_DETAIL)
    }) {
        return Err(PortcoveError::conflict("a library handoff is already in progress").into());
    }
    Ok(())
}

fn service(state: &DesktopState) -> DesktopResult<PortcoveService> {
    let state = ready(state)?;
    let releases: std::sync::Arc<dyn ReleaseProvider> = state.releases.clone();
    PortcoveService::with_provider_read_only(state.library.clone(), releases).map_err(Into::into)
}

fn service_at_generation(
    state: &DesktopState,
    expected_generation: u64,
) -> DesktopResult<PortcoveService> {
    require_library_generation(state_generation(state), expected_generation)?;
    let service = service(state)?;
    require_library_generation(state_generation(state), expected_generation)?;
    Ok(service)
}

fn library_at_generation(state: &DesktopState, expected_generation: u64) -> DesktopResult<Library> {
    let (initialization, actual_generation) = initialization_snapshot(state);
    require_library_generation(actual_generation, expected_generation)?;
    Ok(initialization?.library)
}

fn require_library_generation(actual: u64, expected: u64) -> DesktopResult<()> {
    if actual == expected {
        return Ok(());
    }
    Err(DesktopError::from(PortcoveError::conflict(
        "the open library changed; review the current selection and try again",
    )))
}

/// The window is shown before the library opens; this answer waits until the
/// startup worker has settled, so the frontend keeps its loading state.
#[tauri::command]
async fn get_bootstrap_status(
    state: tauri::State<'_, DesktopState>,
) -> Result<BootstrapStatus, ()> {
    let state = state.inner().clone();
    Ok(settled_bootstrap_status(&state).await)
}

async fn settled_bootstrap_status(state: &DesktopState) -> BootstrapStatus {
    loop {
        let settled = STARTUP_SETTLED.notified();
        let (initialization, _) = initialization_snapshot(state);
        if !is_startup_pending(&initialization) {
            return bootstrap_status(state);
        }
        // The bounded wait also covers a wake-up that raced this check.
        let _ = tokio::time::timeout(Duration::from_millis(250), settled).await;
    }
}

#[tauri::command]
fn get_locale_preference(
    state: tauri::State<'_, DesktopState>,
) -> DesktopResult<transport::DesktopLocalePreference> {
    let preferences = state.preferences.as_ref().map_err(Clone::clone)?;
    Ok(transport::DesktopLocalePreference {
        locale: preferences
            .locale_preference()
            .map_err(DesktopError::from)?,
    })
}

#[tauri::command]
fn set_locale_preference(
    state: tauri::State<'_, DesktopState>,
    locale: Option<String>,
) -> DesktopResult<transport::DesktopLocalePreference> {
    let preferences = state.preferences.as_ref().map_err(Clone::clone)?;
    preferences
        .set_locale_preference(locale.as_deref())
        .map_err(DesktopError::from)?;
    Ok(transport::DesktopLocalePreference {
        locale: preferences
            .locale_preference()
            .map_err(DesktopError::from)?,
    })
}

fn bootstrap_status(state: &DesktopState) -> BootstrapStatus {
    let (initialization, generation) = initialization_snapshot(state);
    match initialization {
        Ok(ready_state) => BootstrapStatus {
            ready: true,
            library_root: Some(ready_state.library.root().to_path_buf()),
            selection: Some(ready_state.selection),
            generation,
            error: None,
        },
        Err(error) => BootstrapStatus {
            ready: false,
            library_root: None,
            selection: None,
            generation,
            error: Some(error),
        },
    }
}

fn state_generation(state: &DesktopState) -> u64 {
    state.generation.load(std::sync::atomic::Ordering::Acquire)
}

async fn blocking_service<T, F>(state: DesktopState, operation: F) -> DesktopResult<T>
where
    T: Send + 'static,
    F: FnOnce(PortcoveService) -> DesktopResult<T> + Send + 'static,
{
    blocking_worker(move || operation(service(&state)?)).await
}

async fn blocking_service_at_generation<T, F>(
    state: DesktopState,
    generation: u64,
    operation: F,
) -> DesktopResult<T>
where
    T: Send + 'static,
    F: FnOnce(PortcoveService) -> DesktopResult<T> + Send + 'static,
{
    blocking_worker(move || operation(service_at_generation(&state, generation)?)).await
}

async fn blocking_async_service<T, F, Fut>(state: DesktopState, operation: F) -> DesktopResult<T>
where
    T: Send + 'static,
    F: FnOnce(PortcoveService) -> Fut + Send + 'static,
    Fut: Future<Output = DesktopResult<T>> + Send + 'static,
{
    blocking_worker(move || {
        let service = service(&state)?;
        tokio::runtime::Handle::current().block_on(operation(service))
    })
    .await
}

async fn blocking_async_service_at_generation<T, F, Fut>(
    state: DesktopState,
    generation: u64,
    operation: F,
) -> DesktopResult<T>
where
    T: Send + 'static,
    F: FnOnce(PortcoveService) -> Fut + Send + 'static,
    Fut: Future<Output = DesktopResult<T>> + Send + 'static,
{
    blocking_service_at_generation(state, generation, move |service| {
        tokio::runtime::Handle::current().block_on(operation(service))
    })
    .await
}

async fn blocking_worker<T, F>(operation: F) -> DesktopResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> DesktopResult<T> + Send + 'static,
{
    let active = ActiveBlockingWorker::begin()?;
    // Debug-only correlation for stalled IPC reads. Only the owning command's
    // function name is recorded; no arguments, paths or results.
    let worker = NEXT_BLOCKING_WORKER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let owner = blocking_worker_owner(std::any::type_name::<F>());
    tracing::debug!(
        request_id = worker,
        phase = "accepted",
        message = format!("blocking worker queued for {owner}")
    );
    let queued = std::time::Instant::now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _active = active;
        tracing::debug!(
            request_id = worker,
            phase = "start",
            elapsed_ms = u64::try_from(queued.elapsed().as_millis()).unwrap_or(u64::MAX),
            message = "blocking worker started"
        );
        operation()
    })
    .await;
    tracing::debug!(
        request_id = worker,
        phase = "complete",
        success = matches!(result, Ok(Ok(_))),
        elapsed_ms = u64::try_from(queued.elapsed().as_millis()).unwrap_or(u64::MAX),
        message = "blocking worker completed"
    );
    result.map_err(|error| DesktopError::from(PortcoveError::state(error.to_string())))?
}

/// Names the command function that owns a worker closure, skipping the shared
/// `blocking_*` wrappers, from a compiler type name.
fn blocking_worker_owner(type_name: &str) -> &str {
    type_name
        .split("::{{closure}}")
        .filter_map(|chunk| chunk.rsplit([':', '<', ' ', ',']).next())
        .find(|name| !name.is_empty() && !name.starts_with("blocking_"))
        .unwrap_or("unknown")
}

static NEXT_BLOCKING_WORKER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

async fn confirm_destructive(
    app: &tauri::AppHandle,
    title: &str,
    message: String,
    confirm_label: &str,
) -> bool {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(message)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            confirm_label.to_owned(),
            "Cancel".to_owned(),
        ))
        .show(move |confirmed| {
            let _ = sender.send(confirmed);
        });
    receiver.await.unwrap_or(false)
}

fn emit_operation(app: &tauri::AppHandle, event: OperationEvent) {
    let _ =
        emit_desktop_event::<portcove_core::OperationEvent>(app, DESKTOP_EVENT_OPERATION, event);
}

fn emit_install_operation(
    app: &tauri::AppHandle,
    on_event: &Option<tauri::ipc::Channel<OperationEvent>>,
    event: OperationEvent,
) {
    if let Some(channel) = on_event {
        let _ = channel.send(event.clone());
    }
    emit_operation(app, event);
}

#[tauri::command]
async fn get_github_auth_status(
    state: tauri::State<'_, DesktopState>,
) -> DesktopResult<GithubAuthStatus> {
    let observation = diagnostics::GithubAuthObservation::begin();
    let result = match github_status_observation(&state) {
        Ok(request) => request.await.map_err(Into::into),
        Err(error) => Err(error),
    };
    observation.finish(result)
}

#[tauri::command]
async fn plan_port(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    channel: ReleaseChannel,
) -> DesktopResult<InstallPlan> {
    let state = state.inner().clone();
    blocking_async_service(state, move |service| async move {
        service
            .plan_install(&port_id, Some(channel))
            .await
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn set_github_token(
    state: tauri::State<'_, DesktopState>,
    token: String,
) -> DesktopResult<GithubAuthStatus> {
    ready(&state)?
        .github
        .store_personal_token(&token)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn logout_github(state: tauri::State<'_, DesktopState>) -> DesktopResult<GithubAuthStatus> {
    ready(&state)?.github.logout().await.map_err(Into::into)
}

#[tauri::command]
async fn begin_github_device_login(
    state: tauri::State<'_, DesktopState>,
) -> DesktopResult<GithubDeviceLogin> {
    ready(&state)?
        .github
        .begin_device_login()
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn poll_github_device_login(
    state: tauri::State<'_, DesktopState>,
    session_id: String,
) -> DesktopResult<GithubDeviceLoginResult> {
    ready(&state)?
        .github
        .poll_device_login(&session_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn get_catalog(state: tauri::State<'_, DesktopState>) -> DesktopResult<CatalogDocument> {
    let state = state.inner().clone();
    blocking_service(state, |service| Ok(service.catalog().document().clone())).await
}

#[tauri::command]
async fn get_statuses(state: tauri::State<'_, DesktopState>) -> DesktopResult<Vec<PortStatus>> {
    let state = state.inner().clone();
    blocking_service(state, |service| statuses_with_service(&service)).await
}

fn statuses_with_service(service: &PortcoveService) -> DesktopResult<Vec<PortStatus>> {
    service.statuses().map_err(Into::into)
}

#[tauri::command]
async fn get_sources(state: tauri::State<'_, DesktopState>) -> DesktopResult<Vec<SourceRecord>> {
    let state = state.inner().clone();
    blocking_worker(move || ready(&state)?.library.sources().map_err(Into::into)).await
}

#[tauri::command]
async fn get_activities(
    state: tauri::State<'_, DesktopState>,
) -> DesktopResult<portcove_core::ActivityFeed> {
    let state = state.inner().clone();
    blocking_worker(move || ready(&state)?.library.activity_feed(50).map_err(Into::into)).await
}

#[tauri::command]
async fn get_workspace_snapshot(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    known_catalog_digest: Option<String>,
) -> DesktopResult<DesktopWorkspaceSnapshot> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let service = service_at_generation(&state, generation)?;
        let snapshot = workspace_snapshot_with_service(&service)?;
        let snapshot = omit_known_catalog(snapshot, known_catalog_digest.as_deref())?;
        require_library_generation(state_generation(&state), generation)?;
        Ok(snapshot)
    })
    .await
}

#[tauri::command]
async fn get_workspace_changed(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<bool> {
    let state = state.inner().clone();
    blocking_worker(move || workspace_changed_at_generation(&state, generation)).await
}

#[tauri::command]
async fn discover_orphaned_operations(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<()> {
    let state = state.inner().clone();
    blocking_worker(move || discover_orphaned_operations_at_generation(&state, generation)).await
}

fn discover_orphaned_operations_at_generation(
    state: &DesktopState,
    generation: u64,
) -> DesktopResult<()> {
    let service = service_at_generation(state, generation)?;
    service
        .recover_pending_operations()
        .map_err(DesktopError::from)?;
    require_library_generation(state_generation(state), generation)
}

fn workspace_changed_at_generation(state: &DesktopState, generation: u64) -> DesktopResult<bool> {
    require_library_generation(state_generation(state), generation)?;
    let ready = ready(state)?;
    let mut observer = ready.workspace_observer.lock().map_err(|_| {
        DesktopError::from(PortcoveError::state(
            "workspace change observer lock was poisoned",
        ))
    })?;
    let changed = observer.changed().map_err(DesktopError::from)?;
    require_library_generation(state_generation(state), generation)?;
    Ok(changed)
}

/// Digest the catalog and listing documents exactly as they would cross IPC,
/// and drop them when the caller already holds that digest. About 7 MB of JSON
/// otherwise crosses IPC and is re-parsed and compared on the UI thread for
/// every full workspace read.
fn omit_known_catalog(
    mut snapshot: DesktopWorkspaceSnapshot,
    known_digest: Option<&str>,
) -> DesktopResult<DesktopWorkspaceSnapshot> {
    use sha2::{Digest, Sha256};
    struct HashWriter(Sha256);
    impl std::io::Write for HashWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = HashWriter(Sha256::new());
    serde_json::to_writer(&mut writer, &(&snapshot.catalog, &snapshot.listing_catalog))
        .map_err(|error| DesktopError::from(PortcoveError::from(error)))?;
    let digest = hex::encode(writer.0.finalize());
    if known_digest == Some(digest.as_str()) {
        snapshot.catalog = None;
        snapshot.listing_catalog = None;
        snapshot.catalog_unchanged = true;
    }
    snapshot.catalog_digest = Some(digest);
    Ok(snapshot)
}

fn workspace_snapshot_with_service(
    service: &PortcoveService,
) -> DesktopResult<DesktopWorkspaceSnapshot> {
    service
        .workspace_snapshot(50)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
async fn get_activity_diagnostic(
    state: tauri::State<'_, DesktopState>,
    activity_id: String,
    generation: u64,
) -> DesktopResult<Vec<portcove_core::ActivityDiagnostic>> {
    let state = state.inner().clone();
    blocking_worker(move || {
        service_at_generation(&state, generation)?
            .library()
            .activity_diagnostic(&activity_id)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn cancel_operation(
    recovery: tauri::State<'_, library_recovery_bundle::RecoveryCopyOperations>,
    state: tauri::State<'_, DesktopState>,
    operation_id: String,
) -> DesktopResult<portcove_core::CancellationState> {
    if let Some(result) = recovery.request(&operation_id)? {
        return Ok(result);
    }
    blocking_service(state.inner().clone(), move |service| {
        service
            .request_cancellation(&operation_id)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn get_backups(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
) -> DesktopResult<BackupInventory> {
    let state = state.inner().clone();
    blocking_service(state, move |service| {
        service.list_backups(&port_id).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn create_backup(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    generation: u64,
) -> DesktopResult<BackupRecord> {
    let state = state.inner().clone();
    blocking_service_at_generation(state, generation, move |service| {
        service.create_backup(&port_id).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn inspect_source(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
    artwork_generation: Option<u64>,
) -> DesktopResult<SourceInspectionReport> {
    let state = state.inner().clone();
    if let Some(generation) = artwork_generation {
        return blocking_service_at_generation(state, generation, move |service| {
            service
                .inspect_registered_artwork_source(&profile_id)
                .map_err(Into::into)
        })
        .await;
    }
    let preferences = state.preferences.clone();
    blocking_service(state, move |service| {
        let mut report = inspect_source_with_service(&service, &profile_id)?;
        if let Ok(preferences) = &preferences {
            portcove_core::identify_source_report(preferences, &mut report);
        }
        Ok(report)
    })
    .await
}

#[tauri::command]
async fn review_source_reuse(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
    generation: u64,
) -> DesktopResult<portcove_core::SourceReuseReview> {
    let state = state.inner().clone();
    blocking_service_at_generation(state, generation, move |service| {
        service.review_source_reuse(&profile_id).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn inspect_source_intake(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
    paths: Vec<PathBuf>,
) -> DesktopResult<SourceIntakeInspection> {
    let state = state.inner().clone();
    let preferences = state.preferences.clone();
    blocking_service(state, move |service| {
        let mut intake = inspect_source_intake_with_service(&service, &profile_id, &paths)?;
        if let Ok(preferences) = &preferences {
            portcove_core::identify_source_intake(preferences, &mut intake);
        }
        Ok(intake)
    })
    .await
}

fn inspect_source_intake_with_service(
    service: &PortcoveService,
    profile_id: &str,
    paths: &[PathBuf],
) -> DesktopResult<SourceIntakeInspection> {
    service
        .inspect_source_intake(profile_id, paths)
        .map_err(Into::into)
}

fn inspect_source_with_service(
    service: &PortcoveService,
    profile_id: &str,
) -> DesktopResult<SourceInspectionReport> {
    service
        .inspect_registered_source(profile_id)
        .map_err(Into::into)
}

#[tauri::command]
async fn plan_source_relink(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
    path: PathBuf,
    generation: Option<u64>,
) -> DesktopResult<SourceRelinkPlan> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let service = match generation {
            Some(generation) => service_at_generation(&state, generation)?,
            None => service(&state)?,
        };
        service
            .plan_source_relink(&profile_id, &path)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn relink_source(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
    path: PathBuf,
    preview_sha256: String,
    generation: Option<u64>,
) -> DesktopResult<SourceRecord> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let service = match generation {
            Some(generation) => service_at_generation(&state, generation)?,
            None => service(&state)?,
        };
        service
            .relink_source(&profile_id, &path, &preview_sha256)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn verify_sources(
    app: tauri::AppHandle,
    state: tauri::State<'_, DesktopState>,
) -> DesktopResult<Vec<SourceBatchOutcome>> {
    let operation = OperationCoordinator::new("verify_sources", None);
    emit_operation(&app, operation.started());
    let state = state.inner().clone();
    let outcomes = tauri::async_runtime::spawn_blocking(move || {
        let service = service(&state)?;
        let sources = ready(&state)?
            .library
            .sources()
            .map_err(DesktopError::from)?;
        Ok::<_, DesktopError>(
            sources
                .into_iter()
                .map(|source| {
                    let profile_id = source.profile_id;
                    match service.verify_source(&profile_id) {
                        Ok(result) => SourceBatchOutcome {
                            profile_id,
                            ok: true,
                            result: Some(result),
                            error: None,
                        },
                        Err(error) => SourceBatchOutcome {
                            profile_id,
                            ok: false,
                            result: None,
                            error: Some(error.into()),
                        },
                    }
                })
                .collect::<Vec<_>>(),
        )
    })
    .await
    .map_err(|error| DesktopError::from(PortcoveError::state(error.to_string())))??;
    emit_operation(
        &app,
        operation.finished(if outcomes.iter().all(|outcome| outcome.ok) {
            OperationResult::Succeeded
        } else {
            OperationResult::Failed
        }),
    );
    Ok(outcomes)
}

#[tauri::command]
async fn check_port(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    generation: u64,
) -> DesktopResult<UpdateCheck> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let service = service_at_generation(&state, generation)?;
        tauri::async_runtime::block_on(service.check_update(&port_id)).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn forecast_installed_update_checks(
    state: tauri::State<'_, DesktopState>,
) -> DesktopResult<portcove_core::UpdateCheckForecast> {
    let state = state.inner().clone();
    blocking_async_service(state, move |service| async move {
        let installed = service
            .statuses()?
            .into_iter()
            .filter(|status| status.active.is_some())
            .map(|status| status.port_id)
            .collect::<Vec<_>>();
        service
            .forecast_update_checks(installed)
            .await
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn check_installed(
    app: tauri::AppHandle,
    state: tauri::State<'_, DesktopState>,
) -> DesktopResult<Vec<UpdateCheckOutcome>> {
    let state = state.inner().clone();
    blocking_async_service(state, move |service| async move {
        let operation = OperationCoordinator::new("check_installed", None);
        // Core returns the complete batch. Keep feedback indeterminate until it
        // settles rather than replaying per-item progress after the work ended.
        // Core waits for a scheduled check already running, then runs this one.
        emit_operation(&app, operation.started());
        let outcomes = match service.check_installed_updates().await {
            Ok(results) => installed_update_checks::outcomes(results),
            Err(error) => {
                emit_operation(&app, operation.finished(OperationResult::Failed));
                return Err(error.into());
            }
        };
        // Games a provider allowance deferred are unknown, not failed: they wait
        // for the next check after the reset rather than failing the batch.
        let success = outcomes
            .iter()
            .all(|outcome| outcome.ok || outcome.deferred.is_some());
        emit_operation(
            &app,
            operation.finished(if success {
                OperationResult::Succeeded
            } else {
                OperationResult::Failed
            }),
        );
        Ok(outcomes)
    })
    .await
}

#[tauri::command]
async fn add_source(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
    path: PathBuf,
    expected_sha256: Option<String>,
    generation: u64,
) -> DesktopResult<SourceRecord> {
    let state = state.inner().clone();
    blocking_service_at_generation(state, generation, move |service| {
        if let Some(digest) = expected_sha256 {
            service
                .register_source_with_digest(&profile_id, &path, &digest)
                .map_err(Into::into)
        } else {
            service
                .register_source(&profile_id, &path)
                .map_err(Into::into)
        }
    })
    .await
}

#[tauri::command]
async fn get_game_file_roots(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<Vec<portcove_core::GameFileRoot>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.library().game_file_roots().map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn get_library_memberships(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<Vec<portcove_core::LibraryMembership>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.library_memberships().map_err(Into::into)
    })
    .await
}

/// Saves reviewed games to the Library. Acquires, registers, installs and launches nothing.
#[tauri::command]
async fn add_games_to_library(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    requests: Vec<portcove_core::LibraryMembershipRequest>,
) -> DesktopResult<Vec<portcove_core::LibraryMembershipOutcome>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.add_games_to_library(&requests).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn remove_library_membership(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    port_id: String,
) -> DesktopResult<bool> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .remove_library_membership(&port_id)
            .map_err(Into::into)
    })
    .await
}

/// Reviews first installs for the selected games. Changes nothing.
#[tauri::command]
async fn plan_install_batch(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    port_ids: Vec<String>,
) -> DesktopResult<portcove_core::InstallBatchReview> {
    blocking_async_service_at_generation(
        state.inner().clone(),
        generation,
        move |service| async move {
            service
                .plan_install_batch(&port_ids)
                .await
                .map_err(Into::into)
        },
    )
    .await
}

/// Saves the reviewed games to the Library and records exactly them as one
/// confirmed batch. Stores no authorization and runs nothing yet.
#[tauri::command]
async fn start_install_batch(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    items: Vec<portcove_core::InstallBatchRequestItem>,
) -> DesktopResult<portcove_core::InstallBatchRecord> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .start_install_batch(
                &items,
                portcove_core::LibraryMembershipOrigin::GameFileDiscovery,
            )
            .map_err(Into::into)
    })
    .await
}

/// Runs the batch's unstarted games once each. Every game re-plans and is
/// freshly authorized before it runs; finished games are never repeated and no
/// game is launched.
#[tauri::command]
async fn run_install_batch(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    batch_id: String,
    on_event: Option<tauri::ipc::JavaScriptChannelId>,
) -> DesktopResult<portcove_core::InstallBatchRecord> {
    let on_event: Option<tauri::ipc::Channel<OperationEvent>> =
        on_event.map(|id| id.channel_on(webview));
    blocking_async_service_at_generation(
        state.inner().clone(),
        generation,
        move |service| async move {
            service
                .run_install_batch(&batch_id, |event| {
                    emit_install_operation(&app, &on_event, event)
                })
                .await
                .map_err(Into::into)
        },
    )
    .await
}

/// Batches with games that have not finished, newest first, so an interrupted
/// batch can be continued after a restart.
#[tauri::command]
async fn get_unfinished_install_batches(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<Vec<portcove_core::InstallBatchRecord>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.unfinished_install_batches().map_err(Into::into)
    })
    .await
}

/// Stops games in the batch that have not started; a running install keeps its
/// ordinary cancellation and cleanup boundaries.
#[tauri::command]
async fn cancel_install_batch(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    batch_id: String,
) -> DesktopResult<portcove_core::InstallBatchRecord> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.cancel_install_batch(&batch_id).map_err(Into::into)
    })
    .await
}

/// Records the player's choice for one game. Discover-only is the default.
#[tauri::command]
async fn set_port_intent(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    port_id: String,
    mode: portcove_core::PortIntentMode,
) -> DesktopResult<portcove_core::PortIntent> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.set_port_intent(&port_id, mode).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn get_port_intents(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<Vec<portcove_core::PortIntent>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.port_intents().map_err(Into::into)
    })
    .await
}

/// Reassesses remembered choices against current files, catalog and tools, saving scan progress.
#[tauri::command]
async fn assess_port_intents(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<portcove_core::PortIntentAssessments> {
    blocking_async_service_at_generation(
        state.inner().clone(),
        generation,
        move |service| async move { service.assess_port_intents().await.map_err(Into::into) },
    )
    .await
}

#[tauri::command]
async fn acknowledge_port_readiness(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    acknowledgements: Vec<portcove_core::PortReadinessAcknowledgement>,
) -> DesktopResult<()> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .acknowledge_port_readiness(&acknowledgements)
            .map_err(Into::into)
    })
    .await
}

/// Turns automatic setup for one saved folder on (with its enrollment
/// boundary) or off (`None`). Installed games are never changed.
#[tauri::command]
async fn set_root_setup_consent(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    root_id: String,
    enrollment: Option<portcove_core::RootSetupEnrollment>,
) -> DesktopResult<Option<portcove_core::RootSetupConsent>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        match enrollment {
            Some(enrollment) => service
                .set_root_setup_consent(&root_id, enrollment)
                .map(Some)
                .map_err(Into::into),
            None => service
                .remove_root_setup_consent(&root_id)
                .map(|_| None)
                .map_err(Into::into),
        }
    })
    .await
}

/// Chooses which game a folder sets up for files several games can use.
#[tauri::command]
async fn set_root_setup_implementation(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    root_id: String,
    profile_id: String,
    port_id: String,
) -> DesktopResult<portcove_core::RootSetupConsent> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .set_root_setup_implementation(&root_id, &profile_id, &port_id)
            .map_err(Into::into)
    })
    .await
}

/// Chooses whether a folder's automatic setup keeps a local copy of each
/// game's required files.
#[tauri::command]
async fn set_root_setup_local_copy(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    root_id: String,
    keep_local_copy: bool,
) -> DesktopResult<portcove_core::RootSetupConsent> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .set_root_setup_local_copy(&root_id, keep_local_copy)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn get_root_setup_consents(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<Vec<portcove_core::RootSetupConsent>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.root_setup_consents().map_err(Into::into)
    })
    .await
}

/// Installs every set-up-when-ready game that is ready now, under the player's
/// standing choice. Each game is re-planned and freshly authorized; none is launched.
#[tauri::command]
async fn run_standing_setup(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    on_event: Option<tauri::ipc::JavaScriptChannelId>,
) -> DesktopResult<portcove_core::StandingSetupResult> {
    let on_event: Option<tauri::ipc::Channel<OperationEvent>> =
        on_event.map(|id| id.channel_on(webview));
    blocking_async_service_at_generation(
        state.inner().clone(),
        generation,
        move |service| async move {
            service
                .run_standing_setup(|event| emit_install_operation(&app, &on_event, event))
                .await
                .map_err(Into::into)
        },
    )
    .await
}

#[tauri::command]
async fn get_install_batch(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    batch_id: String,
) -> DesktopResult<Option<portcove_core::InstallBatchRecord>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.install_batch(&batch_id).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn add_game_file_root(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    path: PathBuf,
) -> DesktopResult<portcove_core::GameFileRoot> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .library()
            .add_game_file_root(&path)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn relink_game_file_root(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    root_id: String,
    path: PathBuf,
) -> DesktopResult<portcove_core::GameFileRoot> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .library()
            .relink_game_file_root(&root_id, &path)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn remove_game_file_root(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    root_id: String,
) -> DesktopResult<bool> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .library()
            .remove_game_file_root(&root_id)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn scan_game_file_roots(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    limits: portcove_core::SourceDiscoveryLimits,
    finish_scan_id: Option<String>,
    on_event: tauri::ipc::Channel<OperationEvent>,
) -> DesktopResult<portcove_core::GameFileScanSnapshot> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        let emit = |event| {
            let _ = on_event.send(event);
        };
        match finish_scan_id {
            Some(id) => service.finish_game_file_scan_with_progress(&id, &limits, emit),
            None => service.scan_game_file_roots_with_progress(&limits, emit),
        }
        .map_err(Into::into)
    })
    .await
}

/// One page of the current saved-folder scan's recorded matches. Paging a
/// scan that has since been replaced is a conflict, so the view reloads.
#[tauri::command]
async fn get_game_file_scan_matches(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    query: portcove_core::GameFileScanMatchQuery,
) -> DesktopResult<portcove_core::GameFileScanMatchPage> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.game_file_scan_matches(&query).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn get_game_file_scan_registered_matches(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    expected: portcove_core::GameFileScanMatchSummary,
) -> DesktopResult<portcove_core::GameFileScanRegisteredMatches> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .game_file_scan_registered_matches(&expected)
            .map_err(Into::into)
    })
    .await
}

/// The game-file profiles the current scan matched inside one saved folder,
/// so its setup choices cover every match. Reads only.
#[tauri::command]
async fn get_game_file_root_match_profiles(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    root_id: String,
) -> DesktopResult<Vec<String>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .game_file_root_match_profiles(&root_id)
            .map_err(Into::into)
    })
    .await
}

/// Game folders Steam, GOG and Epic installed on this computer, as search
/// suggestions. Reads only; nothing is saved or registered.
#[tauri::command]
async fn get_store_game_installs(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    profile_id: Option<String>,
) -> DesktopResult<portcove_core::StoreGameInstalls> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        match profile_id.as_deref() {
            Some(profile_id) => service.store_game_installs_for_profile(profile_id),
            None => service.store_game_installs(),
        }
        .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn get_game_file_scan_snapshot(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<Option<portcove_core::GameFileScanSnapshot>> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.game_file_scan_snapshot().map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn refresh_game_file_query(
    state: tauri::State<'_, DesktopState>,
    request: portcove_core::GameFileQueryRefreshRequest,
    generation: u64,
    on_event: tauri::ipc::Channel<OperationEvent>,
) -> DesktopResult<portcove_core::GameFileQuerySnapshot> {
    let state = state.inner().clone();
    refresh_game_file_query_at_generation(state, request, generation, move |event| {
        let _ = on_event.send(event);
    })
    .await
}

async fn refresh_game_file_query_at_generation(
    state: DesktopState,
    request: portcove_core::GameFileQueryRefreshRequest,
    generation: u64,
    emit: impl FnMut(OperationEvent) + Send + 'static,
) -> DesktopResult<portcove_core::GameFileQuerySnapshot> {
    let worker_state = state.clone();
    let snapshot = blocking_worker(move || {
        let service = service_at_generation(&worker_state, generation)?;
        service
            .refresh_browsing_game_file_query_with_progress(&request, emit)
            .map_err(Into::into)
    })
    .await?;
    require_library_generation(state_generation(&state), generation)?;
    Ok(snapshot)
}

#[tauri::command]
async fn discover_sources(
    state: tauri::State<'_, DesktopState>,
    request: portcove_core::SourceDiscoveryRequest,
    on_event: tauri::ipc::Channel<OperationEvent>,
) -> DesktopResult<portcove_core::SourceDiscoveryReport> {
    blocking_service(state.inner().clone(), move |service| {
        service
            .discover_sources_with_progress(&request, |event| {
                let _ = on_event.send(event);
            })
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn open_source_inbox(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
) -> DesktopResult<SourceInboxPaths> {
    blocking_service(state.inner().clone(), move |service| {
        let paths = service.prepare_source_inbox_profile(&profile_id)?;
        open_directory(
            paths
                .profile
                .as_deref()
                .ok_or_else(|| PortcoveError::state("prepared Source Inbox has no profile path"))?,
        )?;
        Ok(paths)
    })
    .await
}

#[tauri::command]
async fn scan_source_inbox(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
    limits: SourceDiscoveryLimits,
    on_event: tauri::ipc::Channel<OperationEvent>,
) -> DesktopResult<SourceInboxResolution> {
    blocking_service(state.inner().clone(), move |service| {
        scan_source_inbox_for(&service, &profile_id, &limits, |event| {
            let _ = on_event.send(event);
        })
    })
    .await
}

fn scan_source_inbox_for<F>(
    service: &PortcoveService,
    profile_id: &str,
    limits: &SourceDiscoveryLimits,
    emit: F,
) -> DesktopResult<SourceInboxResolution>
where
    F: FnMut(OperationEvent),
{
    service
        .scan_source_inbox_with_progress(profile_id, limits, emit)
        .map_err(Into::into)
}

#[tauri::command]
async fn plan_source_import(
    state: tauri::State<'_, DesktopState>,
    profile_id: String,
    path: PathBuf,
    mode: SourceImportMode,
) -> DesktopResult<SourceImportPlan> {
    blocking_service(state.inner().clone(), move |service| {
        plan_source_import_for(&service, &profile_id, &path, mode)
    })
    .await
}

fn plan_source_import_for(
    service: &PortcoveService,
    profile_id: &str,
    path: &Path,
    mode: SourceImportMode,
) -> DesktopResult<SourceImportPlan> {
    service
        .plan_source_import(profile_id, path, mode)
        .map_err(Into::into)
}

// Tauri binds these named IPC arguments and injects the app, state and event channel.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn import_source(
    app: tauri::AppHandle,
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    profile_id: String,
    path: PathBuf,
    mode: SourceImportMode,
    expected_plan: String,
    on_event: tauri::ipc::Channel<OperationEvent>,
) -> DesktopResult<Option<SourceImportResult>> {
    if mode == SourceImportMode::Move {
        let reviewed = blocking_service_at_generation(state.inner().clone(), generation, {
            let profile_id = profile_id.clone();
            let path = path.clone();
            move |service| plan_source_import_for(&service, &profile_id, &path, mode)
        })
        .await?;
        if reviewed.plan_sha256 != expected_plan {
            return Err(PortcoveError::conflict(
                "the source import changed after review; review the move again",
            )
            .with_mutation_state(portcove_core::MutationState::NoChanges)
            .into());
        }
        if !confirm_destructive(
            &app,
            "Move game files?",
            format!(
                "Move the game files for {profile_id} into Portcove's game-file folder?\n\nPortcove deletes the original only after its copy is checked and the new location is saved."
            ),
            "Move game files",
        )
        .await
        {
            return Ok(None);
        }
    }
    import_confirmed_source_at_generation(
        state.inner().clone(),
        generation,
        profile_id,
        path,
        mode,
        expected_plan,
        move |event| {
            let _ = on_event.send(event);
        },
    )
    .await
}

// Move reaches this worker only after the native confirmation above. The worker
// resolves and checks the original generation again, including after confirmation.
async fn import_confirmed_source_at_generation<F>(
    state: DesktopState,
    generation: u64,
    profile_id: String,
    path: PathBuf,
    mode: SourceImportMode,
    expected_plan: String,
    emit: F,
) -> DesktopResult<Option<SourceImportResult>>
where
    F: FnMut(OperationEvent) + Send + 'static,
{
    blocking_service_at_generation(state, generation, move |service| {
        import_source_for(
            &service,
            &profile_id,
            &path,
            mode,
            &expected_plan,
            mode == SourceImportMode::Move,
            emit,
        )
        .map(Some)
    })
    .await
}

fn import_source_for<F>(
    service: &PortcoveService,
    profile_id: &str,
    path: &Path,
    mode: SourceImportMode,
    expected_plan: &str,
    authorize_move: bool,
    emit: F,
) -> DesktopResult<SourceImportResult>
where
    F: FnMut(OperationEvent),
{
    let authorization = if authorize_move && mode == SourceImportMode::Move {
        Some(
            service
                .authorize_source_move(profile_id, path, expected_plan)?
                .token,
        )
    } else {
        None
    };
    service
        .import_source_with_progress(
            profile_id,
            path,
            mode,
            expected_plan,
            authorization.as_deref(),
            emit,
        )
        .map_err(Into::into)
}

#[tauri::command]
async fn set_channel(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    channel: ReleaseChannel,
    generation: u64,
) -> DesktopResult<PortStatus> {
    let state = state.inner().clone();
    blocking_worker(move || {
        service_at_generation(&state, generation)?
            .set_channel(&port_id, channel)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn can_review_exact_release(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    generation: u64,
) -> DesktopResult<bool> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service
            .can_review_exact_release(&port_id)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn review_exact_release(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    version: String,
    generation: u64,
) -> DesktopResult<portcove_core::ExactReleaseReview> {
    blocking_async_service_at_generation(
        state.inner().clone(),
        generation,
        move |service| async move {
            service
                .review_exact_release(&port_id, &version)
                .await
                .map_err(Into::into)
        },
    )
    .await
}

#[tauri::command]
async fn pin_exact_release(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    version: String,
    review_sha256: String,
    generation: u64,
) -> DesktopResult<PortStatus> {
    blocking_async_service_at_generation(
        state.inner().clone(),
        generation,
        move |service| async move {
            service
                .pin_exact_release(&port_id, &version, &review_sha256)
                .await
                .map_err(Into::into)
        },
    )
    .await
}

#[tauri::command]
async fn clear_exact_release(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    generation: u64,
) -> DesktopResult<PortStatus> {
    blocking_service_at_generation(state.inner().clone(), generation, move |service| {
        service.clear_exact_release(&port_id).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn set_policy(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    policy: UpdatePolicy,
    generation: u64,
) -> DesktopResult<PortStatus> {
    let state = state.inner().clone();
    blocking_worker(move || {
        service_at_generation(&state, generation)?
            .set_update_policy(&port_id, policy)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn install_port(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: tauri::State<'_, DesktopState>,
    input: InstallInput,
    generation: u64,
    on_event: Option<tauri::ipc::JavaScriptChannelId>,
) -> DesktopResult<InstallRecord> {
    let on_event: Option<tauri::ipc::Channel<OperationEvent>> =
        on_event.map(|id| id.channel_on(webview));
    let state = state.inner().clone();
    blocking_async_service_at_generation(state, generation, move |service| async move {
        let _source_reuse = input.source_reference.as_ref().map(|reference| {
            service.lock_source_reuse(&input.port_id, reference, input.source.as_deref())
        }).transpose()?;
        if service.catalog().port(&input.port_id)?.managed_shared_preferences.is_some() {
            if input.stage {
                return Err(PortcoveError::unsupported("Install ReGaiden normally to review its Windows shared preferences. First-install staging is unavailable for this consent-bearing route.").into());
            }
            let reviewed = service.plan_game_install(&input.port_id).await?;
            let profile = service.catalog().port(&input.port_id)?.source_profile.as_deref().ok_or_else(|| PortcoveError::verification("original game source profile is missing"))?;
            let original = service.library().source(profile)?;
            managed_install_review::require_matching_input(&input, reviewed.plan.channel, original.as_ref().map(|record| record.path.as_path()))?;
            let scope = reviewed.plan.shared_preferences.as_ref().ok_or_else(|| PortcoveError::verification("shared preferences review is missing"))?;
            let destination = scope.local_fallback_path.parent().ok_or_else(|| PortcoveError::verification("shared preferences installation location is missing"))?;
            let message = format!("Install {} {}\nLocation: {}\nOriginal game file: {}\n\n{}", service.catalog().port(&input.port_id)?.name, reviewed.plan.release.version, destination.display(), original.as_ref().map(|record| record.path.display().to_string()).unwrap_or_else(|| "Not registered".into()), scope.write_scope_disclosure());
            if !confirm_destructive(&app, "Allow ReGaiden's shared preferences?", message, "Accept scope and install").await {
                return Err(PortcoveError::new(portcove_core::ErrorCode::Cancelled, "Shared preferences review cancelled. Nothing was changed.")
                    .with_mutation_state(portcove_core::MutationState::NotStarted).into());
            }
            let authorization = service.authorize_game_install_with_shared_preferences_ack(&input.port_id, &reviewed.plan_sha256, Some(&reviewed.plan_sha256)).await?;
            return service.apply_game_install(&input.port_id, &authorization.token, |event| emit_install_operation(&app, &on_event, event)).await.map_err(Into::into);
        }
        service
            .install(
                &input.port_id,
                input.channel,
                if _source_reuse.is_some() { None } else { input.source.as_deref() },
                input.bios.as_deref(),
                !input.stage,
                |event: OperationEvent| {
                    emit_install_operation(&app, &on_event, event);
                },
            )
            .await
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn verify_port(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    generation: u64,
) -> DesktopResult<VerificationReport> {
    let state = state.inner().clone();
    blocking_service_at_generation(state, generation, move |service| {
        service.verify(&port_id).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn rollback_port(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    generation: u64,
) -> DesktopResult<InstallRecord> {
    let state = state.inner().clone();
    blocking_service_at_generation(state, generation, move |service| {
        service.rollback(&port_id).map_err(Into::into)
    })
    .await
}

#[tauri::command]
async fn activate_port(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    expected_active: Option<String>,
    expected_staged: String,
    generation: u64,
) -> DesktopResult<InstallRecord> {
    let state = state.inner().clone();
    blocking_worker(move || {
        service_at_generation(&state, generation)?
            .activate_staged_reviewed(&port_id, expected_active.as_deref(), &expected_staged)
            .map_err(Into::into)
    })
    .await
}

#[derive(Debug, Serialize, Deserialize)]
struct LaunchSupervisorRequest {
    request_id: String,
    library_root: PathBuf,
    port_id: String,
    source: Option<PathBuf>,
    arguments: Vec<String>,
    /// Managed multi-disc choice; Core validates and records it.
    #[serde(default)]
    disc: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
struct LaunchSupervisorResponse {
    result: Option<LaunchResult>,
    error: Option<DesktopError>,
}

impl LaunchSupervisorResponse {
    fn success(result: LaunchResult) -> Self {
        Self {
            result: Some(result),
            error: None,
        }
    }

    fn failure(error: impl Into<DesktopError>) -> Self {
        Self {
            result: None,
            error: Some(error.into()),
        }
    }
}

#[tauri::command]
async fn launch_port(
    app: tauri::AppHandle,
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    source: Option<PathBuf>,
    arguments: Vec<String>,
    disc: Option<u32>,
    generation: u64,
) -> DesktopResult<LaunchResult> {
    let worker_state = state.inner().clone();
    // A launch is a backend worker: an application update refuses to start
    // while one is being requested, and no launch starts once it has.
    let (library, result) = blocking_worker(move || {
        let library = library_at_generation(&worker_state, generation)?;
        let result = request_supervised_launch(&library, port_id, source, arguments, disc)?;
        Ok::<_, DesktopError>((library, result))
    })
    .await?;
    observe_launch_completion(&app, state.inner(), library, result.session_id.clone())?;
    Ok(result)
}

/// The explained failure of a port's latest finished launch, or `None` when the
/// latest launch succeeded, was cancelled, or has nothing worth explaining.
#[tauri::command]
async fn get_launch_failure(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    generation: u64,
) -> DesktopResult<Option<LaunchSessionView>> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let library = library_at_generation(&state, generation)?;
        let view = library
            .latest_finished_launch_session(&port_id)?
            .map(LaunchSessionView::new)
            .filter(|view| view.exit_explanation.is_some());
        require_library_generation(state_generation(&state), generation)?;
        Ok(view)
    })
    .await
}

/// Microsoft runtimes the given installation most likely needs, or `None` once it
/// is no longer the port's current one. Read on request because it opens program files.
#[tauri::command]
async fn get_runtime_prerequisites(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    install_id: String,
    generation: u64,
) -> DesktopResult<Option<portcove_core::RuntimePrerequisiteReport>> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let library = library_at_generation(&state, generation)?;
        let report = library.installation_runtime_prerequisites(&port_id, &install_id)?;
        require_library_generation(state_generation(&state), generation)?;
        Ok(report)
    })
    .await
}

/// Launch failures surface within seconds, so observe quickly at first and then
/// back off while a game keeps running instead of reading SQLite four times a
/// second for the whole play session.
fn launch_observation_interval(since_last_launch: Duration) -> Duration {
    if since_last_launch < Duration::from_secs(10) {
        Duration::from_millis(250)
    } else if since_last_launch < Duration::from_secs(60) {
        Duration::from_secs(1)
    } else {
        Duration::from_secs(2)
    }
}

fn observe_launch_completion(
    app: &tauri::AppHandle,
    state: &DesktopState,
    library: Library,
    request_id: String,
) -> DesktopResult<()> {
    let mut observer = state.launch_observer.lock().map_err(|_| {
        DesktopError::from(PortcoveError::state("launch observer lock was poisoned"))
    })?;
    if observer.is_none() {
        let (sender, receiver) = std::sync::mpsc::channel::<LaunchObservation>();
        let app = app.clone();
        thread::spawn(move || {
            let mut pending = Vec::<ObservedLaunch>::new();
            let mut last_observation = std::time::Instant::now();
            loop {
                if pending.is_empty() {
                    // Nothing to observe: wait for the next launch instead of polling.
                    match receiver.recv() {
                        Ok(observation) => {
                            pending.push(new_launch_observation(observation.0, observation.1));
                            last_observation = std::time::Instant::now();
                        }
                        Err(std::sync::mpsc::RecvError) => break,
                    }
                } else {
                    let interval = launch_observation_interval(last_observation.elapsed());
                    match receiver.recv_timeout(interval) {
                        Ok(observation) => {
                            pending.push(new_launch_observation(observation.0, observation.1));
                            last_observation = std::time::Instant::now();
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            thread::sleep(interval);
                        }
                    }
                }
                while let Ok(observation) = receiver.try_recv() {
                    pending.push(new_launch_observation(observation.0, observation.1));
                }
                let completed = retain_launch_observations(
                    &mut pending,
                    |(library, request_id, last_sequence, last_stamp, recovery_started)| {
                        let progress = launch_progress_path(library.root(), request_id);
                        // Preparation progress (for example unpacking a disc image) is
                        // reported by the supervisor process; relay each newer step to
                        // the same operation event the UI already follows.
                        // An unchanged file (same modification time and length) is not read
                        // again on every tick; it only matters when it was rewritten.
                        let stamp = launch_progress_stamp(&progress);
                        if stamp.is_some() && stamp != last_stamp.get() {
                            last_stamp.set(stamp);
                            if let Some(event) =
                                read_launch_progress(&progress, last_sequence.get())
                            {
                                last_sequence.set(Some(event.sequence));
                                emit_operation(&app, event);
                            }
                        }
                        match library.launch_request(request_id) {
                            Ok(Some(request)) if request.outcome.is_none() => {
                                // A supervisor that ended while Desktop was running never records
                                // an outcome. Start the same recovery Desktop starts at launch,
                                // once, and keep following until the outcome it records appears.
                                if !recovery_started.get()
                                    && library.launch_supervisor_lost(request_id).unwrap_or(false)
                                {
                                    recovery_started.set(true);
                                    let _ = start_launch_recovery(library.root(), request_id);
                                }
                                LaunchObservationState::Active
                            }
                            Ok(_) => {
                                let _ = fs::remove_file(&progress);
                                LaunchObservationState::Complete
                            }
                            Err(_) => LaunchObservationState::Retry,
                        }
                    },
                );
                if completed {
                    let _ = emit_desktop_event::<()>(&app, DESKTOP_EVENT_LIBRARY_CHANGED, ());
                    recent_play_shortcuts::refresh(app.state::<DesktopState>().inner().clone());
                }
            }
        });
        *observer = Some(sender);
    }
    observer
        .as_ref()
        .expect("launch observer was initialized")
        .send((library, request_id))
        .map_err(|_| {
            DesktopError::from(PortcoveError::state("launch observer stopped unexpectedly"))
        })
}

fn retain_launch_observations<T>(
    pending: &mut Vec<T>,
    mut observe: impl FnMut(&T) -> LaunchObservationState,
) -> bool {
    let mut completed = false;
    pending.retain(|observation| match observe(observation) {
        LaunchObservationState::Active | LaunchObservationState::Retry => true,
        LaunchObservationState::Complete => {
            completed = true;
            false
        }
    });
    completed
}

fn request_supervised_launch(
    library: &Library,
    port_id: String,
    source: Option<PathBuf>,
    arguments: Vec<String>,
    disc: Option<u32>,
) -> DesktopResult<LaunchResult> {
    let request_id = OperationCoordinator::new("launch-supervisor-request", None)
        .operation_id()
        .to_owned();
    let directory = library.root().join("launch-requests");
    fs::create_dir_all(&directory).map_err(PortcoveError::from)?;
    sweep_stale_launch_progress(&directory, std::time::SystemTime::now());
    let request_path = directory.join(format!("{request_id}.json"));
    let response_path = directory.join(format!("{request_id}.response.json"));
    publish_json(
        &request_path,
        &LaunchSupervisorRequest {
            request_id,
            library_root: library.root().to_path_buf(),
            port_id,
            source,
            arguments,
            disc,
        },
    )?;
    let executable = std::env::current_exe().map_err(PortcoveError::from)?;
    let mut command =
        ChildProcessPolicy::native_command(ChildProcessClass::HostIntegration, &executable)?;
    command
        .envs(launch_preparation_environment(std::env::vars_os()))
        .arg("--portcove-supervise")
        .arg(&request_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    configure_independent_process(&mut command);
    let mut supervisor = command.spawn().map_err(|error| {
        let _ = fs::remove_file(&request_path);
        PortcoveError::launch(format!("could not start the launch supervisor: {error}"))
    })?;
    let result = wait_for_launch_acceptance(
        || {
            if !response_path.is_file() {
                return Ok(None);
            }
            let response =
                serde_json::from_slice(&fs::read(&response_path).map_err(PortcoveError::from)?)
                    .map_err(PortcoveError::from)?;
            let _ = fs::remove_file(&response_path);
            Ok(Some(response))
        },
        || {
            supervisor
                .try_wait()
                .map(|status| status.map(|status| status.to_string()))
                .map_err(PortcoveError::from)
                .map_err(DesktopError::from)
        },
        || thread::sleep(LAUNCH_ACCEPTANCE_POLL_INTERVAL),
    );
    if result.is_err() {
        let _ = fs::remove_file(&request_path);
    }
    result
}

fn launch_preparation_environment(
    environment: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)> {
    // This is the trusted Portcove supervisor, which prepares game files
    // before spawning the game under the separate child-process policy.
    const PREPARATION_VARIABLES: &[&str] = &[
        "PORTCOVE_PREFERENCES",
        "PORTCOVE_CHDMAN",
        "PORTCOVE_DOLPHIN_TOOL",
        "PORTCOVE_TEMP_DIR",
        "DOLPHIN_HOME",
        "MAME_HOME",
        "RETROBAT_ROOT",
    ];
    environment.into_iter().filter(|(name, _)| {
        name.to_str().is_some_and(|name| {
            PREPARATION_VARIABLES.iter().any(|variable| {
                if cfg!(windows) {
                    name.eq_ignore_ascii_case(variable)
                } else {
                    name == *variable
                }
            })
        })
    })
}

fn wait_for_launch_acceptance<R, S, W>(
    mut read_response: R,
    mut supervisor_status: S,
    mut wait: W,
) -> DesktopResult<LaunchResult>
where
    R: FnMut() -> DesktopResult<Option<LaunchSupervisorResponse>>,
    S: FnMut() -> DesktopResult<Option<String>>,
    W: FnMut(),
{
    loop {
        if let Some(response) = read_response()? {
            return match (response.result, response.error) {
                (Some(result), None) => Ok(result),
                (None, Some(error)) => Err(error),
                _ => Err(
                    PortcoveError::state("launch supervisor returned an invalid response").into(),
                ),
            };
        }
        if let Some(status) = supervisor_status()? {
            return Err(PortcoveError::launch(format!(
                "launch supervisor exited before starting the game ({status})"
            ))
            .into());
        }
        wait();
    }
}

fn response_path_for(request_path: &Path) -> PathBuf {
    request_path.with_extension("response.json")
}

/// Where the supervisor process leaves the latest launch-preparation event for the
/// UI process. Ephemeral reporting only: it never carries a launch decision.
fn progress_path_for(request_path: &Path) -> PathBuf {
    request_path.with_extension("progress.json")
}

fn launch_progress_path(library_root: &Path, request_id: &str) -> PathBuf {
    progress_path_for(
        &library_root
            .join("launch-requests")
            .join(format!("{request_id}.json")),
    )
}

fn launch_progress_stamp(path: &Path) -> Option<(std::time::SystemTime, u64)> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// Progress files are ephemeral reporting. One left behind (Desktop closed, or the supervisor
/// ended, before its launch finished) is removed once it is older than a launch can plausibly
/// take; a file still being updated is never that old.
const STALE_LAUNCH_PROGRESS: Duration = Duration::from_secs(24 * 60 * 60);

fn sweep_stale_launch_progress(directory: &Path, now: std::time::SystemTime) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_progress = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".progress.json"));
        if !is_progress {
            continue;
        }
        let stale = entry
            .metadata()
            .ok()
            .filter(|metadata| metadata.is_file())
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > STALE_LAUNCH_PROGRESS);
        if stale {
            let _ = fs::remove_file(&path);
        }
    }
}

/// The latest relayed event when it is newer than the last one already shown.
/// A missing, oversized or malformed file is simply "nothing new".
fn read_launch_progress(path: &Path, after_sequence: Option<u64>) -> Option<OperationEvent> {
    const MAX_PROGRESS_BYTES: u64 = 16 * 1024;
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_PROGRESS_BYTES {
        return None;
    }
    let event: OperationEvent = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    after_sequence
        .is_none_or(|seen| event.sequence > seen)
        .then_some(event)
}

fn publish_json(path: &Path, value: &impl Serialize) -> DesktopResult<()> {
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(
        &temporary,
        serde_json::to_vec(value).map_err(PortcoveError::from)?,
    )
    .map_err(PortcoveError::from)?;
    fs::rename(&temporary, path).map_err(PortcoveError::from)?;
    Ok(())
}

fn configure_independent_process(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
}

pub fn run_hidden_helper() -> Option<i32> {
    let mut arguments = std::env::args_os();
    let _program = arguments.next();
    match arguments.next().as_deref() {
        #[cfg(any(feature = "qualification-fixtures", test))]
        Some(mode) if mode == "--portcove-adapter-conformance-statuses" => {
            let library = arguments.next().map(PathBuf::from);
            Some(match library {
                Some(library) if arguments.next().is_none() => {
                    run_adapter_conformance_statuses(&library)
                }
                _ => 2,
            })
        }
        Some(mode) if mode == "--portcove-update-eligibility" => {
            Some(if arguments.next().is_none() {
                application_update::run_eligibility_check()
            } else {
                2
            })
        }
        Some(mode) if mode == "--portcove-supervise" => {
            let request = arguments.next().map(PathBuf::from);
            Some(match request {
                Some(request) if arguments.next().is_none() => {
                    run_host_helper(|| run_supervisor_request(&request))
                }
                _ => 2,
            })
        }
        #[cfg(windows)]
        Some(mode) if mode == portcove_core::LAUNCH_JOB_KEEPER_MODE => {
            let library = arguments.next().map(PathBuf::from);
            let session = arguments.next();
            let supervisor = arguments
                .next()
                .and_then(|value| value.to_str()?.parse::<u32>().ok());
            Some(
                match (
                    library,
                    session.as_deref().and_then(std::ffi::OsStr::to_str),
                    supervisor,
                ) {
                    (Some(library), Some(session), Some(supervisor))
                        if arguments.next().is_none() =>
                    {
                        run_host_helper(|| {
                            let result = (|| {
                                let _runtime = application_runtime_guard()?;
                                let library = host_startup::open_library_at(&library)?;
                                portcove_core::run_launch_job_keeper(library, session, supervisor)
                            })();
                            i32::from(result.is_err())
                        })
                    }
                    _ => 2,
                },
            )
        }
        Some(mode) if mode == "--portcove-recover" => {
            let library = arguments.next().map(PathBuf::from);
            let session_id = arguments.next();
            Some(match (library, session_id) {
                (Some(library), Some(session_id)) if arguments.next().is_none() => {
                    match session_id.to_str() {
                        Some(session_id) => {
                            run_host_helper(|| run_recovery_helper(&library, session_id))
                        }
                        None => 2,
                    }
                }
                _ => 2,
            })
        }
        _ => None,
    }
}

#[cfg(any(feature = "qualification-fixtures", test))]
fn adapter_conformance_statuses(library: &Path) -> DesktopResult<Vec<PortStatus>> {
    let library = Library::open(library).map_err(DesktopError::from)?;
    let service = PortcoveService::new_read_only(library).map_err(DesktopError::from)?;
    statuses_with_service(&service)
}

#[cfg(any(feature = "qualification-fixtures", test))]
fn run_adapter_conformance_statuses(library: &Path) -> i32 {
    match adapter_conformance_statuses(library) {
        Ok(statuses) => match serde_json::to_string(&statuses) {
            Ok(statuses) => {
                println!("{statuses}");
                0
            }
            Err(error) => {
                eprintln!("Could not serialize Desktop adapter statuses: {error}");
                1
            }
        },
        Err(error) => {
            eprintln!("Could not read Desktop adapter statuses: {error:?}");
            1
        }
    }
}

fn run_host_helper(action: impl FnOnce() -> i32) -> i32 {
    let (_host, mut diagnostic_guard) = diagnostics::HostDiagnostics::start();
    let exit = action();
    diagnostics::shutdown(&mut diagnostic_guard);
    exit
}

fn run_supervisor_request(request_path: &Path) -> i32 {
    let _application_runtime = match application_runtime_guard() {
        Ok(guard) => guard,
        Err(_) => return 1,
    };
    let response_path = response_path_for(request_path);
    let request = fs::read(request_path)
        .map_err(PortcoveError::from)
        .and_then(|bytes| {
            serde_json::from_slice::<LaunchSupervisorRequest>(&bytes).map_err(Into::into)
        });
    let request = match request {
        Ok(request) => request,
        Err(error) => {
            let _ = fs::remove_file(request_path);
            let _ = publish_json(&response_path, &LaunchSupervisorResponse::failure(error));
            return 1;
        }
    };
    let mut response_written = false;
    let result = host_startup::open_library_at(&request.library_root)
        .and_then(PortcoveService::new)
        .and_then(|service| {
            let progress_path = progress_path_for(request_path);
            service.supervise_launch_observed(
                IdentifiedLaunchRequest {
                    request_id: &request.request_id,
                    port_id: &request.port_id,
                    source_override: request.source.as_deref(),
                    arguments: &request.arguments,
                    stdio: LaunchStdio::Null,
                    disc: request.disc,
                },
                // Best-effort: a failed progress write never affects the launch.
                &|event| {
                    let _ = publish_json(&progress_path, &event);
                },
                |session| {
                    let _ = fs::remove_file(request_path);
                    response_written = publish_json(
                        &response_path,
                        &LaunchSupervisorResponse::success(LaunchResult {
                            process_id: None,
                            session_id: session.id.clone(),
                        }),
                    )
                    .is_ok();
                },
                |_| {},
            )
        });
    if !response_written {
        let _ = fs::remove_file(request_path);
        let succeeded = result.is_ok();
        let response = match result {
            Ok(outcome) => LaunchSupervisorResponse::success(LaunchResult {
                process_id: Some(outcome.child_pid),
                session_id: outcome.session_id,
            }),
            Err(error) => LaunchSupervisorResponse::failure(error),
        };
        if publish_json(&response_path, &response).is_err() {
            return 1;
        }
        return if succeeded { 0 } else { 1 };
    }
    if result.is_ok() { 0 } else { 1 }
}

fn run_recovery_helper(library_root: &Path, session_id: &str) -> i32 {
    let _application_runtime = match application_runtime_guard() {
        Ok(guard) => guard,
        Err(_) => return 1,
    };
    match host_startup::open_library_at(library_root)
        .and_then(PortcoveService::new)
        .and_then(|service| service.recover_launch_session(session_id))
    {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

fn start_stale_launch_recovery(library: &Library) -> portcove_core::Result<()> {
    let sessions = PortcoveService::new(library.clone())?.stale_launch_sessions()?;
    for session in sessions {
        start_launch_recovery(library.root(), &session.id)?;
    }
    Ok(())
}

/// Starts the detached helper that recovers one launch session whose supervisor ended.
fn start_launch_recovery(library_root: &Path, session_id: &str) -> portcove_core::Result<()> {
    let executable = std::env::current_exe()?;
    let mut command =
        ChildProcessPolicy::native_command(ChildProcessClass::HostIntegration, &executable)?;
    command
        .arg("--portcove-recover")
        .arg(library_root)
        .arg(session_id)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    configure_independent_process(&mut command);
    command.spawn().map_err(|error| {
        PortcoveError::state(format!(
            "could not start recovery for launch session {session_id}: {error}"
        ))
    })?;
    Ok(())
}

/// The library volume's capacity only: two filesystem queries, so the shell
/// can show free space without running diagnostics.
#[tauri::command]
async fn get_library_storage(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<portcove_core::StorageSummary> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let service = service_at_generation(&state, generation)?;
        let summary = service.library().storage_summary()?;
        require_library_generation(state_generation(&state), generation)?;
        Ok(summary)
    })
    .await
}

#[tauri::command]
async fn get_doctor_report(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
) -> DesktopResult<DoctorReport> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let preferences = state.preferences.as_ref().map_err(Clone::clone)?;
        let service = service_at_generation(&state, generation)?;
        let report = service.doctor_with_preferences(preferences)?;
        require_library_generation(state_generation(&state), generation)?;
        Ok(report)
    })
    .await
}

#[tauri::command]
async fn set_host_tool_path(
    state: tauri::State<'_, DesktopState>,
    tool_id: String,
    path: PathBuf,
) -> DesktopResult<HostToolProbeResult> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let preferences = state.preferences.as_ref().map_err(Clone::clone)?;
        set_host_tool_path_for(preferences, &tool_id, &path)
    })
    .await
}

#[tauri::command]
async fn clear_host_tool_path(
    state: tauri::State<'_, DesktopState>,
    tool_id: String,
) -> DesktopResult<HostToolStatus> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let preferences = state.preferences.as_ref().map_err(Clone::clone)?;
        clear_host_tool_for(preferences, &tool_id)
    })
    .await
}

#[tauri::command]
async fn recheck_host_tool(
    state: tauri::State<'_, DesktopState>,
    tool_id: String,
) -> DesktopResult<HostToolProbeResult> {
    let state = state.inner().clone();
    blocking_worker(move || {
        let preferences = state.preferences.as_ref().map_err(Clone::clone)?;
        recheck_host_tool_for(preferences, &tool_id)
    })
    .await
}

#[tauri::command]
async fn open_host_tool_official_site(tool_id: String) -> DesktopResult<()> {
    let url = host_tool_official_url(&tool_id)?;
    blocking_worker(move || open_host_target(std::ffi::OsStr::new(&url))).await
}

fn host_tool_official_url(tool_id: &str) -> DesktopResult<String> {
    portcove_core::host_tool_definitions()
        .into_iter()
        .find(|definition| definition.id == tool_id)
        .map(|definition| definition.official_url)
        .ok_or_else(|| DesktopError::from(PortcoveError::usage("unknown host tool")))
}

fn host_tools_for(preferences: &HostPreferenceStore) -> DesktopResult<Vec<HostToolStatus>> {
    portcove_core::host_tool_statuses(preferences).map_err(Into::into)
}

fn set_host_tool_path_for(
    preferences: &HostPreferenceStore,
    tool_id: &str,
    path: &Path,
) -> DesktopResult<HostToolProbeResult> {
    portcove_core::configure_host_tool(preferences, tool_id, path).map_err(Into::into)
}

fn recheck_host_tool_for(
    preferences: &HostPreferenceStore,
    tool_id: &str,
) -> DesktopResult<HostToolProbeResult> {
    portcove_core::recheck_host_tool(preferences, tool_id).map_err(Into::into)
}

fn clear_host_tool_for(
    preferences: &HostPreferenceStore,
    tool_id: &str,
) -> DesktopResult<HostToolStatus> {
    portcove_core::clear_host_tool(preferences, tool_id)?;
    host_tools_for(preferences)?
        .into_iter()
        .find(|status| status.id == tool_id)
        .ok_or_else(|| PortcoveError::usage(format!("unknown host tool: {tool_id}")).into())
}

#[tauri::command]
async fn open_manual_setup_folder(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    install_id: String,
    generation: u64,
) -> DesktopResult<PathBuf> {
    let state = state.inner().clone();
    blocking_service_at_generation(state, generation, move |service| {
        let path = service.manual_setup_directory(&port_id, &install_id)?;
        open_directory(&path)?;
        Ok(path)
    })
    .await
}

#[tauri::command]
async fn open_user_data(
    state: tauri::State<'_, DesktopState>,
    port_id: String,
    generation: u64,
) -> DesktopResult<PathBuf> {
    let state = state.inner().clone();
    blocking_service_at_generation(state, generation, move |service| {
        let path = service.port_paths(&port_id)?.user_data_root;
        std::fs::create_dir_all(&path).map_err(PortcoveError::from)?;
        open_directory(&path)?;
        Ok(path)
    })
    .await
}

#[tauri::command]
async fn open_external_url(
    state: tauri::State<'_, DesktopState>,
    url: String,
) -> DesktopResult<()> {
    let state = state.inner().clone();
    blocking_service(state, move |service| {
        validate_external_url(&service, &url)?;
        open_host_target(std::ffi::OsStr::new(&url))
    })
    .await
}

#[tauri::command]
async fn open_source_evidence(
    state: tauri::State<'_, DesktopState>,
    evidence_id: String,
) -> DesktopResult<()> {
    let state = state.inner().clone();
    blocking_service(state, move |service| {
        let url = resolve_source_evidence_url(service.catalog(), &evidence_id)?;
        open_host_target(std::ffi::OsStr::new(&url))
    })
    .await
}

fn resolve_source_evidence_url(
    catalog: &portcove_core::Catalog,
    evidence_id: &str,
) -> DesktopResult<String> {
    catalog
        .reviewed_source_evidence_url(evidence_id)
        .map(str::to_owned)
        .map_err(Into::into)
}

/// The player-facing privacy explanation linked from Settings.
const PRIVACY_URL: &str = "https://github.com/boburning/portcove/blob/main/docs/PRIVACY.md";

fn validate_external_url(service: &PortcoveService, url: &str) -> DesktopResult<()> {
    let known = matches!(
        url,
        "https://github.com/boburning/portcove"
            | "https://github.com/login/device"
            | "https://github.com/boburning/portcove/blob/main/docs/UPGRADING.md#upgrade-portcove"
            | PRIVACY_URL
    ) || service.is_reviewed_resource_url(url)?;
    if !known {
        return Err(PortcoveError::usage(
            "only reviewed project, setup, upgrade, release, artwork and GitHub sign-in links may be opened",
        )
        .into());
    }
    Ok(())
}

#[tauri::command]
fn get_runtime_diagnostic_health(
    diagnostics: tauri::State<'_, diagnostics::HostDiagnostics>,
) -> String {
    diagnostics.health()
}

#[tauri::command]
async fn create_support_bundle(
    state: tauri::State<'_, DesktopState>,
    diagnostics: tauri::State<'_, diagnostics::HostDiagnostics>,
    generation: Option<u64>,
) -> DesktopResult<portcove_core::SupportBundleExport> {
    let state = state.inner().clone();
    let diagnostics = diagnostics.inner().clone();
    // Export is available even when service construction fails. Use the same
    // worker/restart guard as other blocking host work, without requiring ready().
    blocking_worker(move || support_bundle_for_state(&state, diagnostics.directory()?, generation))
        .await
}

/// Opens the host-chosen diagnostics directory that support reports are written
/// to. The webview supplies no path, so this adds no new filesystem authority:
/// it reuses the fixed-program directory opener on a directory the host already
/// validated for export.
#[tauri::command]
async fn open_support_report_folder(
    diagnostics: tauri::State<'_, diagnostics::HostDiagnostics>,
) -> DesktopResult<()> {
    let diagnostics = diagnostics.inner().clone();
    blocking_worker(move || open_support_report_directory(diagnostics.directory()?)).await
}

fn open_support_report_directory(directory: &Path) -> DesktopResult<()> {
    if !directory.is_dir() {
        return Err(PortcoveError::state(
            "the support report folder is not available; create a new support report",
        )
        .into());
    }
    open_directory(directory)
}

fn support_bundle_for_state(
    state: &DesktopState,
    directory: &Path,
    expected_generation: Option<u64>,
) -> DesktopResult<portcove_core::SupportBundleExport> {
    // Snapshot existing initialization only. Constructing a new service would
    // load catalogs and could recreate a disappeared database before collection.
    let (initialization, generation) = initialization_snapshot(state);
    if let Some(expected) = expected_generation {
        require_library_generation(generation, expected)?;
    }
    diagnostics::create_support_bundle(
        initialization.as_ref().ok().map(|ready| &ready.library),
        initialization.as_ref().err(),
        directory,
    )
    .map_err(Into::into)
}

#[tauri::command]
async fn export_library_metadata(
    state: tauri::State<'_, DesktopState>,
    path: PathBuf,
    generation: u64,
) -> DesktopResult<LibraryMetadataFile> {
    let state = state.inner().clone();
    blocking_service_at_generation(state, generation, move |service| {
        service
            .write_library_metadata_from_picker(&path)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
fn report_frontend_error(
    reports: tauri::State<'_, frontend_diagnostics::FrontendReports>,
    report: frontend_diagnostics::FrontendFailureReport,
) -> DesktopResult<()> {
    reports.report(report);
    Ok(())
}

fn open_directory(path: &std::path::Path) -> DesktopResult<()> {
    open_host_target(path.as_os_str())
}

fn open_host_target(target: &std::ffi::OsStr) -> DesktopResult<()> {
    #[cfg(target_os = "windows")]
    let program = "explorer.exe";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(target_os = "linux")]
    let program = "xdg-open";
    ChildProcessPolicy::native_command(ChildProcessClass::HostIntegration, program)?
        .arg(target)
        .spawn()
        .map_err(|error| {
            PortcoveError::state(format!(
                "could not open {} with the system application: {error}",
                target.to_string_lossy()
            ))
        })?;
    Ok(())
}

fn initialize_desktop_at(configured_root: Option<PathBuf>) -> DesktopResult<ReadyDesktopState> {
    let selection = match configured_root {
        Some(root) => LibrarySelection {
            root,
            source: LibrarySelectionSource::Invocation,
        },
        None => LibrarySelection {
            root: Library::default_root().map_err(DesktopError::from)?,
            source: LibrarySelectionSource::PlatformDefault,
        },
    };
    initialize_desktop_selection(selection)
}

fn initialize_desktop_with(
    preferences: &HostPreferenceStore,
    configured_root: Option<PathBuf>,
) -> DesktopResult<ReadyDesktopState> {
    let selection =
        host_startup::select_library(preferences, configured_root).map_err(DesktopError::from)?;
    initialize_desktop_selection(selection)
}

fn host_preference_store() -> DesktopResult<HostPreferenceStore> {
    host_startup::preference_store().map_err(DesktopError::from)
}

fn application_runtime_guard() -> portcove_core::Result<ApplicationRuntimeGuard> {
    host_startup::runtime_guard()
}

fn initialize_desktop_selection(selection: LibrarySelection) -> DesktopResult<ReadyDesktopState> {
    let library = host_startup::open_library(&selection).map_err(DesktopError::from)?;
    ready_desktop_selection(selection, library)
}

fn ready_desktop_selection(
    selection: LibrarySelection,
    library: Library,
) -> DesktopResult<ReadyDesktopState> {
    start_stale_launch_recovery(&library).map_err(DesktopError::from)?;
    let workspace_observer = std::sync::Arc::new(std::sync::Mutex::new(
        library.change_observer().map_err(DesktopError::from)?,
    ));
    let releases = std::sync::Arc::new(
        CompositeReleaseProvider::for_library(&library).map_err(DesktopError::from)?,
    );
    let github = releases.github();
    Ok(ReadyDesktopState {
        library,
        workspace_observer,
        selection,
        github,
        releases,
    })
}

const MAIN_WINDOW_INVOKE_REJECTION: &str =
    "Portcove commands are available only to the main window";

fn dispatch_main_window<T, F>(label: &str, invocation: T, dispatch: F) -> Result<bool, T>
where
    F: FnOnce(T) -> bool,
{
    if label == MAIN_WINDOW_LABEL {
        Ok(dispatch(invocation))
    } else {
        Err(invocation)
    }
}

fn main_window_invoke_handler<R, F>(handler: F) -> impl Fn(tauri::ipc::Invoke<R>) -> bool
where
    R: tauri::Runtime,
    F: Fn(tauri::ipc::Invoke<R>) -> bool,
{
    move |invoke| {
        let label = invoke.message.webview_ref().label().to_owned();
        tracing::debug!(
            phase = "command",
            message = format!("IPC command dispatched: {}", invoke.message.command())
        );
        #[cfg(feature = "native-compatibility-qualification")]
        if label == MAIN_WINDOW_LABEL
            && webview_boundary_qualification::handles(invoke.message.command())
        {
            return webview_boundary_qualification::dispatch(invoke);
        }
        match dispatch_main_window(&label, invoke, &handler) {
            Ok(handled) => handled,
            Err(invoke) => {
                invoke.resolver.reject(MAIN_WINDOW_INVOKE_REJECTION);
                true
            }
        }
    }
}

use host_startup::EarlyPhase as EarlyStartupPhase;

fn early_startup_message(phase: EarlyStartupPhase, error: &DesktopError) -> String {
    host_startup::failure_message(phase, error.code)
}

pub fn run() -> std::process::ExitCode {
    // Only the host location is resolved here. No preference content, library,
    // database or migration is required to explain an early failure.
    let (host_diagnostics, mut diagnostic_guard) = diagnostics::HostDiagnostics::start();
    let preferences: DesktopResult<HostPreferenceStore> = match host_preference_store() {
        Ok(store) => Ok(store),
        Err(error) => {
            eprintln!(
                "{}",
                early_startup_message(EarlyStartupPhase::Preferences, &error)
            );
            diagnostics::shutdown(&mut diagnostic_guard);
            return std::process::ExitCode::FAILURE;
        }
    };
    // Held for the process lifetime; an update install trades it for the
    // exclusive lease (see application_update_admission).
    let application_runtime = match HostPreferenceStore::application_runtime_lock_path()
        .and_then(|path| application_runtime_guard().map(|guard| (path, guard)))
    {
        Ok((path, guard)) => application_update::RuntimeLease::new(path, guard),
        Err(error) => {
            eprintln!(
                "{}",
                early_startup_message(EarlyStartupPhase::RuntimeLease, &error.into())
            );
            diagnostics::shutdown(&mut diagnostic_guard);
            return std::process::ExitCode::FAILURE;
        }
    };
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut context = startup_context::new();
    // Windows creates the main window in setup with Portcove's WebView2
    // environment, which disables WebView2 crash uploads (see webview_environment).
    #[cfg(windows)]
    let deferred_main_window = webview_environment::defer_main_window(context.config_mut());
    #[cfg(any(windows, target_os = "linux"))]
    if let Err(message) = runtime_support::check(
        context
            .config()
            .bundle
            .windows
            .minimum_webview2_version
            .as_deref(),
    ) {
        tracing::error!(
            component = "startup",
            phase = "runtime_support",
            success = false,
            code = "unsupported",
            message = "desktop runtime support check failed"
        );
        runtime_support::report_failure(&message);
        diagnostics::shutdown(&mut diagnostic_guard);
        return std::process::ExitCode::FAILURE;
    }
    // Before any window exists, so every window uses the same taskbar identity.
    recent_play_shortcuts::adopt_installed_identity();
    // Portcove's custom WebView2 environment is created before Wry builds its
    // first webview. Keep the UI thread's STA alive through the event loop.
    #[cfg(windows)]
    let _ui_apartment = match webview_environment::webview2::UiThreadApartment::enter() {
        Ok(apartment) => apartment,
        Err(error) => {
            eprintln!(
                "Portcove desktop stopped: could not initialize the WebView2 thread: {error}"
            );
            diagnostics::shutdown(&mut diagnostic_guard);
            return std::process::ExitCode::FAILURE;
        }
    };
    let configured_root = std::env::var_os("PORTCOVE_LIBRARY")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    // Opening the library can migrate it and recover interrupted work. Do it
    // on a worker after the window exists, so the player sees the loading
    // state instead of no window at all.
    let initialization = std::sync::Arc::new(std::sync::Mutex::new(Err(startup_pending())));
    let startup_initialization = initialization.clone();
    let exit_diagnostics = ExitDiagnostics::new(diagnostic_guard.take());
    let startup_preferences = preferences.clone();
    let builder = tauri::Builder::default();
    // The single-instance plugin must be registered first. Only the installed
    // application uses it, so isolated native and development runs stay
    // independent instances.
    #[cfg(all(windows, not(test)))]
    let builder = if recent_play_shortcuts::forwards_later_launches() {
        // Registered just before the single-instance plugin so a forwarding launch,
        // which exits during that plugin's setup, still completes its diagnostics.
        let closer = exit_diagnostics.clone();
        builder
            .plugin(
                tauri::plugin::Builder::<tauri::Wry>::new("portcove-exit-diagnostics")
                    .setup(move |app, _| {
                        use tauri::Manager;
                        app.resources_table().add(DiagnosticsCloser(closer.clone()));
                        Ok(())
                    })
                    .build(),
            )
            .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
                recent_play_shortcuts::forward_later_launch(app, arguments);
            }))
    } else {
        builder
    };
    let builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(webview_boundary::init());
    #[cfg(feature = "native-compatibility-qualification")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    let application = builder
        .manage(host_diagnostics)
        .manage(recent_play_shortcuts::StartupPlayRequest::from_arguments(
            std::env::args_os(),
        ))
        .manage(frontend_diagnostics::FrontendReports::default())
        .manage(application_update::ApplicationUpdateState::configured())
        .manage(application_runtime)
        .manage(library_recovery_bundle::RecoveryCopyOperations::default())
        .manage(exit_diagnostics.clone())
        .manage(DesktopState {
            initialization,
            preferences,
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        })
        .invoke_handler(main_window_invoke_handler(tauri::generate_handler![
            get_bootstrap_status,
            get_library_storage,
            get_runtime_diagnostic_health,
            get_locale_preference,
            game_settings_commands::get_game_settings,
            game_settings_commands::get_port_capabilities,
            game_settings_commands::review_game_setting,
            game_settings_commands::apply_game_setting,
            game_settings_commands::get_game_settings_change_set_view,
            game_settings_commands::review_game_settings_change_set,
            game_settings_commands::apply_game_settings_change_set,
            mod_original_commands::review_mod_setup_original,
            mod_original_commands::select_mod_setup_original,
            mod_original_commands::relink_mod_setup_original,
            mod_file_commands::inspect_mod_file,
            mod_file_commands::preserve_mod_file,
            mod_setup_commands::get_mod_setups,
            mod_setup_commands::set_mod_portal_preferences,
            mod_setup_commands::create_default_mod_setup,
            mod_setup_commands::copy_mod_setup,
            mod_setup_commands::create_clean_mod_setup,
            mod_setup_commands::use_mod_setup,
            mod_setup_commands::list_mod_setup_revisions,
            mod_setup_commands::plan_profile_recovery,
            mod_setup_commands::apply_profile_recovery,
            mod_setup_commands::list_mod_setup_recovery_builds,
            mod_setup_commands::preview_mod_setup_retirement,
            mod_setup_commands::retire_mod_setup_recovery_build,
            mod_setup_commands::export_mod_recipe,
            mod_setup_commands::inspect_mod_recipe,
            mod_setup_commands::acquire_mod_recipe_package,
            mod_setup_commands::acquire_mod_recipe_packages,
            mod_setup_commands::discard_mod_recipe_review,
            mod_setup_commands::apply_mod_recipe,
            mod_setup_commands::set_mod_package_enabled,
            mod_setup_commands::remove_mod_package,
            mod_setup_commands::set_mod_update_policy,
            mod_setup_commands::check_provider_mod_updates,
            mod_setup_commands::add_mod_package,
            mod_setup_commands::jakmods_setup_url,
            mod_setup_commands::get_jakmods_catalog,
            mod_setup_commands::open_jakmods_resource,
            mod_setup_commands::get_quaddicted_catalog,
            mod_setup_commands::get_moddb_file_notices,
            mod_setup_commands::open_upstream_mod_notice,
            mod_setup_commands::get_mod_provider_catalog,
            mod_setup_commands::browse_external_provider_mods,
            mod_setup_commands::open_provider_mod_project,
            mod_setup_commands::get_provider_project,
            mod_setup_commands::plan_provider_install,
            mod_setup_commands::apply_provider_install,
            mod_setup_commands::preview_mod_setup_draft,
            mod_setup_commands::apply_mod_setup_draft,
            mod_setup_commands::discard_provider_install,
            mod_setup_commands::plan_local_mod_package,
            mod_setup_commands::apply_local_mod_package,
            mod_setup_commands::review_mod_package_code,
            dat_commands::get_dat_references,
            dat_commands::add_dat_reference,
            dat_commands::remove_dat_reference,
            favorite_commands::get_favorite_ports,
            favorite_commands::set_port_favorite,
            organization_commands::get_library_organization,
            organization_commands::change_library_organization,
            set_locale_preference,
            application_update::get_application_update_status,
            application_update::check_application_update,
            application_update::install_application_update,
            application_update::get_application_update_preferences,
            application_update::set_application_update_preferences,
            cli_context::get_cli_command_context,
            steam_entry_commands::discover_steam_client_roots,
            steam_entry_commands::list_steam_profiles,
            steam_entry_commands::preview_steam_entry,
            steam_entry_commands::apply_steam_entry,
            steam_entry_commands::preview_steam_batch_add,
            steam_entry_commands::apply_steam_batch_add,
            steam_entry_commands::preview_steam_artwork,
            steam_entry_commands::apply_steam_artwork,
            library_selection::get_library_identity,
            library_selection::get_default_library_root,
            library_selection::review_library_selection,
            library_selection::set_default_library,
            library_selection::reset_default_library,
            get_github_auth_status,
            plan_port,
            set_github_token,
            logout_github,
            begin_github_device_login,
            poll_github_device_login,
            get_catalog,
            catalog::compare_game_ports,
            catalog::get_catalog_status,
            catalog::get_listing_delivery_status,
            catalog::get_official_catalog_review,
            catalog::get_official_catalog_automatic_updates,
            catalog::set_official_catalog_automatic_updates,
            catalog::refresh_official_catalog_automatically,
            catalog::refresh_official_catalog,
            catalog::refresh_official_definition,
            catalog::refresh_catalog_listings,
            catalog::get_engine_capabilities,
            catalog::check_definition_capabilities,
            catalog::trust_catalog_key,
            catalog::revoke_catalog_key,
            catalog::plan_catalog_update,
            catalog::apply_catalog_update,
            catalog::rollback_catalog,
            catalog::use_embedded_catalog,
            catalog::use_cached_catalog,
            get_statuses,
            output_location::get_output_location,
            preparation::plan_preparation,
            preparation::prepare_port,
            game_updates::plan_game_update,
            game_updates::plan_game_update_acquisition,
            game_updates::acquire_game_update,
            game_updates::discard_game_update_acquisition,
            game_updates::apply_game_update,
            output_location::preview_output_location,
            output_location::set_output_location,
            output_location::reset_output_location,
            output_location::plan_output_relocation,
            output_location::relocate_output,
            output_location::get_output_relocation_status,
            get_sources,
            get_activities,
            get_workspace_snapshot,
            get_workspace_changed,
            discover_orphaned_operations,
            get_activity_diagnostic,
            cancel_operation,
            get_backups,
            create_backup,
            backup_review::preview_backup_action,
            ghostship_recovery::plan_ghostship_legacy_recovery,
            ghostship_recovery::recover_ghostship_legacy_data,
            artwork::get_artwork,
            artwork::get_artwork_thumbnail,
            artwork::get_companion_cover_thumbnail,
            artwork::get_collection_cover_thumbnail,
            artwork::get_catalog_media_thumbnail,
            artwork::get_provider_artwork_thumbnail,
            artwork::get_artwork_downloads,
            artwork::set_artwork_downloads,
            artwork::import_artwork,
            artwork::preview_local_artwork,
            artwork::set_background_artwork_framing,
            artwork::reset_artwork,
            artwork::suppress_artwork,
            artwork::unhide_artwork,
            steamgriddb::get_steamgriddb_key_status,
            steamgriddb::set_steamgriddb_key,
            steamgriddb::clear_steamgriddb_key,
            steamgriddb::search_steamgriddb_games,
            steamgriddb::get_steamgriddb_candidates,
            steamgriddb::get_steamgriddb_preview,
            steamgriddb::preview_steamgriddb_artwork,
            steamgriddb::choose_steamgriddb_artwork,
            steamgriddb::check_steamgriddb_listings,
            backup_review::restore_backup,
            backup_review::delete_backup,
            portable_saves_commands::preview_portable_save_export,
            portable_saves_commands::export_portable_saves,
            portable_saves_commands::preview_portable_save_import,
            portable_saves_commands::import_portable_saves,
            inspect_source,
            review_source_reuse,
            inspect_source_intake,
            plan_source_relink,
            relink_source,
            verify_sources,
            check_port,
            check_installed,
            installed_update_checks::check_installed_automatically,
            installed_update_checks::get_automatic_installed_update_checks,
            installed_update_checks::set_automatic_installed_update_checks,
            forecast_installed_update_checks,
            add_source,
            get_game_file_roots,
            get_library_memberships,
            add_games_to_library,
            remove_library_membership,
            plan_install_batch,
            start_install_batch,
            run_install_batch,
            get_unfinished_install_batches,
            set_port_intent,
            get_port_intents,
            assess_port_intents,
            acknowledge_port_readiness,
            run_standing_setup,
            set_root_setup_consent,
            set_root_setup_implementation,
            set_root_setup_local_copy,
            get_root_setup_consents,
            cancel_install_batch,
            get_install_batch,
            add_game_file_root,
            relink_game_file_root,
            remove_game_file_root,
            scan_game_file_roots,
            get_game_file_scan_snapshot,
            get_game_file_scan_matches,
            get_game_file_scan_registered_matches,
            get_game_file_root_match_profiles,
            get_store_game_installs,
            refresh_game_file_query,
            discover_sources,
            open_source_inbox,
            scan_source_inbox,
            plan_source_import,
            import_source,
            source_removal::preview_source_removal,
            source_removal::remove_source,
            set_channel,
            can_review_exact_release,
            review_exact_release,
            pin_exact_release,
            clear_exact_release,
            set_policy,
            install_port,
            verify_port,
            activate_port,
            rollback_port,
            adoption::preview_adoption,
            adoption::inspect_launcher_library,
            adoption::preview_adoption_batch,
            adoption::adopt_batch,
            adoption::adopt_port,
            removal::preview_removal,
            removal::remove_port,
            external_runtime_commands::preview_external_runtime,
            external_runtime_commands::preview_user_selected_runtime,
            external_runtime_commands::register_user_selected_runtime,
            external_runtime_commands::preview_personal_github_runtime,
            external_runtime_commands::register_personal_github_runtime,
            external_runtime_commands::preview_user_selected_runtime_relink,
            external_runtime_commands::relink_user_selected_runtime,
            catalog_download::catalog_download_candidates,
            catalog_download::discover_setup_launch_targets,
            catalog_download::preview_catalog_download,
            catalog_download::download_catalog_package,
            catalog_download::forget_pending_setup,
            catalog_download::open_pending_setup_folder,
            catalog_download::open_pending_setup_resource,
            catalog_download::open_catalog_download_release_notes,
            external_runtime_commands::preview_external_runtime_relink,
            external_runtime_commands::preview_managed_route_change,
            external_runtime_commands::change_to_managed_runtime,
            external_runtime_commands::relink_external_runtime,
            external_runtime_commands::register_external_runtime,
            external_runtime_commands::preview_external_removal,
            external_runtime_commands::remove_external_runtime,
            preparation::preview_preparation_cleanup,
            preparation::cleanup_preparation,
            launch_port,
            automatic_snapshots::get_automatic_snapshots,
            automatic_snapshots::set_automatic_snapshots,
            ready_notices::get_ready_notices_enabled,
            ready_notices::set_ready_notices_enabled,
            recent_play_shortcuts::take_startup_play_request,
            bug_report::preview_bug_report,
            bug_report::open_bug_report,
            bug_report::submit_report,
            get_launch_failure,
            get_runtime_prerequisites,
            get_doctor_report,
            set_host_tool_path,
            clear_host_tool_path,
            recheck_host_tool,
            open_host_tool_official_site,
            open_user_data,
            open_manual_setup_folder,
            open_external_url,
            open_source_evidence,
            create_support_bundle,
            open_support_report_folder,
            export_library_metadata,
            library_recovery_bundle::plan_library_recovery_bundle,
            library_recovery_bundle::create_library_recovery_bundle,
            library_recovery_bundle::resume_library_recovery_bundle,
            library_recovery_bundle::inspect_library_recovery_bundle,
            library_recovery_bundle::plan_library_recovery_restore,
            library_recovery_bundle::restore_library_recovery_bundle,
            library_recovery_bundle::read_library_recovery_restore,
            library_recovery_bundle::resume_library_recovery_restore,
            library_transfer::plan_library_move,
            library_transfer::plan_library_import,
            library_transfer::import_library,
            library_transfer::recover_library_import,
            library_transfer::move_library,
            library_transfer::recover_library_move,
            report_frontend_error,
        ]))
        .setup(move |app| {
            #[cfg(feature = "native-compatibility-qualification")]
            webview_boundary_qualification::validate_fixture()?;
            #[cfg(windows)]
            if let Some(config) = &deferred_main_window {
                webview_environment::create_main_window(app.handle(), config)?;
            }
            if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
                window.set_focus()?;
            }
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("portcove-startup".into())
                .spawn(move || {
                    let prepared = initialize_desktop_in_background(
                        &startup_initialization,
                        startup_preferences,
                        configured_root,
                        |initialization| prepare_desktop_startup(&handle, initialization),
                    );
                    if let Err(error) = prepared.and_then(|()| finish_desktop_startup(&handle)) {
                        tracing::error!(
                            component = "startup",
                            phase = "after_initialization",
                            success = false,
                            message = "desktop startup could not finish"
                        );
                        eprintln!("Portcove desktop stopped: {error}");
                        handle.exit(1);
                    }
                })?;
            Ok(())
        })
        .build(context);
    match application {
        Ok(application) => application.run(move |app, event| {
            // Closing or restarting stops unattended setup cleanly, so it is
            // never counted as a crash. Desktop never prevents an exit request,
            // so stopping already at ExitRequested gives the install the most
            // time to settle; Exit repeats it for exits without a request.
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                stop_unattended_setup_for_exit(app);
            }
            // Tauri exits the process directly, without dropping local guards.
            // ExitRequested can be prevented; only the actual Exit closes the
            // diagnostic producer and waits for its finite best-effort flush.
            if matches!(event, tauri::RunEvent::Exit) {
                exit_diagnostics.shutdown();
            }
        }),
        Err(error) => {
            exit_diagnostics.shutdown();
            eprintln!("Portcove desktop stopped: {error}");
        }
    }
    std::process::ExitCode::SUCCESS
}

/// Asks Core to stop this process's unattended (standing and folder) setup
/// cleanly before Portcove closes or restarts: each run durably records the
/// clean stop, then its install is asked to stop at its cancellation boundary.
/// Best effort and quick; a library that is not open has nothing running.
pub(crate) fn stop_unattended_setup_for_exit(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<DesktopState>() else {
        return;
    };
    // A library that is not open has nothing running.
    let Ok(ready_state) = ready(state.inner()) else {
        return;
    };
    // Core latches the stop even when nothing is registered (a pass between
    // two games), and opens a service only when there are runs to stop.
    let stopped = PortcoveService::stop_unattended_setups_for_exit(&ready_state.library, || {
        service(state.inner()).ok()
    });
    tracing::info!(
        component = "standing_setup",
        stopped,
        message = "unattended setup stopped cleanly for exit"
    );
}

type StartupResult = Result<(), Box<dyn std::error::Error>>;

/// Opens the selected library on the startup worker, runs `prepare` while the
/// placeholder still holds every library command back, and then publishes the
/// result unless a later selection already replaced the placeholder. A panic
/// still publishes a failure, so `get_bootstrap_status` always settles.
fn initialize_desktop_in_background(
    initialization: &std::sync::Mutex<DesktopResult<ReadyDesktopState>>,
    preferences: DesktopResult<HostPreferenceStore>,
    configured_root: Option<PathBuf>,
    prepare: impl FnOnce(&DesktopResult<ReadyDesktopState>) -> StartupResult,
) -> StartupResult {
    struct Publication<'a> {
        initialization: &'a std::sync::Mutex<DesktopResult<ReadyDesktopState>>,
        value: Option<DesktopResult<ReadyDesktopState>>,
    }
    impl Drop for Publication<'_> {
        fn drop(&mut self) {
            let value = self.value.take().unwrap_or_else(|| {
                Err(PortcoveError::state("Portcove could not finish opening the library").into())
            });
            match self.initialization.lock() {
                Ok(mut current) if is_startup_pending(&current) => *current = value,
                Ok(_) => {}
                Err(_) => tracing::error!(
                    component = "startup",
                    phase = "publish",
                    success = false,
                    message = "desktop state lock was poisoned"
                ),
            }
            STARTUP_SETTLED.notify_waiters();
        }
    }
    let mut publication = Publication {
        initialization,
        value: None,
    };
    tracing::info!(
        operation_id = "desktop-startup",
        phase = "start",
        message = "desktop initialization"
    );
    let initialization_result = preferences
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|store| initialize_desktop_with(store, configured_root));
    tracing::info!(
        operation_id = "desktop-startup",
        phase = "complete",
        success = initialization_result.is_ok(),
        code = diagnostics::error_code_label(
            initialization_result.as_ref().err().map(|error| error.code)
        ),
        message = "desktop initialization"
    );
    if let Err(error) = &initialization_result {
        eprintln!(
            "{}",
            early_startup_message(EarlyStartupPhase::Library, error)
        );
    }
    let prepared = prepare(&initialization_result);
    // A failure here exits the app; never show Workspace for that instant.
    publication.value = Some(match &prepared {
        Ok(()) => initialization_result,
        Err(error) => Err(PortcoveError::state(format!(
            "Portcove could not finish opening the library: {error}"
        ))
        .into()),
    });
    drop(publication);
    prepared
}

/// Work that ran in Tauri setup before any command could be served: observe
/// launches left running. It runs before the library is published, so no
/// frontend read can race a library switch.
fn prepare_desktop_startup(
    app: &tauri::AppHandle,
    initialization: &DesktopResult<ReadyDesktopState>,
) -> StartupResult {
    if let Ok(ready_state) = initialization {
        let state = app.state::<DesktopState>();
        for session in ready_state.library.launch_sessions()? {
            observe_launch_completion(app, state.inner(), ready_state.library.clone(), session.id)
                .map_err(|error| std::io::Error::other(error.message))?;
        }
    }
    Ok(())
}

/// After publication: automatic application update checks.
fn finish_desktop_startup(app: &tauri::AppHandle) -> StartupResult {
    recent_play_shortcuts::refresh(app.state::<DesktopState>().inner().clone());
    application_update::start_automatic_checks(app.clone());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_owner_names_the_command_not_the_wrapper() {
        fn owner_of<F>(_: &F) -> &'static str {
            blocking_worker_owner(std::any::type_name::<F>())
        }
        fn get_backups_like() -> &'static str {
            let command = || ();
            let wrapper = move || command();
            fn blocking_service_like<F: Fn()>(operation: F) -> &'static str {
                let worker = move || operation();
                owner_of(&worker)
            }
            let _ = &wrapper;
            blocking_service_like(command)
        }
        assert_eq!(get_backups_like(), "get_backups_like");
        let direct = || ();
        assert_eq!(
            owner_of(&direct),
            "worker_owner_names_the_command_not_the_wrapper"
        );
        assert_eq!(blocking_worker_owner("no_closure_here"), "no_closure_here");
    }

    #[test]
    fn early_startup_diagnostics_distinguish_phase_without_private_error_text() {
        let error: DesktopError = PortcoveError::usage(
            "private-user/path?token=private-secret\nmisleading injected diagnostic",
        )
        .detail("path", "private-library")
        .into();
        let preferences = early_startup_message(EarlyStartupPhase::Preferences, &error);
        let lease = early_startup_message(EarlyStartupPhase::RuntimeLease, &error);
        assert_eq!(
            preferences,
            "Portcove could not open host preferences. Check the preference file setting, then try again. [Usage]"
        );
        assert_eq!(
            lease,
            "Portcove could not open its runtime lease. Check access to the application state location, then try again. [Usage]"
        );
        for message in [preferences, lease] {
            assert!(!message.contains("private"));
            assert!(!message.contains('\n'));
        }
    }

    #[test]
    fn early_startup_conflict_reports_update_contention_only_for_the_runtime_lease() {
        let error: DesktopError = PortcoveError::conflict("private lease path").into();
        assert_eq!(
            early_startup_message(EarlyStartupPhase::RuntimeLease, &error),
            "Portcove cannot start while an application update is replacing it. Let the update finish, then try again. [Conflict]"
        );
        assert_eq!(
            early_startup_message(EarlyStartupPhase::Preferences, &error),
            "Portcove could not open host preferences. Check the preference file setting, then try again. [Conflict]"
        );
    }

    #[test]
    fn invoke_context_gate_rejects_non_main_windows_before_dispatch() {
        let mut dispatches = 0;
        let secondary = dispatch_main_window("secondary", "invocation", |_| {
            dispatches += 1;
            true
        });
        assert_eq!(secondary, Err("invocation"));
        assert_eq!(dispatches, 0);

        let main = dispatch_main_window(MAIN_WINDOW_LABEL, "invocation", |_| {
            dispatches += 1;
            true
        });
        assert_eq!(main, Ok(true));
        assert_eq!(dispatches, 1);
    }

    #[test]
    fn storage_commands_reject_a_stale_library_generation() {
        assert!(require_library_generation(7, 7).is_ok());
        let error = require_library_generation(8, 7).unwrap_err();
        assert_eq!(error.code, portcove_core::ErrorCode::Conflict);
        assert!(error.message.contains("open library changed"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn delayed_storage_worker_rejects_the_previous_library_before_mutation() {
        let temporary = tempfile::tempdir().unwrap();
        let original = initialize_desktop_at(Some(temporary.path().join("original"))).unwrap();
        let replacement =
            initialize_desktop_at(Some(temporary.path().join("replacement"))).unwrap();
        let replacement_root = replacement.library.root().to_path_buf();
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(original))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(7)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        let entered = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let observed = entered.clone();
        let mut delayed_backup = Box::pin(blocking_service_at_generation(
            state.clone(),
            7,
            move |service| {
                observed.store(true, std::sync::atomic::Ordering::Release);
                // A mutation must never receive the replacement library from an old action.
                service.create_backup("shipwright").map_err(Into::into)
            },
        ));
        let observed = entered.clone();
        let mut delayed_rollback = Box::pin(blocking_service_at_generation(
            state.clone(),
            7,
            move |service| {
                observed.store(true, std::sync::atomic::Ordering::Release);
                service.rollback("shipwright").map_err(Into::into)
            },
        ));
        {
            let mut initialization = state.initialization.lock().unwrap();
            // Poll both futures through worker dispatch while the library snapshot
            // is locked. Checking only before dispatch would authorize generation 7
            // but let the queued worker resolve the replacement after this unlock.
            let mut context = std::task::Context::from_waker(futures_util::task::noop_waker_ref());
            assert!(delayed_backup.as_mut().poll(&mut context).is_pending());
            assert!(delayed_rollback.as_mut().poll(&mut context).is_pending());
            *initialization = Ok(replacement);
            state
                .generation
                .store(8, std::sync::atomic::Ordering::Release);
        }
        let error = delayed_backup.await.unwrap_err();
        assert_eq!(error.code, portcove_core::ErrorCode::Conflict);
        assert!(error.message.contains("open library changed"));
        assert!(!entered.load(std::sync::atomic::Ordering::Acquire));
        let error = delayed_rollback.await.unwrap_err();
        assert_eq!(error.code, portcove_core::ErrorCode::Conflict);
        assert!(!entered.load(std::sync::atomic::Ordering::Acquire));
        let actual_root = blocking_service_at_generation(state, 8, |service| {
            Ok(service.library().root().to_path_buf())
        })
        .await
        .unwrap();
        assert_eq!(actual_root, replacement_root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn source_import_keeps_reviewed_generation_through_dispatch_and_move_confirmation() {
        for mode in [SourceImportMode::UseCurrentLocation, SourceImportMode::Move] {
            let temporary = tempfile::tempdir().unwrap();
            let original = initialize_desktop_at(Some(temporary.path().join("original"))).unwrap();
            let original_library = original.library.clone();
            let replacement =
                initialize_desktop_at(Some(temporary.path().join("replacement"))).unwrap();
            let replacement_library = replacement.library.clone();
            let selected = temporary.path().join("selected.iso");
            let bytes = b"owned source-import generation fixture";
            std::fs::write(&selected, bytes).unwrap();
            let profile = "opengoal-jak1-disc";
            let state = DesktopState {
                initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(original))),
                preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                    .map_err(DesktopError::from),
                generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(7)),
                launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
            };
            let plan = plan_source_import_for(
                &service_at_generation(&state, 7).unwrap(),
                profile,
                &selected,
                mode,
            )
            .unwrap();
            if mode == SourceImportMode::UseCurrentLocation {
                // An otherwise identical Core plan is valid in both empty libraries.
                // Only the captured host generation can fence a delayed UI request.
                let other = PortcoveService::new(replacement_library.clone()).unwrap();
                let other_plan = other.plan_source_import(profile, &selected, mode).unwrap();
                assert_eq!(plan.plan_sha256, other_plan.plan_sha256);
            }
            let old_activities =
                serde_json::to_value(original_library.activities(100).unwrap()).unwrap();
            let new_activities =
                serde_json::to_value(replacement_library.activities(100).unwrap()).unwrap();
            let events = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            let observed = events.clone();
            let mut request = Box::pin(import_confirmed_source_at_generation(
                state.clone(),
                7,
                profile.into(),
                selected.clone(),
                mode,
                plan.plan_sha256,
                move |_| {
                    observed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                },
            ));
            {
                let mut initialization = state.initialization.lock().unwrap();
                if mode == SourceImportMode::UseCurrentLocation {
                    let mut context =
                        std::task::Context::from_waker(futures_util::task::noop_waker_ref());
                    assert!(request.as_mut().poll(&mut context).is_pending());
                }
                // For Move this is the switch while native confirmation was open:
                // its post-confirmation mutation request has not been dispatched yet.
                *initialization = Ok(replacement);
                state
                    .generation
                    .store(8, std::sync::atomic::Ordering::Release);
            }
            let error = request.await.unwrap_err();
            assert_eq!(error.code, portcove_core::ErrorCode::Conflict);
            assert!(error.message.contains("open library changed"));
            assert_eq!(events.load(std::sync::atomic::Ordering::Relaxed), 0);
            assert!(original_library.source(profile).unwrap().is_none());
            assert!(replacement_library.source(profile).unwrap().is_none());
            assert_eq!(
                serde_json::to_value(original_library.activities(100).unwrap()).unwrap(),
                old_activities
            );
            assert_eq!(
                serde_json::to_value(replacement_library.activities(100).unwrap()).unwrap(),
                new_activities
            );
            assert_eq!(std::fs::read(&selected).unwrap(), bytes);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn delayed_saved_folder_worker_rejects_switch_but_acquired_lease_keeps_its_library() {
        let temporary = tempfile::tempdir().unwrap();
        let original = initialize_desktop_at(Some(temporary.path().join("original"))).unwrap();
        let original_library = original.library.clone();
        let replacement =
            initialize_desktop_at(Some(temporary.path().join("replacement"))).unwrap();
        let replacement_library = replacement.library.clone();
        let folder = temporary.path().join("games");
        std::fs::create_dir(&folder).unwrap();
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(original))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(7)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        // A service already acquired under A may finish in A after the handoff.
        let outgoing = service_at_generation(&state, 7).unwrap();
        let queued_folder = folder.clone();
        let mut queued = Box::pin(blocking_service_at_generation(
            state.clone(),
            7,
            move |service| {
                service
                    .library()
                    .add_game_file_root(&queued_folder)
                    .map_err(Into::into)
            },
        ));
        {
            let mut initialization = state.initialization.lock().unwrap();
            let mut context = std::task::Context::from_waker(futures_util::task::noop_waker_ref());
            assert!(queued.as_mut().poll(&mut context).is_pending());
            *initialization = Ok(replacement);
            state
                .generation
                .store(8, std::sync::atomic::Ordering::Release);
        }
        assert_eq!(
            queued.await.unwrap_err().code,
            portcove_core::ErrorCode::Conflict
        );
        assert!(original_library.game_file_roots().unwrap().is_empty());
        assert!(replacement_library.game_file_roots().unwrap().is_empty());
        outgoing.library().add_game_file_root(&folder).unwrap();
        assert_eq!(original_library.game_file_roots().unwrap().len(), 1);
        assert!(replacement_library.game_file_roots().unwrap().is_empty());
        let current_folder = temporary.path().join("current-games");
        std::fs::create_dir(&current_folder).unwrap();
        blocking_service_at_generation(state, 8, move |service| {
            service
                .library()
                .add_game_file_root(&current_folder)
                .map_err(Into::into)
        })
        .await
        .unwrap();
        assert_eq!(replacement_library.game_file_roots().unwrap().len(), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn delayed_install_worker_and_launch_snapshot_reject_previous_library() {
        let temporary = tempfile::tempdir().unwrap();
        let original = initialize_desktop_at(Some(temporary.path().join("original"))).unwrap();
        let replacement =
            initialize_desktop_at(Some(temporary.path().join("replacement"))).unwrap();
        let replacement_root = replacement.library.root().to_path_buf();
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(original))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(7)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        let entered = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let observed = entered.clone();
        let mut install = Box::pin(blocking_async_service_at_generation(
            state.clone(),
            7,
            move |service| async move {
                observed.store(true, std::sync::atomic::Ordering::Release);
                Ok(service.library().root().to_path_buf())
            },
        ));
        let launch_state = state.clone();
        let launch = {
            let mut initialization = state.initialization.lock().unwrap();
            let mut context = std::task::Context::from_waker(futures_util::task::noop_waker_ref());
            assert!(install.as_mut().poll(&mut context).is_pending());
            let launch = tauri::async_runtime::spawn_blocking(move || {
                library_at_generation(&launch_state, 7)
            });
            *initialization = Ok(replacement);
            state
                .generation
                .store(8, std::sync::atomic::Ordering::Release);
            launch
        };
        let error = launch.await.unwrap().unwrap_err();
        assert_eq!(error.code, portcove_core::ErrorCode::Conflict);
        let error = install.await.unwrap_err();
        assert_eq!(error.code, portcove_core::ErrorCode::Conflict);
        assert!(!entered.load(std::sync::atomic::Ordering::Acquire));
        let current_root =
            blocking_async_service_at_generation(state.clone(), 8, |service| async move {
                Ok(service.library().root().to_path_buf())
            })
            .await
            .unwrap();
        assert_eq!(current_root, replacement_root);
        assert_eq!(
            library_at_generation(&state, 8).unwrap().root(),
            replacement_root
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn game_file_refresh_awaits_worker_and_rejects_changed_library_generation() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("query-library");
        let initialized = initialize_desktop_at(Some(root)).unwrap();
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(initialized))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        let request = portcove_core::GameFileQueryRefreshRequest {
            routes: vec![portcove_core::GameFileRouteRequest {
                port_id: "shipwright".into(),
                platform: portcove_core::Platform::WindowsX86_64,
                channel: ReleaseChannel::Stable,
                route: portcove_core::GameFileRouteKind::ManagedInstall,
            }],
            limits: portcove_core::RegisteredSourceInspectionLimits {
                max_file_bytes: 1024,
                max_hash_bytes: 1024,
                max_elapsed_ms: 30_000,
            },
            maximum_age_seconds: 300,
        };
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, held) = std::sync::mpsc::channel();
        let mut entered = Some(entered);
        let worker = tokio::spawn(refresh_game_file_query_at_generation(
            state.clone(),
            request,
            1,
            move |event| {
                if matches!(event.event, portcove_core::OperationEventKind::Started) {
                    entered.take().unwrap().send(()).unwrap();
                    held.recv_timeout(Duration::from_secs(10)).unwrap();
                }
            },
        ));
        tokio::time::timeout(Duration::from_secs(10), ready)
            .await
            .unwrap()
            .unwrap();
        assert!(!worker.is_finished());
        state
            .generation
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        release.send(()).unwrap();
        let error = worker.await.unwrap().unwrap_err();
        assert_eq!(error.code, portcove_core::ErrorCode::Conflict);
        assert!(error.message.contains("open library changed"));
    }

    #[test]
    fn workspace_change_observer_detects_external_commits_and_resets_with_library_generation() {
        let temporary = tempfile::tempdir().unwrap();
        let first_root = temporary.path().join("first-library");
        let first = initialize_desktop_at(Some(first_root.clone())).unwrap();
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(first))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };

        assert!(!workspace_changed_at_generation(&state, 1).unwrap());
        Library::open(&first_root)
            .unwrap()
            .ensure_settings("external-port", ReleaseChannel::Stable)
            .unwrap();
        assert!(workspace_changed_at_generation(&state, 1).unwrap());
        assert!(!workspace_changed_at_generation(&state, 1).unwrap());

        let second_root = temporary.path().join("second-library");
        let second = initialize_desktop_at(Some(second_root)).unwrap();
        *state.initialization.lock().unwrap() = Ok(second);
        state
            .generation
            .store(2, std::sync::atomic::Ordering::Release);

        let stale = workspace_changed_at_generation(&state, 1).unwrap_err();
        assert!(stale.message.contains("open library changed"));
        assert!(!workspace_changed_at_generation(&state, 2).unwrap());
    }

    #[test]
    fn workspace_read_does_not_recover_an_external_journal_but_discovery_does() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("library");
        let initialized = initialize_desktop_at(Some(root.clone())).unwrap();
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(initialized))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        let connection = rusqlite::Connection::open(root.join("portcove.sqlite3")).unwrap();
        connection
            .execute(
                "INSERT INTO lifecycle_operations(id,kind,port_id,phase,quarantine_path,created_at,updated_at)
                 VALUES('external-remove','remove','zelda64-recomp','preparing',?1,1,1)",
                [root.join("recovery").join("external-remove").to_str().unwrap()],
            )
            .unwrap();
        assert!(workspace_changed_at_generation(&state, 1).unwrap());
        workspace_snapshot_with_service(&service_at_generation(&state, 1).unwrap()).unwrap();
        let retained: i64 = connection
            .query_row(
                "SELECT count(*) FROM lifecycle_operations WHERE id='external-remove'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(retained, 1);
        discover_orphaned_operations_at_generation(&state, 1).unwrap();
        let retained: i64 = connection
            .query_row(
                "SELECT count(*) FROM lifecycle_operations WHERE id='external-remove'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(retained, 0);

        let next_root = temporary.path().join("next-library");
        let next = initialize_desktop_at(Some(next_root.clone())).unwrap();
        *state.initialization.lock().unwrap() = Ok(next);
        state
            .generation
            .store(2, std::sync::atomic::Ordering::Release);
        let next_connection =
            rusqlite::Connection::open(next_root.join("portcove.sqlite3")).unwrap();
        next_connection
            .execute(
                "INSERT INTO lifecycle_operations(id,kind,port_id,phase,quarantine_path,created_at,updated_at)
                 VALUES('next-remove','remove','zelda64-recomp','preparing',?1,1,1)",
                [next_root.join("recovery").join("next-remove").to_str().unwrap()],
            )
            .unwrap();
        assert!(discover_orphaned_operations_at_generation(&state, 1).is_err());
        let retained: i64 = next_connection
            .query_row(
                "SELECT count(*) FROM lifecycle_operations WHERE id='next-remove'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(retained, 1);
        discover_orphaned_operations_at_generation(&state, 2).unwrap();
        let retained: i64 = next_connection
            .query_row(
                "SELECT count(*) FROM lifecycle_operations WHERE id='next-remove'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(retained, 0);
    }

    #[test]
    fn launch_supervisor_receives_disc_tool_configuration_without_credentials() {
        let session = [
            ("PORTCOVE_PREFERENCES", "isolated-preferences.json"),
            ("PORTCOVE_CHDMAN", "chdman"),
            ("PORTCOVE_DOLPHIN_TOOL", "DolphinTool"),
            ("PORTCOVE_TEMP_DIR", "isolated-temp"),
            ("DOLPHIN_HOME", "custom-dolphin"),
            ("MAME_HOME", "custom-mame"),
            ("RETROBAT_ROOT", "custom-retrobat"),
        ];
        let environment = session
            .into_iter()
            .chain([
                ("GITHUB_TOKEN", "credential"),
                ("PORTCOVE_GITHUB_TOKEN", "credential"),
                ("PORTCOVE_APPLICATION_UPDATE_METADATA_URL", "unrelated"),
                ("SDL_DYNAMIC_API", "unrelated"),
            ])
            .map(|(key, value)| (key.into(), value.into()));
        let copied = launch_preparation_environment(environment)
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(copied.len(), session.len());
        for (key, value) in session {
            assert_eq!(
                copied.get(std::ffi::OsStr::new(key)),
                Some(&std::ffi::OsString::from(value)),
            );
        }
        let lowercase =
            launch_preparation_environment([("portcove_chdman".into(), "lowercase".into())])
                .collect::<Vec<_>>();
        if cfg!(windows) {
            assert_eq!(lowercase, [("portcove_chdman".into(), "lowercase".into())]);
        } else {
            assert!(lowercase.is_empty());
        }
    }

    #[test]
    fn launch_acceptance_can_arrive_after_the_former_five_minute_deadline() {
        let elapsed = std::cell::Cell::new(Duration::ZERO);

        let result = wait_for_launch_acceptance(
            || {
                Ok((elapsed.get() >= Duration::from_secs(301)).then(|| {
                    LaunchSupervisorResponse::success(LaunchResult {
                        process_id: None,
                        session_id: "durable-request".into(),
                    })
                }))
            },
            || Ok(None),
            || elapsed.set(elapsed.get() + LAUNCH_ACCEPTANCE_POLL_INTERVAL),
        )
        .unwrap();

        assert_eq!(result.session_id, "durable-request");
        assert!(elapsed.get() > Duration::from_secs(300));
    }

    #[test]
    fn stale_launch_progress_is_swept_but_nothing_else_or_anything_recent() {
        let temporary = tempfile::tempdir().unwrap();
        let directory = temporary.path();
        let old = directory.join("old.progress.json");
        let fresh = directory.join("fresh.progress.json");
        let request = directory.join("old.json");
        for path in [&old, &fresh, &request] {
            fs::write(path, b"{}").unwrap();
        }
        let later = std::time::SystemTime::now() + STALE_LAUNCH_PROGRESS + Duration::from_secs(60);
        // Only the file's age matters: "now" is moved forward, the files stay as written.
        sweep_stale_launch_progress(directory, later);
        assert!(!old.exists() && !fresh.exists());
        assert!(
            request.exists(),
            "a request or response file is never a progress file"
        );

        fs::write(&fresh, b"{}").unwrap();
        sweep_stale_launch_progress(directory, std::time::SystemTime::now());
        assert!(fresh.exists(), "a file still being written is kept");
        sweep_stale_launch_progress(&directory.join("missing"), std::time::SystemTime::now());
    }

    #[test]
    fn an_unchanged_launch_progress_file_has_the_same_stamp() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("a.progress.json");
        assert!(launch_progress_stamp(&path).is_none());
        fs::write(&path, b"{}").unwrap();
        let first = launch_progress_stamp(&path).unwrap();
        assert_eq!(launch_progress_stamp(&path), Some(first));
        fs::write(&path, b"{ }").unwrap();
        assert_ne!(launch_progress_stamp(&path), Some(first));
    }

    #[test]
    fn concurrent_launch_observation_is_linear_and_coalesces_completion() {
        let mut pending = (0_u32..16).collect::<Vec<_>>();
        let queries = std::cell::Cell::new(0_u32);

        let completed = retain_launch_observations(&mut pending, |request| {
            queries.set(queries.get() + 1);
            match request % 4 {
                0 => LaunchObservationState::Complete,
                1 => LaunchObservationState::Retry,
                _ => LaunchObservationState::Active,
            }
        });

        assert!(completed);
        assert_eq!(queries.get(), 16);
        assert_eq!(pending.len(), 12);
    }

    #[test]
    fn launch_preparation_progress_is_relayed_once_per_newer_event_and_tolerates_bad_files() {
        let temporary = tempfile::tempdir().unwrap();
        let request_path = temporary.path().join("launch-requests").join("abc.json");
        let progress = progress_path_for(&request_path);
        assert_eq!(progress, launch_progress_path(temporary.path(), "abc"));
        assert!(progress.ends_with("abc.progress.json"));

        // Missing, malformed and oversized files are simply "nothing new".
        assert!(read_launch_progress(&progress, None).is_none());
        fs::create_dir_all(progress.parent().unwrap()).unwrap();
        fs::write(&progress, b"not json").unwrap();
        assert!(read_launch_progress(&progress, None).is_none());
        fs::write(&progress, vec![b' '; 20 * 1024]).unwrap();
        assert!(read_launch_progress(&progress, None).is_none());

        let operation = OperationCoordinator::new("launch", None);
        let first = operation.progress_with_unit(
            "disc.plan",
            portcove_core::ProgressUnit::Indeterminate,
            0,
            None,
        );
        let second = operation.progress_with_unit(
            "disc.extract",
            portcove_core::ProgressUnit::Bytes,
            5,
            Some(10),
        );
        assert!(publish_json(&progress, &first).is_ok());
        let seen = read_launch_progress(&progress, None).expect("the first event is new");
        assert_eq!(seen.sequence, first.sequence);
        // The same event is never relayed twice.
        assert!(read_launch_progress(&progress, Some(seen.sequence)).is_none());
        assert!(publish_json(&progress, &second).is_ok());
        let next = read_launch_progress(&progress, Some(seen.sequence)).expect("a newer event");
        assert_eq!(next.sequence, second.sequence);
    }

    #[test]
    fn external_links_are_limited_to_reviewed_https_destinations() {
        let temporary = tempfile::tempdir().unwrap();
        let service =
            PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
        let catalog = service.catalog();
        for url in [
            "https://github.com/boburning/portcove",
            "https://github.com/login/device",
            "https://github.com/boburning/portcove/blob/main/docs/UPGRADING.md#upgrade-portcove",
            &catalog.document().ports[0].project_url,
            "https://www.igdb.com/games/ship-of-harkinian",
        ] {
            validate_external_url(&service, url).unwrap();
        }
        for url in [
            "file:///C:/Windows",
            "javascript:alert(1)",
            "https://example.com",
            "https://github.com/login/device?redirect=elsewhere",
            "https://github.com/boburning/portcove.evil",
            "https://github.com/boburning/portcove/blob/main/docs/UPGRADING.md?redirect=elsewhere#upgrade-portcove",
            "https://www.igdb.com/games/ship-of-harkinian?redirect=elsewhere",
            "https://www.igdb.com/games/unmapped-game",
        ] {
            assert!(validate_external_url(&service, url).is_err(), "{url}");
        }
    }

    #[test]
    fn canonical_repository_update_handoff_uses_reviewed_catalog_identity() {
        let temporary = tempfile::tempdir().unwrap();
        let service =
            PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
        for repository in ["Ghostship", "Starship"] {
            let url = format!("https://github.com/HarbourMasters/{repository}/releases");
            validate_external_url(&service, &url).unwrap();
            for unrelated in [
                format!("{url}?redirect=elsewhere"),
                format!("{url}/download/unreviewed/game.exe"),
                format!("https://github.com/ForeignOwner/{repository}/releases"),
            ] {
                assert!(
                    validate_external_url(&service, &unrelated).is_err(),
                    "{unrelated}"
                );
            }
        }
    }

    #[test]
    fn listing_only_resource_handoff_uses_exact_accepted_urls() {
        let temporary = tempfile::tempdir().unwrap();
        let service =
            PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
        let listing = service
            .catalog()
            .listings()
            .iter()
            .find(|listing| service.catalog().port(&listing.id).is_err())
            .unwrap();
        validate_external_url(&service, &listing.project_url).unwrap();
        for url in [&listing.release_url, &listing.setup_url]
            .into_iter()
            .flatten()
        {
            validate_external_url(&service, url).unwrap();
        }
        for unreviewed_url in [
            format!("{}?redirect=elsewhere", listing.project_url),
            format!("{}/unreviewed", listing.project_url),
        ] {
            assert!(validate_external_url(&service, &unreviewed_url).is_err());
        }
        assert!(
            validate_external_url(&service, "https://user:password@github.com/login/device")
                .is_err()
        );
    }

    #[test]
    fn source_evidence_navigation_accepts_only_an_active_catalog_id() {
        let catalog = portcove_core::Catalog::embedded().unwrap();
        let evidence = &catalog.source_catalog().unwrap().evidence[0];
        assert_eq!(
            resolve_source_evidence_url(&catalog, &evidence.id).unwrap(),
            evidence.immutable_url
        );
        for renderer_input in [
            evidence.immutable_url.as_str(),
            evidence
                .live_url
                .as_deref()
                .unwrap_or("https://example.invalid/live"),
            "https://attacker.invalid/reviewed-looking-link",
            "file:///C:/Windows",
            "stale-evidence-id",
        ] {
            assert!(
                resolve_source_evidence_url(&catalog, renderer_input).is_err(),
                "renderer input unexpectedly resolved: {renderer_input}"
            );
        }
    }

    #[test]
    fn desktop_source_inspection_is_the_exact_core_result() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let selected = temporary.path().join("source.z64");
        std::fs::write(&selected, b"\x80\x37\x12\x40adapter parity source\0\0\0").unwrap();
        let service = PortcoveService::new(library).unwrap();
        service.register_source("star-fox-64", &selected).unwrap();

        let core = service.inspect_registered_source("star-fox-64").unwrap();
        let desktop = inspect_source_with_service(&service, "star-fox-64").unwrap();
        assert_eq!(
            serde_json::to_value(desktop).unwrap(),
            serde_json::to_value(core).unwrap()
        );
    }

    #[test]
    fn desktop_statuses_are_the_exact_core_results() {
        let temporary = tempfile::tempdir().unwrap();
        let library_root = temporary.path().join("library");
        let library = Library::open(&library_root).unwrap();
        let service = PortcoveService::new(library).unwrap();

        let core = service.statuses().unwrap();
        let desktop = statuses_with_service(&service).unwrap();
        let qualification = adapter_conformance_statuses(&library_root).unwrap();

        assert_eq!(
            serde_json::to_value(&desktop).unwrap(),
            serde_json::to_value(&core).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&qualification).unwrap(),
            serde_json::to_value(&core).unwrap()
        );
    }

    #[test]
    fn desktop_workspace_snapshot_is_the_exact_core_result() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let service = PortcoveService::new(library).unwrap();

        let core = service.workspace_snapshot(50).unwrap();
        let desktop = workspace_snapshot_with_service(&service).unwrap();

        assert_eq!(
            serde_json::to_value(desktop).unwrap(),
            serde_json::to_value(core).unwrap()
        );
    }

    #[test]
    fn known_catalog_digest_omits_only_the_unchanged_documents() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let service = PortcoveService::new(library).unwrap();

        let full =
            omit_known_catalog(workspace_snapshot_with_service(&service).unwrap(), None).unwrap();
        let digest = full.catalog_digest.clone().unwrap();
        assert!(!full.catalog_unchanged);
        assert!(full.catalog.is_some());

        let stale = omit_known_catalog(
            workspace_snapshot_with_service(&service).unwrap(),
            Some("0000"),
        )
        .unwrap();
        assert!(!stale.catalog_unchanged);
        assert_eq!(stale.catalog_digest.as_deref(), Some(digest.as_str()));
        assert!(stale.catalog.is_some());

        let known = omit_known_catalog(
            workspace_snapshot_with_service(&service).unwrap(),
            Some(&digest),
        )
        .unwrap();
        assert!(known.catalog_unchanged);
        assert!(known.catalog.is_none() && known.listing_catalog.is_none());
        assert_eq!(known.catalog_digest.as_deref(), Some(digest.as_str()));
        let full_value = serde_json::to_value(&full).unwrap();
        let known_value = serde_json::to_value(&known).unwrap();
        assert_eq!(full_value["statuses"], known_value["statuses"]);
        assert_eq!(full_value["sources"], known_value["sources"]);
        assert!(known_value.get("catalog").is_none());
        assert_eq!(known_value["catalog_unchanged"], true);
    }

    #[test]
    fn support_report_folder_is_not_opened_when_the_directory_is_unavailable() {
        let temporary = tempfile::tempdir().unwrap();
        let missing = temporary.path().join("diagnostics");
        let file = temporary.path().join("not-a-directory");
        fs::write(&file, b"file").unwrap();

        for path in [&missing, &file] {
            let error = open_support_report_directory(path).unwrap_err();
            assert!(
                error
                    .message
                    .contains("support report folder is not available"),
                "{}",
                error.message
            );
        }
    }

    #[test]
    fn desktop_source_intake_is_the_exact_read_only_core_result() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let selected = temporary.path().join("source.z64");
        fs::write(
            &selected,
            b"\x80\x37\x12\x40desktop read-only intake source\0",
        )
        .unwrap();
        let before = fs::read(&selected).unwrap();
        let service = PortcoveService::new(library.clone()).unwrap();
        let paths = vec![selected.clone()];

        let core_before = Library::now();
        let mut core = service
            .inspect_source_intake("star-fox-64", &paths)
            .unwrap();
        let core_after = Library::now();
        let desktop_before = Library::now();
        let mut desktop =
            inspect_source_intake_with_service(&service, "star-fox-64", &paths).unwrap();
        let desktop_after = Library::now();
        let core_updated_at = core
            .report
            .as_mut()
            .and_then(|report| report.inspection.as_mut())
            .and_then(|inspection| inspection.record.as_mut())
            .map(|record| std::mem::replace(&mut record.updated_at, 0))
            .unwrap();
        let desktop_updated_at = desktop
            .report
            .as_mut()
            .and_then(|report| report.inspection.as_mut())
            .and_then(|inspection| inspection.record.as_mut())
            .map(|record| std::mem::replace(&mut record.updated_at, 0))
            .unwrap();
        assert!((core_before..=core_after).contains(&core_updated_at));
        assert!((desktop_before..=desktop_after).contains(&desktop_updated_at));
        assert_eq!(
            serde_json::to_value(desktop).unwrap(),
            serde_json::to_value(core).unwrap()
        );
        assert!(library.sources().unwrap().is_empty());
        assert_eq!(fs::read(selected).unwrap(), before);
    }

    #[test]
    fn desktop_source_inbox_adapters_preserve_core_results_and_activity_ids() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let service = PortcoveService::new(library.clone()).unwrap();
        let profile = "opengoal-jak1-disc";

        let mut scan_events = Vec::new();
        let scan = scan_source_inbox_for(
            &service,
            profile,
            &SourceDiscoveryLimits::default(),
            |event| scan_events.push(event),
        )
        .unwrap();
        assert_eq!(scan_events[0].operation_id, scan.operation_id);
        assert_eq!(
            library
                .activities(10)
                .unwrap()
                .into_iter()
                .find(|activity| activity.id == scan.operation_id)
                .unwrap()
                .operation,
            portcove_core::ActivityOperation::DiscoverSources
        );

        let source = temporary.path().join("selected.iso");
        fs::write(&source, b"desktop adapter source import").unwrap();
        let core_plan = service
            .plan_source_import(profile, &source, SourceImportMode::Copy)
            .unwrap();
        let desktop_plan =
            plan_source_import_for(&service, profile, &source, SourceImportMode::Copy).unwrap();
        let mut desktop_plan_json = serde_json::to_value(&desktop_plan).unwrap();
        let mut core_plan_json = serde_json::to_value(&core_plan).unwrap();
        desktop_plan_json["source"]["updated_at"] = serde_json::Value::Null;
        core_plan_json["source"]["updated_at"] = serde_json::Value::Null;
        assert_eq!(desktop_plan_json, core_plan_json);
        let mut import_events = Vec::new();
        let imported = import_source_for(
            &service,
            profile,
            &source,
            SourceImportMode::Copy,
            &desktop_plan.plan_sha256,
            false,
            |event| import_events.push(event),
        )
        .unwrap();
        assert_eq!(import_events[0].operation_id, imported.import_id);
        assert_eq!(
            library.source(profile).unwrap().unwrap().path,
            imported.registered.path
        );

        let move_source = temporary.path().join("move.iso");
        fs::write(&move_source, b"desktop unauthorized move").unwrap();
        let move_plan = service
            .plan_source_import(profile, &move_source, SourceImportMode::Move)
            .unwrap();
        let error = import_source_for(
            &service,
            profile,
            &move_source,
            SourceImportMode::Move,
            &move_plan.plan_sha256,
            false,
            |_| {},
        )
        .unwrap_err();
        assert_eq!(error.code, portcove_core::ErrorCode::Conflict);
        assert!(move_source.exists());
    }

    #[test]
    fn disc_tool_navigation_uses_only_fixed_registry_ids() {
        assert_eq!(
            host_tool_official_url("chdman").unwrap(),
            "https://www.mamedev.org/release.html"
        );
        assert_eq!(
            host_tool_official_url("dolphin_tool").unwrap(),
            "https://dolphin-emu.org/download/"
        );
        for supplied in [
            "https://example.com",
            "chdman?redirect=https://example.com",
            "unknown",
        ] {
            assert!(host_tool_official_url(supplied).is_err());
        }
    }

    #[test]
    fn disc_tool_controls_are_library_free_and_unknown_ids_do_not_mutate_preferences() {
        let temporary = tempfile::tempdir().unwrap();
        let preference_path = temporary.path().join("preferences.json");
        let preferences = HostPreferenceStore::new(preference_path.clone()).unwrap();

        let tools = host_tools_for(&preferences).unwrap();
        assert_eq!(tools.len(), 2);
        assert!(tools.iter().any(|tool| tool.id == "chdman"));
        assert!(tools.iter().any(|tool| tool.id == "dolphin_tool"));
        assert!(!preference_path.exists());

        let error = clear_host_tool_for(&preferences, "https://example.com").unwrap_err();
        assert_eq!(error.code, portcove_core::ErrorCode::Usage);
        assert!(!preference_path.exists());

        let source = temporary.path().join("host_tool_probe.rs");
        fs::write(
            &source,
            include_str!("../../../../crates/portcove-core/src/testdata/host_tool_probe.rs.txt"),
        )
        .unwrap();
        let executable = temporary.path().join(if cfg!(windows) {
            "chdman-fixture.exe"
        } else {
            "chdman-fixture"
        });
        let mut rustc =
            ChildProcessPolicy::native_command(ChildProcessClass::ManagedBuilder, "rustc").unwrap();
        let compiled = rustc
            .arg("--edition=2024")
            .arg(&source)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "fixture compilation failed: {}",
            String::from_utf8_lossy(&compiled.stderr)
        );

        let configured = set_host_tool_path_for(&preferences, "chdman", &executable).unwrap();
        assert_eq!(configured.state, portcove_core::HostToolProbeState::Success);
        assert!(configured.persisted);

        let restarted = HostPreferenceStore::new(preference_path).unwrap();
        let status = host_tools_for(&restarted)
            .unwrap()
            .into_iter()
            .find(|tool| tool.id == "chdman")
            .unwrap();
        assert_eq!(status.source, Some(portcove_core::HostToolSource::Saved));
        let checked = recheck_host_tool_for(&restarted, "chdman").unwrap();
        assert_eq!(checked.state, portcove_core::HostToolProbeState::Success);
        assert!(checked.clear_action_available);

        fs::write(&executable, b"changed after selection").unwrap();
        let changed = recheck_host_tool_for(&restarted, "chdman").unwrap();
        assert_eq!(changed.state, portcove_core::HostToolProbeState::Invalid);
        assert!(changed.clear_action_available);
        assert_eq!(
            restarted.host_tool_path("chdman").unwrap(),
            Some(executable)
        );

        let cleared = clear_host_tool_for(&restarted, "chdman").unwrap();
        assert_ne!(cleared.source, Some(portcove_core::HostToolSource::Saved));
    }

    fn pending_state(preferences: std::path::PathBuf) -> DesktopState {
        DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Err(startup_pending()))),
            preferences: HostPreferenceStore::new(preferences).map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        }
    }

    #[test]
    fn bootstrap_status_waits_for_background_initialization() {
        let temporary = tempfile::tempdir().unwrap();
        let state = pending_state(temporary.path().join("preferences.json"));
        assert!(service(&state).is_err());
        assert!(require_no_library_handoff(&state.initialization.lock().unwrap()).is_err());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let worker_state = state.clone();
        let library = temporary.path().join("library");
        let status = runtime.block_on(async {
            let waiting = tokio::spawn({
                let state = state.clone();
                async move { settled_bootstrap_status(&state).await }
            });
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(
                !waiting.is_finished(),
                "status answered before startup settled"
            );
            let preparing_state = worker_state.clone();
            std::thread::spawn(move || {
                initialize_desktop_in_background(
                    &worker_state.initialization,
                    worker_state.preferences.clone(),
                    Some(library),
                    |initialization| {
                        // Post-initialization work runs before publication.
                        assert!(initialization.is_ok());
                        assert!(is_startup_pending(
                            &preparing_state.initialization.lock().unwrap()
                        ));
                        assert!(service(&preparing_state).is_err());
                        Ok(())
                    },
                )
                .unwrap();
            })
            .join()
            .unwrap();
            tokio::time::timeout(Duration::from_secs(30), waiting)
                .await
                .expect("status settles after initialization")
                .unwrap()
        });
        assert!(status.ready, "{:?}", status.error);
        assert!(status.library_root.is_some());
        assert!(service(&state).is_ok());
    }

    #[test]
    fn background_initialization_does_not_replace_a_settled_selection() {
        let temporary = tempfile::tempdir().unwrap();
        let state = pending_state(temporary.path().join("preferences.json"));
        let chosen = initialize_desktop_at(Some(temporary.path().join("chosen"))).unwrap();
        let chosen_root = chosen.library.root().to_path_buf();
        *state.initialization.lock().unwrap() = Ok(chosen);
        initialize_desktop_in_background(
            &state.initialization,
            state.preferences.clone(),
            Some(temporary.path().join("startup")),
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(bootstrap_status(&state).library_root, Some(chosen_root));
    }

    #[test]
    fn a_panicking_startup_worker_still_settles_bootstrap() {
        let temporary = tempfile::tempdir().unwrap();
        let state = pending_state(temporary.path().join("preferences.json"));
        let worker_state = state.clone();
        let library = temporary.path().join("library");
        let panicked = std::thread::spawn(move || {
            initialize_desktop_in_background(
                &worker_state.initialization,
                worker_state.preferences.clone(),
                Some(library),
                |_| panic!("simulated startup panic"),
            )
            .is_ok()
        })
        .join();
        assert!(panicked.is_err());
        let status = bootstrap_status(&state);
        assert!(!status.ready);
        assert!(!is_startup_pending(&state.initialization.lock().unwrap()));
        assert_eq!(
            status.error.unwrap().message,
            "Portcove could not finish opening the library"
        );
    }

    #[test]
    fn invalid_library_initialization_becomes_a_recoverable_desktop_state() {
        let temporary = tempfile::tempdir().unwrap();
        let blocked = temporary.path().join("not-a-directory");
        fs::write(&blocked, b"file blocks the configured library directory").unwrap();
        let error = match initialize_desktop_at(Some(blocked.clone())) {
            Ok(_) => panic!("a file cannot be opened as a Portcove library"),
            Err(error) => error,
        };
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Err(error.clone()))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };

        let status = bootstrap_status(&state);

        assert!(!status.ready);
        assert_eq!(status.error.unwrap().message, error.message);
        assert!(status.library_root.is_none());
        assert!(service(&state).is_err());
        let exported =
            support_bundle_for_state(&state, &temporary.path().join("diagnostics"), None).unwrap();
        assert!(!exported.manifest.library_available);
        assert!(exported.path.is_file());
        assert_eq!(bootstrap_status(&state).error, Some(error));
        assert_eq!(
            fs::read(blocked).unwrap(),
            b"file blocks the configured library directory"
        );
    }

    #[cfg(unix)]
    #[test]
    fn support_export_does_not_construct_service_or_recreate_a_missing_database() {
        let temporary = tempfile::tempdir().unwrap();
        let ready = initialize_desktop_at(Some(temporary.path().join("library"))).unwrap();
        let database = ready.library.root().join("portcove.sqlite3");
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(ready))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        fs::remove_file(&database).unwrap();
        let destination = temporary.path().join("diagnostics");
        let refused = support_bundle_for_state(&state, &destination, Some(0)).unwrap_err();
        assert_eq!(refused, require_library_generation(1, 0).unwrap_err());
        assert!(!destination.exists());
        let exported = support_bundle_for_state(&state, &destination, Some(1)).unwrap();
        assert!(!database.exists());
        assert!(exported.path.is_file());
        assert!(exported.manifest.sections.iter().any(|section| {
            section.kind == portcove_core::SupportBundleSectionKind::Activities
                && section.status == portcove_core::SupportBundleSectionStatus::Omitted
        }));
        assert_eq!(state_generation(&state), 1);
    }

    #[test]
    fn support_export_keeps_activity_reads_when_catalog_service_construction_fails() {
        let temporary = tempfile::tempdir().unwrap();
        let ready = initialize_desktop_at(Some(temporary.path().join("library"))).unwrap();
        let database = ready.library.root().join("portcove.sqlite3");
        let connection = rusqlite::Connection::open(&database).unwrap();
        connection.execute("DROP TABLE catalog_state", []).unwrap();
        drop(connection);
        let state = DesktopState {
            initialization: std::sync::Arc::new(std::sync::Mutex::new(Ok(ready))),
            preferences: HostPreferenceStore::new(temporary.path().join("preferences.json"))
                .map_err(DesktopError::from),
            generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
            launch_observer: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        assert!(service(&state).is_err());
        let exported =
            support_bundle_for_state(&state, &temporary.path().join("diagnostics"), Some(1))
                .unwrap();
        assert!(exported.manifest.sections.iter().any(|section| {
            section.kind == portcove_core::SupportBundleSectionKind::Activities
                && section.entry.as_deref() == Some("activities.json")
        }));
        let connection = rusqlite::Connection::open(database).unwrap();
        let count: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='catalog_state'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn blocking_worker_keeps_the_ipc_runtime_responsive() {
        let (started, observed_start) = tokio::sync::oneshot::channel();
        let worker = tokio::spawn(blocking_worker(move || {
            let _ = started.send(());
            thread::sleep(Duration::from_millis(75));
            Ok(7_u8)
        }));
        observed_start.await.unwrap();
        assert!(BLOCKING_WORKERS.lock().unwrap().active >= 1);

        tokio::time::timeout(
            Duration::from_millis(30),
            tokio::time::sleep(Duration::from_millis(5)),
        )
        .await
        .expect("a blocking filesystem phase must not occupy the IPC runtime");
        assert!(!worker.is_finished());
        assert_eq!(worker.await.unwrap().unwrap(), 7);
    }

    #[test]
    fn restart_gate_refuses_active_and_new_blocking_workers() {
        let mut state = BlockingWorkerState::default();
        state.begin_worker().unwrap();
        assert!(state.begin_restart().is_err());
        state.finish_worker();
        state.begin_restart().unwrap();
        assert!(state.begin_worker().is_err());
        assert!(state.begin_restart().is_err());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn cancelling_an_ipc_waiter_does_not_interrupt_inflight_worker_mutation() {
        let (started, observed_start) = tokio::sync::oneshot::channel();
        let (finished, observed_finish) = std::sync::mpsc::channel();
        let waiter = tokio::spawn(blocking_worker(move || {
            let _ = started.send(());
            thread::sleep(Duration::from_millis(40));
            finished.send(()).unwrap();
            Ok(())
        }));
        observed_start.await.unwrap();

        waiter.abort();
        assert!(waiter.await.unwrap_err().is_cancelled());
        observed_finish
            .recv_timeout(Duration::from_secs(1))
            .expect("the lifecycle worker must finish after its IPC waiter is cancelled");
    }
}
