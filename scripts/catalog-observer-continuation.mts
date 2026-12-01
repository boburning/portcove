import { ObservationFailure } from "./upstream-observer.mts";
import type { RepositoryPopularityReport } from "./repository-popularity.mts";
import { isRecord } from "./runtime-values.mts";
/** Core's typed statement of how completely one observation covered the
 * provider's pages and assets (`fact_provenance.coverage`). Core's GitHub
 * observation report always states it; "unstated" is a projection without it. */
export type CoreCoverage = "complete" | "partial" | "unavailable" | "failed" | "unstated";
const coreCoverageKinds: readonly string[] = ["complete", "partial", "unavailable", "failed"];
export function coreProjectionCoverage(projection: unknown): CoreCoverage {
  const provenance = isRecord(projection) ? projection.fact_provenance : null;
  const coverage = isRecord(provenance) ? provenance.coverage : null;
  if (!isRecord(coverage)) return "unstated";
  return typeof coverage.kind === "string" && coreCoverageKinds.includes(coverage.kind)
    ? (coverage.kind as CoreCoverage)
    : "failed";
}
/** Stated partial, unavailable or failed coverage never advances an accepted
 * cursor or replaces last-good facts: the caller keeps both and records
 * `incomplete-coverage`. A projection without a statement keeps its
 * existing acceptance rules. */
export function requireCompleteCoreCoverage(projection: unknown) {
  const coverage = coreProjectionCoverage(projection);
  if (coverage !== "complete" && coverage !== "unstated") {
    const failure = new ObservationFailure(
      "incomplete-coverage",
      `Core reported ${coverage} provider coverage; the accepted cursor and last-good facts are kept`,
    );
    failure.statedCoverage = coverage;
    throw failure;
  }
}
/**
 * The observer's own statement of how one source's attempt covered its
 * provider, using Core's coverage vocabulary. `rule` is the recorded exception
 * rule; `retry_at` is present only when the provider (or its quota reserve)
 * named the earliest retry time; `next_cursor` is the retained continuation
 * position the next run resumes from (null when the attempt restarts).
 * Complete coverage is never stated here: a complete source omits the field.
 */
export type StatedSourceCoverage =
  | { kind: "partial"; rule: string; next_cursor: string | null; retry_at?: string }
  | { kind: "unavailable"; rule: string; retry_at?: string }
  | { kind: "failed"; rule: string; retry_at?: string };
/**
 * Stopped with retained progress: our own budget, cancellation or a changed
 * collection. A truncated page is stated `partial` by its producer
 * (`partialObservationFailure`); every other `pagination` or
 * `provider-pagination` failure (malformed or escaping links, repeated
 * identities, page mismatches) is an integrity failure and states `failed`.
 */
const partialCoverageRules: readonly string[] = ["budget", "cancelled", "concurrent-change"];
/** The provider declined or could not answer: quota, Retry-After, outage or transport. */
const unavailableCoverageRules: readonly string[] = [
  "rate-limit",
  "provider-quota",
  "transport",
  "provider-transport",
];
const statusRules: readonly string[] = ["provider-status", "provider-http"];
export function statedSourceCoverage(
  error: unknown,
  nextCursor: string | null = null,
): StatedSourceCoverage {
  const failure = error instanceof ObservationFailure ? error : null;
  const rule = failure?.rule ?? "source-operation-failed";
  const retry =
    failure?.retryAt && Number.isFinite(Date.parse(failure.retryAt))
      ? { retry_at: failure.retryAt }
      : {};
  const status = failure?.httpStatus ?? null;
  const kind =
    failure?.statedCoverage ??
    (partialCoverageRules.includes(rule)
      ? "partial"
      : unavailableCoverageRules.includes(rule) ||
          (statusRules.includes(rule) && status !== null && (status >= 500 || status === 408))
        ? "unavailable"
        : "failed");
  return kind === "partial"
    ? { kind, rule, next_cursor: nextCursor, ...retry }
    : { kind, rule, ...retry };
}
/** Bounded validation for a retained statement; absent means complete or unattempted. */
export function validStatedSourceCoverage(value: unknown): value is StatedSourceCoverage {
  if (!isRecord(value)) return false;
  const allowed =
    value.kind === "partial"
      ? ["kind", "rule", "next_cursor", "retry_at"]
      : ["kind", "rule", "retry_at"];
  return (
    ["partial", "unavailable", "failed"].includes(String(value.kind)) &&
    Object.keys(value).every((key) => allowed.includes(key)) &&
    typeof value.rule === "string" &&
    /^[a-z-]{1,80}$/u.test(value.rule) &&
    (value.kind !== "partial" ||
      value.next_cursor === null ||
      (typeof value.next_cursor === "string" && /^[a-z0-9:-]{1,80}$/u.test(value.next_cursor))) &&
    (value.retry_at === undefined ||
      (typeof value.retry_at === "string" && Number.isFinite(Date.parse(value.retry_at))))
  );
}
/** Retained resume position of a GitHub observation continuation. */
export function continuationCursor(continuation: unknown): string | null {
  if (!isRecord(continuation) || continuation.phase === "restart") return null;
  if (continuation.phase === "validate" && typeof continuation.validation_cursor === "number")
    return `validate:${continuation.validation_cursor}`;
  return continuation.phase === "collect" && isRecord(continuation.pages)
    ? `collect:${Object.keys(continuation.pages).length}`
    : null;
}
/** Retained resume position of GitLab or direct-manifest provider progress. */
export function providerProgressCursor(progress: unknown): string | null {
  if (!isRecord(progress) || !Array.isArray(progress.reads)) return null;
  return `reads:${progress.reads.length}:validate:${typeof progress.validation_cursor === "number" ? progress.validation_cursor : 0}`;
}
/** Releases whose assets one Core channel projection needs: its channel
 * candidate and, when that candidate is excluded, its reviewed fallback. */
