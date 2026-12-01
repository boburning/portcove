import { initializeLocalization } from "./localization";
import { usesUserSelectedRuntime } from "./shared/external-runtime-trust";
import {
  evaluateCatalogQuery,
  type CatalogQuery,
  type CatalogQueryContext,
} from "./features/browsing/catalog-query";
import {
  assessListingAvailability,
  availablePlatforms,
  listingActionAssessment,
} from "./features/browsing/catalog-entry";
import type { CatalogEntry } from "./features/browsing/catalog-entry";
import { compareProjectStars } from "./features/browsing/project-stars";
import type {
  ActivityRecord,
  DesktopError,
  OperationEvent,
  CatalogBrowsingSnapshot,
  PortDefinition,
  PortStatus,
  ReadinessBlocker,
  SourceProfile,
  SourceRecord,
  UpdateSnapshot,
} from "./types";
import { portActionPresentation } from "./features/port-actions/port-action-presentation";
import { gameTitle, gameIdentityLabel } from "./port-identity";
import { normalizeGameSearchText } from "./search-text";

const unfinishedActivityAfterSeconds = 24 * 60 * 60;

export type ActivityPresentationState =
  | "succeeded"
  | "failed"
  | "cancelled"
  | "running"
  | "unfinished"
  | "unknown";

export function activityPresentationState(
  activity: ActivityRecord,
  nowSeconds = Date.now() / 1000,
): ActivityPresentationState {
  if (activity.status !== "running") {
    if (["succeeded", "failed", "cancelled"].includes(activity.status)) return activity.status;
    return "unknown";
  }
  if (activity.liveness === "active") return "running";
  if (activity.liveness === "interrupted") return "unfinished";
  return nowSeconds - activity.started_at >= unfinishedActivityAfterSeconds
    ? "unfinished"
    : "running";
}

export type NavigationActivityState = "running" | "attention";

function navigationActivities(
  activities: ActivityRecord[],
  nowSeconds = Date.now() / 1000,
): ActivityRecord[] {
  const latestPreparationByTarget = new Map<string, ActivityRecord>();
  for (const activity of activities) {
    if (activity.operation !== "prepare") continue;
    const target = `${activity.target_kind}:${activity.target_id ?? ""}`;
    const current = latestPreparationByTarget.get(target);
    if (!current || activity.started_at > current.started_at)
      latestPreparationByTarget.set(target, activity);
  }
  return activities.filter((activity) => {
    const state = activityPresentationState(activity, nowSeconds);
    if (state === "running" || state === "unfinished") return true;
    if (activity.operation !== "prepare" || state !== "failed") return false;
    const target = `${activity.target_kind}:${activity.target_id ?? ""}`;
    return latestPreparationByTarget.get(target) === activity;
  });
}

export function navigationActivityState(
  activities: ActivityRecord[],
  nowSeconds = Date.now() / 1000,
): NavigationActivityState | undefined {
  const states = navigationActivities(activities, nowSeconds).map((activity) =>
    activityPresentationState(activity, nowSeconds),
  );
  if (states.includes("unfinished") || states.includes("failed")) return "attention";
  if (states.includes("running")) return "running";
  return undefined;
}

export function activityHistoryPreview(
  activities: ActivityRecord[],
  nowSeconds = Date.now() / 1000,
  protectedActivityIds: Iterable<string> = [],
): ActivityRecord[] {
  const important = new Set(navigationActivities(activities, nowSeconds));
  const protectedIds = new Set(protectedActivityIds);
  return activities.filter(
    (activity, index) => index < 8 || important.has(activity) || protectedIds.has(activity.id),
  );
}

/** Display bounds do not turn best-effort progress into a lifecycle outcome. */
export function progressPresentation(
  operation: OperationEvent | undefined,
  busy: string,
): {
  label: string;
  detail: string;
  range?: { current: number; total: number; percent: number };
} {
  const presentation = operationPresentation(
    operation?.type === "progress"
      ? (operation.phase_id ?? operation.phase)
      : (operation?.operation ?? busy),
  );
  const unit = operation?.type === "progress" ? operation.unit : undefined;
  const unknown = {
    label: presentation.label,
    detail:
      presentation.explanation ??
      (unit === "bytes"
        ? "Total size not yet known."
        : unit === "ports"
          ? "Port total not yet known."
          : "Progress total not yet known."),
  };
  if (operation?.type === "message")
    return { label: presentation.label, detail: operation.message };
  if (operation?.type !== "progress") return unknown;
  const { completed, total } = operation;
  if (unit === "indeterminate" || (unit != null && !["bytes", "items", "ports"].includes(unit)))
    return unknown;
  if (!Number.isSafeInteger(completed) || completed < 0) return unknown;
  if (completed === 0 && total === 0) return { label: presentation.label, detail: "" };
  if (total === null || !Number.isSafeInteger(total) || total <= 0) return unknown;
  const current = Math.min(completed, total);
  return {
    label: presentation.label,
    detail: progressDetail(completed, total, unit ?? undefined),
    range: { current, total, percent: (current / total) * 100 },
  };
}

