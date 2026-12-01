import { isRecord, errorCode } from "./runtime-values.mts";
import {
  projectionAssetReleaseIds,
  requireCompleteCoreCoverage,
  statedSourceCoverage,
  continuationCursor,
  retainedCoreProjection,
  validStatedSourceCoverage,
  type StatedSourceCoverage,
} from "./catalog-observer-continuation.mts";
import type {
  ObserverConfig,
  ObserveOptions,
  ObservationContinuation,
} from "./upstream-observer.mts";
import type { OutputUpstreamObservationReport } from "../apps/desktop/src/transport-types.generated.d.ts";
import { execFileSync } from "node:child_process";
import { randomUUID, createHash } from "node:crypto";
import { mkdir, open, rename, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { assertOwnedUnlinkedPath } from "./release-path-safety.mts";
import {
  decodeStoredObserverCheckpoint,
  withCheckpointLock,
  observerSourceCheckpointLimit,
} from "./observer-checkpoint-storage.mts";
import {
  ObservationFailure,
  observationHash,
  observeUpstream,
  validateObserverConfig,
  validateObservationContinuation,
  reusableProviderObservation,
  compactObserverCache,
  validateObserverCache,
  checksumSourcesFromProjections,
  boundedRetainedRetryClock,
} from "./upstream-observer.mts";

const repositoryRoot = fileURLToPath(new URL("../", import.meta.url));
const checkpointLimit = observerSourceCheckpointLimit;
export { checkpointLimit as observerCheckpointByteLimit };

type Observation = Awaited<ReturnType<typeof observeUpstream>>["observation"];
type RetainedObservation = Record<string, unknown> &
  Pick<Observation, "facts_sha256" | "config_sha256" | "port_id" | "completed_at"> & {
    facts: unknown;
  };
type ProjectionIdentity = Pick<
  OutputUpstreamObservationReport,
  "port_id" | "repository_id" | "facts_sha256"
>;
interface CheckpointException {
  key: string;
  rule: string;
  occurrences: number;
  first_seen: string;
  last_seen: string;
  retry_at: string | null;
  /** Stated coverage of the failed attempt; absent in checkpoints written before #8569. */
  coverage?: StatedSourceCoverage;
}
interface Checkpoint {
  format: number;
  config_sha256: string;
  completed_runs: number;
  first_complete_at: string | null;
  last_complete: {
    observation: RetainedObservation;
    projection: ProjectionIdentity;
    cache?: unknown;
  } | null;
  exception: CheckpointException | null;
  continuation?: ObservationContinuation;
}
export interface AdvanceOptions extends Omit<ObserveOptions, "cache" | "onAttemptUsage"> {
  project: (observation: Observation) => unknown;
  reprojectFreshFacts?: boolean | "only";
  previousListingPolicy?: {
    config: ObserverConfig;
    load: () => Promise<unknown>;
    factsSha256: string;
    observedAt: string;
    completedAt: string;
  };
  catalogIds?: string[];
  commitContinuation?: (checkpoint: unknown) => void | Promise<void>;
  execution?: {
    kind: string | undefined;
    source_commit: string | null | undefined;
    run_id: string | null | undefined;
    run_attempt: string | null | undefined;
  };
}
function validateCheckpoint(
  checkpoint: unknown,
  config: ObserverConfig,
): asserts checkpoint is Checkpoint | null | undefined {
  if (checkpoint === null || checkpoint === undefined) return;
  if (
    !isRecord(checkpoint) ||
    Object.keys(checkpoint).sort().join(",") !==
      [
        "format",
        "config_sha256",
        "completed_runs",
        "first_complete_at",
        "last_complete",
        "exception",
        ...(Object.hasOwn(checkpoint, "continuation") ? ["continuation"] : []),
      ]
        .sort()
        .join(",")
  )
    throw new ObservationFailure("invalid-checkpoint", "checkpoint fields are invalid");
  if (checkpoint.format !== 1 || checkpoint.config_sha256 !== observationHash(config))
    throw new ObservationFailure(
      "invalid-checkpoint",
      "checkpoint belongs to a different observer configuration",
    );
  if (checkpoint.continuation !== undefined) {
    try {
      validateObservationContinuation(checkpoint.continuation, config);
    } catch {
      throw new ObservationFailure("invalid-checkpoint", "retained continuation is invalid");
    }
  }
  if (checkpoint.first_complete_at !== null && typeof checkpoint.first_complete_at !== "string")
    throw new ObservationFailure("invalid-checkpoint", "invalid first complete clock");
  const prior = checkpoint.last_complete;
  if (
    prior !== null &&
    (!isRecord(prior) ||
      !isRecord(prior.observation) ||
      !prior.observation.facts ||
      prior.observation.facts_sha256 !== observationHash(prior.observation.facts) ||
      !isRecord(prior.projection) ||
      prior.projection.facts_sha256 !== prior.observation.facts_sha256 ||
      prior.observation.config_sha256 !== checkpoint.config_sha256 ||
      prior.observation.port_id !== config.port_id ||
      prior.projection.port_id !== config.port_id ||
      prior.projection.repository_id !== config.repository_id ||
      (prior.observation.validation_started_at !== undefined &&
        (typeof prior.observation.validation_started_at !== "string" ||
          !Number.isFinite(Date.parse(prior.observation.validation_started_at)) ||
          typeof prior.observation.started_at !== "string" ||
          Date.parse(prior.observation.validation_started_at) <
            Date.parse(prior.observation.started_at) ||
          Date.parse(prior.observation.validation_started_at) >
            Date.parse(String(prior.observation.completed_at)))) ||
      typeof prior.observation.completed_at !== "string" ||
      !Number.isFinite(Date.parse(prior.observation.completed_at)))
  )
    throw new ObservationFailure(
      "invalid-checkpoint",
      "checkpoint observation and core projection do not match",
    );
  if (prior?.cache !== undefined) validateObserverCache(prior.cache, config);
  if (
    typeof checkpoint.completed_runs !== "number" ||
    !Number.isSafeInteger(checkpoint.completed_runs) ||
    checkpoint.completed_runs < 0 ||
    checkpoint.completed_runs === Number.MAX_SAFE_INTEGER
  )
    throw new ObservationFailure("invalid-checkpoint", "checkpoint run count is invalid");
  const exception = checkpoint.exception;
  if (
    exception !== null &&
    (!isRecord(exception) ||
      typeof exception.rule !== "string" ||
      !/^[a-z-]{1,80}$/.test(exception.rule) ||
      typeof exception.occurrences !== "number" ||
      !Number.isSafeInteger(exception.occurrences) ||
      exception.occurrences < 1 ||
      typeof exception.first_seen !== "string" ||
      !Number.isFinite(Date.parse(exception.first_seen)) ||
      typeof exception.last_seen !== "string" ||
      !Number.isFinite(Date.parse(exception.last_seen)) ||
      (exception.retry_at !== null &&
        (typeof exception.retry_at !== "string" ||
          !Number.isFinite(Date.parse(exception.retry_at)))) ||
      (exception.coverage !== undefined && !validStatedSourceCoverage(exception.coverage)) ||
      exception.key !==
        observationHash({
          port_id: config.port_id,
          repository_id: config.repository_id,
          operation: "observe",
          rule: exception.rule,
        }))
  )
    throw new ObservationFailure(
      "invalid-checkpoint",
      "checkpoint exception identity or clocks are invalid",
    );
}

export { validateCheckpoint as validateObserverCheckpoint };

async function previousListingProviderProof(
  config: ObserverConfig,
  previous: NonNullable<AdvanceOptions["previousListingPolicy"]>,
  now: () => number,
) {
  const before = validateObserverConfig(previous.config);
  const hash = observationHash(config);
  if (
    config.format !== 2 ||
    config.release_text !== "listing-window" ||
    before.format !== 2 ||
    before.policy_input_sha256 === config.policy_input_sha256 ||
    observationHash({ ...before, policy_input_sha256: config.policy_input_sha256 }) !== hash
  )
    return null;
  const loaded = await previous.load();
  try {
    validateCheckpoint(loaded, before);
    const checkpoint = loaded;
    if (!checkpoint?.last_complete || checkpoint.continuation || checkpoint.exception) return null;
    const { cache, observation } = checkpoint.last_complete;
    const proof = reusableProviderObservation(before, observation, cache, undefined, now());
    if (
      !proof ||
      !isRecord(cache) ||
      proof.facts_sha256 !== previous.factsSha256 ||
      proof.completed_at !== previous.completedAt ||
      (proof.validation_started_at ?? proof.completed_at) !== previous.observedAt
    )
      return null;
    return {
      observation: { ...proof, config_sha256: hash },
      cache: { ...cache, config_sha256: hash } as Awaited<
        ReturnType<typeof observeUpstream>
      >["cache"],
    };
  } catch (error) {
    if (!(error instanceof ObservationFailure)) throw error;
    return null;
  }
}

/** Migrate only inert GitHub response pages. Accepted observations, projections,
 * raw page identities, configuration, counters, cursors and clocks are retained. */
export function compactObserverCheckpoint(checkpoint: unknown, config: ObserverConfig) {
  validateCheckpoint(checkpoint, config);
  if (checkpoint == null) return checkpoint;
  if (Buffer.byteLength(JSON.stringify(checkpoint)) > checkpointLimit)
    throw new ObservationFailure(
      "invalid-checkpoint",
      "raw source exceeds checkpoint read envelope",
    );
  const complete = checkpoint.last_complete;
  const continuation = checkpoint.continuation;
  const result = {
    ...checkpoint,
    ...(complete
      ? {
          last_complete: {
            ...complete,
            ...(complete.cache === undefined
              ? {}
              : { cache: compactObserverCache(complete.cache, config) }),
          },
        }
      : {}),
    ...(continuation
      ? {
          continuation: {
            ...continuation,
            pages: compactObserverCache(
              { format: 1, config_sha256: observationHash(config), pages: continuation.pages },
              config,
            )!.pages,
          },
        }
      : {}),
  };
  validateCheckpoint(result, config);
  if (Buffer.byteLength(JSON.stringify(result)) > checkpointLimit)
    throw new ObservationFailure(
      "invalid-checkpoint",
      "projected source exceeds checkpoint write envelope",
    );
  return result;
}

/** Names only the error class: unexpected messages may carry provider or host text. */
function unexpectedErrorClass(error: unknown) {
  const name = error instanceof Error ? error.name : typeof error;
  return /^[A-Za-z][A-Za-z0-9_]{0,63}$/u.test(name) ? name : "unrecognized";
}

function exceptionFor(
  error: unknown,
  prior: CheckpointException | null,
  config: ObserverConfig,
  clock: string,
  nextCursor: string | null,
) {
  const rule = error instanceof ObservationFailure ? error.rule : "core-or-observer-failure";
  const key = observationHash({
    port_id: config.port_id,
    repository_id: config.repository_id,
    operation: "observe",
    rule,
  });
  const repeated = prior?.key === key;
  return {
    key,
    rule,
    port_id: config.port_id,
    repository_id: config.repository_id,
    operation: "observe",
    first_seen: repeated ? prior.first_seen : clock,
    last_seen: clock,
    occurrences: repeated ? Math.min(prior.occurrences + 1, Number.MAX_SAFE_INTEGER) : 1,
    details:
      error instanceof ObservationFailure
        ? error.message
        : `Observation or core policy inspection failed (${unexpectedErrorClass(error)}); inspect this run's retained evidence.`,
    retry_at: error instanceof ObservationFailure ? error.retryAt : null,
    coverage: statedSourceCoverage(error, nextCursor),
    resume_condition:
      rule === "rate-limit"
        ? "Provider retry clock has elapsed; the next scheduled bounded observation must complete."
        : "A complete bounded observation and matching core policy inspection must succeed.",
  };
}

/** Immutable input, replacement checkpoint: callers commit only this complete result. */
export async function advanceObservation(
  input: unknown,
  checkpoint: unknown,
  options: AdvanceOptions,
) {
  const config = validateObserverConfig(input);
  const now = options.now ?? Date.now;
  checkpoint = decodeStoredObserverCheckpoint(checkpoint, options.deadline ?? Infinity, now);
  checkpoint = compactObserverCheckpoint(checkpoint, config);
  validateCheckpoint(checkpoint, config);
  const next: Checkpoint = structuredClone(
    checkpoint ?? {
      format: 1,
      config_sha256: observationHash(config),
      completed_runs: 0,
      first_complete_at: null,
      last_complete: null,
      exception: null,
    },
  );
  const priorContinuation = structuredClone(next.continuation);
  let transition = "deferred";
  let changedException = false;
  let failedPolicyInput: Observation | null = null;
  let attemptProviderUsage: Observation["consumed"] | null = null;
  // A retained provider clock never defers beyond the provider retry horizon.
  const retainedRetry = boundedRetainedRetryClock(now(), next.exception?.retry_at ?? null);
  const retryClock = retainedRetry ? Date.parse(retainedRetry) : 0;
  if (!retryClock || now() >= retryClock) {
    try {
      let result: Awaited<ReturnType<typeof observeUpstream>> | null = null;
      const previousPolicy =
        !checkpoint && options.reprojectFreshFacts && options.previousListingPolicy
          ? await previousListingProviderProof(config, options.previousListingPolicy, now)
          : null;
      const retained =
        previousPolicy?.observation ??
        (options.reprojectFreshFacts &&
        next.last_complete &&
        (options.reprojectFreshFacts !== "only" || (!next.continuation && !next.exception))
          ? reusableProviderObservation(
              config,
              next.last_complete.observation,
              next.last_complete.cache,
              next.continuation,
              now(),
            )
          : null);
      if (retained) {
        let covered = true;
        if (config.format === 2) {
          if (!options.selectAssetReleases)
            throw new ObservationFailure(
              "core-binding",
              "Current Core selection is required before provider fact reuse",
            );
          const selected = await options.selectAssetReleases(retained);
          const known = new Set(retained.coverage!.asset_release_ids);
          covered = selected.every((id) => known.has(id));
        }
        if (covered && options.selectChecksumSources)
          covered = (await options.selectChecksumSources(retained)).every((source) =>
            retained.facts.checksum_sidecars?.some(
              (text) => text.asset_id === source.asset_id && text.release_id === source.release_id,
            ),
          );
        if (covered)
          result = {
            observation: retained,
            cache: (previousPolicy?.cache ?? next.last_complete?.cache) as Awaited<
              ReturnType<typeof observeUpstream>
            >["cache"],
          };
      }
      if (result || options.reprojectFreshFacts !== "only") {
        result ??= await observeUpstream(config, {
          ...options,
          cache: next.last_complete?.cache,
          continuation: next.continuation,
          onAttemptUsage: (usage) => {
            attemptProviderUsage = usage;
          },
          onCheckpoint: async (continuation) => {
            next.continuation = structuredClone(continuation);
            await options.onCheckpoint?.(structuredClone(continuation));
            await options.commitContinuation?.(structuredClone(next));
          },
        });
        attemptProviderUsage ??= result.observation.batch_consumed ?? null;
        failedPolicyInput = result.observation;
        if (options.signal?.aborted)
          throw new ObservationFailure("cancelled", "Observation cancelled before Core projection");
        const projection = await options.project(result.observation);
        if (options.signal?.aborted)
          throw new ObservationFailure(
            "cancelled",
            "Observation cancelled before committing Core projection",
          );
        if (
          !isRecord(projection) ||
          projection.format !== 1 ||
          projection.port_id !== config.port_id ||
          projection.repository_id !== config.repository_id ||
          projection.facts_sha256 !== result.observation.facts_sha256 ||
          !Array.isArray(projection.projections)
        )
          throw new ObservationFailure(
            "core-binding",
            "core policy output is not bound to the exact observed facts",
          );
        requireCompleteCoreCoverage(projection);
        transition = !next.last_complete
          ? "initial-baseline"
          : next.last_complete.observation.facts_sha256 === result.observation.facts_sha256
            ? "unchanged"
            : "changed";
        next.last_complete = {
          ...result,
          projection: {
            ...retainedCoreProjection(projection),
            port_id: config.port_id,
            repository_id: config.repository_id,
            facts_sha256: result.observation.facts_sha256,
          },
        };
        next.first_complete_at ??= result.observation.completed_at;
        next.completed_runs++;
        next.exception = null;
        delete next.continuation;
        failedPolicyInput = null;
      }
    } catch (error) {
      if (error instanceof ObservationFailure && error.continuation)
        next.continuation = error.continuation;
      // Stated incomplete coverage keeps the accepted cursor where it was.
      if (error instanceof ObservationFailure && error.rule === "incomplete-coverage") {
        if (priorContinuation === undefined) delete next.continuation;
        else next.continuation = structuredClone(priorContinuation);
      }
      const exception = exceptionFor(
        error,
        next.exception,
        config,
        new Date(now()).toISOString(),
        continuationCursor(next.continuation),
      );
      changedException = exception.key !== next.exception?.key;
      next.exception = exception;
      transition = "failed";
    }
  }
  const previousComplete = next.last_complete?.observation.completed_at ?? null;
  const validationStart = next.last_complete?.observation.validation_started_at;
  const freshnessClock =
    typeof validationStart === "string" && Number.isFinite(Date.parse(validationStart))
      ? validationStart
      : previousComplete;
  const age = freshnessClock ? now() - Date.parse(freshnessClock) : null;
  const stale = age === null || age < 0 || age > config.stale_after_hours * 3_600_000;
  const unmonitored = (options.catalogIds ?? []).filter((id) => id !== config.port_id);
  const report = {
    format: 1,
    config_sha256: next.config_sha256,
    generated_at: new Date(now()).toISOString(),
    execution: options.execution ?? {
      kind: "local",
      source_commit: null,
      run_id: null,
      run_attempt: null,
    },
    transition,
    stale,
    last_complete_at: previousComplete,
    freshness_observed_at: freshnessClock,
    next_observation_due_at: new Date(
      (previousComplete ? Date.parse(previousComplete) : now()) + config.cadence_hours * 3_600_000,
    ).toISOString(),
    configured_scope: {
      port_id: config.port_id,
      repository: config.repository,
      repository_id: config.repository_id,
      cadence_hours: config.cadence_hours,
      stale_after_hours: config.stale_after_hours,
    },
    unmonitored_port_ids: unmonitored,
    attempt_provider_usage:
      transition === "deferred"
        ? { requests: 0, response_bytes: 0, conditional_hits: 0 }
        : attemptProviderUsage,
    observation: next.last_complete?.observation ?? null,
    policy: next.last_complete?.projection ?? null,
    exception: next.exception,
    failed_policy_input: failedPolicyInput,
    continuation: next.continuation
      ? {
          phase: next.continuation.phase,
          started_at: next.continuation.started_at,
          retained_pages: Object.keys(next.continuation.pages).length,
          validation_cursor: next.continuation.validation_cursor,
          complete: false,
          resume_condition:
            "Continue the retained collection/validation cursor in the next admitted observation; partial facts have no eligibility authority",
        }
      : null,
    exception_age_ms: next.exception
      ? Math.max(0, now() - Date.parse(next.exception.first_seen))
      : null,
    fallback:
      next.exception && previousComplete && next.last_complete
        ? {
            observed_at: previousComplete,
            facts_sha256: next.last_complete.observation.facts_sha256,
            scope: "last-complete-unverified-observation; current upstream state is unknown",
          }
        : null,
    clocks: {
      timezone: "UTC",
      first_complete_observation_at: next.first_complete_at,
      latest_complete_observation_at: previousComplete,
      protected_acceptance_at: null,
      definition_publication_at: null,
      compatible_client_availability_at: null,
    },
    availability_objective: {
      hours: 24,
      monitored_repositories: 1,
      unmonitored_ports: unmonitored.length,
      measured_end_to_end_samples: 0,
      baseline: "unknown",
      exclusions: [
        "initial historical inventory",
        "unmonitored upstreams",
        "protected acceptance and publication not yet integrated",
        "client availability unmeasured",
      ],
    },
    completed_runs: next.completed_runs,
  };
  return { checkpoint: next, report, notify_exception: changedException };
}

export async function boundedJson(
  filename: string,
  maximum: number,
  optional = false,
): Promise<unknown> {
  let handle;
  try {
    handle = await open(filename, "r");
    const metadata = await handle.stat();
    if (!metadata.isFile() || metadata.size > maximum)
      throw new Error("JSON input must be a bounded regular file");
    const bytes = Buffer.alloc(maximum + 1);
    let length = 0;
    while (length < bytes.length) {
      const result = await handle.read(bytes, length, bytes.length - length, null);
      if (result.bytesRead === 0) break;
      length += result.bytesRead;
    }
    if (length > maximum) throw new Error("JSON input grew beyond its bound");
    return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes.subarray(0, length)));
  } catch (error) {
    if (optional && errorCode(error) === "ENOENT") return null;
    throw error;
  } finally {
    await handle?.close();
  }
}

