import {
  isFrameworkForkNetworkKey,
  validateFrameworkForkProgress,
} from "./discovery-framework-forks.mts";
import type {
  FrameworkForkNetworkKey,
  FrameworkForkProgress,
} from "./discovery-framework-forks.mts";
import { isRecord } from "./runtime-values.mts";
import { orderedJsonSha256 } from "./json-values.mts";
import { externalRepository } from "./discovery-claims.mts";
import { discoveryCheckpointBytes, investigationWindow } from "./discovery-checkpoint.mts";
import { ecosystemSearchFamilies, parseRecompManifest } from "./discovery-ecosystems.mts";
import type { RecompManifest } from "./discovery-ecosystems.mts";
import {
  externalHintRetryDays,
  isExternalListId,
  parseExternalLeadState,
} from "./discovery-external-lists.mts";
import type { ExternalLeadState } from "./discovery-external-lists.mts";

// Collection cache only: provider identities and research continuations, never planning fields.
const families = [
  { id: "new-recompiled", terms: "recompiled in:name,description", clock: "created" },
  { id: "new-recomp", terms: "recomp in:name,description", clock: "created" },
  {
    id: "changed-recompilation",
    terms: "recompilation in:name,description",
    clock: "pushed",
  },
  { id: "changed-native-port", terms: '"native port" in:name,description', clock: "pushed" },
  ...ecosystemSearchFamilies,
] as const;
export const leadSearchFamilyCount = families.length;
export const leadFamilyIds: readonly string[] = families.map((family) => family.id);
export const advanceLeadFamily = (index: number) => (index + 1) % leadSearchFamilyCount;
export const leadPageSize = 50;
export interface LeadSlice {
  since: string;
  until: string;
  page: number;
  seen: number[];
  total?: number;
  completed_at?: string;
  capped?: true;
  remaining?: { since: string; until: string }[];
  window_until?: string;
  restart_reason?: string;
  terms?: string;
}
export interface DiscoveryLead {
  id: number;
  repository: string;
  url: string;
  description: string;
  revision: string;
  observed_at: string;
  evidence: string;
  status: "pending" | "researched" | "held" | "no-change" | "canonical";
  research?: { evidence_id: string; file: string; material: string };
  disposition?: { reason: string; resume: string };
  checked_at?: string;
  aliases?: string[];
  created_at?: string;
  manifest?: RecompManifest;
  search_families?: string[];
  /** Curated community lists that named this repository; provenance only. */
  external_lists?: string[];
  framework_forks?: FrameworkForkNetworkKey[];
  external_change?: { fingerprint: string; observed_at: string };
  release_hint?: {
    assets_observed: boolean;
    observed_at: string;
    evidence: string;
    desktop_release?: DesktopReleaseHint;
  };
  /** A failed read is a retry clock, not evidence that packages are absent. */
  release_probe?: { attempted_at: string; outcome: "unavailable" | "invalid-response" };
}

interface DesktopReleaseHint {
  format_version: 1;
  project_url: string;
  release_id: number;
  response_sha256: string;
}

/** Keep the compact, repository-bound part of a complete sampled response.
 * This is evidence to revisit a listing candidate, never package qualification.
 */
export function observedLeadReleases(value: unknown, projectUrl: string) {
  if (!Array.isArray(value)) throw new Error("Malformed lead release hints");
  const project = externalRepository(projectUrl);
  let assetsObserved = false;
  let releaseId: number | undefined;
  for (const release of value as unknown[]) {
    if (!isRecord(release) || typeof release.draft !== "boolean" || !Array.isArray(release.assets))
      throw new Error("Malformed release record");
    for (const asset of release.assets as unknown[]) {
      if (!isRecord(asset) || typeof asset.state !== "string" || typeof asset.name !== "string")
        throw new Error("Malformed release asset");
      if (
        release.draft ||
        asset.state !== "uploaded" ||
        !/\.(?:zip|tar\.gz|AppImage|exe|msi|dmg)$/iu.test(asset.name)
      )
        continue;
      assetsObserved = true;
      if (
        releaseId === undefined &&
        project?.host === "github" &&
        typeof release.html_url === "string" &&
        externalRepository(release.html_url)?.key === project.key &&
        typeof release.id === "number" &&
        Number.isSafeInteger(release.id) &&
        release.id > 0
      )
        releaseId = release.id;
    }
  }
  const desktopRelease: DesktopReleaseHint | undefined =
    project && releaseId !== undefined
      ? {
          format_version: 1,
          project_url: project.key,
          release_id: releaseId,
          response_sha256: orderedJsonSha256(value),
        }
      : undefined;
  return {
    assets_observed: assetsObserved,
    ...(desktopRelease ? { desktop_release: desktopRelease } : {}),
  };
}
export interface LeadBackfill {
  slice: LeadSlice;
  /** When the current sweep started; a sweep ends when its window reaches the epoch. */
  sweep_started_at: string;
  sweeps_completed: number;
  /** The run that finished the last sweep; the next repair sweep starts in a later run. */
  finished_run?: string;
  /**
   * The current window's original start. Halving moves the slice through its
   * pieces, so the next window steps back from here, not from the last piece.
   */
  window_since?: string;
}
export interface LeadState {
  format: 1;
  next_family: number;
  slices: Record<string, LeadSlice>;
  records: Record<string, DiscoveryLead>;
  retired_slices?: Record<string, LeadSlice>;
  /**
   * Historical backfill per search family: a window moving backward from where
   * forward coverage starts to GitHub's launch, then starting again from the top
   * as a repair sweep. Unattended collection only.
   */
  backfill?: Record<string, LeadBackfill>;
  /** Next family the backfill visits, round robin. */
  backfill_next?: number;
  external?: ExternalLeadState;
  framework_forks?: Partial<Record<FrameworkForkNetworkKey, FrameworkForkProgress>>;
}
let leadStateEnvelope = discoveryCheckpointBytes;
/**
 * Replace the retained lead byte envelope. The interactive runner keeps the
 * default, which also bounds its local journal files; unattended collection,
 * whose records live in database rows, uses the runner's physical memory.
 * Returns a function that restores the previous envelope.
 */