type ProgressUnit = "bytes" | "ports" | "items";

type OperationPresentation = {
  label: string;
  indeterminate: string;
  /** Shown for a step that has no countable total, after the label states what is happening. */
  explanation?: string;
};

function operationPresentation(value: string): OperationPresentation {
  const presentations: Record<string, Omit<OperationPresentation, "indeterminate">> = {
    download: { label: "Downloading release" },
    download_package: { label: "Downloading upstream package" },
    copy: { label: "Copying game files" },
    "psx-toolchain-download": { label: "Downloading preparation tools" },
    "disc.identify": {
      label: "Checking your disc image",
      explanation: "Making sure it is the right game and region.",
    },
    "disc.plan": {
      label: "Reading the disc contents",
      explanation: "Listing the files on the disc before unpacking.",
    },
    "disc.free-space": {
      label: "Checking free space",
      explanation: "Making sure there is room for the unpacked files.",
    },
    "disc.extract": { label: "Unpacking game files" },
    "disc.verify": {
      label: "Verifying game files",
      explanation: "Checking that the unpacked files are intact.",
    },
    "disc.activate": {
      label: "Finishing game file setup",
      explanation: "Switching to the unpacked files.",
    },
    "Checking installed ports": { label: "Checking installed ports" },
    "Applying update policies": { label: "Applying update settings" },
    settings_change: { label: "Saving game setting" },
    install: { label: "Installing game" },
    update: { label: "Updating game" },
    prepare: { label: "Preparing game" },
    launch: { label: "Starting game", explanation: "Opening the game now." },
    verify: { label: "Checking files" },
    verify_install: { label: "Checking installed files" },
    verify_source: { label: "Checking game files" },
    verify_sources: { label: "Checking game files" },
    backup: { label: "Backup in progress" },
    restore: { label: "Restoring saved data" },
    rollback: { label: "Restoring previous version" },
    activate: { label: "Switching to the prepared version" },
    adopt: { label: "Copying existing installation" },
    remove: { label: "Removing managed files" },
    move_library: { label: "Moving library" },
    copy_recovery_bundle: { label: "Recovery bundle transfer" },
    import_library: { label: "Importing library" },
    import_source: { label: "Copying game files" },
    discover_sources: { label: "Searching for game files" },
    update_catalog: { label: "Updating port catalog" },
    "check installed": { label: "Checking for updates" },
    check_installed: { label: "Checking for updates" },
    reconcile_installed: { label: "Applying update settings" },
  };
  const selected = presentations[value];
  const presentation: Omit<OperationPresentation, "indeterminate"> =
    Object.hasOwn(presentations, value) && selected ? selected : { label: "Working" };
  return {
    ...presentation,
    indeterminate: "Progress total not yet known.",
  };
}

function progressDetail(completed: number, total: number, unit: ProgressUnit | undefined) {
  const t = initializeLocalization().t;
  if (unit === "bytes")
    return t("progressBytes", {
      ns: "counts",
      completed: formatBytes(completed),
      total: formatBytes(total),
    });
  if (unit === "ports") return t("progressPorts", { ns: "counts", count: total, completed });
  if (unit === "items") return t("progressItems", { ns: "counts", count: total, completed });
  return t("progressCount", { ns: "counts", completed, total });
}

export type View = "library" | "catalog" | "updates" | "settings";
export type DetailDestination = "updates" | "saves" | "files" | "manage" | "artwork";
export type Filter = "all" | "ready" | "setup" | "stable" | "beta" | "rolling";
export type CatalogSort =
  | "catalog"
  | "name"
  | "name-desc"
  | "recent"
  | "installed-first"
  | "github-stars";
export type PortReadiness =
  | "available"
  | "ready"
  | "source"
  | "bios"
  | "setup"
  | "staged"
  | "runtime"
  | "repair"
  | "unknown"
  | "blocked";

export interface LibraryOverview {
  installed: number;
  ready: number;
  needsSetup: number;
  staged: number;
}

