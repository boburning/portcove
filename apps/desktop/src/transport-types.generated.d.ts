// Generated from Rust output schemas. Do not edit.
// Regenerate: node apps/desktop/scripts/generate-transport-types.mts --write

export type CancellationPhase = "preparing" | "finishing";
export type ErrorCode =
  | "usage"
  | "unsupported"
  | "not_found"
  | "source_invalid"
  | "network"
  | "verification"
  | "install"
  | "state"
  | "launch"
  | "conflict"
  | "cancelled";
export type MutationState = "not_started" | "no_changes" | "committed" | "recovery_required" | "unknown";
export type RecoveryAction = "review_current_state" | "review_preparation" | "view_technical_details";
/**
 * A known item to inspect, never authorization to resume or change it.
 */
export type FailureRecoveryTarget = {
  kind: "preparation";
  port_id: string;
  [k: string]: unknown;
};
export type FailureTone = "neutral" | "error";
export type ActivityLiveness = "active" | "interrupted" | "unknown";
export type ActivityOperation =
  | "settings_change"
  | "download_package"
  | "prepare"
  | "update_catalog"
  | "discover_sources"
  | "import_source"
  | "import_library"
  | "move_library"
  | "relocate_output"
  | "launch"
  | "check_update"
  | "backup"
  | "restore"
  | "delete_backup"
  | "install"
  | "update"
  | "reconcile"
  | "verify_install"
  | "activate"
  | "rollback"
  | "adopt"
  | "remove"
  | "remove_source"
  | "register_external"
  | "relink_external"
  | "remove_external"
  | "register_source"
  | "verify_source";
export type ActivityStatus = "running" | "succeeded" | "failed" | "cancelled";
export type ActivityTargetKind = "port" | "source" | "library";
export type OutputActivityDiagnostic = ActivityDiagnostic[];
export type ReleaseChannel = "stable" | "beta" | "rolling";
export type RuntimeOrigin = "verified_download" | "adopted_tree";
export type OutputLocationSource = "request_override" | "port_setting" | "library_default";
export type AdoptionBatchItemOutcome = "copied" | "changed" | "failed";
/**
 * Durable acquisition state. No phase grants permission to prepare or activate.
 */
export type GameUpdateAcquisitionPhase = "acquiring" | "verifying" | "acquired" | "attention_required";
export type Platform = "windows-x86-64" | "linux-x86-64" | "macos-x86-64" | "macos-aarch64";
export type UploaderContinuityBasis =
  "predates-baseline" | "repository-owner" | "project-automation" | "established" | "accepted" | "not-observed";
export type DefinitionEligibilityOutcome = "eligible" | "hold" | "escalate";
export type DefinitionEligibilityReason =
  | "mandatory_checks_passed"
  | "publisher_revoked"
  | "curated_artifact_revoked"
  | "curated_distribution_withdrawn"
  | "unknown_safety_semantics"
  | "publisher_scope_required"
  | "engine_capability_required"
  | "ownership_migration_required"
  | "metadata_replay"
  | "refresh_incomplete"
  | "metadata_stale"
  | "recorded_identity_changed"
  | "authenticated_integrity_required"
  | "local_integrity_failed"
  | "mandatory_check_failed"
  | "source_identity_mismatch"
  | "required_source_missing";
export type DefinitionOperation = "availability" | "install" | "register_external" | "prepare" | "launch" | "update";
export type ExactReleaseIdentity =
  | {
      asset_id: number;
      commit_sha1: string;
      provider: "github";
      release_id: number;
      repository_id: number;
    }
  | {
      commit_sha1: string;
      link_id: number;
      package_file_id: number;
      project_id: number;
      provider: "gitlab";
    }
  | {
      provider: "direct-manifest";
    };
/**
 * Why Core cannot use a port's saved release pin as written.
 */
export type ExactReleaseHoldReason = "unreadable" | "channel-mismatch";
export type CatalogDownloadAssetId = number | CatalogForeignAssetId;
export type CatalogForeignAssetId = {
  file_id: number;
  link_id: number;
  project_id: number;
  provider: "gitlab";
  tag: string;
};
export type CatalogDownloadReleaseId = number | CatalogForeignReleaseId;
export type CatalogForeignReleaseId = {
  project_id: number;
  provider: "gitlab";
  tag: string;
};
/**
 * A reviewed shared write scope, never a caller-selected external path.
 */
export type PreparedSharedPreferencesContract =
  ("regaiden041-windows" | "smb1r-1.1-stable-windows") | "gbrecompiled-windows-v1";
/**
 * What the player's copy is compared against.
 */
export type ExternalUpstreamBasis =
  | {
      kind: "set_up_release";
      tag: string;
      [k: string]: unknown;
    }
  | {
      kind: "registration";
      registered_at: number;
      [k: string]: unknown;
    };
/**
 * A read-only projection of the existing operation guards for client presentation.
 * An `allowed` result is not an authorization token: execution rechecks current
 * inputs under its own lock and may still require an exact reviewed plan.
 */
export type PortAction =
  | "install"
  | "register_external"
  | "launch"
  | "remove_managed"
  | "remove_external"
  | "rollback"
  | "backup_create"
  | "backup_restore"
  | "update";
export type PortActionAvailability = "not_offered" | "waiting" | "held" | "allowed";
export type PortActionReason =
  | "available"
  | "route_not_offered"
  | "already_registered"
  | "unsupported_platform"
  | "not_installed"
  | "review_required"
  | "missing_source"
  | "unreadable_source"
  | "changed_source"
  | "incompatible_source"
  | "missing_bios"
  | "unreadable_bios"
  | "changed_bios"
  | "incompatible_bios"
  | "missing_runtime"
  | "preparation_required"
  | "shared_preferences_review_required"
  | "shared_preferences_unavailable"
  | "invalid_installation"
  | "definition_ineligible"
  | "missing_data"
  | "missing_backup"
  | "unreadable_data"
  | "unsafe_data"
  | "recovery_required"
  | "assessment_incomplete";
/**
 * Descriptive classification of why a hold exists. Never evaluated.
 */
export type RestrictionReason =
  | (
      | "bundled-game-data"
      | "upstream-owned-route"
      | "package-facts-unresolved"
      | "legacy-rights-review"
      | "no-useful-route"
      | "upstream-prohibition"
      | "safety-evidence-mismatch"
      | "third-party-component-terms"
      | "known-defective-artifact"
      | "upstream-transition-unreviewed"
    )
  | "legacy-unclassified";
/**
 * Current relationship between a registered source path and its saved storage identity.
 * `Current` means the bytes are unchanged since registration; it does not strengthen the
 * catalog profile's game-revision evidence.
 * `NotBaselined` means readable selected bytes have no saved identity baseline.
 */
export type SourceHealth =
  "unregistered" | "current" | "missing" | "unreadable" | "changed" | "not_checked" | "not_baselined";
export type SourceAdmission =
  | {
      state: "not_evaluated";
      [k: string]: unknown;
    }
  | {
      mode: SourceAdmissionMode;
      state: "admitted";
      [k: string]: unknown;
    }
  | {
      reason: SourceRejectionReason;
      state: "rejected";
      [k: string]: unknown;
    };
export type SourceAdmissionMode =
  "exact_identity" | "structural_checks" | "informational_consent" | "upstream_validator";
export type SourceRejectionReason =
  | "missing"
  | "unreadable"
  | "changed"
  | "known_mismatch"
  | "ambiguous_identity"
  | "missing_tool"
  | "check_failed"
  | "consent_required";
export type SourceClassification =
  | {
      state: "not_evaluated";
      [k: string]: unknown;
    }
  | {
      state: "unrecognized";
      [k: string]: unknown;
    }
  | {
      identity: SourceIdentity;
      state: "recognized";
      [k: string]: unknown;
    }
  | {
      candidates: SourceIdentity[];
      state: "ambiguous";
      [k: string]: unknown;
    };
export type SourceContractResult =
  | {
      state: "not_evaluated";
      [k: string]: unknown;
    }
  | {
      state: "unreviewed_for_release";
      [k: string]: unknown;
    }
  | {
      contract_id: string;
      state: "supported";
      [k: string]: unknown;
    }
  | {
      contract_id: string;
      state: "recognized_not_listed";
      [k: string]: unknown;
    }
  | {
      contract_id: string;
      state: "known_incompatible";
      [k: string]: unknown;
    }
  | {
      contract_id: string;
      state: "informational";
      [k: string]: unknown;
    };
/**
 * The playing dimension a reviewed known failure materially breaks.
 */
export type QualificationFailureDimension = "gameplay" | "stability" | "unrecognized";
export type SourceEvidenceKind = "structural_check" | "automated_lifecycle" | "hands_on" | "known_failure";
export type SourceEvidenceOutcome = "passed" | "failed" | "not_run" | "unknown";
/**
 * One managed setup step a qualification check exercised on the exact artifact.
 */
export type SetupCoverage =
  | "install"
  | "verify"
  | "launch"
  | "update"
  | "rollback"
  | "backup_restore"
  | "removal_preservation"
  | "interrupted_recovery"
  | "unrecognized";
export type LaunchBlocker =
  | "missing_source"
  | "unreadable_source"
  | "changed_source"
  | "incompatible_source"
  | "missing_bios"
  | "unreadable_bios"
  | "changed_bios"
  | "incompatible_bios"
  | "missing_runtime"
  | "preparation_required"
  | "shared_preferences_review_required"
  | "shared_preferences_unavailable"
  | "invalid_installation";
/**
 * This family currently exposes the catalog's reviewed defaults only.
 */
export type PreparationMode = "default" | "ghostship200_legacy" | "source_only";
/**
 * User-facing installation behavior supplied by the catalog. Adapters remain an
 * implementation detail and must not be translated into product copy by clients.
 */
export type InstallationMethod =
  | "portable-package"
  | "portable-recompilation"
  | "staged-game-files"
  | "referenced-disc"
  | "generated-game-data"
  | "upstream-setup"
  | "managed-recompilation"
  | "user-prepared-runtime";
export type SavesAndSettingsBehavior = "portcove-managed" | "external-user-owned";
export type PortSourceRole = "game" | "bios";
export type SourceVerificationMethod = "catalog-identity" | "upstream-validator" | "catalog-rules";
export type UpdatePolicy = "notify" | "stage" | "automatic";
export type ArtworkImageFormat = "png" | "jpeg";
export type OutputArtworkAssets = LocalArtworkAsset[];
/**
 * A remote provider an image was chosen from; a local import has none.
 */
export type ArtworkProvider = "steamgriddb";
/**
 * Artwork categories accepted by the optional SteamGridDB provider client.
 */
export type SteamGridDbArtworkRole = "portrait_cover" | "landscape_cover" | "hero_banner" | "logo";
export type ArtworkAvailability = "fallback" | "available" | "unavailable";
/**
 * Presentation data for wide and narrow consumers of the same background.
 */
export type ArtworkFraming = {
  narrow: ArtworkFocalPoint;
  version: "v1";
  wide: ArtworkFocalPoint;
};
export type ArtworkSlot = ("cover" | "detail" | "logo") | "landscape";
/**
 * Whether SteamGridDB's own listing still includes a stored image.
 */
export type SteamGridDbListingResult =
  | {
      status: "listed";
    }
  | {
      status: "not_listed";
    }
  | {
      reason: SteamGridDbUnknownReason;
      status: "unknown";
    };
export type SteamGridDbUnknownReason =
  | "incomplete_listing"
  | "too_many_images"
  | "game_not_found"
  | "empty_listing"
  | "request_limit"
  | "check_stopped"
  | "unavailable"
  | "invalid_response";
/**
 * The second signal that confirmed a withdrawal after a first absence.
 */
export type ArtworkWithdrawalSignal = "gone" | "absent_again";
/**
 * The source core resolves for one slot before a client attempts to transport
 * or render it. A client can still display the generated fallback if a
 * resolved image cannot be retrieved, decoded or presented safely.
 */
export type ArtworkResolvedSource =
  | {
      asset_sha256: string;
      kind: "local_import";
      [k: string]: unknown;
    }
  | {
      artwork: IgdbArtwork;
      cache_id: string;
      kind: "igdb_cover";
      [k: string]: unknown;
    }
  | {
      asset: CatalogMediaAsset;
      kind: "catalog_media";
      [k: string]: unknown;
    }
  | {
      kind: "generated_fallback";
      [k: string]: unknown;
    };
export type IgdbArtworkMatch = "port" | "underlying-game";
export type IgdbGameImageKind = "logo" | "artwork" | "screenshot";
export type CatalogMediaRole = "header" | "screenshot" | "logo" | "key_art" | "landscape_cover";
export type CatalogMediaSubject =
  | {
      kind: "port";
      port_id: string;
    }
  | {
      game_id: string;
      kind: "original";
      source_edition_id: string;
    };
/**
 * The version change an automatic snapshot protects.
 */
export type VersionChangeKind = "update" | "activation" | "rollback";
export type BackupRecoveryReview = "legacy_install_and_data_v1";
/**
 * Public reviewed backup actions; persisted manifests remain an implementation detail.
 *
 * ```
 * use portcove_core::{BackupAction, PortcoveService};
 * let action = BackupAction::Restore;
 * let _ = action;
 * ```
 *
 * ```compile_fail,E0432
 * use portcove_core::BackupManifest;
 * ```
 */
export type BackupAction = "restore" | "delete";
export type BackupProblemKind =
  | "missing_manifest"
  | "unreadable_manifest"
  | "malformed_manifest"
  | "identity_mismatch"
  | "unsupported_entry"
  | "recovery_required";
export type ProtectionCollectionState =
  | ("direct_to_managed_data" | "not_initialized" | "inactive" | "external_not_collected" | "unavailable")
  | "selected_for_collection";
export type ProtectionInstallRole = "active" | "previous" | "staged" | "external";
export type InstallationUpdateOwner = "portcove" | "upstream_or_user";
export type BackupInventoryState = "healthy" | "degraded" | "recovery_required";
export type AdapterKind =
  | (
      | "libultraship-portable"
      | "n64-recomp-portable"
      | "staged-source-portable"
      | "referenced-disc"
      | "generated-cache"
      | "upstream-managed-setup"
      | "psx-recomp-managed"
    )
  | "native-portable";
/**
 * Closed upstream profile resolution for managed portable players.
 */
export type ExternalProfilePolicy =
  | "dune-dynasty-allegro-v1"
  | "fheroes2-v1"
  | "openrct2-mac-v1"
  | "recomp-appimage-v1"
  | "openmohaa-unix-v1"
  | "ironwail-linux-v1"
  | "vkquake-linux-v1"
  | "corsixth-linux-v1"
  | "openloco-unix-v1"
  | "jgrpp-linux-v1"
  | "openglad-mac-v1"
  | "z2rs-desktop-v1"
  | "recomp-direct-v1"
  | "doom3-linux-v1"
  | "openjk-unix-v1"
  | "endless-sky-desktop-v1"
  | "openomf-linux-v1"
  | "vcmi-windows-v1";
export type GameSettingsFormat = "json" | "ini";
export type GameSettingType =
  | {
      default: boolean;
      kind: "boolean";
    }
  | {
      default: number;
      kind: "integer";
      maximum: number;
      minimum: number;
      step: number;
    }
  | {
      default: number;
      kind: "number";
      maximum: number;
      minimum: number;
      step: number;
    }
  | {
      choices: GameSettingChoice[];
      default: unknown;
      kind: "enum";
    };
/**
 * How a managed multi-disc runtime accepts a launch-time disc choice.
 */
export type LaunchDiscChoice = "psx-settings-selected";
/**
 * Closed initialization recipes, never catalog-supplied scripts or file contents.
 */
export type ManagedInitialization =
  "tfe-dark-forces-v1.22.420" | "tfe-dark-forces-portable-v1" | "chocolate-family-portable-v1";
/**
 * Preserve complete mod package versions without replacing packaged defaults.
 * This grants neither executable trust nor mod/save compatibility.
 */
export type ModPackagePolicy = "versioned-packages-v1";
/**
 * Exact provider-side scope from a reviewed definition.
 */
export type ModProviderBinding =
  | {
      game_id: number;
      provider: "gamebanana";
    }
  | {
      community: string;
      provider: "thunderstore";
    };
/**
 * The most a declared source may do. The order is meaningful: each level
 * includes the levels before it.
 */
export type ModSourceAuthority = "link_out" | "browse" | "inspect";
/**
 * The typed kinds of mod source. A new kind needs a new named definition
 * feature, so older readers refuse only the definition that uses it.
 */
export type ModSourceKind =
  | {
      kind: "external_portal";
      site: ModPortalSite;
      url: string;
    }
  | {
      engine: QuakeEngine;
      kind: "quaddicted";
    }
  | {
      kind: "mod_db_feed";
      url: string;
    }
  | {
      /**
       * The exact release asset name.
       */
      asset_name: string;
      /**
       * Reviewed per-platform companion files. Required for `inspect`.
       */
      companions?: ModCompanionLayout[];
      kind: "github_release";
      repository: string;
      repository_id: number;
    };
/**
 * Community mod sites that a link-out portal may point to. The host for each
 * site is fixed in Core; a definition cannot choose another host.
 */
export type ModPortalSite = ("nexus_mods" | "mod_io" | "mod_db") | "community_site";
export type QuakeEngine = "vk_quake" | "ironwail";
export type CartridgeBuildRecipe =
  | "yoshis-cookie-nes-cycle-v1.1.0"
  | "dr-mario-nes-cycle-v1.3.0-usa"
  | "advance-wars-gba-source-cb3facb53b6b-usa-rev1"
  | "earthbound-snes-source-fe1155dc26ff-usa"
  | "render96-us-source-48da5c491c8a"
  | "gundam-wing-snes-source-c7aaaa152192-japan-offline"
  | "cvlod-n64-source-cb8548d145a1-ui-lifetime-v1";
/**
 * Catalog-accepted identity for a runtime the player prepares outside Portcove.
 * Portcove never downloads or owns this package through this route.
 */
export type PreparedRuntimeSettingsContract = "tfe-dark-forces-v1.22.420";
/**
 * Who admitted the executable bytes. User selection grants execution intent,
 * never curated package authenticity or ownership of the selected files.
 */
export type ExternalRuntimeTrust = "accepted-package" | "user-selected";
export type PrereleaseRule = "flag" | "markers" | "never";
export type LaunchValue = string | LaunchPathValue;
export type LaunchPath = "install_root" | "user_data" | "source" | "cache";
export type PackageFormat = "zip" | "tar.gz" | "tar.xz" | "7z";
/**
 * Closed handling of runtime-owned host credentials, never a catalog exclusion DSL.
 */
export type RuntimeDataPolicy = "racewave46-v1.0.0-windows" | "version-local-retroachievements-v1";
/**
 * Disc file-system an image is read as.
 */
export type DiscImageFormat = "xdvdfs" | "iso9660";
/**
 * Patch file format applied by the `rom-patch` materialization.
 */
export type RomPatchFormat = "ips" | "bps" | "ups";
export type RuntimeSourceMaterialization =
  | ("n64-big-endian" | "copy" | "gamecube-iso" | "psx-bin-cue" | "psx-raw-set" | "ps2-iso" | "stfs-directory")
  | "regaiden-gbc"
  | "xdvdfs-directory"
  | "iso9660-directory"
  | "rom-patch"
  | "snes-headerless";
export type SupportTier = "stable" | "beta" | "rolling";
/**
 * A declared upstream limitation, checked by Core rather than left to the game.
 */
export type WindowsRuntimePathPolicy = "printable-ascii-max-path" | "relative-file-max-path";
export type CatalogAdmissionMode = "enforced" | "informational";
export type SourceReleasePolicy = "integration-contract-v1";
export type CatalogEvidenceRole =
  "upstream_support" | "byte_identity" | "preservation_crosswalk" | "portcove_qualification";
export type SourceIdentityKind = "file" | "file-set" | "optical-disc" | "multi-disc-set" | "compound";
export type SourceRepresentation = {
  evidence_ids: string[];
  extensions: string[];
  id: string;
  [k: string]: unknown;
} & SourceRepresentation1;
export type SourceRepresentation1 =
  | {
      identities: DigestIdentity[];
      kind: "raw-file";
      [k: string]: unknown;
    }
  | {
      identities: DigestIdentity[];
      kind: "canonical-n64";
      [k: string]: unknown;
    }
  | {
      identities: DigestIdentity[];
      kind: "snes-copier-header-optional";
      [k: string]: unknown;
    }
  | {
      identities: DigestIdentity[];
      kind: "archive-member";
      member_extensions: string[];
      [k: string]: unknown;
    }
  | {
      kind: "file-set";
      members: SourceMemberIdentity[];
      [k: string]: unknown;
    }
  | {
      kind: "relative-file-set";
      members: RelativeSourceMemberIdentity[];
      [k: string]: unknown;
    }
  | {
      identities: DigestIdentity[];
      kind: "gamecube-normalized-iso";
      [k: string]: unknown;
    }
  | {
      identities: DigestIdentity[];
      kind: "optical-track-set";
      track_counts: number[];
      [k: string]: unknown;
    }
  | {
      discs: SourceDiscIdentity[];
      kind: "multi-disc-set";
      [k: string]: unknown;
    }
  | {
      kind: "volume-id";
      track_counts: number[];
      values: string[];
      [k: string]: unknown;
    }
  | {
      kind: "pinned-validator";
      validator_contract_id: string;
      [k: string]: unknown;
    }
  | {
      format: CompoundSourceFormat;
      identities: DigestIdentity[];
      kind: "compound";
      [k: string]: unknown;
    }
  | {
      content_types: string[];
      kind: "stfs-content";
      members: StfsContentMember[];
      package_types: StfsPackageType[];
      title_ids: string[];
      [k: string]: unknown;
    }
  | {
      evidence_gap: string;
      kind: "informational-extension";
      [k: string]: unknown;
    };
export type DigestScope =
  | "original-file"
  | "original-container"
  | "normalized-content"
  | "canonical-n64-big-endian"
  | "snes-headerless-content"
  | "archive-member"
  | "gamecube-normalized-iso"
  | "psx-normalized-track-set"
  | "file-set-member"
  | "disc-set-member";
export type CompoundSourceFormat = "stfs-live";
/**
 * The STFS container magic: `LIVE` or `PIRS`. `CON` is not read yet.
 */
export type StfsPackageType = "live" | "pirs";
/**
 * How far a download hold reaches for one listing on this device.
 */
export type DownloadHoldExtent = "listing" | "platform" | "reviewed-packages-only" | "releases" | "packages";
/**
 * Why the upstream listing download is not this host's route. Each one leaves
 * existing-installation registration and every installed copy unchanged.
 */
export type CatalogDownloadRefusal = "managed-route";
export type ListingPopularityProvider = "github";
export type ListingPopularityStatus = "observed" | "unavailable" | "held";
export type RestrictionEffect = "hold" | "permit";
/**
 * Removal, rollback and backup are deliberately absent: a restriction never
 * blocks removing or recovering the player's own state.
 */
export type RestrictedOperation =
  "download" | "install" | "update" | "adopt" | "activate" | "prepare" | "register-external" | "launch";
/**
 * Descriptive condition for reconsidering a decision. Never evaluated.
 */
export type ReconsiderCondition =
  | "attributable-grant"
  | "clean-upstream-package"
  | "owned-input-preparation"
  | "publisher-checksum"
  | "reviewed-successor-release"
  | "upstream-route-change"
  | "owner-review";
export type RestrictedComponent =
  | {
      kind: "bundled-runtime";
      platform: Platform;
    }
  | {
      id: string;
      kind: "tool-artifact";
    };
export type ListingObservationStatus = "complete" | "incomplete" | "unavailable" | "failed";
export type CatalogFallbackCode =
  | "unknown"
  | "replay_floor"
  | "untrusted_key"
  | "signature_invalid"
  | "invalid_validity"
  | "selected_definition_unavailable"
  | "listing_directory_unavailable";
export type CatalogOrigin = "embedded" | "signed_active" | "signed_previous" | "definition_selected";
export type CatalogUpdateSource =
  | {
      kind: "file";
      value: string;
      [k: string]: unknown;
    }
  | {
      kind: "https";
      value: string;
      [k: string]: unknown;
    };
export type DatReferenceState = ("missing" | "unreadable") | "ready" | "changed";
export type DefinitionCapabilityOutcome = "supported" | "unsupported_template" | "unsupported_version";
export type DefinitionRefreshDisposition = "revoked" | "selected" | "ineligible";
export type DestinationArtworkRole = "portrait_cover" | "landscape_cover" | "hero_banner";
export type DestinationArtworkSlot = "cover" | "detail" | "landscape";
export type DestinationArtworkContent =
  | {
      asset: LocalArtworkAsset;
      availability: "available";
    }
  | {
      availability: "unavailable";
      reason: DestinationArtworkUnavailableReason;
    };
export type DestinationArtworkUnavailableReason =
  ("no_local_original" | "selected_original_unavailable") | "role_not_provided" | "selected_image_not_wide";
export type DestinationArtworkSource =
  | {
      asset: LocalArtworkAsset;
      kind: "local_import";
    }
  | {
      artwork: IgdbArtwork;
      kind: "catalog_default";
    }
  | {
      kind: "generated_fallback";
    }
  | {
      kind: "unassigned_role";
    };
export type HostToolSource = "environment" | "saved" | "discovery";
export type HostToolState = "available" | "missing" | "misconfigured" | "unsupported";
export type RepairItemKind =
  | "malformed_journal"
  | "retained_preparation"
  | "partial_operation"
  | "cleanup_pending"
  | "orphaned_final_directory"
  | "missing_registered_path"
  | "degraded_backup"
  | "backup_recovery_required";
export type JournalValidationStage =
  "columns" | "kind" | "phase" | "payload" | "family" | "acquisition" | "acquisition_inventory";
/**
 * A condition attached to advice, separate from operation readiness.
 */
export type RecommendationCondition = {
  kind: "requires-original-files";
  source_profile_id: string;
  [k: string]: unknown;
};
export type RecommendationDimension = "gameplay" | "stability" | "performance" | "controls" | "setup" | "maintenance";
export type RecommendationDimensionState = "known" | "unknown" | "not-applicable" | "conflicting";
export type RecommendationEvidenceDisposition =
  "current" | "historical-scope" | "future-observation" | "unsupported-observation-kind" | "superseded" | "invalid";
export type RecommendationClaim =
  | {
      kind: "rating";
      value: number;
      [k: string]: unknown;
    }
  | {
      kind: "unknown";
      [k: string]: unknown;
    }
  | {
      kind: "not-applicable";
      [k: string]: unknown;
    };
export type RecommendationEvidenceKind =
  | "upstream-declared"
  | "artifact-inspected"
  | "setup-observed"
  | "launch-observed"
  | "gameplay-observed"
  | "performance-observed"
  | "maintenance-observed";
export type RecommendationOperationEligibility =
  | {
      kind: "allowed";
      [k: string]: unknown;
    }
  | {
      kind: "unknown";
      reason: string;
      [k: string]: unknown;
    }
  | {
      kind: "held";
      reason: string;
      [k: string]: unknown;
    }
  | {
      kind: "awaiting-original-files";
      reason: string;
      source_profile_ids: string[];
      [k: string]: unknown;
    };
export type RecommendationReason =
  | "different-game-or-edition"
  | "different-platform-or-environment"
  | "source-not-selected"
  | "operation-unknown"
  | "operation-held"
  | "requirement-unknown"
  | "requirement-unsupported"
  | "invalid-evidence"
  | "conflicting-evidence"
  | "critical-regression"
  | "insufficient-coverage"
  | "gameplay-unobserved"
  | "stability-unobserved"
  | "gameplay-below-default-floor"
  | "stability-below-default-floor"
  | "materially-worse-playing-experience";
export type RecommendationRequirement = "satisfied" | "unknown" | "unsupported";
export type PortRecommendationStatus =
  | "recommended-starting-point"
  | "comparable-alternatives"
  | "assessed-single-candidate"
  | "insufficient-evidence"
  | "no-suitable-candidate";
export type ComparisonReleaseState =
  "catalog-pinned" | "provider-resolved" | "collection-failed" | "definition-changed" | "unobserved" | "not-offered";
export type RecommendationMetadataState = "available" | "missing" | "invalid" | "unsupported-version";
export type GameFileRouteKind = "managed_install" | "external_registration" | "managed_launch" | "external_launch";
export type GameFileQueryReason =
  | "complete_compatible_observation"
  | "no_connected_registration"
  | "explicit_empty_requirements"
  | "observation_unavailable"
  | "observation_stale"
  | "source_needs_checking"
  | "storage_absence_unconfirmed"
  | "identity_not_admitted"
  | "contract_not_reviewed"
  | "variant_not_supported"
  | "release_not_bound"
  | "route_not_offered"
  | "profile_context_changed";
export type GameFileQueryState =
  "files_available" | "files_missing" | "needs_checking" | "no_files_required" | "unavailable_context";
export type GameFileRootAvailability = "available" | "unavailable";
export type OutputGameFileRoots = GameFileRoot[];
export type SourceDigestAlgorithm = "sha1" | "sha256" | "crc32";
export type SourceComponentKind = "file_set_member" | "optical_disc";
export type SourceValidatorResult = "not_run" | "passed" | "failed" | "missing_tool";
export type GameFileScanMatchKind = "exact" | "preliminary";
export type OutputGameFileScanSnapshot = GameFileScanSnapshot | null;
export type GameFileScanFreshness = "inputs_match" | "inputs_changed";
export type SourceDiscoveryLimit = "entries" | "depth" | "file_size" | "hash_bytes" | "candidates";
export type InstallPlanAction = "already_active" | "use_staged" | "reuse_retained" | "blocked_unverified" | "download";
export type RuntimeHostCheck = "checked" | "not_windows";
export type RuntimeInspection = "complete" | "partial" | "not_windows_program" | "unreadable";
export type WindowsArchitecture = "x86" | "x64" | "arm64";
export type RuntimePresence = "present" | "missing" | "unknown";
export type WindowsRuntime =
  | ("visual_cpp_2013" | "visual_cpp_2012" | "visual_cpp_2010")
  | "visual_cpp_2015_or_later"
  | "directx_june_2010"
  | "dotnet";
export type SourceRequirementRole = "game_source" | "bios";
export type GameSettingChange =
  | {
      action: "set";
      value: unknown;
    }
  | {
      action: "reset";
    };
/**
 * How far `UpdateReleaseNotes::entries` reaches toward the installed version.
 */
export type UpdateReleaseNotesCoverage =
  "complete" | "shortened" | "installed_not_listed" | "installed_newer" | "rolling_release" | "unavailable";
export type GithubAuthSource = "anonymous" | "environment" | "credential_store";
export type GithubDeviceLoginState = "pending" | "complete";
/**
 * How current an observation is. A confirmed empty result is `Fresh`; an outage
 * that falls back to earlier data is `Stale`, never an empty list.
 */
export type ProviderFreshness = "fresh" | "revalidated" | "stale";
/**
 * What the package would run on the player's machine if enabled.
 */
export type RecompExecution = "recompiled_code" | "native_libraries" | "external_code";
export type RecompModHold = "other_game" | "executable_content" | "host_executable_files";
export type HostToolProbeState =
  | "missing"
  | "invalid"
  | "blocked"
  | "timed_out"
  | "excessive_output"
  | "failed_probe"
  | "incompatible_version"
  | "cancelled"
  | "success";
/**
 * Why one installation generation is kept. Generations without holds are
 * superseded, unreferenced, Portcove-owned folders with no player files.
 */
export type InstallationGenerationHold =
  | "active"
  | "previous"
  | "staged"
  | "setup_reference"
  | "recovery_offer"
  | "selected_setup"
  | "carry_pending"
  | "lifecycle_work_pending"
  | "launch_session"
  | "setup_switch_pending"
  | "file_preservation_pending"
  | "reclamation_pending"
  | "not_portcove_owned"
  | "player_files_present"
  | "recovery_data_present"
  | "unclassified_contents"
  | "missing";
export type JakModsBuildStatus = "available" | "unavailable" | "unknown" | "external";
export type JakModsProjectKind = "open_goal_build" | "external";
export type OutputLaunchRequest = LaunchSessionView | null;
export type LaunchSessionOutcome = "succeeded" | "failed" | "cancelled";
export type LaunchSessionPhase = "preparing" | "spawning" | "running" | "collecting" | "recovering";
export type LauncherAppsRootOrigin = "settings" | "default" | "override" | "unresolved";
export type LauncherEntryStatus =
  | "ready-to-review"
  | "ambiguous"
  | "not-in-catalog"
  | "unrecognized-files"
  | "adoption-unsupported"
  | "not-installed"
  | "unsafe-path"
  | "duplicate";
export type LauncherKind = "github-launcher" | "quiver";
export type LibraryContentKind =
  "application_versions" | "user_data" | "source_inbox" | "backups" | "toolchains" | "local_artwork";
export type LibraryMembershipOrigin = "game_file_discovery" | "manual";
/**
 * How a profile follows newer eligible releases. Stored as intent; unattended
 * application is owned by the provider/standing-policy work, not this module.
 */
export type ProfileUpdatePolicy = "keep_current" | "review_updates" | "automatic_eligible";
export type LibraryRecoveryExclusion =
  | "external_installations"
  | "external_originals_and_bios"
  | "external_saves"
  | "unknown_save_locations"
  | "host_credentials";
export type LibrarySelectionSource = "invocation" | "saved" | "platform_default";
/**
 * Why a manifest generation was not adopted (design 3.6 step 8). The stored
 * listing state and every floor are unchanged by each of these.
 */
export type ListingManifestFailure = "incomplete" | "verification" | "unsupported" | "update_required" | "deadline";
export type ListingAction = "attach-existing" | "relink-existing" | "launch" | "remove-registration";
export type AdvisoryApplicability = "current-route" | "historical" | "context-required";
export type CapabilityFeature =
  | "setup"
  | "original-files"
  | "launch"
  | "updates"
  | "settings"
  | "backup"
  | "restore"
  | "previous-version"
  | "gameplay"
  | "controls"
  | "audio"
  | "performance"
  | "save-compatibility";
/**
 * What the selected upstream entry point does, separately from Portcove's launch action.
 */
export type LaunchEntryBehavior = "starts-game-directly" | "opens-project-launcher" | "asks-for-game-files" | "unknown";
export type PendingSetupState = "downloaded" | "attention-required";
export type PendingSetupStageKind =
  "artifact-obtained" | "upstream-setup-opened" | "final-selected" | "registration-reviewed" | "invalidated";
export type OutputListingStatuses = PortListingStatus[];
/**
 * A read-only provider browser Core can run for a portal.
 */
export type ExternalModBrowser = "quaddicted" | "mod_db_feed" | "provider_catalog";
/**
 * The site family a portal belongs to, for its link label.
 */
export type ExternalModSite = "nexus_mods" | "mod_io" | "mod_db" | "quaddicted" | "community_site";
/**
 * `Present` is limited to ordinary setup metadata previews; it does not
 * establish current immutable payload integrity. Strict inspection uses `Verified`.
 */
export type RetainedBuildAvailability = "verified" | "present" | "missing" | "changed" | "held" | "unavailable";
export type OriginalAvailability = "verified" | "missing" | "changed";
/**
 * What one standing pass did about one installed provider file.
 */
export type ProviderAutoUpdateOutcome =
  | {
      file_id: string;
      outcome: "applied";
      revision: number;
      [k: string]: unknown;
    }
  | {
      outcome: "held";
      reason: string;
      [k: string]: unknown;
    }
  | {
      outcome: "deferred";
      reason: string;
      [k: string]: unknown;
    }
  | {
      outcome: "unavailable";
      reason: string;
      [k: string]: unknown;
    };