export function projectionAssetReleaseIds(projection: unknown): number[] {
  if (!isRecord(projection)) return [];
  return [projection.channel_candidate, projection.reviewed_fallback].flatMap((release) =>
    isRecord(release) && Number.isSafeInteger(release.id) ? [Number(release.id)] : [],
  );
}
/** The Core projection as retained in checkpoints and handoffs. Per-release
 * typed facts are derivable from the retained provider facts and are not
 * needed for continuation, so they stay out of bounded checkpoint storage. */
export function retainedCoreProjection<T>(projection: T): T {
  if (!isRecord(projection) || !Object.hasOwn(projection, "release_facts")) return projection;
  const { release_facts: _facts, ...retained } = projection;
  return retained as T;
}
export function acceptedObservationPosition(value: unknown) {
  if (!isRecord(value))
    return {
      pages: 0,
      validation: 0,
      tentative: null,
      facts: null,
      coverage: "unstated" as CoreCoverage,
    };
  const continuation = isRecord(value.continuation) ? value.continuation : null;
  const complete =
    isRecord(value.last_complete) && isRecord(value.last_complete.observation)
      ? value.last_complete.observation
      : null;
  return {
    pages:
      continuation?.phase === "restart"
        ? 0
        : isRecord(continuation?.pages)
          ? Object.keys(continuation.pages).length
          : 0,
    validation:
      typeof continuation?.validation_cursor === "number" ? continuation.validation_cursor : 0,
    tentative:
      continuation?.phase !== "restart" && typeof continuation?.started_at === "string"
        ? {
            start: continuation.started_at,
            remaining: Array.isArray(continuation.tentative_pages)
              ? continuation.tentative_pages.length
              : 0,
          }
        : null,
    facts: typeof complete?.facts_sha256 === "string" ? complete.facts_sha256 : null,
    coverage: coreProjectionCoverage(
      isRecord(value.last_complete) ? value.last_complete.projection : null,
    ),
  };
}
export function acceptedObservationAdvanced(
  before: ReturnType<typeof acceptedObservationPosition> | undefined,
  after: ReturnType<typeof acceptedObservationPosition>,
) {
  const a = before ?? { pages: 0, validation: 0, tentative: null, facts: null },
    b = after;
  // Changed last-good facts are never an accepted advance with stated
  // incomplete coverage.
  return (
    b.pages > a.pages ||
    b.validation > a.validation ||
    (a.tentative !== null &&
      b.tentative !== null &&
      b.tentative.start === a.tentative.start &&
      b.tentative.remaining < a.tentative.remaining) ||
    (b.facts !== null &&
      b.facts !== a.facts &&
      (b.coverage === "complete" || b.coverage === "unstated"))
  );
}
interface Position {
  id: number | null;
  complete: string | null;
  selection: { scope: string; count: number } | null;
  policy: { scope: string; count: number } | null;
  provider: { scope: string; reads: number; validation: number } | null;
}
export function catalogProgressPosition(value: unknown) {
  const result = new Map<string, Position>();
  if (!isRecord(value) || !isRecord(value.sources)) return result;
  for (const [key, raw] of Object.entries(value.sources)) {
    if (!isRecord(raw)) continue;
    const selection = isRecord(raw.selection_progress) ? raw.selection_progress : null,
      policy = isRecord(raw.policy_progress) ? raw.policy_progress : null,
      provider = isRecord(raw.provider_progress) ? raw.provider_progress : null;
    const scope = (v: Record<string, unknown>) =>
      `${typeof v.binding === "string" ? v.binding : ""}:${typeof v.facts_sha256 === "string" ? v.facts_sha256 : ""}`;
    result.set(key, {
      id: typeof raw.repository_id === "number" ? raw.repository_id : null,
      complete: typeof raw.completed_scope_sha256 === "string" ? raw.completed_scope_sha256 : null,
      selection: selection
        ? {
            scope: scope(selection),
            count: typeof selection.cursor === "number" ? selection.cursor : 0,
          }
        : null,
      policy: policy
        ? {
            scope: scope(policy),
            count: Array.isArray(policy.policies) ? policy.policies.length : 0,
          }
        : null,
      provider: provider
        ? {
            scope: scope(provider),
            reads: Array.isArray(provider.reads) ? provider.reads.length : 0,
            validation:
              typeof provider.validation_cursor === "number" ? provider.validation_cursor : 0,
          }
        : null,
    });
  }
  return result;
}
export function catalogPositionAdvanced(
  before: ReturnType<typeof catalogProgressPosition>,
  after: ReturnType<typeof catalogProgressPosition>,
) {
  for (const [key, value] of after) {
    const prior = before.get(key);
    if (
      (value.id !== null && prior?.id == null) ||
      (value.complete !== null && value.complete !== prior?.complete)
    )
      return true;
    for (const field of ["selection", "policy"] as const) {
      const next = value[field],
        old = prior?.[field];
      if (next && next.count > (old?.scope === next.scope ? old.count : 0)) return true;
    }
    if (
      value.provider &&
      (value.provider.reads >
        (prior?.provider?.scope === value.provider.scope ? prior.provider.reads : 0) ||
        value.provider.validation >
          (prior?.provider?.scope === value.provider.scope ? prior.provider.validation : 0))
    )
      return true;
  }
  return false;
}

