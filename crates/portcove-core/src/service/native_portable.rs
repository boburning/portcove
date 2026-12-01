//! Generic package ownership through the existing managed version lifecycle.
use super::*;

fn portable_data_change() -> PortcoveError {
    PortcoveError::conflict(
        "The new package changes how this installation stores or locates player data. Keep the current version and use upstream instructions until a supported data migration is available. Your installation and files have been preserved.",
    ).with_known_cause(crate::failure::KnownFailureCause::PortableDataContractChanged)
}

impl PortcoveService {
    /// Resolve only the registered managed copy's retained setup coordinates.
    /// Returning a directory grants no helper execution or external ownership.
    pub fn manual_setup_directory(&self, port_id: &str, install_id: &str) -> Result<PathBuf> {
        let _lock = self.library.try_lock_port(port_id, "open-manual-setup")?;
        let active = self.status(port_id)?.active.ok_or_else(|| {
            PortcoveError::conflict("The installation changed. Refresh before opening setup.")
        })?;
        if active.id != install_id {
            return Err(PortcoveError::conflict(
                "The installation changed. Refresh before opening setup.",
            ));
        }
        let port = self.installed_port(&active)?;
        if !crate::preparation::has_manual_marker(&port) {
            return Err(PortcoveError::usage(
                "This installation has no manual setup folder.",
            ));
        }
        self.managed_install_root(port_id, &active.path)?;
        let root = crate::runtime::working_root(&port, &active, Platform::current()?);
        crate::path::refuse_symlink_ancestors(&root)?;
        if !fs::symlink_metadata(&root)?.is_dir() {
            return Err(PortcoveError::verification(
                "The setup directory is unavailable.",
            ));
        }
        Ok(root)
    }

    /// A new artifact cannot silently reinterpret retained player-data locations.
    /// Ports needing data migration keep their current runtime until supported.
    pub(super) fn require_portable_transition(
        &self,
        from: &InstallRecord,
        to: &PortDefinition,
    ) -> Result<()> {
        self.require_shipwright_persistence_transition(from, to, None)?;
        self.require_portable_transition_to(from, to, None, None)
    }

    pub(super) fn require_portable_rollback_transition(
        &self,
        from: &InstallRecord,
        previous: &InstallRecord,
    ) -> Result<()> {
        if from.port_id != previous.port_id {
            return Err(PortcoveError::verification(
                "rollback target belongs to another port",
            ));
        }
        let to = self.installed_port(previous)?;
        self.require_shipwright_persistence_transition(from, &to, Some(previous))?;
        self.require_portable_transition_to(from, &to, Some(previous), None)
    }

    fn require_shipwright_persistence_transition(
        &self,
        from: &InstallRecord,
        to: &PortDefinition,
        target: Option<&InstallRecord>,
    ) -> Result<()> {
        let platform = Platform::current()?;
        if platform != Platform::WindowsX86_64 || from.port_id != "shipwright" {
            return Ok(());
        }
        use crate::installed_mutability::{
            declared_shipwright_persistence, shipwright_windows_cwd_persistence,
        };
        let retained = self.installed_port(from)?;
        if !declared_shipwright_persistence(&retained, platform)
            && !declared_shipwright_persistence(to, platform)
        {
            return Ok(());
        }
        let from_mirrored = shipwright_windows_cwd_persistence(&retained, from, platform);
        let to_mirrored = target.map_or_else(
            || declared_shipwright_persistence(to, platform),
            |install| shipwright_windows_cwd_persistence(to, install, platform),
        );
        if from_mirrored != to_mirrored {
            return Err(portable_data_change());
        }
        Ok(())
    }

    /// Omitting an incidental wrapper does not move any owned data. Normalize
    /// only data-free native runtimes whose explicit root is already the parent
    /// of the authenticated retained player; never search today's filesystem.
    fn equivalent_native_player_root(
        from: &InstallRecord,
        retained: &PortDefinition,
        to: &PortDefinition,
        retained_target: Option<&InstallRecord>,
    ) -> Result<bool> {
        if retained.runtime_subdirectory == to.runtime_subdirectory {
            return Ok(true);
        }
        for port in [retained, to] {
            if port.adapter != AdapterKind::NativePortable
                || port.launch_from_install_root
                || !port.persistent_paths.is_empty()
                || !port.persistent_file_patterns.is_empty()
                || port.source_profile.is_some()
                || port.bios_source_profile.is_some()
                || port.runtime_source_filename.is_some()
                || !port.runtime_source_set.is_empty()
                || port.user_data_environment.is_some()
                || port.windows_temp_directory.is_some()
                || port.mod_package_policy.is_some()
            {
                return Ok(false);
            }
        }
        let at_player_parent =
            |port: &PortDefinition, install: Option<&InstallRecord>| -> Result<bool> {
                let Some(root) = &port.runtime_subdirectory else {
                    return Ok(true);
                };
                let Some(install) = install else {
                    // A new explicit target has no authenticated resolved coordinate.
                    return Ok(false);
                };
                let identity = crate::install::retained_build_identity_for_install(install)?;
                Ok(identity.selected_executable.parent() == Some(Path::new(root)))
            };
        Ok(at_player_parent(retained, Some(from))? && at_player_parent(to, retained_target)?)
    }

    fn require_portable_transition_to(
        &self,
        from: &InstallRecord,
        to: &PortDefinition,
        retained_rollback: Option<&InstallRecord>,
        staged_target: Option<&InstallRecord>,
    ) -> Result<()> {
        let retained = self.effective_archive_data_port(from)?;
        let target = self.retained_archive_data_target(to, retained_rollback)?;
        let to = &target;
        let platform = Platform::current()?;
        let additive = additive_archive_data_transition(
            &retained,
            to,
            retained_rollback.is_some() || staged_target.is_some(),
        )?;
        if additive {
            self.require_additive_adoption(from, &retained, to)?;
        }
        if retained.adapter != AdapterKind::NativePortable
            && to.adapter != AdapterKind::NativePortable
            && !crate::persistence::ready_staged_archive(&retained)
            && !crate::persistence::ready_staged_archive(to)
            && !retained.n64_runtime_at_executable_parent
            && !to.n64_runtime_at_executable_parent
            && !crate::installed_mutability::declared_shipwright_persistence(&retained, platform)
            && !crate::installed_mutability::declared_shipwright_persistence(to, platform)
        {
            return Ok(());
        }
        if retained.adapter != to.adapter
            || retained.n64_runtime_at_executable_parent != to.n64_runtime_at_executable_parent
            || crate::persistence::ready_staged_archive(&retained)
                != crate::persistence::ready_staged_archive(to)
            || retained.mod_package_policy != to.mod_package_policy
            || (retained.archive_data_compatibility_v1 != to.archive_data_compatibility_v1
                && !additive)
            || !Self::equivalent_native_player_root(from, &retained, to, retained_rollback)?
            || retained.windows_temp_directory != to.windows_temp_directory
            || crate::native_portable_data::directory_name(&retained, platform)
                != crate::native_portable_data::directory_name(to, platform)
            || retained.launch_from_install_root != to.launch_from_install_root
            || crate::runtime::native_mac_bundle_tar_xz(&retained, platform)
                != crate::runtime::native_mac_bundle_tar_xz(to, platform)
            || retained.executable_hints.get(&platform) != to.executable_hints.get(&platform)
            || retained.launch_arguments != to.launch_arguments
            || retained.launch_environment != to.launch_environment
            || (platform == Platform::LinuxX86_64
                && retained.linux_packaged_library != to.linux_packaged_library)
            || retained.user_data_environment != to.user_data_environment
            || retained.source_profile != to.source_profile
            || retained.runtime_source_set != to.runtime_source_set
            || retained.runtime_source_filename != to.runtime_source_filename
            || retained.runtime_source_materialization != to.runtime_source_materialization
            || retained.runtime_source_hashes != to.runtime_source_hashes
            || retained.source_environment != to.source_environment
            || (retained.setup_marker != to.setup_marker
                && !(retained.setup_marker.is_none()
                    && crate::preparation::has_manual_marker(to)
                    && crate::preparation::validate_manual_marker(to).is_ok())
                && !(retained_rollback.is_some()
                    && crate::preparation::has_manual_marker(&retained)
                    && to.setup_marker.is_none()))
        {
            return Err(portable_data_change());
        }
        if retained.persistent_file_patterns != to.persistent_file_patterns {
            self.require_empty_pattern_transition(
                from,
                &retained,
                to,
                retained_rollback,
                staged_target,
            )?;
        }
        if crate::preparation::source::native(&retained) {
            let installer = Installer::new(self.library.clone())?;
            if installer.retained_preparation_mode(from)?
                == Some(crate::PreparationMode::SourceOnly)
            {
                // Registered originals cannot replace the source authority sealed
                // into this installation, including a same-profile edition change.
                crate::preparation::source::require_publication(&self.library, from, None)
                    .map_err(|_| portable_data_change())?;
                if let Some(previous) = retained_rollback {
                    if installer.retained_preparation_mode(previous)?
                        != Some(crate::PreparationMode::SourceOnly)
                    {
                        return Err(portable_data_change());
                    }
                    crate::preparation::source::require_publication(&self.library, previous, None)
                        .map_err(|_| portable_data_change())?;
                }
            }
        }
        if let Some(previous) = retained_rollback {
            self.require_direct_artifact_transition(
                from,
                to,
                &previous.artifact.sha256,
                Some(previous),
            )?;
        }
        // An additive data-policy successor carries its own structural proof;
        // its appended files are adopted, not required to be empty.
        if retained.persistent_paths != to.persistent_paths && !additive {
            if let Some(previous) = retained_rollback
                && to
                    .persistent_paths
                    .iter()
                    .all(|path| retained.persistent_paths.contains(path))
            {
                // The same empty-path proof protects a smaller retained scope in reverse.
                self.require_empty_persistence_expansion(previous, &retained, Some(from))?;
            } else {
                self.require_empty_persistence_expansion(from, to, retained_rollback)?;
            }
        }
        Ok(())
    }

    pub(super) fn require_portable_target_transition(
        &self,
        from: &InstallRecord,
        target: &InstallRecord,
    ) -> Result<()> {
        let to = self.effective_archive_data_port(target)?;
        self.require_shipwright_persistence_transition(from, &to, Some(target))?;
        self.require_portable_transition_to(from, &to, None, Some(target))?;
        self.require_direct_artifact_transition(from, &to, &target.artifact.sha256, Some(target))?;
        let retained = self.installed_port(from)?;
        if crate::preparation::source::native(&retained)
            && Installer::new(self.library.clone())?.retained_preparation_mode(from)?
                == Some(crate::PreparationMode::SourceOnly)
        {
            if Installer::new(self.library.clone())?.retained_preparation_mode(target)?
                != Some(crate::PreparationMode::SourceOnly)
            {
                return Err(portable_data_change());
            }
            crate::preparation::source::require_publication(&self.library, target, None)
                .map_err(|_| portable_data_change())?;
        }
        if crate::persistence::ready_staged_archive(&retained)
            && crate::persistence::ready_staged_archive(&to)
            && retained.persistent_paths != to.persistent_paths
            && !additive_archive_data_transition(
                &self.effective_archive_data_port(from)?,
                &to,
                true,
            )?
        {
            self.require_empty_persistence_expansion(from, &to, Some(target))?;
        }
        Ok(())
    }

    /// The active predecessor package must not ship or execute anything at a
    /// successor's appended paths, and its runtime and canonical copies of an
    /// appended file must not disagree. Read-only; a reverse switch is a no-op.
    fn require_additive_adoption(
        &self,
        from: &InstallRecord,
        retained: &PortDefinition,
        to: &PortDefinition,
    ) -> Result<()> {
        let Some(added) = crate::archive_data::added_paths(retained, to)? else {
            return Ok(());
        };
        let platform = Platform::current()?;
        let installed = self.installed_port(from)?;
        let original = InstallQualification::from_port(&installed, platform)?;
        let mut expanded = installed.clone();
        expanded.persistent_paths.extend(added.iter().cloned());
        if let Some(policy) = expanded.archive_data_compatibility_v1.as_mut() {
            policy.shared_paths.extend(added.iter().cloned());
        }
        let candidate = InstallQualification::from_port(&expanded, platform)?;
        if !Installer::new(self.library.clone())?
            .permits_additive_mutability(from, &original, &candidate)?
        {
            return Err(portable_data_change());
        }
        crate::archive_data::require_adoptable(
            retained,
            to,
            &self.persistence_root(retained, &from.path)?,
            &self.library.user_dir(&to.id),
            psx_mod_data::appended_baseline(from)?.as_ref(),
        )?;
        Ok(())
    }

    /// When rollback makes a predecessor copy active again, record its runtime
    /// copies of the successor's appended files, so a later forward switch can
    /// tell that copy's untouched stale files from changes made after rollback.
    pub(super) fn record_additive_rollback_baseline(
        &self,
        active: &InstallRecord,
        previous: &InstallRecord,
    ) -> Result<()> {
        if active.port_id != previous.port_id || active.id == previous.id {
            return Ok(());
        }
        let wider = self.persistence_contract_for_install(active)?.port;
        let narrower = self.persistence_contract_for_install(previous)?.port;
        if crate::archive_data::added_paths(&narrower, &wider)?.is_none() {
            return Ok(());
        }
        let digests = crate::archive_data::appended_digests(
            &narrower,
            &wider,
            &self.persistence_root(&narrower, &previous.path)?,
        )?;
        psx_mod_data::record_appended_baseline(previous, digests)
    }

    /// After a structural additive data-policy successor's ordinary restore,
    /// give its appended settings files their initial content from the active
    /// predecessor runtime. Only the successor copy is written; canonical data
    /// is never replaced and gains the files through later collection.
    pub(super) fn adopt_additive_archive_data(
        &self,
        active: &InstallRecord,
        target: &InstallRecord,
    ) -> Result<()> {
        if active.port_id != target.port_id || active.id == target.id {
            return Ok(());
        }
        let from = self.persistence_contract_for_install(active)?.port;
        let to = self.persistence_contract_for_install(target)?.port;
        if crate::archive_data::added_paths(&from, &to)?.is_none() {
            return Ok(());
        }
        self.require_portable_runtime_unchanged(active)?;
        self.require_additive_adoption(active, &from, &to)?;
        crate::archive_data::adopt_added_paths(
            &from,
            &to,
            &self.persistence_root(&from, &active.path)?,
            &self.library.user_dir(&to.id),
            &self.persistence_root(&to, &target.path)?,
            psx_mod_data::appended_baseline(active)?.as_ref(),
        )?;
        Ok(())
    }

    /// A widened pattern claims one additional filename. A version switch may
    /// cross that boundary only while the additional coordinates are empty.
    fn require_empty_pattern_transition(
        &self,
        from: &InstallRecord,
        retained: &PortDefinition,
        to: &PortDefinition,
        retained_rollback: Option<&InstallRecord>,
        staged_target: Option<&InstallRecord>,
    ) -> Result<()> {
        let (narrow, narrow_install, names) = match pattern_names_added(retained, to) {
            Some(names) => (retained, from, names),
            None => (
                to,
                retained_rollback.ok_or_else(portable_data_change)?,
                pattern_names_added(to, retained).ok_or_else(portable_data_change)?,
            ),
        };
        let platform = Platform::current()?;
        let original = InstallQualification::from_port(narrow, platform)?;
        let mut expanded = narrow.clone();
        expanded.persistent_paths.extend(names.iter().cloned());
        let expanded = InstallQualification::from_port(&expanded, platform)?;
        let installer = Installer::new(self.library.clone())?;
        if !installer.permits_additive_mutability(narrow_install, &original, &expanded)? {
            return Err(portable_data_change());
        }
        let mut roots = vec![
            self.persistence_root(retained, &from.path)?,
            self.library.user_dir(&from.port_id),
        ];
        if let Some(target) = retained_rollback.or(staged_target) {
            roots.push(self.persistence_root(to, &target.path)?);
        }
        for name in names {
            for root in &roots {
                crate::persistence::require_absent_path(root, &name)
                    .map_err(|_| portable_data_change().detail("path", name.as_str()))?;
            }
        }
        Ok(())
    }

    fn require_empty_persistence_expansion(
        &self,
        from: &InstallRecord,
        to: &PortDefinition,
        target: Option<&InstallRecord>,
    ) -> Result<()> {
        let installer = Installer::new(self.library.clone())?;
        let catalog = installer
            .retained_catalog(from)?
            .ok_or_else(portable_data_change)?;
        let retained = catalog.port(&from.port_id)?;
        if !crate::persistence::ready_staged_archive(retained)
            || !crate::persistence::ready_staged_archive(to)
            || !retained
                .persistent_paths
                .iter()
                .all(|path| to.persistent_paths.contains(path))
        {
            return Err(portable_data_change());
        }
        self.persistence_contract_for_install(from)?;
        // Inactive copies must also retain a usable, unexpanded restore contract.
        self.preflight_psx_mod_restores(&from.port_id, &self.library.user_dir(&from.port_id))?;
        let added = to
            .persistent_paths
            .iter()
            .filter(|path| !retained.persistent_paths.contains(path))
            .collect::<Vec<_>>();
        if added.is_empty() {
            return Err(portable_data_change());
        }
        for path in &added {
            let key = path.to_lowercase();
            for other in &to.persistent_paths {
                if *path == other {
                    continue;
                }
                let other = other.to_lowercase();
                if Path::new(&key).starts_with(&other) || Path::new(&other).starts_with(&key) {
                    return Err(portable_data_change().detail("path", path.as_str()));
                }
            }
        }
        let platform = Platform::current()?;
        let original = InstallQualification::from_port(retained, platform)?;
        let mut expanded = retained.clone();
        expanded.persistent_paths.clone_from(&to.persistent_paths);
        let candidate = InstallQualification::from_port(&expanded, platform)?;
        if !installer.permits_additive_mutability(from, &original, &candidate)? {
            return Err(portable_data_change());
        }
        let mut roots = vec![
            self.persistence_root(retained, &from.path)?,
            self.library.user_dir(&from.port_id),
        ];
        if let Some(target) = target {
            let target_catalog = installer
                .retained_catalog(target)?
                .ok_or_else(portable_data_change)?;
            let target_port = target_catalog.port(&target.port_id)?;
            if target.port_id != from.port_id || target_port.persistent_paths != to.persistent_paths
            {
                return Err(portable_data_change());
            }
            self.persistence_contract_for_install(target)?;
            roots.push(self.persistence_root(target_port, &target.path)?);
        }
        self.require_direct_empty_expansion(retained, to, &roots)?;
        for path in added {
            for root in &roots {
                crate::persistence::require_absent_path(root, path).map_err(|error| {
                    error.with_known_cause(
                        crate::failure::KnownFailureCause::PortableDataContractChanged,
                    )
                })?;
            }
        }
        Ok(())
    }

    /// Backups must not silently omit unclaimed output in an inactive copy.
    pub(super) fn require_generated_cache_outputs_unchanged(&self, port_id: &str) -> Result<()> {
        for install in self.library.all_installs()? {
            if install.port_id == port_id {
                self.require_generated_cache_install_unchanged(&install)?;
            }
        }
        Ok(())
    }

    pub(super) fn require_generated_cache_install_unchanged(
        &self,
        install: &InstallRecord,
    ) -> Result<()> {
        // An absent runtime has no output to omit. Ordinary canonical backups
        // remain available for historical records whose payload no longer exists.
        if matches!(fs::symlink_metadata(&install.path), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
        {
            return Ok(());
        }
        if self.installed_port(install)?.adapter == AdapterKind::GeneratedCache {
            self.require_portable_runtime_unchanged(install)?;
        }
        Ok(())
    }

    pub(super) fn require_portable_runtime_unchanged(&self, install: &InstallRecord) -> Result<()> {
        self.portable_runtime_unknown_files(install).map(|_| ())
    }

    /// The one hazard/harmless split for managed portable runtimes (#5359
    /// Tier 1). Changed or missing package files, unexpected programs, scripts
    /// or libraries, and links or other unsafe objects hold the operation.
    /// Other undeclared regular files are unknown player-side files: they stay
    /// where they are and are returned so backups can copy them. More than the
    /// unknown-file caps also holds, so nothing is silently left out.
    pub(super) fn portable_runtime_unknown_files(
        &self,
        install: &InstallRecord,
    ) -> Result<Vec<backups::UnknownRuntimeFile>> {
        let port = self.installed_port(install)?;
        if port.adapter != AdapterKind::NativePortable
            && port.adapter != AdapterKind::GeneratedCache
            && !crate::persistence::ready_staged_archive(&port)
            && !port.n64_runtime_at_executable_parent
        {
            return Ok(Vec::new());
        }
        if port.adapter == AdapterKind::GeneratedCache
            && Installer::new(self.library.clone())?
                .retained_catalog(install)?
                .is_none()
        {
            return Err(PortcoveError::verification(
                "Generated-cache maintenance requires its exact retained contract; preserve this runtime and all player data for review",
            ));
        }
        let qualification = self.installed_mutability_qualification(install)?;
        let (report, unknown) = Installer::new(self.library.clone())?
            .verify_managed_with_unknown(install, &qualification)?;
        if report.has_hazards() {
            return Err(PortcoveError::conflict(
                "Portable runtime files changed or unrecognized programs, scripts or libraries were added. Keep this version and move your additions to a backed-up location before updating, switching versions or removing it. Review the reported paths; Portcove will not overwrite or delete them.",
            ).detail("failures", serde_json::to_string(&report.failures)?)
                .with_known_cause(crate::failure::KnownFailureCause::PortableRuntimeModified {
                    directory: install.path.clone(),
                    failures: report.failures,
                }));
        }
        backups::measure_unknown_files(install, unknown)
    }
}

fn pattern_names_added(narrow: &PortDefinition, broad: &PortDefinition) -> Option<Vec<String>> {
    let old = &narrow.persistent_file_patterns;
    let new = &broad.persistent_file_patterns;
    if old.len() != new.len() {
        return None;
    }
    let mut names = Vec::new();
    for (old, new) in old.iter().zip(new) {
        if old.prefix != new.prefix
            || old.suffix != new.suffix
            || (old.allow_empty_middle && !new.allow_empty_middle)
        {
            return None;
        }
        if old.allow_empty_middle != new.allow_empty_middle {
            names.push(format!("{}{}", new.prefix, new.suffix));
        }
    }
    (!names.is_empty()).then_some(names)
}

/// A structural additive data-policy successor of the retained contract. A
/// retained target (rollback, or an existing copy) may also be its predecessor.
/// Every other execution, source and data coordinate keeps its own guard.
fn additive_archive_data_transition(
    retained: &PortDefinition,
    to: &PortDefinition,
    retained_target: bool,
) -> Result<bool> {
    Ok(crate::archive_data::added_paths(retained, to)?.is_some()
        || (retained_target && crate::archive_data::added_paths(to, retained)?.is_some()))
}

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
#[path = "native_tar_xz_tests.rs"]
mod native_tar_xz_tests;

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
#[path = "package_layout_tests.rs"]
mod package_layout_tests;

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
#[path = "native_openmohaa_tests.rs"]
mod native_openmohaa_tests;

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::Adapter;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::{
            Mutex,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Duration,
    };

    include!("native_portable_transition_tests.rs");
    include!("carry_retained_tests.rs");
    include!("carry_space_tests.rs");
    include!("carry_recovery_tests.rs");

