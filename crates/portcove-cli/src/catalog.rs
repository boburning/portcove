use clap::{Args, Subcommand};
use portcove_core::{CatalogUpdateSource, PortcoveService, Result};
use std::path::PathBuf;

use crate::{
    OutputMode, human, progress_renderer, render_read_success, render_success, require_confirmation,
};

mod comparison;
mod render;
use render::{
    catalog_result, catalog_update_plan, definition_authority_result, definition_authority_review,
    definition_refresh,
};
pub(crate) use render::{
    definition_capabilities, proposal_inspection, publication_inspection, upstream_observation,
};

pub(crate) const DEFINITION_PUBLICATION_INSPECTION_COMMAND: &str =
    "catalog.inspect-definition-publication";
pub(crate) const DEFINITION_PUBLICATION_INSPECTION_RESPONSE_SCHEMA: u32 = 100;

#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
pub(crate) struct CatalogSourceArgs {
    /// Read a signed catalog from a local file.
    #[arg(long)]
    file: Option<PathBuf>,
    /// Download a signed catalog from an explicit HTTPS URL.
    #[arg(long)]
    url: Option<String>,
}

impl CatalogSourceArgs {
    fn source(self) -> CatalogUpdateSource {
        match self.file {
            Some(path) => CatalogUpdateSource::File(path),
            None => CatalogUpdateSource::Https(self.url.expect("clap requires one source")),
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum CatalogCommand {
    /// Compare independent implementations with scoped evidence; never install or switch a port.
    Compare {
        /// Anchor project ID; only explicit game identity joins alternatives.
        port_id: String,
        /// Exact source edition ID; different editions are never assumed interchangeable.
        #[arg(long)]
        edition: Option<String>,
        /// Target operating system/architecture, independent of the source console.
        #[arg(long)]
        platform: Option<String>,
        /// Recorded evidence environment ID for device-specific performance; omission uses no
        /// device's performance. Other facts for the exact release apply on its whole platform.
        #[arg(long)]
        environment: Option<String>,
        /// Required capability ID, repeatable. Unknown is not treated as satisfied.
        #[arg(long = "require")]
        requirements: Vec<String>,
        /// Explicit hypothetical catalog source profile ID, repeatable; no files are uploaded.
        #[arg(long = "source-profile")]
        source_profiles: Vec<String>,
        /// Resolve through the existing provider/cache; does not download executable assets.
        #[arg(long)]
        refresh: bool,
        /// Unix timestamp for deterministic historical policy evaluation.
        #[arg(long)]
        evaluated_at: Option<u64>,
    },
    /// Prepare exact successor evidence from two already admitted libraries without downloading game bytes.
    PrepareSuccessorEvidence {
        /// ID of the port to compare in both libraries.
        port_id: String,
        /// Path to the library that admitted the predecessor release.
        #[arg(long)]
        predecessor_library: std::path::PathBuf,
    },
    /// List ports in the active catalog.
    List,
    /// Export the complete active catalog document.
    Export {
        /// Catalog document schema; 1 and 2 preserve references as legacy flat steps.
        #[arg(long)]
        schema_version: Option<u32>,
    },
    /// Export every descriptive listing, including projects without a managed integration.
    Listings {
        /// Listing format: 5 keeps legacy flat references; 8 supports GitLab observations; 9 adds dates; 10 adds funding links; 11 adds cover collections; 12 adds implementation descriptions.
        #[arg(long)]
        format_version: Option<u32>,
    },
    /// Show one port's channels, platform, and source requirements.
    Show {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Check an inert requirements file against installed engine template versions.
    CheckCapabilities {
        /// Inert capability-requirements JSON file to inspect without opening a library.
        file: PathBuf,
    },
    /// Emit one canonical typed definition projection without opening a library.
    CanonicalDefinitionProjection {
        /// Inert single-port catalog projection assembled from a generated row and reviewed source graph.
        file: PathBuf,
    },
    /// Validate inert catalog declarations without changing the trusted catalog.
    InspectProposal {
        /// Inert catalog proposal JSON file; inspection does not sign, trust or publish it.
        file: PathBuf,
        /// Also check the repository's authored catalog summary convention.
        #[arg(long)]
        repository_authoring: bool,
    },
    /// Verify what the appointed official location serves, read-only, as a client would.
    InspectDefinitionDelivery,
    /// Report catalog route offering per target platform for a fresh library.
    InspectTargets {
        /// Catalog port ID to inspect; repeat for several. Omitted, every listed port.
        #[arg(long = "port")]
        ports: Vec<String>,
        /// Target platform (windows-x86-64, linux-x86-64, macos-x86-64, or macos-aarch64);
        /// repeat for several. Omitted, every platform Core can represent.
        #[arg(long = "platform")]
        platforms: Vec<String>,
    },
    /// Observe a verified local archive with the managed package layout rules.
    InspectPackageLayout {
        /// Local ZIP, TAR.GZ, or Linux x86-64 TAR.XZ package archive.
        archive: PathBuf,
        /// Managed route platform (windows-x86-64, linux-x86-64, macos-x86-64, or macos-aarch64).
        #[arg(long)]
        platform: String,
        /// Expected archive size in bytes from the publisher's release metadata.
        #[arg(long)]
        size: u64,
        /// Expected 64-digit archive SHA-256 from the publisher's release metadata.
        #[arg(long)]
        sha256: String,
        /// Exclude verified shared libraries from the macOS program inventory.
        #[arg(long)]
        ignore_verified_macos_libraries: bool,
        /// Count Linux executable-mode files by content, excluding verified ELF shared libraries.
        #[arg(long)]
        classify_linux_programs_by_format: bool,
    },
    /// List the native player candidates a verified listing release archive holds.
    /// Read-only; nothing is executed and no catalog route is required.
    InspectListingArtifact {
        /// Local ZIP, TAR.GZ, or Linux x86-64 TAR.XZ release archive.
        archive: PathBuf,
        /// Archive reader rules (windows-x86-64, linux-x86-64, macos-x86-64, or macos-aarch64).
        #[arg(long)]
        platform: String,
        /// Expected archive size in bytes from the publisher's release metadata.
        #[arg(long)]
        size: u64,
        /// Expected 64-digit archive SHA-256 from the publisher's release metadata.
        #[arg(long)]
        sha256: String,
    },
    /// Classify listing release tags and asset names with Core's prerelease and
    /// filename rules. Read-only; a filename never authorizes a runtime.
    ClassifyListingNames {
        /// JSON file with `releases` ({tag, provider_prerelease}) and `assets` (names).
        input: PathBuf,
    },
    /// Derive a verified local archive's package shape and its shadow drift verdict.
    #[command(visible_alias = "inspect-package-drift")]
    InspectPackageShape {
        /// Local ZIP, TAR.GZ, Linux x86-64 TAR.XZ, or reviewed native Mac bundle TAR.XZ.
        archive: PathBuf,
        /// Embedded catalog port ID whose managed route the archive belongs to.
        #[arg(long)]
        port: String,
        /// Managed route platform (windows-x86-64, linux-x86-64, macos-x86-64, or macos-aarch64).
        #[arg(long)]
        platform: String,
        /// Expected archive size in bytes from the publisher's release metadata.
        #[arg(long)]
        size: u64,
        /// Expected 64-digit archive SHA-256 from the publisher's release metadata.
        #[arg(long)]
        sha256: String,
        /// Exact provider observation JSON for a reviewed predecessor. Inspection only.
        #[arg(long)]
        predecessor_observation: Option<String>,
    },
    /// Probe inert settings samples through Core's document editor without library writes.
    InspectSettingsQualification {
        /// Bounded JSON qualification input; this does not trust or publish a binding.
        file: PathBuf,
    },
    /// Validate a lightweight listing projection without opening a library or trusting it.
    InspectListings {
        /// Inert versioned listings JSON file to inspect.
        #[arg(long)]
        path: PathBuf,
        /// Export this validated directory for a supported strict reader.
        #[arg(long)]
        format_version: Option<u32>,
    },
    /// Inspect a fixed local managed-definition publication bundle without authority or library writes.
    InspectDefinitionPublication {
        /// Local fixed-definition publication bundle directory; inspection performs no library or authority writes.
        directory: PathBuf,
    },
    /// Interpret an inert upstream observation against the embedded catalog.
    InspectObservation {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Inert upstream observation JSON; inspected against the built-in catalog without opening a library.
        file: PathBuf,
        /// Expected numeric GitHub identity; required for GitHub observations, omitted for other providers.
        #[arg(
            long,
            required_unless_present = "provider_facts",
            conflicts_with = "provider_facts"
        )]
        repository_id: Option<u64>,
        /// Inspect another reviewed provider with its own identities; never invent a GitHub ID.
        #[arg(long)]
        provider_facts: bool,
    },
    /// Show the active catalog, publisher keys, and rollback and replay protection.
    Status,
    /// Review this release's fixed definition authority; apply requires exact consent.
    DefinitionAuthority {
        /// Apply only the exact authority or catalog plan reviewed with this command.
        #[arg(long, requires = "expected_plan")]
        apply: bool,
        /// Complete plan fingerprint returned by this command's preview; changed inputs refuse the action.
        #[arg(long, requires = "apply")]
        expected_plan: Option<String>,
        /// Confirm the reviewed trust change without prompting; exact-plan checks still apply.
        #[arg(long, requires = "apply")]
        yes: bool,
    },
    /// Show authenticated descriptive directory selection and fallback reasons.
    ListingStatus,
    /// Refresh descriptive listings and artwork under the installed fixed catalog authority.
    ListingRefresh {
        /// HTTPS base URL for signed catalog metadata; only the installed fixed authority is accepted.
        #[arg(long)]
        metadata_base_url: String,
        /// HTTPS base URL for authenticated directory content; the address grants no publisher authority.
        #[arg(long)]
        targets_base_url: String,
    },
    /// Refresh one official definition under this release's installed fixed authority.
    DefinitionRefresh {
        /// Official definition ID to refresh under the already installed fixed publisher authority.
        stable_id: String,
        /// HTTPS base URL for signed repository metadata; the URL does not grant publisher authority.
        #[arg(long)]
        metadata_base_url: String,
        /// HTTPS base URL for authenticated definition targets; their hashes and publisher scope are still checked.
        #[arg(long)]
        targets_base_url: String,
    },
    /// Trust a publisher by its 64-character Ed25519 public key.
    #[command(
        after_help = "Verify the publisher key through a trusted channel before trusting it. Trust permits catalogs signed by that key to change port definitions and release download locations; it does not verify every executable or establish gameplay quality."
    )]
    TrustKey {
        /// Raw 32-byte Ed25519 public key encoded as exactly 64 hexadecimal characters.
        public_key: String,
        /// Confirm trusting this public key without prompting; verify its publisher through a trusted channel first.
        #[arg(long)]
        yes: bool,
    },
    /// Revoke a trusted publisher key after reviewing the current state.
    RevokeKey {
        /// Publisher key ID from `catalog status`; revocation may change the active fallback catalog.
        key_id: String,
        /// Require the current trust state to match the reviewed fingerprint.
        #[arg(long)]
        expected_state: String,
    },
    /// Review a signed catalog; apply requires the fingerprint returned by the preview.
    #[command(
        after_help = "First review catalog update --file PATH or --url HTTPS_URL. Then repeat the same source with --apply --expected-plan <plan-sha256>. Changed bytes, trust state, replay sequence or validity may require a new review. Updates change catalog definitions, not installed game files."
    )]
    Update {
        #[command(flatten)]
        source: CatalogSourceArgs,
        /// Apply only the exact authority or catalog plan reviewed with this command.
        #[arg(long, requires = "expected_plan")]
        apply: bool,
        /// Complete plan fingerprint returned by this command's preview; changed inputs refuse the action.
        #[arg(long, requires = "apply")]
        expected_plan: Option<String>,
    },
    /// Return to the previously trusted catalog after reviewing state.
    Rollback {
        /// Exact State SHA-256 from `catalog status`; changed trust or selection requires another review.
        #[arg(long)]
        expected_state: String,
    },
    /// Activate the last verified cached catalog after reviewing state.
    UseCached {
        /// Exact State SHA-256 from `catalog status`; changed trust or selection requires another review.
        #[arg(long)]
        expected_state: String,
    },
    /// Disable signed-catalog updates and use the built-in fallback after reviewing state.
    UseEmbedded {
        /// Exact State SHA-256 from `catalog status`; changed trust or selection requires another review.
        #[arg(long)]
        expected_state: String,
    },
}

