//! Bounded launch-only registration of an installation selected by its user.
use super::*;

impl PortcoveService {
    /// Review a specific upstream project and an executable the player selected.
    /// The provider receives only the project address. The temporary listing
    /// cannot enter the public catalog or grant any managed operation.
    pub async fn preview_personal_github_runtime(
        &self,
        project_url: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
    ) -> Result<crate::PersonalProjectRuntimePreview> {
        let (project, service) = self.personal_github_runtime_context(project_url).await?;
        let registration = service.preview_user_selected_runtime(
            &format!("github-{}", project.id),
            executable,
            working_directory,
            arguments,
        )?;
        Ok(crate::PersonalProjectRuntimePreview {
            repository_id: project.id,
            project_url: format!("https://github.com/{}", project.full_name),
            registration,
        })
    }

    /// Save the exact reviewed private registration using the existing exclusive
    /// installation owner and immutable review checks.
    pub async fn register_personal_github_runtime(
        &self,
        project_url: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
        expected_preview_sha256: &str,
    ) -> Result<ExternalRuntimeRecord> {
        let (project, service) = self.personal_github_runtime_context(project_url).await?;
        let port_id = format!("github-{}", project.id);
        let authorization = service.authorize_user_selected_runtime(
            &port_id,
            executable,
            working_directory,
            arguments,
            expected_preview_sha256,
        )?;
        service.register_user_selected_runtime(
            &port_id,
            executable,
            working_directory,
            arguments,
            &authorization.token,
        )
    }

    async fn personal_github_runtime_context(
        &self,
        project_url: &str,
    ) -> Result<(crate::release::CatalogGithubRepository, Self)> {
        let project = crate::GithubReleaseProvider::for_personal_project_lookup()?
            .public_catalog_repository(project_url)
            .await?;
        let service = self.personal_runtime_context(project.id, &project.full_name)?;
        Ok((project, service))
    }

    fn personal_runtime_context(&self, repository_id: u64, full_name: &str) -> Result<Self> {
        let (current, provenance) = self.library.load_catalog()?;
        let listing = crate::PortListing::private_github_project(repository_id, full_name)?;
        current.require_personal_project_unlisted(&listing)?;
        Library::require_no_legacy_personal_project_registration(
            &self.library.connection()?,
            &listing,
        )?;
        let private_catalog = Catalog::for_user_selected_listing(listing)?;
        let mut service = Self::from_catalog(
            self.library.clone(),
            self.releases.clone(),
            private_catalog,
            provenance,
        );
        service.personal_registration = true;
        Ok(service)
    }

    #[cfg(test)]
    pub(crate) fn fixture_personal_runtime_context(
        &self,
        repository_id: u64,
        full_name: &str,
    ) -> Result<Self> {
        self.personal_runtime_context(repository_id, full_name)
    }