export type OfficialCatalogAutomaticOutcome =
  "turned_off" | "not_configured" | "already_running" | "unavailable" | "refreshed";
export type DefinitionDeliveryServing =
  | "verified"
  | "not_served"
  | "incomplete"
  | "unreachable"
  | "expired"
  | "verification_failed"
  | "requires_newer_portcove"
  | "not_configured";
/**
 * Versioned best-effort progress envelope. Durable activity history remains
 * authoritative after reconnect or restart.
 */
export type OutputOperationEvent = {
  operation: string;
  operation_id: string;
  parent_operation_id: string | null;
  schema_version: number;
  sequence: number;
  target: OperationTarget | null;
  timestamp_ms: number;
  [k: string]: unknown;
} & OutputOperationEvent1;
export type OutputOperationEvent1 =
  | {
      type: "started";
      [k: string]: unknown;
    }
  | {
      path: string;
      profile_id: string;
      sha256: string;
      size: number;
      type: "source_candidate";
      [k: string]: unknown;
    }
  | {
      completed: number;
      phase: string;
      /**
       * Stable producer identity, independent of translated display wording.
       */
      phase_id?: string | null;
      total: number | null;
      type: "progress";
      /**
       * Absent on older producers; clients must not infer it from phase text.
       */
      unit?: ProgressUnit | null;
      [k: string]: unknown;
    }
  | {
      level: string;
      message: string;
      type: "message";
      [k: string]: unknown;
    }
  | {
      result: OperationResult;
      type: "finished";
      [k: string]: unknown;
    };
export type ProgressUnit = "bytes" | "items" | "ports" | "indeterminate";
export type OperationResult = "succeeded" | "failed" | "cancelled";
export type OutputDestinationAvailability = "available" | "full" | "unavailable";
export type OutputDestinationOwnership =
  | "library_default"
  | "unclaimed"
  | "owned_by_port"
  | "owned_by_another_port"
  | "unrelated_content"
  | "invalid"
  | "unknown";
/**
 * Verified bytes the setup folder retains.
 */
export type RetainedSetupBytes =
  | {
      file: string;
      kind: "package";
      sha256: string;
      size: number;
    }
  | {
      archive_sha256: string;
      kind: "extracted";
    };
/**
 * Where a fact came from, highest precedence first.
 */
export type FactSource =
  | {
      document: string;
      kind: "release-metadata";
    }
  | {
      archive_sha256: string;
      kind: "exact-release-structured";
      shape_version: number;
    }
  | {
      kind: "provider-cross-reference";
      provider: string;
      reference: string;
    }
  | {
      extractor: string;
      kind: "family-extractor";
      version: number;
    }
  | {
      kind: "stable-declaration";
    }
  | {
      kind: "filename-suggestion";
      rule_version: number;
    };
export type PendingSetupStage =
  | {
      stage: "artifact-obtained";
    }
  | {
      handoff: UpstreamSetupHandoff;
      opened_at: string;
      stage: "upstream-setup-opened";
    }
  | {
      selection: SelectedSetupResult;
      stage: "final-selected";
    }
  | {
      preview_sha256: string;
      selection: SelectedSetupResult;
      stage: "registration-reviewed";
    }
  | {
      previous: PendingSetupStageKind;
      reason: PendingSetupInvalidation;
      stage: "invalidated";
    };
/**
 * What the player opened. Portcove never runs the upstream installer itself
 * from a pending setup.
 */
export type UpstreamSetupHandoff =
  | {
      kind: "folder";
    }
  | {
      kind: "guide";
      url: string;
    };
/**
 * A fact that makes this setup route itself invalid. A newer upstream
 * release is not one; Core reports it as a notice instead.
 */
export type PendingSetupInvalidation =
  | {
      current_source_url: string;
      kind: "source-changed";
    }
  | {
      kind: "definition-changed";
    }
  | {
      explanation: string;
      kind: "restriction-holds";
    }
  | {
      current_role: ArtifactRole;
      kind: "artifact-role-changed";
    }
  | {
      kind: "retained-bytes-changed";
    };
/**
 * What an artifact is. Only [`ArtifactRole::DesktopGameRuntime`] may become a
 * launch target.
 */
export type ArtifactRole =
  | "desktop-game-runtime"
  | "desktop-game-data"
  | "dedicated-server"
  | "builder"
  | "installer"
  | "importer"
  | "compiler"
  | "dev-tool"
  | "original-game-input"
  | "mobile-package"
  | "console-output"
  | "documentation"
  | "source-archive"
  | "integrity-metadata"
  | "debug-symbols"
  | "unknown";
export type OutputPendingSetups = PendingSetupRecord[];
/**
 * Why an export or import cannot proceed as reviewed.
 */
export type PortableSaveBlocker =
  | "unqualified"
  | "not-installed"
  | "unsupported-version"
  | "unsupported-platform"
  | "version-mismatch"
  | "different-game"
  | "busy"
  | "no-portable-progress"
  | "conflict-needs-choice"
  | "already-current";
/**
 * Role of one entry in a canonical player-data root.
 */
export type PersistentDataRole =
  | "mods"
  | "portable-progress"
  | "device-configuration"
  | "generated-content"
  | "original-derived"
  | "local-player-data"
  | "portcove-metadata"
  | "unknown";
export type PortableSaveFileEffect = ("add" | "replace" | "unchanged") | "remove" | "keep-local";
/**
 * How incoming progress relates to this device's progress, by content only.
 */
export type PortableSaveRelation = ("no-local-progress" | "already-current") | "continues" | "diverged";
export type RecipeModSettingValue = number | string;
export type ProfileRecoveryProgress = "keep_current";
/**
 * Why a provider's eligibility flag could not be determined.
 */
export type ProviderStatusUnknown = "omitted" | "null" | "malformed";
export type ProviderUpdateState = "current" | "newer_files" | "installed_file_removed" | "unavailable";
export type QuaddictedEngineCompatibility = "unverified" | "declares_another_required_engine";
export type RecipeInputStatus = "available" | "acquirable" | "unavailable";
/**
 * One documented outcome in the assessed scope, not a universal judgment about a project.
 */
export type RecommendationOutcome =
  | {
      dimension: "gameplay";
      outcome: GameplayOutcome;
    }
  | {
      dimension: "stability";
      outcome: StabilityOutcome;
    }
  | {
      dimension: "performance";
      outcome: PerformanceOutcome;
    }
  | {
      dimension: "controls";
      outcome: ControlsOutcome;
    }
  | {
      dimension: "setup";
      outcome: SetupOutcome;
    }
  | {
      dimension: "maintenance";
      outcome: MaintenanceOutcome;
    }
  | {
      dimension: "unknown";
      outcome: RecommendationDimension;
    }
  | {
      dimension: "not-applicable";
      outcome: RecommendationDimension;
    };
export type GameplayOutcome =
  | "cannot-play"
  | "required-content-missing"
  | "progression-defects"
  | "main-loop-with-limitations"
  | "progression-with-minor-defects"
  | "assessed-scope-complete";
export type StabilityOutcome =
  | "destructive-or-unusable"
  | "frequent-crashes-or-save-failures"
  | "material-reliability-gaps"
  | "repeatable-play-and-save-with-limitations"
  | "repeated-reliable-sessions"
  | "assessed-lifecycle-and-recovery-reliable";
export type PerformanceOutcome =
  | "unusable"
  | "severe-interruption"
  | "material-pacing-problems"
  | "playable-within-measured-limits"
  | "consistent-measured-performance"
  | "assessed-target-met";
export type ControlsOutcome =
  | "required-interaction-unusable"
  | "major-interaction-gaps"
  | "material-control-limitations"
  | "assessed-interaction-with-limitations"
  | "useful-controls-and-accessibility"
  | "assessed-interaction-goals-met";
export type SetupOutcome =
  | "cannot-complete"
  | "unrecoverable-problems"
  | "manual-or-recovery-limitations"
  | "repeatable-setup-with-limitations"
  | "repeatable-setup-verification-and-update"
  | "assessed-setup-update-and-recovery-goals-met";
export type MaintenanceOutcome =
  | "explicit-abandonment"
  | "unresolved-continuity-failure"
  | "stated-continuity-limits"
  | "attributable-continuity-with-limitations"
  | "demonstrated-regression-handling"
  | "demonstrated-continuity-and-succession";
export type ReconcileAction = "up_to_date" | "notify" | "staged" | "activated";
/**
 * Why an offered recovery build stopped being offered.
 */
export type RetainedBuildRetirementReason = "retention_policy" | "player";
export type OutputRuntimePrerequisiteReport = RuntimePrerequisiteReport | null;
/**
 * What the player can usefully do next with a selected save folder.
 */
export type SaveFolderNextStep =
  "up-to-date" | "unavailable" | "blocked" | "incomplete" | "push" | "pull" | "choose-progress";
export type SourceImportMode = "copy" | "move" | "use_current_location";
export type SourceImportOutcome =
  "copied" | "moved" | "reused_existing" | "registered_current_location" | "copied_original_retained";
export type SourceInboxResolutionState =
  "registered" | "exact_match" | "approval_required" | "unresolved" | "conflict" | "incomplete";
export type SourceReuseCompatibility = "listed_identity" | "potential" | "incompatible" | "unavailable";
export type OutputSteamgriddbCandidates = SteamGridDbCandidate[];
export type OutputSteamgriddbGames = SteamGridDbGame[];
/**
 * What SteamGridDB's image server answered for the stored source URL, without the key.
 */
export type SteamGridDbSourceStatus = "not_checked" | "served" | "gone" | "unknown";
/**
 * Why a check ended before every group was read.
 */
export type SteamGridDbCheckStop =
  | {
      reason: "rate_limited";
      retry_after_seconds: number | null;
    }
  | {
      reason: "key_rejected";
    }
  | {
      reason: "unavailable";
    }
  | {
      reason: "time_limit";
    }
  | {
      reason: "cancelled";
    };
export type GameStore = "steam" | "gog" | "epic";
export type Coverage =
  | {
      kind: "complete";
    }
  | {
      kind: "partial";
      next_cursor: string | null;
    }
  | {
      kind: "unavailable";
    }
  | {
      kind: "failed";
    };
/**
 * Typed reasons a route holds an artifact or release.
 */
export type RouteHold = "wrong-role" | "wrong-host" | "contradictory-role" | "incomplete-coverage";
export type TargetArch = "x86-64" | "aarch64" | "x86" | "universal" | "unknown";
export type TargetOs = "windows" | "linux" | "macos" | "android" | "ios" | "console" | "web" | "unknown";
export type OutputDesktopAdoptionBatchResult = AdoptionBatchResult | null;
/**
 * The application release feed a player follows. Beta is the default; Preview
 * is an opt-in feed that receives builds before Beta.
 */
export type ApplicationUpdateChannel = "beta" | "preview";
export type OutputDesktopApplicationUpdateProgress =
  | {
      downloaded_bytes: number;
      phase: "downloading";
      total_bytes: number | null;
      [k: string]: unknown;
    }
  | {
      phase: "installing";
      [k: string]: unknown;
    };
export type AutomaticUpdateCheckOutcome = "turned_off" | "already_running" | "nothing_due" | "checked";
export type OutputDesktopAutomaticSnapshotsEnabled = boolean;
export type OutputDesktopDatReferenceStatuses = DatReferenceStatus[];
export type InstallBatchItemState = ("queued" | "running" | "failed" | "cancelled") | "ready" | "held" | "interrupted";
/**
 * Why unattended work stopped for now.
 */
export type TemporaryCause =
  | "network"
  | "rate_limited"
  | "server_unavailable"
  | "storage_full"
  | "game_busy"
  | "file_in_use"
  | "time_budget"
  | "inventory_incomplete"
  | "interrupted"
  | "clean_stop";
export type OutputDesktopInstallBatches = InstallBatchRecord[];
export type LibraryMembershipOutcomeKind = "added" | "already_saved" | "already_in_library";
export type OutputDesktopLibraryMembershipOutcomes = LibraryMembershipOutcome[];
export type OutputDesktopLibraryMemberships = LibraryMembership[];
export type InstallationContext =
  | {
      installation_id: string;
      kind: "managed";
    }
  | {
      installation_id: string;
      kind: "external";
    };
/**
 * The files recognized during a read-only library selection check.
 */
export type LibrarySelectionContents =
  "empty_directory" | "existing_database" | "recovery_records" | "new_default_directory";
export type LibrarySelectionEffect = "keep" | "change_startup" | "open";
export type PortIntentMode = "discover_only" | "notify" | "set_up_when_ready" | "ignored";
export type PortReadiness =
  | {
      install_id: string;
      /**
       * The installed game's maintenance state under its own update policy.
       */
      maintenance?: PortMaintenance | null;
      state: "installed";
      [k: string]: unknown;
    }
  | {
      plan_sha256: string;
      state: "ready";
      version: string;
      [k: string]: unknown;
    }
  | {
      reason: string;
      state: "waiting";
      [k: string]: unknown;
    };
export type OutputDesktopPortIntents = PortIntent[];
export type OutputDesktopRootSetupConsent = RootSetupConsent | null;
export type RootSetupEnrollment = "existing_and_future" | "future_only";
export type OutputDesktopRootSetupConsents = RootSetupConsent[];
/**
 * What one standing pass did about one installed provider file.
 */
export type ProviderAutoUpdate = {
  /**
   * The setup's packages from the provider file this outcome is about; empty
   * when the whole setup could not be checked.
   */
  native_ids: string[];
  port_id: string;
  profile_id: string;
  profile_name: string;
  [k: string]: unknown;
} & ProviderAutoUpdate1;
export type ProviderAutoUpdate1 =
  | {
      file_id: string;
      outcome: "applied";
      revision: number;
      [k: string]: unknown;
    }
  | {
      outcome: "held";
      reason: string;
      [k: string]: unknown;
    }
  | {
      outcome: "deferred";
      reason: string;
      [k: string]: unknown;
    }
  | {
      outcome: "unavailable";
      reason: string;
      [k: string]: unknown;
    };
export type SteamArtworkRoleAction =
  "write" | "replace" | "preserve" | "unchanged" | "unavailable" | "remove" | "preserve_modified" | "absent";
/**
 * Separate reviewed Steam artwork action for one owned shortcut.
 */
export type SteamArtworkOperation =
  | {
      kind: "update";
      replace_existing: boolean;
      [k: string]: unknown;
    }
  | {
      kind: "remove_owned";
      [k: string]: unknown;
    }
  | {
      kind: "remove_owned_role";
      role: DestinationArtworkRole;
      [k: string]: unknown;
    };
export type SteamClientState = "closed" | "running" | "unknown";
export type SteamEntryChangeKind = "add" | "repair" | "remove" | "unchanged";
export type SteamEntryOperation = "add_or_repair" | "remove";
export type OutputDesktopSteamProfiles = string[];
export type SupportBundleScope = "bounded_recent_diagnostics";
export type SupportBundleSectionKind = "startup" | "doctor" | "activities" | "activity_capture" | "runtime_log";
export type SupportBundleProvenance =
  | "desktop_startup"
  | "library_doctor_snapshot"
  | "activity_history"
  | "activity_diagnostics"
  | "desktop_runtime_log"
  | "host_runtime_log";
export type SupportBundleReason =
  | "unavailable"
  | "read_failed"
  | "invalid_record"
  | "unsafe_file"
  | "section_limit"
  | "total_limit"
  | "record_limit"
  | "deadline"
  | "incomplete_record"
  | "capture_incomplete"
  | "capture_truncated"
  | "capture_not_collected"
  | "bounded_snapshot";
export type SupportBundleSectionStatus = "included" | "partial" | "omitted";

export interface TransportOutputs {
  about: OutputAbout;
  activity: ActivityFeed;
  activity_diagnostic: OutputActivityDiagnostic;
  adoption_batch_preview: OutputAdoptionBatchPreview;
  adoption_batch_result: AdoptionBatchResult;
  adoption_preview: AdoptionPreview;
  api_response_port_status: OutputApiResponsePortStatus;
  artwork_assets: OutputArtworkAssets;
  artwork_cache_clear: OutputArtworkCacheClear;
  artwork_state: OutputArtworkState;
  artwork_thumbnail: OutputArtworkThumbnail;
  backup: BackupRecord;
  backup_action_preview: BackupActionPreview;
  backup_inventory: OutputBackupInventory;
  cancellation_phase: CancellationPhase;
  cancellation_state: CancellationState;
  capabilities: OutputCapabilities;
  catalog: CatalogDocument;
  catalog_download_candidates: OutputCatalogDownloadCandidates;
  catalog_download_preview: OutputCatalogDownloadPreview;
  catalog_download_request: CatalogDownloadRequest;
  catalog_listings: CatalogListingDocument;
  catalog_provenance: CatalogProvenance;
  catalog_status: OutputCatalogStatus;
  catalog_trust_key: CatalogTrustKey;
  catalog_update_plan: OutputCatalogUpdatePlan;
  catalog_update_source: CatalogUpdateSource;
  check_batch_outcome: OutputCheckBatchOutcome;
  dat_reference_status: DatReferenceStatus;
  definition_authority_provisioning: OutputDefinitionAuthorityProvisioning;
  definition_authority_review: DefinitionAuthorityReview;
  definition_capability_report: OutputDefinitionCapabilityReport;
  definition_capability_request: OutputDefinitionCapabilityRequest;
  definition_refresh: OutputDefinitionRefresh;
  destination_artwork_bytes: OutputDestinationArtworkBytes;
  destination_artwork_handoff: DestinationArtworkHandoff;
  doctor: OutputDoctor;
  exact_release_review: OutputExactReleaseReview;
  external_runtime_preview: ExternalRuntimePreview;
  external_runtime_record: ExternalRuntimeRecord;
  external_runtime_relink_preview: OutputExternalRuntimeRelinkPreview;
  external_runtime_removal_preview: OutputExternalRuntimeRemovalPreview;
  game_comparison: OutputGameComparison;
  game_comparison_request: OutputGameComparisonRequest;
  game_file_query_request: OutputGameFileQueryRequest;
  game_file_query_snapshot: OutputGameFileQuerySnapshot;
  game_file_roots: OutputGameFileRoots;
  game_file_scan_match_page: OutputGameFileScanMatchPage;
  game_file_scan_match_query: OutputGameFileScanMatchQuery;
  game_file_scan_snapshot: OutputGameFileScanSnapshot;
  game_install_plan: GameInstallPlan;
  game_setting_change: GameSettingChange;
  game_setting_review: OutputGameSettingReview;
  game_settings_change_set_review: OutputGameSettingsChangeSetReview;
  game_settings_change_set_view: OutputGameSettingsChangeSetView;
  game_settings_contract: GameSettingsContract;
  game_settings_edit: GameSettingsEdit;
  game_settings_view: GameSettingsView;
  game_update_acquisition: GameUpdateAcquisition;
  game_update_plan: OutputGameUpdatePlan;
  ghostship_recovery_plan: OutputGhostshipRecoveryPlan;
  ghostship_recovery_result: OutputGhostshipRecoveryResult;
  github_auth_status: GithubAuthStatus;
  github_device_login: OutputGithubDeviceLogin;
  github_device_login_result: OutputGithubDeviceLoginResult;
  github_mod_catalog: OutputGithubModCatalog;
  github_mod_compound_review: OutputGithubModCompoundReview;
  host_tool_probe_result: OutputHostToolProbeResult;
  host_tool_status: HostToolStatus;
  install_plan: InstallPlan;
  installation_generation_inventory: InstallationGenerationInventory;
  installation_reclamation_abandonment: OutputInstallationReclamationAbandonment;
  installation_reclamation_plan: OutputInstallationReclamationPlan;
  installation_reclamation_result: OutputInstallationReclamationResult;
  jakmods_catalog: OutputJakmodsCatalog;
  launch_request: OutputLaunchRequest;
  launcher_library_inventory: OutputLauncherLibraryInventory;
  library_identity: LibraryIdentity;
  library_import_plan: OutputLibraryImportPlan;
  library_import_result: OutputLibraryImportResult;
  library_metadata: LibraryMetadata;
  library_metadata_file: LibraryMetadataFile;
  library_move_plan: OutputLibraryMovePlan;
  library_move_result: OutputLibraryMoveResult;
  library_recovery_bundle: LibraryRecoveryBundle;
  library_recovery_bundle_plan: OutputLibraryRecoveryBundlePlan;
  library_recovery_restore_plan: OutputLibraryRecoveryRestorePlan;
  library_selection: LibrarySelection;
  listing_delivery_status: ListingDeliveryStatus;
  listing_statuses: OutputListingStatuses;
  live_mods: LiveMods;
  local_mod_package_plan: OutputLocalModPackagePlan;
  managed_route_change_preview: OutputManagedRouteChangePreview;
  managed_route_change_result: OutputManagedRouteChangeResult;
  mod_code_review: OutputModCodeReview;
  mod_file_preservation_plan: ModFilePreservationPlan;
  mod_file_preservation_result: OutputModFilePreservationResult;
  mod_portals_view: OutputModPortalsView;
  mod_setup_draft_preview: OutputModSetupDraftPreview;
  mod_setups_view: OutputModSetupsView;
  moddb_file_notices: OutputModdbFileNotices;
  official_catalog_automatic_refresh: OutputOfficialCatalogAutomaticRefresh;
  official_catalog_review: OfficialCatalogReview;
  official_catalog_setup: OutputOfficialCatalogSetup;
  operation_event: OutputOperationEvent;
  output_destination_preview: OutputOutputDestinationPreview;
  output_relocation_plan: OutputOutputRelocationPlan;
  output_relocation_result: OutputOutputRelocationResult;
  output_relocation_status: OutputOutputRelocationStatus;
  pending_setups: OutputPendingSetups;
  port: PortDefinition;
  port_capability_report: PortCapabilityReport;
  port_output_location: PortOutputLocation;
  port_paths: OutputPortPaths;
  port_removal_preview: OutputPortRemovalPreview;
  portable_save_export_preview: OutputPortableSaveExportPreview;
  portable_save_export_result: OutputPortableSaveExportResult;
  portable_save_import_preview: OutputPortableSaveImportPreview;
  portable_save_import_result: OutputPortableSaveImportResult;
  preparation_cleanup_preview: OutputPreparationCleanupPreview;
  preparation_options: PreparationOptions;
  preparation_plan: OutputPreparationPlan;
  profile_inventory: ProfileInventory;
  profile_original_instance: ProfileOriginalInstance;
  profile_original_review: OutputProfileOriginalReview;
  profile_recipe: ProfileRecipe;
  profile_recovery_plan: OutputProfileRecoveryPlan;
  profile_revision: ProfileRevision;
  provider_browse_page: OutputProviderBrowsePage;
  provider_catalog: OutputProviderCatalog;
  provider_install_plan: ProviderInstallPlan;
  provider_project_view: OutputProviderProjectView;
  provider_update_observation: OutputProviderUpdateObservation;
  quaddicted_catalog: OutputQuaddictedCatalog;
  recipe_acquisition_plan: OutputRecipeAcquisitionPlan;
  recipe_import_plan: RecipeImportPlan;
  recommendation_metadata: OutputRecommendationMetadata;
  reconcile_batch_outcome: OutputReconcileBatchOutcome;
  reconcile_result: ReconcileResult;
  restore_result: OutputRestoreResult;
  retained_build_binding_preview: OutputRetainedBuildBindingPreview;
  retained_build_inventory: OutputRetainedBuildInventory;
  retained_build_reference: RetainedBuildReference;
  retained_build_removal_preview: OutputRetainedBuildRemovalPreview;
  retained_build_resolution: RetainedBuildResolution;
  retained_build_retirement_preview: OutputRetainedBuildRetirementPreview;
  runtime_prerequisite_report: OutputRuntimePrerequisiteReport;
  save_folder_push_result: OutputSaveFolderPushResult;
  save_folder_status: OutputSaveFolderStatus;
  setup_launch_targets: OutputSetupLaunchTargets;
  signed_catalog_envelope: OutputSignedCatalogEnvelope;
  signed_catalog_payload: OutputSignedCatalogPayload;
  source: SourceRecord;
  source_assessment: SourceAssessment;
  source_batch_outcome: OutputSourceBatchOutcome;
  source_catalog: SourceCatalog;
  source_discovery_issue: SourceDiscoveryIssue;
  source_discovery_limit: SourceDiscoveryLimit;
  source_discovery_limits: SourceDiscoveryLimits;
  source_discovery_report: SourceDiscoveryReport;
  source_discovery_request: OutputSourceDiscoveryRequest;
  source_import_plan: OutputSourceImportPlan;
  source_import_result: OutputSourceImportResult;
  source_inbox_paths: SourceInboxPaths;
  source_inbox_resolution: OutputSourceInboxResolution;
  source_inspection: SourceInspectionReport;
  source_intake_inspection: OutputSourceIntakeInspection;
  source_relink_plan: OutputSourceRelinkPlan;
  source_removal_preview: OutputSourceRemovalPreview;
  source_reuse_review: OutputSourceReuseReview;
  source_verification: SourceVerification;
  status: PortStatus;
  steamgriddb_candidates: OutputSteamgriddbCandidates;
  steamgriddb_games: OutputSteamgriddbGames;
  steamgriddb_key_status: OutputSteamgriddbKeyStatus;
  steamgriddb_listing_report: OutputSteamgriddbListingReport;
  storage: StorageSummary;
  store_game_installs: OutputStoreGameInstalls;
  successor_evidence_preparation: OutputSuccessorEvidencePreparation;
  update_batch_outcome: OutputUpdateBatchOutcome;
  update_check: UpdateCheck;
  update_check_forecast: OutputUpdateCheckForecast;
  update_snapshot: UpdateSnapshot;
  upstream_observation_report: OutputUpstreamObservationReport;
  desktop_adoption_batch_preview: OutputAdoptionBatchPreview;
  desktop_adoption_batch_result: OutputDesktopAdoptionBatchResult;
  desktop_application_update_preferences: OutputDesktopApplicationUpdatePreferences;
  desktop_application_update_progress: OutputDesktopApplicationUpdateProgress;
  desktop_application_update_status: OutputDesktopApplicationUpdateStatus;
  desktop_artwork_selection_preview: OutputDesktopArtworkSelectionPreview;
  desktop_automatic_installed_update_check: OutputDesktopAutomaticInstalledUpdateCheck;
  desktop_automatic_snapshots_enabled: OutputDesktopAutomaticSnapshotsEnabled;
  desktop_backup_review: OutputDesktopBackupReview;
  desktop_bootstrap_status: OutputDesktopBootstrapStatus;
  desktop_bug_report_draft: OutputDesktopBugReportDraft;
  desktop_bug_report_link: OutputDesktopBugReportLink;
  desktop_catalog_download_candidates: OutputCatalogDownloadCandidates;
  desktop_catalog_download_preview: OutputCatalogDownloadPreview;
  desktop_cli_command_context: OutputDesktopCliCommandContext;
  desktop_dat_reference_status: DatReferenceStatus;
  desktop_dat_reference_statuses: OutputDesktopDatReferenceStatuses;
  desktop_desktop_error: FailureReport;
  desktop_external_runtime_preview: ExternalRuntimePreview;
  desktop_external_runtime_record: ExternalRuntimeRecord;
  desktop_external_runtime_relink_preview: OutputExternalRuntimeRelinkPreview;
  desktop_external_runtime_removal_preview: OutputExternalRuntimeRemovalPreview;
  desktop_game_comparison: OutputGameComparison;
  desktop_game_file_query_snapshot: OutputGameFileQuerySnapshot;
  desktop_game_file_roots: OutputGameFileRoots;
  desktop_game_file_scan_match_page: OutputGameFileScanMatchPage;
  desktop_game_file_scan_registered_matches: OutputDesktopGameFileScanRegisteredMatches;
  desktop_game_file_scan_snapshot: OutputGameFileScanSnapshot;
  desktop_install_batch: InstallBatchRecord;
  desktop_install_batch_review: OutputDesktopInstallBatchReview;
  desktop_install_batches: OutputDesktopInstallBatches;
  desktop_launch_result: OutputDesktopLaunchResult;
  desktop_library_membership_outcomes: OutputDesktopLibraryMembershipOutcomes;
  desktop_library_memberships: OutputDesktopLibraryMemberships;
  desktop_library_organization: OutputDesktopLibraryOrganization;
  desktop_library_selection_review: OutputDesktopLibrarySelectionReview;
  desktop_locale_preference: OutputDesktopLocalePreference;
  desktop_managed_route_change_preview: OutputManagedRouteChangePreview;
  desktop_managed_route_change_result: OutputManagedRouteChangeResult;
  desktop_pending_setup_record: PendingSetupRecord;
  desktop_port_intent: PortIntent;
  desktop_port_intent_assessments: OutputDesktopPortIntentAssessments;
  desktop_port_intents: OutputDesktopPortIntents;
  desktop_preparation_cleanup_preview: OutputPreparationCleanupPreview;
  desktop_ready_notices_enabled: OutputDesktopAutomaticSnapshotsEnabled;
  desktop_recipe_acquisition_step: OutputDesktopRecipeAcquisitionStep;
  desktop_recipe_import_review: RecipeImportReview;
  desktop_reconcile_outcome: OutputDesktopReconcileOutcome;
  desktop_root_setup_consent: OutputDesktopRootSetupConsent;
  desktop_root_setup_consents: OutputDesktopRootSetupConsents;
  desktop_setup_launch_targets: OutputSetupLaunchTargets;
  desktop_source_reuse_review: OutputSourceReuseReview;
  desktop_source_verification_outcome: OutputSourceBatchOutcome;
  desktop_standing_setup: OutputDesktopStandingSetup;
  desktop_steam_artwork_apply_result: OutputDesktopSteamArtworkApplyResult;
  desktop_steam_artwork_review: OutputDesktopSteamArtworkReview;
  desktop_steam_batch_review: OutputDesktopSteamBatchReview;
  desktop_steam_entry_apply_result: OutputDesktopSteamEntryApplyResult;
  desktop_steam_entry_review: OutputDesktopSteamEntryReview;
  desktop_steam_profiles: OutputDesktopSteamProfiles;
  desktop_store_game_installs: OutputStoreGameInstalls;
  desktop_submitted_report: OutputDesktopSubmittedReport;
  desktop_support_bundle_export: OutputDesktopSupportBundleExport;
  desktop_update_check_outcome: UpdateCheckOutcome;
  desktop_workspace_snapshot: OutputDesktopWorkspaceSnapshot;
}
export interface OutputAbout {
  description: string;
  license: string;
  product: string;
  repository: string;
  version: string;
  [k: string]: unknown;
}
/**
 * A complete view of current and actionable work plus a bounded terminal window.
 *
 * `records` is deterministically ordered and contains each durable activity at
 * most once even when it belongs to several protected sets. The three ID lists
 * are complete for the same SQLite snapshot. Failed attention remains complete
 * within the durable 1,000-terminal-record retention policy; older terminal
 * records are retired. Only the ordinary terminal-history presentation is
 * windowed further.
 */
export interface ActivityFeed {
  active_and_actionable_complete: boolean;
  attention_required_activity_ids: string[];
  current_activity_ids: string[];
  records: ActivityRecord[];
  recovery_required_activity_ids: string[];
  terminal_history_complete: boolean;
  terminal_history_count: number;
  terminal_history_limit: number;
  [k: string]: unknown;
}
export interface ActivityRecord {
  cancellation: CancellationState | null;
  failure: FailureReport | null;
  finished_at: number | null;
  id: string;
  /**
   * Best-effort ownership observation, not a replacement for terminal results.
   */
  liveness?: ActivityLiveness | null;
  message: string | null;
  operation: ActivityOperation;
  started_at: number;
  status: ActivityStatus;
  target_id: string | null;
  target_kind: ActivityTargetKind;
  [k: string]: unknown;
}
export interface CancellationState {
  phase: CancellationPhase;
  requested: boolean;
  [k: string]: unknown;
}
export interface FailureReport {
  code: ErrorCode;
  details: {
    [k: string]: string;
  };
  message: string;
  presentation: FailurePresentation;
  [k: string]: unknown;
}
export interface FailurePresentation {
  mutation_state: MutationState;
  phase: string | null;
  presentation_key: string;
  recovery_actions: RecoveryAction[];
  recovery_target?: FailureRecoveryTarget | null;
  summary: string;
  technical_context: {
    [k: string]: string;
  };
  technical_message: string;
  tone: FailureTone;
  [k: string]: unknown;
}
export interface ActivityDiagnostic {
  activity_id: string;
  /**
   * Both streams reached EOF and the process owner recorded the final capture.
   */
  complete: boolean;
  phase: string;
  stderr: DiagnosticStream;
  stdout: DiagnosticStream;
  stream_limit_bytes: number;
  updated_at: number;
  [k: string]: unknown;
}
export interface DiagnosticStream {
  observed_bytes: number;
  text: string;
  truncated: boolean;
  [k: string]: unknown;
}
export interface OutputAdoptionBatchPreview {
  /**
   * Binds the item list and every item's reviewed plan.
   */
  batch_sha256: string;
  /**
   * The ordinary adoption review of each item, in batch order.
   */
  items: AdoptionPreview[];
  /**
   * Items that import saved files while Portcove already holds saved files for
   * that game, so matching files there are replaced.
   */
  items_replacing_saved_files: number;
  original_will_be_modified: boolean;
  total_bytes: number;
  total_files: number;
  [k: string]: unknown;
}
export interface AdoptionPreview {
  application_files_will_be_copied: boolean;
  copy_plan: AdoptionCopyPlan;
  destination: AdoptionDestinationPreview | null;
  detected_port_ids: string[];
  original_will_be_modified: boolean;
  plan_sha256: string;
  selected_port_id: string | null;
  source: string;
  [k: string]: unknown;
}
export interface AdoptionCopyPlan {
  directories: string[];
  files: AdoptionCopyFile[];
  skipped_entries: AdoptionSkippedEntry[];
  total_bytes: number;
  [k: string]: unknown;
}
export interface AdoptionCopyFile {
  relative_path: string;
  sha256: string;
  size: number;
  [k: string]: unknown;
}
export interface AdoptionSkippedEntry {
  reason: string;
  relative_path: string;
  [k: string]: unknown;
}
export interface AdoptionDestinationPreview {
  active_install: InstallRecord | null;
  current_user_data_files: number;
  current_user_data_sha256: string | null;
  imported_user_data_paths: string[];
  output_location: PortOutputLocation;
  [k: string]: unknown;
}
export interface InstallRecord {
  artifact: ArtifactIdentity;
  channel: ReleaseChannel;
  id: string;
  installed_at: number;
  manifest_sha256: string;
  path: string;
  port_id: string;
  runtime: RuntimeIdentity | null;
  selected_executable: string;
  staged: boolean;
  verified: boolean;
  version: string;
  [k: string]: unknown;
}
export interface ArtifactIdentity {
  asset_name: string;
  sha256: string;
  size: number;
  [k: string]: unknown;
}
export interface RuntimeIdentity {
  archive_root: string;
  artifact: ArtifactIdentity1;
  executable: string;
  origin: RuntimeOrigin;
  target_directory: string;
  [k: string]: unknown;
}
export interface ArtifactIdentity1 {
  asset_name: string;
  sha256: string;
  size: number;
  [k: string]: unknown;
}
export interface PortOutputLocation {
  configured_output_directory: string | null;
  default_output_directory: string;
  effective_output_directory: string;
  library_root: string;
  port_id: string;
  selection_source: OutputLocationSource;
  user_data_root: string;
  [k: string]: unknown;
}
export interface AdoptionBatchResult {
  batch_sha256: string;
  items: AdoptionBatchItemResult[];
  [k: string]: unknown;
}
export interface AdoptionBatchItemResult {
  install: InstallRecord | null;
  message: string | null;
  outcome: AdoptionBatchItemOutcome;
  port_id: string;
  source: string;
  [k: string]: unknown;
}
export interface OutputApiResponsePortStatus {
  command: string;
  data: PortStatus | null;
  error: FailureReport | null;
  ok: boolean;
  schema_version: number;
  [k: string]: unknown;
}
export interface PortStatus {
  /**
   * Owned archive acquisition, separate from a staged or active runtime.
   */
  acquisition?: GameUpdateAcquisition | null;
  active: InstallRecord | null;
  /**
   * Recorded file preservation during the switch to the current active version.
   */
  carried_files?: CarriedFilesStatus | null;
  channel: ReleaseChannel;
  /**
   * Successor-definition policy decisions. Legacy catalog ports retain an empty list.
   */
  definition_operations?: DefinitionOperationAssessment[];
  /**
   * User-selected exact release, when this port does not follow its channel.
   */
  exact_release?: ExactReleaseSelection | null;
  /**
   * A saved pin Core cannot use. Checks and installs for this port stay held
   * until the player follows the channel again; other ports are unaffected.
   */
  exact_release_hold?: ExactReleaseHold | null;
  external_runtime?: ExternalRuntimeRecord | null;
  /**
   * For an externally owned runtime only: a newer upstream release than the
   * one it was set up from or registered after, from the signed shared
   * observation. Informational; Portcove never replaces that runtime.
   */
  external_upstream_release?: ExternalUpstreamRelease | null;
  last_launched_at: number | null;
  last_update_check?: UpdateSnapshot | null;
  /**
   * An interrupted cleanup of superseded versions that must finish first.
   */
  pending_reclamation?: PendingReclamation | null;
  /**
   * Client-facing projection of core-owned operation guards. Execution rechecks.
   */
  port_actions?: PortActionAssessment[];
  port_id: string;
  previous: InstallRecord | null;
  readiness?: LaunchReadiness | null;
  staged: InstallRecord | null;
  successful_launches: number;
  update_policy: UpdatePolicy;
  user_data_root?: string | null;
  [k: string]: unknown;
}
export interface GameUpdateAcquisition {
  created_at: number;
  id: string;
  phase: GameUpdateAcquisitionPhase;
  platform: Platform;
  port_id: string;
  release: ResolvedRelease;
  updated_at: number;
  [k: string]: unknown;
}
export interface ResolvedRelease {
  asset: ReleaseAsset;
  channel: ReleaseChannel;
  published_at: string | null;
  uploader_continuity?: UploaderContinuityRecord | null;
  version: string;
  [k: string]: unknown;
}
export interface ReleaseAsset {
  name: string;
  sha256: string;
  size: number;
  url: string;
  [k: string]: unknown;
}
export interface UploaderContinuityRecord {
  basis: UploaderContinuityBasis;
  uploaded_at?: string | null;
  uploader_id?: number | null;
  [k: string]: unknown;
}
/**
 * A historical outcome applicable only to the currently active target installation.
 * The source may since have been removed; absent coordinates must stay absent.
 */