export function replaceLeadStateEnvelope(bytes: number) {
  if (!Number.isSafeInteger(bytes) || bytes <= 0) throw new Error("Invalid lead envelope");
  const prior = leadStateEnvelope;
  leadStateEnvelope = bytes;
  return () => {
    leadStateEnvelope = prior;
  };
}
function boundLeadState<T>(value: T): T {
  if (Buffer.byteLength(JSON.stringify(value)) > leadStateEnvelope)
    throw new Error("Retained lead byte envelope exceeded; preserve prior continuation");
  return value;
}
const clock = (v: unknown): v is string => typeof v === "string" && Number.isFinite(Date.parse(v));
function validSlice(raw: unknown): boolean {
  return !(
    !isRecord(raw) ||
    !clock(raw.since) ||
    !clock(raw.until) ||
    Date.parse(raw.since) > Date.parse(raw.until) ||
    !Number.isSafeInteger(raw.page) ||
    Number(raw.page) < 1 ||
    Number(raw.page) > 21 ||
    !Array.isArray(raw.seen) ||
    !raw.seen.every((n) => Number.isSafeInteger(n) && Number(n) > 0) ||
    new Set(raw.seen).size !== raw.seen.length ||
    (raw.completed_at !== undefined && !clock(raw.completed_at)) ||
    (raw.capped !== undefined && raw.capped !== true) ||
    (raw.remaining !== undefined &&
      (!Array.isArray(raw.remaining) ||
        raw.remaining.length > 64 ||
        !raw.remaining.every(
          (r) => isRecord(r) && clock(r.since) && clock(r.until) && r.since <= r.until,
        ))) ||
    (raw.window_until !== undefined && !clock(raw.window_until)) ||
    (raw.restart_reason !== undefined && typeof raw.restart_reason !== "string") ||
    (raw.terms !== undefined && typeof raw.terms !== "string") ||
    (raw.total !== undefined && (!Number.isSafeInteger(raw.total) || Number(raw.total) < 0))
  );
}
export function parseLeadState(value: unknown): LeadState {
  if (value === undefined) return { format: 1, next_family: 0, slices: {}, records: {} };
  if (
    !isRecord(value) ||
    value.format !== 1 ||
    Buffer.byteLength(JSON.stringify(value)) > leadStateEnvelope ||
    !isRecord(value.slices) ||
    !isRecord(value.records) ||
    !Number.isSafeInteger(value.next_family) ||
    Number(value.next_family) < 0 ||
    Number(value.next_family) >= families.length
  )
    throw new Error("Invalid retained lead collection state");
  if (value.retired_slices !== undefined && !isRecord(value.retired_slices))
    throw new Error("Invalid retired lead slices");
  parseExternalLeadState(value.external);
  validateFrameworkForkProgress(value.framework_forks);
  for (const [id, raw] of [
    ...Object.entries(value.slices),
    ...Object.entries(value.retired_slices ?? {}),
  ]) {
    if (!families.some((f) => f.id === id) || !validSlice(raw))
      throw new Error("Invalid retained lead search slice");
  }
  if (
    value.backfill_next !== undefined &&
    (!Number.isSafeInteger(value.backfill_next) ||
      Number(value.backfill_next) < 0 ||
      Number(value.backfill_next) >= families.length)
  )
    throw new Error("Invalid retained backfill rotation");
  if (value.backfill !== undefined) {
    if (!isRecord(value.backfill)) throw new Error("Invalid retained backfill");
    for (const [id, raw] of Object.entries(value.backfill))
      if (
        !families.some((f) => f.id === id) ||
        !isRecord(raw) ||
        !validSlice(raw.slice) ||
        !clock(raw.sweep_started_at) ||
        (raw.finished_run !== undefined && !clock(raw.finished_run)) ||
        (raw.window_since !== undefined && !clock(raw.window_since)) ||
        !Number.isSafeInteger(raw.sweeps_completed) ||
        Number(raw.sweeps_completed) < 0
      )
        throw new Error("Invalid retained backfill window");
  }
  for (const [id, raw] of Object.entries(value.records)) {
    if (
      !isRecord(raw) ||
      !Number.isSafeInteger(raw.id) ||
      Number(raw.id) <= 0 ||
      id !== String(raw.id) ||
      typeof raw.repository !== "string" ||
      !/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/u.test(raw.repository) ||
      raw.url !== `https://github.com/${raw.repository}` ||
      typeof raw.description !== "string" ||
      !clock(raw.observed_at) ||
      typeof raw.evidence !== "string" ||
      typeof raw.revision !== "string" ||
      !["pending", "researched", "held", "no-change", "canonical"].includes(String(raw.status))
    )
      throw new Error("Invalid retained lead identity");
    if (
      raw.external_change !== undefined &&
      (!isRecord(raw.external_change) ||
        typeof raw.external_change.fingerprint !== "string" ||
        !/^[a-f0-9]{64}$/u.test(raw.external_change.fingerprint) ||
        !clock(raw.external_change.observed_at))
    )
      throw new Error("Invalid external lead change");
    if (raw.created_at !== undefined && !clock(raw.created_at))
      throw new Error("Invalid retained repository creation clock");
    if (
      raw.search_families !== undefined &&
      (!Array.isArray(raw.search_families) ||
        raw.search_families.length > families.length ||
        !raw.search_families.every((id) => families.some((family) => family.id === id)))
    )
      throw new Error("Invalid retained ecosystem search families");
    if (
      raw.external_lists !== undefined &&
      (!Array.isArray(raw.external_lists) ||
        !raw.external_lists.every(isExternalListId) ||
        new Set(raw.external_lists).size !== raw.external_lists.length)
    )
      throw new Error("Invalid retained external list provenance");
    if (
      raw.framework_forks !== undefined &&
      (!Array.isArray(raw.framework_forks) ||
        !raw.framework_forks.every(isFrameworkForkNetworkKey) ||
        new Set(raw.framework_forks).size !== raw.framework_forks.length)
    )
      throw new Error("Invalid retained framework fork provenance");
    if (
      raw.aliases !== undefined &&
      (!Array.isArray(raw.aliases) ||
        raw.aliases.length > 64 ||
        !raw.aliases.every(
          (a) => typeof a === "string" && /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/u.test(a),
        ))
    )
      throw new Error("Invalid retained repository aliases");
    if (raw.manifest !== undefined) {
      if (!isRecord(raw.manifest)) throw new Error("Invalid retained primary manifest");
      const manifest = raw.manifest;
      if (
        !["systems", "types", "toolchains", "targets"].every((key) => Array.isArray(manifest[key]))
      )
        throw new Error("Retained primary manifest requires normalized lists");
      if (raw.manifest.original !== undefined && !Array.isArray(raw.manifest.original))
        throw new Error("Retained primary manifest requires normalized source releases");
      parseRecompManifest({
        ...raw.manifest,
        system: raw.manifest.systems,
        type: raw.manifest.types,
        toolchain: raw.manifest.toolchains,
      });
    }
    if (
      raw.research !== undefined &&
      (!isRecord(raw.research) ||
        typeof raw.research.evidence_id !== "string" ||
        typeof raw.research.file !== "string" ||
        typeof raw.research.material !== "string")
    )
      throw new Error("Invalid retained lead research");
    if (
      raw.disposition !== undefined &&
      (!isRecord(raw.disposition) ||
        typeof raw.disposition.reason !== "string" ||
        typeof raw.disposition.resume !== "string")
    )
      throw new Error("Invalid retained lead disposition");
    if (raw.checked_at !== undefined && !clock(raw.checked_at))
      throw new Error("Invalid lead research clock");
    if (
      raw.release_hint !== undefined &&
      (!isRecord(raw.release_hint) ||
        typeof raw.release_hint.assets_observed !== "boolean" ||
        !clock(raw.release_hint.observed_at) ||
        typeof raw.release_hint.evidence !== "string")
    )
      throw new Error("Invalid lead release hint");
    if (isRecord(raw.release_hint) && raw.release_hint.desktop_release !== undefined) {
      const release = raw.release_hint.desktop_release;
      if (
        raw.release_hint.assets_observed !== true ||
        !isRecord(release) ||
        release.format_version !== 1 ||
        typeof release.project_url !== "string" ||
        !/^https:\/\/github\.com\//u.test(release.project_url) ||
        externalRepository(release.project_url)?.key !== release.project_url ||
        typeof release.release_id !== "number" ||
        !Number.isSafeInteger(release.release_id) ||
        release.release_id <= 0 ||
        typeof release.response_sha256 !== "string" ||
        !/^[a-f0-9]{64}$/u.test(release.response_sha256)
      )
        throw new Error("Invalid retained desktop release hint");
    }
    if (
      raw.release_probe !== undefined &&
      (!isRecord(raw.release_probe) ||
        !clock(raw.release_probe.attempted_at) ||
        !["unavailable", "invalid-response"].includes(String(raw.release_probe.outcome)))
    )
      throw new Error("Invalid lead release probe");
  }
  return structuredClone(value) as unknown as LeadState;
}
export class LeadSearchChanged extends Error {}
export function restartLeadSlice(
  state: LeadState,
  plan: ReturnType<typeof nextLeadPage>,
  reason: string,
) {
  const next = structuredClone(state);
  if (plan.retired)
    next.retired_slices = {
      ...next.retired_slices,
      [plan.family]: structuredClone(state.slices[plan.family]!),
    };
  next.slices[plan.family] = { ...plan.slice, page: 1, seen: [], restart_reason: reason };
  delete next.slices[plan.family]!.total;
  return boundLeadState(next);
}
/**
 * Rows a search page returns at a path a different retained lead ID holds.
 * Refused pages leave them out; this names them so the run can record them.
 */
