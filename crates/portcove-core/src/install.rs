use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use crate::{
    AdapterKind, ArtifactIdentity, BundledRuntime, InstallRecord, Library, OperationCoordinator,
    OperationEvent, Platform, PortDefinition, PortcoveError, PsxManagedPreparation, ReleaseAsset,
    ResolvedRelease, Result, RuntimeIdentity, RuntimeOrigin,
    adapter::{hash_file, walk_files},
    archive::{
        extract_archive_with_checkpoint, extract_tar_xz_with_checkpoint, validate_download_size,
    },
    operation::{
        LifecycleFaultInjector, LifecycleFaultPoint, LifecycleOperation, LifecycleOperationKind,
        LifecyclePhase, NoLifecycleFaults, OperationStore,
    },
};

const LINUX_PACKAGED_LIBRARY_DIRECTORY: &str = "linux-libraries";
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

mod partial_download;
/// The library's partial-download store for install, update and catalog assets.
const PARTIAL_DOWNLOADS_DIR: &str = "partial-v1";

impl crate::Library {
    /// Kept partial-download bytes of these entries, for telling an
    /// unattended run that keeps moving from one that keeps ending at the
    /// same point. Entries of other plans are left out.
    pub(crate) fn kept_downloads_of(
        &self,
        keys: &[String],
    ) -> crate::temporary_failure::KeptDownloads {
        let mut kept =
            partial_download::kept_downloads(&self.downloads_dir().join(PARTIAL_DOWNLOADS_DIR));
        kept.retain(|key, _| keys.contains(key));
        kept
    }
}

/// The partial-download entries an install plan's downloads use.
pub(crate) fn plan_download_keys(plan: &crate::InstallPlan) -> Vec<String> {
    std::iter::once(&plan.release.asset)
        .chain(plan.bundled_runtime.iter().map(|runtime| &runtime.asset))
        .chain(&plan.auxiliary_downloads)
        .filter_map(partial_download::PartialDownloads::entry_key)
        .collect()
}
mod transfer;

#[derive(Debug, Clone)]
pub struct InstallRequest {
    pub port_id: String,
    pub release: ResolvedRelease,
    pub output_root: PathBuf,
    pub activate: bool,
    pub managed: Option<PsxManagedPreparation>,
    pub qualification: InstallQualification,
}

/// Cache eligibility belongs to the exact qualified platform, not the grant alone.
struct AssetAcquisition<'a> {
    scope: &'a crate::DefinitionAcquisitionScope,
    curated: bool,
    /// The accepted curated record when `curated`; its preserved locations are
    /// tried only after the upstream is classified unavailable (#1306).
    record: Option<crate::curated_acquisition::CuratedAcquisitionRecord>,
}

fn curated_record(
    scope: &crate::DefinitionAcquisitionScope,
    catalog: &crate::Catalog,
    request: &InstallRequest,
) -> Result<Option<crate::curated_acquisition::CuratedAcquisitionRecord>> {
    if scope.curated_checks != Some(1) {
        return Ok(None);
    }
    Ok(catalog
        .port(&request.port_id)?
        .release
        .curated
        .get(&request.qualification.platform)
        .cloned())
}

/// Inputs for one asset's acquisition and extraction within the owned operation.
struct AssetPreparation<'a> {
    asset: &'a ReleaseAsset,
    download: DownloadTarget<'a>,
    payload_root: &'a Path,
    acquisition: Option<AssetAcquisition<'a>>,
    acquired: Option<&'a Path>,
    requires_tar_xz: bool,
    reviewed_package_format: Option<crate::PackageFormat>,
    tar_xz_allow_file_links: bool,
    unwrap_inner_archive: bool,
}

#[derive(Clone, Copy)]
struct DownloadTarget<'a> {
    path: &'a Path,
    install_owner: Option<(&'a str, &'a str)>,
}

impl<'a> DownloadTarget<'a> {
    fn private(path: &'a Path) -> Self {
        Self {
            path,
            install_owner: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InstallQualification {
    strict_staged_source: bool,
    restore_receipt_metadata: bool,
    source_preparation: Option<(
        crate::Catalog,
        crate::preparation::source::SourcePreparation,
    )>,
    runtime_data_policy: Option<crate::RuntimeDataPolicy>,
    managed_shared_preferences: Option<crate::PreparedSharedPreferencesContract>,
    shared_preferences: Option<crate::managed_shared_preferences::Acceptance>,
    native_build_recipe: Option<crate::CartridgeBuildRecipe>,
    acquisition: Option<crate::ScopedResolvedRelease>,
    /// Carried forward from an existing manifest when it is rewritten or derived,
    /// so a rewrite never adds facts the original did not record.
    retained_acquisition: Option<crate::release::RecordedAcquisition>,
    shipped_settings_defaults: BTreeMap<String, crate::game_settings::ShippedDefault>,
    shipped_settings_capture_gaps: BTreeMap<String, crate::game_settings::ShippedDefaultGap>,
    retained_package_variant: Option<crate::ManagedPackageVariant>,
    retained_explicit_tag_commit: Option<String>,
    retained_github_artifact_identity:
        Option<crate::definition_acquisition::GithubArtifactIdentity>,
    retained_contract: Option<crate::installed_contract::InstalledContract>,
    platform: Platform,
    requires_tar_xz: bool,
    reviewed_package_format: Option<crate::PackageFormat>,
    native_mac_bundle_tar_xz: bool,
    executable_hints: Vec<String>,
    /// The setup program a managed preparation route runs on this host. A new
    /// package must contain it before publication (#8602).
    setup_executable_hints: Vec<String>,
    runtime_subdirectory: Option<String>,
    external_profile_policy: Option<crate::ExternalProfilePolicy>,
    persistent_paths: Vec<String>,
    persistent_file_patterns: Vec<crate::PersistentFilePattern>,
    runtime_mutable_paths: Vec<String>,
    runtime_mutable_file_patterns: Vec<crate::PersistentFilePattern>,
    persistence_at_install_root: bool,
    runtime: Option<BundledRuntime>,
    runtime_origin: RuntimeOrigin,
    generated_metadata: Vec<String>,
    critical_paths: Vec<String>,
    protected_paths: Vec<String>,
}

impl InstallQualification {
    pub(crate) fn psx_toolchain(
        &self,
        port_id: &str,
    ) -> Result<crate::psx_tool_artifacts::ToolchainArtifact> {
        if let Some(contract) = &self.retained_contract {
            let catalog = contract.catalog(port_id)?;
            return crate::psx_tool_artifacts::selected(&catalog, port_id, self.platform);
        }
        Ok(crate::psx_tool_artifacts::embedded(self.platform)?.clone())
    }

    pub(crate) fn with_shared_preferences(
        mut self,
        accepted: Option<crate::managed_shared_preferences::Acceptance>,
        root: &Path,
    ) -> Result<Self> {
        let contract = self.retained_contract.as_ref().ok_or_else(|| {
            PortcoveError::verification("shared preference acceptance requires a retained catalog")
        })?;
        let catalog = contract.catalog(contract.port_id())?;
        crate::managed_shared_preferences::require_acceptance(
            catalog.port(contract.port_id())?,
            accepted.as_ref(),
            root,
        )?;
        self.shared_preferences = accepted;
        Ok(self)
    }
    pub(crate) fn with_runtime_source(
        mut self,
        source: Option<&crate::SourceRecord>,
    ) -> Result<Self> {
        let Some(contract) = &self.retained_contract else {
            return Ok(self);
        };
        let catalog = contract.catalog(contract.port_id())?;
        let port = catalog.port(contract.port_id())?;
        if !crate::preparation::source::eligible(port) {
            return Ok(self);
        }
        let Some(source) = source else {
            return Ok(self);
        };
        let inputs = crate::preparation::source::plan(&catalog, port, source, self.platform)?;
        self.critical_paths
            .extend(crate::preparation::source::outputs(port));
        self.retained_contract = Some(contract.for_source_only_preparation()?);
        self.source_preparation = Some((catalog, inputs));
        Ok(self)
    }

    fn require_runtime_creation(&self) -> Result<()> {
        if self.native_build_recipe.is_some() {
            return Err(crate::cartridge_build::retired_creation());
        }
        Ok(())
    }
    pub(crate) fn with_cartridge_build_source(
        self,
        _source: Option<&crate::SourceRecord>,
    ) -> Result<Self> {
        self.require_runtime_creation()?;
        Ok(self)
    }
    pub(crate) fn with_acquisition_resolution(
        mut self,
        resolution: crate::ScopedResolvedRelease,
    ) -> Result<Self> {
        if let Some(scope) = &resolution.scope {
            scope.require_current()?;
            let contract = self.retained_contract.as_ref().ok_or_else(|| {
                PortcoveError::state("scoped resolution requires its retained contract")
            })?;
            let catalog = contract.catalog(&scope.stable_id)?;
            if catalog.definition_selection(&scope.stable_id) != scope.identity.as_ref() {
                return Err(PortcoveError::verification(
                    "resolved acquisition belongs to another retained definition",
                ));
            }
            scope.require_port(catalog.port(&scope.stable_id)?)?;
        }
        let explicit = resolution
            .saved_variant
            .as_ref()
            .is_some_and(crate::ManagedPackageVariant::requires_explicit_proof);
        if explicit != resolution.explicit_tag_commit.is_some()
            || (explicit && self.retained_contract.is_none())
        {
            return Err(PortcoveError::verification(
                "explicit package acquisition requires the retained port contract",
            ));
        }
        if let Some(contract) = &self.retained_contract {
            let catalog = contract.catalog(contract.port_id())?;
            let port = catalog.port(contract.port_id())?;
            if crate::managed_runtime_policy::requires_provider_resolution_on(port, self.platform) {
                resolution.require_selection(port, self.platform, resolution.release.channel)?;
            }
            if let Some(variant) = resolution.saved_variant.as_ref()
                && explicit
            {
                resolution.require_selection(port, self.platform, resolution.release.channel)?;
                variant.require_contract(port, resolution.release.channel, self.platform)?;
                require_explicit_package_proof(
                    port,
                    variant,
                    &resolution.release.version,
                    &resolution.release.asset.name,
                    resolution.github_identity.as_ref(),
                    resolution.explicit_tag_commit.as_deref(),
                )?;
            }
        }
        self.acquisition = Some(resolution);
        Ok(self)
    }

    /// Capture the catalog and referenced source contracts before publication.
    pub fn from_catalog(
        catalog: &crate::Catalog,
        port_id: &str,
        platform: Platform,
    ) -> Result<Self> {
        let mut qualification = Self::from_port(catalog.port(port_id)?, platform)?;
        qualification.retained_contract = Some(
            crate::installed_contract::InstalledContract::capture_for_platform(
                catalog,
                port_id,
                Some(platform),
            )?,
        );
        Ok(qualification)
    }

    /// Build a verification projection. New manifests require `from_catalog`.
    pub fn from_port(port: &PortDefinition, platform: Platform) -> Result<Self> {
        crate::runtime::validate(port)?;
        if port
            .runtime_mutable_file_patterns
            .iter()
            .any(|pattern| pattern.allow_empty_middle)
        {
            return Err(PortcoveError::usage(
                "disposable runtime patterns require a nonempty middle",
            ));
        }
        for pattern in port
            .persistent_file_patterns
            .iter()
            .chain(&port.runtime_mutable_file_patterns)
        {
            pattern.validate()?;
        }
        let executable_hints = port
            .executable_hints
            .get(&platform)
            .cloned()
            .unwrap_or_default();
        if executable_hints.is_empty() {
            return Err(PortcoveError::verification(format!(
                "{} has no declared executable for {platform:?}",
                port.name
            )));
        }
        Ok(Self {
            source_preparation: None,
            strict_staged_source: matches!(
                port.adapter,
                AdapterKind::StagedSourcePortable
                    | AdapterKind::NativePortable
                    | AdapterKind::GeneratedCache
            ) || port.n64_runtime_at_executable_parent,
            restore_receipt_metadata: crate::persistence::requires_restore_receipt(port),
            runtime_data_policy: port.runtime_data_policy,
            managed_shared_preferences: port.managed_shared_preferences,
            shared_preferences: None,
            native_build_recipe: port.release.managed_build.get(&platform).copied(),
            acquisition: None,
            retained_acquisition: None,
            shipped_settings_defaults: BTreeMap::new(),
            shipped_settings_capture_gaps: BTreeMap::new(),
            retained_package_variant: None,
            retained_explicit_tag_commit: None,
            retained_github_artifact_identity: None,
            retained_contract: None,
            platform,
            requires_tar_xz: port.release.requires_tar_xz(platform),
            reviewed_package_format: port.reviewed_package_format(platform),
            native_mac_bundle_tar_xz: crate::runtime::native_mac_bundle_tar_xz(port, platform),
            executable_hints,
            setup_executable_hints: if crate::preparation::managed(port) {
                port.setup_executable_hints
                    .get(&platform)
                    .cloned()
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
            runtime_subdirectory: port.runtime_subdirectory_for(platform).map(str::to_owned),
            external_profile_policy: port.external_profile_policy,
            persistent_paths: crate::persistence::declared_paths(port, platform).to_vec(),
            persistent_file_patterns: port.persistent_file_patterns.clone(),
            runtime_mutable_paths: port.runtime_mutable_paths.clone(),
            runtime_mutable_file_patterns: port.runtime_mutable_file_patterns.clone(),
            persistence_at_install_root: crate::runtime::persistence_at_install_root(
                port, platform,
            ),
            runtime: port.bundled_runtime.get(&platform).cloned(),
            runtime_origin: RuntimeOrigin::VerifiedDownload,
            generated_metadata: crate::adapter::generated_metadata(port)?,
            critical_paths: (port.adapter == AdapterKind::PsxRecompManaged
                && port.runtime_source_materialization
                    == Some(crate::RuntimeSourceMaterialization::PsxRawSet))
            .then(|| port.runtime_source_filename.clone())
            .flatten()
            .into_iter()
            .chain(
                port.release
                    .managed_build
                    .get(&platform)
                    .map(|recipe| recipe.original_filename().into()),
            )
            .chain(
                port.release
                    .managed_build
                    .contains_key(&platform)
                    .then_some(crate::cartridge_build::RECEIPT.into()),
            )
            .collect(),
            protected_paths: port
                .runtime_source_set
                .iter()
                .map(|source| source.destination.clone())
                .collect(),
        })
    }

    pub(crate) fn persistence_root(&self, root: &Path, selected: &Path) -> PathBuf {
        if self.persistence_at_install_root {
            root.to_path_buf()
        } else {
            selected.parent().unwrap_or(root).to_path_buf()
        }
    }

    fn runtime_root(&self, root: &Path, selected: &Path) -> PathBuf {
        self.runtime_subdirectory.as_ref().map_or_else(
            || self.persistence_root(root, selected),
            |directory| root.join(directory),
        )
    }

    /// What a Tier 2 carry must never touch in `install`, every path
    /// re-rooted to its persistence root, with that root (#5359 T2-2, M4).
    /// Entries outside the persistence root are dropped: the carry never sees
    /// them.
    pub(crate) fn carry_exclusions(
        &self,
        install: &InstallRecord,
    ) -> Result<(PathBuf, crate::carry_plan::CarryExclusions)> {
        self.carry_exclusions_with_current(install, None)
    }

    /// Current declarations only exclude carry paths. Interpret them in this
    /// retained installation's coordinates without qualifying a new executable
    /// or granting current mutability, migration or replacement authority.
    pub(crate) fn carry_exclusions_with_current(
        &self,
        install: &InstallRecord,
        current: Option<&PortDefinition>,
    ) -> Result<(PathBuf, crate::carry_plan::CarryExclusions)> {
        let current = current.filter(|port| port.platforms.contains(&self.platform));
        let selected = install.path.join(&install.selected_executable);
        let persistent = self.persistence_root(&install.path, &selected);
        let working = self.runtime_root(&install.path, &selected);
        let reroot = |path: &Path| -> Option<String> {
            let relative = path.strip_prefix(&persistent).ok()?;
            let parts = relative
                .components()
                .map(|part| part.as_os_str().to_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()?;
            Some(parts.join("/"))
        };
        let working_directory = reroot(&working).filter(|directory| !directory.is_empty());
        let declared_paths = self
            .persistent_paths
            .iter()
            .chain(
                current
                    .into_iter()
                    .flat_map(|port| crate::persistence::declared_paths(port, self.platform)),
            )
            .filter_map(|relative| reroot(&persistent.join(relative)))
            .chain(
                self.runtime_mutable_paths
                    .iter()
                    .chain(
                        current
                            .into_iter()
                            .flat_map(|port| &port.runtime_mutable_paths),
                    )
                    .filter_map(|relative| reroot(&working.join(relative))),
            )
            .filter(|path| !path.is_empty())
            .collect();
        let declared_patterns = self
            .persistent_file_patterns
            .iter()
            .chain(
                current
                    .into_iter()
                    .flat_map(|port| &port.persistent_file_patterns),
            )
            .map(|pattern| (None, pattern.clone()))
            .chain(
                self.runtime_mutable_file_patterns
                    .iter()
                    .chain(
                        current
                            .into_iter()
                            .flat_map(|port| &port.runtime_mutable_file_patterns),
                    )
                    .map(|pattern| (working_directory.clone(), pattern.clone())),
            )
            .collect();
        let manifest = verified_manifest(install)?;
        let electron_resources = electron_resources(&manifest)
            .and_then(|relative| reroot(&install.path.join(relative)))
            .filter(|path| !path.is_empty());
        let target_members = manifest
            .files
            .iter()
            .filter_map(|file| reroot(&install.path.join(&file.path)))
            .filter(|path| !path.is_empty())
            .collect();
        let generated_metadata = self
            .generated_metadata
            .iter()
            .filter_map(|relative| reroot(&working.join(relative)))
            .collect();
        Ok((
            persistent,
            crate::carry_plan::CarryExclusions {
                declared_paths,
                declared_patterns,
                target_members,
                generated_metadata,
                electron_resources,
            },
        ))
    }

    fn generated_metadata_paths(&self, install: &InstallRecord) -> Result<Vec<String>> {
        let working = self.runtime_root(
            &install.path,
            &install.path.join(&install.selected_executable),
        );
        self.generated_metadata
            .iter()
            .map(|relative| manifest_relative(&install.path, &working.join(relative)))
            .collect()
    }

    fn current_mutable_paths(&self, install: &InstallRecord) -> Result<Vec<String>> {
        let working = self.runtime_root(
            &install.path,
            &install.path.join(&install.selected_executable),
        );
        let persistent = self.persistence_root(
            &install.path,
            &install.path.join(&install.selected_executable),
        );
        self.runtime_mutable_paths
            .iter()
            .map(|relative| working.join(relative))
            .chain(
                self.persistent_paths
                    .iter()
                    .map(|relative| persistent.join(relative)),
            )
            .map(|path| manifest_relative(&install.path, &path))
            .collect()
    }

    fn file_patterns(&self, root: &Path, selected: &Path) -> Result<Vec<ManifestFilePattern>> {
        let directory = |working: PathBuf| -> Result<Option<String>> {
            if working == root {
                Ok(None)
            } else {
                Ok(Some(manifest_relative(root, &working)?))
            }
        };
        let persistent_directory = directory(self.persistence_root(root, selected))?;
        let runtime_directory = directory(self.runtime_root(root, selected))?;
        let mut patterns = self
            .persistent_file_patterns
            .iter()
            .map(|pattern| ManifestFilePattern {
                directory: persistent_directory.clone(),
                pattern: pattern.clone(),
            })
            .collect::<Vec<_>>();
        for pattern in &self.runtime_mutable_file_patterns {
            if patterns.iter().any(|existing| {
                existing.directory == runtime_directory && existing.pattern.overlaps(pattern)
            }) {
                return Err(PortcoveError::usage(
                    "persistent and nonpersistent runtime file patterns overlap",
                ));
            }
            patterns.push(ManifestFilePattern {
                directory: runtime_directory.clone(),
                pattern: pattern.clone(),
            });
        }
        Ok(patterns)
    }

    #[cfg(test)]
    pub(crate) fn with_test_runtime_url(mut self, url: String) -> Self {
        self.runtime.as_mut().expect("test runtime").asset.url = url;
        self
    }

    #[cfg(test)]
    pub(crate) fn test(executable: &str) -> Self {
        Self::test_for_port("sample", executable)
    }

    #[cfg(test)]
    fn test_for_port(port_id: &str, executable: &str) -> Self {
        let mut port = crate::Catalog::embedded()
            .unwrap()
            .port("zelda64-recomp")
            .unwrap()
            .clone();
        port.id = port_id.into();
        // This synthetic installer port clears the loader's required persistent paths.
        port.mod_loader = None;
        port.mod_provider_bindings = None;
        port.mod_sources.clear();
        port.source_profile = None;
        port.presentation = None;
        port.source_environment = None;
        port.runtime_source_filename = None;
        port.runtime_source_materialization = None;
        port.runtime_source_hashes.clear();
        port.runtime_source_set.clear();
        port.user_data_environment = None;
        port.launch_environment.clear();
        port.launch_arguments.clear();
        port.persistent_paths.clear();
        port.persistent_file_patterns.clear();
        port.runtime_mutable_paths.clear();
        port.runtime_mutable_file_patterns.clear();
        port.portable_marker = false;
        port.platforms = vec![
            Platform::WindowsX86_64,
            Platform::LinuxX86_64,
            Platform::MacosX86_64,
            Platform::MacosAarch64,
        ];
        port.automated_tested_platforms.clear();
        port.manually_validated_platforms.clear();
        port.executable_hints = port
            .platforms
            .iter()
            .map(|platform| (*platform, vec![executable.into()]))
            .collect();
        crate::test_fixture::retained_qualification(&port, Platform::WindowsX86_64).unwrap()
    }
}

/// Whether a critical check admits a launch or a managed replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CriticalCheck {
    Launch,
    Replacement,
}

/// Most unknown player-side file paths a verification report lists.
pub(crate) const REPORTED_UNKNOWN_FILES: usize = 64;

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct VerificationReport {
    pub install_id: String,
    pub checked_files: u64,
    /// True only when the installation exactly matches its record: no
    /// failures and no unknown player-side files.
    pub valid: bool,
    /// Changed, missing or unsafe package files and unexpected programs,
    /// scripts or libraries. These hold managed replacement, rollback,
    /// removal and backup.
    pub failures: Vec<String>,
    /// Undeclared regular files that are not programs, scripts, libraries or
    /// links, such as settings a game wrote beside itself (#5359). They stay
    /// in place, do not hold managed operations and are copied to backups in a
    /// separate area.
    #[serde(default)]
    pub unknown_file_count: u64,
    /// The first unknown player-side file paths, in sorted order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unknown_files: Vec<String>,
}

impl VerificationReport {
    /// Whether verification found a hazard rather than only unknown
    /// player-side files.
    pub fn has_hazards(&self) -> bool {
        !self.failures.is_empty()
    }

    /// Failures and listed unknown files, for technical details.
    pub(crate) fn findings(&self) -> Vec<String> {
        let mut findings = self.failures.clone();
        findings.extend(
            self.unknown_files
                .iter()
                .map(|path| format!("unknown player-side file: {path}")),
        );
        let unlisted = self
            .unknown_file_count
            .saturating_sub(self.unknown_files.len() as u64);
        if unlisted > 0 {
            findings.push(format!("{unlisted} more unknown player-side files"));
        }
        findings
    }
}

pub(crate) struct RetainedPersistenceMetadata {
    pub(crate) catalog: Option<crate::Catalog>,
    pub(crate) preparation_mode: Option<crate::PreparationMode>,
    pub(crate) admitted_port: Option<PortDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct InstallManifest {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    archive_data_admission: Option<crate::archive_data_transition::Admission>,
    /// Private extraction proved that the package shipped no additional
    /// contents under otherwise mutable loader persistence paths.
    #[serde(default, skip_serializing_if = "is_false")]
    reviewed_loader_shipped_persistence: bool,
    /// Package defaults observed before preparation. The manifest binds them to
    /// its artifact; historical installs have no recorded baseline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shipped_settings_defaults: BTreeMap<String, crate::game_settings::ShippedDefault>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shipped_settings_capture_gaps: BTreeMap<String, crate::game_settings::ShippedDefaultGap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retained_contract: Option<crate::installed_contract::InstalledContract>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shared_preferences: Option<crate::managed_shared_preferences::Acceptance>,
    #[serde(default)]
    platform: Option<Platform>,
    install_id: String,
    port_id: String,
    version: String,
    artifact: ArtifactIdentity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    github_artifact_identity: Option<crate::definition_acquisition::GithubArtifactIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    saved_package_variant: Option<crate::ManagedPackageVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    explicit_package_tag_commit: Option<String>,
    /// The uploader-continuity decision of the GitHub resolution this build came
    /// from, applied again before it becomes active (#6209).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    uploader_continuity: Option<crate::UploaderContinuityRecord>,
    /// Written by a Portcove version that records `uploader_continuity` whenever
    /// a GitHub resolution applied it; absent on earlier manifests (#6209).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    acquisition_facts_recorded: bool,
    /// When a derived build's original artifact was installed; a derivative keeps
    /// the original's install time for the uploader-continuity baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    acquired_at: Option<i64>,
    #[serde(default)]
    runtime: Option<RuntimeIdentity>,
    #[serde(default)]
    runtime_root: Option<String>,
    selected_executable: String,
    mutable_paths: Vec<String>,
    #[serde(default)]
    mutable_file_patterns: Vec<ManifestFilePattern>,
    files: Vec<ManifestFile>,
    /// Derived package shape and shadow drift verdict (#5359). Optional and
    /// additive; it never admits or refuses anything. It is kept as untyped
    /// JSON so a record written by another Portcove version never makes this
    /// manifest unreadable, and rewrites carry it verbatim.
    /// `package_shape::stored_record` reads it; anything it does not
    /// understand is no record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    package_shape: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ManifestFilePattern {
    directory: Option<String>,
    pattern: crate::PersistentFilePattern,
}

impl ManifestFilePattern {
    fn matches(&self, relative: &str) -> bool {
        let (directory, name) = relative
            .rsplit_once('/')
            .map_or((None, relative), |(directory, name)| {
                (Some(directory), name)
            });
        directory == self.directory.as_deref() && self.pattern.matches(name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManifestFile {
    path: String,
    size: u64,
    sha256: String,
    critical: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    executable: bool,
}

const fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone)]
pub struct Installer {
    library: Library,
    /// Built on first download; most installers only verify or read manifests.
    client: std::sync::OnceLock<reqwest::Client>,
    network_bounds: (Duration, Duration),
    faults: Arc<dyn LifecycleFaultInjector>,
    #[cfg(test)]
    archive_worker_test_hook: Option<ArchiveWorkerTestHook>,
    #[cfg(test)]
    cache_worker_test_hook: Option<crate::curated_cache::CacheWorkerTestHook>,
}

#[cfg(test)]
#[derive(Clone)]
pub(crate) struct ArchiveWorkerTestHook {
    pub checkpoint: Arc<dyn Fn() -> Result<()> + Send + Sync>,
    pub finished: Arc<std::sync::atomic::AtomicBool>,
    pub pending_joins: Arc<std::sync::atomic::AtomicUsize>,
}

struct InstallLifecycle {
    destination: std::path::PathBuf,
    operation_root: std::path::PathBuf,
    store: OperationStore,
    record: crate::operation::publication::PublicationJournal,
}

struct ExternalReplacement<'a> {
    expected_row_sha256: &'a str,
    previous_path: &'a Path,
    prepare_activation: &'a (dyn Fn(&InstallRecord) -> Result<()> + Sync),
}

// This existing nullable field tracks joined managed preparation workers and
// CVLoD blob mutations. None remains the legacy/non-managed Install contract.
async fn run_managed_install_worker(
    lifecycle: &mut InstallLifecycle,
    operation: &OperationCoordinator,
    worker: impl FnOnce(OperationCoordinator) -> (Result<()>, bool) + Send + 'static,
) -> Result<()> {
    lifecycle
        .record
        .record_process_quiescence(false, &lifecycle.store)?;
    let checkpoint = operation.clone();
    // A mutation worker must be joined, including cancellation. A join failure
    // or unwind leaves both the in-memory and durable proof false.
    let (result, quiesced) = tokio::task::spawn_blocking(move || worker(checkpoint))
        .await
        .map_err(|error| PortcoveError::install(error.to_string()))?;
    lifecycle
        .record
        .record_process_quiescence(quiesced, &lifecycle.store)?;
    result
}

// Artifact transfers can legitimately run for hours, so they have no total
// request deadline. Connection and no-progress intervals remain bounded.
const DOWNLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_READ_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

fn download_client(
    connect_timeout: Duration,
    read_idle_timeout: Duration,
) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(concat!("Portcove/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(connect_timeout)
        .read_timeout(read_idle_timeout)
        .build()
        .map_err(|error| PortcoveError::network(error.to_string()))
}

impl Installer {
    pub fn new(library: Library) -> Result<Self> {
        Ok(Self {
            library,
            client: std::sync::OnceLock::new(),
            network_bounds: (DOWNLOAD_CONNECT_TIMEOUT, DOWNLOAD_READ_IDLE_TIMEOUT),
            faults: Arc::new(NoLifecycleFaults),
            #[cfg(test)]
            archive_worker_test_hook: None,
            #[cfg(test)]
            cache_worker_test_hook: None,
        })
    }

    #[cfg(test)]
    fn with_network_bounds(
        library: Library,
        connect_timeout: Duration,
        read_idle_timeout: Duration,
    ) -> Result<Self> {
        Ok(Self {
            library,
            client: std::sync::OnceLock::from(download_client(connect_timeout, read_idle_timeout)?),
            network_bounds: (connect_timeout, read_idle_timeout),
            faults: Arc::new(NoLifecycleFaults),
            archive_worker_test_hook: None,
            cache_worker_test_hook: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn with_archive_worker_test_hook(mut self, hook: ArchiveWorkerTestHook) -> Self {
        self.archive_worker_test_hook = Some(hook);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_cache_worker_test_hook(
        mut self,
        hook: crate::curated_cache::CacheWorkerTestHook,
    ) -> Self {
        self.cache_worker_test_hook = Some(hook);
        self
    }

    pub(crate) fn with_faults(
        library: Library,
        faults: Arc<dyn LifecycleFaultInjector>,
    ) -> Result<Self> {
        let mut installer = Self::new(library)?;
        installer.faults = faults;
        Ok(installer)
    }

    pub async fn install<F>(
        &self,
        request: InstallRequest,
        operation: &OperationCoordinator,
        emit: F,
    ) -> Result<InstallRecord>
    where
        F: FnMut(OperationEvent),
    {
        self.install_with_external_replacement(request, None, None, operation, emit)
            .await
    }

    pub(crate) async fn install_acquired<F>(
        &self,
        request: InstallRequest,
        acquired: Option<&crate::service::game_update_acquisition::AcquiredInputs>,
        operation: &OperationCoordinator,
        emit: F,
    ) -> Result<InstallRecord>
    where
        F: FnMut(OperationEvent),
    {
        self.install_with_external_replacement(request, None, acquired, operation, emit)
            .await
    }

    pub(crate) async fn install_replacing_external<F>(
        &self,
        request: InstallRequest,
        expected_row_sha256: &str,
        previous_path: &Path,
        prepare_activation: &(dyn Fn(&InstallRecord) -> Result<()> + Sync),
        operation: &OperationCoordinator,
        emit: F,
    ) -> Result<InstallRecord>
    where
        F: FnMut(OperationEvent),
    {
        let contract = request
            .qualification
            .retained_contract
            .as_ref()
            .ok_or_else(|| {
                PortcoveError::verification(
                    "managed route change requires its current retained definition",
                )
            })?;
        let catalog = contract.catalog(&request.port_id)?;
        let port = catalog.port(&request.port_id)?;
        if port.adapter != AdapterKind::NativePortable
            || !request.activate
            || request.managed.is_some()
            || port.managed_shared_preferences.is_some()
            || port.runtime_data_policy.is_some()
        {
            return Err(PortcoveError::unsupported(
                "this route change requires a separate native-portable runtime with no shared-account or managed-preparation transition",
            ));
        }
        self.install_with_external_replacement(
            request,
            Some(ExternalReplacement {
                expected_row_sha256,
                previous_path,
                prepare_activation,
            }),
            None,
            operation,
            emit,
        )
        .await
    }

    async fn install_with_external_replacement<F>(
        &self,
        request: InstallRequest,
        replacement: Option<ExternalReplacement<'_>>,
        acquired: Option<&crate::service::game_update_acquisition::AcquiredInputs>,
        operation: &OperationCoordinator,
        mut emit: F,
    ) -> Result<InstallRecord>
    where
        F: FnMut(OperationEvent),
    {
        self.require_acquisition(&request)?;
        request.qualification.require_runtime_creation()?;
        let mut storage_key = artifact_storage_key(&request.release.asset.sha256)?;
        if let Some(runtime) = &request.qualification.runtime {
            storage_key = hex::encode(Sha256::digest(serde_json::to_vec(&(
                "Portcove composite installation v1",
                storage_key,
                runtime.identity(),
            ))?));
        }
        crate::runtime_path_policy::check_artifact_destination(
            &request.port_id,
            &request.release.asset.sha256,
            Some(request.qualification.platform),
            &request.output_root.join(&storage_key),
        )?;
        let required_bytes = request.release.asset.size.saturating_add(
            request
                .qualification
                .runtime
                .as_ref()
                .map_or(0, |runtime| runtime.asset.size),
        );
        let required_bytes = match &request.qualification.source_preparation {
            Some((catalog, inputs)) => required_bytes
                .checked_add(crate::preparation::source::capacity(
                    inputs,
                    catalog.port(&request.port_id)?,
                )?)
                .ok_or_else(|| {
                    PortcoveError::state("installation preparation capacity overflowed")
                })?,
            None => required_bytes,
        };
        let prepared_root = crate::output_root::prepare_for_install(
            &self.library,
            &request.port_id,
            &request.output_root,
            operation.operation_id(),
            required_bytes,
        )?;
        let destination = prepared_root.root.join(&storage_key);
        if request.qualification.managed_shared_preferences.is_some() {
            let contract = request
                .qualification
                .retained_contract
                .as_ref()
                .ok_or_else(|| {
                    PortcoveError::verification("shared scope has no retained catalog")
                })?;
            let catalog = contract.catalog(&request.port_id)?;
            crate::managed_shared_preferences::require_acceptance(
                catalog.port(&request.port_id)?,
                request.qualification.shared_preferences.as_ref(),
                &destination,
            )?;
        }
        if destination.exists() {
            return Err(PortcoveError::conflict(format!(
                "version {} already exists for {}",
                request.release.version, request.port_id
            )));
        }
        let operation_root = prepared_root.operation_root;
        let mut record = LifecycleOperation::new(
            operation.operation_id(),
            LifecycleOperationKind::Install,
            &request.port_id,
        );
        record.paths.staging = Some(operation_root.clone());
        record.paths.final_path = Some(destination.clone());
        record.activate = request.activate;
        record.external_registration_sha256 = replacement
            .as_ref()
            .map(|replacement| replacement.expected_row_sha256.to_owned());
        let store = OperationStore::new(self.library.clone());
        let mut record = crate::operation::publication::PublicationJournal::begin(record)?;
        record.persist(&store)?;
        let mut lifecycle = InstallLifecycle {
            destination,
            operation_root,
            store,
            record,
        };
        let mut result = self
            .install_inner(
                request,
                replacement.as_ref(),
                acquired,
                operation,
                &mut lifecycle,
                &mut emit,
            )
            .await;
        if let Err(error) = &mut result {
            // Metadata committed before a later journal/cleanup failure. Keep
            // that known identity even if subsequent database access also fails.
            if let Some(replacement) = &replacement
                && matches!(
                    lifecycle.record.phase,
                    LifecyclePhase::MetadataCommitted | LifecyclePhase::CleanupPending
                )
                && let Some(install) = &lifecycle.record.install
            {
                error.mark_managed_route_committed(install, replacement.previous_path, false);
            }
            if lifecycle.record.phase == LifecyclePhase::Preparing {
                if error.code == crate::ErrorCode::Cancelled {
                    if let Err(cleanup) = crate::cancellation::discard_private_install(
                        &self.library,
                        &lifecycle.record,
                    ) {
                        let mut refusal = PortcoveError::new(crate::ErrorCode::Cancelled,
                            "Publication was cancelled; private preparation cleanup requires review")
                            .detail("operation_id", &lifecycle.record.id).detail("cleanup_error", cleanup.message);
                        // Retain bounded native proof diagnostics without changing cleanup authority.
                        refusal
                            .details
                            .extend(crate::tool_process::copy_proof_details(error));
                        return Err(refusal);
                    }
                    return result;
                }
                if let Err(cleanup) = crate::cancellation::discard_private_install_with_faults(
                    &self.library,
                    &lifecycle.record,
                    self.faults.as_ref(),
                ) {
                    let retained_error = format!(
                        "{}; private preparation cleanup failed: {}",
                        error.message, cleanup.message
                    );
                    if let Err(persist) = lifecycle
                        .record
                        .retain_cleanup(retained_error, &lifecycle.store)
                    {
                        let mut refusal = PortcoveError::state(
                            "install failed and private cleanup state could not be retained",
                        )
                        .detail("operation_id", &lifecycle.record.id)
                        .detail("install_error", &error.message)
                        .detail("cleanup_error", cleanup.message)
                        .detail("persistence_error", persist.message);
                        refusal
                            .details
                            .extend(crate::tool_process::copy_proof_details(error));
                        return Err(refusal);
                    }
                    error
                        .details
                        .insert("operation_id".into(), lifecycle.record.id.clone());
                    error
                        .details
                        .insert("cleanup_state".into(), "recovery_required".into());
                    error
                        .details
                        .insert("cleanup_error".into(), cleanup.message);
                }
            } else {
                let _ = lifecycle
                    .record
                    .record_error(error.message.clone(), &lifecycle.store);
            }
        }
        result
    }

    fn require_acquisition(
        &self,
        request: &InstallRequest,
    ) -> Result<Option<crate::DefinitionAcquisitionScope>> {
        self.require_acquisition_scope(request, false)
    }

    fn require_acquisition_scope(
        &self,
        request: &InstallRequest,
        immutable: bool,
    ) -> Result<Option<crate::DefinitionAcquisitionScope>> {
        if request.qualification.runtime_data_policy.is_some()
            && request.qualification.retained_contract.is_none()
        {
            return Err(PortcoveError::verification(
                "version-local credential policy requires its retained catalog before acquisition",
            ));
        }
        let catalog = match &request.qualification.retained_contract {
            Some(contract) => contract.catalog(&request.port_id)?,
            None => self.library.load_catalog()?.0,
        };
        if matches!(
            catalog.port(&request.port_id)?.managed_initialization,
            Some(
                crate::ManagedInitialization::TfeDarkForcesPortableV1
                    | crate::ManagedInitialization::ChocolateFamilyPortableV1
            )
        ) {
            if request.qualification.retained_contract.is_none() {
                return Err(PortcoveError::verification(
                    "managed initialization requires its retained catalog before acquisition",
                ));
            }
            crate::managed_initialization::require_artifact(
                catalog.port(&request.port_id)?,
                &request.release.version,
                &ArtifactIdentity {
                    asset_name: request.release.asset.name.clone(),
                    sha256: request.release.asset.sha256.clone(),
                    size: request.release.asset.size,
                },
                Some(request.qualification.platform),
            )?;
        }
        if request.qualification.managed_shared_preferences.is_some()
            || crate::managed_shared_preferences::known_artifact(&request.release.asset.sha256)
        {
            let port = catalog.port(&request.port_id)?;
            if request.qualification.retained_contract.is_none()
                || request.qualification.managed_shared_preferences
                    != port.managed_shared_preferences
            {
                return Err(PortcoveError::verification(
                    "shared preferences require the matching retained qualification before acquisition",
                ));
            }
            crate::managed_shared_preferences::require_artifact(
                port,
                &request.release.version,
                &ArtifactIdentity {
                    asset_name: request.release.asset.name.clone(),
                    sha256: request.release.asset.sha256.clone(),
                    size: request.release.asset.size,
                },
                Some(request.qualification.platform),
            )?;
            let destination = request
                .output_root
                .join(artifact_storage_key(&request.release.asset.sha256)?);
            if !immutable {
                crate::managed_shared_preferences::require_acceptance(
                    port,
                    request.qualification.shared_preferences.as_ref(),
                    &destination,
                )?;
            }
        }
        if request.qualification.runtime_data_policy.is_some()
            || crate::runtime_data_policy::known_artifact(&request.release.asset.sha256)
        {
            if request.qualification.retained_contract.is_none()
                || request.qualification.runtime_data_policy
                    != catalog.port(&request.port_id)?.runtime_data_policy
            {
                return Err(PortcoveError::verification(
                    "credential-safe acquisition requires the matching retained qualification",
                ));
            }
            crate::runtime_data_policy::require_artifact(
                catalog.port(&request.port_id)?,
                &request.release.version,
                &ArtifactIdentity {
                    asset_name: request.release.asset.name.clone(),
                    sha256: request.release.asset.sha256.clone(),
                    size: request.release.asset.size,
                },
                Some(request.qualification.platform),
            )?;
        }
        let port = catalog.port(&request.port_id)?;
        if port.reviewed_launch_contract_v1.is_some() {
            let resolution = request
                .qualification
                .acquisition
                .as_ref()
                .filter(|resolved| resolved.scope.is_some())
                .filter(|_| request.qualification.retained_contract.is_some())
                .ok_or_else(|| {
                    PortcoveError::verification(
                        "named package and launch declarations require independent acquisition authority",
                    )
                })?;
            resolution.require_selection(
                port,
                request.qualification.platform,
                request.release.channel,
            )?;
        }
        let requires_tar_xz = port.release.requires_tar_xz(request.qualification.platform);
        let is_tar_xz = request
            .release
            .asset
            .name
            .to_ascii_lowercase()
            .ends_with(".tar.xz");
        let reviewed_format = port.reviewed_package_format(request.qualification.platform);
        if reviewed_format != request.qualification.reviewed_package_format
            || reviewed_format.is_some_and(|format| !format.matches(&request.release.asset.name))
        {
            return Err(PortcoveError::verification(
                "reviewed archive format requires the matching retained and admitted acquisition",
            ));
        }
        if requires_tar_xz != request.qualification.requires_tar_xz
            || request.qualification.native_mac_bundle_tar_xz
                != crate::runtime::native_mac_bundle_tar_xz(port, request.qualification.platform)
            || (reviewed_format.is_none() && is_tar_xz != requires_tar_xz)
            || (requires_tar_xz && request.qualification.retained_contract.is_none())
        {
            return Err(PortcoveError::unsupported(
                "managed TAR.XZ requires the matching retained platform release declaration",
            ));
        }
        crate::managed_runtime_policy::require_native_appimage_artifact(
            port,
            request.qualification.platform,
            &request.release.asset.name,
        )?;
        crate::native_external_profile::vcmi::require_archive(
            port,
            request.qualification.platform,
            &request.release.asset.name,
        )?;
        crate::installed_mutability::require_shipwright_release(
            port,
            request.qualification.platform,
            &request.release.version,
            request.release.channel,
            &request.release.asset.name,
        )?;
        if request.activate
            && (crate::persistence::requires_restore_receipt(port)
                || crate::installed_mutability::declared_shipwright_persistence(
                    port,
                    request.qualification.platform,
                ))
        {
            return Err(PortcoveError::unsupported(
                "Managed installation requires player-data preflight before activation. Install inactive, then activate through Core; the previous installation is preserved.",
            ));
        }
        if port.managed_runtime_applies_to.is_some() {
            let resolution = request.qualification.acquisition.as_ref()
                .filter(|resolved| resolved.scope.is_some())
                .filter(|_| request.qualification.retained_contract.is_some())
                .ok_or_else(|| PortcoveError::verification(
                    "reviewed runtime compatibility artifacts require independent acquisition authority",
                ))?;
            resolution.require_selection(
                port,
                request.qualification.platform,
                request.release.channel,
            )?;
        }
        if crate::managed_runtime_policy::requires_provider_resolution_on(
            port,
            request.qualification.platform,
        ) {
            request.qualification.acquisition.as_ref().ok_or_else(|| {
                PortcoveError::verification("dynamic runtime policy requires an exact provider resolution before acquisition")
            })?.require_selection(port, request.qualification.platform, request.release.channel)?;
        }
        if let Some(resolution) = &request.qualification.acquisition
            && (resolution.release.asset != request.release.asset
                || resolution.release.version != request.release.version
                || resolution.release.channel != request.release.channel
                || resolution.release.published_at != request.release.published_at)
        {
            return Err(PortcoveError::conflict(
                "installation acquisition proof changed",
            ));
        }
        let current = crate::definition_repository::publisher_policy::acquisition_scope(
            &self.library,
            &catalog,
            &request.port_id,
        )?;
        match (current, &request.qualification.acquisition) {
            (None, None) => Ok(None),
            (None, Some(resolution)) if resolution.scope.is_none() => Ok(None),
            (Some(current), Some(resolution)) => {
                let scope = resolution.scope.as_ref().ok_or_else(|| {
                    PortcoveError::state("managed resolution lost its acquisition proof")
                })?;
                if !scope.same_authorization(&current)
                    || resolution.release.asset != request.release.asset
                    || resolution.release.version != request.release.version
                    || resolution.release.channel != request.release.channel
                {
                    return Err(PortcoveError::conflict(
                        "installation acquisition proof changed",
                    ));
                }
                if let Some(forge) = &scope.forge {
                    resolution.require_selection(
                        port,
                        request.qualification.platform,
                        request.release.channel,
                    )?;
                    forge.require_asset(&request.release, request.qualification.platform)?;
                }
                scope.require_current()?;
                scope.require_asset_url(&request.release.asset.url)?;
                if let Some(record) = catalog
                    .port(&request.port_id)?
                    .release
                    .curated
                    .get(&request.qualification.platform)
                {
                    crate::definition_repository::publisher_policy::require_curated_artifact_operation(
                        &self.library.connection()?, scope.repository_id, record,
                        crate::definition_repository::publisher_policy::CuratedArtifactOperation::Acquisition,
                    )?;
                }
                Ok(Some(scope.clone()))
            }
            _ => Err(PortcoveError::unsupported(
                "installation requires an exact qualified acquisition resolution",
            )),
        }
    }

    async fn refresh_curated_acquisition(
        &self,
        request: &InstallRequest,
        scope: Option<&crate::DefinitionAcquisitionScope>,
        operation: &OperationCoordinator,
    ) -> Result<()> {
        use crate::ReleaseProvider;
        let Some(scope) = scope.filter(|scope| scope.curated_checks == Some(1)) else {
            return Ok(());
        };
        let contract = request
            .qualification
            .retained_contract
            .as_ref()
            .ok_or_else(|| {
                PortcoveError::state("curated acquisition lost its retained definition")
            })?;
        let catalog = contract.catalog(&request.port_id)?;
        let port = catalog.port(&request.port_id)?;
        let provider = crate::GithubReleaseProvider::for_acquisition_scope(scope)?;
        let refreshed = operation
            .interruptible(provider.resolve_scoped(
                port,
                request.release.channel,
                request.qualification.platform,
                Some(scope),
            ))
            .await?;
        if refreshed.release.asset != request.release.asset
            || refreshed.release.version != request.release.version
            || refreshed.release.channel != request.release.channel
        {
            return Err(PortcoveError::conflict(
                "curated acquisition resolution changed",
            ));
        }
        scope.require_current()?;
        Ok(())
    }

    /// No extraction, source materialization, output ownership or runtime publication.
    pub(crate) async fn acquire_immutable<F>(
        &self,
        request: &InstallRequest,
        private: &Path,
        operation: &OperationCoordinator,
        emit: &mut F,
    ) -> Result<()>
    where
        F: FnMut(OperationEvent),
    {
        request.qualification.require_runtime_creation()?;
        let scope = self.require_acquisition_scope(request, true)?;
        self.refresh_curated_acquisition(request, scope.as_ref(), operation)
            .await?;
        let curated = match &scope {
            Some(scope) => {
                let contract = request
                    .qualification
                    .retained_contract
                    .as_ref()
                    .ok_or_else(|| PortcoveError::state("acquisition lost retained definition"))?;
                let catalog = contract.catalog(&request.port_id)?;
                curated_record(scope, &catalog, request)?
            }
            None => None,
        };
        self.acquire_asset_bytes(
            &request.release.asset,
            DownloadTarget::private(&private.join("0.archive")),
            operation,
            emit,
            scope.as_ref().map(|scope| AssetAcquisition {
                scope,
                curated: curated.is_some(),
                record: curated,
            }),
            None,
        )
        .await?;
        if let Some(runtime) = &request.qualification.runtime {
            self.acquire_asset_bytes(
                &runtime.asset,
                DownloadTarget::private(&private.join("1.archive")),
                operation,
                emit,
                None,
                None,
            )
            .await?;
        }
        self.require_acquisition_scope(request, true)?;
        Ok(())
    }

    async fn install_inner<F>(
        &self,
        mut request: InstallRequest,
        replacement: Option<&ExternalReplacement<'_>>,
        acquired: Option<&crate::service::game_update_acquisition::AcquiredInputs>,
        operation: &OperationCoordinator,
        lifecycle: &mut InstallLifecycle,
        emit: &mut F,
    ) -> Result<InstallRecord>
    where
        F: FnMut(OperationEvent),
    {
        request.qualification.require_runtime_creation()?;
        let scope = self.require_acquisition(&request)?;
        // A retained resolution is provenance, not reusable upstream freshness.
        // Re-observe mutable identities before touching the artifact bytes.
        self.refresh_curated_acquisition(&request, scope.as_ref(), operation)
            .await?;
        let acquisition = match scope.as_ref() {
            Some(scope) => {
                let contract = request
                    .qualification
                    .retained_contract
                    .as_ref()
                    .ok_or_else(|| {
                        PortcoveError::state("scoped acquisition lost its retained definition")
                    })?;
                let catalog = contract.catalog(&request.port_id)?;
                let record = curated_record(scope, &catalog, &request)?;
                Some(AssetAcquisition {
                    scope,
                    curated: record.is_some(),
                    record,
                })
            }
            None => None,
        };
        let operation_id = operation.operation_id().to_owned();
        let payload_root = lifecycle.operation_root.join("payload");
        fs::create_dir_all(&payload_root)?;
        let artifact = self
            .prepare_asset(
                AssetPreparation {
                    asset: &request.release.asset,
                    download: self.install_download(
                        lifecycle,
                        &lifecycle.operation_root.join("artifact.download"),
                    )?,
                    payload_root: &payload_root,
                    acquisition,
                    acquired: acquired
                        .map(|inputs| inputs.path(&request.release.asset))
                        .transpose()?,
                    requires_tar_xz: request.qualification.requires_tar_xz,
                    reviewed_package_format: request.qualification.reviewed_package_format,
                    tar_xz_allow_file_links: !request.qualification.native_mac_bundle_tar_xz,
                    // Only macOS and Linux routes with a declared executable unwrap a
                    // package that publishes one inner archive; other payload shapes
                    // stay as extracted.
                    unwrap_inner_archive: matches!(
                        request.qualification.platform,
                        Platform::MacosX86_64 | Platform::MacosAarch64 | Platform::LinuxX86_64
                    ) && !request.qualification.executable_hints.is_empty(),
                },
                operation,
                emit,
            )
            .await?;
        let payload_root = if request.qualification.native_mac_bundle_tar_xz {
            let contract = request
                .qualification
                .retained_contract
                .as_ref()
                .ok_or_else(|| {
                    PortcoveError::verification("native Mac bundle lost its retained catalog")
                })?;
            let catalog = contract.catalog(&request.port_id)?;
            crate::package_layout::native_mac_bundle_root(
                &payload_root,
                catalog.port(&request.port_id)?,
                request.qualification.platform,
            )?
        } else {
            payload_root
        };
        if request.qualification.managed_shared_preferences.is_some() {
            let catalog = request
                .qualification
                .retained_contract
                .as_ref()
                .ok_or_else(|| {
                    PortcoveError::verification("shared scope lost its retained catalog")
                })?
                .catalog(&request.port_id)?;
            crate::managed_shared_preferences::prepare_owned_saves(
                catalog.port(&request.port_id)?,
                &payload_root,
            )?;
        }
        normalize_standalone_appimage(&payload_root, &artifact, &request.qualification)?;
        request.qualification.shipped_settings_defaults.clear();
        request.qualification.shipped_settings_capture_gaps.clear();
        let mut package_shape = None;
        if let Some(contract) = &request.qualification.retained_contract {
            let catalog = contract.catalog(&request.port_id)?;
            let port = catalog.port(&request.port_id)?;
            if !crate::native_external_profile::openmohaa::matches_asset(
                port,
                request.qualification.platform,
                &artifact.asset_name,
            ) {
                return Err(PortcoveError::verification(
                    "OpenMoHAA archive differs from its retained Unix package selector",
                ));
            }
            if !crate::native_external_profile::openjk::matches_asset(
                port,
                request.qualification.platform,
                &artifact.asset_name,
            ) {
                return Err(PortcoveError::verification(
                    "OpenJK or OpenJO archive differs from its retained Unix package selector",
                ));
            }
            let platform = request.qualification.platform;
            if port.game_settings.is_some()
                && let Ok(selected) =
                    resolve_declared_executable(&payload_root, &request.qualification)
            {
                let settings_root = request
                    .qualification
                    .persistence_root(&payload_root, &selected);
                let captured = crate::game_settings::capture_shipped_settings(
                    port,
                    platform,
                    request.release.channel,
                    &request.release.version,
                    &artifact.sha256,
                    &settings_root,
                );
                request.qualification.shipped_settings_defaults = captured.defaults;
                request.qualification.shipped_settings_capture_gaps = captured.gaps;
            }
            let grant_before_layout =
                crate::package_layout::grant_precedes_layout_check(port, platform);
            if grant_before_layout {
                grant_declared_executable(&payload_root, &request.qualification)?;
            }
            let portable_data_name = crate::native_portable_data::directory_name(port, platform);
            let openmohaa_unix =
                crate::native_external_profile::openmohaa::requires_zip(port, platform);
            if portable_data_name.is_none() && !openmohaa_unix {
                crate::package_layout::require_reviewed_layout(
                    port,
                    platform,
                    &payload_root,
                    None,
                    request
                        .qualification
                        .acquisition
                        .as_ref()
                        .map(|proof| (proof, &artifact)),
                )?;
            }
            if port.release.grant_declared_executable && !grant_before_layout {
                grant_declared_executable(&payload_root, &request.qualification)?;
            }
            // OpenMoHAA ships the reviewed Unix programs without execute bits.
            // Verify and grant only this title's launcher and engine before
            // comparing shape. Both existing layout checks still see the
            // prepared programs, and no adapter data has been added yet.
            crate::native_external_profile::openmohaa::prepare_package(
                port,
                platform,
                &payload_root,
            )?;
            // Compare the upstream package before an adapter adds content.
            let shape =
                self.package_shape_record(port, &request.qualification, &payload_root, &artifact);
            if crate::package_shape::withholds_release(&shape.verdict)
                && let Some(capability) =
                    crate::package_shape::selected_enforcement_capability(&catalog, port)?
            {
                if let Err(error) = crate::package_shape::withheld::record(
                    &self.library,
                    port,
                    platform,
                    &request.release,
                    capability,
                    &shape,
                ) {
                    tracing::warn!(%error, port_id = %port.id, "could not retain package shape refusal");
                }
                return Err(crate::package_shape::withheld::refusal(
                    port,
                    &request.release,
                    &shape.verdict,
                ));
            }
            package_shape = Some(shape);
            if platform == Platform::LinuxX86_64
                && let Some(library) = port.linux_packaged_library.as_deref()
            {
                let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
                let working = request.qualification.runtime_root(&payload_root, &selected);
                let sibling = working.join(library);
                refuse_symlink_path_within(&payload_root, &sibling, "packaged Linux library")?;
                if selected.parent() != Some(working.as_path())
                    || !crate::permissions::is_platform_binary(&selected, platform)?
                    || !crate::package_layout::is_elf_shared_library(
                        &mut crate::external_runtime::open_single_link_file(&sibling)?,
                    )?
                {
                    return Err(PortcoveError::verification(
                        "the package needs its Linux x86-64 player and sibling library beside it",
                    ));
                }
                let private = working.join(LINUX_PACKAGED_LIBRARY_DIRECTORY);
                fs::create_dir(&private)?;
                fs::rename(&sibling, private.join(library))?;
            }
            if port.external_profile_policy == Some(crate::ExternalProfilePolicy::RecompDirectV1) {
                let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
                let working_directory =
                    request.qualification.runtime_root(&payload_root, &selected);
                crate::native_external_profile::recomp_direct::require_default_profile(
                    &working_directory,
                )?;
            }
            if openmohaa_unix {
                crate::package_layout::require_reviewed_layout(
                    port,
                    platform,
                    &payload_root,
                    None,
                    request
                        .qualification
                        .acquisition
                        .as_ref()
                        .map(|proof| (proof, &artifact)),
                )?;
            }
            if crate::native_external_profile::archive_siblings::requires_archive(
                port,
                request.qualification.platform,
            ) {
                if !crate::native_external_profile::archive_siblings::matches_asset(
                    port,
                    request.qualification.platform,
                    &artifact.asset_name,
                ) {
                    return Err(PortcoveError::verification(
                        "the archive differs from its retained upstream package selector",
                    ));
                }
                let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
                crate::native_external_profile::archive_siblings::require_payload(
                    &selected,
                    request.qualification.platform,
                    &|| operation.checkpoint(),
                )?;
            }
            if let Some(
                policy @ (crate::ExternalProfilePolicy::CorsixthLinuxV1
                | crate::ExternalProfilePolicy::OpenlocoUnixV1
                | crate::ExternalProfilePolicy::OpenomfLinuxV1),
            ) = port.external_profile_policy
                && crate::native_external_profile::applies_to(
                    policy,
                    request.qualification.platform,
                )
            {
                if !crate::native_external_profile::profile_siblings::matches_openloco_zip(
                    port,
                    request.qualification.platform,
                    &artifact.asset_name,
                ) {
                    return Err(PortcoveError::verification(
                        "OpenLoco archive differs from its retained Mac package selector",
                    ));
                }
                let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
                crate::native_external_profile::profile_siblings::require_payload(
                    &selected,
                    request.qualification.platform,
                )?;
            }
            if request.qualification.platform == Platform::LinuxX86_64
                && let Some(
                    policy @ (crate::ExternalProfilePolicy::IronwailLinuxV1
                    | crate::ExternalProfilePolicy::VkquakeLinuxV1),
                ) = port.external_profile_policy
            {
                if !crate::native_external_profile::quake_linux::matches_ironwail_tar(
                    port,
                    request.qualification.platform,
                    &artifact.asset_name,
                ) {
                    return Err(PortcoveError::verification(
                        "Ironwail archive differs from its retained Linux package selector",
                    ));
                }
                let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
                crate::native_external_profile::quake_linux::require_payload(&selected, policy)?;
            }
            if port.external_profile_policy
                == Some(crate::ExternalProfilePolicy::EndlessSkyDesktopV1)
            {
                let platform = request.qualification.platform;
                if !crate::native_external_profile::endless_sky::matches_asset(
                    port,
                    platform,
                    &artifact.asset_name,
                ) {
                    return Err(PortcoveError::verification(
                        "Endless Sky package differs from its reviewed portable release selector",
                    ));
                }
                if platform == Platform::LinuxX86_64 {
                    let selected =
                        resolve_declared_executable(&payload_root, &request.qualification)?;
                    crate::native_external_profile::profile_siblings::require_payload(
                        &selected, platform,
                    )?;
                }
            }
            require_declared_setup_program(
                port,
                &payload_root,
                &request.qualification,
                || -> Result<bool> {
                    Ok(replacement.is_some()
                        || crate::profile::active_install_id(
                            &self.library.connection()?,
                            &port.id,
                        )?
                        .is_some())
                },
            )?;
            crate::preparation::source::require_fresh_canonical_data(port, &self.library)?;
            if crate::preparation::source::native(port) {
                let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
                crate::preparation::source::require_pristine_package(
                    port,
                    &payload_root,
                    &selected,
                )?;
            }
            if port.windows_temp_directory.is_some() {
                let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
                crate::native_temp::require_pristine_package(
                    port,
                    request.qualification.platform,
                    &payload_root,
                    &selected,
                )?;
                crate::native_temp::require_canonical_data(port, &self.library)?;
            }
            if let Some(name) = portable_data_name {
                if !crate::native_portable_data::matches_archive(
                    port,
                    request.qualification.platform,
                    &artifact.asset_name,
                ) {
                    return Err(PortcoveError::verification(
                        "portable Linux archive differs from its retained package selector",
                    ));
                }
                let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
                let data = crate::native_portable_data::require_pristine_package(
                    &payload_root,
                    &selected,
                    name,
                )?;
                crate::package_layout::require_reviewed_layout(
                    port,
                    platform,
                    &payload_root,
                    Some(&data),
                    request
                        .qualification
                        .acquisition
                        .as_ref()
                        .map(|proof| (proof, &artifact)),
                )?;
            }
        }
        if let Some(runtime) = &request.qualification.runtime {
            let unpacked = lifecycle.operation_root.join("runtime");
            fs::create_dir_all(&unpacked)?;
            self.prepare_asset(
                AssetPreparation {
                    asset: &runtime.asset,
                    download: self.install_download(
                        lifecycle,
                        &lifecycle.operation_root.join("runtime.download"),
                    )?,
                    payload_root: &unpacked,
                    acquisition: None,
                    acquired: acquired
                        .map(|inputs| inputs.path(&runtime.asset))
                        .transpose()?,
                    requires_tar_xz: false,
                    reviewed_package_format: None,
                    tar_xz_allow_file_links: true,
                    unwrap_inner_archive: false,
                },
                operation,
                emit,
            )
            .await?;
            let source = unpacked.join(&runtime.archive_root);
            crate::runtime::require_executable(&source, runtime, request.qualification.platform)?;
            let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
            let destination = request
                .qualification
                .runtime_root(&payload_root, &selected)
                .join(&runtime.target_directory);
            crate::runtime::require_vacant(
                destination.parent().expect("runtime has parent"),
                &runtime.target_directory,
            )?;
            crate::durability::rename_noreplace(&source, &destination)?;
            operation.checkpoint()?;
        }
        if let Some(preparation) = request.managed.clone() {
            let toolchain = request.qualification.psx_toolchain(&request.port_id)?;
            if let Some((dependency, destination)) =
                crate::psx::missing_offline_webp(&payload_root)?
            {
                let download = lifecycle.operation_root.join("psx-libwebp.download");
                emit(operation.message(
                    "info",
                    "Downloading files needed to prepare the PlayStation game",
                ));
                self.download(&dependency, &download, operation, &mut |mut event| {
                    if let crate::OperationEventKind::Progress {
                        phase, phase_id, ..
                    } = &mut event.event
                    {
                        *phase = "psx-build-dependency-download".into();
                        *phase_id = Some(phase.clone());
                    }
                    emit(event);
                })
                .await?;
                let (sha256, size) = crate::adapter::hash_file_bounded_with_checkpoint(
                    &download,
                    dependency.size,
                    || operation.checkpoint(),
                )?;
                if sha256 != dependency.sha256 || size != dependency.size {
                    return Err(PortcoveError::verification(
                        "PS1 image decoder failed its pinned source verification",
                    ));
                }
                crate::durability::rename_noreplace(&download, &destination)?;
            }
            emit(operation.message("info", "Preparing and compiling PlayStation game data"));
            let managed_root = payload_root.clone();
            run_managed_install_worker(lifecycle, operation, move |checkpoint| {
                crate::psx::prepare_install(&managed_root, &preparation, &toolchain, &checkpoint)
            })
            .await?;
            operation.checkpoint()?;
        }
        if let Some((catalog, inputs)) = request.qualification.source_preparation.clone() {
            let source_root = payload_root.clone();
            let port = catalog.port(&request.port_id)?.clone();
            let selected = resolve_declared_executable(&payload_root, &request.qualification)?;
            let working = crate::adapter::launch_working_directory(
                &port,
                &payload_root,
                &selected,
                request.qualification.platform,
            )?;
            emit(operation.message("info", "Sealing the reviewed runtime originals"));
            run_managed_install_worker(lifecycle, operation, move |operation| {
                let quiesced = std::cell::Cell::new(true);
                let result = crate::preparation::source::materialize(
                    &catalog,
                    &port,
                    &inputs,
                    crate::preparation::source::MaterializationRoot {
                        payload: &source_root,
                        working: &working,
                        replace_prepared: false,
                    },
                    &|| operation.checkpoint(),
                    &quiesced,
                );
                (result, quiesced.get())
            })
            .await?;
        }
        let (manifest_sha256, selected_executable, runtime) = write_manifest_with_shape(
            &operation_id,
            &request.port_id,
            &request.release.version,
            &artifact,
            &request.qualification,
            &payload_root,
            package_shape,
        )?;
        let install = InstallRecord {
            id: operation_id,
            port_id: request.port_id.clone(),
            version: request.release.version.clone(),
            path: lifecycle.destination.clone(),
            channel: request.release.channel,
            installed_at: Library::now(),
            verified: true,
            staged: !request.activate,
            artifact,
            runtime,
            manifest_sha256,
            selected_executable,
        };
        check_retained_launch_destination(
            &InstallRecord {
                path: payload_root.clone(),
                ..install.clone()
            },
            &install.path,
        )?;
        if request.activate {
            crate::profile::require_default_retention_ready(
                &self.library,
                &self.library.connection()?,
                &install.port_id,
                &install.id,
            )?;
        }
        self.faults
            .check(LifecycleFaultPoint::InstallReadyToPublish)?;
        operation.begin_publication()?;
        lifecycle
            .record
            .prepare(install.clone(), &lifecycle.store)?;
        self.faults.check(LifecycleFaultPoint::InstallPrepared)?;
        self.require_acquisition(&request)?;
        if let Some(contract) = &request.qualification.retained_contract {
            let catalog = contract.catalog(&request.port_id)?;
            crate::preparation::source::require_fresh_canonical_data(
                catalog.port(&request.port_id)?,
                &self.library,
            )?;
        }
        if request.qualification.source_preparation.is_some() {
            let staged = InstallRecord {
                path: payload_root.clone(),
                ..install.clone()
            };
            crate::preparation::source::require_publication(&self.library, &staged, None)?;
        }

        fs::create_dir_all(
            lifecycle
                .destination
                .parent()
                .expect("version directory has a parent"),
        )?;
        if lifecycle.destination.exists() {
            return Err(PortcoveError::conflict(format!(
                "version {} was installed by another operation",
                request.release.version
            )));
        } else {
            crate::durability::rename_noreplace(&payload_root, &lifecycle.destination)?;
        }
        lifecycle
            .record
            .advance(LifecyclePhase::PayloadPublished, &lifecycle.store)?;
        self.faults.check(LifecycleFaultPoint::InstallPublished)?;
        self.require_acquisition(&request)?;
        if let Some(contract) = &request.qualification.retained_contract {
            let catalog = contract.catalog(&request.port_id)?;
            crate::preparation::source::require_fresh_canonical_data(
                catalog.port(&request.port_id)?,
                &self.library,
            )?;
        }
        if request.qualification.source_preparation.is_some() {
            crate::preparation::source::require_publication(&self.library, &install, None)?;
        }

        if let Some(replacement) = replacement {
            (replacement.prepare_activation)(&install)?;
            self.verify_critical(&install, &request.qualification)?;
            self.require_acquisition(&request)?;
            self.library
                .register_install_replacing_external(&install, replacement.expected_row_sha256)?;
        } else {
            self.library.register_install(&install, request.activate)?;
        }
        lifecycle
            .record
            .advance(LifecyclePhase::MetadataCommitted, &lifecycle.store)?;
        self.faults
            .check(LifecycleFaultPoint::InstallMetadataCommitted)?;
        let cleanup = (|| -> Result<()> {
            #[cfg(windows)]
            if lifecycle.record.port_id == "cvlod-recomp"
                && lifecycle.record.preparation_process_quiesced.is_some()
            {
                crate::legacy_cartridge_cleanup::unlink_published_private_wininet_junction(
                    &self.library,
                    &lifecycle.record,
                    &lifecycle.operation_root,
                )?;
            }
            fs::remove_dir_all(&lifecycle.operation_root)?;
            Ok(())
        })();
        if let Err(error) = cleanup {
            lifecycle
                .record
                .retain_cleanup(error.to_string(), &lifecycle.store)?;
            return Ok(install);
        }
        lifecycle.store.remove(&lifecycle.record.id)?;
        Ok(install)
    }

    async fn acquire_asset_bytes<F>(
        &self,
        asset: &ReleaseAsset,
        download: DownloadTarget<'_>,
        operation: &OperationCoordinator,
        emit: &mut F,
        acquisition: Option<AssetAcquisition<'_>>,
        acquired: Option<&Path>,
    ) -> Result<(ArtifactIdentity, Option<crate::curated_cache::CacheWorker>)>
    where
        F: FnMut(OperationEvent),
    {
        let download_path = download.path;
        let scope = acquisition.as_ref().map(|acquisition| acquisition.scope);
        let curated = acquisition
            .as_ref()
            .filter(|acquisition| acquisition.curated)
            .map(|acquisition| acquisition.scope);
        let cache_worker = curated.map(|scope| {
            #[allow(unused_mut)]
            let mut worker = crate::curated_cache::CacheWorker::new(scope, asset, operation);
            #[cfg(test)]
            {
                worker.hook = self.cache_worker_test_hook.clone();
            }
            worker
        });
        let restored = match cache_worker.as_ref().filter(|_| acquired.is_none()) {
            Some(worker) => worker.restore(download_path).await?,
            None => false,
        };
        if let Some(source) = acquired {
            let source = source.to_path_buf();
            let destination = download_path.to_path_buf();
            let expected = asset.clone();
            let operation = operation.clone();
            let faults = self.faults.clone();
            tokio::task::spawn_blocking(move || {
                faults.check(LifecycleFaultPoint::UpdateArchiveCopyStarted)?;
                crate::service::game_update_acquisition::copy_archive(
                    &source,
                    &destination,
                    &expected,
                    &operation,
                )
            })
            .await
            .map_err(|error| PortcoveError::install(error.to_string()))??;
        } else if !restored {
            match scope {
                Some(scope) => {
                    let upstream = self
                        .download_scoped(asset, download, operation, emit, Some(scope))
                        .await;
                    let record = acquisition
                        .as_ref()
                        .and_then(|acquisition| acquisition.record.as_ref())
                        .filter(|record| !record.preserved_locations.is_empty());
                    match (upstream, record) {
                        (Ok(()), _) => {}
                        (Err(error), Some(record))
                            if error.upstream_failure()
                                == crate::failure::UpstreamFailure::Unavailable =>
                        {
                            self.download_preserved(
                                asset, record, download, operation, emit, scope, error,
                            )
                            .await?;
                        }
                        (Err(error), _) => return Err(error),
                    }
                }
                None => {
                    self.download_scoped(asset, download, operation, emit, None)
                        .await?
                }
            }
        }
        let (actual_hash, actual_size) = if curated.is_some() {
            let identity = crate::adapter::hash_file_bounded_with_checkpoint(
                download_path,
                asset.size,
                || operation.checkpoint(),
            )?;
            validate_download_size(identity.1, asset.size)?;
            identity
        } else {
            crate::adapter::hash_file_with_checkpoint(download_path, || operation.checkpoint())?
        };
        if !actual_hash.eq_ignore_ascii_case(&asset.sha256) {
            let refusal =
                PortcoveError::verification("downloaded asset failed SHA-256 verification")
                    .detail("asset", &asset.name)
                    .detail("expected", &asset.sha256)
                    .detail("actual", &actual_hash);
            if acquired.is_none()
                && !restored
                && let Some(worker) = &cache_worker
            {
                return Err(worker
                    .quarantine_download(download_path, &actual_hash, refusal)
                    .await);
            }
            return Err(refusal);
        }
        emit(operation.message("info", format!("Download checksum matches: {}", asset.name)));
        Ok((
            ArtifactIdentity {
                asset_name: asset.name.clone(),
                sha256: actual_hash.to_ascii_lowercase(),
                size: actual_size,
            },
            cache_worker,
        ))
    }

    /// Tries each preserved location in record order after the upstream was
    /// classified unavailable. Holds and scope are rechecked before every
    /// attempt; the caller's bounded SHA-256 verifier still decides acceptance,
    /// so a location can never supply different accepted bytes.
    #[allow(clippy::too_many_arguments)]
    async fn download_preserved<F>(
        &self,
        asset: &ReleaseAsset,
        record: &crate::curated_acquisition::CuratedAcquisitionRecord,
        download: DownloadTarget<'_>,
        operation: &OperationCoordinator,
        emit: &mut F,
        scope: &crate::DefinitionAcquisitionScope,
        upstream: PortcoveError,
    ) -> Result<()>
    where
        F: FnMut(OperationEvent),
    {
        let mut attempts = 0_usize;
        for location in &record.preserved_locations {
            operation.checkpoint()?;
            match std::fs::remove_file(download.path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            crate::definition_repository::publisher_policy::require_curated_artifact_operation(
                &scope.library.connection()?,
                scope.repository_id,
                record,
                crate::definition_repository::publisher_policy::CuratedArtifactOperation::Acquisition,
            )?;
            let alternate = ReleaseAsset {
                url: crate::curated_acquisition::transport_url(scope, location)?,
                ..asset.clone()
            };
            attempts += 1;
            emit(operation.message(
                "info",
                format!(
                    "The original download is unavailable. Trying preserved location {attempts} of {} for {}.",
                    record.preserved_locations.len(),
                    asset.name
                ),
            ));
            match self
                .download_scoped(&alternate, download, operation, emit, Some(scope))
                .await
            {
                Ok(()) => return Ok(()),
                Err(error)
                    if error.upstream_failure() == crate::failure::UpstreamFailure::Unavailable => {
                }
                Err(error) => return Err(error),
            }
        }
        Err(upstream.detail("preserved_attempts", attempts.to_string()))
    }

    async fn prepare_asset<F>(
        &self,
        input: AssetPreparation<'_>,
        operation: &OperationCoordinator,
        emit: &mut F,
    ) -> Result<ArtifactIdentity>
    where
        F: FnMut(OperationEvent),
    {
        let AssetPreparation {
            asset,
            download,
            payload_root,
            acquisition,
            acquired,
            requires_tar_xz,
            reviewed_package_format,
            tar_xz_allow_file_links,
            unwrap_inner_archive,
        } = input;
        let download_path = download.path;
        let (artifact, cache_worker) = self
            .acquire_asset_bytes(asset, download, operation, emit, acquisition, acquired)
            .await?;
        let asset_name = asset.name.clone();
        let extraction_path = download_path.to_path_buf();
        let extraction_root = payload_root.to_path_buf();
        let expected_size = asset.size;
        let extraction_operation = operation.clone();
        #[cfg(test)]
        let archive_worker_test_hook = self.archive_worker_test_hook.clone();
        let worker = tokio::task::spawn_blocking(move || {
            let checkpoint = || {
                #[cfg(test)]
                if let Some(hook) = &archive_worker_test_hook {
                    (hook.checkpoint)()?;
                }
                extraction_operation.checkpoint()
            };
            let result = if let Some(format) = reviewed_package_format {
                crate::archive::extract_reviewed_package(
                    &extraction_path,
                    &extraction_root,
                    &asset_name,
                    expected_size,
                    format,
                    false,
                    &checkpoint,
                )
            } else if requires_tar_xz {
                extract_tar_xz_with_checkpoint(
                    &extraction_path,
                    &extraction_root,
                    expected_size,
                    tar_xz_allow_file_links,
                    &checkpoint,
                )
            } else {
                extract_asset(
                    &extraction_path,
                    &extraction_root,
                    &asset_name,
                    expected_size,
                    unwrap_inner_archive,
                    &checkpoint,
                )
            };
            #[cfg(test)]
            if let Some(hook) = &archive_worker_test_hook {
                hook.finished
                    .store(true, std::sync::atomic::Ordering::SeqCst);
            }
            result
        });
        #[cfg(test)]
        let worker = {
            let mut worker = worker;
            let hook = self.archive_worker_test_hook.as_ref();
            std::future::poll_fn(move |context| {
                let observed = std::future::Future::poll(std::pin::Pin::new(&mut worker), context);
                if observed.is_pending()
                    && let Some(hook) = hook
                {
                    hook.pending_joins
                        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                observed
            })
        };
        worker
            .await
            .map_err(|error| PortcoveError::install(error.to_string()))??;
        operation.checkpoint()?;
        if let Some(worker) = cache_worker {
            let retained = worker.retain(download_path).await?;
            emit(operation.message(
                "info",
                if retained {
                    "Verified curated artifact cache retained"
                } else {
                    "Verified artifact acquired; cache capacity unavailable"
                },
            ));
        }
        Ok(artifact)
    }

    async fn download<F>(
        &self,
        asset: &ReleaseAsset,
        destination: &Path,
        operation: &OperationCoordinator,
        emit: &mut F,
    ) -> Result<()>
    where
        F: FnMut(OperationEvent),
    {
        self.download_scoped(
            asset,
            DownloadTarget::private(destination),
            operation,
            emit,
            None,
        )
        .await
    }

    fn install_download<'a>(
        &self,
        lifecycle: &'a InstallLifecycle,
        path: &'a Path,
    ) -> Result<DownloadTarget<'a>> {
        if path.parent() != Some(lifecycle.operation_root.as_path()) {
            return Err(PortcoveError::state(
                "release download is outside its private install staging",
            ));
        }
        // The install already checked destination capacity. Revalidate the
        // owned staging before allowing the library store to publish into it.
        crate::output_root::validate_staging_path(
            &self.library,
            &lifecycle.record.port_id,
            &lifecycle.record.id,
            &lifecycle.operation_root,
        )?;
        Ok(DownloadTarget {
            path,
            install_owner: Some((&lifecycle.record.port_id, &lifecycle.record.id)),
        })
    }

    async fn download_scoped<F>(
        &self,
        asset: &ReleaseAsset,
        download: DownloadTarget<'_>,
        operation: &OperationCoordinator,
        emit: &mut F,
        scope: Option<&crate::DefinitionAcquisitionScope>,
    ) -> Result<()>
    where
        F: FnMut(OperationEvent),
    {
        #[cfg(test)]
        let forge_fixture_asset = if let Some(scope) =
            scope.filter(|scope| scope.forge.is_some() && scope.fixture_origin.is_some())
        {
            scope.require_asset_url(&asset.url)?;
            let canonical = reqwest::Url::parse(&asset.url)
                .map_err(|_| PortcoveError::verification("invalid forge fixture artifact URL"))?;
            crate::reviewed_forge::fixture_destination(scope, &canonical)?.map(|url| ReleaseAsset {
                url: url.into(),
                ..asset.clone()
            })
        } else {
            None
        };
        let client = match scope {
            Some(scope) => {
                scope.require_current()?;
                scope.require_asset_url(&asset.url)?;
                let builder = if scope.forge.is_some() {
                    crate::reviewed_forge::public_transport(reqwest::Client::builder())
                } else {
                    reqwest::Client::builder()
                };
                #[cfg(test)]
                let builder = if forge_fixture_asset.is_some() {
                    reqwest::Client::builder().no_proxy()
                } else {
                    builder
                };
                builder
                    .user_agent(concat!("Portcove/", env!("CARGO_PKG_VERSION")))
                    .connect_timeout(self.network_bounds.0)
                    .read_timeout(self.network_bounds.1)
                    .redirect(scope.redirect_policy())
                    .build()
                    .map_err(|error| PortcoveError::network(error.to_string()))?
            }
            None => match self.client.get() {
                Some(client) => client.clone(),
                None => {
                    let client = download_client(self.network_bounds.0, self.network_bounds.1)?;
                    self.client.get_or_init(|| client).clone()
                }
            },
        };
        // The library store checks its own capacity. The caller still verifies
        // the complete archive after it reaches private install staging.
        let partials = partial_download::PartialDownloads::new(
            self.library.downloads_dir().join(PARTIAL_DOWNLOADS_DIR),
        );
        let retained = if let Some((port_id, operation_id)) = download.install_owner {
            let library = self.library.clone();
            let (port_id, operation_id) = (port_id.to_owned(), operation_id.to_owned());
            let staging = download
                .path
                .parent()
                .ok_or_else(|| PortcoveError::state("install download is missing its staging"))?
                .to_path_buf();
            Some(transfer::RetainedDownload {
                store: &partials,
                validate_publication: Some(Box::new(move || {
                    crate::output_root::validate_staging_path(
                        &library,
                        &port_id,
                        &operation_id,
                        &staging,
                    )
                })),
            })
        } else {
            self.is_library_staged(download.path)
                .then_some(transfer::RetainedDownload::private(&partials))
        };
        #[cfg(test)]
        let asset = forge_fixture_asset.as_ref().unwrap_or(asset);
        transfer::download_resuming(
            &client,
            asset,
            download.path,
            operation,
            emit,
            transfer::RESUME_POLICY,
            retained,
        )
        .await
    }

    fn is_library_staged(&self, destination: &Path) -> bool {
        destination
            .parent()
            .and_then(|parent| fs::canonicalize(parent).ok())
            .zip(fs::canonicalize(self.library.root()).ok())
            .is_some_and(|(parent, root)| parent.starts_with(root))
    }

    /// The PSX acquisition lock serializes access to this store through the
    /// final move to private staging. Ordinary release downloads cannot sweep it.
    pub(crate) async fn download_psx_toolchain<F>(
        &self,
        asset: &ReleaseAsset,
        destination: &Path,
        operation: &OperationCoordinator,
        emit: &mut F,
    ) -> Result<()>
    where
        F: FnMut(OperationEvent),
    {
        let client = download_client(self.network_bounds.0, self.network_bounds.1)?;
        let partials = partial_download::PartialDownloads::new(
            self.library
                .downloads_dir()
                .join("psx-toolchain-partial-v1"),
        );
        transfer::download_resuming(
            &client,
            asset,
            destination,
            operation,
            emit,
            transfer::RESUME_POLICY,
            self.is_library_staged(destination)
                .then_some(transfer::RetainedDownload::private(&partials)),
        )
        .await
    }

    /// Shared bounded byte transfer; callers supply a provider-constrained
    /// client and still own checksum verification and publication policy.
    ///
    /// Contract: a non-empty `asset.sha256` promises that the caller verifies
    /// the complete file against it before use. Only then may a dropped body
    /// continue with `Range`; an empty digest makes every retry start over.
    pub(crate) async fn download_with_client<F>(
        client: &reqwest::Client,
        asset: &ReleaseAsset,
        destination: &Path,
        operation: &OperationCoordinator,
        emit: &mut F,
    ) -> Result<()>
    where
        F: FnMut(OperationEvent),
    {
        transfer::download(
            client,
            asset,
            destination,
            operation,
            emit,
            transfer::RESUME_POLICY,
        )
        .await
    }

    pub fn verify(&self, install: &InstallRecord) -> Result<VerificationReport> {
        self.verify_with_metadata(install, &[], &[], false)
    }

    /// Read small immutable metadata only through the registered manifest identity.
    pub(crate) fn read_verified_member(
        &self,
        install: &InstallRecord,
        relative: &str,
        limit: u64,
    ) -> Result<Vec<u8>> {
        let member = immutable_member(install, relative)?;
        let bytes =
            crate::path::read_bounded_regular(&manifest_member(&install.path, relative)?, limit)?;
        if bytes.len() as u64 != member.size
            || crate::signed_catalog::digest(&bytes) != member.sha256
        {
            return Err(PortcoveError::verification(
                "prepared metadata differs from its admitted manifest",
            ));
        }
        Ok(bytes)
    }

    pub(crate) fn verify_recorded_member(
        &self,
        install: &InstallRecord,
        path: &Path,
    ) -> Result<()> {
        let relative = manifest_relative(&install.path, path)?;
        let member = immutable_member(install, &relative)?;
        let path = manifest_member(&install.path, &relative)?;
        if !is_regular_file_without_symlink(&path) {
            return Err(PortcoveError::verification(
                "prepared output is not a regular file",
            ));
        }
        let (sha256, size) = hash_file(&path)?;
        if size != member.size || sha256 != member.sha256 {
            return Err(PortcoveError::verification(
                "prepared output differs from its admitted manifest",
            ));
        }
        Ok(())
    }

    pub(crate) fn verify_managed(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
    ) -> Result<VerificationReport> {
        Ok(self.verify_managed_with_unknown(install, qualification)?.0)
    }

    /// Player-facing verification can recognize scoped runtime output without
    /// changing the installed data contract or permission to replace any file.
    pub(crate) fn verify_player_install(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
    ) -> Result<VerificationReport> {
        let (mut report, mut unknown) = self.verify_managed_with_unknown(install, qualification)?;
        if let Some(cache) = reviewed_g_diffuser_cache(install, qualification.platform) {
            let executable = install.path.join(&install.selected_executable);
            let working = executable.parent().ok_or_else(|| {
                PortcoveError::verification("installed G-Diffuser executable has no parent")
            })?;
            for name in [cache, "imgui.ini"] {
                let candidate = working.join(name);
                let relative = manifest_relative(&install.path, &candidate)?;
                if unknown.contains(&relative)
                    && crate::external_runtime::open_single_link_file(&candidate).is_ok()
                    && !crate::package_layout::is_unknown_file_hazard(&candidate)?
                {
                    unknown.retain(|entry| entry != &relative);
                }
            }
            report.valid = report.failures.is_empty() && unknown.is_empty();
            report.unknown_file_count = unknown.len() as u64;
            report.unknown_files = unknown.into_iter().take(REPORTED_UNKNOWN_FILES).collect();
        }
        Ok(report)
    }

    /// Verification plus every unknown player-side file path, not only the
    /// report's bounded list.
    pub(crate) fn verify_managed_with_unknown(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
    ) -> Result<(VerificationReport, Vec<String>)> {
        self.verify_with_unknown(
            install,
            &qualification.generated_metadata_paths(install)?,
            &qualification.current_mutable_paths(install)?,
            qualification.strict_staged_source,
        )
    }

    pub(crate) fn verify_source_only_repair(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
        port: &PortDefinition,
    ) -> Result<VerificationReport> {
        if !crate::preparation::source::eligible(port) || crate::preparation::source::native(port) {
            return self.verify_managed(install, qualification);
        }
        self.require_curated_operation(
            install,
            crate::definition_repository::publisher_policy::CuratedArtifactOperation::LocalUse,
        )?;
        let working = qualification.runtime_root(
            &install.path,
            &install.path.join(&install.selected_executable),
        );
        let roots = crate::preparation::source::outputs(port)
            .into_iter()
            .map(|relative| working.join(relative))
            .collect::<Vec<_>>();
        let mut metadata = qualification.generated_metadata_paths(install)?;
        for path in staged_install_files(&install.path)? {
            if roots
                .iter()
                .any(|root| path == *root || path.starts_with(root))
            {
                metadata.push(manifest_relative(&install.path, &path)?);
            }
        }
        // The verifier still hashes every recorded member. Only declared
        // historical source extras are allowed before the reviewed private copy.
        let report = self.verify_with_metadata(
            install,
            &metadata,
            &qualification.current_mutable_paths(install)?,
            qualification.strict_staged_source,
        )?;
        Ok(report)
    }

    pub(crate) fn permits_additive_mutability(
        &self,
        install: &InstallRecord,
        retained: &InstallQualification,
        candidate: &InstallQualification,
    ) -> Result<bool> {
        let manifest = verified_manifest(install)?;
        let old = retained.current_mutable_paths(install)?;
        for path in candidate.current_mutable_paths(install)? {
            if old.contains(&path) {
                continue;
            }
            let prefix = format!("{path}/");
            if manifest
                .files
                .iter()
                .any(|file| file.path == path || file.path.starts_with(&prefix))
                || is_executable_companion_name(Path::new(&path), candidate.platform)
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(crate) fn owns_regaiden_graphics_exports(install: &InstallRecord) -> Result<bool> {
        if install.port_id != "resident-evil-gaiden-recomp" {
            return Ok(false);
        }
        regaiden_graphics_exports(install, &verified_manifest(install)?)
    }

    pub(crate) fn require_mutability_file_shapes(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
        persistent: &[&str],
        runtime: &[&str],
    ) -> Result<()> {
        let selected = install.path.join(&install.selected_executable);
        let persistent_root = qualification.persistence_root(&install.path, &selected);
        let runtime_root = qualification.runtime_root(&install.path, &selected);
        for relative in persistent {
            require_optional_mutable_file(&manifest_member(&persistent_root, relative)?)?;
            require_optional_mutable_file(&manifest_member(
                &self.library.user_dir(&install.port_id),
                relative,
            )?)?;
        }
        for relative in runtime {
            require_optional_mutable_file(&manifest_member(&runtime_root, relative)?)?;
        }
        Ok(())
    }

    fn verify_with_metadata(
        &self,
        install: &InstallRecord,
        generated_metadata: &[String],
        current_mutable_paths: &[String],
        staged_fallback: bool,
    ) -> Result<VerificationReport> {
        Ok(self
            .verify_with_unknown(
                install,
                generated_metadata,
                current_mutable_paths,
                staged_fallback,
            )?
            .0)
    }

    fn verify_with_unknown(
        &self,
        install: &InstallRecord,
        generated_metadata: &[String],
        current_mutable_paths: &[String],
        staged_fallback: bool,
    ) -> Result<(VerificationReport, Vec<String>)> {
        let manifest = verified_manifest(install)?;
        let strict_staged = full_immutable_integrity(&manifest, install, staged_fallback)?;
        let graphics_exports = regaiden_graphics_exports(install, &manifest)?;
        let psx_metadata = manifest
            .retained_contract
            .as_ref()
            .map(|contract| -> Result<bool> {
                Ok(crate::persistence::requires_restore_receipt(
                    contract.catalog(&install.port_id)?.port(&install.port_id)?,
                ))
            })
            .transpose()?
            .unwrap_or(false);
        let staged_candidates = if strict_staged {
            Some(staged_install_files(&install.path)?)
        } else {
            None
        };
        let mut failures = Vec::new();
        let mut unknown = Vec::new();
        failures.extend(mutable_file_pattern_failures(&install.path, &manifest)?);
        for file in &manifest.files {
            let candidate = manifest_member(&install.path, &file.path)?;
            if strict_staged {
                require_staged_path(&install.path, &candidate)?;
            }
            if !is_regular_file_without_symlink(&candidate) {
                failures.push(format!("missing: {}", file.path));
                continue;
            }
            let (sha256, size) = hash_file(&candidate)?;
            if size != file.size || sha256 != file.sha256 {
                failures.push(format!("changed: {}", file.path));
            } else if manifest.schema_version >= 5
                && crate::permissions::executable_intent(&candidate)? != file.executable
            {
                failures.push(format!("permissions changed: {}", file.path));
            }
        }
        let expected = manifest
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let candidates = match staged_candidates {
            Some(files) => files,
            None => walk_files(&install.path)?,
        };
        let electron = electron_resources(&manifest);
        for candidate in candidates {
            let relative = manifest_relative(&install.path, &candidate)?;
            if relative == ".portcove-manifest.json"
                || relative == ".portcove-launched"
                || (psx_metadata && crate::service::psx_data_metadata_name(&relative))
                || generated_metadata.contains(&relative)
                || manifest
                    .mutable_file_patterns
                    .iter()
                    .any(|pattern| pattern.matches(&relative))
                || manifest
                    .mutable_paths
                    .iter()
                    .any(|mutable| relative_is_within(&relative, mutable))
            {
                continue;
            }
            if current_mutable_paths
                .iter()
                .any(|mutable| relative_is_within(&relative, mutable))
                || (graphics_exports
                    && Path::new(&relative)
                        .starts_with(crate::managed_shared_preferences::GRAPHICS_EXPORTS))
            {
                let executable = install.path.join(&manifest.selected_executable);
                let platform = manifest.platform.unwrap_or(Platform::current()?);
                if (strict_staged && is_executable_member(&candidate, platform)?)
                    || is_executable_companion(&candidate, &executable, platform)?
                {
                    failures.push(format!("unexpected launch-sensitive file: {relative}"));
                }
                continue;
            }
            if !expected.contains(relative.as_str()) {
                // Both inventories list only regular files: the strict walk
                // refuses links and other objects, the legacy walk skips them.
                if electron.as_deref().is_some_and(|resources| {
                    relative_is_within(
                        &relative.to_ascii_lowercase(),
                        &resources.to_ascii_lowercase(),
                    )
                }) || crate::package_layout::is_unknown_file_hazard(&candidate)?
                {
                    failures.push(format!("unexpected: {relative}"));
                } else {
                    unknown.push(relative);
                }
            }
        }
        unknown.sort();
        Ok((
            VerificationReport {
                install_id: install.id.clone(),
                checked_files: manifest.files.len() as u64,
                valid: failures.is_empty() && unknown.is_empty(),
                failures,
                unknown_file_count: unknown.len() as u64,
                unknown_files: unknown
                    .iter()
                    .take(REPORTED_UNKNOWN_FILES)
                    .cloned()
                    .collect(),
            },
            unknown,
        ))
    }

    pub(crate) fn require_curated_operation(
        &self,
        install: &InstallRecord,
        operation: crate::definition_repository::publisher_policy::CuratedArtifactOperation,
    ) -> Result<()> {
        let manifest = verified_manifest(install)?;
        self.require_curated_manifest_operation(install, &manifest, operation)
    }

    fn require_curated_manifest_operation(
        &self,
        install: &InstallRecord,
        manifest: &InstallManifest,
        operation: crate::definition_repository::publisher_policy::CuratedArtifactOperation,
    ) -> Result<()> {
        if let Some((repository_id, record)) = self.curated_manifest_identity(install, manifest)? {
            crate::definition_repository::publisher_policy::require_curated_artifact_operation(
                &self.library.connection()?,
                repository_id,
                &record,
                operation,
            )?;
        }
        Ok(())
    }

    pub(crate) fn assess_curated_operation(
        &self,
        install: &InstallRecord,
        operation: crate::definition_repository::publisher_policy::CuratedArtifactOperation,
    ) -> Result<crate::DefinitionEligibility> {
        let manifest = verified_manifest(install)?;
        if let Some((repository_id, record)) = self.curated_manifest_identity(install, &manifest)? {
            return crate::definition_repository::publisher_policy::assess_curated_artifact_operation(
                &self.library.connection()?, repository_id, &record, operation,
            );
        }
        Ok(crate::DefinitionEligibility {
            outcome: crate::DefinitionEligibilityOutcome::Eligible,
            reason: crate::DefinitionEligibilityReason::MandatoryChecksPassed,
        })
    }

    fn curated_manifest_identity(
        &self,
        install: &InstallRecord,
        manifest: &InstallManifest,
    ) -> Result<Option<(u64, crate::CuratedAcquisitionRecord)>> {
        if let Some(contract) = &manifest.retained_contract {
            let catalog = contract.catalog(&install.port_id)?;
            let platform = manifest.platform.ok_or_else(|| {
                PortcoveError::state("retained artifact has no manifest platform")
            })?;
            if let Some(record) = catalog
                .port(&install.port_id)?
                .release
                .curated
                .get(&platform)
            {
                if record.filename != install.artifact.asset_name
                    || record.sha256 != install.artifact.sha256
                    || record.size != install.artifact.size
                {
                    return Err(PortcoveError::verification(
                        "retained install differs from its exact curated artifact",
                    ));
                }
                let connection = self.library.connection()?;
                let repository_id = crate::curated_acquisition::repository_for_retained_record(
                    &connection,
                    record,
                )?;
                return Ok(Some((repository_id, record.clone())));
            }
        }
        Ok(None)
    }

    /// Executable trust before launch and pointer changes. A full-integrity
    /// runtime holds only on hazards (#5359): unknown player-side files may
    /// stay, except loader-relevant configuration beside the executable
    /// (PCV-REAUD-003), which launch keeps rejecting.
    pub(crate) fn verify_critical(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
    ) -> Result<PathBuf> {
        self.verify_critical_for(install, qualification, CriticalCheck::Launch)
    }

    pub(crate) fn bind_linux_packaged_library(
        &self,
        install: &InstallRecord,
        library: &str,
        spec: &mut crate::LaunchSpec,
        checkpoint: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        let manifest = verified_manifest(install)?;
        let directory = &spec.working_directory;
        if manifest.platform != Some(Platform::LinuxX86_64)
            || manifest.retained_contract.is_none()
            || !directory.is_absolute()
            || spec.executable.parent() != Some(directory)
            || !directory.starts_with(&install.path)
        {
            return Err(PortcoveError::verification(
                "packaged Linux libraries require the verified executable directory",
            ));
        }
        let directory = directory.join(LINUX_PACKAGED_LIBRARY_DIRECTORY);
        let path = directory.join(library);
        refuse_symlink_path_within(&install.path, &path, "packaged Linux library")?;
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() || entry.file_name() != library {
                return Err(PortcoveError::verification(
                    "the packaged Linux library directory contains an unexpected file or folder",
                ));
            }
        }
        let relative = manifest_relative(&install.path, &path)?;
        let recorded = manifest
            .files
            .iter()
            .find(|file| file.path == relative)
            .filter(|_| !manifest_path_is_mutable(&manifest, &relative))
            .ok_or_else(|| PortcoveError::verification("the packaged Linux library is missing"))?;
        let mut digest = Sha256::new();
        let size = crate::external_runtime::stream_single_link_metadata(
            &path,
            recorded.size,
            checkpoint,
            &mut |bytes| {
                digest.update(bytes);
                Ok(())
            },
        )?;
        if size != recorded.size || hex::encode(digest.finalize()) != recorded.sha256 {
            return Err(PortcoveError::verification(
                "the packaged Linux library changed",
            ));
        }
        let directory = crate::path::unicode(&directory, "packaged Linux library directory")?;
        if directory.contains([':', ';', '$']) {
            return Err(PortcoveError::launch(
                "choose a library folder without colons, semicolons or dollar signs for this Linux package",
            ));
        }
        spec.environment.insert("LD_LIBRARY_PATH".into(), directory);
        spec.fixed_arguments_only = true;
        Ok(())
    }

    /// The same check before a managed update or version switch away from or
    /// back to this runtime (#5359 Tier 1). No process starts from it, so
    /// configuration beside the executable does not hold it either.
    pub(crate) fn verify_critical_for_replacement(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
    ) -> Result<PathBuf> {
        self.verify_critical_for(install, qualification, CriticalCheck::Replacement)
    }

    fn verify_critical_for(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
        check: CriticalCheck,
    ) -> Result<PathBuf> {
        check_retained_runtime_paths(install, &install.path)?;
        let manifest = verified_manifest(install)?;
        // Mutable verification projections may intentionally omit the retained
        // contract. Artifact authority comes from the authenticated manifest,
        // never from the caller's current or mutability-only projection.
        self.require_curated_manifest_operation(
            install,
            &manifest,
            crate::definition_repository::publisher_policy::CuratedArtifactOperation::LocalUse,
        )?;
        let full_integrity =
            full_immutable_integrity(&manifest, install, qualification.strict_staged_source)?;
        // Only a complete inventory can tell unknown files from hazards;
        // otherwise launch-sensitive companions beside the executable hold.
        let check = if full_integrity {
            check
        } else {
            CriticalCheck::Launch
        };
        if full_integrity {
            let report = self.verify_managed(install, qualification)?;
            if report.has_hazards() {
                return Err(PortcoveError::verification(format!(
                    "immutable install integrity failed for {}",
                    install.port_id,
                ))
                .detail("install_id", &install.id)
                .detail("failures", report.findings().join(", ")));
            }
        }
        let mut current_mutable = qualification.current_mutable_paths(install)?;
        current_mutable.extend(qualification.generated_metadata_paths(install)?);
        let mut failures = Vec::new();
        failures.extend(mutable_file_pattern_failures(&install.path, &manifest)?);
        if let Some(root) = &manifest.runtime_root {
            let critical = manifest
                .files
                .iter()
                .filter(|file| file.critical)
                .map(|file| file.path.as_str())
                .collect::<std::collections::HashSet<_>>();
            for path in walk_files(&install.path.join(root))? {
                let relative = manifest_relative(&install.path, &path)?;
                if !critical.contains(relative.as_str()) {
                    failures.push(format!("unexpected runtime file: {relative}"));
                }
            }
        }
        let executable = install.path.join(&install.selected_executable);
        if !executable.starts_with(&install.path) {
            return Err(PortcoveError::verification(
                "selected executable escaped or disappeared from its install",
            ));
        }
        refuse_symlink_path_within(&install.path, &executable, "selected executable")?;
        let platform = manifest.platform.unwrap_or(Platform::current()?);
        let expected = manifest
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let executable_directory = executable.parent().ok_or_else(|| {
            PortcoveError::verification("selected executable has no load-sensitive scope")
        })?;
        for entry in fs::read_dir(executable_directory)? {
            let entry = entry?;
            let candidate = entry.path();
            let relative = manifest_relative(&install.path, &candidate)?;
            if expected.contains(relative.as_str())
                || manifest_path_is_mutable(&manifest, &relative)
            {
                continue;
            }
            if current_mutable
                .iter()
                .any(|mutable| relative_is_within(&relative, mutable))
            {
                refuse_symlink_path_within(&install.path, &candidate, "current mutable path")?;
                let file_type = entry.file_type()?;
                if file_type.is_file()
                    && is_executable_companion(&candidate, &executable, platform)?
                {
                    failures.push(format!("unexpected launch-sensitive file: {relative}"));
                }
                continue;
            }
            let file_type = entry.file_type()?;
            let sensitive = match check {
                // New programs and libraries beside the executable, and only the
                // reviewed loader-read names (PCV-REAUD-003, narrowed #5359).
                CriticalCheck::Launch => {
                    (file_type.is_file()
                        && (is_executable_companion(&candidate, &executable, platform)?
                            || crate::package_layout::is_unknown_file_hazard(&candidate)?))
                        || ((file_type.is_file() || file_type.is_dir())
                            && is_loader_sensitive_name(&entry.file_name()))
                }
                CriticalCheck::Replacement => {
                    file_type.is_file()
                        && (is_executable_companion(&candidate, &executable, platform)?
                            || crate::package_layout::is_unknown_file_hazard(&candidate)?)
                }
            };
            if file_type.is_symlink() || sensitive {
                failures.push(format!("unexpected launch-sensitive file: {relative}"));
            }
        }
        // After the full-tree pass above, critical members whose identity
        // metadata is unchanged reuse the digest that pass just computed.
        let same_call = full_integrity.then(crate::adapter::preview_digest::PreviewScope::enter);
        for file in &manifest.files {
            let candidate = manifest_member(&install.path, &file.path)?;
            let adjacent_to_executable = candidate.parent() == executable.parent();
            let current_file_type = fs::symlink_metadata(&candidate)
                .ok()
                .map(|metadata| metadata.file_type());
            let recorded_or_current_companion = adjacent_to_executable
                && (file.executable
                    || current_file_type
                        .as_ref()
                        .is_some_and(std::fs::FileType::is_symlink)
                    || is_critical_companion_name(&candidate, platform)
                    || (current_file_type
                        .as_ref()
                        .is_some_and(std::fs::FileType::is_file)
                        && matches!(
                            platform,
                            Platform::LinuxX86_64 | Platform::MacosX86_64 | Platform::MacosAarch64
                        )
                        && crate::permissions::executable_intent(&candidate)?));
            if !file.critical && !recorded_or_current_companion {
                continue;
            }
            if !is_regular_file_without_symlink(&candidate) {
                failures.push(format!("missing: {}", file.path));
                continue;
            }
            let (sha256, size) = hash_file(&candidate)?;
            if size != file.size || sha256 != file.sha256 {
                failures.push(format!("changed: {}", file.path));
            } else if manifest.schema_version >= 5
                && crate::permissions::executable_intent(&candidate)? != file.executable
            {
                failures.push(format!("permissions changed: {}", file.path));
            }
        }
        drop(same_call);
        if !failures.is_empty() {
            return Err(PortcoveError::verification(format!(
                "critical install integrity failed for {}",
                install.port_id
            ))
            .detail("install_id", install.id.clone())
            .detail("failures", failures.join(", ")));
        }
        if let Some(platform) = manifest.platform {
            crate::permissions::require_platform_executable(
                &executable,
                platform,
                "selected executable",
            )?;
        }
        Ok(executable)
    }

    /// A restored local manifest cannot choose its own executable or mutable/critical policy.
    pub(crate) fn verify_import_contract(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
    ) -> Result<()> {
        check_retained_runtime_paths(install, &install.path)?;
        let manifest = verified_manifest(install)?;
        let mut qualification = qualification.clone();
        if manifest.retained_contract.as_ref().is_some_and(|contract| {
            contract.preparation_mode() == Some(crate::PreparationMode::Ghostship200Legacy)
        }) {
            qualification.critical_paths.extend([
                crate::preparation::RECEIPT_FILE.into(),
                "prepared-game-data/sm64.o2r".into(),
            ]);
        }
        if let Some(contract) = &manifest.retained_contract
            && contract.preparation_mode() == Some(crate::PreparationMode::SourceOnly)
        {
            let catalog = contract.catalog(&install.port_id)?;
            qualification
                .critical_paths
                .extend(crate::preparation::source::outputs(
                    catalog.port(&install.port_id)?,
                ));
            // Preserve the caller's checked mutability scope while consuming the
            // authenticated SourceOnly interpretation of outer receipts and originals.
            qualification.retained_contract = Some(contract.clone());
        }
        let selected = resolve_declared_executable(&install.path, &qualification)?;
        let (mut files, mutable_paths) = manifest_files(&install.path, &qualification, &selected)?;
        if manifest.schema_version < 5 {
            for file in &mut files {
                file.executable = false;
            }
        }
        let generated_metadata = qualification.generated_metadata_paths(install)?;
        let mut expected_mutable = manifest.mutable_paths.clone();
        expected_mutable.extend(generated_metadata.iter().cloned());
        expected_mutable.extend(qualification.current_mutable_paths(install)?);
        expected_mutable.sort();
        expected_mutable.dedup();
        let original_files: Vec<_> = manifest
            .files
            .iter()
            .filter(|file| file.critical || !generated_metadata.contains(&file.path))
            .collect();
        match (&qualification.runtime, &manifest.runtime) {
            (None, None) => {}
            (Some(required), Some(identity)) if required.same_layout(identity) => {
                let root = manifest_relative(
                    &install.path,
                    &qualification
                        .runtime_root(&install.path, &selected)
                        .join(&required.target_directory),
                )?;
                if manifest.runtime_root.as_ref() != Some(&root) {
                    return Err(PortcoveError::verification(
                        "imported runtime has a different working directory",
                    ));
                }
            }
            _ => {
                return Err(PortcoveError::verification(
                    "imported runtime does not match the current execution contract",
                ));
            }
        }
        if manifest_relative(&install.path, &selected)? != manifest.selected_executable
            || (manifest.schema_version >= 5
                && manifest.platform.as_ref() != Some(&qualification.platform))
            || mutable_paths != expected_mutable
            || qualification.file_patterns(&install.path, &selected)?
                != manifest.mutable_file_patterns
            || serde_json::to_value(files)? != serde_json::to_value(original_files)?
        {
            return Err(PortcoveError::verification(
                "imported application does not match the current platform executable and persistence contract",
            ).detail("install_id", &install.id));
        }
        Ok(())
    }

    pub(crate) fn create_manifest(
        &self,
        install_id: &str,
        port_id: &str,
        version: &str,
        artifact: &ArtifactIdentity,
        qualification: &InstallQualification,
        root: &Path,
    ) -> Result<(String, PathBuf, Option<RuntimeIdentity>)> {
        if let Some(contract) = &qualification.retained_contract {
            let catalog = contract.catalog(port_id)?;
            let port = catalog.port(port_id)?;
            if port.archive_data_compatibility_v1.is_some() {
                return Err(PortcoveError::unsupported(
                    "external-tree adoption cannot establish a managed archive's provider or player-data contract",
                ));
            }
            if crate::native_portable_data::directory_name(port, qualification.platform).is_some() {
                return Err(PortcoveError::unsupported(
                    "external-tree adoption cannot establish the managed Linux portable profile; keep the existing profile with its current player",
                ));
            }
            crate::preparation::source::require_fresh_canonical_data(port, &self.library)?;
            if crate::preparation::source::native(port) {
                let selected = resolve_declared_executable(root, qualification)?;
                crate::preparation::source::require_pristine_adoption(port, root, &selected)?;
            }
            if port.windows_temp_directory.is_some() {
                let selected = resolve_declared_executable(root, qualification)?;
                crate::native_temp::require_pristine_package(
                    port,
                    qualification.platform,
                    root,
                    &selected,
                )?;
                crate::native_temp::require_canonical_data(port, &self.library)?;
            }
        }
        let mut adopted = qualification.clone();
        adopted.runtime_origin = RuntimeOrigin::AdoptedTree;
        adopted.shipped_settings_defaults.clear();
        adopted.shipped_settings_capture_gaps.clear();
        adopted.retained_package_variant = None;
        adopted.retained_explicit_tag_commit = None;
        adopted.retained_github_artifact_identity = None;
        write_manifest(install_id, port_id, version, artifact, &adopted, root)
    }

    pub(crate) fn retained_catalog(
        &self,
        install: &InstallRecord,
    ) -> Result<Option<crate::Catalog>> {
        retained_catalog_for_install(install)
    }

    pub(crate) fn retained_settings_defaults(
        &self,
        install: &InstallRecord,
    ) -> Result<Option<crate::game_settings::RetainedSettingsDefaults>> {
        let manifest = verified_manifest(install)?;
        let (Some(contract), Some(platform)) = (&manifest.retained_contract, manifest.platform)
        else {
            return Ok(None);
        };
        let catalog = contract.catalog(&install.port_id)?;
        let Some(settings) = catalog
            .port(&install.port_id)?
            .game_settings
            .as_ref()
            .filter(|settings| {
                settings.accepts_archive_receipt(
                    platform,
                    install.channel,
                    &manifest.version,
                    &manifest.artifact.sha256,
                )
            })
        else {
            return Ok(None);
        };
        Ok(Some(crate::game_settings::RetainedSettingsDefaults {
            contract: settings.clone(),
            shipped: manifest.shipped_settings_defaults,
            #[cfg(windows)]
            capture_gaps: manifest.shipped_settings_capture_gaps,
        }))
    }

    pub(crate) fn archive_data_port(
        &self,
        install: &InstallRecord,
    ) -> Result<Option<PortDefinition>> {
        let manifest = verified_manifest(install)?;
        Self::admitted_archive_data_port(install, &manifest)
    }

    fn admitted_archive_data_port(
        install: &InstallRecord,
        manifest: &InstallManifest,
    ) -> Result<Option<PortDefinition>> {
        let Some(admission) = &manifest.archive_data_admission else {
            return Ok(None);
        };
        let creating = manifest
            .retained_contract
            .as_ref()
            .ok_or_else(|| PortcoveError::verification("data admission has no creating contract"))?
            .catalog(&install.port_id)?;
        crate::archive_data_transition::effective_port(install, &creating, admission).map(Some)
    }

    /// Read the current registered manifest once for a single persistence
    /// authority calculation. Separate operations still verify fresh bytes.
    pub(crate) fn retained_persistence_metadata(
        &self,
        install: &InstallRecord,
    ) -> Result<RetainedPersistenceMetadata> {
        let manifest = verified_manifest(install)?;
        Ok(RetainedPersistenceMetadata {
            catalog: catalog_for_verified_manifest(install, &manifest)?,
            preparation_mode: manifest
                .retained_contract
                .as_ref()
                .and_then(crate::installed_contract::InstalledContract::preparation_mode),
            admitted_port: Self::admitted_archive_data_port(install, &manifest)?,
        })
    }

    /// Produce an explicit data-only wrapper; the creating contract, runtime and
    /// artifact/member identities are retained verbatim in their original fields.
    pub(crate) fn prepare_archive_data_admission(
        &self,
        install: &InstallRecord,
        authority: &crate::Catalog,
        operation_id: &str,
    ) -> Result<Vec<u8>> {
        let mut manifest = verified_manifest(install)?;
        if manifest.archive_data_admission.is_some() || manifest.schema_version != 6 {
            return Err(PortcoveError::conflict(
                "only an exact retained ready-archive predecessor can enter this transition",
            ));
        }
        let creating = manifest
            .retained_contract
            .as_ref()
            .ok_or_else(|| {
                PortcoveError::verification("data admission has no retained predecessor")
            })?
            .catalog(&install.port_id)?;
        let admission = crate::archive_data_transition::Admission {
            operation_id: operation_id.into(),
            predecessor_manifest_sha256: install.manifest_sha256.clone(),
            authority: crate::installed_contract::InstalledContract::capture(
                authority,
                &install.port_id,
            )?,
        };
        crate::archive_data_transition::effective_port(install, &creating, &admission)?;
        manifest.schema_version = 8;
        manifest.archive_data_admission = Some(admission);
        let bytes = serde_json::to_vec_pretty(&manifest)?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err(PortcoveError::unsupported(
                "data admission manifest exceeds its finite bound",
            ));
        }
        let old = crate::external_runtime::read_stable_metadata(
            &install.path.join(".portcove-manifest.json"),
            16 * 1024 * 1024,
        )?;
        Self::validate_archive_data_manifest_pair(install, &old, &bytes)?;
        Ok(bytes)
    }

    pub(crate) fn validate_archive_data_manifest_pair(
        install: &InstallRecord,
        before: &[u8],
        after: &[u8],
    ) -> Result<InstallRecord> {
        if before.len() > 16 * 1024 * 1024
            || after.len() > 16 * 1024 * 1024
            || hex::encode(Sha256::digest(before)) != install.manifest_sha256
        {
            return Err(PortcoveError::verification(
                "data transition predecessor manifest differs from its recorded identity",
            ));
        }
        let mut old: serde_json::Value = serde_json::from_slice(before)?;
        let mut new: serde_json::Value = serde_json::from_slice(after)?;
        if old["schema_version"] != 6
            || old.get("archive_data_admission").is_some()
            || new["schema_version"] != 8
        {
            return Err(PortcoveError::verification(
                "data transition manifest envelope is outside its closed predecessor family",
            ));
        }
        let decoded: InstallManifest = serde_json::from_slice(after)?;
        let admission = decoded.archive_data_admission.as_ref().ok_or_else(|| {
            PortcoveError::verification("data transition manifest has no admission")
        })?;
        if admission.predecessor_manifest_sha256 != install.manifest_sha256 {
            return Err(PortcoveError::verification(
                "data admission has a different original manifest",
            ));
        }
        let creating = decoded
            .retained_contract
            .as_ref()
            .ok_or_else(|| {
                PortcoveError::verification("data transition lost its creating contract")
            })?
            .catalog(&install.port_id)?;
        crate::archive_data_transition::effective_port(install, &creating, admission)?;
        old.as_object_mut()
            .ok_or_else(|| PortcoveError::verification("original manifest is not an object"))?
            .remove("schema_version");
        let new = new
            .as_object_mut()
            .ok_or_else(|| PortcoveError::verification("admitted manifest is not an object"))?;
        new.remove("schema_version");
        new.remove("archive_data_admission");
        if old.as_object() != Some(&*new) {
            return Err(PortcoveError::verification(
                "data transition changed creating source, execution, artifact or member semantics",
            ));
        }
        let mut admitted = install.clone();
        admitted.manifest_sha256 = hex::encode(Sha256::digest(after));
        Ok(admitted)
    }

    pub(crate) fn publish_archive_data_manifest(
        install: &InstallRecord,
        bytes: &[u8],
    ) -> Result<()> {
        crate::path::refuse_symlink_ancestors(&install.path.join(".portcove-manifest.json"))?;
        replace_manifest(&install.path, bytes)
    }

    pub(crate) fn require_github_artifact_identity(
        &self,
        port_id: &str,
        release: &ResolvedRelease,
        identity: Option<&crate::definition_acquisition::GithubArtifactIdentity>,
    ) -> Result<()> {
        self.require_github_identity_with_commit(port_id, release, identity, None)
    }

    pub(crate) fn require_github_resolution_identity(
        &self,
        port_id: &str,
        resolution: &crate::ScopedResolvedRelease,
    ) -> Result<()> {
        self.require_github_identity_with_commit(
            port_id,
            &resolution.release,
            resolution.github_identity.as_ref(),
            resolution.explicit_tag_commit.as_deref(),
        )
    }

    fn require_github_identity_with_commit(
        &self,
        port_id: &str,
        release: &ResolvedRelease,
        identity: Option<&crate::definition_acquisition::GithubArtifactIdentity>,
        tag_commit: Option<&str>,
    ) -> Result<()> {
        let Some(identity) = identity else {
            return Ok(());
        };
        identity.validate()?;
        let actual = ArtifactIdentity {
            asset_name: release.asset.name.clone(),
            sha256: release.asset.sha256.clone(),
            size: release.asset.size,
        };
        for install in self
            .library
            .all_installs()?
            .into_iter()
            .filter(|i| i.port_id == port_id)
        {
            let manifest = verified_manifest(&install)?;
            let Some(previous) = manifest.github_artifact_identity else {
                continue;
            };
            require_unchanged_explicit_tag(
                &previous,
                manifest.explicit_package_tag_commit.as_deref(),
                identity,
                tag_commit,
            )?;
            if (previous.repository == identity.repository
                && previous.repository_id != identity.repository_id)
                || (previous.repository_id == identity.repository_id
                    && previous.asset_id == identity.asset_id
                    && (previous.release_id != identity.release_id || manifest.artifact != actual))
            {
                return Err(PortcoveError::verification(
                    "previously recorded GitHub artifact bytes or repository identity changed; preserve the installed runtime and review this exact upstream identity",
                ).detail("reason", "provider_artifact_identity_changed"));
            }
        }
        Ok(())
    }

    pub(crate) fn retained_shared_preferences(
        &self,
        install: &InstallRecord,
    ) -> Result<Option<crate::managed_shared_preferences::Acceptance>> {
        Ok(verified_manifest(install)?.shared_preferences)
    }

    pub(crate) fn require_shared_preferences_for(
        &self,
        install: &InstallRecord,
        destination: &Path,
    ) -> Result<()> {
        let manifest = verified_manifest(install)?;
        if let Some(contract) = manifest.retained_contract {
            let catalog = contract.catalog(&install.port_id)?;
            crate::managed_shared_preferences::require_acceptance(
                catalog.port(&install.port_id)?,
                manifest.shared_preferences.as_ref(),
                destination,
            )?;
        } else if manifest.shared_preferences.is_some() {
            return Err(PortcoveError::verification(
                "shared-preferences acceptance has no retained contract",
            ));
        }
        Ok(())
    }

    pub(crate) fn require_same_retained_contract(
        &self,
        original: &InstallRecord,
        derivative: &InstallRecord,
    ) -> Result<()> {
        let original = verified_manifest(original)?
            .retained_contract
            .ok_or_else(|| {
                PortcoveError::verification("historical installation has no retained contract")
            })?;
        let derivative = verified_manifest(derivative)?
            .retained_contract
            .ok_or_else(|| PortcoveError::verification("derivative has no retained contract"))?;
        if serde_json::to_value(&original)? != serde_json::to_value(&derivative)? {
            return Err(PortcoveError::verification(
                "derivative changed its exact historical definition or admission envelope",
            ));
        }
        Ok(())
    }

    fn retained_qualification(
        &self,
        install: &InstallRecord,
        fallback: &InstallQualification,
    ) -> Result<InstallQualification> {
        let manifest = verified_manifest(install)?;
        let mut qualification = match manifest.retained_contract {
            Some(contract) => {
                let catalog = contract.catalog(&install.port_id)?;
                let mut retained = InstallQualification::from_port(
                    catalog.port(&install.port_id)?,
                    fallback.platform,
                )?;
                if contract.preparation_mode() == Some(crate::PreparationMode::Ghostship200Legacy) {
                    retained.critical_paths.extend([
                        crate::preparation::RECEIPT_FILE.into(),
                        "prepared-game-data/sm64.o2r".into(),
                    ]);
                }
                if contract.preparation_mode() == Some(crate::PreparationMode::SourceOnly) {
                    retained
                        .critical_paths
                        .extend(crate::preparation::source::outputs(
                            catalog.port(&install.port_id)?,
                        ));
                }
                retained.retained_contract = Some(contract);
                retained
            }
            None => fallback.clone(),
        };
        if let Some(runtime) = &install.runtime {
            qualification.runtime_origin = runtime.origin;
        }
        qualification.shipped_settings_defaults = manifest.shipped_settings_defaults;
        qualification.shipped_settings_capture_gaps = manifest.shipped_settings_capture_gaps;
        qualification.retained_acquisition = Some(crate::release::RecordedAcquisition {
            facts_recorded: manifest.acquisition_facts_recorded,
            uploader_continuity: manifest.uploader_continuity,
            adopted_tree: false,
            acquired_at: manifest.acquired_at.or(Some(install.installed_at)),
        });
        qualification.retained_package_variant = manifest.saved_package_variant;
        qualification.retained_explicit_tag_commit = manifest.explicit_package_tag_commit;
        qualification.retained_github_artifact_identity = manifest.github_artifact_identity;
        Ok(qualification)
    }

    pub(crate) fn retained_preparation_mode(
        &self,
        install: &InstallRecord,
    ) -> Result<Option<crate::PreparationMode>> {
        Ok(verified_manifest(install)?
            .retained_contract
            .and_then(|contract| contract.preparation_mode()))
    }

    pub(crate) fn refresh_verified_manifest(
        &self,
        install: &InstallRecord,
        qualification: &InstallQualification,
    ) -> Result<InstallRecord> {
        // Refuse before touching the manifest, not after an irreversible identity
        // change is already visible to profiles or a concurrent observer.
        crate::retained_build::require_unreferenced_install(
            &self.library.connection()?,
            &install.id,
        )?;
        let qualification = self.retained_qualification(install, qualification)?;
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            &install.id,
            &install.port_id,
            &install.version,
            &install.artifact,
            &qualification,
            &install.path,
        )?;
        let mut refreshed = install.clone();
        refreshed.manifest_sha256 = manifest_sha256;
        refreshed.selected_executable = selected_executable;
        refreshed.runtime = runtime;
        Ok(refreshed)
    }

    pub(crate) fn create_prepared_manifest(
        &self,
        original: &InstallRecord,
        operation_id: &str,
        qualification: &InstallQualification,
        mode: crate::PreparationMode,
        root: &Path,
    ) -> Result<InstallRecord> {
        let mut qualification = self.retained_qualification(original, qualification)?;
        qualification
            .critical_paths
            .push(crate::preparation::RECEIPT_FILE.into());
        if mode == crate::PreparationMode::SourceOnly {
            let contract = qualification.retained_contract.as_ref().ok_or_else(|| {
                PortcoveError::verification("source preparation requires its retained definition")
            })?;
            let catalog = contract.catalog(&original.port_id)?;
            qualification
                .critical_paths
                .extend(crate::preparation::source::outputs(
                    catalog.port(&original.port_id)?,
                ));
            qualification.retained_contract = Some(contract.for_source_only_preparation()?);
        }
        if mode == crate::PreparationMode::Ghostship200Legacy {
            crate::preparation::legacy_execution_contract(
                &self
                    .retained_catalog(original)?
                    .ok_or_else(|| {
                        PortcoveError::verification(
                            "legacy preparation requires a retained definition",
                        )
                    })?
                    .port(&original.port_id)?
                    .clone(),
                original,
                Platform::WindowsX86_64,
            )?;
            qualification.retained_contract = Some(
                qualification
                    .retained_contract
                    .as_ref()
                    .ok_or_else(|| {
                        PortcoveError::verification(
                            "legacy preparation requires its verified original contract",
                        )
                    })?
                    .for_ghostship_legacy_preparation()?,
            );
            qualification
                .critical_paths
                .push("prepared-game-data/sm64.o2r".into());
        }
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            operation_id,
            &original.port_id,
            &original.version,
            &original.artifact,
            &qualification,
            root,
        )?;
        Ok(InstallRecord {
            id: operation_id.into(),
            path: root.into(),
            installed_at: Library::now(),
            verified: true,
            staged: false,
            manifest_sha256,
            selected_executable,
            runtime,
            ..original.clone()
        })
    }
}

fn regaiden_graphics_exports(install: &InstallRecord, manifest: &InstallManifest) -> Result<bool> {
    use crate::managed_shared_preferences as preferences;

    if install.port_id != "resident-evil-gaiden-recomp"
        || manifest.platform != Some(Platform::WindowsX86_64)
    {
        return Ok(false);
    }
    let Some(retained) = &manifest.retained_contract else {
        return Ok(false);
    };
    let catalog = retained.catalog(&install.port_id)?;
    if !preferences::owns_graphics_exports(catalog.port(&install.port_id)?)
        || manifest.files.iter().any(|file| {
            file.path
                .split('/')
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case(preferences::GRAPHICS_EXPORTS))
        })
    {
        return Ok(false);
    }
    preferences::require_graphics_export_directory(&install.path)?;
    Ok(true)
}

/// Exact metadata from the already registered manifest. This does not confer
/// trust or prove current payload integrity; callers retain those existing checks.
pub(crate) fn retained_build_identity_for_install(
    install: &InstallRecord,
) -> Result<crate::RetainedBuildIdentity> {
    let manifest = verified_manifest(install)?;
    let contract = manifest.retained_contract.ok_or_else(|| {
        PortcoveError::unsupported("installation has no retained exact definition contract")
    })?;
    let catalog = contract.catalog(&install.port_id)?;
    // Canonical object order is independent of Rust declaration order and the
    // workspace's serde_json preserve_order feature unification. The registered
    // manifest digest separately binds the original exact on-disk bytes.
    let mut contract_value = serde_json::to_value(&contract)?;
    contract_value.sort_all_objects();
    Ok(crate::RetainedBuildIdentity {
        install_id: install.id.clone(),
        port_id: install.port_id.clone(),
        artifact: install.artifact.clone(),
        manifest_sha256: install.manifest_sha256.clone(),
        selected_executable: install.selected_executable.clone(),
        runtime: install.runtime.clone(),
        installed_contract_sha256: hex::encode(Sha256::digest(serde_json::to_vec(
            &contract_value,
        )?)),
        definition: catalog.definition_selection(&install.port_id).cloned(),
        platform: manifest.platform.ok_or_else(|| {
            PortcoveError::verification("retained build has no recorded platform")
        })?,
    })
}

pub(crate) fn retained_catalog_for_install(
    install: &InstallRecord,
) -> Result<Option<crate::Catalog>> {
    let manifest = verified_manifest(install)?;
    catalog_for_verified_manifest(install, &manifest)
}

use crate::historical_artifacts::LegacyDkrArtifact;

fn verify_loader_files(install: &InstallRecord, files: &[ManifestFile]) -> Result<bool> {
    if files.is_empty()
        || files.len() > 4096
        || files
            .iter()
            .try_fold(0_u64, |sum, file| sum.checked_add(file.size))
            .is_none_or(|bytes| bytes > 2 * 1024 * 1024 * 1024)
    {
        return Ok(false);
    }
    for member in files {
        let path = manifest_member(&install.path, &member.path)?;
        let (digest, bytes) =
            crate::external_runtime::hash_stable_regular(&path, member.size, &|| Ok(()))?;
        if !digest.eq_ignore_ascii_case(&member.sha256) || bytes != member.size {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn verify_exact_loader_files(install: &InstallRecord) -> Result<bool> {
    verify_loader_files(install, &verified_manifest(install)?.files)
}

/// The admitted manifest supplies canonical release-owned file identities.
/// Repack continuity additionally requires ordinary immutable GitHub provenance.
pub(crate) fn matches_reviewed_loader_payload(
    install: &InstallRecord,
    repository: (&str, u64),
    platform: Platform,
    allowed_mutable_paths: &[&str],
    reviewed_sha256: &str,
    verify_files: bool,
) -> Result<bool> {
    let manifest = verified_manifest(install)?;
    if manifest.platform != Some(platform)
        || manifest
            .github_artifact_identity
            .as_ref()
            .is_none_or(|identity| {
                !identity.repository.eq_ignore_ascii_case(repository.0)
                    || identity.repository_id != repository.1
                    || identity.tag != install.version
            })
        || !manifest.reviewed_loader_shipped_persistence
        || !manifest.mutable_file_patterns.is_empty()
        || manifest
            .mutable_paths
            .iter()
            .any(|path| !allowed_mutable_paths.contains(&path.as_str()))
        || manifest.files.is_empty()
        || manifest.files.len() > 4096
    {
        return Ok(false);
    }
    let mut rows = manifest
        .files
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.size,
                file.sha256.to_ascii_lowercase(),
            )
        })
        .collect::<Vec<_>>();
    rows.sort_unstable_by_key(|row| row.0);
    if !crate::signed_catalog::digest(&serde_json::to_vec(&rows)?)
        .eq_ignore_ascii_case(reviewed_sha256)
    {
        return Ok(false);
    }
    if verify_files {
        return verify_loader_files(install, &manifest.files);
    }
    Ok(true)
}

#[cfg(test)]
mod reviewed_loader_payload_tests {
    use super::*;
    use crate::ReleaseChannel;

    #[test]
    fn ordinary_accepted_dfu_payload_reuses_loader_review_across_release_identities() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("library")).unwrap();
        let installer = Installer::new(library.clone()).unwrap();
        // A Windows manifest cannot record the Unix executable bit a Linux
        // package manifest requires, so every non-Windows host qualifies Linux.
        let platform = if cfg!(windows) {
            Platform::WindowsX86_64
        } else {
            Platform::LinuxX86_64
        };
        let mut document = crate::Catalog::embedded().unwrap().authoritative_document();
        let port = document
            .ports
            .iter_mut()
            .find(|port| port.id == "interkarma-daggerfall-unity")
            .unwrap();
        let repo = "fixture/portable-game";
        port.release.repository = repo.into();
        let executable = port.executable_hints[&platform][0].clone();
        let loader = port.mod_loader.as_mut().unwrap();
        loader.repository = repo.into();
        loader.reviewed_repository_id = Some(42);
        let runtime = b"inert immutable fixture, never executed";
        let paths = [(
            executable.as_str(),
            runtime.len() as u64,
            crate::signed_catalog::digest(runtime),
        )];
        let reviewed = crate::signed_catalog::digest(&serde_json::to_vec(&paths).unwrap());
        loader
            .reviewed_payload_sha256
            .insert(platform, reviewed.clone());
        let port_id = port.id.clone();
        let catalog = crate::Catalog::from_document(document).unwrap();
        let port = catalog.port(&port_id).unwrap();
        let allowed = [
            "Portable.txt",
            "PortableAppdata",
            crate::profile_loader::DFU_MODS,
            "DaggerfallUnity_Data/StreamingAssets/GameFiles",
        ];

        for (i, tag, repository_id, extra_shipped_file, expected) in [
            (1, "v1.1.2", 42, false, true),
            (2, "v1.1.3", 42, false, true),
            (3, "v1.1.4", 43, false, false),
            (4, "v1.1.5", 42, true, false),
        ] {
            let install_id = format!("runtime-{i}");
            let root = library.versions_dir().join(&port_id).join(&install_id);
            fs::create_dir_all(&root).unwrap();
            let executable_path = root.join(&executable);
            fs::write(&executable_path, runtime).unwrap();
            crate::permissions::normalize_archive_entry(&executable_path, false, true).unwrap();
            if extra_shipped_file {
                fs::write(root.join("Portable.txt"), []).unwrap();
            }
            let asset = crate::ReleaseAsset {
                name: format!("runtime-{i}.zip"),
                url: format!("https://github.com/{repo}/releases/download/{tag}/runtime-{i}.zip"),
                size: 123 + i,
                sha256: format!("{i:064x}"),
            };
            let artifact = ArtifactIdentity {
                asset_name: asset.name.clone(),
                size: asset.size,
                sha256: asset.sha256.clone(),
            };
            let mut resolved = crate::ScopedResolvedRelease::legacy(crate::ResolvedRelease {
                version: tag.into(),
                channel: ReleaseChannel::Stable,
                published_at: None,
                asset,
                uploader_continuity: None,
            })
            .for_selection(port, platform, ReleaseChannel::Stable)
            .unwrap();
            resolved.github_identity =
                Some(crate::definition_acquisition::GithubArtifactIdentity {
                    repository: repo.into(),
                    repository_id,
                    release_id: i + 100,
                    asset_id: i + 200,
                    tag: tag.into(),
                });
            let qualification = InstallQualification::from_catalog(&catalog, &port_id, platform)
                .unwrap()
                .with_acquisition_resolution(resolved)
                .unwrap();
            let shape = installer.package_shape_record(port, &qualification, &root, &artifact);
            let (manifest_sha256, selected_executable, runtime) = write_manifest_with_shape(
                &install_id,
                &port_id,
                tag,
                &artifact,
                &qualification,
                &root,
                Some(shape),
            )
            .unwrap();
            let install = InstallRecord {
                id: install_id,
                port_id: port_id.clone(),
                version: tag.into(),
                channel: ReleaseChannel::Stable,
                verified: true,
                staged: false,
                installed_at: Library::now(),
                path: root,
                artifact,
                manifest_sha256,
                selected_executable,
                runtime,
            };
            let build = retained_build_identity_for_install(&install).unwrap();
            assert_eq!(
                crate::profile_loader::require_contract(&install, &build, None, false)
                    .unwrap()
                    .is_some(),
                expected
            );
            assert_eq!(
                matches_reviewed_loader_payload(
                    &install,
                    (repo, 42),
                    platform,
                    &allowed,
                    &reviewed,
                    true
                )
                .unwrap(),
                expected
            );
            if expected {
                fs::write(&executable_path, b"immutable payload drift").unwrap();
                assert!(
                    !matches_reviewed_loader_payload(
                        &install,
                        (repo, 42),
                        platform,
                        &allowed,
                        &reviewed,
                        true
                    )
                    .unwrap_or(false)
                );
            }
        }
    }
}

fn legacy_dkr_artifact(
    install: &InstallRecord,
    manifest: &InstallManifest,
) -> Result<Option<&'static LegacyDkrArtifact>> {
    if install.port_id != "dkr-r" || manifest.retained_contract.is_some() {
        return Ok(None);
    }
    // Only verified pre-contract manifests reach here. Never derive historical
    // launch or persistence from today's non-owning definition or host platform.
    let artifact = crate::historical_artifacts::dkr_artifacts()
        .iter()
        .find(|row| {
            manifest.runtime.is_none()
                && row.matches(
                    &install.version,
                    manifest.platform,
                    &install.artifact,
                    &install.selected_executable,
                )
        });
    artifact.map(Some).ok_or_else(|| PortcoveError::verification(
        "legacy DKR-R installation is outside the recorded compatibility identities; preserve its files and review its original contract",
    ))
}

fn catalog_for_verified_manifest(
    install: &InstallRecord,
    manifest: &InstallManifest,
) -> Result<Option<crate::Catalog>> {
    if let Some(contract) = &manifest.retained_contract {
        return contract.catalog(&install.port_id).map(Some);
    }
    // Pre-contract installations of ports whose managed route later moved to
    // registration keep the managed reading they had before the move; today's
    // registration-only definition never interprets their launch or data.
    if crate::catalog::MOVED_MANAGED_ROUTE_PORTS.contains(&install.port_id.as_str()) {
        return Ok(Some(crate::catalog::managed_route_fixture_catalog()));
    }
    let Some(artifact) = legacy_dkr_artifact(install, manifest)? else {
        return Ok(None);
    };
    // Frozen local interpretation only. Acquisition still uses the active
    // catalog and cannot obtain a managed release through this reader.
    let mut document: crate::CatalogDocument =
        serde_json::from_str(include_str!("legacy_dkr/catalog.json"))?;
    if artifact.platform == Platform::LinuxX86_64 {
        document.ports[0]
            .executable_hints
            .insert(artifact.platform, vec![artifact.executable.clone()]);
    }
    crate::Catalog::from_json(&serde_json::to_string(&document)?).map(Some)
}

#[cfg(test)]
mod moved_managed_route_tests {
    use super::*;

    fn manifest(port_id: &str, retained: bool) -> InstallManifest {
        InstallManifest {
            archive_data_admission: None,
            reviewed_loader_shipped_persistence: false,
            shipped_settings_defaults: BTreeMap::new(),
            shipped_settings_capture_gaps: BTreeMap::new(),
            schema_version: 5,
            retained_contract: retained.then(|| {
                crate::installed_contract::InstalledContract::capture(
                    &crate::catalog::managed_route_fixture_catalog(),
                    port_id,
                )
                .unwrap()
            }),
            shared_preferences: None,
            platform: Some(Platform::WindowsX86_64),
            install_id: "legacy".into(),
            port_id: port_id.into(),
            version: "v1".into(),
            artifact: ArtifactIdentity {
                asset_name: "old.zip".into(),
                size: 4,
                sha256: "6".repeat(64),
            },
            github_artifact_identity: None,
            saved_package_variant: None,
            explicit_package_tag_commit: None,
            uploader_continuity: None,
            acquisition_facts_recorded: false,
            acquired_at: None,
            runtime: None,
            runtime_root: None,
            selected_executable: "game.exe".into(),
            mutable_paths: vec![],
            mutable_file_patterns: vec![],
            files: vec![],
            package_shape: None,
        }
    }

    fn record(port_id: &str) -> InstallRecord {
        InstallRecord {
            id: "legacy".into(),
            port_id: port_id.into(),
            version: "v1".into(),
            path: PathBuf::new(),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact: ArtifactIdentity {
                asset_name: "old.zip".into(),
                size: 4,
                sha256: "6".repeat(64),
            },
            manifest_sha256: String::new(),
            selected_executable: "game.exe".into(),
            runtime: None,
        }
    }

    #[test]
    fn pre_contract_installs_of_moved_ports_keep_their_managed_reading() {
        let current = crate::Catalog::embedded().unwrap();
        for port_id in crate::catalog::MOVED_MANAGED_ROUTE_PORTS {
            // Today's catalog offers only registration for these ports.
            assert_eq!(
                current.port(port_id).unwrap().release.provider,
                crate::ReleaseSource::UserPrepared
            );
            let catalog =
                catalog_for_verified_manifest(&record(port_id), &manifest(port_id, false))
                    .unwrap()
                    .expect("pre-contract installs of moved ports use the frozen managed reading");
            let port = catalog.port(port_id).unwrap();
            assert_ne!(port.release.provider, crate::ReleaseSource::UserPrepared);
            assert!(!port.executable_hints.is_empty());
            assert!(!port.persistent_paths.is_empty());
        }
        // A pre-contract install of a port that did not move keeps the existing
        // fallback to the current catalog.
        assert!(
            catalog_for_verified_manifest(&record("ghostship"), &manifest("ghostship", false))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn captured_contracts_keep_precedence_over_the_frozen_reading() {
        let manifest = manifest("battleship", true);
        let captured = manifest
            .retained_contract
            .as_ref()
            .unwrap()
            .catalog("battleship")
            .unwrap();
        let read = catalog_for_verified_manifest(&record("battleship"), &manifest)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(read.port("battleship").unwrap()).unwrap(),
            serde_json::to_value(captured.port("battleship").unwrap()).unwrap()
        );
    }
}

#[cfg(test)]
mod legacy_dkr_tests {
    use super::*;

    fn fixture(
        artifact: &LegacyDkrArtifact,
        schema: u32,
    ) -> (tempfile::TempDir, Installer, InstallRecord) {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let root = library.versions_dir().join("dkr-r/legacy");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join(&artifact.executable),
            b"inert historical runtime fixture",
        )
        .unwrap();
        crate::permissions::normalize_archive_entry(&root.join(&artifact.executable), false, true)
            .unwrap();
        let artifact_identity = ArtifactIdentity {
            asset_name: artifact.asset_name.clone(),
            size: artifact.size,
            sha256: artifact.sha256.clone(),
        };
        let manifest = InstallManifest {
            archive_data_admission: None,
            reviewed_loader_shipped_persistence: false,
            shipped_settings_defaults: BTreeMap::new(),
            shipped_settings_capture_gaps: BTreeMap::new(),
            schema_version: schema,
            retained_contract: None,
            shared_preferences: None,
            platform: (schema >= 5).then_some(artifact.platform),
            install_id: "legacy".into(),
            port_id: "dkr-r".into(),
            version: artifact.version.clone(),
            artifact: artifact_identity.clone(),
            github_artifact_identity: None,
            saved_package_variant: None,
            explicit_package_tag_commit: None,
            uploader_continuity: None,
            acquisition_facts_recorded: false,
            acquired_at: None,
            runtime: None,
            runtime_root: None,
            selected_executable: artifact.executable.clone(),
            mutable_paths: vec![
                "dkr-runtime-data".into(),
                "imgui.ini".into(),
                "dkr-us-v80.z64".into(),
            ],
            mutable_file_patterns: vec![],
            files: vec![ManifestFile {
                path: artifact.executable.clone(),
                size: 32,
                sha256: hex::encode(Sha256::digest(b"inert historical runtime fixture")),
                critical: true,
                executable: schema >= 5
                    && crate::permissions::platform_requires_executable(artifact.platform),
            }],
            package_shape: None,
        };
        let bytes = serde_json::to_vec(&manifest).unwrap();
        fs::write(root.join(".portcove-manifest.json"), &bytes).unwrap();
        let install = InstallRecord {
            id: "legacy".into(),
            port_id: "dkr-r".into(),
            version: artifact.version.clone(),
            path: root,
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact: artifact_identity,
            manifest_sha256: hex::encode(Sha256::digest(bytes)),
            selected_executable: artifact.executable.clone().into(),
            runtime: None,
        };
        (temporary, Installer::new(library).unwrap(), install)
    }

    #[test]
    fn legacy_dkr_manifests_preserve_exact_runtime_source_and_data_contracts() {
        let artifacts: Vec<LegacyDkrArtifact> =
            serde_json::from_str(include_str!("legacy_dkr/artifacts.json")).unwrap();
        for artifact in &artifacts {
            for schema in 2..=5 {
                let (_temporary, installer, install) = fixture(artifact, schema);
                let before = fs::read(install.path.join(".portcove-manifest.json")).unwrap();
                let (catalog, platform) = retained_query_context(&install).unwrap();
                assert_eq!(platform, Some(artifact.platform));
                let catalog = catalog.unwrap();
                let port = catalog.port("dkr-r").unwrap();
                assert_eq!(
                    port.launch_arguments,
                    ["--rom", "dkr-us-v80.z64", "--config", "dkr-runtime-data"]
                );
                assert_eq!(port.source_profile.as_deref(), Some("diddy-kong-racing"));
                assert_eq!(
                    port.persistent_paths,
                    ["dkr-runtime-data", "imgui.ini", "dkr-us-v80.z64"]
                );
                let qualification =
                    InstallQualification::from_catalog(&catalog, "dkr-r", artifact.platform)
                        .unwrap();
                // Cross-platform metadata remains readable, but this host
                // cannot represent another platform's executable permissions.
                // Exercise native integrity without weakening those guards.
                let native = artifact.platform == Platform::current().unwrap();
                if native {
                    installer.verify_critical(&install, &qualification).unwrap();
                }
                fs::create_dir(install.path.join("dkr-runtime-data")).unwrap();
                fs::write(
                    install.path.join("dkr-runtime-data/save"),
                    b"retained player data",
                )
                .unwrap();
                if native {
                    installer.verify_critical(&install, &qualification).unwrap();
                }
                assert_eq!(
                    fs::read(install.path.join(".portcove-manifest.json")).unwrap(),
                    before
                );
                fs::write(install.path.join(&artifact.executable), b"changed runtime").unwrap();
                if native {
                    assert!(installer.verify_critical(&install, &qualification).is_err());
                }
            }
        }
    }

    #[test]
    fn legacy_dkr_fallback_refuses_unknown_identity_and_preserves_captured_authority() {
        let artifacts: Vec<LegacyDkrArtifact> =
            serde_json::from_str(include_str!("legacy_dkr/artifacts.json")).unwrap();
        let artifact = &artifacts[2];
        let (_temporary, installer, mut install) = fixture(artifact, 5);
        let mut manifest = verified_manifest(&install).unwrap();
        let historical = catalog_for_verified_manifest(&install, &manifest)
            .unwrap()
            .unwrap();
        for changed in ["digest", "platform", "version", "executable"] {
            let mut candidate = install.clone();
            let mut document = manifest.clone();
            match changed {
                "digest" => candidate.artifact.sha256 = "a".repeat(64),
                "platform" => document.platform = Some(Platform::LinuxX86_64),
                "version" => candidate.version = "Version1.0.8".into(),
                _ => candidate.selected_executable = "other.exe".into(),
            }
            assert!(
                legacy_dkr_artifact(&candidate, &document).is_err(),
                "{changed}"
            );
        }
        // Captured contracts remain authoritative even outside the small legacy
        // artifact fence; no current definition is substituted for their data.
        install.version = "inert-captured-fixture".into();
        install.artifact.sha256 = "b".repeat(64);
        manifest.version.clone_from(&install.version);
        manifest.artifact = install.artifact.clone();
        manifest.schema_version = 6;
        manifest.retained_contract = Some(
            crate::installed_contract::InstalledContract::capture(&historical, "dkr-r").unwrap(),
        );
        let bytes = serde_json::to_vec(&manifest).unwrap();
        fs::write(install.path.join(".portcove-manifest.json"), &bytes).unwrap();
        install.manifest_sha256 = hex::encode(Sha256::digest(bytes));
        assert!(installer.retained_catalog(&install).unwrap().is_some());
        let current = crate::Catalog::embedded().unwrap();
        assert!(
            InstallQualification::from_catalog(&current, "dkr-r", Platform::WindowsX86_64).is_err()
        );
    }

    #[cfg(windows)]
    #[test]
    fn legacy_dkr_service_collects_and_rolls_back_without_offering_new_managed_updates() {
        let artifacts: Vec<LegacyDkrArtifact> =
            serde_json::from_str(include_str!("legacy_dkr/artifacts.json")).unwrap();
        let (_temporary, installer, active) = fixture(&artifacts[2], 5);
        let library = installer.library.clone();
        let mut prior = active.clone();
        prior.id = "previous".into();
        prior.version = artifacts[0].version.clone();
        prior.artifact = ArtifactIdentity {
            asset_name: artifacts[0].asset_name.clone(),
            size: artifacts[0].size,
            sha256: artifacts[0].sha256.clone(),
        };
        prior.path = library.versions_dir().join("dkr-r/previous");
        fs::create_dir_all(&prior.path).unwrap();
        fs::copy(
            active.path.join(&active.selected_executable),
            prior.path.join(&prior.selected_executable),
        )
        .unwrap();
        let mut manifest = verified_manifest(&active).unwrap();
        manifest.install_id = prior.id.clone();
        manifest.version = prior.version.clone();
        manifest.artifact = prior.artifact.clone();
        let bytes = serde_json::to_vec(&manifest).unwrap();
        fs::write(prior.path.join(".portcove-manifest.json"), &bytes).unwrap();
        prior.manifest_sha256 = hex::encode(Sha256::digest(bytes));
        library.register_install(&prior, true).unwrap();
        library.register_install(&active, true).unwrap();
        let service = crate::PortcoveService::new(library.clone()).unwrap();
        let retained = service.installed_catalog(&active).unwrap();
        assert_eq!(
            retained.port("dkr-r").unwrap().launch_arguments,
            ["--rom", "dkr-us-v80.z64", "--config", "dkr-runtime-data"]
        );
        installer
            .verify_critical(
                &active,
                &service.installed_mutability_qualification(&active).unwrap(),
            )
            .unwrap();
        fs::create_dir(active.path.join("dkr-runtime-data")).unwrap();
        fs::write(
            active.path.join("dkr-runtime-data/save"),
            b"retained ordinary-exit save",
        )
        .unwrap();
        service
            .collect_user_data_from_install("dkr-r", &active.path)
            .unwrap();
        assert_eq!(
            fs::read(library.user_dir("dkr-r").join("dkr-runtime-data/save")).unwrap(),
            b"retained ordinary-exit save"
        );
        assert_eq!(service.rollback("dkr-r").unwrap().id, prior.id);
        assert_eq!(
            fs::read(prior.path.join("dkr-runtime-data/save")).unwrap(),
            b"retained ordinary-exit save"
        );
        assert!(active.path.join(&active.selected_executable).is_file());
        assert!(prior.path.join(&prior.selected_executable).is_file());
        let current = crate::Catalog::embedded().unwrap();
        assert!(
            InstallQualification::from_catalog(&current, "dkr-r", Platform::WindowsX86_64).is_err()
        );
    }
}

/// Explicit query-context observation. Legacy manifests do not acquire a
/// guessed host platform; oversized metadata remains unavailable to this reader.
pub(crate) fn retained_query_context(
    install: &InstallRecord,
) -> Result<(Option<crate::Catalog>, Option<Platform>)> {
    retained_query_context_with_budget(install, None)
}

pub(crate) const RETAINED_MANIFEST_BROWSING_BYTES: u64 = 32 * 1024 * 1024;

/// The workspace owns a single request-wide metadata allowance. Failed bounded
/// reads spend their ceiling; successfully returned bytes spend their actual size.
pub(crate) fn retained_query_context_with_budget(
    install: &InstallRecord,
    budget: Option<&mut u64>,
) -> Result<(Option<crate::Catalog>, Option<Platform>)> {
    let manifest =
        verified_manifest_with_budget(install, Some(RETAINED_MANIFEST_BROWSING_BYTES), budget)?;
    let catalog = catalog_for_verified_manifest(install, &manifest)?;
    let platform = manifest
        .platform
        .or(legacy_dkr_artifact(install, &manifest)?.map(|artifact| artifact.platform));
    Ok((catalog, platform))
}

pub(crate) fn portable_install_contract(
    install: &InstallRecord,
    embedded: &crate::Catalog,
) -> Result<(Option<crate::Catalog>, Option<crate::ManagedPackageVariant>)> {
    let manifest = install.path.join(".portcove-manifest.json");
    if embedded.port(&install.port_id).is_ok()
        && matches!(
            fs::symlink_metadata(&manifest),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound
        )
    {
        // Legacy metadata can name an embedded install without carrying the newer retained
        // manifest. It receives only the embedded contract and cannot claim successor admission.
        if embedded
            .port(&install.port_id)?
            .archive_data_compatibility_v1
            .is_some()
        {
            return Err(PortcoveError::verification(
                "partitioned data portability requires the installation's actual retained contract",
            ));
        }
        if crate::installed_mutability::declared_shipwright_persistence(
            embedded.port(&install.port_id)?,
            Platform::current()?,
        ) {
            return Err(PortcoveError::verification(
                "Shipwright Windows portability requires the installation's actual retained contract",
            ));
        }
        crate::managed_shared_preferences::refuse_scope_transfer(embedded.port(&install.port_id)?)?;
        return Ok((None, None));
    }
    let manifest = verified_manifest(install)?;
    let retained = catalog_for_verified_manifest(install, &manifest)?;
    if let Some(catalog) = &retained {
        crate::managed_shared_preferences::refuse_scope_transfer(catalog.port(&install.port_id)?)?;
    }
    let choice = manifest
        .saved_package_variant
        .filter(crate::ManagedPackageVariant::requires_explicit_proof);
    if choice.is_some()
        && (embedded.port(&install.port_id).is_err()
            || retained
                .as_ref()
                .is_none_or(|catalog| catalog.definition_selection(&install.port_id).is_some()))
    {
        return Err(PortcoveError::verification(
            "a saved package choice requires a retained embedded port contract",
        ));
    }
    Ok((retained, choice))
}

impl Installer {
    /// Derive the shape and comparison verdict of a new install's extracted package.
    /// Baseline and observation failures become `unknown`.
    fn package_shape_record(
        &self,
        port: &PortDefinition,
        qualification: &InstallQualification,
        payload_root: &Path,
        artifact: &ArtifactIdentity,
    ) -> crate::package_shape::PackageShapeRecord {
        let local = self
            .local_shape_baseline(port, qualification.platform)
            .ok()
            .flatten();
        crate::package_shape::record_for_install(
            port,
            qualification,
            qualification.platform,
            payload_root,
            &artifact.sha256,
            local.as_ref(),
            crate::package_layout::layout_for_acquisition(
                port,
                qualification.platform,
                qualification
                    .acquisition
                    .as_ref()
                    .map(|proof| (proof, artifact)),
            ),
        )
    }

    /// The active installation's shape on the same platform and under the same derivation inputs.
    pub(crate) fn local_shape_baseline(
        &self,
        port: &PortDefinition,
        platform: Platform,
    ) -> Result<Option<crate::package_shape::LocalBaseline>> {
        let connection = self.library.connection()?;
        let active = crate::profile::active_install_id(&connection, &port.id)?;
        let Some(install) = Library::install_by_id(&connection, active.as_deref())? else {
            return Ok(None);
        };
        let manifest = verified_manifest(&install)?;
        if manifest.platform != Some(platform) {
            return Ok(None);
        }
        let Some(record) = manifest
            .package_shape
            .as_ref()
            .and_then(crate::package_shape::stored_record)
        else {
            return Ok(None);
        };
        let Some(catalog) = catalog_for_verified_manifest(&install, &manifest)? else {
            return Ok(None);
        };
        if crate::package_shape::same_derivation_inputs(catalog.port(&port.id)?, port, platform)
            != Some(true)
        {
            return Ok(None);
        }
        Ok(Some(crate::package_shape::LocalBaseline {
            install_id: install.id,
            version: install.version,
            sha256: install.artifact.sha256,
            record,
        }))
    }

    /// Recorded package shapes and comparison verdicts of a port's installations,
    /// for read-only diagnostics.
    pub fn installed_package_shapes(
        &self,
        port_id: &str,
    ) -> Result<Vec<crate::package_shape::InstalledPackageShape>> {
        let connection = self.library.connection()?;
        let active = crate::profile::active_install_id(&connection, port_id)?;
        let mut installs = Library::installs_from(&connection)?
            .into_iter()
            .filter(|install| install.port_id == port_id)
            .map(|install| {
                use crate::package_shape::InstalledShapeStatus as Status;
                let (status, record, detail) = match verified_manifest(&install) {
                    Err(error) => (Status::ManifestUnverifiable, None, Some(error.message)),
                    Ok(manifest) => match manifest.package_shape {
                        None => (Status::NotRecorded, None, None),
                        Some(value) => match crate::package_shape::stored_record(&value) {
                            Some(record) => (Status::Recorded, Some(record), None),
                            None => (Status::Unrecognized, None, None),
                        },
                    },
                };
                crate::package_shape::InstalledPackageShape {
                    active: active.as_deref() == Some(install.id.as_str()),
                    status,
                    record,
                    detail,
                    install_id: install.id,
                    version: install.version,
                }
            })
            .collect::<Vec<_>>();
        installs.sort_by(|left, right| left.install_id.cmp(&right.install_id));
        Ok(installs)
    }
}

/// Seal an inert, privately extracted ZIP fixture as an ordinary downloaded
/// installation. External-tree adoption deliberately discards package defaults.
#[cfg(all(test, windows))]
pub(crate) fn write_downloaded_settings_fixture_manifest(
    port: &PortDefinition,
    version: &str,
    artifact: &ArtifactIdentity,
    mut qualification: InstallQualification,
    root: &Path,
) -> Result<(String, PathBuf, Option<RuntimeIdentity>)> {
    let selected = resolve_declared_executable(root, &qualification)?;
    let settings_root = qualification.persistence_root(root, &selected);
    let captured = crate::game_settings::capture_shipped_settings(
        port,
        qualification.platform,
        crate::ReleaseChannel::Stable,
        version,
        &artifact.sha256,
        &settings_root,
    );
    qualification.shipped_settings_defaults = captured.defaults;
    qualification.shipped_settings_capture_gaps = captured.gaps;
    write_manifest(version, &port.id, version, artifact, &qualification, root)
}

fn write_manifest(
    install_id: &str,
    port_id: &str,
    version: &str,
    artifact: &ArtifactIdentity,
    qualification: &InstallQualification,
    root: &Path,
) -> Result<(String, PathBuf, Option<RuntimeIdentity>)> {
    write_manifest_with_shape(
        install_id,
        port_id,
        version,
        artifact,
        qualification,
        root,
        None,
    )
}

/// Write the manifest, recording the derived package shape of a new install.
fn write_manifest_with_shape(
    install_id: &str,
    port_id: &str,
    version: &str,
    artifact: &ArtifactIdentity,
    qualification: &InstallQualification,
    root: &Path,
    package_shape: Option<crate::package_shape::PackageShapeRecord>,
) -> Result<(String, PathBuf, Option<RuntimeIdentity>)> {
    let retained_contract = qualification.retained_contract.as_ref().ok_or_else(|| {
        PortcoveError::verification("manifest publication requires the exact catalog contract")
    })?;
    if retained_contract.port_id() != port_id {
        return Err(PortcoveError::verification(
            "manifest and retained port identity differ",
        ));
    }
    let catalog = retained_contract.catalog(port_id)?;
    crate::managed_runtime_policy::require_native_appimage_artifact(
        catalog.port(port_id)?,
        qualification.platform,
        &artifact.asset_name,
    )?;
    crate::native_external_profile::vcmi::require_archive(
        catalog.port(port_id)?,
        qualification.platform,
        &artifact.asset_name,
    )?;
    crate::managed_shared_preferences::require_artifact(
        catalog.port(port_id)?,
        version,
        artifact,
        Some(qualification.platform),
    )?;
    match (
        catalog.port(port_id)?.managed_shared_preferences,
        &qualification.shared_preferences,
    ) {
        (None, None) => {}
        (Some(_), Some(accepted)) => accepted.validate_for(catalog.port(port_id)?)?,
        _ => {
            return Err(PortcoveError::verification(
                "manifest publication has no exact shared-preferences acceptance",
            ));
        }
    }
    if qualification.runtime_data_policy != catalog.port(port_id)?.runtime_data_policy {
        return Err(PortcoveError::verification(
            "credential policy differs from the retained qualification",
        ));
    }
    crate::runtime_data_policy::require_artifact(
        catalog.port(port_id)?,
        version,
        artifact,
        Some(qualification.platform),
    )?;
    validate_artifact(artifact)?;
    let selected = resolve_declared_executable(root, qualification)?;
    let saved_variant = qualification
        .acquisition
        .as_ref()
        .and_then(|proof| proof.saved_variant.as_ref())
        .or(qualification.retained_package_variant.as_ref());
    if saved_variant.is_some_and(crate::ManagedPackageVariant::requires_explicit_proof)
        && !crate::windows_runtime::is_x64_windows_program(&selected)
    {
        return Err(PortcoveError::verification(
            "the selected Windows package has no matching x64 executable",
        ));
    }
    let selected_relative = manifest_relative(root, &selected)?;
    let (files, mutable_paths) = manifest_files(root, qualification, &selected)?;
    if !files
        .iter()
        .any(|file| file.path == selected_relative && file.critical)
    {
        return Err(PortcoveError::verification(
            "selected executable is not in the immutable critical manifest set",
        ));
    }
    let runtime_root = qualification
        .runtime
        .as_ref()
        .map(|spec| {
            manifest_relative(
                root,
                &qualification
                    .runtime_root(root, &selected)
                    .join(&spec.target_directory),
            )
        })
        .transpose()?;
    let runtime = manifest_runtime(qualification, &files, runtime_root.as_deref())?;
    if let Some(runtime_root) = &runtime_root {
        for path in walk_files(&root.join(runtime_root))? {
            let relative = manifest_relative(root, &path)?;
            if !files
                .iter()
                .any(|file| file.path == relative && file.critical)
            {
                return Err(PortcoveError::verification(
                    "runtime contains an excluded or mutable file",
                ));
            }
        }
    }
    let manifest = InstallManifest {
        archive_data_admission: None,
        reviewed_loader_shipped_persistence: package_shape.is_some()
            && qualification.acquisition.is_some()
            && crate::profile_loader::declares_dfu_loader(catalog.port(port_id)?)
            && crate::profile_loader::dfu_package_has_only_shipped_scaffolds(root).unwrap_or(false),
        shipped_settings_defaults: qualification.shipped_settings_defaults.clone(),
        shipped_settings_capture_gaps: qualification.shipped_settings_capture_gaps.clone(),
        schema_version: if qualification.shared_preferences.is_some() {
            7
        } else {
            6
        },
        retained_contract: Some(retained_contract.clone()),
        shared_preferences: qualification.shared_preferences.clone(),
        platform: Some(qualification.platform),
        runtime: runtime.clone(),
        runtime_root,
        install_id: install_id.into(),
        port_id: port_id.into(),
        version: version.into(),
        artifact: artifact.clone(),
        github_artifact_identity: qualification
            .acquisition
            .as_ref()
            .and_then(|proof| proof.github_identity.clone())
            .or_else(|| qualification.retained_github_artifact_identity.clone()),
        saved_package_variant: saved_variant
            .filter(|_| crate::ManagedPackageVariant::supports_manifest_receipt(version))
            .cloned(),
        explicit_package_tag_commit: qualification
            .acquisition
            .as_ref()
            .and_then(|proof| proof.explicit_tag_commit.clone())
            .or_else(|| qualification.retained_explicit_tag_commit.clone()),
        uploader_continuity: match &qualification.retained_acquisition {
            Some(retained) => retained.uploader_continuity.clone(),
            None => qualification
                .acquisition
                .as_ref()
                .and_then(|proof| proof.release.uploader_continuity.clone()),
        },
        // A fresh qualification is written by this version: its acquisition's
        // release carries the decision whenever a GitHub resolution applied one.
        // A reviewed legacy release is a Core plan re-made inside the port lock,
        // and the review digest covers its decision.
        acquisition_facts_recorded: qualification
            .retained_acquisition
            .as_ref()
            .is_none_or(|retained| retained.facts_recorded),
        acquired_at: qualification
            .retained_acquisition
            .as_ref()
            .and_then(|retained| retained.acquired_at),
        selected_executable: selected_relative.clone(),
        mutable_paths,
        mutable_file_patterns: qualification.file_patterns(root, &selected)?,
        files,
        package_shape: package_shape
            .as_ref()
            .and_then(crate::package_shape::stored_value),
    };
    let bytes = serde_json::to_vec_pretty(&manifest)?;
    let manifest_sha256 = hex::encode(Sha256::digest(&bytes));
    replace_manifest(root, &bytes)?;
    Ok((manifest_sha256, PathBuf::from(selected_relative), runtime))
}

fn replace_manifest(root: &Path, bytes: &[u8]) -> Result<()> {
    crate::durability::write_bytes_atomically(&root.join(".portcove-manifest.json"), bytes, true)
}

fn manifest_files(
    root: &Path,
    qualification: &InstallQualification,
    selected: &Path,
) -> Result<(Vec<ManifestFile>, Vec<String>)> {
    let persistence_root = qualification.persistence_root(root, selected);
    let runtime_root = qualification.runtime.as_ref().map(|runtime| {
        qualification
            .runtime_root(root, selected)
            .join(&runtime.target_directory)
    });
    if let Some(runtime) = &qualification.runtime {
        crate::runtime::require_executable(
            runtime_root.as_ref().expect("runtime root"),
            runtime,
            qualification.platform,
        )?;
    }
    let working_root = qualification.runtime_root(root, selected);
    let critical_roots = qualification
        .critical_paths
        .iter()
        .map(|relative| working_root.join(relative))
        .collect::<Vec<_>>();
    if critical_roots.iter().any(|path| !path.starts_with(root)) {
        return Err(PortcoveError::verification(
            "critical path escaped the install root",
        ));
    }
    let protected_roots = qualification
        .protected_paths
        .iter()
        .map(|relative| working_root.join(relative))
        .collect::<Vec<_>>();
    if protected_roots.iter().any(|path| !path.starts_with(root)) {
        return Err(PortcoveError::verification(
            "protected path escaped the install root",
        ));
    }
    let candidates = qualification
        .persistent_paths
        .iter()
        .map(|relative| persistence_root.join(relative))
        .chain(
            qualification
                .runtime_mutable_paths
                .iter()
                .map(|relative| working_root.join(relative)),
        )
        .chain(
            qualification
                .generated_metadata
                .iter()
                .map(|relative| working_root.join(relative)),
        );
    let mut mutable_roots = Vec::new();
    for path in candidates {
        if !path.starts_with(root) {
            return Err(PortcoveError::verification(
                "persistent path escaped the install root",
            ));
        }
        if let Some(runtime) = &runtime_root
            && crate::runtime::overlaps(
                &crate::path::unicode(&path, "mutable path")?,
                &crate::path::unicode(runtime, "runtime root")?,
            )
        {
            return Err(PortcoveError::verification(
                "runtime overlaps resolved persistent data",
            ));
        }
        mutable_roots.push(path);
    }
    let mut mutable_paths = mutable_roots
        .iter()
        .map(|path| manifest_relative(root, path))
        .collect::<Result<Vec<_>>>()?;
    mutable_paths.sort();
    mutable_paths.dedup();

    let mut files = Vec::new();
    let file_patterns = qualification.file_patterns(root, selected)?;
    for path in walk_files(root)? {
        let relative = manifest_relative(root, &path)?;
        let matched_file = file_patterns
            .iter()
            .any(|pattern| pattern.matches(&relative));
        if matched_file
            && (path == selected
                || is_critical_companion(&path, selected, qualification.platform)?
                || runtime_root
                    .as_ref()
                    .is_some_and(|runtime| path.starts_with(runtime))
                || critical_roots
                    .iter()
                    .any(|critical| path == *critical || path.starts_with(critical))
                || protected_roots
                    .iter()
                    .any(|protected| path == *protected || path.starts_with(protected)))
        {
            return Err(PortcoveError::verification(
                "mutable file pattern matched executable, source, or bootstrap content",
            ));
        }
        if path.file_name().and_then(|value| value.to_str()) == Some(".portcove-manifest.json")
            || path.file_name().and_then(|value| value.to_str()) == Some(".portcove-launched")
            || (qualification.restore_receipt_metadata
                && crate::service::psx_data_metadata_name(&relative))
            || mutable_roots
                .iter()
                .any(|mutable| path == *mutable || path.starts_with(mutable))
            || matched_file
        {
            continue;
        }
        let (sha256, size) = hash_file(&path)?;
        let source_metadata = qualification
            .retained_contract
            .as_ref()
            .is_some_and(|contract| {
                contract.preparation_mode() == Some(crate::PreparationMode::SourceOnly)
            })
            && [
                crate::preparation::source::RECEIPT,
                crate::preparation::RECEIPT_FILE,
            ]
            .contains(&relative.as_str());
        files.push(ManifestFile {
            critical: source_metadata
                || qualification.runtime.is_some()
                || path == selected
                || is_critical_companion(&path, selected, qualification.platform)?
                || critical_roots
                    .iter()
                    .any(|critical| path == *critical || path.starts_with(critical))
                || runtime_root
                    .as_ref()
                    .is_some_and(|runtime| path.starts_with(runtime)),
            path: relative,
            size,
            sha256,
            executable: crate::permissions::executable_intent(&path)?,
        });
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok((files, mutable_paths))
}

fn immutable_member(install: &InstallRecord, relative: &str) -> Result<ManifestFile> {
    crate::path::refuse_symlink_ancestors(&install.path)?;
    refuse_symlink_path_within(
        &install.path,
        &manifest_member(&install.path, relative)?,
        "prepared metadata",
    )?;
    let manifest = verified_manifest(install)?;
    if manifest_path_is_mutable(&manifest, relative) {
        return Err(PortcoveError::verification(
            "prepared metadata cannot be mutable",
        ));
    }
    manifest
        .files
        .into_iter()
        .find(|file| file.path == relative)
        .ok_or_else(|| {
            PortcoveError::not_found("prepared metadata is not in the admitted manifest")
        })
}

pub(crate) fn verified_launch_subject(install: &InstallRecord) -> Result<[u8; 32]> {
    let manifest = verified_manifest(install)?;
    let platform = manifest.platform.ok_or_else(|| {
        PortcoveError::verification("accepted launch checks require the retained manifest platform")
    })?;
    crate::definition_repository::publisher_policy::launch_assessment::verified_subject_key(
        install, platform,
    )
}

/// Validate the actual destination where a runtime will be used. Integrity-only
/// inspections also run on outgoing builds and on temporary copies.
pub(crate) fn check_retained_launch_destination(
    install: &InstallRecord,
    target: &Path,
) -> Result<()> {
    let manifest = verified_manifest(install)?;
    crate::runtime_path_policy::check_artifact_destination(
        &manifest.port_id,
        &manifest.artifact.sha256,
        manifest.platform,
        target,
    )?;
    check_contract_runtime_paths(install, target, &manifest)
}

pub(crate) fn check_retained_runtime_paths(install: &InstallRecord, target: &Path) -> Result<()> {
    check_contract_runtime_paths(install, target, &verified_manifest(install)?)
}

fn check_contract_runtime_paths(
    install: &InstallRecord,
    target: &Path,
    manifest: &InstallManifest,
) -> Result<()> {
    let Some(contract) = &manifest.retained_contract else {
        return Ok(());
    };
    let catalog = contract.catalog(&install.port_id)?;
    let port = catalog.port(&install.port_id)?;
    let checks_immutable_originals = port.windows_runtime_path_policy
        == Some(crate::WindowsRuntimePathPolicy::PrintableAsciiMaxPath)
        && crate::preparation::source::native(port);
    if port.windows_runtime_path_policy
        != Some(crate::WindowsRuntimePathPolicy::RelativeFileMaxPath)
        && !checks_immutable_originals
    {
        return Ok(());
    }
    let platform = manifest.platform.ok_or_else(|| {
        PortcoveError::verification("runtime path policy requires the retained platform")
    })?;
    crate::runtime_path_policy::check_package_paths(
        port,
        platform,
        target,
        manifest.files.iter().map(|member| member.path.as_str()),
    )?;
    let executable = target.join(&manifest.selected_executable);
    crate::runtime_path_policy::check_executable(port, platform, &executable)?;
    let observed_executable = install.path.join(&manifest.selected_executable);
    let observed_working = crate::adapter::launch_working_directory(
        port,
        &install.path,
        &observed_executable,
        platform,
    )?;
    let relative = observed_working.strip_prefix(&install.path).map_err(|_| {
        PortcoveError::verification("runtime working directory escaped its installation")
    })?;
    crate::runtime_path_policy::check_working_directory(port, platform, &target.join(relative))
}

/// How a registered build was obtained, read from its hash-verified manifest.
pub(crate) fn recorded_acquisition(
    install: &InstallRecord,
) -> Result<crate::release::RecordedAcquisition> {
    let manifest = verified_manifest(install)?;
    Ok(crate::release::RecordedAcquisition {
        facts_recorded: manifest.acquisition_facts_recorded,
        uploader_continuity: manifest.uploader_continuity,
        acquired_at: manifest.acquired_at,
        adopted_tree: install
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.origin == RuntimeOrigin::AdoptedTree),
    })
}

pub(crate) fn recorded_package_variant(
    install: &InstallRecord,
) -> Result<Option<crate::ManagedPackageVariant>> {
    // Builds without a verified manifest cannot supply retained choice evidence.
    if install.manifest_sha256.is_empty() {
        return Ok(None);
    }
    let manifest = verified_manifest(install)?;
    if let Some(variant) = manifest.saved_package_variant {
        variant.require_installed(install, manifest.platform)?;
        return Ok(Some(variant));
    }
    if install.channel != crate::ReleaseChannel::Beta
        || !install.verified
        || !manifest.acquisition_facts_recorded
        || install
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.origin == RuntimeOrigin::AdoptedTree)
    {
        return Ok(None);
    }
    let (Some(identity), Some(contract), Some(platform)) = (
        manifest.github_artifact_identity,
        manifest.retained_contract,
        manifest.platform,
    ) else {
        return Ok(None);
    };
    let catalog = contract.catalog(&install.port_id)?;
    Ok(crate::ManagedPackageVariant::from_retained_prerelease(
        catalog.port(&install.port_id)?,
        platform,
        install,
        &identity,
    ))
}

fn require_explicit_package_proof(
    port: &crate::PortDefinition,
    variant: &crate::ManagedPackageVariant,
    version: &str,
    name: &str,
    identity: Option<&crate::definition_acquisition::GithubArtifactIdentity>,
    commit: Option<&str>,
) -> Result<()> {
    let identity = identity
        .filter(|identity| {
            identity
                .repository
                .eq_ignore_ascii_case(&port.release.repository)
                && identity.repository_id == variant.repository_id()
                && identity.tag == version
        })
        .ok_or_else(|| PortcoveError::verification("explicit package provider identity differs"))?;
    identity.validate()?;
    let commit = commit
        .ok_or_else(|| PortcoveError::verification("explicit package tag proof is missing"))?;
    variant.require_tag_commit(version, name, commit)
}

fn require_unchanged_explicit_tag(
    previous: &crate::definition_acquisition::GithubArtifactIdentity,
    accepted: Option<&str>,
    identity: &crate::definition_acquisition::GithubArtifactIdentity,
    observed: Option<&str>,
) -> Result<()> {
    if let (Some(accepted), Some(observed)) = (accepted, observed)
        && previous.repository_id == identity.repository_id
        && previous.tag == identity.tag
        && accepted != observed
    {
        return Err(PortcoveError::verification(
            "a previously accepted package tag moved to a different commit",
        )
        .detail("reason", "provider_tag_commit_changed"));
    }
    Ok(())
}

fn verified_manifest(install: &InstallRecord) -> Result<InstallManifest> {
    verified_manifest_with_limit(install, None)
}

pub(crate) fn has_archive_data_admission(install: &InstallRecord) -> Result<bool> {
    Ok(verified_manifest(install)?.archive_data_admission.is_some())
}

fn verified_manifest_with_limit(
    install: &InstallRecord,
    maximum_bytes: Option<u64>,
) -> Result<InstallManifest> {
    verified_manifest_with_budget(install, maximum_bytes, None)
}

fn verified_manifest_with_budget(
    install: &InstallRecord,
    maximum_bytes: Option<u64>,
    budget: Option<&mut u64>,
) -> Result<InstallManifest> {
    validate_artifact(&install.artifact)?;
    if install.manifest_sha256.len() != 64
        || !install
            .manifest_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(PortcoveError::verification(
            "install has no current immutable manifest identity",
        ));
    }
    let manifest_path = install.path.join(".portcove-manifest.json");
    let maximum_bytes = match budget.as_deref() {
        Some(0) => {
            return Err(PortcoveError::unsupported(
                "browsing metadata budget reached",
            ));
        }
        Some(remaining) => Some(maximum_bytes.unwrap_or(*remaining).min(*remaining)),
        None => maximum_bytes,
    };
    let read = match maximum_bytes {
        Some(limit) => crate::external_runtime::read_stable_metadata(&manifest_path, limit)
            .map_err(std::io::Error::other),
        None => fs::read(&manifest_path),
    };
    if let Some(remaining) = budget {
        let spent = read
            .as_ref()
            .map_or(maximum_bytes.unwrap_or(*remaining), |bytes| {
                bytes.len() as u64
            });
        *remaining = remaining.saturating_sub(spent);
    }
    let bytes = read.map_err(|_| {
        PortcoveError::verification(format!("manifest is missing for {}", install.port_id))
    })?;
    let actual_manifest_sha256 = hex::encode(Sha256::digest(&bytes));
    if actual_manifest_sha256 != install.manifest_sha256 {
        return Err(PortcoveError::verification(
            "install manifest bytes do not match the registered identity",
        ));
    }
    let manifest: InstallManifest = serde_json::from_slice(&bytes)?;
    if let Some(identity) = &manifest.github_artifact_identity {
        identity.validate()?;
    }
    if let Some(variant) = manifest
        .saved_package_variant
        .as_ref()
        .filter(|variant| variant.requires_explicit_proof())
    {
        variant.require_installed(install, manifest.platform)?;
        let contract = manifest.retained_contract.as_ref().ok_or_else(|| {
            PortcoveError::verification("explicit package choice has no retained port contract")
        })?;
        let catalog = contract.catalog(&install.port_id)?;
        let port = catalog.port(&install.port_id)?;
        let platform = manifest.platform.ok_or_else(|| {
            PortcoveError::verification("explicit package choice has no retained platform")
        })?;
        variant.require_contract(port, install.channel, platform)?;
        require_explicit_package_proof(
            port,
            variant,
            &install.version,
            &install.artifact.asset_name,
            manifest.github_artifact_identity.as_ref(),
            manifest.explicit_package_tag_commit.as_deref(),
        )?;
    } else if manifest.explicit_package_tag_commit.is_some() {
        return Err(PortcoveError::verification(
            "unexpected retained explicit package tag proof",
        ));
    }
    let selected = manifest_relative(
        &install.path,
        &install.path.join(&install.selected_executable),
    )?;
    let mut manifest_paths = std::collections::BTreeSet::new();
    for file in &manifest.files {
        manifest_member(&install.path, &file.path)?;
        if file.sha256.len() != 64
            || !file.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
            || !manifest_paths.insert(file.path.as_str())
        {
            return Err(PortcoveError::verification(
                "install manifest contains an invalid or duplicate file identity",
            ));
        }
    }
    for mutable in &manifest.mutable_paths {
        manifest_member(&install.path, mutable)?;
    }
    for pattern in &manifest.mutable_file_patterns {
        pattern.pattern.validate()?;
        if let Some(directory) = &pattern.directory {
            manifest_member(&install.path, directory)?;
        }
        if pattern.matches(&selected)
            || manifest.runtime_root.as_ref().is_some_and(|runtime| {
                pattern.directory.as_ref().is_some_and(|directory| {
                    directory == runtime || directory.starts_with(&format!("{runtime}/"))
                })
            })
        {
            return Err(PortcoveError::verification(
                "mutable file pattern overlaps the executable or immutable runtime",
            ));
        }
    }
    if !matches!(manifest.schema_version, 2..=8)
        || (manifest.schema_version == 8) != manifest.archive_data_admission.is_some()
        || (manifest.schema_version == 7) != manifest.shared_preferences.is_some()
        || (manifest.schema_version < 6 && manifest.retained_contract.is_some())
        || (manifest.schema_version >= 6 && manifest.retained_contract.is_none())
        || (manifest.retained_contract.is_none()
            && (!manifest.shipped_settings_defaults.is_empty()
                || !manifest.shipped_settings_capture_gaps.is_empty()))
        || (manifest.schema_version < 4 && !manifest.mutable_file_patterns.is_empty())
        || (manifest.schema_version < 5
            && (manifest.platform.is_some() || manifest.files.iter().any(|file| file.executable)))
        || (manifest.schema_version >= 5 && manifest.platform.is_none())
        || (manifest.schema_version == 2 && manifest.runtime.is_some())
        || manifest.runtime != install.runtime
        || manifest.install_id != install.id
        || manifest.port_id != install.port_id
        || manifest.version != install.version
        || manifest.artifact != install.artifact
        || manifest.selected_executable != selected
        || !manifest.files.iter().any(|file| {
            file.path == selected
                && file.critical
                && (!manifest
                    .platform
                    .is_some_and(crate::permissions::platform_requires_executable)
                    || file.executable)
        })
    {
        return Err(PortcoveError::verification(
            "install manifest identity does not match the registered install",
        ));
    }
    validate_runtime_manifest(&manifest)?;
    if let Some(contract) = &manifest.retained_contract {
        let catalog = contract.catalog(&install.port_id)?;
        let port = catalog.port(&install.port_id)?;
        let platform = manifest
            .platform
            .ok_or_else(|| PortcoveError::verification("retained manifest has no platform"))?;
        crate::game_settings::verify_shipped_defaults(
            port,
            platform,
            install.channel,
            &manifest.version,
            &manifest.artifact.sha256,
            &manifest.shipped_settings_defaults,
            &manifest.shipped_settings_capture_gaps,
        )?;
        crate::managed_runtime_policy::require_native_appimage_artifact(
            port,
            platform,
            &manifest.artifact.asset_name,
        )?;
        crate::native_external_profile::vcmi::require_archive(
            port,
            platform,
            &manifest.artifact.asset_name,
        )?;
        if let Some(admission) = &manifest.archive_data_admission {
            crate::archive_data_transition::effective_port(install, &catalog, admission)?;
        }
        crate::managed_shared_preferences::require_artifact(
            catalog.port(&install.port_id)?,
            &install.version,
            &install.artifact,
            manifest.platform,
        )?;
        match (
            catalog.port(&install.port_id)?.managed_shared_preferences,
            &manifest.shared_preferences,
        ) {
            (None, None) => {}
            (Some(_), Some(accepted)) => accepted.validate_for(catalog.port(&install.port_id)?)?,
            _ => {
                return Err(PortcoveError::verification(
                    "retained manifest has no matching shared-preferences acceptance",
                ));
            }
        }
        crate::runtime_data_policy::require_artifact(
            catalog.port(&install.port_id)?,
            &install.version,
            &install.artifact,
            manifest.platform,
        )?;
        crate::managed_initialization::require_artifact(
            catalog.port(&install.port_id)?,
            &install.version,
            &install.artifact,
            manifest.platform,
        )?;
        if contract.preparation_mode() == Some(crate::PreparationMode::SourceOnly) {
            let port = catalog.port(&install.port_id)?;
            if !manifest.files.iter().any(|file| {
                file.path == crate::preparation::source::RECEIPT
                    && file.critical
                    && file.size > 0
                    && file.size <= 1024 * 1024
            }) {
                return Err(PortcoveError::verification(
                    "sealed runtime originals have no authenticated input receipt",
                ));
            }
            let platform = manifest.platform.ok_or_else(|| {
                PortcoveError::verification("sealed originals have no recorded host")
            })?;
            let working = crate::adapter::launch_working_directory(
                port,
                &install.path,
                &install.path.join(&manifest.selected_executable),
                platform,
            )?;
            for output in crate::preparation::source::outputs(port) {
                let relative = manifest_relative(&install.path, &working.join(output))?;
                if !manifest.files.iter().any(|file| {
                    file.critical
                        && (file.path == relative || file.path.starts_with(&format!("{relative}/")))
                }) {
                    return Err(PortcoveError::verification(
                        "sealed runtime original is absent from the critical manifest",
                    ));
                }
            }
        }
        if contract.preparation_mode() == Some(crate::PreparationMode::Ghostship200Legacy) {
            if manifest.platform != Some(Platform::WindowsX86_64) {
                return Err(PortcoveError::verification(
                    "legacy prepared manifest is not the reviewed Windows target",
                ));
            }
            crate::preparation::legacy_execution_contract(
                catalog.port(&install.port_id)?,
                install,
                Platform::WindowsX86_64,
            )?;
            for (path, maximum) in [
                (crate::preparation::RECEIPT_FILE, 1024 * 1024),
                ("prepared-game-data/sm64.o2r", 512 * 1024 * 1024),
            ] {
                if !manifest.files.iter().any(|file| {
                    file.path == path && file.critical && file.size > 0 && file.size <= maximum
                }) {
                    return Err(PortcoveError::verification(
                        "legacy prepared manifest lacks a bounded critical receipt or generated archive",
                    ));
                }
            }
        }
    }
    Ok(manifest)
}

fn manifest_runtime(
    qualification: &InstallQualification,
    files: &[ManifestFile],
    root: Option<&str>,
) -> Result<Option<RuntimeIdentity>> {
    let Some(spec) = &qualification.runtime else {
        return Ok(None);
    };
    let root =
        root.ok_or_else(|| PortcoveError::verification("runtime manifest root is missing"))?;
    let mut identity = spec.identity();
    if qualification.runtime_origin == RuntimeOrigin::AdoptedTree {
        identity.origin = RuntimeOrigin::AdoptedTree;
        identity.artifact = adopted_runtime_artifact(files, root)?;
    }
    Ok(Some(identity))
}

fn adopted_runtime_artifact(files: &[ManifestFile], root: &str) -> Result<ArtifactIdentity> {
    let prefix = format!("{root}/");
    let members: Vec<_> = files
        .iter()
        .filter(|file| file.path.starts_with(&prefix))
        .collect();
    Ok(ArtifactIdentity {
        asset_name: "adopted-runtime-tree".into(),
        sha256: hex::encode(Sha256::digest(serde_json::to_vec(&members)?)),
        size: members.iter().try_fold(0_u64, |total, file| {
            total
                .checked_add(file.size)
                .ok_or_else(|| PortcoveError::verification("runtime tree size overflowed"))
        })?,
    })
}

fn validate_runtime_manifest(manifest: &InstallManifest) -> Result<()> {
    let (identity, root) = match (&manifest.runtime, &manifest.runtime_root) {
        (None, None) => return Ok(()),
        (Some(identity), Some(root)) => (identity, root),
        _ => {
            return Err(PortcoveError::verification(
                "runtime manifest identity is incomplete",
            ));
        }
    };
    validate_artifact(&identity.artifact)?;
    for path in [
        root,
        &identity.target_directory,
        &identity.executable,
        &identity.archive_root,
    ] {
        crate::archive::validate_relative_path(path, false)?;
    }
    let executable = format!("{root}/{}", identity.executable);
    if !manifest.files.iter().any(|file| {
        file.path == executable
            && file.critical
            && (!manifest
                .platform
                .is_some_and(crate::permissions::platform_requires_executable)
                || manifest.schema_version < 5
                || file.executable)
    }) || manifest.files.iter().any(|file| !file.critical)
        || manifest.mutable_paths.iter().any(|path| {
            root == path
                || root.starts_with(&format!("{path}/"))
                || path.starts_with(&format!("{root}/"))
        })
    {
        return Err(PortcoveError::verification(
            "runtime-dependent installations require complete immutable critical coverage",
        ));
    }
    if identity.origin == RuntimeOrigin::AdoptedTree
        && identity.artifact != adopted_runtime_artifact(&manifest.files, root)?
    {
        return Err(PortcoveError::verification(
            "adopted runtime tree does not match its recorded identity",
        ));
    }
    Ok(())
}

pub(crate) fn manifest_member(root: &Path, relative: &str) -> Result<PathBuf> {
    use std::path::Component;

    let path = Path::new(relative);
    if relative.is_empty()
        || relative.contains('\\')
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(PortcoveError::verification(
            "install manifest contains an unsafe relative path",
        ));
    }
    Ok(root.join(path))
}

fn validate_artifact(artifact: &ArtifactIdentity) -> Result<()> {
    if artifact.asset_name.is_empty()
        || artifact.sha256.len() != 64
        || !artifact.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(PortcoveError::verification(
            "install has no valid immutable artifact identity",
        ));
    }
    Ok(())
}

fn artifact_storage_key(sha256: &str) -> Result<String> {
    let artifact = ArtifactIdentity {
        asset_name: "storage-key".into(),
        sha256: sha256.to_ascii_lowercase(),
        size: 0,
    };
    validate_artifact(&artifact)?;
    Ok(artifact.sha256)
}

pub(crate) fn local_artifact_identity(
    root: &Path,
    qualification: &InstallQualification,
) -> Result<ArtifactIdentity> {
    let selected = resolve_declared_executable(root, qualification)?;
    let (files, _) = manifest_files(root, qualification, &selected)?;
    let mut hasher = Sha256::new();
    let mut size = 0_u64;
    for file in files {
        hasher.update(file.path.as_bytes());
        hasher.update([0]);
        hasher.update(file.size.to_le_bytes());
        hasher.update(file.sha256.as_bytes());
        if crate::permissions::platform_requires_executable(qualification.platform) {
            hasher.update([u8::from(file.executable)]);
        }
        size = size
            .checked_add(file.size)
            .ok_or_else(|| PortcoveError::verification("local artifact size overflowed"))?;
    }
    Ok(ArtifactIdentity {
        asset_name: "local-adoption".into(),
        sha256: hex::encode(hasher.finalize()),
        size,
    })
}

pub(crate) fn resolve_declared_executable(
    root: &Path,
    qualification: &InstallQualification,
) -> Result<PathBuf> {
    let search_root = qualification
        .runtime_subdirectory
        .as_deref()
        .map(|relative| root.join(relative))
        .unwrap_or_else(|| root.to_path_buf());
    if !search_root.is_dir() || !search_root.starts_with(root) {
        return Err(PortcoveError::verification(
            "declared runtime directory is missing or escaped the install",
        ));
    }
    refuse_symlink_path_within(root, &search_root, "declared runtime directory")?;
    let platform = qualification.platform;
    let allow_one_wrapper = qualification.external_profile_policy
        == Some(crate::ExternalProfilePolicy::Z2rsDesktopV1)
        && matches!(platform, Platform::MacosX86_64 | Platform::MacosAarch64);
    let executable = resolve_executable_hints_with_wrapper(
        &search_root,
        platform,
        &qualification.executable_hints,
        "declared executable",
        allow_one_wrapper,
    )?;
    if qualification.native_mac_bundle_tar_xz {
        let relative = manifest_relative(root, &executable)?;
        let owned_executable = fs::canonicalize(root)?.join(relative);
        if !crate::permissions::is_platform_binary(&owned_executable, platform)? {
            return Err(PortcoveError::verification(
                "the Mac bundle executable has no matching Mach-O architecture",
            ));
        }
    }
    match qualification.external_profile_policy {
        Some(crate::ExternalProfilePolicy::Z2rsDesktopV1) => {
            crate::native_external_profile::z2rs::require_unix_player(&executable, platform)?;
        }
        Some(crate::ExternalProfilePolicy::RecompDirectV1) if platform == Platform::LinuxX86_64 => {
            crate::native_external_profile::recomp_direct::require_linux_player(&executable)?;
        }
        Some(crate::ExternalProfilePolicy::Doom3LinuxV1) if platform == Platform::LinuxX86_64 => {
            crate::native_external_profile::doom3_linux::require_payload(&executable)?;
        }
        Some(crate::ExternalProfilePolicy::OpenjkUnixV1)
            if crate::native_external_profile::openjk::applies_to(platform) =>
        {
            crate::native_external_profile::openjk::require_payload(&executable, platform)?;
        }
        _ => {}
    }
    Ok(executable)
}

/// A managed preparation route runs the setup program its package declares.
/// Resolve it in the staged package exactly as preparation will, so a package
/// that could never be prepared is refused before anything is published.
/// `has_current_installation` keeps the refusal true to the state: an update
/// leaves the current installation unchanged, a first install adds nothing.
/// It is read only on refusal, so ports without a setup program never open
/// the library for it, and a failed read cannot hide the refusal.
fn require_declared_setup_program(
    port: &PortDefinition,
    payload_root: &Path,
    qualification: &InstallQualification,
    has_current_installation: impl FnOnce() -> Result<bool>,
) -> Result<()> {
    if qualification.setup_executable_hints.is_empty() {
        return Ok(());
    }
    let selected = resolve_declared_executable(payload_root, qualification)?;
    let working = crate::adapter::launch_working_directory(
        port,
        payload_root,
        &selected,
        qualification.platform,
    )?;
    resolve_executable_hints(
        &working,
        qualification.platform,
        &qualification.setup_executable_hints,
        "setup executable",
    )
    .map(|_| ())
    .map_err(|error| {
        let outcome = match has_current_installation() {
            Ok(true) => "Portcove did not install it. Your current installation is unchanged.",
            Ok(false) => "nothing was installed.",
            Err(_) => "Portcove did not install it.",
        };
        PortcoveError::verification(format!(
            "This download does not contain the setup program this game needs, so {outcome} Choose another release, or report the missing setup program to the port's maintainers."
        ))
        .detail("port_id", &port.id)
        .detail(
            "expected_setup_program",
            qualification.setup_executable_hints.join(", "),
        )
        .detail("cause", error.message)
    })
}

pub(crate) fn resolve_executable_hints(
    search_root: &Path,
    platform: Platform,
    hints: &[String],
    label: &str,
) -> Result<PathBuf> {
    resolve_executable_hints_with_wrapper(search_root, platform, hints, label, false)
}

fn resolve_executable_hints_with_wrapper(
    search_root: &Path,
    platform: Platform,
    hints: &[String],
    label: &str,
    allow_one_wrapper: bool,
) -> Result<PathBuf> {
    let found = locate_executable_hints(search_root, platform, hints, label, allow_one_wrapper)?;
    crate::permissions::require_platform_executable(&found, platform, label)?;
    Ok(found)
}

/// Grant execution to the declared program of a package whose archive carries no executable
/// bit, only when the file verifies as a binary for the platform.
pub(crate) fn grant_declared_executable(
    root: &Path,
    qualification: &InstallQualification,
) -> Result<()> {
    let search_root = qualification
        .runtime_subdirectory
        .as_deref()
        .map(|relative| root.join(relative))
        .unwrap_or_else(|| root.to_path_buf());
    if !search_root.starts_with(root) {
        return Err(PortcoveError::verification(
            "declared runtime directory escaped the install",
        ));
    }
    refuse_symlink_path_within(root, &search_root, "declared runtime directory")?;
    let found = locate_executable_hints(
        &search_root,
        qualification.platform,
        &qualification.executable_hints,
        "declared executable",
        false,
    )?;
    crate::permissions::grant_verified_executable(
        &found,
        qualification.platform,
        "declared executable",
    )
}

fn locate_executable_hints(
    search_root: &Path,
    platform: Platform,
    hints: &[String],
    label: &str,
    allow_one_wrapper: bool,
) -> Result<PathBuf> {
    if !search_root.is_dir() {
        return Err(PortcoveError::verification(format!(
            "{label} search root is missing"
        )));
    }
    let mut files = walk_files(search_root)?;
    files.sort();
    for hint in hints {
        crate::archive::validate_relative_path(hint, false).map_err(|_| {
            PortcoveError::verification(format!("{label} hint is not a safe relative path"))
                .detail("hint", hint)
        })?;
        let path_aware = hint.contains('/');
        let mut matches = files
            .iter()
            .filter(|path| {
                if path_aware {
                    manifest_relative(search_root, path).is_ok_and(|relative| {
                        relative.eq_ignore_ascii_case(hint)
                            || (allow_one_wrapper
                                && relative
                                    .split_once('/')
                                    .is_some_and(|(_, inner)| inner.eq_ignore_ascii_case(hint)))
                    })
                } else {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.eq_ignore_ascii_case(hint))
                }
            })
            .cloned()
            .collect::<Vec<_>>();
        if matches.len() > 1 {
            matches.sort();
            let candidates = matches
                .iter()
                .map(|path| manifest_relative(search_root, path))
                .collect::<Result<Vec<_>>>()?;
            return Err(
                PortcoveError::conflict(format!("{label} hint is ambiguous"))
                    .detail("hint", hint)
                    .detail("candidates", candidates.join(", ")),
            );
        }
        if let Some(found) = matches.pop() {
            return Ok(found);
        }
    }
    Err(PortcoveError::verification(format!(
        "none of the {label} hints for {platform:?} were found"
    )))
}

fn manifest_relative(root: &Path, path: &Path) -> Result<String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| PortcoveError::verification("manifest path escaped install root"))?;
    let value = relative
        .to_str()
        .ok_or_else(|| PortcoveError::verification("manifest paths must be valid Unicode"))?;
    if value.is_empty() || value.split(['/', '\\']).any(|component| component == "..") {
        return Err(PortcoveError::verification(
            "manifest contains an unsafe path",
        ));
    }
    Ok(value.replace('\\', "/"))
}

/// `relative` equals `root` or lies beneath it, without allocating a prefix.
fn relative_is_within(relative: &str, root: &str) -> bool {
    relative
        .strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn full_immutable_integrity(
    manifest: &InstallManifest,
    install: &InstallRecord,
    fallback: bool,
) -> Result<bool> {
    let staged_source = match &manifest.retained_contract {
        Some(contract) => {
            let catalog = contract.catalog(&install.port_id)?;
            let port = catalog.port(&install.port_id)?;
            matches!(
                port.adapter,
                AdapterKind::StagedSourcePortable
                    | AdapterKind::NativePortable
                    | AdapterKind::GeneratedCache
            ) || port.n64_runtime_at_executable_parent
        }
        None => fallback,
    };
    if staged_source {
        return Ok(true);
    }
    // Historical manifests did not mark nested executable companions critical.
    // Classify from authenticated members, never today's filesystem or mutable
    // projection: a deleted helper must not turn off complete verification.
    let selected = Path::new(&manifest.selected_executable);
    let platform = manifest.platform.unwrap_or(Platform::current()?);
    Ok(manifest.files.iter().any(|file| {
        let path = Path::new(&file.path);
        path.parent() != selected.parent()
            && (file.executable || is_executable_companion_name(path, platform))
            && !manifest.mutable_paths.iter().any(|mutable| {
                file.path == *mutable || file.path.starts_with(&format!("{mutable}/"))
            })
            && !manifest
                .mutable_file_patterns
                .iter()
                .any(|pattern| pattern.matches(&file.path))
    }))
}

fn refuse_staged_redirect(path: &Path, metadata: &fs::Metadata) -> Result<()> {
    #[cfg(windows)]
    let redirected = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes()
            & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
            != 0
    };
    #[cfg(not(windows))]
    let redirected = metadata.file_type().is_symlink();
    if redirected
        || metadata.file_type().is_symlink()
        || (!metadata.is_file() && !metadata.is_dir())
    {
        return Err(PortcoveError::verification(
            "staged-source install contains a redirect or unsafe object",
        )
        .detail("path", path.display().to_string()));
    }
    Ok(())
}

pub(crate) fn require_staged_path(root: &Path, path: &Path) -> Result<()> {
    for candidate in path
        .ancestors()
        .take_while(|candidate| candidate.starts_with(root))
    {
        match fs::symlink_metadata(candidate) {
            Ok(metadata) => refuse_staged_redirect(candidate, &metadata)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// Unlike the legacy inventory walker, this never skips a redirected member.
/// Bound directories as well as files, and feed this one inventory to verification.
fn staged_install_files(root: &Path) -> Result<Vec<PathBuf>> {
    require_staged_path(root, root)?;
    let mut pending = vec![(root.to_owned(), 0_usize)];
    let mut files = Vec::new();
    let mut entries = 0_usize;
    while let Some((directory, depth)) = pending.pop() {
        if depth > 64 {
            return Err(PortcoveError::verification(
                "staged-source install exceeds traversal depth",
            ));
        }
        require_staged_path(root, &directory)?;
        for entry in fs::read_dir(&directory)? {
            entries += 1;
            if entries > 100_000 {
                return Err(PortcoveError::verification(
                    "staged-source install exceeds entry budget",
                ));
            }
            let path = entry?.path();
            let metadata = fs::symlink_metadata(&path)?;
            refuse_staged_redirect(&path, &metadata)?;
            if metadata.is_dir() {
                pending.push((path, depth + 1));
            } else {
                files.push(path);
            }
        }
    }
    Ok(files)
}

// Exact v1.2.3 artifacts observed writing regular settings/cache files
// beside the executable. Other versions retain ordinary unknown-file reporting.
fn reviewed_g_diffuser_cache(install: &InstallRecord, platform: Platform) -> Option<&'static str> {
    if install.port_id != "g-diffuser" || install.version != "v1.2.3" {
        return None;
    }
    let artifact = &install.artifact;
    match (
        platform,
        artifact.asset_name.as_str(),
        artifact.size,
        artifact.sha256.as_str(),
    ) {
        (
            Platform::WindowsX86_64,
            "G-Diffuser-v1.2.3-windows-x64.zip",
            8_127_887,
            "fd92ab7998a32a3d6d8adab7e6c1d399d62ed6ef32320ddba8fd0d4a137d5d72",
        ) => Some("gdiffuser-shadercache-d3d11.bin"),
        (
            Platform::LinuxX86_64,
            "G-Diffuser-v1.2.3-linux-x64.tar.gz",
            11_232_874,
            "8ee7086bb255a350539572e6b148db46ffd4dce9f5d5e518a67427446b51f2bb",
        ) => Some("gdiffuser-shadercache-opengl.bin"),
        _ => None,
    }
}

fn require_optional_mutable_file(path: &Path) -> Result<()> {
    // Unlike a best-effort existence probe, an inaccessible ancestor is not
    // evidence of an absent file. Check every existing ancestor before opening.
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) => {
                #[cfg(windows)]
                let reparse = {
                    use std::os::windows::fs::MetadataExt;
                    metadata.file_attributes()
                        & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
                        != 0
                };
                #[cfg(not(windows))]
                let reparse = false;
                if metadata.file_type().is_symlink() || reparse {
                    return Err(PortcoveError::verification(
                        "compatibility runtime file has a linked ancestor; preserve it and review the conflict",
                    ).detail("path", path.display().to_string()));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(metadata) if metadata.is_file() => {
            // Reuse the no-follow/single-link handle check without reading any
            // payload. A mutable data leaf cannot alias another file.
            drop(crate::external_runtime::open_single_link_file(path)?);
            Ok(())
        }
        Ok(_) => Err(PortcoveError::verification(
            "compatibility runtime file is not a regular file; preserve it and review the conflict",
        )
        .detail("path", path.display().to_string())),
    }
}

fn is_regular_file_without_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink())
}

pub(crate) fn refuse_symlink_path_within(root: &Path, path: &Path, label: &str) -> Result<()> {
    for candidate in path
        .ancestors()
        .take_while(|candidate| candidate.starts_with(root))
    {
        if fs::symlink_metadata(candidate).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
            return Err(PortcoveError::verification(format!(
                "{label} traverses a symlink inside the install"
            ))
            .detail("path", candidate.display().to_string()));
        }
    }
    Ok(())
}

fn manifest_path_is_mutable(manifest: &InstallManifest, relative: &str) -> bool {
    manifest
        .mutable_file_patterns
        .iter()
        .any(|pattern| pattern.matches(relative))
        || manifest
            .mutable_paths
            .iter()
            .any(|mutable| relative == mutable || relative.starts_with(&format!("{mutable}/")))
}

fn mutable_file_pattern_failures(
    install_root: &Path,
    manifest: &InstallManifest,
) -> Result<Vec<String>> {
    let selected = install_root.join(&manifest.selected_executable);
    let platform = manifest.platform.unwrap_or(Platform::current()?);
    let mut failures = std::collections::BTreeSet::new();
    for pattern in &manifest.mutable_file_patterns {
        let directory = pattern
            .directory
            .as_deref()
            .map(|relative| manifest_member(install_root, relative))
            .transpose()?
            .unwrap_or_else(|| install_root.to_path_buf());
        refuse_symlink_path_within(install_root, &directory, "mutable file pattern directory")?;
        let entries = match fs::read_dir(&directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            result => result?,
        };
        for entry in entries {
            let entry = entry?;
            let name = crate::path::unicode(Path::new(&entry.file_name()), "mutable filename")?;
            if !pattern.pattern.matches(&name) {
                continue;
            }
            let candidate = entry.path();
            let relative = manifest_relative(install_root, &candidate)?;
            let file_type = entry.file_type()?;
            if file_type.is_symlink() || !file_type.is_file() {
                failures.insert(format!("invalid mutable-pattern entry: {relative}"));
            } else if is_executable_companion(&candidate, &selected, platform)? {
                failures.insert(format!("unexpected launch-sensitive file: {relative}"));
            }
        }
    }
    Ok(failures.into_iter().collect())
}

fn is_critical_companion(path: &Path, selected: &Path, platform: Platform) -> Result<bool> {
    if path.parent() != selected.parent() {
        return Ok(false);
    }
    if is_critical_companion_name(path, platform) {
        return Ok(true);
    }
    Ok(matches!(
        platform,
        Platform::LinuxX86_64 | Platform::MacosX86_64 | Platform::MacosAarch64
    ) && crate::permissions::executable_intent(path)?)
}

fn is_executable_companion(path: &Path, selected: &Path, platform: Platform) -> Result<bool> {
    if path.parent() != selected.parent() {
        return Ok(false);
    }
    is_executable_member(path, platform)
}

fn is_executable_member(path: &Path, platform: Platform) -> Result<bool> {
    if is_executable_companion_name(path, platform) {
        return Ok(true);
    }
    Ok(matches!(
        platform,
        Platform::LinuxX86_64 | Platform::MacosX86_64 | Platform::MacosAarch64
    ) && crate::permissions::executable_intent(path)?)
}

/// Proxy DLL names whose loaders read a same-named `.ini` or `.cfg` beside the
/// executable. Ultimate ASI Loader documents these proxy names and reads
/// `<proxy>.ini` (github.com/ThirteenAG/Ultimate-ASI-Loader, "Usage" and
/// "Configuration"); Special K reads `<proxy>.ini` for the same wrapper names
/// (wiki.special-k.info, "Configuration files"); ENBSeries and other wrappers
/// use the same convention.
const LOADER_PROXY_STEMS: &[&str] = &[
    "bink2w64",
    "binkw32",
    "binkw64",
    "d3d8",
    "d3d9",
    "d3d10",
    "d3d11",
    "d3d12",
    "dbghelp",
    "ddraw",
    "dinput",
    "dinput8",
    "dsound",
    "dxgi",
    "msacm32",
    "msvfw32",
    "opengl32",
    "version",
    "vorbisfile",
    "winhttp",
    "wininet",
    "winmm",
    "x3daudio1_7",
    "xinput1_1",
    "xinput1_2",
    "xinput1_3",
    "xinput1_4",
    "xinput9_1_0",
    "xinputuap",
];

/// Proxy families with a numbered suffix, matched as `<prefix><1-3 digits>`:
/// `xaudio2_7`, `xaudio2_9`, `d3dcompiler_43`, `d3dcompiler_47` and so on.
const LOADER_PROXY_NUMBERED_PREFIXES: &[&str] = &["xaudio2_", "d3dcompiler_"];

/// Undeclared portable markers that redirect an engine's saves and settings
/// into its own folder, where Portcove never collects them: `portable.txt`
/// (N64 recomp, Ship of Harkinian-family and other portable-marker engines)
/// and every catalog `portable_marker_file` (ZDoom-family
/// `<engine>_portable.ini`, matched as a bounded pattern). A declared marker
/// is a persistent path and never reaches this check.
const PORTABLE_MARKER_NAMES: &[&str] = &["portable.txt"];

/// Exact names a loader, injector or wrapper reads from the executable's folder
/// before or while the game starts:
/// - `reshade.ini`: ReShade's configuration beside the executable, which also
///   names add-on and effect search paths (reshade.me, "Configuration").
/// - `dxvk.conf`: read from the working/executable directory by DXVK
///   (github.com/doitsujin/dxvk, "Configuration").
/// - `enblocal.ini`: ENBSeries; its `[PROXY]` section loads another library
///   (enbdev.com, enblocal.ini reference).
/// - `debug.ini`: reviewed NES/SNES-recomp runtimes open a local TCP
///   arbitrary-path developer interface when it exists beside the executable,
///   even with developer UI off (docs/qualification/
///   yoshi-nes-cycle-windows-2026-10-18.md and
///   prepared-reuse-1-windows-2026-10-18.md).
/// - `override.cfg`: Godot reads it beside the executable and lets it replace
///   project settings, including autoloaded scripts and scenes
///   (docs.godotengine.org, "ProjectSettings", override.cfg).
/// - `pyvenv.cfg`: CPython reads it beside the interpreter to choose its
///   `home` and site-packages (docs.python.org, "venv" and "sys.path
///   initialization").
const LOADER_CONFIG_NAMES: &[&str] = &[
    "reshade.ini",
    "dxvk.conf",
    "enblocal.ini",
    "debug.ini",
    "override.cfg",
    "pyvenv.cfg",
];

/// Whether a newly introduced name beside the selected executable is one a
/// loader reads (PCV-REAUD-003 from #237, narrowed by owner decision on
/// November 14, 2026 for #5359). Case-insensitive, by exact name or bounded
/// suffix. Programs and libraries are classified separately and stay hazards
/// everywhere; ordinary settings files are not on this list.
/// - `<proxy>.ini` / `<proxy>.cfg` for [`LOADER_PROXY_STEMS`].
/// - `*.exe.config`: .NET application configuration, which can redirect
///   assembly binding and probing (learn.microsoft.com, "Configuring apps by
///   using configuration files").
/// - `*.dll.config`: Mono per-assembly configuration can redirect P/Invoke
///   library loading (mono-project.com, "Interop with Native Libraries",
///   "Library Names").
/// - `*.exe.manifest`: an external side-by-side application manifest the
///   Windows loader reads for DLL activation contexts (learn.microsoft.com,
///   "Application manifests").
/// - `*.exe.local`: DLL redirection file or folder (learn.microsoft.com,
///   "Dynamic-link library redirection").
/// - `*.runtimeconfig.dev.json`: .NET additional probing paths for the host
///   (github.com/dotnet/runtime, "host probing").
/// - `*._pth`: the embeddable CPython path file that replaces `sys.path`
///   (docs.python.org, "sys.path initialization").
/// - [`PORTABLE_MARKER_NAMES`] and `<engine>_portable.ini`.
pub(crate) fn is_loader_sensitive_name(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    if name.len() > 255 {
        return false;
    }
    if LOADER_CONFIG_NAMES.contains(&name.as_str())
        || PORTABLE_MARKER_NAMES.contains(&name.as_str())
        || [
            ".exe.config",
            ".dll.config",
            ".exe.manifest",
            ".exe.local",
            ".runtimeconfig.dev.json",
            "._pth",
        ]
        .iter()
        .any(|suffix| name.len() > suffix.len() && name.ends_with(suffix))
    {
        return true;
    }
    if let Some(engine) = name.strip_suffix("_portable.ini")
        && (1..=32).contains(&engine.len())
        && engine
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return true;
    }
    name.rsplit_once('.').is_some_and(|(stem, extension)| {
        matches!(extension, "ini" | "cfg")
            && (LOADER_PROXY_STEMS.contains(&stem)
                || LOADER_PROXY_NUMBERED_PREFIXES.iter().any(|prefix| {
                    stem.strip_prefix(prefix).is_some_and(|digits| {
                        (1..=3).contains(&digits.len())
                            && digits.bytes().all(|byte| byte.is_ascii_digit())
                    })
                }))
    })
}

/// The `resources` folder beside the selected executable when the package is
/// Electron-shaped: its manifest ships `resources/app.asar`,
/// `resources/default_app.asar` or `resources/electron.asar`. Electron loads
/// the first of `resources/app`, `resources/app.asar` and
/// `resources/default_app.asar` it finds (electronjs.org, "Application
/// Packaging" and "Application Distribution"), so any new entry under that
/// folder can replace the reviewed main process and is a hazard.
fn electron_resources(manifest: &InstallManifest) -> Option<String> {
    let parent = Path::new(&manifest.selected_executable)
        .parent()
        .map(|parent| parent.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let resources = if parent.is_empty() {
        "resources".to_owned()
    } else {
        format!("{parent}/resources")
    };
    manifest.files.iter().find_map(|file| {
        let (directory, name) = file.path.rsplit_once('/')?;
        (directory.eq_ignore_ascii_case(&resources)
            && matches!(
                name.to_ascii_lowercase().as_str(),
                "app.asar" | "default_app.asar" | "electron.asar"
            ))
        // Keep the manifest's spelling so persistence-root re-rooting also
        // works on case-sensitive hosts. Eligibility compares ASCII aliases.
        .then(|| directory.to_owned())
    })
}

fn is_critical_companion_name(path: &Path, platform: Platform) -> bool {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    is_executable_companion_name(path, platform)
        || matches!(extension.as_deref(), Some("toml" | "ini" | "cfg"))
}

pub(crate) fn is_executable_companion_name(path: &Path, platform: Platform) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    matches!(
        extension.as_deref(),
        Some("dll" | "so" | "dylib" | "bat" | "cmd" | "ps1" | "sh")
    ) || name.contains(".so.")
        || (platform == Platform::WindowsX86_64 && extension.as_deref() == Some("exe"))
}

pub(crate) fn extract_asset(
    source: &Path,
    destination: &Path,
    asset_name: &str,
    expected_size: u64,
    unwrap_inner_archive: bool,
    checkpoint: &dyn Fn() -> Result<()>,
) -> Result<()> {
    let lower = asset_name.to_ascii_lowercase();
    if lower.ends_with(".zip") || lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        extract_archive_with_checkpoint(
            source,
            destination,
            asset_name,
            expected_size,
            checkpoint,
        )?;
        if unwrap_inner_archive {
            unwrap_lone_inner_archive(destination, checkpoint)
        } else {
            Ok(())
        }
    } else if lower.ends_with(".exe") || lower.ends_with(".appimage") {
        crate::archive::validate_relative_path(asset_name, false)?;
        let target = destination.join(asset_name);
        fs::copy(source, &target)?;
        crate::permissions::normalize_archive_entry(&target, false, true)?;
        Ok(())
    } else {
        Err(PortcoveError::unsupported(format!(
            "unsupported package format: {asset_name}"
        )))
    }
}

const INNER_ARCHIVE_STAGE: &str = ".portcove-inner-archive";

/// Some publishers wrap the real package in an outer ZIP as one inner ZIP or TAR.GZ.
/// When the verified outer archive's whole payload is one regular archive file of
/// those kinds, extract it through the same bounded extractor and place its contents
/// at the payload root. This is one level only; any other payload shape is left
/// exactly as extracted.
fn unwrap_lone_inner_archive(root: &Path, checkpoint: &dyn Fn() -> Result<()>) -> Result<()> {
    let mut entries = fs::read_dir(root)?;
    let Some(only) = entries.next().transpose()? else {
        return Ok(());
    };
    if entries.next().is_some() {
        return Ok(());
    }
    let name = only.file_name();
    let Some(name) = name.to_str() else {
        return Ok(());
    };
    let path = only.path();
    let metadata = fs::symlink_metadata(&path)?;
    let lower = name.to_ascii_lowercase();
    if !metadata.is_file()
        || !(lower.ends_with(".zip") || lower.ends_with(".tar.gz") || lower.ends_with(".tgz"))
    {
        return Ok(());
    }
    let stage = root.join(INNER_ARCHIVE_STAGE);
    fs::create_dir(&stage)?;
    extract_archive_with_checkpoint(&path, &stage, name, metadata.len(), checkpoint)?;
    fs::remove_file(&path)?;
    for entry in fs::read_dir(&stage)? {
        checkpoint()?;
        let entry = entry?;
        if entry.file_name() == INNER_ARCHIVE_STAGE {
            return Err(PortcoveError::verification(
                "inner archive uses a reserved extraction name",
            ));
        }
        fs::rename(entry.path(), root.join(entry.file_name()))?;
    }
    fs::remove_dir(&stage)?;
    Ok(())
}

fn normalize_standalone_appimage(
    root: &Path,
    artifact: &ArtifactIdentity,
    qualification: &InstallQualification,
) -> Result<()> {
    if qualification.platform != Platform::LinuxX86_64
        || !artifact
            .asset_name
            .to_ascii_lowercase()
            .ends_with(".appimage")
        || qualification.runtime_subdirectory.is_some()
    {
        return Ok(());
    }
    // Archive packages and previously installed layouts may still use other
    // executable names. Only a unique AppImage hint can name this raw asset.
    let mut appimage_hints = qualification
        .executable_hints
        .iter()
        .filter(|hint| hint.to_ascii_lowercase().ends_with(".appimage"));
    let (Some(hint), None) = (appimage_hints.next(), appimage_hints.next()) else {
        return Ok(());
    };
    crate::archive::validate_relative_path(hint, false)?;
    crate::archive::validate_relative_path(&artifact.asset_name, false)?;
    if hint.contains(['/', '\\']) || hint.eq_ignore_ascii_case(&artifact.asset_name) {
        return Ok(());
    }
    let source = root.join(&artifact.asset_name);
    refuse_symlink_path_within(root, &source, "standalone AppImage")?;
    crate::permissions::require_platform_executable(
        &source,
        qualification.platform,
        "standalone AppImage",
    )?;
    crate::durability::rename_noreplace(&source, &root.join(hint))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    mod dynamic_policy;
    mod native_paths;
    mod network_download;
    mod package_shape;
    mod resumable_download;
    use std::{
        fs::File,
        sync::{
            Mutex,
            atomic::{AtomicBool, Ordering},
        },
    };

    use sha2::{Digest, Sha256};

    use super::*;

    fn write_test_zip(path: &Path, files: &[(&str, &[u8], u32)], links: &[(&str, &str)]) {
        use std::io::Write as _;

        let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, bytes, mode) in files {
            let options = zip::write::SimpleFileOptions::default().unix_permissions(*mode);
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        for (name, target) in links {
            writer
                .add_symlink(*name, *target, zip::write::SimpleFileOptions::default())
                .unwrap();
        }
        writer.finish().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn nested_mac_bundle_zip_extracts_to_one_resolvable_executable() {
        let temporary = tempfile::tempdir().unwrap();
        let inner = temporary.path().join("Game.zip");
        write_test_zip(
            &inner,
            &[
                ("Game.app/Contents/MacOS/Game", b"main", 0o755),
                (
                    "Game.app/Contents/Frameworks/libz.1.3.2.dylib",
                    b"zlib",
                    0o755,
                ),
            ],
            &[(
                "Game.app/Contents/Frameworks/libz.1.dylib",
                "libz.1.3.2.dylib",
            )],
        );
        let outer = temporary.path().join("Game-v2.0.0-macOS.zip");
        write_test_zip(
            &outer,
            &[("Game.zip", &fs::read(&inner).unwrap(), 0o644)],
            &[],
        );
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        extract_asset(
            &outer,
            &root,
            "Game-v2.0.0-macOS.zip",
            fs::metadata(&outer).unwrap().len(),
            true,
            &|| Ok(()),
        )
        .unwrap();
        assert!(!root.join("Game.zip").exists());
        assert!(!root.join(INNER_ARCHIVE_STAGE).exists());
        let executable =
            resolve_executable_hints(&root, Platform::MacosAarch64, &["Game".into()], "test")
                .unwrap();
        assert_eq!(executable, root.join("Game.app/Contents/MacOS/Game"));
        let alias = root.join("Game.app/Contents/Frameworks/libz.1.dylib");
        assert!(fs::symlink_metadata(&alias).unwrap().file_type().is_file());
        assert_eq!(fs::read(alias).unwrap(), b"zlib");
    }

    #[cfg(unix)]
    #[test]
    fn an_unmarked_zip_program_is_granted_after_extraction_inside_the_declared_runtime() {
        let temporary = tempfile::tempdir().unwrap();
        let mut elf = vec![0_u8; 64];
        elf[..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        elf[4] = 2;
        elf[5] = 1;
        elf[16] = 3;
        elf[18] = 62;
        let package = temporary.path().join("Game-linux-x86_64.zip");
        write_test_zip(
            &package,
            &[
                ("pkg-1/Game", &elf, 0o644),
                ("pkg-1/data.bin", b"data", 0o644),
                ("outside/Game", b"not a binary", 0o644),
            ],
            &[],
        );
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        extract_asset(
            &package,
            &root,
            "Game-linux-x86_64.zip",
            fs::metadata(&package).unwrap().len(),
            false,
            &|| Ok(()),
        )
        .unwrap();
        let mut qualification = InstallQualification::test("Game");
        qualification.platform = Platform::LinuxX86_64;
        qualification.runtime_subdirectory = Some("pkg-1".into());
        // Core honors only the publisher's own bit, so nothing resolves before the grant.
        assert!(resolve_declared_executable(&root, &qualification).is_err());
        grant_declared_executable(&root, &qualification).unwrap();
        assert_eq!(
            resolve_declared_executable(&root, &qualification).unwrap(),
            root.join("pkg-1/Game")
        );
        // Only the declared program changes; the same-named file outside the runtime and
        // ordinary data keep their extracted modes.
        assert!(!crate::permissions::executable_intent(&root.join("outside/Game")).unwrap());
        assert!(!crate::permissions::executable_intent(&root.join("pkg-1/data.bin")).unwrap());
        // A package whose declared program is not a platform binary is refused.
        qualification.runtime_subdirectory = Some("outside".into());
        assert!(grant_declared_executable(&root, &qualification).is_err());
        assert!(!crate::permissions::executable_intent(&root.join("outside/Game")).unwrap());
        // Windows grants nothing and a missing runtime directory is refused.
        qualification.runtime_subdirectory = Some("absent".into());
        assert!(grant_declared_executable(&root, &qualification).is_err());
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn perfect_dark_mac_tar_xz_grants_only_the_declared_architecture_player() {
        let catalog = crate::Catalog::embedded().unwrap();
        for (platform, player, other, cpu) in [
            (
                Platform::MacosX86_64,
                "pd.x86_64",
                "pd.pal.x86_64",
                0x0100_0007_u32,
            ),
            (
                Platform::MacosAarch64,
                "pd.arm64",
                "pd.pal.arm64",
                0x0100_000c_u32,
            ),
        ] {
            let temporary = tempfile::tempdir().unwrap();
            let qualification =
                InstallQualification::from_catalog(&catalog, "perfect-dark", platform).unwrap();
            assert!(qualification.requires_tar_xz);
            assert!(qualification.retained_contract.is_some());
            let mut binary = [0_u8; 32];
            binary[..4].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
            binary[4..8].copy_from_slice(&cpu.to_le_bytes());
            binary[12..16].copy_from_slice(&2_u32.to_le_bytes());
            let mut tar = tar::Builder::new(Vec::new());
            for name in [player, other] {
                let mut header = tar::Header::new_ustar();
                header.set_mode(0o644);
                header.set_size(binary.len() as u64);
                tar.append_data(&mut header, format!("publisher/{name}"), &binary[..])
                    .unwrap();
            }
            let payload = crate::archive::encode_xz_fixture(&tar.into_inner().unwrap());
            let package = temporary.path().join("publisher.tar.xz");
            fs::write(&package, &payload).unwrap();
            let root = temporary.path().join("payload");
            fs::create_dir(&root).unwrap();
            extract_tar_xz_with_checkpoint(&package, &root, payload.len() as u64, true, &|| Ok(()))
                .unwrap();
            let program = root.join("publisher").join(player);
            assert!(resolve_declared_executable(&root, &qualification).is_err());
            let mut wrong_architecture = qualification.clone();
            wrong_architecture.platform = if platform == Platform::MacosX86_64 {
                Platform::MacosAarch64
            } else {
                Platform::MacosX86_64
            };
            assert!(grant_declared_executable(&root, &wrong_architecture).is_err());
            assert!(!crate::permissions::executable_intent(&program).unwrap());
            grant_declared_executable(&root, &qualification).unwrap();
            assert_eq!(
                resolve_declared_executable(&root, &qualification).unwrap(),
                program
            );
            assert!(
                !crate::permissions::executable_intent(&root.join("publisher").join(other))
                    .unwrap()
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_unmarked_binary_resolves_only_after_the_verified_grant() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let mut elf = vec![0_u8; 64];
        elf[..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        elf[4] = 2;
        elf[5] = 1;
        elf[16] = 2;
        elf[18] = 62;
        fs::create_dir_all(root.join("pkg")).unwrap();
        fs::write(root.join("pkg/Game"), &elf).unwrap();
        fs::write(root.join("pkg/Other"), b"#!/bin/sh\n").unwrap();
        let hint = ["Game".to_string()];
        assert!(resolve_executable_hints(root, Platform::LinuxX86_64, &hint, "t").is_err());
        let found =
            locate_executable_hints(root, Platform::LinuxX86_64, &hint, "t", false).unwrap();
        crate::permissions::grant_verified_executable(&found, Platform::LinuxX86_64, "t").unwrap();
        assert_eq!(
            resolve_executable_hints(root, Platform::LinuxX86_64, &hint, "t").unwrap(),
            root.join("pkg/Game")
        );
        let other = ["Other".to_string()];
        let found =
            locate_executable_hints(root, Platform::LinuxX86_64, &other, "t", false).unwrap();
        assert!(
            crate::permissions::grant_verified_executable(&found, Platform::LinuxX86_64, "t")
                .is_err()
        );
        assert!(resolve_executable_hints(root, Platform::LinuxX86_64, &other, "t").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn nested_linux_tar_gz_package_extracts_to_one_resolvable_executable() {
        use std::io::Write as _;

        let temporary = tempfile::tempdir().unwrap();
        let inner = temporary.path().join("Game.tar.gz");
        {
            let encoder = flate2::write::GzEncoder::new(
                File::create(&inner).unwrap(),
                flate2::Compression::default(),
            );
            let mut builder = tar::Builder::new(encoder);
            for (name, bytes, mode) in [
                ("Game", &b"main"[..], 0o755),
                ("assets/readme.txt", &b"readme"[..], 0o644),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_entry_type(tar::EntryType::Regular);
                header.set_size(bytes.len() as u64);
                header.set_mode(mode);
                header.set_cksum();
                builder.append_data(&mut header, name, bytes).unwrap();
            }
            builder
                .into_inner()
                .unwrap()
                .finish()
                .unwrap()
                .flush()
                .unwrap();
        }
        let outer = temporary.path().join("Game-v2.0.0-Linux-X64.zip");
        write_test_zip(
            &outer,
            &[("Game.tar.gz", &fs::read(&inner).unwrap(), 0o644)],
            &[],
        );
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        extract_asset(
            &outer,
            &root,
            "Game-v2.0.0-Linux-X64.zip",
            fs::metadata(&outer).unwrap().len(),
            true,
            &|| Ok(()),
        )
        .unwrap();
        assert!(!root.join("Game.tar.gz").exists());
        assert!(!root.join(INNER_ARCHIVE_STAGE).exists());
        assert_eq!(
            resolve_executable_hints(&root, Platform::LinuxX86_64, &["Game".into()], "test")
                .unwrap(),
            root.join("Game")
        );
        assert_eq!(fs::read(root.join("assets/readme.txt")).unwrap(), b"readme");

        // Without the macOS/Linux route gate the package stays exactly as extracted.
        let kept = temporary.path().join("kept");
        fs::create_dir_all(&kept).unwrap();
        extract_asset(
            &outer,
            &kept,
            "Game-v2.0.0-Linux-X64.zip",
            fs::metadata(&outer).unwrap().len(),
            false,
            &|| Ok(()),
        )
        .unwrap();
        assert!(kept.join("Game.tar.gz").is_file());
        assert!(!kept.join("Game").exists());
    }

    #[test]
    fn only_a_lone_inner_zip_is_unwrapped_and_inner_limits_still_apply() {
        let temporary = tempfile::tempdir().unwrap();
        let inner = temporary.path().join("Data.zip");
        write_test_zip(&inner, &[("data.bin", b"data", 0o644)], &[]);
        let inner_bytes = fs::read(&inner).unwrap();

        // A package that also ships anything else keeps its ZIP exactly as extracted.
        let mixed = temporary.path().join("mixed.zip");
        write_test_zip(
            &mixed,
            &[
                ("Data.zip", &inner_bytes, 0o644),
                ("readme.txt", b"readme", 0o644),
            ],
            &[],
        );
        let mixed_root = temporary.path().join("mixed");
        fs::create_dir_all(&mixed_root).unwrap();
        extract_asset(
            &mixed,
            &mixed_root,
            "mixed.zip",
            fs::metadata(&mixed).unwrap().len(),
            true,
            &|| Ok(()),
        )
        .unwrap();
        assert_eq!(fs::read(mixed_root.join("Data.zip")).unwrap(), inner_bytes);
        assert!(!mixed_root.join("data.bin").exists());

        // Outside macOS routes with a declared executable the lone ZIP is left as extracted.
        let lone_root = temporary.path().join("lone");
        fs::create_dir_all(&lone_root).unwrap();
        let lone = temporary.path().join("lone.zip");
        write_test_zip(&lone, &[("Data.zip", &inner_bytes, 0o644)], &[]);
        extract_asset(
            &lone,
            &lone_root,
            "lone.zip",
            fs::metadata(&lone).unwrap().len(),
            false,
            &|| Ok(()),
        )
        .unwrap();
        assert_eq!(fs::read(lone_root.join("Data.zip")).unwrap(), inner_bytes);
        assert!(!lone_root.join("data.bin").exists());

        // Only one level is unwrapped.
        let doubled = temporary.path().join("doubled.zip");
        let middle = temporary.path().join("Middle.zip");
        write_test_zip(&middle, &[("Data.zip", &inner_bytes, 0o644)], &[]);
        write_test_zip(
            &doubled,
            &[("Middle.zip", &fs::read(&middle).unwrap(), 0o644)],
            &[],
        );
        let doubled_root = temporary.path().join("doubled");
        fs::create_dir_all(&doubled_root).unwrap();
        extract_asset(
            &doubled,
            &doubled_root,
            "doubled.zip",
            fs::metadata(&doubled).unwrap().len(),
            true,
            &|| Ok(()),
        )
        .unwrap();
        assert_eq!(
            fs::read(doubled_root.join("Data.zip")).unwrap(),
            inner_bytes
        );

        // An unsafe inner archive refuses and leaves no partial inner extraction.
        let unsafe_inner = temporary.path().join("Unsafe.zip");
        write_test_zip(&unsafe_inner, &[("../escape.bin", b"x", 0o644)], &[]);
        let unsafe_outer = temporary.path().join("unsafe.zip");
        write_test_zip(
            &unsafe_outer,
            &[("Unsafe.zip", &fs::read(&unsafe_inner).unwrap(), 0o644)],
            &[],
        );
        let unsafe_root = temporary.path().join("unsafe");
        fs::create_dir_all(&unsafe_root).unwrap();
        assert!(
            extract_asset(
                &unsafe_outer,
                &unsafe_root,
                "unsafe.zip",
                fs::metadata(&unsafe_outer).unwrap().len(),
                true,
                &|| Ok(()),
            )
            .is_err()
        );
        assert!(!temporary.path().join("escape.bin").exists());
    }

    #[tokio::test]
    async fn uppercase_racewave_without_policy_refuses_before_contact_or_staging() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let output = library.versions_dir().join("sample");
        let installer = Installer::with_network_bounds(
            library.clone(),
            Duration::from_millis(200),
            Duration::from_millis(200),
        )
        .unwrap();
        let request = InstallRequest {
            port_id: "sample".into(),
            output_root: output.clone(),
            activate: false,
            managed: None,
            qualification: InstallQualification::test("game.exe"),
            release: ResolvedRelease {
                version: "v1.0.0".into(),
                channel: crate::ReleaseChannel::Stable,
                published_at: None,
                asset: crate::ReleaseAsset {
                    name: "RaceWave46-Windows-x64-v1.0.0.zip".into(),
                    size: 35_768_574,
                    sha256: "f77f3cc10f2dc3db56992480b6906b48bfa1fd1ef614818d039ae86293135028"
                        .to_uppercase(),
                    url: format!("http://{}/runtime.zip", server.local_addr().unwrap()),
                },
                uploader_continuity: None,
            },
        };
        let failure = installer
            .install(
                request,
                &OperationCoordinator::new("uppercase-credential-fence", None),
                |_| {},
            )
            .await
            .unwrap_err();
        assert!(
            failure.message.contains("actual reviewed RaceWave46"),
            "{failure}"
        );
        assert_eq!(
            server.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert!(!output.exists());
        assert!(library.all_installs().unwrap().is_empty());
        assert_eq!(fs::read_dir(library.staging_dir()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn uppercase_regaiden_without_acceptance_refuses_before_contact_or_staging() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let output = library.versions_dir().join("sample");
        let request = InstallRequest {
            port_id: "sample".into(),
            output_root: output.clone(),
            activate: false,
            managed: None,
            qualification: InstallQualification::test("game.exe"),
            release: ResolvedRelease {
                version: "v0.4.1".into(),
                channel: crate::ReleaseChannel::Stable,
                published_at: None,
                asset: crate::ReleaseAsset {
                    name: "Resident_Evil_Gaiden_Recomp_v0.4.1_Windows.zip".into(),
                    size: 33_085_815,
                    sha256: crate::managed_shared_preferences::SHA.to_uppercase(),
                    url: format!("http://{}/runtime.zip", server.local_addr().unwrap()),
                },
                uploader_continuity: None,
            },
        };
        let installer = Installer::with_network_bounds(
            library.clone(),
            Duration::from_millis(200),
            Duration::from_millis(200),
        )
        .unwrap();
        let failure = installer
            .install(
                request,
                &OperationCoordinator::new("uppercase-shared-fence", None),
                |_| {},
            )
            .await
            .unwrap_err();
        assert!(failure.message.contains("reviewed ReGaiden"), "{failure}");
        assert_eq!(
            server.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert!(!output.exists());
        assert!(library.all_installs().unwrap().is_empty());
        assert_eq!(fs::read_dir(library.staging_dir()).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn regaiden_retained_graphics_exports_survive_backup_and_rollback() {
        let started = std::time::Instant::now();
        let phase = |name| eprintln!("ReGaiden capture fixture {name} at {:?}", started.elapsed());
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let catalog = crate::Catalog::embedded().unwrap();
        let id = "resident-evil-gaiden-recomp";
        let port = catalog.port(id).unwrap();
        let register = |version: &str, sequence, sha256: &str, size| {
            let root = library.versions_dir().join(id).join(sha256);
            fs::create_dir_all(&root).unwrap();
            fs::write(
                root.join("Resident_Evil_Gaiden__USA_.exe"),
                b"synthetic fixture, never executed",
            )
            .unwrap();
            let review = crate::managed_shared_preferences::review(port, &root)
                .unwrap()
                .unwrap();
            let qualification =
                InstallQualification::from_catalog(&catalog, id, Platform::WindowsX86_64)
                    .unwrap()
                    .with_shared_preferences(
                        Some(crate::managed_shared_preferences::Acceptance::after_review(
                            &review,
                        )),
                        &root,
                    )
                    .unwrap();
            let artifact = ArtifactIdentity {
                asset_name: format!("Resident_Evil_Gaiden_Recomp_{version}_Windows.zip"),
                size,
                sha256: sha256.into(),
            };
            let (manifest_sha256, selected_executable, runtime) =
                write_manifest(version, id, version, &artifact, &qualification, &root).unwrap();
            let install = InstallRecord {
                id: version.into(),
                port_id: id.into(),
                version: version.into(),
                path: root,
                channel: crate::ReleaseChannel::Stable,
                installed_at: sequence,
                verified: true,
                staged: false,
                artifact,
                manifest_sha256,
                selected_executable,
                runtime,
            };
            library.register_install(&install, true).unwrap();
            install
        };
        let older = register(
            "v0.4.1",
            1,
            crate::managed_shared_preferences::SHA,
            33_085_815,
        );
        let active = register(
            "v0.4.2",
            2,
            "3fcc5e9ae90a5cf4d77da6dab5256f452e29ab6000618474e052400af912d9d7",
            34_467_548,
        );
        phase("retained versions registered");
        let relative = "asset_dump/capture_0001/framebuffer.png";
        let capture = active.path.join(relative);
        fs::create_dir_all(capture.parent().unwrap()).unwrap();
        fs::write(&capture, b"synthetic capture").unwrap();
        fs::write(active.path.join(".portcove-launched"), b"1").unwrap();
        let manifest_path = active.path.join(".portcove-manifest.json");
        let original_manifest = fs::read(&manifest_path).unwrap();
        let service = crate::PortcoveService::new(library.clone()).unwrap();

        // A retained installation can already have exports and no canonical copy.
        service.restore_user_data_to(port, &active.path).unwrap();
        assert_eq!(fs::read(&capture).unwrap(), b"synthetic capture");
        assert!(service.verify(id).unwrap().valid);
        let unexpected = capture.with_file_name("unexpected.dll");
        fs::write(&unexpected, b"not a capture").unwrap();
        assert!(!service.verify(id).unwrap().valid);
        fs::remove_file(&unexpected).unwrap();
        phase("retained capture and executable refusal verified");

        let backup = service.create_backup(id).unwrap();
        phase("backup created");
        let canonical = library.user_dir(id).join(relative);
        assert_eq!(fs::read(&canonical).unwrap(), b"synthetic capture");
        assert_eq!(
            fs::read(backup.path.join("data").join(relative)).unwrap(),
            b"synthetic capture"
        );
        let inactive_only = older.path.join("asset_dump/capture_0003/framebuffer.png");
        fs::create_dir_all(inactive_only.parent().unwrap()).unwrap();
        fs::write(&inactive_only, b"inactive capture").unwrap();
        let after_backup = active.path.join("asset_dump/capture_0002/framebuffer.png");
        fs::create_dir_all(after_backup.parent().unwrap()).unwrap();
        fs::write(&after_backup, b"new active capture").unwrap();
        let action = crate::BackupAction::Restore;
        let preview = service
            .preview_backup_action(id, &backup.id, action)
            .unwrap();
        let consent = service
            .authorize_backup_action(id, &backup.id, action, &preview.preview_sha256)
            .unwrap();
        phase("restore authorized");
        let restore = service
            .restore_backup(id, &backup.id, &consent.token)
            .unwrap();
        phase("restore completed");
        assert!(restore.safety_backup.is_some());
        assert!(
            !library
                .user_dir(id)
                .join("asset_dump/capture_0002/framebuffer.png")
                .exists()
        );
        assert_eq!(fs::read(&after_backup).unwrap(), b"new active capture");
        assert_eq!(fs::read(&inactive_only).unwrap(), b"inactive capture");

        assert_eq!(service.rollback(id).unwrap().id, older.id);
        phase("rollback completed");
        assert_eq!(
            fs::read(older.path.join(relative)).unwrap(),
            b"synthetic capture"
        );
        assert_eq!(fs::read(&manifest_path).unwrap(), original_manifest);

        fs::write(older.path.join(relative), b"different capture").unwrap();
        assert!(service.collect_user_data(id).is_err());
        assert_eq!(fs::read(&canonical).unwrap(), b"synthetic capture");
        assert_eq!(
            fs::read(older.path.join(relative)).unwrap(),
            b"different capture"
        );
    }

    #[cfg(windows)]
    #[test]
    fn retained_shared_scope_distinguishes_inspection_failure_from_account_change() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let catalog = crate::Catalog::embedded().unwrap();
        let id = "resident-evil-gaiden-recomp";
        let port = catalog.port(id).unwrap();
        let root = library
            .versions_dir()
            .join(id)
            .join(crate::managed_shared_preferences::SHA);
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("Resident_Evil_Gaiden__USA_.exe"),
            b"synthetic manifest fixture, never executed",
        )
        .unwrap();
        let scope = crate::managed_shared_preferences::review(port, &root)
            .unwrap()
            .unwrap();
        let mut qualification =
            InstallQualification::from_catalog(&catalog, id, Platform::WindowsX86_64)
                .unwrap()
                .with_shared_preferences(
                    Some(crate::managed_shared_preferences::Acceptance::after_review(
                        &scope,
                    )),
                    &root,
                )
                .unwrap();
        let artifact = ArtifactIdentity {
            asset_name: "Resident_Evil_Gaiden_Recomp_v0.4.1_Windows.zip".into(),
            size: 33_085_815,
            sha256: crate::managed_shared_preferences::SHA.into(),
        };
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            "shared-fixture",
            id,
            "v0.4.1",
            &artifact,
            &qualification,
            &root,
        )
        .unwrap();
        let mut install = InstallRecord {
            id: "shared-fixture".into(),
            port_id: id.into(),
            version: "v0.4.1".into(),
            path: root.clone(),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact: artifact.clone(),
            manifest_sha256,
            selected_executable,
            runtime,
        };
        library.register_install(&install, true).unwrap();
        let service = crate::PortcoveService::new(library.clone()).unwrap();
        assert!(
            verified_manifest(&install)
                .unwrap()
                .shared_preferences
                .is_some()
        );
        assert_eq!(verified_manifest(&install).unwrap().schema_version, 7);
        assert!(crate::install::portable_install_contract(&install, &catalog).is_err());
        assert!(
            !service
                .status(id)
                .unwrap()
                .readiness
                .unwrap()
                .blockers
                .contains(&crate::LaunchBlocker::SharedPreferencesReviewRequired)
        );
        fs::create_dir(root.join("runtime_prefs.ini")).unwrap();
        let blockers = service.status(id).unwrap().readiness.unwrap().blockers;
        assert!(blockers.contains(&crate::LaunchBlocker::SharedPreferencesUnavailable));
        assert!(!blockers.contains(&crate::LaunchBlocker::SharedPreferencesReviewRequired));
        fs::remove_dir(root.join("runtime_prefs.ini")).unwrap();
        // Model a retained manifest from another account without changing host
        // identity, global preferences or production authorization machinery.
        let mut changed = scope;
        changed.binding.account_sid_sha256 = "0".repeat(64);
        qualification.shared_preferences = Some(
            crate::managed_shared_preferences::Acceptance::after_review(&changed),
        );
        let (digest, _, _) = write_manifest(
            "shared-fixture",
            id,
            "v0.4.1",
            &artifact,
            &qualification,
            &root,
        )
        .unwrap();
        install.manifest_sha256 = digest;
        library.register_install(&install, true).unwrap();
        let blockers = service.status(id).unwrap().readiness.unwrap().blockers;
        assert!(blockers.contains(&crate::LaunchBlocker::SharedPreferencesReviewRequired));
        assert!(!blockers.contains(&crate::LaunchBlocker::SharedPreferencesUnavailable));
        assert!(
            service
                .require_installed_shared_preferences(&install)
                .is_err()
        );
        assert!(root.is_dir());
        // Synthetic launch marker exercises the real keep-data removal path;
        // no game, account identity or global preferences are changed here.
        fs::create_dir_all(root.join("saves")).unwrap();
        fs::write(
            root.join("saves/recovery-probe.bin"),
            b"local recovery data",
        )
        .unwrap();
        fs::write(root.join(".portcove-launched"), b"synthetic test marker").unwrap();
        let preview = service.preview_removal(id).unwrap();
        assert!(preview.persistent_data_will_be_preserved);
        let authorization = service
            .authorize_removal(id, &preview.preview_sha256)
            .unwrap();
        service.remove(id, &authorization.token).unwrap();
        assert!(!root.exists());
        assert_eq!(
            fs::read(library.user_dir(id).join("saves/recovery-probe.bin")).unwrap(),
            b"local recovery data"
        );
        assert!(library.all_installs().unwrap().is_empty());
    }

    #[tokio::test]
    async fn managed_worker_completion_storage_error_keeps_both_proofs_false() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let operation = OperationCoordinator::new("owned-managed-worker", None);
        let staging = library.staging_dir().join(operation.operation_id());
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("owned-input"), b"retained bytes").unwrap();
        let mut record = LifecycleOperation::new(
            operation.operation_id(),
            LifecycleOperationKind::Install,
            "sample",
        );
        record.paths.staging = Some(staging.clone());
        let store = OperationStore::new(library.clone());
        store.put(&mut record).unwrap();
        crate::database::connect(library.root()).unwrap().execute_batch(
            "CREATE TRIGGER owned_completion_failure BEFORE UPDATE ON lifecycle_operations WHEN NEW.preparation_process_quiesced=1 BEGIN SELECT RAISE(ABORT, 'owned completion persistence failure'); END;"
        ).unwrap();
        let mut lifecycle = InstallLifecycle {
            destination: staging.join("unused"),
            operation_root: staging.clone(),
            store: store.clone(),
            record: crate::operation::publication::PublicationJournal::begin(record).unwrap(),
        };
        let error = run_managed_install_worker(&mut lifecycle, &operation, |_| (Ok(()), true))
            .await
            .unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::State);
        assert!(
            error
                .message
                .contains("owned completion persistence failure")
        );
        assert_eq!(lifecycle.record.preparation_process_quiesced, Some(false));
        assert_eq!(
            store
                .get(operation.operation_id())
                .unwrap()
                .unwrap()
                .preparation_process_quiesced,
            Some(false)
        );
        assert!(crate::cancellation::discard_private_install(&library, &lifecycle.record).is_err());
        assert!(staging.join("owned-input").is_file());
        assert!(store.get(operation.operation_id()).unwrap().is_some());
    }

    #[tokio::test]
    async fn managed_worker_failure_and_panic_retain_tree_and_journal() {
        for panic in [false, true] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let operation = OperationCoordinator::new("owned-managed-worker", None);
            let mut record = LifecycleOperation::new(
                operation.operation_id(),
                LifecycleOperationKind::Install,
                "sample",
            );
            let staging = library.staging_dir().join(operation.operation_id());
            fs::create_dir_all(&staging).unwrap();
            record.paths.staging = Some(staging.clone());
            let store = OperationStore::new(library.clone());
            store.put(&mut record).unwrap();
            let mut lifecycle = InstallLifecycle {
                destination: staging.join("unused"),
                operation_root: staging.clone(),
                store: store.clone(),
                record: crate::operation::publication::PublicationJournal::begin(record).unwrap(),
            };
            let worker_store = store.clone();
            let worker_staging = staging.clone();
            let result =
                run_managed_install_worker(&mut lifecycle, &operation, move |checkpoint| {
                    assert_eq!(
                        worker_store
                            .get(checkpoint.operation_id())
                            .unwrap()
                            .unwrap()
                            .preparation_process_quiesced,
                        Some(false)
                    );
                    fs::write(
                        worker_staging.join("owned-worker-input"),
                        b"retained private bytes",
                    )
                    .unwrap();
                    if panic {
                        panic!("owned managed worker panic");
                    }
                    (
                        Err(PortcoveError::install("owned managed worker failed")),
                        false,
                    )
                })
                .await;
            assert_eq!(result.unwrap_err().code, crate::ErrorCode::Install);
            assert_eq!(lifecycle.record.preparation_process_quiesced, Some(false));
            assert_eq!(
                store
                    .get(operation.operation_id())
                    .unwrap()
                    .unwrap()
                    .preparation_process_quiesced,
                Some(false)
            );
            let hold = crate::cancellation::discard_private_install(&library, &lifecycle.record)
                .unwrap_err();
            assert_eq!(
                hold.details.get("cleanup_hold").map(String::as_str),
                Some("unproven_process_quiescence")
            );
            assert_eq!(
                fs::read(staging.join("owned-worker-input")).unwrap(),
                b"retained private bytes"
            );
            assert!(store.get(operation.operation_id()).unwrap().is_some());
        }
    }

    #[tokio::test]
    async fn managed_worker_is_joined_before_cancellation_cleanup_and_syncs_proof() {
        for quiesced in [false, true] {
            let temporary = tempfile::tempdir().unwrap();
            let library = Library::open(temporary.path().join("library")).unwrap();
            let service = crate::PortcoveService::new(library.clone()).unwrap();
            let (activity, operation) = service
                .begin_cancellable_activity(
                    crate::ActivityOperation::Install,
                    crate::ActivityTargetKind::Port,
                    Some("sample"),
                )
                .unwrap();
            let staging = library.staging_dir().join(&activity.id);
            fs::create_dir_all(&staging).unwrap();
            fs::write(staging.join("owned-input"), b"keep while worker lives").unwrap();
            let mut record =
                LifecycleOperation::new(&activity.id, LifecycleOperationKind::Install, "sample");
            record.paths.staging = Some(staging.clone());
            let store = OperationStore::new(library.clone());
            store.put(&mut record).unwrap();
            let mut lifecycle = InstallLifecycle {
                destination: staging.join("unused"),
                operation_root: staging.clone(),
                store: store.clone(),
                record: crate::operation::publication::PublicationJournal::begin(record).unwrap(),
            };
            let latch = Arc::new((Mutex::new((false, false)), std::sync::Condvar::new()));
            let worker_latch = latch.clone();
            let id = activity.id.clone();
            let pending = tokio::spawn(async move {
                let result =
                    run_managed_install_worker(&mut lifecycle, &operation, move |checkpoint| {
                        let (lock, condition) = &*worker_latch;
                        let mut state = lock.lock().unwrap();
                        state.0 = true;
                        condition.notify_all();
                        while !state.1 {
                            state = condition.wait(state).unwrap();
                        }
                        (checkpoint.checkpoint(), quiesced)
                    })
                    .await;
                (lifecycle, result)
            });
            tokio::time::timeout(Duration::from_secs(5), async {
                while !latch.0.lock().unwrap().0 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            service.request_cancellation(&id).unwrap();
            let finished_early = pending.is_finished();
            let durable_before_join = store
                .get(&id)
                .unwrap()
                .unwrap()
                .preparation_process_quiesced;
            let staging_before_join = staging.is_dir();
            {
                let (lock, condition) = &*latch;
                lock.lock().unwrap().1 = true;
                condition.notify_all();
            }
            let (lifecycle, result) = pending.await.unwrap();
            assert!(!finished_early);
            assert_eq!(durable_before_join, Some(false));
            assert!(staging_before_join);
            assert_eq!(result.unwrap_err().code, crate::ErrorCode::Cancelled);
            assert_eq!(
                lifecycle.record.preparation_process_quiesced,
                Some(quiesced)
            );
            assert_eq!(
                store
                    .get(&id)
                    .unwrap()
                    .unwrap()
                    .preparation_process_quiesced,
                Some(quiesced)
            );
            let cleanup = crate::cancellation::discard_private_install(&library, &lifecycle.record);
            assert_eq!(cleanup.is_ok(), quiesced);
            assert_eq!(staging.exists(), !quiesced);
            assert_eq!(store.get(&id).unwrap().is_some(), !quiesced);
        }
    }

    #[test]
    fn retired_cartridge_creation_is_refused_at_install_admission() {
        let catalog = crate::cartridge_build::tests::fixture_catalog();
        let qualification = InstallQualification::from_catalog(
            &catalog,
            "yoshis-cookie-recomp",
            Platform::WindowsX86_64,
        )
        .unwrap();
        assert_eq!(
            qualification.require_runtime_creation().unwrap_err().code,
            crate::ErrorCode::Unsupported
        );
        assert!(qualification.with_cartridge_build_source(None).is_err());
        InstallQualification::test("game.exe")
            .require_runtime_creation()
            .unwrap();
    }

    #[test]
    fn cartridge_retained_manifest_preserves_only_declared_data_and_refuses_debug_listener() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        for name in [
            "YoshisCookieRecomp.exe",
            "SDL2.dll",
            "libc++.dll",
            "libunwind.dll",
            "game.nes",
            crate::cartridge_build::RECEIPT,
        ] {
            fs::write(root.join(name), format!("inert fixture {name}")).unwrap();
        }
        let catalog = crate::cartridge_build::tests::fixture_catalog();
        let qualification = InstallQualification::from_catalog(
            &catalog,
            "yoshis-cookie-recomp",
            Platform::WindowsX86_64,
        )
        .unwrap();
        let (installer, install) = create_test_install(&root, &qualification);
        fs::create_dir(root.join("saves")).unwrap();
        for name in [
            "config.ini",
            "config.ini.tmp",
            "cyc_shot_0000.png",
            "saves/game.cycstate",
            "saves/game.cycstate.tmp",
        ] {
            fs::write(root.join(name), b"private user data fixture").unwrap();
        }
        installer.verify_critical(&install, &qualification).unwrap();
        // `debug.ini` opens a developer listener and stays on the reviewed
        // loader-read list; an ordinary `rom.cfg` no longer holds launch
        // (PCV-REAUD-003 narrowed for #5359).
        fs::write(root.join("debug.ini"), b"undeclared control").unwrap();
        let error = installer
            .verify_critical(&install, &qualification)
            .unwrap_err();
        assert!(error.details["failures"].contains("debug.ini"));
        fs::remove_file(root.join("debug.ini")).unwrap();
        fs::write(root.join("rom.cfg"), b"undeclared control").unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
        fs::remove_file(root.join("rom.cfg")).unwrap();
        for name in [
            "game.nes",
            crate::cartridge_build::RECEIPT,
            "libc++.dll",
            "YoshisCookieRecomp.exe",
        ] {
            let prior = fs::read(root.join(name)).unwrap();
            fs::write(root.join(name), b"tampered protected fixture").unwrap();
            assert!(
                installer.verify_critical(&install, &qualification).is_err(),
                "{name}"
            );
            fs::write(root.join(name), prior).unwrap();
        }
        let retained = installer.retained_catalog(&install).unwrap().unwrap();
        assert_eq!(
            retained
                .port(&install.port_id)
                .unwrap()
                .release
                .managed_build,
            catalog
                .port(&install.port_id)
                .unwrap()
                .release
                .managed_build
        );
        installer.verify_critical(&install, &qualification).unwrap();
    }

    fn create_test_install(
        root: &Path,
        qualification: &InstallQualification,
    ) -> (Installer, InstallRecord) {
        let artifact = ArtifactIdentity {
            asset_name: "fixture.zip".into(),
            sha256: "a".repeat(64),
            size: 32,
        };
        create_test_install_with_artifact(root, qualification, "v1", artifact)
    }

    fn create_test_install_with_artifact(
        root: &Path,
        qualification: &InstallQualification,
        version: &str,
        artifact: ArtifactIdentity,
    ) -> (Installer, InstallRecord) {
        let library = Library::open(root.parent().unwrap().join("library")).unwrap();
        let installer = Installer::new(library).unwrap();
        let port_id = qualification.retained_contract.as_ref().unwrap().port_id();
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            "test-install",
            port_id,
            version,
            &artifact,
            qualification,
            root,
        )
        .unwrap();
        (
            installer,
            InstallRecord {
                id: "test-install".into(),
                port_id: port_id.into(),
                version: version.into(),
                path: root.to_path_buf(),
                channel: crate::ReleaseChannel::Stable,
                installed_at: 1,
                verified: true,
                staged: false,
                artifact,
                runtime,
                manifest_sha256,
                selected_executable,
            },
        )
    }

    #[test]
    fn long_diablo_source_can_be_verified_for_replacement_or_relocation() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("x".repeat(105)).join("y".repeat(85));
        fs::create_dir_all(&root).unwrap();
        let player = root.join("game.exe");
        fs::write(&player, b"inert executable").unwrap();
        let mut qualification =
            InstallQualification::test_for_port("alexbeav-diablo-recomp", "game.exe");
        qualification.platform = Platform::WindowsX86_64;
        let artifact = ArtifactIdentity {
            asset_name: "fixture.zip".into(),
            sha256: "ea3aa940848e0f5c450d54ab11fea5961ac82f2afbc3c5e5de873e91b7fe063d".into(),
            size: 32,
        };
        let (installer, install) =
            create_test_install_with_artifact(&root, &qualification, "v0.1.6", artifact);
        assert!(check_retained_launch_destination(&install, &root).is_err());
        check_retained_launch_destination(&install, &temporary.path().join("short")).unwrap();
        installer
            .verify_critical_for_replacement(&install, &qualification)
            .unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
        fs::write(&player, b"changed executable").unwrap();
        assert!(
            installer
                .verify_critical_for_replacement(&install, &qualification)
                .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn packaged_linux_library_binding_requires_a_clean_immutable_directory() {
        use std::os::unix::fs::PermissionsExt as _;

        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        let directory = root.join(LINUX_PACKAGED_LIBRARY_DIRECTORY);
        fs::create_dir_all(&directory).unwrap();
        let executable = root.join("devilutionx");
        fs::write(&executable, b"inert fixture player").unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let catalog = crate::Catalog::embedded().unwrap();
        let port = catalog.port("diablo-devilutionx").unwrap();
        let library = port.linux_packaged_library.as_deref().unwrap();
        let sibling = directory.join(library);
        fs::write(&sibling, b"reviewed library").unwrap();
        let qualification =
            InstallQualification::from_catalog(&catalog, &port.id, Platform::LinuxX86_64).unwrap();
        let (installer, install) = create_test_install(&root, &qualification);
        let spec = crate::LaunchSpec {
            executable,
            working_directory: root.clone(),
            install_root: root,
            arguments: port.launch_arguments.clone(),
            environment: [("LD_LIBRARY_PATH".into(), "caller-path".into())].into(),
            fixed_arguments_only: false,
            launch_kind: crate::LaunchKind::Native,
        };
        let mut ready = spec.clone();
        installer
            .bind_linux_packaged_library(&install, library, &mut ready, &|| Ok(()))
            .unwrap();
        assert_eq!(
            ready.environment["LD_LIBRARY_PATH"],
            directory.to_str().unwrap()
        );
        assert!(ready.fixed_arguments_only);
        assert_eq!(ready.arguments, spec.arguments);

        let unexpected = directory.join("unrecorded-library");
        fs::write(&unexpected, b"unexpected").unwrap();
        assert!(
            installer
                .bind_linux_packaged_library(&install, library, &mut spec.clone(), &|| Ok(()))
                .is_err()
        );
        fs::remove_file(unexpected).unwrap();

        fs::write(&sibling, b"modified library").unwrap();
        let mut refused = spec.clone();
        assert!(
            installer
                .bind_linux_packaged_library(&install, library, &mut refused, &|| Ok(()))
                .is_err()
        );
        assert_eq!(refused.environment, spec.environment);
    }

    fn nested_executable_integrity_fixture() -> (
        tempfile::TempDir,
        Installer,
        InstallRecord,
        InstallQualification,
        PathBuf,
    ) {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        let helpers = root.join("package/libexec/dkr-r");
        fs::create_dir_all(&helpers).unwrap();
        fs::write(root.join("package/DKR-R.exe"), b"inert main").unwrap();
        fs::write(helpers.join("DKR-R-InputHost.exe"), b"reviewed helper").unwrap();
        fs::write(helpers.join("SDL3.dll"), b"reviewed library").unwrap();
        fs::write(helpers.join("notice.txt"), b"reviewed notice").unwrap();
        let retained =
            crate::Catalog::from_json(include_str!("../catalog/catalog-schema1-fixture.json"))
                .unwrap();
        let qualification =
            InstallQualification::from_catalog(&retained, "dkr-r", Platform::WindowsX86_64)
                .unwrap();
        let (installer, install) = create_test_install(&root, &qualification);
        (temporary, installer, install, qualification, helpers)
    }

    #[test]
    fn nested_executable_integrity_checks_old_noncritical_helpers() {
        let (_temporary, installer, install, qualification, helpers) =
            nested_executable_integrity_fixture();
        let manifest = verified_manifest(&install).unwrap();
        assert!(
            manifest
                .files
                .iter()
                .any(|file| { file.path.ends_with("DKR-R-InputHost.exe") && !file.critical })
        );
        installer.verify_critical(&install, &qualification).unwrap();
        for (name, original) in [
            ("DKR-R-InputHost.exe", b"reviewed helper".as_slice()),
            ("SDL3.dll", b"reviewed library".as_slice()),
        ] {
            let target = helpers.join(name);
            fs::write(&target, b"changed").unwrap();
            assert!(installer.verify_critical(&install, &qualification).is_err());
            let mut broadened = qualification.clone();
            broadened
                .runtime_mutable_paths
                .push("package/libexec".into());
            assert!(installer.verify_critical(&install, &broadened).is_err());
            fs::remove_file(&target).unwrap();
            assert!(installer.verify_critical(&install, &qualification).is_err());
            fs::write(&target, original).unwrap();
        }
        installer.verify_critical(&install, &qualification).unwrap();
    }

    #[test]
    fn nested_executable_integrity_refuses_new_files_but_preserves_retained_mutability() {
        let (_temporary, installer, install, qualification, helpers) =
            nested_executable_integrity_fixture();
        let mutable = install.path.join("dkr-runtime-data");
        fs::create_dir_all(&mutable).unwrap();
        fs::write(mutable.join("player-save.bin"), b"player data").unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
        for name in ["unknown.exe", "unknown.dll"] {
            let target = helpers.join(name);
            fs::write(&target, b"unadmitted").unwrap();
            assert!(installer.verify_critical(&install, &qualification).is_err());
            let mut broadened = qualification.clone();
            broadened
                .runtime_mutable_paths
                .push("package/libexec".into());
            assert!(installer.verify_critical(&install, &broadened).is_err());
            fs::remove_file(target).unwrap();
        }
        // Unknown data away from the selected executable no longer holds
        // launch (#5359); it stays a reported unknown player-side file.
        let note = helpers.join("unknown.txt");
        fs::write(&note, b"unadmitted").unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
        let report = installer.verify_managed(&install, &qualification).unwrap();
        assert!(!report.has_hazards(), "{report:?}");
        assert!(
            report
                .unknown_files
                .iter()
                .any(|path| path.ends_with("unknown.txt")),
            "{report:?}"
        );
        fs::remove_file(note).unwrap();
        assert_eq!(
            fs::read(mutable.join("player-save.bin")).unwrap(),
            b"player data"
        );
        installer.verify_critical(&install, &qualification).unwrap();
    }

    #[cfg(any(windows, unix))]
    #[test]
    fn nested_executable_integrity_refuses_identical_redirected_parent() {
        let (temporary, installer, install, qualification, helpers) =
            nested_executable_integrity_fixture();
        let outside = temporary.path().join("outside");
        fs::create_dir(&outside).unwrap();
        for name in ["DKR-R-InputHost.exe", "SDL3.dll", "notice.txt"] {
            fs::copy(helpers.join(name), outside.join(name)).unwrap();
            fs::remove_file(helpers.join(name)).unwrap();
        }
        fs::remove_dir(&helpers).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &helpers).unwrap();
        #[cfg(windows)]
        {
            for path in [&helpers, &outside] {
                assert!(
                    !path
                        .to_str()
                        .unwrap()
                        .contains(['"', '%', '!', '&', '|', '<', '>', '^', '\r', '\n'])
                );
            }
            let mut command = crate::ChildProcessPolicy::native_tool_spec(
                crate::ChildProcessClass::HostTool,
                "cmd.exe",
            )
            .unwrap();
            command.raw_arg(format!(
                "/D /V:OFF /C mklink /J \"{}\" \"{}\"",
                helpers.display(),
                outside.display()
            ));
            let started = std::time::Instant::now();
            let mut final_capture = None;
            let result = crate::tool_process::run_tool(
                &mut command,
                &|| {
                    if started.elapsed() >= std::time::Duration::from_secs(2) {
                        Err(PortcoveError::state(
                            "nested helper junction fixture exceeded two seconds",
                        ))
                    } else {
                        Ok(())
                    }
                },
                crate::tool_process::ToolProcessObserver {
                    diagnostics: Some(crate::tool_process::ToolDiagnosticSink {
                        activity_id: "helper-junction-fixture",
                        phase: "fixture.junction",
                        record: &mut |capture| {
                            final_capture = Some(capture.clone());
                            Ok(())
                        },
                    }),
                    quiesced: None,
                },
            )
            .unwrap();
            assert!(result.status.success(), "{}", result.output);
            let captured = final_capture.unwrap();
            assert!(captured.complete && !captured.stdout.truncated && !captured.stderr.truncated);
            assert_eq!(
                captured.stdout.text.len() + 1 + captured.stderr.text.len(),
                result.output.len()
            );
        }
        assert_eq!(
            fs::read(helpers.join("SDL3.dll")).unwrap(),
            b"reviewed library"
        );
        assert!(installer.verify_critical(&install, &qualification).is_err());
        assert_eq!(
            fs::read(outside.join("SDL3.dll")).unwrap(),
            b"reviewed library"
        );
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 3);
        #[cfg(windows)]
        fs::remove_dir(&helpers).unwrap();
        #[cfg(unix)]
        fs::remove_file(&helpers).unwrap();
    }

    #[test]
    fn import_verification_preserves_trusted_restore_metadata_boundaries() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("game.exe"), b"inert executable fixture").unwrap();
        let base = InstallQualification::test("game.exe");
        let catalog = base
            .retained_contract
            .as_ref()
            .unwrap()
            .catalog("sample")
            .unwrap();
        let mut document = catalog.authoritative_document();
        let port = document
            .ports
            .iter_mut()
            .find(|port| port.id == "sample")
            .unwrap();
        port.adapter = AdapterKind::StagedSourcePortable;
        port.persistent_paths = vec!["saves".into()];
        assert!(crate::persistence::ready_staged_archive(port));
        let catalog =
            crate::Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap();
        let created =
            InstallQualification::from_catalog(&catalog, "sample", Platform::WindowsX86_64)
                .unwrap();
        let projected = InstallQualification::from_port(
            catalog.port("sample").unwrap(),
            Platform::WindowsX86_64,
        )
        .unwrap();
        let (installer, install) = create_test_install(&root, &created);
        let original_manifest = fs::read(root.join(".portcove-manifest.json")).unwrap();
        for qualification in [&created, &projected] {
            installer
                .verify_import_contract(&install, qualification)
                .unwrap();
        }
        let receipt = serde_json::to_vec(&serde_json::json!({
            "schema_version": 1, "port_id": "sample", "install_id": install.id,
            "manifest_sha256": install.manifest_sha256
        }))
        .unwrap();
        fs::write(root.join(".portcove-psx-data-restored.json"), &receipt).unwrap();
        fs::write(
            root.join(".portcove-psx-data-write-1234ABCD"),
            b"partial receipt",
        )
        .unwrap();
        for qualification in [&created, &projected] {
            installer
                .verify_import_contract(&install, qualification)
                .unwrap();
        }
        for relative in [
            ".portcove-psx-data-restored.json.other",
            ".portcove-psx-data-write-1234ABCD.extra",
            "sub/.portcove-psx-data-restored.json",
        ] {
            let path = root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"unknown retained bytes").unwrap();
            for qualification in [&created, &projected] {
                assert!(
                    installer
                        .verify_import_contract(&install, qualification)
                        .is_err()
                );
            }
            assert_eq!(fs::read(&path).unwrap(), b"unknown retained bytes");
            fs::remove_file(path).unwrap();
        }
        let mut other = catalog.port("sample").unwrap().clone();
        other.adapter = AdapterKind::NativePortable;
        assert!(!crate::persistence::requires_restore_receipt(&other));
        let other = InstallQualification::from_port(&other, Platform::WindowsX86_64).unwrap();
        let (files, _) = manifest_files(&root, &other, &root.join("game.exe")).unwrap();
        assert!(
            files
                .iter()
                .any(|file| file.path == ".portcove-psx-data-restored.json")
        );
        assert!(
            files
                .iter()
                .any(|file| file.path == ".portcove-psx-data-write-1234ABCD")
        );
        assert!(installer.verify_import_contract(&install, &other).is_err());
        assert_eq!(
            fs::read(root.join(".portcove-manifest.json")).unwrap(),
            original_manifest
        );
        assert_eq!(
            fs::read(root.join(".portcove-psx-data-restored.json")).unwrap(),
            receipt
        );
    }

    fn staged_integrity_fixture() -> (
        tempfile::TempDir,
        Installer,
        InstallRecord,
        InstallQualification,
        PathBuf,
    ) {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        let manifest = root
            .join("mods/preloaded/packages/megaman-x2.enhancement.widescreen/1.0.0/manifest.toml");
        fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        fs::write(
            root.join("MegaManX2SNESRecomp.exe"),
            b"inert executable fixture",
        )
        .unwrap();
        fs::write(&manifest, b"reviewed").unwrap();
        let catalog = crate::Catalog::embedded().unwrap();
        let qualification = InstallQualification::from_catalog(
            &catalog,
            "mega-man-x2-snes-recomp",
            Platform::WindowsX86_64,
        )
        .unwrap();
        let (installer, install) = create_test_install(&root, &qualification);
        (temporary, installer, install, qualification, manifest)
    }

    #[test]
    fn staged_integrity_checks_nested_noncritical_members_and_unknown_files() {
        let (_temporary, installer, install, qualification, target) = staged_integrity_fixture();
        let manifest = verified_manifest(&install).unwrap();
        let member = manifest
            .files
            .iter()
            .find(|file| file.path.ends_with("manifest.toml"))
            .unwrap();
        assert!(
            !member.critical,
            "exercise already retained noncritical identity"
        );
        installer.verify_critical(&install, &qualification).unwrap();
        // Declared persistent/runtime output remains outside immutable identity.
        fs::write(install.path.join("config.ini"), b"player settings").unwrap();
        fs::write(install.path.join("last_run_report.json"), b"runtime output").unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
        for replacement in [
            Some(b"tampered".as_slice()),
            Some(b"short".as_slice()),
            None,
        ] {
            match replacement {
                Some(bytes) => fs::write(&target, bytes).unwrap(),
                None => fs::remove_file(&target).unwrap(),
            }
            assert!(installer.verify_critical(&install, &qualification).is_err());
            // Neither an unrelated current projection nor additive mutability
            // can turn the retained immutable member into an unchecked file.
            let mut changed = InstallQualification::test("MegaManX2SNESRecomp.exe");
            changed.runtime_mutable_paths.push(member.path.clone());
            assert!(installer.verify_critical(&install, &changed).is_err());
            fs::write(&target, b"reviewed").unwrap();
        }
        // Away from the executable, new configuration is an unknown player-side
        // file (#5359) and does not hold launch; a new library still does.
        let unexpected = target.parent().unwrap().join("unexpected.toml");
        fs::write(&unexpected, b"unreviewed selector").unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
        fs::remove_file(unexpected).unwrap();
        let unexpected = target.parent().unwrap().join("unexpected.dll");
        fs::write(&unexpected, b"unreviewed code").unwrap();
        assert!(installer.verify_critical(&install, &qualification).is_err());
        fs::remove_file(unexpected).unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn staged_integrity_refuses_unknown_links_and_identical_redirected_parents() {
        let (temporary, installer, install, qualification, target) = staged_integrity_fixture();
        let outside = temporary.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("manifest.toml"), b"reviewed").unwrap();
        let unknown = target.parent().unwrap().join("unknown-link");
        std::os::unix::fs::symlink(outside.join("manifest.toml"), &unknown).unwrap();
        assert!(installer.verify_critical(&install, &qualification).is_err());
        fs::remove_file(unknown).unwrap();
        let parent = target.parent().unwrap();
        fs::remove_file(&target).unwrap();
        fs::remove_dir(parent).unwrap();
        std::os::unix::fs::symlink(&outside, parent).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"reviewed");
        assert!(installer.verify_critical(&install, &qualification).is_err());
    }

    struct FailOnce {
        point: LifecycleFaultPoint,
        fired: AtomicBool,
    }

    struct FailWithMessage {
        point: LifecycleFaultPoint,
        message: &'static str,
    }

    struct FailSequence {
        points: Mutex<Vec<LifecycleFaultPoint>>,
    }

    #[test]
    fn standalone_appimage_versions_keep_artifact_identity_and_verified_manifests() {
        let temporary = tempfile::tempdir().unwrap();
        let port =
            crate::Catalog::from_json(include_str!("../catalog/catalog-schema1-fixture.json"))
                .unwrap()
                .port("dkr-r")
                .unwrap()
                .clone();
        check_standalone_appimage_versions(
            &temporary.path().join("dkr"),
            &port,
            "DKR-R-1.0.4-Linux-x86_64.AppImage",
            [
                ("1.0.4", "DKR-R-1.0.4-Linux-x86_64.AppImage"),
                ("1.0.5", "DKR-R-1.0.5-Linux-x86_64.AppImage"),
            ],
        );
        let catalog = crate::Catalog::embedded().unwrap();
        check_standalone_appimage_versions(
            &temporary.path().join("rocket"),
            catalog.port("rocket-robot-on-wheels-rocket-r").unwrap(),
            "Rocket-R.AppImage",
            [
                ("1.0.1", "Rocket-R-1.0.1-Linux-x86_64.AppImage"),
                ("1.0.2", "Rocket-R-1.0.2-Linux-x86_64.AppImage"),
            ],
        );
        check_standalone_appimage_versions(
            &temporary.path().join("shipwright"),
            catalog.port("shipwright").unwrap(),
            "soh.appimage",
            [
                ("9.3.0", "SoH-Dewey-Alpha.appimage"),
                ("9.3.1", "SoH-Dewey-Bravo.appimage"),
            ],
        );
    }

    fn check_standalone_appimage_versions(
        temporary: &Path,
        port: &crate::PortDefinition,
        declared: &str,
        releases: [(&str, &str); 2],
    ) {
        let qualification =
            crate::test_fixture::retained_qualification(port, Platform::LinuxX86_64).unwrap();
        let declared = Path::new(declared);
        for (version, asset_name) in releases {
            let root = temporary.join(version);
            fs::create_dir_all(&root).unwrap();
            let source = temporary.join(format!("{version}.download"));
            fs::write(&source, version).unwrap();
            let artifact = ArtifactIdentity {
                asset_name: asset_name.into(),
                sha256: hex::encode(Sha256::digest(version)),
                size: version.len() as u64,
            };
            extract_asset(
                &source,
                &root,
                &artifact.asset_name,
                artifact.size,
                false,
                &|| Ok(()),
            )
            .unwrap();
            normalize_standalone_appimage(&root, &artifact, &qualification).unwrap();
            if Path::new(&artifact.asset_name) != declared {
                assert!(!root.join(&artifact.asset_name).exists());
            }
            assert_eq!(fs::read(root.join(declared)).unwrap(), version.as_bytes());
            let (_, selected, _) =
                write_manifest(version, &port.id, version, &artifact, &qualification, &root)
                    .unwrap();
            assert_eq!(selected, declared);
            let manifest: InstallManifest =
                serde_json::from_slice(&fs::read(root.join(".portcove-manifest.json")).unwrap())
                    .unwrap();
            assert_eq!(manifest.artifact.asset_name, artifact.asset_name);
            assert_eq!(manifest.artifact.sha256, artifact.sha256);
        }
    }

    #[test]
    fn standalone_appimage_normalization_is_narrow_and_never_overwrites() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let mut qualification = InstallQualification::test("game.AppImage");
        qualification.platform = Platform::LinuxX86_64;
        let mut artifact = ArtifactIdentity {
            asset_name: "game-v2.AppImage".into(),
            sha256: "a".repeat(64),
            size: 7,
        };
        fs::write(root.join(&artifact.asset_name), b"payload").unwrap();
        crate::permissions::normalize_archive_entry(&root.join(&artifact.asset_name), false, true)
            .unwrap();
        fs::write(root.join("game.AppImage"), b"preserve").unwrap();
        assert!(normalize_standalone_appimage(root, &artifact, &qualification).is_err());
        assert_eq!(fs::read(root.join("game.AppImage")).unwrap(), b"preserve");
        assert_eq!(
            fs::read(root.join(&artifact.asset_name)).unwrap(),
            b"payload"
        );
        fs::remove_file(root.join("game.AppImage")).unwrap();

        for hints in [
            vec!["a.AppImage", "b.AppImage"],
            vec!["nested/game.AppImage"],
            vec!["game.exe"],
        ] {
            qualification.executable_hints = hints.into_iter().map(String::from).collect();
            normalize_standalone_appimage(root, &artifact, &qualification).unwrap();
            assert!(root.join(&artifact.asset_name).is_file());
            assert!(resolve_declared_executable(root, &qualification).is_err());
        }
        qualification.executable_hints = vec!["../escape.AppImage".into()];
        assert!(normalize_standalone_appimage(root, &artifact, &qualification).is_err());
        qualification.executable_hints = vec!["game.AppImage".into()];
        qualification.runtime_subdirectory = Some("nested".into());
        normalize_standalone_appimage(root, &artifact, &qualification).unwrap();
        qualification.runtime_subdirectory = None;
        qualification.platform = Platform::WindowsX86_64;
        normalize_standalone_appimage(root, &artifact, &qualification).unwrap();
        qualification.platform = Platform::LinuxX86_64;
        artifact.asset_name = "game.zip".into();
        normalize_standalone_appimage(root, &artifact, &qualification).unwrap();
        assert!(root.join("game-v2.AppImage").is_file());
        assert!(!root.join("game.AppImage").exists());
        assert!(
            extract_asset(
                &root.join("game-v2.AppImage"),
                root,
                "../escape.AppImage",
                7,
                false,
                &|| Ok(()),
            )
            .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn standalone_appimage_normalization_rejects_symlinks_and_non_executable_files() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        let source = temporary.path().join("outside");
        fs::write(&source, b"outside").unwrap();
        let artifact = ArtifactIdentity {
            asset_name: "version.AppImage".into(),
            sha256: "a".repeat(64),
            size: 7,
        };
        let mut qualification = InstallQualification::test("game.AppImage");
        qualification.platform = Platform::LinuxX86_64;
        std::os::unix::fs::symlink(&source, root.join(&artifact.asset_name)).unwrap();
        assert!(normalize_standalone_appimage(&root, &artifact, &qualification).is_err());
        fs::remove_file(root.join(&artifact.asset_name)).unwrap();
        fs::copy(&source, root.join(&artifact.asset_name)).unwrap();
        crate::permissions::normalize_archive_entry(&root.join(&artifact.asset_name), false, false)
            .unwrap();
        assert!(normalize_standalone_appimage(&root, &artifact, &qualification).is_err());
        assert_eq!(fs::read(source).unwrap(), b"outside");
        assert!(!root.join("game.AppImage").exists());
    }

    impl LifecycleFaultInjector for FailOnce {
        fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
            if point == self.point && !self.fired.swap(true, Ordering::SeqCst) {
                return Err(PortcoveError::state(format!(
                    "injected lifecycle failure at {point:?}"
                )));
            }
            Ok(())
        }
    }

    impl LifecycleFaultInjector for FailWithMessage {
        fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
            if point == self.point {
                return Err(PortcoveError::state(self.message));
            }
            Ok(())
        }
    }

    impl LifecycleFaultInjector for FailSequence {
        fn check(&self, point: LifecycleFaultPoint) -> Result<()> {
            let mut points = self.points.lock().unwrap();
            if points.first() == Some(&point) {
                points.remove(0);
                return Err(PortcoveError::state(format!(
                    "injected lifecycle failure at {point:?}"
                )));
            }
            Ok(())
        }
    }

    #[test]
    fn executable_resolution_rejects_ambiguous_basenames_and_accepts_exact_paths() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        fs::create_dir_all(root.join("primary")).unwrap();
        fs::create_dir_all(root.join("secondary")).unwrap();
        fs::write(root.join("primary/game.exe"), b"primary").unwrap();
        fs::write(root.join("secondary/game.exe"), b"secondary").unwrap();
        let mut qualification = InstallQualification::test("game.exe");

        let ambiguous = resolve_declared_executable(root, &qualification).unwrap_err();
        assert_eq!(ambiguous.code, crate::ErrorCode::Conflict);
        assert_eq!(ambiguous.details["hint"], "game.exe");
        assert!(ambiguous.details["candidates"].contains("primary/game.exe"));
        assert!(ambiguous.details["candidates"].contains("secondary/game.exe"));

        qualification.executable_hints = vec!["secondary/game.exe".into()];
        assert_eq!(
            resolve_declared_executable(root, &qualification).unwrap(),
            root.join("secondary/game.exe")
        );
    }

    #[test]
    fn executable_resolution_rejects_unsafe_and_unicode_aliases() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        fs::write(root.join("game.exe"), b"trusted").unwrap();
        let mut qualification = InstallQualification::test("game.exe");
        qualification.executable_hints = vec!["../game.exe".into()];
        assert_eq!(
            resolve_declared_executable(root, &qualification)
                .unwrap_err()
                .code,
            crate::ErrorCode::Verification
        );

        qualification.executable_hints = vec!["game.exe".into()];
        fs::remove_file(root.join("game.exe")).unwrap();
        fs::write(root.join("gamé.exe"), b"lookalike").unwrap();
        assert_eq!(
            resolve_declared_executable(root, &qualification)
                .unwrap_err()
                .code,
            crate::ErrorCode::Verification
        );
    }

    #[cfg(unix)]
    #[test]
    fn executable_resolution_rejects_symlinks() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        let outside = temporary.path().join("outside");
        fs::write(&outside, b"outside").unwrap();
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&outside, root.join("game")).unwrap();
        let mut qualification = InstallQualification::test("game");
        qualification.platform = Platform::LinuxX86_64;
        assert!(resolve_declared_executable(&root, &qualification).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn executable_resolution_rejects_case_aliases() {
        use std::os::unix::fs::PermissionsExt;

        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        for name in ["Game", "game"] {
            let path = root.join(name);
            fs::write(&path, b"executable").unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut qualification = InstallQualification::test("game");
        qualification.platform = Platform::LinuxX86_64;
        let error = resolve_declared_executable(&root, &qualification).unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::Conflict);
    }

    #[test]
    fn critical_verification_rejects_new_launch_sensitive_companions() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("saves")).unwrap();
        fs::write(root.join("game.exe"), b"trusted executable").unwrap();
        let mut qualification = InstallQualification::test("game.exe");
        qualification.persistent_paths = vec!["saves".into()];
        let (installer, install) = create_test_install(&root, &qualification);

        for name in [
            "engine.dll",
            "libengine.so",
            "libengine.so.1",
            "engine.dylib",
            "launcher.exe",
            "launch.bat",
            "launch.cmd",
            "launch.ps1",
            "launch.sh",
            // Loader-read names (PCV-REAUD-003, narrowed for #5359).
            "dinput8.ini",
            "D3D9.cfg",
            "dxgi.ini",
            "version.ini",
            "xinput1_3.ini",
            "ReShade.ini",
            "dxvk.conf",
            "enblocal.ini",
            "debug.ini",
            "game.exe.config",
            "Engine.DLL.CONFIG",
            "Game.exe.manifest",
            "game.exe.local",
        ] {
            let candidate = root.join(name);
            fs::write(&candidate, b"unmanifested").unwrap();
            let error = installer
                .verify_critical(&install, &qualification)
                .unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::Verification, "{name}");
            assert!(error.details["failures"].contains(name), "{name}");
            fs::remove_file(candidate).unwrap();
        }

        // A DLL redirection folder is loader-read as well.
        fs::create_dir(root.join("game.exe.local")).unwrap();
        assert!(installer.verify_critical(&install, &qualification).is_err());
        fs::remove_dir(root.join("game.exe.local")).unwrap();

        // Ordinary settings beside the executable, and loader names away from
        // it, no longer hold launch.
        fs::write(root.join("notes.txt"), b"benign untracked note").unwrap();
        fs::write(root.join("settings.ini"), b"player settings").unwrap();
        fs::write(root.join("config.toml"), b"player settings").unwrap();
        fs::write(root.join("loader.cfg"), b"player settings").unwrap();
        fs::write(root.join("saves/engine.dll"), b"explicit mutable data").unwrap();
        fs::write(root.join("saves/dinput8.ini"), b"explicit mutable data").unwrap();
        assert_eq!(
            installer.verify_critical(&install, &qualification).unwrap(),
            root.join("game.exe")
        );
    }

    #[test]
    fn loader_sensitive_names_are_exact_or_bounded() {
        for name in [
            "dinput8.ini",
            "DINPUT8.INI",
            "d3d11.cfg",
            "winmm.ini",
            "reshade.ini",
            "DXVK.conf",
            "enblocal.ini",
            "Game.exe.config",
            "Engine.dll.config",
            "ENGINE.DLL.CONFIG",
            "game.EXE.manifest",
            "game.exe.local",
            "override.cfg",
            "pyvenv.cfg",
            "bink2w64.ini",
            "binkw64.ini",
            "x3daudio1_7.ini",
            "xinputuap.cfg",
            "xaudio2_9.ini",
            "D3DCompiler_47.ini",
            "game.runtimeconfig.dev.json",
            "python311._pth",
            "portable.txt",
            "gzdoom_portable.ini",
            "Raze_portable.ini",
        ] {
            assert!(is_loader_sensitive_name(name.as_ref()), "{name}");
        }
        for name in [
            "settings.ini",
            "config.toml",
            "dinput8.toml",
            "mydinput8.ini",
            "dinput8.ini.bak",
            "reshadepreset.ini",
            "dxvk.conf.txt",
            ".exe.config",
            ".dll.config",
            "engine.dll.config.bak",
            "engine.dll.config.json",
            "app.config",
            "enbseries.ini",
            "xaudio2_.ini",
            "xaudio2_1234.ini",
            "d3dcompiler_x.ini",
            "_portable.ini",
            "my portable.ini",
            "portable.txt.bak",
            "runtimeconfig.json",
        ] {
            assert!(!is_loader_sensitive_name(name.as_ref()), "{name}");
        }
    }

    /// Every catalog-declared portable marker is launch-sensitive when it is
    /// undeclared for a version: it would redirect saves into the version
    /// folder, where they are never collected.
    #[test]
    fn every_catalog_portable_marker_is_launch_sensitive() {
        let catalog = crate::Catalog::embedded().unwrap();
        let mut markers = 0;
        for port in &catalog.document().ports {
            if let Some(name) = &port.portable_marker_file {
                markers += 1;
                assert!(
                    is_loader_sensitive_name(name.as_ref()),
                    "{}: {name}",
                    port.id
                );
            }
        }
        assert!(markers > 0);
    }

    /// Fixture with a nested library so every check takes the full-integrity
    /// inventory path.
    fn full_integrity_fixture(
        files: &[&str],
    ) -> (
        tempfile::TempDir,
        Installer,
        InstallRecord,
        InstallQualification,
        PathBuf,
    ) {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir_all(root.join("lib")).unwrap();
        fs::write(root.join("game.exe"), b"trusted executable").unwrap();
        fs::write(root.join("lib/engine.dll"), b"reviewed library").unwrap();
        for file in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"reviewed package file").unwrap();
        }
        let qualification = InstallQualification::test("game.exe");
        let (installer, install) = create_test_install(&root, &qualification);
        let manifest = verified_manifest(&install).unwrap();
        assert!(full_immutable_integrity(&manifest, &install, false).unwrap());
        (temporary, installer, install, qualification, root)
    }

    /// mr-finster-stunts-hd class (Electron): a new `resources/app` or
    /// `app.asar` variant would run instead of the reviewed `app.asar`.
    #[test]
    fn electron_resources_additions_are_hazards() {
        let (_temporary, installer, install, qualification, root) =
            full_integrity_fixture(&["resources/app.asar", "resources/electron.asar"]);
        installer.verify_critical(&install, &qualification).unwrap();
        for added in [
            "resources/app/package.json",
            "resources/app/main.json",
            "resources/default_app.asar",
            "resources/app.asar.unpacked/settings.json",
            "resources/notes.txt",
        ] {
            let path = root.join(added);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"{\"main\": \"main.js\"}").unwrap();
            let report = installer.verify_managed(&install, &qualification).unwrap();
            assert!(
                report.failures.contains(&format!("unexpected: {added}")),
                "{added}: {report:?}"
            );
            assert!(
                installer.verify_critical(&install, &qualification).is_err(),
                "{added}"
            );
            assert!(
                installer
                    .verify_critical_for_replacement(&install, &qualification)
                    .is_err(),
                "{added}"
            );
            fs::remove_file(&path).unwrap();
        }
        // Data outside `resources/` stays an unknown player-side file.
        fs::write(root.join("settings.json"), b"{}").unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
        // A package without Electron's archives has no such rule.
        let (_other, installer, install, qualification, root) =
            full_integrity_fixture(&["resources/data.pak"]);
        fs::write(root.join("resources/notes.txt"), b"notes").unwrap();
        let report = installer.verify_managed(&install, &qualification).unwrap();
        assert!(!report.has_hazards(), "{report:?}");
    }

    #[test]
    fn electron_resource_case_aliases_are_hazards() {
        for archive in ["Resources/APP.ASAR", "resources/app.asar"] {
            let (_temporary, installer, install, qualification, root) =
                full_integrity_fixture(&[archive]);
            installer.verify_critical(&install, &qualification).unwrap();
            let added = "rEsOuRcEs/app/main.json";
            let path = root.join(added);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"{}").unwrap();
            let report = installer.verify_managed(&install, &qualification).unwrap();
            // Windows enumerates the existing directory's spelling even when
            // the write used a case alias; Linux can retain the new spelling.
            assert!(report.failures.iter().any(|failure| {
                failure
                    .strip_prefix("unexpected: ")
                    .is_some_and(|path| path.eq_ignore_ascii_case(added))
            }));
            assert!(installer.verify_critical(&install, &qualification).is_err());
            assert!(
                installer
                    .verify_critical_for_replacement(&install, &qualification)
                    .is_err()
            );
        }
    }

    #[test]
    fn electron_resource_carry_exclusions_come_from_the_target_manifest() {
        use crate::carry_plan::{
            CarryAction, CarryRow, Exclusion, PathInput, RowChange, SourceCopy, TargetCopy, plan,
        };
        for archive in ["Resources/APP.ASAR", "resources/app.asar"] {
            let (_temporary, _installer, install, qualification, _root) =
                full_integrity_fixture(&[archive]);
            let (persistent, exclusions) = qualification.carry_exclusions(&install).unwrap();
            assert_eq!(persistent, install.path);
            assert_eq!(
                exclusions.electron_resources.as_deref(),
                archive.rsplit_once('/').map(|(root, _)| root)
            );
            // A nested path avoids the independent package-member/folder rule.
            // Test a new copy and a ledger-proven removal: neither may act.
            for removal in [false, true] {
                let row = CarryRow::present("old", vec!["old".into()]);
                let input = PathInput {
                    source: if removal {
                        SourceCopy::Absent
                    } else {
                        SourceCopy::File {
                            sha256: "new".into(),
                        }
                    },
                    source_row: removal.then(|| row.clone()),
                    target: if removal {
                        TargetCopy::File {
                            sha256: "old".into(),
                        }
                    } else {
                        TargetCopy::Absent
                    },
                    target_row: removal.then_some(row),
                    target_replaces: None,
                };
                let paths = std::collections::BTreeMap::from([
                    ("rEsOuRcEs/app/notes.txt".into(), input.clone()),
                    ("resources-extra/app/notes.txt".into(), input),
                ]);
                let planned = plan("source", &paths, &exclusions, &|_| false);
                let resources = planned
                    .iter()
                    .find(|p| p.path.starts_with("rEsOuRcEs/"))
                    .unwrap();
                assert_eq!(
                    resources.action,
                    CarryAction::Excluded(Exclusion::ElectronResources)
                );
                assert_eq!(resources.source_row, RowChange::Untouched);
                assert_eq!(resources.target_row, RowChange::Untouched);
                assert!(!matches!(
                    planned
                        .iter()
                        .find(|p| p.path.starts_with("resources-extra/"))
                        .unwrap()
                        .action,
                    CarryAction::Excluded(_)
                ));
            }
        }
        let (_temporary, _installer, install, qualification, _root) =
            full_integrity_fixture(&["resources/data.pak"]);
        assert!(
            qualification
                .carry_exclusions(&install)
                .unwrap()
                .1
                .electron_resources
                .is_none()
        );
    }

    /// brawmario-infinite-mario-64-ever class (Godot): a new `override.cfg`
    /// beside the executable can autoload scripts; a script or pack anywhere
    /// is code.
    #[test]
    fn godot_override_and_scripts_hold_launch() {
        let (_temporary, installer, install, qualification, root) =
            full_integrity_fixture(&["game.pck"]);
        fs::write(
            root.join("override.cfg"),
            b"[autoload]\nInjected=\"*res://x.gd\"",
        )
        .unwrap();
        let error = installer
            .verify_critical(&install, &qualification)
            .unwrap_err();
        assert!(
            error.details["failures"].contains("override.cfg"),
            "{error:?}"
        );
        installer
            .verify_critical_for_replacement(&install, &qualification)
            .unwrap();
        fs::remove_file(root.join("override.cfg")).unwrap();
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join("mods/override.cfg"), b"not beside the program").unwrap();
        installer.verify_critical(&install, &qualification).unwrap();
        for added in ["mods/injected.gd", "mods/injected.pck", "renamed.dat"] {
            let bytes: &[u8] = if added == "renamed.dat" {
                b"MZ\x90\x00"
            } else {
                b"code"
            };
            fs::write(root.join(added), bytes).unwrap();
            assert!(
                installer.verify_critical(&install, &qualification).is_err(),
                "{added}"
            );
            assert!(
                installer
                    .verify_managed(&install, &qualification)
                    .unwrap()
                    .has_hazards(),
                "{added}"
            );
            fs::remove_file(root.join(added)).unwrap();
        }
        installer.verify_critical(&install, &qualification).unwrap();
    }

    #[test]
    fn opted_in_empty_middle_remains_file_only_in_retained_manifest() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        let executable = root.join("game.exe");
        fs::write(&executable, b"trusted executable").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut qualification = InstallQualification::test("game.exe");
        qualification.platform = Platform::current().unwrap();
        qualification.persistent_file_patterns = vec![crate::PersistentFilePattern {
            prefix: "demorec.".into(),
            suffix: "1".into(),
            allow_empty_middle: true,
        }];
        let (installer, install) = create_test_install(&root, &qualification);
        let demo = root.join("demorec.1");
        fs::write(&demo, b"first recording").unwrap();
        assert!(installer.verify(&install).unwrap().valid);
        assert!(installer.verify_critical(&install, &qualification).is_ok());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&demo, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(!installer.verify(&install).unwrap().valid);
            assert!(installer.verify_critical(&install, &qualification).is_err());
        }
        fs::remove_file(&demo).unwrap();
        fs::create_dir(&demo).unwrap();
        fs::write(demo.join("injected.dll"), b"unreviewed").unwrap();
        let report = installer.verify(&install).unwrap();
        assert!(!report.valid);
        assert!(
            report
                .failures
                .iter()
                .any(|failure| failure.contains("invalid mutable-pattern entry: demorec.1"))
        );
        assert!(installer.verify_critical(&install, &qualification).is_err());
    }

    #[test]
    fn runtime_file_patterns_ignore_only_reviewed_disposable_outputs() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("game.exe"), b"trusted executable").unwrap();
        let dump = root.join("psx_freeze_dump_psx-runtime_1_2.json");
        fs::write(&dump, b"initial diagnostic").unwrap();
        let mut qualification = InstallQualification::test("game.exe");
        qualification.runtime_mutable_file_patterns = vec![crate::PersistentFilePattern {
            prefix: "psx_freeze_dump_".into(),
            suffix: ".json".into(),
            allow_empty_middle: false,
        }];
        let (installer, install) = create_test_install(&root, &qualification);

        let manifest = verified_manifest(&install).unwrap();
        assert_eq!(manifest.mutable_file_patterns.len(), 1);
        assert!(
            !manifest
                .files
                .iter()
                .any(|file| file.path.ends_with(".json"))
        );
        fs::write(&dump, b"changed diagnostic").unwrap();
        assert!(installer.verify(&install).unwrap().valid);
        assert_eq!(
            installer.verify_critical(&install, &qualification).unwrap(),
            root.join("game.exe")
        );

        let invalid = root.join("psx_freeze_dump_directory.json");
        fs::create_dir(&invalid).unwrap();
        let report = installer.verify(&install).unwrap();
        assert!(!report.valid);
        assert!(
            report
                .failures
                .iter()
                .any(|failure| failure.contains("invalid mutable-pattern entry"))
        );
        assert!(installer.verify_critical(&install, &qualification).is_err());
        fs::remove_dir(&invalid).unwrap();

        fs::write(root.join("unexpected.dll"), b"unreviewed code").unwrap();
        assert!(!installer.verify(&install).unwrap().valid);
        assert!(installer.verify_critical(&install, &qualification).is_err());
    }

    #[test]
    fn runtime_file_patterns_cannot_overlap_persistent_patterns() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let selected = root.join("game.exe");
        let mut qualification = InstallQualification::test("game.exe");
        qualification.persistent_file_patterns = vec![crate::PersistentFilePattern {
            prefix: "psx_freeze_dump_".into(),
            suffix: ".json".into(),
            allow_empty_middle: false,
        }];
        qualification.runtime_mutable_file_patterns = vec![crate::PersistentFilePattern {
            prefix: "psx_freeze_dump_psx-runtime_".into(),
            suffix: "_1.json".into(),
            allow_empty_middle: false,
        }];

        let error = qualification.file_patterns(root, &selected).unwrap_err();
        assert!(error.message.contains("patterns overlap"));
    }

    #[test]
    fn g_diffuser_player_verify_recognizes_only_reviewed_regular_output_leaves() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        let working = root.join("G-Diffuser");
        fs::create_dir_all(&working).unwrap();
        fs::write(working.join("G-Diffuser.exe"), b"trusted executable").unwrap();
        let catalog = crate::catalog::managed_route_fixture_catalog();
        let port = catalog.port("g-diffuser").unwrap();
        let qualification =
            crate::test_fixture::retained_qualification(port, Platform::WindowsX86_64).unwrap();
        let (installer, install) = create_test_install_with_artifact(
            &root,
            &qualification,
            "v1.2.3",
            ArtifactIdentity {
                asset_name: "G-Diffuser-v1.2.3-windows-x64.zip".into(),
                sha256: "fd92ab7998a32a3d6d8adab7e6c1d399d62ed6ef32320ddba8fd0d4a137d5d72".into(),
                size: 8_127_887,
            },
        );
        let layout = working.join("imgui.ini");
        let cache = working.join("gdiffuser-shadercache-d3d11.bin");
        fs::write(&layout, b"window layout").unwrap();
        fs::write(&cache, b"compiled shaders").unwrap();
        assert!(
            installer
                .verify_player_install(&install, &qualification)
                .unwrap()
                .valid
        );
        assert_eq!(
            installer
                .verify_managed(&install, &qualification)
                .unwrap()
                .unknown_file_count,
            2,
        );
        let foreign = root.join("imgui.ini");
        fs::write(&foreign, b"same name in another folder").unwrap();
        let wrong_directory = installer
            .verify_player_install(&install, &qualification)
            .unwrap();
        assert!(!wrong_directory.valid);
        assert_eq!(wrong_directory.unknown_files, ["imgui.ini"]);
        fs::remove_file(&foreign).unwrap();
        fs::hard_link(&layout, &foreign).unwrap();
        let with_alias = installer
            .verify_player_install(&install, &qualification)
            .unwrap();
        assert!(!with_alias.valid);
        assert_eq!(with_alias.unknown_file_count, 2);
        fs::remove_file(foreign).unwrap();
        fs::write(cache, b"MZ\0\0").unwrap();
        let unsafe_cache = installer
            .verify_player_install(&install, &qualification)
            .unwrap();
        assert!(!unsafe_cache.valid);
        assert!(
            unsafe_cache
                .failures
                .iter()
                .any(|entry| entry.contains("shadercache"))
        );
    }

    #[test]
    fn runtime_source_set_members_remain_immutable() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("game.exe"), b"trusted executable").unwrap();
        let source = root.join("baserom.us.rev0.z64");
        fs::write(&source, b"trusted source").unwrap();
        let catalog = crate::catalog::managed_route_fixture_catalog();
        let port = catalog.port("g-diffuser").unwrap();
        let mut qualification =
            crate::test_fixture::retained_qualification(port, Platform::WindowsX86_64).unwrap();
        fs::rename(root.join("game.exe"), root.join("G-Diffuser.exe")).unwrap();

        let (installer, install) = create_test_install(&root, &qualification);
        let manifest = verified_manifest(&install).unwrap();
        assert!(
            manifest
                .files
                .iter()
                .any(|file| { file.path == "baserom.us.rev0.z64" && !file.critical })
        );
        installer
            .verify_import_contract(&install, &qualification)
            .unwrap();
        fs::write(&source, b"changed source").unwrap();
        assert!(!installer.verify(&install).unwrap().valid);

        fs::write(&source, b"trusted source").unwrap();
        qualification.runtime_mutable_file_patterns = vec![crate::PersistentFilePattern {
            prefix: "baserom.".into(),
            suffix: ".z64".into(),
            allow_empty_middle: false,
        }];
        let error =
            manifest_files(&root, &qualification, &root.join("G-Diffuser.exe")).unwrap_err();
        assert!(
            error
                .message
                .contains("matched executable, source, or bootstrap")
        );
    }

    #[test]
    fn critical_verification_upgrades_legacy_recorded_companion_coverage() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("game.exe"), b"trusted executable").unwrap();
        fs::write(root.join("helper.exe"), b"trusted helper").unwrap();
        let qualification = InstallQualification::test("game.exe");
        let (installer, mut install) = create_test_install(&root, &qualification);
        eprintln!("legacy companion fixture created");

        let manifest_path = root.join(".portcove-manifest.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        let helper = value["files"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|file| file["path"] == "helper.exe")
            .unwrap();
        helper["critical"] = false.into();
        let bytes = serde_json::to_vec_pretty(&value).unwrap();
        fs::write(&manifest_path, &bytes).unwrap();
        install.manifest_sha256 = hex::encode(Sha256::digest(&bytes));
        eprintln!("legacy companion manifest written; verifying trusted files");

        assert_eq!(
            installer.verify_critical(&install, &qualification).unwrap(),
            root.join("game.exe")
        );
        fs::write(root.join("helper.exe"), b"tampered helper").unwrap();
        eprintln!("companion changed; verifying tamper rejection");
        let error = installer
            .verify_critical(&install, &qualification)
            .unwrap_err();
        assert!(error.details["failures"].contains("changed: helper.exe"));
    }

    #[cfg(unix)]
    #[test]
    fn critical_verification_rejects_selected_and_companion_symlinks() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        let executable = root.join("game");
        fs::write(&executable, b"trusted executable").unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let mut qualification = InstallQualification::test("game");
        qualification.platform = Platform::LinuxX86_64;
        let (installer, install) = create_test_install(&root, &qualification);
        let outside = temporary.path().join("outside");
        fs::write(&outside, b"trusted executable").unwrap();
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o755)).unwrap();

        fs::remove_file(&executable).unwrap();
        symlink(&outside, &executable).unwrap();
        assert!(installer.verify_critical(&install, &qualification).is_err());

        fs::remove_file(&executable).unwrap();
        fs::write(&executable, b"trusted executable").unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&outside, root.join("engine.so")).unwrap();
        let error = installer
            .verify_critical(&install, &qualification)
            .unwrap_err();
        assert!(error.details["failures"].contains("engine.so"));
    }

    #[cfg(unix)]
    #[test]
    fn unix_manifest_binds_executable_intent_for_adoption_and_verification() {
        use std::os::unix::fs::PermissionsExt;

        fn set_mode(path: &Path, mode: u32) {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }

        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        let executable = root.join("run.sh");
        let data = root.join("data.txt");
        fs::write(&executable, b"#!/bin/sh\nexit 0\n").unwrap();
        fs::write(&data, b"immutable data").unwrap();
        set_mode(&executable, 0o755);
        set_mode(&data, 0o644);

        let library = Library::open(temporary.path().join("library")).unwrap();
        let installer = Installer::new(library).unwrap();
        let mut qualification = InstallQualification::test("run.sh");
        qualification.platform = Platform::current().unwrap();
        let artifact = ArtifactIdentity {
            asset_name: "local-adoption".into(),
            sha256: "a".repeat(64),
            size: 32,
        };
        let (manifest_sha256, selected_executable, runtime) = installer
            .create_manifest(
                "unix-install",
                "sample",
                "v1",
                &artifact,
                &qualification,
                &root,
            )
            .unwrap();
        let install = InstallRecord {
            id: "unix-install".into(),
            port_id: "sample".into(),
            version: "v1".into(),
            path: root.clone(),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact,
            runtime,
            manifest_sha256,
            selected_executable,
        };

        let manifest = verified_manifest(&install).unwrap();
        assert_eq!(manifest.schema_version, 6);
        assert_eq!(manifest.platform, Some(qualification.platform));
        assert!(
            manifest
                .files
                .iter()
                .find(|file| file.path == "run.sh")
                .unwrap()
                .executable
        );
        assert!(
            !manifest
                .files
                .iter()
                .find(|file| file.path == "data.txt")
                .unwrap()
                .executable
        );
        assert!(
            installer
                .verify_managed(&install, &qualification)
                .unwrap()
                .valid
        );
        assert_eq!(
            installer.verify_critical(&install, &qualification).unwrap(),
            executable
        );

        set_mode(&executable, 0o644);
        let lost_execute = installer.verify_managed(&install, &qualification).unwrap();
        assert!(!lost_execute.valid);
        assert!(
            lost_execute
                .failures
                .contains(&"permissions changed: run.sh".into())
        );
        assert!(installer.verify_critical(&install, &qualification).is_err());

        set_mode(&executable, 0o755);
        set_mode(&data, 0o755);
        let broadened = installer.verify_managed(&install, &qualification).unwrap();
        assert!(!broadened.valid);
        assert!(
            broadened
                .failures
                .contains(&"permissions changed: data.txt".into())
        );
        installer
            .verify_import_contract(&install, &qualification)
            .unwrap_err();
    }

    #[test]
    fn saved_native_package_choice_survives_manifest_refresh() {
        check_package_choice_manifest("v1.2.3", crate::ReleaseChannel::Stable);
        check_package_choice_manifest("v1.2.3-alpha.1", crate::ReleaseChannel::Beta);
    }

    fn check_package_choice_manifest(version: &str, channel: crate::ReleaseChannel) {
        let temporary = tempfile::tempdir().unwrap();
        let library_root = temporary.path().join("library");
        let library = Library::open(&library_root).unwrap();
        let platform = Platform::WindowsX86_64;
        let id = "fragglet-sdl-sopwith";
        let mut document = crate::Catalog::embedded().unwrap().authoritative_document();
        let port = document
            .ports
            .iter_mut()
            .find(|port| port.id == id)
            .unwrap();
        if channel == crate::ReleaseChannel::Beta {
            port.channels.push(channel);
        }
        port.release
            .asset_hints
            .insert(platform, vec!["sopwith-".into(), "-win64.zip".into()]);
        let executable = port.executable_hints[&platform][0].clone();
        let catalog = crate::Catalog::from_document(document).unwrap();
        let port = catalog.port(id).unwrap();
        let root = library.versions_dir().join(id).join("saved-variant");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(&executable), b"inert manifest fixture").unwrap();
        let name = format!("sopwith-{}-win64.zip", version.trim_start_matches('v'));
        let release = crate::ResolvedRelease {
            version: version.into(),
            channel,
            published_at: None,
            asset: ReleaseAsset {
                url: format!(
                    "https://github.com/fragglet/sdl-sopwith/releases/download/{version}/{name}"
                ),
                name,
                size: 42,
                sha256: "a".repeat(64),
            },
            uploader_continuity: None,
        };
        let artifact = ArtifactIdentity {
            asset_name: release.asset.name.clone(),
            sha256: release.asset.sha256.clone(),
            size: release.asset.size,
        };
        let mut resolution = crate::ScopedResolvedRelease::legacy(release.clone())
            .for_selection(port, platform, release.channel)
            .unwrap();
        assert!(crate::ManagedPackageVariant::from_review(port, platform, &resolution).is_none());
        resolution.github_identity = Some(crate::definition_acquisition::GithubArtifactIdentity {
            repository: port.release.repository.clone(),
            repository_id: 7,
            release_id: 12,
            asset_id: 42,
            tag: release.version.clone(),
        });
        let variant =
            crate::ManagedPackageVariant::from_review(port, platform, &resolution).unwrap();
        resolution.saved_variant = Some(variant.clone());
        let ordinary = InstallQualification::from_catalog(&catalog, id, platform).unwrap();
        let qualification = ordinary
            .clone()
            .with_acquisition_resolution(resolution)
            .unwrap();
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            "saved-variant",
            id,
            &release.version,
            &artifact,
            &ordinary,
            &root,
        )
        .unwrap();
        let mut install = InstallRecord {
            id: "saved-variant".into(),
            port_id: id.into(),
            version: release.version,
            path: root.clone(),
            channel: release.channel,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact,
            runtime,
            manifest_sha256,
            selected_executable,
        };
        assert_eq!(recorded_package_variant(&install).unwrap(), None);
        let (digest, _, _) = write_manifest(
            &install.id,
            id,
            &install.version,
            &install.artifact,
            &qualification,
            &root,
        )
        .unwrap();
        install.manifest_sha256 = digest;
        let manifest = verified_manifest(&install).unwrap();
        assert_eq!(
            manifest.saved_package_variant.is_some(),
            channel == crate::ReleaseChannel::Stable,
            "the prerelease choice must not write a receipt older readers cannot understand"
        );
        assert_eq!(
            manifest.github_artifact_identity.as_ref().unwrap().tag,
            version
        );
        assert_eq!(
            recorded_package_variant(&install).unwrap().as_ref(),
            Some(&variant)
        );
        let installer = Installer::new(library.clone()).unwrap();
        let refreshed = installer
            .refresh_verified_manifest(&install, &ordinary)
            .unwrap();
        assert_eq!(
            recorded_package_variant(&refreshed).unwrap().as_ref(),
            Some(&variant)
        );
        library.register_install(&refreshed, true).unwrap();
        drop(installer);
        drop(library);

        let reopened = Library::open(library_root).unwrap();
        let retained = reopened.status(id, channel).unwrap().active.unwrap();
        assert_eq!(
            recorded_package_variant(&retained).unwrap().as_ref(),
            Some(&variant)
        );
        let mut changed_channel = retained;
        if channel == crate::ReleaseChannel::Stable {
            changed_channel.channel = crate::ReleaseChannel::Beta;
            assert!(recorded_package_variant(&changed_channel).is_err());
        } else {
            changed_channel.channel = crate::ReleaseChannel::Stable;
            assert_eq!(recorded_package_variant(&changed_channel).unwrap(), None);
        }
    }

    #[test]
    fn retained_manifest_browsing_reads_a_complete_catalog_above_sixteen_mib() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        fs::write(root.join("game.exe"), b"verified fixture").unwrap();
        let mut document = crate::Catalog::embedded().unwrap().authoritative_document();
        crate::test_fixture::grow_catalog_evidence(&mut document, 1);
        document
            .source_catalog
            .as_mut()
            .unwrap()
            .evidence
            .last_mut()
            .unwrap()
            .claim = "a\"".repeat(4 * 1024 * 1024);
        let catalog = crate::Catalog::from_document(document).unwrap();
        let port_id = "zelda64-recomp";
        let mut qualification = InstallQualification::test("game.exe");
        qualification.retained_contract =
            Some(crate::installed_contract::InstalledContract::capture(&catalog, port_id).unwrap());
        let artifact = ArtifactIdentity {
            asset_name: "capacity.zip".into(),
            sha256: "b".repeat(64),
            size: 16,
        };
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            "capacity-install",
            port_id,
            "v1",
            &artifact,
            &qualification,
            root,
        )
        .unwrap();
        let install = InstallRecord {
            id: "capacity-install".into(),
            port_id: port_id.into(),
            version: "v1".into(),
            path: root.to_path_buf(),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact,
            runtime,
            manifest_sha256,
            selected_executable,
        };
        let manifest = root.join(".portcove-manifest.json");
        assert!(manifest.metadata().unwrap().len() > 16 * 1024 * 1024);
        let mut sixteen_mib = 16 * 1024 * 1024;
        assert!(retained_query_context_with_budget(&install, Some(&mut sixteen_mib)).is_err());
        let (restored, _) = retained_query_context(&install).unwrap();
        let restored = restored.unwrap();
        assert!(restored.port(port_id).is_ok());
        assert!(restored.port("ghostship").is_ok());
        assert!(restored.source_profile("ghostship-source").is_ok());
        fs::OpenOptions::new()
            .write(true)
            .open(manifest)
            .unwrap()
            .set_len(RETAINED_MANIFEST_BROWSING_BYTES + 1)
            .unwrap();
        assert!(retained_query_context(&install).is_err());
    }

    #[test]
    fn legacy_manifest_without_platform_or_permission_metadata_remains_readable() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("game.exe"), b"verified fixture").unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let installer = Installer::new(library).unwrap();
        let qualification = InstallQualification::test("game.exe");
        let artifact = ArtifactIdentity {
            asset_name: "legacy.zip".into(),
            sha256: "b".repeat(64),
            size: 16,
        };
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            "legacy-install",
            "sample",
            "v1",
            &artifact,
            &qualification,
            &root,
        )
        .unwrap();
        let mut install = InstallRecord {
            id: "legacy-install".into(),
            port_id: "sample".into(),
            version: "v1".into(),
            path: root.clone(),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact,
            runtime,
            manifest_sha256,
            selected_executable,
        };

        let manifest_path = root.join(".portcove-manifest.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        let object = value.as_object_mut().unwrap();
        object.insert("schema_version".into(), 4.into());
        object.remove("retained_contract");
        object.remove("platform");
        for file in object.get_mut("files").unwrap().as_array_mut().unwrap() {
            file.as_object_mut().unwrap().remove("executable");
        }
        let bytes = serde_json::to_vec_pretty(&value).unwrap();
        fs::write(&manifest_path, &bytes).unwrap();
        install.manifest_sha256 = hex::encode(Sha256::digest(&bytes));

        assert_eq!(verified_manifest(&install).unwrap().schema_version, 4);
        let (retained, platform) = retained_query_context(&install).unwrap();
        assert!(retained.is_none());
        assert!(platform.is_none());
        let mut metadata_budget = bytes.len() as u64 + 1024;
        let (retained, platform) =
            retained_query_context_with_budget(&install, Some(&mut metadata_budget)).unwrap();
        assert!(retained.is_none());
        assert!(platform.is_none());
        assert_eq!(metadata_budget, 1024);
        let mut too_small = bytes.len() as u64 - 1;
        assert!(retained_query_context_with_budget(&install, Some(&mut too_small)).is_err());
        assert_eq!(too_small, 0);
        assert!(installer.verify(&install).unwrap().valid);
        assert!(
            installer
                .retained_settings_defaults(&install)
                .unwrap()
                .is_none()
        );
        assert!(installer.verify_critical(&install, &qualification).is_ok());
        installer
            .verify_import_contract(&install, &qualification)
            .unwrap();
    }

    #[test]
    fn managed_psx_runtime_source_is_manifest_critical() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        let working = root.join("build-portcove");
        let runtime_source = working.join("runtime-discs");
        fs::create_dir_all(&runtime_source).unwrap();
        let selected = working.join("Final_Fantasy_7.exe");
        fs::write(&selected, b"verified fixture").unwrap();
        fs::write(working.join("README.txt"), b"noncritical fixture").unwrap();
        for index in 1..=3 {
            fs::write(
                runtime_source.join(format!("disc-{index:02}.bin")),
                format!("disc {index}"),
            )
            .unwrap();
            fs::write(
                runtime_source.join(format!("disc-{index:02}.cue")),
                format!("FILE \"disc-{index:02}.bin\" BINARY\n"),
            )
            .unwrap();
        }
        let catalog = crate::Catalog::embedded().unwrap();
        let qualification = crate::test_fixture::retained_qualification(
            catalog.port("final-fantasy-vii-recompiled").unwrap(),
            Platform::WindowsX86_64,
        )
        .unwrap();

        let (files, _) = manifest_files(&root, &qualification, &selected).unwrap();

        let source_files = files
            .iter()
            .filter(|file| file.path.contains("runtime-discs/"))
            .collect::<Vec<_>>();
        assert_eq!(source_files.len(), 6);
        assert!(source_files.iter().all(|file| file.critical));
        assert!(
            files
                .iter()
                .any(|file| file.path.ends_with("README.txt") && !file.critical)
        );
    }

    #[test]
    fn managed_verification_accepts_exact_generated_metadata_in_legacy_installs() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let root = temporary.path().join("payload");
        let working = root.join("Paper Mario ReCut");
        fs::create_dir_all(&working).unwrap();
        let executable = working.join("PaperMarioReCut.exe");
        fs::write(&executable, b"verified fixture").unwrap();
        let catalog = crate::Catalog::embedded().unwrap();
        let qualification = crate::test_fixture::retained_qualification(
            catalog.port("paper-mario-recut").unwrap(),
            Platform::WindowsX86_64,
        )
        .unwrap();
        let mut legacy = qualification.clone();
        legacy.generated_metadata.clear();
        let artifact = ArtifactIdentity {
            asset_name: "fixture.zip".into(),
            sha256: "0".repeat(64),
            size: 16,
        };
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            "legacy",
            "paper-mario-recut",
            "v1",
            &artifact,
            &legacy,
            &root,
        )
        .unwrap();
        let install = InstallRecord {
            id: "legacy".into(),
            port_id: "paper-mario-recut".into(),
            version: "v1".into(),
            path: root.clone(),
            channel: crate::ReleaseChannel::Beta,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact,
            manifest_sha256,
            selected_executable,
            runtime,
        };
        let original_manifest = fs::read(root.join(".portcove-manifest.json")).unwrap();
        fs::write(working.join("portable.txt"), b"").unwrap();
        let installer = Installer::new(library).unwrap();
        assert!(!installer.verify(&install).unwrap().valid);
        assert!(
            installer
                .verify_managed(&install, &qualification)
                .unwrap()
                .valid
        );
        installer
            .verify_import_contract(&install, &qualification)
            .unwrap();
        assert_eq!(
            fs::read(root.join(".portcove-manifest.json")).unwrap(),
            original_manifest
        );

        let unexpected = working.join("unknown.portcove-source.json");
        fs::write(&unexpected, b"untrusted").unwrap();
        assert!(
            !installer
                .verify_managed(&install, &qualification)
                .unwrap()
                .valid
        );
        assert!(
            installer
                .verify_import_contract(&install, &qualification)
                .is_err()
        );
        fs::remove_file(unexpected).unwrap();
        fs::write(executable, b"changed fixture!").unwrap();
        assert!(
            !installer
                .verify_managed(&install, &qualification)
                .unwrap()
                .valid
        );
        assert!(
            installer
                .verify_import_contract(&install, &qualification)
                .is_err()
        );
    }

    #[test]
    fn upstream_setup_refresh_adds_generated_game_data_to_immutable_manifest() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("gk.exe"), b"verified game executable").unwrap();
        fs::write(root.join("extractor.exe"), b"verified setup executable").unwrap();
        let artifact = ArtifactIdentity {
            asset_name: "opengoal.zip".into(),
            sha256: "1".repeat(64),
            size: 32,
        };
        let qualification = crate::test_fixture::retained_qualification(
            crate::Catalog::embedded()
                .unwrap()
                .port("opengoal-jak1")
                .unwrap(),
            Platform::WindowsX86_64,
        )
        .unwrap();
        let mut initial_qualification = qualification.clone();
        initial_qualification.runtime_mutable_paths = vec!["data/log".into()];
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            "setup-install",
            "opengoal-jak1",
            "v1",
            &artifact,
            &initial_qualification,
            &root,
        )
        .unwrap();
        let install = InstallRecord {
            id: "setup-install".into(),
            port_id: "opengoal-jak1".into(),
            version: "v1".into(),
            path: root.clone(),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact,
            manifest_sha256,
            selected_executable,
            runtime,
        };
        fs::write(root.join("source.iso"), b"verified retail disc").unwrap();
        let generated = root.join("data/out/jak1/iso");
        fs::create_dir_all(&generated).unwrap();
        fs::write(generated.join("0COMMON.TXT"), b"generated game data").unwrap();
        fs::write(root.join("data/imgui.ini"), b"runtime UI layout").unwrap();
        fs::write(
            root.join(".portcove-upstream-setup.json"),
            br#"{"schema_version":1}"#,
        )
        .unwrap();
        let installer = Installer::new(library).unwrap();
        let initial_report = installer.verify_managed(&install, &qualification).unwrap();
        assert!(!initial_report.valid);
        assert!(
            !initial_report
                .failures
                .iter()
                .any(|failure| failure.contains("data/imgui.ini"))
        );

        let refreshed = installer
            .refresh_verified_manifest(&install, &qualification)
            .unwrap();
        let report = installer
            .verify_managed(&refreshed, &qualification)
            .unwrap();

        assert!(report.valid, "{:?}", report.failures);
        assert!(report.checked_files > 2);
        fs::write(generated.join("0COMMON.TXT"), b"tampered game data").unwrap();
        assert!(
            !installer
                .verify_managed(&refreshed, &qualification)
                .unwrap()
                .valid
        );
    }

    #[test]
    fn manifest_refresh_and_preparation_preserve_the_original_contract() {
        assert_manifest_retention(false);
    }

    #[test]
    fn ghostship_prepared_interpretation_survives_refresh_and_refuses_missing_critical_members() {
        let temporary = tempfile::tempdir().unwrap();
        let catalog = crate::test_fixture::admitted_indexed_catalog(
            &crate::Catalog::embedded().unwrap(),
            "ghostship",
        );
        let qualification =
            InstallQualification::from_catalog(&catalog, "ghostship", Platform::WindowsX86_64)
                .unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let installer = Installer::new(library.clone()).unwrap();
        let root = temporary.path().join("original");
        fs::create_dir(&root).unwrap();
        // Inert fixture bytes: no package provenance or execution is claimed.
        fs::write(root.join("Ghostship.exe"), b"inert fixture executable").unwrap();
        let artifact = ArtifactIdentity {
            asset_name: "Mary-Celeste-Alfa-Win64.zip".into(),
            sha256: "a49f4c791377fcc611264b8920f2c3254b3ab25747c2a59da9305c32f92a6d3f".into(),
            size: 21_561_620,
        };
        let (manifest_sha256, selected_executable, runtime) = write_manifest(
            "original",
            "ghostship",
            "2.0.0",
            &artifact,
            &qualification,
            &root,
        )
        .unwrap();
        let original = InstallRecord {
            id: "original".into(),
            port_id: "ghostship".into(),
            version: "2.0.0".into(),
            path: root,
            channel: crate::ReleaseChannel::Stable,
            installed_at: 0,
            verified: true,
            staged: false,
            artifact,
            runtime,
            manifest_sha256,
            selected_executable,
        };
        let derived = temporary.path().join("prepared");
        fs::create_dir_all(derived.join("prepared-game-data")).unwrap();
        fs::write(derived.join("Ghostship.exe"), b"inert fixture executable").unwrap();
        fs::write(
            derived.join(crate::preparation::RECEIPT_FILE),
            b"inert receipt",
        )
        .unwrap();
        fs::write(
            derived.join("prepared-game-data/sm64.o2r"),
            b"inert generated member",
        )
        .unwrap();
        let source = temporary.path().join("inert-original.z64");
        fs::write(&source, b"inert original fixture").unwrap();
        crate::adapter::record_prepared_setup(&derived, &source).unwrap();
        let setup_metadata = derived.join(crate::adapter::UPSTREAM_SETUP_METADATA);
        let original_metadata = fs::read(&setup_metadata).unwrap();
        let prepared = installer
            .create_prepared_manifest(
                &original,
                "prepared",
                &qualification,
                crate::PreparationMode::Ghostship200Legacy,
                &derived,
            )
            .unwrap();
        crate::preparation::bind_prepared_setup_manifest(
            crate::PreparationMode::Ghostship200Legacy,
            &derived,
            &prepared.manifest_sha256,
        )
        .unwrap();
        assert_eq!(fs::read(&setup_metadata).unwrap(), original_metadata);
        let report = installer.verify(&prepared).unwrap();
        assert!(report.valid, "{:?}", report.failures);
        // Ordinary managed setup still binds metadata. Doing so here reproduces
        // the real publication failure because this mode records it immutably.
        crate::preparation::bind_prepared_setup_manifest(
            crate::PreparationMode::Default,
            &derived,
            &prepared.manifest_sha256,
        )
        .unwrap();
        assert!(!installer.verify(&prepared).unwrap().valid);
        assert!(
            !crate::adapter::upstream_setup_manifest_needs_refresh(
                &derived,
                &prepared.manifest_sha256,
            )
            .unwrap()
        );
        fs::write(&setup_metadata, original_metadata).unwrap();
        assert!(installer.verify(&prepared).unwrap().valid);
        let before = verified_manifest(&prepared).unwrap();
        let contract = serde_json::to_value(&before.retained_contract).unwrap();
        assert_eq!(contract["format"], 4);
        assert_eq!(contract["original_format"], 3);
        installer
            .verify_import_contract(&prepared, &qualification)
            .unwrap();
        let refreshed = installer
            .refresh_verified_manifest(&prepared, &qualification)
            .unwrap();
        let manifest = verified_manifest(&refreshed).unwrap();
        assert_eq!(
            serde_json::to_value(&manifest.retained_contract).unwrap(),
            contract
        );
        for path in [
            crate::preparation::RECEIPT_FILE,
            "prepared-game-data/sm64.o2r",
        ] {
            for remove in [false, true] {
                let mut malformed = serde_json::to_value(&manifest).unwrap();
                let files = malformed["files"].as_array_mut().unwrap();
                if remove {
                    files.retain(|file| file["path"] != path);
                } else {
                    files.iter_mut().find(|file| file["path"] == path).unwrap()["critical"] =
                        serde_json::json!(false);
                }
                let bytes = serde_json::to_vec(&malformed).unwrap();
                fs::write(derived.join(".portcove-manifest.json"), &bytes).unwrap();
                let mut changed = refreshed.clone();
                changed.manifest_sha256 = hex::encode(Sha256::digest(&bytes));
                assert!(
                    verified_manifest(&changed)
                        .unwrap_err()
                        .message
                        .contains("bounded critical")
                );
            }
        }
    }

    #[test]
    fn successor_manifest_refresh_and_preparation_preserve_exact_original_bytes() {
        assert_manifest_retention(true);
    }

    fn assert_manifest_retention(successor: bool) {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("game.exe"), b"owned executable").unwrap();
        let mut original = InstallQualification::test("game.exe");
        if successor {
            let catalog = original
                .retained_contract
                .as_ref()
                .unwrap()
                .catalog("sample")
                .unwrap();
            let indexed = crate::test_fixture::indexed_catalog(&catalog, "sample");
            original =
                InstallQualification::from_catalog(&indexed, "sample", original.platform).unwrap();
        }
        let (installer, install) = create_test_install(&root, &original);
        let exact_contract =
            serde_json::to_value(verified_manifest(&install).unwrap().retained_contract).unwrap();
        assert_eq!(exact_contract["format"], if successor { 2 } else { 1 });
        let retained = installer.retained_catalog(&install).unwrap().unwrap();
        let mut document = retained.authoritative_document();
        let changed = document
            .ports
            .iter_mut()
            .find(|port| port.id == install.port_id)
            .unwrap();
        changed.launch_arguments.push("--future".into());
        changed.persistent_paths.push("future-data".into());
        let future = crate::Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap();
        let current =
            InstallQualification::from_catalog(&future, &install.port_id, original.platform)
                .unwrap();
        let refreshed = installer
            .refresh_verified_manifest(&install, &current)
            .unwrap();
        let derived = temporary.path().join("prepared");
        fs::create_dir_all(&derived).unwrap();
        fs::write(derived.join("game.exe"), b"owned executable").unwrap();
        fs::write(
            derived.join(crate::preparation::RECEIPT_FILE),
            b"owned receipt",
        )
        .unwrap();
        let prepared = installer
            .create_prepared_manifest(
                &refreshed,
                "prepared-id",
                &current,
                crate::PreparationMode::Default,
                &derived,
            )
            .unwrap();
        for version in [&refreshed, &prepared] {
            assert_eq!(
                serde_json::to_value(verified_manifest(version).unwrap().retained_contract)
                    .unwrap(),
                exact_contract
            );
            assert_eq!(
                serde_json::to_value(
                    installer
                        .retained_catalog(version)
                        .unwrap()
                        .unwrap()
                        .authoritative_document()
                )
                .unwrap(),
                serde_json::to_value(retained.authoritative_document()).unwrap()
            );
        }
        // The retained content is protected by the same immutable manifest digest.
        let path = prepared.path.join(".portcove-manifest.json");
        let content = fs::read_to_string(&path)
            .unwrap()
            .replace("sample", "forged");
        fs::write(path, content).unwrap();
        assert!(installer.retained_catalog(&prepared).is_err());
    }

    #[test]
    fn new_persistent_declarations_do_not_rewrite_recorded_immutable_identity() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("game.exe"), b"verified executable").unwrap();
        fs::write(root.join("engine.dll"), b"verified engine").unwrap();
        let original = InstallQualification::test("game.exe");
        let (installer, install) = create_test_install(&root, &original);
        let mut current = original.clone();
        current.persistent_paths.push("preferences".into());
        current.persistent_paths.push("input.ini".into());
        current.runtime_mutable_paths.push("disc.cfg".into());
        fs::write(root.join("input.ini"), b"user input mapping").unwrap();
        fs::write(root.join("disc.cfg"), b"generated disc cache").unwrap();
        current
            .generated_metadata
            .push(".portcove-psx-runtime.toml".into());
        fs::write(
            root.join(".portcove-psx-runtime.toml"),
            b"generated configuration",
        )
        .unwrap();
        fs::create_dir(root.join("preferences")).unwrap();
        fs::write(root.join("preferences/settings.ini"), b"new preference").unwrap();
        assert!(installer.verify_managed(&install, &current).unwrap().valid);
        assert!(installer.verify_critical(&install, &current).is_ok());
        installer
            .verify_import_contract(&install, &current)
            .unwrap();
        fs::write(root.join("unexpected.dll"), b"unreviewed file").unwrap();
        assert!(!installer.verify_managed(&install, &current).unwrap().valid);
        assert!(installer.verify_critical(&install, &current).is_err());
        fs::remove_file(root.join("unexpected.dll")).unwrap();
        current.persistent_paths.push("late.dll".into());
        fs::write(root.join("late.dll"), b"unmanifested engine").unwrap();
        let report = installer.verify_managed(&install, &current).unwrap();
        assert!(!report.valid);
        assert!(
            report
                .failures
                .contains(&"unexpected launch-sensitive file: late.dll".into())
        );
        assert!(installer.verify_critical(&install, &current).is_err());
        fs::remove_file(root.join("late.dll")).unwrap();
        current.persistent_paths.push("engine.dll".into());
        fs::write(root.join("engine.dll"), b"changed engine").unwrap();
        let report = installer.verify_managed(&install, &current).unwrap();
        assert!(!report.valid);
        assert!(report.failures.contains(&"changed: engine.dll".into()));
        assert!(installer.verify_critical(&install, &current).is_err());
        assert!(
            installer
                .verify_import_contract(&install, &current)
                .is_err()
        );
        fs::write(root.join("game.exe"), b"changed executable").unwrap();
        assert!(installer.verify_critical(&install, &current).is_err());
    }

    #[test]
    fn additive_mutability_refuses_recorded_files_and_executable_companions() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("game.exe"), b"verified executable").unwrap();
        fs::write(root.join("template.json"), b"immutable template").unwrap();
        let original = InstallQualification::test("game.exe");
        let (installer, install) = create_test_install(&root, &original);
        let mut current = original.clone();
        current.persistent_paths.push("template.json".into());
        assert!(
            !installer
                .permits_additive_mutability(&install, &original, &current)
                .unwrap()
        );
        current.persistent_paths = vec!["late.dll".into()];
        assert!(
            !installer
                .permits_additive_mutability(&install, &original, &current)
                .unwrap()
        );
        current.persistent_paths = vec!["settings.ini".into()];
        assert!(
            installer
                .permits_additive_mutability(&install, &original, &current)
                .unwrap()
        );
    }

    #[test]
    fn ghostship_runtime_outputs_do_not_hide_unknown_files_or_executable_tampering() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("payload");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("ghostship.exe"), b"verified executable").unwrap();
        let port = crate::Catalog::embedded()
            .unwrap()
            .port("ghostship")
            .unwrap()
            .clone();
        let qualification =
            crate::test_fixture::retained_qualification(&port, Platform::WindowsX86_64).unwrap();
        let (installer, install) = create_test_install(&root, &qualification);
        fs::create_dir_all(root.join("logs")).unwrap();
        fs::write(root.join("torch.hash.yml"), b"generated extraction cache").unwrap();
        fs::write(root.join("logs/Ghostship.log"), b"current log").unwrap();
        for index in 1..=10 {
            fs::write(
                root.join(format!("logs/Ghostship.{index}.log")),
                b"rotated log",
            )
            .unwrap();
        }
        assert!(
            installer
                .verify_managed(&install, &qualification)
                .unwrap()
                .valid
        );
        let unknown = root.join("logs/unexpected.dll");
        fs::write(&unknown, b"unreviewed file").unwrap();
        assert!(
            !installer
                .verify_managed(&install, &qualification)
                .unwrap()
                .valid
        );
        fs::remove_file(unknown).unwrap();
        fs::write(root.join("ghostship.exe"), b"modified executable").unwrap();
        assert!(
            !installer
                .verify_managed(&install, &qualification)
                .unwrap()
                .valid
        );
        assert!(installer.verify_critical(&install, &qualification).is_err());
    }

    #[test]
    fn artifact_digests_are_canonical_collision_free_storage_keys() {
        let first = artifact_storage_key(&"A".repeat(64)).unwrap();
        let second = artifact_storage_key(&"b".repeat(64)).unwrap();
        assert_eq!(first, "a".repeat(64));
        assert_eq!(second, "b".repeat(64));
        assert_ne!(first, second);
        for display_version in [
            "release/path".to_string(),
            "release\\path".to_string(),
            "a".repeat(512),
            "rélease-日本語".to_string(),
        ] {
            assert_eq!(
                artifact_storage_key(&"A".repeat(64)).unwrap(),
                first,
                "{display_version}"
            );
        }
        assert!(artifact_storage_key("../../bad tag").is_err());
    }

    #[tokio::test]
    async fn install_refuses_to_trust_a_preexisting_version_directory() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        fs::create_dir_all(library.versions_dir().join("sample").join("0".repeat(64))).unwrap();
        let installer = Installer::new(library.clone()).unwrap();
        let request = InstallRequest {
            port_id: "sample".into(),
            output_root: library.versions_dir().join("sample"),
            release: ResolvedRelease {
                version: "v1".into(),
                channel: crate::ReleaseChannel::Stable,
                published_at: None,
                asset: crate::ReleaseAsset {
                    name: "sample.zip".into(),
                    url: "https://invalid.example/sample.zip".into(),
                    size: 1,
                    sha256: "0".repeat(64),
                },
                uploader_continuity: None,
            },
            activate: true,
            managed: None,
            qualification: InstallQualification::test("sample-game.exe"),
        };

        let operation = OperationCoordinator::new("install", None);
        let error = installer
            .install(request, &operation, |_| {})
            .await
            .unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::Conflict);
    }

    #[tokio::test]
    async fn slow_streaming_download_has_idle_bounds_without_a_total_deadline() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };

        let chunk = vec![b'x'; 64 * 1024];
        let chunk_count = 10;
        let total_size = chunk.len() * chunk_count;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {total_size}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            for _ in 0..chunk_count {
                stream.write_all(&chunk).unwrap();
                stream.flush().unwrap();
                thread::sleep(Duration::from_millis(25));
            }
        });
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let installer = Installer::with_network_bounds(
            library,
            Duration::from_millis(50),
            // This case proves that the connect bound does not become a total
            // transfer deadline. The separate stalled-stream test exercises
            // the read-idle bound with a deliberate gap.
            Duration::from_secs(2),
        )
        .unwrap();
        let destination = temporary.path().join("slow.download");
        let asset = ReleaseAsset {
            name: "slow.zip".into(),
            url: format!("http://{address}/slow.zip"),
            size: total_size as u64,
            sha256: "a".repeat(64),
        };
        let operation = OperationCoordinator::new("download", None);
        let started = std::time::Instant::now();
        let mut emit = |_| {};
        installer
            .download(&asset, &destination, &operation, &mut emit)
            .await
            .unwrap();
        assert!(started.elapsed() > Duration::from_millis(180));
        assert_eq!(fs::metadata(destination).unwrap().len(), total_size as u64);
        server.join().unwrap();
    }

    struct StalledDownloadServer {
        address: std::net::SocketAddr,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        worker: Option<std::thread::JoinHandle<bool>>,
    }

    impl StalledDownloadServer {
        fn start() -> Self {
            use std::{
                io::{ErrorKind, Read, Write},
                net::TcpListener,
                sync::{Arc, atomic::AtomicBool},
                thread,
            };
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let address = listener.local_addr().unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let worker_stop = Arc::clone(&stop);
            let (ready_sender, ready_receiver) = std::sync::mpsc::channel();
            let worker = thread::spawn(move || {
                if ready_sender.send(()).is_err() {
                    return false;
                }
                let Some(mut stream) = crate::test_fixture::phase("stalled-server accept", || {
                    while !worker_stop.load(std::sync::atomic::Ordering::Acquire) {
                        match listener.accept() {
                            Ok((stream, _)) => return Some(stream),
                            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(5));
                            }
                            Err(error) => panic!("stalled fixture accept failed: {error}"),
                        }
                    }
                    None
                }) else {
                    return false;
                };
                stream.set_nonblocking(true).unwrap();
                let mut request = [0_u8; 1024];
                let request_received = crate::test_fixture::phase("stalled-server request", || {
                    while !worker_stop.load(std::sync::atomic::Ordering::Acquire) {
                        match stream.read(&mut request) {
                            Ok(0) => return false,
                            Ok(_) => return true,
                            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(5));
                            }
                            Err(error) => panic!("stalled fixture request failed: {error}"),
                        }
                    }
                    false
                });
                if !request_received {
                    return false;
                }
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                if stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nx")
                    .and_then(|()| stream.flush())
                    .is_err()
                {
                    return false;
                }
                // Retain the original deliberate gap, then keep the connection
                // open until the client finishes. A fixture-imposed EOF cannot
                // silently substitute for the client's read-idle timeout.
                thread::sleep(Duration::from_millis(180));
                let deadline = std::time::Instant::now() + Duration::from_secs(2);
                while !worker_stop.load(std::sync::atomic::Ordering::Acquire) {
                    if std::time::Instant::now() >= deadline {
                        return false;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                true
            });
            let server = Self {
                address,
                stop,
                worker: Some(worker),
            };
            crate::test_fixture::phase("stalled-server ready", || {
                ready_receiver.recv_timeout(Duration::from_secs(2))
            })
            .expect("the owned fixture server did not become ready");
            server
        }

        fn finish(mut self) -> bool {
            self.stop.store(true, std::sync::atomic::Ordering::Release);
            crate::test_fixture::phase("stalled-server join", || self.worker.take().unwrap().join())
                .unwrap()
        }
    }

    impl Drop for StalledDownloadServer {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Release);
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    #[tokio::test]
    async fn streaming_download_fails_after_a_read_idle_stall() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        // Reqwest's read timer also covers connection/header admission. Keep
        // the connect bound, allow measured loopback admission margin, and
        // prove the body received a byte before the full idle interval elapsed.
        let read_idle_timeout = Duration::from_millis(250);
        let installer =
            Installer::with_network_bounds(library, Duration::from_millis(50), read_idle_timeout)
                .unwrap();
        let server = StalledDownloadServer::start();
        let asset = ReleaseAsset {
            name: "stalled.zip".into(),
            url: format!("http://{}/stalled.zip", server.address),
            size: 2,
            sha256: "a".repeat(64),
        };
        let operation = OperationCoordinator::new("download", None);
        let mut emit = |_| {};
        let destination = temporary.path().join("stalled.download");
        let download_started = std::time::Instant::now();
        let error = installer
            .download(&asset, &destination, &operation, &mut emit)
            .await
            .unwrap_err();
        let download_elapsed = download_started.elapsed();
        eprintln!("fixture download error after {download_elapsed:?}: {error:?}");
        let partial_body_sent = server.finish();
        assert_eq!(error.code, crate::ErrorCode::Network);
        assert!(
            download_elapsed >= read_idle_timeout,
            "the received partial body must reach the full read-idle interval"
        );
        assert!(
            partial_body_sent,
            "the fixture never reached a partial-body read-idle stall"
        );
        assert_eq!(
            fs::read(destination).unwrap(),
            b"x",
            "the client must have received the partial body"
        );
    }

    #[tokio::test]
    async fn streaming_download_client_error_before_connection_quiesces_the_fixture() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let installer = Installer::with_network_bounds(
            library,
            Duration::from_millis(50),
            Duration::from_millis(50),
        )
        .unwrap();
        let server = StalledDownloadServer::start();
        let asset = ReleaseAsset {
            name: "invalid-url.zip".into(),
            url: "http://[invalid".into(),
            size: 2,
            sha256: "a".repeat(64),
        };
        let operation = OperationCoordinator::new("download", None);
        let mut emit = |_| {};
        let error = installer
            .download(
                &asset,
                &temporary.path().join("invalid.download"),
                &operation,
                &mut emit,
            )
            .await
            .unwrap_err();
        eprintln!("synthetic client error before connection: {:?}", error.code);
        let partial_body_sent = server.finish();
        assert_eq!(error.code, crate::ErrorCode::Network);
        assert!(
            !partial_body_sent,
            "invalid URL must not reach the fixture listener"
        );
    }

    #[tokio::test]
    async fn failed_download_cleans_staging_for_a_retry() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request);
            stream
                .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
        });

        let temporary = tempfile::tempdir().unwrap();
        let library = Library::open(temporary.path().join("library")).unwrap();
        let installer = Installer::new(library.clone()).unwrap();
        let request = InstallRequest {
            port_id: "sample".into(),
            output_root: library.versions_dir().join("sample"),
            release: ResolvedRelease {
                version: "v1".into(),
                channel: crate::ReleaseChannel::Stable,
                published_at: None,
                asset: crate::ReleaseAsset {
                    name: "sample.zip".into(),
                    url: format!("http://{address}/sample.zip"),
                    size: 1,
                    sha256: "0".repeat(64),
                },
                uploader_continuity: None,
            },
            activate: true,
            managed: None,
            qualification: InstallQualification::test("sample-game.exe"),
        };

        let operation = OperationCoordinator::new("install", None);
        let error = installer
            .install(request, &operation, |_| {})
            .await
            .unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::Network);
        server.join().unwrap();
        assert_eq!(fs::read_dir(library.staging_dir()).unwrap().count(), 0);
    }

    async fn assert_failed_install_cleanup_recovery(
        cleanup_point: LifecycleFaultPoint,
        staging_survives_failure: bool,
    ) {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };

        let temporary = tempfile::tempdir().unwrap();
        let archive_path = temporary.path().join("test.zip");
        let archive = File::create(&archive_path).unwrap();
        let mut writer = zip::ZipWriter::new(archive);
        writer
            .start_file("sample-game.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"verified executable").unwrap();
        writer.finish().unwrap();
        let archive_bytes = fs::read(&archive_path).unwrap();
        let sha256 = hex::encode(Sha256::digest(&archive_bytes));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let response_bytes = archive_bytes.clone();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response_bytes.len()
            )
            .unwrap();
            stream.write_all(&response_bytes).unwrap();
        });
        let library = Library::open(temporary.path().join("library")).unwrap();
        let installer = Installer::with_faults(
            library.clone(),
            Arc::new(FailSequence {
                points: Mutex::new(vec![
                    LifecycleFaultPoint::InstallReadyToPublish,
                    cleanup_point,
                ]),
            }),
        )
        .unwrap();
        let operation = OperationCoordinator::new("install", None);
        let operation_id = operation.operation_id().to_owned();
        let request = InstallRequest {
            port_id: "sample".into(),
            output_root: library.versions_dir().join("sample"),
            release: ResolvedRelease {
                version: "v1".into(),
                channel: crate::ReleaseChannel::Stable,
                published_at: None,
                asset: crate::ReleaseAsset {
                    name: "test.zip".into(),
                    url: format!("http://{address}/test.zip"),
                    size: archive_bytes.len() as u64,
                    sha256,
                },
                uploader_continuity: None,
            },
            activate: true,
            managed: None,
            qualification: InstallQualification::test("sample-game.exe"),
        };

        let error = installer
            .install(request, &operation, |_| {})
            .await
            .unwrap_err();
        server.join().unwrap();
        assert_eq!(error.details.get("operation_id"), Some(&operation_id));
        assert_eq!(
            error.details.get("cleanup_state").map(String::as_str),
            Some("recovery_required")
        );
        let retained = OperationStore::new(library.clone()).all().unwrap();
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].id, operation_id);
        assert_eq!(retained[0].phase, LifecyclePhase::CleanupPending);
        assert!(retained[0].install.is_none());
        assert!(
            retained[0]
                .last_error
                .as_deref()
                .unwrap()
                .contains("InstallReadyToPublish")
        );
        let staging = retained[0].paths.staging.clone().unwrap();
        assert_eq!(staging.exists(), staging_survives_failure);

        let retry = crate::PortcoveService::with_faults(
            library.clone(),
            Arc::new(FailOnce {
                point: cleanup_point,
                fired: AtomicBool::new(false),
            }),
        )
        .unwrap();
        retry.recover_lifecycle_operations_for_test().unwrap();
        let retained_after_retry = OperationStore::new(library.clone()).all().unwrap();
        assert_eq!(retained_after_retry.len(), 1);
        let retry_error = retained_after_retry[0].last_error.as_deref().unwrap();
        assert!(retry_error.contains("InstallReadyToPublish"));
        assert!(retry_error.contains("cleanup retry failed"));
        assert_eq!(staging.exists(), staging_survives_failure);

        crate::database::connect(library.root())
            .unwrap()
            .execute(
                "UPDATE lifecycle_operations SET updated_at=1 WHERE id=?1",
                [&operation_id],
            )
            .unwrap();
        let same_retry = crate::PortcoveService::with_faults(
            library.clone(),
            Arc::new(FailOnce {
                point: cleanup_point,
                fired: AtomicBool::new(false),
            }),
        )
        .unwrap();
        same_retry.recover_lifecycle_operations_for_test().unwrap();
        let unchanged = OperationStore::new(library.clone())
            .get(&operation_id)
            .unwrap()
            .unwrap();
        assert_eq!(unchanged.last_error.as_deref(), Some(retry_error));
        assert_eq!(
            unchanged.updated_at, 1,
            "identical retry must not rewrite the journal"
        );

        let changed_retry = crate::PortcoveService::with_faults(
            library.clone(),
            Arc::new(FailWithMessage {
                point: cleanup_point,
                message: "different retry cause",
            }),
        )
        .unwrap();
        changed_retry
            .recover_lifecycle_operations_for_test()
            .unwrap();
        let changed = OperationStore::new(library.clone())
            .get(&operation_id)
            .unwrap()
            .unwrap();
        let changed_error = changed.last_error.as_deref().unwrap();
        assert!(changed_error.contains("InstallReadyToPublish"));
        assert!(changed_error.ends_with("different retry cause"));
        assert_eq!(changed_error.matches("cleanup retry failed").count(), 1);

        crate::PortcoveService::new(library.clone()).unwrap();
        assert!(!staging.exists());
        assert!(OperationStore::new(library).all().unwrap().is_empty());
    }

    #[tokio::test]
    async fn failed_private_install_cleanup_is_retained_and_retried_on_restart() {
        assert_failed_install_cleanup_recovery(LifecycleFaultPoint::InstallPrivateCleanup, true)
            .await;
    }

    #[tokio::test]
    async fn failed_private_install_journal_retirement_is_retried_on_restart() {
        assert_failed_install_cleanup_recovery(
            LifecycleFaultPoint::InstallPrivateCleanupJournalRemoval,
            false,
        )
        .await;
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn cvlod_legacy_publication_and_recovery_preserve_untracked_cleanup() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };
        for interrupted in [false, true] {
            let temporary = tempfile::tempdir().unwrap();
            let archive_path = temporary.path().join("legacy.zip");
            let mut writer = zip::ZipWriter::new(File::create(&archive_path).unwrap());
            writer
                .start_file("sample-game.exe", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"verified legacy fixture").unwrap();
            writer.finish().unwrap();
            let archive_bytes = fs::read(&archive_path).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let address = listener.local_addr().unwrap();
            let response = archive_bytes.clone();
            let stopped = Arc::new(AtomicBool::new(false));
            let server_stop = Arc::clone(&stopped);
            let server = thread::spawn(move || {
                let (mut stream, _) = loop {
                    if server_stop.load(Ordering::Acquire) {
                        return false;
                    }
                    match listener.accept() {
                        Ok(connection) => break connection,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("legacy fixture accept failed: {error}"),
                    }
                };
                // Windows inherits the listener's nonblocking socket mode.
                // Wait for the actual bounded request before replying/closing.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let deadline = std::time::Instant::now() + Duration::from_secs(2);
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    assert!(request.len() < 4096, "legacy fixture request header limit");
                    let remaining = deadline
                        .checked_duration_since(std::time::Instant::now())
                        .expect("legacy fixture request deadline");
                    stream.set_read_timeout(Some(remaining)).unwrap();
                    let mut byte = [0];
                    stream
                        .read_exact(&mut byte)
                        .expect("legacy fixture complete request headers");
                    request.push(byte[0]);
                }
                assert!(request.starts_with(b"GET /legacy.zip HTTP/1.1\r\n"));
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    response.len()
                )
                .unwrap();
                stream.write_all(&response).unwrap();
                true
            });
            let library = Library::open(temporary.path().join("library")).unwrap();
            let installer = if interrupted {
                Installer::with_faults(
                    library.clone(),
                    Arc::new(FailOnce {
                        point: LifecycleFaultPoint::InstallMetadataCommitted,
                        fired: AtomicBool::new(false),
                    }),
                )
                .unwrap()
            } else {
                Installer::new(library.clone()).unwrap()
            };
            let request = InstallRequest {
                port_id: "cvlod-recomp".into(),
                output_root: library.versions_dir().join("cvlod-recomp"),
                release: ResolvedRelease {
                    version: "legacy-fixture".into(),
                    channel: crate::ReleaseChannel::Stable,
                    published_at: None,
                    asset: crate::ReleaseAsset {
                        name: "legacy.zip".into(),
                        url: format!("http://{address}/legacy.zip"),
                        size: archive_bytes.len() as u64,
                        sha256: hex::encode(Sha256::digest(&archive_bytes)),
                    },
                    uploader_continuity: None,
                },
                activate: true,
                managed: None,
                qualification: InstallQualification::test_for_port(
                    "cvlod-recomp",
                    "sample-game.exe",
                ),
            };
            let result = installer
                .install(request, &OperationCoordinator::new("install", None), |_| {})
                .await;
            stopped.store(true, Ordering::Release);
            assert!(
                server.join().unwrap(),
                "legacy request was not served: {result:?}"
            );
            let store = OperationStore::new(library.clone());
            if interrupted {
                assert!(
                    result
                        .unwrap_err()
                        .message
                        .contains("injected lifecycle failure")
                );
                let retained = store.all().unwrap();
                assert_eq!(retained.len(), 1);
                assert_eq!(retained[0].phase, LifecyclePhase::MetadataCommitted);
                assert_eq!(retained[0].preparation_process_quiesced, None);
                crate::PortcoveService::new(library.clone()).unwrap();
            } else {
                assert!(result.unwrap().verified);
            }
            assert!(store.all().unwrap().is_empty());
            assert_eq!(fs::read_dir(library.staging_dir()).unwrap().count(), 0);
            let install = library
                .install_by_version("cvlod-recomp", "legacy-fixture")
                .unwrap()
                .unwrap();
            assert_eq!(
                fs::read(install.path.join("sample-game.exe")).unwrap(),
                b"verified legacy fixture"
            );
            assert!(
                Installer::new(library.clone())
                    .unwrap()
                    .verify(&install)
                    .unwrap()
                    .valid
            );
            assert_eq!(fs::read(&archive_path).unwrap(), archive_bytes);
        }
    }

    async fn assert_external_install_recovery(point: LifecycleFaultPoint) {
        assert_external_install_destination_recovery(point, None).await;
    }

    async fn assert_external_install_destination_recovery(
        point: LifecycleFaultPoint,
        destination_case: Option<(LifecyclePhase, bool)>,
    ) {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };

        let temporary = tempfile::tempdir().unwrap();
        let archive_path = temporary.path().join("test.zip");
        let archive = File::create(&archive_path).unwrap();
        let mut writer = zip::ZipWriter::new(archive);
        writer
            .start_file("sample-game.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"verified executable").unwrap();
        writer.finish().unwrap();
        let archive_bytes = fs::read(&archive_path).unwrap();
        let sha256 = hex::encode(Sha256::digest(&archive_bytes));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let response_bytes = archive_bytes.clone();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response_bytes.len()
            )
            .unwrap();
            stream.write_all(&response_bytes).unwrap();
        });
        let library = Library::open(temporary.path().join("library")).unwrap();
        let output_root = temporary.path().join("external-output");
        let installer = Installer::with_faults(
            library.clone(),
            Arc::new(FailOnce {
                point,
                fired: AtomicBool::new(false),
            }),
        )
        .unwrap();
        let operation = OperationCoordinator::new("install", None);
        let request = InstallRequest {
            port_id: "sample".into(),
            output_root: output_root.clone(),
            release: ResolvedRelease {
                version: "v1".into(),
                channel: crate::ReleaseChannel::Stable,
                published_at: None,
                asset: crate::ReleaseAsset {
                    name: "test.zip".into(),
                    url: format!("http://{address}/test.zip"),
                    size: archive_bytes.len() as u64,
                    sha256,
                },
                uploader_continuity: None,
            },
            activate: true,
            managed: None,
            qualification: InstallQualification::test("sample-game.exe"),
        };

        let error = installer
            .install(request, &operation, |_| {})
            .await
            .unwrap_err();
        assert!(error.message.contains("injected lifecycle failure"));
        server.join().unwrap();

        if let Some((phase, omitted)) = destination_case {
            let store = OperationStore::new(library.clone());
            let mut journal = store.all().unwrap().pop().unwrap();
            let destination = journal.paths.final_path.clone().unwrap();
            let staging = journal.paths.staging.clone().unwrap();
            let private = staging.join("destination-sentinel");
            fs::write(&private, b"private install evidence").unwrap();
            let unrelated = temporary.path().join("unrelated-destination");
            fs::create_dir_all(&unrelated).unwrap();
            fs::write(unrelated.join("sentinel"), b"unrelated original").unwrap();
            let payload = fs::read(staging.join("payload/sample-game.exe")).ok();
            let published = fs::read(destination.join("sample-game.exe")).ok();
            let registered = serde_json::to_vec(&library.all_installs().unwrap()).unwrap();
            journal.phase = phase;
            journal.paths.final_path = (!omitted).then(|| unrelated.clone());
            store.put(&mut journal).unwrap();
            if !omitted {
                crate::PortcoveService::new(library.clone()).unwrap();
                let retained = store.get(&journal.id).unwrap().unwrap();
                assert_eq!(retained.phase, phase);
                assert_eq!(retained.paths.final_path, Some(unrelated.clone()));
                assert_eq!(
                    serde_json::to_vec(&retained.install).unwrap(),
                    serde_json::to_vec(&journal.install).unwrap()
                );
                assert!(retained.last_error.unwrap().contains("journal destination"));
                assert_eq!(fs::read(&private).unwrap(), b"private install evidence");
                assert_eq!(
                    fs::read(staging.join("payload/sample-game.exe")).ok(),
                    payload
                );
                assert_eq!(
                    fs::read(destination.join("sample-game.exe")).ok(),
                    published
                );
                assert_eq!(
                    serde_json::to_vec(&library.all_installs().unwrap()).unwrap(),
                    registered
                );
                assert_eq!(fs::read(&archive_path).unwrap(), archive_bytes);
                journal = store.get(&journal.id).unwrap().unwrap();
                journal.paths.final_path = Some(destination);
                store.put(&mut journal).unwrap();
            }
            crate::PortcoveService::new(library.clone()).unwrap();
            assert!(!staging.exists());
            assert_eq!(
                fs::read(unrelated.join("sentinel")).unwrap(),
                b"unrelated original"
            );
        }

        crate::PortcoveService::new(library.clone()).unwrap();
        let install = library.install_by_version("sample", "v1").unwrap().unwrap();
        assert_eq!(
            install.path.parent(),
            Some(fs::canonicalize(&output_root).unwrap().as_path())
        );
        assert!(install.path.join("sample-game.exe").is_file());
        assert!(output_root.join(".portcove-game-output.json").is_file());
        assert!(OperationStore::new(library).all().unwrap().is_empty());
    }

    #[tokio::test]
    async fn external_install_recovery_retains_contradictory_destinations() {
        for (point, phase) in [
            (
                LifecycleFaultPoint::InstallPrepared,
                LifecyclePhase::Prepared,
            ),
            (
                LifecycleFaultPoint::InstallPublished,
                LifecyclePhase::PayloadPublished,
            ),
            (
                LifecycleFaultPoint::InstallMetadataCommitted,
                LifecyclePhase::MetadataCommitted,
            ),
            (
                LifecycleFaultPoint::InstallMetadataCommitted,
                LifecyclePhase::CleanupPending,
            ),
        ] {
            assert_external_install_destination_recovery(point, Some((phase, false))).await;
        }
    }

    #[tokio::test]
    async fn external_install_recovery_preserves_omitted_destination_compatibility() {
        for (point, phase) in [
            (
                LifecycleFaultPoint::InstallPublished,
                LifecyclePhase::PayloadPublished,
            ),
            (
                LifecycleFaultPoint::InstallMetadataCommitted,
                LifecyclePhase::CleanupPending,
            ),
        ] {
            assert_external_install_destination_recovery(point, Some((phase, true))).await;
        }
    }

    #[tokio::test]
    async fn external_install_recovers_after_prepared() {
        assert_external_install_recovery(LifecycleFaultPoint::InstallPrepared).await;
    }

    #[tokio::test]
    async fn external_install_recovers_after_published() {
        assert_external_install_recovery(LifecycleFaultPoint::InstallPublished).await;
    }

    #[tokio::test]
    async fn external_install_recovers_after_metadata_committed() {
        assert_external_install_recovery(LifecycleFaultPoint::InstallMetadataCommitted).await;
    }
}