export interface RecentPort {
  port: CatalogEntry;
  status: PortStatus;
}

export interface SourceRequirement {
  profile: SourceProfile;
  requiredBy: Array<{
    portId: string;
    portName: string;
    role: "Game files" | "BIOS";
  }>;
}

type MachinePlatform = CatalogBrowsingSnapshot["host_platform"];
const platformLabels: Record<MachinePlatform, string> = {
  "windows-x86-64": "Windows",
  "linux-x86-64": "Linux",
  "macos-x86-64": "macOS Intel",
  "macos-aarch64": "Apple silicon",
};

export const machinePlatforms = Object.keys(platformLabels) as MachinePlatform[];

export function platformLabel(value: string) {
  const label = Object.hasOwn(platformLabels, value)
    ? platformLabels[value as MachinePlatform]
    : undefined;
  return label ?? "Unknown platform";
}

export const installationMethodLabels: Record<
  NonNullable<PortDefinition["presentation"]>["installation_method"],
  string
> = {
  "portable-package": "Download and install",
  "portable-recompilation": "Portable native recompilation",
  "staged-game-files": "Prepared game files beside the port",
  "referenced-disc": "Original disc referenced at launch",
  "generated-game-data": "Generated game data",
  "upstream-setup": "Managed upstream setup",
  "managed-recompilation": "Managed native recompilation",
  "user-prepared-runtime": "Use an installation you set up yourself",
};

export function installationMethodLabel(port: CatalogEntry) {
  if (port.release && usesUserSelectedRuntime({ release: port.release }))
    return "Your existing installation";
  const method = port.presentation?.installation_method;
  return method && Object.hasOwn(installationMethodLabels, method)
    ? installationMethodLabels[method]
    : "Unavailable in this catalog";
}

const channelLabels: Record<string, string> = {
  stable: "Stable",
  beta: "Preview",
  rolling: "Rolling",
};

export function releaseChannelPresentation(value: string) {
  const known = Object.hasOwn(channelLabels, value);
  return {
    known,
    label: (known ? channelLabels[value] : undefined) ?? "Unknown channel",
    tone: known ? value : "unknown",
  };
}

export function indexStatuses(statuses: PortStatus[]) {
  return new Map(statuses.map((status) => [status.port_id, status]));
}

export function filterOptions(view: View): Filter[] {
  return view === "library" ? ["all", "ready", "setup"] : ["all", "stable", "beta", "rolling"];
}

export function portReadiness(status: PortStatus | undefined): PortReadiness {
  if (!status?.active && !status?.external_runtime) return "available";
  const assessment = status.readiness;
  if (!assessment || typeof assessment.launchable !== "boolean") return "unknown";
  if (assessment.blockers.includes("invalid_installation")) return "repair";
  const sourceMissing = assessment.blockers.some((blocker) => SOURCE_BLOCKERS.includes(blocker));
  const biosMissing = assessment.blockers.some((blocker) => BIOS_BLOCKERS.includes(blocker));
  if (sourceMissing && biosMissing) return "setup";
  if (sourceMissing) return "source";
  if (biosMissing) return "bios";
  if (assessment.blockers.includes("missing_runtime")) return "runtime";
  if (assessment.pending_setup) return "setup";
  if (!assessment.launchable || portActionPresentation(status, "launch").blocked) return "blocked";
  if (status.staged) return "staged";
  return "ready";
}

/** Presentation only. Core still owns whether a launch is permitted. */
export function continueActionPresentation(
  port: CatalogEntry,
  status: PortStatus | undefined,
  blocked: boolean,
) {
  const launchable =
    (!port.listing || listingActionAssessment(port.listingStatus, "launch").allowed) &&
    !port.pendingSetup &&
    status?.readiness?.launchable === true &&
    status.readiness.blockers.length === 0 &&
    !blocked;
  const trial = hasUnconfirmedLaunchInput(status, port);
  const previouslyPlayed = (status?.successful_launches ?? 0) > 0;
  const label = launchable
    ? status?.readiness?.pending_setup
      ? "Launch to finish setup"
      : trial
        ? "Try launch"
        : previouslyPlayed
          ? "Continue playing"
          : "Play"
    : "Review launch";
  return { launchable, trial, previouslyPlayed, label };
}

