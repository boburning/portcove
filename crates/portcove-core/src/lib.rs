mod acquisition_restriction;
mod activity_diagnostics;
mod adapter;
mod application_runtime;
mod archive;
mod archive_data;
mod archive_data_transition;
mod artwork;
mod artwork_eviction;
mod artwork_image;
mod artwork_ingestion;
mod artwork_store;
#[cfg(test)]
mod artwork_tests;
mod auth;
mod authorization;
mod automatic_update_checks;
mod browsing_context;
mod bug_report;
mod cancellation;
mod carried_files;
mod carry_ledger;
mod carry_plan;
mod carry_step;
mod cartridge_build;
mod catalog;
mod catalog_media;
mod catalog_store;
mod catalog_update;
mod credential_store;
mod curated_acquisition;
mod curated_cache;
mod database;
mod definition_acquisition;
mod definition_candidate;
mod definition_capabilities;
mod definition_eligibility;
mod definition_entry;
mod definition_index;
mod definition_loader;
#[cfg(test)]
mod definition_policy_tests;
mod definition_projection;
mod definition_publication;
mod definition_repository;
mod dump_dat;
mod durability;
mod error;
mod exit_explanation;
mod external_runtime;
mod failure;
mod game_file_query;
mod game_file_root;
mod game_recommendations;
mod game_settings;
mod ghostship_data_store;
mod github_request_budget;
mod gitlab;
mod historical_artifacts;
mod host_preferences;
mod host_tools;
mod import_execution;
mod import_journal;
mod install;
mod installed_contract;
mod installed_mutability;
mod launch;
mod launch_paths;
mod reviewed_launch_contract;
pub use launch_paths::LaunchPath;
pub use reviewed_launch_contract::{
    AssetRules, LaunchPathValue, LaunchValue, LaunchValues, PackageFormat, PrereleaseRule,
    ReviewedLaunchContractV1,
};
#[cfg(windows)]
mod legacy_cartridge_cleanup;
mod library;
mod library_access;
mod library_authority;
mod library_import;
mod library_membership;
mod library_metadata_document;
mod library_move;
mod library_recovery_bundle;
mod library_transfer;
mod managed_chocolate;
mod managed_initialization;
mod managed_runtime_policy;
mod managed_shared_preferences;
mod managed_tfe;
#[cfg(test)]
mod mechanism_fixtures;
mod n64_graphics;
mod native_external_profile;
#[cfg(test)]
mod native_external_profile_consumer_tests;
mod native_portable_data;
mod native_temp;
mod operation;
mod output_relocation;
mod output_root;
mod package_layout;
mod package_shape;
mod path;
mod permissions;
mod persistence;
mod port_recommendation;
mod portability;
mod portability_authority;
mod portable_saves;
mod portable_tree;
mod preparation;
mod process;
mod provider_observation;
mod providers;
mod target_inspection;
pub use automatic_update_checks::{
    AUTOMATIC_UPDATE_CHECK_INTERVAL_SECONDS, AUTOMATIC_UPDATE_CHECK_RETRY_SECONDS,
    AutomaticCheckAllowance, AutomaticUpdateCheck, AutomaticUpdateCheckOutcome,
    AutomaticUpdateCheckTrigger,
};
pub use provider_observation::inspect_provider_observation;
mod dfu_mod;
mod disc_filesystem;
mod disc_product;
mod external_mod_portal;
pub use external_mod_portal::{
    AutomaticModPortal, ExternalModBrowser, ExternalModPortal, ExternalModSite,
    ModPortalPreferenceView, ModPortalsView,
};
mod mod_portal_preferences;
pub use mod_portal_preferences::{
    HiddenCommunity, LibraryModPortalPreference, LocalModPage, ModPortalChoices,
    ModPortalPreferences,
};
mod gamebanana;
mod github_mods;
mod jakmods;
mod mod_package;
mod mod_provider;
mod mod_source;
pub use mod_source::{
    ListingModPortal, ModCompanionLayout, ModPortalSite, ModSource, ModSourceAuthority,
    ModSourceKind,
};
mod moddb_feed;
mod native_mod_list;
mod profile;
mod profile_deploy;
mod profile_file_preservation;
mod profile_loader;
mod profile_originals;
mod profile_package_files;
mod provider_auto_update;
mod provider_binding;
mod provider_browse;
mod provider_client;
pub use provider_binding::ModProviderBinding;
mod installation_reclamation;
mod provider_artwork;
mod provider_http;
mod provider_install;
mod provider_listing_snapshots;
mod provider_update;
mod psx;
mod psx_tool_artifacts;
mod quaddicted;
mod quake_mod_browser;
#[cfg(feature = "qualification-fixtures")]
mod qualification_checkpoint;
#[cfg(feature = "qualification-fixtures")]
pub mod qualification_listing;
mod recipe;
mod recomp_companion_review;
mod recomp_mod;
mod recomp_mod_list;
mod recomp_mod_settings;
mod recovery;
mod relative_file_set;
mod release;
mod release_notes;
mod retained_build;
mod reviewed_forge;
mod rom_patch;
mod route_facts;
mod runtime;
mod runtime_data_policy;
pub mod runtime_diagnostics;
mod runtime_path_policy;
#[cfg(test)]
mod scaling_profile_tests;
mod service;
mod setup_capacity;
pub use setup_capacity::{MAX_SETUP_DOCUMENT_BYTES, MAX_SETUP_PACKAGES};
mod signed_catalog;
mod source;
mod source_assessment;
mod source_batch;
mod source_catalog;
mod source_disc;
mod source_discovery;
mod source_file;
mod source_import;
mod source_inbox;
mod source_inspection;
mod source_instances;
mod source_report;
mod source_reuse;
mod source_zip;
mod stfs;
mod store_install;
mod support_bundle;
mod support_bundle_export;
mod support_bundle_read;
mod support_bundle_stage;
mod temporary_failure;
#[cfg(test)]
mod test_fixture;
#[cfg(test)]
mod test_http;
mod thunderstore;
mod tool_process;
mod transfer_copy;
pub use temporary_failure::{TemporaryCause, TemporaryFailure, TemporaryRetry};
mod transfer_journal;
mod transfer_progress;
pub use transfer_progress::{PROGRESS_FLOOR, ProgressFloor, ProgressWatch};
mod types;
mod windows_runtime;
#[cfg(windows)]
mod windows_user_access;
mod zip_read;