export function leadPathConflicts(state: LeadState, rows: unknown) {
  const paths = new Map<string, number>();
  for (const lead of Object.values(state.records))
    paths.set(lead.repository.toLowerCase(), lead.id);
  if (!Array.isArray(rows)) return [];
  return (rows as unknown[]).flatMap((row) => {
    if (!isRecord(row) || !Number.isSafeInteger(row.id) || typeof row.full_name !== "string")
      return [];
    const retained = paths.get(row.full_name.toLowerCase());
    return retained !== undefined && retained !== Number(row.id)
      ? [{ id: Number(row.id), repository: row.full_name, retained_id: retained }]
      : [];
  });
}
/**
 * Retains repository search or resolution results as leads. A row whose path a
 * different retained repository ID still holds (a renamed repository's path
 * reused by another) throws for a single identity resolution, which records the
 * conflict on its hint. Search and backfill pages pass `"refuse"`: that row is
 * left out and the rest of the page is kept, so one reused path cannot fail a
 * whole run; the caller records it (`leadPathConflicts`). The retained lead
 * moves to its new path only if its own ID is observed again.
 */
export function retainLeadResults(
  state: LeadState,
  rows: unknown[],
  observedAt: string,
  evidence: string,
  family?: string,
  pathConflicts: "throw" | "refuse" = "throw",
): LeadState {
  if (family !== undefined && !families.some((v) => v.id === family))
    throw new Error("Unknown discovery search family");
  const next = structuredClone(state);
  const ids = new Set<number>();
  const paths = new Map<string, number>();
  for (const lead of Object.values(next.records)) {
    const key = lead.repository.toLowerCase();
    if (paths.has(key) && paths.get(key) !== lead.id)
      throw new Error("Lead repository identity changed");
    paths.set(key, lead.id);
  }
  for (const raw of rows) {
    if (
      !isRecord(raw) ||
      !Number.isSafeInteger(raw.id) ||
      Number(raw.id) <= 0 ||
      typeof raw.full_name !== "string" ||
      !/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/u.test(raw.full_name) ||
      raw.html_url !== `https://github.com/${raw.full_name}` ||
      ids.has(Number(raw.id))
    )
      throw new Error("Duplicate or malformed lead identity; retain prior continuation");
    if (raw.created_at !== undefined && !clock(raw.created_at))
      throw new Error("Invalid provider repository creation clock");
    const id = Number(raw.id);
    const repository = raw.full_name;
    ids.add(id);
    const old = next.records[String(id)];
    // GitHub's immutable numeric identity binds transfers and renames. Requeue the
    // primary review while keeping one lead and its dated historical locations.
    const relocated = old && old.repository !== raw.full_name;
    const path = repository.toLowerCase(),
      previousId = paths.get(path);
    if (previousId !== undefined && previousId !== id) {
      if (pathConflicts === "refuse") continue;
      throw new Error("Lead repository identity changed");
    }
    if (relocated) paths.delete(old.repository.toLowerCase());
    paths.set(path, id);
    const revision = `${typeof raw.pushed_at === "string" ? raw.pushed_at : "unknown"}:${typeof raw.description === "string" ? raw.description : ""}`;
    const due =
      old?.checked_at && Date.parse(observedAt) - Date.parse(old.checked_at) >= 7 * 86400000;
    next.records[String(id)] =
      old?.revision === revision && !due && !relocated
        ? old
        : {
            id,
            repository: raw.full_name,
            url: String(raw.html_url),
            description: typeof raw.description === "string" ? raw.description : "",
            revision,
            observed_at: observedAt,
            evidence,
            status: "pending",
            ...(typeof raw.created_at === "string" && clock(raw.created_at)
              ? { created_at: raw.created_at }
              : {}),
            ...(old?.aliases || relocated
              ? {
                  aliases: [
                    ...new Set([...(old?.aliases ?? []), ...(relocated ? [old.repository] : [])]),
                  ].slice(-64),
                }
              : {}),
            ...(old?.search_families ? { search_families: old.search_families } : {}),
            ...(old?.external_lists ? { external_lists: old.external_lists } : {}),
            ...(old?.framework_forks ? { framework_forks: old.framework_forks } : {}),
            ...(old?.external_change ? { external_change: old.external_change } : {}),
            // Release observations are dated evidence for the immutable repository,
            // not a qualification of its current source revision or location.
            ...(old?.release_hint ? { release_hint: old.release_hint } : {}),
            ...(old?.release_probe ? { release_probe: old.release_probe } : {}),
          };
    if (family)
      next.records[String(id)]!.search_families = [
        ...new Set([...(next.records[String(id)]!.search_families ?? []), family]),
      ];
  }
  return boundLeadState(next);
}
/** Links hints whose path is a retained lead's current repository, without a network read.
 * Historical aliases are not used: another repository can reuse an old path.
 */