export interface CarriedFilesStatus {
  from_install_id: string;
  from_path: string | null;
  from_version: string | null;
  outcome: CarriedFileOutcome;
  to_install_id: string;
  to_path: string;
  to_version: string;
  [k: string]: unknown;
}
/**
 * The result of carrying files during one switch, rather than an operation failure.
 * Older rows have path examples but no complete counts or byte observations.
 */
export interface CarriedFileOutcome {
  available_bytes?: number | null;
  carried: string[];
  carried_bytes?: number | null;
  counts?: CarriedFileCounts | null;
  insufficient_space: boolean;
  kept_separately: string[];
  new_version_ships_file: string[];
  not_carried_count?: number | null;
  removed: string[];
  required_bytes?: number | null;
  source_modified: boolean;
  source_unreadable: string[];
  [k: string]: unknown;
}
/**
 * Complete counts recorded before the bounded path examples are truncated.
 */
export interface CarriedFileCounts {
  carried: number;
  kept_separately: number;
  new_version_ships_file: number;
  removed: number;
  source_unreadable: number;
  [k: string]: unknown;
}
/**
 * One operation decision exposed by the shared core status model.
 *
 * `retained` distinguishes an installed version's immutable admission from the
 * currently selected definition used for new work.
 */
export interface DefinitionOperationAssessment {
  eligibility: DefinitionEligibility;
  operation: DefinitionOperation;
  retained: boolean;
  [k: string]: unknown;
}
export interface DefinitionEligibility {
  outcome: DefinitionEligibilityOutcome;
  reason: DefinitionEligibilityReason;
  [k: string]: unknown;
}
/**
 * An exact release and package chosen for one port, channel and platform.
 * Only the configured provider can supply their current metadata and download URL.
 */
export interface ExactReleaseSelection {
  channel: ReleaseChannel;
  filename: string;
  identity: ExactReleaseIdentity;
  platform: Platform;
  port_id: string;
  sha256: string;
  size: number;
  /**
   * Exact upstream tag or declared direct-manifest version.
   */
  version: string;
}
/**
 * A saved release pin Core cannot use. Update checks and installs for this
 * port stay held instead of silently following the channel; choosing Follow
 * clears it. Other ports are unaffected.
 */
export interface ExactReleaseHold {
  /**
   * Technical cause for diagnosis; never player copy.
   */
  detail: string;
  reason: ExactReleaseHoldReason;
}
export interface ExternalRuntimeRecord {
  archive_sha256: string;
  executable: string;
  id: string;
  immutable_tree_sha256: string;
  path: string;
  platform: Platform;
  port_id: string;
  registered_at: number;
  retained_definition?: DefinitionSelectionIdentity | null;
  /**
   * Last setup download bound to this registration's reviewed local choice.
   */
  setup_download?: SetupDownloadSelection | null;
  shared_preferences?: AcceptedSharedPreferencesBinding | null;
  user_selected?: UserSelectedLaunch | null;
  version: string;
  [k: string]: unknown;
}
export interface DefinitionSelectionIdentity {
  definition_revision: number;
  grant_id: string;
  namespace: string;
  policy_revision: number;
  provenance: AuthenticatedDefinitionProvenance;
  repository_root_sha256: string;
  stable_id: string;
}
/**
 * Authenticated metadata facts captured with a candidate. They are not a persisted replay floor.
 */
export interface AuthenticatedDefinitionProvenance {
  definitions_sha256: string;
  definitions_version: number;
  earliest_expiration: string;
  index_sha256: string;
  root_sha256: string;
  root_version: number;
  snapshot_sha256: string;
  snapshot_version: number;
  targets_sha256: string;
  targets_version: number;
  timestamp_sha256: string;
  timestamp_version: number;
}
/**
 * The exact download reviewed during a user-selected setup or replacement.
 */
export interface SetupDownloadSelection {
  asset_id: CatalogDownloadAssetId;
  /**
   * SHA-256 of the observed download, without any claim about the launched program.
   */
  download_sha256: string;
  filename: string;
  release_id: CatalogDownloadReleaseId;
  release_tag: string;
  [k: string]: unknown;
}
/**
 * Explicitly accepted account and location; mutable contents are not authority.
 */
export interface AcceptedSharedPreferencesBinding {
  account_sid_sha256: string;
  contract: PreparedSharedPreferencesContract;
  path: string;
}
export interface UserSelectedLaunch {
  /**
   * Individual arguments passed directly to the selected native executable.
   * No shell, scripts, environment overrides or hooks are interpreted.
   */
  arguments: string[];
}
/**
 * A newer upstream release than an externally owned installation's basis.
 * Informational only: it grants no update, replacement or acquisition.
 */
export interface ExternalUpstreamRelease {
  basis: ExternalUpstreamBasis;
  /**
   * When the shared observation saw these facts, if it said.
   */
  observed_at?: string | null;
  published_at: string;
  release_url: string;
  version: string;
  [k: string]: unknown;
}
export interface UpdateSnapshot {
  check: UpdateCheck;
  checked_at: number;
  [k: string]: unknown;
}
export interface UpdateCheck {
  channel: ReleaseChannel;
  /**
   * The channel's ordinary candidate when it differs from the exact target.
   */
  channel_latest_version?: string | null;
  exact_release?: ExactReleaseSelection | null;
  installed_artifact: ArtifactIdentity1 | null;
  installed_runtime: RuntimeIdentity | null;
  installed_version: string | null;
  port_id: string;
  release: ResolvedRelease;
  required_runtime: RuntimeIdentity | null;
  update_available: boolean;
  /**
   * Repository maintenance facts from the provider's most recent observation of
   * this port. Absent means unknown, never active. It may be older than
   * `checked_at` when this check did not read the repository itself.
   */
  upstream_activity?: UpstreamActivity | null;
  [k: string]: unknown;
}
/**
 * What the release provider reported about the upstream repository while Portcove
 * was already reading it to select a release. A maintenance observation only: it
 * grants or revokes no release, update, install or catalog authority, and it is
 * not the catalog's reviewed `upstream_status` declaration.
 */
export interface UpstreamActivity {
  /**
   * The repository owner archived the repository (read-only upstream).
   */
  archived: boolean;
  /**
   * Unix seconds of the latest push the provider reported, when it reported one.
   */
  last_change_at?: number | null;
  /**
   * Unix seconds when the provider reported these facts.
   */
  observed_at: number;
  /**
   * The GitHub `owner/name` repository these facts describe. A port whose
   * catalog provider or repository differs no longer owns this observation.
   * Empty (an observation without a recorded repository) describes no port.
   */
  repository: string;
  [k: string]: unknown;
}
/**
 * An interrupted reclamation that must finish before this port's versions can
 * be selected, activated, bound or launched again.
 */
export interface PendingReclamation {
  generations: PendingReclamationGeneration[];
  /**
   * Absent when the cleanup record cannot be read.
   */
  plan_sha256: string | null;
  /**
   * Why the cleanup record cannot be read. Versions of this game stay held
   * until the cleanup is cancelled.
   */
  problem?: string | null;
  [k: string]: unknown;
}
export interface PendingReclamationGeneration {
  install_id: string;
  /**
   * The folder the installation was registered at.
   */
  path: string;
  /**
   * The folder was moved into the cleanup quarantine.
   */
  quarantined: boolean;
  /**
   * The installation record was already deleted.
   */
  record_removed: boolean;
  [k: string]: unknown;
}
export interface PortActionAssessment {
  action: PortAction;
  availability: PortActionAvailability;
  /**
   * The authoritative signed-definition reason, when it limits this action.
   */
  definition?: DefinitionEligibility | null;
  reason: PortActionReason;
  /**
   * The descriptive reason of the acquisition restriction that holds this action.
   */
  restriction?: RestrictionReason | null;
  [k: string]: unknown;
}
export interface LaunchReadiness {
  /**
   * The effective active installation can use the default game-source registration
   * for edition artwork after fresh byte verification. Omitted when launch can
   * use different bytes or Core cannot establish the default's eligibility.
   */
  active_game_source_profile?: string | null;
  bios?: SourceHealth | null;
  bios_assessment?: SourceAssessment | null;
  blockers: LaunchBlocker[];
  launchable: boolean;
  pending_setup: boolean;
  /**
   * Core-owned managed preparation route for the retained active installation.
   */
  preparation_mode?: PreparationMode | null;
  /**
   * Original file representation required by the effective runtime contract.
   * This is independent of source identity health and uses the retained
   * definition when an external runtime is registered.
   */
  required_source_extension?: string | null;
  /**
   * Discs a player may choose at launch, from the effective contract of a
   * Portcove-managed multi-disc installation. Absent for every other route.
   */
  selectable_discs?: number | null;
  /**
   * Mechanical explanation from the effective (possibly retained) contract.
   */
  setup_contract?: SetupExplanation | null;
  source?: SourceHealth | null;
  /**
   * Descriptive input evidence for this retained installed release. Missing
   * legacy fields and unreviewed contracts never establish compatibility.
   */
  source_assessment?: SourceAssessment | null;
  /**
   * The saved game-file folder holding this game's missing or unreadable
   * original, when that folder is currently unavailable: reconnecting it is
   * the fix, and nothing was deleted.
   */
  source_folder_unavailable?: string | null;
  [k: string]: unknown;
}
export interface SourceAssessment {
  admission: SourceAdmission;
  classification: SourceClassification;
  contract: SourceContractResult;
  evidence: SourceEvidence[];
  health: SourceHealth;
  [k: string]: unknown;
}
/**
 * Stable catalog identifiers, never display names or inferred hash-array pairs.
 */
export interface SourceIdentity {
  game_id: string;
  representation_id: string;
  variant_id: string;
  [k: string]: unknown;
}
export interface SourceEvidence {
  /**
   * Reviewed catalog evidence IDs. A renderer must not treat these as URLs.
   */
  evidence_ids: string[];
  /**
   * The playing dimension a failed known-failure record materially breaks,
   * as reviewed. Recommendations treat only this field as a material
   * regression, never `method` prose; without it the failure stays a
   * qualification fact only.
   */
  failure_dimension?: QualificationFailureDimension | null;
  kind: SourceEvidenceKind;
  method: string;
  observed_at: number;
  outcome: SourceEvidenceOutcome;
  portcove_commit: string | null;
  portcove_version: string | null;
  scope: SourceEvidenceScope;
  /**
   * Exactly which managed setup steps a passed automated lifecycle check
   * exercised. Recommendations derive setup evidence only from this list,
   * never from `method` prose; an empty list supplies no setup evidence.
   */
  setup_coverage?: SetupCoverage[];
  [k: string]: unknown;
}
export interface SourceEvidenceScope {
  artifact_sha256: string | null;
  /**
   * Version of the tested adapter/tool/check contract, not today's app build.
   */
  check_version: string | null;
  contract_id: string | null;
  platform: Platform;
  port_id: string;
  upstream_ref: string | null;
  /**
   * Missing legacy scope is explicit, not a wildcard for a newly selected variant.
   */
  variant:
    | {
        state: "unspecified";
        [k: string]: unknown;
      }
    | {
        identity: SourceIdentity;
        state: "exact";
        [k: string]: unknown;
      };
  [k: string]: unknown;
}
export interface SetupExplanation {
  definition_sha256: string;
  installation_method: InstallationMethod | null;
  manual_preparation: string | null;
  manual_setup: ManualSetupGuide | null;
  persistent_file_patterns: PersistentFilePattern[];
  persistent_paths: string[];
  platforms: Platform[];
  retained: boolean;
  saves_and_settings: SavesAndSettingsBehavior | null;
  source_requirements: SourceRequirementPresentation[];
  [k: string]: unknown;
}
/**
 * Authored instructions only; these steps grant no operation or file authority.
 */
export interface ManualSetupGuide {
  help_url?: string | null;
  /**
   * Reference material, never an instruction to execute a setup action.
   */
  references?: ManualSetupStep[];
  steps: ManualSetupStep[];
  warnings: string[];
}
export interface ManualSetupStep {
  instruction: string;
  title: string;
}
export interface PersistentFilePattern {
  /**
   * Match the concatenated prefix and suffix as well as names with an interior.
   */
  allow_empty_middle?: boolean;
  prefix: string;
  suffix: string;
  [k: string]: unknown;
}
export interface SourceRequirementPresentation {
  label: string;
  profile_id: string;
  role: PortSourceRole;
  verification: SourceVerificationMethod;
  [k: string]: unknown;
}
/**
 * Local integrity and user selection do not establish copyright permission.
 */
export interface LocalArtworkAsset {
  byte_size: number;
  format: ArtworkImageFormat;
  height: number;
  imported_at: number;
  original_name: string;
  sha256: string;
  width: number;
}
export interface OutputArtworkCacheClear {
  removed_bytes: number;
  removed_files: number;
  [k: string]: unknown;
}
export interface OutputArtworkState {
  /**
   * Provider credits for the selected image; empty for a purely local import.
   */
  attribution: ArtworkAttribution[];
  availability: ArtworkAvailability;
  choice: ArtworkChoice;
  /**
   * When Portcove removed the selected image's stored copy because every
   * provider that supplied it confirmed a withdrawal. The choice and the
   * credit stay; choosing the image again restores the copy.
   */
  evicted_at: number | null;
  generated_fallback: GeneratedArtworkFallback;
  /**
   * Recorded listing evidence for the credited images; empty until an image
   * is chosen from a provider or checked.
   */
  provider_listing: ArtworkProviderListing[];
  reason: string | null;
  resolved_source: ArtworkResolvedSource;
  selection: LocalArtworkAsset | null;
  [k: string]: unknown;
}
/**
 * Where a provider image came from and who made it. Recorded per origin, never
 * replaced by a later identical import, and shown wherever the image is credited.
 */
export interface ArtworkAttribution {
  /**
   * The provider's identity for this image.
   */
  asset_id: number;
  author_name: string;
  author_steam64: string | null;
  fetched_at: number;
  /**
   * The provider's game the image was listed under; a proposal, not port identity.
   */
  game_id: number;
  provider: ArtworkProvider;
  role: SteamGridDbArtworkRole;
  source_url: string;
}
export interface ArtworkChoice {
  asset_sha256: string | null;
  framing?: ArtworkFraming | null;
  port_id: string;
  revision: number;
  slot: ArtworkSlot;
  suppressed?: boolean;
}
/**
 * A focal point on the orientation-corrected image, in ten-thousandths.
 */
export interface ArtworkFocalPoint {
  x: number;
  y: number;
}
export interface GeneratedArtworkFallback {
  identity: string;
  initials: string;
  palette_index: number;
  style_version: number;
}
/**
 * Recorded evidence of whether a provider still lists a credited image. A
 * confirmed withdrawal (`withdrawn_at`) can remove a provider-only copy; see
 * [`ArtworkState::evicted_at`].
 */
export interface ArtworkProviderListing {
  asset_id: number;
  /**
   * When a check or a choice last established this evidence.
   */
  last_checked_at: number;
  last_result: SteamGridDbListingResult;
  /**
   * When a verified listing first lacked the image; cleared only when it is
   * seen listed again.
   */
  not_listed_since: number | null;
  provider: ArtworkProvider;
  withdrawal_signal: ArtworkWithdrawalSignal | null;
  /**
   * When a later check confirmed the withdrawal; cleared when the image is
   * seen listed again or chosen again.
   */
  withdrawn_at: number | null;
}
/**
 * Maintainer-reviewed catalog mapping. These public IDs never contain Twitch
 * credentials; the image CDN can serve the mapped cover without an API token.
 */
export interface IgdbArtwork {
  cover_id: number;
  game_id: number;
  game_slug: string;
  image_id: string;
  image_sha256: string;
  match_kind: IgdbArtworkMatch;
  /**
   * Publisher-observed identity of the implementation repository, under listing format 20.
   */
  observed_github_repository_id?: number | null;
}
export interface CatalogMediaAsset {
  attribution: string;
  caption: string;
  /**
   * Reviewed applicability across offered original editions, for any media role.
   * Absence never implies that an offered edition is the selected edition.
   */
  edition_neutral?: boolean | null;
  height: number;
  id: string;
  igdb?: IgdbGameImage | null;
  license: string;
  rights_url: string;
  role: CatalogMediaRole;
  sha256: string;
  source_url: string;
  subject: CatalogMediaSubject;
  url: string;
  width: number;
}
/**
 * A reviewed mapping from IGDB's logo, artwork or screenshot endpoint. These are
 * public descriptive IDs, never API credentials or installation authority.
 */
export interface IgdbGameImage {
  alpha_channel?: boolean | null;
  game_id: number;
  game_slug: string;
  image_id: string;
  image_type?: number | null;
  image_type_name?: string | null;
  kind: IgdbGameImageKind;
  record_id: number;
}
export interface OutputArtworkThumbnail {
  asset_sha256: string;
  choice_revision: number;
  png: number[];
  [k: string]: unknown;
}
export interface BackupRecord {
  /**
   * Present only for snapshots Portcove took automatically.
   */
  automatic?: AutomaticSnapshotLabel | null;
  created_at: number;
  file_count: number;
  id: string;
  path: string;
  port_id: string;
  /**
   * Inventory-only discovery. Planning verifies the retained snapshot and installations again.
   */
  recovery_review?: BackupRecoveryReview | null;
  sha256: string;
  size: number;
  /**
   * Unknown player-side files kept in the backup's separate area (#5359).
   * They are not counted in `file_count`, and restore does not put them
   * back. Omitted when zero.
   */
  unknown_file_count?: number;
  [k: string]: unknown;
}
/**
 * Marks a snapshot Portcove took itself before a version change. Manual
 * snapshots carry none, and retention never removes a snapshot without one.
 */
export interface AutomaticSnapshotLabel {
  from_version: string | null;
  operation: VersionChangeKind;
  to_version: string;
  [k: string]: unknown;
}
export interface BackupActionPreview {
  action: BackupAction;
  backup: BackupRecord;
  current_user_data_exists: boolean;
  preview_sha256: string;
  /**
   * The library, installation scope and materialized setup reviewed for a restore.
   */
  restore_target_sha256?: string | null;
  retained_runtime_copy_will_be_deleted: boolean;
  safety_backup_will_be_created: boolean;
  [k: string]: unknown;
}
export interface OutputBackupInventory {
  backups: BackupRecord[];
  create_assessment: PortActionAssessment1;
  port_id: string;
  problems: BackupProblem[];
  /**
   * Read-only coverage interpretation; absent in older API responses.
   */
  protection?: PlayerDataProtection | null;
  restore_assessment: PortActionAssessment2;
  state: BackupInventoryState;
  [k: string]: unknown;
}
/**
 * Read-only eligibility to attempt creation; execution rechecks under its lock.
 */
export interface PortActionAssessment1 {
  action: PortAction;
  availability: PortActionAvailability;
  /**
   * The authoritative signed-definition reason, when it limits this action.
   */
  definition?: DefinitionEligibility | null;
  reason: PortActionReason;
  /**
   * The descriptive reason of the acquisition restriction that holds this action.
   */
  restriction?: RestrictionReason | null;
  [k: string]: unknown;
}
export interface BackupProblem {
  backup_id: string | null;
  kind: BackupProblemKind;
  message: string;
  operation_id: string | null;
  path: string;
  proposed_action: string;
  [k: string]: unknown;
}
export interface PlayerDataProtection {
  catalog: ProtectionDeclaration;
  exclusions: string[];
  installations: InstallationProtection[];
  /**
   * Last completed port-scoped snapshot with a valid manifest. Payload integrity and
   * current restore eligibility are checked by the existing reviewed restore flow.
   */
  latest_completed_backup: BackupRecord | null;
  managed_data: ProtectionPath;
  port_id: string;
  problem: string | null;
  [k: string]: unknown;
}
export interface ProtectionDeclaration {
  definition_sha256: string;
  persistent_file_patterns: PersistentFilePattern[];
  persistent_paths: string[];
  saves_and_settings: SavesAndSettingsBehavior | null;
  [k: string]: unknown;
}
export interface InstallationProtection {
  collection: ProtectionCollectionState;
  /**
   * Declared fixed entries and current pattern matches, not a recursive backup inventory.
   */
  collection_candidates: ProtectionPath[];
  collection_root: string | null;
  /**
   * The checked contract used by collection; it can differ from either declaration.
   */
  effective: ProtectionDeclaration | null;
  exclusions: string[];
  install_id: string;
  install_root: string;
  problem: string | null;
  /**
   * None means there is no verified retained declaration, including legacy installs.
   */
  retained: ProtectionDeclaration | null;
  role: ProtectionInstallRole;
  update_owner: InstallationUpdateOwner;
  version: string;
  [k: string]: unknown;
}
export interface ProtectionPath {
  path: string;
  /**
   * Presence is metadata only; it does not establish readability or backup integrity.
   */
  state: "present" | "missing" | "unsafe" | "unreadable";
  [k: string]: unknown;
}
/**
 * Eligibility to review a usable snapshot; consent and execution remain authoritative.
 */
export interface PortActionAssessment2 {
  action: PortAction;
  availability: PortActionAvailability;
  /**
   * The authoritative signed-definition reason, when it limits this action.
   */
  definition?: DefinitionEligibility | null;
  reason: PortActionReason;
  /**
   * The descriptive reason of the acquisition restriction that holds this action.
   */
  restriction?: RestrictionReason | null;
  [k: string]: unknown;
}
export interface OutputCapabilities {
  adapters: AdapterKind[];
  /**
   * Optional read-only destination handoff; negotiate independently of API/events.
   */
  artwork_handoff_schema?: number | null;
  commands: string[];
  /**
   * Named definition-delivery features, such as `catalog.policy-decision-v2`.
   * A publisher emits a newer form only after a released reader lists it.
   */
  definition_features?: string[];
  /**
   * Installed engine contracts; these do not grant definition admission.
   */
  engine_templates: EngineTemplateCapability[];
  failure_isolated_batches: string[];
  /**
   * Independently negotiated signed-directory transport representations.
   */
  listing_delivery_carriers?: string[];
  /**
   * Reader limits for signed descriptive delivery. Absent on older readers,
   * which enforce the released bounds documented in `SIGNED-CATALOG.md`.
   */
  listing_delivery_limits?: ListingDeliveryLimits | null;
  listing_formats?: number[];
  machine_formats: string[];
  /**
   * Schema used by JSONL operation events, independently from result envelopes.
   */
  operation_event_schema_version: number;
  platforms: Platform[];
  port_capability_schema?: number | null;
  port_operation_locking: string;
  product: string;
  product_version: string;
  raw_stream_commands: string[];
  schema_version: number;
  [k: string]: unknown;
}
export interface EngineTemplateCapability {
  contract_version: number;
  template: AdapterKind;
}
/**
 * Limits a client applies to signed descriptive delivery. Instead of the
 * released 10,000-entry count, each listing and withdrawal is charged against
 * one measured working-memory element budget per admission.
 */
export interface ListingDeliveryLimits {
  /**
   * Largest decoded compact directory admitted and retained.
   */
  decoded_bytes: number;
  /**
   * Largest signed definition index.
   */
  definition_index_bytes: number;
  /**
   * Working-memory element budget of one directory admission.
   */
  element_budget_bytes: number;
  /**
   * Charge per listing against the element budget.
   */
  listing_charge_bytes: number;
  /**
   * Largest single compact listing record.
   */
  record_bytes: number;
  /**
   * Largest authenticated listing target body, either carrier.
   */
  target_bytes: number;
  /**
   * Charge per withdrawal against the element budget.
   */
  withdrawal_charge_bytes: number;
}
export interface CatalogDocument {
  ports: PortDefinition[];
  schema_version: number;
  source_catalog?: SourceCatalog | null;
  /**
   * Core-owned schema-1 compatibility projection. Schema-2 input may omit it;
   * when present it must equal the deterministic projection from `source_catalog`.
   */
  source_profiles?: SourceProfile[];
  [k: string]: unknown;
}
export interface PortDefinition {
  adapter: AdapterKind;
  archive_data_compatibility_v1?: ArchiveDataCompatibilityV1 | null;
  archive_data_transition_v1?: ArchiveDataTransitionV1 | null;
  automated_tested_platforms: Platform[];
  bios_source_profile: string | null;
  bundled_runtime: {
    "linux-x86-64"?: BundledRuntime;
    "macos-aarch64"?: BundledRuntime;
    "macos-x86-64"?: BundledRuntime;
    "windows-x86-64"?: BundledRuntime;
  };
  channels: ReleaseChannel[];
  executable_hints: {
    "linux-x86-64"?: string[];
    "macos-aarch64"?: string[];
    "macos-x86-64"?: string[];
    "windows-x86-64"?: string[];
  };
  /**
   * Native9: check the external roots selected by the final game environment.
   */
  external_profile_policy?: ExternalProfilePolicy | null;
  /**
   * Optional, release-bound editable configuration. Retained installations
   * keep the exact declaration; today's catalog never grants edits to them.
   */
  game_settings?: GameSettingsContract | null;
  id: string;
  launch_arguments: string[];
  /**
   * Reviewed way a managed multi-disc runtime accepts the disc to start.
   * Without it, Portcove offers no disc choice at launch.
   */
  launch_disc_choice?: LaunchDiscChoice | null;
  launch_environment: {
    [k: string]: string;
  };
  launch_from_install_root: boolean;
  /**
   * An immutable library shipped beside the selected Linux executable.
   */
  linux_packaged_library?: string | null;
  /**
   * Native25: keep the Linux player's portable profile in this declared
   * directory beside the executable, creating it when absent before Play.
   */
  linux_portable_data_directory?: string | null;
  /**
   * Catalog-owned containment for a managed route whose current upstream
   * release still matches its selector but changed reviewed behavior.
   */
  managed_acquisition_hold?: ManagedAcquisitionHold | null;
  managed_initialization?: ManagedInitialization | null;
  /**
   * Exact reviewed packages using this existing managed runtime behavior.
   */
  managed_runtime_applies_to?: RuntimePolicyArtifact[] | null;
  managed_shared_preferences?: PreparedSharedPreferencesContract | null;
  /**
   * Reviewed engine save identifier used only to bound managed GB save paths.
   */
  managed_shared_preferences_save_id?: string | null;
  manually_validated_platforms: Platform[];
  /**
   * Versioned native loader facts admitted with this exact definition.
   */
  mod_loader?: ModLoaderBinding | null;
  mod_package_policy?: ModPackagePolicy | null;
  /**
   * Provider coordinates reviewed alongside the existing mod loader contract.
   */
  mod_provider_bindings?: ModProviderBinding[] | null;
  /**
   * Catalog-declared mod sources and the authority each one carries. None
   * of them can install: install authority comes only from
   * `mod_provider_bindings`.
   */
  mod_sources?: ModSource[];
  /**
   * Keep a reviewed N64 package's runtime and data beside its selected player,
   * including when upstream changes the outer archive wrapper name.
   */
  n64_runtime_at_executable_parent?: boolean;
  /**
   * Seed D3D12 only for a fresh Windows N64 portable runtime; never replace settings.
   */
  n64_windows_initial_d3d12?: boolean;
  name: string;
  /**
   * A disc-image source that is offered but not required: with none registered the
   * game is not blocked and the runtime and its persistent files are left as they are;
   * when one is registered it is unpacked as for a required source. Only valid with a
   * disc-image materialization.
   */
  optional_game_source?: boolean;
  persistent_file_patterns: PersistentFilePattern[];
  persistent_paths: string[];
  platforms: Platform[];
  portable_marker: boolean;
  /**
   * Native19: create this empty file beside the launch working directory only when it
   * is missing. For engines whose portable mode is keyed on a named file that is also
   * their configuration, so it must be a declared persistent path and is never reset.
   */
  portable_marker_file?: string | null;
  presentation?: PortPresentation | null;
  project_url: string;
  release: ReleaseSpec;
  reviewed_launch_contract_v1?: ReviewedLaunchContractV1 | null;
  /**
   * Bounded fingerprint of the reviewed package layout for each platform. A
   * release that still matches the asset selector but extracts to a different
   * layout is held for review instead of installing as an ordinary update.
   */
  reviewed_package_layouts?: {
    "linux-x86-64"?: ReviewedPackageLayout;
    "macos-aarch64"?: ReviewedPackageLayout;
    "macos-x86-64"?: ReviewedPackageLayout;
    "windows-x86-64"?: ReviewedPackageLayout;
  };
  /**
   * Alternate full layouts for exact independently resolved GitHub artifacts.
   * They never select a package or authorize an acquisition.
   */
  reviewed_predecessor_package_layouts_v1?: {
    "linux-x86-64"?: ReviewedPredecessorPackageLayout[];
    "macos-aarch64"?: ReviewedPredecessorPackageLayout[];
    "macos-x86-64"?: ReviewedPredecessorPackageLayout[];
    "windows-x86-64"?: ReviewedPredecessorPackageLayout[];
  };
  runtime_data_policy?: RuntimeDataPolicy | null;
  /**
   * Required by, and only valid with, the disc-image unpacking
   * materializations: image kind, size bound and accepted game identifiers.
   */
  runtime_disc_image?: DiscImageProfile | null;
  runtime_mutable_file_patterns?: PersistentFilePattern[];
  runtime_mutable_paths: string[];
  /**
   * Required by, and only valid with, the `rom-patch` materialization: the
   * patch format and the exact original and patch members it combines.
   */
  runtime_rom_patch?: RomPatchProfile | null;
  runtime_source_filename: string | null;
  runtime_source_hashes: {
    [k: string]: string;
  };
  runtime_source_materialization: RuntimeSourceMaterialization | null;
  runtime_source_set: RuntimeSourceTarget[];
  /**
   * Only valid with the `stfs-directory` materialization: accepted header title IDs
   * and content types and a size bound, checked before extraction.
   */
  runtime_stfs_package?: StfsPackageProfile | null;
  runtime_subdirectory: string | null;
  /**
   * Per-platform runtime subdirectories for packages whose wrapper folder is named differently
   * on each platform; a listed platform replaces `runtime_subdirectory`. Requires
   * n64-recomp-portable capability 6.
   */
  runtime_subdirectory_by_platform?: {
    "linux-x86-64"?: string;
    "macos-aarch64"?: string;
    "macos-x86-64"?: string;
    "windows-x86-64"?: string;
  };
  setup_arguments: string[];
  setup_executable_hints: {
    "linux-x86-64"?: string[];
    "macos-aarch64"?: string[];
    "macos-x86-64"?: string[];
    "windows-x86-64"?: string[];
  };
  setup_marker: string | null;
  setup_output_paths: string[];
  source_environment: string | null;
  source_profile: string | null;
  summary: string;
  support_tier: SupportTier;
  /**
   * An explicit review of an active project. Older serialized definitions
   * defaulted to Active, so that value alone cannot prove a declaration.
   */
  upstream_active_reviewed?: boolean;
  upstream_status: "active" | "retired" | "superseded" | "abandoned";
  user_data_environment: string | null;
  windows_runtime_path_policy?: WindowsRuntimePathPolicy | null;
  /**
   * Official Shipwright Windows portable packages write player data in their working directory.
   */
  windows_shipwright_persistence?: boolean;
  /**
   * Native5: dedicated entry-owned data directory used for Windows TEMP/TMP.
   * The upstream process must preserve the reviewed working directory.
   */
  windows_temp_directory?: string | null;
  /**
   * Reviewed Windows tracked handoff: the game can restart into a successor
   * from its own process tree, so the session also waits for job members
   * whose image lies in the install root. Without it, the original process
   * is the whole session.
   */
  windows_tracked_handoff?: boolean;
  [k: string]: unknown;
}
/**
 * Reviewed conventional data shared by compatible runtimes. Every other
 * persistent object remains bound to its producing archive, including unknown
 * children of a declared directory. This does not rewind data on rollback.
 */
export interface ArchiveDataCompatibilityV1 {
  /**
   * Player progress that cannot move to a different producing archive.
   */
  build_specific_progress_paths: string[];
  contract_id: string;
  shared_paths: string[];
}
/**
 * One finite reviewed predecessor admission, separate from data layout identity.
 * It never redefines that runtime's original source or execution contract.
 */
export interface ArchiveDataTransitionV1 {
  creating_contract_sha256: string;
  predecessor_archive_sha256: string;
}
export interface BundledRuntime {
  archive_root: string;
  asset: ReleaseAsset;
  executable: string;
  target_directory: string;
  [k: string]: unknown;
}
export interface GameSettingsContract {
  files: GameSettingsFile[];
  format_version: number;
  releases: GameSettingsRelease[];
}
export interface GameSettingsFile {
  format: GameSettingsFormat;
  id: string;
  maximum_bytes: number;
  /**
   * An explicit configuration file inside this port's retained persistent
   * paths, never a home-directory template or a caller-provided absolute path.
   */
  path: string;
  settings: GameSetting[];
}
export interface GameSetting {
  id: string;
  /**
   * JSON object members; INI uses one flat key or two section/key components.
   * No array indexing, wildcards, substitutions or executable expressions.
   */
  key: string[];
  label: string;
  value: GameSettingType;
}
export interface GameSettingChoice {
  label: string;
  value: unknown;
}
/**
 * Both the released archive and its inspected source are explicit. A matching
 * title or version string alone cannot qualify another package's settings.
 */