export async function atomicJson(filename: string, value: unknown) {
  const contents = JSON.stringify(value);
  if (contents === undefined) throw new Error("observer checkpoint exceeds its byte budget");
  await atomicJsonText(filename, contents);
}

export async function atomicJsonText(filename: string, contents: string) {
  await assertOwnedUnlinkedPath(repositoryRoot, filename, "observer output");
  const temporary = `${filename}.${randomUUID()}.next`;
  if (Buffer.byteLength(contents) > checkpointLimit)
    throw new Error("observer checkpoint exceeds its byte budget");
  await mkdir(path.dirname(filename), { recursive: true });
  try {
    await writeFile(temporary, contents, { flag: "wx" });
    await rename(temporary, filename);
  } finally {
    await rm(temporary, { force: true });
  }
}

export { withCheckpointLock } from "./observer-checkpoint-storage.mts";

interface InspectionBounds {
  deadline: number;
  now: () => number;
}
async function inspectCoreJson(
  cli: string,
  directory: string,
  bytes: Buffer,
  command: string,
  argumentsFor: (input: string) => string[],
  bounds?: InspectionBounds,
): Promise<unknown> {
  const inputLimit = command === "catalog.inspect-proposal" ? 16 * 1024 * 1024 : 4 * 1024 * 1024;
  if (bytes.length > inputLimit)
    throw new ObservationFailure(
      "core-input-size",
      "Core inspection input exceeds its existing byte boundary",
    );
  const input = path.join(directory, `core-inspection-${randomUUID()}.json`);
  await mkdir(path.dirname(input), { recursive: true });
  let batchTimeout = false;
  try {
    await writeFile(input, bytes, { flag: "wx" });
    const remaining = bounds ? Math.floor(bounds.deadline - bounds.now()) : Infinity;
    batchTimeout = remaining < 30000;
    const timeout = Math.min(30000, remaining);
    if (!Number.isFinite(timeout) || timeout < 1)
      throw new ObservationFailure("budget", "Core inspection admission exhausted");
    const output = execFileSync(cli, argumentsFor(input), {
      encoding: "utf8",
      windowsHide: true,
      timeout,
      maxBuffer: 4 * 1024 * 1024,
      stdio: ["ignore", "pipe", "pipe"],
    });
    const envelope: unknown = JSON.parse(output);
    if (!isRecord(envelope) || envelope.command !== command || envelope.ok !== true)
      throw new ObservationFailure(
        "core-policy",
        "Core did not return the expected successful inspection",
      );
    return envelope.data;
  } catch (error) {
    if (batchTimeout && errorCode(error) === "ETIMEDOUT")
      throw new ObservationFailure(
        "budget",
        "Observation opportunity exhausted during Core inspection",
      );
    throw error;
  } finally {
    await rm(input, { force: true });
  }
}