export function linkExternalHints(state: LeadState, observedAt: string): LeadState {
  if (!state.external) return state;
  const next = structuredClone(state);
  const external = next.external!;
  const paths = new Map<string, DiscoveryLead>();
  for (const lead of Object.values(next.records)) paths.set(lead.repository.toLowerCase(), lead);
  for (const [key, hint] of Object.entries(external.hints)) {
    if (hint.host !== "github") continue;
    const lead = paths.get(key.slice(19));
    if (!lead) continue;
    if (
      hint.source_change &&
      hint.source_change.fingerprint !== lead.external_change?.fingerprint
    ) {
      lead.external_change = hint.source_change;
      lead.status = "pending";
    }
    lead.external_lists = [...new Set([...(lead.external_lists ?? []), ...hint.lists])].sort();
    // The first repository ID linked to this path; a later owner of the path never replaces it.
    hint.bound_id ??=
      hint.resolution?.status === "queued" && hint.resolution.id !== undefined
        ? hint.resolution.id
        : lead.id;
    if (hint.resolution?.status !== "queued" || hint.resolution.id !== lead.id)
      hint.resolution = { status: "queued", id: lead.id, checked_at: observedAt };
  }
  return boundLeadState(next);
}
/** One primary metadata outcome for a curated-list hint. `unavailable` covers
 * not-found, gone, legally or access-blocked and redirected (renamed/transferred)
 * paths, which need manual research at their new location; `failed` is a
 * per-hint read or metadata failure retried on a short clock.
 */