export interface GameSettingsRelease {
  archive_sha256: string;
  evidence_urls: string[];
  platform: Platform;
  source_commit: string;
  version: string;
}
/**
 * Holds fresh managed acquisition and adoption for one route. Installed copies
 * keep their retained definition; only the listed reviewed artifacts may still
 * be activated or recovered.
 */
export interface ManagedAcquisitionHold {
  /**
   * Player-facing explanation for a refused staged activation.
   */
  activation_reason: string;
  /**
   * Exact artifacts unavailable for acquisition or staged activation. An
   * empty list preserves the route-wide acquisition hold.
   */
  excluded_artifacts?: ReviewedHoldArtifact[];
  /**
   * Player-facing explanation for refused Install and Update.
   */
  reason: string;
  /**
   * Exact reviewed artifacts whose activation remains permitted.
   */
  reviewed_artifacts?: ReviewedHoldArtifact[];
}
export interface ReviewedHoldArtifact {
  sha256: string;
  version: string;
}
export interface RuntimePolicyArtifact {
  sha256: string;
  size: number;
  version: string;
}
/**
 * Native mod admission bound to a reviewed upstream runtime and platform.
 */
export interface ModLoaderBinding {
  contract: LoaderContractRef;
  minimum_version: string;
  native_game?: string | null;
  platforms: Platform[];
  repository: string;
  /**
   * Exact retained package identities reviewed for this loader. These facts
   * narrow loader use; they do not select, admit or download an artifact.
   */
  reviewed_artifacts?: {
    "linux-x86-64"?: ModLoaderArtifact;
    "macos-aarch64"?: ModLoaderArtifact;
    "macos-x86-64"?: ModLoaderArtifact;
    "windows-x86-64"?: ModLoaderArtifact;
  };
  /**
   * SHA-256 of the canonical immutable path, size and SHA-256 inventory
   * from independently reviewed packages of this loader on each platform.
   */
  reviewed_payload_sha256?: {
    "linux-x86-64"?: string;
    "macos-aarch64"?: string;
    "macos-x86-64"?: string;
    "windows-x86-64"?: string;
  };
  reviewed_repository_id?: number | null;
  settings_file: string;
}
export interface LoaderContractRef {
  id: string;
  version: string;
}
export interface ModLoaderArtifact {
  identity: ArtifactIdentity1;
  tag: string;
}
/**
 * One catalog-declared mod source for a port.
 */
export interface ModSource {
  authority: ModSourceAuthority;
  /**
   * Stable within the port. Clients address the source by this ID.
   */
  id: string;
  /**
   * Catalog-authored setup guide shown beside the link. Not used for GitHub releases.
   */
  instructions?: string | null;
  /**
   * Player-facing name of the site or collection. Not used for GitHub releases.
   */
  name?: string | null;
  /**
   * Host platforms the source is offered on, in sorted order.
   */
  platforms: Platform[];
  source: ModSourceKind;
}
/**
 * Exact companion files one reviewed platform loads beside a Recomp mod.
 */
export interface ModCompanionLayout {
  /**
   * Manifest-declared library stem and its exact same-folder dependencies.
   */
  declared_library: string;
  files: string[];
  platform: Platform;
}
/**
 * Additive catalog-owned facts intended for user-facing clients. Older catalog
 * documents may omit this object; current embedded definitions provide it.
 */
export interface PortPresentation {
  artwork?: IgdbArtwork | null;
  /**
   * Reviewed constituent-game covers for a multi-game project. Display only.
   */
  collection_covers?: IgdbArtwork[] | null;
  /**
   * Cover for the second game in a combined definition's Discover card.
   */
  companion_cover?: IgdbArtwork | null;
  /**
   * Optional descriptive implementation methods and dependencies. Malformed or future
   * content is unavailable as explanation and never changes operation authority.
   */
  implementation?: unknown;
  installation_method: InstallationMethod;
  manual_preparation?: string | null;
  manual_setup?: ManualSetupGuide | null;
  /**
   * Absent legacy metadata may use the directory; an explicit empty list clears it.
   */
  media?: CatalogMediaAsset[] | null;
  original_game?: OriginalGameIdentity | null;
  /**
   * Descriptive display metadata only. This never replaces the port, source,
   * release or library identity. Explicit original_game metadata owns display grouping.
   */
  original_game_title?: string | null;
  /**
   * Optional inert quality observations. Unknown or malformed recommendation
   * schemas are retained for compatible readers but never invalidate operations.
   */
  recommendation?: unknown;
  saves_and_settings: SavesAndSettingsBehavior;
  source_requirements: SourceRequirementPresentation[];
  variant_label?: string | null;
  [k: string]: unknown;
}
/**
 * Reviewed descriptive identity only; port, installation and source authority remain separate.
 */
export interface OriginalGameIdentity {
  evidence_urls: string[];
  format_version: number;
  id: string;
  /**
   * Empty means editions are not specified; never assume a PC edition.
   */
  source_editions: SourceEdition[];
}
export interface SourceEdition {
  evidence_urls: string[];
  id: string;
  /**
   * Original source system, distinct from the port's target operating systems.
   */
  system?: string | null;
  title: string;
  /**
   * Reviewed correspondence to an exact Core source identity. An empty list
   * leaves the edition available for manual browsing only.
   */
  verified_sources?: OriginalEditionSourceBinding[];
}
/**
 * Exact correspondence to an identity in the reviewed source graph.
 */
export interface OriginalEditionSourceBinding {
  game_id: string;
  representation_id: string;
  variant_id: string;
}
export interface ReleaseSpec {
  /**
   * GitHub accounts a maintainer reviewed and accepted as uploaders of this
   * project's release packages, in addition to the repository owner, the
   * project's own Actions automation and its established uploaders. Matched by
   * numeric account ID; the login records what was reviewed.
   */
  accepted_uploaders?: AcceptedUploader[];
  /**
   * Native13: the package relies on in-archive file links, which extraction writes as
   * regular copies of the files they name.
   */
  archive_file_links?: boolean;
  asset_hints: {
    "linux-x86-64"?: string[];
    "macos-aarch64"?: string[];
    "macos-x86-64"?: string[];
    "windows-x86-64"?: string[];
  };
  /**
   * Inert exact-byte proposal records; runtime authority is separately admitted.
   */
  curated?: {
    "linux-x86-64"?: CuratedAcquisitionRecord;
    "macos-aarch64"?: CuratedAcquisitionRecord;
    "macos-x86-64"?: CuratedAcquisitionRecord;
    "windows-x86-64"?: CuratedAcquisitionRecord;
  };
  direct: {
    "linux-x86-64"?: DirectReleaseSpec;
    "macos-aarch64"?: DirectReleaseSpec;
    "macos-x86-64"?: DirectReleaseSpec;
    "windows-x86-64"?: DirectReleaseSpec;
  };
  /**
   * Reviewed prefixes belonging to other streams, scoped to a managed GitHub platform.
   */
  github_other_stream_tag_prefixes?: {
    "linux-x86-64"?: string[];
    "macos-aarch64"?: string[];
    "macos-x86-64"?: string[];
    "windows-x86-64"?: string[];
  };
  /**
   * Native22, Libultraship4 or GeneratedCache2 (by adapter): after extraction on a Unix platform, grant
   * execute permission to the declared executable only when it verifies as a binary for
   * that platform. The publisher's own executable bit, when present, is never changed.
   */
  grant_declared_executable?: boolean;
  /**
   * Native8: select the checked TAR.XZ player archive on Linux x86-64.
   */
  linux_tar_xz?: boolean;
  /**
   * Core-owned fixed original-driven recipes, distinct from downloaded executables.
   */
  managed_build?: {
    "linux-x86-64"?: CartridgeBuildRecipe;
    "macos-aarch64"?: CartridgeBuildRecipe;
    "macos-x86-64"?: CartridgeBuildRecipe;
    "windows-x86-64"?: CartridgeBuildRecipe;
  };
  provider: "github" | "gitlab" | "reviewed-forge" | "direct-manifest" | "user-prepared";
  repository: string;
  reviewed_package_choices_v2?: ReviewedPackageChoicesV2 | null;
  rolling_tag: string | null;
  /**
   * GeneratedCache3: select a checked TAR.XZ player archive on the declared Mac routes.
   */
  tar_xz_platforms?: Platform[];
  user_prepared: {
    "linux-x86-64"?: UserPreparedRuntimeSpec;
    "macos-aarch64"?: UserPreparedRuntimeSpec;
    "macos-x86-64"?: UserPreparedRuntimeSpec;
    "windows-x86-64"?: UserPreparedRuntimeSpec;
  };
  [k: string]: unknown;
}
/**
 * One reviewed GitHub release uploader. The numeric ID is stable across login
 * renames; a freed login re-registered by another account does not match.
 */
export interface AcceptedUploader {
  id: number;
  login: string;
}
export interface CuratedAcquisitionRecord {
  acquisition_evidence: CuratedEvidenceReference;
  acquisition_host: string;
  acquisition_url: string;
  asset_id: number;
  commit_sha1: string;
  distribution_basis: string;
  distribution_evidence: CuratedEvidenceReference;
  filename: string;
  independent_review: CuratedEvidenceReference;
  platform: Platform;
  /**
   * Record version 2 only: authorized alternate transports for the same
   * accepted bytes (#1306). Locations are never identity or authority; the
   * accepted size and SHA-256 above still decide every acquisition.
   */
  preserved_locations?: string[];
  protected_acceptance: CuratedEvidenceReference;
  record_version: number;
  release_id: number;
  repository: string;
  route: string;
  sha256: string;
  size: number;
  tag: string;
  upstream_url: string;
}
export interface CuratedEvidenceReference {
  sha256: string;
  url: string;
}
export interface DirectReleaseSpec {
  published_at: string | null;
  sha256: string;
  size: number;
  url: string;
  version: string;
  [k: string]: unknown;
}
/**
 * Reviewed same-target Windows ZIP families. The GitHub tag commit fills the
 * seven-hex filename slot between the numeric release and the chosen suffix.
 */
export interface ReviewedPackageChoicesV2 {
  choices: {
    [k: string]: string;
  };
  prefix: string;
  repository_id: number;
}
export interface UserPreparedRuntimeSpec {
  archive_name: string;
  archive_sha256: string;
  archive_size: number;
  executable: string;
  /**
   * Digest of the bounded, sorted immutable file inventory after extraction.
   */
  immutable_tree_sha256: string;
  /**
   * Opt in to a library-private directory through the port's reviewed environment binding.
   */
  library_user_data?: boolean;
  mutable_paths: string[];
  /**
   * Regular, single-link mutable selectors that must remain present before launch.
   * Contents remain player-owned and are never frozen or seeded by registration.
   */
  required_mutable_files?: string[];
  /**
   * Read-only, version-scoped source-selection semantics; never seeds settings.
   */
  settings_contract?: PreparedRuntimeSettingsContract | null;
  /**
   * Explicit consent to the exact runtime's non-owned, shared preferences.
   */
  shared_preferences?: PreparedSharedPreferencesContract | null;
  source_argument_extension: string | null;
  /**
   * Bind an authenticated relative-file-set directory through source_environment.
   * This does not materialize archives or authorize writes to the source.
   */
  source_directory_environment?: boolean;
  trust?: ExternalRuntimeTrust;
  version: string;
  [k: string]: unknown;
}
export interface ReviewedLaunchContractV1 {
  asset_rules?: {
    "linux-x86-64"?: AssetRules;
    "macos-aarch64"?: AssetRules;
    "macos-x86-64"?: AssetRules;
    "windows-x86-64"?: AssetRules;
  };
  /**
   * Optional restatement of the environment name prefix derived from the
   * port ID: its ASCII letters and digits, uppercased, followed by `_`. A
   * stem over 32 characters keeps its first 24 characters followed by the
   * first 8 uppercase hexadecimal digits of the SHA-256 of the port ID. Any
   * other value is refused.
   */
  environment_prefix?: string | null;
  launch?: {
    "linux-x86-64"?: LaunchValues;
    "macos-aarch64"?: LaunchValues;
    "macos-x86-64"?: LaunchValues;
    "windows-x86-64"?: LaunchValues;
  };
  package_format?: {
    "linux-x86-64"?: PackageFormat;
    "macos-aarch64"?: PackageFormat;
    "macos-x86-64"?: PackageFormat;
    "windows-x86-64"?: PackageFormat;
  };
}
export interface AssetRules {
  exclude?: string[];
  include?: string[];
  prerelease?: PrereleaseRule | null;
  /**
   * An exact tag or a literal tag prefix ending in a single asterisk.
   */
  tag_pattern?: string | null;
}
export interface LaunchValues {
  /**
   * Replaces the declaration's static argument list before adapter arguments.
   */
  arguments?: LaunchValue[] | null;
  environment?: {
    [k: string]: LaunchValue;
  };
}
export interface LaunchPathValue {
  path: LaunchPath;
}
/**
 * The parts of an extracted package whose change signals changed runtime
 * behavior: its top-level directories and every program or script (`.exe`,
 * `.appimage`, `.bat`, `.cmd`, `.ps1`, `.sh`, `.msi`, `.jar`, `.vbs`, `.lnk`, or
 * an executable mode bit on non-Windows packages). A single wrapper directory
 * (for example a versioned folder name) is looked through. Names and paths are
 * compared case-insensitively. Plain data files, documentation and libraries
 * (including DLLs) are not fingerprinted and may change between releases.
 */
export interface ReviewedPackageLayout {
  /**
   * Classify Linux executable-mode files by content: only files starting
   * with an ELF or `#!` header count, and verified ELF shared libraries do not.
   */
  classify_linux_programs_by_format?: boolean;
  /**
   * Lowercase top-level directory names of the package root, sorted.
   */
  directories: string[];
  /**
   * Lowercase package-relative paths (with `/`) of every program or script at
   * any depth, sorted.
   */
  executables: string[];
  /**
   * Exclude verified macOS shared libraries from this fingerprint.
   */
  ignore_verified_macos_libraries?: boolean;
}
export interface ReviewedPredecessorPackageLayout {
  artifact: ArtifactIdentity1;
  asset_id: number;
  channel: ReleaseChannel;
  layout: ReviewedPackageLayout;
  release_id: number;
  repository_id: number;
  tag: string;
}
/**
 * Port declaration for a disc image that Portcove unpacks into a runtime
 * directory. Limits and identifiers are evidence-bound; none are inferred.
 */
export interface DiscImageProfile {
  format: DiscImageFormat;
  /**
   * Explicit bound on the selected image in bytes; at most 16 GiB.
   */
  max_image_bytes: number;
  /**
   * Game identifiers accepted from the disc: the `default.xex`/`default.xbe`
   * title ID (eight hex digits), the PS2 `SYSTEM.CNF` boot serial or the PSP
   * `PARAM.SFO` `DISC_ID`. At least one is required.
   */
  product_codes: string[];
  [k: string]: unknown;
}
/**
 * Port declaration for producing a patched runtime file from two members of the
 * port's file-set source. Both inputs are pinned to one exact SHA-256 each; the
 * output is pinned by the port's single `runtime_source_hashes` entry.
 */
export interface RomPatchProfile {
  format: RomPatchFormat;
  /**
   * Accepted filenames of the file-set member holding the unmodified original.
   */
  original_filenames: string[];
  /**
   * The one original this patch applies to; also an accepted SHA-256 of its member.
   */
  original_sha256: string;
  /**
   * Accepted filenames of the file-set member holding the patch file.
   */
  patch_filenames: string[];
  /**
   * The one reviewed patch file; also an accepted SHA-256 of its member.
   */
  patch_sha256: string;
}
export interface RuntimeSourceTarget {
  destination: string;
  materialization: RuntimeSourceMaterialization;
  source_filenames: string[];
  [k: string]: unknown;
}
/**
 * Port binding for an Xbox 360 STFS package that `stfs-directory` extracts. The
 * header facts are compared before anything is extracted, so another game, a title
 * update or downloadable content is refused first. Requires staged-source capability 32.
 */
export interface StfsPackageProfile {
  /**
   * Accepted header content types as eight uppercase hex digits; currently only
   * `000D0000` (Xbox Live Arcade title).
   */
  content_types: string[];
  /**
   * Explicit bound on the selected package in bytes; at most 16 GiB.
   */
  max_package_bytes: number;
  /**
   * Accepted header title IDs as eight uppercase hex digits. At least one is required.
   */
  title_ids: string[];
}
export interface SourceCatalog {
  contracts: PortSourceContract[];
  evidence: CatalogEvidence[];
  identities: SourceIdentityProfile[];
  /**
   * Exact qualification facts. Legacy platform arrays remain on the port and
   * are never promoted into these records because they do not identify an
   * artifact, source variant, representation, or check contract.
   */
  qualification: SourceEvidence[];
  validators: SourceValidatorContract[];
}
export interface PortSourceContract {
  admission_mode: CatalogAdmissionMode;
  aliases: string[];
  applicability: SourceContractApplicability[];
  authority_ref: string;
  evidence_gap: string | null;
  evidence_ids: string[];
  id: string;
  immutable_review_url: string;
  live_review_url: string | null;
  /**
   * Required ROM identity for the selected upstream game and exact artifact.
   * This digests the padded, normalized N64 bytes the runtime checks.
   */
  n64_recomp_inputs_v1?: N64RecompOriginalInput[];
  port_id: string;
  profile_id: string;
  /**
   * An explicit one-time acceptance of the declared source integration for
   * compatible provider releases. Exact historical evidence stays exact.
   */
  release_policy?: SourceReleasePolicy | null;
  reviewed_at: string;
  role: PortSourceRole;
  supported_variant_ids: string[];
  tombstones: string[];
  validator_contract_id: string | null;
  /**
   * Upstream enumerates recognizable variants for an exact release. A
   * missing variant cannot reject setup. Historical lists keep their policy.
   */
  variant_list_recognition_only?: boolean;
}
export interface SourceContractApplicability {
  artifact_sha256: string | null;
  upstream_ref: string;
}
export interface N64RecompOriginalInput {
  artifact_sha256: string;
  game_id: string;
  rom_xxh3_64: string;
  upstream_ref: string;
}
export interface CatalogEvidence {
  authority: string;
  authority_ref: string;
  claim: string;
  id: string;
  immutable_url: string;
  live_url: string | null;
  reviewed_at: string;
  role: CatalogEvidenceRole;
}
export interface SourceIdentityProfile {
  aliases: string[];
  evidence_gap: string | null;
  id: string;
  kind: SourceIdentityKind;
  label: string;
  tombstones: string[];
  variants: SourceVariant[];
}
export interface SourceVariant {
  evidence_ids: string[];
  id: string;
  /**
   * Transitional schema-1 projection input. The schema-2 inspector must not
   * classify or admit this record, and contracts may not reference it.
   */
  legacy_projection_only?: boolean;
  product_codes: string[];
  region: string | null;
  representations: SourceRepresentation[];
  revision: string | null;
  title: string;
}
/**
 * Digests inside one record are conjunctive and describe one exact byte scope.
 * Separate records and representations are alternatives.
 */
export interface DigestIdentity {
  crc32: string | null;
  scope: DigestScope;
  sha1: string | null;
  sha256: string | null;
}
export interface SourceMemberIdentity {
  filenames: string[];
  id: string;
  identities: DigestIdentity[];
  label: string;
}
/**
 * Exact relative paths and bytes; distinct from the existing basename file set.
 */
export interface RelativeSourceMemberIdentity {
  id: string;
  path: string;
  sha256: string;
  size: number;
}
export interface SourceDiscIdentity {
  id: string;
  identities: DigestIdentity[];
  label: string;
  track_counts: number[];
  volume_ids: string[];
}
/**
 * One extracted file of a content-identified STFS package.
 */
export interface StfsContentMember {
  /**
   * Relative path inside the package, compared without regard to ASCII case.
   */
  path: string;
  sha256: string;
}
export interface SourceValidatorContract {
  evidence_ids: string[];
  id: string;
  protocol_version: string;
  tool_id: string;
}
export interface SourceProfile {
  accepted_extensions: string[];
  accepted_sha1: string[];
  accepted_sha256: string[];
  disc: DiscSourceProfile | null;
  id: string;
  kind: "file" | "file-set" | "relative-file-set" | "gamecube-disc" | "psx-disc" | "upstream-validated-disc";
  label: string;
  members: SourceMemberProfile[];
  [k: string]: unknown;
}
export interface DiscSourceProfile {
  discs: DiscIdentityProfile[];
  track_counts: number[];
  [k: string]: unknown;
}
export interface DiscIdentityProfile {
  accepted_sha1: string[];
  accepted_sha256: string[];
  accepted_volume_ids: string[];
  label: string;
  track_counts: number[];
  [k: string]: unknown;
}
export interface SourceMemberProfile {
  accepted_crc32: string[];
  accepted_filenames: string[];
  accepted_sha1: string[];
  accepted_sha256: string[];
  id: string;
  label: string;
  [k: string]: unknown;
}
export interface OutputCatalogDownloadCandidates {
  allowed: boolean;
  candidates: CatalogDownloadCandidate[];
  /**
   * Absent when an availability or provider refusal prevented discovery.
   */
  coverage: CatalogDownloadCoverage | null;
  default_destination_parent: string | null;
  /**
   * The download hold that applies on this device. When it withholds the
   * offer, `reason` carries its authored explanation.
   */
  download_hold?: DownloadHoldSummary | null;
  packages: CatalogPackageAssessment[];
  port_id: string;
  reason: string | null;
  recommendation_reason: string;
  recommended_asset_id: CatalogDownloadAssetId | null;
  /**
   * Present when the listing download is refused because another route
   * serves this host; `reason` carries the same player explanation.
   */
  refusal?: CatalogDownloadRefusal | null;
  releases: CatalogDownloadRelease[];
  selected_release_id: CatalogDownloadReleaseId | null;
  upstream_url: string;
  [k: string]: unknown;
}
export interface CatalogDownloadCandidate {
  asset_id: CatalogDownloadAssetId;
  can_extract: boolean;
  download_url: string;
  name: string;
  release_id: CatalogDownloadReleaseId;
  release_tag: string;
  release_url: string;
  sha256: string | null;
  size: number;
  [k: string]: unknown;
}
export interface CatalogDownloadCoverage {
  candidate_limit: number;
  /**
   * All assets from the returned published releases are represented.
   */
  candidates_complete: boolean;
  /**
   * Files that could not enter this provider's qualified download route.
   */
  limitations?: string[];
  /**
   * A short first page established the end of the visible release history.
   */
  release_history_complete: boolean;
  release_limit: number;
  /**
   * Published releases whose dedicated asset inventory was fully inspected.
   */
  releases_checked: number;
  [k: string]: unknown;
}
/**
 * The download hold that applies to one listing on this device. Presentation
 * only: it grants nothing, and every offer and download repeats the full check.
 */
export interface DownloadHoldSummary {
  /**
   * The authored explanation of the deciding hold: supporting evidence for
   * details, not a player summary.
   */
  explanation: string;
  extent: DownloadHoldExtent;
  /**
   * Core withholds the whole download offer on this device. A scoped hold
   * leaves other releases or packages to the offer's own checks.
   */
  offer_withheld: boolean;
  reason: RestrictionReason;
  tracking_issue?: number | null;
}
export interface CatalogPackageAssessment {
  asset_id: CatalogDownloadAssetId;
  reason: string;
  suitability: string;
  [k: string]: unknown;
}
export interface CatalogDownloadRelease {
  assets_complete: boolean;
  /**
   * The listing hold that keeps this release from being chosen for
   * download on this device. A held release is listed as unavailable; the
   * offer and the final check on the bytes still decide every package.
   */
  hold?: DownloadHoldSummary | null;
  id: CatalogDownloadReleaseId;
  preview: boolean;
  tag: string;
  [k: string]: unknown;
}
export interface OutputCatalogDownloadPreview {
  artifact: CatalogDownloadCandidate;
  destination_path: string;
  preview_sha256: string;
  request: CatalogDownloadRequest;
  [k: string]: unknown;
}
export interface CatalogDownloadRequest {
  asset_id: CatalogDownloadAssetId;
  destination_parent: string;
  extract_archive: boolean;
  port_id: string;
  release_id: CatalogDownloadReleaseId;
}
/**
 * Independently versioned directory projection. Format 2 can restrict fresh
 * downloads; format 3 adds game/edition identity; format 4 adds inert observations
 * and reason-bearing display overrides/maintenance. No format grants operations.
 */
export interface CatalogListingDocument {
  format_version: number;
  listings: PortListing[];
}
/**
 * Descriptive project information. A listing never grants managed installation,
 * executable selection, source access or ownership of an external directory.
 */
export interface PortListing {
  artwork?: IgdbArtwork | null;
  /**
   * A dated discovery fact, not a managed support or artifact admission decision.
   */
  availability: "unknown" | "packages" | "source-only" | "unavailable";
  /**
   * Authored exception takes precedence over observations only with this reason.
   */
  availability_override_reason?: string | null;
  /**
   * Display samples of a project's constituent games. Requires listing format 11.
   */
  collection_covers?: IgdbArtwork[] | null;
  /**
   * Inert optional advisory envelope. Invalid/future content is unavailable as advice,
   * never an acquisition restriction or an operation grant. Requires listing format 7.
   */
  compatibility?: unknown;
  /**
   * Advisory literal filename hints for an upstream-owned download. They do
   * not authenticate a package or grant installation/execution ownership.
   */
  download_asset_hints?: {
    "linux-x86-64"?: string[];
    "macos-aarch64"?: string[];
    "macos-x86-64"?: string[];
    "windows-x86-64"?: string[];
  };
  /**
   * Legacy projection of `restrictions` for older readers: the explanation
   * of the first hold naming Download. It grants nothing.
   */
  download_block_reason?: string | null;
  /**
   * Reviewed pages where the upstream developers accept funding, normally taken
   * from the project's `FUNDING.yml` at authoring time. Descriptive only: public
   * HTTPS links that grant nothing. Requires listing format 10; when present it
   * is never empty, so an earlier strict reader never meets an inert empty key.
   */
  funding_urls?: string[] | null;
  id: string;
  /**
   * Optional descriptive implementation methods and dependencies. Malformed or future
   * content is unavailable as explanation and never changes operation authority.
   */
  implementation?: unknown;
  issue_number?: number | null;
  /**
   * The UTC date (`YYYY-MM-DD`) this listing was first added to the directory.
   * Descriptive only: it orders a "Recently added" view and grants nothing.
   * Requires listing format 9.
   */
  listed_at?: string | null;
  manual_setup?: ManualSetupGuide | null;
  media?: CatalogMediaAsset[];
  /**
   * Reviewed community links for this listing. Requires listing format 16.
   */
  mod_portals?: ListingModPortal[];
  name: string;
  /**
   * Exact official definition to check from this listing. It confers no
   * acquisition or runtime ownership and requires listing format 18.
   */
  official_setup_id?: string | null;
  original_game?: OriginalGameIdentity | null;
  original_game_title?: string | null;
  /**
   * Empty means unknown; it is not an execution compatibility declaration.
   */
  platforms: Platform[];
  /**
   * Labeled GitHub stars of this listing's own project repository (format 22).
   * Never a quality, release, admission or recommendation input.
   */
  project_popularity?: ListingProjectPopularity | null;
  project_url: string;
  /**
   * Initial self-service release choice only; never the installed update policy.
   */
  recommended_download_channel?: ReleaseChannel | null;
  release_maintenance?: ListingReleaseMaintenance | null;
  release_url?: string | null;
  /**
   * Typed acquisition restrictions. Requires listing format 14.
   */
  restrictions?: AcquisitionRestriction[];
  setup_url?: string | null;
  summary: string;
  /**
   * The listing's own GitHub project states in a reviewed README line that the
   * port supports mods, and no mod website is known (format 23). An
   * explanation only: it grants no website, browse, install or folder action.
   */
  upstream_mod_support?: ListingUpstreamModSupport | null;
  /**
   * Accepted descriptive observation, never a package or execution grant.
   */
  upstream_observation?: ListingUpstreamObservation | null;
  variant_label?: string | null;
}
/**
 * A reviewed link to a mod community for this exact listing.
 */
export interface ListingModPortal {
  id: string;
  instructions: string;
  name: string;
  site: ModPortalSite;
  url: string;
}
/**
 * Repository interest observed separately from release facts. Absence means
 * unknown; `stargazers: Some(0)` is a real zero. A `held` identity carries no
 * count, and an `unavailable` attempt can keep the last-good count with its
 * original clock, which a reader shows as stale after `fresh_until`.
 */
export interface ListingProjectPopularity {
  attempted_at: string;
  fresh_until: string | null;
  /**
   * Last successful read or conditional revalidation.
   */
  observed_at: string | null;
  provider: ListingPopularityProvider;
  /**
   * Current canonical `owner/name`, which may differ after a same-ID rename.
   */
  repository: string;
  /**
   * Stable provider identity; the count belongs to this exact repository.
   */
  repository_id: number | null;
  stargazers: number | null;
  status: ListingPopularityStatus;
}
export interface ListingReleaseMaintenance {
  /**
   * Derived from accepted direct contracts, not independently maintained versions.
   */
  pinned_releases: ListingPinnedRelease[];
  reason: string;
  reconsider_when: string;
}
export interface ListingPinnedRelease {
  platform: Platform;
  published_at: string | null;
  version: string;
}
export interface AcquisitionRestriction {
  effect: RestrictionEffect;
  /**
   * Authored explanation, shown by the CLI and in Desktop's technical
   * details; required for a hold and refused for a permit.
   */
  explanation?: string | null;
  /**
   * Stable within its carrier; the key for review and transition checks.
   */
  id: string;
  operations: RestrictedOperation[];
  /**
   * Descriptive; required for a hold and refused for a permit.
   */
  reason?: RestrictionReason | null;
  reconsider_when?: ReconsiderCondition[];
  scope?: RestrictionScope;
  tracking_issue?: number | null;
}
/**
 * Each empty list leaves that dimension unconstrained.
 */
export interface RestrictionScope {
  artifacts?: RestrictedArtifact[];
  components?: RestrictedComponent[];
  /**
   * Source catalog identity or profile ids.
   */
  inputs?: string[];
  platforms?: Platform[];
  /**
   * Exact release versions or tags.
   */
  releases?: string[];
}
export interface RestrictedArtifact {
  asset_name?: string | null;
  sha256: string;
  version: string;
}
/**
 * Where the upstream project said it supports mods, and when the README lane
 * last saw that statement. A listing carries this or mod websites, never both.
 */
export interface ListingUpstreamModSupport {
  fresh_until: string;
  /**
   * 1-based line holding the reviewed statement in that blob.
   */
  line: number;
  observed_at: string;
  provider: ListingPopularityProvider;
  readme_blob_sha: string;
  /**
   * The README the provider served, by path and Git blob.
   */
  readme_path: string;
  /**
   * Current canonical `owner/name`.
   */
  repository: string;
  /**
   * Stable provider identity of the listing's own project repository.
   */
  repository_id: number;
  /**
   * SHA-256 of the normalized statement line.
   */
  statement_sha256: string;
}
export interface ListingUpstreamObservation {
  attempted_at: string;
  facts_sha256: string | null;
  fresh_until: string | null;
  observed_at: string | null;
  provider: string;
  release_limit: number;
  releases: ListingObservedRelease[];
  repository: string;
  repository_id: number | null;
  status: ListingObservationStatus;
}
export interface ListingObservedRelease {
  assets: ListingObservedAsset[];
  assets_complete: boolean;
  id: CatalogDownloadReleaseId;
  provider_prerelease: boolean;
  published_at: string;
  release_url: string;
  version: string;
}
export interface ListingObservedAsset {
  id: number;
  name: string;
  /**
   * Descriptive authored filename hints, never execution capabilities.
   */
  platform_hints: Platform[];
  /**
   * Provider-reported claim; this does not verify downloaded bytes.
   */
  sha256: string | null;
  size: number;
  url: string;
}
export interface CatalogProvenance {
  catalog_sha256: string;
  expires_at: number | null;
  /**
   * Stable codes in the same order as the legacy diagnostic strings.
   */
  fallback_codes?: CatalogFallbackCode[];
  fallback_reasons: string[];
  key_id: string | null;
  origin: CatalogOrigin;
  sequence: number | null;
  [k: string]: unknown;
}
export interface OutputCatalogStatus {
  can_rollback: boolean;
  can_use_cached: boolean;
  highest_sequence: number;
  provenance: CatalogProvenance;
  state_sha256: string;
  trusted_keys: CatalogTrustKey[];
  updates_enabled: boolean;
  [k: string]: unknown;
}
export interface CatalogTrustKey {
  key_id: string;
  public_key: string;
  [k: string]: unknown;
}
export interface OutputCatalogUpdatePlan {
  changed_port_ids: string[];
  changed_ports: CatalogChangedPort[];
  current: CatalogProvenance;
  envelope_sha256: string;
  expires_at: number;
  issued_at: number;
  key_id: string;
  plan_sha256: string;
  sequence: number;
  source: CatalogUpdateSource;
  [k: string]: unknown;
}
export interface CatalogChangedPort {
  id: string;
  name: string;
  [k: string]: unknown;
}
export interface OutputCheckBatchOutcome {
  /**
   * An update check a provider request limit stopped: not checked, update state
   * unknown; the next check starts with it.
   */
  deferred?: UpdateCheckDeferral | null;
  error: FailureReport | null;
  ok: boolean;
  port_id: string;
  result: UpdateCheck | null;
  [k: string]: unknown;
}
/**
 * An update check that did not run because a provider allowance or throttle
 * stopped it (a refusal, a deferral within the same bulk check, or a rate-limited
 * answer). The game's update state is unknown, never "checked" or "up to date";
 * the next bulk check after `resets_at` starts with it.
 */
export interface UpdateCheckDeferral {
  /**
   * True when the provider reported `resets_at`; false when Portcove estimated it.
   */
  reset_reported: boolean;
  /**
   * When the allowance is expected to reopen, in Unix seconds, if known.
   */
  resets_at: number | null;
  [k: string]: unknown;
}
export interface DatReferenceStatus {
  entry_count: number;
  file_count: number;
  id: string;
  message: string;
  /**
   * Sanitized name from the DAT header, for example `Sony - PlayStation`.
   */
  name: string;
  path: string;
  state: DatReferenceState;
  version?: string | null;
  [k: string]: unknown;
}
export interface OutputDefinitionAuthorityProvisioning {
  changed: boolean;
  review: DefinitionAuthorityReview;
  [k: string]: unknown;
}
export interface DefinitionAuthorityReview {
  compiled_anchor_sha256: string | null;
  configured: boolean;
  expected_plan: string;
  installed: boolean;
  installed_anchor_sha256: string | null;
  library_id: string;
  provisioning_schema: number;
  [k: string]: unknown;
}
export interface OutputDefinitionCapabilityReport {
  capability_contract_schema: number;
  checks: DefinitionCapabilityResult[];
  compatible: boolean;
  [k: string]: unknown;
}
export interface DefinitionCapabilityResult {
  installed_version: number | null;
  outcome: DefinitionCapabilityOutcome;
  requirement: DefinitionCapabilityRequirement;
  [k: string]: unknown;
}
export interface DefinitionCapabilityRequirement {
  maximum_version: number;
  minimum_version: number;
  template: string;
}
export interface OutputDefinitionCapabilityRequest {
  capability_contract_schema: number;
  required_capabilities: DefinitionCapabilityRequirement[];
}
export interface OutputDefinitionRefresh {
  disposition: DefinitionRefreshDisposition;
  eligibility: DefinitionEligibility | null;
  launch_assessment_changed: boolean;
  namespace: string;
  policy_changed: boolean;
  refresh_schema: number;
  selection: DefinitionSelectionStatus;
  stable_id: string;
  [k: string]: unknown;
}
export interface DefinitionSelectionStatus {
  can_rollback: boolean;
  replay_floor: DefinitionReplayFloor | null;
  revision: number;
  selected: DefinitionSelectionIdentity | null;
  [k: string]: unknown;
}
/**
 * Highest authenticated metadata identities accepted with a selected definition snapshot.
 *
 * The floor is inert until a later catalog-selection transaction persists it. Each digest is
 * the canonical signed body for that TUF role, excluding replaceable signature bytes.
 */