impl CatalogCommand {
    pub fn name(&self) -> &'static str {
        match self {
            Self::PrepareSuccessorEvidence { .. } => "catalog.prepare-successor-evidence",
            Self::Compare { .. } => "catalog.compare",
            Self::List => "catalog.list",
            Self::Export { .. } => "catalog.export",
            Self::Listings { .. } => "catalog.listings",
            Self::Show { .. } => "catalog.show",
            Self::CheckCapabilities { .. } => "catalog.check-capabilities",
            Self::InspectProposal { .. } => "catalog.inspect-proposal",
            Self::CanonicalDefinitionProjection { .. } => "catalog.canonical-definition-projection",
            Self::InspectTargets { .. } => "catalog.inspect-targets",
            Self::InspectDefinitionDelivery => "catalog.inspect-definition-delivery",
            Self::InspectPackageLayout { .. } => "catalog.inspect-package-layout",
            Self::InspectPackageShape { .. } => "catalog.inspect-package-shape",
            Self::InspectListingArtifact { .. } => "catalog.inspect-listing-artifact",
            Self::ClassifyListingNames { .. } => "catalog.classify-listing-names",
            Self::InspectSettingsQualification { .. } => "catalog.inspect-settings-qualification",
            Self::InspectListings { .. } => "catalog.inspect-listings",
            Self::InspectDefinitionPublication { .. } => DEFINITION_PUBLICATION_INSPECTION_COMMAND,
            Self::InspectObservation { .. } => "catalog.inspect-observation",
            Self::Status => "catalog.status",
            Self::DefinitionAuthority { .. } => "catalog.definition-authority",
            Self::ListingStatus => "catalog.listing-status",
            Self::ListingRefresh { .. } => "catalog.listing-refresh",
            Self::DefinitionRefresh { .. } => "catalog.definition-refresh",
            Self::TrustKey { .. } => "catalog.trust-key",
            Self::RevokeKey { .. } => "catalog.revoke-key",
            Self::Update { .. } => "catalog.update",
            Self::Rollback { .. } => "catalog.rollback",
            Self::UseCached { .. } => "catalog.use-cached",
            Self::UseEmbedded { .. } => "catalog.use-embedded",
        }
    }
}