export type ExternalResolution =
  | { status: "found"; repository: unknown }
  | { status: "unavailable" | "failed"; reason: string };
const retryAt = (observedAt: string, days: number) =>
  new Date(Date.parse(observedAt) + days * 86400000).toISOString();
/** Binds one curated-list hint to its primary immutable GitHub repository ID.
 * The answered repository must be the requested path. A path owned by another
 * retained ID refuses this hint only; the queue is unchanged.
 */
export function resolveExternalHint(
  state: LeadState,
  key: string,
  outcome: ExternalResolution,
  observedAt: string,
  evidence: string,
): LeadState {
  const hint = state.external?.hints[key];
  if (!hint || hint.host !== "github") throw new Error("Unknown external GitHub hint");
  if (!clock(observedAt)) throw new Error("Invalid external resolution clock");
  const refuse = (status: "unavailable" | "conflict" | "failed", reason: string, days: number) => {
    const next = structuredClone(state);
    next.external!.hints[key]!.resolution = {
      status,
      checked_at: observedAt,
      reason,
      retry_at: retryAt(observedAt, days),
    };
    return boundLeadState(next);
  };
  if (outcome.status === "failed")
    return refuse("failed", outcome.reason, externalHintRetryDays.failed);
  if (outcome.status !== "found")
    return refuse("unavailable", outcome.reason, externalHintRetryDays.unavailable);
  const row = outcome.repository;
  if (!isRecord(row) || typeof row.full_name !== "string")
    return refuse("failed", "Malformed repository metadata", externalHintRetryDays.failed);
  if (row.full_name.toLowerCase() !== key.slice(19))
    return refuse(
      "conflict",
      "Primary metadata named a different repository than the listed path",
      externalHintRetryDays.conflict,
    );
  let next: LeadState;
  try {
    next = retainLeadResults(state, [row], observedAt, evidence);
  } catch (error) {
    if (!(error instanceof Error) || !/identity changed/u.test(error.message)) throw error;
    return refuse(
      "conflict",
      "Repository path already belongs to a different retained repository ID",
      externalHintRetryDays.conflict,
    );
  }
  return linkExternalHints(next, observedAt);
}
export function nextLeadPage(state: LeadState, now: string) {
  if (!clock(now)) throw new Error("Invalid lead search clock");
  const family = families[state.next_family]!;
  const includeForks = ecosystemSearchFamilies.some((f) => f.id === family.id);
  // Keep the original four contracts stable; new ecosystem cursors bind fork coverage.
  const sort = "sort" in family ? family.sort : undefined;
  const contract = `${family.terms} [${sort ? `${sort} desc` : "best-match"}]${includeForks ? " [fork:true]" : ""}`;
  const saved = state.slices[family.id];
  const retired = saved !== undefined && saved.terms !== contract;
  const previous = retired ? undefined : saved;
  const slice =
    previous && !previous.completed_at
      ? previous
      : {
          ...investigationWindow(previous?.completed_at, now),
          page: 1,
          seen: [],
          terms: contract,
        };
  return {
    family: family.id,
    slice,
    query: `${family.terms} ${family.clock}:${slice.since}..${slice.until} fork:${includeForks}`,
    sort,
    page: slice.page,
    capped: slice.capped === true,
    current: previous?.completed_at === now,
    retired,
  };
}
/** One search page within a slice: retained results and the slice's next position. */
function acceptSlicePage(
  state: LeadState,
  plan: { family: string; slice: LeadSlice; page: number; capped: boolean },
  response: unknown,
  observedAt: string,
  evidence: string,
) {
  if (
    !clock(observedAt) ||
    !isRecord(response) ||
    response.incomplete_results !== false ||
    !Number.isSafeInteger(response.total_count) ||
    Number(response.total_count) < 0 ||
    !Array.isArray(response.items) ||
    response.items.length > leadPageSize ||
    plan.capped
  )
    throw new Error("Incomplete or malformed lead search page; retain prior continuation");
  const total = Number(response.total_count);
  const slice = structuredClone(plan.slice);
  const next = retainLeadResults(
    state,
    response.items,
    observedAt,
    evidence,
    plan.family,
    "refuse",
  );
  if (slice.total !== undefined && slice.total !== total)
    throw new LeadSearchChanged("Lead search count changed; retain prior continuation");
  const ids = new Set(slice.seen);
  for (const raw of response.items as unknown[]) {
    if (
      !isRecord(raw) ||
      !Number.isSafeInteger(raw.id) ||
      Number(raw.id) <= 0 ||
      typeof raw.full_name !== "string" ||
      !/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/u.test(raw.full_name) ||
      raw.html_url !== `https://github.com/${raw.full_name}`
    )
      throw new Error("Duplicate or malformed lead identity; retain prior continuation");
    if (ids.has(Number(raw.id)))
      throw new LeadSearchChanged("Lead search membership moved across pages");
    const id = Number(raw.id);
    ids.add(id);
  }
  const expected = Math.min(
    leadPageSize,
    Math.max(0, Math.min(total, 1000) - (plan.page - 1) * leadPageSize),
  );
  if (response.items.length !== expected)
    throw new LeadSearchChanged("Lead search page coverage changed");
  slice.seen = [...ids];
  slice.total = total;
  slice.page++;
  if (total > 1000) {
    const mid = Math.floor((Date.parse(slice.since) + Date.parse(slice.until)) / 2);
    if (mid <= Date.parse(slice.since) || (slice.remaining?.length ?? 0) >= 63) slice.capped = true;
    else {
      slice.remaining = [
        { since: new Date(mid + 1).toISOString(), until: slice.until },
        ...(slice.remaining ?? []),
      ];
      slice.window_until ??= slice.until;
      slice.until = new Date(mid).toISOString();
      slice.page = 1;
      slice.seen = [];
      delete slice.total;
    }
  } else if (ids.size === total) {
    const tail = slice.remaining?.shift();
    if (tail) {
      slice.since = tail.since;
      slice.until = tail.until;
      slice.page = 1;
      slice.seen = [];
      delete slice.total;
    } else slice.completed_at = slice.window_until ?? slice.until;
  }
  return { next, slice };
}
export function acceptLeadPage(
  state: LeadState,
  plan: ReturnType<typeof nextLeadPage>,
  response: unknown,
  observedAt: string,
  evidence: string,
): LeadState {
  const { next, slice } = acceptSlicePage(state, plan, response, observedAt, evidence);
  if (plan.retired)
    next.retired_slices = {
      ...next.retired_slices,
      [plan.family]: structuredClone(state.slices[plan.family]!),
    };
  next.slices[plan.family] = slice;
  next.next_family = advanceLeadFamily(state.next_family);
  return boundLeadState(next);
}