export interface DefinitionReplayFloor {
  definitions_sha256: string;
  definitions_version: number;
  index_sha256: string;
  root_sha256: string;
  root_version: number;
  snapshot_sha256: string;
  snapshot_version: number;
  targets_sha256: string;
  targets_version: number;
  timestamp_sha256: string;
  timestamp_version: number;
  [k: string]: unknown;
}
export interface OutputDestinationArtworkBytes {
  handoff: DestinationArtworkHandoff;
  /**
   * Exact bounded original bytes, with no resize, crop, URL or filesystem path.
   */
  original: number[];
}
/**
 * An observation, never provider permission, destination ownership or write consent.
 * Portrait exposes the validated local cover original; hero banner and landscape
 * cover expose the validated local detail or landscape original only when it is
 * wider than tall. Catalog defaults remain explicit unavailable states; nothing is
 * synthesized, cropped or resized from another role or cache.
 */
export interface DestinationArtworkHandoff {
  /**
   * Provider credits for the selected local image, shown by a destination that
   * presents the image; empty for a purely local import and every other source.
   */
  attribution: DestinationArtworkAttribution[];
  choice: DestinationArtworkChoice | null;
  content: DestinationArtworkContent;
  handoff_schema: number;
  library: LibraryIdentity;
  port_id: string;
  role: DestinationArtworkRole;
  selected_asset_sha256: string | null;
  source: DestinationArtworkSource;
}
export interface DestinationArtworkAttribution {
  asset_id: number;
  author_name: string;
  author_steam64: string | null;
  fetched_at: number;
  game_id: number;
  provider: ArtworkProvider;
  role: DestinationArtworkRole;
  source_url: string;
}
export interface DestinationArtworkChoice {
  asset_sha256: string | null;
  port_id: string;
  revision: number;
  slot: DestinationArtworkSlot;
}
/**
 * Durable library identity and its current effective location.
 */
export interface LibraryIdentity {
  /**
   * Opaque identity, preserved by managed moves; not an authentication token.
   */
  id: string;
  /**
   * Current location, which may differ from the root originally requested.
   */
  root: string;
  [k: string]: unknown;
}
export interface OutputDoctor {
  catalog_port_count: number;
  catalog_provenance: CatalogProvenance;
  host_tools: HostToolStatus[];
  installed_port_count: number;
  library: StorageSummary;
  platform: Platform;
  registered_source_count: number;
  repair: RepairPlan;
  [k: string]: unknown;
}
export interface HostToolStatus {
  configuration_variable: string;
  display_name: string;
  id: string;
  official_url: string;
  path: string | null;
  purpose: string;
  source: HostToolSource | null;
  state: HostToolState;
  [k: string]: unknown;
}
export interface StorageSummary {
  library_root: string;
  volume_available_bytes: number;
  volume_total_bytes: number;
  [k: string]: unknown;
}
export interface RepairPlan {
  generated_at: number;
  items: RepairItem[];
  /**
   * Absent in older reports. A successful current enumeration can still
   * contain invalid rows and is never proof that operations may be recovered.
   */
  journal_diagnostics?: JournalDiagnostics | null;
  [k: string]: unknown;
}
export interface RepairItem {
  kind: RepairItemKind;
  message: string;
  operation_id: string | null;
  path: string | null;
  port_id: string | null;
  proposed_action: string;
  [k: string]: unknown;
}
/**
 * Complete SQL enumeration is distinct from successful row interpretation.
 * This is observation only; even a decoded row is not proof of recoverability.
 */
export interface JournalDiagnostics {
  decoded_rows: number;
  enumerated_rows: number;
  enumeration_complete: boolean;
  problems: JournalRowProblem[];
  /**
   * False when malformed state prevents dependent orphan/backup assessments.
   */
  related_assessments_complete: boolean;
  [k: string]: unknown;
}
export interface JournalRowProblem {
  /**
   * Bounded untrusted observations. Absent if unreadable or unsafe to display.
   */
  operation_id: string | null;
  operation_kind: string | null;
  port_id: string | null;
  /**
   * Static explanation; never raw JSON, parser text, paths or environment data.
   */
  reason: string;
  /**
   * Local SQLite locator, never an operation capability or filesystem path.
   */
  rowid: number;
  stage: JournalValidationStage;
  [k: string]: unknown;
}
/**
 * A read-only preview of saving one release as this port's maintenance target.
 */
export interface OutputExactReleaseReview {
  review_sha256: string;
  selection: ExactReleaseSelection;
  [k: string]: unknown;
}
export interface ExternalRuntimePreview {
  archive_sha256: string;
  executable: string;
  immutable_file_count: number;
  immutable_tree_sha256: string;
  path: string;
  port_id: string;
  preview_sha256: string;
  shared_preferences?: SharedPreferencesReview | null;
  user_selected?: UserSelectedLaunch | null;
  version: string;
  [k: string]: unknown;
}
export interface SharedPreferencesReview {
  binding: AcceptedSharedPreferencesBinding;
  local_fallback_path: string | null;
  local_fallback_present: boolean;
  present: boolean;
}
/**
 * Review of a location change for the same retained external installation.
 * No files are moved, adopted, deleted or upgraded by this operation.
 */
export interface OutputExternalRuntimeRelinkPreview {
  external_files_will_be_preserved: boolean;
  port_id: string;
  preview_sha256: string;
  previous_path: string;
  proposed: ExternalRuntimePreview;
  registration_id: string;
  [k: string]: unknown;
}
export interface OutputExternalRuntimeRemovalPreview {
  external_files_will_be_preserved: boolean;
  path: string;
  port_id: string;
  preview_sha256: string;
  version: string;
  [k: string]: unknown;
}
export interface OutputGameComparison {
  assessment: PortRecommendationAssessment | null;
  edition_id: string | null;
  editions: ComparisonEdition[];
  environment_id: string;
  evaluated_at: number;
  format_version: number;
  game_id: string | null;
  input_id: string;
  limitations: string[];
  platform: Platform;
  policy_version: string;
  ports: ComparisonPort[];
  required_capabilities: string[];
  source_context_is_hypothetical: boolean;
  source_profile_ids: string[];
  /**
   * Catalog names of profiles named by recommendation conditions.
   */
  source_profile_labels?: {
    [k: string]: string;
  };
  [k: string]: unknown;
}
export interface PortRecommendationAssessment {
  candidates: RecommendationCandidateAssessment[];
  comparable: RecommendationScope[];
  evaluated_at: number;
  evidence_snapshot_id: string;
  policy_version: string;
  recommended: RecommendationScope | null;
  /**
   * Conditions of the recommended starting point; empty when unconditional.
   */
  recommended_conditions?: RecommendationCondition[];
  /**
   * Feed this union back through the existing observation store on refresh.
   * Corrections do not erase original failure evidence.
   */
  retained_regressions: RecommendationRegression[];
  status: PortRecommendationStatus;
  [k: string]: unknown;
}
export interface RecommendationCandidateAssessment {
  /**
   * Conditions of eligible advice, such as original files to register first.
   */
  conditions?: RecommendationCondition[];
  dimensions: RecommendationDimensionAssessment[];
  evidence: RecommendationEvidenceAssessment[];
  /**
   * Coverage of this policy's evidence, not probability of successful play.
   */
  evidence_coverage_permille: number;
  operation_eligibility: RecommendationOperationEligibility;
  /**
   * Diagnostic 0..10000, never a cross-game public quality score. All-unknown
   * evidence is None, not a displayed neutral 50/100.
   */
  ranking_score_basis_points: number | null;
  reasons: RecommendationReason[];
  recommendation_eligible: boolean;
  required_capabilities: {
    [k: string]: RecommendationRequirement;
  };
  scope: RecommendationScope;
  unresolved_regression_ids: string[];
  [k: string]: unknown;
}
export interface RecommendationDimensionAssessment {
  dimension: RecommendationDimension;
  evidence_ids: string[];
  rating: number | null;
  state: RecommendationDimensionState;
  strength_permille: number;
  weight_percent: number;
  [k: string]: unknown;
}
export interface RecommendationEvidenceAssessment {
  disposition: RecommendationEvidenceDisposition;
  evidence: RecommendationEvidence;
  [k: string]: unknown;
}
export interface RecommendationEvidence {
  claim: RecommendationClaim;
  dimension: RecommendationDimension;
  explanation: string;
  id: string;
  kind: RecommendationEvidenceKind;
  observed_at: number;
  scope: RecommendationScope;
  source: string;
  /**
   * Explicit accepted corrections, never implicit latest-report-wins ordering.
   */
  supersedes: string[];
}
export interface RecommendationScope {
  /**
   * Accepted artifact identity, not a mutable tag or download URL.
   */
  artifact_id: string;
  edition_id: string;
  /**
   * Explicit relevant environment identity; not inferred from the current host.
   * Only device-specific facts (performance) require it to match the context;
   * see [`RecommendationDimension::environment_specific`].
   */
  environment_id: string;
  game_id: string;
  platform: Platform;
  port_id: string;
  release_id: string;
  route_id: string;
  source_profile_id: string;
}
export interface RecommendationRegression {
  affected_scope: RecommendationScope1;
  /**
   * Missing in legacy history: retain the failure, withhold automatic correction.
   */
  dimension: RecommendationDimension | null;
  explanation: string;
  id: string;
  observed_at: number;
  source: string;
}
/**
 * Retain the originally affected artifact as provenance. A new artifact does
 * not itself resolve this accepted failure for the same route/environment.
 */
export interface RecommendationScope1 {
  /**
   * Accepted artifact identity, not a mutable tag or download URL.
   */
  artifact_id: string;
  edition_id: string;
  /**
   * Explicit relevant environment identity; not inferred from the current host.
   * Only device-specific facts (performance) require it to match the context;
   * see [`RecommendationDimension::environment_specific`].
   */
  environment_id: string;
  game_id: string;
  platform: Platform;
  port_id: string;
  release_id: string;
  route_id: string;
  source_profile_id: string;
}
export interface ComparisonEdition {
  evidence_urls: string[];
  id: string;
  system: string | null;
  title: string;
  [k: string]: unknown;
}
export interface ComparisonPort {
  declared_platforms: Platform[];
  edition_ids: string[];
  followed: boolean;
  freshness: ComparisonFreshness;
  installed: boolean;
  launch_ready: boolean;
  limitations: string[];
  metadata: RecommendationMetadataState;
  name: string;
  offered_identity: string | null;
  offered_release: ComparisonRelease | null;
  /**
   * Existing Core assessment, not recommendation policy. Never an execution token.
   */
  operation:
    | {
        kind: "allowed";
        [k: string]: unknown;
      }
    | {
        kind: "unknown";
        reason: string;
        [k: string]: unknown;
      }
    | {
        kind: "held";
        reason: string;
        [k: string]: unknown;
      }
    | {
        kind: "awaiting-original-files";
        reason: string;
        source_profile_ids: string[];
        [k: string]: unknown;
      };
  port_id: string;
  project_url: string;
  source_health: SourceHealth | null;
  source_profile_ids: string[];
  /**
   * A single current observed change, deduplicated by exact release/artifact identity.
   */
  update_notice: ComparisonUpdateNotice | null;
  [k: string]: unknown;
}
export interface ComparisonFreshness {
  last_attempt_at: number | null;
  /**
   * Successful provider resolution may use the provider's existing cache. This
   * is deliberately not labelled a fresh network request or upstream change time.
   */
  last_successful_resolution_at: number | null;
  offered_identity_changed_at: number | null;
  state: ComparisonReleaseState;
  [k: string]: unknown;
}
export interface ComparisonRelease {
  artifact_sha256: string;
  asset_name: string;
  channel: ReleaseChannel;
  published_at: string | null;
  size: number;
  version: string;
}
export interface ComparisonUpdateNotice {
  artifact_sha256: string;
  identity: string;
  observed_at: number;
  version: string;
  [k: string]: unknown;
}
export interface OutputGameComparisonRequest {
  edition_id: string | null;
  /**
   * An explicit observation environment, not a claim that this machine matches it.
   * Omission uses an unqualified environment: platform-level evidence for the
   * exact release still applies, device-specific performance evidence does not.
   */
  environment_id: string | null;
  /**
   * Explicit replay clock. Adapters must not replace a supplied clock.
   */
  evaluated_at: number | null;
  platform: Platform | null;
  /**
   * A current or retained listing. Only explicit original-game IDs relate alternatives.
   */
  port_id: string;
  /**
   * Reuse the existing provider's conditional requests, cache and network limits.
   */
  refresh: boolean;
  required_capabilities: string[];
  /**
   * Catalog profile IDs only. Omission uses this library's explicit registrations;
   * presence describes a hypothetical source context, not a fresh file verification.
   */
  source_profile_ids: string[] | null;
}
/**
 * Explicit refresh inputs. Inspection reports are never accepted from a client.
 */
export interface OutputGameFileQueryRequest {
  limits: RegisteredSourceInspectionLimits;
  maximum_age_seconds: number;
  routes: GameFileRouteRequest[];
}
export interface RegisteredSourceInspectionLimits {
  /**
   * Cooperative deadline, checked between reads; does not interrupt blocked filesystem calls.
   */
  max_elapsed_ms: number;
  max_file_bytes: number;
  max_hash_bytes: number;
}
export interface GameFileRouteRequest {
  channel: ReleaseChannel;
  platform: Platform;
  port_id: string;
  route: GameFileRouteKind;
}
export interface OutputGameFileQuerySnapshot {
  catalog_binding_sha256: string;
  expires_at: number;
  library: LibraryIdentity;
  observed_at: number;
  registration_sha256: string;
  routes: GameFileRouteProjection[];
  schema_version: number;
  selection_sha256: string;
  [k: string]: unknown;
}
export interface GameFileRouteProjection {
  channel: ReleaseChannel;
  contract_id: string | null;
  identity: SourceIdentity | null;
  platform: Platform;
  port_id: string;
  reason: GameFileQueryReason;
  route: GameFileRouteKind;
  route_definition_sha256: string | null;
  route_instance_sha256: string | null;
  /**
   * Digest of the complete registered instance, never its private path.
   */
  source_instance_sha256: string | null;
  state: GameFileQueryState;
  [k: string]: unknown;
}
export interface GameFileRoot {
  availability: GameFileRootAvailability;
  created_at: number;
  id: string;
  path: string;
  updated_at: number;
  [k: string]: unknown;
}
export interface OutputGameFileScanMatchPage {
  candidates: SourceRecord[];
  kind: GameFileScanMatchKind;
  next_offset: number | null;
  offset: number;
  preliminary_selections: SourceInspection[];
  /**
   * Absent when the current report keeps every match inline.
   */
  scan_id: string | null;
  /**
   * Matches of this kind (inside `root_id`, when given).
   */
  total: number;
  [k: string]: unknown;
}
export interface SourceRecord {
  /**
   * Versioned facts observed when this registration was created. Legacy rows and
   * metadata omit this field rather than guessing a schema-2 variant.
   */
  observed_identity?: ObservedSourceIdentity | null;
  path: string;
  profile_id: string;
  sha256: string;
  size: number;
  storage_sha256: string;
  storage_size: number;
  updated_at: number;
  [k: string]: unknown;
}
/**
 * Durable, catalog-independent facts observed when a source registration is written.
 * Classification and admission are intentionally recomputed from the active catalog.
 */
export interface ObservedSourceIdentity {
  archive_member_name?: string | null;
  components?: ObservedSourceComponent[];
  digests: ObservedSourceDigest[];
  schema_version: number;
  validator?: ObservedSourceValidator | null;
  [k: string]: unknown;
}
export interface ObservedSourceComponent {
  digests: ObservedSourceDigest[];
  id: string;
  kind: SourceComponentKind;
  name: string | null;
  size: number;
  track_count: number | null;
  volume_id: string | null;
  [k: string]: unknown;
}
export interface ObservedSourceDigest {
  algorithm: SourceDigestAlgorithm;
  scope: DigestScope;
  size: number;
  value: string;
  [k: string]: unknown;
}
export interface ObservedSourceValidator {
  contract_id: string;
  protocol_version: string;
  result: SourceValidatorResult;
  tool_id: string;
  [k: string]: unknown;
}
/**
 * Facts returned by read-only inspection. A record is present only when the
 * admission state permits existing callers to register or use the source.
 */
export interface SourceInspection {
  archive_member_name?: string | null;
  assessment: SourceAssessment;
  components: ObservedSourceComponent[];
  /**
   * Integrity checks that did not pass but did not decide admission, such as an STFS
   * hash-tree mismatch on a package already proven by its exact whole-file digest.
   */
  integrity_advisories?: string[];
  message: string;
  observed_digests: ObservedSourceDigest[];
  path: string;
  profile_id: string;
  record: SourceRecord | null;
  validator?: ObservedSourceValidator | null;
  [k: string]: unknown;
}
/**
 * One page of the current saved-folder scan's retained matches.
 */
export interface OutputGameFileScanMatchQuery {
  kind: GameFileScanMatchKind;
  /**
   * 1 to 512 matches.
   */
  limit: number;
  offset: number;
  /**
   * Only matches for this source profile.
   */
  profile_id?: string | null;
  /**
   * Only matches inside this saved folder.
   */
  root_id?: string | null;
  /**
   * The scan the caller is paging; a different current scan is a conflict.
   */
  scan_id?: string | null;
  [k: string]: unknown;
}
export interface GameFileScanSnapshot {
  catalog_sha256: string;
  completed_at: number;
  continuation?: unknown;
  coverage?: GameFileScanCoverage | null;
  format_version: number;
  freshness: GameFileScanFreshness;
  limits: SourceDiscoveryLimits | null;
  /**
   * Where the scan's retained matches live. When present, the report's
   * `candidates` and `preliminary_selections` are only a bounded preview
   * and every match is read in pages. Absent means every match is inline
   * in the report (older formats).
   */
  matches?: GameFileScanMatchSummary | null;
  report: SourceDiscoveryReport;
  roots: GameFileRoot[];
  [k: string]: unknown;
}
export interface GameFileScanCoverage {
  batch_entries_examined: number;
  batches: number;
  can_resume: boolean;
  entries_relisted: number;
  frontier_exhausted: boolean;
  metadata_checks: number;
  /**
   * File identities (one per file and representation) reused because the
   * recorded metadata and inspector version still match. Never admission.
   */
  observations_reused: number;
  pending_directories: number;
  prior_member_rechecks: number;
  remaining_entries: number | null;
  restart_required: boolean;
  [k: string]: unknown;
}
export interface SourceDiscoveryLimits {
  max_candidates: number;
  max_depth: number;
  max_entries: number;
  max_file_bytes: number;
  max_hash_bytes: number;
  [k: string]: unknown;
}
/**
 * Totals for one saved-folder scan's retained matches. The preview in the
 * report holds the first matches in page order, exact matches first.
 */
export interface GameFileScanMatchSummary {
  exact_matches: number;
  preliminary_selections: number;
  /**
   * Whether the report's preview holds every retained match.
   */
  preview_complete: boolean;
  scan_id: string;
  [k: string]: unknown;
}
export interface SourceDiscoveryReport {
  candidates: SourceRecord[];
  entries_examined: number;
  files_hashed: number;
  hash_bytes: number;
  issues: SourceDiscoveryIssue[];
  issues_omitted: number;
  limits_reached: SourceDiscoveryLimit[];
  /**
   * Preliminary selections are not exact matches and their pinned validator has not run.
   */
  preliminary_selections?: SourceInspection[];
  searched_profiles: string[];
  searched_roots: string[];
  symlinks_skipped: number;
  [k: string]: unknown;
}
export interface SourceDiscoveryIssue {
  /**
   * Profiles whose bounded direct inspection can check this skipped file.
   */
  direct_check_profiles?: string[];
  message: string;
  path: string | null;
  profile_id: string | null;
  [k: string]: unknown;
}
/**
 * Exact registered-input review for the first managed installation.
 */
export interface GameInstallPlan {
  package_choice?: string | null;
  plan: InstallPlan;
  plan_sha256: string;
  /**
   * The exact existing copy that execution will activate, if any.
   */
  selected_install: InstallRecord | null;
  [k: string]: unknown;
}
export interface InstallPlan {
  action: InstallPlanAction;
  /**
   * Required recipe inputs in addition to the primary release and bundled runtime.
   * These are cold acquisition quantities; existing cache reuse is not guaranteed.
   */
  auxiliary_downloads?: ReleaseAsset[];
  bundled_runtime: BundledRuntime | null;
  channel: ReleaseChannel;
  download_bytes: number;
  exact_release?: ExactReleaseSelection | null;
  output_location: PortOutputLocation;
  platform: Platform;
  port_id: string;
  preservation_notices?: string[];
  release: ResolvedRelease;
  /**
   * Microsoft runtimes the program of the verified package this plan would
   * activate most likely needs, and whether this Windows host has them. Read
   * before activation only when that package is already on this computer (a
   * staged or retained copy). Absent when it was not assessed: a download
   * plan, a non-Windows host or a program that is not a Windows program.
   * Informational: outside review digests, and it never blocks or changes
   * installation or activation.
   */
  runtime_prerequisites?: RuntimePrerequisiteReport | null;
  shared_preferences?: ManagedSharedPreferencesReview | null;
  source_requirements: InstallSourceRequirement[];
  storage: StorageSummary;
  /**
   * Execution's temporary free-space floor, not a final installed-size estimate.
   */
  temporary_space?: InstallSpaceRequirement | null;
  [k: string]: unknown;
}
/**
 * Microsoft runtimes the active installation's launch program most likely
 * needs. Derived on request; nothing is stored.
 */
export interface RuntimePrerequisiteReport {
  host: RuntimeHostCheck;
  inspection: RuntimeInspection;
  requirements: RuntimePrerequisite[];
  [k: string]: unknown;
}
export interface RuntimePrerequisite {
  /**
   * Architecture of the launch program; absent for an architecture Portcove
   * does not assess.
   */
  architecture?: WindowsArchitecture | null;
  /**
   * Microsoft's official download page for this runtime.
   */
  download_page: string;
  /**
   * Lowercase runtime DLL names the game imports and does not ship.
   */
  files?: string[];
  framework?: DotnetFramework | null;
  /**
   * The part of `files` this host reports absent.
   */
  missing_files?: string[];
  presence: RuntimePresence;
  runtime: WindowsRuntime;
  [k: string]: unknown;
}
export interface DotnetFramework {
  /**
   * Shared framework name, e.g. `Microsoft.WindowsDesktop.App`.
   */
  name: string;
  /**
   * The program's declared roll-forward policy; absent means `Minor`.
   */
  roll_forward?: string | null;
  /**
   * Version the program was built against.
   */
  version: string;
  [k: string]: unknown;
}
/**
 * Managed local fallback and non-owned account-wide preferences have distinct ownership.
 */
export interface ManagedSharedPreferencesReview {
  binding: AcceptedSharedPreferencesBinding;
  local_fallback_path: string;
  local_fallback_present: boolean;
  shared_present: boolean;
}
export interface InstallSourceRequirement {
  label: string;
  /**
   * The definition offers this source but does not require it; an unregistered
   * optional source never blocks installing, updating or launching.
   */
  optional?: boolean;
  profile_id: string;
  registered: boolean;
  role: SourceRequirementRole;
  [k: string]: unknown;
}
export interface InstallSpaceRequirement {
  available_bytes: number | null;
  path: string;
  required_bytes: number;
  /**
   * Unknown when capacity could not be observed. Execution always rechecks.
   */
  sufficient: boolean | null;
  volume_identity: string | null;
  [k: string]: unknown;
}
/**
 * One-file, one-key review. Apply recomputes this binding from authoritative
 * retained state and fresh bytes; a client-supplied review is never authority.
 */
export interface OutputGameSettingReview {
  change: GameSettingChange;
  configuration_sha256: string;
  file_id: string;
  install_id: string;
  label: string;
  path: string;
  port_id: string;
  previous_value: unknown;
  proposed_value: unknown;
  review_sha256: string;
  setting_id: string;
  [k: string]: unknown;
}
/**
 * A complete review of one logical managed file and any runtime projection.
 * A materialized setup is a fence on the view, not a second configuration store.
 */
export interface OutputGameSettingsChangeSetReview {
  configuration_sha256: string;
  edits: ReviewedGameSettingsEdit[];
  file_id: string;
  install_id: string;
  library_id: string;
  path: string;
  port_id: string;
  review_sha256: string;
  setup: GameSettingsSetupIdentity | null;
}
export interface ReviewedGameSettingsEdit {
  edit: GameSettingsEdit;
  label: string;
  previous_value: unknown;
  proposed_value: unknown;
}
/**
 * An edit to one declared key within the change-set's single configuration file.
 */
export interface GameSettingsEdit {
  change: GameSettingChange;
  setting_id: string;
}
export interface GameSettingsSetupIdentity {
  id: string;
  revision: number;
}
/**
 * Settings observed for the exact installation used by the materialized setup.
 */
export interface OutputGameSettingsChangeSetView {
  installed_version: string | null;
  settings: GameSettingsView;
  setup: GameSettingsSetupIdentity | null;
  setup_name: string | null;
  [k: string]: unknown;
}
/**
 * A missing optional capability is local to settings. It does not disable the
 * installation's independently assessed basic setup or launch capabilities.
 */
export interface GameSettingsView {
  available: boolean;
  files: GameSettingsFileView[];
  install_id: string | null;
  port_id: string;
  reason: string | null;
  [k: string]: unknown;
}
export interface GameSettingsFileView {
  available: boolean;
  configuration_sha256: string | null;
  id: string;
  path: string;
  reason: string | null;
  settings: GameSettingView[];
  [k: string]: unknown;
}
export interface GameSettingView {
  id: string;
  label: string;
  /**
   * None means this declared key is absent; the verified consumer default
   * remains separate from an observed persisted value.
   */
  value: unknown;
  value_type: GameSettingType;
  [k: string]: unknown;
}
/**
 * A reviewed game update, independent of the saved automatic-update policy.
 */
export interface OutputGameUpdatePlan {
  /**
   * Exact retained archive selected by this review; never authorization.
   */
  acquisition?: GameUpdateAcquisition | null;
  activate: boolean;
  /**
   * Archive-only review for the same candidate. Acquisition still revalidates it.
   */
  archive_only_plan_sha256?: string | null;
  assessment: PortActionAssessment3;
  data_transition?: ArchiveDataTransitionReview | null;
  plan: InstallPlan;
  plan_sha256: string;
  /**
   * Informational upstream notes for this review. Read from cached provider
   * metadata only, excluded from `plan_sha256`, never authority. Absent when
   * the provider has no hosted release page.
   */
  release_notes?: UpdateReleaseNotes | null;
  [k: string]: unknown;
}
/**
 * Read-only decision for this exact reviewed candidate, not authorization.
 */
export interface PortActionAssessment3 {
  action: PortAction;
  availability: PortActionAvailability;
  /**
   * The authoritative signed-definition reason, when it limits this action.
   */
  definition?: DefinitionEligibility | null;
  reason: PortActionReason;
  /**
   * The descriptive reason of the acquisition restriction that holds this action.
   */
  restriction?: RestrictionReason | null;
  [k: string]: unknown;
}
export interface ArchiveDataTransitionReview {
  preimage_sha256: string;
  producing_archive_sha256: string;
  retained_installations: number;
  temporary_space: InstallSpaceRequirement;
  [k: string]: unknown;
}
/**
 * Upstream releases between the installed version (exclusive) and the offered
 * version (inclusive), newest first. Notes are untrusted plain text.
 */
export interface UpdateReleaseNotes {
  coverage: UpdateReleaseNotesCoverage;
  /**
   * Empty when the notes are unknown: not cached, or the offered release is not listed.
   */
  entries: UpdateReleaseNotesEntry[];
  /**
   * The project's release list page. Present only when Desktop may open it: it is
   * built by Portcove and passes the same reviewed-link check as other handoffs.
   */
  releases_url?: string | null;
  [k: string]: unknown;
}
export interface UpdateReleaseNotesEntry {
  /**
   * Normalized plain text; may contain unrendered Markdown or HTML source.
   */
  notes: string;
  notes_truncated: boolean;
  /**
   * Provider timestamp in RFC 3339 shape; absent when missing or malformed.
   */
  published_at?: string | null;
  title?: string | null;
  /**
   * This release's page. Present only when Desktop may open it: it is built by
   * Portcove under the port's own release repository from a plain tag and passes
   * the reviewed-link check.
   */
  url?: string | null;
  /**
   * The release tag, normalized for display.
   */
  version: string;
  [k: string]: unknown;
}
export interface OutputGhostshipRecoveryPlan {
  active_install: InstallRecord;
  active_install_tree: AdoptionCopyPlan;
  backup: BackupRecord;
  canonical_data: AdoptionCopyPlan;
  channel: ReleaseChannel;
  format_version: number;
  legacy_install: InstallRecord;
  legacy_install_tree: AdoptionCopyPlan;
  library_root: string;
  plan_sha256: string;
  qualification_sha256: string;
  required_bytes: number;
  snapshot_data: AdoptionCopyPlan;
  source: SourceRecord;
  staged_install: InstallRecord | null;
  update_policy: UpdatePolicy;
}
export interface OutputGhostshipRecoveryResult {
  install: InstallRecord;
  restored_backup: BackupRecord;
  runtime_safety_path: string;
  safety_backup: BackupRecord;
  [k: string]: unknown;
}
export interface GithubAuthStatus {
  authenticated: boolean;
  device_login_available: boolean;
  environment_variable?: string | null;
  login: string | null;
  rate_limit: GithubRateLimit | null;
  source: GithubAuthSource;
  [k: string]: unknown;
}
export interface GithubRateLimit {
  limit: number;
  remaining: number;
  resets_at: number;
  [k: string]: unknown;
}
export interface OutputGithubDeviceLogin {
  expires_at: number;
  interval_seconds: number;
  session_id: string;
  user_code: string;
  verification_uri: string;
  [k: string]: unknown;
}
export interface OutputGithubDeviceLoginResult {
  state: GithubDeviceLoginState;
  status: GithubAuthStatus | null;
  [k: string]: unknown;
}
export interface OutputGithubModCatalog {
  complete: boolean;
  freshness: ProviderFreshness;
  /**
   * The active installed build admits native companion import on this
   * platform. False when the game is not installed or its installed build
   * predates the reviewed loader; the releases remain a link-out.
   */
  native_import_offered: boolean;
  observed_at: number;
  platform: Platform;
  port_id: string;
  releases: GithubModRelease[];
  repository: string;
  repository_id: number;
  source_url: string;
  [k: string]: unknown;
}
export interface GithubModRelease {
  asset: GithubModAsset;
  published_at: number | null;
  release_id: number;
  release_url: string;
  tag: string;
  [k: string]: unknown;
}
export interface GithubModAsset {
  asset_id: number;
  bytes: number;
  name: string;
  published_sha256: string | null;
  [k: string]: unknown;
}
export interface OutputGithubModCompoundReview {
  asset_id: number;
  /**
   * The active installed build admits native import on the reviewed
   * platform and its runtime meets every mod's minimum runtime version.
   */
  native_import_offered: boolean;
  port_id: string;
  release_id: number;
  repository: string;
  repository_id: number;
  review: RecompCompoundReview;
  [k: string]: unknown;
}
export interface RecompCompoundReview {
  archive_bytes: number;
  archive_sha256: string;
  companions: ReviewedRecompCompanion[];
  mods: RecompModInspection[];
  platform: Platform;
  [k: string]: unknown;
}
export interface ReviewedRecompCompanion {
  bytes: number;
  file_name: string;
  sha256: string;
  [k: string]: unknown;
}
export interface RecompModInspection {
  authors: string[];
  dependencies: RecompDependency[];
  display_name: string;
  enabled_by_default: boolean;
  execution: RecompExecution[];
  file_name: string;
  game_id: string;
  has_settings: boolean;
  holds: RecompModHold[];
  minimum_runtime_version: string;
  /**
   * The runtime's identity for the mod (from `mod.json`).
   */
  native_id: string;
  /**
   * Library name → exported functions the manifest declares.
   */
  native_libraries: {
    [k: string]: string[];
  };
  native_version: string;
  optional_dependencies: RecompDependency[];
  sha256: string;
  size: number;
  [k: string]: unknown;
}
/**
 * A dependency on another native mod, with an optional minimum version.
 */
export interface RecompDependency {
  id: string;
  minimum_version: string | null;
  [k: string]: unknown;
}
export interface OutputHostToolProbeResult {
  clear_action_available: boolean;
  message: string;
  path: string;
  persisted: boolean;
  retry_action: string;
  sha256: string | null;
  state: HostToolProbeState;
  tool_id: string;
  [k: string]: unknown;
}
/**
 * Read-only inventory of a port's managed installation generations.
 */
export interface InstallationGenerationInventory {
  generations: InstallationGeneration[];
  /**
   * An interrupted reclamation. Apply its plan again to finish.
   */
  pending_reclamation?: PendingReclamation | null;
  port_id: string;
  reclaimable_bytes: number;
  [k: string]: unknown;
}
/**
 * One registered installation generation and what keeps it.
 */
export interface InstallationGeneration {
  /**
   * Bytes of regular files in the folder; absent when it cannot be measured.
   */
  bytes_on_disk: number | null;
  file_count: number | null;
  holds: InstallationGenerationHoldReason[];
  install: InstallRecord;
  reclaimable: boolean;
  [k: string]: unknown;
}
export interface InstallationGenerationHoldReason {
  /**
   * Supporting evidence, such as setup IDs or a journal ID.
   */
  detail?: string | null;
  hold: InstallationGenerationHold;
  [k: string]: unknown;
}
/**
 * The outcome of cancelling an interrupted reclamation.
 */
export interface OutputInstallationReclamationAbandonment {
  /**
   * Absent when the cleanup record could not be read.
   */
  plan_sha256: string | null;
  port_id: string;
  /**
   * An unreadable cleanup record, moved aside for review.
   */
  preserved_record?: string | null;
  /**
   * Installations whose folders are back at their registered location.
   */
  restored: string[];
  /**
   * Installations Portcove could not put back, with where their files are.
   */
  unrestored: UnrestoredGeneration[];
  [k: string]: unknown;
}
export interface UnrestoredGeneration {
  install_id: string;
  /**
   * Where the folder's files are now, when known.
   */
  path: string | null;
  reason: string;
  [k: string]: unknown;
}
/**
 * Reviewed reclamation. `plan_sha256` binds the exact generations, their
 * folders and byte counts, and the protecting state they were derived from.
 */
export interface OutputInstallationReclamationPlan {
  inventory: InstallationGenerationInventory1;
  plan_sha256: string;
  port_id: string;
  reclaim: ReclaimableGeneration[];
  reclaim_bytes: number;
  /**
   * True when this plan finishes an interrupted reclamation.
   */
  resumes_interrupted: boolean;
  [k: string]: unknown;
}
/**
 * Read-only inventory of a port's managed installation generations.
 */