pub(crate) async fn execute(
    command: CatalogCommand,
    service: &PortcoveService,
    mode: OutputMode,
    non_interactive: bool,
) -> Result<()> {
    let name = command.name();
    let library = service.library();
    match command {
        CatalogCommand::PrepareSuccessorEvidence {
            port_id,
            predecessor_library,
        } => {
            let prior = PortcoveService::new_read_only(
                portcove_core::Library::open_current_for_observation(&predecessor_library)?,
            )?;
            let prepared = service
                .prepare_successor_support_evidence(&prior, &port_id)
                .await?;
            render_read_success(mode, name, prepared, |prepared| {
                format!(
                    "Prepared {} to {} for offline evidence review.",
                    prepared.predecessor.tag, prepared.successor.tag,
                )
            })
        }
        CatalogCommand::Compare {
            port_id,
            edition,
            platform,
            environment,
            requirements,
            source_profiles,
            refresh,
            evaluated_at,
        } => {
            let request = portcove_core::GameComparisonRequest {
                port_id,
                edition_id: edition,
                platform: platform
                    .map(|value| serde_json::from_value(serde_json::Value::String(value)))
                    .transpose()?,
                environment_id: environment,
                required_capabilities: requirements.into_iter().collect(),
                source_profile_ids: (!source_profiles.is_empty())
                    .then(|| source_profiles.into_iter().collect()),
                refresh,
                evaluated_at,
            };
            let preferences = portcove_core::HostPreferenceStore::open_configured()?;
            let report = service.compare_game_ports(&request, &preferences).await?;
            render_read_success(mode, name, report, comparison::render)
        }
        CatalogCommand::List => {
            render_read_success(mode, name, service.catalog().ports().to_vec(), |ports| {
                human::catalog_list(ports)
            })
        }
        CatalogCommand::Export { schema_version } => render_success(
            mode,
            name,
            service.catalog().export_document(
                schema_version.unwrap_or(service.catalog().document().schema_version),
            )?,
        ),
        CatalogCommand::Listings { format_version } => render_read_success(
            mode,
            name,
            service.catalog().export_listings(format_version)?,
            |document| {
                document
                    .listings
                    .iter()
                    .map(|listing| {
                        format!(
                            "{}\t{}\t{}",
                            human::clean(&listing.id),
                            human::clean(&listing.name),
                            human::clean(&listing.project_url)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            },
        ),
        CatalogCommand::Show { port_id } => render_read_success(
            mode,
            name,
            service.catalog().port(&port_id)?.clone(),
            human::catalog_show,
        ),
        CatalogCommand::Status => {
            render_read_success(mode, name, library.catalog_status()?, human::catalog_status)
        }
        CatalogCommand::ListingStatus => render_read_success(
            mode,
            name,
            library.listing_delivery_status()?,
            listing_status,
        ),
        CatalogCommand::ListingRefresh {
            metadata_base_url,
            targets_base_url,
        } => {
            let source = portcove_core::DefinitionRepositorySource::new(
                &metadata_base_url,
                &targets_base_url,
            )?;
            let refreshed = service
                .refresh_listings(&source, progress_renderer(mode, service.catalog()))
                .await?;
            render_read_success(mode, name, refreshed, listing_status)
        }
        CatalogCommand::DefinitionRefresh {
            stable_id,
            metadata_base_url,
            targets_base_url,
        } => {
            let source = portcove_core::DefinitionRepositorySource::new(
                &metadata_base_url,
                &targets_base_url,
            )?;
            let refreshed = service
                .refresh_definition(
                    &source,
                    &stable_id,
                    progress_renderer(mode, service.catalog()),
                )
                .await?;
            render_read_success(mode, name, refreshed, definition_refresh)
        }
        CatalogCommand::DefinitionAuthority {
            apply,
            expected_plan,
            yes,
        } => {
            if apply {
                let review = library.review_definition_authority()?;
                if !review.configured {
                    return Err(portcove_core::PortcoveError::unsupported(
                        "this build has no configured definition authority",
                    ));
                }
                require_confirmation(
                    &format!(
                        "Install this release's fixed definition authority {} in library {}? Authenticated policy is still required for operations.",
                        human::clean(
                            review
                                .compiled_anchor_sha256
                                .as_deref()
                                .expect("configured anchor")
                        ),
                        human::clean(&review.library_id)
                    ),
                    yes,
                    non_interactive,
                )?;
                render_read_success(
                    mode,
                    name,
                    library.provision_definition_authority(
                        &expected_plan.expect("clap requires the reviewed plan"),
                    )?,
                    definition_authority_result,
                )
            } else {
                render_read_success(
                    mode,
                    name,
                    library.review_definition_authority()?,
                    definition_authority_review,
                )
            }
        }
        CatalogCommand::InspectObservation { .. } => {
            unreachable!("observation inspection executes before opening a library")
        }
        CatalogCommand::CheckCapabilities { .. } => {
            unreachable!("capability inspection executes before opening a library")
        }
        CatalogCommand::InspectProposal { .. } => {
            unreachable!("proposal inspection executes before opening a library")
        }
        CatalogCommand::CanonicalDefinitionProjection { .. } => {
            unreachable!("projection preparation executes before opening a library")
        }
        CatalogCommand::InspectTargets { .. } => {
            unreachable!("target inspection executes before opening a library")
        }
        CatalogCommand::InspectDefinitionDelivery => {
            unreachable!("delivery inspection executes before opening a library")
        }
        CatalogCommand::InspectPackageLayout { .. } => {
            unreachable!("package layout inspection executes before opening a library")
        }
        CatalogCommand::InspectPackageShape { .. } => {
            unreachable!("package shape inspection executes before opening a library")
        }
        CatalogCommand::InspectListingArtifact { .. } => {
            unreachable!("listing artifact inspection executes before opening a library")
        }
        CatalogCommand::ClassifyListingNames { .. } => {
            unreachable!("listing name classification executes before opening a library")
        }
        CatalogCommand::InspectSettingsQualification { .. } => {
            unreachable!("settings qualification executes before opening a library")
        }
        CatalogCommand::InspectListings { .. } => {
            unreachable!("listing inspection executes before opening a library")
        }
        CatalogCommand::InspectDefinitionPublication { .. } => {
            unreachable!("publication inspection executes before opening a library")
        }
        CatalogCommand::TrustKey { public_key, yes } => {
            let key = portcove_core::CatalogTrustKey::from_public_key(&public_key)?;
            require_confirmation(
                &format!(
                    "Trust catalog publisher {} (public key {})? It can change release download locations. Verify the publisher key through a trusted channel before trusting it.",
                    human::clean(&key.key_id),
                    human::clean(&public_key)
                ),
                yes,
                non_interactive,
            )?;
            render_read_success(
                mode,
                name,
                library.trust_catalog_key(&public_key)?,
                |status| {
                    catalog_result(
                        &format!("Publisher key trusted: {}", human::clean(&key.key_id)),
                        status,
                    )
                },
            )
        }
        CatalogCommand::RevokeKey {
            key_id,
            expected_state,
        } => render_read_success(
            mode,
            name,
            library.revoke_catalog_key(&key_id, &expected_state)?,
            |status| {
                catalog_result(
                    &format!("Publisher key revoked: {}", human::clean(&key_id)),
                    status,
                )
            },
        ),
        CatalogCommand::Rollback { expected_state } => render_read_success(
            mode,
            name,
            library.rollback_catalog(&expected_state)?,
            |status| catalog_result("Signed-catalog rollback completed", status),
        ),
        CatalogCommand::UseCached { expected_state } => render_read_success(
            mode,
            name,
            library.use_cached_catalog(&expected_state)?,
            |status| catalog_result("Cached signed catalog enabled", status),
        ),
        CatalogCommand::UseEmbedded { expected_state } => render_read_success(
            mode,
            name,
            library.use_embedded_catalog(&expected_state)?,
            |status| {
                catalog_result(
                    "Signed-catalog updates disabled; built-in fallback selected",
                    status,
                )
            },
        ),
        CatalogCommand::Update {
            source,
            apply,
            expected_plan,
        } => {
            let source = source.source();
            if apply {
                render_read_success(
                    mode,
                    name,
                    service
                        .apply_catalog_update(
                            &source,
                            &expected_plan.expect("clap requires a plan"),
                            progress_renderer(mode, service.catalog()),
                        )
                        .await?,
                    |status| catalog_result("Signed catalog update committed", status),
                )
            } else {
                render_read_success(
                    mode,
                    name,
                    service.plan_catalog_update(&source).await?,
                    catalog_update_plan,
                )
            }
        }
    }
}

fn listing_status(value: &portcove_core::ListingDeliveryStatus) -> String {
    let mut text = format!(
        "Listing revision: {:?}; selected: {}; entries: {}",
        value.revision, value.selected, value.listing_count
    );
    if let Some(manifest) = &value.listing_manifest {
        if manifest.selected {
            text.push_str("; carrier: chunked manifest");
        }
        if let Some(failure) = &manifest.last_failure {
            if failure.code == portcove_core::ListingManifestFailure::UpdateRequired {
                // Compact may still deliver while a newer format is published.
                text.push_str(if failure.compact_fallback {
                    "\nCatalog updates are still arriving. Update Portcove to keep receiving them."
                } else {
                    "\nUpdate Portcove to receive catalog updates."
                });
            } else {
                text.push_str(
                    "\nThe latest catalog update was not applied; the current listings stay.",
                );
            }
        }
    }
    text
}

#[cfg(test)]
mod listing_status_tests {
    use portcove_core::{
        ListingDeliveryStatus, ListingManifestAttempt, ListingManifestFailure,
        ListingManifestStatus,
    };

    #[test]
    fn listing_status_names_the_manifest_only_when_core_reports_it() {
        let mut status = ListingDeliveryStatus {
            revision: Some(3),
            selected: true,
            listing_count: 2,
            ..ListingDeliveryStatus::default()
        };
        assert_eq!(
            super::listing_status(&status),
            "Listing revision: Some(3); selected: true; entries: 2"
        );
        status.listing_manifest = Some(ListingManifestStatus {
            selected: false,
            last_failure: Some(ListingManifestAttempt {
                code: ListingManifestFailure::UpdateRequired,
                reason: "update Portcove to receive catalog updates: unsupported required feature"
                    .into(),
                attempted_at: "2026-11-30T00:00:00Z".into(),
                compact_fallback: true,
            }),
        });
        assert_eq!(
            super::listing_status(&status),
            "Listing revision: Some(3); selected: true; entries: 2\nCatalog updates are still arriving. Update Portcove to keep receiving them."
        );
        // A stored compact selection that is no longer published is not a
        // delivery: only Core's record of the attempt decides.
        if let Some(manifest) = &mut status.listing_manifest
            && let Some(failure) = &mut manifest.last_failure
        {
            failure.compact_fallback = false;
        }
        assert!(
            super::listing_status(&status)
                .ends_with("\nUpdate Portcove to receive catalog updates.")
        );
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(
            json["listing_manifest"]["last_failure"]["code"],
            "update_required"
        );
    }
}