/** GitHub launched in 2008; no repository can be older, so a backfill sweep ends here. */
export const backfillEpoch = "2008-01-01T00:00:00.000Z";
/** A backfill window's initial span; a window past the provider ceiling halves itself. */
const backfillSpanMs = 366 * 86400000;

/**
 * The next historical backfill page, round robin over families. Each family's
 * window moves backward from where its forward coverage starts to the epoch,
 * then a new repair sweep starts again from the top, so a repository that
 * became searchable late is still found.
 */
export function nextBackfillPage(state: LeadState, now: string) {
  if (!clock(now)) throw new Error("Invalid backfill clock");
  const index = state.backfill_next ?? 0;
  const family = families[index]!;
  const includeForks = ecosystemSearchFamilies.some((f) => f.id === family.id);
  const sort = "sort" in family ? family.sort : undefined;
  const contract = `${family.terms} [${sort ? `${sort} desc` : "best-match"}]${includeForks ? " [fork:true]" : ""}`;
  // Forward coverage starts at the family's first forward window, or its baseline.
  const top = state.slices[family.id]?.since ?? investigationWindow(undefined, now).since;
  const window = (until: string) => ({
    since: new Date(
      Math.max(Date.parse(backfillEpoch), Date.parse(until) - backfillSpanMs),
    ).toISOString(),
    until,
    page: 1,
    seen: [],
    terms: contract,
  });
  const saved = state.backfill?.[family.id];
  const opened = (until: string) => {
    const slice = window(until);
    return { slice, window_since: slice.since };
  };
  let backfill: LeadBackfill;
  if (!saved || saved.slice.terms !== contract)
    backfill = {
      ...opened(top),
      sweep_started_at: now,
      sweeps_completed: saved?.sweeps_completed ?? 0,
    };
  else if (!saved.slice.completed_at) backfill = saved;
  else {
    const reached = saved.window_since ?? saved.slice.since;
    if (Date.parse(reached) <= Date.parse(backfillEpoch)) {
      // The sweep reached the epoch: a repair sweep starts from the top in a later run.
      if (saved.finished_run === now) return undefined;
      backfill = {
        ...opened(top),
        sweep_started_at: now,
        sweeps_completed: saved.sweeps_completed + 1,
      };
    } else backfill = { ...saved, ...opened(reached) };
  }
  return {
    family: family.id,
    backfill,
    slice: backfill.slice,
    query: `${family.terms} ${family.clock}:${backfill.slice.since}..${backfill.slice.until} fork:${includeForks}`,
    sort,
    page: backfill.slice.page,
    capped: backfill.slice.capped === true,
  };
}