export interface InstallationGenerationInventory1 {
  generations: InstallationGeneration[];
  /**
   * An interrupted reclamation. Apply its plan again to finish.
   */
  pending_reclamation?: PendingReclamation | null;
  port_id: string;
  reclaimable_bytes: number;
  [k: string]: unknown;
}
/**
 * One exact generation a plan reclaims.
 */
export interface ReclaimableGeneration {
  bytes: number;
  file_count: number;
  install: InstallRecord;
  /**
   * The exact folder that is removed.
   */
  path: string;
  [k: string]: unknown;
}
export interface OutputInstallationReclamationResult {
  completed_at: number;
  plan_sha256: string;
  port_id: string;
  reclaimed: ReclaimableGeneration[];
  reclaimed_bytes: number;
  /**
   * True when this plan was already applied and nothing else changed.
   */
  replayed: boolean;
  /**
   * True when this call finished an interrupted reclamation.
   */
  resumed: boolean;
  [k: string]: unknown;
}
export interface OutputJakmodsCatalog {
  complete: boolean;
  feed_url: string;
  freshness: ProviderFreshness;
  game: string;
  observed_at: number;
  platform: Platform;
  port_id: string;
  projects: JakModsProject[];
  setup_url: string;
  source_url: string;
  [k: string]: unknown;
}
export interface JakModsProject {
  artwork_url: string | null;
  build_status: JakModsBuildStatus;
  external_url: string | null;
  id: string;
  kind: JakModsProjectKind;
  name: string;
  releases: JakModsRelease[];
  summary: string | null;
  supported_games: string[];
  website_url: string | null;
  [k: string]: unknown;
}
export interface JakModsRelease {
  builds: JakModsBuild[];
  published_at: number | null;
  version: string;
  [k: string]: unknown;
}
export interface JakModsBuild {
  /**
   * The upstream download count for this release asset alone.
   */
  downloads: number | null;
  platform: Platform;
  [k: string]: unknown;
}
/**
 * A launch-session record plus the explanation for an unsuccessful exit.
 * The record stays the only durable authority; the explanation is derived.
 */
export interface LaunchSessionView {
  child_identity: string | null;
  child_pid: number | null;
  exit_code: number | null;
  exit_explanation?: ExitExplanation | null;
  finished_at: number | null;
  id: string;
  install_id: string;
  install_root: string;
  message: string | null;
  outcome: LaunchSessionOutcome | null;
  owner_kind: "managed" | "external";
  phase: LaunchSessionPhase;
  port_id: string;
  /**
   * Microsoft runtimes the installation that ran most likely needs, present
   * only for an exit most likely caused by a missing DLL and only while that
   * installation is still the current one. Derived on read, never stored.
   */
  runtime_prerequisites?: RuntimePrerequisiteReport | null;
  started_at: number;
  supervisor_identity: string | null;
  supervisor_pid: number;
  updated_at: number;
  [k: string]: unknown;
}
export interface ExitExplanation {
  explanation: string;
  /**
   * Stable machine key, e.g. `dll_not_found`.
   */
  key: string;
  next_action: string;
  /**
   * Raw status as Windows reports it, e.g. `0xC0000135`, or the decimal value.
   */
  raw_code: string;
  table_version: number;
  [k: string]: unknown;
}
export interface OutputLauncherLibraryInventory {
  apps_root: string | null;
  apps_root_origin: LauncherAppsRootOrigin;
  data_root: string;
  entries: LauncherLibraryEntry[];
  /**
   * Upstream source revision whose library format this reader implements.
   */
  format_revision: string;
  /**
   * Content fingerprint of this inventory, excluding this field.
   */
  inventory_sha256: string;
  launcher: LauncherKind;
  /**
   * True when only the launcher's legacy `games.json` was present.
   */
  legacy_library_file: boolean;
  library_file: string;
  /**
   * Inspection reads only; launcher data and installations stay untouched.
   */
  original_will_be_modified: boolean;
  skipped_entries: LauncherLibrarySkippedEntry[];
  [k: string]: unknown;
}
export interface LauncherLibraryEntry {
  /**
   * Port to pass to the existing reviewed `adopt --port` for `install_path`.
   * Absent unless exactly one copyable catalog port was detected.
   */
  adopt_port_id: string | null;
  /**
   * Catalog ports whose reviewed upstream repository matches this entry.
   */
  candidate_port_ids: string[];
  /**
   * Catalog ports whose declared executable was found in the installation.
   */
  detected_port_ids: string[];
  explanation: string;
  /**
   * True when `installPath` was explicit rather than apps folder plus folder name.
   */
  explicit_install_path: boolean;
  folder_name: string;
  hints: LauncherEntryHints;
  /**
   * Zero-based position across the launcher library's entry arrays.
   */
  index: number;
  /**
   * Resolved installation folder, when the entry names a safe absolute location.
   */
  install_path: string | null;
  mods: LauncherModInventory | null;
  name: string;
  /**
   * Launcher settings for this app that Portcove does not carry over.
   */
  not_carried_over: string[];
  repository: string;
  /**
   * `github`, `gitlab`, `codeberg` or `manual`, as the launcher interprets the entry.
   */
  repository_source: string;
  /**
   * Earlier entry naming the same installation folder for a different app.
   */
  shares_folder_with: number | null;
  status: LauncherEntryStatus;
  /**
   * Declared saves/configuration present in the installation for a single match.
   */
  user_data_paths: string[];
  [k: string]: unknown;
}
export interface LauncherEntryHints {
  /**
   * First line of `version.txt` in the installation. Untrusted label.
   */
  installed_version_label: string | null;
  /**
   * `preferredVersion` from the launcher library. Untrusted label.
   */
  preferred_version: string | null;
  /**
   * First line of `selected_executable.txt`. Portcove uses its own declared executable.
   */
  selected_executable: string | null;
  [k: string]: unknown;
}
export interface LauncherModInventory {
  providers: string[];
  /**
   * False when the sidecar exists but could not be read within limits.
   */
  readable: boolean;
  /**
   * Records in `.quiver-mods.json`; they are inventoried, never activated.
   */
  records: number;
  [k: string]: unknown;
}
export interface LauncherLibrarySkippedEntry {
  index: number;
  reason: string;
  [k: string]: unknown;
}
/**
 * The export carries metadata; all payload bytes remain in the explicitly chosen content root.
 */
export interface OutputLibraryImportPlan {
  available_bytes: number;
  content: LibraryTreePlan[];
  content_root: string;
  destination_exists: boolean;
  destination_root: string;
  metadata: LibraryMetadata;
  metadata_file: LibraryMetadataFile;
  plan_sha256: string;
  required_bytes: number;
  [k: string]: unknown;
}
export interface LibraryTreePlan {
  copy: AdoptionCopyPlan;
  kind: LibraryContentKind;
  relative_path: string;
  [k: string]: unknown;
}
/**
 * Metadata only; content trees and original source files are never embedded.
 */
export interface LibraryMetadata {
  application_versions: InstallRecord[];
  artwork?: ArtworkMetadata | null;
  content_roots: LibraryContentRoot[];
  exported_at: number;
  launch_history: LibraryLaunchHistory[];
  /**
   * Explicit add-only Library entries; present only under metadata schema 7 or later,
   * so an older reader refuses the export instead of silently dropping them.
   */
  library_memberships?: LibraryMembership[];
  /**
   * Local mod source choices and hidden communities, from metadata schema 17.
   */
  mod_portal_preferences?: LibraryModPortalPreference[];
  original_root: string;
  port_settings: LibraryPortSettings[];
  portability_authority?: PortabilityAuthority | null;
  /**
   * Local profiles and revisions; present only under metadata schema 6 or later.
   */
  profiles?: LibraryProfile[];
  retained_build_references?: RetainedBuildReference[];
  schema_version: number;
  /**
   * Other admitted original locations in metadata schema 12.
   */
  source_instances?: SourceRecord[];
  source_references: SourceRecord[];
  [k: string]: unknown;
}
export interface ArtworkMetadata {
  assets: LocalArtworkAsset[];
  choices: ArtworkChoice[];
  /**
   * Provider-only assets whose originals Portcove removed after every record
   * was withdrawn. Their files are not carried; schema 10.
   */
  evicted_assets?: ArtworkEvictedAsset[];
  /**
   * Assets that exist only because a provider image was chosen; no local import
   * of the same bytes was made. Present only under library metadata schema 8.
   */
  provider_only_assets?: string[];
  /**
   * Provider provenance; present only under library metadata schema 8.
   */
  providers?: ArtworkProviderRecord[];
  /**
   * Confirmed withdrawals of provider records; library metadata schema 10.
   */
  withdrawals?: ArtworkWithdrawalRecord[];
}
export interface ArtworkEvictedAsset {
  asset_sha256: string;
  evicted_at: number;
}
export interface ArtworkProviderRecord {
  asset_sha256: string;
  attribution: ArtworkAttribution;
}
export interface ArtworkWithdrawalRecord {
  asset_id: number;
  asset_sha256: string;
  provider: ArtworkProvider;
  signal: ArtworkWithdrawalSignal;
  withdrawn_at: number;
}
export interface LibraryContentRoot {
  kind: LibraryContentKind;
  relative_path: string;
  [k: string]: unknown;
}
export interface LibraryLaunchHistory {
  last_launched_at: number;
  port_id: string;
  successful_launches: number;
  [k: string]: unknown;
}
export interface LibraryMembership {
  added_at: number;
  format_version: number;
  origin: LibraryMembershipOrigin;
  port_id: string;
  sources?: LibraryMembershipSource[];
}
/**
 * A reviewed original the player associated with the saved entry. This is a
 * hint for explaining requirements; reinspection remains the authority.
 */
export interface LibraryMembershipSource {
  profile_id: string;
  sha256: string;
}
/**
 * A player's portable mod-browsing choices and exact hidden communities.
 */
export interface LibraryModPortalPreference {
  hidden_communities?: HiddenCommunity[];
  port_id: string;
  preferences: ModPortalPreferences;
}
export interface HiddenCommunity {
  community: string | null;
  source: string;
}
export interface ModPortalPreferences {
  choices: ModPortalChoices;
  revision: number;
  [k: string]: unknown;
}
export interface ModPortalChoices {
  hidden_sources: string[];
  local_page: LocalModPage | null;
}
export interface LocalModPage {
  name: string;
  url: string;
}
export interface LibraryPortSettings {
  active_install_id: string | null;
  channel: ReleaseChannel;
  /**
   * Version 13 binds user release preferences without admitting artifacts.
   */
  exact_release?: ExactReleaseSelection | null;
  /**
   * Version 13: the stored text of a saved pin Core cannot use, carried
   * unchanged so the destination keeps the same hold instead of silently
   * following the channel. Following the channel there clears it.
   */
  held_exact_release?: string | null;
  output_directory?: string | null;
  port_id: string;
  previous_install_id: string | null;
  update_policy: UpdatePolicy;
  [k: string]: unknown;
}
export interface PortabilityAuthority {
  entries: PortabilityAdmission[];
  format: number;
  mac_sha256: string;
}
export interface PortabilityAdmission {
  install_id: string;
  manifest_sha256: string;
  port_id: string;
  role: string;
  selection_sha256: string;
}
/**
 * One profile with every revision, as carried by library metadata schema 6.
 */
export interface LibraryProfile {
  profile: Profile;
  revisions: ProfileRevision[];
  /**
   * Set when this profile's revision currently owns the port's live player data.
   */
  selected_revision?: number | null;
}
export interface Profile {
  created_at: number;
  current_revision: number;
  display_name: string;
  id: string;
  intent: ProfileIntent;
  is_default: boolean;
  port_id: string;
  updated_at: number;
}
export interface ProfileIntent {
  requested_packages?: RequestedPackage[];
  update_policy: ProfileUpdatePolicy;
}
export interface RequestedPackage {
  native_id: string;
  provider?: ProviderPackageRef | null;
  version_constraint?: string | null;
}
/**
 * A provider's own coordinates. Provider IDs never double as native loader IDs.
 */
export interface ProviderPackageRef {
  /**
   * Required for coordinates that differ from the historical compiled binding.
   */
  binding?: ModProviderBinding | null;
  file?: string | null;
  project: string;
  provider: string;
  version?: string | null;
}
export interface ProfileRevision {
  build: RetainedBuildIdentity;
  created_at: number;
  /**
   * SHA-256 of this revision's canonical content (with this field empty).
   */
  digest: string;
  /**
   * Explicit uncaptured or external inputs this revision cannot reproduce.
   */
  limits?: string[];
  loader?: LoaderContractRef | null;
  orderings?: TypedOrdering[];
  originals: OriginalBinding[];
  packages?: ResolvedPackage[];
  parent_revision: number | null;
  profile_id: string;
  revision: number;
  /**
   * Revisions sharing a group share progress; a copy gets its own group.
   */
  save_group: string;
  /**
   * Consequential native settings only; ordinary preferences stay mutable state.
   */
  settings?: {
    [k: string]: string;
  };
}
/**
 * Immutable identity only. Paths, version labels, and active selection are not keys.
 * `runtime: None` means no separately identified bundled loader/runtime; the
 * selected executable and installed contract still bind an integrated loader.
 */
export interface RetainedBuildIdentity {
  artifact: ArtifactIdentity1;
  definition: DefinitionSelectionIdentity | null;
  install_id: string;
  installed_contract_sha256: string;
  manifest_sha256: string;
  platform: Platform;
  port_id: string;
  runtime: RuntimeIdentity | null;
  selected_executable: string;
}
/**
 * One precedence domain. A loader may need several; no universal number exists.
 */
export interface TypedOrdering {
  domain: string;
  native_ids: string[];
}
/**
 * One required original, bound by observed content and storage identity rather
 * than by path, so relocation and rescans cannot silently change which original
 * a profile means.
 */
export interface OriginalBinding {
  observed_identity_sha256?: string | null;
  /**
   * The catalog source requirement this original satisfies.
   */
  requirement_id: string;
  sha256: string;
  size: number;
  storage_sha256: string;
  storage_size: number;
}
/**
 * Exact package bytes plus its separate identities. A local import carries no
 * provider coordinates but still has its own native ID and digest.
 */
export interface ResolvedPackage {
  enabled: boolean;
  native_id: string;
  native_version?: string | null;
  provider?: ProviderPackageRef | null;
  provider_requires?: ProviderRequirement[];
  /**
   * Native IDs this package requires, from native metadata (not provider claims).
   */
  requires?: string[];
  sha256: string;
  size: number;
}
/**
 * One exact provider wrapper and the complete set of native members it supplied.
 */
export interface ProviderRequirement {
  members: {
    [k: string]: string;
  };
  provider: ProviderPackageRef;
}
/**
 * One binding per (port, setup). The caller supplies a stable opaque setup ID,
 * never its display name, source-contract ID, installation path, or active slot.
 */
export interface RetainedBuildReference {
  build: RetainedBuildIdentity;
  created_at: number;
  /**
   * Former bindings still offered as recovery targets. Rebinding `build` keeps
   * each superseded exact build protected until it is explicitly retired.
   */
  history?: RetainedBuildRevision[];
  id: string;
  /**
   * Monotonic binding revision, including same-build rebindings. Wall-clock
   * timestamps alone cannot invalidate approvals after an A-to-B-to-A change.
   */
  revision: number;
  setup_id: string;
  updated_at: number;
}
/**
 * A superseded binding. `revision` is the binding revision it held while current.
 */
export interface RetainedBuildRevision {
  build: RetainedBuildIdentity;
  revision: number;
  superseded_at: number;
}
export interface LibraryMetadataFile {
  path: string;
  sha256: string;
  size: number;
  [k: string]: unknown;
}
export interface OutputLibraryImportResult {
  completed: boolean;
  destination_root: string;
  input_retained: boolean;
  transfer_id: string;
  [k: string]: unknown;
}
export interface OutputLibraryMovePlan {
  available_bytes: number;
  content: LibraryTreePlan[];
  destination_root: string;
  metadata: LibraryMetadata;
  plan_sha256: string;
  required_bytes: number;
  source_root: string;
  source_will_be_retained: boolean;
  [k: string]: unknown;
}
export interface OutputLibraryMoveResult {
  active_root: string;
  completed: boolean;
  destination_root: string;
  source_retained: boolean;
  source_root: string;
  transfer_id: string;
  [k: string]: unknown;
}
export interface LibraryRecoveryBundle {
  bundle_id: string;
  coverage: LibraryRecoveryCoverage[];
  created_at: number;
  exclusions: LibraryRecoveryExclusion[];
  format_version: number;
  path: string;
  receipt_sha256: string;
  source_library_id: string;
}
/**
 * Content in one verified managed root. This count does not claim that an
 * unmanaged game writes its saves into the library.
 */
export interface LibraryRecoveryCoverage {
  bytes: number;
  directories: number;
  files: number;
  kind: LibraryContentKind;
  relative_path: string;
}
/**
 * A read-only observation. A creator must acquire the exclusive source lease
 * and recompute this binding before copying the identified trees.
 */
export interface OutputLibraryRecoveryBundlePlan {
  available_bytes: number;
  coverage: LibraryRecoveryCoverage[];
  destination_root: string;
  exclusions: LibraryRecoveryExclusion[];
  plan_sha256: string;
  required_bytes: number;
  source_library_id: string;
  source_root: string;
}
export interface OutputLibraryRecoveryRestorePlan {
  available_bytes: number;
  bundle: LibraryRecoveryBundle;
  destination_root: string;
  plan_sha256: string;
  required_bytes: number;
}
export interface LibrarySelection {
  root: string;
  source: LibrarySelectionSource;
  [k: string]: unknown;
}
export interface ListingDeliveryStatus {
  anchor_sha256: string | null;
  delivery_schema: number;
  expires_at: string | null;
  fallback_code?: CatalogFallbackCode | null;
  fallback_reason: string | null;
  listing_count: number;
  /**
   * Chunked manifest delivery state. Absent unless a manifest generation was
   * adopted or refused, so a client with no published manifest sees the
   * earlier shape exactly.
   */
  listing_manifest?: ListingManifestStatus | null;
  repository_root_sha256: string | null;
  revision: number | null;
  selected: boolean;
  target_sha256: string | null;
  /**
   * Digest of the authenticated compact transport target, when applicable.
   */
  transport_target_sha256?: string | null;
  withdrawn_ids: string[];
  [k: string]: unknown;
}
/**
 * Manifest delivery state, present only when a manifest was adopted or refused.
 */
export interface ListingManifestStatus {
  /**
   * The latest refusal since the last adoption. It changed no stored state.
   */
  last_failure?: ListingManifestAttempt | null;
  /**
   * Whether the selected listings are an adopted manifest generation.
   */
  selected: boolean;
  [k: string]: unknown;
}
export interface ListingManifestAttempt {
  attempted_at: string;
  code: ListingManifestFailure;
  /**
   * Whether compact still delivered at this attempt, so catalog updates
   * keep arriving through it. Always `false` for a refusal of an acquired
   * manifest generation during admission, which never falls back.
   */
  compact_fallback: boolean;
  reason: string;
  [k: string]: unknown;
}
export interface PortListingStatus {
  actions: ListingActionAssessment[];
  /**
   * Canonical listing represented by this retained local registration.
   */
  canonical_port_id?: string | null;
  /**
   * Optional inert read model; absence cannot suppress an independently allowed action.
   */
  capabilities?: PortCapabilityReport | null;
  /**
   * The download hold that applies on this device, for presentation. The
   * download offer and the download itself repeat every check.
   */
  download_hold?: DownloadHoldSummary | null;
  /**
   * Explicit saved Library entry, independent of any installation or registration.
   */
  library_membership?: LibraryMembership | null;
  port_id: string;
  status: PortStatus;
  [k: string]: unknown;
}
export interface ListingActionAssessment {
  action: ListingAction;
  allowed: boolean;
  reason?: string | null;
  [k: string]: unknown;
}
export interface PortCapabilityReport {
  advisories: PortCapabilityNotice[];
  advisory_state: string;
  /**
   * Optional detail failures are local to this report, never action refusals.
   */
  detail_problems: string[];
  format_version: number;
  /**
   * Matching observations are enriched only on a focused request. Absence is untested.
   */
  observations: RecommendationEvidence[];
  pending_setup: PendingSetupState | null;
  /**
   * The setup stage the player reached; absent while a download is not
   * finished or no setup is pending.
   */
  pending_setup_stage?: PendingSetupStageKind | null;
  port_id: string;
  protection: PlayerDataProtection | null;
  routes: PortCapabilityRoute[];
  settings: GameSettingsView | null;
  setup_guide: ManualSetupGuide | null;
  source_readiness: LaunchReadiness | null;
  [k: string]: unknown;
}
export interface PortCapabilityNotice {
  applicability: AdvisoryApplicability;
  notice: CapabilityAdvisory;
  [k: string]: unknown;
}
export interface CapabilityAdvisory {
  artifact_sha256: string | null;
  edition: string | null;
  evidence: string;
  explanation: string;
  feature: CapabilityFeature;
  id: string;
  launch_behavior?: LaunchBehavior | null;
  /**
   * Unix seconds. A newer date never proves an earlier failure is fixed.
   */
  observed_at: number;
  platform: Platform;
  provenance: string;
  release: string | null;
  route: string;
  workaround: string | null;
}
export interface LaunchBehavior {
  first_launch: LaunchEntryBehavior;
  repeat_launch: LaunchEntryBehavior;
}
export interface PortCapabilityRoute {
  features: PortCapabilityFeature[];
  install_id: string | null;
  route: string;
  [k: string]: unknown;
}
export interface PortCapabilityFeature {
  action: PortActionAssessment | null;
  explanation: string;
  feature: CapabilityFeature;
  listing_action: ListingActionAssessment | null;
  /**
   * Management mode, separate from prerequisites and evidence of successful use.
   */
  mode: "automatic" | "manual" | "unavailable" | "unknown";
  next_step: string;
  [k: string]: unknown;
}
export interface LiveMods {
  /**
   * Installed files whose bytes changed outside Portcove; never overwritten.
   */
  changed_owned: string[];
  /**
   * The game's own enabled-mods list compared with the selected revision.
   */
  native_list:
    | {
        state: "not-applicable";
        [k: string]: unknown;
      }
    | {
        state: "in-sync";
        [k: string]: unknown;
      }
    | {
        state: "not-written";
        [k: string]: unknown;
      }
    | {
        native_order: string[];
        state: "reordered";
        [k: string]: unknown;
      }
    | {
        missing: string[];
        state: "differs";
        unexpected: string[];
        [k: string]: unknown;
      }
    | {
        reason: string;
        state: "unreadable";
        [k: string]: unknown;
      };
  /**
   * An authorized file move waiting for recovery, even if the live name disappeared.
   */
  pending_preservation?: ModFilePreservationPlan | null;
  profile_id: string | null;
  revision: number | null;
  /**
   * Files in the mods folder this profile did not install; never touched.
   */
  unmanaged: string[];
  [k: string]: unknown;
}
export interface ModFilePreservationPlan {
  file_name: string;
  observed: ModFileIdentity;
  plan_sha256: string;
  port_id: string;
  profile_id: string;
  /**
   * For an edited managed file, the exact package that will be restored.
   */
  restore: ModFileIdentity | null;
  revision: number;
  revision_sha256: string;
  /**
   * Distinguishes a rediscovered copy of the same bytes from prior preserved copies.
   */
  slot: number;
}
export interface ModFileIdentity {
  sha256: string;
  size: number;
}
/**
 * Exact review of a file chosen for one setup. Paths stay local to the caller.
 */
export interface OutputLocalModPackagePlan {
  asset_count: number;
  conflicts_truncated: boolean;
  expected_revision: number;
  missing_required_mods: string[];
  native_id: string;
  needs_code_permission: boolean;
  overlapping_mods: string[];
  plan_sha256: string;
  profile_id: string;
  replaces: string[];
  replaces_enabled: boolean;
  required_mods: string[];
  sha256: string;
  size: number;
  [k: string]: unknown;
}
export interface OutputManagedRouteChangePreview {
  current_registration: ExternalRuntimeRecord;
  external_data_will_be_copied: boolean;
  external_files_will_be_preserved: boolean;
  installation: InstallPlan;
  permitted: boolean;
  port_id: string;
  preview_sha256: string;
  reason: string | null;
  update_policy: UpdatePolicy;
  [k: string]: unknown;
}
export interface OutputManagedRouteChangeResult {
  external_files_preserved: boolean;
  installation: InstallRecord;
  previous_registration: ExternalRuntimeRecord;
  [k: string]: unknown;
}
/**
 * What a mod package would run, shown before the player allows its code.
 */
export interface OutputModCodeReview {
  /**
   * True when these bytes were already allowed in this library.
   */
  already_allowed: boolean;
  /**
   * The name the mod gives itself; a claim, not verified.
   */
  display_name: string;
  /**
   * The loader's identity for the mod.
   */
  native_id: string;
  runs: RecompExecution[];
  /**
   * The exact bytes any consent covers.
   */
  sha256: string;
  [k: string]: unknown;
}
export interface OutputModFilePreservationResult {
  plan: ModFilePreservationPlan;
  /**
   * Outside the loader's effective mod directories. The regular local package
   * review may use this path, without granting execution or ownership here.
   */
  preserved_path: string;
  [k: string]: unknown;
}
export interface OutputModPortalsView {
  external_mod_portals: ExternalModPortal[];
  mod_portal_preferences: ModPortalPreferenceView;
  [k: string]: unknown;
}
export interface ExternalModPortal {
  /**
   * The current port and platform qualify for the optional read-only provider browser.
   */
  browse_available?: boolean;
  /**
   * The read-only browser this source can use, when it has one.
   */
  browser?: ExternalModBrowser | null;
  /**
   * Catalog-authored setup guide for files from this source.
   */
  instructions: string;
  /**
   * Player-facing site or collection name from the catalog.
   */
  name: string;
  site: ExternalModSite;
  /**
   * The declared source ID. Clients pass it back to open a page.
   */
  source: string;
  url: string;
  [k: string]: unknown;
}
export interface ModPortalPreferenceView {
  automatic_sources: AutomaticModPortal[];
  preferences: ModPortalPreferences;
  [k: string]: unknown;
}
export interface AutomaticModPortal {
  name: string;
  source: string;
  [k: string]: unknown;
}
export interface OutputModSetupDraftPreview {
  conflicts: AssetConflict[];
  conflicts_truncated: boolean;
  /**
   * Local packages that require consent after the complete draft passes dependency checks.
   */
  local_code_packages?: string[];
  order: string[];
  [k: string]: unknown;
}
/**
 * Several packages claim the same asset path.
 */
export interface AssetConflict {
  path: string;
  /**
   * Packages providing the path, in the supplied precedence order.
   */
  providers: string[];
  /**
   * The provider that takes effect under that order.
   */
  winner: string;
  [k: string]: unknown;
}
export interface OutputModSetupsView {
  /**
   * Count from the materialized revision, including disabled mods.
   */
  applied_package_count?: number | null;
  /**
   * The game's current installation. A setup whose build differs stays on
   * its own build; an upgraded copy can use this one.
   */
  current_install_id?: string | null;
  /**
   * Reviewed upstream browser routes for this port and host.
   */
  external_mod_portals?: ExternalModPortal[];
  /**
   * The active installed build admits native companion import for the
   * upstream ZIP on this host. Not installed, or installed before the
   * reviewed loader, leaves only the releases link.
   */
  github_native_import_offered?: boolean;
  /**
   * Reviewed upstream GitHub Releases page for browsing and native setup.
   */
  github_release_url?: string | null;
  /**
   * Unattended provider updates waiting for the player's review, for each
   * setup's current revision.
   */
  held_updates: HeldModUpdate[];
  /**
   * None until the installed game has its default setup.
   */
  inventory: ProfileInventory | null;
  /**
   * Results of the last automatic check, even after reopening the library.
   */
  last_automatic_checks?: ProviderAutoUpdateCheck[];
  /**
   * The last automatic pass recorded results that cannot be shown whole, so
   * `last_automatic_checks` is not a complete report of that pass.
   */
  last_automatic_checks_incomplete?: boolean;
  /**
   * True when reviewed loader source shows that the later of two mods changing
   * the same asset wins. False when the order is kept but which mod wins is not
   * established.
   */
  later_mods_take_priority: boolean;
  live: LiveMods | null;
  /**
   * Local descriptive link choices and the defaults they can hide.
   */
  mod_portal_preferences?: ModPortalPreferenceView | null;
  /**
   * Package file types the game loads, such as `o2r`.
   */
  package_types: string[];
  port_id: string;
  /**
   * This game has a reviewed progress contract. Runtime and save contents
   * are checked again during an explicit copy.
   */
  progress_copy_supported?: boolean;
  /**
   * What the provider last said about the projects behind installed provider
   * packages (name, artwork, categories). Presentation only; a package with
   * no entry keeps its own identity.
   */
  project_listings?: ProviderListingSnapshot[];
  /**
   * The mod provider this game has a reviewed binding for (`gamebanana` or
   * `thunderstore`), if any.
   */
  provider: string | null;
  /**
   * Reviewed provider choices when the game offers more than one.
   */
  providers?: string[];
  /**
   * False when the game has no reviewed managed mod package contract.
   */
  supported: boolean;
  [k: string]: unknown;
}
/**
 * An unattended update the player has to review, remembered for a setup's
 * current revision.
 */
export interface HeldModUpdate {
  candidate_file_id: string;
  /**
   * The setup's mods from the installed provider file.
   */
  native_ids: string[];
  profile_id: string;
  project_id: string;
  reason: string;
  [k: string]: unknown;
}
export interface ProfileInventory {
  port_id: string;
  profiles: ProfileView[];
  [k: string]: unknown;
}
export interface ProfileView {
  build_availability: RetainedBuildAvailability;
  /**
   * Version of the exact installed runtime this setup resolves to.
   */
  build_version?: string | null;
  originals: OriginalStatus[];
  profile: Profile;
  revision: ProfileRevision;
  [k: string]: unknown;
}
export interface OriginalStatus {
  availability: OriginalAvailability;
  binding: OriginalBinding;
  [k: string]: unknown;
}
/**
 * The last automatic check of an installed provider file or setup.
 */
export interface ProviderAutoUpdateCheck {
  candidate_file_id: string | null;
  checked_at: number;
  native_ids: string[];
  profile_id: string;
  project_id: string | null;
  /**
   * None means a current observation offered no update.
   */
  result: ProviderAutoUpdateOutcome | null;
  [k: string]: unknown;
}
/**
 * The provider's presentation of one project, as last observed by Core.
 */
export interface ProviderListingSnapshot {
  listing?: ProviderListing | null;
  name: string;
  observed_at: number;
  project: string;
  provider: string;
  [k: string]: unknown;
}
/**
 * Optional provider claims for catalog presentation. Missing metrics stay unknown.
 */
export interface ProviderListing {
  artwork: string | null;
  categories: string[];
  created_at: number | null;
  /**
   * The provider's short plain-text summary, when it supplies one. Absent
   * stays absent; Portcove never writes or infers one.
   */
  description?: string | null;
  downloads: number | null;
  likes: number | null;
  ratings: number | null;
  [k: string]: unknown;
}
export interface OutputModdbFileNotices {
  freshness: ProviderFreshness;
  /**
   * Unix seconds when the provider data was last confirmed.
   */
  observed_at: number;
  value: ModDbFileNotices;
  [k: string]: unknown;
}
/**
 * Provider-attributed file notices from one declared Mod DB collection,
 * including nonrelease notices.
 */
export interface ModDbFileNotices {
  attribution: string;
  notices: FileNotice[];
  platform: Platform;
  port_id: string;
  source_url: string;
  [k: string]: unknown;
}
/**
 * Mod DB's Files channel also contains tutorials and patches. A notice
 * identifies a page to open, without classifying it as an installable release.
 */
export interface FileNotice {
  page_url: string;
  published_at: string | null;
  source_id: string;
  title: string;
  [k: string]: unknown;
}
/**
 * The result of one scheduled official catalog refresh.
 */
export interface OutputOfficialCatalogAutomaticRefresh {
  outcome: OfficialCatalogAutomaticOutcome;
  /**
   * What the location served, when `outcome` is `unavailable`. A
   * `refreshed` outcome carries `requires_newer_portcove` when definitions
   * refreshed but the published listings need a newer Portcove.
   */
  serving: DefinitionDeliveryServing | null;
  /**
   * The selected descriptive directory, if present when the refresh completed.
   */
  status: ListingDeliveryStatus | null;
  [k: string]: unknown;
}
export interface OfficialCatalogReview {
  configured: boolean;
  enabled: boolean;
  expected_plan: string | null;
  source: OfficialCatalogSource | null;
  [k: string]: unknown;
}
export interface OfficialCatalogSource {
  metadata_base_url: string;
  targets_base_url: string;
}
export interface OutputOfficialCatalogSetup {
  changed: boolean;
  review: OfficialCatalogReview;
  [k: string]: unknown;
}
export interface OperationTarget {
  id: string;
  kind: ActivityTargetKind;
  [k: string]: unknown;
}
export interface OutputOutputDestinationPreview {
  affected_installs: OutputAffectedInstall[];
  availability: OutputDestinationAvailability;
  available_bytes: number | null;
  current: PortOutputLocation;
  moves_existing_install: boolean;
  ownership: OutputDestinationOwnership;
  port_id: string;
  preview_sha256: string;
  proposed: PortOutputLocation;
  reset_to_default: boolean;
  total_bytes: number | null;
  validation_errors: string[];
  volume_identity: string | null;
  [k: string]: unknown;
}
export interface OutputAffectedInstall {
  active: boolean;
  install_id: string;
  path: string;
  previous: boolean;
  staged: boolean;
  version: string;
  [k: string]: unknown;
}
export interface OutputOutputRelocationPlan {
  availability: OutputDestinationAvailability;
  available_bytes: number | null;
  backups_will_move: boolean;
  channel: ReleaseChannel;
  current: PortOutputLocation;
  destination_root: string;
  installs: OutputRelocationInstall[];
  ownership: OutputDestinationOwnership;
  plan_sha256: string;
  port_id: string;
  required_bytes: number;
  sources_will_move: boolean;
  total_bytes: number | null;
  user_data_will_move: boolean;
  validation_errors: string[];
  volume_identity: string | null;
  [k: string]: unknown;
}
export interface OutputRelocationInstall {
  active: boolean;
  copy: AdoptionCopyPlan;
  destination_path: string;
  install: InstallRecord;
  previous: boolean;
  retained: boolean;
  staged: boolean;
  [k: string]: unknown;
}
export interface OutputOutputRelocationResult {
  cleanup_pending: boolean;
  old_paths_retained: string[];
  operation_id: string;
  output_location: PortOutputLocation;
  port_id: string;
  relocated_installs: InstallRecord[];
  [k: string]: unknown;
}
export interface OutputOutputRelocationStatus {
  cleanup_pending_paths: string[];
  destination_root: string;
  last_error: string | null;
  operation_id: string;
  phase: string;
  port_id: string;
  [k: string]: unknown;
}
export interface PendingSetupRecord {
  /**
   * Observed archive bytes, not a curated acceptance or executable identity.
   */
  archive_sha256: string;
  artifact: CatalogDownloadCandidate;
  downloaded_at: string;
  format_version?: number;
  id: string;
  listing: PortListing;
  path: string;
  port_id: string;
  /**
   * Where the player is in the upstream setup that follows the download.
   * Publication writes format 1 or 2 without it, which earlier releases
   * read; Core maps a finished download to `artifact-obtained` on read
   * without writing it back. Format 3 persists it only once the player
   * moves the setup past that stage.
   */
  progress?: PendingSetupProgress | null;
  reason: string | null;
  state: PendingSetupState;
}
/**
 * Where the player is in an upstream setup, and what that place is bound to.
 */