export async function inspectCatalogDefinitions(
  cli: string,
  directory: string,
  bytes: Buffer,
  bounds?: InspectionBounds,
) {
  const report = await inspectCoreJson(
    cli,
    directory,
    bytes,
    "catalog.inspect-proposal",
    (input) => ["--json", "catalog", "inspect-proposal", input],
    bounds,
  );
  return catalogObservationDefinitionHashes(report, bytes);
}

/** Both hashes remain distinct contracts; observation guards require the canonical one. */
export function catalogObservationDefinitionHashes(report: unknown, bytes: Buffer) {
  const sha256 = createHash("sha256").update(bytes).digest("hex");
  if (
    !isRecord(report) ||
    report.format_version !== 1 ||
    report.input_sha256 !== sha256 ||
    report.input_bytes !== bytes.length ||
    !Array.isArray(report.ports)
  )
    throw new ObservationFailure(
      "core-binding",
      "Core catalog receipt differs from the exact reviewed input bytes",
    );
  const hashes = new Map<string, string>();
  const ports: unknown[] = report.ports;
  for (const port of ports) {
    if (
      !isRecord(port) ||
      typeof port.port_id !== "string" ||
      typeof port.observation_definition_sha256 !== "string" ||
      !/^[a-f0-9]{64}$/u.test(port.observation_definition_sha256) ||
      hashes.has(port.port_id)
    )
      throw new ObservationFailure(
        "core-binding",
        "Core catalog receipt has invalid or duplicate definition identities",
      );
    hashes.set(port.port_id, port.observation_definition_sha256);
  }
  return hashes;
}