export type BackfillPlan = NonNullable<ReturnType<typeof nextBackfillPage>>;
export function acceptBackfillPage(
  state: LeadState,
  plan: BackfillPlan,
  response: unknown,
  observedAt: string,
  evidence: string,
): LeadState {
  const { next, slice } = acceptSlicePage(state, plan, response, observedAt, evidence);
  const finished =
    slice.completed_at !== undefined &&
    Date.parse(plan.backfill.window_since ?? slice.since) <= Date.parse(backfillEpoch);
  next.backfill = {
    ...next.backfill,
    [plan.family]: { ...plan.backfill, slice, ...(finished ? { finished_run: observedAt } : {}) },
  };
  next.backfill_next = advanceLeadFamily(state.backfill_next ?? 0);
  return boundLeadState(next);
}

/** Moves the backfill rotation past a family with nothing more to do in this run. */
export function passBackfillFamily(state: LeadState): LeadState {
  return { ...state, backfill_next: advanceLeadFamily(state.backfill_next ?? 0) };
}

/**
 * A changed window restarts; a capped piece is skipped for the next piece of
 * its window, or completes the window when none remain. Neither claims coverage.
 */
export function skipBackfillWindow(
  state: LeadState,
  plan: BackfillPlan,
  reason: string,
  restart: boolean,
  run: string,
): LeadState {
  const next = structuredClone(state);
  let slice: LeadSlice;
  let finished = false;
  if (restart) slice = { ...plan.slice, page: 1, seen: [], restart_reason: reason };
  else {
    const [tail, ...rest] = plan.slice.remaining ?? [];
    if (tail) {
      slice = {
        ...plan.slice,
        since: tail.since,
        until: tail.until,
        page: 1,
        seen: [],
        restart_reason: reason,
      };
      delete slice.capped;
      if (rest.length) slice.remaining = rest;
      else delete slice.remaining;
    } else {
      slice = { ...plan.slice, completed_at: plan.slice.until, restart_reason: reason };
      finished =
        Date.parse(plan.backfill.window_since ?? plan.slice.since) <= Date.parse(backfillEpoch);
    }
  }
  delete slice.total;
  next.backfill = {
    ...next.backfill,
    [plan.family]: { ...plan.backfill, slice, ...(finished ? { finished_run: run } : {}) },
  };
  next.backfill_next = advanceLeadFamily(state.backfill_next ?? 0);
  return boundLeadState(next);
}