export interface PendingSetupProgress {
  /**
   * Absent only on the read-time mapping of a format 1 or 2 record. Core
   * binds it to the current facts when the player first moves the setup
   * past `artifact-obtained`.
   */
  binding?: PendingSetupBinding | null;
  stage: PendingSetupStage;
  updated_at: string;
}
/**
 * The exact facts a stage belongs to. A change invalidates the stage.
 */
export interface PendingSetupBinding {
  /**
   * Typed route fact for the downloaded artifact. A filename suggestion
   * describes it; it never authorizes a runtime.
   */
  artifact_role:
    | "desktop-game-runtime"
    | "desktop-game-data"
    | "dedicated-server"
    | "builder"
    | "installer"
    | "importer"
    | "compiler"
    | "dev-tool"
    | "original-game-input"
    | "mobile-package"
    | "console-output"
    | "documentation"
    | "source-archive"
    | "integrity-metadata"
    | "debug-symbols"
    | "unknown";
  /**
   * Digest of the catalog content this setup depends on: the retained
   * signed definition entry and its contracts when one is selected, else
   * the documented setup fields of the embedded definition, else their
   * absence for a listing-only project. It never covers Portcove's own
   * serialization of a definition, so an application update alone keeps
   * the binding.
   */
  definition_sha256: string;
  retained: RetainedSetupBytes;
  role_source: FactSource;
  /**
   * Upstream project or release address of the retained listing.
   */
  source_url: string;
}
/**
 * Identity facts of the program the player chose, as Core checked them.
 */
export interface SelectedSetupResult {
  arguments: string[];
  executable: string;
  executable_sha256: string;
  executable_size: number;
  selected_at: string;
  version: string;
  working_directory: string;
}
export interface OutputPortPaths {
  active_install_root: string | null;
  library_root: string;
  output_location: PortOutputLocation;
  port_id: string;
  previous_install_root: string | null;
  staged_install_root: string | null;
  user_data_root: string;
  [k: string]: unknown;
}
export interface OutputPortRemovalPreview {
  managed_paths: string[];
  persistent_data_path: string;
  persistent_data_will_be_preserved: boolean;
  port_id: string;
  preview_sha256: string;
  /**
   * Bytes the removal backup stores for those files, once identical copies
   * collapse. The free-space check covers this. Omitted when zero.
   */
  unknown_file_bytes?: number;
  /**
   * Unknown player-side files in the versions being removed (#5359).
   * Removal copies them to a new backup's separate area before it deletes
   * the version folders; restore does not put them back. Omitted when zero.
   */
  unknown_file_count?: number;
  /**
   * The first unknown file paths, each relative to its version folder.
   */
  unknown_files?: string[];
  [k: string]: unknown;
}
export interface OutputPortableSaveExportPreview {
  base_sha256?: string | null;
  blockers: PortableSaveBlocker[];
  content_sha256?: string | null;
  /**
   * Exactly the files the export would contain.
   */
  files: PortableSaveFile[];
  identity?: PortableSaveIdentity | null;
  port_id: string;
  /**
   * Everything else in the game's player-data folder, which stays here.
   */
  stays_local: LocalDataEntry[];
  [k: string]: unknown;
}
export interface PortableSaveFile {
  /**
   * Relative path inside the game's player-data folder, `/` separated.
   */
  path: string;
  sha256: string;
  size: number;
  [k: string]: unknown;
}
/**
 * Exact identity of one side of a portable-save transfer.
 */
export interface PortableSaveIdentity {
  contract_id: string;
  platform: Platform;
  port_id: string;
  /**
   * Installed game version that produced or will read the progress.
   */
  version: string;
  [k: string]: unknown;
}
/**
 * An entry that stays on this device, with the reason it does not move.
 */
export interface LocalDataEntry {
  directory: boolean;
  path: string;
  role: PersistentDataRole;
  [k: string]: unknown;
}
export interface OutputPortableSaveExportResult {
  base_sha256?: string | null;
  content_sha256: string;
  files: PortableSaveFile[];
  identity: PortableSaveIdentity;
  path: string;
  [k: string]: unknown;
}
export interface OutputPortableSaveImportPreview {
  blockers: PortableSaveBlocker[];
  changes: PortableSaveFileChange[];
  destination?: PortableSaveIdentity | null;
  incoming_content_sha256: string;
  local_content_sha256?: string | null;
  options: PortableSaveImportOptions;
  port_id: string;
  preview_sha256: string;
  relation: PortableSaveRelation;
  /**
   * Current player data is copied to a backup before anything changes.
   */
  safety_backup_will_be_created: boolean;
  source: PortableSaveIdentity;
  stays_local: LocalDataEntry[];
  [k: string]: unknown;
}
export interface PortableSaveFileChange {
  effect: PortableSaveFileEffect;
  incoming?: PortableSaveFile | null;
  local?: PortableSaveFile | null;
  path: string;
  [k: string]: unknown;
}
/**
 * Explicit player choices bound into the reviewed import.
 */
export interface PortableSaveImportOptions {
  /**
   * Remove local save slots that are absent from the incoming progress.
   */
  remove_local_only_saves: boolean;
  /**
   * Replace diverged local progress. Local progress is still kept in the
   * safety backup and the incoming progress in its own snapshot.
   */
  replace_diverged_progress: boolean;
  [k: string]: unknown;
}
export interface OutputPortableSaveImportResult {
  content_sha256: string;
  import_snapshot: BackupRecord1;
  /**
   * Snapshot of this device's data from immediately before the import.
   */
  safety_backup?: BackupRecord | null;
  [k: string]: unknown;
}
/**
 * Snapshot holding the imported state; restorable like any backup.
 */
export interface BackupRecord1 {
  /**
   * Present only for snapshots Portcove took automatically.
   */
  automatic?: AutomaticSnapshotLabel | null;
  created_at: number;
  file_count: number;
  id: string;
  path: string;
  port_id: string;
  /**
   * Inventory-only discovery. Planning verifies the retained snapshot and installations again.
   */
  recovery_review?: BackupRecoveryReview | null;
  sha256: string;
  size: number;
  /**
   * Unknown player-side files kept in the backup's separate area (#5359).
   * They are not counted in `file_count`, and restore does not put them
   * back. Omitted when zero.
   */
  unknown_file_count?: number;
  [k: string]: unknown;
}
/**
 * Exact retained private work that may be discarded after explicit review.
 */
export interface OutputPreparationCleanupPreview {
  backup_path: string;
  cleanup_is_irreversible: boolean;
  format_version: number;
  interrupted_cleanup_will_retry: boolean;
  logs_path: string;
  operation_id: string;
  original_install_path: string;
  persistent_data_path: string;
  port_id: string;
  preview_sha256: string;
  retained: AdoptionCopyPlan;
  retained_path: string;
  source_path: string;
  [k: string]: unknown;
}
export interface PreparationOptions {
  /**
   * This family currently exposes the catalog's reviewed defaults only.
   */
  mode: "default" | "ghostship200_legacy" | "source_only";
  target: Platform;
}
export interface OutputPreparationPlan {
  copy: AdoptionCopyPlan1;
  format_version: number;
  inputs: PreparationInputs;
  plan_sha256: string;
  port_id: string;
  [k: string]: unknown;
}
/**
 * A copy identity, checked only after the existing install trust checks pass.
 */
export interface AdoptionCopyPlan1 {
  directories: string[];
  files: AdoptionCopyFile[];
  skipped_entries: AdoptionSkippedEntry[];
  total_bytes: number;
  [k: string]: unknown;
}
export interface PreparationInputs {
  conversion_tool: PreparationTool | null;
  /**
   * Binds the admitted port and source definitions; hashing does not admit a definition.
   */
  definition_sha256: string;
  host: Platform;
  install: InstallRecord;
  options: PreparationOptions;
  setup_tool?: PreparationTool | null;
  source: SourceRecord;
  source_inspection: SourceInspectionReport;
  [k: string]: unknown;
}
export interface PreparationTool {
  path: string;
  sha256: string;
  size: number;
  [k: string]: unknown;
}
/**
 * A stable, complete explanation of selected source bytes. `state_code` is an
 * open string so clients can preserve an unfamiliar future state instead of
 * failing enum deserialization. Detailed enums remain versioned by the report
 * and outer API schema boundaries.
 */
export interface SourceInspectionReport {
  applications: SourceApplicationInspection[];
  /**
   * Informational naming from the player's DAT files. It never affects
   * `inspection.assessment`; present only when DAT files are saved.
   */
  dump_identification?: DumpIdentification | null;
  evidence: SourceEvidenceLink[];
  expected_identity?: SourceIdentityProfile | null;
  health: SourceHealth;
  inspection?: SourceInspection | null;
  legacy: SourceLegacyCoverage;
  next_action: string;
  /**
   * Descriptive matches for this current registered observation only.
   */
  original_editions?: VerifiedOriginalEdition[];
  problem?: SourceInspectionProblem | null;
  profile_id: string;
  registered?: SourceRecord | null;
  schema_version: number;
  state_code: string;
  summary: string;
  [k: string]: unknown;
}
export interface SourceApplicationInspection {
  contract: PortSourceContract;
  contract_result: SourceContractResult;
  port_id: string;
  port_name: string;
  qualification: SourceQualificationCoverage;
  release_applicability: SourceReleaseApplicability;
  role: PortSourceRole;
  [k: string]: unknown;
}
export interface SourceQualificationCoverage {
  exact_records: SourceEvidence[];
  /**
   * Conservative legacy port-wide coverage. It is not exact source qualification.
   */
  legacy_automated_platforms: Platform[];
  /**
   * Conservative legacy port-wide coverage. It is not exact source qualification.
   */
  legacy_hands_on_platforms: Platform[];
  [k: string]: unknown;
}
export interface SourceReleaseApplicability {
  reviewed_bindings: SourceContractApplicability[];
  /**
   * Open code: `artifact_bound`, `upstream_release_bound`,
   * `integration_contract_bound`, or `not_rebound`.
   */
  state_code: string;
  [k: string]: unknown;
}
/**
 * Informational naming of selected bytes against the player's DAT files.
 */
export interface DumpIdentification {
  checked_reference_count: number;
  /**
   * Fixed statement of the admission boundary shown with every result.
   */
  limitation: string;
  /**
   * Total matching entries; `matches` holds at most the first sixteen.
   */
  match_count: number;
  matches: DumpMatch[];
  /**
   * Open code: `identified`, `partially_identified`, `not_listed`,
   * `not_checked` or `references_unavailable`.
   */
  state_code: string;
  summary: string;
  unavailable_references: DatReferenceStatus[];
  [k: string]: unknown;
}
export interface DumpMatch {
  /**
   * True when every required file of the entry matched.
   */
  complete: boolean;
  /**
   * Required files: those with a SHA-1 or SHA-256 that aren't cue or gdi
   * descriptors. CRC32- or MD5-only files can't be compared and don't count.
   */
  entry_file_count: number;
  /**
   * Sanitized DAT entry name, for example `Final Fantasy VII (USA) (Disc 1)`.
   */
  entry_name: string;
  matched_files: DumpMatchedFile[];
  reference_id: string;
  reference_name: string;
  [k: string]: unknown;
}
export interface DumpMatchedFile {
  algorithm: SourceDigestAlgorithm;
  /**
   * The observed component (for example `disc-1`) when the match was not the
   * whole selection.
   */
  component_id?: string | null;
  file_name: string;
  /**
   * The observed byte scope that matched, for example `canonical-n64-big-endian`.
   */
  scope:
    | "original-file"
    | "original-container"
    | "normalized-content"
    | "canonical-n64-big-endian"
    | "snes-headerless-content"
    | "archive-member"
    | "gamecube-normalized-iso"
    | "psx-normalized-track-set"
    | "file-set-member"
    | "disc-set-member";
  [k: string]: unknown;
}
export interface SourceEvidenceLink {
  authority: string;
  authority_ref: string;
  claim: string;
  id: string;
  immutable_url: string;
  live_url?: string | null;
  reviewed_at: string;
  role: CatalogEvidenceRole;
  [k: string]: unknown;
}
export interface SourceLegacyCoverage {
  /**
   * True for an Alpha 1 or other supported row that predates structured observations.
   */
  registration_identity_not_recorded: boolean;
  /**
   * Historical evidence without an exact variant remains visible but is never exact coverage.
   */
  variant_unspecified_records: SourceEvidence[];
  [k: string]: unknown;
}
/**
 * A reviewed original edition for one port using the verified source profile.
 */
export interface VerifiedOriginalEdition {
  original_game_id: string;
  port_id: string;
  source_edition_id: string;
  [k: string]: unknown;
}
export interface SourceInspectionProblem {
  /**
   * Open, stable machine code. Unknown future values remain readable.
   */
  code: string;
  message: string;
  /**
   * Optional host-tool identifier that adapters can use to offer the
   * matching shared readiness controls. Other error details remain private.
   */
  tool_id?: string | null;
  [k: string]: unknown;
}
export interface ProfileOriginalInstance {
  binding: OriginalBinding;
  instance_id: string;
  path: string;
  [k: string]: unknown;
}
export interface OutputProfileOriginalReview {
  current_instance_id: string;
  current_path: string | null;
  embedded: boolean;
  /**
   * Other saved instances whose current bytes the retained contract admits.
   */
  instances: ProfileOriginalInstance[];
  source_profile: SourceProfile;
  [k: string]: unknown;
}
export interface ProfileRecipe {
  format: number;
  /**
   * SHA-256 of the recipe's canonical content with this field empty.
   */
  identity_sha256: string;
  loader: LoaderContractRef | null;
  orderings: TypedOrdering[];
  originals: RecipeOriginal[];
  packages: RecipePackage[];
  port_id: string;
  runtime: RecipeRuntime;
  /**
   * Portable, exact-package settings. Omitted by format 1.
   */
  settings?: RecipeModSetting[];
  /**
   * Inputs this recipe cannot reproduce; always stated, never implied.
   */
  uncaptured: string[];
}
/**
 * Local original identity, without its path or payload.
 */
export interface RecipeOriginal {
  requirement_id: string;
  sha256: string;
  size: number;
  /**
   * Earlier recipes identified content only. Format 3 also binds its saved representation.
   */
  storage?: RecipeOriginalStorage | null;
}
export interface RecipeOriginalStorage {
  observed_identity_sha256?: string | null;
  sha256: string;
  size: number;
}
export interface RecipePackage {
  enabled: boolean;
  native_id: string;
  native_version: string | null;
  provider: ProviderPackageRef | null;
  provider_requires?: ProviderRequirement[];
  requires: string[];
  sha256: string;
  size: number;
}
export interface RecipeRuntime {
  artifact: ArtifactIdentity1;
  definition: DefinitionSelectionIdentity | null;
  installed_contract_sha256: string;
  platform: Platform;
  runtime: RuntimeIdentity | null;
}
/**
 * Exactly one reviewed, manifest-declared option in a shareable recipe.
 */
export interface RecipeModSetting {
  native_id: string;
  option_id: string;
  package_sha256: string;
  value: RecipeModSettingValue;
}
/**
 * The exact setup change for review. Applying it preserves the current save group.
 * Recovery does not restore an old save or claim save compatibility.
 */
export interface OutputProfileRecoveryPlan {
  current: ProfileRevision;
  holds: RetainedBuildGap[];
  originals: OriginalStatus[];
  plan_sha256: string;
  progress: ProfileRecoveryProgress;
  selected_revision: number | null;
  target: ProfileRevision;
  update_policy: ProfileUpdatePolicy;
  [k: string]: unknown;
}
export interface RetainedBuildGap {
  code: ErrorCode;
  details: {
    [k: string]: string;
  };
  message: string;
  [k: string]: unknown;
}
export interface OutputProviderBrowsePage {
  /**
   * How current an observation is. A confirmed empty result is `Fresh`; an outage
   * that falls back to earlier data is `Stale`, never an empty list.
   */
  freshness: "fresh" | "revalidated" | "stale";
  /**
   * The game's catalog name, for presentation.
   */
  game_name: string;
  /**
   * Highest page browsing offers.
   */
  last_page: number;
  observed_at: number;
  /**
   * Records on this page the provider labels as another game; not listed.
   */
  other_game_records: number;
  page: ProviderPage;
  port_id: string;
  provider: string;
  [k: string]: unknown;
}
/**
 * One page of mods, most downloaded first. `page.complete` is false when more
 * pages exist.
 */
export interface ProviderPage {
  /**
   * False when more pages exist; callers must not treat a page as the whole result.
   */
  complete: boolean;
  page: number;
  projects: ProviderProject[];
  total: number;
  [k: string]: unknown;
}
export interface ProviderProject {
  files: ProviderFileCandidate[];
  /**
   * The provider's game identity for this project; compared against a reviewed
   * binding, never matched by name or popularity.
   */
  game_id: string | null;
  listing?: ProviderListing | null;
  name: string;
  obsolete: boolean;
  profile_url: string;
  project_id: string;
  provider: string;
  /**
   * Present when the wire response did not establish project eligibility.
   */
  status_unknown?: ProviderStatusUnknown | null;
  submitter: string | null;
  /**
   * File records the adapter could not read. Non-zero means the file list is
   * incomplete, so "no newer file" or "file removed" cannot be concluded.
   */
  unreadable_files: number;
  updated_at: number;
  /**
   * Displayed version label; it does not identify bytes (a file can change
   * under an unchanged label).
   */
  version: string | null;
  [k: string]: unknown;
}
/**
 * A provider's own claims about one downloadable file. The checksum is the
 * provider's claim; an MD5 or any provider-supplied digest never authenticates
 * a publisher.
 */
export interface ProviderFileCandidate {
  added_at: number;
  archived: boolean;
  claimed_md5: string | null;
  /**
   * Provider scan outcomes, as claimed ("clean", "infected", ...). Not an assurance.
   */
  claimed_scan: string | null;
  /**
   * Canonical download location derived from `file_id`, never a provider-supplied URL.
   */
  download_url: string;
  /**
   * Provider file identity; distinct from the project and from any version label.
   */
  file_id: string;
  file_name: string;
  size: number;
  /**
   * Present when the wire response did not establish archival status.
   */
  status_unknown?: ProviderStatusUnknown | null;
  /**
   * Exact provider coordinates, independent of native loader requirements.
   * Absent for providers that do not supply this field.
   */
  thunderstore_dependencies?: ThunderstoreDependency[] | null;
  [k: string]: unknown;
}
/**
 * One exact Thunderstore dependency coordinate from a version listing.
 */
export interface ThunderstoreDependency {
  namespace: string;
  package: string;
  version: string;
  [k: string]: unknown;
}
/**
 * A bounded snapshot for searching, filtering and sorting before paginating.
 */
export interface OutputProviderCatalog {
  /**
   * False when additional or unreadable records may exist.
   */
  complete: boolean;
  /**
   * Records the provider reports for the whole listing, when it reports one.
   */
  expected_total?: number | null;
  freshness: ProviderFreshness;
  /**
   * Scope of older unscoped package references, when they belong to this catalog.
   */
  legacy_game_id?: string | null;
  /**
   * Provider page to continue from when this read stopped at its request
   * bound. Absent when the listing ended or could not be read consistently.
   */
  next_page?: number | null;
  observed_at: number;
  projects: ProviderProject[];
  [k: string]: unknown;
}
export interface ProviderInstallPlan {
  conflicts: AssetConflict[];
  conflicts_truncated: boolean;
  /**
   * Computed from the actual downloaded bytes.
   */
  download_sha256: string;
  download_size: number;
  /**
   * Profile revision this plan was reviewed against.
   */
  expected_revision: number;
  file: ProviderFileCandidate;
  /**
   * Entries of the provider's wrapper that are not packages and were not read.
   */
  ignored_entries: number;
  members: PlanMember[];
  plan_sha256: string;
  port_id: string;
  profile_id: string;
  project_name: string;
  provider: ProviderPackageRef;
  /**
   * Installed packages this plan replaces: the same native ID with different
   * bytes, or a package the game loads as the same mod under another extension.
   */
  replaces: string[];
  /**
   * Private workspace reviews use distinct staging even for the same file.
   */
  review_nonce?: string | null;
  /**
   * What this plan relies on without verifying.
   */
  unverified_claims: string[];
  /**
   * Exact Thunderstore wrapper closure in dependency-first order.
   */
  wrappers?: ProviderWrapper[];
  [k: string]: unknown;
}
export interface PlanMember {
  asset_count: number;
  file_name: string;
  /**
   * What the package runs if installed (Recomp code); empty for asset mods.
   */
  runs_code?: RecompExecution[];
  sha256: string;
  size: number;
  [k: string]: unknown;
}
export interface ProviderWrapper {
  download_sha256: string;
  download_size: number;
  file: ProviderFileCandidate;
  members: {
    [k: string]: string;
  };
  provider: ProviderPackageRef;
  [k: string]: unknown;
}
export interface OutputProviderProjectView {
  /**
   * Current files that Core can review for this port's loader. The bytes
   * still have to pass the ordinary install review.
   */
  eligible_file_ids?: string[] | null;
  freshness: ProviderFreshness;
  /**
   * The game's catalog name, for presentation.
   */
  game_name: string;
  observed_at: number;
  port_id: string;
  project: ProviderProject1;
  [k: string]: unknown;
}
/**
 * The project's files; a file ID with this project ID is what `provider-plan`
 * reviews.
 */
export interface ProviderProject1 {
  files: ProviderFileCandidate[];
  /**
   * The provider's game identity for this project; compared against a reviewed
   * binding, never matched by name or popularity.
   */
  game_id: string | null;
  listing?: ProviderListing | null;
  name: string;
  obsolete: boolean;
  profile_url: string;
  project_id: string;
  provider: string;
  /**
   * Present when the wire response did not establish project eligibility.
   */
  status_unknown?: ProviderStatusUnknown | null;
  submitter: string | null;
  /**
   * File records the adapter could not read. Non-zero means the file list is
   * incomplete, so "no newer file" or "file removed" cannot be concluded.
   */
  unreadable_files: number;
  updated_at: number;
  /**
   * Displayed version label; it does not identify bytes (a file can change
   * under an unchanged label).
   */
  version: string | null;
  [k: string]: unknown;
}
export interface OutputProviderUpdateObservation {
  freshness: ProviderFreshness | null;
  installed_version: string | null;
  native_id: string;
  /**
   * Candidates oldest first (GameBanana file ID, Thunderstore publish date);
   * more than one is ambiguous.
   */
  newer_files: ProviderFileCandidate[];
  observed_version: string | null;
  provider: ProviderPackageRef;
  reason: string | null;
  state: ProviderUpdateState;
  /**
   * False with `NewerFiles` means files changed under an unchanged version label.
   */
  version_changed: boolean;
  [k: string]: unknown;
}
export interface OutputQuaddictedCatalog {
  freshness: ProviderFreshness;
  /**
   * Unix seconds when the provider data was last confirmed.
   */
  observed_at: number;
  value: QuaddictedPage;
  [k: string]: unknown;
}
export interface QuaddictedPage {
  attribution: string;
  engine: QuakeEngine;
  entries: QuaddictedEntry[];
  /**
   * The provider returned a row beyond this page, so another page exists.
   * False means the provider listed no further row for this query.
   */
  may_have_more: boolean;
  page: number;
  source_url: string;
  unreadable_rows: number;
  [k: string]: unknown;
}
export interface QuaddictedEntry {
  authors: string[];
  claimed_bytes: number | null;
  /**
   * Publisher metadata claim. This adapter never verifies or downloads bytes.
   */
  claimed_sha256: string;
  content_kind: string[];
  engine_compatibility: QuaddictedEngineCompatibility;
  engine_requirements: string[];
  filename: string | null;
  install_notes: QuaddictedInstallNotes;
  page_url: string;
  /**
   * Provider notes, for text rendering only. May contain markup as literal text.
   */
  provider_notes: string[];
  release_date: string | null;
  /**
   * Exact provider-declared locations. These are display data.
   */
  source_urls: string[];
  title: string;
  [k: string]: unknown;
}
/**
 * Inert extraction/launch descriptions. Never interpreted by this adapter.
 */
export interface QuaddictedInstallNotes {
  command_line: string[];
  dependencies: string[];
  extract: string | null;
  extract_mapping: {
    [k: string]: string;
  };
  start_maps: string[];
  [k: string]: unknown;
}
/**
 * Private provider staging bound to one exact recipe and expected package.
 */
export interface OutputRecipeAcquisitionPlan {
  native_id: string;
  provider_plan: ProviderInstallPlan;
  recipe_identity_sha256: string;
  [k: string]: unknown;
}
/**
 * The provider files a recipe review has staged. Each provider plan is held
 * once, however many of its members the recipe uses, so a shared closure
 * costs its plan once in the review, its records and IPC.
 */
export interface RecipeImportPlan {
  acquisitions?: RecipeAcquisitionRef[];
  can_apply: boolean;
  code_approval?: RecipeCodeApproval[];
  /**
   * Why applying is not possible yet; empty when every input is present.
   */
  holds: string[];
  /**
   * The exact installation the new profile would bind, when one matches.
   */
  install_id: string | null;
  originals: RecipeInputPlan[];
  packages: RecipeInputPlan[];
  plan_sha256: string;
  /**
   * Missing packages with an exact coordinate that the player can check.
   */
  provider_checks?: string[];
  provider_plans?: ProviderInstallPlan[];
  recipe: ProfileRecipe;
  runtime: RecipeInputPlan;
  /**
   * Exact, path-free local resolutions consumed by the reviewed import.
   */
  verified_originals?: OriginalBinding[];
  [k: string]: unknown;
}
/**
 * One staged recipe package and the provider plan (by digest) that holds it.
 */
export interface RecipeAcquisitionRef {
  native_id: string;
  plan_sha256: string;
}
export interface RecipeCodeApproval {
  native_id: string;
  runs: RecompExecution[];
  sha256: string;
  [k: string]: unknown;
}
export interface RecipeInputPlan {
  detail: string;
  name: string;
  status: RecipeInputStatus;
  [k: string]: unknown;
}
export interface OutputRecommendationMetadata {
  capabilities: RecommendationCapabilityObservation[];
  format_version: number;
  observations: RecommendationObservation[];
}
export interface RecommendationCapabilityObservation {
  capability: string;
  explanation: string;
  id: string;
  kind: RecommendationEvidenceKind;
  observed_at: number;
  scope: RecommendationScope;
  source: string;
  state: RecommendationRequirement;
}
export interface RecommendationObservation {
  explanation: string;
  /**
   * Explicit accepted fixes. Only applicable (exact release and artifact) observed
   * gameplay/save success can clear a failure.
   */
  fixes: string[];
  id: string;
  kind: RecommendationEvidenceKind;
  observed_at: number;
  outcome: RecommendationOutcome;
  scope: RecommendationScope;
  source: string;
  supersedes: string[];
}
export interface OutputReconcileBatchOutcome {
  /**
   * An update check a provider request limit stopped: not checked, update state
   * unknown; the next check starts with it.
   */
  deferred?: UpdateCheckDeferral | null;
  error: FailureReport | null;
  ok: boolean;
  port_id: string;
  result: ReconcileResult | null;
  [k: string]: unknown;
}
export interface ReconcileResult {
  action: ReconcileAction;
  check: UpdateCheck;
  install: InstallRecord | null;
  policy: UpdatePolicy;
  port_id: string;
  [k: string]: unknown;
}
export interface OutputRestoreResult {
  restored_backup: BackupRecord;
  safety_backup: BackupRecord | null;
  [k: string]: unknown;
}
export interface OutputRetainedBuildBindingPreview {
  build: RetainedBuildIdentity;
  preview_sha256: string;
  previous: RetainedBuildReference | null;
  /**
   * Offered recovery builds this binding retires under the retention policy.
   * The installations stay registered; only the offer ends.
   */
  retires?: RetainedBuildRevision[];
  setup_id: string;
  [k: string]: unknown;
}
export interface OutputRetainedBuildInventory {
  builds: RetainedBuild[];
  port_id: string;
  references: RetainedBuildResolution[];
  [k: string]: unknown;
}
export interface RetainedBuild {
  active: boolean;
  availability: RetainedBuildAvailability;
  gap: RetainedBuildGap | null;
  identity: RetainedBuildIdentity | null;
  install: InstallRecord;
  /**
   * Setups keeping this build only as an offered recovery target.
   */
  offered_by: string[];
  previous: boolean;
  retained_by: string[];
  [k: string]: unknown;
}
/**
 * A verified observation, not permission to launch. Consumers must use the
 * ordinary locked launch/preparation paths and recheck their current holds.
 */
export interface RetainedBuildResolution {
  availability: RetainedBuildAvailability;
  gap: RetainedBuildGap | null;
  history: RetainedBuildHistoryResolution[];
  install: InstallRecord | null;
  reference: RetainedBuildReference;
  /**
   * Offers this setup no longer makes, newest first.
   */
  retired?: RetainedBuildRetirement[];
  [k: string]: unknown;
}
/**
 * Current availability of one offered recovery target.
 */
export interface RetainedBuildHistoryResolution {
  availability: RetainedBuildAvailability;
  gap: RetainedBuildGap | null;
  install: InstallRecord | null;
  revision: RetainedBuildRevision;
  [k: string]: unknown;
}
/**
 * Durable record of one retirement (library schema 78). The installation was
 * not removed; only the offer ended.
 */
export interface RetainedBuildRetirement {
  /**
   * The reference revision that no longer offers the build.
   */
  binding_revision: number;
  reason: RetainedBuildRetirementReason;
  retired: RetainedBuildRevision;
  retired_at: number;
}
export interface OutputRetainedBuildRemovalPreview {
  preview_sha256: string;
  reference: RetainedBuildReference;
  [k: string]: unknown;
}
export interface OutputRetainedBuildRetirementPreview {
  preview_sha256: string;
  revision: RetainedBuildRevision;
  setup_id: string;
  [k: string]: unknown;
}
export interface OutputSaveFolderPushResult {
  /**
   * The same saves were already in the folder; nothing was written.
   */
  already_present: boolean;
  base_sha256?: string | null;
  content_sha256: string;
  path: string;
  [k: string]: unknown;
}
export interface OutputSaveFolderStatus {
  available: boolean;
  /**
   * False when the folder exceeded review limits; history is then unknown.
   */
  complete: boolean;
  entries: SaveFolderEntry[];
  folder: string;
  local_content_sha256?: string | null;
  local_published: boolean;
  /**
   * Another device set this device's current saves aside.
   */
  local_set_aside: boolean;
  next_step: SaveFolderNextStep;
  port_id: string;
  /**
   * Files in the folder that were ignored, with the reason.
   */
  problems: string[];
  [k: string]: unknown;
}
export interface SaveFolderEntry {
  /**
   * This device's progress already includes these saves.
   */
  already_included_here: boolean;
  base_sha256?: string | null;
  /**
   * Same qualified game version and platform contract as this device.
   */
  compatible: boolean;
  content_sha256: string;
  files: PortableSaveFile[];
  /**
   * Latest on its branch: no other saves in the folder continue from it.
   */
  head: boolean;
  relation: PortableSaveRelation;
  source: PortableSaveIdentity;
  /**
   * Set aside by an explicit choice; still kept and importable.
   */
  superseded: boolean;
  [k: string]: unknown;
}
export interface OutputSetupLaunchTargets {
  candidates: SetupLaunchTarget[];
  complete: boolean;
  entries_checked: number;
  explanation: string;
  pending_id: string;
  port_id: string;
  recommended_executable: string | null;
  [k: string]: unknown;
}
export interface SetupLaunchTarget {
  executable: string;
  reason: string;
  supporting_program: boolean;
  working_directory: string;
  [k: string]: unknown;
}
export interface OutputSignedCatalogEnvelope {
  format_version: number;
  key_id: string;
  /**
   * Exact UTF-8 bytes are signed; consumers must not reserialize before verification.
   */
  payload: string;
  signature: string;
}
export interface OutputSignedCatalogPayload {
  catalog: CatalogDocument;
  expires_at: number;
  issued_at: number;
  sequence: number;
}
export interface OutputSourceBatchOutcome {
  error: FailureReport | null;
  ok: boolean;
  profile_id: string;
  result: SourceVerification | null;
  [k: string]: unknown;
}
export interface SourceVerification {
  inspection: SourceInspectionReport1;
  path: string;
  profile_id: string;
  registered_at: number;
  sha256: string;
  size: number;
  storage_sha256: string;
  storage_size: number;
  verified_at: number;
  [k: string]: unknown;
}
/**
 * A stable, complete explanation of selected source bytes. `state_code` is an
 * open string so clients can preserve an unfamiliar future state instead of
 * failing enum deserialization. Detailed enums remain versioned by the report
 * and outer API schema boundaries.
 */
export interface SourceInspectionReport1 {
  applications: SourceApplicationInspection[];
  /**
   * Informational naming from the player's DAT files. It never affects
   * `inspection.assessment`; present only when DAT files are saved.
   */
  dump_identification?: DumpIdentification | null;
  evidence: SourceEvidenceLink[];
  expected_identity?: SourceIdentityProfile | null;
  health: SourceHealth;
  inspection?: SourceInspection | null;
  legacy: SourceLegacyCoverage;
  next_action: string;
  /**
   * Descriptive matches for this current registered observation only.
   */
  original_editions?: VerifiedOriginalEdition[];
  problem?: SourceInspectionProblem | null;
  profile_id: string;
  registered?: SourceRecord | null;
  schema_version: number;
  state_code: string;
  summary: string;
  [k: string]: unknown;
}
export interface OutputSourceDiscoveryRequest {
  limits: SourceDiscoveryLimits1;
  profile_ids: string[];
  roots: string[];
  [k: string]: unknown;
}
export interface SourceDiscoveryLimits1 {
  max_candidates: number;
  max_depth: number;
  max_entries: number;
  max_file_bytes: number;
  max_hash_bytes: number;
  [k: string]: unknown;
}
export interface OutputSourceImportPlan {
  admission_mode: SourceAdmissionMode;
  destination: string;
  destination_exists: boolean;
  existing_registration: SourceRecord | null;
  mode: SourceImportMode;
  plan_sha256: string;
  profile_id: string;
  required_bytes: number;
  reuse_existing: boolean;
  schema_version: number;
  source: SourceRecord;
  /**
   * Binds the reviewed path to its filesystem objects as well as its bytes.
   */
  source_guard_sha256: string;
  [k: string]: unknown;
}
export interface OutputSourceImportResult {
  copied: boolean;
  import_id: string;
  mode: SourceImportMode;
  original_deleted: boolean;
  original_retained: boolean;
  outcome: SourceImportOutcome;
  profile_id: string;
  recovered: boolean;
  registered: SourceRecord;
  retained_original_path?: string | null;
  [k: string]: unknown;
}
export interface SourceInboxPaths {
  profile: string | null;
  profile_id: string | null;
  root: string;
  [k: string]: unknown;
}
export interface OutputSourceInboxResolution {
  candidates: SourceInboxCandidate[];
  operation_id: string;
  paths: SourceInboxPaths;
  profile_id: string;
  selected: SourceRecord | null;
  state: SourceInboxResolutionState;
  stats: SourceInboxScanStats;
  [k: string]: unknown;
}
export interface SourceInboxCandidate {
  automatically_reusable: boolean;
  inspection: SourceInspection;
  [k: string]: unknown;
}
export interface SourceInboxScanStats {
  candidates_inspected: number;
  entries_examined: number;
  /**
   * Bytes charged to the scan's hashing budget. Specialized disc estimates
   * are conservative because their established tools materialize normalized bytes.
   */
  hash_bytes: number;
  issues: SourceDiscoveryIssue[];
  issues_omitted: number;
  limits_reached: SourceDiscoveryLimit[];
  symlinks_skipped: number;
  [k: string]: unknown;
}
/**
 * Read-only result for paths offered through a host intake surface such as
 * native drag and drop. The core, rather than the host adapter, decides
 * whether the offered shape can be inspected for the requested profile.
 */