export function hasUnconfirmedLaunchInput(status: PortStatus | undefined, port?: CatalogEntry) {
  if (status?.external_runtime?.user_selected) return false;
  const readiness = status?.readiness;
  return (["source", "bios"] as const).some((role) => {
    const required = role === "source" ? port?.source_profile : port?.bios_source_profile;
    if (!required && readiness?.[role] == null) return false;
    const assessment =
      role === "source" ? readiness?.source_assessment : readiness?.bios_assessment;
    return (
      assessment?.health !== "current" ||
      assessment.classification.state !== "recognized" ||
      assessment.contract.state !== "supported" ||
      assessment.admission.state !== "admitted" ||
      assessment.admission.mode !== "exact_identity"
    );
  });
}

export const SOURCE_BLOCKERS: ReadinessBlocker[] = [
  "missing_source",
  "unreadable_source",
  "changed_source",
  "incompatible_source",
];
export const BIOS_BLOCKERS: ReadinessBlocker[] = [
  "missing_bios",
  "unreadable_bios",
  "changed_bios",
  "incompatible_bios",
];

export function summarizeLibrary(
  ports: CatalogEntry[],
  statuses: Map<string, PortStatus>,
): LibraryOverview {
  const installed = ports.filter((port) => {
    const status = statuses.get(port.id);
    return status?.active || status?.external_runtime || port.pendingSetup;
  });
  const states = installed.map((port) =>
    port.pendingSetup ? "setup" : portReadiness(statuses.get(port.id)),
  );
  return {
    installed: installed.length,
    ready: states.filter((state) => state === "ready" || state === "staged").length,
    needsSetup: states.filter(needsAttention).length,
    staged: states.filter((state) => state === "staged").length,
  };
}

/**
 * Whether Play can start without first showing the game: Core reports the
 * installed game launchable, with no blocker and no pending setup. The launch
 * itself still rechecks everything.
 */
export function directlyPlayable(
  port: CatalogEntry,
  status: PortStatus | undefined,
): status is PortStatus {
  return Boolean(
    (status?.active || status?.external_runtime) &&
    !port.pendingSetup &&
    status.readiness?.launchable === true &&
    status.readiness.blockers.length === 0 &&
    !portActionPresentation(status, "launch").blocked,
  );
}

export function mostRecentPort(
  ports: CatalogEntry[],
  statuses: Map<string, PortStatus>,
): RecentPort | undefined {
  return ports.reduce<RecentPort | undefined>((recent, port) => {
    const status = statuses.get(port.id);
    if (!directlyPlayable(port, status) || !status.last_launched_at) return recent;
    if (!recent || status.last_launched_at > (recent.status.last_launched_at ?? 0))
      return { port, status };
    return recent;
  }, undefined);
}

export function currentUpdateSnapshot(status: PortStatus | undefined): UpdateSnapshot | undefined {
  const snapshot = status?.last_update_check;
  if (!status?.active || !snapshot) return undefined;
  if (snapshot.check.channel !== status.channel) return undefined;
  if (snapshot.check.installed_version !== status.active.version) return undefined;
  if (snapshot.check.installed_artifact?.sha256 !== status.active.artifact.sha256) return undefined;
  if (
    JSON.stringify(snapshot.check.installed_runtime ?? null) !==
    JSON.stringify(status.active.runtime ?? null)
  )
    return undefined;
  return snapshot;
}

export function requiredSourceNeeds(
  ports: PortDefinition[],
  profiles: SourceProfile[],
  statuses: Map<string, PortStatus>,
  sources: SourceRecord[],
): SourceRequirement[] {
  const profilesById = new Map(profiles.map((profile) => [profile.id, profile]));
  const registered = new Set(sources.map((source) => source.profile_id));
  const requirements = new Map<string, SourceRequirement>();
  for (const port of ports.filter((candidate) => {
    const status = statuses.get(candidate.id);
    return status?.active || (status?.external_runtime && !status.external_runtime.user_selected);
  })) {
    addSourceNeed(requirements, profilesById, registered, port, port.source_profile, "Game files");
    addSourceNeed(requirements, profilesById, registered, port, port.bios_source_profile, "BIOS");
  }
  return [...requirements.values()].sort((left, right) =>
    left.profile.label.localeCompare(right.profile.label),
  );
}

function addSourceNeed(
  requirements: Map<string, SourceRequirement>,
  profiles: ReadonlyMap<string, SourceProfile>,
  registered: ReadonlySet<string>,
  port: PortDefinition,
  profileId: string | null | undefined,
  role: "Game files" | "BIOS",
) {
  if (!profileId || registered.has(profileId)) return;
  const profile = profiles.get(profileId);
  if (!profile) return;
  const requirement = requirements.get(profileId) ?? {
    profile,
    requiredBy: [],
  };
  requirement.requiredBy.push({ portId: port.id, portName: gameIdentityLabel(port), role });
  requirements.set(profileId, requirement);
}