export async function projectObservation(
  cli: string,
  config: ObserverConfig,
  directory: string,
  observation: Observation,
  bounds?: InspectionBounds,
): Promise<unknown> {
  return projectObservedFacts(cli, config, directory, observation, bounds);
}

/** Reuse the same Core projection when the caller already collected bounded facts;
 * this entry does not construct cadence or scheduling policy. */
export async function projectObservedFacts(
  cli: string,
  config: Pick<ObserverConfig, "port_id" | "repository_id">,
  directory: string,
  observation: Observation,
  bounds?: InspectionBounds,
): Promise<unknown> {
  return inspectCoreJson(
    cli,
    directory,
    Buffer.from(JSON.stringify(observation)),
    "catalog.inspect-observation",
    (input) => [
      "--json",
      "catalog",
      "inspect-observation",
      config.port_id,
      input,
      "--repository-id",
      String(config.repository_id),
    ],
    bounds,
  );
}

export async function projectProviderObservation(
  cli: string,
  portId: string,
  directory: string,
  observation: Record<string, unknown>,
  bounds?: InspectionBounds,
): Promise<unknown> {
  return inspectCoreJson(
    cli,
    directory,
    Buffer.from(JSON.stringify(observation)),
    "catalog.inspect-observation",
    (input) => ["--json", "catalog", "inspect-observation", portId, input, "--provider-facts"],
    bounds,
  );
}

