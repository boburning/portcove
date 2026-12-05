use std::{
    collections::{BTreeMap, HashSet},
    path::{Component, Path},
    sync::Arc,
};

use crate::{
    AdapterKind, CatalogDocument, LaunchDiscChoice, PortDefinition, PortcoveError, ReleaseChannel,
    ReleaseSource, Result, RuntimeSourceMaterialization, SourceKind, SourceProfile,
};

mod identity_index;
pub(crate) mod listings;
pub use listings::MAX_LISTING_DIRECTORY_TEXT_BYTES;

pub(crate) use identity_index::DocumentDigest;
use identity_index::Indexed;

pub(crate) fn validate_cover_collection(
    covers: Option<&[crate::IgdbArtwork]>,
    has_individual_cover: bool,
) -> Result<()> {
    if let Some(covers) = covers {
        if has_individual_cover || !(1..=4).contains(&covers.len()) {
            return Err(PortcoveError::usage(
                "a cover collection needs one to four members and no individual cover",
            ));
        }
        let mut games = HashSet::new();
        let mut records = HashSet::new();
        let mut images = HashSet::new();
        let mut digests = HashSet::new();
        if covers.iter().any(|cover| {
            !games.insert(cover.game_id)
                || !records.insert(cover.cover_id)
                || !images.insert(&cover.image_id)
                || !digests.insert(&cover.image_sha256)
        }) {
            return Err(PortcoveError::usage(
                "cover collection members must be distinct",
            ));
        }
    }
    Ok(())
}

// A `static` keeps one copy of the bytes; a `const` may be duplicated per use.
pub(crate) static EMBEDDED_CATALOG: &str = include_str!("../catalog/catalog.json");

/// How a port's source profile uses copier-header-optional SNES identities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SnesCopierHeaderUse {
    None,
    All,
    Mixed,
}

/// SHA-256 of the catalog compiled into this binary, before any listing merge.
pub(crate) fn embedded_catalog_sha256() -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(EMBEDDED_CATALOG.as_bytes()))
}

/// Inert declaration checks only; neither trust nor artifact/runtime acceptance.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct CatalogProposalInspection {
    pub format_version: u32,
    pub input_sha256: String,
    pub input_bytes: u64,
    pub catalog_schema: u32,
    pub ports: Vec<CatalogProposalPortInspection>,
    pub scope: &'static str,
}

#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct CatalogProposalPortInspection {
    pub port_id: String,
    pub definition_sha256: String,
    /// Canonical normalized definition identity used by observation projections.
    pub observation_definition_sha256: String,
    pub check: &'static str,
    /// Hashes declared records; evidence references remain unauthenticated.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub curated_record_sha256: std::collections::BTreeMap<crate::Platform, String>,
}

#[derive(Debug, Clone)]
struct RetainedDefinition {
    snapshot: Arc<crate::definition_projection::DefinitionSnapshot>,
    revision: u64,
    selection: Option<Arc<crate::DefinitionSelectionIdentity>>,
}

#[derive(Debug, Clone)]
pub struct Catalog {
    /// Each document carries its own identity index; see `identity_index`.
    document: Arc<Indexed<CatalogDocument>>,
    listings: Arc<Indexed<crate::CatalogListingDocument>>,
    /// A retained execution-intent envelope, never an operational definition.
    user_selected_listing: bool,
    /// Signed current-format rows that explicitly have no cover to display.
    cover_assignments: Arc<HashSet<String>>,
    /// Local workspace aliases keyed by the retained registration's operation ID.
    pub(crate) personal_canonical_ports: Arc<BTreeMap<String, String>>,
    retained_definitions: Arc<BTreeMap<String, RetainedDefinition>>,
}

/// Share the observation contract without changing legacy proposal receipt hashes.
pub(crate) fn observation_definition_sha256(port: &PortDefinition) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut canonical = serde_json::to_value(port)?;
    canonical.sort_all_objects();
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(&canonical)?)))
}

fn check_repository_original_game_title(port: &PortDefinition) -> Result<()> {
    if !port
        .presentation
        .as_ref()
        .and_then(|presentation| presentation.original_game_title.as_ref())
        .is_some_and(|title| !title.is_empty())
    {
        return Err(PortcoveError::verification(format!(
            "{}: the repository catalog requires an original game title",
            port.id
        )));
    }
    Ok(())
}

fn check_repository_summary(port: &PortDefinition) -> Result<()> {
    if !port.summary.ends_with('.') {
        return Err(PortcoveError::verification(format!(
            "{}: the catalog summary must end with a period",
            port.id
        )));
    }
    let summary = format!(" {} ", port.summary.to_ascii_lowercase());
    if let Some(term) = [
        "opt-in",
        " beta ",
        " rolling ",
        " portable ",
        " managed ",
        " verified ",
        " checksum",
        " release",
    ]
    .into_iter()
    .find(|term| summary.contains(term))
    {
        return Err(PortcoveError::verification(format!(
            "{}: keep '{}' in the structured catalog fields and describe the player outcome in the summary",
            port.id,
            term.trim()
        )));
    }
    Ok(())
}

#[cfg(test)]
impl Catalog {
    /// The same catalog with one descriptive listing replaced by id.
    pub(crate) fn with_listing_for_test(&self, listing: crate::PortListing) -> Self {
        let mut document = (**self.listings).clone();
        let row = document
            .listings
            .iter_mut()
            .find(|row| row.id == listing.id)
            .expect("the replaced listing exists");
        *row = listing;
        Self {
            listings: Arc::new(Indexed::new(document)),
            ..self.clone()
        }
    }
}

impl Catalog {
    #[cfg(test)]
    pub(crate) fn assert_generated_registration(&self, id: &str) -> bool {
        static GENERATED: std::sync::OnceLock<HashSet<String>> = std::sync::OnceLock::new();
        let ids = GENERATED.get_or_init(|| {
            let table: serde_json::Value = serde_json::from_str(include_str!(
                "../catalog/generated-registration.generated.json"
            ))
            .unwrap();
            table["enrollments"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["port_id"].as_str().unwrap().to_owned())
                .collect()
        });
        if !ids.contains(id) {
            return false;
        }
        let port = self.port(id).unwrap();
        assert_eq!(
            port.adapter,
            crate::AdapterKind::StagedSourcePortable,
            "{id}"
        );
        assert_eq!(
            port.release.provider,
            crate::ReleaseSource::UserPrepared,
            "{id}"
        );
        let presentation = port.presentation.as_ref().unwrap();
        assert_eq!(
            presentation.installation_method,
            crate::InstallationMethod::UserPreparedRuntime,
            "{id}"
        );
        assert_eq!(
            presentation.saves_and_settings,
            crate::SavesAndSettingsBehavior::ExternalUserOwned,
            "{id}"
        );
        assert!(!port.platforms.is_empty(), "{id}");
        assert_eq!(
            port.release.user_prepared.len(),
            port.platforms.len(),
            "{id}"
        );
        for platform in &port.platforms {
            let spec = &port.release.user_prepared[platform];
            assert_eq!(
                spec.trust,
                crate::ExternalRuntimeTrust::UserSelected,
                "{id}"
            );
            assert!(
                spec.archive_name.is_empty() && spec.archive_sha256.is_empty(),
                "{id}"
            );
            assert_eq!(spec.archive_size, 0, "{id}");
            assert!(spec.executable.is_empty(), "{id}");
        }
        true
    }

    /// Reuse the ordinary validator on one bounded input, without opening a
    /// library, resolving releases, executing a template or establishing trust.
    pub fn inspect_proposal(path: &Path) -> Result<CatalogProposalInspection> {
        Self::inspect_proposal_inner(path, false)
    }

    /// Also apply the repository's original game title and summary conventions.
    pub fn inspect_repository_proposal(path: &Path) -> Result<CatalogProposalInspection> {
        Self::inspect_proposal_inner(path, true)
    }

    fn inspect_proposal_inner(
        path: &Path,
        repository_authoring: bool,
    ) -> Result<CatalogProposalInspection> {
        use sha2::{Digest, Sha256};
        // A proposal can be the complete generated catalog, so it shares the
        // catalog read bound rather than a smaller fixed one.
        let bytes = crate::path::read_bounded_regular(
            path,
            crate::signed_catalog::MAX_CATALOG_BYTES as u64,
        )?;
        let _: crate::definition_entry::strict_json::UniqueValue = serde_json::from_slice(&bytes)?;
        let value = std::str::from_utf8(&bytes)
            .map_err(|_| PortcoveError::usage("catalog proposal must be valid UTF-8"))?;
        let catalog = Self::from_json(value)?;
        let ports = catalog
            .ports()
            .iter()
            .map(|port| {
                crate::package_layout::validate(port)?;
                if repository_authoring {
                    check_repository_original_game_title(port)?;
                    check_repository_summary(port)?;
                }
                Ok(CatalogProposalPortInspection {
                    port_id: port.id.clone(),
                    definition_sha256: hex::encode(Sha256::digest(serde_json::to_vec(port)?)),
                    observation_definition_sha256: observation_definition_sha256(port)?,
                    check: "catalog-declared-contract-validation",
                    curated_record_sha256: port
                        .release
                        .curated
                        .iter()
                        .map(|(platform, record)| {
                            Ok((
                                *platform,
                                hex::encode(Sha256::digest(serde_json::to_vec(record)?)),
                            ))
                        })
                        .collect::<Result<_>>()?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(CatalogProposalInspection {
            format_version: 1,
            input_sha256: hex::encode(Sha256::digest(&bytes)),
            input_bytes: bytes.len() as u64,
            catalog_schema: catalog.document().schema_version,
            ports,
            scope: if repository_authoring {
                "inert-catalog-declarations; repository-summary-policy; repository-original-game-title-policy; no trust, acquisition, runtime or publication acceptance"
            } else {
                "inert-catalog-declarations; no trust, acquisition, runtime or publication acceptance"
            },
        })
    }

    pub fn embedded() -> Result<Self> {
        #[cfg(test)]
        if let Some(catalog) = crate::scaling_profile_tests::embedded_override() {
            return Ok(catalog);
        }
        #[cfg(feature = "qualification-fixtures")]
        if let Some(path) = std::env::var_os("PORTCOVE_QUALIFICATION_CATALOG") {
            return Self::read_qualification_catalog(Path::new(&path));
        }
        // The bundled bytes never change within a process, and `Catalog` shares
        // its documents behind `Arc`, so parse and validate them once. A
        // failure is not cached: the uncached path reproduces the typed error.
        static EMBEDDED: std::sync::LazyLock<Option<Catalog>> =
            std::sync::LazyLock::new(|| Catalog::parse_embedded().ok());
        match EMBEDDED.as_ref() {
            Some(catalog) => Ok(catalog.clone()),
            None => Self::parse_embedded(),
        }
    }

    /// Qualification catalogs extend the complete generated catalog, so they
    /// share its supported read bound rather than a smaller fixed one.
    #[cfg(feature = "qualification-fixtures")]
    fn read_qualification_catalog(path: &Path) -> Result<Self> {
        if !path.is_absolute() {
            return Err(PortcoveError::usage(
                "qualification catalog path must be absolute",
            ));
        }
        let bytes = crate::path::read_bounded_regular(
            path,
            crate::signed_catalog::MAX_CATALOG_BYTES as u64,
        )?;
        let value = std::str::from_utf8(&bytes)
            .map_err(|_| PortcoveError::usage("qualification catalog must be valid UTF-8"))?;
        Self::from_json(value)
    }

    fn parse_embedded() -> Result<Self> {
        Self::from_json(EMBEDDED_CATALOG)?.with_embedded_listings()
    }

    pub fn from_json(value: &str) -> Result<Self> {
        Self::from_document(serde_json::from_str(value)?)
    }

    pub(crate) fn from_document(document: CatalogDocument) -> Result<Self> {
        Self::from_indexed_document(document, None, None)
    }

    pub(crate) fn from_indexed_document(
        mut document: CatalogDocument,
        selected: Option<&str>,
        retained: Option<&Catalog>,
    ) -> Result<Self> {
        for port in document
            .ports
            .iter()
            .filter(|port| port.release.provider == ReleaseSource::ReviewedForge)
        {
            let retained_selection = retained.is_some_and(|baseline| {
                baseline.definition_snapshot(&port.id).is_some()
                    && baseline.port(&port.id).is_ok_and(|previous| {
                        serde_json::to_vec(previous).ok().is_some_and(|bytes| {
                            serde_json::to_vec(port).is_ok_and(|candidate| candidate == bytes)
                        })
                    })
            });
            if selected != Some(port.id.as_str()) && !retained_selection {
                return Err(crate::reviewed_forge::independent_admission_required());
            }
        }
        for port in document
            .ports
            .iter()
            .filter(|port| port.reviewed_launch_contract_v1.is_some())
        {
            let already_scoped = retained.is_some_and(|baseline| {
                baseline.definition_snapshot(&port.id).is_some()
                    && baseline.port(&port.id).is_ok_and(|previous| {
                        previous.reviewed_launch_contract_v1 == port.reviewed_launch_contract_v1
                    })
            });
            if selected != Some(port.id.as_str()) && !already_scoped {
                return Err(PortcoveError::unsupported(
                    "named package and launch declarations require a scoped indexed entry",
                ));
            }
            crate::reviewed_launch_contract::validate(port)?;
        }
        for port in document
            .ports
            .iter()
            .filter(|port| port.managed_runtime_applies_to.is_some())
        {
            let already_retained = retained.is_some_and(|baseline| {
                baseline.definition_snapshot(&port.id).is_some()
                    && baseline.port(&port.id).is_ok_and(|previous| {
                        previous.managed_runtime_applies_to == port.managed_runtime_applies_to
                    })
            });
            if selected != Some(port.id.as_str()) && !already_retained {
                return Err(PortcoveError::unsupported(
                    "reviewed runtime compatibility artifacts require a scoped indexed entry",
                ));
            }
            crate::managed_runtime_policy::validate_applies_to(port)?;
        }
        match document.schema_version {
            1 => {
                if document.source_catalog.is_some() {
                    return Err(PortcoveError::usage(
                        "catalog schema 1 cannot contain schema-2 source authority",
                    ));
                }
            }
            2 | 3 => {
                let source_catalog = document.source_catalog.as_ref().ok_or_else(|| {
                    PortcoveError::usage("catalog schema 2 is missing source_catalog")
                })?;
                source_catalog.validate(document.ports.iter().map(|port| port.id.as_str()))?;
                for contract in source_catalog
                    .contracts
                    .iter()
                    .filter(|contract| !contract.n64_recomp_inputs_v1.is_empty())
                {
                    let port = document
                        .ports
                        .iter()
                        .find(|port| port.id == contract.port_id)
                        .ok_or_else(|| {
                            PortcoveError::usage("N64 release input references an unknown port")
                        })?;
                    if port.adapter != AdapterKind::N64RecompPortable
                        || port.source_profile.as_deref() != Some(contract.profile_id.as_str())
                        || !matches!(
                            port.runtime_source_materialization,
                            None | Some(RuntimeSourceMaterialization::N64BigEndian)
                        )
                        || port
                            .runtime_source_filename
                            .as_deref()
                            .is_none_or(|filename| {
                                !contract.n64_recomp_inputs_v1.iter().all(|input| {
                                    std::path::Path::new(filename)
                                        .file_name()
                                        .is_some_and(|name| {
                                            name == std::ffi::OsStr::new(&format!(
                                                "{}.z64",
                                                input.game_id
                                            ))
                                        })
                                })
                            })
                    {
                        return Err(PortcoveError::usage(
                            "N64 release input must bind the selected runtime's normalized game file",
                        ));
                    }
                    if contract.migrates_n64_legacy_admission()
                        && document.ports.iter().any(|dependent| {
                            dependent.bios_source_profile.as_deref() == Some(&contract.profile_id)
                                || (dependent.source_profile.as_deref()
                                    == Some(&contract.profile_id)
                                    && (dependent.adapter != AdapterKind::N64RecompPortable
                                        || !source_catalog.contracts.iter().any(|legacy| {
                                            legacy.port_id == dependent.id
                                                && legacy.profile_id == contract.profile_id
                                                && legacy.role == crate::PortSourceRole::Game
                                                && legacy.admission_mode
                                                    == crate::CatalogAdmissionMode::Enforced
                                                && !legacy.supported_variant_ids.is_empty()
                                                && legacy.validator_contract_id.is_none()
                                        })))
                        })
                    {
                        return Err(PortcoveError::usage(
                            "every consumer of a migrated N64 original must keep an enforced legacy game contract",
                        ));
                    }
                }
                let projection = source_catalog.compatibility_profiles()?;
                if !document.source_profiles.is_empty()
                    && serde_json::to_value(&document.source_profiles)?
                        != serde_json::to_value(&projection)?
                {
                    return Err(PortcoveError::conflict(
                        "schema-1 source_profiles disagree with schema-2 authority",
                    ));
                }
                document.source_profiles = projection;
            }
            version => {
                return Err(PortcoveError::unsupported(format!(
                    "catalog schema {version} is not supported"
                )));
            }
        }
        let mut listings = crate::CatalogListingDocument {
            format_version: 1,
            listings: document
                .ports
                .iter()
                .map(crate::PortListing::from)
                .collect(),
        };
        listings.promote_projected_format();
        let catalog = Self {
            listings: Arc::new(Indexed::new(listings)),
            user_selected_listing: false,
            cover_assignments: Arc::default(),
            personal_canonical_ports: Arc::default(),
            document: Arc::new(Indexed::new(document)),
            retained_definitions: Arc::default(),
        };
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn document(&self) -> &CatalogDocument {
        &self.document
    }

    /// Export the requested catalog shape without discarding guide reference text.
    pub fn export_document(&self, schema_version: u32) -> Result<CatalogDocument> {
        if self
            .ports()
            .iter()
            .any(|port| port.reviewed_launch_contract_v1.is_some())
        {
            return Err(PortcoveError::unsupported(
                "legacy catalog export cannot represent named package and launch declarations",
            ));
        }
        if self
            .ports()
            .iter()
            .any(|port| port.managed_runtime_applies_to.is_some())
        {
            return Err(PortcoveError::unsupported(
                "legacy catalog export cannot represent reviewed runtime compatibility artifacts",
            ));
        }
        if !matches!(schema_version, 1..=3) {
            return Err(PortcoveError::unsupported(
                "unsupported catalog export schema",
            ));
        }
        let mut document = CatalogDocument::clone(&self.document);
        document.schema_version = schema_version;
        if schema_version < 3 {
            for port in &mut document.ports {
                if let Some(guide) = port
                    .presentation
                    .as_mut()
                    .and_then(|value| value.manual_setup.as_mut())
                {
                    *guide = guide.legacy();
                }
            }
        }
        if schema_version == 1 {
            document.source_catalog = None;
        }
        Self::from_document(document.clone())?;
        Ok(document)
    }

    pub(crate) fn retain_definition_snapshot(
        &mut self,
        snapshot: Arc<crate::definition_projection::DefinitionSnapshot>,
        validated_revision: u64,
    ) {
        Arc::make_mut(&mut self.retained_definitions).insert(
            snapshot.port_id().into(),
            RetainedDefinition {
                snapshot,
                revision: validated_revision,
                selection: None,
            },
        );
    }

    /// Preserve compiled flags in the effective catalog while leaving the
    /// authenticated indexed snapshot bytes untouched.
    pub(crate) fn retain_embedded_file_patterns(
        &mut self,
        baseline: &Self,
        selected: &str,
    ) -> Result<()> {
        for compiled in baseline.ports().iter().filter(|port| {
            port.persistent_file_patterns
                .iter()
                .any(|pattern| pattern.allow_empty_middle)
        }) {
            if compiled.id == selected {
                return Err(PortcoveError::unsupported(
                    "a definition with embedded-only file patterns cannot be replaced by an indexed entry",
                ));
            }
            let Some(port) = Arc::make_mut(&mut self.document)
                .make_mut()
                .ports
                .iter_mut()
                .find(|port| port.id == compiled.id)
            else {
                continue;
            };
            for (pattern, compiled) in port
                .persistent_file_patterns
                .iter_mut()
                .zip(&compiled.persistent_file_patterns)
            {
                if pattern.prefix == compiled.prefix && pattern.suffix == compiled.suffix {
                    pattern.allow_empty_middle = compiled.allow_empty_middle;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn retain_unrelated_upstream_reviews(&mut self, baseline: &Self, selected: &str) {
        for port in &mut Arc::make_mut(&mut self.document).make_mut().ports {
            if port.id != selected
                && let Ok(original) = baseline.port(&port.id)
            {
                port.upstream_active_reviewed = original.upstream_active_reviewed;
            }
        }
    }

    /// Legacy full projections carry graph rows for unrelated ports without
    /// their loader bindings. Keep the bindings already present in the baseline.
    pub(crate) fn retain_unrelated_mod_loaders(&mut self, baseline: &Self, selected: &str) {
        for port in &mut Arc::make_mut(&mut self.document).make_mut().ports {
            if port.id != selected
                && let Ok(original) = baseline.port(&port.id)
            {
                port.mod_loader.clone_from(&original.mod_loader);
            }
        }
    }

    /// A definition's mod sources apply only to its own port. A projection
    /// cannot appoint, change or withdraw another port's sources, including
    /// a projection published before sources were catalog data.
    pub(crate) fn retain_unrelated_mod_sources(&mut self, baseline: &Self, selected: &str) {
        for port in &mut Arc::make_mut(&mut self.document).make_mut().ports {
            if port.id != selected
                && let Ok(original) = baseline.port(&port.id)
            {
                port.mod_sources.clone_from(&original.mod_sources);
            }
        }
    }

    /// A sibling projection cannot appoint or remove package-only settings.
    pub(crate) fn retain_unrelated_package_settings(&mut self, baseline: &Self, selected: &str) {
        for port in &mut Arc::make_mut(&mut self.document).make_mut().ports {
            if port.id != selected
                && let Ok(original) = baseline.port(&port.id)
                && original
                    .game_settings
                    .as_ref()
                    .is_some_and(crate::GameSettingsContract::package_only)
            {
                port.game_settings.clone_from(&original.game_settings);
            }
        }
    }

    pub(crate) fn hold_legacy_mod_provider(&mut self, port_id: &str) {
        let Some(index) = self.document.position(port_id) else {
            return;
        };
        // The floor fences both bundled and legacy scopes. Only the currently
        // admitted definition for this exact subject may appoint a scope again.
        let has_admitted_scope = self.ports()[index].mod_provider_bindings.is_some()
            && self.definition_selection(port_id).is_some();
        if !has_admitted_scope {
            Arc::make_mut(&mut self.document).make_mut().ports[index].legacy_mod_provider_held =
                true;
        }
    }

    pub(crate) fn definition_snapshot(
        &self,
        port_id: &str,
    ) -> Option<&crate::definition_projection::DefinitionSnapshot> {
        self.retained_definitions
            .get(port_id)
            .map(|value| value.snapshot.as_ref())
    }

    pub(crate) fn retain_definition_selection(
        &mut self,
        selection: Arc<crate::DefinitionSelectionIdentity>,
    ) -> Result<()> {
        let retained = Arc::make_mut(&mut self.retained_definitions)
            .get_mut(&selection.stable_id)
            .ok_or_else(|| {
                PortcoveError::state(
                    "definition admission provenance has no matching exact snapshot",
                )
            })?;
        selection.validate_projected_snapshot(&retained.snapshot, retained.revision)?;
        retained.selection = Some(selection);
        Ok(())
    }

    pub(crate) fn definition_selection(
        &self,
        port_id: &str,
    ) -> Option<&crate::DefinitionSelectionIdentity> {
        self.retained_definitions.get(port_id)?.selection.as_deref()
    }

    pub(crate) fn retain_independent_definition_selection(
        &mut self,
        selected: &Self,
        port_id: &str,
    ) -> Result<()> {
        let retained = selected.retained_definitions.get(port_id).ok_or_else(|| {
            PortcoveError::state("verified subject projection lost its exact selection")
        })?;
        Arc::make_mut(&mut self.retained_definitions).insert(port_id.into(), retained.clone());
        Ok(())
    }

    pub(crate) fn retain_cached_definition_selections(&mut self, effective: &Self) {
        self.retained_definitions = Arc::clone(&effective.retained_definitions);
    }

    /// The authoritative document's exact serialization without cloning it:
    /// schema-2 catalogs omit the derived schema-1 `source_profiles` projection.
    pub(crate) fn authoritative_view(&self) -> impl serde::Serialize + '_ {
        #[derive(serde::Serialize)]
        struct AuthoritativeView<'a> {
            schema_version: u32,
            #[serde(skip_serializing_if = "Option::is_none")]
            source_catalog: Option<&'a crate::SourceCatalog>,
            #[serde(skip_serializing_if = "<[_]>::is_empty")]
            source_profiles: &'a [SourceProfile],
            ports: &'a [PortDefinition],
        }
        // Exhaustive: a new document field must be placed in the view (and so
        // in the digest) before this compiles.
        let CatalogDocument {
            schema_version,
            source_catalog,
            source_profiles,
            ports,
        } = &**self.document;
        AuthoritativeView {
            schema_version: *schema_version,
            source_catalog: source_catalog.as_ref(),
            source_profiles: if source_catalog.is_some() {
                &[]
            } else {
                source_profiles
            },
            ports,
        }
    }

    /// SHA-256 and lengths of this revision's canonical serialization, computed
    /// once per document value and discarded with any change to it.
    pub(crate) fn document_digest(&self) -> Result<&DocumentDigest> {
        self.document.digest(|document| {
            use sha2::{Digest, Sha256};
            struct Writer(Sha256, usize);
            impl std::io::Write for Writer {
                fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                    self.0.update(bytes);
                    self.1 += bytes.len();
                    Ok(bytes.len())
                }
                fn flush(&mut self) -> std::io::Result<()> {
                    Ok(())
                }
            }
            let mut canonical = Writer(Sha256::new(), 0);
            serde_json::to_writer(&mut canonical, &self.authoritative_view())?;
            let document_bytes =
                if document.source_catalog.is_some() && !document.source_profiles.is_empty() {
                    let mut whole = Writer(Sha256::new(), 0);
                    serde_json::to_writer(&mut whole, document)?;
                    whole.1
                } else {
                    canonical.1
                };
            Ok(DocumentDigest {
                sha256: hex::encode(canonical.0.finalize()),
                canonical_bytes: canonical.1,
                document_bytes,
            })
        })
    }

    pub(crate) fn authoritative_document(&self) -> CatalogDocument {
        let mut document = CatalogDocument::clone(&self.document);
        if document.source_catalog.is_some() {
            document.source_profiles.clear();
        }
        document
    }

    pub fn ports(&self) -> &[PortDefinition] {
        &self.document.ports
    }

    pub fn source_catalog(&self) -> Option<&crate::SourceCatalog> {
        self.document.source_catalog.as_ref()
    }

    pub(crate) fn n64_legacy_migrations<'a>(
        &'a self,
        profile_id: &'a str,
    ) -> impl Iterator<Item = &'a crate::PortSourceContract> {
        self.source_catalog()
            .into_iter()
            .flat_map(|catalog| &catalog.contracts)
            .filter(move |contract| {
                contract.profile_id == profile_id && contract.migrates_n64_legacy_admission()
            })
    }

    pub fn reviewed_source_evidence_url(&self, evidence_id: &str) -> Result<&str> {
        self.source_catalog()
            .ok_or_else(|| PortcoveError::unsupported("source evidence requires catalog schema 2"))?
            .reviewed_evidence_url(evidence_id)
    }

    pub fn port(&self, id: &str) -> Result<&PortDefinition> {
        #[cfg(test)]
        crate::scaling_profile_tests::count_lookup(crate::scaling_profile_tests::Lookup::Port);
        self.document
            .position(id)
            .map(|index| &self.document.ports[index])
            .ok_or_else(|| PortcoveError::not_found(format!("unknown port id: {id}")))
    }

    pub fn source_profile(&self, id: &str) -> Result<&SourceProfile> {
        self.document
            .source_profiles
            .iter()
            .find(|profile| profile.id == id)
            .ok_or_else(|| PortcoveError::not_found(format!("unknown source profile: {id}")))
    }

    /// Each disc's one exact track count for a managed PS1 `psx-raw-set`
    /// route, in disc order; `None` for every other route.
    pub(crate) fn managed_psx_set_track_counts(&self, port: &PortDefinition) -> Option<Vec<u32>> {
        if port.adapter != AdapterKind::PsxRecompManaged
            || port.runtime_source_materialization != Some(RuntimeSourceMaterialization::PsxRawSet)
        {
            return None;
        }
        let profile = self.source_profile(port.source_profile.as_deref()?).ok()?;
        profile
            .disc
            .as_ref()?
            .discs
            .iter()
            .map(|disc| match disc.track_counts.as_slice() {
                [count] if *count >= 1 => Some(*count),
                _ => None,
            })
            .collect()
    }

    /// Whether the port's source profile identifies SNES dumps that may carry a
    /// copier header. Every active representation must then be of that kind, so
    /// one materialization fits every admitted file.
    pub(crate) fn snes_copier_header_profile(&self, port: &PortDefinition) -> SnesCopierHeaderUse {
        use crate::source_catalog::SourceRepresentationKind as Kind;
        let Some(profile_id) = port.source_profile.as_deref() else {
            return SnesCopierHeaderUse::None;
        };
        let representations = self
            .source_catalog()
            .into_iter()
            .flat_map(|catalog| &catalog.identities)
            .filter(|identity| identity.id == profile_id)
            .flat_map(|identity| &identity.variants)
            .filter(|variant| !variant.legacy_projection_only)
            .flat_map(|variant| &variant.representations)
            .collect::<Vec<_>>();
        let optional = representations
            .iter()
            .filter(|representation| {
                matches!(representation.kind, Kind::SnesCopierHeaderOptional { .. })
            })
            .count();
        match optional {
            0 => SnesCopierHeaderUse::None,
            count if count == representations.len() => SnesCopierHeaderUse::All,
            _ => SnesCopierHeaderUse::Mixed,
        }
    }

    /// A managed PS1 disc set with an audio track needs a reader that keeps
    /// every track; older readers refuse such a catalog only generically.
    pub(crate) fn requires_psx_multi_track_set(&self, port: &PortDefinition) -> bool {
        self.managed_psx_set_track_counts(port)
            .is_some_and(|counts| counts.iter().any(|count| *count > 1))
    }

    pub fn validate(&self) -> Result<()> {
        if !matches!(self.document.schema_version, 1..=3) {
            return Err(PortcoveError::unsupported(format!(
                "catalog schema {} is not supported",
                self.document.schema_version
            )));
        }
        let profile_ids: HashSet<&str> = self
            .document
            .source_profiles
            .iter()
            .map(|profile| profile.id.as_str())
            .collect();
        if profile_ids.len() != self.document.source_profiles.len() {
            return Err(PortcoveError::conflict("duplicate source profile id"));
        }
        for profile in &self.document.source_profiles {
            if profile.accepted_sha1.iter().any(|value| !is_sha1(value))
                || profile
                    .accepted_sha256
                    .iter()
                    .any(|value| !is_sha256(value))
            {
                return Err(PortcoveError::usage(format!(
                    "{} contains an invalid source digest",
                    profile.id
                )));
            }
            match profile.kind {
                SourceKind::File if profile.disc.is_some() || !profile.members.is_empty() => {
                    return Err(PortcoveError::usage(format!(
                        "{} declares set or disc identity for a file source",
                        profile.id
                    )));
                }
                SourceKind::FileSet | SourceKind::RelativeFileSet => {
                    let mut member_ids = HashSet::new();
                    let mut filenames = HashSet::new();
                    let valid_members = profile.disc.is_none()
                        && profile.accepted_extensions.is_empty()
                        && profile.accepted_sha1.is_empty()
                        && profile.accepted_sha256.is_empty()
                        && !profile.members.is_empty()
                        && profile.members.iter().all(|member| {
                            let valid_id = !member.id.is_empty()
                                && member.id.chars().all(|character| {
                                    character.is_ascii_lowercase()
                                        || character.is_ascii_digit()
                                        || character == '-'
                                });
                            let valid_filenames = !member.accepted_filenames.is_empty()
                                && member.accepted_filenames.iter().all(|filename| {
                                    (if profile.kind == SourceKind::RelativeFileSet {
                                        !filename.contains('\\')
                                            && crate::archive::validate_relative_path(
                                                filename, false,
                                            )
                                            .is_ok()
                                    } else {
                                        is_safe_basename(filename)
                                    }) && filenames.insert(filename.to_ascii_lowercase())
                                });
                            valid_id
                                && member_ids.insert(member.id.as_str())
                                && !member.label.trim().is_empty()
                                && valid_filenames
                                && (!member.accepted_sha1.is_empty()
                                    || !member.accepted_sha256.is_empty()
                                    || !member.accepted_crc32.is_empty())
                                && member.accepted_sha1.iter().all(|value| is_sha1(value))
                                && member.accepted_sha256.iter().all(|value| is_sha256(value))
                                && member.accepted_crc32.iter().all(|value| is_crc32(value))
                        });
                    if !valid_members {
                        return Err(PortcoveError::usage(format!(
                            "{} has an incomplete file-set identity",
                            profile.id
                        )));
                    }
                }
                SourceKind::GamecubeDisc => {
                    if profile.disc.is_some()
                        || !profile.members.is_empty()
                        || !profile
                            .accepted_extensions
                            .iter()
                            .any(|extension| extension.eq_ignore_ascii_case("iso"))
                        || (profile.accepted_sha1.is_empty() && profile.accepted_sha256.is_empty())
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} has an incomplete GameCube disc identity",
                            profile.id
                        )));
                    }
                }
                SourceKind::PsxDisc => {
                    let Some(disc) = &profile.disc else {
                        return Err(PortcoveError::usage(format!(
                            "{} is missing its PS1 disc identity",
                            profile.id
                        )));
                    };
                    let single_identity = !disc.track_counts.is_empty()
                        && !disc.track_counts.contains(&0)
                        && (!profile.accepted_sha1.is_empty()
                            || !profile.accepted_sha256.is_empty());
                    let disc_set_identity = disc.discs.len() >= 2
                        && disc.discs.iter().all(|entry| {
                            !entry.label.trim().is_empty()
                                && !entry.track_counts.is_empty()
                                && !entry.track_counts.contains(&0)
                                && (!entry.accepted_sha1.is_empty()
                                    || !entry.accepted_sha256.is_empty()
                                    || !entry.accepted_volume_ids.is_empty())
                                && entry.accepted_sha1.iter().all(|value| is_sha1(value))
                                && entry.accepted_sha256.iter().all(|value| is_sha256(value))
                                && entry.accepted_volume_ids.iter().all(|value| {
                                    !value.is_empty()
                                        && value.len() <= 32
                                        && value.chars().all(|character| {
                                            character.is_ascii_uppercase()
                                                || character.is_ascii_digit()
                                                || matches!(character, '_' | '-' | '.' | ' ')
                                        })
                                })
                        });
                    if !profile.members.is_empty()
                        || !profile
                            .accepted_extensions
                            .iter()
                            .any(|extension| extension.eq_ignore_ascii_case("chd"))
                        || (!single_identity && !disc_set_identity)
                        || (!disc.discs.is_empty() && !disc_set_identity)
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} has an incomplete PS1 disc identity",
                            profile.id
                        )));
                    }
                }
                SourceKind::UpstreamValidatedDisc => {
                    if profile.disc.is_some()
                        || !profile.members.is_empty()
                        || (!upstream_disc_has_extensions(profile, &["iso", "chd"])
                            && !upstream_disc_has_extensions(
                                profile,
                                &["iso", "gcm", "rvz", "wia", "gcz"],
                            ))
                        || !profile.accepted_sha1.is_empty()
                        || !profile.accepted_sha256.is_empty()
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} has an invalid upstream-validated disc contract",
                            profile.id
                        )));
                    }
                }
                SourceKind::File => {}
            }
        }
        let mut port_ids = HashSet::new();
        if let Some(sources) = &self.document.source_catalog {
            for contract in sources
                .contracts
                .iter()
                .filter(|c| c.release_policy.is_some())
            {
                let port = self.port(&contract.port_id)?;
                if port.archive_data_compatibility_v1.is_none()
                    || !crate::managed_runtime_policy::requires_provider_resolution(port)
                    || contract.role != crate::PortSourceRole::Game
                    || port.source_profile.as_deref() != Some(contract.profile_id.as_str())
                {
                    return Err(PortcoveError::usage(
                        "reusable source applicability requires its reviewed provider-bound managed integration",
                    ));
                }
            }
        }
        for port in &self.document.ports {
            if port.upstream_active_reviewed
                && port.upstream_status != crate::UpstreamStatus::Active
            {
                return Err(PortcoveError::usage(format!(
                    "{} declares a reviewed active project with an incompatible upstream status",
                    port.id
                )));
            }
            crate::profile_loader::validate(port)?;
            crate::provider_binding::validate(port)?;
            crate::mod_source::validate(port)?;
            crate::managed_runtime_policy::validate_exact_exclusions(port)?;
            crate::archive_data::validate(port)?;
            crate::native_temp::validate(port)?;
            crate::runtime::validate_linux_packaged_library(port)?;
            validate_portable_marker_file(port)?;
            validate_accepted_uploaders(port)?;
            port.release.validate_github_streams(&port.platforms)?;
            crate::ManagedPackageVariant::validate_explicit_choices(port)?;
            if port.release.grant_declared_executable
                && (!matches!(
                    port.adapter,
                    AdapterKind::NativePortable
                        | AdapterKind::LibultrashipPortable
                        | AdapterKind::GeneratedCache
                ) || !port
                    .platforms
                    .iter()
                    .any(|platform| crate::permissions::platform_requires_executable(*platform)))
            {
                return Err(PortcoveError::verification(format!(
                    "{} declares a declared-executable grant outside a Unix route of a supporting adapter",
                    port.id
                )));
            }
            if let Some(settings) = &port.game_settings {
                settings.validate_port(port)?;
            }
            let native_archive_release = matches!(
                port.release.provider,
                ReleaseSource::Github | ReleaseSource::ReviewedForge
            ) || (port.release.provider
                == ReleaseSource::DirectManifest
                && port.release.direct.values().all(|release| {
                    reqwest::Url::parse(&release.url).is_ok_and(|url| {
                        let path = url.path().to_ascii_lowercase();
                        [".zip", ".tar.gz", ".tgz"]
                            .iter()
                            .any(|suffix| path.ends_with(suffix))
                    })
                }));
            if port.adapter == AdapterKind::NativePortable
                && (!native_archive_release
                    || port.bios_source_profile.is_some()
                    || !port.bundled_runtime.is_empty()
                    || !port.release.managed_build.is_empty()
                    || port.runtime_source_materialization.is_some()
                    || port.runtime_source_filename.is_some()
                    || !port.runtime_mutable_paths.is_empty()
                    || !port.runtime_mutable_file_patterns.is_empty()
                    || !port.setup_executable_hints.is_empty()
                    || !port.setup_arguments.is_empty()
                    || port.source_environment.is_some()
                    || port.managed_shared_preferences.is_some()
                    || port.managed_initialization.is_some())
            {
                return Err(PortcoveError::usage(
                    "native portable packages require a GitHub or exactly pinned archive, reviewed executable/persistence paths and upstream-owned game setup; mutable runtimes and installers use the external route",
                ));
            }
            crate::preparation::source::validate_native(self, port)?;
            if port.id.is_empty()
                || !port.id.chars().all(|character| {
                    character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
                })
            {
                return Err(PortcoveError::usage(format!(
                    "invalid canonical port id: {}",
                    port.id
                )));
            }
            if !port_ids.insert(port.id.as_str()) {
                return Err(PortcoveError::conflict(format!(
                    "duplicate port id: {}",
                    port.id
                )));
            }
            if port.channels.is_empty() || port.platforms.is_empty() {
                return Err(PortcoveError::usage(format!(
                    "{} has no channels or platforms",
                    port.id
                )));
            }
            let user_selected = port.release.provider == ReleaseSource::UserPrepared
                && !port.release.user_prepared.is_empty()
                && port
                    .release
                    .user_prepared
                    .values()
                    .all(|runtime| runtime.trust == crate::ExternalRuntimeTrust::UserSelected);
            let executable_contract_is_valid = (user_selected
                && port.executable_hints.values().all(Vec::is_empty))
                || (port.executable_hints.len() == port.platforms.len()
                    && port.platforms.iter().all(|platform| {
                        let mut hints = HashSet::new();
                        port.executable_hints.get(platform).is_some_and(|values| {
                            !values.is_empty()
                                && values.iter().all(|value| {
                                    is_safe_executable_hint(value, *platform)
                                        && hints.insert(value.to_ascii_lowercase())
                                })
                        })
                    }));
            if !executable_contract_is_valid {
                return Err(PortcoveError::usage(format!(
                    "{} has an incomplete or unsafe platform executable contract",
                    port.id
                )));
            }
            if let Some(profile) = &port.source_profile
                && !profile_ids.contains(profile.as_str())
            {
                return Err(PortcoveError::usage(format!(
                    "{} references missing source profile {profile}",
                    port.id
                )));
            }
            if !port.release.managed_build.is_empty() {
                let profile = port.source_profile.as_deref().ok_or_else(|| {
                    PortcoveError::verification("cartridge build requires an exact source profile")
                })?;
                crate::cartridge_build::validate_port(port, self.source_profile(profile)?)?;
            }
            if let Some(profile) = &port.bios_source_profile
                && (!profile_ids.contains(profile.as_str())
                    || port.adapter != AdapterKind::PsxRecompManaged)
            {
                return Err(PortcoveError::usage(format!(
                    "{} references an invalid BIOS source profile {profile}",
                    port.id
                )));
            }
            if let Some(source_catalog) = self.source_catalog() {
                for record in source_catalog
                    .qualification
                    .iter()
                    .filter(|record| record.scope.port_id == port.id)
                {
                    if !port.platforms.contains(&record.scope.platform) {
                        return Err(PortcoveError::usage(format!(
                            "{} has source qualification for undeclared platform {:?}",
                            port.id, record.scope.platform
                        )));
                    }
                }
                for (role, profile) in [
                    (crate::PortSourceRole::Game, port.source_profile.as_ref()),
                    (
                        crate::PortSourceRole::Bios,
                        port.bios_source_profile.as_ref(),
                    ),
                ] {
                    let contracts = source_catalog
                        .contracts
                        .iter()
                        .filter(|contract| contract.port_id == port.id && contract.role == role)
                        .collect::<Vec<_>>();
                    match profile {
                        Some(profile)
                            if contracts.len() == 1 && contracts[0].profile_id == *profile => {}
                        None if contracts.is_empty() || user_selected => {}
                        _ => {
                            return Err(PortcoveError::conflict(format!(
                                "{} has inconsistent schema-2 {:?} source binding",
                                port.id, role
                            )));
                        }
                    }
                }
            }
            if let Some(presentation) = &port.presentation {
                if let Some(game) = &presentation.original_game {
                    game.validate()?;
                    if game
                        .source_editions
                        .iter()
                        .any(|edition| !edition.verified_sources.is_empty())
                    {
                        return Err(PortcoveError::unsupported(
                            "verified source edition bindings belong in listing format 14",
                        ));
                    }
                }
                let media = presentation.media.as_deref().unwrap_or_default();
                if media
                    .iter()
                    .any(crate::CatalogMediaAsset::is_directory_only)
                {
                    return Err(PortcoveError::unsupported(
                        "IGDB backgrounds, IGDB screenshots and landscape covers belong in the listing directory",
                    ));
                }
                crate::catalog_media::validate_catalog_media(
                    &port.id,
                    presentation.original_game.as_ref(),
                    media,
                )?;
                for (name, value) in [
                    ("original game title", &presentation.original_game_title),
                    ("variant label", &presentation.variant_label),
                ] {
                    if value.as_ref().is_some_and(|value| {
                        value.trim().is_empty()
                            || value.trim() != value
                            || value.chars().any(char::is_control)
                    }) {
                        return Err(PortcoveError::usage(format!(
                            "{} has an invalid presentation {name}",
                            port.id
                        )));
                    }
                }
                if let Some(guide) = &presentation.manual_setup {
                    if self.document.schema_version < 3 && !guide.references.is_empty() {
                        return Err(PortcoveError::unsupported(
                            "setup references require catalog schema 3",
                        ));
                    }
                    let invalid_text = |text: &str| {
                        text.trim().is_empty()
                            || text.trim() != text
                            || text.chars().any(char::is_control)
                    };
                    let invalid_url = guide.help_url.as_ref().is_some_and(|value| {
                        invalid_text(value)
                            || match reqwest::Url::parse(value) {
                                Ok(url) => {
                                    url.scheme() != "https"
                                        || url.host_str().is_none()
                                        || !url.username().is_empty()
                                        || url.password().is_some()
                                }
                                Err(_) => true,
                            }
                    });
                    if !(1..=8).contains(&guide.steps.len())
                        || guide.steps.len() + guide.references.len() > 8
                        || guide.warnings.len() > 8
                        || guide.steps.iter().chain(&guide.references).any(|step| {
                            invalid_text(&step.title) || invalid_text(&step.instruction)
                        })
                        || guide.warnings.iter().any(|warning| invalid_text(warning))
                        || invalid_url
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} has invalid manual setup guidance",
                            port.id
                        )));
                    }
                }
                if presentation
                    .companion_cover
                    .as_ref()
                    .is_some_and(|companion| {
                        presentation.artwork.as_ref().is_some_and(|primary| {
                            primary.game_id == companion.game_id
                                || primary.image_sha256 == companion.image_sha256
                                || primary.image_id == companion.image_id
                        })
                    })
                {
                    return Err(PortcoveError::usage(format!(
                        "{} needs distinct primary and companion covers",
                        port.id
                    )));
                }
                validate_cover_collection(
                    presentation.collection_covers.as_deref(),
                    presentation.artwork.is_some() || presentation.companion_cover.is_some(),
                )?;
                for artwork in presentation
                    .artwork
                    .iter()
                    .chain(&presentation.companion_cover)
                    .chain(presentation.collection_covers.iter().flatten())
                {
                    if artwork.observed_github_repository_id.is_some()
                        || artwork.game_id == 0
                        || artwork.cover_id == 0
                        || artwork.image_id.is_empty()
                        || artwork.image_id.len() > 128
                        || artwork.image_sha256.len() != 64
                        || !artwork
                            .image_sha256
                            .bytes()
                            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
                        || !artwork
                            .image_id
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
                        || artwork.game_slug.is_empty()
                        || artwork.game_slug.len() > 512
                        || !artwork.game_slug.bytes().all(|byte| {
                            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
                        })
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} has an invalid IGDB artwork mapping",
                            port.id
                        )));
                    }
                }
                let expected_requirements = [
                    (
                        crate::PortSourceRole::Game,
                        crate::PortSourceRole::Game,
                        port.source_profile.as_ref(),
                    ),
                    (
                        crate::PortSourceRole::Bios,
                        crate::PortSourceRole::Bios,
                        port.bios_source_profile.as_ref(),
                    ),
                ];
                if presentation.source_requirements.len()
                    != expected_requirements
                        .iter()
                        .filter(|(_, _, profile)| profile.is_some())
                        .count()
                {
                    return Err(PortcoveError::conflict(format!(
                        "{} presentation does not match its source requirements",
                        port.id
                    )));
                }
                for (presentation_role, contract_role, profile_id) in expected_requirements {
                    let Some(profile_id) = profile_id else {
                        continue;
                    };
                    let Some(requirement) = presentation
                        .source_requirements
                        .iter()
                        .find(|requirement| requirement.role == presentation_role)
                    else {
                        return Err(PortcoveError::conflict(format!(
                            "{} presentation is missing its {presentation_role:?} requirement",
                            port.id
                        )));
                    };
                    let profile = self.source_profile(profile_id)?;
                    if requirement.profile_id != *profile_id || requirement.label != profile.label {
                        return Err(PortcoveError::conflict(format!(
                            "{} presentation disagrees with source profile {profile_id}",
                            port.id
                        )));
                    }
                    if let Some(source_catalog) = self.source_catalog() {
                        let contract = source_catalog
                            .contracts
                            .iter()
                            .find(|contract| {
                                contract.port_id == port.id && contract.role == contract_role
                            })
                            .expect("schema-2 source bindings were validated above");
                        let expected_verification = match (
                            contract.admission_mode,
                            contract.validator_contract_id.is_some(),
                        ) {
                            (crate::CatalogAdmissionMode::Informational, _) => {
                                crate::SourceVerificationMethod::CatalogRules
                            }
                            (_, true) => crate::SourceVerificationMethod::UpstreamValidator,
                            _ => crate::SourceVerificationMethod::CatalogIdentity,
                        };
                        if requirement.verification != expected_verification {
                            return Err(PortcoveError::conflict(format!(
                                "{} presentation has the wrong verification method for {profile_id}",
                                port.id
                            )));
                        }
                    }
                }
            }
            let mut environment_names = HashSet::new();
            if let Some(variable) = &port.source_environment
                && (port.source_profile.is_none()
                    || !is_safe_environment_name(variable)
                    || !environment_names.insert(variable.as_str()))
            {
                return Err(PortcoveError::usage(format!(
                    "{} has unsafe source environment variable: {variable}",
                    port.id
                )));
            }
            if let Some(variable) = &port.user_data_environment
                && (!is_safe_environment_name(variable)
                    || !environment_names.insert(variable.as_str()))
            {
                return Err(PortcoveError::usage(format!(
                    "{} has unsafe user-data environment variable: {variable}",
                    port.id
                )));
            }
            for (variable, value) in &port.launch_environment {
                if !is_safe_environment_name(variable)
                    || !environment_names.insert(variable.as_str())
                    || value.is_empty()
                    || value.len() > 4096
                    || !crate::launch_paths::is_contained_launch_text(value)
                {
                    return Err(PortcoveError::usage(format!(
                        "{} has an unsafe built-in launch environment",
                        port.id
                    )));
                }
            }
            for argument in port
                .launch_arguments
                .iter()
                .chain(port.setup_arguments.iter())
            {
                if argument.is_empty() || !crate::launch_paths::is_contained_launch_text(argument) {
                    return Err(PortcoveError::usage(format!(
                        "{} has unsafe built-in launch argument",
                        port.id
                    )));
                }
            }
            // Maintenance state describes the upstream; exact source and operation
            // contracts decide whether this port can be admitted and used.
            if !port.release.curated.is_empty() {
                if !matches!(self.document.schema_version, 2 | 3)
                    || port.release.provider != ReleaseSource::Github
                {
                    return Err(PortcoveError::unsupported(
                        "curated records require a schema-2 GitHub proposal",
                    ));
                }
                for (platform, record) in &port.release.curated {
                    if !port.platforms.contains(platform) {
                        return Err(PortcoveError::usage(
                            "curated record platform is not declared",
                        ));
                    }
                    record.validate(&port.release.repository, *platform)?;
                }
            }
            match port.release.provider {
                ReleaseSource::Github | ReleaseSource::Gitlab => {
                    if !valid_repository_path(&port.release.repository)
                        || !port.release.direct.is_empty()
                        || !port.release.user_prepared.is_empty()
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} has an invalid hosted release specification",
                            port.id
                        )));
                    }
                    if port
                        .release
                        .repository
                        .eq_ignore_ascii_case("TechnicallyComputers/RetComM-Launcher")
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} must resolve from its game upstream, not the RetComM launcher",
                            port.id
                        )));
                    }
                }
                ReleaseSource::ReviewedForge => {
                    if !valid_repository_path(&port.release.repository)
                        || port.channels != [ReleaseChannel::Stable]
                        || port.release.rolling_tag.is_some()
                        || !port.release.direct.is_empty()
                        || !port.release.user_prepared.is_empty()
                        || !port.release.curated.is_empty()
                        || !port.release.managed_build.is_empty()
                        || !port.bundled_runtime.is_empty()
                    {
                        return Err(PortcoveError::verification(
                            "reviewed forge requires one exact independently admitted stable acquisition",
                        ));
                    }
                }
                ReleaseSource::DirectManifest => {
                    if port.channels != [ReleaseChannel::Stable]
                        || port.release.rolling_tag.is_some()
                        || port.release.direct.len() != port.platforms.len()
                        || !port.release.user_prepared.is_empty()
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} direct manifests must pin one stable artifact per declared platform",
                            port.id
                        )));
                    }
                    for platform in &port.platforms {
                        let Some(release) = port.release.direct.get(platform) else {
                            return Err(PortcoveError::usage(format!(
                                "{} has no direct manifest for {platform:?}",
                                port.id
                            )));
                        };
                        if release.version.trim().is_empty()
                            || release.size == 0
                            || !valid_direct_release_url(&release.url)
                            || !is_sha256(&release.sha256)
                        {
                            return Err(PortcoveError::usage(format!(
                                "{} has an invalid direct manifest for {platform:?}",
                                port.id
                            )));
                        }
                    }
                }
                ReleaseSource::UserPrepared => {
                    if port.declares_runtime_subdirectory()
                        && port.adapter != AdapterKind::StagedSourcePortable
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} prepared runtime subdirectory requires staged-source portable",
                            port.id
                        )));
                    }
                    if port.channels != [ReleaseChannel::Stable]
                        || port.release.rolling_tag.is_some()
                        || !port.release.direct.is_empty()
                        || !port.release.asset_hints.is_empty()
                        || port.release.user_prepared.len() != port.platforms.len()
                        || !port.bundled_runtime.is_empty()
                    {
                        return Err(PortcoveError::usage(format!(
                            "{} has an incomplete user-prepared runtime route",
                            port.id
                        )));
                    }
                    for platform in &port.platforms {
                        let Some(runtime) = port.release.user_prepared.get(platform) else {
                            return Err(PortcoveError::usage(format!(
                                "{} has no user-prepared runtime for {platform:?}",
                                port.id
                            )));
                        };
                        if runtime.trust == crate::ExternalRuntimeTrust::UserSelected {
                            crate::external_runtime::validate_user_selected_route(port, runtime)?;
                            continue;
                        }
                        if !runtime.required_mutable_files.is_empty()
                            && port.adapter != AdapterKind::StagedSourcePortable
                        {
                            return Err(PortcoveError::usage(format!(
                                "{} required mutable files require staged-source portable",
                                port.id
                            )));
                        }
                        crate::external_runtime::validate_required_mutable_files(runtime)?;
                        crate::external_runtime::shared_preferences::validate(runtime)?;
                        crate::external_runtime::shared_preferences::validate_route(
                            port, *platform, runtime,
                        )?;
                        if runtime.source_directory_environment
                            && (port.adapter != AdapterKind::StagedSourcePortable
                                || port.source_environment.is_none()
                                || port.source_profile.as_deref().is_none_or(|profile| {
                                    !self.source_profile(profile).is_ok_and(|profile| {
                                        profile.kind == crate::SourceKind::RelativeFileSet
                                    })
                                })
                                || runtime.source_argument_extension.is_some()
                                || runtime.settings_contract.is_some()
                                || runtime.shared_preferences.is_some())
                        {
                            return Err(PortcoveError::usage(
                                "prepared source directory binding requires staged-source portable, a relative-file-set profile and source environment, without another source selector",
                            ));
                        }
                        if runtime.settings_contract.is_some()
                            && (*platform != crate::Platform::WindowsX86_64
                                || port.declares_runtime_subdirectory()
                                || !port.launch_arguments.is_empty())
                        {
                            return Err(PortcoveError::usage(
                                "TFE settings contract requires Windows x86_64, root working directory and no launch arguments",
                            ));
                        }
                        if runtime.version.trim().is_empty()
                            || !is_safe_basename(&runtime.archive_name)
                            || !runtime.archive_name.to_ascii_lowercase().ends_with(".zip")
                            || runtime.archive_size == 0
                            || !is_sha256(&runtime.archive_sha256)
                            || !is_sha256(&runtime.immutable_tree_sha256)
                            || (runtime.library_user_data
                                && (port.adapter != AdapterKind::StagedSourcePortable
                                    || port.user_data_environment.is_none()))
                            || !is_safe_executable_hint(&runtime.executable, *platform)
                            || port.executable_hints.get(platform).is_none_or(|hints| {
                                hints.len() != 1
                                    || !hints[0].eq_ignore_ascii_case(&runtime.executable)
                            })
                            || runtime.mutable_paths.iter().any(|path| {
                                crate::archive::validate_relative_path(path, true).is_err()
                                    || crate::runtime::overlaps(path, &runtime.executable)
                            })
                            || runtime
                                .source_argument_extension
                                .as_ref()
                                .is_some_and(|extension| {
                                    port.source_profile.is_none()
                                        || extension.is_empty()
                                        || extension.len() > 16
                                        || !extension
                                            .bytes()
                                            .all(|byte| byte.is_ascii_alphanumeric())
                                })
                        {
                            return Err(PortcoveError::usage(format!(
                                "{} has an unsafe user-prepared runtime for {platform:?}",
                                port.id
                            )));
                        }
                        crate::archive::validate_download_progress(0, runtime.archive_size)?;
                    }
                }
            }
            for platform in &port.automated_tested_platforms {
                if !port.platforms.contains(platform) {
                    return Err(PortcoveError::usage(format!(
                        "{} has automated evidence for undeclared platform {platform:?}",
                        port.id
                    )));
                }
            }
            for platform in &port.manually_validated_platforms {
                if !port.platforms.contains(platform)
                    || !port.automated_tested_platforms.contains(platform)
                {
                    return Err(PortcoveError::usage(format!(
                        "{} manual validation must have matching declared and automated platform evidence for {platform:?}",
                        port.id
                    )));
                }
            }
            crate::runtime::validate(port)?;
            crate::n64_graphics::validate(port)?;
            for pattern in &port.persistent_file_patterns {
                pattern.validate()?;
            }
            let mut persistent_paths = HashSet::new();
            for relative in &port.persistent_paths {
                if relative.is_empty()
                    || Path::new(relative)
                        .components()
                        .any(|component| !matches!(component, Component::Normal(_)))
                {
                    return Err(PortcoveError::usage(format!(
                        "{} has unsafe persistent path: {relative}",
                        port.id
                    )));
                }
                if !persistent_paths.insert(relative.as_str()) {
                    return Err(PortcoveError::conflict(format!(
                        "{} repeats persistent path: {relative}",
                        port.id
                    )));
                }
            }
            let mut runtime_mutable_paths = HashSet::new();
            for relative in &port.runtime_mutable_paths {
                let staged_runtime_path = port.adapter == AdapterKind::StagedSourcePortable
                    && port.runtime_source_filename.as_ref().is_none_or(|source| {
                        relative == source || !crate::runtime::overlaps(relative, source)
                    });
                let generated_cache_source_path = port.adapter == AdapterKind::GeneratedCache
                    && port
                        .runtime_source_filename
                        .as_ref()
                        .is_some_and(|source| relative == source);
                let upstream_setup_path = port.adapter == AdapterKind::UpstreamManagedSetup
                    && port
                        .runtime_source_filename
                        .as_ref()
                        .is_none_or(|source| !crate::runtime::overlaps(relative, source))
                    && port
                        .setup_marker
                        .as_ref()
                        .is_none_or(|marker| !crate::runtime::overlaps(relative, marker));
                let portable_runtime_path = matches!(
                    port.adapter,
                    AdapterKind::N64RecompPortable
                        | AdapterKind::PsxRecompManaged
                        | AdapterKind::LibultrashipPortable
                ) && port
                    .runtime_source_filename
                    .as_ref()
                    .is_none_or(|source| !crate::runtime::overlaps(relative, source));
                let executable_overlap = port
                    .executable_hints
                    .values()
                    .chain(port.setup_executable_hints.values())
                    .flatten()
                    .any(|executable| crate::runtime::overlaps(relative, executable));
                let portcove_metadata = crate::path::is_portcove_metadata(Path::new(relative))
                    || (port.portable_marker && crate::runtime::overlaps(relative, "portable.txt"))
                    || (port.adapter == AdapterKind::ReferencedDisc
                        && crate::runtime::overlaps(relative, "data_location.json"));
                if relative.is_empty()
                    || Path::new(relative)
                        .components()
                        .any(|component| !matches!(component, Component::Normal(_)))
                    || !runtime_mutable_paths.insert(relative.as_str())
                    || (!staged_runtime_path
                        && !generated_cache_source_path
                        && !upstream_setup_path
                        && !portable_runtime_path)
                    || executable_overlap
                    || portcove_metadata
                    || port
                        .persistent_paths
                        .iter()
                        .any(|persistent| crate::runtime::overlaps(relative, persistent))
                {
                    return Err(PortcoveError::usage(format!(
                        "{} has an invalid nonpersistent runtime path: {relative}",
                        port.id
                    )));
                }
            }
            let runtime_file_patterns_allowed = matches!(
                port.adapter,
                AdapterKind::StagedSourcePortable
                    | AdapterKind::UpstreamManagedSetup
                    | AdapterKind::N64RecompPortable
                    | AdapterKind::PsxRecompManaged
                    | AdapterKind::LibultrashipPortable
            );
            let mut runtime_file_patterns = Vec::new();
            let generated_metadata = crate::adapter::generated_metadata(port)?;
            for pattern in &port.runtime_mutable_file_patterns {
                pattern.validate()?;
                let executable_overlap = port
                    .executable_hints
                    .values()
                    .chain(port.setup_executable_hints.values())
                    .flatten()
                    .any(|executable| pattern.matches(executable));
                let metadata_overlap = [".portcove-manifest.json", ".portcove-launched"]
                    .iter()
                    .copied()
                    .chain(generated_metadata.iter().map(String::as_str))
                    .any(|relative| pattern.matches(relative));
                if !runtime_file_patterns_allowed
                    || pattern.allow_empty_middle
                    || runtime_file_patterns
                        .iter()
                        .any(|existing: &&crate::PersistentFilePattern| existing.overlaps(pattern))
                    || port
                        .persistent_file_patterns
                        .iter()
                        .any(|persistent| persistent.overlaps(pattern))
                    || port
                        .persistent_paths
                        .iter()
                        .chain(&port.runtime_mutable_paths)
                        .any(|relative| pattern.matches(relative))
                    || port
                        .runtime_source_filename
                        .as_ref()
                        .is_some_and(|relative| pattern.matches(relative))
                    || port
                        .runtime_source_set
                        .iter()
                        .any(|source| pattern.matches(&source.destination))
                    || port
                        .setup_marker
                        .as_ref()
                        .is_some_and(|relative| pattern.matches(relative))
                    || executable_overlap
                    || metadata_overlap
                {
                    return Err(PortcoveError::usage(format!(
                        "{} has an invalid nonpersistent runtime file pattern: {}*{}",
                        port.id, pattern.prefix, pattern.suffix
                    )));
                }
                runtime_file_patterns.push(pattern);
            }
            if !port.runtime_subdirectory_by_platform.is_empty()
                && (port.adapter != AdapterKind::N64RecompPortable
                    || port
                        .runtime_subdirectory_by_platform
                        .keys()
                        .any(|platform| !port.platforms.contains(platform)))
            {
                return Err(PortcoveError::usage(format!(
                    "{} declares platform runtime subdirectories outside an N64 recompilation \
                     definition's own platforms",
                    port.id
                )));
            }
            if let Some(directory) = port
                .runtime_subdirectory
                .iter()
                .chain(port.runtime_subdirectory_by_platform.values())
                .find(|directory| {
                    directory.is_empty()
                        || Path::new(directory)
                            .components()
                            .any(|component| !matches!(component, Component::Normal(_)))
                })
            {
                return Err(PortcoveError::usage(format!(
                    "{} has unsafe runtime subdirectory: {directory}",
                    port.id
                )));
            }
            if let Some(filename) = &port.runtime_source_filename
                && (filename.is_empty()
                    || Path::new(filename)
                        .components()
                        .any(|component| !matches!(component, Component::Normal(_))))
            {
                return Err(PortcoveError::usage(format!(
                    "{} has unsafe runtime source filename: {filename}",
                    port.id
                )));
            }
            if port.runtime_source_materialization.is_some()
                && port.runtime_source_filename.is_none()
            {
                return Err(PortcoveError::usage(format!(
                    "{} declares runtime source materialization without a destination",
                    port.id
                )));
            }
            if port.runtime_source_filename.is_some() && !port.runtime_source_set.is_empty() {
                return Err(PortcoveError::usage(format!(
                    "{} mixes single and file-set runtime sources",
                    port.id
                )));
            }
            if let Some(filename) = &port.runtime_source_filename {
                let materialization = port
                    .runtime_source_materialization
                    .unwrap_or(RuntimeSourceMaterialization::N64BigEndian);
                let source_is_persistent = port.platforms.iter().all(|platform| {
                    let expected = port
                        .runtime_subdirectory_for(*platform)
                        .map(Path::new)
                        .unwrap_or_else(|| Path::new(""))
                        .join(filename);
                    port.persistent_paths.iter().any(|path| {
                        let persistent = Path::new(path);
                        persistent == expected
                            || (persistent.components().next().is_some()
                                && expected.starts_with(persistent))
                    })
                });
                let valid = match materialization {
                    RuntimeSourceMaterialization::N64BigEndian => {
                        (matches!(
                            port.adapter,
                            AdapterKind::N64RecompPortable
                                | AdapterKind::LibultrashipPortable
                                | AdapterKind::GeneratedCache
                        ) || (port.adapter == AdapterKind::StagedSourcePortable
                            && port.runtime_data_policy.is_some()))
                            && filename.ends_with(".z64")
                            && (source_is_persistent
                                || crate::preparation::managed(port)
                                || port.runtime_data_policy.is_some())
                    }
                    RuntimeSourceMaterialization::SnesHeaderless => {
                        port.adapter == AdapterKind::StagedSourcePortable
                            && source_is_persistent
                            && self.snes_copier_header_profile(port) == SnesCopierHeaderUse::All
                    }
                    RuntimeSourceMaterialization::RegaidenGbc => {
                        port.adapter == AdapterKind::StagedSourcePortable
                            && source_is_persistent
                            && matches!(port.managed_shared_preferences,
                                Some(crate::PreparedSharedPreferencesContract::Regaiden041Windows
                                    | crate::PreparedSharedPreferencesContract::GbRecompiledWindowsV1))
                    }
                    RuntimeSourceMaterialization::Copy => {
                        (port.adapter == AdapterKind::StagedSourcePortable && source_is_persistent)
                            || (port.adapter == AdapterKind::GeneratedCache
                                && port.source_environment.is_some())
                    }
                    RuntimeSourceMaterialization::GamecubeIso => {
                        (port.adapter == AdapterKind::StagedSourcePortable
                            && port.source_profile.as_ref().is_some_and(|profile_id| {
                                self.document.source_profiles.iter().any(|profile| {
                                    profile.id == *profile_id
                                        && profile.kind == SourceKind::GamecubeDisc
                                })
                            })
                            || port.adapter == AdapterKind::UpstreamManagedSetup
                                && port.source_profile.as_ref().is_some_and(|profile_id| {
                                    self.document.source_profiles.iter().any(|profile| {
                                        profile.id == *profile_id
                                            && profile.kind == SourceKind::UpstreamValidatedDisc
                                            && upstream_disc_has_extensions(
                                                profile,
                                                &["iso", "gcm", "rvz", "wia", "gcz"],
                                            )
                                    })
                                }))
                            && filename.ends_with(".iso")
                    }
                    RuntimeSourceMaterialization::PsxBinCue => {
                        port.adapter == AdapterKind::StagedSourcePortable
                            && port.source_profile.as_ref().is_some_and(|profile_id| {
                                self.document.source_profiles.iter().any(|profile| {
                                    profile.id == *profile_id
                                        && profile.kind == SourceKind::PsxDisc
                                        && profile
                                            .disc
                                            .as_ref()
                                            .is_some_and(|disc| disc.discs.is_empty())
                                })
                            })
                    }
                    RuntimeSourceMaterialization::PsxRawSet => {
                        matches!(
                            port.adapter,
                            AdapterKind::StagedSourcePortable | AdapterKind::PsxRecompManaged
                        ) && port.source_profile.as_ref().is_some_and(|profile_id| {
                            self.document.source_profiles.iter().any(|profile| {
                                profile.id == *profile_id
                                    && profile.kind == SourceKind::PsxDisc
                                    && profile.disc.as_ref().is_some_and(|disc| {
                                        // Managed installation re-checks each
                                        // extracted disc against one exact count.
                                        disc.discs.len() >= 2
                                            && (port.adapter != AdapterKind::PsxRecompManaged
                                                || disc.discs.iter().all(|identity| {
                                                    matches!(
                                                        identity.track_counts.as_slice(),
                                                        [count] if *count >= 1
                                                    )
                                                }))
                                    })
                            })
                        })
                    }
                    RuntimeSourceMaterialization::Ps2Iso => {
                        port.adapter == AdapterKind::UpstreamManagedSetup
                            && filename.ends_with(".iso")
                            && port.source_profile.as_ref().is_some_and(|profile_id| {
                                self.document.source_profiles.iter().any(|profile| {
                                    profile.id == *profile_id
                                        && profile.kind == SourceKind::UpstreamValidatedDisc
                                        && upstream_disc_has_extensions(profile, &["iso", "chd"])
                                })
                            })
                    }
                    RuntimeSourceMaterialization::XdvdfsDirectory
                    | RuntimeSourceMaterialization::Iso9660Directory => {
                        port.adapter == AdapterKind::StagedSourcePortable
                            && Path::new(filename).extension().is_none()
                            // The unpacked folder is either kept across updates
                            // (persistent, like other multi-gigabyte sources) or
                            // regenerated (mutable); it must be declared as one of them.
                            && (source_is_persistent
                                || port
                                    .runtime_mutable_paths
                                    .iter()
                                    .any(|path| path == filename))
                            && port
                                .runtime_disc_image
                                .as_ref()
                                .is_some_and(|image| {
                                    Some(image.format) == materialization.disc_image_format()
                                })
                            && port.source_profile.as_ref().is_some_and(|profile_id| {
                                self.document.source_profiles.iter().any(|profile| {
                                    profile.id == *profile_id
                                        && profile.kind == SourceKind::File
                                        && (!profile.accepted_sha1.is_empty()
                                            || !profile.accepted_sha256.is_empty())
                                })
                            })
                    }
                    // Inputs, output identity and the file-set members are checked below.
                    RuntimeSourceMaterialization::RomPatch => {
                        port.adapter == AdapterKind::StagedSourcePortable
                            && source_is_persistent
                            && port.runtime_rom_patch.is_some()
                    }
                    RuntimeSourceMaterialization::StfsDirectory => {
                        port.adapter == AdapterKind::StagedSourcePortable
                            && Path::new(filename).extension().is_none()
                            && port
                                .runtime_mutable_paths
                                .iter()
                                .any(|path| path == filename)
                            && port.source_profile.as_ref().is_some_and(|profile_id| {
                                self.document.source_profiles.iter().any(|profile| {
                                    profile.id == *profile_id
                                        && profile.kind == SourceKind::File
                                        // An exact whole-package digest, or an explicitly
                                        // declared content identity bound by the port.
                                        && (!profile.accepted_sha256.is_empty()
                                            || (port.runtime_stfs_package.is_some()
                                                && crate::source_inspection::stfs_content_declared(
                                                    self, profile_id,
                                                )))
                                })
                            })
                    }
                };
                if port.source_profile.is_none() || !valid {
                    return Err(PortcoveError::usage(format!(
                        "{} has an invalid runtime source materialization contract",
                        port.id
                    )));
                }
            }
            if port.launch_disc_choice == Some(LaunchDiscChoice::PsxSettingsSelected)
                && !(port.adapter == AdapterKind::PsxRecompManaged
                    && port.runtime_source_materialization
                        == Some(RuntimeSourceMaterialization::PsxRawSet)
                    && port.runtime_subdirectory.is_some()
                    && port
                        .persistent_paths
                        .iter()
                        .any(|path| path == "settings.toml"))
            {
                return Err(PortcoveError::usage(format!(
                    "{} declares a PS1 settings disc choice without a managed multi-disc set and persistent settings.toml",
                    port.id
                )));
            }
            if port.windows_tracked_handoff {
                let windows = crate::Platform::WindowsX86_64;
                let executables = port
                    .executable_hints
                    .get(&windows)
                    .into_iter()
                    .flatten()
                    .chain(
                        port.release
                            .user_prepared
                            .get(&windows)
                            .map(|spec| &spec.executable),
                    )
                    .collect::<Vec<_>>();
                // A batch launcher's root is cmd.exe outside the installation;
                // only a reviewed native Windows executable can own the handoff.
                if !port.platforms.contains(&windows)
                    || executables.is_empty()
                    || executables.iter().any(|executable| {
                        crate::LaunchKind::for_executable(std::path::Path::new(executable.as_str()))
                            != crate::LaunchKind::Native
                    })
                {
                    return Err(PortcoveError::usage(format!(
                        "{} declares a Windows tracked handoff without a native Windows executable launch",
                        port.id
                    )));
                }
            }
            if (port.runtime_stfs_package.is_some()
                || port.source_profile.as_ref().is_some_and(|profile_id| {
                    crate::source_inspection::stfs_content_declared(self, profile_id)
                }))
                && port.runtime_source_materialization
                    != Some(RuntimeSourceMaterialization::StfsDirectory)
            {
                return Err(PortcoveError::usage(format!(
                    "{} declares an STFS package without STFS extraction",
                    port.id
                )));
            }
            if port.runtime_disc_image.is_some()
                && port
                    .runtime_source_materialization
                    .is_none_or(|materialization| materialization.disc_image_format().is_none())
            {
                return Err(PortcoveError::usage(format!(
                    "{} declares a disc image without disc-image unpacking",
                    port.id
                )));
            }
            // A header-optional source is only ever written without its header;
            // copying it whole would hand the runtime a different file.
            if self.snes_copier_header_profile(port) != SnesCopierHeaderUse::None
                && port.runtime_source_materialization
                    != Some(RuntimeSourceMaterialization::SnesHeaderless)
            {
                return Err(PortcoveError::usage(format!(
                    "{} identifies copier-header-optional SNES sources without the snes-headerless materialization",
                    port.id
                )));
            }
            if port.runtime_rom_patch.is_some()
                && port.runtime_source_materialization
                    != Some(RuntimeSourceMaterialization::RomPatch)
            {
                return Err(PortcoveError::usage(format!(
                    "{} declares a ROM patch without the rom-patch materialization",
                    port.id
                )));
            }
            // An optional source is only meaningful where an unregistered source leaves a
            // usable runtime: a staged disc-image port whose unpacking is the only use of it.
            if port.optional_game_source
                && (port.adapter != AdapterKind::StagedSourcePortable
                    || port.source_profile.is_none()
                    || port.runtime_disc_image.is_none())
            {
                return Err(PortcoveError::usage(format!(
                    "{} declares an optional game source without a staged disc-image source",
                    port.id
                )));
            }
            match port.runtime_source_materialization {
                Some(materialization) if materialization.disc_image_format().is_some() => {
                    let image_valid = port.runtime_disc_image.as_ref().is_some_and(|image| {
                        !image.product_codes.is_empty()
                            && image.product_codes.len() <= 16
                            && image.product_codes.iter().all(|code| {
                                (4..=16).contains(&code.len())
                                    && code
                                        .bytes()
                                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                                    && code.bytes().filter(u8::is_ascii_alphanumeric).count() >= 4
                            })
                            && image.max_image_bytes > 0
                            && image.max_image_bytes <= crate::disc_filesystem::MAX_IMAGE_BYTES
                    });
                    if !image_valid {
                        return Err(PortcoveError::usage(format!(
                            "{} has an invalid disc-image declaration",
                            port.id
                        )));
                    }
                    let anchors_valid = !port.runtime_source_hashes.is_empty()
                        && port.runtime_source_hashes.len() <= 16
                        && port.runtime_source_hashes.iter().all(|(path, digest)| {
                            is_sha256(digest)
                                && crate::archive::validate_relative_path(path, false).is_ok()
                        });
                    if !anchors_valid {
                        return Err(PortcoveError::usage(format!(
                            "{} has an incomplete disc-image runtime identity",
                            port.id
                        )));
                    }
                }
                Some(RuntimeSourceMaterialization::RomPatch) => {
                    if !rom_patch_declaration_is_valid(&self.document.source_profiles, port) {
                        return Err(PortcoveError::usage(format!(
                            "{} has an invalid ROM patch declaration",
                            port.id
                        )));
                    }
                }
                Some(RuntimeSourceMaterialization::StfsDirectory) => {
                    if port.runtime_source_hashes.is_empty() {
                        return Err(PortcoveError::usage(format!(
                            "{} has an incomplete STFS runtime identity",
                            port.id
                        )));
                    }
                    self.validate_stfs_package(port)?;
                }
                Some(materialization) if !port.runtime_source_hashes.is_empty() => {
                    let exact_single_file_identity = matches!(
                        materialization,
                        RuntimeSourceMaterialization::N64BigEndian
                            | RuntimeSourceMaterialization::Copy
                            | RuntimeSourceMaterialization::RegaidenGbc
                            | RuntimeSourceMaterialization::GamecubeIso
                            | RuntimeSourceMaterialization::Ps2Iso
                            | RuntimeSourceMaterialization::SnesHeaderless
                    ) && port
                        .runtime_source_filename
                        .as_ref()
                        .is_some_and(|filename| {
                            port.runtime_source_hashes.len() == 1
                                && port.runtime_source_hashes.contains_key(filename)
                        });
                    let exact_psx_bin_cue_identity = materialization
                        == RuntimeSourceMaterialization::PsxBinCue
                        && port.runtime_source_hashes.contains_key("disc.cue")
                        && port.runtime_source_hashes.contains_key("disc1.bin")
                        && port.runtime_source_hashes.keys().all(|relative| {
                            relative == "disc.cue"
                                || relative
                                    .strip_prefix("disc")
                                    .and_then(|value| value.strip_suffix(".bin"))
                                    .is_some_and(|value| {
                                        !value.is_empty()
                                            && !value.starts_with('0')
                                            && value.bytes().all(|byte| byte.is_ascii_digit())
                                    })
                        });
                    if !exact_single_file_identity && !exact_psx_bin_cue_identity {
                        let identity_kind =
                            if materialization == RuntimeSourceMaterialization::PsxBinCue {
                                "PSX BIN/CUE"
                            } else {
                                "single-file"
                            };
                        return Err(PortcoveError::usage(format!(
                            "{} has an invalid {identity_kind} runtime identity",
                            port.id,
                        )));
                    }
                }
                None if !port.runtime_source_hashes.is_empty()
                    && port.managed_initialization.is_none()
                    && !crate::preparation::source::native_relative(port) =>
                {
                    return Err(PortcoveError::usage(format!(
                        "{} has runtime source identities without materialization",
                        port.id
                    )));
                }
                _ => {}
            }
            let mut runtime_hash_paths = HashSet::new();
            for (relative, digest) in &port.runtime_source_hashes {
                let Ok((_, key)) = crate::archive::validate_relative_path(relative, false) else {
                    return Err(PortcoveError::usage(format!(
                        "{} has an unsafe runtime source identity path",
                        port.id
                    )));
                };
                if !runtime_hash_paths.insert(key) || !is_sha256(digest) {
                    return Err(PortcoveError::usage(format!(
                        "{} has an invalid runtime source identity",
                        port.id
                    )));
                }
            }
            if !port.runtime_source_set.is_empty() {
                let Some(profile) = port.source_profile.as_ref().and_then(|profile_id| {
                    self.document
                        .source_profiles
                        .iter()
                        .find(|profile| profile.id == *profile_id)
                }) else {
                    return Err(PortcoveError::usage(format!(
                        "{} has runtime source targets without a source profile",
                        port.id
                    )));
                };
                let mut destinations = HashSet::new();
                for target in &port.runtime_source_set {
                    let source_names = target
                        .source_filenames
                        .iter()
                        .map(|value| value.to_ascii_lowercase())
                        .collect::<HashSet<_>>();
                    let matches_member = profile.members.iter().any(|member| {
                        member
                            .accepted_filenames
                            .iter()
                            .map(|value| value.to_ascii_lowercase())
                            .collect::<HashSet<_>>()
                            == source_names
                    });
                    let relative_set = profile.kind == SourceKind::RelativeFileSet;
                    let valid = matches!(
                        profile.kind,
                        SourceKind::FileSet | SourceKind::RelativeFileSet
                    ) && !target.source_filenames.is_empty()
                        && target.source_filenames.iter().all(|filename| {
                            if relative_set {
                                !filename.contains('\\')
                                    && crate::archive::validate_relative_path(filename, false)
                                        .is_ok()
                            } else {
                                is_safe_basename(filename)
                            }
                        })
                        && !target.destination.is_empty()
                        && Path::new(&target.destination)
                            .components()
                            .all(|component| matches!(component, Component::Normal(_)))
                        && destinations.insert(target.destination.to_ascii_lowercase())
                        && matches!(
                            target.materialization,
                            RuntimeSourceMaterialization::Copy
                                | RuntimeSourceMaterialization::N64BigEndian
                        )
                        && matches_member;
                    let valid = valid
                        && (!relative_set
                            || ((port.managed_initialization.is_some()
                                || crate::preparation::source::native_relative(port))
                                && target.source_filenames.len() == 1
                                && target.materialization == RuntimeSourceMaterialization::Copy
                                && crate::archive::validate_relative_path(
                                    &target.destination,
                                    false,
                                )
                                .is_ok()
                                && profile.members.iter().any(|member| {
                                    member.accepted_filenames == target.source_filenames
                                        && member.accepted_sha256.len() == 1
                                        && port
                                            .runtime_source_hashes
                                            .get(&target.destination)
                                            .is_some_and(|hash| {
                                                hash.eq_ignore_ascii_case(
                                                    &member.accepted_sha256[0],
                                                )
                                            })
                                })));
                    if !valid {
                        return Err(PortcoveError::usage(format!(
                            "{} has an invalid file-set runtime source target",
                            port.id
                        )));
                    }
                }
                if profile.kind == SourceKind::RelativeFileSet
                    && (port.runtime_source_set.len() != profile.members.len()
                        || port.runtime_source_hashes.len() != port.runtime_source_set.len()
                        || port
                            .runtime_source_set
                            .iter()
                            .map(|target| target.source_filenames[0].to_ascii_lowercase())
                            .collect::<HashSet<_>>()
                            .len()
                            != profile.members.len())
                {
                    return Err(PortcoveError::usage(
                        "relative runtime targets must cover the complete source set exactly",
                    ));
                }
            }
            if port.launch_from_install_root
                && !matches!(
                    port.adapter,
                    AdapterKind::StagedSourcePortable
                        | AdapterKind::UpstreamManagedSetup
                        | AdapterKind::NativePortable
                )
            {
                return Err(PortcoveError::usage(format!(
                    "{} has an invalid install-root launch contract",
                    port.id
                )));
            }
            let has_setup_contract = !port.setup_executable_hints.is_empty()
                || !port.setup_arguments.is_empty()
                || !port.setup_output_paths.is_empty()
                || port.setup_marker.is_some();
            if crate::preparation::has_manual_marker(port) {
                crate::preparation::validate_manual_marker(port)?;
            } else if port.adapter == AdapterKind::UpstreamManagedSetup
                || (port.adapter == AdapterKind::LibultrashipPortable && has_setup_contract)
            {
                let valid_marker = port.setup_marker.as_ref().is_some_and(|marker| {
                    !marker.is_empty()
                        && Path::new(marker)
                            .components()
                            .all(|component| matches!(component, Component::Normal(_)))
                });
                let valid_hints = port.platforms.iter().all(|platform| {
                    port.setup_executable_hints
                        .get(platform)
                        .is_some_and(|hints| {
                            !hints.is_empty()
                                && hints
                                    .iter()
                                    .all(|hint| is_safe_executable_hint(hint, *platform))
                        })
                });
                let source_kind = port.source_profile.as_ref().and_then(|id| {
                    self.document
                        .source_profiles
                        .iter()
                        .find(|profile| profile.id == *id)
                        .map(|profile| profile.kind)
                });
                let adapter_contract = match port.adapter {
                    AdapterKind::UpstreamManagedSetup => {
                        !port.setup_arguments.is_empty()
                            && source_kind == Some(SourceKind::UpstreamValidatedDisc)
                            && matches!(
                                port.runtime_source_materialization,
                                Some(
                                    RuntimeSourceMaterialization::Ps2Iso
                                        | RuntimeSourceMaterialization::GamecubeIso
                                )
                            )
                    }
                    AdapterKind::LibultrashipPortable => {
                        source_kind == Some(SourceKind::File)
                            && port.runtime_source_materialization
                                == Some(RuntimeSourceMaterialization::N64BigEndian)
                    }
                    _ => false,
                };
                if !valid_marker || !valid_hints || !adapter_contract {
                    return Err(PortcoveError::usage(format!(
                        "{} has an incomplete upstream-managed setup contract",
                        port.id
                    )));
                }
                crate::preparation::validate_output_contract(port)?;
            } else if has_setup_contract {
                return Err(PortcoveError::usage(format!(
                    "{} declares setup behavior on an incompatible adapter",
                    port.id
                )));
            }
        }
        Ok(())
    }
}

fn upstream_disc_has_extensions(profile: &crate::SourceProfile, expected: &[&str]) -> bool {
    let extensions = profile
        .accepted_extensions
        .iter()
        .map(|extension| extension.to_ascii_lowercase())
        .collect::<HashSet<_>>();
    extensions.len() == expected.len()
        && expected
            .iter()
            .all(|extension| extensions.contains(*extension))
}

fn valid_repository_path(value: &str) -> bool {
    let mut parts = value.split('/');
    matches!((parts.next(), parts.next(), parts.next()), (Some(owner), Some(project), None) if !owner.is_empty() && !project.is_empty())
}

fn valid_direct_release_url(value: &str) -> bool {
    if value.starts_with("https://") {
        return true;
    }
    #[cfg(feature = "qualification-fixtures")]
    {
        let Ok(url) = reqwest::Url::parse(value) else {
            return false;
        };
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    }
    #[cfg(not(feature = "qualification-fixtures"))]
    false
}

pub(crate) fn is_safe_environment_name(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|character| character.is_ascii_uppercase() || character == '_')
        && characters.all(|character| {
            character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_'
        })
        && !value.starts_with("PORTCOVE_")
        && !crate::process::is_credential_name(value)
        && !crate::process::is_reviewed_session_variable(value)
        && !crate::process::is_loader_injection_variable(value)
}

fn is_safe_basename(value: &str) -> bool {
    !value.is_empty()
        && Path::new(value).components().count() == 1
        && Path::new(value)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

/// A ROM patch combines exactly one original and one patch, both members of the
/// port's file-set source pinned to one accepted SHA-256, into one runtime file
/// whose only runtime identity is the exact patched SHA-256.
fn rom_patch_declaration_is_valid(
    source_profiles: &[crate::SourceProfile],
    port: &PortDefinition,
) -> bool {
    let (Some(patch), Some(filename)) = (&port.runtime_rom_patch, &port.runtime_source_filename)
    else {
        return false;
    };
    let names = |filenames: &[String]| {
        filenames
            .iter()
            .map(|value| value.to_ascii_lowercase())
            .collect::<HashSet<_>>()
    };
    let Some(profile) = port.source_profile.as_ref().and_then(|profile_id| {
        source_profiles
            .iter()
            .find(|profile| profile.id == *profile_id)
    }) else {
        return false;
    };
    let member_is_pinned = |filenames: &[String], sha256: &str| {
        !filenames.is_empty()
            && filenames.iter().all(|value| is_safe_basename(value))
            && is_sha256(sha256)
            && profile.members.iter().any(|member| {
                names(&member.accepted_filenames) == names(filenames)
                    && member
                        .accepted_sha256
                        .iter()
                        .any(|accepted| accepted.eq_ignore_ascii_case(sha256))
            })
    };
    profile.kind == SourceKind::FileSet
        && member_is_pinned(&patch.original_filenames, &patch.original_sha256)
        && member_is_pinned(&patch.patch_filenames, &patch.patch_sha256)
        && names(&patch.original_filenames).is_disjoint(&names(&patch.patch_filenames))
        && port.runtime_source_hashes.len() == 1
        && port
            .runtime_source_hashes
            .get(filename)
            .is_some_and(|digest| is_sha256(digest))
}

/// The embedded catalog with the managed definitions of ports that have since
/// moved to guided download and registration. Tests that exercise managed
/// mechanisms through those definitions (G-Diffuser's three-input source set,
/// BattleShip's package inventory, Gen2Recomped's shared importer) keep them.
#[cfg(test)]
pub(crate) fn managed_route_fixture_document() -> CatalogDocument {
    #[derive(serde::Deserialize)]
    struct Fixture {
        ports: Vec<PortDefinition>,
    }
    let fixture: Fixture = serde_json::from_str(include_str!(
        "testdata/managed-route-fixtures-2026-11-29.json"
    ))
    .unwrap();
    let mut document = Catalog::embedded().unwrap().authoritative_document();
    for managed in fixture.ports {
        let port = document
            .ports
            .iter_mut()
            .find(|port| port.id == managed.id)
            .unwrap();
        *port = managed;
    }
    document
}

#[cfg(test)]
pub(crate) fn managed_route_fixture_catalog() -> Catalog {
    Catalog::from_document(managed_route_fixture_document()).unwrap()
}

/// Port whose file-set source the ROM patch fixtures rebind.
#[cfg(test)]
pub(crate) const ROM_PATCH_FIXTURE_PORT: &str = "g-diffuser";

/// Schema-3 catalog document in which one staged-source port declares a complete
/// ROM patch: its file-set identity holds exactly the original and the patch.
#[cfg(test)]
pub(crate) fn rom_patch_fixture_document(
    original_sha256: &str,
    patch_sha256: &str,
    output_sha256: &str,
) -> CatalogDocument {
    let mut document = managed_route_fixture_document();
    let port = document
        .ports
        .iter_mut()
        .find(|port| port.id == ROM_PATCH_FIXTURE_PORT)
        .unwrap();
    let profile_id = port.source_profile.clone().unwrap();
    port.runtime_source_set.clear();
    port.runtime_source_filename = Some("game.sfc".into());
    port.runtime_source_materialization = Some(RuntimeSourceMaterialization::RomPatch);
    port.runtime_source_hashes =
        std::collections::BTreeMap::from([("game.sfc".into(), output_sha256.into())]);
    port.persistent_paths.push("game.sfc".into());
    port.runtime_rom_patch = Some(crate::RomPatchProfile {
        format: crate::RomPatchFormat::Bps,
        original_filenames: vec!["original.sfc".into()],
        original_sha256: original_sha256.into(),
        patch_filenames: vec!["translation.bps".into()],
        patch_sha256: patch_sha256.into(),
    });
    let member = |id: &str, filename: &str, sha256: &str| crate::SourceMemberIdentity {
        id: id.into(),
        label: format!("Fixture {id}"),
        filenames: vec![filename.into()],
        identities: vec![crate::DigestIdentity {
            scope: crate::DigestScope::FileSetMember,
            sha1: None,
            sha256: Some(sha256.into()),
            crc32: None,
        }],
    };
    let identity = document
        .source_catalog
        .as_mut()
        .unwrap()
        .identities
        .iter_mut()
        .find(|identity| identity.id == profile_id)
        .unwrap();
    // The fixture rewrites exactly one representation; a catalog change that adds
    // another must fail here rather than leave a member set the test did not mean.
    assert_eq!(identity.variants.len(), 1, "{profile_id} variants");
    assert_eq!(
        identity.variants[0].representations.len(),
        1,
        "{profile_id} representations"
    );
    for variant in &mut identity.variants {
        for representation in &mut variant.representations {
            representation.kind = crate::SourceRepresentationKind::FileSet {
                members: vec![
                    member("original", "original.sfc", original_sha256),
                    member("patch", "translation.bps", patch_sha256),
                ],
            };
        }
    }
    document
}

impl Catalog {
    /// The STFS binding's own limits, and its agreement with a content identity: such an
    /// identity is admitted only for a port that binds the same titles and content types.
    fn validate_stfs_package(&self, port: &PortDefinition) -> Result<()> {
        let invalid = || {
            PortcoveError::usage(format!(
                "{} has an invalid STFS package declaration",
                port.id
            ))
        };
        if let Some(package) = &port.runtime_stfs_package {
            let unique =
                |values: &[String]| values.iter().collect::<HashSet<_>>().len() == values.len();
            if package.title_ids.is_empty()
                || package.title_ids.len() > 16
                || !unique(&package.title_ids)
                || !package
                    .title_ids
                    .iter()
                    .all(|title| crate::source_catalog::is_stfs_header_value(title))
                || package.content_types.is_empty()
                || !unique(&package.content_types)
                || !package.content_types.iter().all(|kind| {
                    crate::source_catalog::STFS_ACCEPTED_CONTENT_TYPES.contains(&kind.as_str())
                })
                || package.max_package_bytes == 0
                || package.max_package_bytes > crate::stfs::MAX_PACKAGE_BYTES
            {
                return Err(invalid());
            }
        }
        let Some(profile_id) = &port.source_profile else {
            return Ok(());
        };
        let content = self
            .source_catalog()
            .into_iter()
            .flat_map(|catalog| &catalog.identities)
            .filter(|profile| profile.id == *profile_id)
            .flat_map(|profile| &profile.variants)
            .filter(|variant| !variant.legacy_projection_only)
            .flat_map(|variant| &variant.representations)
            .filter_map(|representation| match &representation.kind {
                crate::SourceRepresentationKind::StfsContent {
                    title_ids,
                    content_types,
                    ..
                } => Some((title_ids, content_types)),
                _ => None,
            });
        for (title_ids, content_types) in content {
            let Some(package) = &port.runtime_stfs_package else {
                return Err(PortcoveError::usage(format!(
                    "{} uses an STFS content identity without an STFS package declaration",
                    port.id
                )));
            };
            if !title_ids
                .iter()
                .all(|title| package.title_ids.contains(title))
                || !content_types
                    .iter()
                    .all(|kind| package.content_types.contains(kind))
            {
                return Err(invalid());
            }
        }
        Ok(())
    }
}

/// Reviewed release uploaders are GitHub account identities: unique, positive
/// safe-integer IDs with the reviewed login, on a GitHub-provider route. GitHub's
/// shared deleted-account placeholder (ID 10137) identifies no one.
fn validate_accepted_uploaders(port: &PortDefinition) -> Result<()> {
    let accepted = &port.release.accepted_uploaders;
    if accepted.is_empty() {
        return Ok(());
    }
    let mut ids = HashSet::new();
    let valid = port.release.provider == ReleaseSource::Github
        && accepted.iter().all(|uploader| {
            uploader.id > 0
                && uploader.id != 10_137
                && uploader.id <= 9_007_199_254_740_991
                && ids.insert(uploader.id)
                && !uploader.login.is_empty()
                && uploader.login.len() <= 64
                && uploader
                    .login
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-[]".contains(&byte))
        });
    if valid {
        Ok(())
    } else {
        Err(PortcoveError::usage(format!(
            "{} declares invalid accepted release uploaders",
            port.id
        )))
    }
}

/// A named portable marker is one plain file name that the port also declares persistent,
/// because the engine keeps its own configuration in it.
fn validate_portable_marker_file(port: &PortDefinition) -> Result<()> {
    let Some(name) = &port.portable_marker_file else {
        return Ok(());
    };
    let plain = !name.is_empty()
        && name.len() <= 64
        && name.is_ascii()
        && !name.contains(['/', '\\'])
        && crate::archive::validate_relative_path(name, false).is_ok();
    if port.adapter != AdapterKind::NativePortable
        || port.portable_marker
        || !plain
        || !port.persistent_paths.iter().any(|path| path == name)
    {
        return Err(PortcoveError::usage(format!(
            "{} declares an invalid portable marker file",
            port.id
        )));
    }
    Ok(())
}

fn is_safe_executable_hint(value: &str, platform: crate::Platform) -> bool {
    crate::archive::validate_relative_path(value, false).is_ok()
        && !(matches!(
            platform,
            crate::Platform::MacosX86_64 | crate::Platform::MacosAarch64
        ) && value.to_ascii_lowercase().ends_with(".app"))
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|character| character.is_ascii_hexdigit())
}

fn is_sha1(value: &str) -> bool {
    value.len() == 40 && value.chars().all(|character| character.is_ascii_hexdigit())
}

fn is_crc32(value: &str) -> bool {
    value.len() == 8 && value.chars().all(|character| character.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    #[test]
    fn named_portable_marker_files_must_be_one_plain_persistent_native_name() {
        let catalog = Catalog::embedded().unwrap();
        let mut base = catalog
            .ports()
            .iter()
            .find(|port| port.adapter == AdapterKind::NativePortable)
            .unwrap()
            .clone();
        base.portable_marker = false;
        base.portable_marker_file = Some("engine_portable.ini".into());
        base.persistent_paths.push("engine_portable.ini".into());
        assert!(validate_portable_marker_file(&base).is_ok());
        let refused = |change: &dyn Fn(&mut PortDefinition)| {
            let mut port = base.clone();
            change(&mut port);
            validate_portable_marker_file(&port).is_err()
        };
        assert!(refused(&|port| port
            .persistent_paths
            .retain(|path| path != "engine_portable.ini")));
        assert!(refused(&|port| port.portable_marker = true));
        assert!(refused(
            &|port| port.adapter = AdapterKind::N64RecompPortable
        ));
        for name in [
            "",
            "dir/marker.ini",
            "dir\\marker.ini",
            "..",
            ".",
            "a:b",
            "caf\u{e9}.ini",
        ] {
            assert!(
                refused(&|port| {
                    port.portable_marker_file = Some(name.into());
                    port.persistent_paths.push(name.into());
                }),
                "{name:?}"
            );
        }
        assert!(refused(&|port| {
            let long = "x".repeat(65);
            port.portable_marker_file = Some(long.clone());
            port.persistent_paths.push(long);
        }));
    }

    #[test]
    fn accepted_release_uploaders_are_unique_github_account_identities() {
        let mut base = Catalog::embedded()
            .unwrap()
            .port("shipwright")
            .unwrap()
            .clone();
        assert_eq!(base.release.provider, ReleaseSource::Github);
        let uploader = |id: u64, login: &str| crate::AcceptedUploader {
            id,
            login: login.into(),
        };
        base.release.accepted_uploaders = vec![
            uploader(7, "reviewed-maintainer"),
            uploader(8, "release-app[bot]"),
        ];
        assert!(validate_accepted_uploaders(&base).is_ok());
        let refused = |change: &dyn Fn(&mut PortDefinition)| {
            let mut port = base.clone();
            change(&mut port);
            let error = validate_accepted_uploaders(&port).unwrap_err();
            assert!(error.message.contains("invalid accepted release uploaders"));
        };
        refused(&|port| port.release.provider = ReleaseSource::Gitlab);
        refused(&|port| port.release.provider = ReleaseSource::DirectManifest);
        refused(&|port| port.release.accepted_uploaders[0].id = 0);
        refused(&|port| port.release.accepted_uploaders[0].id = 9_007_199_254_740_992);
        refused(&|port| port.release.accepted_uploaders[0].id = 10_137);
        refused(&|port| port.release.accepted_uploaders[1].id = 7);
        refused(&|port| port.release.accepted_uploaders[0].login.clear());
        refused(&|port| port.release.accepted_uploaders[0].login = "x".repeat(65));
        for login in ["name with space", "caf\u{e9}", "a/b", "a.b"] {
            refused(&|port| port.release.accepted_uploaders[0].login = login.into());
        }
        // Without the field, any provider remains valid.
        let mut direct = base.clone();
        direct.release.accepted_uploaders.clear();
        direct.release.provider = ReleaseSource::DirectManifest;
        assert!(validate_accepted_uploaders(&direct).is_ok());
        // The catalog's own validation applies the rule.
        let mut document = Catalog::embedded().unwrap().authoritative_document();
        document
            .ports
            .iter_mut()
            .find(|port| port.id == "shipwright")
            .unwrap()
            .release
            .accepted_uploaders = vec![uploader(0, "zero")];
        assert!(Catalog::from_document(document).is_err());
    }

    use super::*;

    #[test]
    fn updater_switch_routes_pass_their_complete_upstream_switch() {
        // The managed route is safe only while the game starts with this switch.
        let catalog = Catalog::embedded().unwrap();
        let port = catalog.port("blacklabelhq-medievilrecomp").unwrap();
        assert_eq!(port.launch_arguments, ["--disable-updated"]);
        let port = catalog.port("opencommunityedition-opence").unwrap();
        assert_eq!(
            port.launch_environment
                .get("HALO_UPDATE_AUTO")
                .map(String::as_str),
            Some("false")
        );
        assert_eq!(
            port.launch_environment
                .get("HALO_SERVER_AUTO_UPDATE")
                .map(String::as_str),
            Some("off")
        );
    }

    #[test]
    fn windows_tracked_handoff_is_opt_in_and_requires_a_native_windows_executable() {
        let catalog = Catalog::embedded().unwrap();
        // Only reviewed routes opt in; every other embedded port keeps the
        // original child as its whole session.
        assert_eq!(
            catalog
                .ports()
                .iter()
                .filter(|port| port.windows_tracked_handoff)
                .map(|port| port.id.as_str())
                .collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from([
                "bstoney-yt-mercenaries-2-decompilation",
                "cdlewis-snowboardkids-recomp",
                "darkuni-afterburner-climax-recomp",
                "goldeneye-007-n64-pc-port",
                "monster-hunter-portable-3rd-hd-yakumo",
                "opencommunityedition-opence",
                "snap64-recomp",
                "vibecodekun-shantaerecomp",
            ])
        );
        let parse = |edit: &dyn Fn(&mut PortDefinition)| {
            let mut document = catalog.authoritative_document();
            let port = document
                .ports
                .iter_mut()
                .find(|port| port.id == "zelda64-recomp")
                .unwrap();
            port.windows_tracked_handoff = true;
            edit(port);
            Catalog::from_json(&serde_json::to_string(&document).unwrap())
        };
        let accepted = parse(&|_| {}).unwrap();
        let port = accepted.port("zelda64-recomp").unwrap();
        assert!(port.windows_tracked_handoff);
        assert_eq!(
            serde_json::to_value(port).unwrap()["windows_tracked_handoff"],
            serde_json::json!(true)
        );
        assert!(
            serde_json::to_value(catalog.port("zelda64-recomp").unwrap())
                .unwrap()
                .get("windows_tracked_handoff")
                .is_none()
        );
        let batch = parse(&|port| {
            port.executable_hints
                .insert(Platform::WindowsX86_64, vec!["launch.bat".into()]);
        })
        .unwrap_err();
        assert!(
            batch.message.contains("Windows tracked handoff"),
            "{}",
            batch.message
        );
        assert!(
            parse(&|port| {
                port.platforms
                    .retain(|platform| *platform != Platform::WindowsX86_64);
                port.executable_hints.remove(&Platform::WindowsX86_64);
            })
            .is_err()
        );
    }

    #[test]
    fn bstone_original_offers_keep_complete_editions_and_native4_coordinates_separate() {
        let current = Catalog::embedded().unwrap();
        let retained = Catalog::from_json(include_str!(
            "testdata/bstone-retained-native4-2026-10-29.json"
        ))
        .unwrap();
        for (id, profile, count, mode) in [
            (
                "blake-stone-aliens-of-gold-bstone",
                "bstone-aliens-of-gold-originals",
                12,
                "--aog",
            ),
            (
                "blake-stone-planet-strike-bstone",
                "bstone-planet-strike-originals",
                10,
                "--ps",
            ),
        ] {
            let fresh = current.port(id).unwrap();
            let old = retained.port(id).unwrap();
            assert_eq!(fresh.source_profile.as_deref(), Some(profile));
            assert_eq!(fresh.runtime_source_set.len(), count);
            assert_eq!(fresh.persistent_paths, ["profile"]);
            assert_eq!(fresh.windows_temp_directory.as_deref(), Some("profile"));
            assert_eq!(
                fresh.launch_arguments,
                [mode, "--data_dir", "originals", "--profile_dir", "profile"]
            );
            assert_eq!(
                old.launch_arguments,
                [mode, "--data_dir", "originals", "--profile_dir", "."]
            );
            assert!(old.source_profile.is_none());
            assert!(old.runtime_source_set.is_empty());
            assert!(old.persistent_paths.iter().any(|path| path == "originals"));
            assert!(old.persistent_paths.len() > 20);
            assert_ne!(fresh.persistent_paths, old.persistent_paths);
            assert_ne!(fresh.launch_arguments, old.launch_arguments);
            assert_ne!(fresh.persistent_file_patterns, old.persistent_file_patterns);
        }
    }

    #[test]
    fn prepared_source_directory_requires_a_single_reviewed_binding() {
        let input = include_str!("../tests/fixtures/prepared-source-directory.json");
        let catalog = Catalog::from_json(input).unwrap();
        assert_eq!(
            catalog.source_profile("directory-source").unwrap().kind,
            SourceKind::RelativeFileSet
        );
        for (field, value) in [
            ("source_argument_extension", serde_json::json!("zip")),
            ("settings_contract", serde_json::json!("tfe122419-windows")),
            ("shared_preferences", serde_json::json!("smb1r11-windows")),
            ("source_directory_environment", serde_json::json!("true")),
        ] {
            let mut changed: serde_json::Value = serde_json::from_str(input).unwrap();
            changed["ports"][0]["release"]["user_prepared"]["windows-x86-64"][field] = value;
            assert!(Catalog::from_json(&changed.to_string()).is_err(), "{field}");
        }
        for (field, value) in [
            ("adapter", serde_json::json!("n64-recomp-portable")),
            ("source_profile", serde_json::json!(null)),
            ("source_environment", serde_json::json!(null)),
            ("source_environment", serde_json::json!("PATH")),
            ("source_environment", serde_json::json!("FIXTURE_USER_DIR")),
            (
                "windows_runtime_path_policy",
                serde_json::json!("printable-ascii-max-path"),
            ),
            (
                "launch_environment",
                serde_json::json!({"FIXTURE_SOURCE_DIR":"override"}),
            ),
        ] {
            let mut changed: serde_json::Value = serde_json::from_str(input).unwrap();
            changed["ports"][0][field] = value;
            assert!(Catalog::from_json(&changed.to_string()).is_err(), "{field}");
        }
        let mut changed: serde_json::Value = serde_json::from_str(input).unwrap();
        let representation =
            &mut changed["source_catalog"]["identities"][0]["variants"][0]["representations"][0];
        *representation = serde_json::json!({"id":"raw","extensions":["bin"],"kind":"raw-file",
            "identities":[{"scope":"original-file","sha256":"a".repeat(64)}]});
        changed["source_catalog"]["identities"][0]["kind"] = "file".into();
        assert!(Catalog::from_json(&changed.to_string()).is_err());
        changed["ports"][0]["release"]["user_prepared"]["windows-x86-64"]["source_directory_environment"] =
            false.into();
        assert!(Catalog::from_json(&changed.to_string()).is_ok());
    }

    #[test]
    fn managed_tfe_requires_complete_relative_data_and_preserves_historical_primary_route() {
        let catalog = Catalog::embedded().unwrap();
        let port = catalog.port("the-force-engine-dark-forces").unwrap();
        assert_eq!(
            port.managed_initialization,
            Some(crate::ManagedInitialization::TfeDarkForcesPortableV1)
        );
        assert_eq!(port.runtime_source_set.len(), 48);
        assert_eq!(port.runtime_source_hashes.len(), 48);
        let profile = catalog
            .source_profile(port.source_profile.as_deref().unwrap())
            .unwrap();
        assert_eq!(profile.kind, crate::SourceKind::RelativeFileSet);
        assert_eq!(profile.members.len(), 48);
        assert_eq!(
            profile
                .members
                .iter()
                .filter(|member| member.accepted_filenames[0].starts_with("LFD/"))
                .count(),
            44
        );
        assert!(
            port.runtime_mutable_paths
                .iter()
                .any(|path| path == "GameData")
        );
        assert!(
            port.runtime_mutable_paths
                .iter()
                .any(|path| path == ".tfe-preparation")
        );
        assert!(
            !port
                .persistent_paths
                .iter()
                .any(|path| path == "GameData" || path == ".tfe-preparation")
        );
        assert!(
            port.persistent_paths
                .iter()
                .any(|path| path == "DARKPILO.CFG")
        );
        assert!(port.launch_arguments.is_empty());
        assert!(port.release.user_prepared.is_empty());
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        let historical = Catalog::from_json(include_str!(
            "../tests/fixtures/tfe-122420-prepared-historical.json"
        ))
        .unwrap();
        let old = historical.port("the-force-engine-dark-forces").unwrap();
        assert_eq!(old.release.provider, ReleaseSource::UserPrepared);
        assert!(old.managed_initialization.is_none());
        assert_eq!(
            old.source_profile.as_deref(),
            Some("dark-forces-pc-dark-gob")
        );
        assert_eq!(
            catalog
                .source_profile("dark-forces-pc-dark-gob")
                .unwrap()
                .kind,
            SourceKind::File
        );
    }

    #[test]
    fn managed_tfe_lifecycle_evidence_does_not_claim_hands_on_gameplay() {
        let catalog = Catalog::embedded().unwrap();
        let scope = crate::SourceEvidenceScope {
            port_id: "the-force-engine-dark-forces".into(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "30ee44b296f18273842c50c2db5d5e5dccb2bba278d4909881273737f90c4eac".into(),
            ),
            upstream_ref: Some("1.22.420".into()),
            contract_id: Some("the-force-engine-dark-forces-managed-data".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "dark-forces-pc-complete-installed-data".into(),
                    variant_id: "owned-pc-installed-data".into(),
                    representation_id: "relative-data-files".into(),
                },
            },
            check_version: Some("tfe-managed-windows-v1".into()),
        };
        let assessment = catalog
            .source_catalog()
            .unwrap()
            .assess_qualification(&scope);
        assert_eq!(
            assessment.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            assessment.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            assessment.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        assert!(
            catalog
                .port("the-force-engine-dark-forces")
                .unwrap()
                .manually_validated_platforms
                .is_empty()
        );
    }

    #[test]
    fn managed_racewave_evidence_keeps_startup_separate_from_hands_on_support() {
        let catalog = Catalog::embedded().unwrap();
        let source = catalog.source_catalog().unwrap();
        let rows: Vec<_> = source
            .qualification
            .iter()
            .filter(|row| {
                row.scope.check_version.as_deref() == Some("racewave46-managed-windows-v1")
            })
            .collect();
        assert_eq!(rows.len(), 2);
        let assessment = source.assess_qualification(&rows[0].scope);
        assert_eq!(
            assessment.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            assessment.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            assessment.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        let port = catalog.port("wave-race-64-racewave46").unwrap();
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
    }
    #[test]
    fn managed_regaiden_evidence_keeps_startup_separate_from_hands_on_support() {
        let catalog = Catalog::embedded().unwrap();
        let source = catalog.source_catalog().unwrap();
        let rows: Vec<_> = source
            .qualification
            .iter()
            .filter(|row| row.scope.check_version.as_deref() == Some("regaiden-managed-windows-v1"))
            .collect();
        assert_eq!(rows.len(), 2);
        let assessment = source.assess_qualification(&rows[0].scope);
        assert_eq!(
            assessment.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            assessment.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            assessment.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        let mut other_artifact = rows[0].scope.clone();
        other_artifact.artifact_sha256 = Some("0".repeat(64));
        assert_eq!(
            source
                .assess_qualification(&other_artifact)
                .automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
        let port = catalog.port("resident-evil-gaiden-recomp").unwrap();
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
    }
    use sha2::{Digest, Sha256};

    #[test]
    fn proposal_inspection_binds_declared_checks_to_exact_bytes_without_mutation() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("proposal.json");
        std::fs::write(&path, EMBEDDED_CATALOG).unwrap();
        let report = Catalog::inspect_proposal(&path).unwrap();
        assert_eq!(
            report.input_sha256,
            hex::encode(Sha256::digest(EMBEDDED_CATALOG.as_bytes()))
        );
        assert_eq!(report.input_bytes, EMBEDDED_CATALOG.len() as u64);
        let catalog = Catalog::embedded().unwrap();
        assert_eq!(report.ports.len(), catalog.ports().len());
        for (checked, port) in report.ports.iter().zip(catalog.ports()) {
            assert_eq!(checked.port_id, port.id);
            assert_eq!(
                checked.definition_sha256,
                hex::encode(Sha256::digest(serde_json::to_vec(port).unwrap()))
            );
            let mut canonical = serde_json::to_value(port).unwrap();
            canonical.sort_all_objects();
            assert_eq!(
                checked.observation_definition_sha256,
                hex::encode(Sha256::digest(serde_json::to_vec(&canonical).unwrap()))
            );
            // Field-order serialization is a different, retained legacy contract.
            assert_ne!(
                checked.observation_definition_sha256,
                checked.definition_sha256
            );
            assert_eq!(checked.check, "catalog-declared-contract-validation");
        }
        assert!(report.scope.contains("no trust"));
        assert_eq!(std::fs::read(&path).unwrap(), EMBEDDED_CATALOG.as_bytes());
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
    }

    #[test]
    fn proposal_inspection_refuses_unsafe_or_unsupported_declarations_and_duplicate_keys() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("proposal.json");
        for field in [
            "persistent_paths",
            "executable_hints",
            "adapter",
            "source_profile",
        ] {
            let mut value: serde_json::Value = serde_json::from_str(EMBEDDED_CATALOG).unwrap();
            value["ports"][0][field] = match field {
                "persistent_paths" => serde_json::json!(["../escape"]),
                "executable_hints" => serde_json::json!({"windows-x86-64": ["../escape.exe"]}),
                "adapter" => serde_json::json!("unimplemented-policy-template"),
                _ => serde_json::json!("missing-proposal-source"),
            };
            std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
            assert!(Catalog::inspect_proposal(&path).is_err(), "{field}");
        }
        std::fs::write(
            &path,
            br#"{"schema_version":2,"ports":[],"ports":[],"source_catalog":{}}"#,
        )
        .unwrap();
        assert!(Catalog::inspect_proposal(&path).is_err());
    }

    #[test]
    fn proposal_inspection_bounds_file_and_refuses_malformed_inputs() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("proposal.json");
        assert!(Catalog::inspect_proposal(root.path()).is_err());
        for bytes in [vec![0xff], b"{".to_vec(), vec![b' '; 4 * 1024 * 1024 + 1]] {
            std::fs::write(&path, bytes).unwrap();
            assert!(Catalog::inspect_proposal(&path).is_err());
        }
        // The generated catalog may outgrow the legacy 4 MiB client floor:
        // local inspection follows the supported generated-catalog bound.
        let bound = crate::signed_catalog::MAX_CATALOG_BYTES;
        for length in [above_legacy_catalog_floor(), bound] {
            std::fs::write(&path, padded_catalog(length)).unwrap();
            Catalog::inspect_proposal(&path).unwrap_or_else(|error| panic!("{length}: {error:?}"));
        }
        // Past the catalog read bound the file is refused before it is read
        // whole, never truncated to a parsable prefix.
        std::fs::write(&path, padded_catalog(bound + 1)).unwrap();
        let error = Catalog::inspect_proposal(&path).unwrap_err();
        assert!(error.message.contains("bounded regular file"), "{error:?}");
    }

    /// The complete generated catalog padded with insignificant whitespace to
    /// exactly `length` bytes, so a size bound is probed with an otherwise
    /// valid catalog however far the embedded catalog grows.
    fn padded_catalog(length: usize) -> String {
        let bound = crate::signed_catalog::MAX_CATALOG_BYTES;
        assert!(
            EMBEDDED_CATALOG.len() <= bound,
            "generated catalog is {} bytes, above its supported {bound}-byte bound",
            EMBEDDED_CATALOG.len()
        );
        let padding = length
            .checked_sub(EMBEDDED_CATALOG.len())
            .unwrap_or_else(|| {
                panic!(
                    "generated catalog is {} bytes, already above the {length}-byte probe",
                    EMBEDDED_CATALOG.len()
                )
            });
        let mut bytes = EMBEDDED_CATALOG.to_owned();
        bytes.push_str(&" ".repeat(padding));
        bytes
    }

    /// A probe length strictly above the legacy floor, never below the
    /// generated catalog itself.
    fn above_legacy_catalog_floor() -> usize {
        EMBEDDED_CATALOG
            .len()
            .max(crate::signed_catalog::LEGACY_MAX_CATALOG_BYTES + 1)
    }

    #[cfg(feature = "qualification-fixtures")]
    #[test]
    fn qualification_catalog_follows_the_generated_catalog_bound() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("qualification-catalog.json");
        let bound = crate::signed_catalog::MAX_CATALOG_BYTES;
        for length in [above_legacy_catalog_floor(), bound] {
            std::fs::write(&path, padded_catalog(length)).unwrap();
            Catalog::read_qualification_catalog(&path)
                .unwrap_or_else(|error| panic!("{length}: {error:?}"));
        }
        std::fs::write(&path, padded_catalog(bound + 1)).unwrap();
        let error = Catalog::read_qualification_catalog(&path).unwrap_err();
        assert!(error.message.contains("bounded regular file"), "{error:?}");
        let error = Catalog::read_qualification_catalog(Path::new("qualification-catalog.json"))
            .unwrap_err();
        assert!(error.message.contains("must be absolute"), "{error:?}");
    }

    const SCHEMA_1_ADMISSION_BASELINE: &str =
        include_str!("../catalog/catalog-schema1-admission-baseline.json");
    const SCHEMA_1_CATALOG_FIXTURE: &str = include_str!("../catalog/catalog-schema1-fixture.json");

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReviewedLegacyAdditions {
        source_profile_ids: Vec<String>,
        port_ids: Vec<String>,
    }

    fn reviewed_legacy_additions(legacy: &Catalog, current: &Catalog) -> ReviewedLegacyAdditions {
        let additions: ReviewedLegacyAdditions = serde_json::from_str(include_str!(
            "../catalog/catalog-legacy-additions-fixture.json"
        ))
        .expect("independently reviewed additive expectations");
        for (ids, frozen) in [
            (
                &additions.source_profile_ids,
                legacy
                    .document()
                    .source_profiles
                    .iter()
                    .map(|profile| profile.id.as_str())
                    .collect::<HashSet<_>>(),
            ),
            (
                &additions.port_ids,
                legacy
                    .document()
                    .ports
                    .iter()
                    .map(|port| port.id.as_str())
                    .collect::<HashSet<_>>(),
            ),
        ] {
            assert!(!ids.is_empty());
            assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
            // Ascending order lets concurrent additions merge instead of colliding at the end.
            if let Some(pair) = ids.windows(2).find(|pair| pair[0] >= pair[1]) {
                panic!(
                    "keep reviewed legacy addition IDs in ascending order; move {:?} before {:?}",
                    pair[1], pair[0]
                );
            }
            for id in ids {
                assert!(
                    id.split('-').all(|part| !part.is_empty()
                        && part
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())),
                    "invalid expected identity: {id}"
                );
                assert!(
                    !frozen.contains(id.as_str()),
                    "expected addition overlaps legacy: {id}"
                );
            }
        }
        for id in &additions.source_profile_ids {
            assert!(
                current
                    .source_catalog()
                    .unwrap()
                    .identities
                    .iter()
                    .any(|profile| &profile.id == id),
                "missing independently expected profile: {id}"
            );
        }
        for id in &additions.port_ids {
            assert!(
                current.port(id).is_ok(),
                "missing independently expected port: {id}"
            );
        }
        additions
    }

    fn canonical_json(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    canonical_json(item);
                }
            }
            serde_json::Value::Object(object) => {
                for item in object.values_mut() {
                    canonical_json(item);
                }
                object.sort_keys();
            }
            _ => {}
        }
    }

    fn contract_digest(mut value: serde_json::Value) -> String {
        canonical_json(&mut value);
        hex::encode(Sha256::digest(serde_json::to_vec(&value).unwrap()))
    }

    #[test]
    fn direct_release_urls_remain_https_by_default() {
        assert!(valid_direct_release_url(
            "https://downloads.example.invalid/fixture.zip"
        ));
        #[cfg(not(feature = "qualification-fixtures"))]
        assert!(!valid_direct_release_url(
            "http://127.0.0.1:43210/fixture.tar.gz"
        ));
    }

    #[test]
    fn regaiden_exact_shared_preferences_catalog_roundtrips_and_refuses_weakened_routes() {
        let input = include_str!("../tests/fixtures/regaiden-041-shared-preferences.json");
        let catalog = Catalog::from_json(input).unwrap();
        let port = catalog.port("resident-evil-gaiden-recomp").unwrap();
        let runtime = &port.release.user_prepared[&Platform::WindowsX86_64];
        assert_eq!(
            runtime.immutable_tree_sha256,
            "0dee3194883214a9842093ca511a899ca0a95689e01c837e8f0546655daeb4ef"
        );
        assert_eq!(
            runtime.shared_preferences,
            Some(crate::PreparedSharedPreferencesContract::Regaiden041Windows)
        );
        assert_eq!(port.launch_arguments, ["--save-dir", "saves"]);
        assert!(port.persistent_paths.is_empty());
        let projected = serde_json::to_string(catalog.document()).unwrap();
        let reread = Catalog::from_json(&projected).unwrap();
        assert_eq!(
            serde_json::to_value(reread.port(&port.id).unwrap()).unwrap(),
            serde_json::to_value(port).unwrap()
        );
        for (field, value) in [
            (
                "launch_arguments",
                serde_json::json!(["--rom", "other.gbc"]),
            ),
            ("runtime_subdirectory", serde_json::json!("other")),
            ("platforms", serde_json::json!(["linux-x86-64"])),
        ] {
            let mut changed: serde_json::Value = serde_json::from_str(input).unwrap();
            changed["ports"][0][field] = value;
            assert!(Catalog::from_json(&changed.to_string()).is_err());
        }
        for (field, value) in [
            ("archive_sha256", serde_json::json!("a".repeat(64))),
            ("source_argument_extension", serde_json::json!(null)),
            ("mutable_paths", serde_json::json!(["."])),
            ("shared_preferences", serde_json::json!("arbitrary-path")),
        ] {
            let mut changed: serde_json::Value = serde_json::from_str(input).unwrap();
            changed["ports"][0]["release"]["user_prepared"]["windows-x86-64"][field] = value;
            assert!(Catalog::from_json(&changed.to_string()).is_err());
        }
    }

    #[test]
    fn dkc3_historical_prepared_route_retains_its_original_qualification_scope() {
        let catalog = Catalog::from_json(include_str!(
            "../tests/fixtures/dkc3-006-prepared-historical.json"
        ))
        .unwrap();
        let port = catalog.port("dkc3-recomp").unwrap();
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.release.provider, ReleaseSource::UserPrepared);
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert!(port.persistent_paths.is_empty());
        assert!(port.runtime_source_filename.is_none());
        assert!(port.setup_executable_hints.is_empty());
        assert!(port.launch_arguments.is_empty());
        assert!(port.release.direct.is_empty());
        assert!(port.release.asset_hints.is_empty());
        assert_eq!(port.launch_environment.len(), 1);
        assert_eq!(port.launch_environment["SNESRECOMP_NO_LAUNCHER"], "1");
        let runtime = &port.release.user_prepared[&Platform::WindowsX86_64];
        assert_eq!(runtime.version, "v0.0.6");
        assert_eq!(runtime.archive_name, "DKC3Recomp-v0.0.6-windows-x64.zip");
        assert_eq!(runtime.archive_size, 6_009_000);
        assert_eq!(
            runtime.archive_sha256,
            "b4965c2cb6d13ce972bc72796e15840d1c1c50e9cb28c748ff213ae145f75e11"
        );
        assert_eq!(runtime.executable, "DKC3Recomp.exe");
        assert_eq!(
            runtime.immutable_tree_sha256,
            "3b8e1a483ada9a544a084717eba4eeb5c8f4b7168cda85b3697776f1a0dacdee"
        );
        assert_eq!(runtime.source_argument_extension.as_deref(), Some("sfc"));
        assert_eq!(
            runtime.mutable_paths,
            [
                "saves",
                "launcher.cfg",
                "rom.cfg",
                "performance.log",
                "diagnostics",
                "keybinds.ini",
                ".snesrecomp_write_probe"
            ]
        );
        let source_catalog = catalog.source_catalog().unwrap();
        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(runtime.archive_sha256.clone()),
            upstream_ref: Some(runtime.version.clone()),
            contract_id: Some("dkc3-recomp-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "dkc3-na-en-fr".into(),
                    variant_id: "north-america-en-fr".into(),
                    representation_id: "headerless-sfc".into(),
                },
            },
            check_version: Some("dkc3-prepared-windows-qualification-v1".into()),
        };
        let qualification = source_catalog.assess_qualification(&scope);
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.known_failure,
            crate::QualificationEvidenceState::Failed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        let different_artifact = crate::SourceEvidenceScope {
            artifact_sha256: Some("0".repeat(64)),
            ..scope
        };
        let unqualified = source_catalog.assess_qualification(&different_artifact);
        assert_eq!(
            unqualified.automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            unqualified.known_failure,
            crate::QualificationEvidenceState::Missing
        );
        let profile = catalog.source_profile("dkc3-na-en-fr").unwrap();
        assert_eq!(port.source_profile.as_deref(), Some(profile.id.as_str()));
        assert_eq!(profile.accepted_extensions, ["sfc"]);
        assert!(profile.accepted_sha1.is_empty());
        assert_eq!(
            profile.accepted_sha256,
            ["2277a2d8dddb01fe5cb0ae9a0fa225d42b3a11adccaeafa18e3c339b3794a32b"]
        );
    }

    #[test]
    fn sonic1_v120_settings_files_are_an_additive_data_policy_successor() {
        let catalog = Catalog::embedded().unwrap();
        let port = catalog.port("sonic-the-hedgehog-recomp").unwrap();
        let added = [
            "sonic1-sound.ini",
            "sonic1-bug-fixes.ini",
            "sonic1-easy-access.ini",
        ];
        // The settings files are appended, so existing installations keep
        // their namespace and adopt the files from their active runtime.
        let predecessor = crate::archive_data::lineage_member_with_paths(
            port,
            &port.persistent_paths[..port.persistent_paths.len() - added.len()],
        )
        .unwrap();
        assert_eq!(
            crate::archive_data::added_paths(&predecessor, port)
                .unwrap()
                .unwrap(),
            added
        );
        assert_eq!(
            predecessor
                .archive_data_compatibility_v1
                .as_ref()
                .unwrap()
                .shared_paths,
            ["game.bin", "settings.ini", "rom-Sonic1.cfg"]
        );
        // The reviewed packages stay first; v1.2.0 is appended.
        let contract = catalog
            .source_catalog()
            .unwrap()
            .contracts
            .iter()
            .find(|contract| contract.id == "sonic-the-hedgehog-recomp-game-source")
            .unwrap();
        assert_eq!(
            contract
                .applicability
                .iter()
                .map(|binding| binding.upstream_ref.as_str())
                .collect::<Vec<_>>(),
            ["v0.6.0", "v0.7.3", "v0.8.3", "v1.2.0"]
        );
        assert_eq!(
            contract.applicability[3].artifact_sha256.as_deref(),
            Some("fa01c42f2e04251e8fbce5c4bd2ec7ff75c2c8b8f3e01df1cf265b08c6c6c3c2")
        );
        assert!(
            contract
                .evidence_ids
                .iter()
                .any(|id| id == "sonic-the-hedgehog-recomp-1-2-0-source-contract")
        );
    }

    #[test]
    fn managed_snes_genesis_routes_pin_source_copies_without_inheriting_gameplay() {
        let catalog = Catalog::embedded().unwrap();
        for (id, filename, original_sha256) in [
            (
                "dkc3-recomp",
                "dkc3.sfc",
                "2277a2d8dddb01fe5cb0ae9a0fa225d42b3a11adccaeafa18e3c339b3794a32b",
            ),
            (
                "super-mario-world-recomp",
                "smw.sfc",
                "0838e531fe22c077528febe14cb3ff7c492f1f5fa8de354192bdff7137c27f5b",
            ),
            (
                "the-legend-of-zelda-a-link-to-the-past-snes-recomp",
                "zelda.sfc",
                "66871d66be19ad2c34c927d6b14cd8eb6fc3181965b6e517cb361f7316009cfb",
            ),
            (
                "sonic-the-hedgehog-recomp",
                "game.bin",
                "46160baa06362c711c9f1a5017cb7371026444936c8af5e93a78996cf32ff2a6",
            ),
            (
                "sonic-the-hedgehog-2-recomp",
                "game.bin",
                "193bc4064ce0daf27ea9e908ed246d87ec576cc294833badebb590b6ad8e8f6b",
            ),
            (
                "sonic-3-and-knuckles-recomp",
                "game.bin",
                "fba0677fde9f76df93f3e98d6310d8af68b9847bde16e253d73cd4dd8134ed23",
            ),
        ] {
            let port = catalog.port(id).unwrap();
            assert_eq!(port.release.provider, ReleaseSource::Github, "{id}");
            assert!(port.release.direct.is_empty(), "{id}");
            assert!(
                !port.release.asset_hints[&Platform::WindowsX86_64].is_empty(),
                "{id}"
            );
            assert!(port.release.user_prepared.is_empty(), "{id}");
            assert_eq!(port.platforms, [Platform::WindowsX86_64], "{id}");
            assert_eq!(
                port.runtime_source_filename.as_deref(),
                Some(filename),
                "{id}"
            );
            // SNES dumps may carry a copier header; the runtime gets the content.
            let expected = if filename.ends_with(".sfc") {
                RuntimeSourceMaterialization::SnesHeaderless
            } else {
                RuntimeSourceMaterialization::Copy
            };
            assert_eq!(port.runtime_source_materialization, Some(expected), "{id}");
            assert!(
                port.persistent_paths.iter().any(|path| path == filename),
                "{id}"
            );
            assert_eq!(
                port.runtime_source_hashes[filename], original_sha256,
                "{id}"
            );
            assert_eq!(
                port.windows_runtime_path_policy,
                Some(crate::WindowsRuntimePathPolicy::PrintableAsciiMaxPath),
                "{id}"
            );
            assert_eq!(
                port.presentation.as_ref().unwrap().manual_setup.is_some(),
                matches!(
                    id,
                    "dkc3-recomp" | "sonic-3-and-knuckles-recomp" | "super-mario-world-recomp"
                ),
                "{id}"
            );
            assert!(port.automated_tested_platforms.is_empty(), "{id}");
            assert!(port.manually_validated_platforms.is_empty(), "{id}");
        }
        for id in ["sonic-the-hedgehog-2-recomp", "sonic-3-and-knuckles-recomp"] {
            let port = catalog.port(id).unwrap();
            assert_eq!(port.launch_arguments, ["--no-launcher", "game.bin"]);
            for diagnostic in ["ramdump_native.bin", "last_error.log"] {
                assert!(
                    port.runtime_mutable_paths
                        .iter()
                        .any(|path| path == diagnostic)
                );
                assert!(!port.persistent_paths.iter().any(|path| path == diagnostic));
            }
        }
        // Existing captures keep the original pin and exact source identity.
        let historical = crate::test_fixture::historical_runtime_maintenance_catalog();
        let retained = crate::installed_contract::InstalledContract::capture(
            &historical,
            "sonic-3-and-knuckles-recomp",
        )
        .unwrap()
        .catalog("sonic-3-and-knuckles-recomp")
        .unwrap();
        let old = retained.port("sonic-3-and-knuckles-recomp").unwrap();
        let current = catalog.port(&old.id).unwrap();
        assert_eq!(old.release.provider, ReleaseSource::DirectManifest);
        assert_eq!(
            old.release.direct[&Platform::WindowsX86_64].version,
            "v0.5.3"
        );
        assert_eq!(old.runtime_source_hashes, current.runtime_source_hashes);
        assert_eq!(old.launch_arguments, current.launch_arguments);
        assert!(!old.persistent_paths.iter().any(|p| p.ends_with(".thumb")));
        assert!(
            current
                .persistent_paths
                .iter()
                .any(|p| p == "native_save_1.bin.thumb")
        );
        let sonic2 = catalog.port("sonic-the-hedgehog-2-recomp").unwrap();
        for campaign in [
            "sonic2-campaign.srm",
            "sonic2-campaign.srm.bak",
            "sonic2-campaign.sav",
            "sonic2-campaign.sav.bak",
        ] {
            assert!(sonic2.persistent_paths.iter().any(|path| path == campaign));
        }
        // v0.9.23's default-on replay recorder is disposable diagnostics:
        // adding a persistent path would hold receipt-governed installations.
        assert!(
            sonic2
                .runtime_mutable_paths
                .iter()
                .any(|path| path == "logs")
        );
        assert!(!sonic2.persistent_paths.iter().any(|path| path == "logs"));
        // The reviewed v0.8.3 package stays first; v0.9.23 is appended.
        let sonic2_contract = catalog
            .source_catalog()
            .unwrap()
            .contracts
            .iter()
            .find(|contract| contract.id == "sonic-the-hedgehog-2-recomp-game-source")
            .unwrap();
        assert_eq!(
            sonic2_contract
                .applicability
                .iter()
                .map(|binding| (
                    binding.upstream_ref.as_str(),
                    binding.artifact_sha256.as_deref().unwrap()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "v0.8.3",
                    "c526ad6fbdbcc83619e0daf8711a7c09699d63541003be4cc4bbdef11877901f"
                ),
                (
                    "v0.9.23",
                    "d6c19d29efa7578afd3468b61495f164358e5bf828ed09fb3e990c10518fd5dc"
                ),
            ]
        );
        assert_eq!(
            serde_json::to_value(&sonic2.persistent_file_patterns).unwrap(),
            serde_json::json!([
                {"prefix": "sonic2-campaign.srm.", "suffix": ".tmp"},
                {"prefix": "sonic2-campaign.sav.", "suffix": ".tmp"}
            ])
        );
    }

    #[test]
    fn mstan_snes_bindings_append_newest_releases_without_the_preloaded_mod_state() {
        let catalog = Catalog::embedded().unwrap();
        let sources = catalog.source_catalog().unwrap();
        let bindings = |id: &str| {
            sources
                .contracts
                .iter()
                .find(|contract| contract.id == id)
                .unwrap()
                .applicability
                .iter()
                .map(|binding| {
                    (
                        binding.upstream_ref.as_str(),
                        binding.artifact_sha256.as_deref().unwrap(),
                    )
                })
                .collect::<Vec<_>>()
        };
        // Super Mario World v0.15.9 and A Link to the Past v0.6.6 move their
        // mod selection to mods/preloaded/state.toml. Declaring it would widen
        // the persistence scope in every existing ready-archive receipt, and
        // managed play skips the launcher, so it never changes the selection
        // from the package default. The newest packages are appended after the
        // reviewed ones and the pair is declared as disposable runtime output.
        for (id, contract, rows, evidence) in [
            (
                "super-mario-world-recomp",
                "super-mario-world-recomp-game-source",
                [
                    (
                        "v0.12.0",
                        "1609aa46af51b9839c30d45ebac0c6bb8341a501fae22be4653486a71eab19fd",
                    ),
                    (
                        "v0.15.9",
                        "8603cc1097348284215f09c1de644026dafb96ea4da7533bbdf5d3f02fc0ef82",
                    ),
                    (
                        "v0.15.10",
                        "d85a36e2c59d67685a26cb4fa0835079ff732e11720eb080ec0aa74fe09126dc",
                    ),
                ]
                .as_slice(),
                [
                    "super-mario-world-recomp-0-12-0-source-contract",
                    "super-mario-world-recomp-0-15-9-source-contract",
                    "super-mario-world-recomp-0-15-10-source-contract",
                ]
                .as_slice(),
            ),
            (
                "the-legend-of-zelda-a-link-to-the-past-snes-recomp",
                "the-legend-of-zelda-a-link-to-the-past-snes-recomp-game-source",
                [
                    (
                        "v0.6.1",
                        "b53f5ab77d24dfda07caacd413d465795f150dfc0a8ce65cfeb3a05677924632",
                    ),
                    (
                        "v0.6.6",
                        "53b613b86e87bfacc8462f485047c7fd22f82886dac69087aa0f0ef15eca7be2",
                    ),
                ]
                .as_slice(),
                [
                    "the-legend-of-zelda-a-link-to-the-past-snes-recomp-0-6-1-source-contract",
                    "the-legend-of-zelda-a-link-to-the-past-snes-recomp-0-6-6-source-contract",
                ]
                .as_slice(),
            ),
        ] {
            let port = catalog.port(id).unwrap();
            assert!(
                !port
                    .persistent_paths
                    .iter()
                    .any(|path| path.starts_with("mods/preloaded")),
                "{id}"
            );
            for path in ["mods/state.toml", "mods/state.toml.tmp"] {
                assert!(
                    port.persistent_paths.iter().any(|p| p == path),
                    "{id}: {path}"
                );
            }
            for path in ["mods/preloaded/state.toml", "mods/preloaded/state.toml.tmp"] {
                assert!(
                    port.runtime_mutable_paths.iter().any(|p| p == path),
                    "{id}: {path}"
                );
            }
            assert!(port.archive_data_compatibility_v1.is_none(), "{id}");
            assert!(port.managed_acquisition_hold.is_none(), "{id}");
            assert_eq!(bindings(contract), rows, "{id}");
            let contract = sources
                .contracts
                .iter()
                .find(|candidate| candidate.id == contract)
                .unwrap();
            assert_eq!(contract.evidence_ids, evidence, "{id}");
        }
        // Super Metroid v0.4.5 keeps the v0.4.2 writer set and is appended after
        // the reviewed packages; its partitioned data policy is unchanged.
        let metroid = catalog.port("super-metroid-recomp").unwrap();
        assert!(metroid.archive_data_compatibility_v1.is_some());
        assert_eq!(
            bindings("super-metroid-recomp-game-source"),
            [
                (
                    "v0.3.12",
                    "2b864f287e971f4ed8fa4205b69927ab43ecce5b1a4e79d08a8bd7530c3d87c9",
                ),
                (
                    "v0.4.2",
                    "72b7c179b855fba9404eec07abdbacefaffa4c67898f5c5232f0b1444b73d531",
                ),
                (
                    "v0.4.5",
                    "337c1daa92bc74b6f7dcd881366d9791b8d7bb0710b1c945f5b88ee07d20a314",
                ),
            ]
        );
        // Each affected release has four exact artifacts excluded because
        // relaunch can create an untracked successor process.
        let hold = metroid.managed_acquisition_hold.as_ref().unwrap();
        assert_eq!(hold.excluded_artifacts.len(), 8);
        for version in ["v0.4.6", "v0.4.7"] {
            assert_eq!(
                hold.excluded_artifacts
                    .iter()
                    .filter(|artifact| artifact.version == version)
                    .count(),
                4,
                "{version}"
            );
        }
        // The Windows packages plus each release's published Linux and Mac
        // siblings, all matching their release SHA256SUMS.
        assert_eq!(
            hold.reviewed_artifacts
                .iter()
                .map(|artifact| (artifact.version.as_str(), artifact.sha256.as_str()))
                .collect::<Vec<_>>(),
            [
                (
                    "v0.4.2",
                    "72b7c179b855fba9404eec07abdbacefaffa4c67898f5c5232f0b1444b73d531",
                ),
                (
                    "v0.4.2",
                    "b2fbc6a301edaab07efd8d52a2b17ea098e4f890d6f6308056c9ce6395acee5a",
                ),
                (
                    "v0.4.2",
                    "a0b9faa72f8bad0e12d7f9ff49541c0088478f7e79d56ebfaccf8fcd8dfc89a2",
                ),
                (
                    "v0.4.2",
                    "2e283b20410edb61df3fff7805c06af3bfbeaa842ccf17666d1f59462f7c79f8",
                ),
                (
                    "v0.4.5",
                    "337c1daa92bc74b6f7dcd881366d9791b8d7bb0710b1c945f5b88ee07d20a314",
                ),
                (
                    "v0.4.5",
                    "72e6d67a0de4115a1bd943cd33d9e2e2a282315b6f6bd84199c0d05b83f65cbe",
                ),
                (
                    "v0.4.5",
                    "938499cd2e2ac3e511e8295cd94f51e0bbcb7315f9dc62cd7073818df4987c14",
                ),
                (
                    "v0.4.5",
                    "08dbb8cc0eba47bd42a3311bb92d3b695a7339ef37be77c3a45e7f69cc8c9946",
                ),
            ]
        );
        assert!(hold.reason.contains("Quit to launcher"));
        assert!(hold.reason.contains("use Exit"));
        assert!(!hold.reviewed_artifacts.iter().any(|artifact| {
            artifact.sha256 == "9a765fdc4ce80ac9cf6147f776f98220b7013ed36210e71f4053463496ec8429"
        }));
    }

    #[test]
    fn managed_dkc3_lifecycle_does_not_erase_its_known_startup_failure() {
        let catalog = Catalog::embedded().unwrap();
        let scope = crate::SourceEvidenceScope {
            port_id: "dkc3-recomp".into(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "b4965c2cb6d13ce972bc72796e15840d1c1c50e9cb28c748ff213ae145f75e11".into(),
            ),
            upstream_ref: Some("v0.0.6".into()),
            contract_id: Some("dkc3-recomp-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "dkc3-na-en-fr".into(),
                    variant_id: "north-america-en-fr".into(),
                    representation_id: "headerless-sfc".into(),
                },
            },
            check_version: Some("snes-genesis-managed-windows-v1".into()),
        };
        let assessment = catalog
            .source_catalog()
            .unwrap()
            .assess_qualification(&scope);
        assert_eq!(
            assessment.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            assessment.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            assessment.known_failure,
            crate::QualificationEvidenceState::Failed
        );
        assert_eq!(
            assessment.hands_on,
            crate::QualificationEvidenceState::Missing
        );
    }

    #[test]
    fn f_zero_snes_recomp_keeps_its_scoped_source_and_historical_qualification() {
        let catalog = Catalog::embedded().unwrap();
        let port = catalog.port("f-zero-snes-recomp").unwrap();
        assert_eq!(
            port.windows_runtime_path_policy,
            Some(crate::WindowsRuntimePathPolicy::PrintableAsciiMaxPath)
        );
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
        assert_eq!(
            port.executable_hints[&Platform::WindowsX86_64],
            ["FZeroSNESRecomp.exe"]
        );
        let guide = port
            .presentation
            .as_ref()
            .unwrap()
            .manual_setup
            .as_ref()
            .unwrap();
        assert_eq!(
            guide.help_url.as_deref(),
            Some("https://github.com/RetroPortingToolKit/F-ZeroForever/releases/tag/v1.8.3")
        );
        let hold = port.managed_acquisition_hold.as_ref().unwrap();
        assert_eq!(hold.reviewed_artifacts.len(), 1);
        assert_eq!(hold.reviewed_artifacts[0].version, "v1.8.3");
        assert_eq!(
            hold.reviewed_artifacts[0].sha256,
            "4a97edf9478501ad15d5f66403298e5c983d69558b1839017acbba5c58efe658"
        );
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert_eq!(
            port.persistent_paths,
            [
                "fzero.sfc",
                "config.ini",
                "fzero-video.ini",
                "fzero-video.ini.tmp",
                "keybinds.ini",
                "rom.cfg",
                "saves"
            ]
        );
        assert_eq!(port.runtime_source_filename.as_deref(), Some("fzero.sfc"));
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::SnesHeaderless)
        );
        assert_eq!(
            port.runtime_source_hashes["fzero.sfc"],
            "bf16c3c867c58e2ab061c70de9295b6930d63f29f81cc986f5ecae03e0ad18d2"
        );
        assert!(port.setup_executable_hints.is_empty());
        assert_eq!(port.launch_arguments, ["fzero.sfc"]);
        assert_eq!(port.release.provider, ReleaseSource::Github);
        assert!(port.release.user_prepared.is_empty());
        assert!(port.release.direct.is_empty());
        assert_eq!(port.release.repository, "RetroPortingToolKit/F-ZeroForever");
        assert_eq!(
            port.release.asset_hints[&Platform::WindowsX86_64],
            ["FZeroSNESRecomp-", "-windows-x64.zip"]
        );
        assert_eq!(
            port.runtime_mutable_paths,
            [
                "diagnostics",
                "last_run_report.json",
                ".snesrecomp_write_probe"
            ]
        );
        assert_eq!(
            serde_json::to_value(&port.runtime_mutable_file_patterns).unwrap(),
            serde_json::json!([
                {"prefix": "crash_report_", "suffix": ".json"},
                {"prefix": "crash_minidump_", "suffix": ".dmp"}
            ])
        );
        let source_catalog = catalog.source_catalog().unwrap();
        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "4a97edf9478501ad15d5f66403298e5c983d69558b1839017acbba5c58efe658".into(),
            ),
            upstream_ref: Some("v1.8.3".into()),
            contract_id: Some("f-zero-snes-recomp-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "f-zero-snes-usa".into(),
                    variant_id: "usa".into(),
                    representation_id: "headerless-sfc".into(),
                },
            },
            check_version: Some("fzero-managed-startup-persistence-v1".into()),
        };
        let qualification = source_catalog.assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            qualification.known_failure,
            crate::QualificationEvidenceState::Missing
        );
        let changed_check = crate::SourceEvidenceScope {
            check_version: Some("unexecuted-check-version".into()),
            ..scope.clone()
        };
        assert_eq!(
            source_catalog
                .assess_qualification(&changed_check)
                .automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
        let changed_artifact = crate::SourceEvidenceScope {
            artifact_sha256: Some("0".repeat(64)),
            ..scope
        };
        assert_eq!(
            source_catalog
                .assess_qualification(&changed_artifact)
                .automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
        let profile = catalog.source_profile("f-zero-snes-usa").unwrap();
        assert_eq!(profile.accepted_extensions, ["sfc", "smc"]);
        assert_eq!(
            profile.accepted_sha1,
            ["d3efd32b68f1fe37a82db9d9929b7ca7cc1a3af4"]
        );
        assert_eq!(
            profile.accepted_sha256,
            ["bf16c3c867c58e2ab061c70de9295b6930d63f29f81cc986f5ecae03e0ad18d2"]
        );
    }

    #[test]
    fn frozen_proposed_f_zero_rules_preserve_the_scoped_source_and_historical_qualification() {
        let catalog = Catalog::embedded().unwrap();
        let proposed = crate::test_fixture::proposed_rollout_port("f-zero-snes-recomp");
        let port = &proposed;
        assert_eq!(
            port.windows_runtime_path_policy,
            Some(crate::WindowsRuntimePathPolicy::PrintableAsciiMaxPath)
        );
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
        assert_eq!(
            port.executable_hints[&Platform::WindowsX86_64],
            ["FZeroSNESRecomp.exe"]
        );
        assert!(port.presentation.as_ref().unwrap().manual_setup.is_none());
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert_eq!(
            port.persistent_paths,
            [
                "fzero.sfc",
                "config.ini",
                "fzero-video.ini",
                "fzero-video.ini.tmp",
                "keybinds.ini",
                "rom.cfg",
                "saves"
            ]
        );
        assert_eq!(port.runtime_source_filename.as_deref(), Some("fzero.sfc"));
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::Copy)
        );
        assert_eq!(
            port.runtime_source_hashes["fzero.sfc"],
            "bf16c3c867c58e2ab061c70de9295b6930d63f29f81cc986f5ecae03e0ad18d2"
        );
        assert!(port.setup_executable_hints.is_empty());
        assert_eq!(port.launch_arguments, ["fzero.sfc"]);
        assert!(port.release.user_prepared.is_empty());
        assert_eq!(
            port.runtime_mutable_paths,
            [
                "diagnostics",
                "last_run_report.json",
                ".snesrecomp_write_probe"
            ]
        );
        assert_eq!(
            serde_json::to_value(&port.runtime_mutable_file_patterns).unwrap(),
            serde_json::json!([
                {"prefix": "crash_report_", "suffix": ".json"},
                {"prefix": "crash_minidump_", "suffix": ".dmp"}
            ])
        );
        assert_eq!(port.release.provider, ReleaseSource::Github);
        assert!(port.release.direct.is_empty());
        assert_eq!(port.release.repository, "mstan/FZeroSNESRecomp");
        assert_eq!(
            port.release.asset_hints[&Platform::WindowsX86_64],
            ["FZeroSNESRecomp-", "-windows-x64.zip"]
        );
        let source_catalog = catalog.source_catalog().unwrap();
        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "4a97edf9478501ad15d5f66403298e5c983d69558b1839017acbba5c58efe658".into(),
            ),
            upstream_ref: Some("v1.8.3".into()),
            contract_id: Some("f-zero-snes-recomp-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "f-zero-snes-usa".into(),
                    variant_id: "usa".into(),
                    representation_id: "headerless-sfc".into(),
                },
            },
            check_version: Some("fzero-managed-startup-persistence-v1".into()),
        };
        let qualification = source_catalog.assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            qualification.known_failure,
            crate::QualificationEvidenceState::Missing
        );
        let changed_check = crate::SourceEvidenceScope {
            check_version: Some("unexecuted-check-version".into()),
            ..scope.clone()
        };
        assert_eq!(
            source_catalog
                .assess_qualification(&changed_check)
                .automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
        let changed_artifact = crate::SourceEvidenceScope {
            artifact_sha256: Some("0".repeat(64)),
            ..scope
        };
        assert_eq!(
            source_catalog
                .assess_qualification(&changed_artifact)
                .automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
        let profile = catalog.source_profile("f-zero-snes-usa").unwrap();
        assert_eq!(profile.accepted_extensions, ["sfc", "smc"]);
        assert_eq!(
            profile.accepted_sha1,
            ["d3efd32b68f1fe37a82db9d9929b7ca7cc1a3af4"]
        );
        assert_eq!(
            profile.accepted_sha256,
            ["bf16c3c867c58e2ab061c70de9295b6930d63f29f81cc986f5ecae03e0ad18d2"]
        );
    }

    #[test]
    fn f_zero_snes_recomp_admits_its_content_with_or_without_a_copier_header() {
        let mut document = Catalog::embedded().unwrap().authoritative_document();
        let profile = document
            .source_catalog
            .as_mut()
            .unwrap()
            .identities
            .iter_mut()
            .find(|profile| profile.id == "f-zero-snes-usa")
            .unwrap();
        let crate::SourceRepresentationKind::SnesCopierHeaderOptional { identities } =
            &mut profile.variants[0].representations[0].kind
        else {
            panic!("F-Zero identifies its SNES content with an optional copier header")
        };
        // Exercise this binding with redistributable bytes, never a game ROM. The
        // content is a whole number of KiB, like a cartridge dump.
        let content = (0..2048_u32).map(|index| index as u8).collect::<Vec<_>>();
        identities[0].sha1 = Some(hex::encode(sha1::Sha1::digest(&content)));
        identities[0].sha256 = Some(hex::encode(Sha256::digest(&content)));
        let catalog = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap();
        let temporary = tempfile::tempdir().unwrap();
        for (name, bytes) in [
            ("owned.sfc", content.clone()),
            ("owned.smc", [vec![0xA5_u8; 512], content.clone()].concat()),
        ] {
            let source = temporary.path().join(name);
            std::fs::write(&source, &bytes).unwrap();
            let admitted = crate::source_inspection::inspect(&catalog, "f-zero-snes-usa", &source)
                .unwrap()
                .require_admitted_record()
                .unwrap();
            // The record keeps the file's own identity; only matching ignores the header.
            assert_eq!(admitted.size, bytes.len() as u64, "{name}");
            assert_eq!(
                admitted.sha256,
                hex::encode(Sha256::digest(&bytes)),
                "{name}"
            );
        }
        let source = temporary.path().join("changed.sfc");
        for changed in [
            // Not 512 more than a multiple of 1024, so no header is recognized.
            [vec![0_u8; 511], content.clone()].concat(),
            [vec![0_u8; 1024], content.clone()].concat(),
            // Two headers are not one header.
            [vec![0_u8; 1536], content.clone()].concat(),
            [content.clone(), vec![0_u8; 512]].concat(),
            b"synthetic changed source fixture".to_vec(),
        ] {
            std::fs::write(&source, changed).unwrap();
            assert!(
                crate::source_inspection::inspect(&catalog, "f-zero-snes-usa", &source)
                    .unwrap()
                    .require_admitted_record()
                    .is_err()
            );
        }
    }

    #[test]
    fn copier_header_profiles_require_the_headerless_materialization() {
        let mut document = Catalog::embedded().unwrap().authoritative_document();
        let port = document
            .ports
            .iter_mut()
            .find(|port| port.id == "f-zero-snes-recomp")
            .unwrap();
        port.runtime_source_materialization = Some(RuntimeSourceMaterialization::Copy);
        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(
            error.message.contains("snes-headerless"),
            "{}",
            error.message
        );
        // Any other scope would identify whole files under the optional-header kind.
        let mut document = Catalog::embedded().unwrap().authoritative_document();
        let profile = document
            .source_catalog
            .as_mut()
            .unwrap()
            .identities
            .iter_mut()
            .find(|profile| profile.id == "f-zero-snes-usa")
            .unwrap();
        let crate::SourceRepresentationKind::SnesCopierHeaderOptional { identities } =
            &mut profile.variants[0].representations[0].kind
        else {
            panic!("F-Zero identifies its SNES content with an optional copier header")
        };
        identities[0].scope = crate::DigestScope::OriginalFile;
        assert!(Catalog::from_json(&serde_json::to_string(&document).unwrap()).is_err());
    }

    #[cfg(feature = "qualification-fixtures")]
    #[test]
    fn qualification_direct_release_is_loopback_only() {
        assert!(valid_direct_release_url(
            "http://127.0.0.1:43210/fixture.tar.gz"
        ));
        for rejected in [
            "http://localhost:43210/fixture.tar.gz",
            "http://127.0.0.1/fixture.tar.gz",
            "http://127.0.0.1:43210/fixture.tar.gz?token=secret",
            "http://127.0.0.2:43210/fixture.tar.gz",
            "http://example.invalid:43210/fixture.tar.gz",
        ] {
            assert!(!valid_direct_release_url(rejected), "{rejected}");
        }
    }

    #[test]
    fn schema_1_admission_baseline_covers_every_profile_and_port_binding() {
        let catalog: serde_json::Value = serde_json::from_str(SCHEMA_1_CATALOG_FIXTURE).unwrap();
        assert_eq!(catalog["schema_version"], 1);

        let mut profiles = catalog["source_profiles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|profile| {
                serde_json::json!({
                    "id": profile["id"],
                    "contract_sha256": contract_digest(profile.clone()),
                })
            })
            .collect::<Vec<_>>();
        profiles.sort_by(|left, right| {
            left["id"]
                .as_str()
                .unwrap()
                .cmp(right["id"].as_str().unwrap())
        });

        let mut bindings = catalog["ports"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|port| {
                !port["source_profile"].is_null() || !port["bios_source_profile"].is_null()
            })
            .map(|port| {
                serde_json::json!({
                    "port_id": port["id"],
                    "adapter": port["adapter"],
                    "source_profile": port["source_profile"],
                    "bios_source_profile": port["bios_source_profile"],
                })
            })
            .collect::<Vec<_>>();
        bindings.sort_by(|left, right| {
            left["port_id"]
                .as_str()
                .unwrap()
                .cmp(right["port_id"].as_str().unwrap())
        });

        let actual = serde_json::json!({
            "schema_version": 1,
            "profile_contracts": profiles,
            "port_bindings": {
                "count": bindings.len(),
                "contract_sha256": contract_digest(bindings.into()),
            },
        });
        let expected: serde_json::Value =
            serde_json::from_str(SCHEMA_1_ADMISSION_BASELINE).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn schema_2_compatibility_projection_preserves_every_schema_1_profile() {
        let legacy = Catalog::from_json(SCHEMA_1_CATALOG_FIXTURE).unwrap();
        let migrated =
            Catalog::from_document(Catalog::embedded().unwrap().export_document(2).unwrap())
                .unwrap();
        let additions = reviewed_legacy_additions(&legacy, &migrated);
        assert_eq!(migrated.document().schema_version, 2);
        let source_catalog = migrated.source_catalog().expect("schema-2 authority");
        assert_eq!(
            source_catalog.identities.len(),
            legacy.document().source_profiles.len() + additions.source_profile_ids.len()
        );
        let projected_legacy_profiles = migrated
            .document()
            .source_profiles
            .iter()
            .filter(|profile| !additions.source_profile_ids.contains(&profile.id))
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(
            serde_json::to_value(projected_legacy_profiles).unwrap(),
            serde_json::to_value(&legacy.document().source_profiles).unwrap()
        );
        // Keep frozen port facts except the reviewed metadata/runtime/persistence
        // declarations below. Every source contract remains exact.
        let mut expected_ports = legacy.document().ports.clone();
        let nookery = expected_ports
            .iter_mut()
            .find(|port| port.id == "animal-crossing-pc-port")
            .unwrap();
        assert_eq!(nookery.name, "Animal Crossing PC Port");
        assert_eq!(
            nookery.project_url,
            "https://github.com/flyngmt/ACGC-PC-Port"
        );
        nookery.name = "Animal Crossing — Nookery".into();
        nookery.project_url = "https://github.com/flyngmt/Nookery".into();
        assert_eq!(nookery.release.repository, "flyngmt/ACGC-PC-Port");
        nookery.release.repository = "flyngmt/Nookery".into();
        // Reviewed stable Nookery v1.0.0 package (#4890): a renamed asset and
        // program, an explicit staged-disc argument and pinned data folder, and
        // Nookery's JSON profile beside the retained playtest data paths.
        // Installed playtests keep the frozen recipe in their retained contract.
        let platform = Platform::WindowsX86_64;
        assert_eq!(nookery.release.asset_hints[&platform], ["ACGC-PC-Port"]);
        nookery.release.asset_hints.insert(
            platform,
            vec!["Nookery-v".into(), "-windows-x86_64.zip".into()],
        );
        assert_eq!(nookery.executable_hints[&platform], ["AnimalCrossing.exe"]);
        nookery
            .executable_hints
            .insert(platform, vec!["Nookery.exe".into()]);
        assert!(nookery.launch_arguments.is_empty());
        nookery.launch_arguments = ["--user-dir", ".", "--disc", "rom/GAFE01.iso"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            nookery.persistent_paths,
            ["save", "settings.ini", "keybindings.ini", "texture_pack"]
        );
        nookery
            .persistent_paths
            .extend(["config.json", "config.json.bad", "input.json", "nes_roms"].map(String::from));
        assert!(nookery.runtime_mutable_paths.is_empty());
        nookery.runtime_mutable_paths = vec!["imgui.ini".into()];
        let shipwright = expected_ports
            .iter_mut()
            .find(|port| port.id == "shipwright")
            .unwrap();
        assert!(!shipwright.windows_shipwright_persistence);
        shipwright.windows_shipwright_persistence = true;
        // Historical readers keep the unmodified launch recipe. Only the current
        // definition gains the reviewed upstream update-owner switch.
        let gen1 = expected_ports
            .iter_mut()
            .find(|port| port.id == "gen1recomp")
            .unwrap();
        assert!(gen1.launch_environment.is_empty());
        gen1.launch_environment
            .insert("POKEPORT_PORTMASTER_MANAGED".into(), "1".into());
        // The frozen reader still lists the Mac bundle as managed. Its LOVE-based app
        // has no executable named like the declared hint and links framework folders,
        // so fresh creation no longer offers that route.
        assert!(gen1.platforms.contains(&Platform::MacosAarch64));
        gen1.platforms
            .retain(|platform| !matches!(platform, Platform::MacosX86_64 | Platform::MacosAarch64));
        gen1.executable_hints.remove(&Platform::MacosX86_64);
        gen1.executable_hints.remove(&Platform::MacosAarch64);
        // Gen2Recomped's fused runtime downloads newer Lua payloads into its shared
        // LOVE save folder. Its managed definitions switched that to notify-only
        // before the route moved to registration (see the move below).
        for id in ["gen2recomp-gold", "gen2recomp-silver", "gen2recomp-crystal"] {
            let port = expected_ports
                .iter_mut()
                .find(|port| port.id == id)
                .unwrap();
            assert!(
                !port
                    .launch_environment
                    .contains_key("POKEPORT_NOTIFY_ONLY_UPDATES")
            );
            port.launch_environment
                .insert("POKEPORT_NOTIFY_ONLY_UPDATES".into(), "1".into());
        }
        // Reviewed Unix route corrections after the frozen input. Three disk-image-only
        // Mac routes became a handoff, and the Linux AppImage and Spaghettify
        // executables are now named in the declared hints.
        for id in ["shipwright", "2ship2harkinian", "lighthouse"] {
            let port = expected_ports
                .iter_mut()
                .find(|port| port.id == id)
                .unwrap();
            port.platforms.retain(|platform| {
                !matches!(platform, Platform::MacosX86_64 | Platform::MacosAarch64)
            });
            for platform in [Platform::MacosX86_64, Platform::MacosAarch64] {
                port.executable_hints.remove(&platform);
                port.release.asset_hints.remove(&platform);
            }
        }
        // Tomba Recompiled's upstream publishes no current Linux or macOS package, so
        // fresh creation offers Windows only while the frozen reader keeps the old claim.
        let tomba = expected_ports
            .iter_mut()
            .find(|port| port.id == "tomba-recompiled")
            .unwrap();
        tomba
            .platforms
            .retain(|platform| *platform == Platform::WindowsX86_64);
        for platform in [
            Platform::LinuxX86_64,
            Platform::MacosX86_64,
            Platform::MacosAarch64,
        ] {
            tomba.executable_hints.remove(&platform);
            tomba.release.asset_hints.remove(&platform);
        }
        // Thirteen managed PSX Linux packages bundle a Python terminfo tree whose paths
        // collide by letter case, which extraction refuses. Fresh creation stops offering
        // Linux for them while the frozen reader keeps the old claim.
        for id in [
            "bomberman-fantasy-race-recompiled",
            "bomberman-party-edition-recompiled",
            "bomberman-world-recompiled",
            "final-fantasy-vii-recompiled",
            "jedi-power-battles-recompiled",
            "klonoa-door-to-phantomile-recompiled",
            "legend-of-mana-recompiled",
            "marvel-vs-capcom-recompiled",
            "masters-of-teras-kasi-recompiled",
            "metal-slug-x-recompiled",
            "rampage-through-time-recompiled",
            "street-fighter-alpha-3-recompiled",
            "twisted-metal-4-recompiled",
        ] {
            if let Some(port) = expected_ports.iter_mut().find(|port| port.id == id) {
                port.platforms
                    .retain(|platform| *platform != Platform::LinuxX86_64);
                port.executable_hints.remove(&Platform::LinuxX86_64);
                port.release.asset_hints.remove(&Platform::LinuxX86_64);
            }
        }
        // Persona's exact v0.1.1 Linux kit matches the accepted Windows kit's
        // preparation contract and adds a reviewed fresh Linux route.
        let persona = expected_ports
            .iter_mut()
            .find(|port| port.id == "revelations-persona-recompiled")
            .unwrap();
        assert_eq!(persona.platforms, [Platform::WindowsX86_64]);
        persona.platforms.push(Platform::LinuxX86_64);
        persona
            .release
            .asset_hints
            .insert(Platform::LinuxX86_64, vec!["linux-x64".into()]);
        persona.executable_hints.insert(
            Platform::LinuxX86_64,
            vec!["Revelations__Persona_Recompiled".into()],
        );
        for (id, platform, hints) in [
            (
                "2ship2harkinian",
                Platform::LinuxX86_64,
                &["2ship", "2ship2harkinian", "2ship.appimage"][..],
            ),
            (
                "lighthouse",
                Platform::LinuxX86_64,
                &["lighthouse.appimage"][..],
            ),
            (
                "spaghetti-kart",
                Platform::LinuxX86_64,
                &["spaghettikart", "spaghetti.appimage"][..],
            ),
            (
                "spaghetti-kart",
                Platform::MacosX86_64,
                &["spaghettikart", "Spaghettify"][..],
            ),
            (
                "spaghetti-kart",
                Platform::MacosAarch64,
                &["spaghettikart", "Spaghettify"][..],
            ),
        ] {
            let port = expected_ports
                .iter_mut()
                .find(|port| port.id == id)
                .unwrap();
            port.executable_hints
                .insert(platform, hints.iter().map(|hint| (*hint).into()).collect());
        }
        let battleship = expected_ports
            .iter_mut()
            .find(|port| port.id == "battleship")
            .unwrap();
        // The frozen reader still accepts the old DMG claim; the managed route
        // later used the upstream macOS handoff before the whole route moved to
        // registration (see the move below).
        assert!(battleship.platforms.contains(&Platform::MacosAarch64));
        battleship.platforms = vec![Platform::WindowsX86_64, Platform::LinuxX86_64];
        assert_eq!(
            battleship
                .release
                .asset_hints
                .remove(&Platform::MacosAarch64),
            Some(vec!["BattleShip.dmg".into()])
        );
        assert_eq!(
            battleship.executable_hints.remove(&Platform::MacosAarch64),
            Some(vec!["BattleShip".into()])
        );
        let ghostship = expected_ports
            .iter_mut()
            .find(|port| port.id == "ghostship")
            .unwrap();
        assert!(ghostship.runtime_mutable_paths.is_empty());
        ghostship.runtime_mutable_paths =
            vec!["torch.hash.yml".into(), "logs/Ghostship.log".into()];
        ghostship
            .runtime_mutable_paths
            .extend((1..=10).map(|index| format!("logs/Ghostship.{index}.log")));
        let two_ship = expected_ports
            .iter_mut()
            .find(|port| port.id == "2ship2harkinian")
            .unwrap();
        two_ship
            .persistent_paths
            .extend(["imgui.ini".into(), "2S2HTimeSplitData.json".into()]);
        two_ship.runtime_mutable_paths = std::iter::once("logs/2 Ship 2 Harkinian.log".into())
            .chain((1..=10).map(|index| format!("logs/2 Ship 2 Harkinian.{index}.log")))
            .collect();
        let starship = expected_ports
            .iter_mut()
            .find(|port| port.id == "starship")
            .unwrap();
        // Keep the historical reader's original paths; only the reviewed current
        // definition adds the settings filename used by upstream v2.0.0.
        assert_eq!(starship.persistent_paths, ["mods", "saves", "config.json"]);
        starship.persistent_paths.push("starship.cfg.json".into());
        let ygofm = expected_ports
            .iter_mut()
            .find(|port| port.id == "yu-gi-oh-forbidden-memories-recompiled")
            .unwrap();
        assert!(!ygofm.launch_environment.contains_key("PSX_PORTABLE"));
        ygofm
            .launch_environment
            .insert("PSX_PORTABLE".into(), "1".into());
        ygofm
            .persistent_paths
            .extend(["disc.cfg".into(), "bios.cfg".into()]);
        ygofm.runtime_mutable_paths.extend([
            "disc_verified.cfg".into(),
            "diagnostics/psx_freeze_heartbeat.json".into(),
        ]);
        let bomberman = expected_ports
            .iter_mut()
            .find(|port| port.id == "bomberman-party-edition-recompiled")
            .unwrap();
        bomberman
            .persistent_paths
            .extend(["input.ini".into(), "keybinds.ini".into()]);
        bomberman.runtime_mutable_paths.extend([
            "bios.cfg".into(),
            "disc.cfg".into(),
            "psx_freeze_heartbeat.json".into(),
            "psx_last_run_report.json".into(),
        ]);
        let persona = expected_ports
            .iter_mut()
            .find(|port| port.id == "revelations-persona-recompiled")
            .unwrap();
        persona.persistent_paths.extend([
            "keybinds.ini".into(),
            "disc.cfg".into(),
            "bios.cfg".into(),
        ]);
        persona
            .runtime_mutable_paths
            .push("psx_freeze_heartbeat.json".into());
        let dr_mario = expected_ports
            .iter_mut()
            .find(|port| port.id == "dr-mario-64-recomp")
            .unwrap();
        dr_mario.project_url = "https://github.com/theboy181/drmario64_recomp_plus".into();
        dr_mario.summary = "Native Dr. Mario 64 recompilation. Fresh Windows settings use the qualified D3D12 route; existing settings are preserved. Auto/Vulkan failed on AMD RX 9070 XT driver 32.0.31041.1004; select D3D12 in graphics.json on that configuration.".into();
        dr_mario.n64_windows_initial_d3d12 = true;
        dr_mario.support_tier = crate::SupportTier::Beta;
        dr_mario.release.repository = "theboy181/drmario64_recomp_plus".into();
        dr_mario.release.asset_hints.insert(
            Platform::WindowsX86_64,
            vec!["Dr.Mario.64.Recompiled-".into(), "-Windows.zip".into()],
        );
        dr_mario
            .executable_hints
            .insert(Platform::WindowsX86_64, vec!["drmario64_recomp.exe".into()]);
        dr_mario.portable_marker = true;
        dr_mario.runtime_subdirectory = Some("Dr. Mario 64 Recompiled x64-Release".into());
        dr_mario.runtime_source_filename = Some("drmario64.us.z64".into());
        dr_mario.runtime_source_materialization =
            Some(crate::RuntimeSourceMaterialization::N64BigEndian);
        dr_mario.runtime_source_hashes.insert(
            "drmario64.us.z64".into(),
            "bb2c0dec0a8287ad256929563d0509801c2f239df883c1cf52cab05b23bd77b6".into(),
        );
        dr_mario.launch_arguments = vec!["drmario64.us.z64".into()];
        dr_mario.persistent_paths = [
            "drmario64.us.z64",
            "general.json",
            "general.json.bak",
            "graphics.json",
            "graphics.json.bak",
            "controls.json",
            "controls.json.bak",
            "sound.json",
            "sound.json.bak",
            "mods",
            "mods.json",
            "mod_config",
            "saves",
        ]
        .into_iter()
        .map(|path| format!("Dr. Mario 64 Recompiled x64-Release/{path}"))
        .collect();
        let two_ship = expected_ports
            .iter_mut()
            .find(|port| port.id == "2ship2harkinian")
            .unwrap();
        two_ship.project_url = "https://github.com/2ship2harkinian/2ship2harkinian".into();
        two_ship.release.repository = "2ship2harkinian/2ship2harkinian".into();
        // Preserve the historical input while expecting the reviewed Windows
        // package path policy in the current Libultraship v2 definition.
        assert!(two_ship.windows_runtime_path_policy.is_none());
        two_ship.windows_runtime_path_policy =
            Some(crate::WindowsRuntimePathPolicy::RelativeFileMaxPath);
        // Same repository and retained release; see the 2026-10-21 ReCut relocation record.
        let paper_mario = expected_ports
            .iter_mut()
            .find(|port| port.id == "paper-mario-recut")
            .unwrap();
        paper_mario.project_url = "https://github.com/SMCGames/Paper-Mario-ReCut-Deprecated".into();
        paper_mario.release.repository = "SMCGames/Paper-Mario-ReCut-Deprecated".into();
        paper_mario.upstream_status = crate::UpstreamStatus::Retired;
        // New DKR registrations delegate runtime replacement to upstream. The
        // historical managed definition/profile remain frozen reader inputs.
        let dkr = expected_ports
            .iter_mut()
            .find(|port| port.id == "dkr-r")
            .unwrap();
        dkr.platforms = vec![Platform::WindowsX86_64];
        dkr.adapter = crate::AdapterKind::StagedSourcePortable;
        dkr.release.provider = ReleaseSource::UserPrepared;
        dkr.release.asset_hints.clear();
        dkr.release.user_prepared = serde_json::from_value(serde_json::json!({
            "windows-x86-64": {
                "trust": "user-selected", "version": "user-managed",
                "archive_name": "", "archive_size": 0, "archive_sha256": "",
                "immutable_tree_sha256": "", "executable": "", "mutable_paths": []
            }
        }))
        .unwrap();
        dkr.source_profile = None;
        dkr.executable_hints.clear();
        dkr.persistent_paths.clear();
        dkr.runtime_source_filename = None;
        dkr.launch_arguments.clear();
        // Keep the historical selector in the frozen input. The current route
        // recognizes both official Windows archive spellings.
        let dk64 = expected_ports
            .iter_mut()
            .find(|port| port.id == "donkey-kong-64-recompiled")
            .unwrap();
        let previous_hints = dk64.release.asset_hints.insert(
            Platform::WindowsX86_64,
            vec!["DK64".into(), "-Windows-Release".into(), ".zip".into()],
        );
        assert_eq!(previous_hints, Some(vec!["DK64-Recompiled-Windows".into()]));
        // The frozen input keeps the former path. A reviewed upstream_lineage
        // relocation moved the same GitHub repository identity (1352192597).
        let mk4 = expected_ports
            .iter_mut()
            .find(|port| port.id == "mortal-kombat-4-recompiled")
            .unwrap();
        assert_eq!(mk4.release.repository, "Alexbeav/mortal-kombat-4-recomp");
        mk4.project_url = "https://github.com/alexbeavs-ps1-ports/mortal-kombat-4-recomp".into();
        mk4.release.repository = "alexbeavs-ps1-ports/mortal-kombat-4-recomp".into();
        // The PSXRecomp 031868cc v0.3.6 kits use the reviewed managed PS1
        // layout: split player mod paths, the runtime writer set and
        // `--no-launcher`. No current writer uses the frozen `config` and
        // `*.json` paths. Installations keep their retained definitions.
        assert!(mk4.persistent_paths.iter().any(|path| path == "mods"));
        mk4.persistent_paths = [
            "saves",
            "settings.toml",
            "settings.toml.bad",
            "input.ini",
            "keybinds.ini",
            "config.ini",
            "disc.cfg",
            "bios.cfg",
            "mods/installed",
            "mods/packages",
            "mods/.staging",
            "mods/state.toml",
            "mods/state.toml.tmp",
            "mods/texture-packs",
            "overlay-captures",
            "overlay_captures.json",
            "overlay_captures.json.d",
            "overlay_captures.addendum.jsonl",
            "diagnostics-location.txt",
        ]
        .map(String::from)
        .to_vec();
        assert!(mk4.runtime_mutable_paths.is_empty());
        mk4.runtime_mutable_paths = [
            "cache",
            "psx_freeze_heartbeat.json",
            "psx_freeze_heartbeat.json.tmp",
            "psx_last_run_report.json",
            "psx_cps_exit_trace.json",
            "netplay_lan_lobby.txt",
            "psx_crash.txt",
        ]
        .map(String::from)
        .to_vec();
        mk4.runtime_mutable_file_patterns = [
            ("psx_freeze_dump_psx-runtime_", ".json"),
            ("overlay_captures.json.", ".tmp"),
        ]
        .map(|(prefix, suffix)| crate::PersistentFilePattern {
            prefix: prefix.into(),
            suffix: suffix.into(),
            allow_empty_middle: false,
        })
        .to_vec();
        mk4.launch_environment = [(
            "PSX_OVERLAY_CAPTURES".to_owned(),
            "build-portcove/overlay-captures/overlay_captures.json".to_owned(),
        )]
        .into();
        mk4.launch_arguments = vec!["--no-launcher".into()];
        for (id, hint) in [
            ("zelda64-recomp", "Linux-X64.zip"),
            ("banjo-recomp", "Linux-X64."),
            ("bm64-recomp", "Linux-X64-Release"),
            ("harvest-moon-64-recomp", "Linux-X64.zip"),
            ("bomberman-hero-recomp", "Linux-X64-Release"),
            ("trouble-makers-recomp", "TroubleMakers-x86_64.AppImage"),
            ("goemon64-recomp", "Linux-X64"),
        ] {
            let port = expected_ports
                .iter_mut()
                .find(|port| port.id == id)
                .unwrap();
            port.release
                .asset_hints
                .insert(Platform::LinuxX86_64, vec![hint.into()]);
        }
        let perfect_dark = expected_ports
            .iter_mut()
            .find(|port| port.id == "perfect-dark")
            .unwrap();
        perfect_dark
            .release
            .asset_hints
            .insert(Platform::LinuxX86_64, vec!["pd-x86_64-linux.tar.gz".into()]);
        for (platform, package, player) in [
            (Platform::MacosX86_64, "pd-x86_64-osx.tar.xz", "pd.x86_64"),
            (Platform::MacosAarch64, "pd-arm64-osx.tar.xz", "pd.arm64"),
        ] {
            perfect_dark.platforms.push(platform);
            perfect_dark.release.tar_xz_platforms.push(platform);
            perfect_dark
                .release
                .asset_hints
                .insert(platform, vec![package.into()]);
            perfect_dark
                .executable_hints
                .insert(platform, vec![player.into()]);
        }
        // Reviewed macOS additions after the frozen input: universal app bundles for
        // three ports and an Apple Silicon bundle for Donkey Kong 64.
        for (id, platforms, hint, executable) in [
            (
                "bm64-recomp",
                &[Platform::MacosX86_64, Platform::MacosAarch64][..],
                "macOS-Release.zip",
                "BM64Recompiled",
            ),
            (
                "bomberman-hero-recomp",
                &[Platform::MacosX86_64, Platform::MacosAarch64][..],
                "macOS-Release.zip",
                "BMHeroRecompiled",
            ),
            (
                "goemon64-recomp",
                &[Platform::MacosX86_64, Platform::MacosAarch64][..],
                "macOS-Release.zip",
                "Goemon64Recompiled",
            ),
            (
                "donkey-kong-64-recompiled",
                &[Platform::MacosAarch64][..],
                "macOS-ARM64",
                "DK64Recompiled",
            ),
        ] {
            let port = expected_ports
                .iter_mut()
                .find(|port| port.id == id)
                .unwrap();
            for platform in platforms {
                port.platforms.push(*platform);
                port.release
                    .asset_hints
                    .insert(*platform, vec![hint.into()]);
                port.executable_hints
                    .insert(*platform, vec![executable.into()]);
            }
        }
        {
            // Beetle's reviewed Linux route is a later addition beside its frozen Windows route.
            let port = expected_ports
                .iter_mut()
                .find(|port| port.id == "beetle-recomp")
                .unwrap();
            assert_eq!(port.platforms, [Platform::WindowsX86_64]);
            port.platforms.push(Platform::LinuxX86_64);
            port.release.asset_hints.insert(
                Platform::LinuxX86_64,
                vec!["BeetleRecomp".into(), "Linux-x64".into()],
            );
            port.executable_hints
                .insert(Platform::LinuxX86_64, vec!["BeetleRecomp".into()]);
            let linux_paths = port
                .persistent_paths
                .iter()
                .map(|path| path.replace("Windows", "Linux"))
                .collect::<Vec<_>>();
            port.persistent_paths.extend(linux_paths);
            port.runtime_subdirectory_by_platform
                .insert(Platform::LinuxX86_64, "BeetleRecomp-Linux-x64".into());
        }
        for id in ["opengoal-jak1", "opengoal-jak2", "opengoal-jak3"] {
            let port = expected_ports
                .iter_mut()
                .find(|port| port.id == id)
                .unwrap();
            // Legacy definitions remain readable without preparation output ownership.
            // Only these reviewed additions are expected in the current catalog.
            assert!(port.setup_output_paths.is_empty());
            port.setup_output_paths = vec![
                "data/iso_data".into(),
                "data/decompiler_out".into(),
                "data/out".into(),
            ];
        }
        // Generated user-selected registration routes are bookkept by their
        // generated, delta-gated table, not the curated additions fixture.
        let generated: serde_json::Value = serde_json::from_str(include_str!(
            "../catalog/generated-registration.generated.json"
        ))
        .unwrap();
        let generated = generated["enrollments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["port_id"].as_str().unwrap().to_owned())
            .collect::<HashSet<_>>();
        let mut migrated_legacy_ports = migrated
            .document()
            .ports
            .iter()
            .filter(|port| !additions.port_ids.contains(&port.id) && !generated.contains(&port.id))
            .cloned()
            .collect::<Vec<_>>();
        // Presentation and concise summaries are additive schema-2 client
        // contracts. Exclude them from the frozen schema-1 lifecycle comparison.
        for port in &mut migrated_legacy_ports {
            // Frozen schema-1 rows predate optional settings authority. This
            // comparison covers their original fields; separate retention and
            // complete-projection tests cover modern settings and historical None.
            let legacy = expected_ports
                .iter()
                .find(|expected| expected.id == port.id)
                .unwrap();
            assert!(legacy.game_settings.is_none());
            port.game_settings = None;
            // Frozen schema-1 rows predate both explicit loader declarations.
            assert!(legacy.mod_loader.is_none() && legacy.mod_provider_bindings.is_none());
            port.mod_loader = None;
            port.mod_provider_bindings = None;
            port.mod_sources.clear();
            // Archive file links are a later additive release declaration.
            assert!(!legacy.release.archive_file_links);
            port.release.archive_file_links = false;
            assert!(!legacy.release.grant_declared_executable);
            port.release.grant_declared_executable = false;
            port.presentation = None;
            port.summary = expected_ports
                .iter()
                .find(|expected| expected.id == port.id)
                .unwrap()
                .summary
                .clone();
        }
        // Self-updating upstreams without a switch that removes every update
        // path moved to guided download and registration on 2026-11-29 (#2926),
        // as a hard cutover before any beta release.
        for id in [
            "battleship",
            "g-diffuser",
            "gen2recomp-gold",
            "gen2recomp-silver",
            "gen2recomp-crystal",
        ] {
            let frozen = expected_ports
                .iter_mut()
                .find(|port| port.id == id)
                .unwrap();
            assert_ne!(frozen.release.provider, ReleaseSource::UserPrepared);
            assert!(frozen.source_profile.is_some());
            let current = migrated_legacy_ports
                .iter()
                .find(|port| port.id == id)
                .unwrap();
            assert_eq!(current.release.provider, ReleaseSource::UserPrepared);
            assert!(current.source_profile.is_none());
            // Only the route moved: identity and upstream stay exactly the same.
            assert_eq!(current.name, frozen.name);
            assert_eq!(current.project_url, frozen.project_url);
            assert_eq!(current.release.repository, frozen.release.repository);
            *frozen = current.clone();
        }
        assert_eq!(
            serde_json::to_value(migrated_legacy_ports).unwrap(),
            serde_json::to_value(expected_ports).unwrap()
        );
        let qualification = &migrated.source_catalog().unwrap().qualification;
        assert_eq!(qualification.len(), 43);
        assert_eq!(
            qualification
                .iter()
                .filter(|record| record.scope.port_id == "the-force-engine-dark-forces")
                .count(),
            2
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| record.scope.port_id == "f-zero-snes-recomp")
                .count(),
            4
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| record.scope.port_id == "dkc3-recomp")
                .count(),
            5
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| record.scope.port_id == "snap64-recomp")
                .count(),
            3
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| {
                    record.scope.port_id == "yu-gi-oh-forbidden-memories-recompiled"
                })
                .count(),
            3
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| record.scope.port_id == "revelations-persona-recompiled")
                .count(),
            3
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| record.scope.port_id == "dr-mario-64-recomp")
                .count(),
            3
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| { record.scope.port_id == "duke-nukem-zero-hour-recompiled" })
                .count(),
            2
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| record.scope.port_id == "ape-escape-recompiled")
                .count(),
            2
        );
        assert_eq!(
            qualification
                .iter()
                .filter(|record| record.scope.port_id == "mega-man-x5-recompiled")
                .count(),
            2
        );
        assert!(migrated.document().ports.iter().any(|port| {
            !port.automated_tested_platforms.is_empty()
                || !port.manually_validated_platforms.is_empty()
        }));
    }

    #[test]
    fn exact_source_qualification_rejects_an_undeclared_port_platform() {
        let catalog = Catalog::embedded().unwrap();
        let mut document = catalog.authoritative_document();
        let source_catalog = document.source_catalog.as_mut().unwrap();
        let contract_index = source_catalog
            .contracts
            .iter()
            .position(|contract| {
                !contract.supported_variant_ids.is_empty()
                    && document
                        .ports
                        .iter()
                        .find(|port| port.id == contract.port_id)
                        .is_some_and(|port| port.platforms.len() < 4)
            })
            .unwrap();
        let contract = source_catalog.contracts[contract_index].clone();
        let port = document
            .ports
            .iter()
            .find(|port| port.id == contract.port_id)
            .unwrap();
        let platform = [
            crate::Platform::WindowsX86_64,
            crate::Platform::LinuxX86_64,
            crate::Platform::MacosX86_64,
            crate::Platform::MacosAarch64,
        ]
        .into_iter()
        .find(|platform| !port.platforms.contains(platform))
        .unwrap();
        let variant = source_catalog
            .identities
            .iter()
            .find(|profile| profile.id == contract.profile_id)
            .unwrap()
            .variants
            .iter()
            .find(|variant| contract.supported_variant_ids.contains(&variant.id))
            .unwrap()
            .clone();
        let artifact = "d".repeat(64);
        source_catalog.contracts[contract_index].applicability.push(
            crate::SourceContractApplicability {
                upstream_ref: "fixture-v1".into(),
                artifact_sha256: Some(artifact.clone()),
            },
        );
        let evidence_ref = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        source_catalog.evidence.push(crate::CatalogEvidence {
            id: "qualification-fixture".into(),
            role: crate::CatalogEvidenceRole::PortcoveQualification,
            authority: "Portcove".into(),
            authority_ref: evidence_ref.into(),
            reviewed_at: "2026-09-05".into(),
            claim: "Records an isolated qualification fixture".into(),
            immutable_url: format!(
                "https://github.com/boburning/portcove/blob/{evidence_ref}/qualification.json"
            ),
            live_url: None,
        });
        source_catalog.qualification.push(crate::SourceEvidence {
            scope: crate::SourceEvidenceScope {
                port_id: contract.port_id,
                platform,
                artifact_sha256: Some(artifact),
                upstream_ref: Some("fixture-v1".into()),
                contract_id: Some(contract.id),
                variant: crate::SourceVariantScope::Exact {
                    identity: crate::SourceIdentity {
                        game_id: contract.profile_id,
                        variant_id: variant.id.clone(),
                        representation_id: variant.representations[0].id.clone(),
                    },
                },
                check_version: Some("fixture-check-v1".into()),
            },
            kind: crate::SourceEvidenceKind::AutomatedLifecycle,
            outcome: crate::SourceEvidenceOutcome::Passed,
            observed_at: 1,
            portcove_version: None,
            portcove_commit: None,
            method: "fixture".into(),
            evidence_ids: vec!["qualification-fixture".into()],
            setup_coverage: Vec::new(),
            failure_dimension: None,
        });
        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(error.to_string().contains("undeclared platform"));
    }

    #[test]
    fn schema_2_authoritative_document_omits_the_compatibility_projection() {
        let catalog = Catalog::embedded().unwrap();
        let document = serde_json::to_value(catalog.authoritative_document()).unwrap();

        assert!(document.get("source_catalog").is_some());
        assert!(document.get("source_profiles").is_none());
        assert_eq!(
            document["ports"],
            serde_json::to_value(catalog.ports()).unwrap()
        );
    }

    #[test]
    fn embedded_ports_have_catalog_owned_presentation() {
        let catalog = Catalog::embedded().unwrap();
        assert!(catalog.ports().iter().all(|port| {
            port.presentation.as_ref().is_some_and(|presentation| {
                presentation.source_requirements.len()
                    == usize::from(port.source_profile.is_some())
                        + usize::from(port.bios_source_profile.is_some())
            })
        }));
    }

    #[test]
    fn game_titles_describe_ports_without_combining_their_identities() {
        let catalog = Catalog::embedded().unwrap();
        for port in catalog.ports() {
            check_repository_original_game_title(port).unwrap();
        }
        let majora = catalog
            .ports()
            .iter()
            .filter(|port| {
                port.presentation
                    .as_ref()
                    .unwrap()
                    .original_game_title
                    .as_deref()
                    == Some("The Legend of Zelda: Majora's Mask")
            })
            .collect::<Vec<_>>();
        assert_eq!(majora.len(), 2);
        assert_ne!(majora[0].id, majora[1].id);
        assert_ne!(majora[0].name, majora[1].name);
        let red = catalog
            .ports()
            .iter()
            .find(|port| port.id == "gen1recomp")
            .unwrap();
        assert_eq!(
            red.presentation
                .as_ref()
                .unwrap()
                .original_game_title
                .as_deref(),
            Some("Pokémon Red")
        );
        assert_eq!(
            red.presentation.as_ref().unwrap().variant_label.as_deref(),
            Some("US edition")
        );
    }

    #[test]
    fn older_catalog_presentation_can_omit_game_title_metadata() {
        let mut document: serde_json::Value =
            serde_json::from_str(include_str!("../catalog/catalog.json")).unwrap();
        for port in document["ports"].as_array_mut().unwrap() {
            let presentation = port["presentation"].as_object_mut().unwrap();
            presentation.remove("original_game_title");
            presentation.remove("variant_label");
        }
        let catalog = Catalog::from_json(&document.to_string()).unwrap();
        assert!(catalog.ports().iter().all(|port| {
            port.presentation
                .as_ref()
                .unwrap()
                .original_game_title
                .is_none()
        }));
    }

    #[test]
    fn game_title_metadata_rejects_blank_padded_and_control_text() {
        let original: serde_json::Value =
            serde_json::from_str(include_str!("../catalog/catalog.json")).unwrap();
        for field in ["original_game_title", "variant_label"] {
            for value in ["", " ", " Padded", "Padded ", "Two\nlines", "Control\0text"] {
                let mut document = original.clone();
                document["ports"][0]["presentation"][field] = value.into();
                let error = Catalog::from_json(&document.to_string()).unwrap_err();
                assert!(
                    error.message.contains("invalid presentation"),
                    "{field}: {value:?}"
                );
            }
        }
    }

    #[test]
    fn prepared_routes_have_authored_steps_with_legacy_notes_preserved() {
        let catalog = Catalog::embedded().unwrap();
        let prepared = catalog
            .ports()
            .iter()
            .filter(|port| port.release.provider == ReleaseSource::UserPrepared)
            .collect::<Vec<_>>();
        assert!(!prepared.is_empty());
        for port in prepared {
            let presentation = port.presentation.as_ref().unwrap();
            if let Some(guide) = &presentation.manual_setup {
                assert!((1..=8).contains(&guide.steps.len()), "{}", port.id);
            } else {
                assert!(
                    !port.release.user_prepared.is_empty()
                        && port.release.user_prepared.values().all(|runtime| {
                            runtime.trust == crate::ExternalRuntimeTrust::UserSelected
                        }),
                    "{} requires an authored package setup guide",
                    port.id
                );
            }
            assert!(
                presentation
                    .manual_preparation
                    .as_ref()
                    .is_some_and(|notes| !notes.trim().is_empty()),
                "{}",
                port.id
            );
        }
        let mut document: serde_json::Value =
            serde_json::from_str(include_str!("../catalog/catalog.json")).unwrap();
        for port in document["ports"].as_array_mut().unwrap() {
            port["presentation"]
                .as_object_mut()
                .unwrap()
                .remove("manual_setup");
        }
        let legacy = Catalog::from_json(&document.to_string()).unwrap();
        assert!(
            legacy.ports().iter().all(|port| port
                .presentation
                .as_ref()
                .unwrap()
                .manual_setup
                .is_none())
        );
        for port in catalog.ports() {
            assert_eq!(
                legacy
                    .port(&port.id)
                    .unwrap()
                    .presentation
                    .as_ref()
                    .unwrap()
                    .manual_preparation,
                port.presentation.as_ref().unwrap().manual_preparation,
                "legacy preparation notes for {}",
                port.id
            );
        }
    }

    #[test]
    fn manual_setup_rejects_unusable_steps_and_unsafe_help_links() {
        let original: serde_json::Value =
            serde_json::from_str(include_str!("../catalog/catalog.json")).unwrap();
        let guide = serde_json::json!({
            "steps": [{"title": "Prepare files", "instruction": "Keep your original unchanged."}],
            "warnings": ["Use a private working copy."],
            "help_url": "https://example.com/preparation"
        });
        let mut invalid = Vec::new();
        for value in ["", " Padded", "Two\nlines"] {
            for field in ["title", "instruction"] {
                let mut bad = guide.clone();
                bad["steps"][0][field] = value.into();
                invalid.push(bad);
            }
        }
        for value in [
            "http://example.com/guide",
            "file:///C:/private",
            "https://user:secret@example.com/guide",
            " https://example.com/guide",
            "https://example.com/\tguide",
            "invalid",
        ] {
            let mut bad = guide.clone();
            bad["help_url"] = value.into();
            invalid.push(bad);
        }
        let mut no_steps = guide.clone();
        no_steps["steps"] = serde_json::json!([]);
        invalid.push(no_steps);
        let mut missing_warnings = guide.clone();
        missing_warnings.as_object_mut().unwrap().remove("warnings");
        invalid.push(missing_warnings);
        let mut empty_warning = guide.clone();
        empty_warning["warnings"] = serde_json::json!([""]);
        invalid.push(empty_warning);
        for bad in invalid {
            let mut document = original.clone();
            document["ports"][0]["presentation"]["manual_setup"] = bad;
            assert!(Catalog::from_json(&document.to_string()).is_err());
        }
        for warnings in [guide["warnings"].clone(), serde_json::json!([])] {
            let mut valid = original.clone();
            let mut valid_guide = guide.clone();
            valid_guide["warnings"] = warnings;
            valid["ports"][0]["presentation"]["manual_setup"] = valid_guide;
            assert!(Catalog::from_json(&valid.to_string()).is_ok());
        }
    }

    #[test]
    fn embedded_summaries_leave_structured_facts_to_structured_fields() {
        let catalog = Catalog::embedded().unwrap();
        for port in catalog.ports() {
            check_repository_summary(port).unwrap();
        }
    }

    #[test]
    fn repository_proposal_inspection_reports_summary_conventions_without_changing_declaration_validation()
     {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("proposal.json");
        let mut value: serde_json::Value = serde_json::from_str(EMBEDDED_CATALOG).unwrap();
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(
            Catalog::inspect_repository_proposal(&path)
                .unwrap()
                .scope
                .contains("repository-summary-policy")
        );
        for (summary, expected) in [
            ("Play with a portable player profile.", "'portable'"),
            ("Play with smoother motion", "end with a period"),
        ] {
            value["ports"][0]["summary"] = summary.into();
            std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
            assert!(Catalog::inspect_proposal(&path).is_ok());
            let error = Catalog::inspect_repository_proposal(&path).unwrap_err();
            assert!(error.message.contains(expected), "{error}");
            assert!(
                error
                    .message
                    .contains(value["ports"][0]["id"].as_str().unwrap())
            );
        }
    }

    #[test]
    fn repository_proposal_inspection_requires_original_game_title() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("proposal.json");
        let mut value: serde_json::Value = serde_json::from_str(EMBEDDED_CATALOG).unwrap();
        let port = value["ports"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|port| port["id"] == "troyedwardsjr-z2rs")
            .unwrap();
        assert!(
            port["presentation"]
                .as_object_mut()
                .unwrap()
                .remove("original_game_title")
                .is_some()
        );
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();

        assert!(Catalog::inspect_proposal(&path).is_ok());
        let error = Catalog::inspect_repository_proposal(&path).unwrap_err();
        assert_eq!(
            error.message,
            "troyedwardsjr-z2rs: the repository catalog requires an original game title"
        );
    }

    #[test]
    fn schema_1_ports_remain_readable_without_presentation() {
        let catalog = Catalog::from_json(SCHEMA_1_CATALOG_FIXTURE).unwrap();
        assert!(
            catalog
                .ports()
                .iter()
                .all(|port| port.presentation.is_none())
        );
    }

    #[test]
    fn additive_presentation_is_ignored_by_an_older_port_reader() {
        #[derive(serde::Deserialize)]
        struct LegacyPortReader {
            id: String,
            adapter: AdapterKind,
        }

        let current = serde_json::to_value(&Catalog::embedded().unwrap().ports()[0]).unwrap();
        let legacy: LegacyPortReader = serde_json::from_value(current).unwrap();
        assert_eq!(legacy.id, "shipwright");
        assert_eq!(legacy.adapter, AdapterKind::LibultrashipPortable);
    }

    #[test]
    fn presentation_cannot_disagree_with_source_authority() {
        let catalog = Catalog::embedded().unwrap();
        let mut document = serde_json::to_value(catalog.authoritative_document()).unwrap();
        document["ports"][0]["presentation"]["source_requirements"][0]["label"] =
            "Different game files".into();
        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(error.to_string().contains("disagrees with source profile"));
    }

    #[test]
    fn catalog_artwork_rejects_unbounded_or_unreviewed_image_locations() {
        let catalog = Catalog::embedded().unwrap();
        let mut document = serde_json::to_value(catalog.authoritative_document()).unwrap();
        document["ports"][0]["presentation"]["artwork"]["image_id"] = "../other-host".into();
        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(error.to_string().contains("invalid IGDB artwork mapping"));
    }

    #[test]
    fn schema_2_rejects_a_conflicting_compatibility_projection() {
        let catalog = Catalog::embedded().unwrap();
        let mut document = serde_json::to_value(catalog.document()).unwrap();
        document["source_profiles"][0]["label"] = "conflicting legacy authority".into();
        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("disagree with schema-2 authority")
        );
    }

    #[test]
    fn schema_2_records_bomberman_raw_and_cooked_disc_alternatives() {
        let catalog = Catalog::embedded().unwrap();
        let source_catalog = catalog.source_catalog().unwrap();
        let profile = source_catalog
            .identities
            .iter()
            .find(|profile| profile.id == "bomberman-party-edition-psx")
            .unwrap();
        let crate::SourceRepresentationKind::OpticalTrackSet { identities, .. } =
            &profile.variants[0].representations[0].kind
        else {
            panic!("Bomberman must use normalized optical-track identities")
        };
        assert_eq!(identities.len(), 2);
        assert_eq!(
            identities[0].sha1.as_deref(),
            Some("53a509dbe859f773856f26d966f5edacbc701b4e")
        );
        assert_eq!(
            identities[0].sha256.as_deref(),
            Some("8bd229969aadcd9fe085ef4026209a0f230b82442a599c58d1da5da68260d3d9")
        );
        assert_eq!(
            identities[1].sha1.as_deref(),
            Some("4735882768678923796f62878c05f7f0e81308d5")
        );
        assert!(identities[1].sha256.is_none());
        assert!(
            profile.variants[0]
                .evidence_ids
                .contains(&"bomberman-party-edition-disc-contract".to_owned())
        );
    }

    #[test]
    fn schema_2_records_each_reviewed_n64_contract_without_broadening_alpha_1() {
        let catalog = Catalog::embedded().unwrap();
        let source_catalog = catalog.source_catalog().unwrap();
        let cases = [
            (
                "ghostship-source",
                "ghostship",
                vec!["super-mario-64-us", "super-mario-64-jp"],
                "762ce4a6dff8d69b934a41a326ae41e78431e6cd",
            ),
            (
                "banjo-kazooie",
                "lighthouse",
                vec!["usa-rev0", "usa-rev1", "pal-rev0", "japan-rev0"],
                "9c39b49574388f1656a53a518257f399b5368062",
            ),
            (
                "banjo-kazooie",
                "banjo-recomp",
                vec!["usa-rev0"],
                "ec859632cfa584e2272d32e46051543429a2baf4",
            ),
            (
                "ocarina-of-time",
                "shipwright",
                vec![
                    "pal-1-0",
                    "pal-1-1",
                    "pal-gamecube",
                    "pal-master-quest",
                    "pal-gamecube-debug",
                    "pal-master-quest-debug-1",
                    "pal-master-quest-debug-2",
                    "pal-master-quest-debug-3",
                    "usa-1-0",
                    "usa-1-1",
                    "usa-1-2",
                    "japan-1-0",
                    "japan-1-1",
                    "japan-1-2",
                    "usa-gamecube",
                    "usa-master-quest",
                    "japan-gamecube",
                    "japan-gamecube-collectors",
                    "japan-master-quest",
                ],
                "cb71e22a79bc5d1f688fa881795bbd93094895fc",
            ),
            (
                "majoras-mask",
                "2ship2harkinian",
                vec!["ntsc-u-1-0", "ntsc-u-gamecube"],
                "8a24047fbce8915993804e7819f4df4fa591551f",
            ),
            (
                "majoras-mask",
                "zelda64-recomp",
                vec!["ntsc-u-1-0"],
                "54950a10408599d1d63802ee21cc2c4b05bfd378",
            ),
            (
                "star-fox-64",
                "starship",
                vec!["usa-1-0", "usa-1-1"],
                "cb19785b51698185a688e17ba1a34c7889195bdb",
            ),
        ];

        for (profile_id, port_id, expected_variants, authority_ref) in cases {
            let profile = source_catalog
                .identities
                .iter()
                .find(|profile| profile.id == profile_id)
                .unwrap();
            assert!(profile.variants[0].legacy_projection_only, "{profile_id}");
            let contract = source_catalog
                .contracts
                .iter()
                .find(|contract| {
                    contract.port_id == port_id && contract.role == crate::PortSourceRole::Game
                })
                .unwrap();
            assert_eq!(
                contract.supported_variant_ids, expected_variants,
                "{port_id}"
            );
            assert_eq!(contract.authority_ref, authority_ref, "{port_id}");
            assert!(
                !contract
                    .supported_variant_ids
                    .contains(&"legacy-accepted".to_owned())
            );
        }

        let ghostship = source_catalog
            .identities
            .iter()
            .find(|profile| profile.id == "ghostship-source")
            .unwrap();
        let crate::SourceRepresentationKind::CanonicalN64 { identities } =
            &ghostship.variants[2].representations[0].kind
        else {
            panic!("Ghostship uses canonical N64 identity")
        };
        assert_eq!(
            identities[0].sha1.as_deref(),
            Some("8a20a5c83d6ceb0f0506cfc9fa20d8f438cafe51")
        );

        let legacy = Catalog::from_json(SCHEMA_1_CATALOG_FIXTURE).unwrap();
        let additions = reviewed_legacy_additions(&legacy, &catalog);
        let projected_legacy_profiles = catalog
            .document()
            .source_profiles
            .iter()
            .filter(|profile| !additions.source_profile_ids.contains(&profile.id))
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(
            serde_json::to_value(projected_legacy_profiles).unwrap(),
            serde_json::to_value(&legacy.document().source_profiles).unwrap()
        );
    }

    fn catalog_with_executable_hint(port_id: &str, platform: &str, hint: &str) -> String {
        let mut document: serde_json::Value =
            serde_json::from_str(EMBEDDED_CATALOG).expect("embedded JSON should parse");
        let port = document["ports"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|port| port["id"] == port_id)
            .unwrap();
        port["executable_hints"][platform] = serde_json::json!([hint]);
        serde_json::to_string(&document).unwrap()
    }

    #[test]
    fn catalog_accepts_safe_relative_executable_paths() {
        let document = catalog_with_executable_hint(
            "zelda64-recomp",
            "windows-x86-64",
            "bin/Zelda64Recompiled.exe",
        );
        Catalog::from_json(&document).unwrap();
    }

    #[test]
    fn catalog_rejects_incomplete_or_unsafe_executable_contracts() {
        for (port_id, platform, hint) in [
            ("zelda64-recomp", "windows-x86-64", "../game.exe"),
            ("zelda64-recomp", "windows-x86-64", "bin\\game.exe"),
            ("zelda64-recomp", "windows-x86-64", "gáme.exe"),
            ("dkr-r", "macos-aarch64", "DiddyKongRacingRecompiled.app"),
        ] {
            let document = catalog_with_executable_hint(port_id, platform, hint);
            let error = Catalog::from_json(&document).unwrap_err();
            assert!(
                error.message.contains("platform executable contract"),
                "{port_id} {platform} {hint}: {error}"
            );
        }

        let mut document: serde_json::Value = serde_json::from_str(EMBEDDED_CATALOG).unwrap();
        let port = document["ports"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|port| port["id"] == "zelda64-recomp")
            .unwrap();
        // Keep this missing-hint case focused on the generic executable contract.
        port.as_object_mut().unwrap().remove("mod_loader");
        port["executable_hints"]
            .as_object_mut()
            .unwrap()
            .remove("linux-x86-64");
        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(error.message.contains("platform executable contract"));
    }
    use crate::Platform;

    #[test]
    fn embedded_catalog_is_valid_and_contains_lighthouse() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let lighthouse = catalog.port("lighthouse").expect("lighthouse should exist");
        assert_eq!(lighthouse.release.repository, "HarbourMasters/Lighthouse");
        assert_eq!(lighthouse.source_profile.as_deref(), Some("banjo-kazooie"));
    }

    #[test]
    fn road_rash_64_pins_its_windows_artifact_and_canonical_source_without_qualification() {
        let catalog = crate::test_fixture::historical_runtime_maintenance_catalog();
        let port = catalog.port("road-rash-64-recompiled").unwrap();
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.channels, [ReleaseChannel::Stable]);
        assert_eq!(port.release.provider, ReleaseSource::DirectManifest);
        assert_eq!(port.release.direct.len(), 1);
        let release = &port.release.direct[&Platform::WindowsX86_64];
        assert_eq!(release.version, "v1.4.3");
        assert_eq!(
            release.url,
            "https://github.com/linkssy2/RoadRash64Recompiled/releases/download/v1.4.3/RoadRash64Recompiled-v1.4.3-Win64.zip"
        );
        assert_eq!(release.size, 47_276_827);
        assert_eq!(
            release.sha256,
            "4d2a8cf9f126050eab563c19278df9cb799425cebddde9674ef39fd0dc2c102f"
        );
        assert!(port.release.rolling_tag.is_none());
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());

        let profile = catalog.source_profile("road-rash-64").unwrap();
        assert_eq!(port.source_profile.as_deref(), Some(profile.id.as_str()));
        assert_eq!(profile.accepted_extensions, ["z64"]);
        assert_eq!(
            profile.accepted_sha1,
            ["87727a298f583ec8325f5655088ff21e37b335b2"]
        );
        assert_eq!(
            profile.accepted_sha256,
            ["74e49e863484b5d17dcbe3891b99f2cafe3cf7511aa1dc5427022f699301db73"]
        );
        assert_eq!(
            port.runtime_source_hashes["rr64.n64.us.1.0.z64"],
            profile.accepted_sha256[0]
        );
        let presentation = port.presentation.as_ref().unwrap();
        assert_eq!(presentation.source_requirements[0].label, profile.label);
        assert!(
            presentation
                .manual_preparation
                .as_ref()
                .unwrap()
                .contains("local save backups include that copy")
        );

        let sources = catalog.source_catalog().unwrap();
        let contract = sources
            .contracts
            .iter()
            .find(|contract| contract.port_id == port.id)
            .unwrap();
        assert_eq!(contract.id, "road-rash-64-recompiled-game-source");
        assert_eq!(
            contract.admission_mode,
            crate::CatalogAdmissionMode::Enforced
        );
        assert_eq!(contract.supported_variant_ids, ["usa-v1-0"]);
        assert_eq!(
            contract.authority_ref,
            "42bf10065362daf91a77089a9f5c8147dae60de0"
        );
        // The historical v1.4.3 binding stays first; the exact v1.4.9 package
        // of the current executable-parent route is appended after it.
        assert_eq!(contract.applicability.len(), 2);
        assert_eq!(
            contract.applicability[0].artifact_sha256.as_deref(),
            Some(release.sha256.as_str())
        );
        assert_eq!(contract.applicability[0].upstream_ref, "v1.4.3");
        assert_eq!(contract.applicability[1].upstream_ref, "v1.4.9");
        assert_eq!(
            contract.applicability[1].artifact_sha256.as_deref(),
            Some("74948ebc0dbfd37c95ce5468b9b49dc277098c5141f66d44449ccb33d4b71594")
        );
        assert!(
            !sources
                .qualification
                .iter()
                .any(|record| { record.scope.port_id == port.id })
        );
    }

    #[test]
    fn road_rash_64_inert_launch_preparation_resolves_the_wrapper_and_named_rom_argument() {
        use sha2::{Digest, Sha256};

        let catalog = Catalog::embedded().unwrap();
        let mut port = catalog.port("road-rash-64-recompiled").unwrap().clone();
        let temporary = tempfile::tempdir().unwrap();
        let library = crate::Library::open(temporary.path().join("library")).unwrap();
        let install = temporary.path().join("install");
        let runtime = install.join("RoadRash64Recompiled-v1.4.3-Win64");
        std::fs::create_dir_all(&runtime).unwrap();
        let executable = runtime.join("RoadRash64Recompiled.exe");
        std::fs::write(&executable, b"inert executable; never run").unwrap();
        let source = temporary.path().join("synthetic.z64");
        let bytes = [0x80, 0x37, 0x12, 0x40, 1, 2, 3, 4];
        std::fs::write(&source, bytes).unwrap();
        // Only this isolated fixture copy accepts synthetic bytes. It establishes
        // Core path binding, not source admission or a real runtime observation.
        port.runtime_source_hashes.insert(
            "rr64.n64.us.1.0.z64".into(),
            hex::encode(Sha256::digest(bytes)),
        );
        let spec = crate::AdapterRegistry
            .get(port.adapter)
            .prepare_launch(
                &library,
                &port,
                Platform::WindowsX86_64,
                &install,
                Some(&source),
            )
            .unwrap();
        assert_eq!(spec.executable, executable);
        assert_eq!(spec.working_directory, runtime);
        assert_eq!(
            spec.arguments,
            ["--auto-rom", "rr64.n64.us.1.0.z64", "--skip-launcher"]
        );
        assert!(port.user_data_environment.is_none());
        assert!(runtime.join("portable.txt").is_file());
        assert!(!install.join("portable.txt").exists());
        assert_eq!(
            std::fs::read(runtime.join("rr64.n64.us.1.0.z64")).unwrap(),
            bytes
        );
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
    }

    #[test]
    fn road_rash_64_manifest_projects_persistence_and_keeps_package_helpers_immutable() {
        for (catalog, wrapper, executable_parent) in [
            (
                crate::test_fixture::historical_runtime_maintenance_catalog(),
                "RoadRash64Recompiled-v1.4.3-Win64",
                false,
            ),
            (
                Catalog::embedded().unwrap(),
                "RoadRash64Recompiled-v1.4.8-Win64",
                true,
            ),
        ] {
            let port = catalog.port("road-rash-64-recompiled").unwrap();
            let temporary = tempfile::tempdir().unwrap();
            let library = crate::Library::open(temporary.path().join("library")).unwrap();
            let install = temporary.path().join("install");
            let runtime = install.join(wrapper);
            std::fs::create_dir_all(runtime.join("tools/mk64-importer")).unwrap();
            for relative in [
                "RoadRash64Recompiled.exe",
                "tools/mk64-importer/rr64-mk64-importer.exe",
            ] {
                std::fs::write(runtime.join(relative), b"inert package fixture; never run")
                    .unwrap();
            }
            let qualification = crate::install::InstallQualification::from_catalog(
                &catalog,
                &port.id,
                Platform::WindowsX86_64,
            )
            .unwrap();
            assert_eq!(
                qualification.persistence_root(&install, &runtime.join("RoadRash64Recompiled.exe")),
                if executable_parent {
                    runtime.clone()
                } else {
                    install.clone()
                }
            );
            let installer = crate::Installer::new(library).unwrap();
            let artifact = crate::ArtifactIdentity {
                asset_name: "inert-road-rash-layout.zip".into(),
                sha256: "a".repeat(64),
                size: 32,
            };
            installer
                .create_manifest(
                    "fixture",
                    &port.id,
                    "fixture",
                    &artifact,
                    &qualification,
                    &install,
                )
                .unwrap();
            let manifest: serde_json::Value = serde_json::from_slice(
                &std::fs::read(install.join(".portcove-manifest.json")).unwrap(),
            )
            .unwrap();
            let actual: std::collections::BTreeSet<String> = manifest["mutable_paths"]
                .as_array()
                .unwrap()
                .iter()
                .map(|path| path.as_str().unwrap().to_owned())
                .collect();
            assert_eq!(port.n64_runtime_at_executable_parent, executable_parent);
            assert_eq!(
                port.persistent_paths.len(),
                if executable_parent { 36 } else { 35 }
            );
            assert!(
                port.persistent_paths
                    .iter()
                    .all(|path| path.starts_with(&format!("{wrapper}/")) != executable_parent)
            );
            let mut expected: std::collections::BTreeSet<String> = port
                .persistent_paths
                .iter()
                .map(|p| {
                    if executable_parent {
                        format!("{wrapper}/{p}")
                    } else {
                        p.clone()
                    }
                })
                .collect();
            expected.extend([
                format!("{wrapper}/RoadRash64Recompiled-runtime.log"),
                format!("{wrapper}/traffic-events.log"),
                format!("{wrapper}/portable.txt"),
                format!("{wrapper}/rr64.n64.us.1.0.z64.portcove-source.json"),
            ]);
            assert_eq!(actual, expected);
            for relative in [
                "RoadRash64Recompiled.exe",
                "tools/mk64-importer/rr64-mk64-importer.exe",
            ] {
                assert!(manifest["files"].as_array().unwrap().iter().any(|file| {
                    file["path"].as_str() == Some(format!("{wrapper}/{relative}").as_str())
                }));
            }
            let data_root = if executable_parent {
                &runtime
            } else {
                &install
            };
            let backup_entries = crate::persistence::entries(port, &[data_root]).unwrap();
            let prefix = if executable_parent {
                String::new()
            } else {
                format!("{wrapper}/")
            };
            assert!(backup_entries.contains(&format!("{prefix}rr64.n64.us.1.0.z64")));
            assert!(!backup_entries.contains(&format!("{prefix}portable.txt")));
            assert!(
                !backup_entries
                    .contains(&format!("{prefix}rr64.n64.us.1.0.z64.portcove-source.json"))
            );
            assert!(
                !backup_entries
                    .iter()
                    .any(|path| path.contains("tools/") || path.ends_with(".log"))
            );
        }
    }

    #[test]
    fn extreme_g_uses_gitlab_and_an_exact_source_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog
            .port("extreme-g-recompiled")
            .expect("Extreme-G should exist");
        assert_eq!(port.release.provider, crate::ReleaseSource::Gitlab);
        assert_eq!(port.release.repository, "sonicdcer/ExtremeGRecomp");
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Stable]);
        assert!(port.portable_marker);
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("extremeg.us.z64")
        );
        let profile = catalog.source_profile("extreme-g").unwrap();
        assert_eq!(
            profile.accepted_sha1,
            vec!["eb9b273431970a6124319a8fd125f0b2cacd8966"]
        );
        assert_eq!(
            profile.accepted_sha256,
            vec!["9e67bc574e40ef273759d587972655003d5213e625bfa68d3071dc9782d2071c"]
        );
    }

    #[test]
    fn upstream_maintenance_status_does_not_reinterpret_existing_port_contracts() {
        let started = std::time::Instant::now();
        eprintln!("catalog maintenance matrix: start");
        let baseline = Catalog::embedded().unwrap();
        // Each status change below uses a separate catalog. Verify the retained
        // contract against its creating definition once for every original port.
        for before in baseline.ports() {
            let retained =
                crate::installed_contract::InstalledContract::capture(&baseline, &before.id)
                    .unwrap();
            let retained_catalog = retained.catalog(&before.id).unwrap();
            assert_eq!(
                serde_json::to_value(retained_catalog.port(&before.id).unwrap()).unwrap(),
                serde_json::to_value(before).unwrap(),
                "retained {}",
                before.id
            );
        }
        for status in [
            crate::UpstreamStatus::Active,
            crate::UpstreamStatus::Retired,
            crate::UpstreamStatus::Superseded,
            crate::UpstreamStatus::Abandoned,
        ] {
            eprintln!(
                "catalog maintenance {status:?}: start after {:?}",
                started.elapsed()
            );
            let mut document = baseline.document().clone();
            for port in &mut document.ports {
                port.upstream_status = status;
            }
            let value = serde_json::to_string(&document).unwrap();
            let observed = Catalog::from_json(&value).unwrap();
            assert_eq!(observed.ports().len(), baseline.ports().len());
            for (before, after) in baseline.ports().iter().zip(observed.ports()) {
                let mut normalized = after.clone();
                normalized.upstream_status = before.upstream_status;
                assert_eq!(
                    serde_json::to_value(&normalized).unwrap(),
                    serde_json::to_value(before).unwrap(),
                    "{}",
                    before.id
                );
                for platform in &before.platforms {
                    if before
                        .release
                        .user_prepared
                        .get(platform)
                        .is_some_and(|runtime| {
                            runtime.trust == crate::ExternalRuntimeTrust::UserSelected
                        })
                    {
                        // Maintenance annotations cannot turn explicit user
                        // selection into an automatic managed executable grant.
                        for port in [before, after] {
                            assert!(
                                port.executable_hints
                                    .get(platform)
                                    .is_none_or(Vec::is_empty),
                                "{} on {platform:?}",
                                port.id
                            );
                            assert!(
                                crate::install::InstallQualification::from_port(port, *platform)
                                    .is_err(),
                                "{} on {platform:?}",
                                port.id
                            );
                        }
                        continue;
                    }
                    let original =
                        crate::install::InstallQualification::from_port(before, *platform).unwrap();
                    let after_status =
                        crate::install::InstallQualification::from_port(after, *platform).unwrap();
                    assert_eq!(
                        format!("{original:?}"),
                        format!("{after_status:?}"),
                        "{} on {platform:?}",
                        before.id
                    );
                }
            }
            eprintln!(
                "catalog maintenance {status:?}: complete after {:?}",
                started.elapsed()
            );
        }
    }

    #[test]
    fn shared_banjo_source_is_explicit() {
        let catalog = Catalog::embedded().expect("catalog should load");
        assert_eq!(
            catalog.port("lighthouse").unwrap().source_profile,
            catalog.port("banjo-recomp").unwrap().source_profile
        );
        let profile = catalog.source_profile("banjo-kazooie").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["59875835b9a5128bb0054315a7f929e2071c2001e528d70bf543e1d6680e6eff"]
        );
        let recomp = catalog.port("banjo-recomp").unwrap();
        assert_eq!(
            recomp.runtime_source_filename.as_deref(),
            Some("bk.n64.us.1.0.z64")
        );
        assert!(
            recomp
                .persistent_paths
                .iter()
                .any(|path| path == "bk.n64.us.1.0.z64")
        );
    }

    #[test]
    fn qualified_windows_ports_have_expected_evidence() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let windows_qualified = catalog
            .ports()
            .iter()
            .filter(|port| {
                port.automated_tested_platforms
                    .contains(&crate::Platform::WindowsX86_64)
            })
            .collect::<Vec<_>>();
        // BattleShip and the three Gen2Recomped titles moved to guided download and
        // registration on 2026-11-29; their managed evidence stays with retained installs.
        assert_eq!(windows_qualified.len(), 53);
        for port in windows_qualified {
            assert_eq!(
                port.automated_tested_platforms,
                vec![crate::Platform::WindowsX86_64]
            );
            assert_eq!(
                port.manually_validated_platforms,
                vec![crate::Platform::WindowsX86_64]
            );
        }
        for id in [
            "ghostship",
            "starship",
            "dkr-r",
            "vpw2-recompiled",
            "dr-mario-64-recomp",
            "re-blue",
            "g-diffuser",
            "openpete",
            "battleship",
            "gen2recomp-gold",
            "gen2recomp-silver",
            "gen2recomp-crystal",
        ] {
            let port = catalog.port(id).unwrap();
            assert!(port.automated_tested_platforms.is_empty());
            assert!(port.manually_validated_platforms.is_empty());
        }
    }

    #[test]
    fn aki_family_uses_exact_sources_and_portable_runtime_names() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let contracts = [
            (
                "wcw-world-tour",
                "5ad2d8359058c8bb71f08e3d3433b7a50d3bb645",
                "wcw-world-tour-recompiled",
                "wcw.nwo.worldtour.us.z64",
            ),
            (
                "vpw64",
                "f9e9fa2ed819c3a39db5cb6afeca186f021db5ed",
                "vpw64-recompiled",
                "vpw.vpw64.jp.z64",
            ),
            (
                "wcw-nwo-revenge",
                "e1711a2511394b9357b5f1ac8ca5cc17bd674836",
                "wcw-nwo-revenge-recompiled",
                "wcw.nwo.revenge.us.z64",
            ),
            (
                "wwf-wrestlemania-2000",
                "d7d1fad473fef9b61fe5f8273c975ee7c603a51b",
                "wwf-wrestlemania-2000-recompiled",
                "wwf.wm2k.us.z64",
            ),
            (
                "vpw2",
                "82dd25a044689eab57ab362fe10c0da6388c217a",
                "vpw2-recompiled",
                "vpw.vpw2.jp.z64",
            ),
            (
                "wwf-no-mercy",
                "91cee3d096f4a76644d8b35b9aead6448909abd1",
                "wwf-no-mercy-recompiled",
                "wwf.nomercy.us.z64",
            ),
        ];

        for (profile_id, sha1, port_id, runtime_source) in contracts {
            let profile = catalog.source_profile(profile_id).unwrap();
            assert_eq!(profile.accepted_extensions, vec!["z64"]);
            assert_eq!(profile.accepted_sha1, vec![sha1]);

            let port = catalog.port(port_id).unwrap();
            assert_eq!(port.channels, vec![crate::ReleaseChannel::Beta]);
            assert_eq!(
                port.runtime_source_filename.as_deref(),
                Some(runtime_source)
            );
            assert!(
                port.persistent_paths
                    .iter()
                    .any(|path| path == runtime_source)
            );
        }
    }

    #[test]
    fn quest_64_uses_its_exact_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("quest-64").unwrap();
        assert_eq!(
            profile.accepted_sha256,
            vec!["3292d99dd93c3054906887a84a00efdd747ee620cbea4601df2f7f82d5f74c74"]
        );
        let port = catalog.port("quest-64-recompiled").unwrap();
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Stable]);
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("quest64_us.z64")
        );
    }

    #[test]
    fn gen1_uses_its_verified_red_import_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("pokemon-gen-1").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["gb"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["5ca7ba01642a3b27b0cc0b5349b52792795b62d3ed977e98a09390659af96b7b"]
        );
        let port = catalog.port("gen1recomp").unwrap();
        // The upstream packaged runtime must not mount/download an independent
        // update payload over the Core-owned version (including portable mode).
        assert_eq!(
            port.launch_environment.get("POKEPORT_PORTMASTER_MANAGED"),
            Some(&"1".to_string())
        );
        assert!(port.portable_marker);
        assert_eq!(
            port.source_environment.as_deref(),
            Some("POKEPORT_IMPORT_ROM")
        );
        assert_eq!(port.launch_arguments, vec!["--game=red"]);
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("portcove-import.gb")
        );
        assert_eq!(
            port.runtime_source_materialization,
            Some(crate::RuntimeSourceMaterialization::Copy)
        );
        assert_eq!(port.runtime_mutable_paths, ["portcove-import.gb"]);
    }

    #[test]
    fn gen2_entries_bind_each_exact_rom_to_the_shared_importer() {
        let catalog = managed_route_fixture_catalog();
        let contracts = [
            (
                "gen2recomp-gold",
                "pokemon-gold",
                "gold",
                ["d8b8a3600a465308c9953dfa04f0081c05bdcb94"].as_slice(),
            ),
            (
                "gen2recomp-silver",
                "pokemon-silver",
                "silver",
                ["49b163f7e57702bc939d642a18f591de55d92dae"].as_slice(),
            ),
            (
                "gen2recomp-crystal",
                "pokemon-crystal",
                "crystal",
                [
                    "f2f52230b536214ef7c9924f483392993e226cfb",
                    "f4cd194bdee0d04ca4eac29e09b8e4e9d818c133",
                ]
                .as_slice(),
            ),
        ];

        for (port_id, profile_id, version, sha1) in contracts {
            let profile = catalog.source_profile(profile_id).unwrap();
            assert_eq!(profile.accepted_extensions, ["gbc"]);
            assert_eq!(profile.accepted_sha1, sha1);

            let port = catalog.port(port_id).unwrap();
            assert_eq!(port.source_profile.as_deref(), Some(profile_id));
            assert_eq!(
                port.source_environment.as_deref(),
                Some("POKEPORT_IMPORT_ROM")
            );
            assert_eq!(
                port.runtime_source_filename.as_deref(),
                Some("portcove-import.gbc")
            );
            assert_eq!(
                port.runtime_source_materialization,
                Some(crate::RuntimeSourceMaterialization::Copy)
            );
            assert_eq!(port.runtime_mutable_paths, ["portcove-import.gbc"]);
            assert_eq!(
                port.launch_environment
                    .get("POKEPORT_VERSION")
                    .map(String::as_str),
                Some(version)
            );
            // The fused runtime's own payload downloader must not replace the
            // Core-owned engine version.
            assert_eq!(
                port.launch_environment
                    .get("POKEPORT_NOTIFY_ONLY_UPDATES")
                    .map(String::as_str),
                Some("1")
            );
            assert!(port.portable_marker);
            assert_eq!(port.support_tier, crate::SupportTier::Beta);
            assert_eq!(
                port.automated_tested_platforms,
                [crate::Platform::WindowsX86_64]
            );
            assert_eq!(
                port.manually_validated_platforms,
                [crate::Platform::WindowsX86_64]
            );
        }
    }

    #[test]
    fn nocturne_uses_bounded_stfs_and_isolated_user_data() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("sotn-xbla").unwrap();
        assert!(profile.accepted_extensions.is_empty());
        assert_eq!(
            profile.accepted_sha256,
            ["efb36098df070c0ddd9e1058ee0c0e1570748b62d0ef93fc691b4c52798bd17c"]
        );

        let port = catalog.port("nocturne-recomp").unwrap();
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::StfsDirectory)
        );
        assert_eq!(port.runtime_source_filename.as_deref(), Some("assets"));
        assert_eq!(
            port.runtime_source_hashes
                .get("default.xex")
                .map(String::as_str),
            Some("26a58b074c5dd6185b77a8111a0012866d11cba674b4b0810d79dbf07ad68aa6")
        );
        assert_eq!(
            port.runtime_mutable_paths,
            ["assets", "logs", "nocturnerecomp.toml"]
        );
        assert_eq!(
            port.user_data_environment.as_deref(),
            Some("REX_USER_DATA_ROOT")
        );
        assert_eq!(
            port.launch_environment
                .get("REX_AUTO_UPDATE_ENABLED")
                .map(String::as_str),
            Some("false")
        );
        assert_eq!(
            port.automated_tested_platforms,
            [crate::Platform::WindowsX86_64]
        );
    }

    fn stfs_binding_catalog(mutate: impl FnOnce(&mut PortDefinition)) -> Result<Catalog> {
        let mut document = Catalog::embedded().unwrap().document().clone();
        let port = document
            .ports
            .iter_mut()
            .find(|port| port.id == "nocturne-recomp")
            .unwrap();
        port.runtime_stfs_package = Some(crate::StfsPackageProfile {
            content_types: vec!["000D0000".into()],
            title_ids: vec!["58410A6B".into()],
            max_package_bytes: 256 * 1024 * 1024,
        });
        mutate(port);
        Catalog::from_document(document)
    }

    #[test]
    fn stfs_package_bindings_are_bounded_and_only_valid_with_stfs_extraction() {
        stfs_binding_catalog(|_| {}).unwrap();
        type Edit = fn(&mut PortDefinition);
        let cases: [(&str, Edit); 9] = [
            ("no titles", |port| {
                port.runtime_stfs_package
                    .as_mut()
                    .unwrap()
                    .title_ids
                    .clear()
            }),
            ("lowercase title", |port| {
                port.runtime_stfs_package.as_mut().unwrap().title_ids = vec!["58410a6b".into()]
            }),
            ("short title", |port| {
                port.runtime_stfs_package.as_mut().unwrap().title_ids = vec!["58410A6".into()]
            }),
            ("duplicate title", |port| {
                port.runtime_stfs_package.as_mut().unwrap().title_ids =
                    vec!["58410A6B".into(), "58410A6B".into()]
            }),
            ("title update", |port| {
                port.runtime_stfs_package.as_mut().unwrap().content_types = vec!["000B0000".into()]
            }),
            ("no content type", |port| {
                port.runtime_stfs_package
                    .as_mut()
                    .unwrap()
                    .content_types
                    .clear()
            }),
            ("zero bound", |port| {
                port.runtime_stfs_package
                    .as_mut()
                    .unwrap()
                    .max_package_bytes = 0
            }),
            ("oversized bound", |port| {
                port.runtime_stfs_package
                    .as_mut()
                    .unwrap()
                    .max_package_bytes = 17 * 1024 * 1024 * 1024
            }),
            ("without stfs extraction", |port| {
                port.runtime_source_materialization = Some(RuntimeSourceMaterialization::Copy)
            }),
        ];
        for (label, edit) in cases {
            assert!(stfs_binding_catalog(edit).is_err(), "{label}");
        }
    }

    #[test]
    fn a_content_identity_requires_a_matching_port_binding() {
        let mut document = Catalog::embedded().unwrap().authoritative_document();
        let profile = document
            .source_catalog
            .as_mut()
            .unwrap()
            .identities
            .iter_mut()
            .find(|profile| profile.id == "sotn-xbla")
            .unwrap();
        let mut variant = profile.variants[0].clone();
        variant.id = "content-identity".into();
        variant.representations[0].id = "stfs-content".into();
        variant.representations[0].kind = crate::SourceRepresentationKind::StfsContent {
            package_types: vec![crate::StfsPackageType::Live, crate::StfsPackageType::Pirs],
            title_ids: vec!["58410A6B".into()],
            content_types: vec!["000D0000".into()],
            members: vec![crate::StfsContentMember {
                path: "default.xex".into(),
                sha256: "26a58b074c5dd6185b77a8111a0012866d11cba674b4b0810d79dbf07ad68aa6".into(),
            }],
        };
        profile.variants.push(variant);
        let with_binding = |title: Option<&str>| {
            let mut document = document.clone();
            let port = document
                .ports
                .iter_mut()
                .find(|port| port.id == "nocturne-recomp")
                .unwrap();
            port.runtime_stfs_package = title.map(|title| crate::StfsPackageProfile {
                content_types: vec!["000D0000".into()],
                title_ids: vec![title.into()],
                max_package_bytes: 256 * 1024 * 1024,
            });
            Catalog::from_json(&serde_json::to_string(&document).unwrap())
        };
        assert!(with_binding(None).is_err());
        assert!(with_binding(Some("58410A6C")).is_err());
        let catalog = with_binding(Some("58410A6B")).unwrap();
        // The content identity projects no digest into the compatibility profile, so the
        // exact NocturneRecomp package identity is unchanged.
        assert_eq!(
            catalog.source_profile("sotn-xbla").unwrap().accepted_sha256,
            ["efb36098df070c0ddd9e1058ee0c0e1570748b62d0ef93fc691b4c52798bd17c"]
        );

        for (label, edit) in [
            (
                "no members",
                (|members: &mut Vec<crate::StfsContentMember>| members.clear())
                    as fn(&mut Vec<crate::StfsContentMember>),
            ),
            ("unsafe member", |members| {
                members[0].path = "../default.xex".into()
            }),
            ("bad digest", |members| members[0].sha256 = "00".into()),
            ("colliding members", |members| {
                let mut second = members[0].clone();
                second.path = "DEFAULT.XEX".into();
                members.push(second)
            }),
        ] {
            let mut document = document.clone();
            let profile = document
                .source_catalog
                .as_mut()
                .unwrap()
                .identities
                .iter_mut()
                .find(|profile| profile.id == "sotn-xbla")
                .unwrap();
            let crate::SourceRepresentationKind::StfsContent { members, .. } =
                &mut profile.variants[1].representations[0].kind
            else {
                unreachable!()
            };
            edit(members);
            let port = document
                .ports
                .iter_mut()
                .find(|port| port.id == "nocturne-recomp")
                .unwrap();
            port.runtime_stfs_package = Some(crate::StfsPackageProfile {
                content_types: vec!["000D0000".into()],
                title_ids: vec!["58410A6B".into()],
                max_package_bytes: 256 * 1024 * 1024,
            });
            assert!(
                Catalog::from_json(&serde_json::to_string(&document).unwrap()).is_err(),
                "{label}"
            );
        }
    }

    #[test]
    fn no_shipped_port_declares_an_stfs_binding_or_content_identity_yet() {
        let catalog = Catalog::embedded().unwrap();
        assert!(
            catalog
                .ports()
                .iter()
                .all(|port| port.runtime_stfs_package.is_none())
        );
        assert!(catalog.ports().iter().all(|port| {
            port.source_profile.as_ref().is_none_or(|profile| {
                !crate::source_inspection::stfs_content_declared(&catalog, profile)
            })
        }));
    }

    fn rom_patch_catalog(mutate: impl FnOnce(&mut PortDefinition)) -> Result<Catalog> {
        let mut document =
            rom_patch_fixture_document(&"1".repeat(64), &"2".repeat(64), &"3".repeat(64));
        mutate(
            document
                .ports
                .iter_mut()
                .find(|port| port.id == ROM_PATCH_FIXTURE_PORT)
                .unwrap(),
        );
        Catalog::from_document(document)
    }

    #[test]
    fn a_complete_rom_patch_declaration_is_accepted_through_source_authority() {
        let catalog = rom_patch_catalog(|_| {}).expect("a complete declaration is valid");
        let port = catalog.port(ROM_PATCH_FIXTURE_PORT).unwrap();
        assert!(port.runtime_source_set.is_empty());
        assert_eq!(port.runtime_source_filename.as_deref(), Some("game.sfc"));
        let profile = catalog
            .source_profile(port.source_profile.as_deref().unwrap())
            .unwrap();
        assert_eq!(profile.kind, SourceKind::FileSet);
        assert_eq!(profile.members.len(), 2);
    }

    #[test]
    fn rom_patch_inputs_must_come_from_a_basename_file_set() {
        let document =
            rom_patch_fixture_document(&"1".repeat(64), &"2".repeat(64), &"3".repeat(64));
        let catalog = Catalog::from_document(document).unwrap();
        let port = catalog.port(ROM_PATCH_FIXTURE_PORT).unwrap();
        let profile = catalog
            .source_profile(port.source_profile.as_deref().unwrap())
            .unwrap()
            .clone();
        assert!(rom_patch_declaration_is_valid(
            std::slice::from_ref(&profile),
            port
        ));
        for kind in [SourceKind::File, SourceKind::RelativeFileSet] {
            let mut other = profile.clone();
            other.kind = kind;
            assert!(
                !rom_patch_declaration_is_valid(std::slice::from_ref(&other), port),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn rom_patch_materialization_requires_a_complete_exact_declaration() {
        rom_patch_catalog(|_| {}).expect("a complete synthetic declaration is valid");
        type Mutation = fn(&mut PortDefinition);
        let rejected: [(&str, Mutation); 11] = [
            ("missing declaration", |port| port.runtime_rom_patch = None),
            ("declaration without rom-patch", |port| {
                port.runtime_source_materialization = Some(RuntimeSourceMaterialization::Copy);
            }),
            ("original not an accepted member hash", |port| {
                port.runtime_rom_patch.as_mut().unwrap().original_sha256 = "4".repeat(64);
            }),
            ("patch not an accepted member hash", |port| {
                port.runtime_rom_patch.as_mut().unwrap().patch_sha256 = "1".repeat(64);
            }),
            ("original filenames match no member", |port| {
                port.runtime_rom_patch.as_mut().unwrap().original_filenames =
                    vec!["other.sfc".into()];
            }),
            ("same member for both inputs", |port| {
                let patch = port.runtime_rom_patch.as_mut().unwrap();
                patch.patch_filenames = patch.original_filenames.clone();
                patch.patch_sha256 = patch.original_sha256.clone();
            }),
            ("no output identity", |port| {
                port.runtime_source_hashes.clear()
            }),
            ("output identity for another file", |port| {
                port.runtime_source_hashes =
                    std::collections::BTreeMap::from([("other.sfc".into(), "3".repeat(64))]);
            }),
            ("several output identities", |port| {
                port.runtime_source_hashes
                    .insert("extra.sfc".into(), "5".repeat(64));
            }),
            ("destination not persistent", |port| {
                port.persistent_paths.retain(|path| path != "game.sfc");
            }),
            ("patch filenames match no member", |port| {
                port.runtime_rom_patch.as_mut().unwrap().patch_filenames = vec!["other.bps".into()];
            }),
        ];
        for (label, mutate) in rejected {
            let error = rom_patch_catalog(mutate)
                .err()
                .unwrap_or_else(|| panic!("{label} must be rejected"));
            assert_eq!(
                error.code,
                crate::ErrorCode::Usage,
                "{label}: {}",
                error.message
            );
        }
    }

    #[test]
    fn no_shipped_definition_declares_a_rom_patch() {
        for port in Catalog::embedded().unwrap().ports() {
            assert!(port.runtime_rom_patch.is_none(), "{}", port.id);
            assert_ne!(
                port.runtime_source_materialization,
                Some(RuntimeSourceMaterialization::RomPatch),
                "{}",
                port.id
            );
        }
    }

    fn disc_image_catalog(mutate: impl FnOnce(&mut PortDefinition)) -> Result<Catalog> {
        let mut document = Catalog::embedded().unwrap().document().clone();
        let port = document
            .ports
            .iter_mut()
            .find(|port| port.id == "nocturne-recomp")
            .unwrap();
        port.runtime_source_materialization = Some(RuntimeSourceMaterialization::XdvdfsDirectory);
        port.runtime_disc_image = Some(crate::DiscImageProfile {
            format: crate::DiscImageFormat::Xdvdfs,
            max_image_bytes: 9 * 1024 * 1024 * 1024,
            product_codes: vec!["4D5307E6".into()],
        });
        mutate(port);
        Catalog::from_document(document)
    }

    #[test]
    fn disc_image_materializations_require_a_complete_exact_declaration() {
        disc_image_catalog(|_| {}).expect("a complete synthetic declaration is valid");
        // A destination kept across updates is as valid as a regenerated one.
        disc_image_catalog(|port| {
            port.runtime_mutable_paths.retain(|path| path != "assets");
            port.persistent_paths.push("assets".into());
        })
        .expect("a persistent destination is valid");
        type Mutation = fn(&mut PortDefinition);
        let rejected: [(&str, Mutation); 11] = [
            ("missing declaration", |port| port.runtime_disc_image = None),
            ("wrong format", |port| {
                port.runtime_disc_image.as_mut().unwrap().format = crate::DiscImageFormat::Iso9660;
            }),
            ("no product codes", |port| {
                port.runtime_disc_image
                    .as_mut()
                    .unwrap()
                    .product_codes
                    .clear();
            }),
            ("unsafe product code", |port| {
                port.runtime_disc_image.as_mut().unwrap().product_codes = vec!["../x".into()];
            }),
            ("zero image bound", |port| {
                port.runtime_disc_image.as_mut().unwrap().max_image_bytes = 0;
            }),
            ("image bound above the fixed ceiling", |port| {
                port.runtime_disc_image.as_mut().unwrap().max_image_bytes = 17 * 1024 * 1024 * 1024;
            }),
            ("no anchors", |port| port.runtime_source_hashes.clear()),
            ("traversing anchor", |port| {
                port.runtime_source_hashes
                    .insert("../outside.xex".into(), "0".repeat(64));
            }),
            ("malformed anchor digest", |port| {
                port.runtime_source_hashes
                    .insert("default.xbe".into(), "not-a-digest".into());
            }),
            (
                "destination declared neither persistent nor mutable",
                |port| {
                    port.runtime_mutable_paths.retain(|path| path != "assets");
                },
            ),
            ("declaration without disc unpacking", |port| {
                port.runtime_source_materialization = Some(RuntimeSourceMaterialization::Copy);
            }),
        ];
        for (label, mutate) in rejected {
            let error = disc_image_catalog(mutate)
                .err()
                .unwrap_or_else(|| panic!("{label} must be rejected"));
            assert_eq!(
                error.code,
                crate::ErrorCode::Usage,
                "{label}: {}",
                error.message
            );
        }
    }

    #[test]
    fn an_optional_game_source_requires_a_staged_disc_image_source() {
        disc_image_catalog(|port| port.optional_game_source = true)
            .expect("an optional source on a staged disc-image port is valid");
        type Mutation = fn(&mut PortDefinition);
        let rejected: [(&str, Mutation); 3] = [
            ("non-staged adapter", |port| {
                port.optional_game_source = true;
                port.adapter = AdapterKind::NativePortable;
            }),
            ("no source profile", |port| {
                port.optional_game_source = true;
                port.source_profile = None;
            }),
            ("no disc image", |port| {
                port.optional_game_source = true;
                port.runtime_disc_image = None;
            }),
        ];
        for (label, mutate) in rejected {
            // Rejected by this check or by an earlier consistency check; either way refused.
            assert!(
                disc_image_catalog(mutate).is_err(),
                "{label} must be rejected"
            );
        }
        // The flag on an ordinary port (no disc image at all) is refused for that reason.
        let mut document = Catalog::embedded().unwrap().document().clone();
        document
            .ports
            .iter_mut()
            .find(|port| port.id == "nocturne-recomp")
            .unwrap()
            .optional_game_source = true;
        let Err(error) = Catalog::from_document(document) else {
            panic!("rejected");
        };
        assert_eq!(error.code, crate::ErrorCode::Usage);
        assert!(
            error.message.contains("optional game source"),
            "{}",
            error.message
        );
    }

    #[test]
    fn preserves_the_legacy_upstream_default_without_claiming_review() {
        use crate::UpstreamStatus;

        let catalog = Catalog::embedded().unwrap();
        let port = catalog
            .ports()
            .iter()
            .find(|port| port.declared_upstream_status().is_none())
            .unwrap();
        let mut explicit = serde_json::to_value(port).unwrap();
        assert_eq!(explicit["upstream_status"], "active");
        assert!(explicit.get("upstream_active_reviewed").is_none());

        let mut omitted = explicit.clone();
        omitted.as_object_mut().unwrap().remove("upstream_status");
        let legacy = serde_json::from_value::<PortDefinition>(explicit.clone()).unwrap();
        let unknown = serde_json::from_value::<PortDefinition>(omitted).unwrap();
        assert_eq!(legacy.declared_upstream_status(), None);
        assert_eq!(unknown.declared_upstream_status(), None);
        assert_eq!(serde_json::to_value(unknown).unwrap(), explicit);

        explicit["upstream_active_reviewed"] = true.into();
        let reviewed = serde_json::from_value::<PortDefinition>(explicit).unwrap();
        assert_eq!(
            reviewed.declared_upstream_status(),
            Some(UpstreamStatus::Active)
        );
        crate::signed_catalog::validate_installed_port_contract(&reviewed, &legacy).unwrap();

        let retired = catalog.port("paper-mario-recut").unwrap();
        assert_eq!(
            retired.declared_upstream_status(),
            Some(UpstreamStatus::Retired)
        );
    }

    #[test]
    fn only_ace_combat_6_ships_a_disc_image_declaration() {
        let catalog = Catalog::embedded().unwrap();
        let declaring: Vec<_> = catalog
            .ports()
            .iter()
            .filter(|port| {
                port.runtime_disc_image.is_some()
                    || port
                        .runtime_source_materialization
                        .is_some_and(|materialization| {
                            materialization.disc_image_format().is_some()
                        })
            })
            .map(|port| port.id.as_str())
            .collect();
        assert_eq!(declaring, ["ace-combat-6-recomp"]);

        let port = catalog.port("ace-combat-6-recomp").unwrap();
        assert_eq!(port.adapter, AdapterKind::StagedSourcePortable);
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::XdvdfsDirectory)
        );
        // The manual route keeps working: the disc image is an optional source.
        assert!(port.optional_game_source);
        let image = port.runtime_disc_image.as_ref().unwrap();
        assert_eq!(image.format, crate::DiscImageFormat::Xdvdfs);
        assert_eq!(image.product_codes, ["4E4D07D1"]);
        assert_eq!(image.max_image_bytes, 9 * 1024 * 1024 * 1024);
        assert_eq!(
            port.runtime_source_hashes
                .get("default.xex")
                .map(String::as_str),
            Some("6eefba42cdfe9121207e534d8d290009c98b1a8c60ae5334a33a4f15167cbbbc")
        );
        // The unpacked folder is the runtime's `assets`, kept across updates exactly as
        // the entry declared it before managed unpacking, and no support claim is added.
        assert_eq!(port.runtime_source_filename.as_deref(), Some("assets"));
        assert!(port.persistent_paths.iter().any(|path| path == "assets"));
        assert!(port.runtime_mutable_paths.is_empty());
        for kept in ["AC6.iso", "dlc", "ac6recomp.toml", "ac6_input.toml"] {
            assert!(
                port.persistent_paths.iter().any(|path| path == kept),
                "{kept}"
            );
        }
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
        assert!(port.manually_validated_platforms.is_empty());
        assert!(port.automated_tested_platforms.is_empty());
    }

    #[test]
    fn catalog_rejects_reserved_source_environment_variables() {
        let mut document: serde_json::Value =
            serde_json::from_str(EMBEDDED_CATALOG).expect("embedded JSON should parse");
        let port = document["ports"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|port| port["id"] == "gen1recomp")
            .unwrap();
        port["source_environment"] = serde_json::json!("GITHUB_TOKEN");

        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(error.to_string().contains("unsafe source environment"));
    }

    #[test]
    fn catalog_rejects_reserved_launch_and_user_data_environment_variables() {
        for (field, value, message) in [
            (
                "user_data_environment",
                "HOME",
                "unsafe user-data environment",
            ),
            (
                "launch_environment",
                "GITHUB_TOKEN",
                "unsafe built-in launch environment",
            ),
            (
                "launch_environment",
                "TEMP",
                "unsafe built-in launch environment",
            ),
            (
                "launch_environment",
                "TMP",
                "unsafe built-in launch environment",
            ),
            (
                "launch_environment",
                "SDL_RENDER_DRIVER",
                "unsafe built-in launch environment",
            ),
        ] {
            let mut document: serde_json::Value =
                serde_json::from_str(EMBEDDED_CATALOG).expect("embedded JSON should parse");
            let port = document["ports"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|port| port["id"] == "gen1recomp")
                .unwrap();
            if field == "launch_environment" {
                port[field] = serde_json::json!({});
                port[field][value] = serde_json::json!("unsafe");
            } else {
                port[field] = serde_json::json!(value);
            }

            let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
            assert!(error.to_string().contains(message));
        }
    }

    #[test]
    fn catalog_rejects_runtime_mutable_executables_and_portcove_metadata() {
        for relative in [
            "nocturnerecomp.exe",
            ".portcove-launched",
            "assets.portcove-source.json",
        ] {
            let mut document: serde_json::Value =
                serde_json::from_str(EMBEDDED_CATALOG).expect("embedded JSON should parse");
            let port = document["ports"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|port| port["id"] == "nocturne-recomp")
                .unwrap();
            port["runtime_mutable_paths"] = serde_json::json!(["assets", relative]);

            let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("invalid nonpersistent runtime path")
            );
        }
    }

    #[test]
    fn catalog_accepts_bounded_nonpersistent_runtime_file_patterns() {
        let mut document: serde_json::Value =
            serde_json::from_str(EMBEDDED_CATALOG).expect("embedded JSON should parse");
        let port = document["ports"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|port| port["id"] == "twisted-metal-4-recompiled")
            .unwrap();
        port["runtime_mutable_file_patterns"] = serde_json::json!([{
            "prefix": "psx_freeze_dump_",
            "suffix": ".json"
        }]);

        let catalog = Catalog::from_json(&document.to_string()).unwrap();
        let port = catalog.port("twisted-metal-4-recompiled").unwrap();
        assert_eq!(port.runtime_mutable_file_patterns.len(), 1);
        assert!(port.runtime_mutable_file_patterns[0].matches("psx_freeze_dump_opengl_1_2.json"));
    }

    #[test]
    fn catalog_rejects_conflicting_or_unsupported_runtime_file_patterns() {
        for (port_id, setup) in [
            ("twisted-metal-4-recompiled", "overlapping-pattern"),
            ("twisted-metal-4-recompiled", "persistent-pattern"),
            ("twisted-metal-4-recompiled", "persistent-path"),
            ("twisted-metal-4-recompiled", "runtime-path"),
            ("twisted-metal-4-recompiled", "generated-metadata"),
            ("g-diffuser", "source-set"),
            ("dusklight", "unsupported-adapter"),
        ] {
            let mut document: serde_json::Value =
                serde_json::to_value(managed_route_fixture_document()).unwrap();
            let port = document["ports"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|port| port["id"] == port_id)
                .unwrap();
            port["runtime_mutable_file_patterns"] = serde_json::json!([{
                "prefix": "psx_freeze_dump_",
                "suffix": ".json"
            }]);
            match setup {
                "overlapping-pattern" => {
                    port["runtime_mutable_file_patterns"]
                        .as_array_mut()
                        .unwrap()
                        .push(serde_json::json!({
                            "prefix": "psx_freeze_dump_opengl_",
                            "suffix": "_1.json"
                        }));
                }
                "persistent-path" => {
                    port["persistent_paths"]
                        .as_array_mut()
                        .unwrap()
                        .push(serde_json::json!("psx_freeze_dump_1.json"));
                }
                "persistent-pattern" => {
                    port["persistent_file_patterns"] = serde_json::json!([{
                        "prefix": "psx_freeze_dump_opengl_",
                        "suffix": "_1.json"
                    }]);
                }
                "runtime-path" => {
                    port["runtime_mutable_paths"] = serde_json::json!(["psx_freeze_dump_1.json"]);
                }
                "generated-metadata" => {
                    port["runtime_mutable_file_patterns"] = serde_json::json!([{
                        "prefix": ".portcove-",
                        "suffix": ".toml"
                    }]);
                }
                "source-set" => {
                    port["runtime_mutable_file_patterns"] = serde_json::json!([{
                        "prefix": "baserom.",
                        "suffix": ".z64"
                    }]);
                }
                "unsupported-adapter" => {}
                _ => unreachable!(),
            }

            let error = Catalog::from_json(&document.to_string()).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("invalid nonpersistent runtime file pattern"),
                "{port_id}: {setup}: {error}"
            );
        }
    }

    #[test]
    fn absent_runtime_file_patterns_preserve_catalog_serialization() {
        let catalog = Catalog::embedded().unwrap();
        let port = catalog.port("twisted-metal-4-recompiled").unwrap();
        assert!(port.runtime_mutable_file_patterns.is_empty());
        assert!(
            serde_json::to_value(port)
                .unwrap()
                .get("runtime_mutable_file_patterns")
                .is_none()
        );
    }

    #[test]
    fn catalog_rejects_escaping_runtime_subdirectories() {
        let mut document: serde_json::Value =
            serde_json::from_str(EMBEDDED_CATALOG).expect("embedded JSON should parse");
        let port = document["ports"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|port| port["id"] == "beetle-recomp")
            .unwrap();
        port["runtime_subdirectory"] = serde_json::json!("../outside");

        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(error.to_string().contains("unsafe runtime subdirectory"));
    }

    #[test]
    fn beetle_resolves_a_runtime_subdirectory_for_each_declared_platform() {
        let catalog = Catalog::from_json(EMBEDDED_CATALOG).expect("embedded catalog");
        let port = catalog.port("beetle-recomp").unwrap();
        assert_eq!(
            port.runtime_subdirectory_for(Platform::WindowsX86_64),
            Some("BeetleRecomp-Windows-x64")
        );
        assert_eq!(
            port.runtime_subdirectory_for(Platform::LinuxX86_64),
            Some("BeetleRecomp-Linux-x64")
        );
    }

    #[test]
    fn platform_runtime_subdirectories_are_n64_only_declared_and_safe() {
        let mutate = |id: &str, change: &dyn Fn(&mut serde_json::Value)| {
            let mut document: serde_json::Value =
                serde_json::from_str(EMBEDDED_CATALOG).expect("embedded JSON should parse");
            let port = document["ports"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|port| port["id"] == id)
                .unwrap();
            change(port);
            Catalog::from_json(&serde_json::to_string(&document).unwrap())
        };
        let error = mutate("beetle-recomp", &|port| {
            port["runtime_subdirectory_by_platform"] =
                serde_json::json!({"macos-aarch64": "wrapper"});
        })
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("platform runtime subdirectories")
        );
        let error = mutate("beetle-recomp", &|port| {
            port["runtime_subdirectory_by_platform"] =
                serde_json::json!({"linux-x86-64": "../outside"});
        })
        .unwrap_err();
        assert!(error.to_string().contains("unsafe runtime subdirectory"));
        let error = mutate("moshferatu-zombies-ate-my-neighbors-pc-port", &|port| {
            port["runtime_subdirectory_by_platform"] = serde_json::json!({"linux-x86-64": "zamn"});
        });
        assert!(error.is_err());
    }

    #[test]
    fn portable_runtime_outputs_cannot_cover_owned_or_unsafe_paths() {
        for (port_id, relative) in [
            ("ghostship", "ghostship.exe"),
            ("ghostship", "../outside.log"),
            ("ghostship", ".portcove-launched"),
            ("ghostship", "cache.portcove-source.json"),
            ("ghostship", "saves"),
            ("ghostship", "sm64.o2r"),
            ("spaghetti-kart", "baserom.us.z64"),
            ("cvlod-recomp", "LodRecomp.exe"),
            ("cvlod-recomp", "../outside.log"),
            ("cvlod-recomp", ".portcove-launched"),
            ("cvlod-recomp", "rom.z64"),
        ] {
            let mut document: serde_json::Value = serde_json::from_str(EMBEDDED_CATALOG).unwrap();
            let port = document["ports"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|port| port["id"] == port_id)
                .unwrap();
            port["runtime_mutable_paths"] = serde_json::json!([relative]);
            let error = Catalog::from_json(&document.to_string()).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("invalid nonpersistent runtime path"),
                "{port_id}: {relative}: {error}"
            );
        }
    }

    #[test]
    fn catalog_rejects_retcomm_launcher_as_a_game_release_source() {
        let mut document: serde_json::Value =
            serde_json::from_str(EMBEDDED_CATALOG).expect("embedded JSON should parse");
        let port = document["ports"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|port| port["id"] == "twisted-metal-4-recompiled")
            .unwrap();
        port["release"]["repository"] = serde_json::json!("TechnicallyComputers/RetComM-Launcher");

        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(error.to_string().contains("game upstream"));
    }

    #[test]
    fn mortal_kombat_uses_the_exact_shared_psx_bios_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog.port("mortal-kombat-4-recompiled").unwrap();
        assert_eq!(
            port.bios_source_profile.as_deref(),
            Some("psx-scph-1001-bios")
        );
        let bios = catalog.source_profile("psx-scph-1001-bios").unwrap();
        assert_eq!(bios.accepted_extensions, ["bin", "rom"]);
        assert_eq!(
            bios.accepted_sha1,
            ["10155d8d6e6e832d6ea66db9bc098321fb5e8ebf"]
        );
        assert_eq!(
            bios.accepted_sha256,
            ["71af94d1e47a68c11e8fdb9f8368040601514a42a5a399cda48c7d3bff1e99d3"]
        );
    }

    #[test]
    fn mortal_kombat_4_binds_its_v0_3_6_kits_on_all_four_platforms_with_split_mods() {
        let catalog = Catalog::embedded().unwrap();
        let port = catalog.port("mortal-kombat-4-recompiled").unwrap();
        assert_eq!(
            port.platforms,
            [
                Platform::WindowsX86_64,
                Platform::LinuxX86_64,
                Platform::MacosX86_64,
                Platform::MacosAarch64
            ]
        );
        assert_eq!(port.launch_arguments, ["--no-launcher"]);
        assert_eq!(port.runtime_subdirectory.as_deref(), Some("build-portcove"));
        assert_eq!(
            port.launch_environment["PSX_OVERLAY_CAPTURES"],
            "build-portcove/overlay-captures/overlay_captures.json"
        );
        for path in [
            "mods/installed",
            "mods/packages",
            "mods/.staging",
            "mods/state.toml",
            "mods/state.toml.tmp",
            "mods/texture-packs",
        ] {
            assert!(port.persistent_paths.iter().any(|p| p == path), "{path}");
        }
        // The build-staged bundle belongs to each runtime version, and no
        // PSXRecomp 031868cc or recomp-ui 14799da writer uses the former paths.
        for path in [
            "mods",
            "config",
            "game_options.json",
            "graphics.json",
            "input.json",
            "sound.json",
        ] {
            assert!(!port.persistent_paths.iter().any(|p| p == path), "{path}");
        }
        assert!(port.runtime_mutable_paths.iter().any(|p| p == "cache"));

        let document = serde_json::to_value(catalog.authoritative_document()).unwrap();
        let variant = &document["source_catalog"]["identities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|identity| identity["id"] == "mortal-kombat-4-psx")
            .unwrap()["variants"][0];
        assert_eq!(variant["product_codes"], serde_json::json!(["SLUS-00605"]));
        let kits = [
            "45b72a23db2286e0bebcdc31bb6a0d72346ccc333346011c711bc9d0b27fdde8",
            "5f4144ddce73767ca6be36640086d6e28f6223cb1f2e5862444c3c9ada32e9fd",
            "629c40e6aaa0df4c9a472242e6918f15ee50e9aec65374ee2c697e2d14903e64",
            "cb8d3533b9cf054a4c0f88094934f0d6d3689b887db915a88ff3b38c8cd8b9a7",
        ];
        let source_catalog = catalog.source_catalog().unwrap();
        let contracts = source_catalog
            .contracts
            .iter()
            .filter(|contract| contract.port_id == port.id)
            .collect::<Vec<_>>();
        assert_eq!(contracts.len(), 2);
        for contract in contracts {
            assert_eq!(
                contract.applicability.len(),
                kits.len(),
                "{:?}",
                contract.role
            );
            for sha256 in kits {
                assert!(contract.applies_to_release("v0.3.6", sha256));
            }
            assert!(!contract.applies_to_release("v0.3.5", kits[0]));
            assert!(
                contract
                    .evidence_ids
                    .iter()
                    .any(|id| id == "mortal-kombat-4-recompiled-v036-static-contract")
            );
        }
    }

    #[test]
    fn dusklight_uses_its_validated_disc_and_persistence_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("twilight-princess").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["iso", "gcm", "rvz"]);
        let port = catalog.port("dusklight").unwrap();
        for path in [
            "texture_replacements",
            "USA",
            "EUR",
            "JAP",
            "achievements.json",
            "config.json",
            "controller_ports.dat",
            "gamecontrollerdb.txt",
            "imgui.ini",
            "keyboard_bindings.dat",
            "states.json",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Dusklight persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn bomberman_hero_uses_its_validated_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("bomberman-hero").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["e021ec484a88c528256dbff80617e599768b074b0918dcec081ecbf365386542"]
        );
        let port = catalog.port("bomberman-hero-recomp").unwrap();
        assert_eq!(port.runtime_source_filename.as_deref(), Some("bmhero.z64"));
        for path in [
            "mods",
            "mod_config",
            "saves",
            "general.json",
            "graphics.json",
            "controls.json",
            "sound.json",
            "bmhero.z64",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Bomberman Hero persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn snowboard_kids_2_uses_its_validated_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("snowboard-kids-2").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["8af426d05af66033ab6ba8e643aaf3ea4eee329a642440600821f6faf6618ebd"]
        );
        let port = catalog.port("snowboard-kids-2-recomp").unwrap();
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("snowboardkids2.n64.us.z64")
        );
        for path in [
            "mods",
            "mod_config",
            "saves",
            "general.json",
            "graphics.json",
            "controls.json",
            "sound.json",
            "snowboardkids2.n64.us.z64",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Snowboard Kids 2 persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn goemon_64_uses_its_upstream_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog
            .port("goemon64-recomp")
            .expect("Goemon 64 should exist");
        let profile = catalog
            .source_profile("goemon-64")
            .expect("Goemon 64 source profile should exist");

        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["1603be37427a33548857fc3d2e8867ede71121c353fb631b79b44f1d94845d80"]
        );
        assert_eq!(port.runtime_source_filename.as_deref(), Some("mnsg.us.z64"));
        assert!(port.persistent_paths.iter().any(|path| path == "saves"));
        assert!(port.persistent_paths.iter().any(|path| path == "mods"));
        assert!(
            port.persistent_paths
                .iter()
                .any(|path| path == "mnsg.us.z64")
        );
    }

    #[test]
    fn dkr_r_registers_upstream_owned_launchers_without_replacing_managed_state() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog.port("dkr-r").expect("DKR-R should exist");

        assert_eq!(port.channels, vec![crate::ReleaseChannel::Stable]);
        assert_eq!(port.release.repository, "ThatGuyMcd/DKR-R");
        assert_eq!(port.project_url, "https://github.com/ThatGuyMcd/DKR-R");
        assert_eq!(port.platforms, vec![crate::Platform::WindowsX86_64]);
        assert_eq!(port.adapter, crate::AdapterKind::StagedSourcePortable);
        let runtime = &port.release.user_prepared[&crate::Platform::WindowsX86_64];
        assert_eq!(runtime.trust, crate::ExternalRuntimeTrust::UserSelected);
        assert!(port.executable_hints.is_empty());
        assert!(port.source_profile.is_none());
        assert!(port.persistent_paths.is_empty());
        assert!(port.launch_arguments.is_empty());
        assert!(
            crate::InstallQualification::from_catalog(
                &catalog,
                &port.id,
                crate::Platform::WindowsX86_64,
            )
            .is_err()
        );

        // A changed new-install route must not reinterpret existing managed
        // libraries. Keep using the frozen, published source/runtime contract.
        let retained =
            Catalog::from_json(include_str!("../catalog/catalog-schema1-fixture.json")).unwrap();
        let retained_port = retained.port("dkr-r").unwrap();
        assert!(
            crate::InstallQualification::from_catalog(
                &retained,
                &retained_port.id,
                crate::Platform::WindowsX86_64,
            )
            .is_ok()
        );
        assert_eq!(retained_port.adapter, crate::AdapterKind::N64RecompPortable);
        let profile = catalog
            .source_profile("diddy-kong-racing")
            .expect("DKR source profile should exist");
        assert_eq!(
            profile.accepted_sha1,
            vec![
                "0cb115d8716dbbc2922fda38e533b9fe63bb9670",
                "6d96743d46f8c0cd0edb0ec5600b003c89b93755"
            ]
        );
        assert!(
            retained_port
                .persistent_paths
                .iter()
                .any(|path| path == "dkr-runtime-data")
        );
        assert!(
            retained_port
                .persistent_paths
                .iter()
                .any(|path| path == "imgui.ini")
        );
        assert_eq!(
            retained_port.launch_arguments,
            ["--rom", "dkr-us-v80.z64", "--config", "dkr-runtime-data"]
        );
        assert!(port.automated_tested_platforms.is_empty());
    }

    #[test]
    fn tomba_alpha_requires_the_opt_in_beta_channel() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog
            .port("tomba-recompiled")
            .expect("Tomba should exist");

        assert_eq!(port.channels, vec![crate::ReleaseChannel::Beta]);
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
    }

    #[test]
    fn dino_crisis_admissions_bind_independent_platforms_and_two_track_contracts() {
        let catalog = Catalog::embedded().unwrap();
        let document = serde_json::to_value(catalog.authoritative_document()).unwrap();
        let cases = [
            (
                "alexbeav-dino-crisis-recomp",
                "dino-crisis-usa-rev1-psx",
                "usa-rev1",
                "SLUS-00922",
                "0ef3326f26f1d97f4ab467023ac6be5e1189a6d3",
                "Dino_Crisis_Recompiled.exe",
                "7fd9deaa0ef7f8b689b1092821c19ac6a0de87db",
                "8ef30ffe192343ef4e3c00de993b1ddf99deb106f65bf35f1689fccd4f7996a7",
                "d6afd2cc258481d7c8f7365db69fd1d1f6b2379ba2cb55a8d14783ddb838e1a1",
                "dino-crisis-",
            ),
            (
                "alexbeav-dino-crisis-2-recomp",
                "dino-crisis-2-usa-psx",
                "usa",
                "SLUS-01279",
                "f7c71427c4c8726c9114514746c42f10928fbaee",
                "Dino_Crisis_2_Recompiled.exe",
                "38514024f3a7cea54ff05ae3afdad0929920cb5a",
                "ce9d77b3d35254ba31b7cd1c3deef58adacde211fc399842e57fff9b78b56283",
                "f561b73a97abad3ea502283be8819360d52140e9a73e2284318f4bb0843c6125",
                "dino-crisis-2-",
            ),
        ];
        for (
            id,
            profile_id,
            variant,
            serial,
            data_sha1,
            executable,
            commit,
            sha256,
            linux_sha256,
            prefix,
        ) in cases
        {
            let port = catalog.port(id).unwrap();
            assert_eq!(port.adapter, AdapterKind::PsxRecompManaged);
            assert_eq!(
                port.platforms,
                [crate::Platform::WindowsX86_64, crate::Platform::LinuxX86_64]
            );
            assert_eq!(port.support_tier, crate::SupportTier::Beta);
            assert!(port.automated_tested_platforms.is_empty());
            assert!(port.manually_validated_platforms.is_empty());
            assert_eq!(
                port.executable_hints[&crate::Platform::WindowsX86_64],
                [executable]
            );
            assert_eq!(port.release.provider, crate::ReleaseSource::Github);
            assert!(port.release.direct.is_empty());
            assert_eq!(
                port.release.repository,
                format!(
                    "alexbeavs-ps1-ports/{}",
                    id.strip_prefix("alexbeav-").unwrap()
                )
            );
            assert_eq!(
                port.release.asset_hints[&crate::Platform::WindowsX86_64],
                [prefix, "-windows-x64.zip"]
            );
            let profile = document["source_catalog"]["identities"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == profile_id)
                .unwrap();
            assert_eq!(profile["variants"].as_array().unwrap().len(), 1);
            let source = &profile["variants"][0];
            assert_eq!(source["id"], variant);
            assert_eq!(source["product_codes"], serde_json::json!([serial]));
            let representation = &source["representations"][0];
            assert_eq!(source["representations"].as_array().unwrap().len(), 1);
            assert_eq!(representation["extensions"], serde_json::json!(["chd"]));
            assert_eq!(representation["track_counts"], serde_json::json!([2]));
            assert_eq!(
                representation["identities"],
                serde_json::json!([{
                    "scope": "psx-normalized-track-set", "sha1": data_sha1,
                    "sha256": null, "crc32": null
                }])
            );
            // This digest authenticates the first data track, not Track 2 or
            // a combined-disc representation from upstream's unpaired arrays.
            let contracts = document["source_catalog"]["contracts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c["port_id"] == id)
                .collect::<Vec<_>>();
            assert_eq!(contracts.len(), 2);
            for contract in contracts {
                assert_eq!(contract["admission_mode"], "enforced");
                // The game contract keeps the reviewed v0.1.1 kits first and
                // appends the v0.1.2 and then the v0.1.3 kits. The BIOS
                // contract names SCPH-1001, which only the v0.1.2 and later
                // kits select, so it starts with the v0.1.2 kits.
                let applicability = contract["applicability"].as_array().unwrap();
                let successors = if contract["role"] == "game" {
                    assert_eq!(applicability.len(), 6, "{id}");
                    assert_eq!(
                        serde_json::json!(applicability[..2]),
                        serde_json::json!([
                            { "upstream_ref": "v0.1.1", "artifact_sha256": sha256 },
                            {
                                "upstream_ref": "v0.1.1",
                                "artifact_sha256": linux_sha256
                            }
                        ])
                    );
                    &applicability[2..]
                } else {
                    assert_eq!(applicability.len(), 4, "{id}");
                    &applicability[..]
                };
                for (pair, version) in successors.chunks(2).zip(["v0.1.2", "v0.1.3"]) {
                    for binding in pair {
                        assert_eq!(binding["upstream_ref"], version, "{id}");
                    }
                }
                if contract["role"] == "game" {
                    assert_eq!(contract["authority_ref"], commit);
                    assert_eq!(contract["profile_id"], profile_id);
                    assert_eq!(
                        contract["supported_variant_ids"],
                        serde_json::json!([variant])
                    );
                } else {
                    assert_eq!(contract["role"], "bios");
                    assert_ne!(contract["authority_ref"], commit);
                    assert_eq!(contract["profile_id"], "psx-scph-1001-bios");
                    assert_eq!(
                        contract["supported_variant_ids"],
                        serde_json::json!(["legacy-accepted"])
                    );
                }
            }
            assert!(
                !document["source_catalog"]["qualification"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|q| q["scope"]["port_id"] == id)
            );
            let legacy = Catalog::from_json(SCHEMA_1_CATALOG_FIXTURE).unwrap();
            assert!(legacy.port(id).is_err());
        }
    }

    #[test]
    fn dino_crisis_runtime_coordinates_preserve_owned_writes_and_refuse_setup_host() {
        let catalog = Catalog::embedded().unwrap();
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("build-portcove");
        std::fs::create_dir(&runtime).unwrap();
        for (id, executable) in [
            ("alexbeav-dino-crisis-recomp", "Dino_Crisis_Recompiled.exe"),
            (
                "alexbeav-dino-crisis-2-recomp",
                "Dino_Crisis_2_Recompiled.exe",
            ),
        ] {
            let port = catalog.port(id).unwrap();
            assert_eq!(port.launch_arguments, ["--no-launcher"]);
            let selected = runtime.join(executable);
            let working = crate::adapter::launch_working_directory(
                port,
                root.path(),
                &selected,
                Platform::WindowsX86_64,
            )
            .unwrap();
            assert_eq!(working, runtime);
            assert!(
                crate::adapter::launch_working_directory(
                    port,
                    root.path(),
                    &root.path().join(executable),
                    Platform::WindowsX86_64,
                )
                .is_err()
            );
            let capture = root
                .path()
                .join(&port.launch_environment["PSX_OVERLAY_CAPTURES"]);
            assert_eq!(
                capture,
                working.join("overlay-captures/overlay_captures.json")
            );
            for owned in [
                "saves",
                "settings.toml",
                "input.ini",
                "keybinds.ini",
                "config.ini",
                "disc.cfg",
                "bios.cfg",
                "mods/installed",
                "mods/packages",
                "mods/.staging",
                "mods/state.toml",
                "mods/state.toml.tmp",
                "mods/texture-packs",
                "overlay-captures",
                "overlay_captures.json",
                "overlay_captures.json.d",
                "overlay_captures.addendum.jsonl",
            ] {
                assert!(port.persistent_paths.iter().any(|p| p == owned));
                assert!(!port.runtime_mutable_paths.iter().any(|p| p == owned));
            }
            // Each runtime version keeps its own build-staged mods/bundled.
            assert!(!port.persistent_paths.iter().any(|p| p == "mods"));
            assert!(port.runtime_mutable_paths.iter().any(|p| p == "cache"));
            let fallback_temp = port
                .runtime_mutable_file_patterns
                .iter()
                .find(|pattern| {
                    pattern.prefix == "overlay_captures.json." && pattern.suffix == ".tmp"
                })
                .unwrap();
            assert!(fallback_temp.matches("overlay_captures.json.42.1.tmp"));
            for persistent in [
                "overlay_captures.json",
                "overlay_captures.json.d",
                "overlay_captures.addendum.jsonl",
            ] {
                assert!(!fallback_temp.matches(persistent));
            }
            assert!(port.runtime_source_filename.is_none());
            assert!(port.runtime_source_materialization.is_none());
            assert_eq!(
                port.bios_source_profile.as_deref(),
                Some("psx-scph-1001-bios")
            );
        }
    }

    #[test]
    fn scph_5500_routes_bind_the_japan_retail_bios_only_to_their_v0_3_7_kits() {
        let catalog = Catalog::embedded().unwrap();
        let profile = catalog.source_profile("psx-scph-5500-bios").unwrap();
        let document = serde_json::to_value(catalog.authoritative_document()).unwrap();
        let identity = document["source_catalog"]["identities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|identity| identity["id"] == profile.id)
            .unwrap();
        assert_eq!(
            identity["variants"][0]["representations"][0]["identities"][0]["sha256"],
            "9c0421858e217805f4abe18698afea8d5aa36ff0727eb8484944e00eb5e7eadb"
        );
        for id in [
            "alexbeav-kings-field-recomp",
            "alexbeav-ace-combat-3-electrosphere-recomp",
        ] {
            let port = catalog.port(id).unwrap();
            assert_eq!(
                port.bios_source_profile.as_deref(),
                Some("psx-scph-5500-bios")
            );
            assert_eq!(port.launch_arguments, ["--no-launcher"], "{id}");
            assert!(!port.persistent_paths.iter().any(|path| path == "mods"));
            assert!(
                port.persistent_paths
                    .iter()
                    .any(|p| p == "mods/texture-packs")
            );
            let contracts = document["source_catalog"]["contracts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|contract| contract["port_id"] == id)
                .collect::<Vec<_>>();
            assert_eq!(contracts.len(), 2, "{id}");
            for contract in contracts {
                let applicability = contract["applicability"].as_array().unwrap();
                if contract["role"] == "game" {
                    assert_eq!(applicability.len(), 4, "{id}");
                    assert_eq!(applicability[0]["upstream_ref"], "v0.3.6", "{id}");
                } else {
                    assert_eq!(contract["profile_id"], "psx-scph-5500-bios", "{id}");
                    assert_eq!(
                        contract["supported_variant_ids"],
                        serde_json::json!(["japan-v3-0"])
                    );
                    assert_eq!(applicability.len(), 2, "{id}");
                }
                for binding in &applicability[applicability.len() - 2..] {
                    assert_eq!(binding["upstream_ref"], "v0.3.7", "{id}");
                }
            }
        }
    }

    #[test]
    fn alien_resurrection_and_musashi_bind_distinct_four_track_retail_bios_sources() {
        let catalog = Catalog::embedded().unwrap();
        let document = serde_json::to_value(catalog.authoritative_document()).unwrap();
        for (
            id,
            profile_id,
            serial,
            track_sha1,
            track_sha256,
            bios,
            bios_variant,
            exe,
            version,
            digest,
            linux_digest,
            prefix,
            commit,
        ) in [
            (
                "alexbeav-alien-resurrection-recomp",
                "alien-resurrection-europe-psx",
                "SLES-02913",
                "5642c4f4ba6f06323778ae29c59c6dc863d49f55",
                "af3da8902c6d3f55aaeff960adbeda61c7a630e820e34bc133ffe972cd100237",
                "psx-scph-5552-bios",
                "europe-v3-0",
                "Alien_Resurrection_Recompiled.exe",
                "v0.1.4",
                "2eb2ba6aa955684145271393f635e43854deab116a629de69443a7d310e994d5",
                "f74640da6476e25dcb36b966d33398829639fb470af8435b9dea88f1abc65995",
                "alien-resurrection-recomp-",
                "38ac885663ca130ae39e05eb5fe2d6ad3ba4e68c",
            ),
            (
                "alexbeav-brave-fencer-musashi-recomp",
                "brave-fencer-musashi-usa-psx",
                "SLUS-00726",
                "b44f0f0a19936f23b26188b658e13201a6a9c211",
                "5455c324a026e22a8e53ca38f673e9e96e2cf653686ae553f933683aa16d4401",
                "psx-scph-1001-bios",
                "legacy-accepted",
                "Brave_Fencer_Musashi_Recompiled.exe",
                "v0.1.3",
                "9c65de1c5b539495f9ec2909ff786ac5b655aba05045d74e4801943a8c3158f5",
                "d0f4a7c035fd7fc52272cb84f91ba9c4b5dd0fea788a0699dfa98fb9980dea8e",
                "brave-fencer-musashi-recomp-",
                "54ddfe971dfd79134f2593b00dbd9b78ae51536b",
            ),
        ] {
            let port = catalog.port(id).unwrap();
            assert_eq!(port.adapter, AdapterKind::PsxRecompManaged);
            assert_eq!(
                port.platforms,
                [crate::Platform::WindowsX86_64, crate::Platform::LinuxX86_64]
            );
            assert!(port.automated_tested_platforms.is_empty());
            assert!(port.manually_validated_platforms.is_empty());
            assert_eq!(
                port.executable_hints[&crate::Platform::WindowsX86_64],
                [exe]
            );
            assert_eq!(port.bios_source_profile.as_deref(), Some(bios));
            assert_eq!(port.launch_arguments, ["--no-launcher"]);
            assert_eq!(port.runtime_subdirectory.as_deref(), Some("build-portcove"));
            for owned in [
                "saves",
                "settings.toml",
                "bios.cfg",
                "disc.cfg",
                "overlay-captures",
                "overlay_captures.json.d",
            ] {
                assert!(port.persistent_paths.iter().any(|path| path == owned));
                assert!(!port.runtime_mutable_paths.iter().any(|path| path == owned));
            }
            assert_eq!(port.release.provider, crate::ReleaseSource::Github);
            assert!(port.release.direct.is_empty());
            assert_eq!(
                port.release.repository,
                format!(
                    "alexbeavs-ps1-ports/{}",
                    id.strip_prefix("alexbeav-").unwrap()
                )
            );
            assert_eq!(
                port.release.asset_hints[&crate::Platform::WindowsX86_64],
                [prefix, "-windows-x64.zip"]
            );
            let identity = document["source_catalog"]["identities"]
                .as_array()
                .unwrap()
                .iter()
                .find(|value| value["id"] == profile_id)
                .unwrap();
            let variant = &identity["variants"][0];
            assert_eq!(variant["product_codes"], serde_json::json!([serial]));
            let representation = &variant["representations"][0];
            assert_eq!(representation["track_counts"], serde_json::json!([4]));
            assert_eq!(representation["extensions"], serde_json::json!(["chd"]));
            assert_eq!(
                representation["identities"],
                serde_json::json!([{
                    "scope": "psx-normalized-track-set", "sha1": track_sha1,
                    "sha256": track_sha256, "crc32": null
                }])
            );
            let contracts = document["source_catalog"]["contracts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|value| value["port_id"] == id)
                .collect::<Vec<_>>();
            assert_eq!(contracts.len(), 2);
            for contract in contracts {
                assert_eq!(contract["admission_mode"], "enforced");
                assert_eq!(contract["authority_ref"], commit);
                // Historical release-specific source evidence stays exact and
                // first; later reviewed releases are appended after it.
                let applicability = contract["applicability"].as_array().unwrap();
                assert!(matches!(applicability.len(), 2 | 4), "{id}");
                if applicability.len() == 4 {
                    assert_eq!(
                        applicability[2]["upstream_ref"],
                        applicability[3]["upstream_ref"]
                    );
                    assert_ne!(applicability[2]["upstream_ref"], version);
                }
                assert_eq!(
                    serde_json::json!(applicability[..2]),
                    serde_json::json!([
                        { "upstream_ref": version, "artifact_sha256": digest },
                        {
                            "upstream_ref": version,
                            "artifact_sha256": linux_digest
                        }
                    ])
                );
                if contract["role"] == "game" {
                    assert_eq!(contract["profile_id"], profile_id);
                } else {
                    assert_eq!(contract["role"], "bios");
                    assert_eq!(contract["profile_id"], bios);
                    assert_eq!(
                        contract["supported_variant_ids"],
                        serde_json::json!([bios_variant])
                    );
                }
            }
            assert!(
                !document["source_catalog"]["qualification"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|value| value["scope"]["port_id"] == id)
            );
        }
    }

    #[test]
    fn managed_psx_linux_parity_binds_four_exact_assets_without_runtime_qualification() {
        let catalog = Catalog::embedded().unwrap();
        let document = serde_json::to_value(catalog.authoritative_document()).unwrap();
        for (id, executable, version, prefix, sha256) in [
            (
                "alexbeav-dino-crisis-recomp",
                "Dino_Crisis_Recompiled",
                "v0.1.1",
                "dino-crisis-",
                "d6afd2cc258481d7c8f7365db69fd1d1f6b2379ba2cb55a8d14783ddb838e1a1",
            ),
            (
                "alexbeav-dino-crisis-2-recomp",
                "Dino_Crisis_2_Recompiled",
                "v0.1.1",
                "dino-crisis-2-",
                "f561b73a97abad3ea502283be8819360d52140e9a73e2284318f4bb0843c6125",
            ),
            (
                "alexbeav-alien-resurrection-recomp",
                "Alien_Resurrection_Recompiled",
                "v0.1.4",
                "alien-resurrection-recomp-",
                "f74640da6476e25dcb36b966d33398829639fb470af8435b9dea88f1abc65995",
            ),
            (
                "alexbeav-brave-fencer-musashi-recomp",
                "Brave_Fencer_Musashi_Recompiled",
                "v0.1.3",
                "brave-fencer-musashi-recomp-",
                "d0f4a7c035fd7fc52272cb84f91ba9c4b5dd0fea788a0699dfa98fb9980dea8e",
            ),
        ] {
            let port = catalog.port(id).unwrap();
            assert_eq!(port.adapter, AdapterKind::PsxRecompManaged);
            assert_eq!(
                port.platforms,
                [crate::Platform::WindowsX86_64, crate::Platform::LinuxX86_64]
            );
            assert_eq!(
                port.executable_hints[&crate::Platform::LinuxX86_64],
                [executable]
            );
            assert_eq!(port.runtime_subdirectory.as_deref(), Some("build-portcove"));
            assert_eq!(port.launch_arguments, ["--no-launcher"]);
            assert!(port.automated_tested_platforms.is_empty());
            assert!(port.manually_validated_platforms.is_empty());
            assert_eq!(port.release.provider, crate::ReleaseSource::Github);
            assert!(port.release.direct.is_empty());
            assert_eq!(
                port.release.repository,
                format!(
                    "alexbeavs-ps1-ports/{}",
                    id.strip_prefix("alexbeav-").unwrap()
                )
            );
            assert_eq!(
                port.release.asset_hints[&crate::Platform::LinuxX86_64],
                [prefix, "-linux-x64.zip"]
            );
            let evidence_id = format!("{id}-{}-linux-static-contract", version.replace('.', "-"));
            assert!(
                document["source_catalog"]["evidence"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|evidence| evidence["id"].as_str() == Some(evidence_id.as_str()))
            );
            let contracts = document["source_catalog"]["contracts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|contract| contract["port_id"] == id)
                .collect::<Vec<_>>();
            assert_eq!(contracts.len(), 2);
            for contract in contracts {
                // The historical pair, optionally followed by reviewed
                // successors, each a Windows and Linux kit pair.
                let applicability = contract["applicability"].as_array().unwrap();
                assert!(matches!(applicability.len(), 2 | 4 | 6), "{id}");
                for pair in applicability[2..].chunks(2) {
                    assert_eq!(pair[0]["upstream_ref"], pair[1]["upstream_ref"], "{id}");
                    assert_ne!(pair[0]["upstream_ref"], version, "{id}");
                }
                if contract["role"] == "bios" && applicability[0]["upstream_ref"] != version {
                    // A BIOS contract retargeted to a later kit's retail BIOS
                    // binds only those later pairs (see the Dino Crisis test).
                    assert_eq!(
                        applicability[0]["upstream_ref"],
                        applicability[1]["upstream_ref"]
                    );
                    continue;
                }
                assert_eq!(contract["applicability"][1]["artifact_sha256"], sha256);
                assert!(
                    contract["evidence_ids"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|evidence| evidence.as_str() == Some(evidence_id.as_str()))
                );
            }
            assert!(
                !document["source_catalog"]["qualification"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|record| record["scope"]["port_id"] == id)
            );
        }
    }

    #[test]
    fn newly_qualified_psx_ports_use_exact_hash_only_disc_contracts() {
        let catalog = Catalog::embedded().expect("catalog should load");
        for (port_id, profile_id, sha1, executable) in [
            (
                "yu-gi-oh-forbidden-memories-recompiled",
                "yu-gi-oh-forbidden-memories-psx",
                "d5785a41900a10968d4a28a390666c4b9879b796",
                "Yu_Gi_Oh_Forbidden_Memories_Recompiled.exe",
            ),
            (
                "revelations-persona-recompiled",
                "revelations-persona-psx",
                "3e7d8019a3191a29a48bb9d574cf05b1bc998c06",
                "Revelations__Persona_Recompiled.exe",
            ),
        ] {
            let profile = catalog.source_profile(profile_id).unwrap();
            assert_eq!(profile.accepted_sha1, vec![sha1]);
            assert!(profile.accepted_sha256.is_empty());
            assert_eq!(profile.disc.as_ref().unwrap().track_counts, vec![1]);

            let port = catalog.port(port_id).unwrap();
            assert_eq!(port.source_profile.as_deref(), Some(profile_id));
            let mut platforms = vec![crate::Platform::WindowsX86_64];
            if port_id == "revelations-persona-recompiled" {
                platforms.push(crate::Platform::LinuxX86_64);
            }
            assert_eq!(port.platforms, platforms);
            assert!(port.automated_tested_platforms.is_empty());
            assert!(
                port.executable_hints[&crate::Platform::WindowsX86_64]
                    .iter()
                    .any(|hint| hint == executable)
            );
            assert!(port.persistent_paths.iter().any(|path| path == "input.ini"));
            assert!(
                port.runtime_mutable_paths
                    .iter()
                    .any(|path| path == "psx_last_run_report.json")
            );
        }
    }

    #[test]
    fn donkey_kong_64_uses_its_upstream_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("donkey-kong-64").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["b6347d9f1f75d38a88d829b4f80b1acf0d93344170a5fbe9546c484dae416ce3"]
        );

        let port = catalog.port("donkey-kong-64-recompiled").unwrap();
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Stable]);
        assert_eq!(port.runtime_source_filename.as_deref(), Some("DK64.z64"));
        for path in [
            "mods",
            "mod_config",
            "saves",
            "general.json",
            "graphics.json",
            "controls.json",
            "sound.json",
            "technical.json",
            "DK64.z64",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Donkey Kong 64 persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn automobili_lamborghini_uses_its_upstream_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("automobili-lamborghini").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["cab2467684a58bc19c787423d704a961aa497629763367d9fe691172de58591c"]
        );

        let port = catalog.port("automobili-lamborghini-recompiled").unwrap();
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Stable]);
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("Automobili Lamborghini (USA).z64")
        );
        for path in [
            "mods",
            "mod_config",
            "saves",
            "graphics.json",
            "controls.json",
            "player.json",
            "lambo_controller_pak.mpk",
            "lambo_savestate.lstate",
            "Automobili Lamborghini (USA).z64",
            "lamborghini.us.z64",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Automobili Lamborghini persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn beetle_recomp_uses_its_stable_and_continuous_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("beetle-adventure-racing").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["6addd60de277c83351eff83099e4dab25ac45279b6401728cfda9eea2f1380df"]
        );

        let port = catalog.port("beetle-recomp").unwrap();
        assert_eq!(
            port.channels,
            vec![
                crate::ReleaseChannel::Stable,
                crate::ReleaseChannel::Rolling
            ]
        );
        assert_eq!(port.release.rolling_tag.as_deref(), Some("Continuous"));
        assert_eq!(
            port.runtime_subdirectory.as_deref(),
            Some("BeetleRecomp-Windows-x64")
        );
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("bar.n64.us.z64")
        );
        for path in [
            "BeetleRecomp-Windows-x64/mods",
            "BeetleRecomp-Windows-x64/mod_config",
            "BeetleRecomp-Windows-x64/saves",
            "BeetleRecomp-Windows-x64/graphics.json",
            "BeetleRecomp-Windows-x64/input.json",
            "BeetleRecomp-Windows-x64/cheats.cfg",
            "BeetleRecomp-Windows-x64/bar.n64.us.z64",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "BeetleRecomp persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn aerogauge_uses_its_upstream_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("aerogauge").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["2cc529109b11b00289d87f693a40591ef260d1dc7c1129113966ba6ddb1be4a5"]
        );

        let port = catalog.port("aerogauge-recompiled").unwrap();
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Stable]);
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("AeroGauge (USA).z64")
        );
        for path in [
            "mods",
            "mod_config",
            "saves",
            "graphics.json",
            "AeroGauge (USA).z64",
            "aerogauge.us.z64",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "AeroGauge persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn trouble_makers_requires_the_upstream_us_1_1_source() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("trouble-makers").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["e00ab74c3dee79efaafe8e10f2a6b67784d7327ab588d8ef90ad8945427da627"]
        );
    }

    #[test]
    fn perfect_dark_uses_its_recommended_rolling_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("perfect-dark").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["4e51142acac686d96861cecc58cf7cb7c3b06b21733b7f8ed609a709dc039a21"]
        );
        let port = catalog.port("perfect-dark").unwrap();
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Rolling]);
        assert_eq!(
            port.platforms,
            [
                Platform::WindowsX86_64,
                Platform::LinuxX86_64,
                Platform::MacosX86_64,
                Platform::MacosAarch64
            ]
        );
        assert_eq!(
            port.release.tar_xz_platforms,
            [Platform::MacosX86_64, Platform::MacosAarch64]
        );
        assert!(port.release.grant_declared_executable);
        assert_eq!(port.executable_hints[&Platform::LinuxX86_64], ["pd.x86_64"]);
        assert_eq!(port.executable_hints[&Platform::MacosX86_64], ["pd.x86_64"]);
        assert_eq!(port.executable_hints[&Platform::MacosAarch64], ["pd.arm64"]);
        assert_eq!(port.automated_tested_platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.manually_validated_platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.launch_arguments, vec!["--portable"]);
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("data/pd.ntsc-final.z64")
        );
    }

    #[test]
    fn harvest_moon_uses_its_validated_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("harvest-moon-64").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["15c570120bfaa97b4580762f5ee5939a56ba054e696925ea81ccfa55a022d2a6"]
        );
        let port = catalog.port("harvest-moon-64-recomp").unwrap();
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("harvest_moon_64.z64")
        );
        for path in [
            "mods",
            "mod_config",
            "saves",
            "general.json",
            "graphics.json",
            "controls.json",
            "sound.json",
            "harvest_moon_64.z64",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Harvest Moon persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn mega_man_uses_its_validated_portable_runtime_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("mega-man-64").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["618d49bf62913b376e4858f1422a51a4352792b070fe6305860dd43e28353999"]
        );
        let port = catalog.port("mega-man-64-recompiled").unwrap();
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("megaman.n64.us.1.0.z64")
        );
        for path in [
            "mods",
            "mod_config",
            "saves",
            "general.json",
            "graphics.json",
            "controls.json",
            "sound.json",
            "megaman.n64.us.1.0.z64",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Mega Man persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn two_ship_persists_generated_assets_and_settings() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog.port("2ship2harkinian").unwrap();
        for path in [
            "mm.o2r",
            "2ship2harkinian.json",
            "imgui.ini",
            "2S2HTimeSplitData.json",
            "saves",
            "presets",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "2Ship persistence contract is missing {path}"
            );
        }
        assert_eq!(
            port.runtime_mutable_paths,
            std::iter::once("logs/2 Ship 2 Harkinian.log".into())
                .chain((1..=10).map(|index| format!("logs/2 Ship 2 Harkinian.{index}.log")))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn spaghetti_kart_requires_the_upstream_supported_us_z64() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("mario-kart-64").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["d6b8538dd63f0132ecb2856e7d32816ed3c30e3e479aecd23cf83fb6ba17a5da"]
        );
    }

    #[test]
    fn ghostship_requires_the_supported_us_super_mario_64_z64() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("ghostship-source").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["17ce077343c6133f8c9f2d6d6d9a4ab62c8cd2aa57c40aea1f490b4c8bb21d91"]
        );
        let port = catalog.port("ghostship").unwrap();
        for path in ["sm64.o2r", "ghostship.cfg.json", "saves", "mods"] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Ghostship persistence contract is missing {path}"
            );
        }

        let source_catalog = catalog.source_catalog().unwrap();
        let contract = source_catalog
            .contracts
            .iter()
            .find(|contract| contract.id == "ghostship-game-source")
            .unwrap();
        assert_eq!(
            contract.supported_variant_ids,
            ["super-mario-64-us", "super-mario-64-jp"]
        );
        assert_eq!(
            contract.authority_ref,
            "762ce4a6dff8d69b934a41a326ae41e78431e6cd"
        );
        assert_eq!(
            contract.evidence_ids,
            [
                "ghostship-2-0-0-source-contract",
                "ghostship-3-0-0-source-contract"
            ]
        );
        assert_eq!(
            contract
                .applicability
                .iter()
                .map(|binding| (
                    binding.upstream_ref.as_str(),
                    binding.artifact_sha256.as_deref(),
                ))
                .collect::<Vec<_>>(),
            [
                ("2.0.0", None),
                (
                    "3.0.0",
                    Some("49a0ab6c6624ccb20d29bb433f391d017f638f2b7db0601eae7808574a62aa18")
                ),
            ]
        );
        let evidence = source_catalog
            .evidence
            .iter()
            .find(|evidence| evidence.id == "ghostship-3-0-0-source-contract")
            .unwrap();
        assert_eq!(
            evidence.authority_ref,
            "deb091c29caff57dd986398087b058f16b11911e"
        );
        assert_eq!(
            evidence.immutable_url,
            "https://github.com/HarbourMasters/Ghostship/blob/deb091c29caff57dd986398087b058f16b11911e/config.yml"
        );
        assert!(
            source_catalog
                .identities
                .iter()
                .find(|identity| identity.id == "ghostship-source")
                .unwrap()
                .variants
                .iter()
                .any(|variant| variant.id == "legacy-accepted" && variant.legacy_projection_only)
        );

        // Isolated structural evidence exercises artifact admission; it is never
        // written to the embedded catalog or credited as an observed lifecycle.
        let mut document = catalog.authoritative_document();
        let fixture = document.source_catalog.as_mut().unwrap();
        fixture.evidence.push(crate::CatalogEvidence {
            id: "ghostship-applicability-fixture".into(),
            role: crate::CatalogEvidenceRole::PortcoveQualification,
            authority: "Portcove isolated fixture".into(),
            authority_ref: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            reviewed_at: "2026-10-11".into(),
            claim: "Synthetic structural applicability admission only".into(),
            immutable_url: "https://github.com/boburning/portcove/blob/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/fixture.json".into(),
            live_url: None,
        });
        fixture.qualification.push(crate::SourceEvidence {
            scope: crate::SourceEvidenceScope {
                port_id: "ghostship".into(),
                platform: crate::Platform::WindowsX86_64,
                artifact_sha256: Some(
                    "49a0ab6c6624ccb20d29bb433f391d017f638f2b7db0601eae7808574a62aa18".into(),
                ),
                upstream_ref: Some("3.0.0".into()),
                contract_id: Some("ghostship-game-source".into()),
                variant: crate::SourceVariantScope::Exact {
                    identity: crate::SourceIdentity {
                        game_id: "ghostship-source".into(),
                        variant_id: "super-mario-64-us".into(),
                        representation_id: "canonical-rom".into(),
                    },
                },
                check_version: Some("ghostship-applicability-fixture-v1".into()),
            },
            kind: crate::SourceEvidenceKind::StructuralCheck,
            outcome: crate::SourceEvidenceOutcome::Passed,
            observed_at: 1,
            portcove_version: None,
            portcove_commit: None,
            method: "isolated structural fixture; no runtime execution".into(),
            evidence_ids: vec!["ghostship-applicability-fixture".into()],
            setup_coverage: Vec::new(),
            failure_dimension: None,
        });
        Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap();
        let mut unbound = document.clone();
        unbound
            .source_catalog
            .as_mut()
            .unwrap()
            .contracts
            .iter_mut()
            .find(|contract| contract.id == "ghostship-game-source")
            .unwrap()
            .applicability
            .retain(|binding| binding.upstream_ref != "3.0.0");
        let error = Catalog::from_json(&serde_json::to_string(&unbound).unwrap()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("reviewed artifact applicability")
        );
        document
            .source_catalog
            .as_mut()
            .unwrap()
            .qualification
            .last_mut()
            .unwrap()
            .scope
            .artifact_sha256 = Some("c".repeat(64));
        let error = Catalog::from_json(&serde_json::to_string(&document).unwrap()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("reviewed artifact applicability")
        );
    }

    #[test]
    fn bomberman_recomp_uses_its_pinned_us_rom_filename() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("bomberman-64").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64"]);
        assert_eq!(
            profile.accepted_sha256,
            vec!["e6da7c26127788cd894b88b71cc055ff9dec0d0f4f8e10d9b15b40153af2b52a"]
        );
        let port = catalog.port("bm64-recomp").unwrap();
        assert_eq!(port.runtime_source_filename.as_deref(), Some("bm64_us.z64"));
        assert!(
            port.persistent_paths
                .iter()
                .any(|path| path == "bm64_us.z64")
        );
    }

    #[test]
    fn snap64_uses_an_exact_isolated_portable_source_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("pokemon-snap").unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64", "n64", "v64"]);
        assert_eq!(
            profile.accepted_sha1,
            vec!["edc7c49cc568c045fe48be0d18011c30f393cbaf"]
        );
        assert_eq!(
            profile.accepted_sha256,
            vec!["a1d5d816db7f8557ee04c35a011326d058b2c1fbca76b57b352b1d705a1ec1cc"]
        );
        let port = catalog.port("snap64-recomp").unwrap();
        assert_eq!(port.adapter, AdapterKind::N64RecompPortable);
        assert!(port.portable_marker);
        assert_eq!(port.user_data_environment.as_deref(), Some("SNAP_DATA_DIR"));
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("pokemonsnap.z64")
        );
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "e3ab514df95d4a8133d2504ddc2ce43c12e376f5be74f076b3f90c09f8baf6b7".into(),
            ),
            upstream_ref: Some("v1.0.5".into()),
            contract_id: Some("snap64-recomp-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "pokemon-snap".into(),
                    variant_id: "usa-rev0".into(),
                    representation_id: "canonical-rom".into(),
                },
            },
            check_version: Some("snap64-windows-qualification-v1".into()),
        };
        let qualification = catalog
            .source_catalog()
            .unwrap()
            .assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            qualification.known_failure,
            crate::QualificationEvidenceState::Failed
        );
        for path in [
            "snapsettings.json",
            "saves",
            "photos",
            "mods",
            "mod_config",
            "texture_packs",
            "stickers",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Snap64 persistence contract is missing {path}"
            );
        }
        // v1.1.x writes Steam library art into Steam's own folder unless this
        // switch is set; the remaining writers stay in the SNAP_DATA_DIR user
        // folder, so no install-tree path is exempted from verification.
        assert_eq!(
            port.launch_environment
                .get("SNAP_NO_STEAM_ART")
                .map(String::as_str),
            Some("1")
        );
        assert!(port.runtime_mutable_paths.is_empty());
        let contract = catalog
            .source_catalog()
            .unwrap()
            .contracts
            .iter()
            .find(|contract| contract.id == "snap64-recomp-game-source")
            .unwrap();
        // The qualified v1.0.5 package stays first; later reviewed packages
        // are appended after it in review order.
        let bindings = contract
            .applicability
            .iter()
            .map(|binding| {
                (
                    binding.upstream_ref.as_str(),
                    binding.artifact_sha256.as_deref(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            bindings,
            [
                (
                    "v1.0.5",
                    Some("e3ab514df95d4a8133d2504ddc2ce43c12e376f5be74f076b3f90c09f8baf6b7")
                ),
                (
                    "v1.1.7",
                    Some("fcf7950f200c3006557aa4c5c54a117552ea194674da5f4d710e704e2ce60c95")
                ),
                (
                    "v1.1.7",
                    Some("d2ab64531be1b680c4bc995b7056c2e53914772ab0de2630ccf95513c6e5233d")
                ),
                (
                    "v1.1.7",
                    Some("ad8c54692afbdc8b09d5860afcd34fddf523b11a35f064af9192a1c0c8ed9f50")
                ),
            ]
        );
    }

    #[test]
    fn yu_gi_oh_v061_has_exact_bounded_windows_qualification() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog
            .port("yu-gi-oh-forbidden-memories-recompiled")
            .unwrap();
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "4eed315000952dee7a751a05de4413a88777cf49609d29ab77ee3765a44d0f53".into(),
            ),
            upstream_ref: Some("v0.6.1".into()),
            contract_id: Some("yu-gi-oh-forbidden-memories-recompiled-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "yu-gi-oh-forbidden-memories-psx".into(),
                    variant_id: "legacy-accepted".into(),
                    representation_id: "normalized-track-set".into(),
                },
            },
            check_version: Some("ygofm-windows-qualification-v1".into()),
        };
        let qualification = catalog
            .source_catalog()
            .unwrap()
            .assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            qualification.known_failure,
            crate::QualificationEvidenceState::Missing
        );
        let automated = catalog
            .source_catalog()
            .unwrap()
            .qualification
            .iter()
            .filter(|record| {
                record.scope == scope
                    && record.kind == crate::SourceEvidenceKind::AutomatedLifecycle
            })
            .collect::<Vec<_>>();
        assert_eq!(automated.len(), 2);
        assert_eq!(
            automated[0].portcove_commit.as_deref(),
            Some("327626b154a45f2af52de77ab06fae54c4794ef2")
        );
        assert_eq!(
            automated[1].portcove_commit.as_deref(),
            Some("6bf60b6e0f24a1eef7a7efcfdb181a6cc2692cef")
        );
        assert!(automated[0].evidence_ids.iter().any(|evidence_id| {
            evidence_id == "yu-gi-oh-forbidden-memories-recompiled-windows-2026-09-15"
        }));
        assert!(automated[1].evidence_ids.iter().any(|evidence_id| {
            evidence_id == "yu-gi-oh-forbidden-memories-recompiled-windows-cross-version-2026-09-15"
        }));
        assert!(automated[1].method.contains("v0.5.7-to-v0.6.1 update"));
        assert!(
            automated[1]
                .method
                .contains("retained-version reactivation")
        );
    }

    #[test]
    fn persona_v011_has_exact_bounded_windows_qualification() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog.port("revelations-persona-recompiled").unwrap();
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "f4336030ba9c0e032061ad6892aa5ce9ff01c4cedcbaf3a5355428e6d728158a".into(),
            ),
            upstream_ref: Some("v0.1.1".into()),
            contract_id: Some("revelations-persona-recompiled-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "revelations-persona-psx".into(),
                    variant_id: "legacy-accepted".into(),
                    representation_id: "normalized-track-set".into(),
                },
            },
            check_version: Some("persona-windows-qualification-v1".into()),
        };
        let qualification = catalog
            .source_catalog()
            .unwrap()
            .assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            qualification.known_failure,
            crate::QualificationEvidenceState::Missing
        );
        let records = catalog
            .source_catalog()
            .unwrap()
            .qualification
            .iter()
            .filter(|record| record.scope.port_id == "revelations-persona-recompiled")
            .collect::<Vec<_>>();
        assert_eq!(records.len(), 3);
        assert_eq!(
            records
                .iter()
                .filter(|record| record.kind == crate::SourceEvidenceKind::AutomatedLifecycle)
                .count(),
            2
        );
        assert!(records.iter().any(|record| {
            record.evidence_ids.iter().any(|evidence_id| {
                evidence_id == "revelations-persona-recompiled-windows-reinstall-2026-09-15"
            }) && record.method.contains("managed removal")
                && record
                    .method
                    .contains("clean reinstall with a new identity")
                && record.method.contains("generated runtime-copy restoration")
        }));
        let mismatched_artifact_scope = crate::SourceEvidenceScope {
            artifact_sha256: Some(
                "0000000000000000000000000000000000000000000000000000000000000000".into(),
            ),
            ..scope
        };
        let mismatched_artifact = catalog
            .source_catalog()
            .unwrap()
            .assess_qualification(&mismatched_artifact_scope);
        assert_eq!(
            mismatched_artifact.structural_check,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            mismatched_artifact.automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
    }

    #[test]
    fn dr_mario_v100_has_exact_bounded_windows_qualification() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog.port("dr-mario-64-recomp").unwrap();
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
        assert_eq!(
            port.project_url,
            "https://github.com/theboy181/drmario64_recomp_plus"
        );
        assert_eq!(port.release.repository, "theboy181/drmario64_recomp_plus");
        assert_eq!(
            port.runtime_subdirectory.as_deref(),
            Some("Dr. Mario 64 Recompiled x64-Release")
        );
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("drmario64.us.z64")
        );
        assert_eq!(
            port.runtime_source_materialization,
            Some(crate::RuntimeSourceMaterialization::N64BigEndian)
        );
        assert_eq!(
            port.runtime_source_hashes.get("drmario64.us.z64"),
            Some(&"bb2c0dec0a8287ad256929563d0509801c2f239df883c1cf52cab05b23bd77b6".into())
        );
        assert!(
            port.persistent_paths
                .iter()
                .any(|path| { path == "Dr. Mario 64 Recompiled x64-Release/mod_config" })
        );
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());

        let source_catalog = catalog.source_catalog().unwrap();
        let profile = source_catalog
            .identities
            .iter()
            .find(|profile| profile.id == "dr-mario-64")
            .expect("Dr. Mario profile should exist");
        let exact_variant = profile
            .variants
            .iter()
            .find(|variant| variant.id == "usa-rev0")
            .expect("exact US source should exist");
        assert_eq!(exact_variant.representations[0].id, "canonical-rom");
        let contract = source_catalog
            .contracts
            .iter()
            .find(|contract| {
                contract.port_id == "dr-mario-64-recomp"
                    && contract.role == crate::PortSourceRole::Game
            })
            .expect("Dr. Mario contract should exist");
        assert_eq!(
            contract.admission_mode,
            crate::CatalogAdmissionMode::Enforced
        );
        assert_eq!(contract.supported_variant_ids, vec!["usa-rev0"]);

        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "ba749f48725e23636845c9a79a89e17859172ac80fa7b98bf4523d12c1f0d2cf".into(),
            ),
            upstream_ref: Some("1.0.0".into()),
            contract_id: Some("dr-mario-64-recomp-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "dr-mario-64".into(),
                    variant_id: "usa-rev0".into(),
                    representation_id: "canonical-rom".into(),
                },
            },
            check_version: Some("dr-mario-windows-qualification-v1".into()),
        };
        let qualification = source_catalog.assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            qualification.known_failure,
            crate::QualificationEvidenceState::Failed
        );

        let mismatched_artifact_scope = crate::SourceEvidenceScope {
            artifact_sha256: Some(
                "0000000000000000000000000000000000000000000000000000000000000000".into(),
            ),
            ..scope
        };
        let mismatched_artifact = source_catalog.assess_qualification(&mismatched_artifact_scope);
        assert_eq!(
            mismatched_artifact.structural_check,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            mismatched_artifact.automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            mismatched_artifact.known_failure,
            crate::QualificationEvidenceState::Missing
        );
    }

    #[test]
    fn duke_nukem_zero_hour_has_dynamic_gitlab_and_exact_windows_qualification() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog
            .port("duke-nukem-zero-hour-recompiled")
            .expect("Duke Nukem: Zero Hour should exist");
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
        assert_eq!(port.release.provider, crate::ReleaseSource::Gitlab);
        assert_eq!(port.release.repository, "sonicdcer/DNZHRecomp");
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Stable]);
        assert_eq!(
            port.release.asset_hints.get(&Platform::WindowsX86_64),
            Some(&vec!["windows-relwithdebinfo".into()])
        );
        assert!(port.portable_marker);
        assert_eq!(port.runtime_source_filename.as_deref(), Some("dnzh.us.z64"));
        assert_eq!(
            port.runtime_source_materialization,
            Some(crate::RuntimeSourceMaterialization::N64BigEndian)
        );
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());

        let profile = catalog.source_profile("duke-nukem-zero-hour").unwrap();
        assert_eq!(
            profile.accepted_sha1,
            vec!["de4db292cc6cf5dd1dd1d3c9700cf8e5c3078410"]
        );
        assert_eq!(
            profile.accepted_sha256,
            vec!["5ba016567c53b0d111eb175347c6eee603c31783cd2bb3fea97f31b5ff74190f"]
        );

        let source_catalog = catalog.source_catalog().unwrap();
        let contract = source_catalog
            .contracts
            .iter()
            .find(|contract| {
                contract.port_id == "duke-nukem-zero-hour-recompiled"
                    && contract.role == crate::PortSourceRole::Game
            })
            .expect("Duke Nukem source contract should exist");
        assert_eq!(contract.supported_variant_ids, vec!["usa"]);
        assert!(contract.evidence_ids.iter().any(|evidence_id| {
            evidence_id == "duke-nukem-zero-hour-windows-lifecycle-2026-09-16"
        }));

        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "ece88320327ffc58ec73e084c23aca274a016e45dd3558a684d59c37f88bdbc3".into(),
            ),
            upstream_ref: Some("0.0.3".into()),
            contract_id: Some("duke-nukem-zero-hour-recompiled-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "duke-nukem-zero-hour".into(),
                    variant_id: "usa".into(),
                    representation_id: "canonical-rom".into(),
                },
            },
            check_version: Some("dnzh-windows-qualification-v1".into()),
        };
        let qualification = source_catalog.assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            qualification.known_failure,
            crate::QualificationEvidenceState::Missing
        );

        let mismatched_artifact_scope = crate::SourceEvidenceScope {
            artifact_sha256: Some(
                "0000000000000000000000000000000000000000000000000000000000000000".into(),
            ),
            ..scope
        };
        let mismatched_artifact = source_catalog.assess_qualification(&mismatched_artifact_scope);
        assert_eq!(
            mismatched_artifact.structural_check,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            mismatched_artifact.automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
    }

    #[test]
    fn ape_escape_has_exact_source_runtime_ownership_and_windows_qualification() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog
            .port("ape-escape-recompiled")
            .expect("Ape Escape Recompiled should exist");
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
        assert_eq!(port.adapter, AdapterKind::StagedSourcePortable);
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Stable]);
        assert_eq!(port.platforms, vec![Platform::WindowsX86_64]);
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert_eq!(port.runtime_source_filename.as_deref(), Some("disc"));
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::PsxBinCue)
        );
        assert!(port.persistent_paths.iter().any(|path| path == "saves"));
        assert!(!port.persistent_paths.iter().any(|path| path == "disc"));
        // v0.5.7 stages its built-in mods in mods/bundled, which stays with
        // each package; only the framework's player mod paths are carried.
        // Installations created with whole-`mods` keep their definitions.
        for path in [
            "settings.toml.bad",
            "config.ini",
            "mods/installed",
            "mods/packages",
            "mods/.staging",
            "mods/state.toml",
            "mods/state.toml.tmp",
            "mods/texture-packs",
        ] {
            assert!(port.persistent_paths.iter().any(|entry| entry == path));
        }
        assert!(
            !port
                .persistent_paths
                .iter()
                .any(|path| path == "mods" || path.starts_with("mods/bundled"))
        );
        for path in [
            "cache",
            "mods/cache",
            "disc",
            "overlay_captures.json",
            "overlay_captures.json.d",
            "psx_freeze_heartbeat.json",
            "psx_last_run_report.json",
        ] {
            assert!(port.runtime_mutable_paths.iter().any(|entry| entry == path));
        }
        assert_eq!(port.runtime_mutable_file_patterns.len(), 1);
        assert!(
            port.runtime_mutable_file_patterns[0]
                .matches("psx_freeze_dump_psx-runtime_1789544052_1.json")
        );
        assert!(!port.runtime_mutable_file_patterns[0].matches("other.json"));

        let profile = catalog.source_profile("ape-escape-psx").unwrap();
        assert_eq!(
            profile.accepted_sha1,
            vec!["466cce4bcd6992f57227abd270323bcdad2fb7fc"]
        );
        assert_eq!(
            profile.accepted_sha256,
            vec!["1ae17e78ebb8c782c7c1785b0a0bd7b0ee28235b8a0c83c8df887129899a852a"]
        );
        assert_eq!(profile.accepted_extensions, vec!["chd"]);
        assert_eq!(
            port.runtime_source_hashes
                .get("disc.cue")
                .map(String::as_str),
            Some("a5023a08a8330c83ada9bcfb75303359f353dd37e04db8ef7a0f23703ec56d41")
        );
        assert_eq!(
            port.runtime_source_hashes
                .get("disc1.bin")
                .map(String::as_str),
            Some("1ae17e78ebb8c782c7c1785b0a0bd7b0ee28235b8a0c83c8df887129899a852a")
        );

        let source_catalog = catalog.source_catalog().unwrap();
        let contract = source_catalog
            .contracts
            .iter()
            .find(|contract| {
                contract.port_id == port.id && contract.role == crate::PortSourceRole::Game
            })
            .expect("Ape Escape source contract should exist");
        assert_eq!(contract.supported_variant_ids, vec!["usa-rev0"]);
        assert!(contract.evidence_ids.iter().any(|evidence_id| {
            evidence_id == "ape-escape-recompiled-windows-lifecycle-2026-09-16"
        }));
        // The qualified v0.3.0 package stays first; the v0.5.7 package is
        // appended after a static comparison under the split mod paths.
        assert_eq!(
            contract
                .applicability
                .iter()
                .map(|binding| (
                    binding.upstream_ref.as_str(),
                    binding.artifact_sha256.as_deref().unwrap()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "v0.3.0",
                    "91e2cde5f16408ff51b4b822ebba8b811c4e591263170cb49f33a486606c58e9"
                ),
                (
                    "v0.5.7",
                    "d8b14cdc5c654556cf7235359f8450092d2c0946e93fd827c5d5c684a2f7621f"
                ),
            ]
        );

        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "91e2cde5f16408ff51b4b822ebba8b811c4e591263170cb49f33a486606c58e9".into(),
            ),
            upstream_ref: Some("v0.3.0".into()),
            contract_id: Some("ape-escape-recompiled-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "ape-escape-psx".into(),
                    variant_id: "usa-rev0".into(),
                    representation_id: "normalized-track-set".into(),
                },
            },
            check_version: Some("ape-escape-windows-qualification-v1".into()),
        };
        let qualification = source_catalog.assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );

        let mismatched_artifact =
            source_catalog.assess_qualification(&crate::SourceEvidenceScope {
                artifact_sha256: Some(
                    "0000000000000000000000000000000000000000000000000000000000000000".into(),
                ),
                ..scope
            });
        assert_eq!(
            mismatched_artifact.structural_check,
            crate::QualificationEvidenceState::Missing
        );
        assert_eq!(
            mismatched_artifact.automated_lifecycle,
            crate::QualificationEvidenceState::Missing
        );
    }

    #[test]
    fn mega_man_x5_has_exact_source_runtime_ownership_and_windows_qualification() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog
            .port("mega-man-x5-recompiled")
            .expect("Mega Man X5 Recompiled should exist");
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
        assert_eq!(port.adapter, AdapterKind::StagedSourcePortable);
        assert_eq!(port.channels, vec![crate::ReleaseChannel::Beta]);
        assert_eq!(port.platforms, vec![Platform::WindowsX86_64]);
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert_eq!(port.runtime_source_filename.as_deref(), Some("disc"));
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::PsxBinCue)
        );
        assert!(port.persistent_paths.iter().any(|path| path == "saves"));
        assert!(!port.persistent_paths.iter().any(|path| path == "disc"));
        for path in [
            "cache",
            "disc",
            "overlay_captures.json",
            "overlay_captures.json.d",
            "psx_freeze_heartbeat.json",
            "psx_last_run_report.json",
        ] {
            assert!(port.runtime_mutable_paths.iter().any(|entry| entry == path));
        }
        assert_eq!(port.runtime_mutable_file_patterns.len(), 1);
        assert!(
            port.runtime_mutable_file_patterns[0]
                .matches("psx_freeze_dump_psx-runtime_1789544052_1.json")
        );
        assert!(!port.runtime_mutable_file_patterns[0].matches("other.json"));

        let profile = catalog.source_profile("mega-man-x5-psx").unwrap();
        assert_eq!(
            profile.accepted_sha1,
            vec!["10709231f857636b5ccd3cd9acebc91458dcb5fd"]
        );
        assert_eq!(
            profile.accepted_sha256,
            vec!["be731bc4b9d3211b9267a34b8a68c769199a15479b14004ff25b67cdfebe8af4"]
        );
        assert_eq!(profile.accepted_extensions, vec!["chd"]);
        assert_eq!(
            port.runtime_source_hashes
                .get("disc.cue")
                .map(String::as_str),
            Some("a5023a08a8330c83ada9bcfb75303359f353dd37e04db8ef7a0f23703ec56d41")
        );
        assert_eq!(
            port.runtime_source_hashes
                .get("disc1.bin")
                .map(String::as_str),
            Some("be731bc4b9d3211b9267a34b8a68c769199a15479b14004ff25b67cdfebe8af4")
        );

        let source_catalog = catalog.source_catalog().unwrap();
        let contract = source_catalog
            .contracts
            .iter()
            .find(|contract| {
                contract.port_id == port.id && contract.role == crate::PortSourceRole::Game
            })
            .expect("Mega Man X5 source contract should exist");
        assert_eq!(contract.supported_variant_ids, vec!["usa-rev0"]);
        assert_eq!(
            contract.evidence_ids,
            vec![
                "mega-man-x5-recompiled-0-1-0-alpha-source-contract",
                "mega-man-x5-recompiled-windows-2026-09-16",
                "mega-man-x5-recompiled-windows-lifecycle-2026-09-16",
            ]
        );

        let scope = crate::SourceEvidenceScope {
            port_id: port.id.clone(),
            platform: Platform::WindowsX86_64,
            artifact_sha256: Some(
                "3e5dfea86184cb2ff05372e012cef8d94e89119105f7a0268a14f9e24b47e590".into(),
            ),
            upstream_ref: Some("v0.1.0-alpha".into()),
            contract_id: Some("mega-man-x5-recompiled-game-source".into()),
            variant: crate::SourceVariantScope::Exact {
                identity: crate::SourceIdentity {
                    game_id: "mega-man-x5-psx".into(),
                    variant_id: "usa-rev0".into(),
                    representation_id: "normalized-track-set".into(),
                },
            },
            check_version: Some("mega-man-x5-windows-qualification-v1".into()),
        };
        let qualification = source_catalog.assess_qualification(&scope);
        assert_eq!(
            qualification.structural_check,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.automated_lifecycle,
            crate::QualificationEvidenceState::Passed
        );
        assert_eq!(
            qualification.hands_on,
            crate::QualificationEvidenceState::Missing
        );
    }

    #[test]
    fn psx_bin_cue_runtime_identity_requires_the_cue_and_first_track() {
        let mut catalog = Catalog::embedded().expect("catalog should load");
        let port = Arc::make_mut(&mut catalog.document)
            .make_mut()
            .ports
            .iter_mut()
            .find(|port| port.id == "ape-escape-recompiled")
            .unwrap();
        port.runtime_source_hashes.remove("disc1.bin");

        let error = catalog.validate().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("invalid PSX BIN/CUE runtime identity")
        );
    }

    #[test]
    fn cvlod_recomp_uses_an_exact_isolated_portable_source_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog
            .source_profile("castlevania-legacy-of-darkness")
            .unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64", "n64", "v64"]);
        assert_eq!(
            profile.accepted_sha1,
            vec!["879ead98f197fd05edda867655da5b1ce25aa5b8"]
        );
        assert!(profile.accepted_sha256.is_empty());

        let port = catalog.port("cvlod-recomp").unwrap();
        assert_eq!(port.adapter, AdapterKind::N64RecompPortable);
        assert!(port.portable_marker);
        assert_eq!(port.runtime_source_filename.as_deref(), Some("rom.z64"));
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::N64BigEndian)
        );
        assert_eq!(
            port.platforms,
            [
                Platform::WindowsX86_64,
                Platform::LinuxX86_64,
                Platform::MacosAarch64,
            ]
        );
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert_eq!(
            port.persistent_paths,
            [
                "rom.z64",
                "saves",
                "mods",
                "mods.json",
                "mod_config",
                "graphics.json",
                "audio.json",
                "controls.json",
                "rom_path.txt",
                "cheats.cfg",
            ]
        );
        assert_eq!(
            port.runtime_mutable_paths,
            ["castlevania2.n64.us.z64", "LodRecomp.log"]
        );

        let contract = catalog
            .source_catalog()
            .unwrap()
            .contracts
            .iter()
            .find(|contract| contract.id == "cvlod-recomp-game-source")
            .unwrap();
        assert_eq!(contract.supported_variant_ids, ["north-america"]);
        // The reviewed v0.2.26 packages stay first; the v0.2.29 Windows,
        // Linux and macOS packages are appended after a static comparison.
        assert_eq!(
            contract
                .applicability
                .iter()
                .map(|binding| (
                    binding.upstream_ref.as_str(),
                    binding.artifact_sha256.as_deref().unwrap()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "v0.2.26",
                    "be60fefdbc4a98d1cf2ab6932e69825f39268e5ad1daab950ea7b8a19e53b40a"
                ),
                (
                    "v0.2.26",
                    "c88af33bb3d4d676ca6cd5b3676b9fe99d1a3c39904592e30ddfc06a383cea2f"
                ),
                (
                    "v0.2.26",
                    "0086f1aae522d1934af20cba6d9037e27ed96cf81de93a4be352fcc11cdf1408"
                ),
                (
                    "v0.2.29",
                    "68a2ae45bff297583a2e12d0beb41bf1212c98ff57105d6b4d1a31954d142b23"
                ),
                (
                    "v0.2.29",
                    "0d9e54387efa82fa74ceaa588314596ac7ba77681e30b905dd89feb5f8943aad"
                ),
                (
                    "v0.2.29",
                    "fdedea70286fff585ec671600ec3e863b8297b27281df44a1ff4b07c8798e1f8"
                ),
            ]
        );
    }

    #[test]
    fn golden_balloon_is_an_independent_rev1_portable_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog
            .source_profile("diddy-kong-racing-golden-balloon")
            .unwrap();
        assert_eq!(profile.accepted_extensions, vec!["z64", "n64", "v64"]);
        assert_eq!(
            profile.accepted_sha1,
            vec!["6d96743d46f8c0cd0edb0ec5600b003c89b93755"]
        );
        assert_eq!(
            profile.accepted_sha256,
            [
                "7de1a8fb2a9558cfc3d9ad4497df698c1e89cf7095ac1531557df2af40ba8bcf",
                "584d59412b3a8c675f5569516a0406128028929e31544490a4dbc3ab16a038b9",
            ]
        );

        let port = catalog.port("diddy-kong-racing-golden-balloon").unwrap();
        assert_eq!(port.adapter, AdapterKind::N64RecompPortable);
        assert!(port.portable_marker);
        assert_eq!(port.runtime_source_filename.as_deref(), Some("dkr-v80.z64"));
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::N64BigEndian)
        );
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert_eq!(
            port.launch_environment.get("MDKR_APP_PREFS_DIR"),
            Some(&".".into())
        );
        // Golden's --rom route bypasses the interactive shell and its settings
        // overlay. The shell remembers a player-reviewed ROM choice instead.
        assert_eq!(port.launch_arguments, ["--ui"]);
        assert_eq!(port.runtime_subdirectory.as_deref(), Some("GoldenBalloon"));
        for path in [
            "GoldenBalloon/dkr-v80.z64",
            "GoldenBalloon/save",
            "GoldenBalloon/mods",
            "GoldenBalloon/characters",
            "GoldenBalloon/mdkr64.ini",
            "GoldenBalloon/mdkr64_app.ini",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Golden Balloon persistence contract is missing {path}"
            );
        }
        assert_eq!(
            port.runtime_mutable_paths,
            [
                "mdkr64.log",
                "mdkr64.prev.log",
                "mdkr64-online-failure.txt",
                "mdkr64.ini.lock",
                "mdkr64_app.ini.lock",
            ]
        );
        assert_eq!(
            port.runtime_mutable_paths
                .iter()
                .map(|relative| format!(
                    "{}/{relative}",
                    port.runtime_subdirectory.as_deref().unwrap()
                ))
                .collect::<Vec<_>>(),
            [
                "GoldenBalloon/mdkr64.log",
                "GoldenBalloon/mdkr64.prev.log",
                "GoldenBalloon/mdkr64-online-failure.txt",
                "GoldenBalloon/mdkr64.ini.lock",
                "GoldenBalloon/mdkr64_app.ini.lock",
            ]
        );

        let contract = catalog
            .source_catalog()
            .unwrap()
            .contracts
            .iter()
            .find(|contract| contract.id == "diddy-kong-racing-golden-balloon-game-source")
            .unwrap();
        assert_eq!(contract.supported_variant_ids, ["usa-rev1", "europe-rev1"]);
        // The reviewed v1.7.0 package stays first; the v1.8.0 Windows package
        // is appended after a static comparison.
        assert_eq!(
            contract
                .applicability
                .iter()
                .map(|binding| (
                    binding.upstream_ref.as_str(),
                    binding.artifact_sha256.as_deref().unwrap()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "v1.7.0",
                    "23369d7b0b4c2a7794917c8d6205125d32cca53227695f42f0f091517732bba1"
                ),
                (
                    "v1.8.0",
                    "98ab31dd7108e478cc1469b3cbcce05e321b97b16a06035c2ea99c2122f2b0e1"
                ),
            ]
        );
    }

    #[test]
    fn star_fox_enhanced_passes_one_exact_source_and_owns_generated_outputs() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog
            .source_profile("star-fox-enhanced-usa-v1-0")
            .unwrap();
        assert_eq!(profile.accepted_extensions, ["sfc", "smc"]);
        assert_eq!(
            profile.accepted_sha1,
            ["1f5355534ccfaf26ae6c8f055f3e4768f9d72a7e"]
        );
        assert_eq!(
            profile.accepted_sha256,
            ["3857b5294ea8f7468849437bb2d8271564e8a0ff30774622e9c872bcbd53a84d"]
        );

        let port = catalog.port("star-fox-enhanced").unwrap();
        assert_eq!(port.adapter, AdapterKind::StagedSourcePortable);
        assert_eq!(port.support_tier, crate::SupportTier::Beta);
        assert_eq!(port.channels, [ReleaseChannel::Beta]);
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert_eq!(
            port.release
                .asset_hints
                .get(&Platform::WindowsX86_64)
                .unwrap(),
            &["StarFoxEnhanced-", "windows-x64.zip"]
        );
        assert!(port.runtime_source_filename.is_none());
        assert!(port.runtime_source_materialization.is_none());
        assert_eq!(
            port.source_environment.as_deref(),
            Some("STARFOX_RETAIL_ROM")
        );
        assert_eq!(
            port.persistent_paths,
            [
                "Starfox-Assets.BIN",
                "starfox-ex.srm",
                "pregame.cfg",
                "input-bindings.cfg",
                "hud-layout.cfg",
                "states",
                "Starfox-MSU1.PAK",
            ]
        );
        assert_eq!(port.runtime_mutable_paths, ["Starfox-Assets.BIN.tmp"]);

        let contract = catalog
            .source_catalog()
            .unwrap()
            .contracts
            .iter()
            .find(|contract| contract.id == "star-fox-enhanced-game-source")
            .unwrap();
        assert_eq!(contract.supported_variant_ids, ["usa-v1-0"]);
        assert!(
            contract
                .applicability
                .iter()
                .all(|binding| binding.upstream_ref == "v0.0.6.7")
        );
        assert_eq!(
            contract
                .applicability
                .iter()
                .map(|binding| binding.artifact_sha256.as_deref().unwrap())
                .collect::<Vec<_>>(),
            ["e1b8569fe5712b4e2cb99effa50b8527d86311ede55f3570ae1537d414f29abe"]
        );
    }

    #[test]
    fn first_tge_cutoff_wave_uses_reviewed_source_materialization_contracts() {
        let catalog = managed_route_fixture_catalog();
        let contracts = [
            (
                "sssv-recompiled",
                "space-station-silicon-valley",
                None,
                true,
            ),
            (
                "animal-crossing-pc-port",
                "animal-crossing-gamecube",
                Some(RuntimeSourceMaterialization::GamecubeIso),
                true,
            ),
            (
                "project-picori",
                "minish-cap-gba",
                Some(RuntimeSourceMaterialization::Copy),
                true,
            ),
            ("battleship", "super-smash-bros-64", None, true),
        ];

        for (port_id, profile_id, materialization, stages_source) in contracts {
            let port = catalog.port(port_id).expect("cutoff port should exist");
            assert_eq!(port.source_profile.as_deref(), Some(profile_id));
            assert_eq!(port.runtime_source_materialization, materialization);
            assert_eq!(port.runtime_source_filename.is_some(), stages_source);
            assert!(port.platforms.contains(&Platform::WindowsX86_64));
        }

        assert_eq!(
            catalog
                .source_profile("animal-crossing-gamecube")
                .unwrap()
                .kind,
            SourceKind::GamecubeDisc
        );
    }

    /// Nookery v1.0.0 has no automatic `rom/GAFE01.iso` lookup. Its reviewed
    /// `--disc` option opens the staged disc and skips the prelaunch menu, and
    /// `--user-dir .` keeps every profile write in the installation. The
    /// playtest data paths stay first, so updated copies keep them.
    #[test]
    fn nookery_opens_the_staged_disc_and_keeps_playtest_data() {
        let catalog = Catalog::embedded().unwrap();
        let port = catalog.port("animal-crossing-pc-port").unwrap();
        assert_eq!(port.adapter, AdapterKind::StagedSourcePortable);
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.release.repository, "flyngmt/Nookery");
        assert_eq!(
            port.release.asset_hints[&Platform::WindowsX86_64],
            ["Nookery-v", "-windows-x86_64.zip"]
        );
        assert_eq!(
            port.executable_hints[&Platform::WindowsX86_64],
            ["Nookery.exe"]
        );
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("rom/GAFE01.iso")
        );
        assert_eq!(
            port.launch_arguments,
            ["--user-dir", ".", "--disc", "rom/GAFE01.iso"]
        );
        assert_eq!(
            port.persistent_paths,
            [
                "save",
                "settings.ini",
                "keybindings.ini",
                "texture_pack",
                "config.json",
                "config.json.bad",
                "input.json",
                "nes_roms",
            ]
        );
        assert_eq!(port.runtime_mutable_paths, ["imgui.ini"]);
        assert!(port.launch_environment.is_empty());
    }

    #[test]
    fn copied_runtime_sources_require_persistent_ownership() {
        let mut catalog = Catalog::embedded().unwrap();
        let index = catalog
            .document
            .ports
            .iter()
            .position(|port| port.id == "project-picori")
            .unwrap();
        Arc::make_mut(&mut catalog.document).make_mut().ports[index]
            .persistent_paths
            .retain(|path| path != "baserom.gba");
        assert!(catalog.validate().is_err());

        // A declared parent directory owns the staged file, but a similarly
        // named sibling does not.
        Arc::make_mut(&mut catalog.document).make_mut().ports[index].runtime_source_filename =
            Some("rom/baserom.gba".into());
        Arc::make_mut(&mut catalog.document).make_mut().ports[index]
            .persistent_paths
            .push("rom-other".into());
        assert!(catalog.validate().is_err());
        Arc::make_mut(&mut catalog.document).make_mut().ports[index]
            .persistent_paths
            .push("rom".into());
        catalog.validate().unwrap();
    }

    #[test]
    fn psx_settings_disc_choice_requires_a_managed_set_with_persistent_settings() {
        let embedded = Catalog::embedded().unwrap();
        let declared = embedded
            .document
            .ports
            .iter()
            .filter(|port| port.launch_disc_choice.is_some())
            .map(|port| port.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            declared,
            [
                "alexbeav-ace-combat-3-electrosphere-recomp",
                "alexbeav-alone-in-the-dark-the-new-nightmare-recomp",
                "alexbeav-armored-core-master-of-arena-recomp",
                "alexbeav-colony-wars-recomp",
                "alexbeav-fear-effect-2-retro-helix-recomp",
                "alexbeav-fear-effect-recomp",
                "alexbeav-final-fantasy-ix-recomp",
                "alexbeav-final-fantasy-viii-recomp",
                "alexbeav-g-police-recomp",
                "alexbeav-galerians-recomp",
                "alexbeav-in-cold-blood-recomp",
                "alexbeav-koudelka-recomp",
                "alexbeav-metal-gear-solid-recomp",
                "alexbeav-parasite-eve-recomp",
                "alexbeav-valkyrie-profile-recomp",
            ]
        );
        let arena = "alexbeav-armored-core-master-of-arena-recomp";
        type Breakage = (&'static str, fn(&mut PortDefinition));
        let broken: [Breakage; 3] = [
            // Any other adapter or source materialization.
            ("dr-mario-64-recomp", |port| {
                port.launch_disc_choice = Some(LaunchDiscChoice::PsxSettingsSelected);
            }),
            (arena, |port| port.runtime_subdirectory = None),
            (arena, |port| {
                port.persistent_paths.retain(|path| path != "settings.toml");
            }),
        ];
        for (id, breakage) in broken {
            let mut catalog = Catalog::embedded().unwrap();
            let port = Arc::make_mut(&mut catalog.document)
                .make_mut()
                .ports
                .iter_mut()
                .find(|port| port.id == id)
                .unwrap();
            breakage(port);
            let error = catalog.validate().unwrap_err();
            assert!(
                error.to_string().contains("PS1 settings disc choice"),
                "{id}: {error}"
            );
        }
    }

    #[test]
    fn managed_psx_sets_admit_one_exact_track_count_per_disc() {
        let aitd = "alexbeav-alone-in-the-dark-the-new-nightmare-recomp";
        let embedded = Catalog::embedded().unwrap();
        let port = embedded.port(aitd).unwrap();
        assert_eq!(port.adapter, AdapterKind::PsxRecompManaged);
        assert_eq!(
            embedded.managed_psx_set_track_counts(port),
            Some(vec![2, 2])
        );
        assert!(embedded.requires_psx_multi_track_set(port));
        let colony_wars = embedded.port("alexbeav-colony-wars-recomp").unwrap();
        assert_eq!(
            embedded.managed_psx_set_track_counts(colony_wars),
            Some(vec![2, 2])
        );
        assert!(embedded.requires_psx_multi_track_set(colony_wars));
        let galerians = embedded.port("alexbeav-galerians-recomp").unwrap();
        assert_eq!(
            embedded.managed_psx_set_track_counts(galerians),
            Some(vec![1, 1, 1])
        );
        assert!(!embedded.requires_psx_multi_track_set(galerians));
        // A staged raw set keeps only data tracks and needs no new reader.
        let severed = embedded.port("severed-chains").unwrap();
        assert_eq!(embedded.managed_psx_set_track_counts(severed), None);

        for (profile_id, counts, valid) in [
            ("alexbeav-galerians-recomp-europe-psx", vec![2], true),
            ("alexbeav-galerians-recomp-europe-psx", vec![1, 2], false),
            ("alexbeav-galerians-recomp-europe-psx", vec![], false),
            (
                "alexbeav-alone-in-the-dark-the-new-nightmare-recomp-europe-psx",
                vec![2, 1],
                false,
            ),
        ] {
            let mut catalog = Catalog::embedded().unwrap();
            let profile = Arc::make_mut(&mut catalog.document)
                .make_mut()
                .source_profiles
                .iter_mut()
                .find(|profile| profile.id == profile_id)
                .unwrap();
            profile.disc.as_mut().unwrap().discs[0].track_counts = counts.clone();
            assert_eq!(catalog.validate().is_ok(), valid, "{profile_id} {counts:?}");
        }
    }

    #[test]
    fn single_file_runtime_hashes_bind_the_exact_destination() {
        let mut catalog = Catalog::embedded().unwrap();
        let port = Arc::make_mut(&mut catalog.document)
            .make_mut()
            .ports
            .iter_mut()
            .find(|port| port.id == "dr-mario-64-recomp")
            .unwrap();
        let digest = port
            .runtime_source_hashes
            .remove("drmario64.us.z64")
            .unwrap();
        port.runtime_source_hashes
            .insert("different.z64".into(), digest);

        let error = catalog.validate().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("invalid single-file runtime identity")
        );
    }

    #[test]
    fn g_diffuser_requires_and_stages_its_three_exact_inputs() {
        let catalog = managed_route_fixture_catalog();
        let profile = catalog.source_profile("g-diffuser-source-set").unwrap();
        assert_eq!(profile.kind, SourceKind::FileSet);
        assert_eq!(profile.members.len(), 3);
        assert_eq!(
            profile.members[0].accepted_sha1,
            ["5f658e88ffa9de23cba6986a8fd3d3a90d7b4340"]
        );
        assert_eq!(
            profile.members[1].accepted_sha1,
            ["fde9fa6f29a52be0144bda74caf8583c036c20ce"]
        );

        let port = catalog.port("g-diffuser").unwrap();
        assert_eq!(port.runtime_source_set.len(), 3);
        assert_eq!(
            port.channels,
            [ReleaseChannel::Stable, ReleaseChannel::Beta]
        );
        assert!(port.automated_tested_platforms.is_empty());
        for path in [
            "fzerox.o2r",
            "fzerox-disk.o2r",
            "n64ddipl.o2r",
            "gdx_firstboot.cfg",
            "gdx_extract_state.cfg",
            "saves",
            "ghosts",
            "mods",
        ] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "G-Diffuser persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn severed_chains_uses_the_exact_four_disc_rolling_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("legend-of-dragoon-usa").unwrap();
        assert_eq!(profile.kind, SourceKind::PsxDisc);
        let volume_ids: Vec<&str> = profile
            .disc
            .as_ref()
            .unwrap()
            .discs
            .iter()
            .map(|disc| disc.accepted_volume_ids[0].as_str())
            .collect();
        assert_eq!(
            volume_ids,
            ["SCUS94491", "SCUS94584", "SCUS94585", "SCUS94586"]
        );

        let port = catalog.port("severed-chains").unwrap();
        assert_eq!(port.channels, [ReleaseChannel::Rolling]);
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::PsxRawSet)
        );
        assert_eq!(port.runtime_source_filename.as_deref(), Some("isos"));
        assert!(port.launch_from_install_root);
        for path in ["saves", "mods", "isos", "config.dcnf", "launch.conf"] {
            assert!(
                port.persistent_paths.iter().any(|value| value == path),
                "Severed Chains persistence contract is missing {path}"
            );
        }
    }

    #[test]
    fn final_fantasy_vii_uses_an_immutable_three_disc_runtime_set() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("final-fantasy-vii-psx").unwrap();
        assert_eq!(profile.kind, SourceKind::PsxDisc);
        assert_eq!(profile.disc.as_ref().unwrap().discs.len(), 3);

        let port = catalog.port("final-fantasy-vii-recompiled").unwrap();
        assert_eq!(port.adapter, AdapterKind::PsxRecompManaged);
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::PsxRawSet)
        );
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("runtime-discs")
        );
        assert_eq!(port.launch_arguments, ["--no-launcher"]);
        assert_eq!(port.automated_tested_platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.manually_validated_platforms, [Platform::WindowsX86_64]);
        for path in ["input.ini", "keybinds.ini"] {
            assert!(port.persistent_paths.iter().any(|value| value == path));
        }
        for path in [
            "bios.cfg",
            "disc.cfg",
            "psx_freeze_heartbeat.json",
            "psx_last_run_report.json",
        ] {
            assert!(port.runtime_mutable_paths.iter().any(|value| value == path));
        }
    }

    #[test]
    fn bomberman_party_edition_declares_managed_runtime_player_data() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let port = catalog.port("bomberman-party-edition-recompiled").unwrap();
        assert_eq!(port.adapter, AdapterKind::PsxRecompManaged);
        for path in ["saves", "input.ini", "keybinds.ini"] {
            assert!(port.persistent_paths.iter().any(|value| value == path));
        }
        for path in [
            "bios.cfg",
            "disc.cfg",
            "psx_freeze_heartbeat.json",
            "psx_last_run_report.json",
        ] {
            assert!(port.runtime_mutable_paths.iter().any(|value| value == path));
        }
    }

    #[test]
    fn openpete_uses_its_direct_checksum_and_idempotent_ingest_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("spyro-dragon-openpete").unwrap();
        assert_eq!(profile.kind, SourceKind::PsxDisc);
        assert_eq!(
            profile.accepted_sha256,
            ["95f03abf97c9ff0b2a64888ed7dbbb4b59a7b4363cf188cd0a562b95cfd4809f"]
        );

        let port = catalog.port("openpete").unwrap();
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert_eq!(port.release.provider, crate::ReleaseSource::DirectManifest);
        let release = &port.release.direct[&Platform::WindowsX86_64];
        assert_eq!(release.size, 122_163_057);
        assert_eq!(
            release.sha256,
            "7ba215834c6a1e23d0642b6c749c6335853a18cc566805c0a39bcf2cd5ab1359"
        );
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::PsxBinCue)
        );
        assert_eq!(port.launch_arguments, ["--ingest", "import/disc.cue"]);
        for path in ["openpete.toml", "cards", "states", "library"] {
            assert!(port.persistent_paths.iter().any(|value| value == path));
        }
    }

    #[test]
    fn opengoal_games_share_the_verified_setup_adapter_but_remain_separate_ports() {
        let catalog = Catalog::embedded().expect("catalog should load");
        for (port_id, profile_id, game, tier) in [
            (
                "opengoal-jak1",
                "opengoal-jak1-disc",
                "jak1",
                crate::SupportTier::Stable,
            ),
            (
                "opengoal-jak2",
                "opengoal-jak2-disc",
                "jak2",
                crate::SupportTier::Beta,
            ),
            (
                "opengoal-jak3",
                "opengoal-jak3-disc",
                "jak3",
                crate::SupportTier::Beta,
            ),
        ] {
            let profile = catalog.source_profile(profile_id).unwrap();
            assert_eq!(profile.kind, SourceKind::UpstreamValidatedDisc);
            assert_eq!(profile.accepted_extensions, ["iso", "chd"]);

            let port = catalog.port(port_id).unwrap();
            assert_eq!(port.adapter, AdapterKind::UpstreamManagedSetup);
            assert_eq!(port.support_tier, tier);
            assert_eq!(
                port.runtime_source_materialization,
                Some(RuntimeSourceMaterialization::Ps2Iso)
            );
            assert_eq!(port.setup_executable_hints.len(), 4);
            assert_eq!(port.setup_arguments[0..2], ["--game", game]);
            assert_eq!(port.launch_arguments, ["--game", game, "--portable"]);
            assert_eq!(port.runtime_mutable_paths, ["data/log", "data/imgui.ini"]);
            assert!(
                port.setup_marker
                    .as_deref()
                    .unwrap()
                    .ends_with("/iso/0COMMON.TXT")
            );
        }
    }

    #[test]
    fn open_nectar_is_a_bounded_windows_setup_with_upstream_disc_validation() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("open-nectar-pikmin-disc").unwrap();
        assert_eq!(profile.kind, SourceKind::UpstreamValidatedDisc);
        assert_eq!(
            profile.accepted_extensions,
            ["iso", "gcm", "rvz", "wia", "gcz"]
        );

        let port = catalog.port("open-nectar-pikmin").unwrap();
        assert_eq!(port.adapter, AdapterKind::UpstreamManagedSetup);
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert!(port.automated_tested_platforms.is_empty());
        assert!(port.manually_validated_platforms.is_empty());
        assert_eq!(port.runtime_subdirectory.as_deref(), Some("nectar-windows"));
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::GamecubeIso)
        );
        assert_eq!(port.runtime_source_filename.as_deref(), Some("source.iso"));
        assert_eq!(
            port.setup_executable_hints[&Platform::WindowsX86_64],
            ["nectar-launcher.exe"]
        );
        assert_eq!(port.setup_output_paths, ["nectar-windows/assets"]);
        assert_eq!(port.setup_marker.as_deref(), Some("assets/.pikmin-assets"));
        assert_eq!(port.runtime_mutable_paths, ["shader_cache"]);
        assert_eq!(port.persistent_paths, ["save", "pikmin_settings.conf"]);

        let mut document = catalog.authoritative_document();
        let port = document
            .ports
            .iter_mut()
            .find(|port| port.id == "open-nectar-pikmin")
            .unwrap();
        port.runtime_source_materialization = Some(RuntimeSourceMaterialization::Ps2Iso);
        assert!(Catalog::from_json(&serde_json::to_string(&document).unwrap()).is_err());
    }

    #[test]
    fn mega_man_x6_reuses_the_exact_psx_disc_materialization_contract() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("mega-man-x6-psx").unwrap();
        assert_eq!(profile.kind, SourceKind::PsxDisc);
        assert_eq!(
            profile.accepted_sha1,
            ["d4f7e08371027a87a3bf13311db5a4c56733f4ea"]
        );
        assert_eq!(
            profile.accepted_sha256,
            ["91ef53c12c3a3eb3362d51d524d3f83cd4ff8e68bf2d2ad6c5c8ea4e0310d318"]
        );

        let port = catalog.port("mega-man-x6-recompiled").unwrap();
        assert_eq!(port.adapter, AdapterKind::StagedSourcePortable);
        assert_eq!(port.platforms, [Platform::WindowsX86_64]);
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::PsxBinCue)
        );
        assert_eq!(port.runtime_source_filename.as_deref(), Some("disc"));
        assert_eq!(port.launch_arguments.last().unwrap(), "disc/disc.cue");
    }

    #[test]
    fn paper_mario_recut_keeps_its_upstream_user_directory_portable() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("paper-mario-us").unwrap();
        assert_eq!(
            profile.accepted_sha1,
            ["3837f44cda784b466c9a2d99df70d77c322b97a0"]
        );

        let port = catalog.port("paper-mario-recut").unwrap();
        assert_eq!(port.adapter, AdapterKind::N64RecompPortable);
        assert_eq!(port.channels, [ReleaseChannel::Beta]);
        assert_eq!(
            port.runtime_subdirectory.as_deref(),
            Some("Paper Mario ReCut")
        );
        assert_eq!(
            port.runtime_source_filename.as_deref(),
            Some("user/pm.n64.us.z64")
        );
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::N64BigEndian)
        );
        assert_eq!(port.persistent_paths, ["Paper Mario ReCut/user"]);
    }

    #[test]
    fn paperboat_keeps_generated_game_data_separate_from_player_state() {
        let catalog = Catalog::embedded().expect("catalog should load");
        let profile = catalog.source_profile("paperboat-paper-mario-us").unwrap();
        assert_eq!(
            profile.accepted_extensions,
            ["n64".to_owned(), "v64".to_owned(), "z64".to_owned()]
        );
        assert_eq!(
            profile.accepted_sha1,
            ["3837f44cda784b466c9a2d99df70d77c322b97a0"]
        );

        let port = catalog.port("paperboat").unwrap();
        assert_eq!(
            port.platforms,
            [Platform::WindowsX86_64, Platform::LinuxX86_64]
        );
        assert!(port.release.grant_declared_executable);
        assert_eq!(
            port.executable_hints[&Platform::LinuxX86_64],
            ["Paperboat.AppImage"]
        );
        assert_eq!(
            port.setup_executable_hints[&Platform::LinuxX86_64],
            ["Paperboat.AppImage"]
        );
        assert_eq!(
            port.runtime_source_materialization,
            Some(RuntimeSourceMaterialization::N64BigEndian)
        );
        assert_eq!(port.setup_marker.as_deref(), Some("pm64.o2r"));
        assert_eq!(port.setup_output_paths, ["pm64.o2r", "torch.hash.yml"]);
        assert!(crate::preparation::managed(port));
        assert!(!port.persistent_paths.contains(&"pm64.o2r".into()));
        assert!(port.persistent_paths.contains(&"saves".into()));
        crate::preparation::validate_output_contract(port).unwrap();

        let mut overlapping = port.clone();
        overlapping.setup_output_paths = vec![overlapping.persistent_paths[0].clone()];
        overlapping.setup_marker = Some(overlapping.persistent_paths[0].clone());
        assert!(crate::preparation::validate_output_contract(&overlapping).is_err());
    }
    #[test]
    fn setup_references_require_a_new_format_and_legacy_exports_keep_every_section() {
        let catalog = Catalog::embedded().unwrap();
        assert_eq!(catalog.document().schema_version, 3);
        let current = catalog
            .port("render96ex")
            .unwrap()
            .presentation
            .as_ref()
            .unwrap()
            .manual_setup
            .as_ref()
            .unwrap();
        assert_eq!(current.steps.len(), 2);
        assert_eq!(current.references.len(), 3);
        let mut old = catalog.authoritative_document();
        old.schema_version = 2;
        assert!(
            Catalog::from_document(old)
                .unwrap_err()
                .message
                .contains("references require")
        );
        let mut absent = catalog.authoritative_document();
        absent.source_catalog = None;
        assert!(Catalog::from_document(absent).is_err());
        let version = 2;
        let exported = catalog.export_document(version).unwrap();
        let parsed = Catalog::from_document(exported).unwrap();
        let guide = parsed
            .port("render96ex")
            .unwrap()
            .presentation
            .as_ref()
            .unwrap()
            .manual_setup
            .as_ref()
            .unwrap();
        assert_eq!(guide.steps, current.legacy().steps);
        assert_eq!(guide.warnings, current.warnings);
        assert!(guide.references.is_empty());
        assert!(
            !serde_json::to_value(guide)
                .unwrap()
                .as_object()
                .unwrap()
                .contains_key("references")
        );
        let mut invalid = serde_json::to_value(catalog.authoritative_document()).unwrap();
        let guide = &mut invalid["ports"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|port| port["id"] == "render96ex")
            .unwrap()["presentation"]["manual_setup"];
        guide["references"][0]["unknown"] = true.into();
        assert!(Catalog::from_json(&invalid.to_string()).is_err());
    }
}

#[cfg(test)]
#[path = "catalog_native_pin_tests.rs"]
mod native_pin_tests;
#[test]
fn dhewm3_originals_apply_only_to_the_reviewed_player_packages() {
    let catalog = Catalog::embedded().unwrap();
    let corpus: serde_json::Value = serde_json::from_str(include_str!(
        "testdata/native-engine-adoption-2026-11-02.json"
    ))
    .unwrap();
    for id in [
        "doom-3-classic-dhewm3",
        "doom-3-resurrection-of-evil-classic-dhewm3",
    ] {
        let contract = catalog
            .source_catalog()
            .unwrap()
            .contracts
            .iter()
            .find(|contract| contract.port_id == id)
            .unwrap();
        assert!(contract.release_policy.is_none());
        assert_eq!(contract.applicability.len(), 2);
        let case = corpus["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["port_id"] == id)
            .unwrap();
        let tag = case["release"]["tag_name"].as_str().unwrap();
        let mut reviewed = 0;
        for asset in case["release"]["assets"].as_array().unwrap() {
            let name = asset["name"].as_str().unwrap();
            let Some(sha256) = asset["digest"]
                .as_str()
                .and_then(|value| value.strip_prefix("sha256:"))
            else {
                continue;
            };
            let expected = matches!(
                name,
                "dhewm3-1.5.5_Linux_amd64.tar.gz" | "dhewm3-1.5.5_win32.zip"
            );
            reviewed += usize::from(expected);
            assert_eq!(contract.applies_to_release(tag, sha256), expected, "{name}");
            assert!(!contract.applies_to_release("1.5.6", sha256));
        }
        assert_eq!(reviewed, 2);
    }
}