const gameNameCollator = new Intl.Collator("en", { sensitivity: "base" });

export function filterPorts(
  ports: CatalogEntry[],
  statuses: Map<string, PortStatus>,
  view: View,
  filter: Filter | CatalogQuery,
  query: string,
  catalogSort: CatalogSort = "catalog",
  context: CatalogQueryContext = {},
  now = Date.now(),
) {
  const selectedStatuses =
    typeof filter !== "string" && context.library ? context.library.statuses : statuses;
  const legacyFilter = typeof filter === "string" ? filter : "all";
  const structuredQuery =
    typeof filter !== "string"
      ? filter
      : {
          version: 1,
          channels: ["stable", "beta", "rolling"].includes(filter) ? [filter] : [],
        };
  const candidates = ports.filter(
    (port) =>
      visibleInView(port, selectedStatuses, view) &&
      matchesFilter(selectedStatuses.get(port.id), legacyFilter, Boolean(port.pendingSetup)),
  );
  const { ports: matching } = evaluateCatalogQuery(
    candidates,
    structuredQuery,
    { ...context, catalogUniverse: context.catalogUniverse ?? ports },
    { includeFacetCounts: false },
  );
  const visible = searchCatalogPorts(matching, query);
  if (
    (view !== "catalog" && view !== "library") ||
    (catalogSort === "catalog" && !context.devicePlatform)
  )
    return visible;
  return visible
    .map((port, index) => ({
      port,
      index,
      rank:
        catalogSort === "catalog"
          ? catalogRank(port, selectedStatuses.get(port.id), context.devicePlatform, now)
          : 0,
    }))
    .sort((left, right) => {
      const comparison =
        catalogSort === "catalog"
          ? left.rank - right.rank
          : catalogSort === "name" || catalogSort === "name-desc"
            ? (catalogSort === "name-desc" ? -1 : 1) *
              gameNameCollator.compare(gameTitle(left.port), gameTitle(right.port))
            : catalogSort === "github-stars"
              ? compareProjectStars(left.port, right.port, now)
              : catalogSort === "recent"
                ? (selectedStatuses.get(right.port.id)?.last_launched_at ?? 0) -
                    (selectedStatuses.get(left.port.id)?.last_launched_at ?? 0) ||
                  // Never-played games follow by title rather than catalog position.
                  gameNameCollator.compare(gameTitle(left.port), gameTitle(right.port))
                : Number(
                    Boolean(
                      selectedStatuses.get(right.port.id)?.active ||
                      selectedStatuses.get(right.port.id)?.external_runtime,
                    ),
                  ) -
                  Number(
                    Boolean(
                      selectedStatuses.get(left.port.id)?.active ||
                      selectedStatuses.get(left.port.id)?.external_runtime,
                    ),
                  );
      return comparison || left.index - right.index;
    })
    .map(({ port }) => port);
}

function catalogRank(
  port: CatalogEntry,
  status: PortStatus | undefined,
  platform: string | undefined,
  now: number,
) {
  if (status?.active || status?.external_runtime || port.pendingSetup) return 0;
  if (port.release && !portActionPresentation(status, "install").blocked) return 1;
  const assessment = port.listing ? assessListingAvailability(port.listing, now) : undefined;
  const observed = assessment?.observedPlatforms ?? [];
  if (observed.some((candidate) => candidate === platform)) return 2;
  const authoredAvailability = assessment?.availability;
  if (authoredAvailability === "unavailable" || authoredAvailability === "source-only") return 5;
  const authored = availablePlatforms(port);
  if (authored.some((candidate) => candidate === platform)) return 2;
  return authored.length ? 4 : 3;
}

function visibleInView(port: CatalogEntry, statuses: ReadonlyMap<string, PortStatus>, view: View) {
  const status = statuses.get(port.id);
  return (
    view !== "library" ||
    Boolean(
      status?.active || status?.external_runtime || port.pendingSetup || isSavedLibraryEntry(port),
    )
  );
}

/** An explicit add-only Library entry. It is not an installation and never counts as one. */
function isSavedLibraryEntry(port: CatalogEntry) {
  return Boolean(port.listingStatus?.library_membership);
}

function needsAttention(readiness: PortReadiness) {
  return readiness !== "available" && readiness !== "ready" && readiness !== "staged";
}