    struct Provider(Mutex<ResolvedRelease>);
    #[async_trait::async_trait]
    impl ReleaseProvider for Provider {
        async fn resolve(
            &self,
            _port: &PortDefinition,
            channel: ReleaseChannel,
            _platform: Platform,
        ) -> Result<ResolvedRelease> {
            let mut release = self.0.lock().unwrap().clone();
            release.channel = channel;
            Ok(release)
        }
    }
    struct Server {
        origin: String,
        bytes: Arc<Mutex<Vec<u8>>>,
        stop: Arc<AtomicBool>,
        worker: Option<thread::JoinHandle<()>>,
    }
    impl Server {
        fn new() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let bytes = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let content = bytes.clone();
            let stopped = stop.clone();
            let worker = thread::spawn(move || {
                while !stopped.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            // Windows can inherit the polling listener's mode.
                            // Finish the bounded request before replying: an early
                            // response/close can reset a still-arriving request.
                            stream.set_nonblocking(false).unwrap();
                            stream
                                .set_write_timeout(Some(Duration::from_secs(5)))
                                .unwrap();
                            let mut request = [0_u8; 8192];
                            let deadline = std::time::Instant::now() + Duration::from_secs(5);
                            let mut used = 0;
                            loop {
                                let remaining = deadline
                                    .checked_duration_since(std::time::Instant::now())
                                    .expect("fixture request deadline");
                                stream.set_read_timeout(Some(remaining)).unwrap();
                                let read = stream.read(&mut request[used..]).unwrap();
                                assert!(read > 0, "fixture request ended before its headers");
                                used += read;
                                if request[..used].windows(4).any(|part| part == b"\r\n\r\n") {
                                    break;
                                }
                                assert!(used < request.len(), "fixture request exceeds bound");
                            }
                            let body = content.lock().unwrap().clone();
                            let header = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            stream.write_all(header.as_bytes()).unwrap();
                            stream.write_all(&body).unwrap();
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2))
                        }
                        Err(error) => panic!("{error}"),
                    }
                }
            });
            Self {
                origin,
                bytes,
                stop,
                worker: Some(worker),
            }
        }
        fn release(&self, version: &str, revision: u8) -> ResolvedRelease {
            self.release_in_folder(version, revision, "", "game.exe")
        }
        fn release_in_folder(
            &self,
            version: &str,
            revision: u8,
            folder: &str,
            program_name: &str,
        ) -> ResolvedRelease {
            self.release_with_files(version, revision, folder, program_name, &[])
        }
        // Real route contracts keep their generated reviewed baseline. The
        // transport fixtures supply inert files at those reviewed coordinates.
        fn release_with_reviewed_layout(
            &self,
            version: &str,
            revision: u8,
            program_name: &str,
        ) -> ResolvedRelease {
            let files: &[(&str, &[u8])] = match program_name {
                "MegaManX2SNESRecomp.exe" => &[
                    ("assets/fixture.dat", b"fixture"),
                    ("docs/fixture.txt", b"fixture"),
                    ("tools/fixture.txt", b"fixture"),
                    ("logging.ini", b"# fixture"),
                    (
                        "mods/preloaded/packages/megaman-x2.enhancement.widescreen/1.0.0/manifest.toml",
                        b"# fixture",
                    ),
                ],
                "SonicTheHedgehogRecomp.exe" => &[
                    ("assets/fixture.dat", b"fixture"),
                    ("docs/fixture.txt", b"fixture"),
                    ("tools/fixture.txt", b"fixture"),
                    ("build-info.json", b"{}"),
                ],
                "SuperMetroidSNESRecomp.exe" => &[
                    ("assets/fixture.dat", b"fixture"),
                    ("docs/fixture.txt", b"fixture"),
                    ("config.ini", b"# fixture"),
                    ("release-profile.json", b"{}"),
                    (
                        "mods/preloaded/packages/super-metroid.balance-fixes/1.0.0/manifest.toml",
                        b"# fixture",
                    ),
                    (
                        "mods/preloaded/packages/super-metroid.combat/1.0.0/manifest.toml",
                        b"# fixture",
                    ),
                    (
                        "mods/preloaded/packages/super-metroid.controls/1.0.0/manifest.toml",
                        b"# fixture",
                    ),
                    (
                        "mods/preloaded/packages/super-metroid.map-hud/1.0.0/manifest.toml",
                        b"# fixture",
                    ),
                    (
                        "mods/preloaded/packages/super-metroid.movement/1.0.0/manifest.toml",
                        b"# fixture",
                    ),
                    (
                        "mods/preloaded/packages/super-metroid.pacing/1.0.0/manifest.toml",
                        b"# fixture",
                    ),
                ],
                _ => &[],
            };
            self.release_with_files(version, revision, "", program_name, files)
        }

        fn release_with_files(
            &self,
            version: &str,
            revision: u8,
            folder: &str,
            program_name: &str,
            files: &[(&str, &[u8])],
        ) -> ResolvedRelease {
            self.release_with_payload(version, revision, folder, program_name, files, true)
        }
        fn release_with_payload(
            &self,
            version: &str,
            revision: u8,
            folder: &str,
            program_name: &str,
            files: &[(&str, &[u8])],
            include_fixture_texture: bool,
        ) -> ResolvedRelease {
            crate::test_fixture::assert_fixture_archive_prefix(program_name, folder);
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            zip.start_file(
                format!("{folder}{program_name}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            let mut program = vec![revision; 128];
            program[..2].copy_from_slice(b"MZ");
            zip.write_all(&program).unwrap();
            zip.start_file(
                format!("{folder}package.txt"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(&[revision]).unwrap();
            if include_fixture_texture && !folder.is_empty() {
                zip.start_file(
                    format!("{folder}data/textures/100.txm"),
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
                zip.write_all(&[revision]).unwrap();
            }
            for (path, bytes) in files {
                zip.start_file(
                    format!("{folder}{path}"),
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
                zip.write_all(bytes).unwrap();
            }
            let bytes = zip.finish().unwrap().into_inner();
            let sha256 = hex::encode(Sha256::digest(&bytes));
            *self.bytes.lock().unwrap() = bytes.clone();
            ResolvedRelease {
                version: version.into(),
                channel: ReleaseChannel::Stable,
                published_at: None,
                asset: crate::ReleaseAsset {
                    name: "game-windows-x64.zip".into(),
                    url: format!("{}/package.zip", self.origin),
                    size: bytes.len() as u64,
                    sha256,
                },
                uploader_continuity: None,
            }
        }
    }
    impl Server {
        fn release_with_nested_data(
            &self,
            version: &str,
            revision: u8,
            folder: &str,
        ) -> ResolvedRelease {
            let mut release = self.release_in_folder(version, revision, folder, "game.exe");
            let mut content = self.bytes.lock().unwrap();
            let mut zip =
                zip::ZipWriter::new_append(std::io::Cursor::new(content.clone())).unwrap();
            zip.start_file(
                format!("{folder}assets/package-data.bin"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(&[revision]).unwrap();
            *content = zip.finish().unwrap().into_inner();
            release.asset.size = content.len() as u64;
            release.asset.sha256 = hex::encode(Sha256::digest(&*content));
            release
        }
    }
    impl Drop for Server {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            self.worker.take().unwrap().join().unwrap();
        }
    }
    fn catalog() -> Catalog {
        Catalog::from_json(r#"{"schema_version":1,"source_profiles":[],"ports":[{"id":"portable-fixture","name":"Portable fixture","summary":"Generic upstream setup","project_url":"https://github.com/example/game","support_tier":"beta","channels":["stable","beta"],"platforms":["windows-x86-64"],"adapter":"native-portable","release":{"repository":"example/game","asset_hints":{"windows-x86-64":["windows","x64"]}},"executable_hints":{"windows-x86-64":["game.exe"]},"persistent_paths":["data","saves","mods","settings.ini"],"persistent_file_patterns":[{"prefix":"shot_","suffix":".png"},{"prefix":"vram_","suffix":".png"}]}]}"#).unwrap()
    }
    fn build_service(library: Library, provider: Arc<Provider>) -> PortcoveService {
        let mut service = PortcoveService::with_provider(library, provider).unwrap();
        service.catalog = catalog();
        service
    }

    fn native_temp_catalog() -> Catalog {
        let mut document = serde_json::to_value(catalog().authoritative_document()).unwrap();
        document["ports"][0]["windows_runtime_path_policy"] =
            serde_json::json!("relative-file-max-path");
        document["ports"][0]["windows_temp_directory"] = serde_json::json!("temp");
        document["ports"][0]["persistent_paths"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!("temp"));
        Catalog::from_json(&document.to_string()).unwrap()
    }

    #[tokio::test]
    async fn adoption_preserves_native_temp_interpretation_in_both_directions() {
        const ID: &str = "portable-fixture";
        for creating_has_temp in [false, true] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = PortcoveService::with_provider(library.clone(), provider).unwrap();
            let mut creating =
                serde_json::to_value(native_temp_catalog().authoritative_document()).unwrap();
            if !creating_has_temp {
                creating["ports"][0]["windows_temp_directory"] = serde_json::Value::Null;
            }
            let creating = Catalog::from_json(&creating.to_string()).unwrap();
            service.replace_catalog_for_test(creating.clone());
            let first = service
                .install(ID, None, None, None, true, |_| {})
                .await
                .unwrap();
            let external = temporary.path().join("external");
            fs::create_dir(&external).unwrap();
            fs::copy(first.path.join("game.exe"), external.join("game.exe")).unwrap();
            let original = fs::read(external.join("game.exe")).unwrap();
            let mut changed = serde_json::to_value(creating.authoritative_document()).unwrap();
            changed["ports"][0]["windows_temp_directory"] = if creating_has_temp {
                serde_json::Value::Null
            } else {
                serde_json::json!("temp")
            };
            service.replace_catalog_for_test(Catalog::from_json(&changed.to_string()).unwrap());
            let preview = service.preview_adoption(&external, Some(ID)).unwrap();
            let consent = service
                .authorize_adoption(&external, Some(ID), &preview.plan_sha256)
                .unwrap();
            assert!(service.adopt(&external, Some(ID), &consent.token).is_err());
            assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
            assert_eq!(fs::read(external.join("game.exe")).unwrap(), original);
            service.replace_catalog_for_test(creating);
            let preview = service.preview_adoption(&external, Some(ID)).unwrap();
            let consent = service
                .authorize_adoption(&external, Some(ID), &preview.plan_sha256)
                .unwrap();
            let adopted = service.adopt(&external, Some(ID), &consent.token).unwrap();
            assert_eq!(service.status(ID).unwrap().active.unwrap().id, adopted.id);
            assert_eq!(fs::read(external.join("game.exe")).unwrap(), original);
        }
    }

    #[tokio::test]
    async fn no_active_native5_activation_rechecks_canonical_data_after_staging() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = PortcoveService::with_provider(library.clone(), provider).unwrap();
        service.replace_catalog_for_test(native_temp_catalog());
        let staged = service
            .install(ID, None, None, None, false, |_| {})
            .await
            .unwrap();
        assert!(service.status(ID).unwrap().active.is_none());
        fs::create_dir_all(library.user_dir(ID).join("temp")).unwrap();
        fs::write(
            library.user_dir(ID).join("temp/witness.bin"),
            b"unproven legacy bytes",
        )
        .unwrap();
        assert!(service.activate_staged(ID).is_err());
        assert!(service.status(ID).unwrap().active.is_none());
        assert!(staged.path.is_dir());
        assert!(!staged.path.join("temp").exists());
        assert_eq!(
            fs::read(library.user_dir(ID).join("temp/witness.bin")).unwrap(),
            b"unproven legacy bytes"
        );
        assert!(
            service
                .install(ID, None, None, None, true, |_| {})
                .await
                .is_err()
        );
        let id = Uuid::new_v4().to_string();
        let mut journal = LifecycleOperation::new(&id, LifecycleOperationKind::Install, ID);
        journal.install = Some(staged.clone());
        journal.activate = true;
        journal.phase = LifecyclePhase::PayloadPublished;
        journal.paths.staging = Some(library.staging_dir().join(&id));
        journal.paths.final_path = Some(staged.path.clone());
        fs::create_dir_all(journal.paths.staging.as_ref().unwrap()).unwrap();
        let store = OperationStore::new(library.clone());
        store.put(&mut journal).unwrap();
        assert!(
            crate::recovery::recover_published_install(&service, &store, &mut journal).is_err()
        );
        assert!(store.get(&id).unwrap().is_some());
        assert!(service.status(ID).unwrap().active.is_none());
        drop(service);
        let mut reopened = PortcoveService::new(library.clone()).unwrap();
        reopened.replace_catalog_for_test(native_temp_catalog());
        assert!(
            crate::recovery::recover_published_install(&reopened, &store, &mut journal).is_err()
        );
        assert!(reopened.status(ID).unwrap().active.is_none());
        assert!(staged.path.is_dir());
        assert_eq!(
            fs::read(library.user_dir(ID).join("temp/witness.bin")).unwrap(),
            b"unproven legacy bytes"
        );
    }

    #[tokio::test]
    async fn removed_native4_data_cannot_be_reinterpreted_as_a_new_native5_temp_namespace() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let new = native_temp_catalog();
        let mut old = serde_json::to_value(new.authoritative_document()).unwrap();
        old["ports"][0]["windows_temp_directory"] = serde_json::Value::Null;
        service.replace_catalog_for_test(Catalog::from_json(&old.to_string()).unwrap());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        fs::create_dir(first.path.join("temp")).unwrap();
        fs::write(
            first.path.join("temp/witness.bin"),
            b"old data is not Windows TEMP",
        )
        .unwrap();
        let preview = service.preview_removal(ID).unwrap();
        let consent = service
            .authorize_removal(ID, &preview.preview_sha256)
            .unwrap();
        service.remove(ID, &consent.token).unwrap();
        assert!(service.status(ID).unwrap().active.is_none());
        service.replace_catalog_for_test(new);
        *provider.0.lock().unwrap() = server.release("v2", 2);
        assert!(
            service
                .install(ID, None, None, None, true, |_| {})
                .await
                .is_err()
        );
        assert!(service.status(ID).unwrap().active.is_none());
        assert_eq!(
            fs::read(library.user_dir(ID).join("temp/witness.bin")).unwrap(),
            b"old data is not Windows TEMP"
        );
    }

    #[tokio::test]
    async fn native5_temp_bytes_follow_owned_wrapper_update_backup_rollback_and_removal() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(
            server.release_in_folder("v1", 1, "Game-v1/", "game.exe"),
        )));
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let catalog = native_temp_catalog();
        service.replace_catalog_for_test(catalog.clone());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let port = catalog.port(ID).unwrap();
        let readonly = crate::adapter::standard(AdapterKind::NativePortable)
            .launch_spec(&library, port, Platform::WindowsX86_64, &first.path, None)
            .unwrap();
        assert!(!first.path.join("Game-v1/temp").exists());
        assert_eq!(readonly.environment["TEMP"], "temp");
        let prepared = service.prepare_launch(ID, None).unwrap();
        assert!(prepared.working_directory.join("temp").is_dir());
        fs::write(
            prepared.working_directory.join("temp/witness.bin"),
            b"owned temporary bytes",
        )
        .unwrap();
        let backup = service.create_backup(ID).unwrap();
        assert_eq!(
            fs::read(backup.path.join("data/temp/witness.bin")).unwrap(),
            b"owned temporary bytes"
        );
        *provider.0.lock().unwrap() = server.release_in_folder("v2", 2, "Game-v2/", "game.exe");
        service.update(ID, None, None, false, |_| {}).await.unwrap();
        let second = service.activate_staged(ID).unwrap();
        assert_eq!(
            fs::read(second.path.join("Game-v2/temp/witness.bin")).unwrap(),
            b"owned temporary bytes"
        );
        fs::write(
            second.path.join("Game-v2/temp/witness.bin"),
            b"newest temporary bytes",
        )
        .unwrap();
        let previous = service.rollback(ID).unwrap();
        assert_eq!(previous.id, first.id);
        assert_eq!(
            fs::read(previous.path.join("Game-v1/temp/witness.bin")).unwrap(),
            b"newest temporary bytes"
        );
        let preview = service
            .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                ID,
                &backup.id,
                crate::BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        service
            .restore_backup(ID, &backup.id, &consent.token)
            .unwrap();
        assert_eq!(
            fs::read(previous.path.join("Game-v1/temp/witness.bin")).unwrap(),
            b"owned temporary bytes"
        );
        let mut changed = serde_json::to_value(catalog.authoritative_document()).unwrap();
        changed["ports"][0]["windows_temp_directory"] = serde_json::json!("different-temp");
        *changed["ports"][0]["persistent_paths"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap() = serde_json::json!("different-temp");
        service.replace_catalog_for_test(Catalog::from_json(&changed.to_string()).unwrap());
        *provider.0.lock().unwrap() = server.release("v3", 3);
        assert!(service.update(ID, None, None, true, |_| {}).await.is_err());
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        assert_eq!(
            fs::read(previous.path.join("Game-v1/temp/witness.bin")).unwrap(),
            b"owned temporary bytes"
        );
        let preview = service.preview_removal(ID).unwrap();
        let consent = service
            .authorize_removal(ID, &preview.preview_sha256)
            .unwrap();
        service.remove(ID, &consent.token).unwrap();
        assert!(!first.path.exists());
        assert_eq!(
            fs::read(library.user_dir(ID).join("temp/witness.bin")).unwrap(),
            b"owned temporary bytes"
        );
        // With no active creating contract, preserved bytes alone cannot grant
        // the new installation authority to interpret this namespace as TEMP.
        service.replace_catalog_for_test(catalog);
        assert!(
            service
                .install(ID, None, None, None, true, |_| {})
                .await
                .is_err()
        );
        assert!(service.status(ID).unwrap().active.is_none());
        assert_eq!(
            fs::read(library.user_dir(ID).join("temp/witness.bin")).unwrap(),
            b"owned temporary bytes"
        );
    }

    #[tokio::test]
    async fn native5_rejects_publisher_temp_members_before_runtime_publication() {
        for member in ["temp/immutable.bin", "TEMP/immutable.bin", "temp"] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let release = server.release_with_files(
                "v1",
                1,
                "",
                "game.exe",
                &[(member, b"publisher file".as_slice())],
            );
            let provider = Arc::new(Provider(Mutex::new(release)));
            let mut service = PortcoveService::with_provider(library, provider).unwrap();
            service.replace_catalog_for_test(native_temp_catalog());
            assert!(
                service
                    .install("portable-fixture", None, None, None, true, |_| {})
                    .await
                    .is_err(),
                "{member}"
            );
            assert!(service.status("portable-fixture").unwrap().active.is_none());
        }
    }

    #[tokio::test]
    async fn n64_executable_parent_preserves_preplay_data_across_versioned_wrappers() {
        const ID: &str = "portable-fixture";
        const PROFILE: &str = "owned-n64-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        // First-party inert big-endian header/payload, never commercial data.
        let mut owned = [0_u8; 32];
        owned[..4].copy_from_slice(b"\x80\x37\x12\x40");
        let source = temporary.path().join("owned.z64");
        fs::write(&source, owned).unwrap();
        let digest = hex::encode(Sha256::digest(owned));
        let mut document = serde_json::to_value(catalog().authoritative_document()).unwrap();
        document["source_profiles"] = serde_json::json!([{
            "id":PROFILE,"label":"Owned inert N64 fixture","kind":"file",
            "accepted_extensions":["z64"],"accepted_sha256":[digest]
        }]);
        let port = &mut document["ports"][0];
        port["adapter"] = serde_json::json!("n64-recomp-portable");
        port["portable_marker"] = serde_json::json!(true);
        port["n64_runtime_at_executable_parent"] = serde_json::json!(true);
        port["source_profile"] = serde_json::json!(PROFILE);
        port["runtime_source_filename"] = serde_json::json!("owned.z64");
        port["runtime_source_materialization"] = serde_json::json!("n64-big-endian");
        port["runtime_source_hashes"] = serde_json::json!({"owned.z64":digest});
        port["persistent_paths"] =
            serde_json::json!(["data", "saves", "mods", "settings.ini", "owned.z64"]);
        let catalog = Catalog::from_json(&document.to_string()).unwrap();
        let port = catalog.port(ID).unwrap().clone();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(
            server.release_with_nested_data("v1", 1, "Game-v1/"),
        )));
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        service.replace_catalog_for_test(catalog.clone());
        service.register_source(PROFILE, &source).unwrap();
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let first_root = first.path.join("Game-v1");
        fs::create_dir_all(library.user_dir(ID)).unwrap();
        fs::write(
            library.user_dir(ID).join("settings.ini"),
            b"older canonical settings",
        )
        .unwrap();
        fs::write(first_root.join("settings.ini"), b"choice before first Play").unwrap();
        fs::create_dir_all(first_root.join("saves")).unwrap();
        fs::write(first_root.join("saves/progress"), b"preplay progress").unwrap();
        fs::create_dir_all(first_root.join("mods")).unwrap();
        fs::write(
            first_root.join("mods/custom.rtz"),
            b"player mod before Play",
        )
        .unwrap();
        let launch = service
            .prepare_launch_for_install(&port, &first, None, None)
            .unwrap();
        assert_eq!(launch.working_directory, first_root);
        assert_eq!(fs::read(first_root.join("owned.z64")).unwrap(), owned);
        assert!(first_root.join("portable.txt").is_file());
        assert_eq!(
            fs::read(first_root.join("settings.ini")).unwrap(),
            b"choice before first Play"
        );
        assert_eq!(
            fs::read(library.user_dir(ID).join("saves/progress")).unwrap(),
            b"preplay progress"
        );
        // Exercise the retained-contract classifier inside verify_critical,
        // not only the service's pre-collection verifier.
        let installer = Installer::new(library.clone()).unwrap();
        let qualification =
            InstallQualification::from_port(&port, Platform::WindowsX86_64).unwrap();
        installer.verify_critical(&first, &qualification).unwrap();
        fs::write(first_root.join("assets/package-data.bin"), [9]).unwrap();
        let tampered = installer
            .verify_critical(&first, &qualification)
            .unwrap_err();
        assert!(tampered.details["failures"].contains("assets/package-data.bin"));
        assert!(!first.path.join(LAUNCH_MARKER).exists());
        fs::write(first_root.join("assets/package-data.bin"), [1]).unwrap();
        fs::write(first_root.join("settings.ini"), b"choice before first Play").unwrap();
        fs::create_dir_all(first_root.join("saves")).unwrap();
        fs::write(first_root.join("saves/progress"), b"preplay progress").unwrap();
        let stamp = std::time::UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_700);
        fs::OpenOptions::new()
            .write(true)
            .open(first_root.join("settings.ini"))
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(stamp))
            .unwrap();
        assert!(!first.path.join(LAUNCH_MARKER).exists());
        let backup = service.create_backup(ID).unwrap();
        assert_eq!(
            fs::read(backup.path.join("data/settings.ini")).unwrap(),
            b"choice before first Play"
        );
        *provider.0.lock().unwrap() = server.release_with_nested_data("v2", 2, "Game-v2/");
        let update = service.update(ID, None, None, false, |_| {}).await.unwrap();
        assert!(update.staged);
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        // Replay an interrupted activation only after current retained-data
        // collection and restoration, including writes made after staging.
        let staged = service.status(ID).unwrap().staged.unwrap();
        fs::write(first_root.join("saves/progress"), b"progress after staging").unwrap();
        let operation_id = Uuid::new_v4().to_string();
        let mut journal = crate::operation::LifecycleOperation::new(
            &operation_id,
            crate::operation::LifecycleOperationKind::Install,
            ID,
        );
        journal.install = Some(staged.clone());
        journal.activate = true;
        journal.phase = crate::operation::LifecyclePhase::PayloadPublished;
        journal.paths.staging = Some(library.staging_dir().join(&operation_id));
        journal.paths.final_path = Some(staged.path.clone());
        fs::create_dir_all(journal.paths.staging.as_ref().unwrap()).unwrap();
        let store = OperationStore::new(library.clone());
        store.put(&mut journal).unwrap();
        crate::recovery::recover_published_install(&service, &store, &mut journal).unwrap();
        let second = service.status(ID).unwrap().active.unwrap();
        assert_eq!(second.id, staged.id);
        assert!(store.get(&journal.id).unwrap().is_none());
        let second_root = second.path.join("Game-v2");
        assert_eq!(
            fs::read(second_root.join("settings.ini")).unwrap(),
            b"choice before first Play"
        );
        assert_eq!(
            fs::metadata(second_root.join("settings.ini"))
                .unwrap()
                .modified()
                .unwrap(),
            stamp
        );
        assert_eq!(fs::read(second_root.join("owned.z64")).unwrap(), owned);
        assert_eq!(
            fs::read(second_root.join("saves/progress")).unwrap(),
            b"progress after staging"
        );
        assert!(!second.path.join("Game-v1").exists());
        assert_eq!(
            fs::read(second_root.join("assets/package-data.bin")).unwrap(),
            [2]
        );
        let mut restarted = PortcoveService::with_provider(library, provider.clone()).unwrap();
        restarted.replace_catalog_for_test(catalog);
        let retained = restarted.installed_port(&second).unwrap();
        assert!(retained.n64_runtime_at_executable_parent);
        let launch = restarted
            .prepare_launch_for_install(&retained, &second, None, None)
            .unwrap();
        assert_eq!(launch.working_directory, second_root);
        fs::write(second_root.join("saves/progress"), b"latest progress").unwrap();
        let previous = restarted.rollback(ID).unwrap();
        assert_eq!(previous.id, first.id);
        assert_eq!(
            fs::read(first_root.join("saves/progress")).unwrap(),
            b"latest progress"
        );
        assert_eq!(
            fs::read(first_root.join("mods/custom.rtz")).unwrap(),
            b"player mod before Play"
        );
        // Old/unproven data is compared additively before any first-Play restore,
        // backup or removal; neither conflicting copy can silently win.
        fs::remove_file(first.path.join(PSX_DATA_RECEIPT)).unwrap();
        fs::write(
            first_root.join("settings.ini"),
            b"unproven runtime settings",
        )
        .unwrap();
        fs::write(
            restarted.library.user_dir(ID).join("settings.ini"),
            b"keep canonical settings",
        )
        .unwrap();
        let removal_preview = restarted.preview_removal(ID).unwrap();
        let removal_consent = restarted
            .authorize_removal(ID, &removal_preview.preview_sha256)
            .unwrap();
        for error in [
            restarted.create_backup(ID).unwrap_err(),
            restarted.remove(ID, &removal_consent.token).unwrap_err(),
            restarted
                .prepare_launch_for_install(&retained, &first, None, None)
                .unwrap_err(),
        ] {
            assert!(error.message.contains("unlaunched runtime data differs"));
        }
        assert_eq!(
            fs::read(first_root.join("settings.ini")).unwrap(),
            b"unproven runtime settings"
        );
        assert_eq!(
            fs::read(restarted.library.user_dir(ID).join("settings.ini")).unwrap(),
            b"keep canonical settings"
        );
        assert_eq!(restarted.status(ID).unwrap().active.unwrap().id, first.id);
        assert!(
            OperationStore::new(restarted.library.clone())
                .all()
                .unwrap()
                .is_empty()
        );
        // Deliberate fixture preservation/retry; product code never deletes a conflict.
        fs::remove_file(restarted.library.user_dir(ID).join("settings.ini")).unwrap();
        restarted
            .prepare_launch_for_install(&retained, &first, None, None)
            .unwrap();
        let mut legacy = retained;
        legacy.n64_runtime_at_executable_parent = false;
        assert!(
            restarted
                .require_portable_transition(&previous, &legacy)
                .is_err()
        );
        fs::write(first_root.join("unreviewed-addon.dll"), b"keep this copy").unwrap();
        let error = restarted
            .update(ID, None, None, true, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            error.presentation().presentation_key,
            "portable_runtime_modified"
        );
        assert!(error.details["failures"].contains("unreviewed-addon.dll"));
        assert_eq!(
            fs::read(first_root.join("unreviewed-addon.dll")).unwrap(),
            b"keep this copy"
        );
        assert_eq!(restarted.status(ID).unwrap().active.unwrap().id, first.id);
        assert!(!previous.path.join(LAUNCH_MARKER).exists());
        let fresh_library = Library::open(temporary.path().join("fresh")).unwrap();
        let mut fresh = PortcoveService::with_provider(fresh_library, provider).unwrap();
        fresh.replace_catalog_for_test(restarted.catalog.clone());
        fresh.register_source(PROFILE, &source).unwrap();
        let newest = fresh
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        assert_eq!(newest.version, "v2");
        assert!(newest.path.join("Game-v2/game.exe").is_file());
        // Preparing launch never executes the inert player or publishes Play.
        assert!(!newest.path.join(LAUNCH_MARKER).exists());
        let newest_root = newest.path.join("Game-v2");
        fs::create_dir_all(newest_root.join("saves")).unwrap();
        fs::write(
            newest_root.join("saves/before-removal"),
            b"keep unlaunched save",
        )
        .unwrap();
        fs::write(
            newest_root.join("settings.ini"),
            b"keep unlaunched settings",
        )
        .unwrap();
        fs::create_dir_all(newest_root.join("mods")).unwrap();
        fs::write(newest_root.join("mods/custom.rtz"), b"keep unlaunched mod").unwrap();
        let preview = fresh.preview_removal(ID).unwrap();
        let consent = fresh
            .authorize_removal(ID, &preview.preview_sha256)
            .unwrap();
        fresh.remove(ID, &consent.token).unwrap();
        assert!(!newest.path.exists());
        for (relative, expected) in [
            ("saves/before-removal", b"keep unlaunched save".as_slice()),
            ("settings.ini", b"keep unlaunched settings"),
            ("mods/custom.rtz", b"keep unlaunched mod"),
        ] {
            assert_eq!(
                fs::read(fresh.library.user_dir(ID).join(relative)).unwrap(),
                expected
            );
        }
    }

    #[tokio::test]
    async fn manual_setup_progress_uses_retained_wrapper_and_never_runs_a_helper() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(
            server.release_in_folder("1", 1, "v1/", "game.exe"),
        )));
        let mut service = build_service(library.clone(), provider.clone());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let mut document = serde_json::to_value(catalog().authoritative_document()).unwrap();
        document["ports"][0]["setup_marker"] = serde_json::json!("data/extract-info.json");
        let next_catalog = Catalog::from_json(&document.to_string()).unwrap();
        service.replace_catalog_for_test(next_catalog.clone());
        // Current catalog additions do not rewrite the old installation's contract.
        assert!(!service.status(ID).unwrap().readiness.unwrap().pending_setup);
        assert!(service.manual_setup_directory(ID, &first.id).is_err());
        fs::write(
            first.path.join("v1/data/owned"),
            b"prepared before first Play",
        )
        .unwrap();
        *provider.0.lock().unwrap() = server.release_in_folder("2", 2, "v2/", "game.exe");
        service.update(ID, None, None, false, |_| {}).await.unwrap();
        let second = service.activate_staged(ID).unwrap();
        let root = second.path.join("v2");
        assert_eq!(
            fs::read(root.join("data/owned")).unwrap(),
            b"prepared before first Play"
        );
        assert_eq!(
            service.manual_setup_directory(ID, &second.id).unwrap(),
            root
        );
        assert!(service.manual_setup_directory(ID, &first.id).is_err());
        let port = next_catalog.port(ID).unwrap();
        let marker = root.join("data/extract-info.json");
        let assert_pending = |service: &PortcoveService| {
            let readiness = service.status(ID).unwrap().readiness.unwrap();
            assert!(readiness.pending_setup);
            assert!(!readiness.launchable);
            assert!(
                readiness
                    .blockers
                    .contains(&LaunchBlocker::PreparationRequired)
            );
            let error = service
                .prepare_launch_for_install(port, &second, None, None)
                .unwrap_err();
            assert_eq!(error.details["path"], marker.display().to_string());
        };
        assert_pending(&service);
        for invalid in [b"".as_slice(), b"{", b"[]", b"null", &vec![b' '; 65537]] {
            fs::write(&marker, invalid).unwrap();
            assert_pending(&service);
        }
        fs::remove_file(&marker).unwrap();
        let other = temporary.path().join("separate.json");
        fs::write(&other, b"{\"disc\":\"inert fixture\"}").unwrap();
        fs::hard_link(&other, &marker).unwrap();
        assert_pending(&service);
        fs::remove_file(&marker).unwrap();
        // Model upstream's atomic completion publication without executing it.
        let pending = root.join("data/extract-info.json.partial");
        fs::write(&pending, b"{\"disc\":\"inert fixture\",\"data_format\":1}").unwrap();
        assert_pending(&service);
        fs::rename(&pending, &marker).unwrap();
        let restarted = build_service(library.clone(), provider.clone());
        let readiness = restarted.status(ID).unwrap().readiness.unwrap();
        assert!(!readiness.pending_setup);
        assert!(readiness.launchable);
        let spec = restarted
            .prepare_launch_for_install(port, &second, None, None)
            .unwrap();
        assert_eq!(spec.working_directory, root);
        assert!(!second.path.join(LAUNCH_MARKER).exists());
        fs::remove_file(&marker).unwrap();
        assert_pending(&restarted);
        let mut changed = port.clone();
        changed.setup_marker = Some("data/another.json".into());
        assert!(
            restarted
                .require_portable_transition(&second, &changed)
                .is_err()
        );
        changed.setup_marker = None;
        assert!(
            restarted
                .require_portable_transition(&second, &changed)
                .is_err()
        );
        // Runtime rollback retains historical semantics and carries current data.
        assert_eq!(restarted.rollback(ID).unwrap().id, first.id);
        assert_eq!(
            fs::read(first.path.join("v1/data/owned")).unwrap(),
            b"prepared before first Play"
        );
    }

    #[tokio::test]
    async fn ready_archive_profile_times_survive_update_backup_and_runtime_rollback() {
        const ID: &str = "infinite-undiscovery-doc-haz";
        let started = std::time::Instant::now();
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release_in_folder(
            "v1.0.0-rc1",
            1,
            "",
            "InfiniteUndiscoveryRecomp.exe",
        ))));
        let service = PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        eprintln!(
            "Native portable profile fixture ready: {:?}",
            started.elapsed()
        );
        let first = service
            .install(ID, Some(ReleaseChannel::Beta), None, None, true, |_| {})
            .await
            .unwrap();
        eprintln!(
            "Native portable profile initial install complete: {:?}",
            started.elapsed()
        );
        let relative = "USA/assets/disc1/owned-original.bin";
        let original = first.path.join(relative);
        fs::create_dir_all(original.parent().unwrap()).unwrap();
        fs::write(&original, b"inert owned data, not retail content").unwrap();
        let stamp = std::time::UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_700);
        fs::OpenOptions::new()
            .write(true)
            .open(&original)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(stamp))
            .unwrap();
        fs::write(first.path.join("setup.json"), b"selected USA profile").unwrap();
        fs::create_dir_all(first.path.join("USA/saves")).unwrap();
        fs::write(first.path.join("USA/saves/progress"), b"before first Play").unwrap();
        fs::create_dir_all(first.path.join("USA/cache")).unwrap();
        fs::write(
            first.path.join("USA/cache/runtime.toml"),
            b"user runtime settings",
        )
        .unwrap();
        fs::create_dir_all(first.path.join("USA/shaders")).unwrap();
        fs::write(
            first.path.join("USA/shaders/old-cache"),
            b"old shader cache",
        )
        .unwrap();
        assert!(!first.path.join(LAUNCH_MARKER).exists());
        let backup = service.create_backup(ID).unwrap();
        eprintln!(
            "Native portable profile backup complete: {:?}",
            started.elapsed()
        );
        assert_eq!(
            fs::metadata(backup.path.join("data").join(relative))
                .unwrap()
                .modified()
                .unwrap(),
            stamp
        );
        assert!(!backup.path.join("data/USA/shaders").exists());
        *provider.0.lock().unwrap() =
            server.release_in_folder("v1.0.0-rc2", 2, "", "InfiniteUndiscoveryRecomp.exe");
        let update = service.update(ID, None, None, false, |_| {}).await.unwrap();
        eprintln!(
            "Native portable profile update staged: {:?}",
            started.elapsed()
        );
        assert!(update.staged);
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        let second = service.activate_staged(ID).unwrap();
        eprintln!(
            "Native portable profile activation complete: {:?}",
            started.elapsed()
        );
        assert_eq!(
            fs::read(second.path.join(relative)).unwrap(),
            b"inert owned data, not retail content"
        );
        assert_eq!(
            fs::metadata(second.path.join(relative))
                .unwrap()
                .modified()
                .unwrap(),
            stamp
        );
        assert_eq!(
            fs::read(second.path.join("USA/cache/runtime.toml")).unwrap(),
            b"user runtime settings"
        );
        assert!(!second.path.join("USA/shaders/old-cache").exists());
        fs::write(second.path.join("USA/saves/progress"), b"newest progress").unwrap();
        let previous = service.rollback(ID).unwrap();
        eprintln!(
            "Native portable profile rollback complete: {:?}",
            started.elapsed()
        );
        assert_eq!(previous.id, first.id);
        assert_eq!(
            fs::read(previous.path.join("USA/saves/progress")).unwrap(),
            b"newest progress"
        );
        assert_eq!(
            fs::metadata(previous.path.join(relative))
                .unwrap()
                .modified()
                .unwrap(),
            stamp
        );
        fs::create_dir_all(previous.path.join("USA/.iu-install-partial")).unwrap();
        fs::write(
            previous.path.join("USA/.iu-install-partial/recover.dll"),
            b"interrupted import",
        )
        .unwrap();
        let error = service
            .update(ID, None, None, true, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            error.presentation().presentation_key,
            "portable_runtime_modified"
        );
        assert!(error.details["failures"].contains("USA/.iu-install-partial/recover.dll"));
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, previous.id);
        assert_eq!(
            fs::read(previous.path.join("USA/.iu-install-partial/recover.dll")).unwrap(),
            b"interrupted import"
        );
        // No package executable, original media wizard or game is run.
        assert!(!previous.path.join(LAUNCH_MARKER).exists());
        eprintln!(
            "Native portable profile interrupted import refused: {:?}",
            started.elapsed()
        );
        let fresh_library = Library::open(temporary.path().join("fresh-library")).unwrap();
        let fresh = PortcoveService::with_provider(fresh_library, provider).unwrap();
        let newest = fresh
            .install(ID, Some(ReleaseChannel::Beta), None, None, true, |_| {})
            .await
            .unwrap();
        eprintln!(
            "Native portable profile fresh install complete: {:?}",
            started.elapsed()
        );
        assert_eq!(newest.version, "v1.0.0-rc2");
        assert!(!newest.path.join(relative).exists());
        assert!(!newest.path.join(LAUNCH_MARKER).exists());
    }

    fn raw_copy_fixture_catalog(owned: &[u8]) -> Catalog {
        // Preserve the authored route while admitting only first-party inert
        // bytes in this private schema-1 source authority, never a retail ROM.
        const ID: &str = "crash-team-racing-ctr-native";
        const PROFILE: &str = "ctr-native-ntsc-u-raw-bin";
        let embedded = Catalog::embedded().unwrap();
        assert_eq!(
            embedded.source_profile(PROFILE).unwrap().accepted_sha1,
            ["1bb785082def3fe25f6b46be06d4eaf33c5bc772"]
        );
        let mut port = embedded.port(ID).unwrap().clone();
        // Keep the private source authority at schema 1 while adapting current
        // presentation through the same lossless legacy export as real readers.
        if let Some(guide) = port
            .presentation
            .as_mut()
            .and_then(|presentation| presentation.manual_setup.as_mut())
        {
            *guide = guide.legacy();
        }
        Catalog::from_json(&serde_json::json!({
            "schema_version":1,
            "source_profiles":[{"id":PROFILE,"label":"Your USA retail raw Crash Team Racing BIN","kind":"file","accepted_extensions":["bin"],"accepted_sha256":[hex::encode(Sha256::digest(owned))]}],
            "ports":[port]
        }).to_string()).unwrap()
    }

    #[tokio::test]
    async fn exact_raw_source_route_carries_memcards_and_holds_build_local_states() {
        const ID: &str = "crash-team-racing-ctr-native";
        const PROFILE: &str = "ctr-native-ntsc-u-raw-bin";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let source = temporary.path().join("owned.bin");
        let owned = b"first-party inert raw source fixture, never retail bytes";
        fs::write(&source, owned).unwrap();
        let catalog = raw_copy_fixture_catalog(owned);
        let port = catalog.port(ID).unwrap().clone();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release_in_folder(
            "beta-7.1",
            1,
            "ctr-native-beta-7_1-windows-x86/",
            "ctr_native.exe",
        ))));
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        service.replace_catalog_for_test(catalog);
        service.register_source(PROFILE, &source).unwrap();
        let first = service
            .install(ID, Some(ReleaseChannel::Beta), None, None, true, |_| {})
            .await
            .unwrap();
        let root = first.path.join("ctr-native-beta-7_1-windows-x86");
        // Explicit launch preparation copies the admitted raw source; it does
        // not run the package or establish that Play completed.
        let prepared = service
            .prepare_launch_for_install(&port, &first, None, None)
            .unwrap();
        assert_eq!(prepared.working_directory, root);
        assert_eq!(fs::read(root.join("assets/ctr-u.bin")).unwrap(), owned);
        fs::create_dir_all(root.join("memcards/slot0")).unwrap();
        fs::write(root.join("memcards/slot0/normal-save"), b"current progress").unwrap();
        fs::write(root.join("SCREENSHOT.BMP"), b"owned capture").unwrap();
        fs::write(root.join("Crash Team Racing.log"), b"old log").unwrap();
        fs::create_dir_all(root.join("debug/states")).unwrap();
        let state = root.join("debug/states/quick.dll");
        fs::write(&state, b"same-build memory snapshot").unwrap();
        let error = service
            .prepare_launch_for_install(&port, &first, None, None)
            .unwrap_err();
        assert!(error.details["failures"].contains("debug/states/quick.dll"));
        let error = service
            .update(ID, None, None, false, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            error.presentation().presentation_key,
            "portable_runtime_modified"
        );
        assert!(error.details["failures"].contains("debug/states/quick.dll"));
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        let preserved = temporary.path().join("preserved-same-build-state");
        fs::copy(&state, &preserved).unwrap();
        assert_eq!(fs::read(&preserved).unwrap(), fs::read(&state).unwrap());
        fs::remove_file(&state).unwrap();
        service
            .prepare_launch_for_install(&port, &first, None, None)
            .unwrap();
        *provider.0.lock().unwrap() = server.release_in_folder(
            "beta-7.2",
            2,
            "ctr-native-beta-7_2-windows-x86/",
            "ctr_native.exe",
        );
        let update = service.update(ID, None, None, false, |_| {}).await.unwrap();
        assert!(update.staged);
        let next = service.activate_staged(ID).unwrap();
        let next_root = next.path.join("ctr-native-beta-7_2-windows-x86");
        assert_eq!(
            fs::read(next_root.join("memcards/slot0/normal-save")).unwrap(),
            b"current progress"
        );
        assert_eq!(fs::read(next_root.join("assets/ctr-u.bin")).unwrap(), owned);
        assert_eq!(
            fs::read(next_root.join("SCREENSHOT.BMP")).unwrap(),
            b"owned capture"
        );
        assert!(!next_root.join("Crash Team Racing.log").exists());
        assert!(!next_root.join("debug/states/quick.dll").exists());
        fs::write(
            next_root.join("memcards/slot0/normal-save"),
            b"newest progress",
        )
        .unwrap();
        let old = service.rollback(ID).unwrap();
        assert_eq!(old.id, first.id);
        assert_eq!(
            fs::read(root.join("memcards/slot0/normal-save")).unwrap(),
            b"newest progress"
        );
        assert_eq!(fs::read(preserved).unwrap(), b"same-build memory snapshot");
        assert!(!first.path.join(LAUNCH_MARKER).exists());
        let fresh_library = Library::open(temporary.path().join("fresh-library")).unwrap();
        let mut fresh = PortcoveService::with_provider(fresh_library, provider).unwrap();
        fresh.replace_catalog_for_test(service.catalog.clone());
        fresh.register_source(PROFILE, &source).unwrap();
        let newest = fresh
            .install(ID, Some(ReleaseChannel::Beta), None, None, true, |_| {})
            .await
            .unwrap();
        assert_eq!(newest.version, "beta-7.2");
        fresh
            .prepare_launch_for_install(&port, &newest, None, None)
            .unwrap();
        assert_eq!(
            fs::read(
                newest
                    .path
                    .join("ctr-native-beta-7_2-windows-x86/assets/ctr-u.bin")
            )
            .unwrap(),
            owned
        );
        assert!(!newest.path.join(LAUNCH_MARKER).exists());
    }

    #[tokio::test]
    async fn versioned_ready_mods_keep_current_data_and_both_package_versions_through_restore() {
        const ID: &str = "versioned-mod-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release_with_files(
            "1",
            1,
            "",
            "game.exe",
            &[
                ("mods/packages/bundled/1.0/manifest.toml", b"old default"),
                ("mods/state.toml", b"old initial state"),
            ],
        ))));
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let catalog = crate::test_fixture::versioned_mod_catalog();
        service.replace_catalog_for_test(catalog.clone());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let write = |root: &Path, path: &str, bytes: &[u8]| {
            fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            fs::write(root.join(path), bytes).unwrap();
        };
        write(&first.path, "settings.ini", b"before Play");
        write(&first.path, "saves/current.sav", b"current progress");
        write(&first.path, "mods/state.toml", b"selected old version");
        write(
            &first.path,
            "mods/packages/imported/2.0/code.dll",
            b"untrusted player mod",
        );
        write(&first.path, "cache/code.dll", b"old generated code");
        let backup = service.create_backup(ID).unwrap();
        assert!(!first.path.join(LAUNCH_MARKER).exists());
        assert!(!backup.path.join("data/cache").exists());
        assert_eq!(
            fs::read(backup.path.join("data/mods/packages/imported/2.0/code.dll")).unwrap(),
            b"untrusted player mod"
        );
        *provider.0.lock().unwrap() = server.release_with_files(
            "2",
            2,
            "",
            "game.exe",
            &[
                (
                    "mods/packages/bundled/2.0/manifest.toml",
                    b"successor default",
                ),
                ("mods/state.toml", b"successor initial state"),
                ("cache/code.dll", b"new generated code"),
            ],
        );
        let staged = service.update(ID, None, None, false, |_| {}).await.unwrap();
        assert!(staged.staged);
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        let second = service.activate_staged(ID).unwrap();
        assert_eq!(
            fs::read(second.path.join("mods/state.toml")).unwrap(),
            b"selected old version"
        );
        for path in [
            "mods/packages/bundled/1.0/manifest.toml",
            "mods/packages/bundled/2.0/manifest.toml",
            "mods/packages/imported/2.0/code.dll",
        ] {
            assert!(second.path.join(path).is_file(), "{path}");
        }
        assert_eq!(
            fs::read(second.path.join("cache/code.dll")).unwrap(),
            b"new generated code"
        );
        fs::remove_file(second.path.join("mods/state.toml")).unwrap();
        write(&second.path, "saves/current.sav", b"latest progress");
        let restored = service.rollback(ID).unwrap();
        assert_eq!(restored.id, first.id);
        assert!(!first.path.join("mods/state.toml").exists());
        assert_eq!(
            fs::read(first.path.join("saves/current.sav")).unwrap(),
            b"latest progress"
        );
        assert!(
            first
                .path
                .join("mods/packages/bundled/2.0/manifest.toml")
                .is_file()
        );
        assert_eq!(
            fs::read(first.path.join("cache/code.dll")).unwrap(),
            b"old generated code"
        );
        // A conflict in ANY retained runtime refuses the explicit backup restore
        // before publishing its older canonical snapshot or changing current saves.
        write(
            &second.path,
            "mods/packages/bundled/1.0/manifest.toml",
            b"conflicting retained package",
        );
        let restore = || {
            let preview = service
                .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
                .unwrap();
            let consent = service
                .authorize_backup_action(
                    ID,
                    &backup.id,
                    crate::BackupAction::Restore,
                    &preview.preview_sha256,
                )
                .unwrap();
            service.restore_backup(ID, &backup.id, &consent.token)
        };
        let error = restore().unwrap_err();
        assert!(error.message.contains("Mod packages need review"));
        assert!(error.details["destination_path"].contains("mods"));
        assert_eq!(
            fs::read(first.path.join("saves/current.sav")).unwrap(),
            b"latest progress"
        );
        assert_eq!(
            fs::read(library.user_dir(ID).join("saves/current.sav")).unwrap(),
            b"latest progress"
        );
        write(
            &second.path,
            "mods/packages/bundled/1.0/manifest.toml",
            b"old default",
        );
        restore().unwrap();
        assert_eq!(
            fs::read(first.path.join("saves/current.sav")).unwrap(),
            b"current progress"
        );
        assert_eq!(
            fs::read(second.path.join("saves/current.sav")).unwrap(),
            b"current progress"
        );
        assert!(
            second
                .path
                .join("mods/packages/bundled/2.0/manifest.toml")
                .is_file()
        );
        assert!(!first.path.join(LAUNCH_MARKER).exists());
    }

    #[tokio::test]
    async fn versioned_ready_mods_refuse_conflicts_and_implicit_contract_transitions() {
        const ID: &str = "versioned-mod-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release_with_files(
            "1",
            1,
            "",
            "game.exe",
            &[("mods/packages/bundled/1.0/manifest.toml", b"original")],
        ))));
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let catalog = crate::test_fixture::versioned_mod_catalog();
        service.replace_catalog_for_test(catalog.clone());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        fs::write(first.path.join("settings.ini"), b"keep choices").unwrap();
        *provider.0.lock().unwrap() = server.release_with_files(
            "2",
            2,
            "",
            "game.exe",
            &[(
                "mods/packages/bundled/1.0/manifest.toml",
                b"changed same version",
            )],
        );
        service.update(ID, None, None, false, |_| {}).await.unwrap();
        let error = service.activate_staged(ID).unwrap_err();
        assert!(error.message.contains("Mod packages need review"));
        assert!(error.details["source_path"].contains("mods"));
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        assert_eq!(
            fs::read(first.path.join("mods/packages/bundled/1.0/manifest.toml")).unwrap(),
            b"original"
        );
        assert_eq!(
            fs::read(first.path.join("settings.ini")).unwrap(),
            b"keep choices"
        );
        let staged = service.status(ID).unwrap().staged.unwrap();
        assert!(
            service
                .prepare_retained_install_data(&staged)
                .unwrap_err()
                .message
                .contains("Mod packages need review")
        );
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        // Historical copies without a receipt use content-only package equality,
        // but must still refuse conflicting root state before adding any package.
        service.create_backup(ID).unwrap();
        fs::remove_file(first.path.join(PSX_DATA_RECEIPT)).unwrap();
        let packaged = first.path.join("mods/packages/bundled/1.0/manifest.toml");
        fs::OpenOptions::new()
            .write(true)
            .open(&packaged)
            .unwrap()
            .set_times(
                fs::FileTimes::new()
                    .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_001)),
            )
            .unwrap();
        service.collect_active_user_data_if_launched(ID).unwrap();
        fs::write(first.path.join("mods/state.toml"), b"unproven selection").unwrap();
        fs::write(
            library.user_dir(ID).join("mods/state.toml"),
            b"canonical selection",
        )
        .unwrap();
        assert!(service.collect_active_user_data_if_launched(ID).is_err());
        assert_eq!(
            fs::read(library.user_dir(ID).join("mods/state.toml")).unwrap(),
            b"canonical selection"
        );
        let mut changed = catalog.authoritative_document();
        changed.ports[0].mod_package_policy = None;
        let changed = Catalog::from_json(&serde_json::to_string(&changed).unwrap()).unwrap();
        let to = changed.port(ID).unwrap();
        assert!(service.require_portable_transition(&first, to).is_err());
        assert!(
            service
                .require_portable_transition_to(&first, to, Some(&staged), None)
                .is_err()
        );
        // Current catalog changes do not reinterpret a retained runtime.
        service.replace_catalog_for_test(changed);
        assert!(
            service
                .installed_port(&first)
                .unwrap()
                .mod_package_policy
                .is_some()
        );
    }

    #[tokio::test]
    async fn ready_staged_archive_preserves_preplay_data_and_successor_cache_defaults() {
        const ID: &str = "alariq-mc2";
        let started = std::time::Instant::now();
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release_in_folder(
            "v0.1.3",
            1,
            "mc2-win64-v0.1.3/",
            "mc2.exe",
        ))));
        let service = PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let port = service.catalog.port(ID).unwrap();
        assert!(crate::persistence::ready_staged_archive(port));
        eprintln!("Ready staged fixture ready: {:?}", started.elapsed());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let root = first.path.join("mc2-win64-v0.1.3");
        eprintln!(
            "Ready staged fixture initial install complete: {:?}",
            started.elapsed()
        );
        assert!(psx_mod_data::initialized(&first).unwrap());
        fs::write(root.join("options.cfg"), b"before first Play").unwrap();
        fs::create_dir_all(root.join("data/multiplayer")).unwrap();
        fs::write(root.join("data/multiplayer/custom.var"), b"custom variant").unwrap();
        fs::write(
            root.join("data/textures/100.txm"),
            b"old generated texture cache",
        )
        .unwrap();
        fs::write(
            root.join("tmp.fit"),
            b"interrupted disposable variant decode",
        )
        .unwrap();
        assert!(!first.path.join(LAUNCH_MARKER).exists());
        let backup = service.create_backup(ID).unwrap();
        eprintln!(
            "Ready staged fixture backup complete: {:?}",
            started.elapsed()
        );
        assert_eq!(
            fs::read(backup.path.join("data/options.cfg")).unwrap(),
            b"before first Play"
        );
        assert!(!backup.path.join("data/data/textures").exists());
        fs::write(root.join("options.cfg"), b"updated after backup").unwrap();
        *provider.0.lock().unwrap() =
            server.release_in_folder("v0.1.4", 2, "mc2-win64-v0.1.4/", "mc2.exe");
        let staged = service.update(ID, None, None, false, |_| {}).await.unwrap();
        assert!(staged.staged);
        eprintln!(
            "Ready staged fixture successor staged: {:?}",
            started.elapsed()
        );
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        let second = service.activate_staged(ID).unwrap();
        eprintln!(
            "Ready staged fixture successor activated: {:?}",
            started.elapsed()
        );
        let second_root = second.path.join("mc2-win64-v0.1.4");
        assert_eq!(
            fs::read(second_root.join("options.cfg")).unwrap(),
            b"updated after backup"
        );
        assert_eq!(
            fs::read(second_root.join("data/multiplayer/custom.var")).unwrap(),
            b"custom variant"
        );
        assert_eq!(
            fs::read(second_root.join("data/textures/100.txm")).unwrap(),
            [2]
        );
        assert!(!second_root.join("tmp.fit").exists());
        fs::write(
            second_root.join("options.cfg"),
            b"deliberate successor choice",
        )
        .unwrap();
        let spec = service
            .prepare_launch_for_install(port, &second, None, None)
            .unwrap();
        assert_eq!(spec.working_directory, second_root);
        eprintln!(
            "Ready staged fixture launch preparation complete: {:?}",
            started.elapsed()
        );
        assert_eq!(
            fs::read(library.user_dir(ID).join("options.cfg")).unwrap(),
            b"deliberate successor choice"
        );
        // Preparation returns a specification; no fixture executable is run.
        assert!(!second.path.join(LAUNCH_MARKER).exists());
        let restored = service.rollback(ID).unwrap();
        eprintln!(
            "Ready staged fixture runtime rollback complete: {:?}",
            started.elapsed()
        );
        assert_eq!(restored.id, first.id);
        assert_eq!(
            fs::read(root.join("options.cfg")).unwrap(),
            b"deliberate successor choice"
        );
        assert_eq!(
            fs::read(root.join("data/textures/100.txm")).unwrap(),
            b"old generated texture cache"
        );
        fs::write(root.join("unknown-player-file.dll"), b"preserve separately").unwrap();
        assert!(
            service
                .preview_removal(ID)
                .unwrap_err()
                .message
                .contains("unrecognized programs")
        );
        assert!(service.update(ID, None, None, true, |_| {}).await.is_err());
        eprintln!(
            "Ready staged fixture unknown-file update refused: {:?}",
            started.elapsed()
        );
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        assert_eq!(
            fs::read(root.join("unknown-player-file.dll")).unwrap(),
            b"preserve separately"
        );
    }

    #[tokio::test]
    async fn ready_staged_archive_without_restore_proof_preserves_canonical_and_conflicting_data() {
        const ID: &str = "alariq-mc2";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release_in_folder(
            "v0.1.3",
            1,
            "mc2-win64-v0.1.3/",
            "mc2.exe",
        ))));
        let service = PortcoveService::with_provider(library.clone(), provider).unwrap();
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let root = first.path.join("mc2-win64-v0.1.3");
        fs::remove_file(first.path.join(PSX_DATA_RECEIPT)).unwrap();
        let user = library.user_dir(ID);
        fs::create_dir_all(&user).unwrap();
        fs::write(user.join("options.cfg"), b"canonical choices").unwrap();
        fs::write(user.join("orgprefs.cfg"), b"canonical only").unwrap();
        fs::write(root.join("options.cfg"), b"unproven runtime choices").unwrap();
        assert!(
            service
                .collect_active_user_data_if_launched(ID)
                .unwrap_err()
                .message
                .contains("unlaunched runtime data differs")
        );
        assert_eq!(
            fs::read(user.join("options.cfg")).unwrap(),
            b"canonical choices"
        );
        assert_eq!(
            fs::read(root.join("options.cfg")).unwrap(),
            b"unproven runtime choices"
        );
        // Preserve the conflicting copy separately, then permit additive collection.
        fs::rename(
            root.join("options.cfg"),
            temporary.path().join("preserved-options.cfg"),
        )
        .unwrap();
        service.collect_active_user_data_if_launched(ID).unwrap();
        assert_eq!(
            fs::read(user.join("orgprefs.cfg")).unwrap(),
            b"canonical only"
        );
        assert!(!psx_mod_data::initialized(&first).unwrap());
    }

    #[tokio::test]
    async fn prelaunch_preserving_archives_raw_activation_refuses_before_acquisition() {
        for id in [
            "alariq-mc2",
            "crash-team-racing-ctr-native",
            "road-rash-64-recompiled",
        ] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let mut document = Catalog::embedded().unwrap().authoritative_document();
            if id == "road-rash-64-recompiled" {
                let port = document
                    .ports
                    .iter_mut()
                    .find(|port| port.id == id)
                    .unwrap();
                port.n64_runtime_at_executable_parent = true;
                port.portable_marker = true;
                if let Some(root) = port.runtime_subdirectory.take() {
                    let prefix = format!("{root}/");
                    port.persistent_paths = port
                        .persistent_paths
                        .iter()
                        .map(|path| path.strip_prefix(&prefix).unwrap().to_owned())
                        .collect();
                }
            }
            let catalog = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let error = Installer::new(library.clone())
                .unwrap()
                .install(
                    InstallRequest {
                        port_id: id.into(),
                        release: ResolvedRelease {
                            version: "v0.1.3".into(),
                            channel: ReleaseChannel::Stable,
                            published_at: None,
                            asset: crate::ReleaseAsset {
                                name: "mc2-win64-v0.1.3.zip".into(),
                                url: format!(
                                    "http://{}/fixture.zip",
                                    listener.local_addr().unwrap()
                                ),
                                size: 42,
                                sha256: "ab".repeat(32),
                            },
                            uploader_continuity: None,
                        },
                        output_root: library.versions_dir().join(id),
                        activate: true,
                        managed: None,
                        qualification: InstallQualification::from_catalog(
                            &catalog,
                            id,
                            Platform::WindowsX86_64,
                        )
                        .unwrap(),
                    },
                    &OperationCoordinator::new("ready-archive-raw", None),
                    |_| {},
                )
                .await
                .unwrap_err();
            assert!(error.message.contains("preflight before activation"));
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            assert!(OperationStore::new(library).all().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn ready_staged_archive_recovery_refuses_changed_data_coordinates_before_collection() {
        for (id, program, relative) in [
            ("alariq-mc2", "mc2.exe", "options.cfg"),
            (
                "crash-team-racing-ctr-native",
                "ctr_native.exe",
                "memcards/slot0/progress",
            ),
        ] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release_in_folder(
                "v0.1.3",
                1,
                "mc2-win64-v0.1.3/",
                program,
            ))));
            let mut service = PortcoveService::with_provider(library.clone(), provider).unwrap();
            if id == "crash-team-racing-ctr-native" {
                let owned = b"inert recovery source";
                service.replace_catalog_for_test(raw_copy_fixture_catalog(owned));
                let source = temporary.path().join("owned.bin");
                fs::write(&source, owned).unwrap();
                service
                    .register_source("ctr-native-ntsc-u-raw-bin", &source)
                    .unwrap();
            }
            let first = service
                .install(
                    id,
                    if id == "crash-team-racing-ctr-native" {
                        Some(ReleaseChannel::Beta)
                    } else {
                        None
                    },
                    None,
                    None,
                    true,
                    |_| {},
                )
                .await
                .unwrap();
            let user = library.user_dir(id);
            fs::create_dir_all(user.join(relative).parent().unwrap()).unwrap();
            fs::write(user.join(relative), b"reviewed canonical").unwrap();
            let local = first.path.join("mc2-win64-v0.1.3").join(relative);
            fs::create_dir_all(local.parent().unwrap()).unwrap();
            fs::write(&local, b"uncollected current settings").unwrap();
            let mut document = service.catalog.authoritative_document().clone();
            document
                .ports
                .iter_mut()
                .find(|p| p.id == id)
                .unwrap()
                .persistent_paths = if id == "crash-team-racing-ctr-native" {
                vec!["assets/ctr-u.bin".into(), "different.cfg".into()]
            } else {
                vec!["different.cfg".into()]
            };
            let changed = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap();
            let new = Installer::new(library.clone())
                .unwrap()
                .install(
                    InstallRequest {
                        port_id: id.into(),
                        release: server.release_in_folder(
                            "v0.1.4",
                            2,
                            "mc2-win64-v0.1.4/",
                            program,
                        ),
                        output_root: library.versions_dir().join(id),
                        activate: false,
                        managed: None,
                        qualification: InstallQualification::from_catalog(
                            &changed,
                            id,
                            Platform::WindowsX86_64,
                        )
                        .unwrap(),
                    },
                    &OperationCoordinator::new("changed-coordinate-stage", None),
                    |_| {},
                )
                .await
                .unwrap();
            let operation_id = Uuid::new_v4().to_string();
            let mut journal = crate::operation::LifecycleOperation::new(
                &operation_id,
                crate::operation::LifecycleOperationKind::Install,
                id,
            );
            journal.install = Some(new.clone());
            journal.activate = true;
            journal.phase = crate::operation::LifecyclePhase::PayloadPublished;
            journal.paths.staging = Some(library.staging_dir().join(&operation_id));
            journal.paths.final_path = Some(new.path.clone());
            fs::create_dir_all(journal.paths.staging.as_ref().unwrap()).unwrap();
            let store = OperationStore::new(library.clone());
            store.put(&mut journal).unwrap();
            let error = crate::recovery::recover_published_install(&service, &store, &mut journal)
                .unwrap_err();
            assert!(
                error
                    .message
                    .contains("changes how this installation stores"),
                "{error}"
            );
            assert_eq!(
                fs::read(user.join(relative)).unwrap(),
                b"reviewed canonical"
            );
            assert_eq!(fs::read(local).unwrap(), b"uncollected current settings");
            assert_eq!(service.status(id).unwrap().active.unwrap().id, first.id);
            assert!(first.path.is_dir() && new.path.is_dir());
            assert!(store.get(&journal.id).unwrap().is_some());
            assert!(!new.path.join(PSX_DATA_RECEIPT).exists());
        }
    }

    fn register_external_copy(service: &PortcoveService, root: &Path) -> ExternalRuntimeRecord {
        fs::create_dir_all(root).unwrap();
        fs::write(root.join("game.exe"), b"untouched external executable").unwrap();
        fs::write(root.join("save.dat"), b"external player progress").unwrap();
        let record = ExternalRuntimeRecord {
            setup_download: None,
            user_selected: Some(crate::UserSelectedLaunch {
                arguments: Vec::new(),
            }),
            id: Uuid::new_v4().to_string(),
            port_id: "portable-fixture".into(),
            path: root.to_owned(),
            executable: root.join("game.exe"),
            version: "user-managed".into(),
            platform: Platform::current().unwrap(),
            archive_sha256: String::new(),
            immutable_tree_sha256: String::new(),
            registered_at: Library::now(),
            retained_definition: None,
            shared_preferences: None,
        };
        let retained = Catalog::for_user_selected_listing(
            service.catalog.listing("portable-fixture").unwrap().clone(),
        )
        .unwrap();
        service
            .library
            .register_external_runtime(&record, &retained)
            .unwrap();
        record
    }

    async fn route_authorization(service: &PortcoveService) -> crate::DestructiveAuthorization {
        let review = service
            .preview_managed_route_change("portable-fixture", None, None)
            .await
            .unwrap();
        assert!(review.permitted, "{:?}", review.reason);
        assert!(review.external_files_will_be_preserved);
        assert!(!review.external_data_will_be_copied);
        service
            .authorize_managed_route_change("portable-fixture", None, None, &review.preview_sha256)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn route_change_publishes_separate_runtime_preserving_external_files_and_policy() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let service = build_service(library.clone(), provider);
        let old = register_external_copy(&service, &temporary.path().join("external"));
        let output = temporary.path().join("separate-managed-output");
        service
            .set_output_directory("portable-fixture", &output)
            .unwrap();
        library
            .set_update_policy(
                "portable-fixture",
                UpdatePolicy::Stage,
                ReleaseChannel::Stable,
            )
            .unwrap();
        let authorization = route_authorization(&service).await;
        // A normal install remains forbidden even though its proposal can be read.
        assert!(service.plan_game_install("portable-fixture").await.is_err());
        assert!(
            service
                .install("portable-fixture", None, None, None, true, |_| {})
                .await
                .is_err()
        );
        let result = service
            .change_to_managed_runtime("portable-fixture", None, None, &authorization.token, |_| {})
            .await
            .unwrap();
        assert_eq!(result.previous_registration.id, old.id);
        assert!(result.external_files_preserved);
        assert_ne!(result.installation.path, old.path);
        assert!(
            result
                .installation
                .path
                .starts_with(fs::canonicalize(&output).unwrap())
        );
        assert!(!result.installation.path.join("save.dat").exists());
        assert_eq!(
            fs::read(old.path.join("save.dat")).unwrap(),
            b"external player progress"
        );
        let status = library
            .status("portable-fixture", ReleaseChannel::Stable)
            .unwrap();
        assert!(status.external_runtime.is_none());
        assert_eq!(status.active.unwrap().id, result.installation.id);
        assert_eq!(status.update_policy, UpdatePolicy::Stage);
        assert!(
            service
                .change_to_managed_runtime(
                    "portable-fixture",
                    None,
                    None,
                    &authorization.token,
                    |_| {}
                )
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn route_change_crash_recovery_preserves_precommit_registration_and_reports_committed_state()
     {
        for point in [
            LifecycleFaultPoint::InstallPublished,
            LifecycleFaultPoint::InstallMetadataCommitted,
        ] {
            struct Interrupt(LifecycleFaultPoint);
            impl LifecycleFaultInjector for Interrupt {
                fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                    if point == self.0 {
                        Err(PortcoveError::state("synthetic route interruption"))
                    } else {
                        Ok(())
                    }
                }
            }
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library.clone(), provider.clone());
            let old = register_external_copy(&service, &temporary.path().join("external"));
            service
                .set_output_directory("portable-fixture", &temporary.path().join("managed-output"))
                .unwrap();
            let authorization = route_authorization(&service).await;
            service.faults = Arc::new(Interrupt(point));
            let error = service
                .change_to_managed_runtime(
                    "portable-fixture",
                    None,
                    None,
                    &authorization.token,
                    |_| {},
                )
                .await
                .unwrap_err();
            let status = library
                .status("portable-fixture", ReleaseChannel::Stable)
                .unwrap();
            if point == LifecycleFaultPoint::InstallPublished {
                assert_eq!(status.external_runtime.unwrap().id, old.id);
                assert!(status.active.is_none());
            } else {
                assert!(status.external_runtime.is_none());
                assert_eq!(status.active.unwrap().version, "v1");
                assert_eq!(
                    error.presentation().mutation_state,
                    crate::MutationState::Committed
                );
                assert_eq!(
                    error.presentation().presentation_key,
                    "managed_route_committed"
                );
            }
            let recovered = build_service(library.clone(), provider);
            recovered.recover_pending_operations().unwrap();
            recovered.recover_pending_operations().unwrap();
            let status = library
                .status("portable-fixture", ReleaseChannel::Stable)
                .unwrap();
            assert!(
                status.external_runtime.is_none(),
                "remaining journals: {:?}",
                OperationStore::new(library.clone()).all().unwrap()
            );
            assert_eq!(status.active.unwrap().version, "v1");
            assert!(OperationStore::new(library).all().unwrap().is_empty());
            assert_eq!(
                fs::read(old.path.join("save.dat")).unwrap(),
                b"external player progress"
            );
        }
    }

    #[tokio::test]
    async fn route_change_refuses_changed_registration_new_core_data_and_unowned_output() {
        for change in ["registration", "data", "unowned-output"] {
            struct ChangeBeforeCommit {
                library: Library,
                change: &'static str,
            }
            impl LifecycleFaultInjector for ChangeBeforeCommit {
                fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                    if point == LifecycleFaultPoint::InstallPublished {
                        if self.change == "data" {
                            let directory = self.library.user_dir("portable-fixture");
                            fs::create_dir_all(&directory)?;
                            fs::write(directory.join("retained-save"), b"keep old Core data")?;
                        } else if self.change == "unowned-output" {
                            let root = self
                                .library
                                .output_roots()?
                                .into_iter()
                                .find(|root| root.port_id == "portable-fixture")
                                .unwrap();
                            fs::write(
                                root.path.join("unrelated-player-file"),
                                b"keep unrelated output",
                            )?;
                        } else {
                            self.library.connection()?.execute("UPDATE external_runtime_registrations SET record_json=json_set(record_json,'$.registered_at',registered_at+1) WHERE port_id='portable-fixture'", [])?;
                        }
                    }
                    Ok(())
                }
            }
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library.clone(), provider.clone());
            let old = register_external_copy(&service, &temporary.path().join("external"));
            let output = temporary.path().join("managed-output");
            service
                .set_output_directory("portable-fixture", &output)
                .unwrap();
            let authorization = route_authorization(&service).await;
            service.faults = Arc::new(ChangeBeforeCommit {
                library: library.clone(),
                change,
            });
            assert!(
                service
                    .change_to_managed_runtime(
                        "portable-fixture",
                        None,
                        None,
                        &authorization.token,
                        |_| {}
                    )
                    .await
                    .is_err()
            );
            let status = library
                .status("portable-fixture", ReleaseChannel::Stable)
                .unwrap();
            assert!(status.active.is_none());
            assert_eq!(status.external_runtime.unwrap().id, old.id);
            let recovered = build_service(library.clone(), provider);
            // Recovery returns a report with the held journal; it must not retire
            // the changed registration or reinterpret newly appeared Core data.
            recovered.recover_pending_operations().unwrap();
            assert!(
                library
                    .status("portable-fixture", ReleaseChannel::Stable)
                    .unwrap()
                    .active
                    .is_none()
            );
            assert!(
                !OperationStore::new(library.clone())
                    .all()
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                fs::read(old.path.join("save.dat")).unwrap(),
                b"external player progress"
            );
            if change == "data" {
                assert_eq!(
                    fs::read(library.user_dir("portable-fixture").join("retained-save")).unwrap(),
                    b"keep old Core data"
                );
            } else if change == "unowned-output" {
                assert_eq!(
                    fs::read(output.join("unrelated-player-file")).unwrap(),
                    b"keep unrelated output"
                );
            }
        }
    }

    #[tokio::test]
    async fn route_change_sql_failure_rolls_back_registration_retirement_and_recovers() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let service = build_service(library.clone(), provider.clone());
        let old = register_external_copy(&service, &temporary.path().join("external"));
        let authorization = route_authorization(&service).await;
        library.connection().unwrap().execute_batch("CREATE TRIGGER refuse_test_install BEFORE INSERT ON installs BEGIN SELECT RAISE(ABORT, 'synthetic metadata failure'); END;").unwrap();
        let error = service
            .change_to_managed_runtime("portable-fixture", None, None, &authorization.token, |_| {})
            .await
            .unwrap_err();
        assert!(error.message.contains("synthetic metadata failure"));
        let status = library
            .status("portable-fixture", ReleaseChannel::Stable)
            .unwrap();
        assert_eq!(status.external_runtime.unwrap().id, old.id);
        assert!(status.active.is_none());
        library
            .connection()
            .unwrap()
            .execute_batch("DROP TRIGGER refuse_test_install;")
            .unwrap();
        let recovered = build_service(library.clone(), provider);
        recovered.recover_pending_operations().unwrap();
        assert!(
            library
                .status("portable-fixture", ReleaseChannel::Stable)
                .unwrap()
                .active
                .is_some()
        );
        assert_eq!(
            fs::read(old.path.join("save.dat")).unwrap(),
            b"external player progress"
        );
    }

    #[tokio::test]
    async fn route_change_review_rejects_overlap_retained_data_and_changed_release_consent() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let service = build_service(library.clone(), provider.clone());
        let old = register_external_copy(&service, &temporary.path().join("external"));
        assert!(
            service
                .preview_managed_route_change(
                    "portable-fixture",
                    None,
                    Some(&old.path.join("another-copy"))
                )
                .await
                .is_err()
        );
        let data = library.user_dir("portable-fixture");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("old-save"), b"retained data").unwrap();
        let review = service
            .preview_managed_route_change("portable-fixture", None, None)
            .await
            .unwrap();
        assert!(!review.permitted);
        assert!(review.reason.unwrap().contains("saved data"));
        assert!(
            service
                .authorize_managed_route_change(
                    "portable-fixture",
                    None,
                    None,
                    &review.preview_sha256
                )
                .await
                .is_err()
        );
        // The player deliberately preserves the file outside the Core store.
        fs::rename(
            data.join("old-save"),
            temporary.path().join("preserved-old-save"),
        )
        .unwrap();
        let authorization = route_authorization(&service).await;
        *provider.0.lock().unwrap() = server.release("v2", 2);
        assert!(
            service
                .change_to_managed_runtime(
                    "portable-fixture",
                    None,
                    None,
                    &authorization.token,
                    |_| {}
                )
                .await
                .is_err()
        );
        assert!(
            OperationStore::new(library.clone())
                .all()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            library
                .status("portable-fixture", ReleaseChannel::Stable)
                .unwrap()
                .external_runtime
                .unwrap()
                .id,
            old.id
        );
        assert_eq!(
            fs::read(temporary.path().join("preserved-old-save")).unwrap(),
            b"retained data"
        );
    }

    #[tokio::test]
    async fn route_change_cancellation_preserves_registration_without_publication() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let service = build_service(library.clone(), provider);
        let old = register_external_copy(&service, &temporary.path().join("external"));
        let authorization = route_authorization(&service).await;
        let error = service
            .change_to_managed_runtime(
                "portable-fixture",
                None,
                None,
                &authorization.token,
                |event| {
                    if matches!(event.event, crate::OperationEventKind::Started) {
                        service.request_cancellation(&event.operation_id).unwrap();
                    }
                },
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::Cancelled);
        let status = library
            .status("portable-fixture", ReleaseChannel::Stable)
            .unwrap();
        assert!(status.active.is_none());
        assert_eq!(status.external_runtime.unwrap().id, old.id);
        assert!(OperationStore::new(library).all().unwrap().is_empty());
        assert_eq!(
            fs::read(old.path.join("save.dat")).unwrap(),
            b"external player progress"
        );
    }

    #[tokio::test]
    async fn route_change_keeps_successful_commit_when_finishing_fails_after_active_state_changes()
    {
        struct FinishFailure(Library);
        impl LifecycleFaultInjector for FinishFailure {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::InstallMetadataCommitted {
                    // A disposable database fault changes the later readback and
                    // makes activity finalization fail after successful publication.
                    // It never removes either runtime's files.
                    self.0.connection()?.execute_batch(
                        "UPDATE port_settings SET active_install_id=NULL WHERE port_id='portable-fixture';
                         UPDATE activity_history SET cancellation_phase='preparing' WHERE operation='install' AND status='running';
                         CREATE TRIGGER refuse_test_route_finish BEFORE UPDATE OF cancellation_phase ON activity_history
                         WHEN NEW.cancellation_phase='finishing'
                         BEGIN SELECT RAISE(FAIL, 'synthetic post-publication finish failure'); END;"
                    )?;
                }
                Ok(())
            }
        }
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider);
        let old = register_external_copy(&service, &temporary.path().join("external"));
        let authorization = route_authorization(&service).await;
        service.faults = Arc::new(FinishFailure(library.clone()));
        let error = service
            .change_to_managed_runtime("portable-fixture", None, None, &authorization.token, |_| {})
            .await
            .unwrap_err();
        assert!(
            error
                .message
                .contains("synthetic post-publication finish failure"),
            "{error:?}"
        );
        assert_eq!(
            error.presentation().mutation_state,
            crate::MutationState::Committed
        );
        assert_eq!(
            error.details.get("committed_version").map(String::as_str),
            Some("v1")
        );
        assert!(error.presentation().summary.contains("was activated"));
        assert!(
            error
                .presentation()
                .summary
                .contains("current active state is not confirmed")
        );
        let status = library
            .status("portable-fixture", ReleaseChannel::Stable)
            .unwrap();
        assert!(status.active.is_none());
        assert!(status.external_runtime.is_none());
        let installs = library.all_installs().unwrap();
        assert_eq!(installs.len(), 1);
        assert!(installs[0].path.join("game.exe").is_file());
        assert!(OperationStore::new(library).all().unwrap().is_empty());
        assert_eq!(
            fs::read(old.path.join("save.dat")).unwrap(),
            b"external player progress"
        );
    }

    #[tokio::test]
    async fn route_change_keeps_known_commit_when_database_readback_is_unavailable() {
        struct InterruptReadback(PathBuf);
        impl LifecycleFaultInjector for InterruptReadback {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::InstallMetadataCommitted {
                    // Only this disposable fixture's closed database is moved.
                    // Keep the bytes and make reconnect fail until restored below.
                    fs::rename(
                        self.0.join("portcove.sqlite3"),
                        self.0.join("preserved.sqlite3"),
                    )?;
                    fs::create_dir(self.0.join("portcove.sqlite3"))?;
                    return Err(PortcoveError::state(
                        "synthetic loss of database access after commit",
                    ));
                }
                Ok(())
            }
        }
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        let old = register_external_copy(&service, &temporary.path().join("external"));
        let authorization = route_authorization(&service).await;
        service.faults = Arc::new(InterruptReadback(library.root().to_owned()));
        let result = service
            .change_to_managed_runtime("portable-fixture", None, None, &authorization.token, |_| {})
            .await;
        fs::remove_dir(library.root().join("portcove.sqlite3")).unwrap();
        fs::rename(
            library.root().join("preserved.sqlite3"),
            library.root().join("portcove.sqlite3"),
        )
        .unwrap();
        let error = result.unwrap_err();
        assert_eq!(
            error.presentation().mutation_state,
            crate::MutationState::Committed
        );
        assert_eq!(
            error.details.get("committed_version").map(String::as_str),
            Some("v1")
        );
        assert!(error.presentation().summary.contains("was activated"));
        assert!(
            error
                .presentation()
                .summary
                .contains("current active state is not confirmed")
        );
        let recovered = build_service(library.clone(), provider);
        recovered.recover_pending_operations().unwrap();
        assert_eq!(
            library
                .status("portable-fixture", ReleaseChannel::Stable)
                .unwrap()
                .active
                .unwrap()
                .version,
            "v1"
        );
        assert_eq!(
            fs::read(old.path.join("save.dat")).unwrap(),
            b"external player progress"
        );
    }
    #[tokio::test]
    async fn restore_review_safety_copy_matches_collection_and_filesystem_case_rules() {
        for changed_case in [false, true] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let service = build_service(library.clone(), provider);
            let install = service
                .install("portable-fixture", None, None, None, true, |_| {})
                .await
                .unwrap();
            fs::write(install.path.join("settings.ini"), b"backed up settings").unwrap();
            let backup = service.create_backup("portable-fixture").unwrap();
            fs::remove_file(install.path.join("settings.ini")).unwrap();
            let user = library.user_dir("portable-fixture");
            if changed_case {
                fs::rename(user.join("settings.ini"), user.join("case-change.tmp")).unwrap();
                fs::rename(user.join("case-change.tmp"), user.join("Settings.ini")).unwrap();
            }
            let canonical_name = if changed_case {
                "Settings.ini"
            } else {
                "settings.ini"
            };
            let distinct_coordinate = !user.join("settings.ini").exists();
            let preview = service
                .preview_backup_action("portable-fixture", &backup.id, BackupAction::Restore)
                .unwrap();
            assert!(preview.current_user_data_exists);
            assert_eq!(preview.safety_backup_will_be_created, distinct_coordinate);
            assert_eq!(
                fs::read(user.join(canonical_name)).unwrap(),
                b"backed up settings"
            );
            let authorization = service
                .authorize_backup_action(
                    "portable-fixture",
                    &backup.id,
                    BackupAction::Restore,
                    &preview.preview_sha256,
                )
                .unwrap();
            let result = service
                .restore_backup("portable-fixture", &backup.id, &authorization.token)
                .unwrap();
            assert_eq!(result.safety_backup.is_some(), distinct_coordinate);
            if let Some(safety) = result.safety_backup {
                assert_eq!(
                    fs::read(safety.path.join("data").join(canonical_name)).unwrap(),
                    b"backed up settings"
                );
            }
            assert_eq!(
                fs::read(install.path.join("settings.ini")).unwrap(),
                b"backed up settings"
            );
        }
    }

    #[tokio::test]
    async fn restore_review_collects_runtime_progress_after_consent_and_keeps_a_safety_backup() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let service = build_service(library.clone(), provider);
        let install = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        fs::write(install.path.join("settings.ini"), b"old saved choices").unwrap();
        let backup = service.create_backup("portable-fixture").unwrap();
        let user = library.user_dir("portable-fixture");
        fs::remove_dir_all(&user).unwrap();
        fs::write(install.path.join("settings.ini"), b"new prelaunch choices").unwrap();
        let preview = service
            .preview_backup_action("portable-fixture", &backup.id, BackupAction::Restore)
            .unwrap();
        assert!(preview.current_user_data_exists && preview.safety_backup_will_be_created);
        assert!(
            !user.exists(),
            "preview must not collect or create canonical data"
        );
        assert!(
            service
                .restore_backup("portable-fixture", &backup.id, "invalid consent")
                .is_err()
        );
        assert!(!user.exists(), "failed consent must not collect data");
        let authorization = service
            .authorize_backup_action(
                "portable-fixture",
                &backup.id,
                BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        let result = service
            .restore_backup("portable-fixture", &backup.id, &authorization.token)
            .unwrap();
        assert_eq!(
            fs::read(result.safety_backup.unwrap().path.join("data/settings.ini")).unwrap(),
            b"new prelaunch choices"
        );
        assert_eq!(
            fs::read(user.join("settings.ini")).unwrap(),
            b"old saved choices"
        );
        assert_eq!(
            fs::read(install.path.join("settings.ini")).unwrap(),
            b"old saved choices"
        );
        assert!(!install.path.join(LAUNCH_MARKER).exists());
    }

    #[tokio::test]
    async fn restore_review_abandons_a_stale_prepared_copy_before_recovery_can_publish_it() {
        struct ChangeDuringPreparation {
            path: PathBuf,
        }
        impl LifecycleFaultInjector for ChangeDuringPreparation {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::RestorePrepared {
                    fs::write(&self.path, b"changed during restore preparation")?;
                }
                Ok(())
            }
        }
        for change in ["runtime", "canonical"] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library.clone(), provider.clone());
            let install = service
                .install("portable-fixture", None, None, None, true, |_| {})
                .await
                .unwrap();
            fs::write(install.path.join("settings.ini"), b"old backup choices").unwrap();
            let backup = service.create_backup("portable-fixture").unwrap();
            fs::write(install.path.join("settings.ini"), b"current choices").unwrap();
            let user = library.user_dir("portable-fixture");
            let path = if change == "runtime" {
                install.path.join("settings.ini")
            } else {
                user.join("settings.ini")
            };
            let preview = service
                .preview_backup_action("portable-fixture", &backup.id, BackupAction::Restore)
                .unwrap();
            let authorization = service
                .authorize_backup_action(
                    "portable-fixture",
                    &backup.id,
                    BackupAction::Restore,
                    &preview.preview_sha256,
                )
                .unwrap();
            service.faults = Arc::new(ChangeDuringPreparation { path: path.clone() });
            let error = service
                .restore_backup("portable-fixture", &backup.id, &authorization.token)
                .unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::Conflict);
            assert_eq!(
                fs::read(&path).unwrap(),
                b"changed during restore preparation"
            );
            assert!(
                OperationStore::new(library.clone())
                    .all()
                    .unwrap()
                    .is_empty()
            );
            assert!(
                service
                    .list_backups("portable-fixture")
                    .unwrap()
                    .backups
                    .iter()
                    .any(|row| fs::read(row.path.join("data/settings.ini")).unwrap()
                        == b"current choices")
            );
            let recovered = build_service(library.clone(), provider);
            recovered.recover_pending_operations().unwrap();
            assert_eq!(
                fs::read(&path).unwrap(),
                b"changed during restore preparation"
            );
            assert!(
                OperationStore::new(library.clone())
                    .all()
                    .unwrap()
                    .is_empty()
            );
        }
    }

    #[tokio::test]
    async fn restore_review_refuses_changed_runtime_canonical_or_active_identity_before_collection()
    {
        for change in ["runtime", "canonical", "active"] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let service = build_service(library.clone(), provider);
            let mut install = service
                .install("portable-fixture", None, None, None, true, |_| {})
                .await
                .unwrap();
            fs::write(install.path.join("settings.ini"), b"backup choices").unwrap();
            let backup = service.create_backup("portable-fixture").unwrap();
            fs::write(install.path.join("settings.ini"), b"new runtime choices").unwrap();
            let user = library.user_dir("portable-fixture");
            let preview = service
                .preview_backup_action("portable-fixture", &backup.id, BackupAction::Restore)
                .unwrap();
            let authorization = service
                .authorize_backup_action(
                    "portable-fixture",
                    &backup.id,
                    BackupAction::Restore,
                    &preview.preview_sha256,
                )
                .unwrap();
            match change {
                "runtime" => {
                    fs::write(install.path.join("settings.ini"), b"changed after review").unwrap()
                }
                "canonical" => {
                    fs::write(user.join("settings.ini"), b"changed canonical after review").unwrap()
                }
                _ => {
                    install.installed_at += 1;
                    library.register_install(&install, true).unwrap();
                }
            }
            let canonical_before = fs::read(user.join("settings.ini")).unwrap();
            let runtime_before = fs::read(install.path.join("settings.ini")).unwrap();
            let error = service
                .restore_backup("portable-fixture", &backup.id, &authorization.token)
                .unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::Conflict);
            assert_eq!(
                fs::read(user.join("settings.ini")).unwrap(),
                canonical_before
            );
            assert_eq!(
                fs::read(install.path.join("settings.ini")).unwrap(),
                runtime_before
            );
            assert!(
                OperationStore::new(library.clone())
                    .all()
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                service
                    .list_backups("portable-fixture")
                    .unwrap()
                    .backups
                    .len(),
                1
            );
        }
    }

    #[tokio::test]
    async fn first_portable_play_preparation_preserves_edits_before_any_child_runs() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let service = build_service(library.clone(), provider);
        let install = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        fs::create_dir_all(library.user_dir("portable-fixture")).unwrap();
        fs::write(
            library.user_dir("portable-fixture").join("settings.ini"),
            b"original settings",
        )
        .unwrap();
        service
            .restore_user_data_to(
                service.catalog.port("portable-fixture").unwrap(),
                &install.path,
            )
            .unwrap();
        fs::write(
            install.path.join("settings.ini"),
            b"deliberate prelaunch settings",
        )
        .unwrap();
        fs::create_dir_all(install.path.join("saves")).unwrap();
        fs::write(
            install.path.join("saves/before-play.sav"),
            b"prelaunch data",
        )
        .unwrap();
        fs::write(install.path.join("shot_00001.png"), b"prelaunch capture").unwrap();
        let spec = service
            .prepare_launch_for_install(
                service.catalog.port("portable-fixture").unwrap(),
                &install,
                None,
                None,
            )
            .unwrap();
        assert_eq!(spec.executable, install.path.join("game.exe"));
        assert_eq!(
            fs::read(library.user_dir("portable-fixture").join("settings.ini")).unwrap(),
            b"deliberate prelaunch settings"
        );
        assert_eq!(
            fs::read(install.path.join("settings.ini")).unwrap(),
            b"deliberate prelaunch settings"
        );
        assert_eq!(
            fs::read(
                library
                    .user_dir("portable-fixture")
                    .join("saves/before-play.sav")
            )
            .unwrap(),
            b"prelaunch data"
        );
        assert!(!install.path.join(LAUNCH_MARKER).exists());
        assert_eq!(
            fs::read(library.user_dir("portable-fixture").join("shot_00001.png")).unwrap(),
            b"prelaunch capture"
        );
    }

    // Real catalog contracts and complete observed member coordinates, with
    // inert package bytes and synthetic originals. No upstream player is run.
    async fn assert_native_engine_adoption_lifecycle(id: &str) {
        let started = std::time::Instant::now();
        let phase = |name: &str| {
            eprintln!(
                "native-engine-adoption port_id={id} phase={name} elapsed_ms={}",
                started.elapsed().as_millis()
            )
        };
        phase("fixture-begin");
        let corpus: serde_json::Value = serde_json::from_str(include_str!(
            "../testdata/native-engine-adoption-2026-11-02.json"
        ))
        .unwrap();
        let case = corpus["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["port_id"] == id)
            .unwrap();
        let catalog = crate::test_fixture::retained_manual_dhewm3_catalog(id);
        let port = catalog.port(id).unwrap().clone();
        let disposable = case["disposable_probes"].as_array();
        if disposable.is_some() {
            assert!(crate::persistence::ready_staged_archive(&port));
        } else {
            assert_eq!(port.adapter, AdapterKind::NativePortable);
        }
        assert!(port.source_profile.is_none());
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let folder = case["runtime_folder"].as_str().unwrap();
        let executable = case["selected_executable"].as_str().unwrap();
        let members = case["immutable_members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|member| member.as_str().unwrap())
            .collect::<Vec<_>>();
        for path in &port.persistent_paths {
            let path = path.to_ascii_lowercase();
            for member in &members {
                let member = member.to_ascii_lowercase();
                assert!(
                    path != member
                        && !member.starts_with(&format!("{path}/"))
                        && !path.starts_with(&format!("{member}/")),
                    "{id}: persistent {path} overlaps observed immutable {member}"
                );
            }
        }
        let files = members
            .iter()
            .filter(|path| **path != executable)
            .map(|path| (*path, b"inert immutable companion".as_slice()))
            .collect::<Vec<_>>();
        let channel = port.channels[0];
        let include_fixture_texture = !port
            .reviewed_package_layouts
            .contains_key(&Platform::WindowsX86_64);
        let release = |version, revision| {
            let mut release = server.release_with_payload(
                version,
                revision,
                folder,
                executable,
                &files,
                include_fixture_texture,
            );
            release.channel = channel;
            release
        };
        let provider = Arc::new(Provider(Mutex::new(release("fixture-N", 1))));
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        service.replace_catalog_for_test(catalog.clone());
        phase("fixture-ready");
        phase("install-begin");
        let first = service
            .install(id, Some(channel), None, None, true, |_| {})
            .await
            .unwrap();
        phase("install-complete");
        let first_root = first.path.join(folder);
        let probes = if let Some(probes) = case["persistent_probes"].as_array() {
            probes
                .iter()
                .map(|path| path.as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        } else {
            port.persistent_paths
                .iter()
                .map(|path| {
                    if path.ends_with(".pk4") || path.ends_with(".pk3") {
                        path.clone()
                    } else {
                        format!("{path}/owned-original.pk3")
                    }
                })
                .collect::<Vec<_>>()
        };
        let contents = |path: &str| {
            case["persistent_contents"][path]
                .as_str()
                .map(str::as_bytes)
                .unwrap_or(b"owned synthetic original before Play")
        };
        for path in &probes {
            let destination = first_root.join(path);
            assert!(
                !destination.exists(),
                "{id}: original must be absent from runtime package: {path}"
            );
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::write(destination, contents(path)).unwrap();
        }
        let disposable = disposable
            .into_iter()
            .flatten()
            .map(|path| path.as_str().unwrap())
            .collect::<Vec<_>>();
        for path in &disposable {
            assert!(!first_root.join(path).exists(), "{id}: disposable {path}");
            fs::write(first_root.join(path), b"inert runtime diagnostic").unwrap();
        }
        let spec = service
            .prepare_launch_for_install(&port, &first, None, None)
            .unwrap();
        assert_eq!(spec.working_directory, first_root, "{id}");
        assert_eq!(spec.executable, first_root.join(executable), "{id}");
        assert_eq!(spec.arguments, port.launch_arguments, "{id}");
        for path in &probes {
            assert_eq!(
                fs::read(library.user_dir(id).join(path)).unwrap(),
                contents(path),
                "{id}: {path}"
            );
        }
        phase("backup-begin");
        let backup = if probes.is_empty() {
            let failure = service.create_backup(id).unwrap_err();
            assert_eq!(failure.code, crate::ErrorCode::NotFound, "{id}");
            assert!(
                failure.message.contains("no persistent data to back up"),
                "{id}: {failure}"
            );
            None
        } else {
            let backup = service.create_backup(id).unwrap();
            for path in &probes {
                assert_eq!(
                    fs::read(backup.path.join("data").join(path)).unwrap(),
                    contents(path),
                    "{id}: backup {path}"
                );
            }
            for path in &disposable {
                assert!(
                    !backup.path.join("data").join(path).exists(),
                    "{id}: backup {path}"
                );
            }
            Some(backup)
        };
        phase("backup-complete");
        if case["exercise_restore"] == true {
            let backup = backup.as_ref().expect("restore needs a backup");
            phase("reviewed-restore-begin");
            for path in &probes {
                fs::write(first_root.join(path), b"later owned data").unwrap();
            }
            let preview = service
                .preview_backup_action(id, &backup.id, BackupAction::Restore)
                .unwrap();
            assert!(preview.safety_backup_will_be_created, "{id}");
            assert!(
                service
                    .restore_backup(id, &backup.id, "invalid consent")
                    .is_err()
            );
            for path in &probes {
                assert_eq!(
                    fs::read(first_root.join(path)).unwrap(),
                    b"later owned data"
                );
            }
            let consent = service
                .authorize_backup_action(
                    id,
                    &backup.id,
                    BackupAction::Restore,
                    &preview.preview_sha256,
                )
                .unwrap();
            let restored = service
                .restore_backup(id, &backup.id, &consent.token)
                .unwrap();
            let safety = restored.safety_backup.unwrap();
            for path in &probes {
                assert_eq!(
                    fs::read(safety.path.join("data").join(path)).unwrap(),
                    b"later owned data"
                );
                assert_eq!(fs::read(first_root.join(path)).unwrap(), contents(path));
                assert_eq!(
                    fs::read(library.user_dir(id).join(path)).unwrap(),
                    contents(path)
                );
            }
        }
        phase("reviewed-restore-complete-or-not-applicable");
        phase("update-begin");
        *provider.0.lock().unwrap() = release("fixture-N+1", 2);
        assert!(
            service.check_update(id).await.unwrap().update_available,
            "{id}"
        );
        let second = service.update(id, None, None, true, |_| {}).await.unwrap();
        for path in &probes {
            assert_eq!(
                fs::read(second.path.join(folder).join(path)).unwrap(),
                contents(path),
                "{id}: update {path}"
            );
        }
        for path in &disposable {
            assert!(
                !second.path.join(folder).join(path).exists(),
                "{id}: update {path}"
            );
        }
        phase("update-complete");
        phase("rolling-stage-begin");
        // Rolling rebuilds also bind archive identity, not just a tag string.
        *provider.0.lock().unwrap() = release("fixture-N+1", 3);
        assert!(
            service.check_update(id).await.unwrap().update_available,
            "{id}"
        );
        let staged = service.update(id, None, None, false, |_| {}).await.unwrap();
        assert!(staged.staged, "{id}");
        service.activate_staged(id).unwrap();
        phase("rolling-activation-complete");
        let catalog = if matches!(
            id,
            "doom-3-classic-dhewm3" | "doom-3-resurrection-of-evil-classic-dhewm3"
        ) {
            let current = Catalog::embedded().unwrap();
            assert!(current.port(id).unwrap().source_profile.is_some());
            service.replace_catalog_for_test(current.clone());
            current
        } else {
            catalog
        };
        let previous = service.rollback(id).unwrap();
        assert_eq!(previous.id, second.id, "{id}");
        phase("rollback-complete");
        drop(service);
        let mut restarted = PortcoveService::with_provider(library.clone(), provider).unwrap();
        restarted.replace_catalog_for_test(catalog);
        phase("restart-complete");
        let retained = restarted.installed_port(&previous).unwrap();
        assert_eq!(retained.source_profile, port.source_profile, "{id}");
        assert_eq!(retained.persistent_paths, port.persistent_paths, "{id}");
        let spec = restarted
            .prepare_launch_for_install(&retained, &previous, None, None)
            .unwrap();
        assert_eq!(spec.working_directory, previous.path.join(folder), "{id}");
        for path in &probes {
            assert_eq!(
                fs::read(spec.working_directory.join(path)).unwrap(),
                contents(path),
                "{id}: retained rollback {path}"
            );
        }
        // An unknown runtime addition is never a wildcard data scope. It does
        // not hold removal (#5359): the removal review lists it before consent.
        let unknown = spec.working_directory.join("unknown-player-addition");
        fs::write(&unknown, b"keep for review").unwrap();
        let listed = restarted.preview_removal(id).unwrap();
        assert_eq!(listed.unknown_file_count, 1, "{id}");
        assert!(
            listed
                .unknown_files
                .iter()
                .any(|path| path.ends_with("unknown-player-addition")),
            "{id}: {:?}",
            listed.unknown_files
        );
        assert_eq!(fs::read(&unknown).unwrap(), b"keep for review");
        fs::rename(
            &unknown,
            temporary.path().join("retained-unknown-player-addition"),
        )
        .unwrap();
        phase("removal-begin");
        let preview = restarted.preview_removal(id).unwrap();
        let consent = restarted
            .authorize_removal(id, &preview.preview_sha256)
            .unwrap();
        restarted.remove(id, &consent.token).unwrap();
        for path in &probes {
            assert_eq!(
                fs::read(library.user_dir(id).join(path)).unwrap(),
                contents(path),
                "{id}: removal {path}"
            );
        }
        if let Some(backup) = backup {
            assert!(
                backup.path.exists(),
                "{id}: backup survives runtime removal"
            );
        }
        assert_eq!(
            fs::read(temporary.path().join("retained-unknown-player-addition")).unwrap(),
            b"keep for review"
        );
        phase("complete");
    }

    #[tokio::test]
    async fn native_engine_adoption_1878() {
        assert_native_engine_adoption_lifecycle("sdlpal-sdlpal").await;
    }

    include!("../testdata/managed-route-tests.generated.rs");

    #[test]
    fn managed_native_declaration_inventory() {
        let declared = crate::test_fixture::route_enrollment()
            .into_iter()
            .filter(|case| case.managed_native)
            .map(|case| case.port_id)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            declared,
            DECLARED_MANAGED_ROUTE_TEST_IDS
                .iter()
                .map(|id| (*id).to_owned())
                .collect::<std::collections::BTreeSet<_>>()
        );
        assert_eq!(DECLARED_MANAGED_ROUTE_TEST_IDS.len(), declared.len());
    }
    #[tokio::test]
    async fn ready_staged_archive_observed_lifecycle_cases() {
        let corpus: serde_json::Value = serde_json::from_str(include_str!(
            "../testdata/native-engine-adoption-2026-11-02.json"
        ))
        .unwrap();
        let cases = corpus["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|case| case["disposable_probes"].as_array().is_some())
            .collect::<Vec<_>>();
        assert!(!cases.is_empty());
        for case in cases {
            assert_native_engine_adoption_lifecycle(case["port_id"].as_str().unwrap()).await;
        }
    }

    async fn assert_declarative_managed_native_route(id: &str) {
        let corpus: serde_json::Value = serde_json::from_str(include_str!(
            "../testdata/native-engine-adoption-2026-11-02.json"
        ))
        .unwrap();
        let case = crate::test_fixture::route_enrollment()
            .into_iter()
            .find(|case| case.port_id == id && case.managed_native)
            .unwrap();
        let observed = corpus["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["port_id"] == id)
            .expect("managed route needs independent accepted member observations");
        assert_eq!(
            observed["selected_executable"],
            case.prepared_player.executable
        );
        let expectations = crate::test_fixture::route_expectations();
        let expected = expectations
            .iter()
            .find(|row| row["port_id"] == id)
            .expect("managed route needs an independent launch expectation");
        let catalog = Catalog::embedded().unwrap();
        let port = catalog.port(id).unwrap();
        assert_eq!(
            serde_json::to_value(&port.launch_arguments).unwrap(),
            expected["managed_arguments"],
            "{id}: managed launch arguments"
        );
        assert_native_engine_adoption_lifecycle(id).await;
        eprintln!(
            "{}",
            serde_json::json!({"kind":"controlled-managed-route-lifecycle","port_id":id,"outcome":"passed","upstream_game_executed":false})
        );
    }

    #[tokio::test]
    async fn native_engine_adoption_2568() {
        assert_native_engine_adoption_lifecycle("doom-3-resurrection-of-evil-classic-dhewm3").await;
    }

    #[tokio::test]
    async fn native_engine_adoption_2565() {
        assert_native_engine_adoption_lifecycle(
            "doom-3-classic-dude-doom-3-unified-development-engine",
        )
        .await;
    }

    #[tokio::test]
    async fn native_engine_adoption_2566() {
        assert_native_engine_adoption_lifecycle(
            "doom-3-resurrection-of-evil-classic-dude-doom-3-unified-development-engine",
        )
        .await;
    }

    #[tokio::test]
    async fn native_engine_adoption_2592() {
        assert_native_engine_adoption_lifecycle("medal-of-honor-allied-assault-openmohaa").await;
    }

    #[tokio::test]
    async fn native_engine_adoption_2593() {
        assert_native_engine_adoption_lifecycle(
            "medal-of-honor-allied-assault-spearhead-openmohaa",
        )
        .await;
    }

    #[tokio::test]
    async fn native_engine_adoption_2594() {
        assert_native_engine_adoption_lifecycle(
            "medal-of-honor-allied-assault-breakthrough-openmohaa",
        )
        .await;
    }

    #[tokio::test]
    async fn native_engine_adoption_2611() {
        assert_native_engine_adoption_lifecycle(
            "star-wars-jedi-knight-ii-jedi-outcast-single-player-openjk-openjo",
        )
        .await;
    }

    #[tokio::test]
    async fn native_engine_adoption_2612() {
        assert_native_engine_adoption_lifecycle(
            "star-wars-jedi-knight-jedi-academy-single-player-and-multiplayer-openjk-openjo",
        )
        .await;
    }

    /// Design slice 5a (#9749), Windows counterpart of the Linux
    /// `native_tar_xz_tests::managed_install_across_demotion`: a managed
    /// install keeps its retained readiness, verification, rollback, a
    /// "no update" check and removal review after demotion to a registration
    /// route and after its port leaves the catalog (owner decision on #9749).
    /// Launch is checked through readiness only: this fixture's program is
    /// inert bytes, never started. Fixture only; created by the current Core
    /// install and update API.
    #[tokio::test]
    async fn managed_install_across_demotion_windows() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library, provider.clone());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        fs::create_dir_all(first.path.join("saves")).unwrap();
        fs::write(first.path.join("saves/progress.sav"), b"progress").unwrap();
        let outside = temporary.path().join("player documents");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("save.dat"), b"outside-folder save").unwrap();
        *provider.0.lock().unwrap() = server.release("v2", 2);
        let second = service.update(ID, None, None, true, |_| {}).await.unwrap();
        let registration = Catalog::from_json(
            &serde_json::json!({"schema_version":1,"source_profiles":[],"ports":[{
                "id":ID,"name":"Synthetic demoted listing",
                "summary":"Fixture only; generated registration definition shape",
                "project_url":"https://github.com/example/game","support_tier":"beta",
                "channels":["stable"],"platforms":["windows-x86-64"],
                "adapter":"staged-source-portable",
                "release":{"provider":"user-prepared","user_prepared":{"windows-x86-64":{
                    "trust":"user-selected","version":"user-managed","archive_name":"",
                    "archive_size":0,"archive_sha256":"","immutable_tree_sha256":"",
                    "executable":"","mutable_paths":[]
                }}}
            }]})
            .to_string(),
        )
        .unwrap();
        let without = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#).unwrap();
        let snapshot = || {
            [&first.path, &second.path, &outside]
                .map(|root| crate::test_fixture::directory_file_snapshot(root))
        };
        // As in the Linux test, one rollback each way under the managed
        // definition first, so the snapshot already includes any per-version
        // data markers the first version change writes.
        assert_eq!(service.rollback(ID).unwrap().id, first.id);
        assert_eq!(service.rollback(ID).unwrap().id, second.id);
        let files = snapshot();

        service.replace_catalog_for_test(registration.clone());
        let status = service.status(ID).unwrap();
        assert_eq!(status.active.unwrap().id, second.id);
        assert!(status.readiness.unwrap().launchable);
        assert!(service.verify(ID).unwrap().valid);
        assert_eq!(service.rollback(ID).unwrap().id, first.id);
        assert_eq!(service.rollback(ID).unwrap().id, second.id);
        assert!(!service.check_update(ID).await.unwrap().update_available);
        service.preview_removal(ID).unwrap();
        assert_eq!(snapshot(), files);

        service.replace_catalog_for_test(without);
        let status = service.status(ID).unwrap();
        assert_eq!(status.active.unwrap().id, second.id);
        assert!(status.readiness.unwrap().launchable);
        assert!(service.verify(ID).unwrap().valid);
        assert_eq!(service.rollback(ID).unwrap().id, first.id);
        assert_eq!(service.rollback(ID).unwrap().id, second.id);
        let check = service.check_update(ID).await.unwrap();
        assert!(!check.update_available);
        assert_eq!(check.release.version, second.version);
        assert!(check.release.asset.url.is_empty());
        service.preview_removal(ID).unwrap();
        assert_eq!(snapshot(), files);

        let removal = service.preview_removal(ID).unwrap();
        let consent = service
            .authorize_removal(ID, &removal.preview_sha256)
            .unwrap();
        service.remove(ID, &consent.token).unwrap();
        assert!(service.library.all_installs().unwrap().is_empty());
        assert_eq!(
            crate::test_fixture::directory_file_snapshot(&outside),
            files[2]
        );
    }

    #[tokio::test]
    async fn portable_update_rebuild_staging_and_rollback_preserve_declared_data() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let service = build_service(library, provider.clone());
        let first = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        for (path, content) in [
            ("data/original.rom", b"original".as_slice()),
            ("saves/progress.sav", b"progress"),
            ("mods/player.mod", b"mod"),
            ("settings.ini", b"settings"),
            ("shot_00001.png", b"screenshot"),
            ("vram_00001.png", b"VRAM capture"),
        ] {
            let destination = first.path.join(path);
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::write(destination, content).unwrap();
        }
        assert!(!first.path.join(LAUNCH_MARKER).exists());
        let backup = service.create_backup("portable-fixture").unwrap();
        for name in ["shot_00001.png", "vram_00001.png"] {
            assert_eq!(
                fs::read(backup.path.join("data").join(name)).unwrap(),
                fs::read(first.path.join(name)).unwrap()
            );
        }
        *provider.0.lock().unwrap() = server.release("v2", 2);
        assert!(
            service
                .check_update("portable-fixture")
                .await
                .unwrap()
                .update_available
        );
        let second = service
            .update("portable-fixture", None, None, true, |_| {})
            .await
            .unwrap();
        assert_ne!(second.id, first.id);
        assert!(first.path.exists());
        for path in [
            "data/original.rom",
            "saves/progress.sav",
            "mods/player.mod",
            "settings.ini",
            "shot_00001.png",
            "vram_00001.png",
        ] {
            assert_eq!(
                fs::read(first.path.join(path)).unwrap(),
                fs::read(second.path.join(path)).unwrap()
            );
        }
        fs::write(second.path.join("shot_00002.png"), b"current capture").unwrap();
        // Rebuilt tag: changed archive identity is an update even without a new version string.
        *provider.0.lock().unwrap() = server.release("v2", 3);
        assert!(
            service
                .check_update("portable-fixture")
                .await
                .unwrap()
                .update_available
        );
        let rebuilt = service
            .update("portable-fixture", None, None, false, |_| {})
            .await
            .unwrap();
        assert!(rebuilt.staged);
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            second.id
        );
        let active = service.activate_staged("portable-fixture").unwrap();
        assert_eq!(active.id, rebuilt.id);
        let restored = service.rollback("portable-fixture").unwrap();
        assert_eq!(restored.id, second.id);
        assert_eq!(
            fs::read(restored.path.join("saves/progress.sav")).unwrap(),
            b"progress"
        );
        for (name, expected) in [
            ("shot_00001.png", b"screenshot".as_slice()),
            ("vram_00001.png", b"VRAM capture"),
            ("shot_00002.png", b"current capture"),
        ] {
            assert_eq!(fs::read(active.path.join(name)).unwrap(), expected);
            assert_eq!(fs::read(restored.path.join(name)).unwrap(), expected);
        }
        assert_eq!(
            service.status("portable-fixture").unwrap().update_policy,
            UpdatePolicy::Notify
        );
    }
    #[tokio::test]
    async fn changed_runtime_unknown_files_and_failed_update_keep_usable_previous_version() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        let first = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        *provider.0.lock().unwrap() = server.release("v2", 2);
        fs::write(first.path.join("unknown-player-file.dll"), b"keep").unwrap();
        let error = service
            .update("portable-fixture", None, None, true, |_| {})
            .await
            .unwrap_err();
        assert!(error.message.contains("unrecognized programs"));
        assert_eq!(
            error.presentation().presentation_key,
            "portable_runtime_modified"
        );
        assert!(error.presentation().summary.contains("Back up"));
        assert!(service.preview_removal("portable-fixture").is_err());
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            first.id
        );
        fs::rename(
            first.path.join("unknown-player-file.dll"),
            temporary.path().join("preserved-player-file"),
        )
        .unwrap();
        struct Interrupt;
        impl LifecycleFaultInjector for Interrupt {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::InstallPublished {
                    Err(PortcoveError::state(
                        "fixture interruption after publication",
                    ))
                } else {
                    Ok(())
                }
            }
        }
        service.faults = Arc::new(Interrupt);
        assert!(
            service
                .update("portable-fixture", None, None, true, |_| {})
                .await
                .is_err()
        );
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            first.id
        );
        let recovered = build_service(library, provider);
        recovered.recover_pending_operations().unwrap();
        assert_eq!(
            recovered
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            first.id
        );
        recovered
            .update("portable-fixture", None, None, true, |_| {})
            .await
            .unwrap();
        assert_eq!(
            fs::read(temporary.path().join("preserved-player-file")).unwrap(),
            b"keep"
        );
        assert!(first.path.join("game.exe").exists());
    }

    #[tokio::test]
    async fn portable_launch_coordinates_cannot_reinterpret_retained_player_data() {
        for changed_field in ["launch_arguments", "launch_environment"] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library, provider.clone());
            let mut document = serde_json::to_value(catalog().document()).unwrap();
            document["ports"][0]["launch_arguments"] = serde_json::json!(["--data-dir", "data"]);
            document["ports"][0]["launch_environment"] =
                serde_json::json!({ "GAME_DATA_DIR": "data" });
            service.catalog = Catalog::from_json(&document.to_string()).unwrap();
            let first = service
                .install("portable-fixture", None, None, None, true, |_| {})
                .await
                .unwrap();
            fs::create_dir_all(first.path.join("data")).unwrap();
            fs::write(first.path.join("data/progress.sav"), b"keep progress").unwrap();
            *provider.0.lock().unwrap() = server.release("v2", 2);
            let second = service
                .update("portable-fixture", None, None, true, |_| {})
                .await
                .unwrap();
            assert_eq!(second.version, "v2");
            assert_eq!(
                fs::read(second.path.join("data/progress.sav")).unwrap(),
                b"keep progress"
            );

            document["ports"][0][changed_field] = if changed_field == "launch_arguments" {
                serde_json::json!(["--data-dir", "another-data-directory"])
            } else {
                serde_json::json!({ "GAME_DATA_DIR": "another-data-directory" })
            };
            service.catalog = Catalog::from_json(&document.to_string()).unwrap();
            *provider.0.lock().unwrap() = server.release("v3", 3);
            let failure = service
                .update("portable-fixture", None, None, true, |_| {})
                .await
                .unwrap_err();
            assert_eq!(
                failure.presentation().presentation_key,
                "portable_data_contract_changed",
                "{changed_field}"
            );
            let state = service.status("portable-fixture").unwrap();
            assert_eq!(state.active.unwrap().id, second.id, "{changed_field}");
            assert!(state.staged.is_none(), "{changed_field}");
            assert_eq!(
                fs::read(second.path.join("data/progress.sav")).unwrap(),
                b"keep progress"
            );
            assert_eq!(fs::read(second.path.join("package.txt")).unwrap(), [2]);
            assert!(first.path.join("game.exe").exists());
        }
    }

    #[tokio::test]
    async fn retained_portable_contract_checks_all_runtime_files_and_refuses_data_reinterpretation()
    {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library, provider.clone());
        let first = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        fs::write(first.path.join("package.txt"), b"locally modified").unwrap();
        let qualification = service.installed_mutability_qualification(&first).unwrap();
        assert!(
            Installer::new(service.library.clone())
                .unwrap()
                .verify_critical(&first, &qualification)
                .is_err()
        );
        assert!(
            service
                .update("portable-fixture", None, None, true, |_| {})
                .await
                .is_err()
        );
        fs::write(first.path.join("package.txt"), [1]).unwrap();
        fs::create_dir_all(first.path.join("saves")).unwrap();
        fs::write(first.path.join("saves/progress.sav"), b"keep progress").unwrap();
        *provider.0.lock().unwrap() = server.release("v2", 2);
        let mut document = serde_json::to_value(catalog().document()).unwrap();
        document["ports"][0]["persistent_paths"] =
            serde_json::json!(["Save", "data", "mods", "settings.ini"]);
        service.catalog = Catalog::from_json(&document.to_string()).unwrap();
        let failure = service
            .update("portable-fixture", None, None, true, |_| {})
            .await
            .unwrap_err();
        assert!(failure.message.contains("player data"));
        assert_eq!(
            failure.presentation().presentation_key,
            "portable_data_contract_changed"
        );
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            first.id
        );
        assert_eq!(
            fs::read(first.path.join("saves/progress.sav")).unwrap(),
            b"keep progress"
        );
    }

    #[tokio::test]
    async fn portable_platform_hints_and_post_stage_refusal_preserve_current_state() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library, provider.clone());
        let first = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        fs::create_dir_all(first.path.join("saves")).unwrap();
        fs::write(first.path.join("saves/progress.sav"), b"keep progress").unwrap();
        service.catalog =
            Catalog::from_json(r#"{"schema_version":1,"source_profiles":[],"ports":[]}"#).unwrap();
        service
            .collect_active_user_data_if_launched("portable-fixture")
            .unwrap();
        assert_eq!(
            fs::read(
                service
                    .library
                    .user_dir("portable-fixture")
                    .join("saves/progress.sav")
            )
            .unwrap(),
            b"keep progress"
        );
        let mut document = serde_json::to_value(catalog().document()).unwrap();
        document["ports"][0]["platforms"] = serde_json::json!(["windows-x86-64", "linux-x86-64"]);
        document["ports"][0]["executable_hints"]["linux-x86-64"] = serde_json::json!(["game"]);
        document["ports"][0]["release"]["asset_hints"]["linux-x86-64"] =
            serde_json::json!(["linux", "x64"]);
        service.catalog = Catalog::from_json(&document.to_string()).unwrap();
        *provider.0.lock().unwrap() = server.release("v2", 2);
        let staged = service
            .update("portable-fixture", None, None, false, |_| {})
            .await
            .unwrap();
        assert!(staged.staged);
        fs::write(
            first.path.join("unknown-player-file.dll"),
            b"preserve this addition",
        )
        .unwrap();
        let failure = service
            .activate_staged("portable-fixture")
            .unwrap_err()
            .report();
        assert_eq!(
            failure.presentation.presentation_key,
            "portable_runtime_modified"
        );
        assert_ne!(
            failure.presentation.mutation_state,
            crate::MutationState::NoChanges
        );
        let state = service.status("portable-fixture").unwrap();
        assert_eq!(state.active.unwrap().id, first.id);
        assert_eq!(state.staged.unwrap().id, staged.id);
        assert_eq!(
            fs::read(first.path.join("unknown-player-file.dll")).unwrap(),
            b"preserve this addition"
        );
        fs::remove_file(first.path.join("unknown-player-file.dll")).unwrap();
        let second = service.activate_staged("portable-fixture").unwrap();
        assert_eq!(second.id, staged.id);
        assert_eq!(
            fs::read(second.path.join("saves/progress.sav")).unwrap(),
            b"keep progress"
        );
        document["ports"][0]["executable_hints"]["windows-x86-64"] =
            serde_json::json!(["different.exe"]);
        service.catalog = Catalog::from_json(&document.to_string()).unwrap();
        *provider.0.lock().unwrap() = server.release("v3", 3);
        let failure = service
            .update("portable-fixture", None, None, true, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            failure.presentation().presentation_key,
            "portable_data_contract_changed"
        );
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            second.id
        );
    }

    fn ready_persistence_catalog(expanded: bool, distinct_release_authority: bool) -> Catalog {
        let mut document = serde_json::to_value(catalog().authoritative_document()).unwrap();
        document["ports"][0]["adapter"] = serde_json::json!("staged-source-portable");
        if expanded {
            document["ports"][0]["persistent_paths"]
                .as_array_mut()
                .unwrap()
                .extend([
                    serde_json::json!("campaign.dat"),
                    serde_json::json!("campaign.tmp"),
                ]);
        }
        if distinct_release_authority {
            // A successor's acquisition authority keeps the old installation's
            // persistence scope retained. Descriptive metadata cannot provide
            // that boundary; the inert provider supplies both fixture releases.
            document["ports"][0]["release"]["repository"] =
                serde_json::json!("example/successor-game");
        }
        let catalog = Catalog::from_json(&document.to_string()).unwrap();
        assert!(crate::persistence::ready_staged_archive(
            catalog.port("portable-fixture").unwrap()
        ));
        catalog
    }

    #[test]
    fn mmx2_diagnostic_package_has_exact_source_admission_and_retains_older_bindings() {
        let port = crate::test_fixture::v26_diagnostic_port("mega-man-x2-snes-recomp");
        let release = &port.release.direct[&Platform::WindowsX86_64];
        let contract = crate::test_fixture::v26_diagnostic_contract(&port.id);
        assert_eq!(release.version, "v0.2.2");
        assert!(contract.applies_to_release(&release.version, &release.sha256));
        assert!(!contract.applies_to_release(&release.version, &"a".repeat(64)));
        assert!(!contract.applies_to_release("unreviewed-version", &release.sha256));
        for (version, sha256) in [
            (
                "v0.1.4",
                "17629394f1e5704c962d4cff0d6bebe15b0a19f34e9aa690536f7a57dfdb3e07",
            ),
            (
                "v0.1.5",
                "dcfc7bee4e817cff7fd95c315800732ab4cc877df1c5225afd314585eac9494d",
            ),
        ] {
            assert!(contract.applies_to_release(version, sha256));
        }
        assert!(crate::persistence::requires_fresh_direct_data_guard(&port));
    }

    #[test]
    fn sonic1_diagnostic_package_has_exact_source_admission_and_retains_older_bindings() {
        let port = crate::test_fixture::v26_diagnostic_port("sonic-the-hedgehog-recomp");
        let release = &port.release.direct[&Platform::WindowsX86_64];
        let contract = crate::test_fixture::v26_diagnostic_contract(&port.id);
        assert_eq!(release.version, "v0.8.3");
        assert_eq!(
            release.sha256,
            "54c73309c7bda1d030e4e8d4f3ec2108763ed2c539e275688fcfa602b6ceec38"
        );
        assert!(contract.applies_to_release(&release.version, &release.sha256));
        assert!(!contract.applies_to_release(&release.version, &"a".repeat(64)));
        assert!(!contract.applies_to_release("unreviewed-version", &release.sha256));
        for (version, sha256) in [
            (
                "v0.6.0",
                "78fc4b14de5f232d345ad54bbf2561ece68e4353eb9f3161d4846d829285be40",
            ),
            (
                "v0.7.3",
                "082cfb48e1d35a5ae05f054ad663e4eee46b21e5d920ec7e7d6628bce32a3fc8",
            ),
        ] {
            assert!(contract.applies_to_release(version, sha256));
        }
        assert!(port.persistent_paths.iter().any(|path| path == "logs"));
        assert!(crate::persistence::requires_fresh_direct_data_guard(&port));
    }

    fn diagnostic_scope_fixture(id: &str, current: bool, original: &[u8]) -> Catalog {
        // Retain exact historical definitions independently of the evolving catalog.
        // Only source authority is substituted with inert first-party bytes.
        let port: PortDefinition = if current {
            crate::test_fixture::v26_diagnostic_port(id)
        } else {
            serde_json::from_str(match id {
                "sonic-the-hedgehog-recomp" => {
                    include_str!("../../tests/fixtures/sonic1-073-historical.json")
                }
                "mega-man-x2-snes-recomp" => {
                    include_str!("../../tests/fixtures/mmx2-015-historical.json")
                }
                "super-metroid-recomp" => {
                    include_str!("../../tests/fixtures/super-metroid-0312-historical.json")
                }
                _ => panic!("unknown diagnostic scope fixture"),
            })
            .unwrap()
        };
        diagnostic_port_fixture(port, original)
    }

    fn diagnostic_port_fixture(mut port: PortDefinition, original: &[u8]) -> Catalog {
        // Match the actual presentation label; only the private source bytes
        // change. Schema-1 fixtures use the existing legacy guide projection.
        if let Some(guide) = port
            .presentation
            .as_mut()
            .and_then(|p| p.manual_setup.as_mut())
        {
            *guide = guide.legacy();
        }
        let profile = port.source_profile.clone().unwrap();
        let label = Catalog::embedded()
            .unwrap()
            .source_profile(&profile)
            .unwrap()
            .label
            .clone();
        let hash = hex::encode(Sha256::digest(original));
        let source_name = port.runtime_source_filename.clone().unwrap();
        let extension = Path::new(&source_name)
            .extension()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        port.runtime_source_hashes.insert(source_name, hash.clone());
        Catalog::from_json(
            &serde_json::json!({
                "schema_version": 1,
                "source_profiles": [{"id": profile, "label": label,
                    "kind": "file", "accepted_extensions": [extension], "accepted_sha256": [hash]}],
                "ports": [port]
            })
            .to_string(),
        )
        .unwrap()
    }

    fn compatible_archive_fixture_catalog(
        embedded: &Catalog,
        mut port: PortDefinition,
        original: &[u8],
    ) -> Catalog {
        // Keep the selected port's authored policy and complete source graph.
        // An unindexed runtime retains this document in its installed contract.
        // Unrelated titles only make each backup and restore reprocess that data.
        let mut document = embedded.authoritative_document();
        let sources = document.source_catalog.as_mut().unwrap();
        sources
            .contracts
            .retain(|contract| contract.port_id == port.id);
        sources
            .qualification
            .retain(|record| record.scope.port_id == port.id);
        sources.identities.retain(|identity| {
            port.source_profile.as_ref() == Some(&identity.id)
                || port.bios_source_profile.as_ref() == Some(&identity.id)
                || sources
                    .contracts
                    .iter()
                    .any(|contract| contract.profile_id == identity.id)
        });

        let Some(profile) = port.source_profile.clone() else {
            document.ports = vec![port];
            return Catalog::from_document(document).unwrap();
        };
        // The fixture uses a checked loopback release and controlled original
        // bytes. Keep the route's ordinary schema-3 source-policy gate.
        port.managed_acquisition_hold = None;
        let hash = hex::encode(Sha256::digest(original));
        port.runtime_source_hashes
            .insert(port.runtime_source_filename.clone().unwrap(), hash.clone());
        document.ports = vec![port];
        let mut json = serde_json::to_value(document).unwrap();
        let identity = json["source_catalog"]["identities"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|identity| identity["id"] == profile)
            .unwrap();
        for variant in identity["variants"].as_array_mut().unwrap() {
            for representation in variant["representations"].as_array_mut().unwrap() {
                representation["identities"] = serde_json::json!([
                    {"scope": "original-file", "sha1": null, "sha256": hash, "crc32": null}
                ]);
            }
        }
        Catalog::from_json(&json.to_string()).unwrap()
    }

    #[tokio::test]
    async fn compatible_archive_progression_mega_man_x2() {
        assert_compatible_archive_progression(
            "mega-man-x2-snes-recomp",
            "MegaManX2SNESRecomp.exe",
            "MegaManX2SNESRecomp-windows-x64-",
            "config.ini",
            "saves/save1.sav",
            None,
            &[],
        )
        .await;
    }

    #[tokio::test]
    async fn compatible_archive_progression_sonic() {
        assert_compatible_archive_progression(
            "sonic-the-hedgehog-recomp",
            "SonicTheHedgehogRecomp.exe",
            "SonicTheHedgehogRecomp-windows-x64-",
            "settings.ini",
            "native_save_1.bin",
            None,
            &[],
        )
        .await;
    }

    /// The current definition appends three settings files to the policy an
    /// existing installation was created with. Update, rollback, restore and
    /// a fresh copy beside it cross that additive successor transition.
    #[tokio::test]
    async fn compatible_archive_progression_sonic_additive_settings() {
        assert_compatible_archive_progression(
            "sonic-the-hedgehog-recomp",
            "SonicTheHedgehogRecomp.exe",
            "SonicTheHedgehogRecomp-windows-x64-",
            "settings.ini",
            "native_save_1.bin",
            None,
            &[
                "sonic1-sound.ini",
                "sonic1-bug-fixes.ini",
                "sonic1-easy-access.ini",
            ],
        )
        .await;
    }

    #[tokio::test]
    async fn compatible_archive_progression_super_metroid() {
        assert_compatible_archive_progression(
            "super-metroid-recomp",
            "SuperMetroidSNESRecomp.exe",
            "supermetroid-",
            "config.ini",
            "saves/save1.sav",
            Some("saves/save.srm"),
            &[],
        )
        .await;
    }

    #[tokio::test]
    async fn compatible_archive_progression_winback() {
        assert_compatible_archive_progression(
            "retropulse03-winback-n64recomp",
            "WinBackRecompiled.exe",
            "WinBackRecompiled-",
            "settings.json",
            "saves/checkpoints/mission-1.bin",
            Some("saves/controller_pak_1.bin"),
            &[],
        )
        .await;
    }

    async fn assert_compatible_archive_progression(
        id: &'static str,
        executable: &'static str,
        prefix: &'static str,
        settings: &'static str,
        state: &'static str,
        sram: Option<&'static str>,
        added: &'static [&'static str],
    ) {
        let started = std::time::Instant::now();
        let client_path = std::env::current_exe().unwrap();
        let client_sha256 =
            crate::external_runtime::hash_stable_regular(&client_path, 1024 * 1024 * 1024, &|| {
                Ok(())
            })
            .unwrap()
            .0;
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let embedded = Catalog::embedded().unwrap();
        let declared = embedded.port(id).unwrap().clone();
        assert_eq!(declared.release.provider, ReleaseSource::Github);
        assert!(declared.release.direct.is_empty());
        assert_eq!(
            declared.executable_hints[&Platform::WindowsX86_64],
            [executable]
        );
        let original = b"lawful fixed first-party original fixture";
        let fixed = compatible_archive_fixture_catalog(&embedded, declared.clone(), original);
        let definition = serde_json::to_vec(&fixed.authoritative_document()).unwrap();
        eprintln!(
            "compatible release fixture {id}: {} retained definition bytes at {:?}",
            definition.len(),
            started.elapsed()
        );
        let definition_sha256 = hex::encode(Sha256::digest(&definition));
        // The structural predecessor an existing installation was created with.
        let predecessor = (!added.is_empty()).then(|| {
            let current = fixed.port(id).unwrap();
            let predecessor = crate::archive_data::additive_predecessors(current)
                .into_iter()
                .find(|p| p.persistent_paths.len() + added.len() == current.persistent_paths.len())
                .expect("the current definition only appends these settings files");
            assert_eq!(
                crate::archive_data::added_paths(&predecessor, current)
                    .unwrap()
                    .unwrap(),
                added
            );
            predecessor
        });
        let creating = match &predecessor {
            Some(port) => {
                let mut document = serde_json::to_value(fixed.authoritative_document()).unwrap();
                let index = document["ports"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .position(|p| p["id"] == id)
                    .unwrap();
                document["ports"][index] = serde_json::to_value(port).unwrap();
                Catalog::from_json(&document.to_string()).unwrap()
            }
            None => fixed.clone(),
        };
        let package = |version: &str, revision| {
            let mut release = server.release_with_reviewed_layout(version, revision, executable);
            release.asset.name = if id == "super-metroid-recomp" {
                format!("{prefix}{version}-windows-x64.zip")
            } else if id == "retropulse03-winback-n64recomp" {
                format!("{prefix}{version}-Windows-x64.zip")
            } else {
                format!("{prefix}{version}.zip")
            };
            release
        };
        // The real provider resolves controlled upstream API and checksum
        // responses. Only the upstream producer's observed facts may change.
        let published = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
        let checksum = Arc::new(Mutex::new(String::new()));
        let api_published = published.clone();
        let api_checksum = checksum.clone();
        let repository_path = format!("/repos/{}", declared.release.repository);
        let releases_path = format!("{repository_path}/releases?");
        let (api_root, api_requests, api_server) = crate::test_http::serve_routed_http_with_budget(
            128,
            Duration::from_secs(900),
            move |request| {
                let path = request
                    .split_whitespace()
                    .nth(1)
                    .expect("fixture request path");
                let body = if path == repository_path {
                    serde_json::json!({"id":1100,"archived":false}).to_string()
                } else if path.starts_with(&releases_path) {
                    serde_json::to_string(&*api_published.lock().unwrap()).unwrap()
                } else if path == "/checksums.txt" {
                    api_checksum.lock().unwrap().clone()
                } else {
                    panic!("unexpected dynamic provider request: {path}");
                };
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            },
        );
        let release_metadata = |release: &ResolvedRelease, identity: u64, sidecar: bool| {
            let mut assets = vec![serde_json::json!({
                "id":identity * 10, "name":release.asset.name,
                "browser_download_url":release.asset.url, "size":release.asset.size,
                "digest":if sidecar { None } else { Some(format!("sha256:{}", release.asset.sha256)) }
            })];
            if sidecar {
                let body = format!("{}  {}\n", release.asset.sha256, release.asset.name);
                *checksum.lock().unwrap() = body.clone();
                assets.push(serde_json::json!({"id":identity*10+1,"name":"checksums.txt",
                    "browser_download_url":format!("{api_root}/checksums.txt"),"size":body.len(),"digest":null}));
            }
            serde_json::json!({"id":identity,"tag_name":release.version,"draft":false,
                "prerelease":false,"published_at":null,"assets":assets})
        };
        let first_release = package("fixture-n", 1);
        *published.lock().unwrap() = vec![release_metadata(&first_release, 1, false)];
        let mut provider =
            Arc::new(crate::GithubReleaseProvider::with_api_root(api_root.clone()).unwrap());
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        service.replace_catalog_for_test(creating.clone());
        struct Trace(std::time::Instant);
        impl LifecycleFaultInjector for Trace {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                eprintln!(
                    "compatible release phase {point:?} at {:?}",
                    self.0.elapsed()
                );
                Ok(())
            }
        }
        service.faults = Arc::new(Trace(started));
        let source = temporary.path().join(if id.starts_with("sonic-") {
            "owned.bin"
        } else {
            "owned.sfc"
        });
        fs::write(&source, original).unwrap();
        if let Some(profile) = &declared.source_profile {
            service.register_source(profile, &source).unwrap();
        }
        let first = service
            .install(id, None, None, None, true, |_| {})
            .await
            .unwrap();
        let launch = service.prepare_launch(id, None).unwrap();
        if id == "retropulse03-winback-n64recomp" {
            assert_eq!(launch.environment["RECOMPLAUNCHER"], "1");
            fs::write(first.path.join("winback.us.z64"), original).unwrap();
        }
        fs::write(first.path.join(settings), b"player settings from N").unwrap();
        fs::create_dir_all(first.path.join(state).parent().unwrap()).unwrap();
        fs::write(first.path.join(state), b"N-only host snapshot").unwrap();
        if let Some(sram) = sram {
            fs::write(first.path.join(sram), b"conventional guest SRAM").unwrap();
        }
        let predecessor_backup = service.create_backup(id).unwrap();
        // The predecessor runtime already wrote the newly declared settings
        // file; its policy leaves it in this copy only.
        for path in added {
            fs::write(first.path.join(path), b"runtime-only settings").unwrap();
        }
        if !added.is_empty() {
            let successor = fixed.port(id).unwrap();
            let canonical = library.user_dir(id).join(added[0]);
            // Differing runtime and canonical copies wait for the player.
            fs::write(&canonical, b"a different saved copy").unwrap();
            let held = service
                .require_portable_transition(&first, successor)
                .unwrap_err();
            assert_eq!(held.details.get("path").map(String::as_str), Some(added[0]));
            fs::remove_file(&canonical).unwrap();
            service
                .require_portable_transition(&first, successor)
                .unwrap();
            // A path the predecessor package ships is never adopted.
            let mut member = successor.clone();
            member.persistent_paths.push("package.txt".into());
            member
                .archive_data_compatibility_v1
                .as_mut()
                .unwrap()
                .shared_paths
                .push("package.txt".into());
            assert!(
                crate::archive_data::added_paths(successor, &member)
                    .unwrap()
                    .is_some()
            );
            assert!(
                service
                    .require_portable_transition(&first, &member)
                    .is_err(),
                "a predecessor package member cannot become shared data"
            );
            assert!(!library.user_dir(id).join("package.txt").exists());
        }
        let next_release = package("fixture-next", 2);
        let next_metadata = release_metadata(&next_release, 2, true);
        let mut held = next_metadata.clone();
        let mut duplicate = held["assets"][0].clone();
        duplicate["id"] = serde_json::json!(99);
        held["assets"].as_array_mut().unwrap().push(duplicate);
        *published.lock().unwrap() = vec![held];
        // A normal client restart keeps the same compiled binary, authored
        // definition and library, without altering the five-minute provider
        // cache or reaching into its private state to fabricate expiry.
        provider = Arc::new(crate::GithubReleaseProvider::with_api_root(api_root.clone()).unwrap());
        service = PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        service.replace_catalog_for_test(fixed.clone());
        service.faults = Arc::new(Trace(started));
        let held = service.check_update(id).await.unwrap_err();
        assert_eq!(held.code, crate::ErrorCode::Conflict);
        assert_eq!(service.status(id).unwrap().active.unwrap().id, first.id);
        assert!(service.status(id).unwrap().staged.is_none());
        *published.lock().unwrap() = vec![next_metadata];
        let update = service.check_update(id).await.unwrap();
        assert_eq!(update.release.version, "fixture-next");
        assert_eq!(update.release.asset.sha256, next_release.asset.sha256);
        assert!(update.update_available);
        if declared.source_profile.is_some() {
            let source_contract = fixed
                .source_catalog()
                .unwrap()
                .contracts
                .iter()
                .find(|c| c.port_id == id)
                .unwrap();
            assert!(
                source_contract
                    .applies_to_release(&update.release.version, &update.release.asset.sha256),
                "the unchanged reusable source policy must cover the newly resolved artifact"
            );
        }
        let plan = service.plan_install(id, None).await.unwrap();
        assert!(
            plan.preservation_notices
                .iter()
                .any(|n| n.contains("creating runtime"))
        );
        service
            .set_update_policy(id, UpdatePolicy::Automatic)
            .unwrap();
        let staged = service.reconcile(id, |_| {}).await.unwrap();
        assert_eq!(staged.action, ReconcileAction::Staged);
        assert_eq!(
            staged.policy,
            UpdatePolicy::Automatic,
            "review must preserve the saved preference"
        );
        assert_eq!(service.status(id).unwrap().active.unwrap().id, first.id);
        if !added.is_empty() {
            // Interrupt after adoption, before the activation commits; the
            // retry finds its identical earlier adoption and completes.
            struct AfterAdoption;
            impl LifecycleFaultInjector for AfterAdoption {
                fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                    if point == LifecycleFaultPoint::ArchiveDataAdopted {
                        Err(PortcoveError::state("fixture interruption after adoption"))
                    } else {
                        Ok(())
                    }
                }
            }
            service.faults = Arc::new(AfterAdoption);
            assert!(service.activate_staged(id).is_err());
            assert_eq!(service.status(id).unwrap().active.unwrap().id, first.id);
            for path in added {
                assert!(!library.user_dir(id).join(path).exists());
            }
            service.faults = Arc::new(Trace(started));
            service.recover_pending_operations().unwrap();
        }
        let second = service.activate_staged(id).unwrap();
        if id == "retropulse03-winback-n64recomp" {
            assert_eq!(
                fs::read(second.path.join("winback.us.z64")).unwrap(),
                original
            );
        }
        assert_eq!(
            fs::read(second.path.join(settings)).unwrap(),
            b"player settings from N"
        );
        assert!(
            !second.path.join(state).exists(),
            "a new archive must not consume an old snapshot"
        );
        assert_eq!(
            fs::read(first.path.join(state)).unwrap(),
            b"N-only host snapshot"
        );
        if let Some(sram) = sram {
            assert_eq!(
                fs::read(second.path.join(sram)).unwrap(),
                b"conventional guest SRAM"
            );
        }
        let namespace_policy = crate::archive_data::snapshot_policy(&library.user_dir(id))
            .unwrap()
            .unwrap();
        if let Some(predecessor) = &predecessor {
            // The successor adopted the runtime's settings and kept the
            // predecessor's namespace, so older readers keep their coordinates.
            assert_eq!(
                namespace_policy,
                crate::archive_data::policy_sha256(predecessor).unwrap()
            );
            for path in added {
                assert_eq!(
                    fs::read(second.path.join(path)).unwrap(),
                    b"runtime-only settings"
                );
                // Activation writes only the new copy; canonical data gains
                // the file through that copy's own collection.
                assert!(!library.user_dir(id).join(path).exists());
            }
            service.collect_user_data(id).unwrap();
            for path in added {
                assert_eq!(
                    fs::read(library.user_dir(id).join(path)).unwrap(),
                    b"runtime-only settings"
                );
            }
            // A backup taken under the predecessor restores under the successor.
            let preview = service
                .preview_backup_action(id, &predecessor_backup.id, crate::BackupAction::Restore)
                .unwrap();
            let consent = service
                .authorize_backup_action(
                    id,
                    &predecessor_backup.id,
                    crate::BackupAction::Restore,
                    &preview.preview_sha256,
                )
                .unwrap();
            service
                .restore_backup(id, &predecessor_backup.id, &consent.token)
                .unwrap();
            assert_eq!(
                fs::read(second.path.join(settings)).unwrap(),
                b"player settings from N"
            );
            for path in added {
                // The predecessor-era snapshot does not cover appended files.
                assert_eq!(
                    fs::read(second.path.join(path)).unwrap(),
                    b"runtime-only settings"
                );
                fs::write(second.path.join(path), b"successor settings").unwrap();
            }
        }
        fs::write(second.path.join(settings), b"current conventional settings").unwrap();
        let backup = service.create_backup(id).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(backup.path.join("backup.json")).unwrap()).unwrap();
        assert_eq!(manifest["guarded_archive_v1"], second.artifact.sha256);
        assert_eq!(
            manifest["partitioned_data_v1"],
            crate::archive_data::policy_sha256(creating.port(id).unwrap()).unwrap()
        );
        assert_eq!(manifest["partitioned_data_v1"], namespace_policy);
        let previous = service.rollback(id).unwrap();
        assert_eq!(previous.id, first.id);
        for path in added {
            // Rollback keeps the successor's settings canonical and leaves the
            // predecessor runtime's own copy untouched.
            assert_eq!(
                fs::read(library.user_dir(id).join(path)).unwrap(),
                b"successor settings"
            );
            assert_eq!(
                fs::read(first.path.join(path)).unwrap(),
                b"runtime-only settings"
            );
        }
        if !added.is_empty() {
            // Rolling forward again: the older copy's untouched files lose to
            // the newer saved settings without holding.
            assert_eq!(service.rollback(id).unwrap().id, second.id);
            for path in added {
                assert_eq!(
                    fs::read(second.path.join(path)).unwrap(),
                    b"successor settings"
                );
            }
            assert_eq!(service.rollback(id).unwrap().id, first.id);
        }
        assert_eq!(
            fs::read(first.path.join(state)).unwrap(),
            b"N-only host snapshot"
        );
        assert_eq!(
            fs::read(first.path.join(settings)).unwrap(),
            b"current conventional settings",
            "runtime rollback does not rewind shared data"
        );
        let preview = service
            .preview_backup_action(id, &backup.id, crate::BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                id,
                &backup.id,
                crate::BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        service
            .restore_backup(id, &backup.id, &consent.token)
            .unwrap();
        eprintln!(
            "compatible release final restore complete at {:?}",
            started.elapsed()
        );
        let mut restarted = PortcoveService::with_provider(library.clone(), provider).unwrap();
        restarted.replace_catalog_for_test(fixed);
        assert_eq!(restarted.status(id).unwrap().active.unwrap().id, first.id);
        assert_eq!(
            fs::read(first.path.join(state)).unwrap(),
            b"N-only host snapshot"
        );
        assert_eq!(fs::read(&source).unwrap(), original);
        assert_eq!(
            serde_json::to_vec(&restarted.catalog.authoritative_document()).unwrap(),
            definition
        );
        let definition_after =
            serde_json::to_vec(&restarted.catalog.authoritative_document()).unwrap();
        let definition_sha256_after = hex::encode(Sha256::digest(&definition_after));
        assert_eq!(definition_sha256_after, definition_sha256);
        let client_sha256_after =
            crate::external_runtime::hash_stable_regular(&client_path, 1024 * 1024 * 1024, &|| {
                Ok(())
            })
            .unwrap()
            .0;
        assert_eq!(client_sha256_after, client_sha256);
        if id == "super-metroid-recomp" {
            let removal = restarted.preview_removal(id).unwrap();
            let removal_consent = restarted
                .authorize_removal(id, &removal.preview_sha256)
                .unwrap();
            restarted.remove(id, &removal_consent.token).unwrap();
            assert!(library.all_installs().unwrap().is_empty());
            let opaque = restarted.create_backup(id).unwrap();
            let opaque_manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(opaque.path.join("backup.json")).unwrap())
                    .unwrap();
            assert!(
                opaque_manifest.get("guarded_archive_v1").is_none(),
                "no active producer must be invented"
            );
            assert_eq!(
                opaque_manifest["partitioned_data_v1"],
                manifest["partitioned_data_v1"]
            );
            let mut drift =
                serde_json::to_value(restarted.catalog.authoritative_document()).unwrap();
            let index = drift["ports"]
                .as_array()
                .unwrap()
                .iter()
                .position(|p| p["id"] == id)
                .unwrap();
            drift["ports"][index]["archive_data_compatibility_v1"]["contract_id"] =
                serde_json::json!("changed-catalog-policy");
            restarted.replace_catalog_for_test(Catalog::from_json(&drift.to_string()).unwrap());
            let preview = restarted
                .preview_backup_action(id, &opaque.id, crate::BackupAction::Restore)
                .unwrap();
            let consent = restarted
                .authorize_backup_action(
                    id,
                    &opaque.id,
                    crate::BackupAction::Restore,
                    &preview.preview_sha256,
                )
                .unwrap();
            restarted
                .restore_backup(id, &opaque.id, &consent.token)
                .unwrap();
            assert_eq!(
                crate::archive_data::snapshot_policy(&library.user_dir(id))
                    .unwrap()
                    .unwrap(),
                manifest["partitioned_data_v1"].as_str().unwrap()
            );
            assert!(
                restarted
                    .require_direct_fresh_data(restarted.catalog.port(id).unwrap())
                    .is_err(),
                "opaque preservation must not grant fresh runtime data-compatibility authority"
            );
        }
        eprintln!(
            "compatible release client and definition verified at {:?}",
            started.elapsed()
        );
        api_server.join().unwrap();
        let requests = api_requests.try_iter().collect::<Vec<_>>();
        assert!(
            requests
                .iter()
                .any(|request| request.contains("/releases?"))
        );
        assert!(
            requests
                .iter()
                .any(|request| request.starts_with("GET /checksums.txt ")),
            "the real resolver must automatically resolve the producer's checksum sidecar"
        );
        eprintln!(
            "{}",
            serde_json::json!({"kind":"compiled-core-controlled-release", "port_id":id,
            "client_sha256":client_sha256, "authored_definition_sha256":definition_sha256,
            "identity_measurement":"after release lifecycle; before separate opaque-restore catalog-drift negative control",
            "client_sha256_before":client_sha256,"client_sha256_after":client_sha256_after,
            "authored_definition_sha256_before":definition_sha256,"authored_definition_sha256_after":definition_sha256_after,
            "upstream_changes":["release metadata","archive bytes","checksum sidecar","ambiguous candidate corrected"],
            "player_choices":["stage candidate","explicit activation","backup restore and retained-runtime rollback"],
            "authored_release_or_applicability_edits":definition_sha256 != definition_sha256_after,
            "from_archive":first.artifact.sha256,"to_archive":second.artifact.sha256,
            "provider":"actual-github-release-resolver-with-controlled-http",
            "next_integrity":"controlled-upstream-sha256-sidecar",
            "refresh_boundary":"same-binary-client-restart; production cache unchanged",
            "held_candidate":"ambiguous-assets; corrected metadata without authored edits",
            "provider_http_requests":requests.len(),
            "maintainer_interventions_after_freeze":0,"upstream_game_executed":false,
            "outcome":"passed", "duration_ms":started.elapsed().as_millis()})
        );
        assert_eq!(
            crate::external_runtime::hash_stable_regular(&client_path, 1024 * 1024 * 1024, &|| Ok(
                ()
            ))
            .unwrap()
            .0,
            client_sha256
        );
    }

    #[tokio::test]
    async fn direct_diagnostic_expansion_preserves_empty_source_and_refuses_populated_or_shrinking_scope()
     {
        for id in ["mega-man-x2-snes-recomp", "sonic-the-hedgehog-recomp"] {
            let sonic = id == "sonic-the-hedgehog-recomp";
            let filename = if sonic { "game.bin" } else { "game.sfc" };
            let executable = if sonic {
                "SonicTheHedgehogRecomp.exe"
            } else {
                "MegaManX2SNESRecomp.exe"
            };
            let old_version = if sonic { "v0.7.3" } else { "v0.1.5" };
            let new_version = if sonic { "v0.8.3" } else { "v0.2.2" };
            let original = b"inert source fixture, never a retail original";
            for blocked in [
                None,
                Some("active-save"),
                Some("canonical-config"),
                Some("added-logs"),
            ] {
                let temporary = tempfile::tempdir().unwrap();
                let library = Library::open(temporary.path().join("library")).unwrap();
                let source =
                    temporary
                        .path()
                        .join(if sonic { "fixture.bin" } else { "fixture.sfc" });
                fs::write(&source, original).unwrap();
                let server = Server::new();
                let provider = Arc::new(Provider(Mutex::new(server.release_in_folder(
                    old_version,
                    1,
                    "",
                    executable,
                ))));
                let mut service = build_service(library.clone(), provider.clone());
                service.replace_catalog_for_test(diagnostic_scope_fixture(id, false, original));
                service
                    .register_source(
                        if sonic {
                            "sonic-the-hedgehog-genesis-jue-rev00"
                        } else {
                            "mega-man-x2-snes-usa"
                        },
                        &source,
                    )
                    .unwrap();
                let old = service
                    .install(id, None, None, None, true, |_| {})
                    .await
                    .unwrap();
                let old_port = service.installed_port(&old).unwrap();
                service
                    .prepare_launch_for_install(&old_port, &old, None, None)
                    .unwrap();
                assert_eq!(fs::read(old.path.join(filename)).unwrap(), original);
                let manifest = fs::read(old.path.join(".portcove-manifest.json")).unwrap();
                let retained = fs::read(old.path.join(PSX_DATA_RECEIPT)).unwrap();
                let protected = blocked.map(|case| match case {
                    "active-save" => {
                        old.path
                            .join(if sonic { "native_save_1.bin" } else { "saves" })
                    }
                    "canonical-config" => {
                        library
                            .user_dir(id)
                            .join(if sonic { "settings.ini" } else { "config.ini" })
                    }
                    _ => library.user_dir(id).join("logs"),
                });
                if let Some(path) = &protected {
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, b"retain exact player bytes").unwrap();
                }
                service.replace_catalog_for_test(diagnostic_scope_fixture(id, true, original));
                let current = service.catalog.port(id).unwrap().clone();
                let prior_count = old_port.persistent_paths.len();
                assert_eq!(current.persistent_paths.len(), prior_count + 1);
                assert_eq!(
                    &current.persistent_paths[..prior_count],
                    old_port.persistent_paths.as_slice()
                );
                assert_eq!(current.persistent_paths[prior_count], "logs");
                *provider.0.lock().unwrap() = if sonic {
                    server.release_in_folder(new_version, 2, "", executable)
                } else {
                    server.release_with_reviewed_layout(new_version, 2, executable)
                };
                let update = service.update(id, None, None, true, |_| {}).await;
                if let Some(path) = protected {
                    assert_eq!(
                        update.unwrap_err().presentation().presentation_key,
                        "portable_data_contract_changed"
                    );
                    assert_eq!(service.status(id).unwrap().active.unwrap().id, old.id);
                    assert_eq!(fs::read(path).unwrap(), b"retain exact player bytes");
                    assert_eq!(library.all_installs().unwrap().len(), 1);
                } else {
                    let next = update.unwrap();
                    assert_eq!(service.status(id).unwrap().active.unwrap().id, next.id);
                    assert_eq!(fs::read(next.path.join(filename)).unwrap(), original);
                    fs::create_dir_all(next.path.join("logs")).unwrap();
                    fs::write(next.path.join("logs/session.replay"), b"private diagnostic")
                        .unwrap();
                    // An ordinary downgrade cannot silently shrink the creating scope.
                    assert!(
                        service
                            .require_portable_transition(&next, &old_port)
                            .is_err()
                    );
                    assert!(
                        service
                            .require_portable_rollback_transition(&next, &old)
                            .is_err()
                    );
                    assert_eq!(
                        fs::read(next.path.join("logs/session.replay")).unwrap(),
                        b"private diagnostic"
                    );
                }
                assert_eq!(
                    fs::read(old.path.join(".portcove-manifest.json")).unwrap(),
                    manifest
                );
                assert_eq!(fs::read(old.path.join(PSX_DATA_RECEIPT)).unwrap(), retained);
            }
        }
    }

    #[tokio::test]
    async fn same_scope_direct_archives_refuse_populated_rollback_reuse_recovery_and_backup_restore()
     {
        const ID: &str = "mega-man-x2-snes-recomp";
        let original = b"inert first-party source, never retail game data";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let source = temporary.path().join("fixture.sfc");
        fs::write(&source, original).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release_with_reviewed_layout(
            "v0.2.1",
            1,
            "MegaManX2SNESRecomp.exe",
        ))));
        let mut service = build_service(library.clone(), provider.clone());
        let prior: PortDefinition = serde_json::from_str(include_str!(
            "../../tests/fixtures/mmx2-021-historical.json"
        ))
        .unwrap();
        service.replace_catalog_for_test(diagnostic_port_fixture(prior, original));
        service
            .register_source("mega-man-x2-snes-usa", &source)
            .unwrap();
        let old = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        service.prepare_launch(ID, None).unwrap();
        let old_port = service.installed_port(&old).unwrap();
        service.replace_catalog_for_test(diagnostic_scope_fixture(ID, true, original));
        assert_eq!(
            old_port.persistent_paths,
            service.catalog.port(ID).unwrap().persistent_paths
        );
        *provider.0.lock().unwrap() =
            server.release_with_reviewed_layout("v0.2.2", 2, "MegaManX2SNESRecomp.exe");
        let next = service.update(ID, None, None, true, |_| {}).await.unwrap();
        service.prepare_launch(ID, None).unwrap();
        assert_ne!(old.artifact.sha256, next.artifact.sha256);
        let old_receipt = fs::read(old.path.join(PSX_DATA_RECEIPT)).unwrap();
        let next_receipt = fs::read(next.path.join(PSX_DATA_RECEIPT)).unwrap();
        fs::create_dir_all(next.path.join("logs")).unwrap();
        fs::write(next.path.join("logs/session.replay"), b"build B state").unwrap();
        let canonical = library.user_dir(ID).join("logs/session.replay");
        assert!(!canonical.exists());
        assert!(service.rollback(ID).is_err());
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, next.id);
        assert!(!canonical.exists(), "refusal must precede collection");
        assert!(!old.path.join("logs/session.replay").exists());
        let backup = service.create_backup(ID).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(backup.path.join("backup.json")).unwrap()).unwrap();
        assert_eq!(manifest["guarded_archive_v1"], next.artifact.sha256);
        let preview = service
            .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                ID,
                &backup.id,
                crate::BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        assert!(
            service
                .restore_backup(ID, &backup.id, &consent.token)
                .is_err()
        );
        assert!(!old.path.join("logs/session.replay").exists());
        assert_eq!(fs::read(&canonical).unwrap(), b"build B state");
        // Model an already retained historical active selection. Neither an
        // initialized target nor recovery may waive the build boundary.
        library.rollback(ID).unwrap();
        fs::create_dir_all(old.path.join("logs")).unwrap();
        fs::write(old.path.join("logs/session.replay"), b"build A state").unwrap();
        fs::write(&canonical, b"canonical A state").unwrap();
        assert!(service.update(ID, None, None, true, |_| {}).await.is_err());
        assert!(service.prepare_retained_install_data(&next).is_err());
        let mut operation = LifecycleOperation::new(
            Uuid::new_v4().to_string(),
            LifecycleOperationKind::Activate,
            ID,
        );
        operation.install = Some(next.clone());
        let store = OperationStore::new(library.clone());
        store.put(&mut operation).unwrap();
        assert!(crate::recovery::recover_activation(&service, &store, &mut operation).is_err());
        assert!(!store.all().unwrap().is_empty());
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, old.id);
        for (path, bytes) in [
            (
                old.path.join("logs/session.replay"),
                b"build A state".as_slice(),
            ),
            (
                next.path.join("logs/session.replay"),
                b"build B state".as_slice(),
            ),
            (canonical, b"canonical A state".as_slice()),
            (old.path.join(PSX_DATA_RECEIPT), old_receipt.as_slice()),
            (next.path.join(PSX_DATA_RECEIPT), next_receipt.as_slice()),
        ] {
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
    }

    #[tokio::test]
    async fn guarded_restore_recovery_revalidates_phase_owned_snapshot_and_manifest() {
        const ID: &str = "mega-man-x2-snes-recomp";
        struct Interrupt(LifecycleFaultPoint);
        impl LifecycleFaultInjector for Interrupt {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == self.0 {
                    Err(PortcoveError::state("fixture restore interruption"))
                } else {
                    Ok(())
                }
            }
        }
        for point in [
            LifecycleFaultPoint::RestorePrepared,
            LifecycleFaultPoint::RestorePublished,
        ] {
            for tamper in ["none", "manifest", "snapshot", "missing-proof"] {
                let original = b"inert first-party source, never retail game data";
                let temporary = tempfile::tempdir().unwrap();
                let library = Library::open(temporary.path().join("library")).unwrap();
                let source = temporary.path().join("fixture.sfc");
                fs::write(&source, original).unwrap();
                let server = Server::new();
                let provider = Arc::new(Provider(Mutex::new(server.release_with_reviewed_layout(
                    "v0.2.2",
                    2,
                    "MegaManX2SNESRecomp.exe",
                ))));
                let mut service = build_service(library.clone(), provider.clone());
                service.replace_catalog_for_test(diagnostic_scope_fixture(ID, true, original));
                service
                    .register_source("mega-man-x2-snes-usa", &source)
                    .unwrap();
                let install = service
                    .install(ID, None, None, None, true, |_| {})
                    .await
                    .unwrap();
                service.prepare_launch(ID, None).unwrap();
                fs::create_dir_all(install.path.join("logs")).unwrap();
                fs::write(install.path.join("logs/session.replay"), b"backup state").unwrap();
                let backup = service.create_backup(ID).unwrap();
                fs::write(install.path.join("logs/session.replay"), b"current state").unwrap();
                let preview = service
                    .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
                    .unwrap();
                let consent = service
                    .authorize_backup_action(
                        ID,
                        &backup.id,
                        crate::BackupAction::Restore,
                        &preview.preview_sha256,
                    )
                    .unwrap();
                service.faults = Arc::new(Interrupt(point));
                assert!(
                    service
                        .restore_backup(ID, &backup.id, &consent.token)
                        .is_err()
                );
                let store = OperationStore::new(library.clone());
                let mut operation = store
                    .all()
                    .unwrap()
                    .into_iter()
                    .find(|op| op.kind == LifecycleOperationKind::Restore)
                    .unwrap();
                assert_eq!(
                    operation.original_paths.len(),
                    1,
                    "older restore readers reject this envelope"
                );
                let snapshot = if point == LifecycleFaultPoint::RestorePrepared {
                    operation
                        .paths
                        .staging
                        .as_ref()
                        .unwrap()
                        .join("staged-data")
                } else {
                    library.user_dir(ID)
                };
                match tamper {
                    "manifest" => {
                        fs::write(&operation.original_paths[0], b"{}").unwrap();
                    }
                    "snapshot" => {
                        fs::write(snapshot.join("logs/session.replay"), b"tampered snapshot")
                            .unwrap();
                    }
                    "missing-proof" => {
                        operation.original_paths.clear();
                        store.put(&mut operation).unwrap();
                    }
                    _ => {}
                }
                // Reopen with a different current recipe. The retained actual
                // installation, not the current pin, supplies the destination.
                drop(service);
                // Defer automatic startup recovery until the drifted catalog
                // is installed, then exercise this exact persisted operation.
                let mut reopened = PortcoveService::with_provider_read_only(
                    Library::open(library.root()).unwrap(),
                    provider.clone(),
                )
                .unwrap();
                let prior: PortDefinition = serde_json::from_str(include_str!(
                    "../../tests/fixtures/mmx2-021-historical.json"
                ))
                .unwrap();
                reopened.replace_catalog_for_test(diagnostic_port_fixture(prior, original));
                let result = crate::recovery::recover_restore(&reopened, &store, &mut operation);
                if tamper == "none" {
                    result.unwrap_or_else(|error| panic!("{point:?} {tamper}: {error:?}"));
                    assert_eq!(
                        fs::read(install.path.join("logs/session.replay")).unwrap(),
                        b"backup state"
                    );
                    assert!(store.all().unwrap().is_empty());
                } else {
                    assert!(result.is_err(), "{point:?} {tamper}");
                    assert_eq!(
                        fs::read(install.path.join("logs/session.replay")).unwrap(),
                        b"current state"
                    );
                    assert!(snapshot.exists());
                    assert!(!store.all().unwrap().is_empty());
                }
                assert_eq!(
                    fs::read(backup.path.join("data/logs/session.replay")).unwrap(),
                    b"backup state"
                );
                assert_eq!(fs::read(&source).unwrap(), original);
            }
        }
    }

    #[tokio::test]
    async fn fresh_direct_diagnostics_follow_backup_restore_and_preserving_removal() {
        for id in [
            "sonic-the-hedgehog-recomp",
            "mega-man-x2-snes-recomp",
            "super-metroid-recomp",
        ] {
            let sonic = id == "sonic-the-hedgehog-recomp";
            let filename = if sonic { "game.bin" } else { "game.sfc" };
            let port = crate::test_fixture::v26_diagnostic_port(id);
            let release = &port.release.direct[&Platform::WindowsX86_64];
            let executable = &port.executable_hints[&Platform::WindowsX86_64][0];
            let original = b"inert first-party source, never retail game data";
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let source = temporary
                .path()
                .join(if sonic { "fixture.bin" } else { "fixture.sfc" });
            fs::write(&source, original).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release_with_reviewed_layout(
                &release.version,
                1,
                executable,
            ))));
            let mut service = build_service(library.clone(), provider);
            service.replace_catalog_for_test(diagnostic_scope_fixture(id, true, original));
            service
                .register_source(port.source_profile.as_ref().unwrap(), &source)
                .unwrap();
            let install = service
                .install(id, None, None, None, true, |_| {})
                .await
                .unwrap();
            let prepared = service.prepare_launch(id, None).unwrap();
            let expected = if sonic {
                vec!["--no-launcher", "game.bin"]
            } else if id == "super-metroid-recomp" {
                vec!["--rom", "game.sfc"]
            } else {
                vec!["--no-launcher", "game.sfc"]
            };
            assert_eq!(prepared.arguments, expected);
            let receipt = fs::read(install.path.join(PSX_DATA_RECEIPT)).unwrap();
            assert!(!install.path.join(LAUNCH_MARKER).exists());
            fs::create_dir_all(install.path.join("logs")).unwrap();
            fs::write(
                install.path.join("logs/fixture.replay"),
                b"private input history",
            )
            .unwrap();
            fs::write(
                install.path.join("logs/fixture.replay.sav"),
                b"private state sidecar",
            )
            .unwrap();
            let backup = service.create_backup(id).unwrap();
            for (name, bytes) in [
                ("logs/fixture.replay", b"private input history".as_slice()),
                (
                    "logs/fixture.replay.sav",
                    b"private state sidecar".as_slice(),
                ),
                (filename, original.as_slice()),
            ] {
                assert_eq!(
                    fs::read(backup.path.join("data").join(name)).unwrap(),
                    bytes
                );
            }
            fs::write(install.path.join("logs/fixture.replay"), b"later capture").unwrap();
            let preview = service
                .preview_backup_action(id, &backup.id, crate::BackupAction::Restore)
                .unwrap();
            let consent = service
                .authorize_backup_action(
                    id,
                    &backup.id,
                    crate::BackupAction::Restore,
                    &preview.preview_sha256,
                )
                .unwrap();
            service
                .restore_backup(id, &backup.id, &consent.token)
                .unwrap();
            assert_eq!(
                fs::read(install.path.join("logs/fixture.replay")).unwrap(),
                b"private input history"
            );
            // A runtime/launch marker is not authority to initialize foreign data.
            fs::remove_file(install.path.join(PSX_DATA_RECEIPT)).unwrap();
            assert!(
                service
                    .require_psx_restore_preflight(id, &backup.path.join("data"))
                    .is_err()
            );
            assert!(service.synchronize_restored_user_data(id).is_err());
            assert_eq!(
                fs::read(install.path.join("logs/fixture.replay")).unwrap(),
                b"private input history"
            );
            assert!(!install.path.join(PSX_DATA_RECEIPT).exists());
            // Restore only this fixture's exact saved initialization preimage.
            fs::write(install.path.join(PSX_DATA_RECEIPT), receipt).unwrap();
            let preview = service.preview_removal(id).unwrap();
            let consent = service
                .authorize_removal(id, &preview.preview_sha256)
                .unwrap();
            service.remove(id, &consent.token).unwrap();
            assert!(!install.path.exists());
            assert_eq!(
                fs::read(library.user_dir(id).join("logs/fixture.replay.sav")).unwrap(),
                b"private state sidecar"
            );
            assert_eq!(
                fs::read(library.user_dir(id).join(filename)).unwrap(),
                original
            );
            assert_eq!(fs::read(source).unwrap(), original);
            // prepare_launch resolves first-party fixture coordinates; no package
            // executable, original game or upstream helper is executed in this test.
        }
    }

    #[tokio::test]
    async fn super_metroid_legacy_play_and_restore_keep_the_creating_contract() {
        const ID: &str = "super-metroid-recomp";
        let original = b"inert legacy reader fixture, never retail data";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let source = temporary.path().join("fixture.sfc");
        fs::write(&source, original).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release_in_folder(
            "v0.3.12",
            1,
            "",
            "SuperMetroidSNESRecomp.exe",
        ))));
        let mut service = build_service(library.clone(), provider);
        service.replace_catalog_for_test(diagnostic_scope_fixture(ID, false, original));
        service
            .register_source("super-metroid-snes-japan-usa", &source)
            .unwrap();
        let old = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        service.prepare_launch(ID, None).unwrap();
        let retained = serde_json::to_value(service.installed_port(&old).unwrap()).unwrap();
        fs::create_dir_all(old.path.join("saves")).unwrap();
        fs::write(
            old.path.join("saves/slot1.sav"),
            b"exact creating-build state bytes",
        )
        .unwrap();
        let backup = service.create_backup(ID).unwrap();
        service.replace_catalog_for_test(diagnostic_scope_fixture(ID, true, original));
        let prepared = service.prepare_launch(ID, None).unwrap();
        assert_eq!(prepared.arguments, ["game.sfc"]);
        assert_eq!(
            serde_json::to_value(service.installed_port(&old).unwrap()).unwrap(),
            retained
        );
        fs::write(
            old.path.join("saves/slot1.sav"),
            b"later creating-build bytes",
        )
        .unwrap();
        let preview = service
            .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                ID,
                &backup.id,
                crate::BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        service
            .restore_backup(ID, &backup.id, &consent.token)
            .unwrap();
        assert_eq!(
            fs::read(old.path.join("saves/slot1.sav")).unwrap(),
            b"exact creating-build state bytes"
        );
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, old.id);
        assert_eq!(fs::read(source).unwrap(), original);
        assert!(!old.path.join(LAUNCH_MARKER).exists());
        // Byte preservation and exact retained recipe readback do not prove
        // that a real game can load these inert first-party fixture bytes.
    }

    fn sonic3k_compatibility_fixture(legacy: bool) -> Catalog {
        // Synthetic package with the historical reader selector, not game data.
        let catalog = ready_persistence_catalog(!legacy, !legacy);
        let mut document = serde_json::to_value(catalog.authoritative_document()).unwrap();
        document["ports"][0]["id"] = serde_json::json!("sonic-3-and-knuckles-recomp");
        document["ports"][0]["channels"] = serde_json::json!(["stable"]);
        if legacy {
            document["ports"][0]["release"] = serde_json::json!({
                "provider": "direct-manifest", "direct": { "windows-x86-64": {
                    "version": "v0.5.3", "url": "https://example.invalid/legacy.zip", "size": 1,
                    "sha256": "42ada10579a00d266aa08a833054ea5fea87b64eef67d268b054525fd0f6be99"
                }}
            });
        }
        Catalog::from_json(&document.to_string()).unwrap()
    }

    #[tokio::test]
    async fn sonic3k_expansion_refuses_populated_common_data_and_preserves_legacy_play_contract() {
        const ID: &str = "sonic-3-and-knuckles-recomp";
        for canonical in [false, true] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library.clone(), provider.clone());
            service.replace_catalog_for_test(sonic3k_compatibility_fixture(true));
            let old = service
                .install(ID, None, None, None, true, |_| {})
                .await
                .unwrap();
            let manifest = fs::read(old.path.join(".portcove-manifest.json")).unwrap();
            let receipt = fs::read(old.path.join(PSX_DATA_RECEIPT)).unwrap();
            let root = if canonical {
                library.user_dir(ID)
            } else {
                old.path.clone()
            };
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("settings.ini"), b"preserve common legacy data").unwrap();
            service.replace_catalog_for_test(sonic3k_compatibility_fixture(false));
            *provider.0.lock().unwrap() = server.release("v2", 2);
            let failure = service
                .update(ID, None, None, false, |_| {})
                .await
                .unwrap_err();
            assert_eq!(
                failure.presentation().presentation_key,
                "portable_data_contract_changed"
            );
            assert_eq!(service.status(ID).unwrap().active.unwrap().id, old.id);
            assert_eq!(
                fs::read(root.join("settings.ini")).unwrap(),
                b"preserve common legacy data"
            );
            assert_eq!(
                fs::read(old.path.join(".portcove-manifest.json")).unwrap(),
                manifest
            );
            assert_eq!(fs::read(old.path.join(PSX_DATA_RECEIPT)).unwrap(), receipt);
            assert!(!root.join("campaign.dat").exists());
            service
                .require_direct_fresh_data(&service.installed_port(&old).unwrap())
                .unwrap();
        }
    }

    #[tokio::test]
    async fn fresh_direct_creation_and_recovery_refuse_unproven_canonical_data() {
        for id in [
            "sonic-3-and-knuckles-recomp",
            "sonic-the-hedgehog-recomp",
            "mega-man-x2-snes-recomp",
            "super-metroid-recomp",
        ] {
            let original = b"inert original for data-guard recovery fixtures";
            let embedded = Catalog::embedded().unwrap();
            let port = embedded.port(id).unwrap();
            let executable = &port.executable_hints[&Platform::WindowsX86_64][0];
            let version = port
                .release
                .direct
                .get(&Platform::WindowsX86_64)
                .map(|release| release.version.as_str())
                .unwrap_or("fixture-v2");
            let config = if id.starts_with("sonic-") {
                "settings.ini"
            } else {
                "config.ini"
            };
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(
                server.release_with_reviewed_layout(version, 2, executable),
            )));
            let mut service = build_service(library.clone(), provider);
            service.replace_catalog_for_test(diagnostic_scope_fixture(id, true, original));
            let source = temporary.path().join(
                if port.runtime_source_filename.as_deref() == Some("game.bin") {
                    "fixture.bin"
                } else {
                    "fixture.sfc"
                },
            );
            fs::write(&source, original).unwrap();
            service
                .register_source(port.source_profile.as_ref().unwrap(), &source)
                .unwrap();
            fs::create_dir_all(library.user_dir(id)).unwrap();
            fs::write(
                library.user_dir(id).join(config),
                b"unknown creating runtime",
            )
            .unwrap();
            assert!(
                service
                    .install(id, None, None, None, true, |_| {})
                    .await
                    .is_err()
            );
            assert!(library.all_installs().unwrap().is_empty());
            fs::remove_file(library.user_dir(id).join(config)).unwrap();
            let staged = service
                .install(id, None, None, None, false, |_| {})
                .await
                .unwrap();
            // An attacker or interrupted/manual copy cannot acquire creating-runtime
            // authority from a launch marker or a new manifest alone.
            let receipt = staged.path.join(PSX_DATA_RECEIPT);
            if receipt.exists() {
                fs::remove_file(&receipt).unwrap();
            }
            fs::write(staged.path.join(LAUNCH_MARKER), b"").unwrap();
            fs::write(
                library.user_dir(id).join(config),
                b"unknown creating runtime",
            )
            .unwrap();
            assert!(service.prepare_retained_install_data(&staged).is_err());
            assert!(service.activate_staged(id).is_err());
            assert!(!receipt.exists());
            let staged_config = staged.path.join(config);
            if id == "super-metroid-recomp" {
                assert_eq!(fs::read(staged_config).unwrap(), b"# fixture");
            } else {
                assert!(!staged_config.exists());
            }
            assert_eq!(
                fs::read(library.user_dir(id).join(config)).unwrap(),
                b"unknown creating runtime"
            );
            assert!(service.status(id).unwrap().active.is_none());
        }
    }

    #[tokio::test]
    async fn sonic3k_backup_restore_cannot_initialize_unknown_data_but_retains_established_restore()
    {
        const ID: &str = "sonic-3-and-knuckles-recomp";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v2", 2))));
        let mut service = build_service(library.clone(), provider);
        service.replace_catalog_for_test(sonic3k_compatibility_fixture(false));
        let current = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let port = service.installed_port(&current).unwrap();
        service.restore_user_data_to(&port, &current.path).unwrap();
        let receipt = fs::read(current.path.join(PSX_DATA_RECEIPT)).unwrap();
        fs::create_dir_all(library.user_dir(ID)).unwrap();
        fs::write(
            library.user_dir(ID).join("settings.ini"),
            b"established bytes",
        )
        .unwrap();
        fs::write(current.path.join("settings.ini"), b"established bytes").unwrap();
        let backup = service.create_backup(ID).unwrap();
        fs::write(library.user_dir(ID).join("settings.ini"), b"newer bytes").unwrap();
        let preview = service
            .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                ID,
                &backup.id,
                crate::BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        service
            .restore_backup(ID, &backup.id, &consent.token)
            .unwrap();
        assert_eq!(
            fs::read(current.path.join("settings.ini")).unwrap(),
            b"established bytes"
        );
        assert_eq!(
            fs::read(current.path.join(PSX_DATA_RECEIPT)).unwrap(),
            receipt
        );
        // Remove only the task fixture's initialization authority. The next
        // restore must refuse BEFORE canonical publication or runtime writes.
        fs::remove_file(current.path.join(PSX_DATA_RECEIPT)).unwrap();
        fs::write(
            library.user_dir(ID).join("settings.ini"),
            b"preserve canonical",
        )
        .unwrap();
        fs::write(current.path.join("settings.ini"), b"preserve runtime").unwrap();
        assert!(
            service
                .require_psx_restore_preflight(ID, &backup.path.join("data"))
                .is_err()
        );
        assert!(service.synchronize_restored_user_data(ID).is_err());
        let preview = service
            .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                ID,
                &backup.id,
                crate::BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        assert!(
            service
                .restore_backup(ID, &backup.id, &consent.token)
                .is_err()
        );
        assert_eq!(
            fs::read(library.user_dir(ID).join("settings.ini")).unwrap(),
            b"preserve canonical"
        );
        assert_eq!(
            fs::read(current.path.join("settings.ini")).unwrap(),
            b"preserve runtime"
        );
        assert!(!current.path.join(PSX_DATA_RECEIPT).exists());
    }

    #[tokio::test]
    async fn empty_ready_persistence_expansion_preserves_preplay_data_and_committed_recovery() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        let original_catalog = crate::test_fixture::admitted_indexed_catalog(
            &ready_persistence_catalog(false, false),
            ID,
        );
        let expanded_catalog = crate::test_fixture::admitted_indexed_catalog(
            &ready_persistence_catalog(true, true),
            ID,
        );
        crate::definition_candidate::selection::trust_catalog_selection_for_test(
            &library,
            &original_catalog,
            ID,
        );
        service.replace_catalog_for_test(original_catalog.clone());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let manifest = fs::read(first.path.join(".portcove-manifest.json")).unwrap();
        let receipt = fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap();
        fs::write(first.path.join("settings.ini"), b"before first Play").unwrap();
        crate::definition_candidate::selection::trust_catalog_selection_for_test(
            &library,
            &expanded_catalog,
            ID,
        );
        library
            .restore_retained_definition_admission(
                original_catalog.definition_selection(ID).unwrap(),
                original_catalog.definition_snapshot(ID).unwrap(),
                "previous",
            )
            .unwrap();
        service.replace_catalog_for_test(expanded_catalog.clone());
        *provider.0.lock().unwrap() = server.release("v2", 2);
        let staged = service.update(ID, None, None, false, |_| {}).await.unwrap();
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        fs::write(first.path.join("settings.ini"), b"latest after staging").unwrap();
        struct Interrupt;
        impl LifecycleFaultInjector for Interrupt {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::ActivationMetadataCommitted {
                    Err(PortcoveError::state(
                        "fixture interruption after committed expansion",
                    ))
                } else {
                    Ok(())
                }
            }
        }
        service.faults = Arc::new(Interrupt);
        assert!(service.activate_staged(ID).is_err());
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, staged.id);
        fs::write(staged.path.join("campaign.dat"), b"newly owned progress").unwrap();
        service.faults = Arc::new(NoLifecycleFaults);
        service.recover_pending_operations().unwrap();
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, staged.id);
        assert_eq!(
            fs::read(staged.path.join("settings.ini")).unwrap(),
            b"latest after staging"
        );
        assert_eq!(
            fs::read(staged.path.join("campaign.dat")).unwrap(),
            b"newly owned progress"
        );
        assert_eq!(
            fs::read(first.path.join(".portcove-manifest.json")).unwrap(),
            manifest
        );
        assert_eq!(
            fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap(),
            receipt
        );
        assert!(!first.path.join("campaign.dat").exists());
        assert_eq!(
            service
                .installed_port(&first)
                .unwrap()
                .persistent_paths
                .len(),
            4
        );
        assert_eq!(
            service
                .installed_port(&staged)
                .unwrap()
                .persistent_paths
                .len(),
            6
        );
        let backup = service.create_backup(ID).unwrap();
        assert_eq!(
            fs::read(backup.path.join("data/campaign.dat")).unwrap(),
            b"newly owned progress"
        );
        assert!(service.rollback(ID).is_err());
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, staged.id);
        fs::write(staged.path.join("campaign.dat"), b"later runtime progress").unwrap();
        let preview = service
            .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                ID,
                &backup.id,
                crate::BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        struct RestoreInterrupt;
        impl LifecycleFaultInjector for RestoreInterrupt {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::RestoreVersionSynchronized {
                    Err(PortcoveError::state(
                        "fixture interruption during retained-version data sync",
                    ))
                } else {
                    Ok(())
                }
            }
        }
        service.faults = Arc::new(RestoreInterrupt);
        assert!(
            service
                .restore_backup(ID, &backup.id, &consent.token)
                .is_err()
        );
        service = build_service(library.clone(), provider.clone());
        service.replace_catalog_for_test(expanded_catalog.clone());
        service.recover_pending_operations().unwrap();
        assert_eq!(
            fs::read(staged.path.join("campaign.dat")).unwrap(),
            b"newly owned progress"
        );
        assert_eq!(
            fs::read(library.user_dir(ID).join("campaign.dat")).unwrap(),
            b"newly owned progress"
        );
        assert!(!first.path.join("campaign.dat").exists());
        assert_eq!(
            fs::read(first.path.join(".portcove-manifest.json")).unwrap(),
            manifest
        );
        assert_eq!(
            fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap(),
            receipt
        );
        // A future otherwise-identical catalog must hold inactive scope expansion.
        service.replace_catalog_for_test(ready_persistence_catalog(true, false));
        let refusal = service
            .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
            .unwrap_err();
        assert_eq!(refusal.code, crate::ErrorCode::Conflict);
        assert_eq!(refusal.details.get("install_id"), Some(&first.id));
        assert_eq!(
            fs::read(library.user_dir(ID).join("campaign.dat")).unwrap(),
            b"newly owned progress"
        );
        assert!(!first.path.join("campaign.dat").exists());
        // Historical transfer authority works without adopting the widened live scope.
        service.replace_catalog_for_test(expanded_catalog);
        for (install, role) in [(&first, "previous"), (&staged, "active")] {
            let retained = service.installed_catalog(install).unwrap();
            assert_eq!(
                library
                    .retained_definition_admission_role(retained.definition_selection(ID).unwrap(),)
                    .unwrap(),
                Some(role)
            );
        }
        let metadata = temporary.path().join("export.json");
        service.write_library_metadata(&metadata).unwrap();
        let imported = temporary.path().join("imported");
        let plan =
            PortcoveService::plan_library_import(&metadata, library.root(), &imported).unwrap();
        assert!(
            PortcoveService::import_library(
                &metadata,
                library.root(),
                &imported,
                &plan.plan_sha256
            )
            .unwrap()
            .completed
        );
        let imported_library = Library::open(&imported).unwrap();
        let imported_service =
            PortcoveService::with_provider(imported_library.clone(), provider).unwrap();
        let imported_first = imported_library
            .all_installs()
            .unwrap()
            .into_iter()
            .find(|i| i.id == first.id)
            .unwrap();
        let imported_active = imported_library
            .status(ID, ReleaseChannel::Stable)
            .unwrap()
            .active
            .unwrap();
        assert_eq!(
            imported_service
                .installed_port(&imported_first)
                .unwrap()
                .persistent_paths
                .len(),
            4
        );
        assert_eq!(
            imported_service
                .installed_port(&imported_active)
                .unwrap()
                .persistent_paths
                .len(),
            6
        );
        assert!(!imported_first.path.join("campaign.dat").exists());
        assert_eq!(
            fs::read(imported_active.path.join("campaign.dat")).unwrap(),
            b"newly owned progress"
        );
    }

    #[tokio::test]
    async fn empty_retained_scope_roundtrip_preserves_current_data_and_transfer_authority() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        let original_catalog = crate::test_fixture::admitted_indexed_catalog(
            &ready_persistence_catalog(false, false),
            ID,
        );
        let expanded_catalog = crate::test_fixture::admitted_indexed_catalog(
            &ready_persistence_catalog(true, true),
            ID,
        );
        crate::definition_candidate::selection::trust_catalog_selection_for_test(
            &library,
            &original_catalog,
            ID,
        );
        service.replace_catalog_for_test(original_catalog.clone());
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        crate::definition_candidate::selection::trust_catalog_selection_for_test(
            &library,
            &expanded_catalog,
            ID,
        );
        library
            .restore_retained_definition_admission(
                original_catalog.definition_selection(ID).unwrap(),
                original_catalog.definition_snapshot(ID).unwrap(),
                "previous",
            )
            .unwrap();
        service.replace_catalog_for_test(expanded_catalog.clone());
        *provider.0.lock().unwrap() = server.release("v2", 2);
        let second = service.update(ID, None, None, true, |_| {}).await.unwrap();
        let retained = [&first, &second].map(|install| {
            (
                fs::read(install.path.join(".portcove-manifest.json")).unwrap(),
                fs::read(install.path.join(PSX_DATA_RECEIPT)).unwrap(),
            )
        });
        fs::write(
            second.path.join("settings.ini"),
            b"latest before first Play",
        )
        .unwrap();
        assert!(!second.path.join(LAUNCH_MARKER).exists());
        let status = service.status(ID).unwrap();
        assert_eq!(
            status
                .port_actions
                .iter()
                .find(|a| a.action == PortAction::Rollback)
                .unwrap()
                .availability,
            PortActionAvailability::Allowed
        );
        assert_eq!(service.rollback(ID).unwrap().id, first.id);
        assert_eq!(
            fs::read(first.path.join("settings.ini")).unwrap(),
            b"latest before first Play"
        );
        fs::write(first.path.join(LAUNCH_MARKER), b"1").unwrap();
        fs::write(
            first.path.join("settings.ini"),
            b"current older-copy choice",
        )
        .unwrap();
        assert_eq!(service.rollback(ID).unwrap().id, second.id);
        assert_eq!(
            fs::read(second.path.join("settings.ini")).unwrap(),
            b"current older-copy choice"
        );
        assert_eq!(service.rollback(ID).unwrap().id, first.id);
        let backup = service.create_backup(ID).unwrap();
        fs::write(first.path.join("settings.ini"), b"newer than backup").unwrap();
        let preview = service
            .preview_backup_action(ID, &backup.id, crate::BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                ID,
                &backup.id,
                crate::BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        struct Interrupt;
        impl LifecycleFaultInjector for Interrupt {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::RestoreVersionSynchronized {
                    Err(PortcoveError::state(
                        "fixture interruption after retained-scope rollback",
                    ))
                } else {
                    Ok(())
                }
            }
        }
        service.faults = Arc::new(Interrupt);
        assert!(
            service
                .restore_backup(ID, &backup.id, &consent.token)
                .is_err()
        );
        service = build_service(library.clone(), provider.clone());
        service.replace_catalog_for_test(expanded_catalog.clone());
        service.recover_pending_operations().unwrap();
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        assert_eq!(
            fs::read(first.path.join("settings.ini")).unwrap(),
            b"current older-copy choice"
        );
        for (install, (manifest, receipt)) in [&first, &second].into_iter().zip(&retained) {
            assert_eq!(
                fs::read(install.path.join(".portcove-manifest.json")).unwrap(),
                *manifest
            );
            assert_eq!(
                fs::read(install.path.join(PSX_DATA_RECEIPT)).unwrap(),
                *receipt
            );
            assert!(!install.path.join("campaign.dat").exists());
        }
        let metadata = temporary.path().join("export.json");
        service.write_library_metadata(&metadata).unwrap();
        let imported = temporary.path().join("imported");
        let plan =
            PortcoveService::plan_library_import(&metadata, library.root(), &imported).unwrap();
        assert!(
            PortcoveService::import_library(
                &metadata,
                library.root(),
                &imported,
                &plan.plan_sha256,
            )
            .unwrap()
            .completed
        );
        let imported_library = Library::open(&imported).unwrap();
        let mut imported_service = build_service(imported_library.clone(), provider);
        imported_service.replace_catalog_for_test(expanded_catalog);
        assert_eq!(imported_service.rollback(ID).unwrap().id, second.id);
        let active = imported_library
            .status(ID, ReleaseChannel::Stable)
            .unwrap()
            .active
            .unwrap();
        assert_eq!(
            fs::read(active.path.join("settings.ini")).unwrap(),
            b"current older-copy choice"
        );
        assert!(!imported_library.user_dir(ID).join("campaign.dat").exists());
        assert_eq!(
            imported_service
                .installed_port(&active)
                .unwrap()
                .persistent_paths
                .len(),
            6
        );
        let old = imported_library
            .all_installs()
            .unwrap()
            .into_iter()
            .find(|i| i.id == first.id)
            .unwrap();
        assert_eq!(
            imported_service
                .installed_port(&old)
                .unwrap()
                .persistent_paths
                .len(),
            4
        );
    }

    #[tokio::test]
    async fn empty_retained_scope_switch_rechecks_each_actual_root_after_preview() {
        const ID: &str = "portable-fixture";
        for larger_active in [true, false] {
            for location in ["active", "canonical", "target"] {
                let temporary = tempfile::tempdir().unwrap();
                let library = Library::open(temporary.path().join("library")).unwrap();
                let server = Server::new();
                let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
                let mut service = build_service(library.clone(), provider.clone());
                service.replace_catalog_for_test(ready_persistence_catalog(false, false));
                let first = service
                    .install(ID, None, None, None, true, |_| {})
                    .await
                    .unwrap();
                service.replace_catalog_for_test(ready_persistence_catalog(true, true));
                assert_eq!(
                    service
                        .installed_mutability_port(&first)
                        .unwrap()
                        .persistent_paths
                        .len(),
                    4
                );
                *provider.0.lock().unwrap() = server.release("v2", 2);
                service.update(ID, None, None, true, |_| {}).await.unwrap();
                if !larger_active {
                    service.rollback(ID).unwrap();
                }
                let status = service.status(ID).unwrap();
                assert_eq!(
                    status
                        .port_actions
                        .iter()
                        .find(|a| a.action == PortAction::Rollback)
                        .unwrap()
                        .availability,
                    PortActionAvailability::Allowed
                );
                let active = status.active.unwrap();
                let target = status.previous.unwrap();
                let root = match location {
                    "active" => active.path.clone(),
                    "canonical" => library.user_dir(ID),
                    _ => target.path.clone(),
                };
                fs::create_dir_all(&root).unwrap();
                fs::write(root.join("campaign.dat"), b"preserve after preview").unwrap();
                fs::write(
                    active.path.join("settings.ini"),
                    b"do not collect on refusal",
                )
                .unwrap();
                let canonical_before = fs::read(library.user_dir(ID).join("settings.ini")).ok();
                let before = crate::test_fixture::library_file_snapshot(&library);
                let held = service.status(ID).unwrap();
                assert_eq!(
                    held.port_actions
                        .iter()
                        .find(|a| a.action == PortAction::Rollback)
                        .unwrap()
                        .availability,
                    PortActionAvailability::Held
                );
                assert_eq!(crate::test_fixture::library_file_snapshot(&library), before);
                assert!(service.rollback(ID).is_err(), "{larger_active} {location}");
                assert_eq!(
                    library
                        .status(ID, ReleaseChannel::Stable)
                        .unwrap()
                        .active
                        .unwrap()
                        .id,
                    active.id
                );
                assert_eq!(
                    fs::read(root.join("campaign.dat")).unwrap(),
                    b"preserve after preview"
                );
                assert_eq!(
                    fs::read(library.user_dir(ID).join("settings.ini")).ok(),
                    canonical_before
                );
            }
        }
    }

    #[tokio::test]
    async fn empty_retained_scope_rollback_preserves_authority_and_alias_refusals() {
        const ID: &str = "portable-fixture";
        for case in [
            "empty-directory",
            "case-alias",
            "active-manifest",
            "target-manifest",
            "target-runtime",
            "target-companion",
            "missing-target-authority",
            "inactive-scope",
        ] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library.clone(), provider.clone());
            service.replace_catalog_for_test(ready_persistence_catalog(false, false));
            let mut first = service
                .install(ID, None, None, None, true, |_| {})
                .await
                .unwrap();
            service.replace_catalog_for_test(ready_persistence_catalog(true, true));
            *provider.0.lock().unwrap() = server.release("v2", 2);
            let second = service.update(ID, None, None, true, |_| {}).await.unwrap();
            assert_eq!(
                service
                    .status(ID)
                    .unwrap()
                    .port_actions
                    .iter()
                    .find(|a| a.action == PortAction::Rollback)
                    .unwrap()
                    .availability,
                PortActionAvailability::Allowed,
                "baseline before {case}",
            );
            fs::write(
                second.path.join("settings.ini"),
                b"preserve uncollected choice",
            )
            .unwrap();
            match case {
                "empty-directory" => fs::create_dir(second.path.join("campaign.dat")).unwrap(),
                "case-alias" => fs::write(second.path.join("Campaign.dat"), b"case alias").unwrap(),
                "active-manifest" => {
                    fs::write(second.path.join(".portcove-manifest.json"), b"tampered").unwrap()
                }
                "target-manifest" => {
                    fs::write(first.path.join(".portcove-manifest.json"), b"tampered").unwrap()
                }
                "target-runtime" => {
                    fs::write(first.path.join("game.exe"), b"changed executable").unwrap()
                }
                "target-companion" => {
                    fs::write(first.path.join("package.txt"), b"changed package member").unwrap()
                }
                "missing-target-authority" => {
                    let manifest = first.path.join(".portcove-manifest.json");
                    let mut value: serde_json::Value =
                        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
                    assert!(
                        value
                            .as_object_mut()
                            .unwrap()
                            .remove("retained_contract")
                            .is_some()
                    );
                    value["schema_version"] = serde_json::json!(5);
                    let bytes = serde_json::to_vec(&value).unwrap();
                    fs::write(&manifest, &bytes).unwrap();
                    first.manifest_sha256 = hex::encode(Sha256::digest(&bytes));
                    library.update_install_manifest(&first).unwrap();
                    fs::write(
                        first.path.join(PSX_DATA_RECEIPT),
                        serde_json::to_vec(&serde_json::json!({"schema_version":1,"port_id":ID,
                            "install_id":first.id,"manifest_sha256":first.manifest_sha256}))
                        .unwrap(),
                    )
                    .unwrap();
                    assert!(
                        Installer::new(library.clone())
                            .unwrap()
                            .retained_catalog(&first)
                            .unwrap()
                            .is_none()
                    );
                    service.replace_catalog_for_test(ready_persistence_catalog(false, false));
                }
                _ => service.replace_catalog_for_test(ready_persistence_catalog(true, false)),
            }
            let before = fs::read(library.user_dir(ID).join("settings.ini")).ok();
            let receipts =
                [&first, &second].map(|i| fs::read(i.path.join(PSX_DATA_RECEIPT)).unwrap());
            assert!(service.rollback(ID).is_err(), "{case}");
            assert_eq!(
                library
                    .status(ID, ReleaseChannel::Stable)
                    .unwrap()
                    .active
                    .unwrap()
                    .id,
                second.id
            );
            assert_eq!(
                fs::read(second.path.join("settings.ini")).unwrap(),
                b"preserve uncollected choice"
            );
            assert_eq!(
                fs::read(library.user_dir(ID).join("settings.ini")).ok(),
                before
            );
            for (install, receipt) in [&first, &second].into_iter().zip(&receipts) {
                assert_eq!(
                    fs::read(install.path.join(PSX_DATA_RECEIPT)).unwrap(),
                    *receipt
                );
            }
        }
    }

    #[tokio::test]
    async fn receipt_governed_additive_projection_refuses_before_canonical_mutation() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider);
        service.replace_catalog_for_test(ready_persistence_catalog(false, false));
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let receipt = fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap();
        fs::write(first.path.join(LAUNCH_MARKER), b"1").unwrap();
        fs::create_dir_all(library.user_dir(ID)).unwrap();
        fs::write(
            library.user_dir(ID).join("campaign.dat"),
            b"canonical-only progress",
        )
        .unwrap();
        service.replace_catalog_for_test(ready_persistence_catalog(true, false));
        assert_eq!(
            service
                .installed_mutability_port(&first)
                .unwrap()
                .persistent_paths
                .len(),
            6
        );
        let failure = service
            .collect_user_data_from_install(ID, &first.path)
            .unwrap_err();
        assert_eq!(
            failure.presentation().presentation_key,
            "portable_data_contract_changed"
        );
        assert_eq!(
            fs::read(library.user_dir(ID).join("campaign.dat")).unwrap(),
            b"canonical-only progress"
        );
        assert_eq!(
            fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap(),
            receipt
        );
        assert!(!first.path.join("campaign.dat").exists());
        assert!(
            service
                .require_psx_restore_preflight(ID, &library.user_dir(ID))
                .is_err()
        );
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
    }

    #[tokio::test]
    async fn staged_empty_expansion_rechecks_each_data_root_and_pending_recovery() {
        const ID: &str = "portable-fixture";
        for location in ["active", "canonical", "staged"] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library.clone(), provider.clone());
            service.replace_catalog_for_test(ready_persistence_catalog(false, false));
            let first = service
                .install(ID, None, None, None, true, |_| {})
                .await
                .unwrap();
            service.replace_catalog_for_test(ready_persistence_catalog(true, true));
            assert_eq!(
                service
                    .installed_mutability_port(&first)
                    .unwrap()
                    .persistent_paths
                    .len(),
                4
            );
            *provider.0.lock().unwrap() = server.release("v2", 2);
            let staged = service.update(ID, None, None, false, |_| {}).await.unwrap();
            let root = match location {
                "active" => first.path.clone(),
                "canonical" => library.user_dir(ID),
                _ => staged.path.clone(),
            };
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("campaign.dat"), b"preserve post-stage addition").unwrap();
            assert!(
                service.update(ID, None, None, false, |_| {}).await.is_err(),
                "stage-only retry: {location}"
            );
            assert!(service.activate_staged(ID).is_err(), "{location}");
            assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
            assert_eq!(
                fs::read(root.join("campaign.dat")).unwrap(),
                b"preserve post-stage addition"
            );
            let mut operation = LifecycleOperation::new(
                Uuid::new_v4().to_string(),
                LifecycleOperationKind::Activate,
                ID,
            );
            operation.install = Some(staged.clone());
            let store = OperationStore::new(library.clone());
            store.put(&mut operation).unwrap();
            assert!(
                crate::recovery::recover_activation(&service, &store, &mut operation).is_err(),
                "{location}"
            );
            assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
            assert_eq!(service.status(ID).unwrap().staged.unwrap().id, staged.id);
            assert_eq!(
                fs::read(root.join("campaign.dat")).unwrap(),
                b"preserve post-stage addition"
            );
            assert!(!store.all().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn empty_expansion_refuses_existing_canonical_data_and_immutable_members() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        service.replace_catalog_for_test(ready_persistence_catalog(false, false));
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let receipt = fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap();
        service.replace_catalog_for_test(ready_persistence_catalog(true, true));
        *provider.0.lock().unwrap() = server.release("v2", 2);
        fs::create_dir_all(library.user_dir(ID)).unwrap();
        fs::write(library.user_dir(ID).join("campaign.dat"), []).unwrap();
        let failure = service
            .update(ID, None, None, false, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            failure.presentation().presentation_key,
            "portable_data_contract_changed"
        );
        assert_eq!(
            fs::read(library.user_dir(ID).join("campaign.dat")).unwrap(),
            b""
        );
        assert_eq!(
            fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap(),
            receipt
        );
        assert_eq!(library.all_installs().unwrap().len(), 1);
        fs::remove_file(library.user_dir(ID).join("campaign.dat")).unwrap();
        let mut to = service.catalog.port(ID).unwrap().clone();
        to.persistent_paths.push("game.exe".into());
        // Missing packaged bytes must not turn their names into adoptable data.
        fs::remove_file(first.path.join("game.exe")).unwrap();
        assert!(service.require_portable_transition(&first, &to).is_err());
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
    }

    #[tokio::test]
    async fn empty_expansion_and_data_sync_refuse_missing_active_or_inactive_authority() {
        const ID: &str = "portable-fixture";
        for active in [false, true] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library.clone(), provider.clone());
            service.replace_catalog_for_test(ready_persistence_catalog(false, false));
            let mut first = service
                .install(ID, None, None, None, active, |_| {})
                .await
                .unwrap();
            let old_port = service.installed_port(&first).unwrap();
            service
                .restore_user_data_to(&old_port, &first.path)
                .unwrap();
            let manifest = first.path.join(".portcove-manifest.json");
            let mut value: serde_json::Value =
                serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
            assert!(
                value
                    .as_object_mut()
                    .unwrap()
                    .remove("retained_contract")
                    .is_some()
            );
            // A supported pre-contract envelope, not a malformed format-6 document.
            value["schema_version"] = serde_json::json!(5);
            let bytes = serde_json::to_vec(&value).unwrap();
            fs::write(&manifest, &bytes).unwrap();
            first.manifest_sha256 = hex::encode(Sha256::digest(&bytes));
            library.update_install_manifest(&first).unwrap();
            assert!(
                Installer::new(library.clone())
                    .unwrap()
                    .retained_catalog(&first)
                    .unwrap()
                    .is_none()
            );
            let receipt = serde_json::to_vec(&serde_json::json!({
                "schema_version":1,"port_id":ID,"install_id":first.id,
                "manifest_sha256":first.manifest_sha256
            }))
            .unwrap();
            fs::write(first.path.join(PSX_DATA_RECEIPT), &receipt).unwrap();
            service.replace_catalog_for_test(ready_persistence_catalog(true, true));
            fs::create_dir_all(library.user_dir(ID)).unwrap();
            fs::write(
                library.user_dir(ID).join("campaign.dat"),
                b"preserve unknown-scope data",
            )
            .unwrap();
            let to = service.catalog.port(ID).unwrap().clone();
            assert!(
                service
                    .require_empty_persistence_expansion(&first, &to, None)
                    .is_err()
            );
            assert!(
                service
                    .collect_user_data_from_install(ID, &first.path)
                    .is_err()
            );
            assert!(
                service
                    .require_psx_restore_preflight(ID, &library.user_dir(ID))
                    .is_err()
            );
            if !active {
                // An independent fresh copy can exist, but cannot authorize that old copy.
                *provider.0.lock().unwrap() = server.release("v2", 2);
                let current = service
                    .install(ID, None, None, None, true, |_| {})
                    .await
                    .unwrap();
                let mut next = service.installed_port(&current).unwrap();
                next.persistent_paths.push("future.dat".into());
                assert!(
                    service
                        .require_portable_transition(&current, &next)
                        .is_err()
                );
            }
            assert_eq!(
                fs::read(library.user_dir(ID).join("campaign.dat")).unwrap(),
                b"preserve unknown-scope data"
            );
            assert!(!first.path.join("campaign.dat").exists());
            assert_eq!(fs::read(&manifest).unwrap(), bytes);
            assert_eq!(
                fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap(),
                receipt
            );
        }
    }

    #[tokio::test]
    async fn empty_expansion_checks_the_actual_reused_target_before_data_restoration() {
        const ID: &str = "portable-fixture";
        for populated in [false, true] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let release = server.release("v2", 2);
            let provider = Arc::new(Provider(Mutex::new(release.clone())));
            let mut service = build_service(library.clone(), provider.clone());
            service.replace_catalog_for_test(ready_persistence_catalog(true, true));
            let target = service
                .install(ID, None, None, None, false, |_| {})
                .await
                .unwrap();
            let target_port = service.installed_port(&target).unwrap();
            service
                .restore_user_data_to(&target_port, &target.path)
                .unwrap();
            let receipt = fs::read(target.path.join(PSX_DATA_RECEIPT)).unwrap();
            service.replace_catalog_for_test(ready_persistence_catalog(false, false));
            *provider.0.lock().unwrap() = server.release("v1", 1);
            let active = service
                .install(ID, None, None, None, true, |_| {})
                .await
                .unwrap();
            fs::write(active.path.join("settings.ini"), b"latest active settings").unwrap();
            if populated {
                fs::write(
                    target.path.join("campaign.dat"),
                    b"preserve retained target edit",
                )
                .unwrap();
            }
            service.replace_catalog_for_test(ready_persistence_catalog(true, true));
            *provider.0.lock().unwrap() = release;
            let result = service.install(ID, None, None, None, true, |_| {}).await;
            if populated {
                assert!(result.is_err());
                assert_eq!(service.status(ID).unwrap().active.unwrap().id, active.id);
                assert_eq!(
                    fs::read(target.path.join("campaign.dat")).unwrap(),
                    b"preserve retained target edit"
                );
                assert_eq!(
                    fs::read(target.path.join(PSX_DATA_RECEIPT)).unwrap(),
                    receipt
                );
                assert!(!library.user_dir(ID).join("campaign.dat").exists());
            } else {
                assert_eq!(result.unwrap().id, target.id);
                assert_eq!(service.status(ID).unwrap().active.unwrap().id, target.id);
                assert_eq!(
                    fs::read(target.path.join("settings.ini")).unwrap(),
                    b"latest active settings"
                );
            }
        }
    }

    #[tokio::test]
    async fn fresh_empty_expansion_refusal_retains_published_stage_and_rejects_retry() {
        const ID: &str = "portable-fixture";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        service.replace_catalog_for_test(ready_persistence_catalog(false, false));
        let first = service
            .install(ID, None, None, None, true, |_| {})
            .await
            .unwrap();
        let manifest = fs::read(first.path.join(".portcove-manifest.json")).unwrap();
        let receipt = fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap();
        fs::write(first.path.join("settings.ini"), b"preserve current choice").unwrap();
        service.replace_catalog_for_test(ready_persistence_catalog(true, true));
        assert_eq!(
            service
                .installed_mutability_port(&first)
                .unwrap()
                .persistent_paths
                .len(),
            4
        );
        let mut release = server.release("v2", 2);
        {
            let mut content = server.bytes.lock().unwrap();
            let mut zip =
                zip::ZipWriter::new_append(std::io::Cursor::new(content.clone())).unwrap();
            zip.start_file("campaign.dat", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"authenticated package default").unwrap();
            *content = zip.finish().unwrap().into_inner();
            release.asset.size = content.len() as u64;
            release.asset.sha256 = hex::encode(Sha256::digest(&*content));
        }
        *provider.0.lock().unwrap() = release;
        let failure = service
            .update(ID, None, None, false, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            failure.presentation().presentation_key,
            "portable_data_contract_changed"
        );
        let state = service.status(ID).unwrap();
        let staged = state.staged.unwrap();
        assert_eq!(failure.details["staged_install_id"], staged.id);
        assert_eq!(state.active.unwrap().id, first.id);
        assert_eq!(
            service
                .installed_port(&staged)
                .unwrap()
                .persistent_paths
                .len(),
            6
        );
        assert_eq!(
            fs::read(staged.path.join("campaign.dat")).unwrap(),
            b"authenticated package default"
        );
        assert!(!first.path.join("campaign.dat").exists());
        assert!(!library.user_dir(ID).join("campaign.dat").exists());
        assert_eq!(
            fs::read(first.path.join("settings.ini")).unwrap(),
            b"preserve current choice"
        );
        assert_eq!(
            fs::read(first.path.join(".portcove-manifest.json")).unwrap(),
            manifest
        );
        assert_eq!(
            fs::read(first.path.join(PSX_DATA_RECEIPT)).unwrap(),
            receipt
        );
        assert!(service.update(ID, None, None, false, |_| {}).await.is_err());
        assert!(service.activate_staged(ID).is_err());
        assert_eq!(service.status(ID).unwrap().active.unwrap().id, first.id);
        assert_eq!(service.status(ID).unwrap().staged.unwrap().id, staged.id);
        assert_eq!(
            fs::read(staged.path.join("campaign.dat")).unwrap(),
            b"authenticated package default"
        );
    }

    #[tokio::test]
    async fn native_publication_recovery_preserves_retained_contracts_and_current_data() {
        for case in [
            "compatible",
            "data",
            "executable",
            "environment",
            "active-bytes",
            "target-bytes",
        ] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let server = Server::new();
            let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
            let mut service = build_service(library.clone(), provider);
            let first = service
                .install("portable-fixture", None, None, None, true, |_| {})
                .await
                .unwrap();
            let mut document = service.catalog.authoritative_document().clone();
            let port = &mut document.ports[0];
            match case {
                "data" => port.persistent_paths = vec!["other.ini".into()],
                "executable" => {
                    port.executable_hints
                        .insert(Platform::WindowsX86_64, vec!["other.exe".into()]);
                }
                "environment" => {
                    port.launch_environment
                        .insert("PROFILE".into(), "another".into());
                }
                _ => {}
            }
            service.replace_catalog_for_test(
                Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap(),
            );
            let target = Installer::new(library.clone())
                .unwrap()
                .install(
                    InstallRequest {
                        port_id: "portable-fixture".into(),
                        release: server.release_in_folder(
                            "v2",
                            2,
                            "",
                            if case == "executable" {
                                "other.exe"
                            } else {
                                "game.exe"
                            },
                        ),
                        output_root: library.versions_dir().join("portable-fixture"),
                        activate: false,
                        managed: None,
                        qualification: InstallQualification::from_catalog(
                            &service.catalog,
                            "portable-fixture",
                            Platform::WindowsX86_64,
                        )
                        .unwrap(),
                    },
                    &OperationCoordinator::new("native-recovery-target", None),
                    |_| {},
                )
                .await
                .unwrap();
            // A historical journal can still request immediate activation.
            let id = Uuid::new_v4().to_string();
            let mut journal =
                LifecycleOperation::new(&id, LifecycleOperationKind::Install, "portable-fixture");
            journal.install = Some(target.clone());
            journal.activate = true;
            journal.phase = LifecyclePhase::PayloadPublished;
            journal.paths.staging = Some(library.staging_dir().join(&id));
            journal.paths.final_path = Some(target.path.clone());
            fs::create_dir_all(journal.paths.staging.as_ref().unwrap()).unwrap();
            let store = OperationStore::new(library.clone());
            store.put(&mut journal).unwrap();
            fs::write(first.path.join("settings.ini"), b"edited after staging").unwrap();
            let canonical = library.user_dir("portable-fixture").join("settings.ini");
            fs::create_dir_all(canonical.parent().unwrap()).unwrap();
            fs::write(&canonical, b"previous canonical").unwrap();
            if case == "active-bytes" {
                fs::write(first.path.join("game.exe"), b"modified active").unwrap();
            }
            if case == "target-bytes" {
                fs::write(target.path.join("game.exe"), b"modified target").unwrap();
            }
            let manifest = fs::read(target.path.join(".portcove-manifest.json")).unwrap();
            let result = crate::recovery::recover_published_install(&service, &store, &mut journal);
            let active = service.status("portable-fixture").unwrap().active.unwrap();
            if case == "compatible" {
                result.unwrap();
                assert_eq!(active.id, target.id);
                assert_eq!(
                    fs::read(target.path.join("settings.ini")).unwrap(),
                    b"edited after staging"
                );
                assert_eq!(fs::read(&canonical).unwrap(), b"edited after staging");
                assert!(store.get(&id).unwrap().is_none());
                crate::recovery::recover_published_install(&service, &store, &mut journal).unwrap();
            } else {
                assert!(result.is_err(), "{case}");
                assert_eq!(active.id, first.id, "{case}");
                assert_eq!(
                    fs::read(&canonical).unwrap(),
                    b"previous canonical",
                    "{case}"
                );
                assert!(!target.path.join("settings.ini").exists(), "{case}");
                assert!(store.get(&id).unwrap().is_some(), "{case}");
            }
            assert_eq!(
                fs::read(first.path.join("settings.ini")).unwrap(),
                b"edited after staging",
                "{case}"
            );
            assert_eq!(
                fs::read(target.path.join(".portcove-manifest.json")).unwrap(),
                manifest,
                "{case}"
            );
            assert!(first.path.is_dir() && target.path.is_dir());
        }
    }

    async fn installs_with_retained_scopes(
        service: &mut PortcoveService,
        library: &Library,
        server: &Server,
        provider: &Provider,
        expand: bool,
    ) -> (InstallRecord, InstallRecord, ResolvedRelease) {
        let first_release = provider.0.lock().unwrap().clone();
        let first = service
            .install("portable-fixture", None, None, None, false, |_| {})
            .await
            .unwrap();
        let mut document = serde_json::to_value(catalog().authoritative_document()).unwrap();
        // Provider/presentation changes must not reinterpret the old receipt.
        document["ports"][0]["summary"] = serde_json::json!("Second package fixture");
        if expand {
            document["ports"][0]["persistent_paths"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("campaign.dat"));
        }
        service.replace_catalog_for_test(Catalog::from_json(&document.to_string()).unwrap());
        *provider.0.lock().unwrap() = server.release("v2", 2);
        let second = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        assert!(
            library
                .install_by_artifact("portable-fixture", &first.artifact.sha256, None)
                .unwrap()
                .is_some()
        );
        fs::create_dir_all(library.user_dir("portable-fixture")).unwrap();
        (first, second, first_release)
    }

    #[tokio::test]
    async fn artifact_reuse_checks_the_actual_retained_data_contract_before_collection() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        let (first, second, first_release) =
            installs_with_retained_scopes(&mut service, &library, &server, &provider, true).await;
        let manifest = fs::read(first.path.join(".portcove-manifest.json")).unwrap();
        let receipt = first.path.join(PSX_DATA_RECEIPT);
        assert!(!receipt.try_exists().unwrap());
        fs::write(
            second.path.join("campaign.dat"),
            b"current runtime campaign",
        )
        .unwrap();
        fs::write(
            library.user_dir("portable-fixture").join("campaign.dat"),
            b"canonical campaign",
        )
        .unwrap();
        *provider.0.lock().unwrap() = first_release;
        let failure = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            failure.presentation().presentation_key,
            "portable_data_contract_changed"
        );
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            second.id
        );
        assert_eq!(
            fs::read(second.path.join("campaign.dat")).unwrap(),
            b"current runtime campaign"
        );
        assert_eq!(
            fs::read(library.user_dir("portable-fixture").join("campaign.dat")).unwrap(),
            b"canonical campaign"
        );
        assert_eq!(
            fs::read(first.path.join(".portcove-manifest.json")).unwrap(),
            manifest
        );
        assert!(!receipt.try_exists().unwrap());
        assert!(!first.path.join("campaign.dat").exists());
    }

    #[tokio::test]
    async fn pending_activation_recovery_checks_the_actual_retained_data_contract() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        let (first, second, _) =
            installs_with_retained_scopes(&mut service, &library, &server, &provider, true).await;
        let manifest = fs::read(first.path.join(".portcove-manifest.json")).unwrap();
        let receipt = first.path.join(PSX_DATA_RECEIPT);
        assert!(!receipt.try_exists().unwrap());
        fs::write(
            second.path.join("campaign.dat"),
            b"current runtime campaign",
        )
        .unwrap();
        fs::write(
            library.user_dir("portable-fixture").join("campaign.dat"),
            b"canonical campaign",
        )
        .unwrap();
        library.register_install(&first, false).unwrap();
        let mut operation = LifecycleOperation::new(
            Uuid::new_v4().to_string(),
            LifecycleOperationKind::Activate,
            "portable-fixture",
        );
        operation.install = Some(first.clone());
        let store = OperationStore::new(library.clone());
        store.put(&mut operation).unwrap();
        let failure =
            crate::recovery::recover_activation(&service, &store, &mut operation).unwrap_err();
        assert_eq!(
            failure.presentation().presentation_key,
            "portable_data_contract_changed"
        );
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            second.id
        );
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .staged
                .unwrap()
                .id,
            first.id
        );
        assert_eq!(
            fs::read(second.path.join("campaign.dat")).unwrap(),
            b"current runtime campaign"
        );
        assert_eq!(
            fs::read(library.user_dir("portable-fixture").join("campaign.dat")).unwrap(),
            b"canonical campaign"
        );
        assert_eq!(
            fs::read(first.path.join(".portcove-manifest.json")).unwrap(),
            manifest
        );
        assert!(!receipt.try_exists().unwrap());
        assert!(!first.path.join("campaign.dat").exists());
    }

    #[tokio::test]
    async fn artifact_reuse_with_unchanged_retained_data_contract_still_activates() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        let (first, second, first_release) =
            installs_with_retained_scopes(&mut service, &library, &server, &provider, false).await;
        let port = service.installed_port(&second).unwrap();
        service
            .prepare_launch_for_install(&port, &second, None, None)
            .unwrap();
        fs::write(second.path.join("settings.ini"), b"latest player choice").unwrap();
        *provider.0.lock().unwrap() = first_release;
        let reused = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        assert_eq!(reused.id, first.id);
        assert_eq!(
            service
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            first.id
        );
        assert_eq!(
            fs::read(first.path.join("settings.ini")).unwrap(),
            b"latest player choice"
        );
    }

    #[tokio::test]
    async fn failure_after_activation_reports_the_committed_version_and_recovers_without_reversal()
    {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(server.release("v1", 1))));
        let mut service = build_service(library.clone(), provider.clone());
        let first = service
            .install("portable-fixture", None, None, None, true, |_| {})
            .await
            .unwrap();
        fs::create_dir_all(first.path.join("data")).unwrap();
        fs::write(
            first.path.join("data/original.rom"),
            b"authorized synthetic original",
        )
        .unwrap();
        *provider.0.lock().unwrap() = server.release("v2", 2);
        struct Interrupt;
        impl LifecycleFaultInjector for Interrupt {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::ActivationMetadataCommitted {
                    Err(PortcoveError::state(
                        "fixture interruption after activation",
                    ))
                } else {
                    Ok(())
                }
            }
        }
        service.faults = Arc::new(Interrupt);
        assert!(
            service
                .update("portable-fixture", None, None, true, |_| {})
                .await
                .is_err()
        );
        let committed = service.status("portable-fixture").unwrap().active.unwrap();
        assert_eq!(committed.version, "v2");
        assert_ne!(committed.id, first.id);
        assert_eq!(
            fs::read(committed.path.join("data/original.rom")).unwrap(),
            b"authorized synthetic original"
        );
        let recovered = build_service(library, provider);
        recovered.recover_pending_operations().unwrap();
        assert_eq!(
            recovered
                .status("portable-fixture")
                .unwrap()
                .active
                .unwrap()
                .id,
            committed.id
        );
        assert_eq!(
            fs::read(first.path.join("data/original.rom")).unwrap(),
            b"authorized synthetic original"
        );
    }

    // Inert packages exercise the actual managed definition without running the
    // upstream original-data picker, player or any external original files.
    #[tokio::test]
    async fn wc1_managed_progression_keeps_supported_gui_without_core_source_inputs() {
        let id = "wing-commander-kilrathi-saga-wing-commander-reloaded-wc1-re";
        let program_name = "wc1-modern.exe";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let release = |version: &str, revision| {
            let mut release = server.release_with_files(
                version,
                revision,
                "",
                program_name,
                &[
                    ("translations/fixture.txt", b"fixture"),
                    ("voices/fixture.txt", b"fixture"),
                ],
            );
            release.asset.name = format!("wc1-re-{version}-windows-x86_64-sdl2.zip");
            release
        };
        let provider = Arc::new(Provider(Mutex::new(release("v1", 1))));
        let service = PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let definition = serde_json::to_value(service.catalog.port(id).unwrap()).unwrap();
        let assert_launch = |record: &InstallRecord| {
            let retained = service.installed_port(record).unwrap();
            assert_eq!(serde_json::to_value(&retained).unwrap(), definition);
            assert!(retained.source_profile.is_none());
            assert!(retained.persistent_paths.is_empty());
            let spec = crate::adapter::standard(AdapterKind::NativePortable)
                .launch_spec(
                    &library,
                    &retained,
                    Platform::WindowsX86_64,
                    &record.path,
                    None,
                )
                .unwrap();
            assert_eq!(
                spec.executable.file_name(),
                Some(std::ffi::OsStr::new(program_name))
            );
            assert_eq!(spec.working_directory, record.path);
            assert_eq!(spec.arguments, ["--gui"]);
            assert_eq!(spec.process_spec().fixed_arguments, ["--gui"]);
        };
        let first = service
            .install(id, None, None, None, true, |_| {})
            .await
            .unwrap();
        assert_launch(&first);
        *provider.0.lock().unwrap() = release("v2", 2);
        let second = service.update(id, None, None, true, |_| {}).await.unwrap();
        assert_eq!(second.version, "v2");
        assert_ne!(first.artifact.sha256, second.artifact.sha256);
        assert_launch(&second);
        let previous = service.rollback(id).unwrap();
        assert_eq!(previous.id, first.id);
        assert_launch(&previous);
        assert_eq!(
            serde_json::to_value(service.catalog.port(id).unwrap()).unwrap(),
            definition
        );
        assert_eq!(fs::read(previous.path.join("package.txt")).unwrap(), [1]);
        assert!(second.path.join(program_name).is_file());
    }
    // These first-party inert packages exercise retained definitions and fallback
    // preservation. They do not run SDL, upstream setup, a player or original data.
    async fn assert_profile_engine_progression(
        id: &str,
        executable: &str,
        asset_name: &str,
        wrapped: bool,
        local_state: Option<&str>,
        fault_file: Option<&str>,
    ) {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let package_files: &[(&str, &[u8])] = match id {
            "star-wars-x-wing-openxw" => &[
                ("licenses/fixture.txt", b"fixture"),
                ("resources/fixture.txt", b"fixture"),
                ("shaders/fixture.txt", b"fixture"),
                ("share/fixture.txt", b"fixture"),
            ],
            "star-wars-x-wing-alliance-openxwa"
            | "star-wars-x-wing-vs-tie-fighter-balance-of-power-openxvt" => &[
                ("licenses/fixture.txt", b"fixture"),
                ("resources/fixture.txt", b"fixture"),
                ("shaders/fixture.txt", b"fixture"),
            ],
            "elraro-atomic-bomberman" => &[("atomic_server.exe", b"MZ")],
            "moshferatu-zombies-ate-my-neighbors-pc-port" => &[("zamn.exe", b"MZ")],
            "street-fighter-iii-3rd-strike-3sx" => &[
                ("assets/fixture.txt", b"fixture"),
                ("licenses/fixture.txt", b"fixture"),
                ("shaders/fixture.txt", b"fixture"),
            ],
            "street-fighter-iii-3rd-strike-3sxw" => &[
                ("data/fixture.txt", b"fixture"),
                ("licenses/fixture.txt", b"fixture"),
                ("sf3config.exe", b"MZ"),
            ],
            "jagged-alliance-2-ja2-stracciatella" => &[
                ("externalized/fixture.txt", b"fixture"),
                ("mods/fixture.txt", b"fixture"),
                ("unittests/fixture.txt", b"fixture"),
                ("ja2-launcher.exe", b"MZ"),
                ("ja2-resource-pack.exe", b"MZ"),
            ],
            _ => &[],
        };
        let release = |version: &str, revision| {
            let folder = if wrapped {
                format!("engine-{version}/")
            } else {
                String::new()
            };
            let mut release = server.release_with_payload(
                version,
                revision,
                &folder,
                executable,
                package_files,
                package_files.is_empty()
                    && !matches!(
                        id,
                        "gunstar-heroes-gunstars"
                            | "vyruz-destruction-of-the-untel-empire-openvyruz"
                            | "kirby-letsgo-oracles-decomp"
                    ),
            );
            release.asset.name = asset_name.to_string();
            release
        };
        let catalog = crate::Catalog::embedded().unwrap();
        let port = catalog.port(id).unwrap();
        let rolling_tag = port.release.rolling_tag.as_deref();
        let first_version = rolling_tag.unwrap_or("v1");
        let second_version = rolling_tag.unwrap_or("v2");
        if local_state.is_none() {
            assert!(port.persistent_paths.is_empty());
            assert!(port.persistent_file_patterns.is_empty());
        }
        let provider = Arc::new(Provider(Mutex::new(release(first_version, 1))));
        let service = PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let definition = serde_json::to_value(service.catalog.port(id).unwrap()).unwrap();
        let launch = |record: &InstallRecord| {
            let retained = service.installed_port(record).unwrap();
            assert_eq!(serde_json::to_value(&retained).unwrap(), definition);
            assert!(retained.source_profile.is_none());
            assert!(retained.setup_marker.is_none());
            let spec = crate::adapter::standard(AdapterKind::NativePortable)
                .launch_spec(
                    &library,
                    &retained,
                    Platform::WindowsX86_64,
                    &record.path,
                    None,
                )
                .unwrap();
            assert_eq!(
                spec.executable.file_name(),
                Some(std::ffi::OsStr::new(executable))
            );
            assert_eq!(
                spec.executable.parent(),
                Some(spec.working_directory.as_path())
            );
            assert!(spec.arguments.is_empty());
            assert!(spec.process_spec().fixed_arguments.is_empty());
            spec.working_directory
        };
        let first = service
            .install(id, None, None, None, true, |_| {})
            .await
            .unwrap();
        let first_root = launch(&first);
        if let Some(local_state) = local_state {
            let state = first_root.join(local_state);
            fs::create_dir_all(state.parent().unwrap()).unwrap();
            fs::write(&state, b"synthetic local user state").unwrap();
        }
        *provider.0.lock().unwrap() = release(second_version, 2);
        let second = service.update(id, None, None, true, |_| {}).await.unwrap();
        assert_eq!(second.version, second_version);
        assert_ne!(first.id, second.id);
        if let Some(tag) = rolling_tag {
            assert_eq!(first.version, tag);
            assert_eq!(second.version, tag);
            assert_eq!(first.channel, crate::ReleaseChannel::Rolling);
            assert_eq!(second.channel, crate::ReleaseChannel::Rolling);
        }
        assert_ne!(first.artifact.sha256, second.artifact.sha256);
        let second_root = launch(&second);
        if let Some(local_state) = local_state {
            assert_eq!(
                fs::read(second_root.join(local_state)).unwrap(),
                b"synthetic local user state"
            );
        }
        let previous = service.rollback(id).unwrap();
        assert_eq!(previous.id, first.id);
        let previous_root = launch(&previous);
        if let Some(local_state) = local_state {
            assert_eq!(
                fs::read(previous_root.join(local_state)).unwrap(),
                b"synthetic local user state"
            );
        }
        assert_eq!(
            serde_json::to_value(service.catalog.port(id).unwrap()).unwrap(),
            definition
        );
        assert!(second_root.join(executable).is_file());
        if let Some(name) = fault_file {
            let preview = service.preview_removal(id).unwrap();
            let consent = service
                .authorize_removal(id, &preview.preview_sha256)
                .unwrap();
            // Unknown player-side data no longer holds (#5359); a library does.
            let unknown = previous_root.join(format!("{name}.dll"));
            fs::write(&unknown, b"unclaimed fallback pilot; preserve exact bytes").unwrap();
            let error = service
                .update(id, None, None, true, |_| {})
                .await
                .unwrap_err();
            assert_eq!(
                error.presentation().presentation_key,
                "portable_runtime_modified"
            );
            assert!(service.preview_removal(id).is_err());
            let removal = service.remove(id, &consent.token).unwrap_err();
            assert_eq!(
                removal.presentation().presentation_key,
                "portable_runtime_modified"
            );
            assert_eq!(service.status(id).unwrap().active.unwrap().id, first.id);
            assert_eq!(
                fs::read(unknown).unwrap(),
                b"unclaimed fallback pilot; preserve exact bytes"
            );
            if let Some(local_state) = local_state {
                assert_eq!(
                    fs::read(previous_root.join(local_state)).unwrap(),
                    b"synthetic local user state"
                );
            }
            assert_eq!(fs::read(previous_root.join("package.txt")).unwrap(), [1]);
            assert!(previous_root.join(executable).is_file());
            assert!(second_root.join(executable).is_file());
        }
    }

    #[tokio::test]
    async fn atlantis_native_managed_progression_preserves_dedicated_fallback_without_source_import()
     {
        assert_profile_engine_progression(
            "atlantis-the-lost-tales-atlantis-native",
            "atlantis-native.exe",
            "atlantis-native-windows-x64.zip",
            false,
            Some("atlantis-native-data/games.txt"),
            None,
        )
        .await;
    }

    #[tokio::test]
    async fn openxw_managed_progression_retains_unknown_fallback_pilot_on_maintenance_refusal() {
        assert_profile_engine_progression(
            "star-wars-x-wing-openxw",
            "OpenXW.exe",
            "openxw-test-windows-x86_64-release.zip",
            true,
            Some("config.yaml"),
            Some("PILOT.PLT"),
        )
        .await;
    }

    #[tokio::test]
    async fn openxvt_managed_progression_retains_unknown_fallback_pilot_on_maintenance_refusal() {
        assert_profile_engine_progression(
            "star-wars-x-wing-vs-tie-fighter-balance-of-power-openxvt",
            "OpenXvT.exe",
            "openxvt-test-windows-x86_64-release.zip",
            true,
            Some("config.yaml"),
            Some("pilot.pl2"),
        )
        .await;
    }

    #[tokio::test]
    async fn openxwa_managed_progression_retains_unknown_fallback_pilot_on_maintenance_refusal() {
        assert_profile_engine_progression(
            "star-wars-x-wing-alliance-openxwa",
            "OpenXWA.exe",
            "openxwa-test-windows-x86_64-release.zip",
            true,
            Some("config.yaml"),
            Some("Pilot0.plt"),
        )
        .await;
    }
    #[tokio::test]
    async fn gunstars_managed_progression_preserves_default_paths_without_core_rom_import() {
        assert_profile_engine_progression(
            "gunstar-heroes-gunstars",
            "gunstar.exe",
            "gunstars-test-windows-x64.zip",
            true,
            Some("states/slot1.state"),
            None,
        )
        .await;
    }

    #[tokio::test]
    async fn atomic_bomberman_managed_progression_preserves_local_free_assets_with_external_profile()
     {
        assert_profile_engine_progression(
            "elraro-atomic-bomberman",
            "atomic.exe",
            "atomic-bomberman-modern-windows-x64.zip",
            true,
            Some("free-assets/free-assets.txt"),
            None,
        )
        .await;
    }

    #[tokio::test]
    async fn ja2_stracciatella_managed_progression_keeps_external_profiles_unowned() {
        assert_profile_engine_progression(
            "jagged-alliance-2-ja2-stracciatella",
            "ja2.exe",
            "ja2-stracciatella_fixture_win-msvc64-142.zip",
            true,
            None,
            Some("unexpected-local-profile.dat"),
        )
        .await;
    }

    #[tokio::test]
    async fn openvyruz_managed_progression_preserves_only_declared_local_fallback() {
        assert_profile_engine_progression(
            "vyruz-destruction-of-the-untel-empire-openvyruz",
            "Vyruz.exe",
            "OpenVyruz-fixture-windows-x64.zip",
            true,
            Some("OpenVyruz/game-folder.txt"),
            None,
        )
        .await;
    }

    #[tokio::test]
    async fn three_sx_rolling_progression_replaces_changed_artifact_at_unchanged_tag() {
        assert_profile_engine_progression(
            "street-fighter-iii-3rd-strike-3sx",
            "3sx.exe",
            "3SX-fixture-windows.zip",
            true,
            None,
            Some("unexpected-local-profile.dat"),
        )
        .await;
    }

    #[tokio::test]
    async fn three_sxw_managed_progression_preserves_memory_cards_and_holds_interrupted_probe() {
        assert_profile_engine_progression(
            "street-fighter-iii-3rd-strike-3sxw",
            "SF3.exe",
            "3SX-fixture-windows.zip",
            true,
            Some("data/saves/slot1/card.save"),
            Some("data/.3sx-write-test-0000000000000001-00000002.tmp"),
        )
        .await;
    }

    #[tokio::test]
    async fn zamn_managed_progression_preserves_interrupted_default_quicksave() {
        assert_profile_engine_progression(
            "moshferatu-zombies-ate-my-neighbors-pc-port",
            "zamn_launcher.exe",
            "zamn-windows-x86_64.zip",
            true,
            Some("zamn.quicksave.tmp"),
            None,
        )
        .await;
    }

    #[tokio::test]
    async fn oracles_managed_progression_preserves_unfinished_portable_profile() {
        assert_profile_engine_progression(
            "kirby-letsgo-oracles-decomp",
            "Oracles.exe",
            "Oracles-windows-x64.zip",
            true,
            Some("oracles-data.part/retained/in-progress.dat"),
            None,
        )
        .await;
    }

    // Inert packages verify the actual definition, not the upstream player or ROM.
    #[tokio::test]
    async fn power_dozer_managed_progression_preserves_data_across_versioned_wrappers_2557() {
        let id = "blast-corps-power-dozer";
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let release = |version: &str, revision| {
            let folder = format!("power-dozer-{version}-windows-x86_64/");
            let mut release = server.release_with_payload(
                version,
                revision,
                &folder,
                "power-dozer.exe",
                &[
                    ("licenses/fixture.txt", b"fixture"),
                    ("Run Power Dozer.cmd", b"fixture"),
                ],
                false,
            );
            release.asset.name = format!("power-dozer-{version}-windows-x86_64.zip");
            release
        };
        let provider = Arc::new(Provider(Mutex::new(release("v0.84", 1))));
        let service = PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let definition = serde_json::to_value(service.catalog.port(id).unwrap()).unwrap();
        let launch = |record: &InstallRecord| {
            let retained = service.installed_port(record).unwrap();
            assert_eq!(serde_json::to_value(&retained).unwrap(), definition);
            assert!(retained.source_profile.is_none());
            assert!(retained.source_environment.is_none());
            assert!(retained.user_data_environment.is_none());
            assert!(retained.setup_marker.is_none());
            assert_eq!(retained.persistent_paths, ["data"]);
            let spec = crate::adapter::standard(AdapterKind::NativePortable)
                .launch_spec(
                    &library,
                    &retained,
                    Platform::WindowsX86_64,
                    &record.path,
                    None,
                )
                .unwrap();
            assert_eq!(
                spec.executable.file_name(),
                Some(std::ffi::OsStr::new("power-dozer.exe"))
            );
            assert_eq!(
                spec.executable.parent(),
                Some(spec.working_directory.as_path())
            );
            assert!(spec.arguments.is_empty());
            assert_eq!(spec.environment["BLASTCORPS_DATA_DIR"], "data");
            let process = spec.process_spec();
            let command = crate::ChildProcessPolicy::game_command(&process, &[]).unwrap();
            // A concrete explicit entry is applied after inherited environment by
            // the shared process owner; do not change global env in parallel tests.
            assert_eq!(
                command
                    .get_envs()
                    .find(|(key, _)| *key == "BLASTCORPS_DATA_DIR")
                    .unwrap()
                    .1,
                Some(std::ffi::OsStr::new("data"))
            );
            assert_eq!(
                command.get_current_dir(),
                Some(spec.working_directory.as_path())
            );
            spec.working_directory
        };
        let first = service
            .install(id, None, None, None, true, |_| {})
            .await
            .unwrap();
        let first_root = launch(&first);
        let files = [
            "cache/rom.z64",
            "eeprom.bin",
            "controller-pak.bin",
            "settings.json",
            "controls.json",
            "settings.json.bak",
            "unfinished.tmp",
            "import-staging/player.dat",
        ];
        for relative in files {
            let path = first_root.join("data").join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("synthetic latest {relative}")).unwrap();
        }
        *provider.0.lock().unwrap() = release("v0.85", 2);
        let second = service.update(id, None, None, true, |_| {}).await.unwrap();
        let second_root = launch(&second);
        assert_eq!(second.version, "v0.85");
        assert_ne!(first.id, second.id);
        assert_ne!(first_root.file_name(), second_root.file_name());
        for relative in files {
            assert_eq!(
                fs::read(second_root.join("data").join(relative)).unwrap(),
                format!("synthetic latest {relative}").as_bytes()
            );
        }
        fs::write(
            second_root.join("data/eeprom.bin"),
            b"latest synthetic committed EEPROM",
        )
        .unwrap();
        let previous = service.rollback(id).unwrap();
        assert_eq!(previous.id, first.id);
        let previous_root = launch(&previous);
        assert_eq!(
            fs::read(previous_root.join("data/eeprom.bin")).unwrap(),
            b"latest synthetic committed EEPROM"
        );
        for relative in files.into_iter().filter(|path| *path != "eeprom.bin") {
            assert_eq!(
                fs::read(previous_root.join("data").join(relative)).unwrap(),
                format!("synthetic latest {relative}").as_bytes()
            );
        }
        let preview = service.preview_removal(id).unwrap();
        let consent = service
            .authorize_removal(id, &preview.preview_sha256)
            .unwrap();
        fs::write(
            previous_root.join("unexpected-runtime.dll"),
            b"unowned change",
        )
        .unwrap();
        assert_eq!(
            service
                .update(id, None, None, true, |_| {})
                .await
                .unwrap_err()
                .presentation()
                .presentation_key,
            "portable_runtime_modified"
        );
        assert_eq!(
            service
                .remove(id, &consent.token)
                .unwrap_err()
                .presentation()
                .presentation_key,
            "portable_runtime_modified"
        );
        assert_eq!(
            fs::read(previous_root.join("unexpected-runtime.dll")).unwrap(),
            b"unowned change"
        );
        assert_eq!(
            fs::read(previous_root.join("data/eeprom.bin")).unwrap(),
            b"latest synthetic committed EEPROM"
        );
        assert_eq!(service.status(id).unwrap().active.unwrap().id, first.id);
    }

    // Actual embedded definition; all packages/state below are inert first-party
    // fixtures. No upstream player, ROM, compiler, GUI or real save is executed.
    const TAILS_1895: &str = "mechakotik-tails-adventure";
    const TAILS_DEFAULT_CONFIG: &[u8] = b"main_volume 8\nmusic_volume 8\n";

    fn tails_1895_release(server: &Server, version: &str, revision: u8) -> ResolvedRelease {
        let mut release = server.release_with_files(
            version,
            revision,
            "",
            "tails-adventure.exe",
            &[
                ("assets/default_config", TAILS_DEFAULT_CONFIG),
                ("assets/fixture-resource.bin", &[revision]),
            ],
        );
        release.asset.name = format!("tails-adventure-{version}-windows.zip");
        release
    }

    fn tails_1895_launch_root(service: &PortcoveService, install: &InstallRecord) -> PathBuf {
        let port = service.installed_port(install).unwrap();
        assert_eq!(port.id, TAILS_1895);
        assert_eq!(port.adapter, AdapterKind::NativePortable);
        assert_eq!(port.persistent_paths, ["config", "mods"]);
        assert!(port.source_profile.is_none());
        assert!(port.setup_marker.is_none());
        let spec = crate::adapter::standard(AdapterKind::NativePortable)
            .launch_spec(
                &service.library,
                &port,
                Platform::WindowsX86_64,
                &install.path,
                None,
            )
            .unwrap();
        assert_eq!(
            spec.executable.file_name(),
            Some(std::ffi::OsStr::new("tails-adventure.exe"))
        );
        assert_eq!(
            spec.executable.parent(),
            Some(spec.working_directory.as_path())
        );
        assert!(spec.arguments.is_empty());
        assert!(spec.process_spec().fixed_arguments.is_empty());
        spec.working_directory
    }

    fn tails_1895_write_state(root: &Path, config: &[u8], palette: &[u8]) {
        // Model the actual active runtime coordinate, not an out-of-band write
        // to canonical data. config is a FILE, never a directory.
        fs::write(root.join("config"), config).unwrap();
        fs::create_dir_all(root.join("mods/player/nested")).unwrap();
        fs::write(root.join("mods/player/nested/palette.bin"), palette).unwrap();
    }

    fn tails_1895_assert_state(root: &Path, config: &[u8], palette: &[u8]) {
        assert!(root.join("config").is_file());
        assert_eq!(fs::read(root.join("config")).unwrap(), config);
        assert_eq!(
            fs::read(root.join("mods/player/nested/palette.bin")).unwrap(),
            palette
        );
    }

    fn tails_1895_http_json(value: &serde_json::Value) -> String {
        let body = value.to_string();
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn tails_nativeportable_provider_and_pristine_config_file_absence_1895() {
        let catalog = crate::Catalog::embedded().unwrap();
        let port = catalog.port(TAILS_1895).unwrap();
        let definition = serde_json::to_value(port).unwrap();
        assert_eq!(port.release.repository, "mechakotik/tails-adventure");
        assert!(port.release.rolling_tag.is_none());
        assert!(port.release.direct.is_empty());

        // N is retained official metadata. N+1 and the refusal controls are
        // synthetic; they do not qualify a future package or save format.
        let observed = serde_json::json!({
            "tag_name": "v0.3.2-1", "draft": false, "prerelease": false,
            "published_at": null,
            "assets": [{
                "name": "tails-adventure-v0.3.2-1-windows.zip",
                "browser_download_url": "https://downloads.example.invalid/tails-adventure-v0.3.2-1-windows.zip",
                "size": 6625286,
                "digest": "sha256:3dac0a4d470046b76a72d8e5d8f69afe766920d54f0585e69e5119db5702dd6e"
            }]
        });
        let mut successor = observed.clone();
        successor["tag_name"] = serde_json::json!("v0.3.3-1");
        successor["assets"][0]["name"] = serde_json::json!("tails-adventure-v0.3.3-1-windows.zip");
        successor["assets"][0]["browser_download_url"] = serde_json::json!(
            "https://downloads.example.invalid/tails-adventure-v0.3.3-1-windows.zip"
        );
        successor["assets"][0]["digest"] = serde_json::json!(format!("sha256:{}", "b".repeat(64)));
        for (release, version, digest) in [
            (
                &observed,
                "v0.3.2-1",
                "3dac0a4d470046b76a72d8e5d8f69afe766920d54f0585e69e5119db5702dd6e".to_owned(),
            ),
            (&successor, "v0.3.3-1", "b".repeat(64)),
        ] {
            let (origin, requests, server) = crate::test_http::serve_http(vec![
                tails_1895_http_json(&serde_json::json!({"archived": false})),
                tails_1895_http_json(&serde_json::json!([release])),
            ]);
            let selected = crate::GithubReleaseProvider::with_api_root(origin)
                .unwrap()
                .resolve(port, ReleaseChannel::Stable, Platform::WindowsX86_64)
                .await
                .unwrap();
            assert_eq!(selected.version, version);
            assert_eq!(selected.channel, ReleaseChannel::Stable);
            assert_eq!(selected.asset.sha256, digest);
            assert_eq!(
                selected.asset.name,
                format!("tails-adventure-{version}-windows.zip")
            );
            server.join().unwrap();
            assert_eq!(requests.try_iter().count(), 2);
        }
        for mutation in ["wrong-platform", "ambiguous", "missing-integrity"] {
            let mut release = successor.clone();
            match mutation {
                "wrong-platform" => {
                    release["assets"][0]["name"] =
                        serde_json::json!("tails-adventure-v0.3.3-1-linux-amd64.tar.xz")
                }
                "missing-integrity" => release["assets"][0]["digest"] = serde_json::Value::Null,
                "ambiguous" => {
                    let mut other = release["assets"][0].clone();
                    other["name"] =
                        serde_json::json!("tails-adventure-v0.3.3-1-alternate-windows.zip");
                    other["browser_download_url"] = serde_json::json!(
                        "https://downloads.example.invalid/tails-adventure-v0.3.3-1-alternate-windows.zip"
                    );
                    release["assets"].as_array_mut().unwrap().push(other);
                }
                _ => unreachable!(),
            }
            let (origin, _, server) = crate::test_http::serve_http(vec![
                tails_1895_http_json(&serde_json::json!({"archived": false})),
                tails_1895_http_json(&serde_json::json!([release])),
            ]);
            let error = crate::GithubReleaseProvider::with_api_root(origin)
                .unwrap()
                .resolve(port, ReleaseChannel::Stable, Platform::WindowsX86_64)
                .await
                .unwrap_err();
            assert_eq!(
                error.code,
                match mutation {
                    "ambiguous" => crate::ErrorCode::Conflict,
                    "missing-integrity" => crate::ErrorCode::Verification,
                    _ => crate::ErrorCode::NotFound,
                },
                "{mutation}"
            );
            server.join().unwrap();
        }
        assert_eq!(serde_json::to_value(port).unwrap(), definition);

        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(tails_1895_release(
            &server, "v0.3.2-1", 1,
        ))));
        let service = PortcoveService::with_provider(library.clone(), provider).unwrap();
        let first = service
            .install(TAILS_1895, None, None, None, true, |_| {})
            .await
            .unwrap();
        let root = tails_1895_launch_root(&service, &first);
        assert_eq!(
            fs::read(root.join("assets/default_config")).unwrap(),
            TAILS_DEFAULT_CONFIG
        );
        assert!(!first.path.join(LAUNCH_MARKER).exists());
        service.restore_retained_user_data_to(&first).unwrap();
        for relative in ["config", "mods"] {
            assert!(!root.join(relative).exists());
            assert!(!library.user_dir(TAILS_1895).join(relative).exists());
        }
    }

    #[tokio::test]
    async fn tails_nativeportable_progression_rollback_backup_restore_recovery_1895() {
        let clock = std::time::Instant::now();
        let phase = |name: &str| println!("Tails1895 {name}: {:?}", clock.elapsed());
        phase("start");
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(tails_1895_release(
            &server, "v0.3.2-1", 1,
        ))));
        let mut service =
            PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let definition = serde_json::to_value(service.catalog.port(TAILS_1895).unwrap()).unwrap();
        let first = service
            .install(TAILS_1895, None, None, None, true, |_| {})
            .await
            .unwrap();
        phase("first install complete");
        let first_root = tails_1895_launch_root(&service, &first);
        let saved = b"main_volume 8\nslot_0_progress 1\n";
        let current = b"main_volume 6\nslot_0_progress 2\n";
        let latest = b"main_volume 5\nslot_0_progress 3\n";
        tails_1895_write_state(&first_root, saved, b"mod revision1");
        let backup = service.create_backup(TAILS_1895).unwrap();
        tails_1895_assert_state(&backup.path.join("data"), saved, b"mod revision1");
        phase("backup complete");
        tails_1895_write_state(&first_root, current, b"mod revision2");
        *provider.0.lock().unwrap() = tails_1895_release(&server, "v0.3.3-1", 2);
        assert!(
            service
                .check_update(TAILS_1895)
                .await
                .unwrap()
                .update_available
        );
        let second = service
            .update(TAILS_1895, None, None, true, |_| {})
            .await
            .unwrap();
        phase("second install complete");
        assert_ne!(first.id, second.id);
        assert_ne!(first.artifact.sha256, second.artifact.sha256);
        let second_root = tails_1895_launch_root(&service, &second);
        tails_1895_assert_state(&second_root, current, b"mod revision2");
        assert_eq!(
            fs::read(second_root.join("assets/fixture-resource.bin")).unwrap(),
            [2]
        );
        tails_1895_write_state(&second_root, latest, b"mod revision3");
        let previous = service.rollback(TAILS_1895).unwrap();
        assert_eq!(previous.id, first.id);
        phase("rollback complete");
        let previous_root = tails_1895_launch_root(&service, &previous);
        tails_1895_assert_state(&previous_root, latest, b"mod revision3");
        assert_eq!(
            fs::read(previous_root.join("assets/fixture-resource.bin")).unwrap(),
            [1]
        );

        let preview = service
            .preview_backup_action(TAILS_1895, &backup.id, BackupAction::Restore)
            .unwrap();
        let consent = service
            .authorize_backup_action(
                TAILS_1895,
                &backup.id,
                BackupAction::Restore,
                &preview.preview_sha256,
            )
            .unwrap();
        let restored = service
            .restore_backup(TAILS_1895, &backup.id, &consent.token)
            .unwrap();
        tails_1895_assert_state(&previous_root, saved, b"mod revision1");
        tails_1895_assert_state(
            &restored.safety_backup.unwrap().path.join("data"),
            latest,
            b"mod revision3",
        );

        phase("consented restore and safety backup complete");

        struct Interrupt;
        impl LifecycleFaultInjector for Interrupt {
            fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
                if point == LifecycleFaultPoint::ActivationMetadataCommitted {
                    Err(PortcoveError::state(
                        "Tails fixture interruption after committed activation",
                    ))
                } else {
                    Ok(())
                }
            }
        }
        tails_1895_write_state(&previous_root, current, b"mod revision2");
        *provider.0.lock().unwrap() = tails_1895_release(&server, "v0.3.4-1", 3);
        service.faults = Arc::new(Interrupt);
        assert!(
            service
                .update(TAILS_1895, None, None, true, |_| {})
                .await
                .is_err()
        );
        phase("interrupted committed update observed");
        let committed = service.status(TAILS_1895).unwrap().active.unwrap();
        assert_eq!(committed.version, "v0.3.4-1");
        assert_ne!(committed.id, first.id);
        let recovered = PortcoveService::with_provider(library.clone(), provider).unwrap();
        recovered.recover_pending_operations().unwrap();
        phase("pending recovery complete");
        assert_eq!(
            recovered.status(TAILS_1895).unwrap().active.unwrap().id,
            committed.id
        );
        let root = tails_1895_launch_root(&recovered, &committed);
        tails_1895_assert_state(&root, current, b"mod revision2");
        assert_eq!(
            serde_json::to_value(recovered.catalog.port(TAILS_1895).unwrap()).unwrap(),
            definition
        );
        phase("preservation and unchanged definition verified");
    }

    #[tokio::test]
    async fn tails_nativeportable_cancel_immutable_refusal_removal_preservation_1895() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = Server::new();
        let provider = Arc::new(Provider(Mutex::new(tails_1895_release(
            &server, "v0.3.2-1", 1,
        ))));
        let service = PortcoveService::with_provider(library.clone(), provider.clone()).unwrap();
        let first = service
            .install(TAILS_1895, None, None, None, true, |_| {})
            .await
            .unwrap();
        let root = tails_1895_launch_root(&service, &first);
        let config = b"main_volume 7\nslot_0_progress 4\n";
        tails_1895_write_state(&root, config, b"retained player mod");
        *provider.0.lock().unwrap() = tails_1895_release(&server, "v0.3.3-1", 2);
        let cancelled = service
            .update(TAILS_1895, None, None, true, |event| {
                if matches!(event.event, crate::OperationEventKind::Started) {
                    service.request_cancellation(&event.operation_id).unwrap();
                }
            })
            .await
            .unwrap_err();
        assert_eq!(cancelled.code, crate::ErrorCode::Cancelled);
        assert_eq!(
            service.status(TAILS_1895).unwrap().active.unwrap().id,
            first.id
        );
        tails_1895_assert_state(&root, config, b"retained player mod");
        service.recover_pending_operations().unwrap();

        let preview = service.preview_removal(TAILS_1895).unwrap();
        let consent = service
            .authorize_removal(TAILS_1895, &preview.preview_sha256)
            .unwrap();
        let modified = b"player-edited immutable default config";
        fs::write(root.join("assets/default_config"), modified).unwrap();
        let error = service
            .update(TAILS_1895, None, None, true, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            error.presentation().presentation_key,
            "portable_runtime_modified"
        );
        assert!(service.preview_removal(TAILS_1895).is_err());
        assert_eq!(
            service
                .remove(TAILS_1895, &consent.token)
                .unwrap_err()
                .presentation()
                .presentation_key,
            "portable_runtime_modified"
        );
        assert_eq!(
            fs::read(root.join("assets/default_config")).unwrap(),
            modified
        );
        tails_1895_assert_state(&root, config, b"retained player mod");
        assert_eq!(
            service.status(TAILS_1895).unwrap().active.unwrap().id,
            first.id
        );

        // The refusal stays observable above. Model the user's explicit
        // preservation/reconciliation; do not silently discard changed assets.
        let preserved = temporary.path().join("preserved-player-default_config");
        fs::copy(root.join("assets/default_config"), &preserved).unwrap();
        fs::write(root.join("assets/default_config"), TAILS_DEFAULT_CONFIG).unwrap();
        let preview = service.preview_removal(TAILS_1895).unwrap();
        let consent = service
            .authorize_removal(TAILS_1895, &preview.preview_sha256)
            .unwrap();
        service.remove(TAILS_1895, &consent.token).unwrap();
        assert!(service.status(TAILS_1895).unwrap().active.is_none());
        tails_1895_assert_state(
            &library.user_dir(TAILS_1895),
            config,
            b"retained player mod",
        );
        assert_eq!(fs::read(preserved).unwrap(), modified);
        let installed = service
            .install(TAILS_1895, None, None, None, true, |_| {})
            .await
            .unwrap();
        let installed_root = tails_1895_launch_root(&service, &installed);
        tails_1895_assert_state(&installed_root, config, b"retained player mod");
        assert_eq!(
            fs::read(installed_root.join("assets/default_config")).unwrap(),
            TAILS_DEFAULT_CONFIG
        );
    }
}