pub use acquisition_restriction::{
    AcquisitionRestriction, DownloadHoldExtent, DownloadHoldSummary, ReconsiderCondition,
    RestrictedArtifact, RestrictedComponent, RestrictedOperation, RestrictionCarrier,
    RestrictionEffect, RestrictionReason, RestrictionScope,
};
pub use activity_diagnostics::{ActivityDiagnostic, DiagnosticStream};
pub use adapter::{Adapter, AdapterRegistry, LaunchSpecRequest};
pub use adapter::{host_tool_statuses, recheck_host_tool};
pub use application_runtime::{ApplicationRuntimeGuard, ApplicationUpdateExclusivityGuard};
#[cfg(feature = "archive-fuzzing")]
#[doc(hidden)]
pub use archive::fuzzing as archive_fuzzing;
pub use artwork::{
    ARTWORK_CACHE_MISS, ARTWORK_HANDOFF_SCHEMA, ARTWORK_RETRY, ArtworkAttribution,
    ArtworkAvailability, ArtworkCacheClear, ArtworkCacheEpoch, ArtworkChoice, ArtworkEvictedAsset,
    ArtworkFocalPoint, ArtworkFraming, ArtworkImageFormat, ArtworkMetadata, ArtworkProvider,
    ArtworkProviderListing, ArtworkProviderRecord, ArtworkResolvedSource, ArtworkSelectionFraming,
    ArtworkSelectionPreview, ArtworkSlot, ArtworkState, ArtworkThumbnail, ArtworkWithdrawalRecord,
    ArtworkWithdrawalSignal, DestinationArtworkBytes, DestinationArtworkContent,
    DestinationArtworkHandoff, DestinationArtworkRole, DestinationArtworkSource,
    DestinationArtworkUnavailableReason, GeneratedArtworkFallback, IGDB_ARTWORK_WORK_LIMIT,
    LocalArtworkAsset, PreparedSteamGridDbArtwork, STEAMGRIDDB_API_ORIGIN,
    STEAMGRIDDB_KEY_PREFERENCES_URL, SteamGridDbArtworkRole, SteamGridDbAuthor,
    SteamGridDbCandidate, SteamGridDbCheckEffect, SteamGridDbCheckStop, SteamGridDbFailure,
    SteamGridDbGame, SteamGridDbImageCheck, SteamGridDbKeyStatus, SteamGridDbListingReport,
    SteamGridDbListingResult, SteamGridDbSourceStatus, SteamGridDbUnknownReason,
    clear_steamgriddb_key, search_steamgriddb_games, set_steamgriddb_key, steamgriddb_candidates,
    steamgriddb_credit_url, steamgriddb_key_status, steamgriddb_preview,
};
pub use auth::{
    GithubAuthSource, GithubAuthStatus, GithubDeviceLogin, GithubDeviceLoginResult,
    GithubDeviceLoginState, GithubRateLimit,
};
pub use authorization::DestructiveAuthorization;
pub use browsing_context::{CatalogBrowsingContext, CatalogBrowsingSnapshot};
pub use bug_report::{
    BUG_REPORT_URL_LIMIT, BugReportDraft, BugReportField, BugReportInputs, BugReportLink,
    REPORT_REPOSITORY, ReportChoice, ReportIssue, ReportKind, ReportRedactions, SubmittedReport,
    bug_report_link, draft_bug_report, draft_report, redact_report_text, report_issue, report_link,
};
pub use cancellation::{CancellationPhase, CancellationState};
pub use carried_files::{CarriedFileCounts, CarriedFileOutcome, CarriedFilesStatus};
pub use cartridge_build::CartridgeBuildRecipe;
pub use catalog::{
    Catalog, CatalogProposalInspection, CatalogProposalPortInspection,
    MAX_LISTING_DIRECTORY_TEXT_BYTES,
};
pub use catalog_media::{
    CatalogMediaAsset, CatalogMediaRole, CatalogMediaSubject, IgdbGameImage, IgdbGameImageKind,
    validate_catalog_media,
};
pub use catalog_store::CatalogStatus;
pub use catalog_update::{CatalogUpdatePlan, CatalogUpdateSource};
pub use curated_acquisition::{CuratedAcquisitionRecord, CuratedEvidenceReference};
pub use definition_acquisition::{DefinitionAcquisitionScope, ScopedResolvedRelease};
pub use definition_candidate::{
    DefinitionCandidateAvailability, DefinitionPublisherObservation, DefinitionPublisherStatus,
    EligibleDefinitionCandidate,
    selection::{DefinitionSelectionIdentity, DefinitionSelectionStatus},
};
pub use definition_capabilities::{
    DefinitionCapabilityOutcome, DefinitionCapabilityReport, DefinitionCapabilityRequest,
    DefinitionCapabilityRequirement, DefinitionCapabilityResult, EngineTemplateCapability,
    check_definition_capabilities, inspect_definition_capabilities,
};
pub use definition_eligibility::{
    DefinitionEligibility, DefinitionEligibilityFacts, DefinitionEligibilityOutcome,
    DefinitionEligibilityReason, DefinitionOperation, DefinitionOperationAssessment, PortAction,
    PortActionAssessment, PortActionAvailability, PortActionReason,
    evaluate_definition_eligibility,
};
pub use definition_entry::DefinitionEntryInspection;
pub use definition_index::{DefinitionContentIndex, IndexedDefinition};
pub use definition_projection::{DefinitionCatalogProjection, canonical_definition_projection};
pub use definition_publication::{
    DefinitionPublicationFile, DefinitionPublicationIdentity, DefinitionPublicationInspection,
    inspect_definition_publication, inspect_definition_publication_bytes,
};
pub use definition_repository::publisher_policy::listing_delivery::{
    ListingDeliveryStatus, ListingManifestAttempt, ListingManifestFailure, ListingManifestStatus,
};
pub use definition_repository::{
    AuthenticatedDefinitionCandidate, AuthenticatedDefinitionProvenance,
    DefinitionReplayDisposition, DefinitionReplayFloor, DefinitionRepositorySource,
    acquire_definition_candidate,
    publisher_policy::{
        AuthenticatedDefinitionLaunchAssessment, AuthenticatedDefinitionPublisherPolicy,
        DefinitionAuthorityProvisioning, DefinitionAuthorityReview, DefinitionDeliveryInspection,
        DefinitionDeliveryServing, DefinitionRefresh, DefinitionRefreshDisposition,
        OfficialCatalogAutomaticOutcome, OfficialCatalogAutomaticRefresh, OfficialCatalogReview,
        OfficialCatalogSetup, OfficialCatalogSource, PublishedDefinition,
        acquire_definition_launch_assessment, acquire_definition_publisher_policy,
        inspect_official_definition_delivery,
    },
};
pub use dump_dat::{
    DatReferenceState, DatReferenceStatus, DumpIdentification, DumpMatch, DumpMatchedFile,
    add_dat_reference, dat_reference_statuses, identify_source_intake, identify_source_report,
    remove_dat_reference,
};
pub use error::{ErrorCode, PortcoveError, Result};
pub use exit_explanation::{
    EXIT_EXPLANATION_TABLE_VERSION, ExitExplanation, LaunchSessionView, explain_exit_code,
};
pub use external_runtime::{
    ExternalRuntimePreview, ExternalRuntimeRelinkPreview, ExternalRuntimeRemovalPreview,
    PersonalProjectRuntimePreview,
};
pub use failure::{
    FailurePresentation, FailureRecoveryTarget, FailureReport, FailureTone, MutationState,
    RecoveryAction, redact_diagnostic_text, redact_diagnostic_value, sensitive_diagnostic_field,
};
pub use game_file_query::{
    GameFileQueryReason, GameFileQueryRefreshRequest, GameFileQuerySnapshot, GameFileQueryState,
    GameFileRouteKind, GameFileRouteProjection, GameFileRouteRequest,
};
pub use game_file_root::{
    GameFileRoot, GameFileRootAvailability, GameFileScanCoverage, GameFileScanFreshness,
    GameFileScanMatchKind, GameFileScanMatchPage, GameFileScanMatchQuery, GameFileScanMatchSummary,
    GameFileScanRegisteredMatches, GameFileScanSnapshot, MAX_GAME_FILE_SCAN_MATCH_PAGE,
};
pub use game_recommendations::{
    ComparisonEdition, ComparisonFreshness, ComparisonPort, ComparisonRelease,
    ComparisonReleaseState, ComparisonUpdateNotice, ControlsOutcome, GameComparison,
    GameComparisonRequest, GameplayOutcome, MaintenanceOutcome, PerformanceOutcome,
    RECOMMENDATION_METADATA_VERSION, RecommendationCapabilityObservation, RecommendationMetadata,
    RecommendationMetadataState, RecommendationObservation, RecommendationOutcome, SetupOutcome,
    StabilityOutcome,
};
pub use game_settings::{
    GameSetting, GameSettingChange, GameSettingChoice, GameSettingReview, GameSettingType,
    GameSettingView, GameSettingsChangeSetReview, GameSettingsChangeSetView, GameSettingsContract,
    GameSettingsEdit, GameSettingsFile, GameSettingsFileView, GameSettingsFormat,
    GameSettingsRelease, GameSettingsSetupIdentity, GameSettingsView, ReviewedGameSettingsEdit,
    inspect_game_settings_qualification,
};
pub use gamebanana::GameBananaClient;
pub use ghostship_data_store::{GhostshipRecoveryPlan, GhostshipRecoveryResult};
pub use github_mods::{
    GithubCompoundConsent, GithubCompoundPlan, GithubModAsset, GithubModCatalog,
    GithubModCompoundReview, GithubModRelease, has_github_mod_source,
};
pub use gitlab::GitlabReleaseProvider;
pub use host_preferences::{
    CollectionPreference, HostPreferenceStore, HostPreferences, HostToolPreference,
    InstallationContext, LibraryOrganization, LibrarySelection, LibrarySelectionSource,
    OrganizationChange, SetupConfirmation, UpdateNoticeChoice, UpdateNoticeRelease,
};
pub use host_tools::{
    HostToolDefinition, HostToolProbePolicy, HostToolProbeResult, HostToolProbeState,
    clear_host_tool, configure_host_tool, configure_host_tool_with_cancellation,
    definitions as host_tool_definitions, probe_host_tool, probe_host_tool_with_cancellation,
};
pub use import_execution::LibraryImportResult;
pub use install::{InstallQualification, InstallRequest, Installer, VerificationReport};
pub use installation_reclamation::{
    InstallationGeneration, InstallationGenerationHold, InstallationGenerationHoldReason,
    InstallationGenerationInventory, InstallationReclamationAbandonment,
    InstallationReclamationPlan, InstallationReclamationResult, PendingReclamation,
    PendingReclamationGeneration, ReclaimableGeneration, UnrestoredGeneration,
};
pub use jakmods::{
    JAKMODS_SETUP_URL, JakModsBuild, JakModsBuildStatus, JakModsCatalog, JakModsProject,
    JakModsProjectKind, JakModsRelease, jakmods_game,
};
pub use launch::forward_launch_signal;
#[cfg(windows)]
pub use launch::{LAUNCH_JOB_KEEPER_MODE, run_launch_job_keeper};
pub use library::{
    ApplicationUpdateQuiescenceGuard, Library, LibraryChangeObserver, LibrarySelectionContents,
    LibrarySelectionTarget, PortOperationGuard,
};
pub use library_import::LibraryImportPlan;
pub use library_membership::{
    LIBRARY_MEMBERSHIP_FORMAT_VERSION, LibraryMembership, LibraryMembershipOrigin,
    LibraryMembershipOutcome, LibraryMembershipOutcomeKind, LibraryMembershipRequest,
    LibraryMembershipSource, MAX_LIBRARY_MEMBERSHIP_BATCH,
};
pub use library_move::LibraryMoveResult;
pub use library_recovery_bundle::{
    LibraryRecoveryBundle, LibraryRecoveryBundlePlan, LibraryRecoveryCoverage,
    LibraryRecoveryExclusion, LibraryRecoveryProgress, LibraryRecoveryRestorePlan,
};
pub use library_transfer::{LibraryMovePlan, LibraryTreePlan};
pub use mod_package::{
    AssetConflict, ModPackageHold, ModPackageInspection, asset_conflicts, inspect_asset_archive,
};
pub use mod_provider::{
    Observed, ProviderFileCandidate, ProviderFreshness, ProviderPage, ProviderProject,
    ProviderStatusUnknown, ThunderstoreDependency,
};
pub use operation::{OPERATION_EVENT_SCHEMA_VERSION, OperationCoordinator};
pub use output_relocation::{
    OutputRelocationInstall, OutputRelocationPlan, OutputRelocationResult, OutputRelocationStatus,
};
pub use package_layout::PackageLayoutObservation;
pub use package_layout::{
    PackageProgramFilter, inspect_package_archive, inspect_package_archive_with_program_filter,
};
pub use package_shape::{
    InstalledPackageShape, InstalledShapeStatus, PackageShape, PackageShapeInspection,
    PackageShapeRecord, ShapeBaseline, ShapeChange, ShapeComponent, ShapeProvenance,
    ShapeUnknownReason, ShapeVerdict, inspect_package_shape_archive,
    inspect_package_shape_archive_observed,
};
pub use package_shape::{
    ListingArtifactInspection, ListingNameSuggestion, ListingNamesClassification,
    ListingNamesInput, ListingPlayerCandidate, ListingProgramVerdict, ListingReleaseName,
    ListingReleaseVerdict, classify_listing_names, inspect_listing_artifact_archive,
};
pub use port_recommendation::{
    PORT_RECOMMENDATION_POLICY, PortRecommendationAssessment, PortRecommendationInput,
    PortRecommendationStatus, RecommendationCandidate, RecommendationCandidateAssessment,
    RecommendationClaim, RecommendationCondition, RecommendationContext, RecommendationDimension,
    RecommendationDimensionAssessment, RecommendationDimensionState, RecommendationEvidence,
    RecommendationEvidenceAssessment, RecommendationEvidenceDisposition,
    RecommendationEvidenceKind, RecommendationOperationEligibility, RecommendationReason,
    RecommendationRegression, RecommendationRequirement, RecommendationScope,
    RecommendationVerifiedCorrection, assess_port_recommendations,
};
pub use portability::{
    LibraryContentKind, LibraryContentRoot, LibraryLaunchHistory, LibraryMetadata,
    LibraryMetadataFile, LibraryPortSettings,
};
pub use portability_authority::PortabilityAuthority;
pub use portable_saves::{
    LocalDataEntry, PersistentDataRole, PortableSaveBlocker, PortableSaveExportPreview,
    PortableSaveExportResult, PortableSaveFile, PortableSaveFileChange, PortableSaveFileEffect,
    PortableSaveIdentity, PortableSaveImportOptions, PortableSaveImportPreview,
    PortableSaveImportResult, PortableSaveRelation, SaveFolderEntry, SaveFolderNextStep,
    SaveFolderPushResult, SaveFolderStatus,
};
pub use preparation::{
    PreparationCleanupPreview, PreparationInputs, PreparationMode, PreparationOptions,
    PreparationPlan, PreparationTool,
};
pub use process::{ChildProcessClass, ChildProcessPolicy, GameProcessSpec, LaunchKind, LaunchSpec};
pub use profile::{
    LibraryProfile, LoaderContractRef, OriginalAvailability, OriginalBinding, OriginalStatus,
    Profile, ProfileIntent, ProfileInventory, ProfileProgressCopy, ProfileRevision,
    ProfileRevisionRequest, ProfileUpdatePolicy, ProfileView, ProviderPackageRef,
    ProviderRequirement, RequestedPackage, ResolvedPackage, TypedOrdering,
};
pub use profile_deploy::{
    LiveMods, LocalModPackagePlan, ModCodeReview, ModSetupEdits, ModSetupsView,
    NativeModListStatus, ProfileRecoveryPlan, ProfileRecoveryProgress,
};
pub use profile_file_preservation::{
    ModFileIdentity, ModFilePreservationPlan, ModFilePreservationResult,
};
pub use profile_originals::{ProfileOriginalInstance, ProfileOriginalReview};
pub use profile_package_files::{
    RecompCompanionMemberV1, RecompCompanionRole, RecompCompanionSetV1,
};
pub use provider_auto_update::{
    HeldModUpdate, ProviderAutoUpdate, ProviderAutoUpdateCheck, ProviderAutoUpdateOutcome,
};
pub use provider_browse::{ProviderBrowsePage, ProviderCatalog, ProviderProjectView};
pub use provider_install::{
    ModSetupDraftPreview, PlanMember, ProviderInstallPlan, ProviderWrapper,
};
pub use provider_listing_snapshots::ProviderListingSnapshot;
pub use provider_update::{ProviderUpdateObservation, ProviderUpdateState};
pub use providers::CompositeReleaseProvider;
pub use psx::PsxManagedPreparation;
pub use recipe::{
    MAX_RECIPE_REVIEW_BYTES, ProfileRecipe, RECIPE_ACQUISITION_STEP, RECIPE_FORMAT,
    RecipeAcquisitionBatch, RecipeAcquisitionFailure, RecipeAcquisitionPlan, RecipeAcquisitionRef,
    RecipeCodeApproval, RecipeImportPlan, RecipeInputPlan, RecipeInputStatus, RecipeOriginal,
    RecipeOriginalStorage, RecipePackage, RecipeRuntime, RecipeStaging,
};
pub use recomp_companion_review::{RecompCompoundReview, ReviewedRecompCompanion};
pub use recomp_mod::{
    RecompDependency, RecompExecution, RecompModHold, RecompModInspection, inspect_recomp_mod,
};
pub use recomp_mod_settings::{RecipeModSetting, RecipeModSettingValue};
pub use release::{
    ExactReleaseHold, ExactReleaseHoldReason, ExactReleaseIdentity, ExactReleaseSelection,
    GithubReleaseProvider, ManagedPackageVariant, ObservationEvidence, ObservedReleaseIdentity,
    ObservedResolution, ReleaseProvider, UpstreamChannelObservation, UpstreamObservationReport,
    inspect_upstream_observation,
};
pub use retained_build::{
    MAX_OFFERED_REVISIONS, RetainedBuild, RetainedBuildAvailability, RetainedBuildBindingPreview,
    RetainedBuildGap, RetainedBuildHistoryResolution, RetainedBuildIdentity,
    RetainedBuildInventory, RetainedBuildReference, RetainedBuildRemovalPreview,
    RetainedBuildResolution, RetainedBuildRetirement, RetainedBuildRetirementPreview,
    RetainedBuildRetirementReason, RetainedBuildRevision,
};
pub use route_facts::{
    ArtifactFact, ArtifactRole, Coverage, FactProvenance, FactSource, LastGood,
    ObservedReleaseFacts, PlayerCandidate, RouteHold, TargetArch, TargetOs,
};
pub use service::{
    ADOPTION_BATCH_LIMIT, AdoptionBatchItem, AdoptionBatchItemOutcome, AdoptionBatchItemResult,
    AdoptionBatchPreview, AdoptionBatchResult, AdoptionCopyFile, AdoptionCopyPlan,
    AdoptionDestinationPreview, AdoptionPreview, AdoptionSkippedEntry, AdvisoryApplicability,
    BackupAction, BackupActionPreview, CapabilityAdvisory, CapabilityFeature, CapabilityMode,
    CatalogDownloadAssetId, CatalogDownloadCandidate, CatalogDownloadCandidates,
    CatalogDownloadCoverage, CatalogDownloadPreview, CatalogDownloadRefusal,
    CatalogDownloadRelease, CatalogDownloadReleaseId, CatalogDownloadRequest,
    CatalogForeignAssetId, CatalogForeignReleaseId, CatalogPackageAssessment, ExactReleaseReview,
    ExternalUpstreamBasis, ExternalUpstreamRelease, GITHUB_LAUNCHER_FORMAT_REVISION,
    INSTALL_BATCH_FORMAT_VERSION, IdentifiedLaunchRequest, InstallBatchCapacity, InstallBatchItem,
    InstallBatchItemState, InstallBatchRecord, InstallBatchRequestItem, InstallBatchReview,
    InstallBatchReviewItem, InstallBatchSummary, InstallBatchVolume, InstallOverrides,
    InstallationProtection, LaunchBehavior, LaunchEntryBehavior, LauncherAppsRootOrigin,
    LauncherEntryHints, LauncherEntryStatus, LauncherKind, LauncherLibraryEntry,
    LauncherLibraryInventory, LauncherLibrarySkippedEntry, LauncherModInventory,
    MAX_INSTALL_BATCH_ITEMS, MAX_PORT_INTENT_ASSESSMENTS, MAX_ROOT_SETUP_BASELINE,
    MAX_ROOT_SETUPS_PER_PASS, MAX_STANDING_SETUP_ATTEMPTS, ManagedRouteChangePreview,
    ManagedRouteChangeResult, PORT_INTENT_FORMAT_VERSION, PendingSetupBinding,
    PendingSetupInvalidation, PendingSetupMessage, PendingSetupProgress, PendingSetupRecord,
    PendingSetupStage, PendingSetupStageKind, PendingSetupState, PlayerDataProtection,
    PortCapabilityFeature, PortCapabilityNotice, PortCapabilityReport, PortCapabilityRoute,
    PortIntent, PortIntentAssessment, PortIntentAssessments, PortIntentMode, PortIntentSource,
    PortMaintenance, PortReadiness, PortReadinessAcknowledgement, PortRemovalPreview,
    PortcoveService, ProtectionDeclaration, ProtectionInstallRole, QUIVER_FORMAT_REVISION,
    RECENTLY_PLAYED_LIMIT, ROOT_SETUP_FORMAT_VERSION, RecentlyPlayedGame, RetainedSetupBytes,
    RootSetupConsent, RootSetupEnrollment, RootSetupFailure, RootSetupImplementation,
    RootSetupWaiting, SelectedSetupResult, SetupLaunchTarget, SetupLaunchTargets,
    StandingSetupFailure, StandingSetupResult, UpstreamSetupHandoff, pending_setup_message,
};
pub use signed_catalog::{
    CatalogFallbackCode, CatalogOrigin, CatalogProvenance, CatalogTrustKey, SignedCatalogEnvelope,
    SignedCatalogPayload,
};
pub use source::SourceRelinkPlan;
pub use source_assessment::*;
mod successor_support;
pub use source_batch::{
    RegisteredSourceInspectionBatch, RegisteredSourceInspectionLimits, RegisteredSourceObservation,
};
pub use source_catalog::*;
pub use source_discovery::{
    MAX_SCAN_MATCH_BYTES, MAX_SCAN_MATCHES, SourceDiscoveryIssue, SourceDiscoveryLimit,
    SourceDiscoveryLimits, SourceDiscoveryReport, SourceDiscoveryRequest,
};
pub use source_import::{
    SourceImportMode, SourceImportOutcome, SourceImportPlan, SourceImportResult,
};
pub use source_inbox::{
    SourceInboxCandidate, SourceInboxPaths, SourceInboxResolution, SourceInboxResolutionState,
    SourceInboxScanStats,
};
pub use source_inspection::{
    ObservedSourceComponent, ObservedSourceDigest, ObservedSourceIdentity, ObservedSourceValidator,
    SourceComponentKind, SourceDigestAlgorithm, SourceInspection, SourceValidatorResult,
};
pub use source_report::{
    SOURCE_INSPECTION_REPORT_SCHEMA_VERSION, SOURCE_INTAKE_INSPECTION_SCHEMA_VERSION,
    SourceApplicationInspection, SourceEvidenceLink, SourceInspectionProblem,
    SourceInspectionReport, SourceIntakeInspection, SourceLegacyCoverage,
    SourceQualificationCoverage, SourceReleaseApplicability,
};
pub use source_reuse::{
    SourceRegistrationReference, SourceReuseApplication, SourceReuseCompatibility,
    SourceReuseReview,
};
pub use store_install::{
    GameStore, RegisteredStoreInstall, RegisteredStoreInstalls, StoreGameInstall,
    StoreGameInstalls, StoreInstallHost, StoreOriginalFolder, SystemStoreInstallHost,
};
pub use successor_support::{
    SuccessorEvidencePreparation, SuccessorEvidenceSubject, SupportCoordinates,
};
pub use support_bundle::SupportBundleData;
pub use support_bundle_export::{
    SupportBundleExport, SupportBundleLimits, SupportBundleManifest, SupportBundleProvenance,
    SupportBundleReason, SupportBundleRequest, SupportBundleScope, SupportBundleSection,
    SupportBundleSectionKind, SupportBundleSectionStatus, export_support_bundle,
    prepare_support_log_directory,
};
pub use target_inspection::{
    CatalogPresence, ContentCapabilityState, CoreProducer, EvidenceRoute, INSPECTABLE_PLATFORMS,
    LegacyCoverage, MAX_INSPECTED_PORTS, OfferedArtifact, PortTargetInspection, ScopeApplicability,
    TargetContentCapabilities, TargetInspection, TargetQualification, TargetQualificationScope,
    TargetQualificationState, TargetRoute, TargetRoutes, Unassessed, inspect_targets,
};
pub use thunderstore::ThunderstoreClient;
pub use types::*;
pub use windows_runtime::{
    DIRECTX_DOWNLOAD_PAGE, DotnetFramework, PackageRuntimeRequirement, PackageRuntimeRequirements,
    RuntimeHostCheck, RuntimeInspection, RuntimePrerequisite, RuntimePrerequisiteReport,
    RuntimePresence, VISUAL_CPP_DOWNLOAD_PAGE, WindowsArchitecture, WindowsRuntime,
    is_official_download_page,
};