interface BatchReport {
  repository_popularity?: RepositoryPopularityReport;
  readme_mod_sources?: {
    enrolled: number;
    ports: number;
    attempted: number;
    observed: number;
    with_sources: number;
    ambiguous: number;
    absent: number;
    held: number;
    unavailable: number;
    deferred: number;
    capacity_blocked: boolean;
    requests: number;
    identity_bound: number;
  };
  reciprocal_mod_sources?: {
    enrolled: number;
    ambiguous: number;
    attempted: number;
    observed: number;
    deferred: number;
    requests: number;
  };
  launcher_mod_sources?: {
    enrolled: number;
    due: number;
    attempted: number;
    complete: number;
    deferred: number;
    requests: number;
    graphql?: { requests: number; points: number; unknown_points: number; elapsed_ms?: number };
  };
  gamebanana_sections?: {
    requests: number;
    indexed: number | null;
    sections: number | null;
    exception: string | null;
  };
  quiver_mod_sources?: {
    requests: number;
    catalog_apps: number | null;
    curated: number | null;
    exception: string | null;
  };
  pending_source_keys: string[];
  attempted_source_keys: string[];
  completed_source_keys: string[];
  failures: {
    source: string;
    repository: string;
    rule: string;
    details: string;
    coverage?: StatedSourceCoverage;
  }[];
  requests: number;
  /** Authorized GitHub 304 responses within `requests`; the provider does not charge them. */
  uncharged_conditional_requests?: number;
  response_bytes_charged: number;
  unknown_response_size_requests?: number;
  provider_capacity?: { availability: string };
}
export async function continueCatalogBatches<
  T extends {
    report: BatchReport;
    notify_exception: boolean;
    made_progress: boolean;
    handoff_exhausted: boolean;
  },