    pub(super) fn require_user_selected_path_ownership(
        &self,
        executable: &Path,
        working_directory: &Path,
    ) -> Result<()> {
        // Metadata names only this library's claimed trees. Do not infer ownership
        // from output preferences, inspect foreign libraries or scan game folders.
        let mut owned = self
            .library
            .output_roots()?
            .into_iter()
            .map(|root| root.path)
            .collect::<Vec<_>>();
        owned.extend(
            self.library
                .all_installs()?
                .into_iter()
                .map(|install| install.path),
        );
        let executable = managed_overlap_key(executable)?;
        let working_directory = managed_overlap_key(working_directory)?;
        for root in owned {
            if !root.is_absolute() {
                return Err(PortcoveError::state(
                    "recorded managed runtime path is not absolute",
                ));
            }
            // Reachable records use current canonical spelling. An unrelated
            // offline root remains comparable without becoming a global blocker.
            let root = fs::canonicalize(&root).unwrap_or(root);
            let root = managed_overlap_key(&root)?;
            if executable.starts_with(&root)
                || working_directory.starts_with(&root)
                || root.starts_with(&working_directory)
            {
                return Err(PortcoveError::conflict(
                    "selected launch paths overlap this library's managed installation or claimed output; use the managed entry for those files",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn check_user_selected_runtime_record(
        &self,
        record: &ExternalRuntimeRecord,
        spec: &crate::UserPreparedRuntimeSpec,
    ) -> Result<()> {
        crate::external_runtime::check_user_selected_record(record, spec, self.library.root())?;
        self.require_user_selected_path_ownership(&record.executable, &record.path)
    }

    pub(super) fn check_user_selected_retained_runtime(
        &self,
        record: &ExternalRuntimeRecord,
        catalog: &Catalog,
    ) -> Result<()> {
        if self
            .library
            .all_installs()?
            .iter()
            .any(|install| install.port_id == record.port_id)
        {
            return Err(PortcoveError::state(
                "managed installation and user-selected registration both exist for this port",
            ));
        }
        if catalog.is_user_selected_listing(&record.port_id) {
            crate::external_runtime::check_user_selected_listing_record(
                record,
                self.library.root(),
            )?;
            self.require_user_selected_path_ownership(&record.executable, &record.path)
        } else {
            let port = catalog.port(&record.port_id)?;
            let spec = port
                .release
                .user_prepared
                .get(&record.platform)
                .ok_or_else(|| {
                    PortcoveError::verification(
                        "retained selected runtime has no platform contract",
                    )
                })?;
            self.check_user_selected_runtime_record(record, spec)
        }
    }

    fn require_user_selected_registration_available(&self, port_id: &str) -> Result<()> {
        let state = self.library.status(port_id, ReleaseChannel::Stable)?;
        if state.external_runtime.is_some()
            || self
                .library
                .all_installs()?
                .iter()
                .any(|install| install.port_id == port_id)
        {
            return Err(PortcoveError::conflict(
                "this port already has an installation; selecting another route requires explicitly removing the existing installation or registration",
            ));
        }
        Ok(())
    }

    fn current_user_selected_definition(&self, port_id: &str) -> Result<Option<&PortDefinition>> {
        let Some(port) = self.catalog.ports().iter().find(|port| port.id == port_id) else {
            return Ok(None);
        };
        if port.release.provider != ReleaseSource::UserPrepared {
            return Ok(None);
        }
        let Some(spec) = port
            .release
            .user_prepared
            .get(&Platform::current()?)
            .filter(|spec| spec.trust == crate::ExternalRuntimeTrust::UserSelected)
        else {
            return Ok(None);
        };
        // Preserve the existing accepted selected-runtime route and its retained
        // authority. New directory presentation bounds cannot redefine it.
        crate::external_runtime::validate_user_selected_route(port, spec)?;
        self.require_definition_operation(
            &self.catalog,
            port,
            DefinitionOperationContext::observed(
                DefinitionOperation::RegisterExternal,
                false,
                true,
            ),
        )?;
        Ok(Some(port))
    }

    fn resolve_selected_application(
        &self,
        port_id: &str,
        executable: &Path,
    ) -> Result<Option<PathBuf>> {
        let platform = Platform::current()?;
        let hints = self
            .catalog
            .port(port_id)
            .ok()
            .and_then(|port| port.executable_hints.get(&platform))
            .map(Vec::as_slice)
            .unwrap_or_default();
        super::setup_discovery::resolve_selected_bundle(executable, platform, hints)
    }

    pub fn preview_user_selected_runtime(
        &self,
        port_id: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
    ) -> Result<ExternalRuntimePreview> {
        self.user_selected_runtime_preview(
            port_id,
            executable,
            working_directory,
            arguments,
            &|| Ok(()),
        )
    }

    fn user_selected_runtime_preview(
        &self,
        port_id: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
        checkpoint: &dyn Fn() -> Result<()>,
    ) -> Result<ExternalRuntimePreview> {
        let pending = self.pending_user_selection(port_id)?;
        let listing = match &pending {
            Some((record, _)) => &record.listing,
            None => self.catalog.listing(port_id)?,
        };
        let selected_definition = if pending.is_none() {
            self.current_user_selected_definition(port_id)?
        } else {
            None
        };
        if selected_definition.is_none() {
            listing.validate()?;
        }
        // This is an explicit alternative ownership route. Descriptive platform
        // guesses and managed package holds grant neither trust nor denial of an
        // unrelated native executable selected by the user.
        let application = self.resolve_selected_application(port_id, executable)?;
        let executable = application.as_deref().unwrap_or(executable);
        let mut preview = crate::external_runtime::preview_user_selected(
            listing,
            executable,
            working_directory,
            arguments,
            self.library.root(),
            checkpoint,
        )?;
        self.require_user_selected_path_ownership(&preview.executable, &preview.path)?;
        if pending.is_none() {
            let connection = self.library.connection()?;
            Library::require_no_associated_personal_runtime(&connection, &self.catalog, port_id)?;
        }
        self.require_user_selected_registration_available(port_id)?;
        if let Some(port) = selected_definition {
            preview.preview_sha256 = crate::signed_catalog::digest(&serde_json::to_vec(&(
                "accepted-user-selected-definition-v1",
                &preview.preview_sha256,
                port,
                self.catalog.definition_selection(port_id),
            ))?);
        }
        // The exact retained download binds continuation after directory
        // retirement; a stale preview cannot consume a different download's
        // bookkeeping. Setup stage progress is excluded, so recording this
        // review as a stage keeps the authorization it records valid.
        if let Some((record, _)) = &pending {
            preview.preview_sha256 = crate::signed_catalog::digest(&serde_json::to_vec(&(
                "pending-user-selected-v2",
                &preview.preview_sha256,
                &record.id,
                record.continuation_identity()?,
            ))?);
        }
        Ok(preview)
    }

    fn pending_user_selection(
        &self,
        port_id: &str,
    ) -> Result<Option<(crate::PendingSetupRecord, String)>> {
        if self.personal_registration {
            self.require_no_pending_setup(port_id)?;
            Ok(None)
        } else {
            self.pending_setup_registration(port_id)
        }
    }

    pub(super) fn with_user_selected_readiness(&self, mut status: PortStatus) -> PortStatus {
        // The general Library row carries a conventional managed save path;
        // this route has no Core-owned save or settings directory.
        status.user_data_root = None;
        let mut blockers = Vec::new();
        match status.external_runtime.as_ref() {
            None => blockers.push(LaunchBlocker::MissingRuntime),
            Some(record) => {
                let checked = (|| {
                    if status.active.is_some()
                        || status.previous.is_some()
                        || status.staged.is_some()
                    {
                        return Err(PortcoveError::state(
                            "multiple installation owners are recorded",
                        ));
                    }
                    let (current, catalog) = self
                        .library
                        .external_runtime_with_port(&status.port_id)?
                        .ok_or_else(|| PortcoveError::state("selected registration disappeared"))?;
                    if current.id != record.id {
                        return Err(PortcoveError::conflict("selected registration changed"));
                    }
                    self.check_user_selected_retained_runtime(record, &catalog)?;
                    self.require_definition_identity(
                        record.retained_definition.as_ref(),
                        DefinitionOperationContext::observed(
                            DefinitionOperation::Launch,
                            true,
                            true,
                        ),
                    )
                })();
                if checked.is_err() {
                    blockers.push(LaunchBlocker::InvalidInstallation);
                }
            }
        }
        status.readiness = Some(LaunchReadiness {
            setup_contract: None,
            launchable: blockers.is_empty(),
            blockers,
            pending_setup: false,
            preparation_mode: None,
            required_source_extension: None,
            active_game_source_profile: None,
            source: None,
            source_folder_unavailable: None,
            bios: None,
            source_assessment: None,
            bios_assessment: None,
            selectable_discs: None,
        });
        // Public PortStatus carries lifecycle actions; backup-only assessments
        // belong to the backup inventory, including for selected runtimes.
        status.port_actions = [
            PortAction::Install,
            PortAction::RegisterExternal,
            PortAction::RemoveManaged,
            PortAction::Update,
        ]
        .into_iter()
        .map(|action| PortActionAssessment {
            action,
            availability: PortActionAvailability::NotOffered,
            reason: PortActionReason::RouteNotOffered,
            definition: None,
            restriction: None,
        })
        .collect();
        let launchable = status
            .readiness
            .as_ref()
            .is_some_and(|readiness| readiness.launchable);
        let registered = status.external_runtime.is_some();
        for (action, availability, reason) in [
            (
                PortAction::Launch,
                if launchable {
                    PortActionAvailability::Allowed
                } else {
                    PortActionAvailability::Held
                },
                if launchable {
                    PortActionReason::Available
                } else if registered {
                    PortActionReason::InvalidInstallation
                } else {
                    PortActionReason::NotInstalled
                },
            ),
            (
                PortAction::RemoveExternal,
                if registered {
                    PortActionAvailability::Waiting
                } else {
                    PortActionAvailability::NotOffered
                },
                if registered {
                    PortActionReason::ReviewRequired
                } else {
                    PortActionReason::NotInstalled
                },
            ),
        ] {
            status.port_actions.push(PortActionAssessment {
                action,
                availability,
                reason,
                definition: None,
                restriction: None,
            });
        }
        // A user-selected registration never reaches the managed action model,
        // so its informational upstream-release notice is computed here.
        status.external_upstream_release = self.external_upstream_release(&status);
        status
    }

    pub fn authorize_user_selected_runtime(
        &self,
        port_id: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
        expected_preview_sha256: &str,
    ) -> Result<crate::DestructiveAuthorization> {
        let preview =
            self.preview_user_selected_runtime(port_id, executable, working_directory, arguments)?;
        if preview.preview_sha256 != expected_preview_sha256 {
            return Err(PortcoveError::conflict(
                "selected executable, arguments or working directory changed after review",
            ));
        }
        // A saved setup resumes at this reviewed plan after an interruption.
        if !self.personal_registration {
            self.record_pending_registration_review(port_id, &preview)?;
        }
        self.library
            .issue_authorization("register_user_selected", port_id, &preview.preview_sha256)
    }

    pub fn register_user_selected_runtime(
        &self,
        port_id: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
        authorization_token: &str,
    ) -> Result<ExternalRuntimeRecord> {
        let (activity, operation) = self.begin_cancellable_activity(
            ActivityOperation::RegisterExternal,
            ActivityTargetKind::Port,
            Some(port_id),
        )?;
        let result = (|| {
            let _lock = self
                .library
                .try_lock_port(port_id, "register-user-selected")?;
            operation.checkpoint()?;
            let preview = self.user_selected_runtime_preview(
                port_id,
                executable,
                working_directory,
                arguments,
                &|| operation.checkpoint(),
            )?;
            // A staged setup whose bound facts changed cannot complete here;
            // the retained package digest check can be cancelled.
            if !self.personal_registration {
                self.require_pending_setup_continuable(port_id, &|| operation.checkpoint())?;
            }
            self.library.consume_authorization(
                authorization_token,
                "register_user_selected",
                port_id,
                &preview.preview_sha256,
            )?;
            let pending = self.pending_user_selection(port_id)?;
            let accepted_selected =
                pending.is_none() && self.current_user_selected_definition(port_id)?.is_some();
            let retained = if accepted_selected {
                self.catalog.clone()
            } else {
                let listing = match &pending {
                    Some((record, _)) => record.listing.clone(),
                    None => self.catalog.listing(port_id)?.clone(),
                };
                Catalog::for_user_selected_listing(listing)?
            };
            operation.begin_publication()?;
            let record = ExternalRuntimeRecord {
                setup_download: None,
                user_selected: preview.user_selected,
                id: Uuid::new_v4().to_string(),
                port_id: port_id.into(),
                path: preview.path,
                executable: preview.executable,
                version: preview.version,
                platform: Platform::current()?,
                archive_sha256: String::new(),
                immutable_tree_sha256: String::new(),
                registered_at: Library::now(),
                retained_definition: accepted_selected
                    .then(|| self.catalog.definition_selection(port_id).cloned())
                    .flatten(),
                shared_preferences: None,
            };
            if self.personal_registration {
                return self.library.register_personal_runtime(record, &retained);
            }
            self.library.register_external_runtime_finishing_setup(
                record,
                &retained,
                pending
                    .as_ref()
                    .map(|(record, json)| (record.id.as_str(), json.as_str())),
            )
        })();
        self.finish_activity(activity, result)
    }

    pub fn preview_user_selected_runtime_relink(
        &self,
        port_id: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
    ) -> Result<crate::ExternalRuntimeRelinkPreview> {
        self.user_selected_runtime_relink_review(
            port_id,
            executable,
            working_directory,
            arguments,
            &|| Ok(()),
        )
        .map(|(_, preview)| preview)
    }

    fn user_selected_runtime_relink_review(
        &self,
        port_id: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
        checkpoint: &dyn Fn() -> Result<()>,
    ) -> Result<(
        crate::library::ExternalRuntimeRelinkState,
        crate::ExternalRuntimeRelinkPreview,
    )> {
        checkpoint()?;
        let state = self
            .library
            .external_runtime_relink_state(port_id)?
            .ok_or_else(|| {
                PortcoveError::not_found("selected runtime registration was not found")
            })?;
        let record = &state.record;
        // The previous path may have disappeared after an upstream update. Only
        // its retained authority is read; review checks the newly selected paths.
        crate::external_runtime::check_user_selected_identity(record)?;
        if record.platform != Platform::current()? {
            return Err(PortcoveError::unsupported(
                "selected installation belongs to another platform",
            ));
        }
        self.require_definition_identity(
            record.retained_definition.as_ref(),
            DefinitionOperationContext::observed(DefinitionOperation::RegisterExternal, true, true),
        )?;
        let application = self.resolve_selected_application(port_id, executable)?;
        let executable = application.as_deref().unwrap_or(executable);
        let proposed = crate::external_runtime::preview_user_selected(
            state.catalog.listing(port_id)?,
            executable,
            working_directory,
            arguments,
            self.library.root(),
            checkpoint,
        )?;
        self.require_user_selected_path_ownership(&proposed.executable, &proposed.path)?;
        let pending = self.pending_setup_registration(port_id)?;
        let preview_sha256 = hex::encode(Sha256::digest(serde_json::to_vec(&(
            "portcove-user-selected-relink-v1",
            &state.row_sha256,
            &proposed,
            &pending,
        ))?));
        let preview = crate::ExternalRuntimeRelinkPreview {
            port_id: port_id.into(),
            registration_id: record.id.clone(),
            previous_path: record.path.clone(),
            proposed,
            external_files_will_be_preserved: true,
            preview_sha256,
        };
        Ok((state, preview))
    }

    pub fn authorize_user_selected_runtime_relink(
        &self,
        port_id: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
        expected_preview_sha256: &str,
    ) -> Result<crate::DestructiveAuthorization> {
        let preview = self.preview_user_selected_runtime_relink(
            port_id,
            executable,
            working_directory,
            arguments,
        )?;
        if preview.preview_sha256 != expected_preview_sha256 {
            return Err(PortcoveError::conflict(
                "selected installation or registration changed after review",
            ));
        }
        self.library
            .issue_authorization("relink_user_selected", port_id, &preview.preview_sha256)
    }

    pub fn relink_user_selected_runtime(
        &self,
        port_id: &str,
        executable: &Path,
        working_directory: &Path,
        arguments: &[String],
        authorization_token: &str,
    ) -> Result<ExternalRuntimeRecord> {
        let (activity, operation) = self.begin_cancellable_activity(
            ActivityOperation::RelinkExternal,
            ActivityTargetKind::Port,
            Some(port_id),
        )?;
        let result = (|| {
            let _lock = self
                .library
                .try_lock_port(port_id, "relink-user-selected")?;
            let (state, preview) = self.user_selected_runtime_relink_review(
                port_id,
                executable,
                working_directory,
                arguments,
                &|| operation.checkpoint(),
            )?;
            self.library.consume_authorization(
                authorization_token,
                "relink_user_selected",
                port_id,
                &preview.preview_sha256,
            )?;
            operation.begin_publication()?;
            let pending = self.pending_setup_registration(port_id)?;
            self.library.relink_user_selected_runtime(
                port_id,
                &state.row_sha256,
                &preview.proposed,
                pending
                    .as_ref()
                    .map(|(record, json)| (record.id.as_str(), json.as_str())),
            )
        })();
        self.finish_activity(activity, result)
    }
}

pub(super) fn managed_overlap_key(path: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    {
        let text = crate::path::unicode(path, "managed ownership path")?
            .replace('\\', "/")
            .to_lowercase();
        if let Some(unc) = text.strip_prefix("//?/unc/") {
            return Ok(PathBuf::from(format!("//{unc}")));
        }
        Ok(PathBuf::from(text.strip_prefix("//?/").unwrap_or(&text)))
    }
    #[cfg(not(windows))]
    {
        crate::path::unicode(path, "managed ownership path")?;
        Ok(path.to_path_buf())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(id: &str) -> (tempfile::TempDir, PortcoveService, PathBuf, PathBuf) {
        let temporary = tempfile::tempdir().unwrap();
        let working = temporary.path().join("user-owned game");
        fs::create_dir(&working).unwrap();
        let executable = crate::test_fixture::build_probe(&working);
        fs::write(working.join("player-save.dat"), b"player save").unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let mut service = PortcoveService::new(library).unwrap();
        let platform = serde_json::to_value(Platform::current().unwrap())
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned();
        let document = json!({
        "schema_version":1,"source_profiles":[],"ports":[{
            "id":id,"name":"Synthetic selected native runtime","summary":"Fixture only; no game observation",
            "project_url":"https://example.com/upstream","support_tier":"beta","channels":["stable"],
            "platforms":[Platform::current().unwrap()],"adapter":"staged-source-portable",
            "release":{"provider":"user-prepared","user_prepared":{
                (platform):{"trust":"user-selected","version":"user-managed","archive_name":"","archive_size":0,"archive_sha256":"","immutable_tree_sha256":"","executable":"","mutable_paths":[]}
            }}
        }]});
        service.catalog = Catalog::from_json(&document.to_string()).unwrap();
        (temporary, service, executable, working)
    }

    fn register(
        service: &PortcoveService,
        id: &str,
        executable: &Path,
        working: &Path,
    ) -> ExternalRuntimeRecord {
        register_with_arguments(service, id, executable, working, &["--help".into()])
    }

    #[test]
    fn private_repository_registration_joins_the_same_public_id_without_rekeying() {
        const ID: &str = "github-982741653";
        let (_temporary, service, executable, working) = fixture("personal-fixture");
        let exact_paths = fs::read(&executable).unwrap();
        let local = service
            .personal_runtime_context(982741653, "FixtureOwner/FixturePort")
            .unwrap();
        let registration = register(&local, ID, &executable, &working);
        assert!(
            local
                .preview_user_selected_runtime(ID, &executable, &working, &[])
                .is_err()
        );

        let reopened = PortcoveService::new(service.library.clone()).unwrap();
        assert!(reopened.catalog().listing(ID).is_err());
        let connection = reopened.library.connection().unwrap();
        let local_view = reopened
            .catalog_with_registered_listings(reopened.catalog().clone(), &connection)
            .unwrap();
        assert_eq!(
            local_view.listing(ID).unwrap().name,
            "FixtureOwner/FixturePort"
        );
        assert!(local_view.port(ID).is_err());

        let mut canonical = reopened.catalog().listing_document().clone();
        let mut accepted = local_view.listing(ID).unwrap().clone();
        accepted.project_url = "https://github.com/FixtureOwner/RenamedPort".into();
        accepted.name = "Reviewed port name".into();
        canonical.listings.push(accepted);
        let canonical = reopened
            .catalog()
            .clone()
            .with_projected_listing_document(canonical)
            .unwrap();
        let joined = reopened
            .catalog_with_registered_listings(canonical, &connection)
            .unwrap();
        assert_eq!(joined.listing(ID).unwrap().name, "Reviewed port name");
        assert_eq!(
            joined.listings().iter().filter(|row| row.id == ID).count(),
            1
        );
        let (retained, retained_catalog) = reopened
            .library
            .external_runtime_with_port(ID)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(retained).unwrap(),
            serde_json::to_value(registration).unwrap()
        );
        assert_eq!(
            retained_catalog.listing(ID).unwrap().name,
            "FixtureOwner/FixturePort"
        );
        assert_eq!(fs::read(&executable).unwrap(), exact_paths);
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
    }

    #[test]
    fn private_registration_uses_unique_canonical_description_and_cover() {
        const REPO: u64 = 982741657;
        const LOCAL: &str = "github-982741657";
        const CANONICAL: &str = "reviewed-fixture-port";
        let (_temporary, mut service, executable, working) = fixture("personal-fixture");
        let local = service
            .personal_runtime_context(REPO, "FixtureOwner/BeforeRename")
            .unwrap();
        let registered = register(&local, LOCAL, &executable, &working);
        let connection = service.library.connection().unwrap();
        let base = service.catalog().clone();
        let canonical = |id: &str, repository: &str, repository_id: u64| -> crate::PortListing {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "name": "Reviewed fixture",
                "summary": "Accepted metadata for a retained personal registration.",
                "project_url": format!("https://github.com/{repository}"),
                "original_game": {
                    "format_version": 1,
                    "id": "fixture-original",
                    "evidence_urls": ["https://example.com/original"],
                    "source_editions": [{
                        "id": "retail",
                        "title": "Retail edition",
                        "evidence_urls": ["https://example.com/retail"],
                        "verified_sources": [{
                            "game_id": "fixture-input",
                            "variant_id": "retail",
                            "representation_id": "retail-file-set"
                        }]
                    }]
                },
                "media": [
                    {
                        "id": "implementation-scene",
                        "role": "screenshot",
                        "subject": {"kind": "port", "port_id": id},
                        "caption": "Implementation screenshot",
                        "url": format!("https://raw.githubusercontent.com/{repository}/{}/port.png", "a".repeat(40)),
                        "sha256": "b".repeat(64),
                        "width": 10,
                        "height": 5,
                        "attribution": "Portcove test fixture",
                        "source_url": format!("https://github.com/{repository}"),
                        "license": "CC0-1.0",
                        "rights_url": "https://example.com/license"
                    },
                    {
                        "id": "retail-scene",
                        "role": "screenshot",
                        "subject": {
                            "kind": "original",
                            "game_id": "fixture-original",
                            "source_edition_id": "retail"
                        },
                        "caption": "Original retail screenshot",
                        "url": format!("https://raw.githubusercontent.com/{repository}/{}/original.png", "a".repeat(40)),
                        "sha256": "c".repeat(64),
                        "width": 10,
                        "height": 5,
                        "attribution": "Portcove test fixture",
                        "source_url": "https://example.com/retail",
                        "license": "CC0-1.0",
                        "rights_url": "https://example.com/license"
                    }
                ],
                "artwork": {
                    "game_id": 31,
                    "cover_id": 32,
                    "image_id": "fixturecover",
                    "game_slug": "fixture-game",
                    "match_kind": "port",
                    "image_sha256": "a".repeat(64)
                },
                "mod_portals": [{
                    "id": "community-fixture",
                    "site": "community_site",
                    "name": "Fixture community",
                    "url": "https://thunderstore.io/c/fixture/",
                    "instructions": "Browse the community’s mods."
                }],
                "upstream_observation": {
                    "provider": "github",
                    "repository": repository,
                    "repository_id": repository_id,
                    "status": "complete",
                    "attempted_at": "2026-09-15T06:00:00Z",
                    "observed_at": "2026-09-15T06:00:00Z",
                    "fresh_until": "2026-09-15T18:00:00Z",
                    "facts_sha256": "b".repeat(64),
                    "release_limit": 4,
                    "releases": []
                }
            }))
            .unwrap()
        };
        let catalog = |rows| {
            let mut document = base.listing_document().clone();
            document.listings.extend(rows);
            base.clone()
                .with_projected_listing_document(document)
                .unwrap()
        };
        let verified = canonical(CANONICAL, "FixtureOwner/AfterRename", REPO);
        let wrong = canonical(
            "reused-address-fixture",
            "FixtureOwner/BeforeRename",
            REPO + 1,
        );
        let sibling = canonical("sibling-fixture", "FixtureOwner/AfterRename", REPO);
        for rows in [vec![wrong.clone()], vec![verified.clone(), sibling]] {
            let projected = service
                .catalog_with_registered_listings(catalog(rows), &connection)
                .unwrap();
            let retained = projected.listing(LOCAL).unwrap();
            assert_eq!(retained.name, "FixtureOwner/BeforeRename");
            assert!(retained.artwork.is_none());
        }
        service.catalog = catalog(vec![verified, wrong]);
        let projected = service
            .catalog_with_registered_listings(service.catalog().clone(), &connection)
            .unwrap();
        let associated = projected.listing(LOCAL).unwrap();
        let statuses = service.listing_statuses().unwrap();
        let local_status = statuses
            .iter()
            .find(|status| status.port_id == LOCAL)
            .unwrap();
        let canonical_status = statuses
            .iter()
            .find(|status| status.port_id == CANONICAL)
            .unwrap();
        assert_eq!(local_status.canonical_port_id.as_deref(), Some(CANONICAL));
        assert!(local_status.status.external_runtime.is_some());
        assert!(canonical_status.canonical_port_id.is_none());
        assert!(canonical_status.status.external_runtime.is_none());
        assert_eq!(associated.name, "Reviewed fixture");
        assert_eq!(
            associated.project_url,
            "https://github.com/FixtureOwner/AfterRename"
        );
        assert_eq!(associated.artwork.as_ref().unwrap().cover_id, 32);
        assert_eq!(associated.media.len(), 2);
        assert_eq!(
            associated.media[0].subject,
            crate::CatalogMediaSubject::Port {
                port_id: LOCAL.into(),
            }
        );
        assert_eq!(
            associated.media[1].subject,
            crate::CatalogMediaSubject::Original {
                game_id: "fixture-original".into(),
                source_edition_id: "retail".into(),
            }
        );
        assert!(
            associated.original_game.as_ref().unwrap().source_editions[0]
                .verified_sources
                .is_empty()
        );
        assert_eq!(service.artwork_port(LOCAL).unwrap().as_ref(), associated);
        assert_eq!(
            service
                .external_provider_scope(LOCAL, "community-fixture", None)
                .unwrap(),
            crate::ModProviderBinding::Thunderstore {
                community: "fixture".into()
            }
        );
        let portals = service.effective_external_mod_portals(LOCAL, None).unwrap();
        assert_eq!(portals.external_mod_portals.len(), 1);
        assert!(portals.external_mod_portals[0].browse_available);
        let hidden = service
            .set_mod_portal_preferences(
                LOCAL,
                0,
                crate::ModPortalChoices {
                    hidden_sources: vec!["community-fixture".into()],
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(hidden.external_mod_portals.is_empty());
        assert_eq!(
            service
                .effective_external_mod_portals(CANONICAL, None)
                .unwrap()
                .external_mod_portals
                .len(),
            1
        );
        assert!(projected.port(LOCAL).is_err());
        assert!(
            service
                .library
                .external_runtime_with_port(CANONICAL)
                .unwrap()
                .is_none()
        );
        let (retained, _) = service
            .library
            .external_runtime_with_port(LOCAL)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(retained).unwrap(),
            serde_json::to_value(&registered).unwrap()
        );

        let duplicate = service
            .preview_user_selected_runtime(CANONICAL, &executable, &working, &[])
            .unwrap_err();
        assert_eq!(duplicate.code, crate::ErrorCode::Conflict);
        assert_eq!(
            duplicate
                .details
                .get("existing_port_id")
                .map(String::as_str),
            Some(LOCAL)
        );

        for busy_port in [CANONICAL, LOCAL] {
            let launch_activity = service
                .library
                .begin_activity(
                    crate::ActivityOperation::Launch,
                    crate::ActivityTargetKind::Port,
                    Some(busy_port),
                )
                .unwrap();
            let now = Library::now();
            service
                .library
                .create_launch_session(&crate::LaunchSessionRecord {
                    id: launch_activity.id.clone(),
                    port_id: busy_port.into(),
                    install_id: "retired-runtime".into(),
                    install_root: working.clone(),
                    owner_kind: crate::LaunchOwnerKind::External,
                    supervisor_pid: std::process::id(),
                    supervisor_identity: None,
                    child_pid: None,
                    child_identity: None,
                    phase: crate::LaunchSessionPhase::Preparing,
                    outcome: None,
                    exit_code: None,
                    message: None,
                    started_at: now,
                    updated_at: now,
                    finished_at: None,
                })
                .unwrap();
            PortcoveService::defer_new_personal_aliases(
                &connection,
                Some(service.catalog()),
                service.catalog(),
            )
            .unwrap();
            assert!(service.artwork_port(LOCAL).unwrap().artwork.is_some());
            PortcoveService::defer_new_personal_aliases(
                &connection,
                Some(&base),
                service.catalog(),
            )
            .unwrap();
            assert!(service.artwork_port(LOCAL).unwrap().artwork.is_none());
            assert!(
                service
                    .mod_portal_offers(&connection, LOCAL, None)
                    .unwrap()
                    .is_empty()
            );
            service
                .library
                .finish_launch_session(
                    &launch_activity.id,
                    crate::LaunchSessionOutcome::Cancelled,
                    None,
                    None,
                )
                .unwrap();
            assert!(service.artwork_port(LOCAL).unwrap().artwork.is_some());
            assert_eq!(
                service
                    .mod_portal_offers(&connection, LOCAL, None)
                    .unwrap()
                    .len(),
                1
            );
            assert!(
                service
                    .effective_external_mod_portals(LOCAL, None)
                    .unwrap()
                    .external_mod_portals
                    .is_empty()
            );
        }
        let (relink, _operation) = service
            .begin_cancellable_activity(
                crate::ActivityOperation::RelinkExternal,
                crate::ActivityTargetKind::Port,
                Some(LOCAL),
            )
            .unwrap();
        PortcoveService::defer_new_personal_aliases(&connection, Some(&base), service.catalog())
            .unwrap();
        assert!(service.artwork_port(LOCAL).unwrap().artwork.is_none());
        service.finish_activity(relink, Ok(())).unwrap();
        assert!(service.artwork_port(LOCAL).unwrap().artwork.is_some());

        let (_, interrupted_remove) = service
            .begin_cancellable_activity(
                crate::ActivityOperation::RemoveExternal,
                crate::ActivityTargetKind::Port,
                Some(LOCAL),
            )
            .unwrap();
        PortcoveService::defer_new_personal_aliases(&connection, Some(&base), service.catalog())
            .unwrap();
        assert!(service.artwork_port(LOCAL).unwrap().artwork.is_none());
        drop(interrupted_remove);
        service.recover_pending_operations().unwrap();
        assert!(service.artwork_port(LOCAL).unwrap().artwork.is_some());

        connection
            .execute(
                "INSERT INTO lifecycle_operations(id, kind, port_id, phase, created_at, updated_at)
                 VALUES ('deferred-alias', 'update', ?1, 'prepared', 1, 1)",
                [CANONICAL],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO external_runtime_registrations(port_id, record_json, retained_catalog_json, registered_at)
                 VALUES ('github-1', 'malformed', 'malformed', 1)",
                [],
            )
            .unwrap();
        PortcoveService::defer_new_personal_aliases(&connection, Some(&base), service.catalog())
            .unwrap();
        assert!(service.artwork_port(LOCAL).unwrap().artwork.is_none());
        connection
            .execute(
                "DELETE FROM external_runtime_registrations WHERE port_id='github-1'",
                [],
            )
            .unwrap();
        connection
            .execute(
                "DELETE FROM lifecycle_operations WHERE id='deferred-alias'",
                [],
            )
            .unwrap();
        service.retry_personal_aliases(None).unwrap();
        assert!(service.artwork_port(LOCAL).unwrap().artwork.is_some());

        let request = [crate::LibraryMembershipRequest {
            port_id: CANONICAL.into(),
            origin: crate::LibraryMembershipOrigin::Manual,
            sources: Vec::new(),
        }];
        let current = service.catalog().clone();
        service.catalog = catalog(vec![canonical(CANONICAL, "NewOwner/Reused", REPO + 1)]);
        let saved = service
            .add_games_to_library_from(&request, |_| Ok(current.clone()))
            .unwrap();
        service.catalog = current;
        assert_eq!(
            saved[0].outcome,
            crate::LibraryMembershipOutcomeKind::AlreadyInLibrary
        );
        assert!(service.library_memberships().unwrap().is_empty());

        // Simulate a canonical save that predated detection of the local association.
        service
            .library
            .add_library_memberships(
                &[crate::LibraryMembershipRequest {
                    port_id: CANONICAL.into(),
                    origin: crate::LibraryMembershipOrigin::Manual,
                    sources: Vec::new(),
                }],
                &HashSet::new(),
            )
            .unwrap();
        let retained_membership = service.library_memberships().unwrap();
        let saved = service
            .add_games_to_library_from(&request, |_| Ok(service.catalog().clone()))
            .unwrap();
        assert_eq!(
            saved[0].outcome,
            crate::LibraryMembershipOutcomeKind::AlreadySaved
        );
        assert_eq!(service.library_memberships().unwrap(), retained_membership);
        assert!(service.artwork_port(LOCAL).unwrap().artwork.is_none());
        PortcoveService::defer_new_personal_aliases(&connection, Some(&base), service.catalog())
            .unwrap();
        assert!(service.remove_library_membership(CANONICAL).unwrap());
        assert_eq!(
            service
                .artwork_port(LOCAL)
                .unwrap()
                .artwork
                .as_ref()
                .unwrap()
                .cover_id,
            32
        );

        let mut accepted = canonical(CANONICAL, "FixtureOwner/AfterRename", REPO);
        // This definition describes the port without making an original-edition claim.
        accepted.original_game = None;
        accepted
            .media
            .retain(|asset| matches!(asset.subject, crate::CatalogMediaSubject::Port { .. }));
        let mut operational_document = serde_json::to_value(base.document()).unwrap();
        let definition = &mut operational_document["ports"][0];
        definition["id"] = json!(CANONICAL);
        definition["project_url"] = json!(accepted.project_url);
        definition["mod_sources"] = json!([{
            "id": "definition-website",
            "authority": "link_out",
            "platforms": [],
            "name": "Reviewed website",
            "instructions": "Open the mod website.",
            "source": {
                "kind": "external_portal",
                "site": "community_site",
                "url": "https://thunderstore.io/c/definition/"
            }
        }]);
        let operational = Catalog::from_json(&operational_document.to_string()).unwrap();
        let operational_listings = catalog(vec![accepted]).listing_document().clone();
        service.catalog = operational
            .with_projected_listing_document(operational_listings)
            .unwrap();
        let sites = service.effective_external_mod_portals(LOCAL, None).unwrap();
        let website = sites
            .external_mod_portals
            .iter()
            .find(|portal| portal.source == "definition-website")
            .unwrap();
        assert_eq!(website.url, "https://thunderstore.io/c/definition/");
        assert!(website.browser.is_none());
        assert!(!website.browse_available);
        assert!(
            service
                .external_provider_scope(LOCAL, "definition-website", None)
                .is_err()
        );

        let mut without_cover = canonical(CANONICAL, "FixtureOwner/AfterRename", REPO);
        without_cover.artwork = None;
        let mut donor = canonical("edition-donor", "AnotherOwner/Port", REPO + 2);
        donor.artwork.as_mut().unwrap().match_kind = crate::IgdbArtworkMatch::UnderlyingGame;
        let active = catalog(vec![without_cover, donor]);
        let mut signed = active.listing_document().clone();
        signed.format_version = crate::catalog::listings::ASSIGNED_COVER_LISTING_FORMAT;
        service.catalog = active.with_signed_cover_assignments(&signed);
        let projected = service.artwork_port(LOCAL).unwrap();
        assert!(projected.artwork.is_none());
        assert!(service.catalog().automatic_cover(&projected).is_some());
        let artwork = service.artwork(LOCAL, crate::ArtworkSlot::Cover).unwrap();
        assert!(matches!(
            artwork.resolved_source,
            crate::artwork::ArtworkResolvedSource::GeneratedFallback
        ));
        let error = service
            .artwork_thumbnail(LOCAL, crate::ArtworkSlot::Cover, artwork.choice.revision)
            .unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::NotFound);
        assert_eq!(error.to_string(), "this artwork slot uses the fallback");

        service
            .library
            .add_library_memberships(
                &[crate::LibraryMembershipRequest {
                    port_id: CANONICAL.into(),
                    origin: crate::LibraryMembershipOrigin::Manual,
                    sources: Vec::new(),
                }],
                &HashSet::new(),
            )
            .unwrap();
        assert!(projected.automatic_cover(service.catalog()).is_none());
        assert!(service.artwork_port(LOCAL).unwrap().original_game.is_none());

        // A canonical download saved before the association keeps its exact continuation.
        let mut retained_listing = service.catalog().listing(CANONICAL).unwrap().clone();
        retained_listing.mod_portals.clear();
        retained_listing.official_setup_id = None;
        retained_listing
            .media
            .retain(|asset| !asset.is_typed_igdb_scene());
        crate::catalog::listings::strip_verified_sources(&mut retained_listing);
        let pending_id = Uuid::new_v4().to_string();
        let pending = serde_json::to_string(&json!({
            "id": pending_id,
            "port_id": CANONICAL,
            "listing": retained_listing,
            "path": working.join("preexisting.zip"),
            "state": "attention-required",
            "artifact": {
                "release_id": 1,
                "asset_id": 2,
                "release_tag": "v1",
                "release_url": "https://github.com/FixtureOwner/AfterRename/releases/tag/v1",
                "name": "preexisting.zip",
                "size": 1,
                "download_url": "https://github.com/FixtureOwner/AfterRename/releases/download/v1/preexisting.zip",
                "can_extract": true
            },
            "archive_sha256": "a".repeat(64),
            "downloaded_at": "2026-11-27T00:00:00Z",
            "reason": null
        }))
        .unwrap();
        connection
            .execute(
                "INSERT INTO catalog_downloads (
                    port_id, pending_id, record_json, stage_path, phase, preview_sha256, activity_id
                ) VALUES (?1, ?2, ?3, NULL, 'attention-required', ?4, ?5)",
                rusqlite::params![
                    CANONICAL,
                    pending_id,
                    pending,
                    "b".repeat(64),
                    Uuid::new_v4().to_string()
                ],
            )
            .unwrap();
        let another = working.join("prior-canonical-setup");
        fs::create_dir(&another).unwrap();
        let another_executable = another.join(executable.file_name().unwrap());
        fs::copy(&executable, &another_executable).unwrap();
        let selected = register(&service, CANONICAL, &another_executable, &another);
        assert_eq!(selected.setup_download.unwrap().filename, "preexisting.zip");
        assert!(service.pending_setups().unwrap().is_empty());
        let (still_personal, _) = service
            .library
            .external_runtime_with_port(LOCAL)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(still_personal).unwrap(),
            serde_json::to_value(registered).unwrap()
        );
    }