/**
 * The shared store's collected leads with a local runner's research kept on top.
 * The store owns collection: search continuations, curated-list hints, backfill
 * and each record's provider facts come from it. A local record keeps its
 * research, disposition and status only while it still describes the same
 * repository at the same revision; a changed upstream takes the stored record,
 * which requeues it. Local records the store does not hold, such as leads from
 * the session's own searches, stay as they are unless the store holds their
 * path under another provider ID.
 */
export function overlayLocalResearch(stored: LeadState, local: LeadState): LeadState {
  const next = structuredClone(stored);
  const storedPaths = new Set(Object.values(stored.records).map((r) => r.repository.toLowerCase()));
  for (const [id, mine] of Object.entries(local.records)) {
    const theirs = next.records[id];
    if (!theirs) {
      // A path the store holds under another provider ID is a recreated or
      // transferred repository; the store's identity wins.
      if (!storedPaths.has(mine.repository.toLowerCase())) next.records[id] = structuredClone(mine);
      continue;
    }
    if (
      theirs.repository.toLowerCase() !== mine.repository.toLowerCase() ||
      theirs.revision !== mine.revision ||
      mine.status === "pending"
    )
      continue;
    theirs.status = mine.status;
    for (const key of ["research", "disposition", "checked_at", "manifest"] as const) {
      if (mine[key] === undefined) delete theirs[key];
      else (theirs as unknown as Record<string, unknown>)[key] = structuredClone(mine[key]);
    }
  }
  return parseLeadState(next);
}

export function pendingLeads(
  state: LeadState,
  known: ReadonlySet<string> = new Set(),
  now = Date.now(),
) {
  const hint = (r: DiscoveryLead) =>
    /tooling|framework|games.list|experimental/iu.test(r.description) ? 1 : 0;
  const gameSignal = (r: DiscoveryLead) => {
    if (/\b(?:tooling|tools?|framework|libraries|curated|list|sdk)\b/iu.test(r.description))
      return 0;
    return /\b(?:games?|xbox|playstation|nintendo|wii|n64|gamecube|dreamcast|native pc port)\b/iu.test(
      r.description,
    ) || /recomp|decomp/iu.test(r.repository.split("/")[1] ?? "")
      ? 1
      : 0;
  };
  return Object.values(state.records)
    .filter(
      (r) =>
        (["pending", "researched"].includes(r.status) ||
          (r.checked_at && now - Date.parse(r.checked_at) >= 7 * 86400000)) &&
        (!known.has(r.url.toLowerCase()) || r.external_change !== undefined),
    )
    .sort(
      (a, b) =>
        gameSignal(b) - gameSignal(a) ||
        Number(b.release_hint?.assets_observed ?? false) -
          Number(a.release_hint?.assets_observed ?? false) ||
        hint(a) - hint(b) ||
        a.observed_at.localeCompare(b.observed_at) ||
        a.id - b.id,
    );
}

/** Fair release-probe ordering includes failed attempts without overwriting the
 * last successful package observation. A lead is not retried in the same run. */
export function selectLeadReleaseChecks(
  state: LeadState,
  known: ReadonlySet<string>,
  startedAt: string,
  unattended: boolean,
) {
  const lastAttempt = (lead: DiscoveryLead) =>
    [lead.release_hint?.observed_at ?? "", lead.release_probe?.attempted_at ?? ""].sort().at(-1)!;
  const pending = pendingLeads(state, known, Date.parse(startedAt));
  if (unattended)
    return pending
      .filter((lead) => lastAttempt(lead) < startedAt)
      .toSorted((a, b) => lastAttempt(a).localeCompare(lastAttempt(b)) || a.id - b.id);
  return pending
    .filter((lead) => {
      const at = lastAttempt(lead);
      return !at || Date.parse(startedAt) - Date.parse(at) >= 7 * 86400000;
    })
    .slice(0, 4);
}