>(
  operation: (excluded: ReadonlySet<string>, requestLimit: number) => Promise<T>,
  {
    deadline,
    maxRequests = Infinity,
    finishOffline = false,
    now = Date.now,
    signal,
    onBatch = () => {},
    evidenceByteLimit = 4 * 1024 * 1024,
  }: {
    deadline: number;
    /** Each batch receives only its remaining provider allowance. */
    maxRequests?: number;
    /** The hosted collector can finish one retained-policy batch with zero provider requests. */
    finishOffline?: boolean;
    now?: () => number;
    signal?: AbortSignal;
    onBatch?: (result: T, allowance: number) => void | Promise<void>;
    evidenceByteLimit?: number;
  },
) {
  if (!Number.isFinite(deadline) || deadline <= now())
    throw new ObservationFailure("budget", "Observation opportunity is unavailable");
  const excluded = new Set<string>(),
    attempted = new Set<string>(),
    completed = new Set<string>();
  if (!Number.isSafeInteger(evidenceByteLimit) || evidenceByteLimit < 1)
    throw new ObservationFailure("budget", "Observation evidence capacity unavailable");
  const failures = new Map<string, BatchReport["failures"][number]>();
  let failureBytes = 0;
  let launcherProgress: BatchReport["launcher_mod_sources"];
  let reciprocalProgress: BatchReport["reciprocal_mod_sources"];
  let readmeProgress: BatchReport["readme_mod_sources"];
  let popularityProgress: BatchReport["repository_popularity"];
  let gameBananaSections: BatchReport["gamebanana_sections"];
  let quiverModSources: BatchReport["quiver_mod_sources"];
  let providerCapacity: BatchReport["provider_capacity"];
  let unknownResponseSizes: number | undefined;
  let notify = false,
    requests = 0,
    uncharged = 0,
    bytes = 0,
    batches = 0;
  for (;;) {
    if (signal?.aborted)
      throw new ObservationFailure("cancelled", "Observation cancelled between bounded batches");
    // The ceiling bounds provider-charged requests; uncharged 304s are reported, not charged.
    const allowance = maxRequests - (requests - uncharged);
    const result = await operation(excluded, allowance);
    batches++;
    // Publish original batch evidence before bounded aggregate admission can fail.
    await onBatch(result, allowance);
    const batchUncharged = result.report.uncharged_conditional_requests ?? 0;
    if (result.report.requests - batchUncharged > allowance)
      throw new ObservationFailure(
        "budget",
        "Catalog observer batch exceeded its request allowance",
      );
    if (
      allowance > 0 &&
      result.report.provider_capacity &&
      (result.report.provider_capacity.availability !== "unknown" ||
        result.report.requests > 0 ||
        providerCapacity === undefined)
    )
      providerCapacity = result.report.provider_capacity;
    if (result.report.unknown_response_size_requests !== undefined)
      unknownResponseSizes =
        (unknownResponseSizes ?? 0) + result.report.unknown_response_size_requests;
    notify ||= result.notify_exception;
    requests += result.report.requests;
    uncharged += batchUncharged;
    bytes += result.report.response_bytes_charged;
    // The hosted opportunity reserves these provider reads for its first batch.
    gameBananaSections = result.report.gamebanana_sections ?? gameBananaSections;
    quiverModSources = result.report.quiver_mod_sources ?? quiverModSources;
    const launcher = result.report.launcher_mod_sources;
    const reciprocal = result.report.reciprocal_mod_sources;
    if (reciprocal)
      reciprocalProgress = {
        ...reciprocal,
        attempted: (reciprocalProgress?.attempted ?? 0) + reciprocal.attempted,
        observed: (reciprocalProgress?.observed ?? 0) + reciprocal.observed,
        requests: (reciprocalProgress?.requests ?? 0) + reciprocal.requests,
      };
    // Keep the latest cohort snapshot and sum work done across the opportunity.
    const popularity = result.report.repository_popularity;
    if (popularity) {
      const previous = popularityProgress?.graphql;
      const current = popularity.graphql;
      popularityProgress = {
        ...popularity,
        attempted: (popularityProgress?.attempted ?? 0) + popularity.attempted,
        requests: (popularityProgress?.requests ?? 0) + popularity.requests,
        capacity_blocked: Boolean(
          popularityProgress?.capacity_blocked || popularity.capacity_blocked,
        ),
        rest_requests: (popularityProgress?.rest_requests ?? 0) + popularity.rest_requests,
        graphql: {
          requests: (previous?.requests ?? 0) + current.requests,
          submitted_projects: (previous?.submitted_projects ?? 0) + current.submitted_projects,
          verified_projects: (previous?.verified_projects ?? 0) + current.verified_projects,
          stopped: current.stopped ?? previous?.stopped ?? null,
        },
      };
    }
    const readme = result.report.readme_mod_sources;
    if (readme)
      readmeProgress = {
        ...readme,
        attempted: (readmeProgress?.attempted ?? 0) + readme.attempted,
        observed: (readmeProgress?.observed ?? 0) + readme.observed,
        with_sources: (readmeProgress?.with_sources ?? 0) + readme.with_sources,
        ambiguous: (readmeProgress?.ambiguous ?? 0) + readme.ambiguous,
        identity_bound: (readmeProgress?.identity_bound ?? 0) + readme.identity_bound,
        absent: (readmeProgress?.absent ?? 0) + readme.absent,
        held: (readmeProgress?.held ?? 0) + readme.held,
        unavailable: (readmeProgress?.unavailable ?? 0) + readme.unavailable,
        capacity_blocked: Boolean(readmeProgress?.capacity_blocked || readme.capacity_blocked),
        requests: (readmeProgress?.requests ?? 0) + readme.requests,
      };
    if (launcher) {
      const previous = launcherProgress?.graphql;
      const current = launcher.graphql;
      launcherProgress = {
        ...launcher,
        attempted: (launcherProgress?.attempted ?? 0) + launcher.attempted,
        complete: (launcherProgress?.complete ?? 0) + launcher.complete,
        requests: (launcherProgress?.requests ?? 0) + launcher.requests,
        ...(previous || current
          ? {
              graphql: {
                requests: (previous?.requests ?? 0) + (current?.requests ?? 0),
                points: (previous?.points ?? 0) + (current?.points ?? 0),
                unknown_points: (previous?.unknown_points ?? 0) + (current?.unknown_points ?? 0),
                elapsed_ms: (previous?.elapsed_ms ?? 0) + (current?.elapsed_ms ?? 0),
              },
            }
          : {}),
      };
    }
    result.report.attempted_source_keys.forEach((key) => attempted.add(key));
    result.report.completed_source_keys.forEach((key) => completed.add(key));
    for (const failure of result.report.failures) {
      const key = JSON.stringify(failure);
      if (!failures.has(key)) {
        failureBytes += Buffer.byteLength(key);
        if (failureBytes > evidenceByteLimit)
          throw new ObservationFailure(
            "handoff-size",
            "Cumulative diagnostic evidence envelope exhausted; original batch logs and checkpoints remain authoritative",
          );
        failures.set(key, failure);
      }
    }
    for (const failure of result.report.failures)
      if (failure.rule !== "budget") excluded.add(failure.source);
    if (signal?.aborted)
      throw new ObservationFailure("cancelled", "Observation cancelled after bounded batch");
    const more =
      result.report.pending_source_keys.some((key) => !excluded.has(key)) ||
      (!!launcher && launcher.requests > 0 && launcher.deferred > 0) ||
      (!!reciprocal && reciprocal.requests > 0 && reciprocal.deferred > 0) ||
      (!!readme && !readme.capacity_blocked && readme.requests > 0 && readme.deferred > 0);
    if (
      !more ||
      !result.made_progress ||
      result.handoff_exhausted ||
      (requests - uncharged >= maxRequests && (!finishOffline || allowance === 0)) ||
      now() >= deadline ||
      signal?.aborted
    )
      return {
        ...result,
        notify_exception: notify,
        batches,
        report: {
          ...result.report,
          requests,
          uncharged_conditional_requests: uncharged,
          response_bytes_charged: bytes,
          ...(unknownResponseSizes === undefined
            ? {}
            : { unknown_response_size_requests: unknownResponseSizes }),
          ...(providerCapacity ? { provider_capacity: providerCapacity } : {}),
          ...(gameBananaSections ? { gamebanana_sections: gameBananaSections } : {}),
          ...(quiverModSources ? { quiver_mod_sources: quiverModSources } : {}),
          ...(launcherProgress ? { launcher_mod_sources: launcherProgress } : {}),
          ...(reciprocalProgress ? { reciprocal_mod_sources: reciprocalProgress } : {}),
          ...(readmeProgress ? { readme_mod_sources: readmeProgress } : {}),
          ...(popularityProgress ? { repository_popularity: popularityProgress } : {}),
          attempted_source_keys: [...attempted],
          completed_source_keys: [...completed],
          failures: [...failures.values()],
        },
      };
  }
}