    #[test]
    fn a_withdrawn_legacy_registration_blocks_only_its_verified_repository() {
        const REPO: u64 = 982741655;
        const LEGACY: &str = "historical-port-fixture";
        let (_temporary, mut service, executable, working) = fixture(LEGACY);
        let stale = service
            .personal_runtime_context(REPO, "FixtureOwner/RenamedPort")
            .unwrap();
        let mut old = stale.catalog().listings()[0].clone();
        old.id = LEGACY.into();
        old.project_url = "https://github.com/FixtureOwner/OldPort".into();
        old.upstream_observation = Some(crate::ListingUpstreamObservation {
            provider: "github".into(),
            repository: "FixtureOwner/OldPort".into(),
            repository_id: Some(REPO),
            status: crate::ListingObservationStatus::Complete,
            attempted_at: "2026-09-15T06:00:00Z".into(),
            observed_at: Some("2026-09-15T06:00:00Z".into()),
            fresh_until: Some("2026-09-15T18:00:00Z".into()),
            facts_sha256: Some("a".repeat(64)),
            release_limit: 4,
            releases: Vec::new(),
        });
        service.catalog = Catalog::for_user_selected_listing(old).unwrap();
        let prior = register(&service, LEGACY, &executable, &working);

        assert!(
            service
                .library
                .load_catalog()
                .unwrap()
                .0
                .listing(LEGACY)
                .is_err()
        );
        let refused = service
            .personal_runtime_context(REPO, "FixtureOwner/RenamedPort")
            .err()
            .unwrap();
        assert!(refused.message.contains("already has a registration"));
        assert!(
            service
                .personal_runtime_context(REPO + 1, "FixtureOwner/OldPort")
                .is_ok(),
            "a reused address alone is not the retained repository's identity"
        );
        let port_id = format!("github-{REPO}");
        let review = stale
            .preview_user_selected_runtime(&port_id, &executable, &working, &[])
            .unwrap();
        let allow = stale
            .authorize_user_selected_runtime(
                &port_id,
                &executable,
                &working,
                &[],
                &review.preview_sha256,
            )
            .unwrap();
        let refused = stale
            .register_user_selected_runtime(&port_id, &executable, &working, &[], &allow.token)
            .unwrap_err();
        assert!(refused.message.contains("already has a registration"));
        let (retained, _) = service
            .library
            .external_runtime_with_port(LEGACY)
            .unwrap()
            .unwrap();
        assert_eq!(retained.id, prior.id);
        assert!(
            service
                .library
                .external_runtime_with_port(&port_id)
                .unwrap()
                .is_none()
        );
    }

    fn register_with_arguments(
        service: &PortcoveService,
        id: &str,
        executable: &Path,
        working: &Path,
        arguments: &[String],
    ) -> ExternalRuntimeRecord {
        let preview = service
            .preview_user_selected_runtime(id, executable, working, arguments)
            .unwrap();
        assert!(preview.archive_sha256.is_empty());
        assert!(preview.immutable_tree_sha256.is_empty());
        assert_eq!(preview.immutable_file_count, 0);
        let authorization = service
            .authorize_user_selected_runtime(
                id,
                executable,
                working,
                arguments,
                &preview.preview_sha256,
            )
            .unwrap();
        service
            .register_user_selected_runtime(
                id,
                executable,
                working,
                arguments,
                &authorization.token,
            )
            .unwrap()
    }

    fn listing_only(service: &mut PortcoveService) {
        let mut document = service.catalog.listing_document().clone();
        for listing in &mut document.listings {
            listing.platforms.clear();
            listing.availability = crate::ListingAvailability::SourceOnly;
        }
        service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
            .unwrap()
            .with_listing_document(document)
            .unwrap();
    }

    // The listing-based contract retains its acquisition restriction without
    // promoting the descriptive identity into a strict managed definition.
    fn assert_listing_only_player_route(id: &str, embedded_download_hold: Option<bool>) {
        let started = std::time::Instant::now();
        let (temporary, mut service, executable, working) = fixture(id);
        eprintln!("listing route {id}: fixture ready {:?}", started.elapsed());
        if let Some(download_hold) = embedded_download_hold {
            service.catalog = Catalog::embedded().unwrap();
            let listing = service.catalog.listing(id).unwrap();
            assert!(listing.manual_setup.is_some());
            assert_eq!(listing.download_block_reason.is_some(), download_hold);
        } else {
            listing_only(&mut service);
        }
        if embedded_download_hold.is_none() || !service.catalog.assert_generated_registration(id) {
            assert!(service.catalog.port(id).is_err());
        }
        eprintln!(
            "listing route {id}: embedded contract ready {:?}",
            started.elapsed()
        );
        assert_selected_listing_lifecycle(temporary, service, executable, working, id);
    }

    fn assert_selected_listing_lifecycle(
        temporary: tempfile::TempDir,
        service: PortcoveService,
        executable: PathBuf,
        working: PathBuf,
        id: &str,
    ) {
        assert_selected_listing_lifecycle_with_arguments(
            temporary,
            service,
            executable,
            working,
            id,
            vec!["--help".into()],
            None,
        );
    }

    fn assert_selected_listing_lifecycle_with_arguments(
        temporary: tempfile::TempDir,
        service: PortcoveService,
        executable: PathBuf,
        working: PathBuf,
        id: &str,
        arguments: Vec<String>,
        recorded_arguments: Option<String>,
    ) {
        let started = std::time::Instant::now();
        let expected_listing = service.catalog.listing(id).unwrap().clone();
        let expected_definition = service
            .catalog
            .port(id)
            .ok()
            .map(|port| serde_json::to_value(port).unwrap());
        let expected_creating_definition = service
            .current_user_selected_definition(id)
            .unwrap()
            .map(|port| serde_json::to_value(port).unwrap());
        // Strict retained catalogs project their listing from the creating
        // definition, without directory-only metadata such as issue_number.
        let mut expected_retained_listing = service
            .current_user_selected_definition(id)
            .unwrap()
            .map(crate::PortListing::from)
            .unwrap_or_else(|| expected_listing.clone());
        // The first-listed date is directory recency; a retained selection does not keep it.
        expected_retained_listing.listed_at = None;
        expected_retained_listing.funding_urls = None;
        // Mod websites come from the current directory, never the retained contract.
        expected_retained_listing.mod_portals.clear();
        if expected_creating_definition.is_none() {
            expected_retained_listing.implementation = None;
            // Typed IGDB scenes belong to the current directory, outside the retained
            // listing formats that preserve this registration's launch contract.
            expected_retained_listing
                .media
                .retain(|asset| !asset.is_typed_igdb_scene());
        }
        let initial = service.listing_status(id).unwrap();
        assert!(
            initial.actions.iter().any(|action| action.action
                == crate::ListingAction::AttachExisting
                && action.allowed)
        );
        let record = register_with_arguments(&service, id, &executable, &working, &arguments);
        eprintln!("listing route {id}: registered {:?}", started.elapsed());
        assert_eq!(
            service
                .catalog
                .port(id)
                .ok()
                .map(|port| serde_json::to_value(port).unwrap()),
            expected_definition
        );
        assert!(
            service
                .preview_user_selected_runtime(id, &executable, &working, &[])
                .is_err()
        );

        let replacement = temporary.path().join("upstream update");
        fs::create_dir(&replacement).unwrap();
        let replacement_executable = replacement.join(executable.file_name().unwrap());
        fs::copy(&executable, &replacement_executable).unwrap();
        let replacement_before = fs::read(&replacement_executable).unwrap();

        let preview = service
            .preview_user_selected_runtime_relink(
                id,
                &replacement_executable,
                &replacement,
                &arguments,
            )
            .unwrap();
        let mut changed_arguments = arguments.clone();
        changed_arguments.push("--unreviewed-argument".into());
        assert!(
            service
                .authorize_user_selected_runtime_relink(
                    id,
                    &replacement_executable,
                    &replacement,
                    &changed_arguments,
                    &preview.preview_sha256,
                )
                .is_err()
        );
        let authorization = service
            .authorize_user_selected_runtime_relink(
                id,
                &replacement_executable,
                &replacement,
                &arguments,
                &preview.preview_sha256,
            )
            .unwrap();
        // Relinking must remain useful if an upstream updater removed the old
        // executable. The player-owned save and the new selected tree remain.
        fs::remove_file(&executable).unwrap();
        let relinked = service
            .relink_user_selected_runtime(
                id,
                &replacement_executable,
                &replacement,
                &arguments,
                &authorization.token,
            )
            .unwrap();
        eprintln!("listing route {id}: relinked {:?}", started.elapsed());
        assert_eq!(relinked.id, record.id);
        assert_eq!(relinked.registered_at, record.registered_at);
        assert_eq!(
            service
                .catalog
                .port(id)
                .ok()
                .map(|port| serde_json::to_value(port).unwrap()),
            expected_definition
        );
        assert!(
            service
                .relink_user_selected_runtime(
                    id,
                    &replacement_executable,
                    &replacement,
                    &arguments,
                    &authorization.token,
                )
                .is_err()
        );
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );

        let root = service.library.root().to_path_buf();
        drop(service);
        let service = PortcoveService::new(Library::open(root).unwrap()).unwrap();
        let (_, retained) = service
            .library
            .external_runtime_with_port(id)
            .unwrap()
            .unwrap();
        if let Some(expected) = expected_creating_definition {
            assert!(!retained.is_user_selected_listing(id));
            assert_eq!(
                serde_json::to_value(retained.port(id).unwrap()).unwrap(),
                expected
            );
        } else {
            assert!(retained.is_user_selected_listing(id));
        }
        assert_eq!(
            serde_json::to_value(retained.listing(id).unwrap()).unwrap(),
            serde_json::to_value(&expected_retained_listing).unwrap()
        );
        eprintln!(
            "listing route {id}: reopened retained contract {:?}",
            started.elapsed()
        );
        let workspace = service.workspace_snapshot(10).unwrap();
        assert!(
            workspace
                .listing_catalog
                .unwrap()
                .listings
                .iter()
                .any(|listing| listing.id == id)
        );
        assert!(
            workspace
                .listing_statuses
                .iter()
                .any(|listing| listing.port_id == id && listing.status.external_runtime.is_some())
        );
        assert!(service.status(id).unwrap().readiness.unwrap().launchable);
        assert!(
            service
                .supervise_launch(id, None, &[], LaunchStdio::Null, |_| {})
                .unwrap()
                .successful
        );
        eprintln!(
            "listing route {id}: owned probe returned {:?}",
            started.elapsed()
        );
        if let Some(expected) = &recorded_arguments {
            assert_eq!(
                fs::read_to_string(replacement.join("route-binding")).unwrap(),
                *expected
            );
        }
        let removal = service.preview_external_removal(id).unwrap();
        let consent = service
            .authorize_external_removal(id, &removal.preview_sha256)
            .unwrap();
        service.remove_external_runtime(id, &consent.token).unwrap();
        eprintln!(
            "listing route {id}: registration removed {:?}",
            started.elapsed()
        );
        assert!(replacement_executable.is_file());
        assert_eq!(
            fs::read(&replacement_executable).unwrap(),
            replacement_before
        );
        if let Some(expected) = &recorded_arguments {
            assert_eq!(
                fs::read_to_string(replacement.join("route-binding")).unwrap(),
                *expected
            );
        }
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
        assert_eq!(
            service
                .catalog
                .port(id)
                .ok()
                .map(|port| serde_json::to_value(port).unwrap()),
            expected_definition
        );
    }

    // Actual catalog identities with an owned inert probe, never game execution.
    // Keep the managed definition while exercising the independent external route.
    fn assert_harbour_day_one_route(id: &str) {
        let (temporary, mut service, executable, working) = fixture(id);
        service.catalog = Catalog::embedded().unwrap();
        assert_eq!(
            service.catalog.port(id).unwrap().adapter,
            crate::AdapterKind::LibultrashipPortable
        );
        assert!(service.catalog.listing(id).unwrap().manual_setup.is_some());
        assert_selected_listing_lifecycle_with_arguments(
            temporary,
            service,
            executable,
            working,
            id,
            Vec::new(),
            None,
        );
    }

    #[test]
    fn prepared_guide_adoption_ghostship_day_one_preserves_managed_route() {
        assert_harbour_day_one_route("ghostship");
    }

    #[test]
    fn prepared_guide_adoption_starship_day_one_preserves_managed_route() {
        assert_harbour_day_one_route("starship");
    }

    #[test]
    fn listing_only_registration_relink_restart_and_launch_preserve_user_ownership() {
        assert_listing_only_player_route("listing-only", None);
    }

    fn assert_bound_listing_player_route(id: &str, player_name: &str, literal_arguments: &[&str]) {
        let (temporary, mut service, probe, working) = fixture(id);
        let executable = working.join(player_name);
        fs::rename(probe, &executable).unwrap();
        service.catalog = Catalog::embedded().unwrap();
        let listing = service.catalog.listing(id).unwrap();
        assert!(listing.manual_setup.is_some());
        // The prefix is the owned probe's recording ABI. The suffix is the
        // individually reviewed player argument vector, never a shell command.
        let arguments: Vec<String> = ["--record".into(), "route-binding".into()]
            .into_iter()
            .chain(
                literal_arguments
                    .iter()
                    .map(|argument| (*argument).to_owned()),
            )
            .collect();
        let preview = service
            .preview_user_selected_runtime(id, &executable, &working, &arguments)
            .unwrap();
        assert!(
            service
                .register_user_selected_runtime(id, &executable, &working, &arguments, "")
                .is_err()
        );
        assert!(
            service
                .authorize_user_selected_runtime(
                    id,
                    &executable,
                    &working,
                    &[],
                    &preview.preview_sha256,
                )
                .is_err()
        );
        assert!(
            service
                .library
                .external_runtime_with_port(id)
                .unwrap()
                .is_none()
        );
        assert_selected_listing_lifecycle_with_arguments(
            temporary,
            service,
            executable,
            working,
            id,
            arguments,
            Some(literal_arguments.join("\n")),
        );
    }

    #[test]
    fn pilotwings_dgv_prepared_player_route_1275() {
        let executable = if cfg!(windows) {
            "Pilotwings64Recomp.exe"
        } else {
            "Pilotwings64Recomp"
        };
        assert_bound_listing_player_route("pilotwings-64-dgv-recomp", executable, &[]);
    }

    #[test]
    fn inspected_player_adoption_1866_dabs_mod() {
        assert_bound_listing_player_route("dabdavis-perfect-dark-dabs-mod", "pd.x86_64.exe", &[]);
    }

    #[test]
    fn inspected_player_adoption_1310_swrots() {
        assert_bound_listing_player_route(
            "star-wars-episode-iii-revenge-of-the-sith",
            "swrots.exe",
            &[],
        );
    }

    #[test]
    fn inspected_launcher_adoption_2798_two_towers() {
        assert_bound_listing_player_route("athelas-the-two-towers-xbox", "Athelas.exe", &[]);
    }

    #[test]
    fn inspected_launcher_adoption_2799_rotk_xbox() {
        assert_bound_listing_player_route(
            "athelas-the-return-of-the-king-xbox",
            "Athelas.exe",
            &[],
        );
    }

    #[test]
    fn inspected_launcher_adoption_2800_fellowship() {
        assert_bound_listing_player_route(
            "athelas-the-fellowship-of-the-ring-xbox",
            "Athelas.exe",
            &[],
        );
    }

    #[test]
    fn inspected_launcher_adoption_2801_pc_enhancement() {
        assert_bound_listing_player_route("athelas-return-of-the-king-pc-fix", "Athelas.exe", &[]);
    }

    #[test]
    fn inspected_player_adoption_2806_nvdemu_fork() {
        assert_bound_listing_player_route(
            "nvdemu-apeescaperecomp-macwindowslinux",
            "ApeEscapeRecomp.exe",
            &[],
        );
    }

    #[test]
    fn inspected_player_adoption_2806_custom_disc_config_and_card_paths() {
        assert_bound_listing_player_route(
            "nvdemu-apeescaperecomp-macwindowslinux",
            "ApeEscapeRecomp.exe",
            &[
                "--disc",
                r"C:\Owned Discs\Ape Escape.cue",
                "--game",
                r"C:\Player Data\Ape Escape\game.toml",
                "--memcard-dir",
                r"C:\Player Data\Ape Escape Cards",
            ],
        );
    }

    #[test]
    fn inspected_player_adoption_2796_gumpolas_two_towers() {
        assert_bound_listing_player_route("gumpolas-tootawersrecomp", "twotowers_recomp.exe", &[]);
    }

    // Per-title acceptance of an existing listing-only route. These controls
    // execute the owned probe, not the upstream game or original-data setup.
    #[test]
    fn prepared_guide_adoption_2553() {
        assert_bound_listing_player_route(
            "3d-pinball-for-windows-space-cadet-spacecadetpinball",
            "SpaceCadetPinball.exe",
            &[],
        );
    }

    #[test]
    fn prepared_guide_adoption_1904() {
        assert_bound_listing_player_route("wargus-wargus", "wargus.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1905() {
        assert_bound_listing_player_route("wargus-war1gus", "war1gus.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1849() {
        assert_bound_listing_player_route("opencommunityedition-opence", "halo.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1813() {
        assert_bound_listing_player_route(
            "doukutsu-rs-doukutsu-rs",
            "doukutsu-rs_windows_1.0.0.x86_64.exe",
            &[],
        );
    }

    #[test]
    fn prepared_guide_adoption_1833() {
        assert_bound_listing_player_route("dkfans-keeperfx", "keeperfx-launcher.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1857() {
        assert_bound_listing_player_route("gizcesi-opentricky", "OpenTricky.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1912() {
        assert_bound_listing_player_route("xander-haj-z3r", "zelda3.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1852_red_alert() {
        assert_bound_listing_player_route("openra-openra", "RedAlert.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1852_tiberian_dawn() {
        assert_bound_listing_player_route("openra-openra", "TiberianDawn.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1852_dune_2000() {
        assert_bound_listing_player_route("openra-openra", "Dune2000.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1791() {
        assert_bound_listing_player_route("derrickgold-ar-recomp", "ActRaiserRecomp.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_2447() {
        assert_bound_listing_player_route("burnout-2-timftw21", "b2.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_2751() {
        assert_bound_listing_player_route(
            "inliner495-bblit-remaster",
            "bugs.exe",
            &["/opengl", "/win", "/b0", "/x800", "/y600"],
        );
    }

    #[test]
    fn prepared_guide_adoption_345() {
        assert_bound_listing_player_route(
            "syphon-filter-2-syphon-filter-2-recompiled",
            "Syphon_Filter_2_Recompiled.exe",
            &[],
        );
    }

    #[test]
    fn prepared_guide_adoption_384_v5() {
        assert_bound_listing_player_route(
            "sonic-mania-sonic-mania-decompilation-rsdkv5",
            "RSDKv5.exe",
            &[],
        );
    }

    #[test]
    fn prepared_guide_adoption_384_v5u() {
        assert_bound_listing_player_route(
            "sonic-mania-sonic-mania-decompilation-rsdkv5",
            "RSDKv5U.exe",
            &[],
        );
    }

    #[test]
    fn cannonball_route_120() {
        assert_listing_only_player_route("cannonball-outrun", Some(true));
    }

    #[test]
    fn cannonball_route_1132() {
        assert_listing_only_player_route("cannonball-dx-outrun", Some(true));
    }

    #[test]
    fn psx_permitted_player_route_826() {
        assert_listing_only_player_route("mstan-battle-arena-toshinden-recomp", Some(true));
    }

    #[test]
    fn psx_permitted_player_route_827() {
        assert_listing_only_player_route("novapowers0-bloody-roar-ii-recomp", Some(true));
    }

    #[test]
    fn verdite_prepared_player_route_1900() {
        assert_listing_only_player_route("voicedrew11-verdite2", Some(false));
    }

    #[test]
    fn verdite_prepared_player_route_1901() {
        assert_listing_only_player_route("voicedrew11-verdite3", Some(false));
    }

    #[test]
    fn snes_source_player_route_146() {
        assert_listing_only_player_route("mega-man-x-snes-recomp", Some(true));
    }

    #[test]
    fn snes_source_player_route_340() {
        assert_listing_only_player_route("super-metroid-snesrev-sm", Some(false));
    }

    #[test]
    fn nes_cycle_source_player_route_1840() {
        assert_listing_only_player_route("mstan-legendofzeldanesrecomp", Some(false));
    }

    #[test]
    fn nes_cycle_source_player_route_2739() {
        assert_listing_only_player_route("mstan-yoshinesrecomp", Some(false));
    }

    #[test]
    fn rechan_prepared_player_route_348() {
        assert_listing_only_player_route("jackie-chan-stuntmaster-rechan", Some(false));
    }

    #[test]
    fn crash_prepared_player_route_385() {
        assert_listing_only_player_route("crash-bandicoot-crashbandicoot-launcher", Some(false));
    }

    #[test]
    fn symphony_permitted_player_route_319() {
        assert_listing_only_player_route(
            "castlevania-symphony-of-the-night-ps1-symphonyrecomp",
            Some(false),
        );
    }

    #[test]
    fn rage_permitted_player_route_349() {
        assert_listing_only_player_route("rage-racer-rage-racer-pc", Some(true));
    }

    #[test]
    fn kameo_permitted_player_route_129() {
        assert_listing_only_player_route("kameo-repowered", Some(true));
    }

    #[test]
    fn redahm_permitted_player_route_130() {
        assert_listing_only_player_route(
            "redahm-destroy-all-humans-path-of-the-furon",
            Some(false),
        );
    }

    #[test]
    fn svr07_permitted_player_route_131() {
        assert_listing_only_player_route("svr07-recomp-wwe-smackdown-vs-raw-2007", Some(false));
    }

    #[test]
    fn dprecomp_permitted_prepared_runtime_route_812() {
        assert_listing_only_player_route("deadly-premonition-dprecomp", Some(true));
    }

    #[test]
    fn melee_static_prepared_player_route_814() {
        assert_listing_only_player_route("melee-unlocked", Some(false));
    }

    #[test]
    fn strikers_prepared_player_route_816() {
        assert_listing_only_player_route("super-mario-strikers-strikers", Some(false));
    }

    #[test]
    fn skate3_permitted_prepared_player_route_150() {
        assert_listing_only_player_route("skate-3-recomp", Some(true));
    }

    #[test]
    fn budokai3_prepared_player_route_366() {
        assert_listing_only_player_route(
            "dragon-ball-z-budokai-3-hd-budokai-3-hd-collection-recomp",
            Some(false),
        );
    }

    #[test]
    fn triaevum_prepared_player_route_515() {
        assert_listing_only_player_route("triaevum-ocarina-of-time-3d", Some(false));
    }

    #[test]
    fn arwing2_installed_player_route_1946() {
        assert_listing_only_player_route("star-fox-2-arwing2", Some(false));
    }

    #[test]
    fn ackman_permitted_player_route_2881() {
        assert_listing_only_player_route("go-go-ackman-go-go-ackman-recompiled", Some(true));
    }

    #[test]
    fn strike_gunner_prepared_player_route_2713() {
        assert_listing_only_player_route(
            "strike-gunner-s-t-g-strike-gunner-stg-recomp",
            Some(false),
        );
    }

    #[test]
    fn top_gear_direct_player_route_2905() {
        assert_listing_only_player_route("top-gear-snes-top-gear-for-windows", Some(false));
    }

    #[test]
    fn opentie_prepared_player_route_1975() {
        assert_listing_only_player_route("star-wars-tie-fighter-opentie", Some(true));
    }

    #[test]
    fn open_annihilation_settled_player_route_1635() {
        assert_listing_only_player_route("total-annihilation-open-annihilation", Some(false));
    }

    #[test]
    fn woodyre_prepared_player_route_1636() {
        assert_listing_only_player_route("woody-woodpecker-woodyre", Some(false));
    }

    #[test]
    fn reblue_prepared_player_preserves_strict_definition_route_56() {
        let id = "re-blue";
        let (temporary, mut service, executable, working) = fixture(id);
        service.catalog = Catalog::embedded().unwrap();
        let declared = service.catalog.port(id).unwrap();
        assert_eq!(declared.adapter, crate::AdapterKind::GeneratedCache);
        assert_ne!(declared.release.provider, ReleaseSource::UserPrepared);
        assert!(declared.source_profile.is_some());
        assert!(service.catalog.listing(id).unwrap().manual_setup.is_some());
        assert!(
            service
                .current_user_selected_definition(id)
                .unwrap()
                .is_none()
        );
        assert_selected_listing_lifecycle(temporary, service, executable, working, id);
    }

    #[test]
    fn prepared_guide_adoption_2705_launcher() {
        assert_bound_listing_player_route("re-volt-rvgl", "rvgl_launcher.exe", &[]);
    }

    include!("../testdata/prepared-route-tests.generated.rs");
    include!("../testdata/retained-prepared-tests.generated.rs");

    #[test]
    fn prepared_guide_adoption_declaration_inventory() {
        let declared = crate::test_fixture::route_enrollment()
            .into_iter()
            .map(|case| case.port_id)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            declared,
            DECLARED_PREPARED_ROUTE_TEST_IDS
                .iter()
                .map(|id| (*id).to_owned())
                .collect::<std::collections::BTreeSet<_>>()
        );
        assert_eq!(DECLARED_PREPARED_ROUTE_TEST_IDS.len(), declared.len());
    }
    fn assert_declarative_prepared_player_route(id: &str) {
        let expectations = crate::test_fixture::route_expectations();
        let case = crate::test_fixture::route_enrollment()
            .into_iter()
            .find(|case| case.port_id == id)
            .unwrap();
        let observed = expectations
            .iter()
            .find(|row| row["port_id"] == id)
            .expect("new route needs independent reviewed expected facts");
        assert_eq!(observed["executable"], case.prepared_player.executable);
        assert_eq!(
            observed["arguments"],
            serde_json::to_value(&case.prepared_player.arguments).unwrap()
        );
        if case.managed_native {
            let catalog = Catalog::embedded().unwrap();
            let port = catalog.port(id).unwrap();
            assert_eq!(port.adapter, crate::AdapterKind::NativePortable);
            assert_ne!(port.release.provider, ReleaseSource::UserPrepared);
            // A reviewed catalog hold may legitimately withhold a managed route, so
            // the invariant follows the hold instead of assuming no route is held.
            let held = port.managed_acquisition_hold.is_some();
            assert_eq!(
                crate::managed_runtime_policy::require_acquisition_available(&catalog, id).is_err(),
                held,
                "{id}: acquisition availability follows the catalog hold"
            );
            if !held {
                assert!(
                    catalog.listing(id).unwrap().download_block_reason.is_none(),
                    "{id}: an unheld managed route has no listing download block"
                );
            }
        }
        let args = case
            .prepared_player
            .arguments
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_bound_listing_player_route(id, &case.prepared_player.executable, &args);
        eprintln!(
            "{}",
            serde_json::json!({"kind":"owned-probe-prepared-route-lifecycle","port_id":id,"outcome":"passed","upstream_game_executed":false})
        );
    }

    #[test]
    fn prepared_guide_adoption_2776_windows_player() {
        assert_bound_listing_player_route(
            "n64hub-perfect-dark-recomp",
            "PerfectDarkRecompiled.exe",
            &[],
        );
    }

    #[test]
    fn prepared_guide_adoption_2838_controller_pak_player() {
        assert_bound_listing_player_route("n64hub-rush-2049-recomp", "Rush2049Recompiled.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_2851_enhanced_portable_player() {
        assert_bound_listing_player_route("kandowontu2-urbanrecomp", "UrbanRecomp.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_2624_compiled_product_player() {
        assert_bound_listing_player_route("wild-9-wild9recomp", "Wild9_Recompiled.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_2759_same_process_player() {
        assert_bound_listing_player_route("previouslevelgames-recharged", "recharged.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_1871_existing_ntsc_player() {
        assert_bound_listing_player_route("theclub654-projectcane", "Sly1-Release.exe", &[]);
    }

    #[test]
    fn prepared_guide_adoption_2811_waiting_portable_launcher() {
        assert_bound_listing_player_route(
            "linkssy2-urbanchaosriotresponseburneredition",
            "Play Burner Edition.exe",
            &[],
        );
    }

    #[test]
    fn prepared_guide_adoption_2812_direct_tu2_player() {
        assert_bound_listing_player_route(
            "shaneomac1337-wwe-allstars-recomp",
            "wweallstars.exe",
            &[],
        );
    }

    #[test]
    fn prepared_guide_adoption_2772_waiting_configured_launcher() {
        assert_bound_listing_player_route(
            "josiahg2502-glitch-newsuperpaperbros",
            "New Super Paper Bros.exe",
            &[],
        );
    }

    #[test]
    fn prepared_guide_adoption_2610_literal_disc_path_player() {
        assert_bound_listing_player_route(
            "star-fox-adventures-foxhollow",
            "foxhollow.exe",
            &[r"C:\Owned Games\Star Fox Adventures.iso"],
        );
    }

    #[test]
    fn prepared_guide_adoption_1878_external_copy_preserves_managed_offer() {
        let id = "sdlpal-sdlpal";
        let (temporary, mut service, probe, working) = fixture(id);
        let executable = working.join("sdlpal.exe");
        fs::rename(probe, &executable).unwrap();
        service.catalog = Catalog::embedded().unwrap();
        assert_eq!(
            service.catalog.port(id).unwrap().adapter,
            crate::AdapterKind::NativePortable
        );
        assert!(
            service
                .current_user_selected_definition(id)
                .unwrap()
                .is_none()
        );
        // An owned probe exercises registration, consent, relink, restart,
        // supervision and preserving removal. No upstream program is run.
        assert_selected_listing_lifecycle_with_arguments(
            temporary,
            service,
            executable,
            working,
            id,
            vec!["--record".to_owned(), "route-binding".to_owned()],
            Some(String::new()),
        );
    }

    #[test]
    fn prepared_guide_adoption_2612_multiplayer_preserves_managed_sp() {
        let id = "star-wars-jedi-knight-jedi-academy-single-player-and-multiplayer-openjk-openjo";
        let (temporary, mut service, probe, working) = fixture(id);
        let executable = working.join("openjk.x86_64.exe");
        fs::rename(probe, &executable).unwrap();
        service.catalog = Catalog::embedded().unwrap();
        let declared = service.catalog.port(id).unwrap();
        assert_eq!(declared.adapter, crate::AdapterKind::NativePortable);
        assert_eq!(declared.release.provider, ReleaseSource::Github);
        assert!(
            service
                .current_user_selected_definition(id)
                .unwrap()
                .is_none()
        );
        // The owned probe records the documented MP vector; it never runs
        // OpenJK, an original, a server, or a downloaded mod. The shared
        // lifecycle control also preserves the full current SP definition.
        let selected = ["+set", "s_UseOpenAL", "0"];
        let arguments = ["--record", "route-binding"]
            .into_iter()
            .chain(selected)
            .map(str::to_owned)
            .collect();
        assert_selected_listing_lifecycle_with_arguments(
            temporary,
            service,
            executable,
            working,
            id,
            arguments,
            Some(selected.join("\n")),
        );
    }

    #[test]
    fn prepared_guide_adoption_173_project_working_directory() {
        let id = "earthbound-recomp";
        let (temporary, mut service, probe, working) = fixture(id);
        let build = working.join("build");
        fs::create_dir(&build).unwrap();
        let executable = build.join("EarthBoundRecomp.exe");
        fs::rename(probe, &executable).unwrap();
        service.catalog = Catalog::embedded().unwrap();
        assert_eq!(
            service.catalog.port(id).unwrap().release.provider,
            ReleaseSource::UserPrepared
        );
        #[cfg(windows)]
        assert!(
            service
                .current_user_selected_definition(id)
                .unwrap()
                .is_some()
        );
        // This path is a literal owned-probe argument, never an original to
        // open. The probe binds the project CWD independently of build/exe.
        let selected = ["C:\\Owned originals\\EarthBound USA.sfc"];
        let arguments = ["--record", "route-binding"]
            .into_iter()
            .chain(selected)
            .map(str::to_owned)
            .collect();
        assert_selected_listing_lifecycle_with_arguments(
            temporary,
            service,
            executable,
            working,
            id,
            arguments,
            Some(selected.join("\n")),
        );
    }

    #[test]
    fn redriver2_prepared_player_route_317() {
        assert_listing_only_player_route("driver-2-redriver2", Some(false));
    }

    // Bind the real embedded identities to Core's offered operations with an
    // owned native probe. These are not game/ROM observations. Separate cases
    // keep each complete consent/restart/launch/removal sequence independently
    // bounded by the ordinary harness; no case or assertion is sampled away.
    fn assert_prepared_player_route(id: &str, selected_arguments: Option<&[&str]>) {
        let (_temporary, mut service, executable, working) = fixture(id);
        service.catalog = Catalog::embedded().unwrap();
        let current_adapter = service.catalog.port(id).unwrap().adapter;
        // A new managed offer does not rewrite an existing registration's
        // creating contract. Unreplaced cases continue to bind current data.
        let retained_fixture = retained_prepared_definition(id);
        if let Some(fixture) = retained_fixture {
            assert!(matches!(
                current_adapter,
                crate::AdapterKind::NativePortable | crate::AdapterKind::StagedSourcePortable
            ));
            service.catalog = Catalog::from_json(fixture)
                .unwrap()
                .with_embedded_listings()
                .unwrap();
        }
        let declared = service.catalog.port(id).unwrap();
        assert_eq!(declared.release.provider, ReleaseSource::UserPrepared);
        assert_eq!(
            declared.release.user_prepared[&Platform::WindowsX86_64].trust,
            crate::ExternalRuntimeTrust::UserSelected
        );
        assert!(declared.source_profile.is_none());
        assert!(declared.persistent_paths.is_empty());
        assert!(service.catalog.listing(id).unwrap().manual_setup.is_some());
        #[cfg(windows)]
        assert!(
            service
                .current_user_selected_definition(id)
                .unwrap()
                .is_some()
        );
        #[cfg(not(windows))]
        if declared
            .release
            .user_prepared
            .contains_key(&Platform::current().unwrap())
        {
            assert!(
                service
                    .current_user_selected_definition(id)
                    .unwrap()
                    .is_some()
            );
        }
        let executable_before = fs::read(&executable).unwrap();
        let selected_arguments = selected_arguments
            .map(|arguments| {
                arguments
                    .iter()
                    .map(|argument| (*argument).to_owned())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(|| vec![id.into(), "literal argument with spaces".into()]);
        let arguments = ["--record".into(), "route-binding".into()]
            .into_iter()
            .chain(selected_arguments.iter().cloned())
            .collect::<Vec<_>>();
        let preview = service
            .preview_user_selected_runtime(id, &executable, &working, &arguments)
            .unwrap();
        assert!(
            service
                .register_user_selected_runtime(id, &executable, &working, &arguments, "")
                .is_err()
        );
        assert!(
            service
                .authorize_user_selected_runtime(
                    id,
                    &executable,
                    &working,
                    &[],
                    &preview.preview_sha256,
                )
                .is_err()
        );
        let authorization = service
            .authorize_user_selected_runtime(
                id,
                &executable,
                &working,
                &arguments,
                &preview.preview_sha256,
            )
            .unwrap();
        let record = service
            .register_user_selected_runtime(
                id,
                &executable,
                &working,
                &arguments,
                &authorization.token,
            )
            .unwrap();
        assert_eq!(record.executable, preview.executable);
        assert_eq!(record.path, preview.path);
        assert_eq!(record.user_selected.unwrap().arguments, arguments);
        #[cfg(windows)]
        {
            let (_, retained) = service
                .library
                .external_runtime_with_port(id)
                .unwrap()
                .unwrap();
            let selected =
                &retained.port(id).unwrap().release.user_prepared[&Platform::WindowsX86_64];
            let expected =
                &service.catalog.port(id).unwrap().release.user_prepared[&Platform::WindowsX86_64];
            assert_eq!(
                serde_json::to_value(selected).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
        assert!(
            service
                .preview_user_selected_runtime(id, &executable, &working, &arguments)
                .is_err()
        );

        let root = service.library.root().to_path_buf();
        drop(service);
        let service = PortcoveService::new(Library::open(root).unwrap()).unwrap();
        if retained_fixture.is_some() {
            assert_eq!(service.catalog.port(id).unwrap().adapter, current_adapter);
        }
        #[cfg(windows)]
        if let Some(fixture) = retained_fixture {
            let (_, retained) = service
                .library
                .external_runtime_with_port(id)
                .unwrap()
                .unwrap();
            let expected = Catalog::from_json(fixture).unwrap();
            assert_eq!(
                serde_json::to_value(retained.port(id).unwrap()).unwrap(),
                serde_json::to_value(expected.port(id).unwrap()).unwrap()
            );
        }
        let status = service.listing_status(id).unwrap();
        assert!(
            status
                .actions
                .iter()
                .any(|action| { action.action == crate::ListingAction::Launch && action.allowed })
        );
        for action in [
            PortAction::Install,
            PortAction::Update,
            PortAction::RemoveManaged,
        ] {
            assert!(status.status.port_actions.iter().any(|assessment| {
                assessment.action == action
                    && assessment.availability == PortActionAvailability::NotOffered
            }));
        }
        assert!(service.rollback(id).is_err());
        let launch = service
            .supervise_launch(id, None, &[], LaunchStdio::Null, |_| {})
            .unwrap();
        assert!(launch.successful);
        assert_eq!(
            fs::read_to_string(working.join("route-binding")).unwrap(),
            selected_arguments.join("\n")
        );
        let removal = service.preview_external_removal(id).unwrap();
        let consent = service
            .authorize_external_removal(id, &removal.preview_sha256)
            .unwrap();
        service.remove_external_runtime(id, &consent.token).unwrap();
        assert_eq!(fs::read(&executable).unwrap(), executable_before);
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
        assert_eq!(
            fs::read_to_string(working.join("route-binding")).unwrap(),
            selected_arguments.join("\n")
        );
        assert!(
            service
                .library
                .external_runtime_with_port(id)
                .unwrap()
                .is_none()
        );
    }

    macro_rules! prepared_player_case {
        ($name:ident, $id:literal) => {
            #[test]
            fn $name() {
                assert_prepared_player_route($id, None);
            }
        };
        ($name:ident, $id:literal, [$($argument:literal),+ $(,)?]) => {
            #[test]
            fn $name() {
                assert_prepared_player_route($id, Some(&[$($argument),+]));
            }
        };
    }

    prepared_player_case!(
        prepared_guide_adoption_330_completed_game,
        "gundam-wing-endless-duel-recomp",
        [
            "--no-launcher",
            "C:\\Owned originals\\Endless Duel Japan.sfc"
        ]
    );

    prepared_player_case!(
        cps_route_2769,
        "cps2recomp-alien-vs-predator",
        ["--play", "avsp"]
    );
    prepared_player_case!(
        cps_route_2770,
        "cps2recomp-cadillacs-and-dinosaurs",
        ["--play", "dino"]
    );
    prepared_player_case!(
        cps_route_2764,
        "cps2recomp-marvel-super-heroes",
        ["--play", "msh"]
    );
    prepared_player_case!(
        cps_route_2763,
        "cps2recomp-street-fighter-alpha-2",
        ["--play", "sfa2"]
    );
    prepared_player_case!(
        cps_route_2762,
        "cps2recomp-street-fighter-alpha",
        ["--play", "sfa"]
    );
    prepared_player_case!(
        cps_route_2780,
        "cps2recomp-super-gem-fighter-mini-mix",
        ["--play", "pocket_fighter"]
    );
    prepared_player_case!(
        cps_route_2765,
        "cps2recomp-super-puzzle-fighter-ii-turbo",
        ["--play", "puzzle_fighter"]
    );
    prepared_player_case!(
        cps_route_2782,
        "cps2recomp-vampire-hunter-2",
        ["--play", "vhunt2"]
    );
    prepared_player_case!(
        cps_route_2767,
        "cps2recomp-vampire-savior-2",
        ["--play", "vsav2"]
    );
    prepared_player_case!(
        cps_route_2768,
        "cps2recomp-vampire-savior-definitive",
        ["--play", "vsav_definitive"]
    );
    prepared_player_case!(
        cps_route_2766,
        "cps2recomp-vampire-savior",
        ["--play", "vampire_savior"]
    );
    prepared_player_case!(
        cps_route_2781,
        "cps2recomp-x-men-vs-street-fighter",
        ["--play", "xmvsf"]
    );

    #[test]
    fn openlf2_local_installer_route_5830() {
        let id = "little-fighter-2-openlf2";
        let (temporary, mut service, executable, working) = fixture(id);
        service.catalog = Catalog::embedded().unwrap();
        assert!(service.catalog.port(id).is_err());
        assert!(service.catalog.listing(id).unwrap().manual_setup.is_some());

        let selected = [
            "--installer",
            "original LF2 v2.0a.exe",
            "--config-dir",
            "player profile",
        ];
        let arguments = ["--record", "route-binding"]
            .into_iter()
            .chain(selected)
            .map(str::to_owned)
            .collect();
        assert_selected_listing_lifecycle_with_arguments(
            temporary,
            service,
            executable,
            working,
            id,
            arguments,
            Some(selected.join("\n")),
        );
    }

    prepared_player_case!(render96_selected_native_route_519, "render96ex");

    prepared_player_case!(classic_pc_route_1877, "lethal-guitar-rigelengine");
    prepared_player_case!(classic_pc_route_1793, "keriew-augustus");
    prepared_player_case!(classic_pc_route_1826, "m-x-d-heretic2r");

    prepared_player_case!(classic_fps_route_1873, "bodbdearg-psydoom");
    prepared_player_case!(classic_fps_route_1812, "styd051-doom64-ex-plus-enhanced");
    prepared_player_case!(classic_fps_route_1899, "uzdoom-uzdoom");

    prepared_player_case!(wiicompiled_route_149, "mario-kart-wii-wiicompiled");
    prepared_player_case!(
        ringout_route_148,
        "soulcalibur-ii-ring-out",
        [
            "--user-dir",
            r"C:\Ring Out\userdata",
            "--game",
            r"C:\Ring Out\game",
            "--module",
            r"C:\Ring Out\bin\gGRSEAF_recomp.dll"
        ]
    );

    prepared_player_case!(historical_pc_route_369, "doom-rpg-doomrpg-re");
    prepared_player_case!(historical_pc_route_370, "doom-ii-rpg-doomiirpg-re");
    prepared_player_case!(historical_pc_route_371, "wolfenstein-rpg-wolfensteinrpg-re");
    prepared_player_case!(
        historical_pc_route_725,
        "openjkdf2-jedi-knight-dark-forces-ii"
    );

    prepared_player_case!(historical_route_zelda3, "zelda3");
    prepared_player_case!(historical_route_smw, "super-mario-world-snesrev-smw");
    prepared_player_case!(historical_route_sonic3air, "sonic-3-knuckles-sonic-3-a-i-r");
    prepared_player_case!(historical_route_sm64coopdx, "super-mario-64-sm64-co-op-dx");
    prepared_player_case!(historical_route_wipeout, "wipeout-phantom-edition");
    prepared_player_case!(historical_route_emerald, "pokemon-emerald-emeraldrecomp");

    prepared_player_case!(
        native_engine_route_2889,
        "perimeter-perimeter-community-engine"
    );
    prepared_player_case!(
        native_engine_route_2890,
        "perimeter-emperor-s-testament-perimeter-community-engine"
    );
    prepared_player_case!(native_engine_route_2910, "zeus-master-of-olympus-ezeus");
    prepared_player_case!(
        native_engine_route_2911,
        "poseidon-master-of-atlantis-ezeus"
    );
    prepared_player_case!(
        native_engine_route_2707,
        "s-t-a-l-k-e-r-call-of-pripyat-openxray"
    );
    prepared_player_case!(native_engine_route_2708, "s-t-a-l-k-e-r-clear-sky-openxray");
    prepared_player_case!(native_engine_route_2701, "quake-iii-arena-ioquake3");
    prepared_player_case!(native_engine_route_2702, "quake-iii-team-arena-ioquake3");
    prepared_player_case!(
        native_engine_route_2605,
        "serious-sam-the-first-encounter-serioussamclassic"
    );
    prepared_player_case!(
        native_engine_route_2606,
        "serious-sam-the-second-encounter-serioussamclassic"
    );

    prepared_player_case!(
        historical_route_stadium,
        "pokemon-stadium-ss-anne-pokemonstadiumrecomp"
    );

    #[test]
    fn cps_shared_player_keeps_independent_game_intent_and_removal() {
        let ids = [
            "cps2recomp-street-fighter-alpha",
            "cps2recomp-alien-vs-predator",
        ];
        let (_temporary, mut service, executable, working) = fixture(ids[0]);
        service.catalog = Catalog::embedded().unwrap();
        let executable_before = fs::read(&executable).unwrap();
        for (id, game, observation) in [
            (ids[0], "sfa", "observed-sfa"),
            (ids[1], "avsp", "observed-avsp"),
        ] {
            #[cfg(windows)]
            assert!(
                service
                    .current_user_selected_definition(id)
                    .unwrap()
                    .is_some()
            );
            let arguments = vec![
                "--record".into(),
                observation.into(),
                "--play".into(),
                game.into(),
            ];
            let preview = service
                .preview_user_selected_runtime(id, &executable, &working, &arguments)
                .unwrap();
            let authorization = service
                .authorize_user_selected_runtime(
                    id,
                    &executable,
                    &working,
                    &arguments,
                    &preview.preview_sha256,
                )
                .unwrap();
            let other = if id == ids[0] { ids[1] } else { ids[0] };
            assert!(
                service
                    .register_user_selected_runtime(
                        other,
                        &executable,
                        &working,
                        &arguments,
                        &authorization.token,
                    )
                    .is_err()
            );
            let authorization = service
                .authorize_user_selected_runtime(
                    id,
                    &executable,
                    &working,
                    &arguments,
                    &preview.preview_sha256,
                )
                .unwrap();
            service
                .register_user_selected_runtime(
                    id,
                    &executable,
                    &working,
                    &arguments,
                    &authorization.token,
                )
                .unwrap();
            assert!(
                service
                    .supervise_launch(id, None, &[], LaunchStdio::Null, |_| {})
                    .unwrap()
                    .successful
            );
            assert_eq!(
                fs::read_to_string(working.join(observation)).unwrap(),
                format!("--play\n{game}")
            );
        }
        let root = service.library.root().to_path_buf();
        drop(service);
        let service = PortcoveService::new(Library::open(root).unwrap()).unwrap();
        for id in ids {
            assert!(service.status(id).unwrap().readiness.unwrap().launchable);
        }
        let preview = service.preview_external_removal(ids[0]).unwrap();
        let consent = service
            .authorize_external_removal(ids[0], &preview.preview_sha256)
            .unwrap();
        service
            .remove_external_runtime(ids[0], &consent.token)
            .unwrap();
        assert!(
            service
                .library
                .external_runtime_with_port(ids[0])
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .library
                .external_runtime_with_port(ids[1])
                .unwrap()
                .is_some()
        );
        assert!(
            service
                .supervise_launch(ids[1], None, &[], LaunchStdio::Null, |_| {})
                .unwrap()
                .successful
        );
        assert_eq!(fs::read(&executable).unwrap(), executable_before);
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
        assert_eq!(
            fs::read_to_string(working.join("observed-sfa")).unwrap(),
            "--play\nsfa"
        );
        assert_eq!(
            fs::read_to_string(working.join("observed-avsp")).unwrap(),
            "--play\navsp"
        );
        let preview = service.preview_external_removal(ids[1]).unwrap();
        let consent = service
            .authorize_external_removal(ids[1], &preview.preview_sha256)
            .unwrap();
        service
            .remove_external_runtime(ids[1], &consent.token)
            .unwrap();
        assert_eq!(fs::read(&executable).unwrap(), executable_before);
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
    }

    #[test]
    fn pre_declaration_selected_registration_keeps_its_creating_listing_contract() {
        let id = "super-mario-64-sm64-co-op-dx";
        let (_temporary, mut service, executable, working) = fixture(id);
        let embedded = Catalog::embedded().unwrap();
        service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
            .unwrap()
            .with_listing_document(embedded.listing_document().clone())
            .unwrap();
        let record = register(&service, id, &executable, &working);
        let read_contract = |service: &PortcoveService| -> String {
            service.library.connection().unwrap().query_row(
                "SELECT retained_catalog_json FROM external_runtime_registrations WHERE port_id=?1",
                [id],
                |row| row.get(0),
            ).unwrap()
        };
        let before = read_contract(&service);
        let root = service.library.root().to_path_buf();
        drop(service);
        let service = PortcoveService::new(Library::open(root).unwrap()).unwrap();
        assert!(service.catalog.port(id).is_ok());
        let (retained_record, retained) = service
            .library
            .external_runtime_with_port(id)
            .unwrap()
            .unwrap();
        assert_eq!(retained_record.id, record.id);
        assert!(retained.port(id).is_err());
        assert_eq!(read_contract(&service), before);
        assert!(service.status(id).unwrap().readiness.unwrap().launchable);
        assert!(
            service
                .supervise_launch(id, None, &[], LaunchStdio::Null, |_| {})
                .unwrap()
                .successful
        );
        assert_eq!(read_contract(&service), before);
        let removal = service.preview_external_removal(id).unwrap();
        let consent = service
            .authorize_external_removal(id, &removal.preview_sha256)
            .unwrap();
        service.remove_external_runtime(id, &consent.token).unwrap();
        assert!(executable.is_file());
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
    }

    prepared_player_case!(desktop_prepared_route_2652, "descent-dxx-rebirth");
    prepared_player_case!(desktop_prepared_route_2653, "descent-ii-dxx-rebirth");
    prepared_player_case!(
        desktop_prepared_route_2619,
        "ufo-enemy-unknown-x-com-ufo-defense-openxcom"
    );
    prepared_player_case!(
        desktop_prepared_route_2620,
        "x-com-terror-from-the-deep-openxcom"
    );
    prepared_player_case!(desktop_prepared_route_2628, "baldur-s-gate-original-gemrb");
    prepared_player_case!(
        desktop_prepared_route_2629,
        "baldur-s-gate-ii-original-gemrb"
    );
    prepared_player_case!(desktop_prepared_route_2630, "icewind-dale-original-gemrb");
    prepared_player_case!(desktop_prepared_route_2631, "icewind-dale-ii-gemrb");
    prepared_player_case!(
        desktop_prepared_route_2632,
        "planescape-torment-original-gemrb"
    );
    prepared_player_case!(desktop_prepared_route_2641, "cannon-fodder-open-fodder");
    prepared_player_case!(desktop_prepared_route_2642, "cannon-fodder-2-open-fodder");
    prepared_player_case!(
        desktop_prepared_route_2621,
        "ultima-vii-the-black-gate-exult"
    );
    prepared_player_case!(
        desktop_prepared_route_2622,
        "ultima-vii-part-two-serpent-isle-exult"
    );
    prepared_player_case!(
        desktop_prepared_route_2616,
        "the-elder-scrolls-iii-morrowind-openmw"
    );
    prepared_player_case!(
        desktop_prepared_route_2643,
        "catacomb-3-d-the-descent-catacombgl"
    );
    prepared_player_case!(desktop_prepared_route_2644, "the-catacomb-abyss-catacombgl");
    prepared_player_case!(
        desktop_prepared_route_2645,
        "the-catacomb-armageddon-catacombgl"
    );
    prepared_player_case!(
        desktop_prepared_route_2646,
        "the-catacomb-apocalypse-catacombgl"
    );
    prepared_player_case!(desktop_prepared_route_2648, "commander-keen-4-omnispeak");
    prepared_player_case!(desktop_prepared_route_2649, "commander-keen-5-omnispeak");
    prepared_player_case!(desktop_prepared_route_2650, "commander-keen-6-omnispeak");
    prepared_player_case!(desktop_prepared_route_2866, "pokemon-blue-gen1recomp");
    prepared_player_case!(desktop_prepared_route_2875, "pokemon-emerald-gen1recomp");
    prepared_player_case!(desktop_prepared_route_2871, "pokemon-firered-gen1recomp");
    prepared_player_case!(desktop_prepared_route_2872, "pokemon-leafgreen-gen1recomp");
    prepared_player_case!(desktop_prepared_route_2873, "pokemon-ruby-gen1recomp");
    prepared_player_case!(desktop_prepared_route_2874, "pokemon-sapphire-gen1recomp");
    prepared_player_case!(desktop_prepared_route_2867, "pokemon-yellow-gen1recomp");

    #[test]
    fn generic_route_beside_managed_definition_does_not_change_the_managed_contract() {
        let (_temporary, mut service, executable, working) = fixture("generic-alternative");
        service.catalog = Catalog::embedded().unwrap();
        let before = serde_json::to_value(service.catalog.port("shipwright").unwrap()).unwrap();
        let record = register(&service, "shipwright", &executable, &working);
        let report = service.port_capabilities("shipwright").unwrap();
        let current = report.routes.last().unwrap();
        assert_eq!(current.install_id.as_deref(), Some(record.id.as_str()));
        assert_eq!(current.route, "user-selected");
        let updates = current
            .features
            .iter()
            .find(|row| row.feature == crate::CapabilityFeature::Updates)
            .unwrap();
        assert_eq!(updates.mode, crate::CapabilityMode::Manual);
        assert!(updates.action.is_some());
        assert_eq!(
            service
                .status("shipwright")
                .unwrap()
                .external_runtime
                .as_ref()
                .map(|r| &r.id),
            Some(&record.id)
        );
        let status = service.status("shipwright").unwrap();
        assert!(status.readiness.unwrap().launchable);
        assert!(
            status
                .port_actions
                .iter()
                .any(|action| action.action == PortAction::Update
                    && action.availability == PortActionAvailability::NotOffered)
        );
        assert!(service.catalog.port("shipwright").is_ok());
        assert_eq!(
            serde_json::to_value(service.catalog.port("shipwright").unwrap()).unwrap(),
            before
        );
        assert!(record.retained_definition.is_none());
        let (_, retained) = service
            .library
            .external_runtime_with_port("shipwright")
            .unwrap()
            .unwrap();
        assert!(retained.port("shipwright").is_err());
    }

    #[test]
    fn fallout1_ce_prepared_player_route_2573() {
        assert_listing_only_player_route("fallout-fallout-community-edition", Some(false));
    }

    #[test]
    fn fallout2_ce_prepared_player_route_2574() {
        assert_listing_only_player_route("fallout-2-fallout-2-community-edition", Some(false));
    }

    #[test]
    fn arx_libertatis_prepared_player_route_2554() {
        assert_listing_only_player_route("arx-fatalis-arx-libertatis", Some(false));
    }

    #[test]
    fn iortcw_sp_prepared_player_route_2706() {
        assert_listing_only_player_route("return-to-castle-wolfenstein-iortcw", Some(false));
    }

    #[test]
    fn yamagi_direct_player_route_2700() {
        assert_listing_only_player_route("quake-ii-yamagi-quake-ii", Some(false));
    }

    #[test]
    fn sdlpop_permitted_player_route_2892() {
        assert_listing_only_player_route("prince-of-persia-dos-sdlpop", Some(false));
    }

    #[test]
    fn accepted_user_selected_definition_preserves_creation_and_public_status_contract() {
        let (_temporary, mut service, executable, working) = fixture("legacy-description");
        let mut document = serde_json::to_value(service.catalog.authoritative_document()).unwrap();
        document["ports"][0]["summary"] = json!("");
        service.catalog = Catalog::from_json(&document.to_string()).unwrap();
        // New authoring has its own stricter descriptive admission; an already
        // accepted strict selected route keeps its historic creation behavior.
        assert!(service.catalog.listing_document().validate().is_err());
        register(&service, "legacy-description", &executable, &working);
        let (_, retained) = service
            .library
            .external_runtime_with_port("legacy-description")
            .unwrap()
            .unwrap();
        assert_eq!(retained.port("legacy-description").unwrap().summary, "");

        // These are the existing public PortStatus consumer invariants, not
        // backup inventory actions or a new client-specific compatibility path.
        let single = service.status("legacy-description").unwrap();
        let batch = service.statuses().unwrap().pop().unwrap();
        for status in [single, batch] {
            assert!(!status.port_actions.iter().any(|assessment| matches!(
                assessment.action,
                PortAction::BackupCreate | PortAction::BackupRestore
            )));
            for (action, availability, reason) in [
                (
                    PortAction::Update,
                    PortActionAvailability::NotOffered,
                    PortActionReason::RouteNotOffered,
                ),
                (
                    PortAction::Rollback,
                    PortActionAvailability::NotOffered,
                    PortActionReason::NotInstalled,
                ),
                (
                    PortAction::RemoveExternal,
                    PortActionAvailability::Waiting,
                    PortActionReason::ReviewRequired,
                ),
            ] {
                let assessments = status
                    .port_actions
                    .iter()
                    .filter(|assessment| assessment.action == action)
                    .collect::<Vec<_>>();
                assert_eq!(assessments.len(), 1);
                assert_eq!(assessments[0].availability, availability);
                assert_eq!(assessments[0].reason, reason);
            }
        }
    }

    /// Design slice 5a (#9749): promotion replaces a registration route with a
    /// managed `native-portable` definition, and demotion brings the
    /// registration route back or removes the definition. An existing
    /// registration keeps launching from the contract retained with it, stays
    /// a registration and leaves the player's files untouched throughout.
    ///
    /// Fixture provenance: the library is created by the current Core public
    /// review/authorize/register API, not copied from an earlier preview; the
    /// executable is the repository's native probe, not a game observation.
    #[test]
    fn registration_keeps_its_retained_contract_across_promotion_and_demotion() {
        const ID: &str = "retained-registration-promotion";
        let (temporary, mut service, executable, working) = fixture(ID);
        let registration_catalog = service.catalog.clone();
        let platform = Platform::current().unwrap();
        let key = serde_json::to_value(platform)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned();
        let managed_catalog = Catalog::from_json(
            &json!({"schema_version":1,"source_profiles":[],"ports":[{
                "id":ID,"name":"Synthetic selected native runtime",
                "summary":"Fixture only; generated managed definition shape",
                "project_url":"https://github.com/example/game","support_tier":"beta",
                "channels":["stable"],"platforms":[platform],"adapter":"native-portable",
                "release":{"repository":"example/game","asset_hints":{(key.clone()):["fixture"]}},
                "executable_hints":{(key):["game"]}
            }]})
            .to_string(),
        )
        .unwrap();
        let without_definition = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#).unwrap();

        fs::create_dir(working.join("saves")).unwrap();
        fs::write(working.join("saves/slot1.sav"), b"in-folder save").unwrap();
        let outside = temporary.path().join("player documents");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("settings.cfg"), b"outside-folder settings").unwrap();
        let record = register(&service, ID, &executable, &working);
        let files = crate::test_fixture::directory_file_snapshot;
        let read_row = |service: &PortcoveService| -> (String, String) {
            service
                .library
                .connection()
                .unwrap()
                .query_row(
                    "SELECT record_json, retained_catalog_json
                     FROM external_runtime_registrations WHERE port_id=?1",
                    [ID],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap()
        };
        let game_files = files(&working);
        let outside_files = files(&outside);
        let row = read_row(&service);

        let library_root = service.library.root().to_path_buf();
        for (stage, catalog) in [
            ("promotion", &managed_catalog),
            ("promotion after restart", &managed_catalog),
            ("demotion to registration", &registration_catalog),
            ("demotion without a definition", &without_definition),
        ] {
            if stage.ends_with("after restart") {
                drop(service);
                service = PortcoveService::new(Library::open(&library_root).unwrap()).unwrap();
            }
            service.catalog = catalog.clone();
            let status = service.status(ID).unwrap();
            assert_eq!(
                status.external_runtime.as_ref().map(|r| &r.id),
                Some(&record.id),
                "{stage}"
            );
            assert!(status.active.is_none(), "{stage}: no managed install");
            let readiness = status.readiness.as_ref().unwrap();
            assert!(readiness.launchable, "{stage}: {readiness:?}");
            assert!(readiness.blockers.is_empty(), "{stage}");
            // The registered port presents no managed install or update offer,
            // even while the current definition is managed.
            for (action, availability, reason) in [
                (
                    PortAction::Install,
                    PortActionAvailability::NotOffered,
                    PortActionReason::RouteNotOffered,
                ),
                (
                    PortAction::Update,
                    PortActionAvailability::NotOffered,
                    PortActionReason::RouteNotOffered,
                ),
                (
                    PortAction::RegisterExternal,
                    PortActionAvailability::NotOffered,
                    PortActionReason::RouteNotOffered,
                ),
                (
                    PortAction::Launch,
                    PortActionAvailability::Allowed,
                    PortActionReason::Available,
                ),
                (
                    PortAction::RemoveExternal,
                    PortActionAvailability::Waiting,
                    PortActionReason::ReviewRequired,
                ),
            ] {
                let assessment = status
                    .port_actions
                    .iter()
                    .find(|item| item.action == action)
                    .unwrap();
                assert_eq!(
                    (assessment.availability, assessment.reason),
                    (availability, reason),
                    "{stage}: {action:?}"
                );
            }
            // The launch specification is resolved from the retained record.
            let (_, retained) = service
                .library
                .external_runtime_with_port(ID)
                .unwrap()
                .unwrap();
            let spec = service
                .prepare_launch_for_external(
                    &record,
                    &retained,
                    None,
                    &OperationCoordinator::new("launch", None),
                )
                .unwrap();
            assert_eq!(spec.executable, record.executable, "{stage}");
            // The record keeps the canonical spelling (verbatim on Windows).
            assert_eq!(spec.working_directory, record.path, "{stage}");
            assert_eq!(spec.install_root, record.path, "{stage}");
            assert_eq!(spec.arguments, vec!["--help".to_owned()], "{stage}");
            let outcome = service
                .supervise_launch(ID, None, &[], LaunchStdio::Null, |_| {})
                .unwrap();
            assert!(outcome.successful, "{stage}");
            assert!(
                service.library.all_installs().unwrap().is_empty(),
                "{stage}: never converted to a managed install"
            );
            assert_eq!(read_row(&service), row, "{stage}: retained contract");
            assert_eq!(files(&working), game_files, "{stage}: game folder");
            assert_eq!(files(&outside), outside_files, "{stage}: outside folder");
        }
        // Removal review still works with no current definition.
        let removal = service.preview_external_removal(ID).unwrap();
        let consent = service
            .authorize_external_removal(ID, &removal.preview_sha256)
            .unwrap();
        service.remove_external_runtime(ID, &consent.token).unwrap();
        assert!(
            service
                .library
                .external_runtime_with_port(ID)
                .unwrap()
                .is_none()
        );
        assert_eq!(files(&working), game_files);
        assert_eq!(files(&outside), outside_files);
    }

    #[test]
    fn legacy_selected_contract_relinks_without_rewriting_its_retained_bytes() {
        let (_temporary, service, executable, working) = fixture("retained-selected");
        let record = register(&service, "retained-selected", &executable, &working);
        service.library.remove_external_runtime(&record).unwrap();
        service
            .library
            .register_external_runtime(&record, &service.catalog)
            .unwrap();
        let read_contract = || {
            service.library.connection().unwrap().query_row(
            "SELECT retained_catalog_json FROM external_runtime_registrations WHERE port_id=?1",
            ["retained-selected"], |row| row.get::<_, String>(0),
        ).unwrap()
        };
        let before = read_contract();
        let envelope: serde_json::Value = serde_json::from_str(&before).unwrap();
        assert_eq!(envelope["format"], 5);
        let arguments = vec!["--help".into()];
        let preview = service
            .preview_user_selected_runtime_relink(
                "retained-selected",
                &executable,
                &working,
                &arguments,
            )
            .unwrap();
        let consent = service
            .authorize_user_selected_runtime_relink(
                "retained-selected",
                &executable,
                &working,
                &arguments,
                &preview.preview_sha256,
            )
            .unwrap();
        service
            .relink_user_selected_runtime(
                "retained-selected",
                &executable,
                &working,
                &arguments,
                &consent.token,
            )
            .unwrap();
        assert_eq!(read_contract(), before);
        assert!(
            service
                .status("retained-selected")
                .unwrap()
                .readiness
                .unwrap()
                .launchable
        );
    }

    #[test]
    fn managed_installation_blocks_generic_registration_without_changing_files() {
        let (_temporary, service, executable, working) = fixture("owned-route");
        service
            .library
            .register_install(
                &InstallRecord {
                    id: Uuid::new_v4().to_string(),
                    port_id: "owned-route".into(),
                    version: "v1".into(),
                    path: service.library.root().join("versions/owned-route/v1"),
                    channel: ReleaseChannel::Stable,
                    installed_at: Library::now(),
                    verified: false,
                    staged: true,
                    artifact: crate::ArtifactIdentity::default(),
                    runtime: None,
                    manifest_sha256: String::new(),
                    selected_executable: PathBuf::from("game"),
                },
                false,
            )
            .unwrap();
        assert!(
            service
                .preview_user_selected_runtime("owned-route", &executable, &working, &[])
                .unwrap_err()
                .message
                .contains("already has an installation")
        );
        assert!(executable.is_file());
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
    }

    #[test]
    fn user_selected_production_launch_restart_and_removal_preserve_external_bytes() {
        // Two independent definitions reuse the same capability with case data.
        // The executable is the repository's owned native probe, not an observed game.
        for id in ["selected-a", "selected-b"] {
            let (_temporary, service, executable, working) = fixture(id);
            let record = register(&service, id, &executable, &working);
            assert!(record.user_selected.is_some());
            let retained = service
                .library
                .external_runtime_with_port(id)
                .unwrap()
                .unwrap();
            let bytes: String = service.library.connection().unwrap().query_row("SELECT retained_catalog_json FROM external_runtime_registrations WHERE port_id=?1", [id], |row| row.get(0)).unwrap();
            let envelope: serde_json::Value = serde_json::from_str(&bytes).unwrap();
            assert_eq!(envelope["format"], 5);
            assert_eq!(envelope["external_trust"], "user-selected");
            assert!(retained.1.port(id).is_ok());
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            #[allow(dead_code)]
            struct PriorEnvelope {
                format: u32,
                original_format: Option<u32>,
                preparation_mode: Option<serde_json::Value>,
                port_id: String,
                catalog_json: Option<String>,
                definition: Option<serde_json::Value>,
                admission: Option<serde_json::Value>,
            }
            assert!(
                serde_json::from_str::<PriorEnvelope>(&bytes).is_err(),
                "prior strict readers must refuse new execution semantics"
            );
            assert_eq!(retained.0.id, record.id);
            let library_root = service.library.root().to_path_buf();
            drop(service);
            // The current embedded catalog does not contain these synthetic
            // identities. Restart must use the exact retained definition.
            let service = PortcoveService::new(Library::open(library_root).unwrap()).unwrap();
            let status = service.status(id).unwrap();
            assert!(status.readiness.unwrap().launchable);
            assert!(
                status
                    .port_actions
                    .iter()
                    .any(|action| action.action == crate::PortAction::Update
                        && action.availability == crate::PortActionAvailability::NotOffered)
            );
            assert!(service.rollback(id).is_err());
            let result = service
                .supervise_launch(id, None, &[], LaunchStdio::Null, |_| {})
                .unwrap();
            assert!(result.successful);
            let connection = service.library.connection().unwrap();
            let owner: String = connection
                .query_row(
                    "SELECT owner_kind FROM launch_sessions WHERE id=?1",
                    [&result.session_id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(owner, "external");
            let removal = service.preview_external_removal(id).unwrap();
            let authorization = service
                .authorize_external_removal(id, &removal.preview_sha256)
                .unwrap();
            service
                .remove_external_runtime(id, &authorization.token)
                .unwrap();
            assert!(executable.is_file());
            assert_eq!(
                fs::read(working.join("player-save.dat")).unwrap(),
                b"player save"
            );
            assert!(
                service
                    .library
                    .external_runtime_with_port(id)
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn user_selected_review_refuses_changed_details_and_managed_or_script_paths() {
        let (_temporary, service, executable, working) = fixture("selected-negative");
        let preview = service
            .preview_user_selected_runtime("selected-negative", &executable, &working, &[])
            .unwrap();
        assert!(
            service
                .authorize_user_selected_runtime(
                    "selected-negative",
                    &executable,
                    &working,
                    &["different".into()],
                    &preview.preview_sha256
                )
                .is_err()
        );
        assert!(
            service
                .preview_external_runtime("selected-negative", &working)
                .is_err()
        );
        assert!(
            service
                .preview_user_selected_runtime(
                    "selected-negative",
                    &executable,
                    service.library.root(),
                    &[]
                )
                .is_err()
        );
        let script = working.join("game.cmd");
        fs::write(&script, b"@echo unsafe\n").unwrap();
        assert!(
            service
                .preview_user_selected_runtime("selected-negative", &script, &working, &[])
                .is_err()
        );
        assert!(
            service
                .preview_user_selected_runtime(
                    "selected-negative",
                    &executable,
                    &working,
                    &["nul\0argument".into()]
                )
                .is_err()
        );
        assert!(
            service
                .preview_user_selected_runtime(
                    "selected-negative",
                    Path::new("relative.exe"),
                    &working,
                    &[]
                )
                .is_err()
        );
        let record = register(&service, "selected-negative", &executable, &working);
        let removal = service
            .preview_external_removal("selected-negative")
            .unwrap();
        fs::remove_dir_all(&working).unwrap();
        let authorization = service
            .authorize_external_removal("selected-negative", &removal.preview_sha256)
            .unwrap();
        assert_eq!(
            service
                .remove_external_runtime("selected-negative", &authorization.token)
                .unwrap()
                .id,
            record.id
        );
    }

    #[test]
    fn user_selected_launch_rechecks_native_paths_immediately_before_spawn() {
        struct ReplaceBeforeSpawn(PathBuf);
        impl crate::operation::LifecycleFaultInjector for ReplaceBeforeSpawn {
            fn check(&self, point: crate::operation::LifecycleFaultPoint) -> Result<()> {
                if point == crate::operation::LifecycleFaultPoint::LaunchReadyToSpawn {
                    fs::write(&self.0, b"not a native executable")?;
                }
                Ok(())
            }
        }
        let (_temporary, mut service, executable, working) = fixture("selected-spawn-check");
        register(&service, "selected-spawn-check", &executable, &working);
        service.faults = Arc::new(ReplaceBeforeSpawn(executable));
        let error = service
            .supervise_launch("selected-spawn-check", None, &[], LaunchStdio::Null, |_| {})
            .unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::Verification);
        assert!(error.message.contains("native game executable"));
        let child_pid: Option<u32> = service
            .library
            .connection()
            .unwrap()
            .query_row(
                "SELECT child_pid FROM launch_sessions WHERE port_id=?1",
                ["selected-spawn-check"],
                |row| row.get(0),
            )
            .unwrap();
        assert!(child_pid.is_none());
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
    }

    fn claim_output(library: &Library, path: &Path) -> Result<()> {
        library.register_output_root(&crate::library::OutputRootRecord {
            path: path.to_path_buf(),
            port_id: "another-managed-port".into(),
            marker_id: Uuid::new_v4().to_string(),
            volume_identity: "synthetic-volume".into(),
        })
    }

    #[test]
    fn user_selected_refuses_known_external_managed_outputs_and_retained_versions() {
        for version_only in [false, true] {
            let (_temporary, service, executable, working) = fixture("selected-managed-overlap");
            // An unrelated unavailable recorded root is metadata, not a reason
            // to require that drive or inspect any foreign installation.
            claim_output(
                &service.library,
                &working.with_file_name("unavailable-unrelated-output"),
            )
            .unwrap();
            register(&service, "selected-managed-overlap", &executable, &working);
            if version_only {
                service
                    .library
                    .register_install(
                        &crate::InstallRecord {
                            id: Uuid::new_v4().to_string(),
                            port_id: "another-managed-port".into(),
                            version: "historical-v1".into(),
                            path: working.clone(),
                            channel: ReleaseChannel::Stable,
                            installed_at: Library::now(),
                            verified: false,
                            staged: true,
                            artifact: crate::ArtifactIdentity::default(),
                            runtime: None,
                            manifest_sha256: String::new(),
                            selected_executable: PathBuf::from("game.exe"),
                        },
                        false,
                    )
                    .unwrap();
            } else {
                claim_output(&service.library, &working).unwrap();
            }
            assert!(
                service
                    .preview_user_selected_runtime(
                        "selected-managed-overlap",
                        &executable,
                        &working,
                        &[]
                    )
                    .unwrap_err()
                    .message
                    .contains("managed installation or claimed output")
            );
            assert!(
                !service
                    .status("selected-managed-overlap")
                    .unwrap()
                    .readiness
                    .unwrap()
                    .launchable
            );
            assert!(
                service
                    .supervise_launch(
                        "selected-managed-overlap",
                        None,
                        &[],
                        LaunchStdio::Null,
                        |_| {}
                    )
                    .unwrap_err()
                    .message
                    .contains("managed installation or claimed output")
            );
            assert_eq!(
                fs::read(working.join("player-save.dat")).unwrap(),
                b"player save"
            );
        }
    }

    #[test]
    fn user_selected_refuses_a_managed_output_claim_appearing_at_spawn() {
        struct ClaimBeforeSpawn {
            library: Library,
            path: PathBuf,
        }
        impl crate::operation::LifecycleFaultInjector for ClaimBeforeSpawn {
            fn check(&self, point: crate::operation::LifecycleFaultPoint) -> Result<()> {
                if point == crate::operation::LifecycleFaultPoint::LaunchReadyToSpawn {
                    claim_output(&self.library, &self.path)?;
                }
                Ok(())
            }
        }
        let (_temporary, mut service, executable, working) = fixture("selected-managed-spawn");
        register(&service, "selected-managed-spawn", &executable, &working);
        service.faults = Arc::new(ClaimBeforeSpawn {
            library: service.library.clone(),
            path: working.clone(),
        });
        assert!(
            service
                .supervise_launch(
                    "selected-managed-spawn",
                    None,
                    &[],
                    LaunchStdio::Null,
                    |_| {}
                )
                .unwrap_err()
                .message
                .contains("managed installation or claimed output")
        );
        let child_pid: Option<u32> = service
            .library
            .connection()
            .unwrap()
            .query_row(
                "SELECT child_pid FROM launch_sessions WHERE port_id=?1",
                ["selected-managed-spawn"],
                |row| row.get(0),
            )
            .unwrap();
        assert!(child_pid.is_none());
        assert_eq!(
            fs::read(working.join("player-save.dat")).unwrap(),
            b"player save"
        );
    }

    #[test]
    fn user_selected_catalog_rejects_authenticity_and_ownership_ambiguity() {
        let (_temporary, service, _, _) = fixture("selected-contract");
        let original = serde_json::to_value(service.catalog.authoritative_document()).unwrap();
        let platform = serde_json::to_value(Platform::current().unwrap())
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned();
        for (key, value) in [
            ("archive_sha256", json!("a".repeat(64))),
            ("trust", json!("unknown-trust")),
            ("library_user_data", json!(true)),
            ("source_directory_environment", json!(true)),
            ("executable", json!("game.exe")),
        ] {
            let mut changed = original.clone();
            changed["ports"][0]["release"]["user_prepared"][&platform][key] = value;
            assert!(Catalog::from_json(&changed.to_string()).is_err(), "{key}");
        }
        let mut changed = original;
        changed["ports"][0]["launch_environment"] = json!({"SECRET":"value"});
        assert!(Catalog::from_json(&changed.to_string()).is_err());
    }

    #[test]
    fn dune_ii_opendune_prepared_player_route_2674() {
        assert_listing_only_player_route("dune-ii-opendune", Some(false));
    }

    #[test]
    fn might_and_magic_vii_openenroth_prepared_player_route_2885() {
        assert_listing_only_player_route("might-and-magic-vii-openenroth", Some(false));
    }

    #[test]
    fn gsrecomp_collection_player_route_1619() {
        assert_bound_listing_player_route("gsrecomp", "GoldenSunLauncher.exe", &[]);
    }

    #[test]
    fn medievil_recomp_upstream_player_route_1844() {
        assert_bound_listing_player_route("blacklabelhq-medievilrecomp", "medievil.exe", &[]);
    }

    #[test]
    fn jazz_jackrabbit_2_jazz2_resurrection_prepared_player_route_2682() {
        assert_listing_only_player_route("jazz-jackrabbit-2-jazz2-resurrection", Some(false));
    }

    #[test]
    fn transport_tycoon_deluxe_openttd_upstream_prepared_player_route_2716() {
        assert_listing_only_player_route("transport-tycoon-deluxe-openttd-upstream", Some(false));
    }

    #[test]
    fn half_life_xash3d_fwgs_prepared_player_route_2678() {
        assert_listing_only_player_route("half-life-xash3d-fwgs", Some(false));
    }

    #[test]
    fn freespace_2_freespace_open_prepared_player_route_2677() {
        assert_listing_only_player_route("freespace-2-freespace-open", Some(false));
    }

    #[test]
    fn pharaoh_akhenaten_prepared_player_route_2891() {
        assert_listing_only_player_route("pharaoh-akhenaten", Some(false));
    }

    #[test]
    fn midtown_madness_sneak_preview_beta_build_1560_open1560_prepared_player_route_2884() {
        assert_listing_only_player_route(
            "midtown-madness-sneak-preview-beta-build-1560-open1560",
            Some(false),
        );
    }

    #[test]
    fn need_for_speed_iii_hot_pursuit_nfs_recompiled_prepared_player_route_2888() {
        assert_listing_only_player_route(
            "need-for-speed-iii-hot-pursuit-nfs-recompiled",
            Some(false),
        );
    }

    #[test]
    fn smbx_13_thextech_prepared_player_route_2731() {
        assert_listing_only_player_route("smbx-13-thextech", Some(false));
    }

    #[test]
    fn ambermoon_permitted_copy_keeps_fresh_acquisition_held_2625() {
        assert_listing_only_player_route("ambermoon-ambermoon-net", Some(true));
    }
    #[test]
    fn cave_story_nxengine_evo_prepared_player_route_2647() {
        assert_listing_only_player_route("cave-story-nxengine-evo", Some(true));
    }

    #[test]
    fn chasm_the_rift_panzerchasm_prepared_player_route_2878() {
        assert_listing_only_player_route("chasm-the-rift-panzerchasm", Some(false));
    }

    #[test]
    fn urban_chaos_openchaos_prepared_player_route_2906() {
        assert_listing_only_player_route("urban-chaos-openchaos", Some(false));
    }

    #[test]
    fn tomb_raider_openlara_prepared_player_route_2904() {
        assert_listing_only_player_route("tomb-raider-openlara", Some(false));
    }
    #[test]
    fn need_for_speed_ii_special_edition_nfs_recompiled_prepared_player_route_2887() {
        assert_listing_only_player_route(
            "need-for-speed-ii-special-edition-nfs-recompiled",
            Some(false),
        );
    }

    #[test]
    fn the_operative_no_one_lives_forever_goty_nolf1_modern_nolfsrc_prepared_player_route_2902() {
        assert_listing_only_player_route(
            "the-operative-no-one-lives-forever-goty-nolf1-modern-nolfsrc",
            Some(false),
        );
    }

    #[test]
    fn need_for_speed_ii_special_edition_nfsiise_prepared_player_route_2886() {
        assert_listing_only_player_route("need-for-speed-ii-special-edition-nfsiise", Some(false));
    }

    #[test]
    fn syndicate_wars_syndicate_wars_fan_expansion_prepared_player_route_2715() {
        assert_listing_only_player_route(
            "syndicate-wars-syndicate-wars-fan-expansion",
            Some(false),
        );
    }

    #[test]
    fn heart_of_darkness_hode_prepared_player_route_2882() {
        assert_listing_only_player_route("heart-of-darkness-hode", Some(false));
    }

    #[test]
    fn master_of_orion_1oom_vanilla_branch_prepared_player_route_2883() {
        assert_listing_only_player_route("master-of-orion-1oom-vanilla-branch", Some(false));
    }

    #[test]
    fn elite_force_holomatch_lilium_voyager_prepared_player_route_1918() {
        assert_listing_only_player_route("elite-force-holomatch-lilium-voyager", Some(false));
    }

    #[test]
    fn wolfenstein_enemy_territory_et_legacy_prepared_player_route_2721() {
        assert_listing_only_player_route("wolfenstein-enemy-territory-et-legacy", Some(false));
    }

    #[test]
    fn zuma_deluxe_zuma_portable_circleshootapp_prepared_player_route_2912() {
        assert_listing_only_player_route("zuma-deluxe-zuma-portable-circleshootapp", Some(false));
    }

    #[test]
    fn cut_the_rope_dx_prepared_player_route_1128() {
        assert_listing_only_player_route("cut-the-rope-dx", Some(false));
    }

    #[test]
    fn metal_gear_solid_integral_reintegral_prepared_player_route_2106() {
        assert_listing_only_player_route("metal-gear-solid-integral-reintegral", Some(false));
    }

    #[test]
    fn sonic_unleashed_recompiled_prepared_player_route_126() {
        assert_listing_only_player_route("sonic-unleashed-recompiled", Some(false));
    }

    #[test]
    fn dead_rising_2_case_zero_recomp_prepared_player_route_1121() {
        assert_listing_only_player_route("dead-rising-2-case-zero-recomp", Some(true));
    }

    #[test]
    fn mega_man_x4_recompiled_prepared_player_route_144() {
        assert_listing_only_player_route("mega-man-x4-recompiled", Some(false));
    }

    #[test]
    fn viva_pinata_trouble_in_paradise_retip_prepared_player_route_158() {
        assert_listing_only_player_route("viva-pinata-trouble-in-paradise-retip", Some(false));
    }

    #[test]
    fn odrannnn_metroidprimeport_prepared_player_route_1846() {
        assert_listing_only_player_route("odrannnn-metroidprimeport", Some(true));
    }

    #[test]
    fn naughty_bear_gold_edition_restuff_prepared_player_route_160() {
        assert_listing_only_player_route("naughty-bear-gold-edition-restuff", Some(false));
    }

    #[test]
    fn lollipop_chainsaw_re_cherry_prepared_player_route_162() {
        assert_listing_only_player_route("lollipop-chainsaw-re-cherry", Some(true));
    }

    #[test]
    fn kileak_the_dna_imperative_ktdir_prepared_player_route_324() {
        assert_listing_only_player_route("kileak-the-dna-imperative-ktdir", Some(false));
    }

    #[test]
    fn sexy_parodius_sexyparorecomp_prepared_player_route_325() {
        assert_listing_only_player_route("sexy-parodius-sexyparorecomp", Some(false));
    }

    #[test]
    fn dahsidiabdallah_conkerbfdreloaded_frontend_license_player_route_1806() {
        assert_listing_only_player_route("dahsidiabdallah-conkerbfdreloaded", Some(false));
    }

    #[test]
    fn cbfd_recompiled_sciaschi_frontend_license_player_route_1216() {
        assert_listing_only_player_route("cbfd-recompiled-sciaschi", Some(true));
    }

    #[test]
    fn final_fantasy_tactics_finfantacrecomp_prepared_player_route_327() {
        assert_listing_only_player_route("final-fantasy-tactics-finfantacrecomp", Some(true));
    }

    #[test]
    fn einhander_einhander_recompiled_prepared_player_route_350() {
        assert_listing_only_player_route("einhander-einhander-recompiled", Some(false));
    }

    #[test]
    fn syphon_filter_sf_pc_port_prepared_player_route_344() {
        assert_listing_only_player_route("syphon-filter-sf-pc-port", Some(false));
    }

    #[test]
    fn silent_hill_silent_hill_decomp_pc_branch_prepared_player_route_351() {
        assert_listing_only_player_route("silent-hill-silent-hill-decomp-pc-branch", Some(true));
    }

    #[test]
    fn tenchu_stealth_assassins_tenchu_sa_recomp_prepared_player_route_353() {
        assert_listing_only_player_route("tenchu-stealth-assassins-tenchu-sa-recomp", Some(false));
    }

    #[test]
    fn exit_rexglue_exit_exit1_prepared_player_route_362() {
        assert_listing_only_player_route("exit-rexglue-exit-exit1", Some(false));
    }

    #[test]
    fn exit_2_rexglue_exit_exit2_prepared_player_route_363() {
        assert_listing_only_player_route("exit-2-rexglue-exit-exit2", Some(false));
    }

    #[test]
    fn fable_ii_recomp_prepared_player_route_1124() {
        assert_listing_only_player_route("fable-ii-recomp", Some(false));
    }

    #[test]
    fn eternal_sonata_reprise_prepared_player_route_1126() {
        assert_listing_only_player_route("eternal-sonata-reprise", Some(false));
    }

    #[test]
    fn dead_rising_2_case_west_recomp_prepared_player_route_1122() {
        assert_listing_only_player_route("dead-rising-2-case-west-recomp", Some(true));
    }

    #[test]
    fn condemned_2_bloodshot_condemned2recomp_prepared_player_route_361() {
        assert_listing_only_player_route("condemned-2-bloodshot-condemned2recomp", Some(true));
    }

    #[test]
    fn guitar_hero_warriors_of_rock_re_wor_prepared_player_route_359() {
        assert_listing_only_player_route("guitar-hero-warriors-of-rock-re-wor", Some(false));
    }

    #[test]
    fn project_gotham_racing_4_pgr4_recomp_prepared_player_route_360() {
        assert_listing_only_player_route("project-gotham-racing-4-pgr4-recomp", Some(false));
    }

    #[test]
    fn silent_hill_downpour_downpourrecomp_prepared_player_route_358() {
        assert_listing_only_player_route("silent-hill-downpour-downpourrecomp", Some(true));
    }

    #[test]
    fn tony_hawks_project_8_recomp_prepared_player_route_1125() {
        assert_listing_only_player_route("tony-hawks-project-8-recomp", Some(false));
    }

    #[test]
    fn sonic_free_riders_recompiled_prepared_player_route_1450() {
        assert_listing_only_player_route("sonic-free-riders-recompiled", Some(true));
    }

    #[test]
    fn x_men_destiny_xmd_recompiled_prepared_player_route_365() {
        assert_listing_only_player_route("x-men-destiny-xmd-recompiled", Some(false));
    }

    #[test]
    fn sega_superstars_tennis_rematch_prepared_player_route_378() {
        assert_listing_only_player_route("sega-superstars-tennis-rematch", Some(false));
    }

    #[test]
    fn street_fighter_ex_plus_alpha_recomp_prepared_player_route_1116() {
        assert_listing_only_player_route("street-fighter-ex-plus-alpha-recomp", Some(false));
    }

    #[test]
    fn street_fighter_ex2_plus_recompiled_prepared_player_route_1117() {
        assert_listing_only_player_route("street-fighter-ex2-plus-recompiled", Some(false));
    }

    #[test]
    fn strider_2_recompiled_prepared_player_route_1118() {
        assert_listing_only_player_route("strider-2-recompiled", Some(false));
    }

    #[test]
    fn wwf_smackdown_2_know_your_role_recomp_prepared_player_route_1396() {
        assert_listing_only_player_route("wwf-smackdown-2-know-your-role-recomp", Some(false));
    }

    #[test]
    fn space_channel_5_native_prepared_player_route_1540() {
        assert_listing_only_player_route("space-channel-5-native", Some(false));
    }

    #[test]
    fn kirbys_return_to_dream_land_kirby_wii_recomp_prepared_player_route_1131() {
        assert_listing_only_player_route(
            "kirbys-return-to-dream-land-kirby-wii-recomp",
            Some(false),
        );
    }

    #[test]
    fn unchiga_yu_gi_oh_forbidden_memories_recompiled_prepared_player_route_1910() {
        assert_listing_only_player_route(
            "unchiga-yu-gi-oh-forbidden-memories-recompiled",
            Some(true),
        );
    }

    #[test]
    fn final_fantasy_tactics_advance_fftarecomp_prepared_player_route_2575() {
        assert_listing_only_player_route("final-fantasy-tactics-advance-fftarecomp", Some(false));
    }

    #[test]
    fn kingdom_hearts_chain_of_memories_gba_rekhcom_prepared_player_route_2586() {
        assert_listing_only_player_route(
            "kingdom-hearts-chain-of-memories-gba-rekhcom",
            Some(true),
        );
    }

    #[test]
    fn monster_hunter_portable_3rd_hd_yakumo_prepared_player_route_1120() {
        // The managed Windows route keeps the independent prepared-copy route.
        let id = "monster-hunter-portable-3rd-hd-yakumo";
        let (temporary, mut service, executable, working) = fixture(id);
        service.catalog = Catalog::embedded().unwrap();
        let port = service.catalog.port(id).unwrap();
        assert_eq!(port.adapter, crate::AdapterKind::NativePortable);
        assert!(port.windows_tracked_handoff);
        let listing = service.catalog.listing(id).unwrap();
        assert!(listing.manual_setup.is_some());
        assert!(listing.download_block_reason.is_none());
        assert!(
            service
                .current_user_selected_definition(id)
                .unwrap()
                .is_none()
        );
        assert_selected_listing_lifecycle(temporary, service, executable, working, id);
    }

    #[test]
    fn mario_party_4_party_board_prepared_player_route_1130() {
        assert_listing_only_player_route("mario-party-4-party-board", Some(false));
    }

    #[test]
    fn pokemon_platinum_pokeplatinum_pc_port_lead_prepared_player_route_373() {
        assert_listing_only_player_route("pokemon-platinum-pokeplatinum-pc-port-lead", Some(true));
    }

    #[test]
    fn ace_combat_5_static_recompilation_prepared_player_route_1119() {
        assert_listing_only_player_route("ace-combat-5-static-recompilation", Some(false));
    }

    #[test]
    fn ace_combat_x_skies_of_deception_ace_combat_x_recompilation_prepared_player_route_355() {
        assert_listing_only_player_route(
            "ace-combat-x-skies-of-deception-ace-combat-x-recompilation",
            Some(false),
        );
    }

    #[test]
    fn star_wars_episode_iii_revenge_of_the_sith_prepared_player_route_1310() {
        assert_listing_only_player_route("star-wars-episode-iii-revenge-of-the-sith", Some(false));
    }

    #[test]
    fn the_simpsons_game_thesimpsonsgamerecomp_prepared_player_route_379() {
        assert_listing_only_player_route("the-simpsons-game-thesimpsonsgamerecomp", Some(false));
    }

    #[test]
    fn abilliontokens_sims1_recomp_prepared_player_route_2733() {
        assert_listing_only_player_route("abilliontokens-sims1-recomp", Some(false));
    }

    #[test]
    fn abilliontokens_sims2_recomp_prepared_player_route_2752() {
        assert_listing_only_player_route("abilliontokens-sims2-recomp", Some(false));
    }

    #[test]
    fn abilliontokens_urbz_recomp_prepared_player_route_2813() {
        assert_listing_only_player_route("abilliontokens-urbz-recomp", Some(false));
    }

    #[test]
    fn bitsandbreakpoints_d_psx_pc_recomp_prepared_player_route_2741() {
        assert_listing_only_player_route("bitsandbreakpoints-d-psx-pc-recomp", Some(false));
    }

    #[test]
    fn bluddy_rails_prepared_player_route_2787() {
        assert_listing_only_player_route("bluddy-rails", Some(false));
    }

    #[test]
    fn legend_of_legaia_legend_of_legaia_recomp_prepared_player_route_352() {
        assert_listing_only_player_route("legend-of-legaia-legend-of-legaia-recomp", Some(false));
    }

    #[test]
    fn x_men_mutant_academy_2_xmen_mutant_academy_2_pc_prepared_player_route_356() {
        assert_listing_only_player_route(
            "x-men-mutant-academy-2-xmen-mutant-academy-2-pc",
            Some(true),
        );
    }

    #[test]
    fn burnout_3_takedown_ps2_burnout3_pc_prepared_player_route_2638() {
        assert_listing_only_player_route("burnout-3-takedown-ps2-burnout3-pc", Some(false));
    }

    #[test]
    fn burnout_3_takedawn_xbox_prepared_player_route_2105() {
        assert_listing_only_player_route("burnout-3-takedawn-xbox", Some(false));
    }

    #[test]
    fn burnout_xbox_burnout_recompilation_prepared_player_route_2637() {
        assert_listing_only_player_route("burnout-xbox-burnout-recompilation", Some(false));
    }

    #[test]
    fn dead_or_alive_3_doa3_recomp_prepared_player_route_2560() {
        assert_listing_only_player_route("dead-or-alive-3-doa3-recomp", Some(false));
    }

    #[test]
    fn goliathret_edgeoftimerecomp_prepared_player_route_1818() {
        assert_listing_only_player_route("goliathret-edgeoftimerecomp", Some(false));
    }

    #[test]
    fn dragon_ball_z_burst_limit_dbz_burst_limit_recompiled_prepared_player_route_2664() {
        assert_listing_only_player_route(
            "dragon-ball-z-burst-limit-dbz-burst-limit-recompiled",
            Some(false),
        );
    }

    #[test]
    fn dudux42_freedomunbound_prepared_player_route_2808() {
        assert_listing_only_player_route("dudux42-freedomunbound", Some(false));
    }

    #[test]
    fn erreib_pure_recomp_prepared_player_route_2749() {
        assert_listing_only_player_route("erreib-pure-recomp", Some(false));
    }

    #[test]
    fn eternal_darkness_sanity_s_requiem_eternal_darkness_recomp_prepared_player_route_2570() {
        assert_listing_only_player_route(
            "eternal-darkness-sanity-s-requiem-eternal-darkness-recomp",
            Some(true),
        );
    }

    #[test]
    fn geometry_wars_retro_evolved_2_geometry_wars_2_recompiled_prepared_player_route_2577() {
        assert_listing_only_player_route(
            "geometry-wars-retro-evolved-2-geometry-wars-2-recompiled",
            Some(false),
        );
    }

    #[test]
    fn hard_corps_uprising_hard_corps_uprising_recompiled_prepared_player_route_2581() {
        assert_listing_only_player_route(
            "hard-corps-uprising-hard-corps-uprising-recompiled",
            Some(false),
        );
    }

    #[test]
    fn jedeyesniv_art_pacman_ce_pc_recomp_prepared_player_route_2727() {
        assert_listing_only_player_route("jedeyesniv-art-pacman-ce-pc-recomp", Some(false));
    }

    #[test]
    fn iron_jay_banjo_tooie_xbla_recomp_prepared_player_route_2860() {
        assert_listing_only_player_route("iron-jay-banjo-tooie-xbla-recomp", Some(false));
    }

    #[test]
    fn fataldecomp_roller_prepared_player_route_2792() {
        assert_listing_only_player_route("fataldecomp-roller", Some(false));
    }

    #[test]
    fn bountyhunterkanden_secondhunt_prepared_player_route_2845() {
        assert_listing_only_player_route("bountyhunterkanden-secondhunt", Some(false));
    }

    #[test]
    fn citrongames_dora64_3_prepared_player_route_2724() {
        assert_listing_only_player_route("citrongames-dora64-3", Some(false));
    }

    #[test]
    fn clergyman0013_arizona_vamp_recomp_prepared_player_route_2740() {
        assert_listing_only_player_route("clergyman0013-arizona-vamp-recomp", Some(false));
    }

    #[test]
    fn crackdown_crackdown_recompiled_prepared_player_route_2559() {
        assert_listing_only_player_route("crackdown-crackdown-recompiled", Some(false));
    }

    #[test]
    fn dannyowelch_deception_recomp_prepared_player_route_2735() {
        assert_listing_only_player_route("dannyowelch-deception-recomp", Some(false));
    }

    #[test]
    fn daytona_usa_sega_model_2_arcade_daytona_usa_static_recompilation_prepared_player_route_2651()
    {
        assert_listing_only_player_route(
            "daytona-usa-sega-model-2-arcade-daytona-usa-static-recompilation",
            Some(false),
        );
    }

    #[test]
    fn def_jam_fight_for_ny_defjamffny_recomp_prepared_player_route_2562() {
        assert_listing_only_player_route("def-jam-fight-for-ny-defjamffny-recomp", Some(false));
    }

    #[test]
    fn crazyriddler_finesthourremastered_prepared_player_route_2785() {
        assert_listing_only_player_route("crazyriddler-finesthourremastered", Some(true));
    }

    #[test]
    fn nsmbu_recomp_irishbruse_prepared_player_route_1712() {
        assert_listing_only_player_route("nsmbu-recomp-irishbruse", Some(false));
    }

    #[test]
    fn heromachine_breakdown_recompilation_prepared_player_route_1805() {
        assert_listing_only_player_route("heromachine-breakdown-recompilation", Some(false));
    }

    #[test]
    fn elmasas_lcs_recomp_prepared_player_route_1836() {
        assert_listing_only_player_route("elmasas-lcs-recomp", Some(true));
    }

    #[test]
    fn kirby1237_parappatherapperrecomp_prepared_player_route_1864() {
        assert_listing_only_player_route("kirby1237-parappatherapperrecomp", Some(false));
    }

    #[test]
    fn nevercookfirst_dimensionsrecomp_prepared_player_route_1817() {
        assert_listing_only_player_route("nevercookfirst-dimensionsrecomp", Some(true));
    }

    #[test]
    fn goodshepherd23_hellnight_recompiled_prepared_player_route_1825() {
        assert_listing_only_player_route("goodshepherd23-hellnight-recompiled", Some(false));
    }

    #[test]
    fn njh_1001_wipeout2k97xl_prepared_player_route_1908() {
        assert_bound_listing_player_route("njh-1001-wipeout2k97xl", "Wipeout2K97XL.exe", &[]);
    }

    #[test]
    fn elprogramadorloco_arch_jim2_recomp_prepared_player_route_1819() {
        assert_listing_only_player_route("elprogramadorloco-arch-jim2-recomp", Some(false));
    }

    #[test]
    fn kumapauz_project_reignition_prepared_player_route_1870() {
        assert_listing_only_player_route("kumapauz-project-reignition", Some(false));
    }
    #[test]
    fn junior_jones_adventure_island_ii_nes_static_recomp_prepared_player_route_1792() {
        assert_listing_only_player_route(
            "junior-jones-adventure-island-ii-nes-static-recomp",
            Some(false),
        );
    }

    #[test]
    fn gabrielnnk_bigodao_prepared_player_route_1799() {
        assert_listing_only_player_route("gabrielnnk-bigodao", Some(false));
    }

    #[test]
    fn jhdev2006_super_mario_world_remastered_public_prepared_player_route_1891() {
        assert_listing_only_player_route(
            "jhdev2006-super-mario-world-remastered-public",
            Some(true),
        );
    }

    #[test]
    fn def_jam_vendetta_playstation_2_def_jam_vendetta_recompiled_prepared_player_route_2561() {
        assert_listing_only_player_route(
            "def-jam-vendetta-playstation-2-def-jam-vendetta-recompiled",
            Some(false),
        );
    }

    #[test]
    fn gran_turismo_4_playstation_2_gt4recomp_prepared_player_route_2579() {
        assert_listing_only_player_route("gran-turismo-4-playstation-2-gt4recomp", Some(false));
    }

    #[test]
    fn hogs_of_war_frontschweine_playstation_german_pal_frontschweine_recompiled_prepared_player_route_2680()
     {
        assert_listing_only_player_route(
            "hogs-of-war-frontschweine-playstation-german-pal-frontschweine-recompiled",
            Some(false),
        );
    }

    #[test]
    fn goodshepherd23_galerians_recompiled_prepared_player_route_2734() {
        assert_listing_only_player_route("goodshepherd23-galerians-recompiled", Some(false));
    }

    #[test]
    fn goodshepherd23_jetmoto2_recomp_prepared_player_route_2825() {
        assert_listing_only_player_route("goodshepherd23-jetmoto2-recomp", Some(false));
    }

    #[test]
    fn djultra64_clayfighter64_prepared_player_route_2830() {
        assert_listing_only_player_route("djultra64-clayfighter64", Some(true));
    }
}