async function main(args: string[]) {
  const parsed = new Map<string, string>();
  for (let index = 0; index < args.length; index += 2) {
    const key = args[index];
    const value = args[index + 1];
    if (
      key === undefined ||
      !["--config", "--state", "--report", "--cli"].includes(key) ||
      !value ||
      parsed.has(key)
    )
      throw new Error(
        "usage: observe-configured-upstream.mts --cli EXECUTABLE [--config FILE] [--state FILE] [--report FILE]",
      );
    parsed.set(key, value);
  }
  if (!parsed.has("--cli")) throw new Error("the reviewed standalone core-backed CLI is required");
  const configPath = await assertOwnedUnlinkedPath(
    repositoryRoot,
    path.resolve(
      parsed.get("--config") ?? path.join(repositoryRoot, "release/upstream-observer.json"),
    ),
    "observer configuration",
  );
  const config = validateObserverConfig(await boundedJson(configPath, 16_384));
  const directory = path.join(repositoryRoot, "work/upstream-observer", observationHash(config));
  const workRoot = path.join(repositoryRoot, "work");
  await mkdir(workRoot, { recursive: true });
  const statePath = await assertOwnedUnlinkedPath(
    workRoot,
    path.resolve(parsed.get("--state") ?? path.join(directory, "checkpoint.json")),
    "observer checkpoint",
  );
  const reportPath = await assertOwnedUnlinkedPath(
    workRoot,
    path.resolve(parsed.get("--report") ?? path.join(directory, "report.json")),
    "observer report",
  );
  const destinations = [statePath, `${statePath}.lock`, reportPath, configPath].map(
    (value: string) => (process.platform === "win32" ? value.toLowerCase() : value),
  );
  if (new Set(destinations).size !== destinations.length)
    throw new Error("observer configuration, checkpoint, lock and report must have distinct paths");
  await withCheckpointLock(statePath, async () => {
    const checkpoint = decodeStoredObserverCheckpoint(
      await boundedJson(statePath, checkpointLimit, true),
    );
    const priorReport = await boundedJson(reportPath, checkpointLimit, true);
    if (
      priorReport &&
      (!isRecord(priorReport) ||
        priorReport.format !== 1 ||
        priorReport.config_sha256 !== observationHash(config))
    )
      throw new Error("existing report belongs to another operation or configuration");
    const catalog = await boundedJson(
      path.join(repositoryRoot, "crates/portcove-core/catalog/catalog.json"),
      16 * 1024 * 1024,
    );
    if (!isRecord(catalog) || !Array.isArray(catalog.ports))
      throw new Error("Invalid catalog ports");
    const ports: unknown[] = catalog.ports;
    const port = ports.find((port) => isRecord(port) && port.id === config.port_id);
    if (
      !isRecord(port) ||
      !isRecord(port.release) ||
      (port.release.provider ?? "github") !== "github" ||
      port.release.repository !== config.repository
    )
      throw new Error("configured upstream differs from the existing catalog owner");
    const cli = path.resolve(parsed.get("--cli") ?? "");
    const project = (observation: Observation) =>
      projectObservation(cli, config, path.dirname(statePath), observation);
    const execution = {
      kind: ["schedule", "push", "workflow_dispatch"].includes(process.env.GITHUB_EVENT_NAME ?? "")
        ? process.env.GITHUB_EVENT_NAME
        : "local",
      source_commit: /^[a-f0-9]{40}$/.test(process.env.GITHUB_SHA ?? "")
        ? process.env.GITHUB_SHA
        : null,
      run_id: /^\d{1,24}$/.test(process.env.GITHUB_RUN_ID ?? "") ? process.env.GITHUB_RUN_ID : null,
      run_attempt: /^\d{1,8}$/.test(process.env.GITHUB_RUN_ATTEMPT ?? "")
        ? process.env.GITHUB_RUN_ATTEMPT
        : null,
    };
    const result = await advanceObservation(config, checkpoint, {
      ...(process.env.GITHUB_TOKEN ? { token: process.env.GITHUB_TOKEN } : {}),
      project,
      selectChecksumSources: async (observation: Observation) => {
        const projection = await project(observation);
        if (!isRecord(projection) || !Array.isArray(projection.projections))
          throw new ObservationFailure("core-binding", "Core checksum selection is unavailable");
        return checksumSourcesFromProjections(projection.projections);
      },
      ...(config.format === 2
        ? {
            selectAssetReleases: async (headers: Observation) => {
              const projection = await project(headers);
              if (!isRecord(projection) || !Array.isArray(projection.projections))
                throw new ObservationFailure(
                  "core-binding",
                  "Core candidate selection is unavailable",
                );
              return [
                ...new Set(
                  projection.projections.flatMap((item: unknown) =>
                    isRecord(item) &&
                    Array.isArray(item.hold_reasons) &&
                    !item.hold_reasons.includes("channel-not-offered")
                      ? projectionAssetReleaseIds(item)
                      : [],
                  ),
                ),
              ];
            },
          }
        : {}),
      execution,
      commitContinuation: (checkpoint) => atomicJson(statePath, checkpoint),
      catalogIds: ports.map((port) => {
        if (!isRecord(port) || typeof port.id !== "string")
          throw new Error("Invalid catalog identity");
        return port.id;
      }),
    });
    await atomicJson(statePath, result.checkpoint);
    await atomicJson(reportPath, result.report);
    console.log(
      JSON.stringify({
        transition: result.report.transition,
        stale: result.report.stale,
        facts_sha256: result.report.observation?.facts_sha256 ?? null,
        exception: result.report.exception?.rule ?? null,
        report: path.relative(repositoryRoot, reportPath),
      }),
    );
    if (result.notify_exception) process.exitCode = 1;
  });
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url))
  await main(process.argv.slice(2));