export interface OutputSourceIntakeInspection {
  input_count: number;
  next_action: string;
  problem?: SourceInspectionProblem | null;
  profile_id: string;
  report?: SourceInspectionReport | null;
  schema_version: number;
  /**
   * Open stable code. A successful single-path inspection reuses the nested
   * source report's state code.
   */
  state_code: string;
  summary: string;
  [k: string]: unknown;
}
export interface OutputSourceRelinkPlan {
  original: SourceRecord;
  preview_sha256: string;
  replacement: SourceRecord;
  [k: string]: unknown;
}
export interface OutputSourceRemovalPreview {
  dependent_port_ids: string[];
  installed_dependent_port_ids: string[];
  preview_sha256: string;
  source: SourceRecord;
  [k: string]: unknown;
}
export interface OutputSourceReuseReview {
  applications: SourceReuseApplication[];
  inspection: SourceInspectionReport;
  reference: SourceRegistrationReference;
  registration: SourceRecord;
  [k: string]: unknown;
}
export interface SourceReuseApplication {
  additional_checks: string[];
  can_review_setup: boolean;
  compatibility: SourceReuseCompatibility;
  contract_id: string;
  port_id: string;
  port_name: string;
  role: PortSourceRole;
  summary: string;
  [k: string]: unknown;
}
export interface SourceRegistrationReference {
  profile_id: string;
  reference_sha256: string;
}
/**
 * A proposed static image for one role, with attribution. Not a selection.
 */
export interface SteamGridDbCandidate {
  author: SteamGridDbAuthor;
  height: number;
  id: number;
  mime: string;
  role: SteamGridDbArtworkRole;
  score: number;
  style: string;
  thumb: string;
  url: string;
  width: number;
  [k: string]: unknown;
}
export interface SteamGridDbAuthor {
  name: string;
  steam64: string | null;
  [k: string]: unknown;
}
export interface SteamGridDbGame {
  id: number;
  name: string;
  verified: boolean;
  [k: string]: unknown;
}
export interface OutputSteamgriddbKeyStatus {
  /**
   * Whether a player key is stored; the key itself is never returned.
   */
  configured: boolean;
  [k: string]: unknown;
}
export interface OutputSteamgriddbListingReport {
  checked_at: number;
  images: SteamGridDbImageCheck[];
  /**
   * Whether these results were recorded in the library. A cancelled check, or
   * one whose recording failed, still reports what it saw.
   */
  recorded: boolean;
  /**
   * Removals left for the next check, export or move because one check
   * removes a bounded number while it holds the library.
   */
  removal_deferred: number;
  /**
   * Removals that failed, usually because another program holds the file.
   * Portcove no longer shows or hands out these copies.
   */
  removal_failed: number;
  /**
   * Copies of withdrawn images removed from the library during this check,
   * including removals left over from earlier checks.
   */
  removed: number;
  /**
   * Attempted results that could not be written and stay unrecorded; they are
   * checked again first next time.
   */
  skipped: number;
  stopped: SteamGridDbCheckStop | null;
}
export interface SteamGridDbImageCheck {
  asset_sha256: string;
  /**
   * Whether this run requested the image's listing and reached a conclusion
   * other than running out of budget; images not reached are `false`.
   */
  attempted: boolean;
  attribution: ArtworkAttribution;
  /**
   * What recording this result changed; `none` when the check was not recorded.
   */
  effect: "none" | "withdrawn" | "removed" | "listed_again";
  /**
   * When Portcove removed the stored copy behind this record, as recorded
   * after this check; choosing the image again restores it.
   */
  evicted_at: number | null;
  listing: SteamGridDbListingResult;
  /**
   * The `total` SteamGridDB reported for the image's listing, when one was read.
   */
  listing_total: number | null;
  /**
   * When a verified listing first lacked this image, as recorded in the
   * library after this check; cleared only by a later observed listing.
   */
  not_listed_since: number | null;
  source: SteamGridDbSourceStatus;
  /**
   * When a check confirmed this record withdrawn, as recorded after this
   * check; cleared when it is seen listed again or chosen again.
   */
  withdrawn_at: number | null;
}
export interface OutputStoreGameInstalls {
  /**
   * The stores this host's metadata was read for. A store missing here was
   * not checked, which is different from having no games installed.
   */
  checked_stores: GameStore[];
  installs: StoreGameInstall[];
  /**
   * Whether a detection bound stopped the list early.
   */
  limited: boolean;
  /**
   * Store entries left out because their metadata was unreadable, malformed,
   * unsafe or named a folder that does not exist.
   */
  skipped_entries: number;
  [k: string]: unknown;
}
/**
 * One game folder a store installed, as the store's own metadata records it.
 */
export interface StoreGameInstall {
  /**
   * Reviewed search hint. The source profile still verifies the actual files.
   */
  original_folder?: StoreOriginalFolder | null;
  /**
   * Canonical existing folder.
   */
  path: string;
  /**
   * Stable store product identity when the installation metadata supplies one.
   */
  product_id?: string | null;
  /**
   * The saved game-file folder at exactly this path, when there is one.
   */
  saved_root_id: string | null;
  store: GameStore;
  /**
   * The store's title for the game; a label, never an identity.
   */
  title: string;
  [k: string]: unknown;
}
export interface StoreOriginalFolder {
  path: string;
  profile_id: string;
  [k: string]: unknown;
}
/**
 * Immutable operands for a future exact lifecycle evidence check. Preparation
 * has no publication or support authority.
 */
export interface OutputSuccessorEvidencePreparation {
  anchor_observations: SourceEvidence[];
  predecessor: SuccessorEvidenceSubject;
  rule_version: number;
  selected_at: number;
  successor: SuccessorEvidenceSubject;
  [k: string]: unknown;
}
/**
 * The custody and operational coordinates of one exact managed package.
 */
export interface SuccessorEvidenceSubject {
  artifact_sha256: string;
  asset_id: number;
  channel: ReleaseChannel;
  contract_id: string;
  coordinates: SupportCoordinates;
  definition: DefinitionSelectionIdentity;
  definition_sha256: string;
  platform: Platform;
  policy_sha256: string;
  release_id: number;
  repository_id: number;
  tag: string;
  trust_anchor_sha256: string;
  variants: SourceIdentity[];
  [k: string]: unknown;
}
/**
 * Conservative comparisons derived from complete typed operational coordinates.
 */
export interface SupportCoordinates {
  data: string;
  launch: string;
  setup: string;
  [k: string]: unknown;
}
export interface OutputUpdateBatchOutcome {
  /**
   * An update check a provider request limit stopped: not checked, update state
   * unknown; the next check starts with it.
   */
  deferred?: UpdateCheckDeferral | null;
  error: FailureReport | null;
  ok: boolean;
  port_id: string;
  result: InstallRecord | null;
  [k: string]: unknown;
}
/**
 * The expected provider cost of checking a set of games at once.
 */
export interface OutputUpdateCheckForecast {
  counted_requests: number;
  games: number;
  sign_in_relief_requests: number;
  [k: string]: unknown;
}
export interface OutputUpstreamObservationReport {
  adapter: AdapterKind;
  catalog_definition_sha256: string;
  eligibility_scope: string;
  engine_api_schema_version: number;
  evidence: ObservationEvidence;
  fact_provenance: FactProvenance;
  facts_sha256: string;
  format: number;
  observed_at: string;
  port_id: string;
  projections: ChannelObservation[];
  /**
   * Typed role and host facts for each release a projection observed
   * (latest observed, channel candidate, reviewed fallback or eligible), in
   * provider order. A consumer checks each fact's `source` before treating
   * its role as authorized.
   */
  release_facts?: ObservedReleaseFacts[];
  repository_id: number;
  [k: string]: unknown;
}
export interface ObservationEvidence {
  artifact_bytes_verified: boolean;
  catalog_admission_assessed: boolean;
  provider_authenticated: boolean;
  [k: string]: unknown;
}
export interface FactProvenance {
  catalog_definition_sha256: string;
  coverage: Coverage;
  facts_sha256: string;
  /**
   * Freshness is owned by the observer configuration; Core reports none.
   */
  fresh_until: string | null;
  /**
   * Core interprets one observation; the observer retains last-good facts.
   */
  last_good: LastGood | null;
  observed_at: string;
  parser: string;
  parser_version: number;
}
export interface LastGood {
  facts_sha256: string;
  observed_at: string;
}
export interface ChannelObservation {
  channel: ReleaseChannel;
  channel_candidate: ObservedReleaseIdentity | null;
  /**
   * Exact provider assets required for automatic integrity continuation.
   */
  checksum_sources?: ObservedChecksumSource[];
  hold_reasons: string[];
  latest_eligible: ObservedResolution | null;
  latest_observed: ObservedReleaseIdentity | null;
  platform: Platform;
  /**
   * The reviewed release that replaces an excluded channel candidate. Its
   * assets are needed to project it, like the candidate's.
   */
  reviewed_fallback?: ObservedReleaseIdentity | null;
  /**
   * Typed holds beside the stable `hold_reasons` strings.
   */
  route_holds?: RouteHold[];
  /**
   * The typed fact for the eligible or role-held artifact.
   */
  selected_artifact?: ArtifactFact | null;
  [k: string]: unknown;
}
export interface ObservedReleaseIdentity {
  id: number;
  provider_prerelease: boolean;
  published_at: string | null;
  tag: string;
  [k: string]: unknown;
}
export interface ObservedChecksumSource {
  asset_id: number;
  release_id: number;
  [k: string]: unknown;
}
export interface ObservedResolution {
  asset_id: number;
  release: ResolvedRelease;
  release_id: number;
  [k: string]: unknown;
}
export interface ArtifactFact {
  arch: TargetArch;
  asset_id: number;
  /**
   * Set when two authorizing sources disagreed about the role.
   */
  contradictory?: boolean;
  name: string;
  os: TargetOs;
  players?: PlayerCandidate[];
  role: ArtifactRole;
  sha256: string | null;
  size: number;
  source: FactSource;
}
/**
 * One package-relative program that may be the game's player.
 */
export interface PlayerCandidate {
  /**
   * The machine its PE, ELF or Mach-O header names, for example
   * `pe-x86-64`, `elf64-x86-64`, `macho-arm64` or
   * `macho-universal-arm64+x86-64`; an unnamed machine keeps its raw
   * number, for example `pe-0x01c2`. Absent when the source recorded only
   * a path.
   */
  machine?: string | null;
  path: string;
  sha256?: string | null;
}
export interface ObservedReleaseFacts {
  artifacts: ArtifactFact[];
  /**
   * False means the asset list is UNKNOWN, never "no player".
   */
  assets_complete: boolean;
  provider_prerelease: boolean;
  published_at: string | null;
  release_id: number;
  tag: string;
}
export interface OutputDesktopApplicationUpdatePreferences {
  /**
   * Check for updates at startup and periodically. A found update is only
   * announced; installing always needs the player's click.
   */
  automatic_checks: boolean;
  channel: ApplicationUpdateChannel;
}
export interface OutputDesktopApplicationUpdateStatus {
  available: ApplicationUpdateAvailable | null;
  checking: boolean;
  current_version: string;
  installing: boolean;
  last_checked_unix_seconds: number | null;
  [k: string]: unknown;
}
/**
 * A newer signed release announced by the channel feed.
 */
export interface ApplicationUpdateAvailable {
  channel: ApplicationUpdateChannel;
  /**
   * Publication date as written in the feed (RFC 3339).
   */
  date: string | null;
  notes: string | null;
  version: string;
  [k: string]: unknown;
}
export interface OutputDesktopArtworkSelectionPreview {
  original_sha256: string;
  png_base64: string;
  [k: string]: unknown;
}
/**
 * One scheduled check. `outcomes` holds only the games checked now; every game's
 * durable last result stays in its status.
 */
export interface OutputDesktopAutomaticInstalledUpdateCheck {
  /**
   * Unix seconds when the next installed game becomes due, if any is installed.
   */
  next_due_at: number | null;
  outcome: AutomaticUpdateCheckOutcome;
  outcomes: UpdateCheckOutcome[];
  [k: string]: unknown;
}
/**
 * One game's result in a bulk update check. A `deferred` item was not checked:
 * a provider allowance or throttle stopped it, its update state is unknown, and
 * the next bulk check after `deferred.resets_at` starts with it.
 */
export interface UpdateCheckOutcome {
  deferred?: UpdateCheckDeferral | null;
  error: FailureReport | null;
  ok: boolean;
  port_id: string;
  result: UpdateCheck | null;
  [k: string]: unknown;
}
export interface OutputDesktopBackupReview {
  persistent_data_path: string;
  port_name: string;
  preview: BackupActionPreview;
  [k: string]: unknown;
}
export interface OutputDesktopBootstrapStatus {
  error: FailureReport | null;
  generation: number;
  library_root: string | null;
  ready: boolean;
  selection: LibrarySelection | null;
  [k: string]: unknown;
}
/**
 * The exact text that will appear in the issue form, after redaction.
 */
export interface OutputDesktopBugReportDraft {
  /**
   * Dropdowns the player picks; empty for a bug report.
   */
  choices: ReportChoice[];
  fields: BugReportField[];
  [k: string]: unknown;
}
/**
 * A dropdown from the issue form. Its value travels as a field with the same id
 * and must be one of `options`.
 */
export interface ReportChoice {
  id: string;
  label: string;
  options: string[];
  [k: string]: unknown;
}
export interface BugReportField {
  id: string;
  label: string;
  value: string;
  [k: string]: unknown;
}
export interface OutputDesktopBugReportLink {
  /**
   * Plain text to copy when there is no link.
   */
  clipboard_text: string;
  /**
   * Pre-filled form link, or `None` when the text does not fit in a link.
   */
  url: string | null;
  [k: string]: unknown;
}
export interface OutputDesktopCliCommandContext {
  executable: string | null;
  library_root: string;
  platform: Platform;
  [k: string]: unknown;
}
/**
 * Retained matches for the current registration of each source profile.
 */
export interface OutputDesktopGameFileScanRegisteredMatches {
  candidates: SourceRecord[];
  preliminary_selections: SourceInspection[];
  [k: string]: unknown;
}
export interface InstallBatchRecord {
  cancel_requested: boolean;
  /**
   * Unix seconds Portcove recorded that it was closing, restarting or told
   * to stop while this unattended batch ran. An item the process then left
   * unsettled was stopped cleanly, which never counts as a crash.
   */
  clean_stop_at?: number | null;
  created_at: number;
  format_version: number;
  id: string;
  items: InstallBatchItem[];
  updated_at: number;
}
export interface InstallBatchItem {
  detail?: string | null;
  /**
   * For an unattended run: the partial-download entries its plan uses.
   * An unclean stop compares only these, so another game's download
   * progress never resets this game's crash-loop count.
   */
  download_keys?: string[];
  expected_plan_sha256: string;
  install_id?: string | null;
  port_id: string;
  state: InstallBatchItemState;
  /**
   * Set on a failed item whose failure came from a passing condition, so
   * unattended setup retries it later instead of counting a lasting failure.
   */
  temporary?: TemporaryFailure | null;
}
/**
 * What a temporary failure was, as recorded where it happened.
 */
export interface TemporaryFailure {
  cause: TemporaryCause;
  /**
   * Unix seconds the provider said its limit resets, when it said.
   */
  stated_reset?: number | null;
}
export interface OutputDesktopInstallBatchReview {
  capacity: InstallBatchCapacity;
  items: InstallBatchReviewItem[];
  [k: string]: unknown;
}
/**
 * Combined needs of the games ready to install.
 */
export interface InstallBatchCapacity {
  /**
   * Known downloads: releases, bundled runtimes and required extras.
   */
  download_bytes: number;
  /**
   * Ready games whose space needs could not be estimated.
   */
  unknown_space?: string[];
  volumes: InstallBatchVolume[];
  [k: string]: unknown;
}
/**
 * Space one volume needs for the games in a batch that will download.
 */
export interface InstallBatchVolume {
  available_bytes?: number | null;
  /**
   * A destination on the volume (the first game's).
   */
  path: string;
  port_ids: string[];
  /**
   * Sum of the games' temporary space floors on this volume. Final
   * installed sizes are not known in advance.
   */
  required_bytes: number;
  /**
   * Whether the volume has room for all of them together; unknown when its
   * free space could not be observed. Each game is checked again before it runs.
   */
  sufficient?: boolean | null;
  volume_identity?: string | null;
  [k: string]: unknown;
}
/**
 * One game in a batch review: its exact plan, or why it cannot run yet.
 */
export interface InstallBatchReviewItem {
  hold?: string | null;
  plan?: GameInstallPlan | null;
  port_id: string;
  [k: string]: unknown;
}
export interface OutputDesktopLaunchResult {
  processId: number | null;
  sessionId: string;
  [k: string]: unknown;
}
export interface LibraryMembershipOutcome {
  outcome: LibraryMembershipOutcomeKind;
  port_id: string;
  [k: string]: unknown;
}
export interface OutputDesktopLibraryOrganization {
  collections: {
    [k: string]: CollectionPreference;
  };
  /**
   * Explicit opt-in, separate from Saved or Favorites and never automatic installation.
   */
  followed_port_ids: string[];
  followed_release_acknowledgments: {
    [k: string]: string[];
  };
  hidden_port_ids: string[];
  /**
   * Advisory implementation choice for an explicit original-game identity.
   * This never selects a release, installation, source edition or action grant.
   */
  preferred_port_by_game?: {
    [k: string]: string;
  };
  revision: number;
  saved_game_ids: string[];
  setup_confirmations: SetupConfirmation[];
  update_notices: {
    [k: string]: UpdateNoticeChoice;
  };
  [k: string]: unknown;
}
export interface CollectionPreference {
  name: string;
  port_ids: string[];
  [k: string]: unknown;
}
export interface SetupConfirmation {
  context: InstallationContext;
  port_id: string;
}
export interface UpdateNoticeChoice {
  paused: boolean;
  skipped_release: UpdateNoticeRelease | null;
  [k: string]: unknown;
}
export interface UpdateNoticeRelease {
  /**
   * Same-tag rebuilds with different bytes must remain visible.
   */
  artifact_sha256: string;
  version: string;
}
export interface OutputDesktopLibrarySelectionReview {
  contents: LibrarySelectionContents;
  effect: LibrarySelectionEffect;
  path: string;
  resets_preferences: boolean;
  review_sha256: string;
  source: LibrarySelectionSource;
  [k: string]: unknown;
}
export interface OutputDesktopLocalePreference {
  locale: string | null;
  [k: string]: unknown;
}
export interface PortIntent {
  /**
   * The ready plan the player was last told about; a notification repeats
   * only when the ready plan changes.
   */
  acknowledged_plan_sha256?: string | null;
  /**
   * The release channel chosen with this choice. A different channel later
   * waits for the player to choose again.
   */
  channel?: ReleaseChannel | null;
  /**
   * Set when the player uninstalled the game. Standing setup and
   * notifications stay quiet until the player chooses a mode again.
   */
  explicitly_uninstalled_at?: number | null;
  failed_attempts?: number;
  /**
   * The plan whose standing setup last failed, and how many times it has
   * failed for a lasting reason. It is retried on later passes up to a
   * small limit, then waits until the plan changes, so a permanent failure
   * does not recur. Temporary failures never count here; see
   * `temporary_retry`.
   */
  failed_plan_sha256?: string | null;
  failure?: string | null;
  /**
   * Set when `failed_attempts` was counted by a Portcove that separates
   * temporary from lasting failures. A record that reached the limit
   * before that (it may have counted network outages) gets one more
   * attempt after upgrade; its next failure is classified normally.
   */
  failure_classified?: boolean;
  format_version: number;
  mode: PortIntentMode;
  port_id: string;
  /**
   * The registered copies of this game's files when the choice was made.
   * A different or removed copy later waits for the player; it is never
   * silently retargeted. Empty when no files were registered yet: the first
   * files that arrive are used.
   */
  sources?: PortIntentSource[];
  /**
   * Set when the last failure of `failed_plan_sha256` came from a passing
   * condition (network, provider limit or outage, full disk, interruption).
   * The same plan runs again after its back-off, without an upstream change.
   */
  temporary_retry?: TemporaryRetry | null;
  updated_at: number;
}
/**
 * One registered copy a remembered choice is bound to.
 */
export interface PortIntentSource {
  profile_id: string;
  sha256: string;
}
/**
 * A temporary failure's retry schedule. Clears when the work succeeds, its
 * plan changes or the player chooses again.
 */
export interface TemporaryRetry {
  /**
   * Unix seconds this failure was recorded. Unattended passes take games
   * with a pending retry after the others, oldest attempt first. Zero for
   * records written before it was kept.
   */
  attempted_at?: number;
  /**
   * Consecutive temporary failures of the same plan with the same cause;
   * sets the back-off. A different cause starts the count again.
   */
  attempts: number;
  cause: TemporaryCause;
  /**
   * For an unclean stop: the kept download bytes when it was recorded.
   */
  kept_downloads?: {
    [k: string]: number;
  };
  /**
   * Unix seconds before which the work is not tried again.
   */
  retry_after: number;
}
export interface OutputDesktopPortIntentAssessments {
  assessments: PortIntentAssessment[];
  /**
   * Intents left for a later pass because one pass is bounded.
   */
  not_assessed: number;
  /**
   * Whether the player wants ready notices. While off, a game set to be
   * told is never reported as newly ready; nothing about its choice or its
   * readiness changes, and set-up-when-ready games are unaffected.
   */
  ready_notices_enabled: boolean;
  [k: string]: unknown;
}
export interface PortIntentAssessment {
  mode: PortIntentMode;
  /**
   * Ready with a plan, or installed with an update, the player has not
   * been told about yet.
   */
  newly_ready: boolean;
  /**
   * While a temporary failure waits: the Unix-second instant of the next
   * automatic attempt. Each surface shows it in its own form.
   */
  next_attempt_at?: number | null;
  port_id: string;
  readiness: PortReadiness;
  /**
   * Why this intent will not act or notify right now, if it won't.
   */
  suppressed?: string | null;
  [k: string]: unknown;
}
/**
 * An installed game's maintenance state, read from its saved channel and
 * update policy and its last update check. Assessing it downloads, stages or
 * activates nothing; the existing update check and policy own that.
 */
export interface PortMaintenance {
  active_version: string;
  /**
   * Identity of that release, used to announce it once.
   */
  available_sha256?: string | null;
  /**
   * A newer release the last check found on this channel, if any.
   */
  available_version?: string | null;
  /**
   * The game is running or its launch must recover, an update is
   * downloading or verifying, or an install, update or data change for it
   * is unfinished or must recover; maintenance waits for it.
   */
  busy?: boolean;
  channel: ReleaseChannel;
  /**
   * When updates were last checked for this install on this channel;
   * `None` means not yet.
   */
  checked_at?: number | null;
  /**
   * The earlier version Portcove keeps for this game, if any. Whether a
   * rollback to it is allowed right now is decided by the game's actions.
   */
  previous_version?: string | null;
  staged_version?: string | null;
  update_policy: UpdatePolicy;
  [k: string]: unknown;
}
/**
 * One bounded step of staging a recipe's missing packages.
 */
export interface OutputDesktopRecipeAcquisitionStep {
  /**
   * Packages this step staged, in order.
   */
  acquired: string[];
  /**
   * Set when the step stopped at a package it could not stage; earlier
   * steps stay staged and are resumed by the next review of this recipe.
   */
  failure?: RecipeAcquisitionFailure | null;
  review: RecipeImportReview;
  [k: string]: unknown;
}
/**
 * The package an acquisition batch stopped at, and why.
 */
export interface RecipeAcquisitionFailure {
  message: string;
  native_id: string;
  [k: string]: unknown;
}
/**
 * A recipe review's display data and its exact Core-owned import plan.
 * JavaScript numbers cannot preserve every JSON number representation, so
 * only the unchanged serialized plan is sent back for Core to verify and use.
 */
export interface RecipeImportReview {
  plan: RecipeImportPlan;
  serialized_plan: string;
  /**
   * Exact native text in the same order as `plan.recipe.settings`.
   */
  setting_values: string[];
  [k: string]: unknown;
}
export interface OutputDesktopReconcileOutcome {
  error: FailureReport | null;
  ok: boolean;
  port_id: string;
  result: ReconcileResult | null;
  [k: string]: unknown;
}
export interface RootSetupConsent {
  enabled_at: number;
  enrollment: RootSetupEnrollment;
  /**
   * Files remembered as already in the folder (future-only); they are never
   * set up by this choice.
   */
  existing_files: number;
  failures?: RootSetupFailure[];
  format_version: number;
  /**
   * Explicit implementation choices. Files several games can use wait
   * until one is chosen; Portcove never sets up every fork.
   */
  implementations?: RootSetupImplementation[];
  /**
   * Copy each matched game's required files into Portcove's game-file
   * folder instead of using them in place, so games that read their
   * originals at launch don't need this folder connected. The originals
   * are never moved. Off by default.
   */
  keep_local_copy?: boolean;
  root_id: string;
  updated_at: number;
  [k: string]: unknown;
}
export interface RootSetupFailure {
  /**
   * Lasting failures of this plan; temporary ones never count here.
   */
  attempts: number;
  /**
   * Set when `attempts` was counted by a Portcove that separates temporary
   * from lasting failures; an older record at the limit gets one more try.
   */
  failure_classified?: boolean;
  /**
   * The install plan, or `source:` and the file, that failed.
   */
  plan_sha256: string;
  port_id: string;
  reason: string;
  /**
   * Set when the last failure came from a passing condition; the same plan
   * runs again after its back-off, without an upstream change.
   */
  temporary_retry?: TemporaryRetry | null;
  [k: string]: unknown;
}
/**
 * The game the player chose for files that several implementations can use.
 */
export interface RootSetupImplementation {
  port_id: string;
  profile_id: string;
  [k: string]: unknown;
}
/**
 * What one standing pass did for the games and mods it considered.
 */
export interface OutputDesktopStandingSetup {
  /**
   * Another process is already running a pass; this one did nothing.
   */
  already_running: boolean;
  assessments: PortIntentAssessment[];
  /**
   * One single-game batch per game that started, in order.
   */
  batches: InstallBatchRecord[];
  /**
   * Games that could not start; the others were not affected.
   */
  failures: StandingSetupFailure[];
  /**
   * The game setup queue could not be read. Mod updates still ran.
   */
  game_setup_unavailable?: string | null;
  /**
   * Provider updates for mod setups whose policy allows unattended updates.
   */
  mod_updates?: ProviderAutoUpdate[];
  not_assessed: number;
  /**
   * Matched files in folders with automatic setup that wait for a person
   * or a requirement.
   */
  root_waiting?: RootSetupWaiting[];
  [k: string]: unknown;
}
export interface StandingSetupFailure {
  port_id: string;
  reason: string;
  [k: string]: unknown;
}
/**
 * An eligible-looking file in a consented folder that is waiting for a person
 * or a requirement.
 */
export interface RootSetupWaiting {
  /**
   * While a temporary failure waits: the Unix-second instant of the next
   * automatic attempt.
   */
  next_attempt_at?: number | null;
  port_id?: string | null;
  profile_id: string;
  reason: string;
  root_id: string;
  [k: string]: unknown;
}
export interface OutputDesktopSteamArtworkApplyResult {
  backup_paths: string[];
  plan_sha256: string;
  roles: SteamArtworkRoleChange[];
  wrote: boolean;
  [k: string]: unknown;
}
export interface SteamArtworkRoleChange {
  action: SteamArtworkRoleAction;
  destination_path: string | null;
  existing_paths: string[];
  existing_sha256: string | null;
  /**
   * The destination-local ownership record for this role is dropped.
   */
  forget_ownership: boolean;
  proposed_sha256: string | null;
  role: DestinationArtworkRole;
  unavailable_reason: DestinationArtworkUnavailableReason | null;
  [k: string]: unknown;
}
export interface OutputDesktopSteamArtworkReview {
  app_id: number | null;
  display_name: string;
  grid_path: string;
  operation: SteamArtworkOperation;
  plan_sha256: string;
  port_id: string;
  recovered: SteamArtworkRecovery | null;
  /**
   * An interrupted shortcut (or, for shortcut reviews, artwork) change in this
   * profile was settled before review.
   */
  recovered_shortcut_change: boolean;
  roles: SteamArtworkRoleChange[];
  schema_version: number;
  steam_client_state: SteamClientState;
  steam_root: string;
  steam_user_id: string;
  /**
   * Roles whose Portcove-added Steam image came from a SteamGridDB image
   * Portcove has since removed from its library. Display only: it is not
   * part of the reviewed plan, and removal still needs its own review.
   * Empty when unknown.
   */
  withdrawn_sources: SteamArtworkWithdrawnSource[];
  writes_required: boolean;
  [k: string]: unknown;
}
/**
 * Roles an earlier interrupted artwork change settled before this review.
 */
export interface SteamArtworkRecovery {
  abandoned: DestinationArtworkRole[];
  completed: DestinationArtworkRole[];
  [k: string]: unknown;
}
export interface SteamArtworkWithdrawnSource {
  role: DestinationArtworkRole;
  /**
   * When Portcove removed its own copy of the source image.
   */
  source_evicted_at: number;
  [k: string]: unknown;
}
export interface OutputDesktopSteamBatchReview {
  artwork: SteamEntryArtworkPreview[];
  artwork_review_sha256: string | null;
  changes: SteamEntryChange[];
  cli_path: string;
  cli_product_version: string;
  cli_sha256: string;
  library_root: string;
  proposed_sha256: string;
  /**
   * An interrupted shortcut (or, for shortcut reviews, artwork) change in this
   * profile was settled before review.
   */
  recovered_shortcut_change: boolean;
  review_sha256: string;
  schema_version: number;
  selected_games: SteamGameEntryTarget[];
  shortcuts_path: string;
  snapshot_sha256: string | null;
  steam_client_state: SteamClientState;
  steam_root: string;
  steam_user_id: string;
  writer_plan_sha256: string;
  writes_required: boolean;
  [k: string]: unknown;
}
/**
 * Artwork reviewed together with a shortcut Add for one game.
 */
export interface SteamEntryArtworkPreview {
  port_id: string;
  roles: SteamArtworkRoleChange[];
  /**
   * Why this game's artwork cannot be reviewed now; the shortcut is unaffected.
   */
  unavailable: string | null;
  [k: string]: unknown;
}
export interface SteamEntryChange {
  display_name: string | null;
  kind: SteamEntryChangeKind;
  port_id: string;
  [k: string]: unknown;
}
export interface SteamGameEntryTarget {
  display_name: string;
  port_id: string;
  [k: string]: unknown;
}
export interface OutputDesktopSteamEntryApplyResult {
  /**
   * Per-game outcome of artwork included with a shortcut Add. A failed or
   * unavailable role never undoes a successfully written shortcut.
   */
  artwork: SteamEntryArtworkOutcome[];
  backup_path: string | null;
  changes: SteamEntryChange[];
  plan_sha256: string;
  shortcuts_path: string;
  wrote: boolean;
  [k: string]: unknown;
}
export interface SteamEntryArtworkOutcome {
  backup_paths: string[];
  /**
   * Why no artwork was written for this game; retry with Review artwork update.
   */
  error: string | null;
  port_id: string;
  roles: SteamArtworkRoleChange[];
  wrote: boolean;
  [k: string]: unknown;
}
export interface OutputDesktopSteamEntryReview {
  artwork: SteamEntryArtworkPreview[];
  artwork_review_sha256: string | null;
  changes: SteamEntryChange[];
  cli_path: string | null;
  cli_product_version: string | null;
  cli_sha256: string | null;
  display_name: string;
  library_root: string;
  operation: SteamEntryOperation;
  plan_sha256: string;
  port_id: string;
  proposed_sha256: string;
  /**
   * An interrupted shortcut (or, for shortcut reviews, artwork) change in this
   * profile was settled before review.
   */
  recovered_shortcut_change: boolean;
  schema_version: number;
  shortcuts_path: string;
  snapshot_sha256: string | null;
  steam_client_state: SteamClientState;
  steam_root: string;
  steam_user_id: string;
  writes_required: boolean;
  [k: string]: unknown;
}
/**
 * An issue GitHub created from a submitted report.
 */
export interface OutputDesktopSubmittedReport {
  number: number;
  url: string;
  [k: string]: unknown;
}
export interface OutputDesktopSupportBundleExport {
  manifest: SupportBundleManifest;
  path: string;
  [k: string]: unknown;
}
export interface SupportBundleManifest {
  created_at_ms: number;
  library_available: boolean;
  limits: SupportBundleLimits;
  product_version: string;
  schema_version: number;
  scope: SupportBundleScope;
  sections: SupportBundleSection[];
  /**
   * No source revision is invented when the build does not provide one.
   */
  source_revision: string | null;
  target_arch: string;
  target_os: string;
  [k: string]: unknown;
}
export interface SupportBundleLimits {
  activity_count: number;
  capture_count: number;
  /**
   * Cooperative checkpoints; this does not time out a blocked OS call.
   */
  collection_seconds: number;
  log_bytes: number;
  /**
   * Aggregate raw runtime-log input across session and legacy candidates.
   */
  log_input_bytes: number;
  record_bytes: number;
  section_bytes: number;
  total_bytes: number;
  [k: string]: unknown;
}
export interface SupportBundleSection {
  bytes_read: number | null;
  bytes_written: number;
  entry: string | null;
  kind: SupportBundleSectionKind;
  provenance: SupportBundleProvenance;
  /**
   * Closed reasons only. OS/SQL errors, paths and payloads never enter here.
   */
  reasons: SupportBundleReason[];
  records: number | null;
  status: SupportBundleSectionStatus;
  [k: string]: unknown;
}
export interface OutputDesktopWorkspaceSnapshot {
  activities: ActivityFeed;
  browsing?: CatalogBrowsingSnapshot | null;
  /**
   * Omitted only when `catalog_unchanged` is true.
   */
  catalog?: CatalogDocument | null;
  /**
   * SHA-256 of the catalog and listing documents as serialized here. A
   * caller that already holds these exact documents passes the digest back
   * and receives `catalog_unchanged` without either document.
   */
  catalog_digest?: string | null;
  /**
   * True when `catalog` and `listing_catalog` were omitted because the
   * caller's known digest matched; the caller keeps its own copies.
   */
  catalog_unchanged?: boolean;
  listing_catalog?: CatalogListingDocument | null;
  listing_statuses?: PortListingStatus[];
  pending_setups?: PendingSetupRecord[];
  sources: SourceRecord[];
  statuses: PortStatus[];
  [k: string]: unknown;
}
export interface CatalogBrowsingSnapshot {
  contexts: CatalogBrowsingContext[];
  host_platform: Platform;
  library: LibraryIdentity;
  /**
   * False when bounded retained metadata could not be observed. Membership
   * still comes from complete Core status, not from metadata-read success.
   */
  retained_metadata_complete: boolean;
  schema_version: number;
  /**
   * Binds the complete catalog, status and source inputs; never a private path.
   */
  workspace_binding_sha256: string;
  [k: string]: unknown;
}
export interface CatalogBrowsingContext {
  artifact_sha256: string | null;
  channel: ReleaseChannel | null;
  context_id: string;
  definition_sha256: string | null;
  installation_id: string | null;
  installation_method: InstallationMethod | null;
  instance_sha256: string | null;
  member_context: boolean;
  /**
   * Legacy managed metadata can lack this fact. Do not substitute the host.
   */
  platform: Platform | null;
  port_id: string;
  /**
   * Whole-port membership is distinct from membership of this exact context.
   */
  port_member: boolean;
  release_version: string | null;
  route: GameFileRouteKind;
  [k: string]: unknown;
}
