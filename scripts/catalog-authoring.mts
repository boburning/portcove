import {
  isBoundLauncherModPortal,
  observedLauncherModPortalPrefix,
} from "./first-party-mod-portal.mts";
import { checkImplementationMetadata } from "./implementation-metadata.mts";
import type { ImplementationMetadata } from "./implementation-metadata.mts";
import {
  checkOriginalGameReview,
  checkOriginalGameConsistency,
  type OriginalGameReview,
} from "./catalog-game-review.mts";
import {
  checkPackagePlayerObservation,
  projectPackagePlayerFacts,
} from "./package-player-observation.mts";
import type { PackagePlayerObservationV1 } from "./package-player-observation.mts";
import { checkSettingsPolicy, projectSettingsQualification } from "./settings-qualification.mts";
import { projectReviewedFlatPackageLayout } from "./catalog-reviewed-flat-package-layout.mts";
import type {
  SettingsQualificationPolicy,
  SettingsQualificationObservation,
} from "./settings-qualification.mts";
import { projectPsxManagedWindows } from "./catalog-psx-managed-windows.mts";
import { projectN64RecompPersistence } from "./catalog-n64-recomp-persistence.mts";
import { checkRouteFacts, projectRouteFacts } from "./catalog-route-facts.mts";
import {
  enrollmentTableName,
  factsTableName,
  generateRegistrations,
} from "./catalog-generated-registration.mts";
import type { RouteFactsV1 } from "./catalog-route-facts.mts";
import { platforms } from "../apps/desktop/src/catalog-values.generated.ts";
import type { ModPortalSite } from "../apps/desktop/src/transport-types.generated.d.ts";
import { createHash } from "node:crypto";
import { existsSync, lstatSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { isRecord } from "./runtime-values.mts";
import {
  checkModEcosystemDeclaration,
  checkModEcosystemRegistry,
  committedModEcosystemRegistry,
  modEcosystemRegistryName,
  projectModEcosystemWebsites,
  type ModEcosystemDeclaration,
  type ModEcosystemRegistry,
} from "./mod-ecosystems.mts";
import {
  matchesIgdbRegionalCover,
  validArtworkCollection,
  validIgdbRegionalCover,
  type IgdbRegionalCover,
} from "./catalog-cover-mapping.mts";
import { checkCatalogAdvisories } from "./catalog-advisories.mts";
import {
  checkAcquisitionRestrictions,
  listingDownloadBlockReason,
  projectListingRestrictions,
  projectManagedRestrictions,
  replaceKey,
  restrictionsFromManagedHold,
} from "./catalog-acquisition-restrictions.mts";
import type {
  AcquisitionRestriction,
  LegacyManagedHold,
} from "./catalog-acquisition-restrictions.mts";
import { assessUpstreamLineage, checkLineageIdentities } from "./upstream-lineage.mts";
import type { UpstreamLineage } from "./upstream-lineage.mts";
import { usesScummvmEngine } from "./catalog-route-holds.mts";
import {
  directoryOnlyMedia,
  landscapeCoverListingFormat,
  landscapeCoverMedia,
  sharedOriginalMedia,
  typedIgdbScene,
} from "./shared-original-media.mts";
import {
  checkReviewedOriginalMedia,
  indexAuthoredOriginalMedia,
} from "./reviewed-original-media.mts";
import type { ReviewedOriginalMediaDecision } from "./reviewed-original-media.mts";
export { typedIgdbScene } from "./shared-original-media.mts";

// These are checked authoring projections, not a second catalog schema. Unknown
// metadata is retained verbatim; the captured Core inspector owns admission.
export interface NamedRecord extends Record<string, unknown> {
  id: string;
}
export interface CatalogPort extends NamedRecord {
  presentation?: ({ artwork?: unknown } & Record<string, unknown>) | null;
}

export interface AuthoredListing extends NamedRecord {
  compatibility?: unknown;
  upstream_observation?: unknown;
  availability_override_reason?: string;
  name: string;
  summary: string;
  project_url: string;
  platforms?: string[];
  availability?: "unknown" | "packages" | "source-only" | "unavailable";
  /** Typed listing restrictions; the generator derives the legacy download string. */
  restrictions?: AcquisitionRestriction[];
  download_asset_hints?: Record<string, string[]>;
  recommended_download_channel?: "stable" | "beta";
  implementation?: ImplementationMetadata;
  original_game_title?: string;
  original_game?: {
    format_version: 1;
    id: string;
    evidence_urls: string[];
    source_editions: {
      id: string;
      title: string;
      system?: string;
      evidence_urls: string[];
      verified_sources?: {
        game_id: string;
        variant_id: string;
        representation_id: string;
      }[];
    }[];
  };
  variant_label?: string;
  issue_number?: number;
  /** First-listed UTC date, YYYY-MM-DD. Descriptive only; requires listing format 9. */
  listed_at?: string;
  /** Reviewed upstream support pages. Descriptive only; requires listing format 10. */
  funding_urls?: string[];
  mod_portals?: {
    id: string;
    site: ModPortalSite;
    name: string;
    url: string;
    instructions: string;
  }[];
  release_url?: string;
  setup_url?: string;
  manual_setup?: unknown;
  artwork?: unknown;
  collection_covers?: unknown;
  media?: unknown;
}
export interface AuthoredPort extends Record<string, unknown> {
  format_version: 1;
  listing: AuthoredListing;
  route_facts_v1?: RouteFactsV1;
  igdb_regional_cover?: IgdbRegionalCover;
  /** Reviewed IGDB preparation decisions at the exact shared original edition scope. */
  igdb_original_media_v1?: ReviewedOriginalMediaDecision[];
  /** Keep this variant out of the exact same-edition shared cover policy. */
  igdb_no_shared_cover?: true;
  /** Suppress generated community browser links for this implementation. */
  no_observed_mod_portals?: true;
  /** Reviewed membership in shared mod ecosystems; see mod-ecosystems.mts. */
  mod_ecosystem_v1?: ModEcosystemDeclaration;
  /** Ordered platforms with an independently reviewed flat, single-program archive. */
  reviewed_flat_package_layout_v1?: string[];
  /** Desktop review copy, outside signed and retained definition schemas. */
  managed_setup_platform_warnings?: Record<string, string[]>;
  /** Reviewed common staged archive layout; expanded before Core validation. */
  gba_staged_archive_v1?: { game_code: string; versioned_mods: boolean };
  psx_managed_windows_v1?:
    | true
    | "bundled-openbios"
    | "split-mods"
    | "split-mods-no-crash-log"
    | "split-mods-openbios"
    | "split-mods-overlay-directory"
    | "technically-computers"
    | "technically-computers-input-files";
  /** Shared root-level persistence for reviewed N64Recomp packages. */
  n64_recomp_persistence_v1?: true | "config-directory" | "technical-settings";
  /** Registration-only user-selected runtime on the declared platforms. */
  external_registration_v1?: true;
  package_observation_v1?: PackagePlayerObservationV1;
  settings_qualification_v1?: SettingsQualificationPolicy;
  settings_observation_v1?: SettingsQualificationObservation;
  /** Strict operational fields; common descriptive fields have one authority above. */
  integration?: Record<string, unknown>;
  /** Retained only to preserve the established operational ordering at migration. */
  order?: number;
  /** Reviewed provenance; never projected into runtime definitions or listings. */
  upstream_lineage?: UpstreamLineage;
  release_maintenance?: { reason: string; reconsider_when: string };
  /** Explicit repository grouping disposition; never a runtime identity fallback. */
  original_game_review?: OriginalGameReview;
  /** Reviewed same-package borrowing for these descriptive platforms only. */
  listing_inherit_asset_hints?: string[];
}

export const catalogSourceNames = {
  shared: "catalog-shared.json",
  ports: "ports",
  embedded: "catalog.json",
  listings: "listings.json",
  listingPackageFacts: factsTableName,
  generatedRegistration: enrollmentTableName,
} as const;
const listingPresentationFields = [
  "implementation",
  "original_game_title",
  "original_game",
  "variant_label",
  "manual_setup",
  "artwork",
  "collection_covers",
  "media",
] as const;

const sharedPortFields = ["id", "name", "summary", "project_url"] as const;
const listingFields = new Set([
  "compatibility",
  ...sharedPortFields,
  ...listingPresentationFields,
  "platforms",
  "availability",
  "upstream_observation",
  "availability_override_reason",
  "restrictions",
  "download_asset_hints",
  "recommended_download_channel",
  "issue_number",
  "listed_at",
  "funding_urls",
  "mod_portals",
  "release_url",
  "setup_url",
]);
const stableId = /^[a-z0-9]+(?:-[a-z0-9]+)*$/u;
/** Matches Core's listing bound. */
export const maximumFundingUrls = 12;

/** A real calendar date in exactly YYYY-MM-DD form, with no time or offset. */
export function isCalendarDate(value: unknown): value is string {
  if (typeof value !== "string" || !/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/u.test(value)) return false;
  const [year, month, day] = value.split("-").map(Number) as [number, number, number];
  // Date.UTC maps years 0-99 to 19xx, so set the year explicitly.
  const date = new Date(Date.UTC(2000, month - 1, day));
  date.setUTCFullYear(year);
  return (
    date.getUTCFullYear() === year && date.getUTCMonth() === month - 1 && date.getUTCDate() === day
  );
}

function boundedText(value: unknown, maximum: number): value is string {
  if (
    typeof value !== "string" ||
    !value ||
    value.trim() !== value ||
    Buffer.byteLength(value) > maximum
  )
    return false;
  for (const character of value) {
    const code = character.charCodeAt(0);
    if (code < 32 || (code >= 127 && code <= 159)) return false;
  }
  return true;
}

export function admittedGithubRepositoryId(id: string): number | undefined {
  if (!/^github-[1-9][0-9]*$/u.test(id)) return undefined;
  const repositoryId = Number(id.slice(7));
  return Number.isSafeInteger(repositoryId) ? repositoryId : undefined;
}

function publicUrl(value: unknown, field: string) {
  if (!boundedText(value, 4096))
    throw new Error(`Listing ${field} requires a bounded public HTTPS URL.`);
  let url: URL;
  try {
    url = new URL(value);
  } catch {
    throw new Error(`Listing ${field} is not a URL.`);
  }
  if (url.protocol !== "https:" || url.username || url.password)
    throw new Error(`Listing ${field} requires a credential-free HTTPS URL.`);
  return value;
}

export const observedModPortalPrefix = "obs-ts-";
/** Mod sources the upstream README designates; see readme-mod-sources.mts. */
export const readmeModPortalPrefix = "obs-rd-";
/** GameBanana sections that exactly identify a port; see gamebanana-port-sections.mts. */
export const gameBananaPortalPrefix = "obs-gb-";

function projectReviewedProviderWebsites(record: AuthoredPort): AuthoredListing {
  const { integration, listing } = record;
  const bindings: unknown = integration?.mod_provider_bindings;
  if (
    !Array.isArray(bindings) ||
    integration?.legacy_mod_provider_held === true ||
    record.no_observed_mod_portals ||
    usesScummvmEngine(record)
  )
    return listing;

  const authored = listing.mod_portals ?? [];
  const portals = [...authored];
  const reviewed = (bindings as unknown[]).filter(isRecord);
  for (const provider of ["gamebanana", "thunderstore"] as const) {
    const matches = reviewed.filter((binding) => binding.provider === provider);
    const binding = matches[0];
    if (matches.length !== 1 || !binding || Object.keys(binding).length !== 2) continue;
    const id = `reviewed-${provider}`;
    const host = provider === "gamebanana" ? "gamebanana.com" : "thunderstore.io";
    if (
      portals.length >= 8 ||
      authored.some(
        (portal) =>
          portal.id === id || new URL(portal.url).hostname.replace(/^www\./u, "") === host,
      )
    )
      continue;
    let url: string;
    if (provider === "gamebanana") {
      const game = binding.game_id;
      if (typeof game !== "number" || !Number.isSafeInteger(game) || game < 1) continue;
      url = `https://${host}/games/${game}`;
    } else {
      const community = binding.community;
      if (!boundedText(community, 80) || !/^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?$/u.test(community))
        continue;
      url = `https://${host}/c/${community}/`;
    }
    portals.push({
      id,
      site: "community_site",
      name: provider === "gamebanana" ? "GameBanana" : "Thunderstore",
      url,
      instructions: "Open the community to browse its mods.",
    });
  }
  if (portals.length === authored.length) return listing;
  checkListingModPortals(portals, listing.id);
  return { ...listing, mod_portals: portals };
}

/** Derived links pass the same checks as authored ones. */
function withCheckedPortals(listing: AuthoredListing): AuthoredListing {
  if (listing.mod_portals !== undefined) checkListingModPortals(listing.mod_portals, listing.id);
  return listing;
}

function checkListingModPortals(value: unknown, listingId: string) {
  const repositoryId = admittedGithubRepositoryId(listingId);
  const hosts = new Map<string, string | null>([
    ["community_site", null],
    ["mod_db", "www.moddb.com"],
    ["mod_io", "mod.io"],
    ["nexus_mods", "www.nexusmods.com"],
  ]);
  const ids = new Set<string>();
  if (!Array.isArray(value) || value.length === 0 || value.length > 8)
    throw new Error("Listing mod_portals requires one to eight reviewed community links.");
  for (const portal of value as unknown[]) {
    if (
      !isRecord(portal) ||
      Object.keys(portal).length !== 5 ||
      !boundedText(portal.id, 64) ||
      !/^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?$/u.test(portal.id) ||
      portal.id.startsWith(observedModPortalPrefix) ||
      portal.id.startsWith(readmeModPortalPrefix) ||
      portal.id.startsWith(gameBananaPortalPrefix) ||
      (portal.id.startsWith(observedLauncherModPortalPrefix) &&
        (repositoryId === undefined || !isBoundLauncherModPortal(portal, repositoryId))) ||
      ids.has(portal.id) ||
      typeof portal.site !== "string" ||
      !hosts.has(portal.site) ||
      !boundedText(portal.name, 80) ||
      !boundedText(portal.instructions, 400) ||
      /[<>]/u.test(portal.name + portal.instructions) ||
      !boundedText(portal.url, 256)
    )
      throw new Error("Invalid listing mod portal declaration.");
    publicUrl(portal.url, "mod_portals");
    const url = new URL(portal.url);
    const host = hosts.get(portal.site);
    if (
      url.href !== portal.url ||
      url.port ||
      url.search ||
      url.hash ||
      portal.url.includes("?") ||
      portal.url.includes("#") ||
      /[\\%]/u.test(portal.url) ||
      !url.hostname.includes(".") ||
      /(?:\.localhost|\.local|\.internal)$/u.test(url.hostname) ||
      /^\d+(?:\.\d+){3}$/u.test(url.hostname) ||
      !url.hostname
        .split(".")
        .every((label) => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/u.test(label)) ||
      (host && url.hostname !== host)
    )
      throw new Error("Invalid listing mod portal URL.");
    ids.add(portal.id);
  }
}

function checkPlayerCopy(id: string, field: string, text: unknown) {
  if (typeof text === "string" && /\bexecution\s+intent\b/iu.test(text))
    throw new Error(
      `${id} ${field}: explain the program and launch options instead of "execution intent".`,
    );
}

function checkSetupGuide(id: string, field: string, value: unknown, allowEmptySteps = false) {
  if (value == null) return;
  if (
    !isRecord(value) ||
    !Array.isArray(value.steps) ||
    !Array.isArray(value.warnings) ||
    (value.references !== undefined && !Array.isArray(value.references))
  )
    throw new Error(
      `${id} ${field} requires steps and warnings arrays and an optional references array.`,
    );
  const guideField = Object.keys(value).find(
    (key) => !["steps", "warnings", "references", "help_url"].includes(key),
  );
  if (guideField !== undefined)
    throw new Error(`${id} ${field} has an unknown field: ${JSON.stringify(guideField)}.`);
  for (const [group, members] of [
    ["steps", value.steps],
    ["references", value.references ?? []],
  ] as const) {
    for (const [index, member] of members.entries()) {
      const location = `${id} ${field}.${group}[${index}]`;
      if (!isRecord(member)) throw new Error(`${location} requires a title and instruction.`);
      const memberField = Object.keys(member).find(
        (key) => key !== "title" && key !== "instruction",
      );
      if (memberField !== undefined)
        throw new Error(`${location} has an unknown field: ${JSON.stringify(memberField)}.`);
      if (typeof member.title !== "string" || typeof member.instruction !== "string")
        throw new Error(`${location} requires a title and instruction.`);
    }
  }
  if (value.warnings.some((warning) => typeof warning !== "string"))
    throw new Error(`${id} ${field}.warnings contains a non-text entry.`);
  if (value.help_url != null) publicUrl(value.help_url, `${id} ${field}.help_url`);
  if (
    (!allowEmptySteps && value.steps.length === 0) ||
    value.steps.length + (value.references?.length ?? 0) > 8
  )
    throw new Error(
      `${id} ${field} requires at least one step and at most eight steps and references combined.`,
    );
  if (value.warnings.length > 8) throw new Error(`${id} ${field} permits at most eight warnings.`);
  return { steps: value.steps, warnings: value.warnings };
}

const desktopManagedPlatforms = new Set<string>(platforms);

function checkManagedSetupPlatformWarnings(
  id: string,
  managedPlatforms: readonly unknown[],
  value: unknown,
) {
  if (value === undefined) return;
  const field = "managed_setup_platform_warnings";
  if (!isRecord(value) || Object.keys(value).length === 0)
    throw new Error(`${id} ${field} requires at least one managed platform.`);
  for (const [platform, warnings] of Object.entries(value)) {
    if (
      !managedPlatforms.includes(platform) ||
      !desktopManagedPlatforms.has(platform) ||
      !Array.isArray(warnings) ||
      warnings.length < 1 ||
      warnings.length > 8 ||
      warnings.some(
        (warning) =>
          typeof warning !== "string" ||
          warning.length === 0 ||
          warning !== warning.trim() ||
          /\p{Cc}/u.test(warning),
      )
    )
      throw new Error(`${id} ${field} has invalid warnings for ${platform}.`);
    for (const warning of warnings) checkPlayerCopy(id, `${field}.${platform}`, warning);
  }
}

function checkPlayerGuideCopy(
  id: string,
  field: string,
  value: unknown,
  expandsRouteFacts: boolean,
) {
  const guide = checkSetupGuide(id, field, value, expandsRouteFacts);
  if (!guide) return;
  // References carry optional exact terms and evidence. Primary actions and
  // warnings are shown directly to players in Desktop and Playnite.
  for (const [index, step] of guide.steps.entries()) {
    if (!isRecord(step)) continue;
    checkPlayerCopy(id, `${field}.steps[${index}].title`, step.title);
    checkPlayerCopy(id, `${field}.steps[${index}].instruction`, step.instruction);
  }
  for (const [index, warning] of guide.warnings.entries())
    checkPlayerCopy(id, `${field}.warnings[${index}]`, warning);
}

class GbaLayoutMismatch extends Error {}

/** Prefer the family recipe only when its expansion preserves the exact integration. */
export function compactGbaArchive(record: AuthoredPort): AuthoredPort {
  const { integration } = record;
  if (
    record.gba_staged_archive_v1 !== undefined ||
    integration?.adapter !== "staged-source-portable"
  )
    return record;
  const paths = integration.runtime_mutable_paths;
  if (!Array.isArray(paths)) return record;
  const codes = paths.flatMap((path) => {
    const match =
      typeof path === "string" ? /^recomp_coverage_([A-Z0-9]{4})\.json$/u.exec(path) : null;
    return match?.[1] ? [match[1]] : [];
  });
  if (codes.length !== 1 || !codes[0]) return record;

  const facts = { ...integration };
  for (const field of ["persistent_paths", "runtime_mutable_paths", "mod_package_policy"])
    delete facts[field];
  const candidate = {
    ...record,
    integration: facts,
    gba_staged_archive_v1: {
      game_code: codes[0],
      versioned_mods: integration.mod_package_policy === "versioned-packages-v1",
    },
  };
  try {
    if (JSON.stringify(projectGbaArchive(candidate).integration) === JSON.stringify(integration))
      return candidate;
  } catch (error) {
    if (!(error instanceof GbaLayoutMismatch)) throw error;
  }
  return record;
}

export function projectGbaArchive(record: AuthoredPort): AuthoredPort {
  const facts = record.gba_staged_archive_v1;
  if (facts === undefined) return record;
  const integration = record.integration;
  if (
    !isRecord(facts) ||
    Object.keys(facts).some((key) => key !== "game_code" && key !== "versioned_mods") ||
    typeof facts.game_code !== "string" ||
    !/^[A-Z0-9]{4}$/u.test(facts.game_code) ||
    typeof facts.versioned_mods !== "boolean" ||
    !integration ||
    integration.adapter !== "staged-source-portable" ||
    !Array.isArray(integration.platforms) ||
    integration.platforms.length !== 1 ||
    integration.platforms[0] !== "windows-x86-64" ||
    !isRecord(integration.release) ||
    integration.release.provider !== "github" ||
    integration.source_profile != null ||
    record.settings_qualification_v1 !== undefined ||
    record.settings_observation_v1 !== undefined
  )
    throw new GbaLayoutMismatch(
      "GBA archive facts require a reviewed Windows staged GitHub archive with an upstream picker.",
    );
  for (const field of ["persistent_paths", "runtime_mutable_paths", "mod_package_policy"])
    if (Object.hasOwn(integration, field))
      throw new GbaLayoutMismatch(
        `GBA archive facts already own ${field}; use an explicit integration for a different layout.`,
      );

  const { game_code: code, versioned_mods: mods } = facts;
  const { presentation, ...operation } = integration;
  return {
    ...record,
    integration: {
      ...operation,
      persistent_paths: [
        "config.ini",
        "keybinds.ini",
        "rom.cfg",
        "bios.cfg",
        "game.toml",
        "saves",
        ...(mods ? ["mods"] : []),
      ],
      ...(mods ? { mod_package_policy: "versioned-packages-v1" } : {}),
      runtime_mutable_paths: [
        "recomp_cache",
        "diagnostics",
        `recomp_master_misses_${code}.toml.frag`,
        `recomp_coverage_${code}.json`,
        "replay-divergence.state",
      ],
      ...(presentation === undefined ? {} : { presentation }),
    },
  };
}

/** Resolve descriptive selectors from the same record's reviewed GitHub releases. */
export function listingDownloadAssetHints(record: AuthoredPort) {
  const authored = record.listing.download_asset_hints;
  const inherit = record.listing_inherit_asset_hints;
  if (inherit === undefined) return authored;
  const listing = record.listing;
  const integration = record.integration;
  const release = integration?.release;
  const invalid = () =>
    new Error(
      `${listing.id} listing asset hint inheritance requires reviewed same-project GitHub release routes and unique managed platforms.`,
    );
  if (
    !Array.isArray(inherit) ||
    !inherit.length ||
    new Set(inherit).size !== inherit.length ||
    listing.availability !== "packages" ||
    listingDownloadBlockReason(listing) !== undefined ||
    !Array.isArray(integration?.platforms) ||
    !Array.isArray(integration.channels) ||
    !integration.channels.includes(listing.recommended_download_channel ?? "stable") ||
    !isRecord(release) ||
    (release.provider !== undefined && release.provider !== "github") ||
    typeof release.repository !== "string" ||
    !isRecord(release.asset_hints)
  )
    throw invalid();
  const repository = release.repository.toLowerCase();
  const scope = `https://github.com/${repository}`;
  const normalize = (value: string) => value.toLowerCase().replace(/\/$/u, "");
  if (
    !/^[a-z0-9_-]+\/[a-z0-9_.-]+$/u.test(repository) ||
    normalize(listing.project_url) !== scope ||
    (listing.release_url !== undefined &&
      ![scope, `${scope}/releases`].includes(normalize(listing.release_url)))
  )
    throw invalid();
  const hints = { ...authored };
  for (const platform of inherit) {
    if (
      !(platforms as readonly string[]).includes(platform) ||
      !integration.platforms.includes(platform) ||
      [release.direct, release.curated, release.managed_build, release.user_prepared].some(
        (routes) => isRecord(routes) && Object.hasOwn(routes, platform),
      )
    )
      throw invalid();
    const inherited = release.asset_hints[platform];
    if (!validListingAssetHints(inherited)) throw invalid();
    if (!Object.hasOwn(hints, platform)) hints[platform] = [...inherited];
  }
  return authored && Object.keys(authored).length === 0 ? authored : hints;
}

function validListingAssetHints(hints: unknown): hints is string[] {
  return (
    Array.isArray(hints) &&
    hints.length >= 1 &&
    hints.length <= 8 &&
    hints.every((hint) => boundedText(hint, 160)) &&
    new Set(hints.map((hint) => hint.toLowerCase())).size === hints.length
  );
}

function projectExternalRegistration(record: AuthoredPort): AuthoredPort {
  if (record.external_registration_v1 === undefined) return record;
  const { integration } = record;
  const release = integration?.release;
  const presentation = integration?.presentation;
  if (
    record.external_registration_v1 !== true ||
    integration?.adapter !== "staged-source-portable" ||
    !isRecord(release) ||
    release.provider !== "user-prepared" ||
    Object.hasOwn(release, "user_prepared") ||
    !isRecord(presentation) ||
    presentation.installation_method !== "user-prepared-runtime" ||
    presentation.saves_and_settings !== "external-user-owned" ||
    !Array.isArray(integration.platforms) ||
    integration.platforms.length === 0 ||
    !integration.platforms.every(
      (platform) => typeof platform === "string" && platform.length > 0,
    ) ||
    new Set(integration.platforms).size !== integration.platforms.length
  ) {
    throw new Error(
      "external_registration_v1 requires an exclusively user-selected external route.",
    );
  }
  const user_prepared = Object.fromEntries(
    integration.platforms.map((platform: string) => [
      platform,
      {
        trust: "user-selected",
        version: "user-managed",
        archive_name: "",
        archive_size: 0,
        archive_sha256: "",
        immutable_tree_sha256: "",
        executable: "",
        mutable_paths: [],
      },
    ]),
  );
  return {
    ...record,
    integration: { ...integration, release: { ...release, user_prepared } },
  };
}

/**
 * Retired authoring shorthands. Each carried one upstream's facts, so its
 * fields are now authored explicitly in the integration. Refuse them rather
 * than retaining them as unknown metadata, which would silently drop the
 * fields they used to supply.
 */
const retiredShorthands = [
  "alephone_pinned_windows_v1",
  "chocolate_family_windows_persistence_v1",
  "crispy_doom_windows_persistence_v1",
  "gen2recomp_windows_persistence_v1",
  "native_managed_profile_v1",
  "opengoal_setup_v1",
  "openmohaa_portable_v1",
  "openx_portable_v1",
  "raze_windows_profile_v1",
  "reflectionhle_portable_paths_v1",
  "rsdkv4_portable_data_v1",
];

/**
 * A Direct pin hosted on GitHub must be a canonical release download of the
 * record's own project: `<project_url>/releases/download/<tag>/<file>`, with
 * literal unreserved segments and no query or fragment.
 */
function checkGithubDirectPins(projectUrl: unknown, release: unknown) {
  if (!isRecord(release) || !isRecord(release.direct)) return;
  for (const [platform, pin] of Object.entries(release.direct)) {
    const value = isRecord(pin) ? pin.url : undefined;
    const url = typeof value === "string" ? URL.parse(value) : null;
    if (url?.hostname !== "github.com") continue;
    const project = typeof projectUrl === "string" ? URL.parse(projectUrl) : null;
    const prefix = `${project?.pathname.replace(/\/$/u, "")}/releases/download/`;
    const segments = url.pathname.slice(prefix.length).split("/");
    if (
      project?.origin !== url.origin ||
      value !== `${url.origin}${url.pathname}` ||
      !url.pathname.startsWith(prefix) ||
      segments.length !== 2 ||
      !segments.every((segment) => /^[A-Za-z0-9._-]+$/u.test(segment))
    )
      throw new Error(
        `A GitHub Direct pin for ${platform} must be a canonical release download of the listing project_url.`,
      );
  }
}

export function checkedAuthoredPort(value: unknown, expectedId?: string): AuthoredPort {
  if (!isRecord(value) || value.format_version !== 1 || !isRecord(value.listing))
    throw new Error("An authored port requires format_version 1 and a listing.");
  const retired = retiredShorthands.find((field) => Object.hasOwn(value, field));
  if (retired !== undefined)
    throw new Error(`${retired} is retired; author the integration fields it supplied explicitly.`);
  if (value.original_game_review !== undefined) checkOriginalGameReview(value.original_game_review);
  const listing = value.listing;
  if (
    value.original_game_review &&
    value.original_game_review.disposition !== "separate" &&
    listing.original_game !== undefined
  )
    throw new Error(
      "A non-single-game or unresolved original-game review cannot also assign a single original_game.",
    );
  if (
    listing.collection_covers !== undefined &&
    (!validArtworkCollection(listing.collection_covers) || listing.artwork != null)
  )
    throw new Error("Invalid authored cover collection.");
  const covers = [
    listing.artwork,
    ...(Array.isArray(listing.collection_covers) ? listing.collection_covers : []),
  ];
  if (
    covers.some((cover) => isRecord(cover) && Object.hasOwn(cover, "observed_github_repository_id"))
  )
    throw new Error("Authored artwork cannot attest a scheduled repository observation.");
  if (value.igdb_no_shared_cover !== undefined && value.igdb_no_shared_cover !== true)
    throw new Error("An authored shared cover exclusion must be true.");
  if (value.no_observed_mod_portals !== undefined && value.no_observed_mod_portals !== true)
    throw new Error("An authored generated mod portal exclusion must be true.");
  if (value.mod_ecosystem_v1 !== undefined) checkModEcosystemDeclaration(value.mod_ecosystem_v1);
  const regional = value.igdb_regional_cover;
  if (regional !== undefined) {
    if (listing.collection_covers !== undefined)
      throw new Error("A regional cover selection cannot be combined with a cover collection.");
    if (!validIgdbRegionalCover(regional))
      throw new Error("Invalid authored IGDB regional cover selection.");
    if (listing.artwork != null && !matchesIgdbRegionalCover(listing.artwork, regional))
      throw new Error("Authored artwork does not match its IGDB regional cover selection.");
  }
  if (listing.compatibility !== undefined) checkCatalogAdvisories(listing.compatibility, platforms);
  if (Object.hasOwn(listing, "download_block_reason"))
    throw new Error(
      `${String(listing.id)} listing.download_block_reason is derived; author listing.restrictions instead.`,
    );
  if (Object.keys(listing).some((field) => !listingFields.has(field)))
    throw new Error(
      "Listing contains unknown descriptive fields; operational fields belong to its integration.",
    );
  if (
    typeof listing.id !== "string" ||
    listing.id.length > 128 ||
    !stableId.test(listing.id) ||
    (expectedId !== undefined && listing.id !== expectedId)
  )
    throw new Error("Authored port filename and stable listing ID must agree.");
  for (const [field, maximum] of [
    ["name", 512],
    ["summary", 4096],
  ] as const) {
    const text = listing[field];
    if (!boundedText(text, maximum))
      throw new Error(`Listing ${field} requires bounded nonempty text.`);
  }
  checkPlayerCopy(listing.id, "listing.summary", listing.summary);
  checkPlayerGuideCopy(
    listing.id,
    "listing.manual_setup",
    listing.manual_setup,
    value.route_facts_v1 !== undefined,
  );
  const projectUrl = publicUrl(listing.project_url, "project_url");
  const releaseUrl =
    listing.release_url === undefined ? undefined : publicUrl(listing.release_url, "release_url");
  if (listing.setup_url !== undefined) publicUrl(listing.setup_url, "setup_url");
  if (admittedGithubRepositoryId(listing.id) !== undefined) {
    const project = projectUrl.replace(/\/$/u, "");
    const release = releaseUrl?.replace(/\/$/u, "");
    const canonicalProject =
      /^https:\/\/github\.com\/[A-Za-z0-9_-]{1,100}\/[A-Za-z0-9_.-]{1,100}$/u;
    const canonicalRelease =
      /^https:\/\/github\.com\/[A-Za-z0-9_-]{1,100}\/[A-Za-z0-9_.-]{1,100}(?:\/releases)?$/u;
    const scope = project.toLowerCase();
    if (
      !canonicalProject.test(project) ||
      scope.endsWith("/.") ||
      scope.endsWith("/..") ||
      scope.endsWith(".git") ||
      (release !== undefined &&
        (!canonicalRelease.test(release) ||
          ![scope, `${scope}/releases`].includes(release.toLowerCase())))
    )
      throw new Error("A repository-bound listing needs one GitHub project and its release scope.");
  }
  if (
    listing.availability !== undefined &&
    (typeof listing.availability !== "string" ||
      !["unknown", "packages", "source-only", "unavailable"].includes(listing.availability))
  )
    throw new Error("Unknown listing availability.");
  if (
    listing.availability_override_reason !== undefined &&
    (!boundedText(listing.availability_override_reason, 4096) ||
      !listing.availability ||
      listing.availability === "unknown")
  )
    throw new Error("Availability overrides require an explicit availability and bounded reason");
  if (
    listing.upstream_observation !== undefined &&
    (!isRecord(listing.upstream_observation) ||
      Buffer.byteLength(JSON.stringify(listing.upstream_observation)) > 128 * 1024)
  )
    throw new Error(
      "Listing observation must be bounded; Core validates its exact accepted metadata",
    );
  if (value.release_maintenance !== undefined) {
    const maintenance = value.release_maintenance;
    const release =
      isRecord(value.integration) && isRecord(value.integration.release)
        ? value.integration.release
        : undefined;
    if (
      !isRecord(maintenance) ||
      Object.keys(maintenance).some((key) => !["reason", "reconsider_when"].includes(key)) ||
      !boundedText(maintenance.reason, 4096) ||
      !boundedText(maintenance.reconsider_when, 4096) ||
      release?.provider !== "direct-manifest"
    )
      throw new Error(
        "Pin maintenance requires reason, reconsideration condition and an exact direct contract",
      );
  }
  if (listing.restrictions !== undefined)
    checkAcquisitionRestrictions(String(listing.id), listing.restrictions, "listing", {
      hasReleaseRoute:
        listing.release_url !== undefined || listing.download_asset_hints !== undefined,
    });
  if (listing.download_asset_hints !== undefined) {
    if (
      !isRecord(listing.download_asset_hints) ||
      Object.entries(listing.download_asset_hints).some(
        ([platform, hints]) =>
          !(platforms as readonly string[]).includes(platform) || !validListingAssetHints(hints),
      )
    )
      throw new Error(
        "Listing download asset hints require bounded unique literal platform hints.",
      );
  }
  if (
    listing.recommended_download_channel !== undefined &&
    listing.recommended_download_channel !== "stable" &&
    listing.recommended_download_channel !== "beta"
  )
    throw new Error("Listing recommended download channel must be stable or beta.");
  if (
    listing.platforms !== undefined &&
    (!Array.isArray(listing.platforms) ||
      listing.platforms.length > 32 ||
      listing.platforms.some(
        (v: unknown) => typeof v !== "string" || !(platforms as readonly string[]).includes(v),
      ) ||
      new Set(listing.platforms).size !== listing.platforms.length)
  )
    throw new Error("Listing platforms require a bounded unique string array.");
  if (
    listing.issue_number !== undefined &&
    (!Number.isSafeInteger(listing.issue_number) || Number(listing.issue_number) < 1)
  )
    throw new Error("Listing issue_number must be a positive integer.");
  if (listing.listed_at !== undefined && !isCalendarDate(listing.listed_at))
    throw new Error("Listing listed_at must be a real calendar date written YYYY-MM-DD.");
  if (listing.mod_portals !== undefined) checkListingModPortals(listing.mod_portals, listing.id);
  if (listing.funding_urls !== undefined) {
    const urls: unknown = listing.funding_urls;
    // Core treats an empty list as absent; authored files omit the field instead.
    if (
      !Array.isArray(urls) ||
      urls.length < 1 ||
      urls.length > maximumFundingUrls ||
      new Set(urls).size !== urls.length
    )
      throw new Error(
        `Listing funding_urls requires 1 to ${maximumFundingUrls} distinct public HTTPS URLs.`,
      );
    for (const url of urls) publicUrl(url, "funding_urls");
  }
  if (listing.implementation !== undefined) checkImplementationMetadata(listing.implementation);
  if (listing.original_game !== undefined) {
    const game = listing.original_game;
    const identity = (value: unknown): value is string =>
      typeof value === "string" && value.length <= 128 && stableId.test(value);
    const evidence = (value: unknown) => {
      if (
        !Array.isArray(value) ||
        value.length < 1 ||
        value.length > 8 ||
        new Set(value).size !== value.length
      )
        throw new Error("Original game evidence requires bounded unique public HTTPS URLs.");
      for (const url of value) publicUrl(url, "original_game evidence");
    };
    if (
      !isRecord(game) ||
      game.format_version !== 1 ||
      !identity(game.id) ||
      Object.keys(game).some(
        (key) => !["format_version", "id", "evidence_urls", "source_editions"].includes(key),
      ) ||
      !Array.isArray(game.source_editions) ||
      game.source_editions.length > 16
    )
      throw new Error("Invalid original game identity.");
    evidence(game.evidence_urls);
    const editions = new Set();
    const sources = new Set<string>();
    for (const edition of game.source_editions) {
      if (
        !isRecord(edition) ||
        !identity(edition.id) ||
        editions.has(edition.id) ||
        !boundedText(edition.title, 512) ||
        (edition.system !== undefined && !identity(edition.system)) ||
        Object.keys(edition).some(
          (key) => !["id", "title", "system", "evidence_urls", "verified_sources"].includes(key),
        )
      )
        throw new Error("Invalid or duplicate source edition identity.");
      editions.add(edition.id);
      evidence(edition.evidence_urls);
      if (edition.verified_sources !== undefined) {
        if (
          !Array.isArray(edition.verified_sources) ||
          edition.verified_sources.length === 0 ||
          edition.verified_sources.length > 16
        )
          throw new Error("Original editions require a bounded list of verified source bindings.");
        for (const source of edition.verified_sources) {
          if (
            !isRecord(source) ||
            Object.keys(source).length !== 3 ||
            !identity(source.game_id) ||
            !identity(source.variant_id) ||
            !identity(source.representation_id)
          )
            throw new Error("Invalid verified source binding.");
          const key = `${source.game_id}:${source.variant_id}:${source.representation_id}`;
          if (sources.has(key)) throw new Error("Duplicate verified source binding.");
          sources.add(key);
        }
      }
    }
  }
  checkReviewedOriginalMedia(value.igdb_original_media_v1, listing.original_game);
  for (const field of ["original_game_title", "variant_label"] as const)
    if (listing[field] !== undefined && !boundedText(listing[field], 512))
      throw new Error(`Listing ${field} requires bounded nonempty text.`);
  if (value.order !== undefined && (!Number.isSafeInteger(value.order) || Number(value.order) < 0))
    throw new Error("Authored port order must be a nonnegative integer.");
  if (value.managed_setup_platform_warnings !== undefined && value.integration === undefined)
    throw new Error(
      `${listing.id} managed_setup_platform_warnings requires a managed integration.`,
    );
  if (value.integration !== undefined && !isRecord(value.integration))
    throw new Error("Integration must be a strict object.");
  const integration = projectExternalRegistration(value as AuthoredPort).integration;
  if (integration !== undefined) {
    const reviewedLayouts = integration.reviewed_package_layouts;
    if (
      integration.adapter !== "native-portable" &&
      isRecord(reviewedLayouts) &&
      Object.keys(reviewedLayouts).length > 0
    ) {
      throw new Error(`${listing.id} reviewed package layouts require native-portable.`);
    }
    if (
      integration.upstream_active_reviewed !== undefined &&
      (typeof integration.upstream_active_reviewed !== "boolean" ||
        (integration.upstream_active_reviewed &&
          integration.upstream_status !== undefined &&
          integration.upstream_status !== "active"))
    ) {
      throw new Error("Invalid reviewed active upstream status.");
    }

    checkGithubDirectPins(listing.project_url, integration.release);
    if (Object.hasOwn(integration, "managed_acquisition_hold"))
      throw new Error(
        `${listing.id} integration.managed_acquisition_hold is derived; author integration.acquisition_restrictions instead.`,
      );
    if (integration.acquisition_restrictions !== undefined) {
      checkAcquisitionRestrictions(listing.id, integration.acquisition_restrictions, "integration");
      // Typed managed data is delivered only in the existing legacy form.
      projectManagedRestrictions(listing.id, integration);
    }
    if (
      listingDownloadBlockReason(listing) !== undefined &&
      (!isRecord(integration.release) || integration.release.provider !== "user-prepared")
    )
      throw new Error(
        "A download restriction cannot coexist with a managed integration; resolve the canonical acquisition condition before authoring that route.",
      );
    const presentation = integration.presentation;
    if (isRecord(presentation) && presentation.manual_setup !== undefined)
      checkPlayerGuideCopy(
        listing.id,
        "integration.presentation.manual_setup",
        presentation.manual_setup,
        false,
      );
    if (isRecord(presentation) && listing.manual_setup === undefined)
      checkPlayerCopy(
        listing.id,
        "integration.presentation.manual_preparation",
        presentation.manual_preparation,
      );
    if (sharedPortFields.some((field) => Object.hasOwn(integration, field)))
      throw new Error(
        "Common port fields belong to the listing, not a second integration authority.",
      );
    const managedPlatforms = Array.isArray(integration.platforms) ? integration.platforms : [];
    if (value.managed_setup_platform_warnings !== undefined) {
      if (!isRecord(presentation) || presentation.manual_setup == null)
        throw new Error(`${listing.id} managed_setup_platform_warnings requires a managed guide.`);
      checkManagedSetupPlatformWarnings(
        listing.id,
        managedPlatforms,
        value.managed_setup_platform_warnings,
      );
    }
    if (listing.platforms?.some((platform) => managedPlatforms.includes(platform)))
      throw new Error(
        "A platform must be declared once. Listing platforms may add upstream package platforms outside the integration.",
      );
    if (
      isRecord(presentation) &&
      listingPresentationFields.some(
        (field) => field !== "manual_setup" && Object.hasOwn(presentation, field),
      )
    )
      throw new Error("Shared presentation fields belong to the listing.");
  }
  const record = value as AuthoredPort;
  projectReviewedFlatPackageLayout(record);
  projectGbaArchive(record);
  projectPsxManagedWindows(record);
  projectN64RecompPersistence(record);
  if (record.route_facts_v1 !== undefined)
    checkRouteFacts(record.route_facts_v1, record.integration);
  if (record.package_observation_v1 !== undefined) {
    checkPackagePlayerObservation(record.package_observation_v1);
    if (!record.integration && record.listing.platforms !== undefined)
      throw new Error("Observed package platforms must be derived, not separately transcribed.");
  }
  if (record.settings_qualification_v1 !== undefined)
    checkSettingsPolicy(record.settings_qualification_v1);
  if (record.settings_observation_v1 !== undefined) projectSettingsQualification(record);
  assessUpstreamLineage(record);
  listingDownloadAssetHints(record);
  return record;
}

/** Mechanical split; no support, source, package or artwork observations are added. */
export function authoringRecordFromPort(port: CatalogPort, order?: number): AuthoredPort {
  const listing: Record<string, unknown> = {};
  let integration = structuredClone(port);
  if (isRecord(integration.managed_acquisition_hold))
    integration = replaceKey(integration, "managed_acquisition_hold", [
      [
        "acquisition_restrictions",
        restrictionsFromManagedHold(
          integration.managed_acquisition_hold as unknown as LegacyManagedHold,
        ),
      ],
    ]) as CatalogPort;
  for (const field of sharedPortFields) {
    listing[field] = integration[field];
    delete integration[field];
  }
  for (const field of listingPresentationFields) {
    if (isRecord(integration.presentation) && Object.hasOwn(integration.presentation, field)) {
      listing[field] = integration.presentation[field];
      delete integration.presentation[field];
    }
  }
  return checkedAuthoredPort({
    format_version: 1,
    ...(order === undefined ? {} : { order }),
    listing,
    integration,
  });
}

export function projectEmbeddedOriginalGame(
  originalGame: NonNullable<AuthoredListing["original_game"]>,
) {
  const original = structuredClone(originalGame);
  // Verified source bindings belong to the versioned listing directory.
  for (const edition of original.source_editions) delete edition.verified_sources;
  return original;
}

export function projectAuthoredPort(input: AuthoredPort): CatalogPort | undefined {
  const declared = projectReviewedFlatPackageLayout(input);
  const record = projectSettingsQualification(
    projectPackagePlayerFacts(
      projectRouteFacts(
        projectN64RecompPersistence(projectPsxManagedWindows(projectGbaArchive(declared))),
      ),
    ),
  );
  const operational = projectExternalRegistration(record).integration;
  if (!operational) return undefined;
  const integration = projectManagedRestrictions(record.listing.id, structuredClone(operational));
  const presentation = isRecord(integration.presentation) ? integration.presentation : {};
  const managedGuide = presentation.manual_setup;
  delete presentation.manual_setup;
  const common: Record<string, unknown> = {};
  for (const field of sharedPortFields) common[field] = record.listing[field];
  for (const field of listingPresentationFields) {
    if (field === "manual_setup" && managedGuide != null) {
      presentation[field] = managedGuide;
      integration.presentation = presentation;
    } else if (field === "original_game" && record.listing.original_game) {
      presentation[field] = projectEmbeddedOriginalGame(record.listing.original_game);
      integration.presentation = presentation;
    } else if (Object.hasOwn(record.listing, field)) {
      const value = record.listing[field];
      if (field === "media" && Array.isArray(value) && value.some(directoryOnlyMedia)) {
        const legacy = value.filter((asset) => !directoryOnlyMedia(asset));
        // An absent legacy array allows directory media. An authored empty
        // array continues to clear directory media on the strict route.
        if (legacy.length === 0) continue;
        presentation[field] = structuredClone(legacy);
      } else {
        presentation[field] = structuredClone(value);
      }
      integration.presentation = presentation;
    }
  }
  return { ...common, ...integration, id: record.listing.id };
}

export function assembleCatalogRecords(
  shared: unknown,
  inputs: readonly unknown[],
  listingPackageFacts?: unknown,
  /** Defaults to the committed registry; "validation-only" callers never use listings. */
  modEcosystems?: ModEcosystemRegistry | "validation-only",
) {
  if (!isRecord(shared) || Object.hasOwn(shared, "ports") || Object.hasOwn(shared, "listings"))
    throw new Error("Shared catalog source must not contain a second port/listing authority.");
  if (inputs.length > 10000) throw new Error("Catalog source exceeds its bounded record count.");
  const authored = inputs.map((record) => checkedAuthoredPort(record));
  // Every listing-producing path derives the same family links from one registry.
  const ecosystems =
    modEcosystems === "validation-only"
      ? undefined
      : (modEcosystems ?? committedModEcosystemRegistry());
  if (ecosystems) {
    const known = new Set(ecosystems.families.map(({ id }) => id));
    const formats = new Set((ecosystems.formats ?? []).map(({ id }) => id));
    for (const record of authored) {
      for (const family of record.mod_ecosystem_v1?.families ?? [])
        if (!known.has(family))
          throw new Error(`${record.listing.id} mod_ecosystem_v1 names unknown family ${family}.`);
      for (const format of record.mod_ecosystem_v1?.formats ?? [])
        if (!formats.has(format))
          throw new Error(`${record.listing.id} mod_ecosystem_v1 names unknown format ${format}.`);
    }
  }
  if (new Set(authored.map((record) => record.listing.id)).size !== authored.length)
    throw new Error("Catalog source has duplicate stable listing IDs.");
  const reviewedOriginalMedia = indexAuthoredOriginalMedia(authored);
  // Data-derived user-selected registration routes. Each generated record then
  // passes exactly the validation a hand-authored record does.
  const generation = generateRegistrations(authored, listingPackageFacts);
  const records = generation.records.map((record) => checkedAuthoredPort(record));
  checkLineageIdentities(records);
  checkOriginalGameConsistency(records);
  records.sort(
    (a, b) =>
      (a.order ?? Number.MAX_SAFE_INTEGER) - (b.order ?? Number.MAX_SAFE_INTEGER) ||
      a.listing.id.localeCompare(b.listing.id, "en"),
  );
  const generatedIds = new Set(generation.enrollments.map(({ port_id }) => port_id));
  const ports = records.flatMap((record) => {
    const port = projectAuthoredPort(record);
    if (!port) return [];
    // Generated operational copy describes the verified route. Directory copy
    // remains authored and stays bound to the original release-text evidence.
    if (generatedIds.has(port.id)) {
      port.summary = "Register a copy you prepared from the upstream project.";
    }
    return [port];
  });
  const hasReferences = ports.some((port) => {
    const presentation = port.presentation;
    return (
      isRecord(presentation) &&
      isRecord(presentation.manual_setup) &&
      Array.isArray(presentation.manual_setup.references) &&
      presentation.manual_setup.references.length > 0
    );
  });
  const catalog = checkedCurrentCatalog({
    ...structuredClone(shared),
    ...(hasReferences ? { schema_version: 3 } : {}),
    ports,
  });
  const listed = records
    .map(projectRouteFacts)
    .map(projectPackagePlayerFacts)
    .map((record) => {
      const hints = listingDownloadAssetHints(record);
      return {
        ...projectListingRestrictions(
          structuredClone(
            withCheckedPortals(
              projectModEcosystemWebsites(
                projectReviewedProviderWebsites(record),
                record,
                ecosystems,
              ),
            ),
          ),
        ),
        ...(hints === undefined ? {} : { download_asset_hints: hints }),
        platforms: [
          ...(Array.isArray(record.integration?.platforms)
            ? (record.integration.platforms as unknown[])
            : []),
          ...(record.listing.platforms ?? []),
        ],
        availability: record.listing.availability ?? "unknown",
        ...(record.release_maintenance
          ? {
              release_maintenance: {
                ...record.release_maintenance,
                pinned_releases: Object.entries(
                  (record.integration!.release as Record<string, unknown>).direct as Record<
                    string,
                    { version: string; published_at?: string }
                  >,
                ).map(([platform, pin]) => ({
                  platform,
                  version: pin.version,
                  published_at: pin.published_at ?? null,
                })),
              },
            }
          : {}),
      };
    });
  const listings = sharedOriginalMedia(
    listed,
    new Set(records.filter(usesScummvmEngine).map(({ listing }) => listing.id)),
    reviewedOriginalMedia,
  );
  const extendedMedia = listings.some(
    (listing) =>
      Array.isArray(listing.media) &&
      (listing.media.some(
        (asset) =>
          isRecord(asset) &&
          (["key_art", "logo"].includes(String(asset.role)) ||
            Object.hasOwn(asset, "edition_neutral") ||
            Object.hasOwn(asset, "igdb")),
      ) ||
        listing.media.filter((asset) => isRecord(asset) && asset.role === "header").length > 1),
  );
  const guideReferences = listings.some(
    (listing) =>
      isRecord(listing.manual_setup) &&
      Array.isArray(listing.manual_setup.references) &&
      listing.manual_setup.references.length > 0,
  );
  const gitlabObservations = listings.some(
    (listing) =>
      isRecord(listing.upstream_observation) && listing.upstream_observation.provider === "gitlab",
  );
  const listedDates = listings.some((listing) => listing.listed_at !== undefined);
  const fundingLinks = listings.some((listing) => listing.funding_urls !== undefined);
  const coverCollections = listings.some((listing) => listing.collection_covers !== undefined);
  const hasIgdbScenes = listings.some(
    ({ media }) => Array.isArray(media) && media.some(typedIgdbScene),
  );
  const typedRestrictions = listings.some((listing) => listing.restrictions !== undefined);
  const hasVerifiedEditions = listings.some((listing) =>
    listing.original_game?.source_editions.some((edition) => edition.verified_sources?.length),
  );
  const precedingFormat = typedRestrictions
    ? 15
    : hasVerifiedEditions
      ? 14
      : hasIgdbScenes
        ? 13
        : listings.some((listing) => listing.implementation !== undefined)
          ? 12
          : coverCollections
            ? 11
            : fundingLinks
              ? 10
              : listedDates
                ? 9
                : gitlabObservations
                  ? 8
                  : listings.some((listing) => listing.compatibility !== undefined)
                    ? 7
                    : guideReferences
                      ? 6
                      : extendedMedia
                        ? 5
                        : listings.some(
                              (listing) =>
                                listing.upstream_observation !== undefined ||
                                listing.availability_override_reason !== undefined ||
                                "release_maintenance" in listing,
                            )
                          ? 4
                          : listings.some(
                                (listing) =>
                                  listing.original_game !== undefined ||
                                  (Array.isArray(listing.media) && listing.media.length > 0),
                              )
                            ? 3
                            : listings.some(
                                  (listing) => listingDownloadBlockReason(listing) !== undefined,
                                )
                              ? 2
                              : 1;
  const format_version = listings.some(
    ({ media }) => Array.isArray(media) && media.some(landscapeCoverMedia),
  )
    ? landscapeCoverListingFormat
    : listings.some((listing) => admittedGithubRepositoryId(listing.id) !== undefined)
      ? 17
      : listings.some((listing) => listing.mod_portals?.length)
        ? 16
        : precedingFormat;
  return {
    records,
    /** The checked authored records before generated registration routes were added. */
    authored,
    reviewedOriginalMedia,
    catalog,
    directory: { format_version, listings },
    generation,
    /** The registry these listings were derived with, for later reassembly. */
    mod_ecosystems: ecosystems,
  };
}

function readRegularJson(file: string, maximum: number) {
  const info = lstatSync(file);
  if (!info.isFile() || info.isSymbolicLink() || info.size > maximum)
    throw new Error("Catalog source requires bounded regular files.");
  return parseCatalogSource(readFileSync(file, "utf8"));
}

/** Native JSON grammar plus duplicate-key refusal before source projection. */
export function parseCatalogSource(content: string): unknown {
  const value: unknown = JSON.parse(content);
  const objects: (Set<string> | null)[] = [];
  for (let index = 0; index < content.length; index++) {
    const character = content[index];
    if (character === "{") objects.push(new Set());
    else if (character === "[") objects.push(null);
    else if (character === "}" || character === "]") objects.pop();
    else if (character === '"') {
      const start = index;
      while (++index < content.length) {
        if (content[index] === "\\") index++;
        else if (content[index] === '"') break;
      }
      let next = index + 1;
      while (/\s/u.test(content[next] ?? "")) next++;
      if (content[next] === ":") {
        const key: unknown = JSON.parse(content.slice(start, index + 1));
        const keys = objects.at(-1);
        if (typeof key !== "string" || !keys) throw new Error("Malformed catalog source object.");
        if (keys.has(key)) throw new Error("Catalog source contains a duplicate JSON key.");
        keys.add(key);
      }
    }
  }
  return value;
}

export function readCatalogSource(catalogRoot: string) {
  const directory = join(catalogRoot, catalogSourceNames.ports);
  const info = lstatSync(directory);
  if (!info.isDirectory() || info.isSymbolicLink())
    throw new Error("Catalog port source must be a real directory.");
  const files = readdirSync(directory).sort();
  if (files.length > 10000) throw new Error("Catalog source exceeds its bounded record count.");
  const records = files.map((file) => {
    if (!file.endsWith(".json")) throw new Error("Catalog port source accepts only JSON records.");
    return checkedAuthoredPort(
      readRegularJson(join(directory, file), 512 * 1024),
      file.slice(0, -5),
    );
  });
  const factsPath = join(catalogRoot, catalogSourceNames.listingPackageFacts);
  const ecosystemsPath = join(catalogRoot, modEcosystemRegistryName);
  const modEcosystems = existsSync(ecosystemsPath)
    ? checkModEcosystemRegistry(readRegularJson(ecosystemsPath, 1024 * 1024))
    : undefined;
  return assembleCatalogRecords(
    readRegularJson(join(catalogRoot, catalogSourceNames.shared), 8 * 1024 * 1024),
    records,
    existsSync(factsPath) ? readRegularJson(factsPath, 32 * 1024 * 1024) : undefined,
    modEcosystems,
  );
}
export interface CurrentCatalog extends Record<string, unknown> {
  schema_version: 2 | 3;
  ports: CatalogPort[];
  source_catalog: {
    identities: NamedRecord[];
    contracts: NamedRecord[];
    evidence: NamedRecord[];
    validators?: NamedRecord[];
    qualification: Record<string, unknown>[];
  } & Record<string, unknown>;
}
export function namedRecords(value: unknown, name: string, identityError?: string): NamedRecord[] {
  if (!Array.isArray(value)) throw new Error(`${name} must be an array`);
  const records: unknown[] = value;
  const result: NamedRecord[] = [];
  for (const record of records) {
    if (!isRecord(record) || typeof record.id !== "string" || !record.id)
      throw new Error(identityError ?? `${name} contains a missing id`);
    result.push({ ...record, id: record.id });
  }
  if (new Set(result.map(({ id }) => id)).size !== result.length)
    throw new Error(identityError ?? `${name} contains duplicate ids`);
  return result;
}

// Independently curated test expectations, never generated from a proposal.
// This checks identity bookkeeping only; Rust retains full frozen equality.
export function reviewCompatibilityFixture(
  catalog: CurrentCatalog,
  legacy: unknown,
  additionsBytes: Buffer,
) {
  const additions: unknown = JSON.parse(additionsBytes.toString("utf8"));
  if (
    !isRecord(additions) ||
    JSON.stringify(Object.keys(additions).sort()) !== '["port_ids","source_profile_ids"]'
  )
    throw new Error("Malformed compatibility fixture; expected only explicit identity lists.");
  const checkedIds = (values: unknown, label: string): string[] => {
    if (
      !Array.isArray(values) ||
      !values.length ||
      values.some((id) => typeof id !== "string" || !/^[a-z0-9]+(?:-[a-z0-9]+)*$/u.test(id)) ||
      new Set(values).size !== values.length
    )
      throw new Error(`Malformed compatibility fixture ${label}: nonempty unique IDs required.`);
    return values.filter((id: unknown): id is string => typeof id === "string");
  };
  if (!isRecord(legacy)) throw new Error("Malformed frozen legacy catalog.");
  const legacyProfiles = namedRecords(legacy.source_profiles, "legacy.source_profiles");
  const legacyPorts = namedRecords(legacy.ports, "legacy.ports");
  const collections: Record<
    string,
    {
      expected_count: number;
      unreviewed_ids: string[];
      missing_expected_ids: string[];
    }
  > = {};
  for (const [name, baseline, actual] of [
    [
      "source_profile_ids",
      legacyProfiles.map(({ id }) => id),
      catalog.source_catalog.identities.map(({ id }) => id),
    ],
    ["port_ids", legacyPorts.map(({ id }) => id), catalog.ports.map(({ id }) => id)],
  ] as const) {
    checkedIds(baseline, `frozen ${name}`);
    const reviewed = checkedIds(additions[name], name);
    // Ascending order lets concurrent additions merge instead of colliding at the end.
    const unordered = reviewed.findIndex((id, index) => index > 0 && reviewed[index - 1]! >= id);
    if (unordered > 0)
      throw new Error(
        `Malformed compatibility fixture ${name}: keep IDs in ascending order; move "${reviewed[unordered]}" before "${reviewed[unordered - 1]}".`,
      );
    if (reviewed.some((id) => baseline.includes(id)))
      throw new Error(`Malformed compatibility fixture ${name}: overlaps frozen legacy IDs.`);
    const expected = new Set([...baseline, ...reviewed]);
    const observed = new Set(actual);
    collections[name] = {
      expected_count: expected.size,
      unreviewed_ids: [...observed].filter((id) => !expected.has(id)).sort(),
      missing_expected_ids: [...expected].filter((id) => !observed.has(id)).sort(),
    };
  }
  return {
    status: Object.values(collections).every(
      ({ unreviewed_ids, missing_expected_ids }) =>
        !unreviewed_ids.length && !missing_expected_ids.length,
    )
      ? "matched"
      : "requires-review",
    fixture: "crates/portcove-core/catalog/catalog-legacy-additions-fixture.json",
    fixture_sha256: createHash("sha256").update(additionsBytes).digest("hex"),
    collections,
    scope:
      "Identity bookkeeping only; manually review expectations. Full frozen equality, source contracts and qualification remain separate Rust checks.",
  };
}

export function validateCurrentCatalog(catalog: unknown): asserts catalog is CurrentCatalog {
  if (!isRecord(catalog) || (catalog.schema_version !== 2 && catalog.schema_version !== 3))
    throw new Error("current catalog source is not schema 2 or 3");
  if ("source_profiles" in catalog)
    throw new Error("current catalog source must not contain a schema-1 source_profiles authority");
  const source = catalog.source_catalog;
  if (!isRecord(source)) throw new Error("source_catalog must be an object");
  const ports = namedRecords(catalog.ports, "ports");
  for (const port of ports) {
    if (
      catalog.schema_version === 2 &&
      isRecord(port.presentation) &&
      isRecord(port.presentation.manual_setup) &&
      Array.isArray(port.presentation.manual_setup.references) &&
      port.presentation.manual_setup.references.length > 0
    )
      throw new Error("setup references require catalog schema 3");
    if (
      port.presentation !== undefined &&
      port.presentation !== null &&
      !isRecord(port.presentation)
    )
      throw new Error("port presentation must be an object or null");
    if (isRecord(port.presentation))
      checkSetupGuide(String(port.id), "presentation.manual_setup", port.presentation.manual_setup);
    if (
      isRecord(port.presentation) &&
      port.presentation.collection_covers !== undefined &&
      (!validArtworkCollection(port.presentation.collection_covers) ||
        port.presentation.artwork != null ||
        port.presentation.companion_cover != null)
    )
      throw new Error("Invalid catalog cover collection.");
  }
  for (const name of ["identities", "contracts", "evidence"] as const)
    namedRecords(source[name], `source_catalog.${name}`);
  if (source.validators !== undefined)
    namedRecords(
      source.validators,
      "source_catalog.validators",
      "source_catalog.validators has a missing or duplicate record identity",
    );
  if (!Array.isArray(source.qualification) || !source.qualification.every(isRecord))
    throw new Error("source_catalog.qualification must be an array of records");
}

export function checkedCurrentCatalog(value: unknown): CurrentCatalog {
  validateCurrentCatalog(value);
  return value;
}

export function serializeCurrentCatalog(catalog: CurrentCatalog) {
  return `${JSON.stringify(catalog, null, 2)}\n`;
}