function matchesFilter(status: PortStatus | undefined, filter: Filter, pendingSetup = false) {
  if (pendingSetup) return filter !== "ready";
  const readiness = portReadiness(status);
  if (filter === "ready") return readiness === "ready" || readiness === "staged";
  if (filter === "setup") return needsAttention(readiness);
  return true;
}

export function searchCatalogPorts(ports: CatalogEntry[], query: string) {
  const normalizedQuery = normalizeGameSearchText(query.trim());
  return normalizedQuery
    ? ports.filter((port) => searchableText(port).includes(normalizedQuery))
    : ports;
}

function searchableText(port: CatalogEntry) {
  const platforms = availablePlatforms(port);
  const installationMethod = port.presentation?.installation_method
    ? installationMethodLabel(port)
    : "";
  return normalizeGameSearchText(
    `${gameTitle(port)} ${port.name} ${port.presentation?.variant_label ?? ""} ${port.summary} ${port.id} ${installationMethod} ${platforms.join(" ")} ${platforms.map(platformLabel).join(" ")}`,
  );
}

export function errorText(error: unknown) {
  const presentation = failurePresentation(error);
  if (presentation) return presentation.summary;
  if (typeof error === "object" && error && "message" in error)
    return String((error as DesktopError).message);
  return String(error);
}

/** Display accepts future outcome names without asserting a known mutation result. */
export type FailureDisplay = {
  [Key in keyof DesktopError["presentation"]]: Key extends "mutation_state"
    ? string
    : DesktopError["presentation"][Key];
};

export function failurePresentation(error: unknown): FailureDisplay | undefined {
  if (typeof error !== "object" || !error || !("presentation" in error)) return undefined;
  const value = error.presentation as Partial<DesktopError["presentation"]> | null;
  if (
    !value ||
    typeof value.summary !== "string" ||
    typeof value.technical_message !== "string" ||
    !value.technical_context ||
    !Array.isArray(value.recovery_actions)
  )
    return undefined;
  return {
    ...value,
    tone: value.tone === "neutral" ? "neutral" : "error",
    mutation_state: typeof value.mutation_state === "string" ? value.mutation_state : "unknown",
  } as FailureDisplay;
}

/** Read-only navigation within the current workspace, never recovery permission. */
export function preparationRecoveryPort(
  error: unknown,
  ports: readonly PortDefinition[],
  statuses: readonly PortStatus[],
): string | undefined {
  const presentation = failurePresentation(error);
  const target: unknown = presentation?.recovery_target;
  if (
    !presentation?.recovery_actions.includes("review_preparation") ||
    !target ||
    typeof target !== "object" ||
    Array.isArray(target) ||
    !("kind" in target) ||
    target.kind !== "preparation" ||
    !("port_id" in target) ||
    typeof target.port_id !== "string" ||
    !/^[a-z0-9-]+$/.test(target.port_id)
  )
    return undefined;
  const id = target.port_id;
  return ports.filter((port) => port.id === id).length === 1 &&
    statuses.filter((status) => status.port_id === id).length === 1
    ? id
    : undefined;
}

export function isCancellation(error: unknown) {
  return (
    typeof error === "object" && error !== null && "code" in error && error.code === "cancelled"
  );
}

/** Core refused a workspace read because the library changed while it was being
 * assembled. Core keeps refusing inconsistent data; the caller may read again. */
export function isRetryableStaleSnapshot(error: unknown) {
  if (typeof error !== "object" || error === null || !("details" in error)) return false;
  const details = error.details;
  return (
    typeof details === "object" &&
    details !== null &&
    "workspace_snapshot_stale" in details &&
    details.workspace_snapshot_stale === "true" &&
    "retryable" in details &&
    details.retryable === "true"
  );
}

export function formatBytes(bytes: number) {
  if (!Number.isSafeInteger(bytes) || bytes < 0) return "Size unknown";
  if (bytes === 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
  const unit = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const value = bytes / 1024 ** unit;
  return `${value >= 100 || unit === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[unit]}`;
}
/** Core catalog validation requires an offered channel and platform. Reject a
 * malformed projection instead of inventing a selection at the UI boundary. */
export function defaultReleaseChannel(port: PortDefinition) {
  const channel = port.channels[0];
  if (channel === undefined) throw new Error(`Port ${port.id} has no release channels`);
  return channel;
}

export function defaultPortPlatform(port: PortDefinition) {
  const platform = port.platforms[0];
  if (platform === undefined) throw new Error(`Port ${port.id} has no platforms`);
  return platform;
}