// Private parked 58/59/64 contracts remain unclaimed. Public 65 adds game-file queries.
// Public 66 adds reviewed update assessments while retaining both delivered scopes.
// Public 67 adds caller-bound external review and retained source representation readiness.
// Public 68 adds the closed Ghostship legacy preparation mode and plan/receipt v2.
// Public 69 adds qualified Ghostship legacy snapshot recovery.
// Public 70 adds release-scoped input assessments and BIOS incompatibility guidance.
// Public 71 adds descriptive game identity and authored manual setup guidance.
// Public 72 adds retained-contract external folder relink and its activity operation.
// Install plans also expose optional recipe acquisitions and temporary install capacity.
// Public75 adds exact relative-file sets and closed managed TFE initialization.
// API74 retains managed Windows path policy; API73 retains external shared directories.
// Public78 adds the closed CVLoD source-build recipe and N64 template version3.
// Public79 adds opt-in prepared original-directory environment binding (staged template18).
// Public 80 adds explicit user-selected launch-only trust and reusable managed
// initialization/data policies. Unknown trust and capability semantics refuse.
// Public81 adds separately reviewed external-to-managed copy transitions.
// Existing response meanings and operation-event schema3 remain unchanged.
// Public82 adds source-only preparation format3 with no setup executable.
// Public84 adds reviewed game key art/logos and edition applicability; listing format5 fences strict older readers.
// Public85 separates setup actions from save/version references. Catalog schema3
// and listing format6 fence strict readers; explicit legacy exports keep all text.
// Public86 composes checked saved-source reuse references and per-integration
// setup review with the delivered Public85 guide/reference contract. Events and
// library schema versions are independent and unchanged.
// Public87 adds explicit compiled official-catalog setup for normal clients.
// Its source-bound confirmation is separate from the unchanged CLI authority plan.
// Public 94 adds exact local mod package review and apply.
// Public 95 adds exact reviewed Thunderstore dependencies and wrapper evidence.
// Public 96 adds saved original-instance selection and byte-verified relinking.
// Public 97 exposes exact setup recovery and isolated progress copying.
// Public 98 adds reviewed mod-file inspection and preservation receipts.
// Public 99 reports partial results when the game setup queue is unavailable.
// Public 100 adds exact original, settings and acquisition data to recipe reviews.
pub const API_SCHEMA_VERSION: u32 = 101;
/// Oldest library schema this build can read and migrate.
pub const MIN_LIBRARY_SCHEMA_VERSION: u32 = 1;
/// Library schema this build writes after opening a library.
pub const LIBRARY_SCHEMA_VERSION: u32 = database::CURRENT_SCHEMA_VERSION as u32;
/// Cross-process exclusion capability required by application update metadata.
pub const APPLICATION_UPDATE_LOCK_PROTOCOL: &str = "library-lock-v1";

pub use moddb_feed::FileNotice as ModDbFileNotice;
pub use quaddicted::{
    QuaddictedEngineCompatibility, QuaddictedEntry, QuaddictedInstallNotes, QuaddictedPage,
    QuakeEngine,
};
pub use quake_mod_browser::ModDbFileNotices;
