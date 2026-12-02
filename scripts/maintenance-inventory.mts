/**
 * Read-only maintenance inventory path for #4129 (checkpoint 2).
 *
 * Canonical records at one pinned repository revision and the maintained Core
 * `port-capabilities` assessment are persisted to the maintenance store, then
 * rendered as static JSON and HTML. Nothing outside the store is mutated, and
 * no support, admission or publication claim is made: unavailable facts are
 * reported as unknown with their reason.
 */
import { execFile, spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { channels } from "../apps/desktop/src/catalog-values.generated.ts";
import { isRecord } from "./runtime-values.mts";
import {
  readScheduledArtworkHealth,
  readScheduledMediaArtworkHealth,
} from "./maintenance-artwork-health.mts";
import { inspectCatalogDefinitions } from "./observe-configured-upstream.mts";
import {
  MaintenanceStoreError,
  batchedStatements,
  connectionFromEnvironment,
  defaultDatabaseEnvironment,
  runSql,
} from "./maintenance-store.mts";
import { portCatalogMarkers, portKeyMarkers } from "./roadmap-issue.mts";
import { explicitBlockerFields } from "./roadmap-qualification.mts";
import {
  backlogLifecycleReview,
  dependencyWake,
  issueReconsiderations,
  reconsiderationSql,
  reconsiderationWakeSql,
  targetReconsiderations,
} from "./maintenance-reconsiderations.mts";
import { buildUniverse, type UniverseEntry } from "./maintenance-universe.mts";
import {
  assessmentScope,
  boundVisible,
  loadedCollectorIdentity,
  listingsPath,
  mechanismOf,
  type AssessmentScope,
  type SubjectScope,
} from "./maintenance-assessment-scope.mts";
import {
  attentionConditions,
  readReleaseHealth,
  releaseHealthFacts,
  type ReleaseHealthInput,
} from "./maintenance-release-health.mts";
import {
  readReleaseContent,
  releaseContentAttention,
  releaseContentFacts,
  releaseContentFindings,
  releaseContentUnscannable,
  type ReleaseContentInput,
} from "./maintenance-release-content.mts";
import {
  readUpstreamObservations,
  readObserverOperatingUsage,
  upstreamAttention,
  upstreamObservation,
  managedReleaseEligibilityWindow,
  upstreamSummary,
  type UpstreamInput,
  type UpstreamObservation,
} from "./maintenance-upstream.mts";
import {
  hostedIntakeAttention,
  hostedIntakeObservation,
  hostedIntakeSummary,
  readHostedIntake,
  retainHostedIntakeHandoffs,
  type HostedIntakeObservation,
} from "./maintenance-hosted-intake.mts";
import type { HostedStatusAll } from "./hosted-discovery-intake.mts";
import type { GitHubCredential } from "./github-client.mts";
import { sanitizeOperationError } from "./github-operation.mts";
import { collectRoadmapInventoryWithRecollection } from "./roadmap-inventory.mts";
import {
  disabledCapabilities,
  handoffCollectionSql,
  handoffEntry,
  handoffGuidance,
  handoffRegistry,
  hostedIntakeHandoffs,
  nextAction,
  openHandoffs,
  openHandoffsSql,
  parseHandoffSubject,
  readOpenHandoffs,
  recordHandoffOperations,
  releaseContentHandoffs,
  releaseHealthHandoffs,
  renderHandoffs,
  upstreamHandoffs,
  withoutHandoff,
  type HandoffCondition,
  type HandoffSource,
  type OpenHandoff,
} from "./maintenance-handoffs.mts";

import { readBoundedPublicBuildInputFile } from "./release-public-build-inputs.mts";
import {
  managedInterventionEvidenceLimit,
  readManagedInterventionEvidence,
  scopedManagedInterventions,
  type ManagedInterventionEvidence,
} from "./maintenance-interventions.mts";
import {
  collectProgress,
  validateProgressSources,
  type ProgressCollection,
  type ProgressSource,
} from "./upstream-progress.mts";
import {
  progressCollectionSql,
  progressReportQuery,
  progressOptedOutRepositoriesQuery,
  visibleProgress,
  type StoredProgress,
} from "./maintenance-progress.mts";

const repositoryRoot = fileURLToPath(new URL("..", import.meta.url));
export const defaultSamplePath = path.join(
  repositoryRoot,
  "scripts",
  "maintenance-store",
  "sample-v1.json",
);
export const inventoryFormatVersion = 1;
const portIdPattern = /^[a-z0-9][a-z0-9-]{0,127}$/u;

/** Declared sources the store cannot yet observe, with the exact reason. */
export const unsupportedSources = [
  ["issues", "No maintained export of full issue rows; doctor retains counts only."],
  ["project", "No maintained export of Project item field values."],
  ["upstream-observations", "Observer checkpoints are cache-only and not yet joined."],
  ["release-health", "Monitor history is cache-only and not yet joined."],
  [
    "release-content",
    "Not collected; collect --all --release-content reads the latest scheduled main release-content scan report.",
  ],
  [
    "hosted-intake",
    "Not collected; collect --all --hosted-intake reads #177 through the executor's read-only status.",
  ],
  [
    "definition-publication",
    "Not collected; collect --all --publication reads the definitions committed on main.",
  ],
  [
    "definition-delivery",
    "Not collected; collect --all --delivery verifies the appointed definition location through Core.",
  ],
  [
    "released-client",
    "Not collected; collect --all --released-client reads the live catalog through the official released Preview.",
  ],
] as const;

export interface InventorySample {
  format_version: 1;
  ports: string[];
}

export function readSample(file = defaultSamplePath): InventorySample {
  const value = JSON.parse(readFileSync(file, "utf8")) as Partial<InventorySample>;
  if (
    value.format_version !== 1 ||
    !Array.isArray(value.ports) ||
    !value.ports.length ||
    value.ports.length > 200 ||
    !value.ports.every((id) => typeof id === "string" && portIdPattern.test(id)) ||
    new Set(value.ports).size !== value.ports.length
  )
    throw new MaintenanceStoreError("Inventory sample must list 1-200 unique port IDs (format 1)");
  return value as InventorySample;
}

/** Stable JSON: object keys sorted, so equal facts hash equally on every host. */
export function canonicalJson(value: unknown): string {
  // JSON.stringify semantics: undefined object members are omitted, undefined items become null.
  if (Array.isArray(value))
    return `[${value.map((item) => (item === undefined ? "null" : canonicalJson(item))).join(",")}]`;
  if (value && typeof value === "object")
    return `{${Object.keys(value)
      .filter((key) => (value as Record<string, unknown>)[key] !== undefined)
      .sort()
      .map(
        (key) => `${JSON.stringify(key)}:${canonicalJson((value as Record<string, unknown>)[key])}`,
      )
      .join(",")}}`;
  return JSON.stringify(value) ?? "null";
}

export const sha256 = (text: string | Buffer) => createHash("sha256").update(text).digest("hex");

function git(args: string[]) {
  const result = spawnSync("git", args, {
    cwd: repositoryRoot,
    encoding: "utf8",
    timeout: 60_000,
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.error || result.status !== 0)
    throw new MaintenanceStoreError(
      `git ${args[0]} failed: ${result.stderr?.trim() ?? result.error?.message}`,
    );
  return result.stdout;
}

/** Every tracked blob's object ID at a revision, by repository path. */
function committedBlobs(revision: string) {
  const blobs = new Map<string, string>();
  for (const entry of git(["ls-tree", "-r", "-z", "--full-tree", revision]).split("\0")) {
    const match = /^[0-7]{6} blob ([0-9a-f]{40,64})\t(.+)$/su.exec(entry);
    if (match) blobs.set(match[2]!, match[1]!);
  }
  return blobs;
}

/** Paths that differ from `HEAD` in the checkout, tracked or not. */
function dirtyPaths() {
  const paths = new Set<string>();
  const entries = git(["status", "--porcelain=v1", "-z", "--untracked-files=all"]).split("\0");
  for (let index = 0; index < entries.length; index++) {
    const entry = entries[index]!;
    if (entry.length < 4) continue;
    paths.add(entry.slice(3));
    // A rename or copy is followed by its original path.
    if (entry[0] === "R" || entry[0] === "C") paths.add(entries[++index] ?? "");
  }
  return paths;
}

/** A file's exact bytes at a commit; fails when the commit or path is unavailable locally. */
function committedBytes(revision: string, file: string) {
  if (!/^[a-f0-9]{40}$/u.test(revision)) throw new MaintenanceStoreError("Invalid commit identity");
  const result = spawnSync("git", ["show", `${revision}:${file}`], {
    cwd: repositoryRoot,
    timeout: 60_000,
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.error || result.status !== 0)
    throw new MaintenanceStoreError(
      `${file} at ${revision} is unavailable in this checkout: ${String(
        result.stderr ?? result.error?.message ?? "",
      )
        .trim()
        .slice(0, 500)}`,
    );
  return result.stdout;
}

/** An authored record exactly as committed at the pinned revision; null only when the path is absent. */
function committedRecord(revision: string, id: string): unknown {
  const file = `crates/portcove-core/catalog/ports/${id}.json`;
  if (!git(["ls-tree", "--name-only", revision, "--", file]).trim()) return null;
  return parseJson(git(["show", `${revision}:${file}`]), `authored record ${id}`);
}

function parseJson(text: string, what: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    throw new MaintenanceStoreError(`${what} is not valid JSON`);
  }
}

function committedOperationalDefinition(revision: string) {
  const catalog = JSON.parse(
    git(["show", `${revision}:crates/portcove-core/catalog/catalog.json`]),
  ) as {
    ports: { id: string; release?: { curated?: Record<string, unknown> } }[];
    source_catalog?: { qualification?: { scope?: { port_id?: string } }[] };
  };
  return {
    ids: new Set(catalog.ports.map((port) => port.id)),
    curated: new Map(
      catalog.ports.map((port) => [port.id, Object.keys(port.release?.curated ?? {})]),
    ),
    qualification: catalog.source_catalog?.qualification ?? [],
  };
}

export interface CapabilityObservation {
  ok: boolean;
  report?: unknown;
  error?: { code: string; message: string };
}

/** Core refusals that describe the port itself; any other failure is a collection gap. */
export const subjectScopedRefusals: ReadonlySet<string> = new Set(["not_found"]);

export const isolationScope = "fresh-empty-library-preferences-diagnostics-lock";

/**
 * Run the CLI with its own empty library, preferences, diagnostics and runtime
 * lock (the CLI's maintained isolation overrides), so a collection never
 * touches or rotates the maintainer's real Portcove state.
 */
/** A Core process exceeded its time or output budget; the read said nothing about its ports. */
export class CoreBudgetExceeded extends MaintenanceStoreError {
  readonly budget: "time" | "output";
  constructor(budget: "time" | "output", command: string) {
    super(`portcove ${command} exceeded its ${budget} budget`);
    this.budget = budget;
  }
}

/** Per-process budgets for an isolated Core read. */
export interface CoreBudget {
  timeoutMs: number;
  maxBufferBytes: number;
}
/**
 * The whole Core read's deadline. Splitting can run up to 2n-1 processes for an
 * n-port chunk, so the read as a whole is bounded too: no process starts after
 * the deadline, each process's time budget is cut to what remains, and ports
 * not read by then are gaps. With the 15-minute collection transaction this
 * stays inside the hosted step's 40 minutes.
 */
export const coreReadDeadlineMs = 15 * 60_000;

export const defaultCoreBudget: CoreBudget = {
  timeoutMs: 120_000,
  maxBufferBytes: 16 * 1024 * 1024,
};

/**
 * The environment a downloaded client runs with: the platform basics and the
 * host's proxy and trust settings, never the collector's tokens or database.
 */
export function clientEnvironment(environment: NodeJS.ProcessEnv, root: string) {
  return {
    ...Object.fromEntries(
      Object.entries(environment).filter(([name]) =>
        /^(?:PATH|HTTPS?_PROXY|NO_PROXY|https?_proxy|no_proxy|SSL_CERT_FILE|SSL_CERT_DIR|SYSTEMROOT|SystemRoot)$/u.test(
          name,
        ),
      ),
    ),
    TMPDIR: root,
  };
}

/** A `portcove --json` envelope. */
export interface CliEnvelope {
  ok?: unknown;
  data?: unknown;
  error?: { code?: unknown; message?: unknown } | null;
}

async function isolatedCli(
  cli: string,
  args: string[],
  budget: CoreBudget = defaultCoreBudget,
  onOutputBytes?: (bytes: number) => void,
  /** A caller-owned root whose library persists across commands; not removed here. */
  sharedRoot?: string,
  /** Run a downloaded client with only the platform basics, never the collector's credentials. */
  minimalEnvironment = false,
): Promise<CliEnvelope> {
  // Core refuses paths below a symlink (macOS /var, a linked TMPDIR) and diagnostics
  // would then fall back to the platform directory, so the root is a resolved real path.
  const root =
    sharedRoot ?? mkdtempSync(path.join(realpathSync(os.tmpdir()), "portcove-inventory-"));
  try {
    const library = path.join(root, "library");
    const home = path.join(root, "home");
    const result = await new Promise<{ status: number | null; stdout: string; stderr: string }>(
      (resolve, reject) => {
        execFile(
          cli,
          ["--library", library, "--json", ...args],
          {
            encoding: "utf8",
            timeout: budget.timeoutMs,
            maxBuffer: budget.maxBufferBytes,
            windowsHide: true,
            env: {
              ...(minimalEnvironment ? clientEnvironment(process.env, root) : process.env),
              PORTCOVE_PREFERENCES: path.join(root, "config", "preferences.json"),
              PORTCOVE_APPLICATION_RUNTIME_LOCK: path.join(root, "config", "runtime.lock"),
              // Defence in depth on Linux and macOS: a platform-directory fallback also stays
              // inside the root. Windows resolves known folders without these variables, so
              // there isolation rests on the two overrides above preparing successfully.
              HOME: home,
              USERPROFILE: home,
              XDG_CONFIG_HOME: path.join(home, "config"),
              XDG_DATA_HOME: path.join(home, "data"),
              XDG_CACHE_HOME: path.join(home, "cache"),
              XDG_STATE_HOME: path.join(home, "state"),
              APPDATA: path.join(home, "roaming"),
              LOCALAPPDATA: path.join(home, "local"),
            },
          },
          (error, stdout, stderr) => {
            if ((error?.code as unknown) === "ERR_CHILD_PROCESS_STDIO_MAXBUFFER")
              reject(new CoreBudgetExceeded("output", args[0] ?? "command"));
            else if (error?.killed) reject(new CoreBudgetExceeded("time", args[0] ?? "command"));
            else if (error && (error.signal || typeof error.code !== "number"))
              reject(new MaintenanceStoreError(`portcove ${args[0]} did not finish`));
            else {
              onOutputBytes?.(Buffer.byteLength(stdout));
              resolve({ status: error ? (error.code as number) : 0, stdout, stderr });
            }
          },
        );
      },
    );
    let parsed: unknown;
    try {
      parsed = JSON.parse(result.stdout);
    } catch {
      throw new MaintenanceStoreError(
        `portcove ${args[0]} output is not valid JSON (exit ${result.status}): ${result.stderr.trim().slice(0, 2000)}`,
      );
    }
    const envelope = parsed as CliEnvelope;
    if (typeof envelope.ok !== "boolean" || envelope.ok !== (result.status === 0))
      throw new MaintenanceStoreError(`portcove ${args[0]} returned an inconsistent envelope`);
    return envelope;
  } finally {
    if (!sharedRoot) rmSync(root, { recursive: true, force: true });
  }
}

/** Ports per Core process when the CLI offers the batch read; bounds each process's output. */
export const coreBatchSize = 200;
/** Argument characters per batch process, well under the Windows command-line limit. */
export const coreBatchArgumentChars = 24_000;

/**
 * Core assessments for many ports. With `port-capabilities-batch` one process
 * loads the catalog once per chunk of at most `coreBatchSize` ports and
 * `coreBatchArgumentChars` argument characters; each port's report, or its
 * refusal code and message, is what the single-port command returns. A
 * refused envelope records every port of its chunk as that failure, as the
 * single-port command would for each; output that is not a valid envelope
 * stops the collection, which then records nothing. Without the batch
 * command, one process per port.
 */
export async function coreCapabilitiesMany(
  cli: string,
  ids: readonly string[],
  options: {
    batch: boolean;
    concurrency: number;
    onProcess?: () => void;
    /** Per-process budgets; the defaults otherwise. */
    budget?: CoreBudget;
    /** Each batch process's output size, and each split of a chunk that exceeded a budget. */
    onOutputBytes?: (bytes: number) => void;
    onSplit?: (ports: number) => void;
    /** Milliseconds the whole read may take; `coreReadDeadlineMs` otherwise. */
    deadlineMs?: number;
  },
): Promise<Map<string, CapabilityObservation>> {
  const deadline = performance.now() + (options.deadlineMs ?? coreReadDeadlineMs);
  const results = new Map<string, CapabilityObservation>();
  if (!options.batch) {
    const read = await mapBounded(ids, options.concurrency, async (id) => {
      // An older CLI reads one port per process; no process starts after the deadline.
      if (performance.now() >= deadline)
        return [
          id,
          {
            ok: false,
            error: {
              code: "core-read-deadline",
              message: "The Core read reached its deadline before this port",
            },
          },
        ] as const;
      options.onProcess?.();
      return [id, await coreCapabilities(cli, id)] as const;
    });
    for (const [id, observation] of read) results.set(id, observation);
    return results;
  }
  const chunks: string[][] = [];
  let chars = 0;
  for (const id of ids) {
    const cost = id.length + " --port ".length;
    const last = chunks.at(-1);
    if (!last || last.length >= coreBatchSize || chars + cost > coreBatchArgumentChars) {
      chunks.push([id]);
      chars = cost;
    } else {
      last.push(id);
      chars += cost;
    }
  }
  const failure = (code: unknown, message: unknown): CapabilityObservation => ({
    ok: false,
    error: {
      code: typeof code === "string" ? code : "unknown",
      message: typeof message === "string" ? message : "",
    },
  });
  // A chunk that exceeds its time or output budget is split in half, down to
  // single ports, so one slow or oversized port cannot fail every scheduled run.
  // A single port that still exceeds it is a gap: the run is partial and the
  // next one reads everything again.
  const read = async (chunk: string[]): Promise<void> => {
    const remaining = Math.floor(deadline - performance.now());
    if (remaining <= 0) {
      for (const id of chunk)
        results.set(
          id,
          failure("core-read-deadline", "The Core read reached its deadline before this port"),
        );
      return;
    }
    options.onProcess?.();
    const budget = options.budget ?? defaultCoreBudget;
    let envelope: Awaited<ReturnType<typeof isolatedCli>>;
    try {
      envelope = await isolatedCli(
        cli,
        ["port-capabilities-batch", ...chunk.flatMap((id) => ["--port", id])],
        { ...budget, timeoutMs: Math.min(budget.timeoutMs, remaining) },
        options.onOutputBytes,
      );
    } catch (error) {
      if (!(error instanceof CoreBudgetExceeded)) throw error;
      if (performance.now() >= deadline) {
        for (const id of chunk)
          results.set(
            id,
            failure("core-read-deadline", "The Core read reached its deadline before this port"),
          );
        return;
      }
      if (chunk.length === 1) {
        results.set(
          chunk[0]!,
          failure(
            `batch-${error.budget}-budget`,
            `Core exceeded its ${error.budget} budget for this port`,
          ),
        );
        return;
      }
      options.onSplit?.(chunk.length);
      const half = Math.ceil(chunk.length / 2);
      await read(chunk.slice(0, half));
      await read(chunk.slice(half));
      return;
    }
    if (!envelope.ok) {
      for (const id of chunk)
        results.set(id, failure(envelope.error?.code, envelope.error?.message));
      return;
    }
    const reports = (envelope.data as { reports?: unknown } | undefined)?.reports;
    if (
      !Array.isArray(reports) ||
      reports.length !== chunk.length ||
      reports.some((entry, index) => !isRecord(entry) || entry.port_id !== chunk[index])
    )
      throw new MaintenanceStoreError("portcove port-capabilities-batch returned other ports");
    for (const entry of reports as {
      port_id: string;
      ok: boolean;
      report?: unknown;
      error?: { code?: unknown; message?: unknown };
    }[])
      results.set(
        entry.port_id,
        entry.ok === true
          ? { ok: true, report: entry.report }
          : failure(entry.error?.code, entry.error?.message),
      );
  };
  await mapBounded(chunks, options.concurrency, read);
  return results;
}

/** The maintained Core assessment, read with fully isolated host state. */
export async function coreCapabilities(cli: string, id: string): Promise<CapabilityObservation> {
  const envelope = await isolatedCli(cli, ["port-capabilities", id]);
  return envelope.ok
    ? { ok: true, report: envelope.data }
    : {
        ok: false,
        error: {
          code: typeof envelope.error?.code === "string" ? envelope.error.code : "unknown",
          message: typeof envelope.error?.message === "string" ? envelope.error.message : "",
        },
      };
}

interface Feature {
  feature: string;
  mode: string;
  explanation: string;
  next_step: string;
}
interface Route {
  route: string;
  features: Feature[];
}

/** Bump when `capabilityResult` changes how a Core report becomes a state or explanation. */
export const capabilityProjectionVersion = 1;

/** Project Core's report without reinterpreting it: routes, features, modes and Core's own words. */
export function capabilityResult(observation: CapabilityObservation) {
  if (!observation.ok)
    return {
      state: `unassessed.${observation.error?.code ?? "unknown"}`,
      explanation: { error: observation.error },
    };
  const report = observation.report as {
    format_version: number;
    routes: Route[];
    detail_problems: string[];
  };
  const routes = report.routes.map((route) => ({
    route: route.route,
    features: route.features.map(({ feature, mode, explanation, next_step }) => ({
      feature,
      mode,
      explanation,
      next_step,
    })),
  }));
  const managedSetup =
    routes
      .find((route) => route.route === "managed")
      ?.features.find((feature) => feature.feature === "setup")?.mode ?? "unknown";
  return {
    state: `managed-setup.${managedSetup}`,
    explanation: {
      report_format: report.format_version,
      routes,
      detail_problems: report.detail_problems,
    },
  };
}

/** Use the executable's runtime identity for its own assessment. */
export async function readAssessmentPlatform(cli: string, supportedPlatforms: readonly unknown[]) {
  const envelope = await isolatedCli(cli, ["doctor"]);
  const { platform } = (envelope.data ?? {}) as { platform?: unknown };
  if (
    !envelope.ok ||
    typeof platform !== "string" ||
    !/^[a-z0-9]+(-[a-z0-9]+)*$/u.test(platform) ||
    !supportedPlatforms.includes(platform)
  )
    throw new MaintenanceStoreError("Portcove doctor did not identify a supported host platform");
  return platform;
}

const literal = (value: string) => `'${value.replaceAll("'", "''")}'`;
const jsonLiteral = (value: unknown) => `${literal(canonicalJson(value))}::jsonb`;

export interface CollectedSubject {
  id: string;
  record: unknown;
  operational: boolean;
  qualification: unknown[];
  observationDefinitionSha256?: string | undefined;
  curatedPlatforms?: string[] | undefined;
  /** Null when a selective run reused the subject's unchanged Core result without calling Core. */
  capabilities: CapabilityObservation | null;
  /** The subject's scoped reuse key; a read under it records the subject's reuse binding. */
  scope?: SubjectScope | undefined;
}

/**
 * Whether a Core build's claimed source can be trusted: its recorded revision is
 * this checkout's, every path that defines Core is clean, and the compiled
 * catalog and features are the ordinary ones. One rule for the run's stated
 * binding and for keying its semantics.
 */
export function coreBindingVerified(
  producer:
    | Pick<CoreProducer, "source_revision" | "catalog_override" | "features">
    | null
    | undefined,
  revision: string,
  coreSourceClean: boolean | undefined,
) {
  return (
    !!producer &&
    producer.source_revision === revision &&
    coreSourceClean === true &&
    !producer.catalog_override &&
    producer.features.length === 0
  );
}

/** A selective run must follow a full read under the same key no older than this. */
export const fullReassessmentDays = 7;

/** Repository paths whose content defines what Core computes (code, embedded catalog, toolchain). */
export const coreSemanticPaths = [
  "crates",
  "Cargo.toml",
  "Cargo.lock",
  "rust-toolchain.toml",
  "vendor",
];

/**
 * Whether a catalog observation became visible between two times: Core shows
 * clock-dated observations only once their `observed_at` (seconds) has passed,
 * so its output can change with no input changing. Any such value in the
 * window forces a full read. Conservative: every `observed_at` counts.
 */
export function clockWindowCrossed(
  documents: readonly unknown[],
  afterSeconds: number,
  nowSeconds: number,
) {
  const visit = (value: unknown): boolean => {
    if (Array.isArray(value)) return value.some(visit);
    if (value && typeof value === "object")
      return Object.entries(value).some(
        ([key, item]) =>
          (key === "observed_at" &&
            typeof item === "number" &&
            item > afterSeconds &&
            item <= nowSeconds) ||
          visit(item),
      );
    return false;
  };
  return documents.some(visit);
}

/** The latest Core run of a source and its latest complete full read, as the store holds them. */
export interface ReuseHistory {
  latest: { coverage: string; reuse_key: string | null } | null;
  full_started_at: string | null;
}

/**
 * Plans a Core run. Selective reuse needs a verified build, a complete latest
 * run, a complete full read within `fullReassessmentDays` (the periodic full
 * reconciliation) and the store's due selection; otherwise the run is full and
 * says why. A subject is reused only when the store did not select it (same
 * scoped key, catalog fact and result, no clock value visible since its read)
 * and its Core result and catalog fact are unchanged members of the decided
 * baselines.
 */
export function planReassessment(input: {
  requested: "full" | "changed";
  /** The run's base key (mechanism, shared data and policy); null when the build is unverified. */
  reuseKey: string | null;
  history: ReuseHistory | null;
  now: Date;
  /** Subjects the store selected for a Core read, with its reason; null when not asked. */
  due: ReadonlyMap<string, string> | null;
  subjects: readonly { key: string; catalogDigest: string }[];
  catalogMembers: ReadonlyMap<string, string>;
  coreMembers: ReadonlyMap<string, string>;
}): { reassessment: Reassessment; reused: Set<string>; reason: string } {
  const full = (reason: string) => ({
    reassessment: { mode: "full" as const, reuseKey: input.reuseKey },
    reused: new Set<string>(),
    reason,
  });
  if (input.requested === "full") return full("full read requested");
  if (input.reuseKey === null)
    return full(
      "the Core build's source binding is not verified, so its semantics cannot be keyed",
    );
  const latest = input.history?.latest;
  if (!latest || latest.coverage !== "complete")
    return full("the latest Core run is not a complete read");
  const fullAt = input.history?.full_started_at ? Date.parse(input.history.full_started_at) : NaN;
  if (!Number.isFinite(fullAt) || input.now.getTime() - fullAt > fullReassessmentDays * 86_400_000)
    return full(`no complete full read within ${fullReassessmentDays} days`);
  if (input.due === null) return full("the store's due selection is unavailable");
  const due = input.due;
  const reused = new Set(
    input.subjects
      .filter(
        ({ key, catalogDigest }) =>
          !due.has(key) &&
          input.coreMembers.has(key) &&
          input.catalogMembers.get(key) === catalogDigest,
      )
      .map(({ key }) => key),
  );
  return reused.size
    ? {
        reassessment: { mode: "selective", reuseKey: input.reuseKey },
        reused,
        reason: `${reused.size} subjects reused under unchanged scoped dependencies; ${input.subjects.length - reused.size} read`,
      }
    : full("every subject's scoped dependencies changed or are due");
}

/** Counts of the store's due reasons, for the collection result. */
export function dueReasons(due: ReadonlyMap<string, string>) {
  const counts: Record<string, number> = {};
  for (const reason of due.values()) counts[reason] = (counts[reason] ?? 0) + 1;
  return counts;
}

/** The authored catalog fact of one subject, as stored by `catalog-records`. */
export function catalogFactOf(
  subject: Pick<
    CollectedSubject,
    "record" | "operational" | "qualification" | "observationDefinitionSha256" | "curatedPlatforms"
  >,
) {
  return {
    authored_record: subject.record,
    operational_definition: subject.operational,
    scoped_qualification: subject.qualification,
    ...(subject.observationDefinitionSha256
      ? { observation_definition_sha256: subject.observationDefinitionSha256 }
      : {}),
    ...(subject.curatedPlatforms?.length ? { curated_platforms: subject.curatedPlatforms } : {}),
  };
}

/** A Core run's reassessment: every subject read, or unchanged subjects reused under one key. */
export interface Reassessment {
  mode: "full" | "selective";
  /** The Core semantics this run read under; reuse is valid only under the same key. */
  reuseKey: string | null;
}

/** The fields of the maintained issue inventory this source reads. */
export interface IssueInventory {
  repository: string;
  observed_at: string;
  total: number;
  issues: readonly {
    id: string;
    number: number;
    title: string;
    url?: string;
    state: string;
    body?: string;
    blockedBy?: {
      nodes: readonly { id?: string; url?: string; number: number; state: string }[];
    };
  }[];
  memberships: readonly {
    project_id: string;
    issue_id: string;
    isArchived: boolean;
    fieldValues: unknown;
  }[];
  /** The configured roadmap Project's node ID: the only Project whose Status records holds and deferrals. */
  roadmap_project_id?: string | undefined;
}

/** Single-select Project field values by field name, as GitHub reports them. */
function projectFields(fieldValues: unknown) {
  const values = fieldValues as { nodes?: unknown[]; pageInfo?: { hasNextPage?: unknown } } | null;
  if (values?.pageInfo?.hasNextPage !== false && values?.pageInfo !== undefined)
    throw new MaintenanceStoreError(
      "Project field values are truncated; the issue inventory is incomplete",
    );
  const nodes = values?.nodes ?? [];
  const fields: Record<string, string> = {};
  for (const node of nodes) {
    const value = node as { name?: unknown; field?: { name?: unknown } };
    if (typeof value.name === "string" && typeof value.field?.name === "string")
      fields[value.field.name] = value.name;
  }
  return fields;
}

/** Issue facts without bodies: state, Project placement, blockers and canonical port markers. */
export function issueFacts(inventory: IssueInventory) {
  if (inventory.total !== inventory.issues.length)
    throw new MaintenanceStoreError("Issue inventory is incomplete");
  const memberships = new Map<string, IssueInventory["memberships"][number][]>();
  for (const membership of inventory.memberships)
    memberships.set(membership.issue_id, [
      ...(memberships.get(membership.issue_id) ?? []),
      membership,
    ]);
  return new Map(
    inventory.issues.map((issue) => [
      `issue:${issue.number}`,
      {
        number: issue.number,
        node_id: issue.id,
        title: issue.title,
        url: issue.url,
        state: issue.state,
        catalog_ids: [...new Set(portCatalogMarkers(issue.body))].sort(),
        port_keys: [...new Set(portKeyMarkers(issue.body))].sort(),
        blocked_by: (issue.blockedBy?.nodes ?? [])
          .map(({ id, url, number, state }) => ({ number, state, node_id: id, url }))
          .sort(
            (left, right) =>
              left.number - right.number ||
              (left.node_id ?? "").localeCompare(right.node_id ?? "", "en"),
          ),
        project: (memberships.get(issue.id) ?? [])
          .map(({ project_id, isArchived, fieldValues }) => ({
            project_id,
            archived: isArchived,
            fields: projectFields(fieldValues),
          }))
          .sort((left, right) => (left.project_id < right.project_id ? -1 : 1)),
        // Present only on an open issue that records explicit fields, so other issues' facts are unchanged.
        ...(() => {
          const fields = issue.state === "OPEN" ? explicitBlockerFields(issue.body) : null;
          return fields ? { reconsideration: fields } : {};
        })(),
      },
    ]),
  );
}

/**
 * The issue and Project collector's own credential, read from the named variable so
 * that it can differ from the credential the other sources read (`GH_TOKEN`). It never
 * falls back to another credential. The variable is removed from this process's
 * environment once read, so no child process (Core CLI, Git, psql) inherits it.
 */
export function takeIssueCredential(
  name: string,
  environment: NodeJS.ProcessEnv = process.env,
): GitHubCredential {
  if (!/^[A-Z_][A-Z0-9_]*$/u.test(name))
    throw new MaintenanceStoreError("--issues-token-env must name an environment variable");
  const token = environment[name]?.trim();
  delete environment[name];
  if (!token)
    throw new MaintenanceStoreError(`Set ${name} to the issue and Project read credential`);
  return { kind: "explicit", token };
}

/**
 * The maintained, completeness-verified issue and Project inventory, read-only. Without
 * an explicit credential it uses the local developer credential like the other sources.
 */
export async function readIssueInventory(credential?: GitHubCredential): Promise<IssueInventory> {
  const { RoadmapClient, validateConfig } = await import("./roadmap.mts");
  const { createRoadmapRequestScope } = await import("./roadmap-capacity-continuation.mts");
  const config = validateConfig(
    JSON.parse(readFileSync(path.join(repositoryRoot, ".github", "roadmap.json"), "utf8")),
  );
  const client = await RoadmapClient.connect(
    config,
    createRoadmapRequestScope({
      allowMutations: false,
      ...(credential ? { credential } : {}),
      ghCommand: process.env.PORTCOVE_ROADMAP_GH,
    }),
  );
  const attempts = { inventoryRecollections: 0 };
  const diagnostic = (status: "pending" | "complete" | "failed", code?: string) => {
    console.error(
      JSON.stringify({
        format: 1,
        kind: "maintenance-issue-inventory-recollection",
        first: { code: "inventory_changed" },
        second: { status, ...(code ? { code } : {}) },
      }),
    );
  };
  try {
    return await collectRoadmapInventoryWithRecollection(
      client,
      async () => {
        const inventory = await client.repositoryIssues({ projectMemberships: true });
        // The configured Project number, as the roadmap doctor resolves it.
        const roadmap = await client.projectDetails(client.projectNumber(undefined));
        if (roadmap.title !== config.project.title)
          throw new MaintenanceStoreError(
            "The configured roadmap Project's identity did not match",
          );
        return {
          roadmap_project_id: roadmap.id,
          repository: inventory.repository,
          observed_at: inventory.observed_at,
          total: inventory.evidence.total ?? -1,
          issues: inventory.issues,
          memberships: inventory.project_memberships ?? [],
        };
      },
      attempts,
      {
        before: () => diagnostic("pending"),
        after: (status, error) =>
          diagnostic(status, status === "failed" ? sanitizeOperationError(error).code : undefined),
      },
    );
  } catch (error) {
    if (!attempts.inventoryRecollections) throw error;
    throw new MaintenanceStoreError(
      `Issue and Project inventory recollection failed (${sanitizeOperationError(error).code}).`,
    );
  }
}

/** The appointed official metadata location (docs/DEFINITION-DELIVERY.md). */
export const officialMetadataLocation = "https://boburning.github.io/portcove/catalog/metadata/";

export interface PublicationObservation {
  /** Core's inspection of the publication bundle exported from the pinned revision. */
  inspection: { index_sha256?: unknown; definitions?: unknown };
}

/** Mirrors Core's definition index identity components, which are bounded ASCII. */
function validDefinitionIdentity(value: unknown): value is string {
  return (
    typeof value === "string" &&
    value.length >= 1 &&
    value.length <= 255 &&
    !/[^a-z0-9-]/u.test(value)
  );
}

function definitionKey(definition: Record<string, unknown>, origin: string) {
  const namespace = definition.namespace;
  const id = definition.stable_id;
  if (!validDefinitionIdentity(namespace) || !validDefinitionIdentity(id))
    throw new MaintenanceStoreError(`Unsupported definition identity in the ${origin}`);
  const key = `definition:${namespace}/${id}`;
  // The store's subject key bound includes the kind and component separator.
  if (key.length > 300)
    throw new MaintenanceStoreError(
      `Definition identity exceeds the maintenance key bound in the ${origin}`,
    );
  return key;
}

/**
 * The definitions committed on main, per identity. What the appointed
 * location serves is a separate source (`definition-delivery`), read only
 * through Core's client verification: an HTTP status never says a definition
 * is or is not published.
 */
export function publicationFacts(observation: PublicationObservation) {
  const definitions = observation.inspection.definitions;
  if (!Array.isArray(definitions) || typeof observation.inspection.index_sha256 !== "string")
    throw new MaintenanceStoreError("Unsupported definition publication inspection");
  const facts = new Map<string, unknown>();
  for (const definition of definitions as Record<string, unknown>[])
    facts.set(definitionKey(definition, "publication inspection"), {
      main: {
        index_sha256: observation.inspection.index_sha256,
        revision: definition.revision ?? null,
        definition_target: definition.definition_target ?? null,
        policy_target: definition.policy_target ?? null,
        policy_revision: definition.policy_revision ?? null,
        launch_revision: definition.launch_revision ?? null,
      },
    });
  return { facts, gaps: [] as SourceGap[], expected: definitions.length };
}

/** Core's read-only client verification of the appointed definition location. */
export interface DefinitionDeliveryInspection {
  format_version: 1;
  metadata_base_url: string | null;
  serving:
    | "verified"
    | "not_served"
    | "incomplete"
    | "unreachable"
    | "expired"
    | "verification_failed"
    | "requires_newer_portcove"
    | "not_configured";
  reason: string | null;
  provenance: { index_sha256: string; timestamp_version: number } | null;
  definitions: {
    namespace: string;
    stable_id: string;
    revision: number;
    target: string;
    sha256: string | null;
    length: number | null;
  }[];
}

const deliveryServing = new Set([
  "verified",
  "requires_newer_portcove",
  "not_served",
  "incomplete",
  "unreachable",
  "expired",
  "verification_failed",
  "not_configured",
]);

function isDeliveryInspection(value: unknown): value is DefinitionDeliveryInspection {
  if (!value || typeof value !== "object") return false;
  const inspection = value as Record<string, unknown>;
  const provenance = inspection.provenance as Record<string, unknown> | null;
  return (
    inspection.format_version === 1 &&
    typeof inspection.serving === "string" &&
    deliveryServing.has(inspection.serving) &&
    (inspection.reason === null || typeof inspection.reason === "string") &&
    Array.isArray(inspection.definitions) &&
    (inspection.serving === "verified"
      ? !!provenance &&
        typeof provenance.index_sha256 === "string" &&
        /^[0-9a-f]{64}$/u.test(provenance.index_sha256) &&
        Number.isSafeInteger(provenance.timestamp_version)
      : provenance === null && inspection.definitions.length === 0) &&
    (inspection.definitions as Record<string, unknown>[]).every(
      (definition) =>
        Number.isSafeInteger(definition.revision) &&
        typeof definition.target === "string" &&
        definition.target.length <= 512 &&
        (definition.sha256 === null ||
          (typeof definition.sha256 === "string" && /^[0-9a-f]{64}$/u.test(definition.sha256))) &&
        (definition.length === null || Number.isSafeInteger(definition.length)),
    )
  );
}

/** Reads what the appointed location serves through Core's client trust path. */
export async function readDefinitionDelivery(cli: string): Promise<DefinitionDeliveryInspection> {
  const envelope = await isolatedCli(cli, ["catalog", "inspect-definition-delivery"]);
  if (!envelope.ok || !isDeliveryInspection(envelope.data))
    throw new MaintenanceStoreError(
      "Core could not inspect definition delivery, or used an unsupported format",
    );
  return envelope.data;
}

/**
 * Verified published definitions per identity. Only a verified read records
 * facts; any other serving status (not served, unreachable, expired, failed
 * verification) is that run's gap, so the last verified publication stays
 * current and is never erased by a 404 or an outage. A verified read is
 * complete: a definition it no longer indexes is withdrawn.
 */
export function deliveryFacts(inspection: DefinitionDeliveryInspection) {
  if (!isDeliveryInspection(inspection))
    throw new MaintenanceStoreError("Unsupported definition delivery inspection");
  if (inspection.serving !== "verified")
    return {
      revision: `definition-delivery;serving=${inspection.serving}`,
      facts: new Map<string, unknown>(),
      expected: null,
      gaps: [
        {
          subject_key: "source:definition-delivery",
          code: inspection.serving,
          message:
            `The appointed location was not verified; the last verified publication stays current. ${inspection.reason ?? ""}`
              .trim()
              .slice(0, 1000),
        },
      ] as SourceGap[],
    };
  const facts = new Map<string, unknown>();
  for (const definition of inspection.definitions) {
    const key = definitionKey(definition, "delivery inspection");
    if (facts.has(key)) throw new MaintenanceStoreError(`Duplicate published definition ${key}`);
    facts.set(key, {
      published: {
        revision: definition.revision,
        target: definition.target,
        sha256: definition.sha256,
        length: definition.length,
      },
    });
  }
  return {
    revision: `definition-delivery;serving=verified;index-sha256=${inspection.provenance!.index_sha256};timestamp=${inspection.provenance!.timestamp_version}`,
    facts,
    expected: facts.size,
    gaps: [] as SourceGap[],
  };
}

/**
 * What the official released client reads from the live catalog (A22): the
 * Preview the publisher selects, verified by its attestation, provisions its
 * compiled definition authority in a fresh library, refreshes listings from
 * the appointed location and reports what it adopted, as a real client does
 * (docs/SIGNED-CATALOG.md, real clients).
 */
export interface ReleasedClientObservation {
  reader: { version: string; tag: string; archive_sha256: string };
  /** The first refused step of provision and refresh, or none. */
  refresh: { ok: boolean; code: string | null; message: string | null };
  /** `catalog listing-status` data after the refresh. */
  listing: unknown;
  /** `catalog inspect-definition-delivery` data: the client's own read of the
   * appointed definition location (it opens no library). */
  delivery: unknown;
}

/** The appointed official listing targets location, beside the metadata. */
export const officialTargetsLocation = "https://boburning.github.io/portcove/catalog/targets/";

const releasedVersion =
  /^(?:0|[1-9]\d{0,9})\.(?:0|[1-9]\d{0,9})\.(?:0|[1-9]\d{0,9})(?:-preview\.(?:0|[1-9]\d{0,9}))?$/u;

/** Runs the released client's commands in one private library, without the
 * collector's credentials. Injected in tests. */
export interface ReleasedClientRunner {
  (args: string[]): Promise<CliEnvelope>;
}

/** Provision, refresh and read back through one released client. */
export async function observeReleasedClient(
  run: ReleasedClientRunner,
): Promise<Omit<ReleasedClientObservation, "reader">> {
  const refused = (envelope: CliEnvelope) => ({
    ok: false,
    code: typeof envelope.error?.code === "string" ? envelope.error.code : null,
    message:
      typeof envelope.error?.message === "string" ? envelope.error.message.slice(0, 1000) : null,
  });
  let refresh: ReleasedClientObservation["refresh"] = { ok: true, code: null, message: null };
  const review = await run(["catalog", "definition-authority"]);
  const plan = isRecord(review.data) ? review.data.expected_plan : null;
  if (!review.ok || typeof plan !== "string" || !/^[0-9a-f]{64}$/u.test(plan))
    refresh = review.ok
      ? { ok: false, code: "unsupported", message: "No definition authority plan was reviewed." }
      : refused(review);
  else {
    const applied = await run([
      "catalog",
      "definition-authority",
      "--apply",
      "--expected-plan",
      plan,
      "--yes",
    ]);
    if (!applied.ok) refresh = refused(applied);
    else {
      const refreshed = await run([
        "catalog",
        "listing-refresh",
        "--metadata-base-url",
        officialMetadataLocation,
        "--targets-base-url",
        officialTargetsLocation,
      ]);
      if (!refreshed.ok) refresh = refused(refreshed);
    }
  }
  const listing = refresh.ok ? await run(["catalog", "listing-status"]) : null;
  const delivery = await run(["catalog", "inspect-definition-delivery"]);
  return {
    refresh,
    listing: listing?.ok ? listing.data : null,
    delivery: delivery.ok ? delivery.data : null,
  };
}

/** Acquire the official released client and read the live catalog through it. */
export async function readReleasedClient(): Promise<ReleasedClientObservation> {
  const { acquireScheduledCatalogReader, requireReleasedReaderReceipt } =
    await import("./catalog-released-reader.mts");
  const privateRoot = mkdtempSync(path.join(realpathSync(os.tmpdir()), "portcove-client-"));
  try {
    const readerRoot = path.join(privateRoot, "reader");
    mkdirSync(readerRoot, { mode: 0o700 });
    const reader = await acquireScheduledCatalogReader(readerRoot);
    const receipt = requireReleasedReaderReceipt(reader.receipt);
    // Acquisition writes the verified binary without execute permission; the
    // digest is rechecked before it gains it.
    if (sha256(readFileSync(reader.cli)) !== reader.sha256)
      throw new MaintenanceStoreError("The released client changed after verification");
    chmodSync(reader.cli, 0o700);
    const library = path.join(privateRoot, "library-root");
    mkdirSync(library, { mode: 0o700 });
    const observed = await observeReleasedClient((args) =>
      isolatedCli(reader.cli, args, defaultCoreBudget, undefined, library, true),
    );
    return {
      reader: {
        version: receipt.version as string,
        tag: receipt.tag as string,
        archive_sha256: receipt.archive_sha256 as string,
      },
      ...observed,
    };
  } finally {
    rmSync(privateRoot, { recursive: true, force: true });
  }
}

const clientSubject = "client:preview";

/**
 * One observation of what the released client adopted. A refused provision or
 * refresh, or no adopted listing revision, is that run's gap: an unknown stays
 * unknown and the last observation stays current. The definition location's
 * serving status, including not served or requiring a newer Portcove, is part
 * of the observation, not a failure of it.
 */
export function releasedClientFacts(observation: ReleasedClientObservation) {
  const reader = observation.reader;
  if (
    !releasedVersion.test(reader.version) ||
    !/^[a-f0-9]{64}$/u.test(reader.archive_sha256) ||
    !reader.tag.endsWith(reader.version)
  )
    throw new MaintenanceStoreError("Unsupported released client identity");
  const gap = (code: string, message: string) => ({
    revision: `released-client;version=${reader.version};${code}`,
    facts: new Map<string, unknown>(),
    expected: null,
    gaps: [
      { subject_key: "source:released-client", code, message: message.slice(0, 1000) },
    ] as SourceGap[],
  });
  if (!observation.refresh.ok)
    return gap(
      "refresh-refused",
      `The released client refused provisioning or the live listing refresh (${observation.refresh.code ?? "unknown"}): ${observation.refresh.message ?? ""}`,
    );
  const listing = observation.listing;
  if (
    !isRecord(listing) ||
    !Number.isSafeInteger(listing.revision) ||
    typeof listing.selected !== "boolean" ||
    !Number.isSafeInteger(listing.listing_count)
  )
    return gap("listing-unreadable", "The released client reported no adopted listing revision.");
  const delivery = observation.delivery;
  const manifest = isRecord(listing.listing_manifest) ? listing.listing_manifest : null;
  const definitions = !isDeliveryInspection(delivery)
    ? { serving: "unreadable" }
    : delivery.serving !== "verified"
      ? { serving: delivery.serving }
      : {
          serving: "verified",
          timestamp_version: delivery.provenance!.timestamp_version,
          index_sha256: delivery.provenance!.index_sha256,
          revisions: Object.fromEntries(
            delivery.definitions
              .map((definition): [string, number] => [
                definitionKey(definition, "released client"),
                definition.revision,
              ])
              .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0)),
          ),
        };
  const payload = {
    reader,
    listing: {
      revision: Number(listing.revision),
      selected: listing.selected,
      listing_count: Number(listing.listing_count),
      carrier: manifest?.selected === true ? "manifest" : "compact-or-legacy",
      fallback_code: typeof listing.fallback_code === "string" ? listing.fallback_code : null,
    },
    definitions,
  };
  const definitionsPart =
    "timestamp_version" in definitions
      ? `timestamp=${definitions.timestamp_version}`
      : `definitions=${definitions.serving}`;
  return {
    revision: `released-client;version=${reader.version};listing=${payload.listing.revision};${definitionsPart}`,
    facts: new Map<string, unknown>([[clientSubject, payload]]),
    expected: 1,
    gaps: [] as SourceGap[],
  };
}

/** One port's Core-owned route offering per target platform, for a fresh library. */
export interface TargetRoutesFact {
  presence: string;
  declared_platforms: string[];
  acquisition_hold: string | null;
  download_restriction: string | null;
  targets: {
    platform: string;
    routes: { action: string; offered: boolean; reason: string | null }[];
    provider_resolution_required: boolean;
    definition_eligibility: string;
    readiness: string;
    /** Core's match of recorded qualification to the catalog-offered artifact. */
    qualification: {
      state: string;
      /** Upstream refs Core found qualified by applicable lifecycle or hands-on evidence. */
      qualified_refs: string[];
      /** Whether the evidence names the route it exercised; today always `unrecorded`. */
      evidence_route: string;
      known_failure: boolean;
      offered_artifact: { state: string; route?: string; upstream_ref?: string };
      scopes: { applicability: string; upstream_ref: string; check_version: string }[];
      legacy_coverage: string[];
    };
  }[];
}

/**
 * Core's library-free per-target inspection (`catalog inspect-targets`) for
 * exactly the collected ports. Core decides every route; this only keys the
 * result by `port:<id>` and keeps Core's own unknowns.
 */
/** The producing Core's build identity, as Core reports it. */
export interface CoreProducer {
  source_revision: string | null;
  features: string[];
  embedded_catalog_sha256: string;
  embedded_listings_sha256: string;
  catalog_override: boolean;
}

export async function readTargetRoutes(
  cli: string,
  ids: readonly string[],
): Promise<{ facts: Map<string, TargetRoutesFact>; producer: CoreProducer | null }> {
  const requested = [...new Set(ids)];
  const wanted = new Set(requested);
  const facts = new Map<string, TargetRoutesFact>();
  let producer: CoreProducer | null = null;
  // Bounded batches keep every command line far below Windows' 32,767-character limit.
  for (let start = 0; start < requested.length; start += targetBatchSize) {
    const batch = requested.slice(start, start + targetBatchSize);
    const envelope = await isolatedCli(cli, [
      "catalog",
      "inspect-targets",
      ...batch.flatMap((id) => ["--port", id]),
    ]);
    const data = envelope.data as
      | { format_version?: unknown; ports?: unknown; producer?: unknown }
      | undefined;
    if (!envelope.ok || data?.format_version !== 2 || !Array.isArray(data.ports))
      throw new MaintenanceStoreError(
        "Core target inspection is unavailable or uses an unsupported format",
      );
    // One binary answers every batch; an older Core reports no producer. A recorded
    // revision that is not a Git object ID is treated as unrecorded.
    if (isCoreProducer(data.producer))
      producer = {
        ...data.producer,
        source_revision:
          data.producer.source_revision !== null &&
          /^[0-9a-f]{40}(?:[0-9a-f]{24})?$/u.test(data.producer.source_revision)
            ? data.producer.source_revision
            : null,
      };
    for (const entry of data.ports as unknown[]) {
      const { port_id, ...fact } = (entry ?? {}) as { port_id?: unknown };
      if (typeof port_id !== "string" || !wanted.has(port_id) || facts.has(`port:${port_id}`))
        throw new MaintenanceStoreError(
          "Core target inspection returned a port that was not requested or was repeated",
        );
      if (!isTargetRoutesFact(fact))
        throw new MaintenanceStoreError(
          `Core target inspection returned an unsupported entry for ${port_id}`,
        );
      facts.set(`port:${port_id}`, fact);
    }
  }
  if (facts.size !== wanted.size)
    throw new MaintenanceStoreError("Core target inspection did not cover every collected port");
  return { facts, producer };
}

function isCoreProducer(value: unknown): value is CoreProducer {
  const producer = value as Partial<CoreProducer> | null;
  return (
    !!producer &&
    (producer.source_revision === null || typeof producer.source_revision === "string") &&
    Array.isArray(producer.features) &&
    producer.features.every((feature) => typeof feature === "string") &&
    typeof producer.embedded_catalog_sha256 === "string" &&
    /^[0-9a-f]{64}$/u.test(producer.embedded_catalog_sha256) &&
    typeof producer.embedded_listings_sha256 === "string" &&
    /^[0-9a-f]{64}$/u.test(producer.embedded_listings_sha256) &&
    typeof producer.catalog_override === "boolean"
  );
}

/** Ports per Core call: at most ~200 short IDs, far below any platform's command-line limit. */
const targetBatchSize = 200;

function isTargetRoutesFact(value: unknown): value is TargetRoutesFact {
  const fact = value as Partial<TargetRoutesFact>;
  const text = (item: unknown) => item === null || typeof item === "string";
  return (
    typeof fact.presence === "string" &&
    Array.isArray(fact.declared_platforms) &&
    fact.declared_platforms.every((platform) => typeof platform === "string") &&
    text(fact.acquisition_hold) &&
    text(fact.download_restriction) &&
    Array.isArray(fact.targets) &&
    fact.targets.every(
      (target) =>
        typeof target?.platform === "string" &&
        Array.isArray(target.routes) &&
        target.routes.every(
          (route) =>
            typeof route?.action === "string" &&
            typeof route.offered === "boolean" &&
            text(route.reason),
        ) &&
        typeof target.qualification?.state === "string" &&
        Array.isArray(target.qualification.qualified_refs) &&
        target.qualification.qualified_refs.every((value) => typeof value === "string") &&
        typeof target.qualification.evidence_route === "string" &&
        typeof target.qualification.known_failure === "boolean" &&
        typeof target.qualification.offered_artifact?.state === "string" &&
        Array.isArray(target.qualification.scopes) &&
        target.qualification.scopes.every(
          (scope) =>
            typeof scope?.applicability === "string" &&
            typeof scope.upstream_ref === "string" &&
            typeof scope.check_version === "string",
        ) &&
        Array.isArray(target.qualification.legacy_coverage) &&
        target.qualification.legacy_coverage.every((value) => typeof value === "string"),
    )
  );
}

/** Inspect the bundle exactly as committed at the revision, and probe the appointed location. */
export async function readPublication(
  cli: string,
  revision: string,
): Promise<PublicationObservation> {
  const root = mkdtempSync(path.join(realpathSync(os.tmpdir()), "portcove-publication-"));
  try {
    const bundle = "release/catalog-publication/bundle";
    const archive = spawnSync("git", ["archive", "--format=tar", revision, bundle], {
      cwd: repositoryRoot,
      timeout: 60_000,
      maxBuffer: 64 * 1024 * 1024,
    });
    if (archive.status !== 0)
      throw new MaintenanceStoreError(
        `The publication bundle could not be exported from ${revision}: ${String(
          archive.stderr ?? archive.error?.message ?? "",
        )
          .trim()
          .slice(0, 2000)}`,
      );
    const extract = spawnSync("tar", ["-x", "-C", root], {
      input: archive.stdout,
      timeout: 60_000,
    });
    if (extract.status !== 0)
      throw new MaintenanceStoreError("The committed publication bundle could not be exported");
    const envelope = await isolatedCli(cli, [
      "catalog",
      "inspect-definition-publication",
      path.join(root, bundle),
    ]);
    if (!envelope.ok)
      throw new MaintenanceStoreError("Core could not inspect the publication bundle");
    return {
      inspection: envelope.data as PublicationObservation["inspection"],
    };
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

const absentPayload = { absent: true };
type Fact = { digest: string; scope: unknown; revision: string; payload: unknown };

/** sha256 over sorted `subject \t digest` lines; the database recomputes the same value. */
export function membershipDigest(members: ReadonlyMap<string, string>) {
  return sha256(
    [...members]
      .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0))
      .map(([key, digest]) => `${key}\t${digest}`)
      .join("\n"),
  );
}

/** A source's changes-only baseline: its latest finished run and that run's present members. */
export interface SourceBaseline {
  run: string | null;
  members: ReadonlyMap<string, string>;
}

/** The latest Core run of a source and its latest complete full read. */
function reuseHistory(environment: NodeJS.ProcessEnv, source: string): ReuseHistory {
  return parseJson(
    runSql(
      environment,
      `SELECT json_build_object(
         'latest', (SELECT json_build_object('coverage', coverage, 'reuse_key', reuse_key)
                      FROM portcove_maintenance.collection_runs
                     WHERE run_id = portcove_maintenance.latest_run(${literal(source)})),
         'full_started_at', (SELECT started_at FROM portcove_maintenance.collection_runs
                              WHERE source = ${literal(source)} AND coverage = 'complete'
                                AND reassessment = 'full'
                              ORDER BY acquisition DESC LIMIT 1));`,
    ).trim(),
    "maintenance reuse history",
  ) as ReuseHistory;
}

/** One subject's desired reuse binding, as `core_reassessment_due` reads it. */
export interface DesiredBinding {
  s: string;
  k: string;
  c: string;
  v: number | null;
}

/**
 * The subjects the store selects for a Core read, with their reasons. The
 * store compares bindings and members itself and returns only these rows.
 */
export function reassessmentDue(
  environment: NodeJS.ProcessEnv,
  source: string,
  desired: readonly DesiredBinding[],
) {
  const rows = parseJson(
    runSql(
      environment,
      `SELECT coalesce(json_agg(json_build_array(subject_key, reason)), '[]')
         FROM portcove_maintenance.core_reassessment_due(${literal(source)}, ${jsonLiteral(desired)});`,
    ).trim(),
    "maintenance reassessment selection",
  ) as [string, string][];
  return new Map(rows);
}

/** Latest present content digest per subject, as of the source's latest finished run. */
function latestMembers(environment: NodeJS.ProcessEnv, source: string): SourceBaseline {
  const value = parseJson(
    runSql(
      environment,
      `SELECT json_build_object('run', b.run, 'members', coalesce((
           SELECT json_agg(json_build_object('subject', m.subject_key, 'digest', m.content_sha256))
             FROM portcove_maintenance.run_members(b.run) m), '[]'))
         FROM (SELECT portcove_maintenance.latest_run(${literal(source)}) AS run) b;`,
    ).trim(),
    "latest maintenance members",
  ) as { run: string | null; members: { subject: string; digest: string }[] };
  return {
    run: value.run,
    members: new Map(value.members.map(({ subject, digest }) => [subject, digest])),
  };
}

/**
 * The budget for the one collection transaction. A first complete collection
 * against a remote host writes every subject; later changes-only runs are small.
 */
const collectionTimeoutMs = 15 * 60_000;

/** A database-ordered ticket, taken before any external read of a collection. */
export function acquireCollection(environment: NodeJS.ProcessEnv) {
  const ticket = Number(
    runSql(environment, "SELECT portcove_maintenance.acquire_collection();").trim(),
  );
  if (!Number.isSafeInteger(ticket) || ticket < 1)
    throw new MaintenanceStoreError("The maintenance store issued no collection acquisition");
  return ticket;
}

/** The store refused the collection: a newer collection of a source already finished. */
export const staleCollectionPattern = /stale maintenance collection for /u;
/** Another run finished after the changes-only baseline was read. */
export const baselineChangedPattern = /maintenance baseline changed for /u;

type ArtworkHealthCollection = {
  revision: string;
  failed?: boolean;
  complete: boolean;
  expected: number | null;
  facts: ReadonlyMap<string, unknown>;
  gaps: SourceGap[];
};

/**
 * One transaction: the catalog and Core runs, their observations, assessments and
 * transitions. In `all` mode a source stores only changed subjects plus absences
 * from a complete run, and declares its membership for the database to verify.
 */
export function collectionSql(input: {
  mode: "sample" | "all";
  revision: string;
  cliSha256: string;
  apiSchema: number;
  runner: string;
  startedAt: string;
  /** The ticket taken before external reads; omitted, the store admits at insert time. */
  acquisition?: number | undefined;
  platform: string;
  subjects: CollectedSubject[];
  /** How the Core run was taken; full when omitted. */
  reassessment?: Reassessment;
  latest?: {
    catalog: ReadonlyMap<string, string>;
    core: ReadonlyMap<string, string>;
    issues?: ReadonlyMap<string, string>;
    releaseHealth?: ReadonlyMap<string, string>;
    artworkHealth?: ReadonlyMap<string, string>;
    mediaArtworkHealth?: ReadonlyMap<string, string>;
    releaseContent?: ReadonlyMap<string, string>;
    upstream?: ReadonlyMap<string, string>;
    hostedIntake?: ReadonlyMap<string, string>;
    publication?: ReadonlyMap<string, string>;
    delivery?: ReadonlyMap<string, string>;
    releasedClient?: ReadonlyMap<string, string>;
    targets?: ReadonlyMap<string, string>;
  };
  /**
   * The producing Core's build identity. With it, assessments bind the source
   * revision, compiled catalog and features, and the host assessment's source
   * binding is verified only when that revision is the collected checkout.
   */
  producer?: CoreProducer | null;
  /** Whether Core's sources (crates, Cargo manifest and lock) were clean in the checkout. */
  coreSourceClean?: boolean;
  /**
   * The latest finished run of each source when `latest` was read. The store
   * refuses the transaction if any of them changed, so the diff stays exact.
   */
  baseline?: Readonly<Record<string, string | null>>;
  publication?: {
    revision: string;
    facts: ReadonlyMap<string, unknown>;
    gaps: { subject_key: string; code: string; message: string }[];
    /** Null when the read failed before any definition was counted. */
    expected: number | null;
  };
  /** Verified published definitions; any gap fails the run and keeps prior facts current. */
  delivery?: {
    revision: string;
    location: string | null;
    facts: ReadonlyMap<string, unknown>;
    gaps: SourceGap[];
    expected: number | null;
  };
  /** What the official released client adopted from the live catalog (A22). */
  releasedClient?: {
    revision: string;
    facts: ReadonlyMap<string, unknown>;
    gaps: SourceGap[];
    expected: number | null;
  };
  releaseHealth?: {
    revision: string;
    /** The report could not be read: a failed run, prior facts stay current. */
    failed?: boolean;
    expected: number | null;
    facts: ReadonlyMap<string, unknown>;
    gaps: { subject_key: string; code: string; message: string }[];
  };
  releaseContent?: {
    revision: string;
    /** The report could not be read: a failed run, prior facts stay current. */
    failed?: boolean;
    expected: number | null;
    facts: ReadonlyMap<string, unknown>;
    /** Deferred ports; each carries the findings this report already has for it. */
    gaps: SourceGap[];
  };
  artworkHealth?: ArtworkHealthCollection;
  mediaArtworkHealth?: ArtworkHealthCollection;
  upstream?: UpstreamObservation;
  progress?: ProgressCollection;
  hostedIntake?: HostedIntakeObservation;
  /** Core's per-target route offering, bound to the same Core binary as the assessments. */
  targets?: {
    facts: ReadonlyMap<string, unknown>;
    expected: number;
    catalogBytesVerified?: boolean;
    failure?: SourceGap;
  };
  issues?: {
    repository: string;
    observedAt: string;
    facts: ReadonlyMap<string, unknown>;
    /** The roadmap Project whose Status records holds and deferrals; without it none are derived. */
    roadmapProjectId?: string | undefined;
    /** The inventory could not be read completely: a failed run, prior facts stay current. */
    failure?: SourceGap;
  };
}) {
  const token = randomUUID();
  const acquisition =
    input.acquisition === undefined ? "DEFAULT" : String(Math.trunc(input.acquisition));
  const coreSource = coreSourceName(input.platform);
  const catalogRun = `catalog-records:${input.revision.slice(0, 12)}:${token}`;
  const coreRun = `${coreSource}:${input.cliSha256.slice(0, 12)}:${token}`;
  // The binary and its recorded source bind through the verifying run's revision.
  // The policy names only this projection of Core's report: the assessment input is
  // Core's own output, so any change in Core behavior is a new input and a new
  // assessment, while a rebuild with identical behavior writes no new rows.
  // Verified only for a clean checkout's own revision, the compiled catalog and no
  // behavior-changing features; otherwise the build's claim stays a claim. The run
  // carries it, so the verifying run states it even when no observation changed.
  const sourceBinding = coreBindingVerified(input.producer, input.revision, input.coreSourceClean)
    ? "verified"
    : "unverified";
  const coreRevision = `cli-sha256:${input.cliSha256}${
    input.producer
      ? `;source=${input.producer.source_revision ?? "unrecorded"};producer-sha256=${sha256(canonicalJson(input.producer)).slice(0, 16)};binding=${sourceBinding}`
      : ""
  }`;
  const policy = `port-capabilities;api=${input.apiSchema};projection=${capabilityProjectionVersion}`;
  const lines = [
    // Freshness checks below must see runs committed while this transaction waited
    // for its locks, whatever the server or role default isolation is.
    "SET TRANSACTION ISOLATION LEVEL READ COMMITTED;",
    // Quoting below must never depend on server or role settings.
    "SET LOCAL standard_conforming_strings = on;",
    // Collectors of the same source are serialized; locks are taken in one order.
    `SELECT pg_advisory_xact_lock(hashtext('portcove-maintenance-source:' || source))
       FROM unnest(ARRAY[${[
         ...new Set([
           "catalog-records",
           coreSource,
           ...(input.issues ? ["issues-project"] : []),
           ...(input.releaseHealth ? ["release-health"] : []),
           ...(input.artworkHealth ? ["cover-artwork-health"] : []),
           ...(input.mediaArtworkHealth ? ["media-artwork-health"] : []),
           ...(input.releaseContent ? ["release-content"] : []),
           ...(input.upstream ? ["upstream-observations"] : []),
           ...(input.hostedIntake ? ["hosted-intake"] : []),
           ...(input.publication ? ["definition-publication"] : []),
           ...(input.delivery ? ["definition-delivery"] : []),
           ...(input.releasedClient ? ["released-client"] : []),
           ...(input.targets ? ["core-target-routes"] : []),
         ]),
       ]
         .sort()
         .map(literal)
         .join(", ")}]) AS source ORDER BY source;`,
    // Under the locks: the changes-only diff still matches each source's latest run.
    ...Object.entries(input.baseline ?? {})
      .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0))
      .map(
        ([source, run]) =>
          `SELECT portcove_maintenance.expect_baseline(${literal(source)}, ${run === null ? "NULL" : literal(run)});`,
      ),
    `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
      (${literal(catalogRun)}, 'catalog-records', ${literal(input.runner)}, ${literal(input.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition,
        reassessment, reuse_key, reused_count) VALUES
      (${literal(coreRun)}, ${literal(coreSource)}, ${literal(input.runner)}, ${literal(coreRevision)}, ${literal(input.startedAt)}, ${acquisition},
       ${literal(input.reassessment?.mode ?? "full")}, ${input.reassessment?.reuseKey ? literal(input.reassessment.reuseKey) : "NULL"},
       ${input.subjects.filter(({ capabilities }) => capabilities === null).length});`,
  ];
  const observe = (run: string, key: string, fact: Fact) =>
    lines.push(
      `INSERT INTO portcove_maintenance.observations (run_id, subject_key, scope, input_revision, content_sha256, observed_at, payload) VALUES
        (${literal(run)}, ${literal(key)}, ${jsonLiteral(fact.scope)}, ${literal(fact.revision)}, ${literal(fact.digest)}, statement_timestamp(), ${jsonLiteral(fact.payload)});`,
    );
  const catalogFacts = new Map<string, Fact>();
  const coreFacts = new Map<string, Fact>();
  const gaps: { subject_key: string; code: string; message: string }[] = [];
  for (const subject of input.subjects) {
    const key = `port:${subject.id}`;
    const catalogFact = catalogFactOf(subject);
    const catalogDigest = sha256(canonicalJson(catalogFact));
    catalogFacts.set(key, {
      digest: catalogDigest,
      scope: { source: "catalog-records" },
      revision: input.revision,
      payload: catalogFact,
    });
    const capabilityFact = subject.capabilities;
    if (capabilityFact === null) {
      // Reused: an unchanged member under the same Core semantics and catalog fact.
      // No observation, assessment, transition or verification; verified_at stays
      // at the last real Core read.
      const baseline = input.latest?.core.get(key);
      if (
        input.mode !== "all" ||
        input.reassessment?.mode !== "selective" ||
        baseline === undefined ||
        input.latest?.catalog.get(key) !== catalogDigest
      )
        throw new MaintenanceStoreError(`The reuse decision for ${key} no longer holds; rerun`);
      coreFacts.set(key, {
        digest: baseline,
        scope: { source: coreSource, reused: true },
        revision: coreRevision,
        payload: null,
      });
      continue;
    }
    if (!capabilityFact.ok && !subjectScopedRefusals.has(capabilityFact.error?.code ?? "")) {
      // A host, network or lock failure says nothing about the port: no observation,
      // assessment or transition, and the Core run reports the gap.
      gaps.push({
        subject_key: key,
        code: capabilityFact.error?.code ?? "unknown",
        message: capabilityFact.error?.message ?? "",
      });
      continue;
    }
    const capabilityDigest = sha256(canonicalJson(capabilityFact));
    coreFacts.set(key, {
      digest: capabilityDigest,
      scope: {
        source: coreSource,
        host_platform: input.platform,
        isolation: isolationScope,
        cli_source_binding: sourceBinding,
      },
      revision: coreRevision,
      payload: capabilityFact,
    });
    if (subject.scope && input.mode === "all" && input.reassessment?.reuseKey)
      // The read binds the subject's scoped key and the newest clock value it
      // saw. An unchanged binding is left alone.
      lines.push(
        `INSERT INTO portcove_maintenance.core_reuse_bindings AS b
           (source, subject_key, scope_key, catalog_digest, content_sha256, run_id, read_at, visible_until)
         VALUES (${literal(coreSource)}, ${literal(key)}, ${literal(subject.scope.key)}, ${literal(catalogDigest)},
           ${literal(capabilityDigest)}, ${literal(coreRun)}, ${literal(input.startedAt)},
           ${subject.scope.visibleUntil ?? "NULL"})
         ON CONFLICT (source, subject_key) DO UPDATE SET
           scope_key = EXCLUDED.scope_key, catalog_digest = EXCLUDED.catalog_digest,
           content_sha256 = EXCLUDED.content_sha256, run_id = EXCLUDED.run_id, read_at = EXCLUDED.read_at,
           visible_until = EXCLUDED.visible_until
         WHERE (b.scope_key, b.catalog_digest, b.content_sha256, b.visible_until)
                 IS DISTINCT FROM (EXCLUDED.scope_key, EXCLUDED.catalog_digest, EXCLUDED.content_sha256,
                                   EXCLUDED.visible_until);`,
      );
    // Core results are per host platform, so is the assessment history.
    const assessed = assessmentSubject(subject.id, input.platform);
    const result = capabilityResult(capabilityFact);
    const explanation = {
      ...result.explanation,
      host_platform: input.platform,
      listing_only: subject.record !== null && !subject.operational,
      catalog_record_present: subject.record !== null,
    };
    const inputDigest = sha256(
      canonicalJson({ catalogDigest, capabilityDigest, platform: input.platform }),
    );
    const resultDigest = sha256(canonicalJson({ state: result.state, explanation }));
    lines.push(
      `INSERT INTO portcove_maintenance.assessments (subject_key, policy_version, input_digest, state, result_digest, explanation, assessed_at, run_id)
        VALUES (${literal(assessed)}, ${literal(policy)}, ${literal(inputDigest)}, ${literal(result.state)}, ${literal(resultDigest)}, ${jsonLiteral(explanation)}, statement_timestamp(), ${literal(coreRun)})
        ON CONFLICT (subject_key, policy_version, input_digest) DO NOTHING;`,
      `INSERT INTO portcove_maintenance.subject_transitions (subject_key, sequence, assessment_id, verified_run_id)
        SELECT a.subject_key, coalesce(c.sequence, 0) + 1, a.assessment_id, ${literal(coreRun)}
          FROM portcove_maintenance.assessments a
          LEFT JOIN portcove_maintenance.subject_current c ON c.subject_key = a.subject_key
          WHERE a.subject_key = ${literal(assessed)} AND a.policy_version = ${literal(policy)} AND a.input_digest = ${literal(inputDigest)}
            AND c.result_digest IS DISTINCT FROM a.result_digest;`,
      // The same result under new policy or inputs: current provenance and verification
      // move to this assessment and run, with no transition or notification.
      `SELECT portcove_maintenance.verify_current(a.assessment_id, ${literal(coreRun)})
          FROM portcove_maintenance.assessments a
          JOIN portcove_maintenance.subject_current c ON c.subject_key = a.subject_key
          WHERE a.subject_key = ${literal(assessed)} AND a.policy_version = ${literal(policy)} AND a.input_digest = ${literal(inputDigest)}
            AND c.result_digest = a.result_digest
            AND (c.applicable_assessment_id <> a.assessment_id OR c.verified_run_id IS DISTINCT FROM ${literal(coreRun)});`,
      // Changes-only: a transition after the subject's baseline is a pending notification.
      `INSERT INTO portcove_maintenance.notifications (notification_key, subject_key, transition_sequence, created_at)
        SELECT 'transition:' || replace(t.subject_key, '@', '.') || ':' || t.sequence, t.subject_key, t.sequence, statement_timestamp()
          FROM portcove_maintenance.subject_transitions t
          JOIN portcove_maintenance.subject_current c ON c.subject_key = t.subject_key AND c.sequence = t.sequence
          WHERE t.subject_key = ${literal(assessed)} AND t.sequence > 1
        ON CONFLICT (notification_key) DO NOTHING;`,
    );
  }
  const issueFactsByKey = new Map<string, Fact>();
  const issueRun = `issues-project:${token}`;
  let issueRevision = "";
  if (input.issues) {
    if (input.mode !== "all") throw new MaintenanceStoreError("Issue collection requires --all");
    issueRevision = input.issues.failure
      ? "issues-project:unavailable"
      : `issues-sha256:${sha256(canonicalJson([...input.issues.facts]))}`;
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(issueRun)}, 'issues-project', ${literal(input.runner)}, ${literal(issueRevision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    for (const [key, payload] of input.issues.facts)
      issueFactsByKey.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: {
          source: "issues-project",
          repository: input.issues.repository,
          observed_at: input.issues.observedAt,
        },
        revision: issueRevision,
        payload,
      });
  }
  const healthFacts = new Map<string, Fact>();
  const healthRun = `release-health:${token}`;
  if (input.releaseHealth) {
    if (input.mode !== "all")
      throw new MaintenanceStoreError("Release-health collection requires --all");
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(healthRun)}, 'release-health', ${literal(input.runner)}, ${literal(input.releaseHealth.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    for (const [key, payload] of input.releaseHealth.facts)
      healthFacts.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: { source: "release-health" },
        revision: input.releaseHealth.revision,
        payload,
      });
  }
  const contentFacts = new Map<string, Fact>();
  const contentRun = `release-content:${token}`;
  if (input.releaseContent) {
    if (input.mode !== "all")
      throw new MaintenanceStoreError("Release-content collection requires --all");
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(contentRun)}, 'release-content', ${literal(input.runner)}, ${literal(input.releaseContent.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    for (const [key, payload] of input.releaseContent.facts)
      contentFacts.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: { source: "release-content" },
        revision: input.releaseContent.revision,
        payload,
      });
  }
  const upstreamFactsByKey = new Map<string, Fact>();
  const upstreamRun = `upstream-observations:${token}`;
  if (input.upstream) {
    if (input.mode !== "all")
      throw new MaintenanceStoreError("Upstream-observation collection requires --all");
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(upstreamRun)}, 'upstream-observations', ${literal(input.runner)}, ${literal(input.upstream.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    for (const [key, payload] of input.upstream.facts)
      upstreamFactsByKey.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: { source: "upstream-observations", config_sha256: input.upstream.config_sha256 },
        revision: input.upstream.revision,
        payload,
      });
  }
  const hostedFacts = new Map<string, Fact>();
  const hostedRun = `hosted-intake:${token}`;
  if (input.hostedIntake) {
    if (input.mode !== "all")
      throw new MaintenanceStoreError("Hosted-intake collection requires --all");
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(hostedRun)}, 'hosted-intake', ${literal(input.runner)}, ${literal(input.hostedIntake.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    for (const [key, payload] of input.hostedIntake.facts)
      hostedFacts.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: { source: "hosted-intake", issue: 177 },
        revision: input.hostedIntake.revision,
        payload,
      });
  }
  const expected = input.subjects.length;
  const coreCoverage = !gaps.length ? "complete" : gaps.length === expected ? "failed" : "partial";
  const runs: [
    string,
    string,
    string,
    unknown[],
    Map<string, Fact>,
    ReadonlyMap<string, string> | undefined,
    number | null,
  ][] = [
    [catalogRun, input.revision, "complete", [], catalogFacts, input.latest?.catalog, expected],
    [coreRun, coreRevision, coreCoverage, gaps, coreFacts, input.latest?.core, expected],
  ];
  if (input.issues)
    runs.push([
      issueRun,
      issueRevision,
      input.issues.failure ? "failed" : "complete",
      input.issues.failure ? [input.issues.failure] : [],
      issueFactsByKey,
      input.latest?.issues,
      input.issues.failure ? null : issueFactsByKey.size,
    ]);
  if (input.releaseHealth)
    runs.push([
      healthRun,
      input.releaseHealth.revision,
      input.releaseHealth.failed
        ? "failed"
        : input.releaseHealth.gaps.length
          ? "partial"
          : "complete",
      input.releaseHealth.gaps,
      healthFacts,
      input.latest?.releaseHealth,
      input.releaseHealth.expected,
    ]);
  if (input.releaseContent)
    runs.push([
      contentRun,
      input.releaseContent.revision,
      input.releaseContent.failed
        ? "failed"
        : input.releaseContent.gaps.length
          ? "partial"
          : "complete",
      input.releaseContent.gaps,
      contentFacts,
      input.latest?.releaseContent,
      input.releaseContent.expected,
    ]);
  if (input.upstream)
    runs.push([
      upstreamRun,
      input.upstream.revision,
      input.upstream.failed ? "failed" : input.upstream.gaps.length ? "partial" : "complete",
      input.upstream.gaps,
      upstreamFactsByKey,
      input.latest?.upstream,
      input.upstream.expected,
    ]);
  if (input.hostedIntake)
    runs.push([
      hostedRun,
      input.hostedIntake.revision,
      input.hostedIntake.failed
        ? "failed"
        : input.hostedIntake.gaps.length
          ? "partial"
          : "complete",
      input.hostedIntake.gaps,
      hostedFacts,
      input.latest?.hostedIntake,
      input.hostedIntake.expected,
    ]);
  const publicationRun = `definition-publication:${token}`;
  if (input.publication) {
    const publicationFactsByKey = new Map<string, Fact>();
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(publicationRun)}, 'definition-publication', ${literal(input.runner)}, ${literal(input.publication.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    for (const [key, payload] of input.publication.facts)
      publicationFactsByKey.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: { source: "definition-publication", bundle: "release/catalog-publication/bundle" },
        revision: input.publication.revision,
        payload,
      });
    runs.push([
      publicationRun,
      input.publication.revision,
      input.publication.gaps.length ? "failed" : "complete",
      input.publication.gaps,
      publicationFactsByKey,
      input.latest?.publication,
      input.publication.expected,
    ]);
  }
  const deliveryRun = `definition-delivery:${token}`;
  if (input.delivery) {
    if (input.mode !== "all")
      throw new MaintenanceStoreError("Definition-delivery collection requires --all");
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(deliveryRun)}, 'definition-delivery', ${literal(input.runner)}, ${literal(input.delivery.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    const deliveryFactsByKey = new Map<string, Fact>();
    for (const [key, payload] of input.delivery.facts)
      deliveryFactsByKey.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: {
          source: "definition-delivery",
          location: input.delivery.location,
          verification: "core-client",
        },
        revision: input.delivery.revision,
        payload,
      });
    runs.push([
      deliveryRun,
      input.delivery.revision,
      input.delivery.gaps.length ? "failed" : "complete",
      input.delivery.gaps,
      deliveryFactsByKey,
      input.latest?.delivery,
      input.delivery.gaps.length ? null : input.delivery.expected,
    ]);
  }
  const clientRun = `released-client:${token}`;
  if (input.releasedClient) {
    if (input.mode !== "all")
      throw new MaintenanceStoreError("Released-client collection requires --all");
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(clientRun)}, 'released-client', ${literal(input.runner)}, ${literal(input.releasedClient.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    const clientFacts = new Map<string, Fact>();
    for (const [key, payload] of input.releasedClient.facts)
      clientFacts.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: { source: "released-client", verification: "released-preview", authority: "none" },
        revision: input.releasedClient.revision,
        payload,
      });
    runs.push([
      clientRun,
      input.releasedClient.revision,
      input.releasedClient.gaps.length ? "failed" : "complete",
      input.releasedClient.gaps,
      clientFacts,
      input.latest?.releasedClient,
      input.releasedClient.gaps.length ? null : input.releasedClient.expected,
    ]);
  }
  const targetsRun = `core-target-routes:${input.cliSha256.slice(0, 12)}:${token}`;
  if (input.targets) {
    if (input.mode !== "all")
      throw new MaintenanceStoreError("Target-route collection requires --all");
    const targetRevision = `${coreRevision};catalog=${input.targets.catalogBytesVerified ? "verified" : "unverified"}`;
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(targetsRun)}, 'core-target-routes', ${literal(input.runner)}, ${literal(targetRevision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    const targetFacts = new Map<string, Fact>();
    for (const [key, payload] of input.targets.facts)
      targetFacts.set(key, {
        digest: sha256(canonicalJson(payload)),
        scope: { source: "core-target-routes", policy, isolation: "fresh-library" },
        revision: targetRevision,
        payload,
      });
    runs.push([
      targetsRun,
      targetRevision,
      input.targets.failure ? "failed" : "complete",
      input.targets.failure ? [input.targets.failure] : [],
      targetFacts,
      input.latest?.targets,
      input.targets.failure ? null : input.targets.expected,
    ]);
  }
  const artworkSources = {
    "cover-artwork-health": "artworkHealth",
    "media-artwork-health": "mediaArtworkHealth",
  } as const;
  const artworkRuns = Object.entries(artworkSources).map(([source, key]) => ({
    source,
    key,
    run: `${source}:${token}`,
  }));
  for (const { source, key, run } of artworkRuns) {
    const observation = input[key];
    if (!observation) continue;
    if (input.mode !== "all")
      throw new MaintenanceStoreError(`${source} collection requires --all`);
    lines.push(
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, source_revision, started_at, acquisition) VALUES
        (${literal(run)}, ${literal(source)}, ${literal(input.runner)}, ${literal(observation.revision)}, ${literal(input.startedAt)}, ${acquisition});`,
    );
    const artworkFacts = new Map<string, Fact>();
    for (const [subject, payload] of observation.facts)
      artworkFacts.set(subject, {
        digest: sha256(canonicalJson(payload)),
        scope: { source, authority: "none" },
        revision: observation.revision,
        payload,
      });
    runs.push([
      run,
      observation.revision,
      observation.failed ? "failed" : observation.complete ? "complete" : "partial",
      observation.gaps,
      artworkFacts,
      input.latest?.[key],
      observation.expected,
    ]);
  }
  const sourceOf = new Map([
    ...artworkRuns.map(({ run, source }) => [run, source] as const),
    [targetsRun, "core-target-routes"],
    [publicationRun, "definition-publication"],
    [deliveryRun, "definition-delivery"],
    [clientRun, "released-client"],
    [catalogRun, "catalog-records"],
    [coreRun, coreSource],
    [issueRun, "issues-project"],
    [healthRun, "release-health"],
    [contentRun, "release-content"],
    [upstreamRun, "upstream-observations"],
    [hostedRun, "hosted-intake"],
  ]);
  for (const [run, revision, coverage, runGaps, facts, latest, runExpected] of runs) {
    let membership = "";
    if (input.mode === "all") {
      const members = new Map([...facts].map(([key, fact]) => [key, fact.digest]));
      for (const [key, fact] of facts)
        if (latest?.get(key) !== fact.digest) observe(run, key, fact);
      // Only a complete run may say that a previously present subject is gone.
      if (coverage === "complete")
        for (const key of latest?.keys() ?? [])
          if (!facts.has(key))
            observe(run, key, {
              digest: sha256(canonicalJson(absentPayload)),
              scope: { source: sourceOf.get(run) },
              revision,
              payload: absentPayload,
            });
      membership = `, member_count = ${members.size}, member_digest = ${literal(membershipDigest(members))}`;
    } else for (const [key, fact] of facts) observe(run, key, fact);
    lines.push(
      `UPDATE portcove_maintenance.collection_runs SET coverage = ${literal(coverage)}, completed_at = clock_timestamp(),
         source_revision = ${literal(revision)}, expected_count = ${runExpected ?? "NULL"}, gaps = ${jsonLiteral(runGaps)}${membership}
         WHERE run_id = ${literal(run)};`,
    );
  }
  // Release health explicitly partitions fresh-complete ports from coverage gaps.
  // Other handoff sources require complete fleet coverage.
  if (input.mode === "all") {
    const assessed = new Map<
      HandoffSource,
      {
        run: string;
        conditions: HandoffCondition[];
        assessedSources?: string[];
      }
    >();
    if (input.releaseHealth && !input.releaseHealth.failed && input.releaseHealth.facts.size)
      assessed.set("release-health", {
        run: healthRun,
        conditions: releaseHealthHandoffs(input.releaseHealth.facts),
        ...(input.releaseHealth.gaps.length
          ? { assessedSources: [...input.releaseHealth.facts.keys()] }
          : {}),
      });
    if (input.releaseContent && !input.releaseContent.gaps.length)
      assessed.set("release-content", {
        run: contentRun,
        conditions: releaseContentHandoffs(input.releaseContent.facts),
      });
    if (input.upstream && !input.upstream.failed && !input.upstream.gaps.length)
      assessed.set("upstream-observations", {
        run: upstreamRun,
        conditions: upstreamHandoffs(input.upstream.facts),
      });
    if (input.hostedIntake && !input.hostedIntake.failed && !input.hostedIntake.gaps.length)
      assessed.set("hosted-intake", {
        run: hostedRun,
        conditions: hostedIntakeHandoffs(input.hostedIntake.facts),
      });
    for (const entry of handoffRegistry) {
      const source = assessed.get(entry.source);
      if (source)
        lines.push(
          ...handoffCollectionSql({
            kind: entry.kind,
            run: source.run,
            ...(source.assessedSources ? { assessedSources: source.assessedSources } : {}),
            conditions: source.conditions.filter(({ kind }) => kind === entry.kind),
          }),
        );
    }
    // A kind no longer in the registry clears on any complete handoff source run.
    const first = [...assessed.values()].find((source) => source.assessedSources === undefined);
    if (first) lines.push(...handoffCollectionSql({ retired: true, run: first.run }));
    // Holds and deferrals follow only a complete read of their owning source.
    // Without the roadmap Project's identity no Status is attributable, so nothing changes.
    if (input.issues && !input.issues.failure && input.issues.roadmapProjectId) {
      const issueConditions = issueReconsiderations(
        input.issues.facts,
        input.issues.roadmapProjectId,
      );
      lines.push(
        ...reconsiderationSql({ source: "issues-project", run: issueRun, ...issueConditions }),
        // A49: each hold's dependency wake, so the digest wakes its owner once per change.
        ...reconsiderationWakeSql({
          run: issueRun,
          conditions: issueConditions.conditions,
          issues: input.issues.facts,
        }),
      );
    }
    if (input.targets && !input.targets.failure)
      lines.push(
        ...reconsiderationSql({
          source: "core-target-routes",
          run: targetsRun,
          conditions: targetReconsiderations(input.targets.facts),
        }),
      );
  }
  if (input.progress)
    lines.push(...progressCollectionSql(input.progress, input.runner, input.acquisition));
  // The two session settings run as their own statements first: the server parses a
  // batched query whole, so a setting inside it could not govern the literals after it.
  // Everything else is one query, so a remote host costs one round trip, not one per statement.
  const [isolation, quoting, ...statements] = lines;
  return `${isolation}\n${quoting}\n${batchedStatements(statements)}`;
}

export const coreSourceName = (platform: string) => `${corePrefix}${platform}`;

/** The assessed subject: one port on one host platform. */
export const assessmentSubject = (id: string, platform: string) => `port:${id}@${platform}`;

/** Every authored port ID committed at the revision. */
function committedPortIds(revision: string) {
  return git(["ls-tree", "--name-only", revision, "--", "crates/portcove-core/catalog/ports/"])
    .split("\n")
    .map((line) => path.posix.basename(line.trim()))
    .filter((name) => name.endsWith(".json"))
    .map((name) => name.slice(0, -".json".length))
    .filter((id) => portIdPattern.test(id))
    .sort();
}

async function mapBounded<T, R>(
  items: readonly T[],
  limit: number,
  action: (item: T) => Promise<R>,
) {
  const results: R[] = new Array<R>(items.length);
  let next = 0;
  let failed = false;
  await Promise.all(
    Array.from({ length: Math.min(limit, items.length) }, async () => {
      while (next < items.length && !failed) {
        const index = next++;
        try {
          results[index] = await action(items[index]!);
        } catch (error) {
          failed = true;
          throw error;
        }
      }
    }),
  );
  return results;
}

/** One source's per-subject or whole-source gap. */
export interface SourceGap {
  subject_key: string;
  code: string;
  message: string;
}

/** A source read as a typed outcome, so one source's failure cannot discard another's facts. */
async function sourceOutcome<T>(
  read: () => Promise<T>,
): Promise<{ ok: true; value: T } | { ok: false; message: string }> {
  try {
    return { ok: true, value: await read() };
  } catch (error) {
    return { ok: false, message: error instanceof Error ? error.message : String(error) };
  }
}

const failedSource = (subject_key: string, message: string): SourceGap => ({
  subject_key,
  code: "unavailable",
  message: `The source could not be read completely; prior facts stay current. ${message}`.slice(
    0,
    1000,
  ),
});

export async function collect(options: {
  cli: string;
  sample?: string | undefined;
  all?: boolean | undefined;
  /** With `all`, the authored universe; defaults to every record committed at HEAD. */
  ports?: readonly string[] | undefined;
  concurrency?: number | undefined;
  /** With `all`, also collect the verified issue and Project inventory. */
  issues?: (() => Promise<IssueInventory>) | undefined;
  /** With `all`, also compare committed definitions with the appointed published location. */
  publication?:
    | boolean
    | ((cli: string, revision: string) => Promise<PublicationObservation>)
    | undefined;
  /** With `all`, also read what the appointed definition location serves, verified by Core. */
  delivery?: boolean | ((cli: string) => Promise<DefinitionDeliveryInspection>) | undefined;
  /** With `all`, also read the live catalog through the official released client. */
  releasedClient?: boolean | (() => Promise<ReleasedClientObservation>) | undefined;
  /**
   * `changed` (with `all` and `targets`) reuses subjects whose Core semantics and
   * catalog fact are unchanged since a recent full read; `full` (default) reads all.
   */
  reassess?: "full" | "changed" | undefined;
  /** With `all`, also collect Core's per-target route offering for the collected ports. */
  targets?:
    | boolean
    | ((
        cli: string,
        ids: readonly string[],
      ) => Promise<{ facts: ReadonlyMap<string, unknown>; producer: CoreProducer | null }>)
    | undefined;
  /** With `all`, also collect the latest scheduled release-health report. */
  releaseHealth?: (() => Promise<ReleaseHealthInput>) | undefined;
  artworkHealth?: string | undefined;
  mediaArtworkHealth?: string | undefined;
  /** With `all`, also collect the latest scheduled release-content scan report. */
  releaseContent?: (() => Promise<ReleaseContentInput>) | undefined;
  /** With `all`, also collect the newest retained upstream observer checkpoint. */
  upstream?: (() => Promise<UpstreamInput>) | undefined;
  /** Optional reviewed progress sources; never changes Core operation assessment. */
  progress?: readonly ProgressSource[] | undefined;
  /** With `all`, also collect every #177 hosted-intake request through the executor's status. */
  hostedIntake?: (() => Promise<HostedStatusAll>) | undefined;
  intakeReceiptRevision?: string | undefined;
  environment: NodeJS.ProcessEnv;
  runner?: string | undefined;
  bindCatalogDefinitions?: boolean;
}) {
  const revision = git(["rev-parse", "HEAD"]).trim();
  const ids = options.all
    ? (options.ports ?? committedPortIds(revision))
    : readSample(options.sample).ports;
  const definitions = committedOperationalDefinition(revision);
  const cliSha256 = sha256(readFileSync(options.cli));
  const envelope = await isolatedCli(options.cli, ["capabilities"]);
  const capabilities = envelope.data as
    | {
        schema_version?: unknown;
        port_capability_schema?: unknown;
        platforms?: unknown;
        commands?: unknown;
      }
    | undefined;
  if (
    !envelope.ok ||
    capabilities?.port_capability_schema !== 1 ||
    typeof capabilities.schema_version !== "number" ||
    !Array.isArray(capabilities.platforms)
  )
    throw new MaintenanceStoreError(
      "portcove capabilities are unavailable or use an unsupported port capability schema",
    );
  const apiSchema = capabilities.schema_version;
  const coreSourceClean = git(["status", "--porcelain", "--", ...coreSemanticPaths]).trim() === "";
  const platform = await readAssessmentPlatform(options.cli, capabilities.platforms);
  // Freshness is the database's order of this ticket, never this runner's clock.
  const acquisition = acquireCollection(options.environment);
  const startedAt = new Date().toISOString();
  if (options.targets && !options.all)
    throw new MaintenanceStoreError("Target-route collection requires --all");
  // Read first: the producer identity keys any reuse of Core results.
  const targetsRead = options.targets
    ? await sourceOutcome(() =>
        (typeof options.targets === "function" ? options.targets : readTargetRoutes)(
          options.cli,
          ids,
        ),
      )
    : undefined;
  const requested = options.reassess ?? "full";
  if (requested === "changed" && (!options.all || !options.targets))
    throw new MaintenanceStoreError("--reassess changed requires --all and --targets");
  const producer = targetsRead?.ok ? targetsRead.value.producer : null;
  const bindingVerified = coreBindingVerified(producer, revision, coreSourceClean);
  const reviewedCatalogBytes = bindingVerified
    ? committedBytes(revision, "crates/portcove-core/catalog/catalog.json")
    : null;
  const catalogBytesVerified =
    reviewedCatalogBytes !== null &&
    sha256(reviewedCatalogBytes) === producer?.embedded_catalog_sha256;
  const currentDefinitionHashes =
    (options.upstream || options.bindCatalogDefinitions) && catalogBytesVerified
      ? await sourceOutcome(async () => {
          const root = mkdtempSync(path.join(os.tmpdir(), "portcove-maintenance-definitions-"));
          try {
            return await inspectCatalogDefinitions(options.cli, root, reviewedCatalogBytes);
          } finally {
            rmSync(root, { recursive: true, force: true });
          }
        })
      : undefined;
  const authored = ids.map((id) => ({
    id,
    record: committedRecord(revision, id),
    operational: definitions.ids.has(id),
    qualification: definitions.qualification.filter((record) => record.scope?.port_id === id),
    observationDefinitionSha256: currentDefinitionHashes?.ok
      ? currentDefinitionHashes.value.get(id)
      : undefined,
    curatedPlatforms: definitions.curated.get(id),
  }));
  const coreSource = coreSourceName(platform);
  const coreTrees = Object.fromEntries(
    coreSemanticPaths.map((entry) => {
      const object = spawnSync(
        "git",
        ["rev-parse", "--verify", "--quiet", `${revision}:${entry}`],
        {
          cwd: repositoryRoot,
          encoding: "utf8",
        },
      );
      return [entry, object.status === 0 ? object.stdout.trim() : "absent"];
    }),
  );
  const reviewedListingsBytes = bindingVerified ? committedBytes(revision, listingsPath) : null;
  const listingsBytesVerified =
    reviewedListingsBytes !== null &&
    sha256(reviewedListingsBytes) === producer?.embedded_listings_sha256;
  // Scoped reuse keys need the reviewed catalog and listings to be exactly what
  // the binary embeds; otherwise every Core result is read again.
  const scope: AssessmentScope | null =
    producer && bindingVerified && catalogBytesVerified && listingsBytesVerified
      ? assessmentScope({
          mechanism: mechanismOf({
            repositoryRoot,
            cli: options.cli,
            blobs: committedBlobs(revision),
            trees: coreTrees,
            dirty: dirtyPaths(),
          }),
          catalog: JSON.parse(reviewedCatalogBytes.toString("utf8")) as Record<string, unknown>,
          listings: JSON.parse(reviewedListingsBytes.toString("utf8")) as Record<string, unknown>,
          ids,
          policy: {
            features: producer.features,
            apiSchema,
            projection: capabilityProjectionVersion,
            platform: `${platform};cli-doctor-platform-v1`,
            isolation: isolationScope,
          },
          collector: loadedCollectorIdentity,
          nowSeconds: Math.floor(Date.now() / 1000),
        })
      : null;
  const reuseKey = scope?.baseKey ?? null;
  const decidedBaseline =
    requested === "changed"
      ? {
          catalog: latestMembers(options.environment, "catalog-records"),
          core: latestMembers(options.environment, coreSource),
        }
      : undefined;
  const subjectDigests = authored.map((subject) => ({
    key: `port:${subject.id}`,
    catalogDigest: sha256(canonicalJson(catalogFactOf(subject))),
  }));
  const history =
    reuseKey === null || requested === "full"
      ? null
      : reuseHistory(options.environment, coreSource);
  const due =
    scope && history?.latest?.coverage === "complete"
      ? reassessmentDue(
          options.environment,
          coreSource,
          authored.map((subject, index) => {
            const subjectScope = scope.subjects.get(subject.id)!;
            return {
              s: subjectDigests[index]!.key,
              k: subjectScope.key,
              c: subjectDigests[index]!.catalogDigest,
              v: subjectScope.visibleUntil,
            };
          }),
        )
      : null;
  const plan = planReassessment({
    requested,
    reuseKey,
    history,
    now: new Date(),
    due,
    subjects: subjectDigests,
    catalogMembers: decidedBaseline?.catalog.members ?? new Map(),
    coreMembers: decidedBaseline?.core.members ?? new Map(),
  });
  const toRead = authored.filter(({ id }) => !plan.reused.has(`port:${id}`)).map(({ id }) => id);
  const coreBatch =
    Array.isArray(capabilities.commands) &&
    capabilities.commands.includes("port-capabilities-batch");
  let coreProcesses = 0;
  let coreLargestOutput = 0;
  let coreSplits = 0;
  const coreReadStarted = performance.now();
  const coreRead = await coreCapabilitiesMany(options.cli, toRead, {
    batch: coreBatch,
    concurrency: options.concurrency ?? 4,
    onProcess: () => coreProcesses++,
    onOutputBytes: (bytes) => (coreLargestOutput = Math.max(coreLargestOutput, bytes)),
    onSplit: () => coreSplits++,
  });
  const coreReadSeconds = (performance.now() - coreReadStarted) / 1000;
  // A clock value that became visible while Core read is unknown to the plan;
  // such a binding records -1, so the next run reads the subject again.
  const afterReadSeconds = Math.floor(Date.now() / 1000);
  const subjects: CollectedSubject[] = authored.map((subject) => {
    const subjectScope = scope?.subjects.get(subject.id);
    return {
      ...subject,
      capabilities: plan.reused.has(`port:${subject.id}`) ? null : coreRead.get(subject.id)!,
      scope: subjectScope && {
        ...subjectScope,
        visibleUntil: boundVisible(subjectScope, afterReadSeconds),
      },
    };
  });
  const mode = options.all ? "all" : "sample";
  if (options.issues && !options.all)
    throw new MaintenanceStoreError("Issue collection requires --all");
  // Each source fails alone: its run records the gap and every other source still lands.
  const issueRead = options.issues ? await sourceOutcome(options.issues) : undefined;
  const issueInventory = issueRead?.ok ? issueRead.value : undefined;
  if (options.releaseHealth && !options.all)
    throw new MaintenanceStoreError("Release-health collection requires --all");
  const healthRead = options.releaseHealth
    ? await sourceOutcome(async () => {
        const report = await options.releaseHealth!();
        return { revision: report.revision, ...releaseHealthFacts(report.report) };
      })
    : undefined;
  if (options.releaseContent && !options.all)
    throw new MaintenanceStoreError("Release-content collection requires --all");
  if (options.artworkHealth && !options.all)
    throw new MaintenanceStoreError("Cover artwork health collection requires --all");
  const artworkRead = options.artworkHealth
    ? await sourceOutcome(() =>
        readScheduledArtworkHealth(options.artworkHealth!, revision, cliSha256),
      )
    : undefined;
  if (options.mediaArtworkHealth && !options.all)
    throw new MaintenanceStoreError("Media artwork health collection requires --all");
  const mediaRead = options.mediaArtworkHealth
    ? await sourceOutcome(() =>
        readScheduledMediaArtworkHealth(
          options.mediaArtworkHealth!,
          revision,
          cliSha256,
          reviewedListingsBytes ?? committedBytes(revision, listingsPath),
        ),
      )
    : undefined;
  const contentRead = options.releaseContent
    ? await sourceOutcome(async () => {
        const report = await options.releaseContent!();
        return { revision: report.revision, ...releaseContentFacts(report.report) };
      })
    : undefined;
  if (options.upstream && !options.all)
    throw new MaintenanceStoreError("Upstream-observation collection requires --all");
  const upstream = options.upstream ? await upstreamObservation(options.upstream) : undefined;
  const progress = options.progress ? await collectProgress(options.progress) : undefined;
  if (options.hostedIntake && !options.all)
    throw new MaintenanceStoreError("Hosted-intake collection requires --all");
  const hostedIntake = options.hostedIntake
    ? await hostedIntakeObservation(options.hostedIntake)
    : undefined;
  const receiptFenceReason =
    hostedIntake && options.intakeReceiptRevision !== undefined
      ? hostedIntake.failed
        ? "observation_failed"
        : hostedIntake.gaps.length
          ? "observation_incomplete"
          : hostedIntake.revision !== options.intakeReceiptRevision
            ? "revision_mismatch"
            : undefined
      : undefined;
  if (hostedIntake && receiptFenceReason) retainHostedIntakeHandoffs(hostedIntake);
  if (options.publication && !options.all)
    throw new MaintenanceStoreError("Publication collection requires --all");
  const publicationRead = options.publication
    ? await sourceOutcome(async () => {
        const observation = await (
          typeof options.publication === "function" ? options.publication : readPublication
        )(options.cli, revision);
        return publicationFacts(observation);
      })
    : undefined;
  if (options.delivery && !options.all)
    throw new MaintenanceStoreError("Definition-delivery collection requires --all");
  const deliveryRead = options.delivery
    ? await sourceOutcome(async () => {
        const inspection = await (
          typeof options.delivery === "function" ? options.delivery : readDefinitionDelivery
        )(options.cli);
        return { location: inspection.metadata_base_url, ...deliveryFacts(inspection) };
      })
    : undefined;
  if (options.releasedClient && !options.all)
    throw new MaintenanceStoreError("Released-client collection requires --all");
  const clientRead = options.releasedClient
    ? await sourceOutcome(async () =>
        releasedClientFacts(
          await (
            typeof options.releasedClient === "function"
              ? options.releasedClient
              : readReleasedClient
          )(),
        ),
      )
    : undefined;
  const record = (baseline?: Map<string, SourceBaseline>) => {
    const members = (source: string) => baseline?.get(source)?.members ?? new Map<string, string>();
    return collectionSql({
      mode,
      acquisition,
      revision,
      cliSha256,
      apiSchema,
      runner: options.runner ?? process.env.PORTCOVE_MAINTENANCE_RUNNER?.trim() ?? "generic",
      startedAt,
      platform,
      subjects,
      reassessment: plan.reassessment,
      ...(issueRead
        ? {
            issues: issueRead.ok
              ? {
                  repository: issueRead.value.repository,
                  observedAt: issueRead.value.observed_at,
                  facts: issueFacts(issueRead.value),
                  roadmapProjectId: issueRead.value.roadmap_project_id,
                }
              : {
                  repository: "",
                  observedAt: "",
                  facts: new Map(),
                  failure: failedSource("source:issues-project", issueRead.message),
                },
          }
        : {}),
      ...(healthRead
        ? {
            releaseHealth: healthRead.ok
              ? healthRead.value
              : {
                  revision: "release-health:unavailable",
                  failed: true,
                  expected: null,
                  facts: new Map(),
                  gaps: [failedSource("source:release-health-report", healthRead.message)],
                },
          }
        : {}),
      ...(artworkRead
        ? {
            artworkHealth: artworkRead.ok
              ? artworkRead.value
              : {
                  revision: "cover-artwork-health:unavailable",
                  failed: true,
                  complete: false,
                  expected: null,
                  facts: new Map(),
                  gaps: [failedSource("source:cover-artwork-health", artworkRead.message)],
                },
          }
        : {}),
      ...(mediaRead
        ? {
            mediaArtworkHealth: mediaRead.ok
              ? mediaRead.value
              : {
                  revision: "media-artwork-health:unavailable",
                  failed: true,
                  complete: false,
                  expected: null,
                  facts: new Map(),
                  gaps: [failedSource("source:media-artwork-health", mediaRead.message)],
                },
          }
        : {}),
      ...(contentRead
        ? {
            releaseContent: contentRead.ok
              ? contentRead.value
              : {
                  revision: "release-content:unavailable",
                  failed: true,
                  expected: null,
                  facts: new Map(),
                  gaps: [failedSource("source:release-content-report", contentRead.message)],
                },
          }
        : {}),
      ...(upstream ? { upstream } : {}),
      ...(progress ? { progress } : {}),
      ...(hostedIntake ? { hostedIntake } : {}),
      ...(targetsRead?.ok ? { producer: targetsRead.value.producer, coreSourceClean } : {}),
      ...(targetsRead
        ? {
            targets: targetsRead.ok
              ? {
                  facts: targetsRead.value.facts,
                  expected: targetsRead.value.facts.size,
                  catalogBytesVerified,
                }
              : {
                  facts: new Map(),
                  expected: 0,
                  failure: failedSource("source:core-target-routes", targetsRead.message),
                },
          }
        : {}),
      ...(publicationRead
        ? {
            publication: publicationRead.ok
              ? {
                  revision,
                  ...publicationRead.value,
                }
              : {
                  revision: `${revision}+inspection:unavailable`,
                  facts: new Map(),
                  expected: null,
                  gaps: [failedSource("source:definition-publication", publicationRead.message)],
                },
          }
        : {}),
      ...(deliveryRead
        ? {
            delivery: deliveryRead.ok
              ? deliveryRead.value
              : {
                  revision: "definition-delivery;inspection=unavailable",
                  location: null,
                  facts: new Map(),
                  expected: null,
                  gaps: [failedSource("source:definition-delivery", deliveryRead.message)],
                },
          }
        : {}),
      ...(clientRead
        ? {
            releasedClient: clientRead.ok
              ? clientRead.value
              : {
                  revision: "released-client;unavailable",
                  facts: new Map(),
                  expected: null,
                  gaps: [failedSource("source:released-client", clientRead.message)],
                },
          }
        : {}),
      ...(baseline
        ? {
            baseline: Object.fromEntries([...baseline].map(([source, { run }]) => [source, run])),
            latest: {
              catalog: members("catalog-records"),
              core: members(coreSourceName(platform)),
              ...(issueRead ? { issues: members("issues-project") } : {}),
              ...(healthRead ? { releaseHealth: members("release-health") } : {}),
              ...(artworkRead ? { artworkHealth: members("cover-artwork-health") } : {}),
              ...(mediaRead ? { mediaArtworkHealth: members("media-artwork-health") } : {}),
              ...(contentRead ? { releaseContent: members("release-content") } : {}),
              ...(upstream ? { upstream: members("upstream-observations") } : {}),
              ...(hostedIntake ? { hostedIntake: members("hosted-intake") } : {}),
              ...(publicationRead ? { publication: members("definition-publication") } : {}),
              ...(deliveryRead ? { delivery: members("definition-delivery") } : {}),
              ...(clientRead ? { releasedClient: members("released-client") } : {}),
              ...(targetsRead ? { targets: members("core-target-routes") } : {}),
            },
          }
        : {}),
    });
  };
  const sources = [
    "catalog-records",
    coreSourceName(platform),
    ...(issueRead ? ["issues-project"] : []),
    ...(healthRead ? ["release-health"] : []),
    ...(artworkRead ? ["cover-artwork-health"] : []),
    ...(mediaRead ? ["media-artwork-health"] : []),
    ...(contentRead ? ["release-content"] : []),
    ...(upstream ? ["upstream-observations"] : []),
    ...(hostedIntake ? ["hosted-intake"] : []),
    ...(publicationRead ? ["definition-publication"] : []),
    ...(deliveryRead ? ["definition-delivery"] : []),
    ...(clientRead ? ["released-client"] : []),
    ...(targetsRead ? ["core-target-routes"] : []),
  ];
  // A changes-only diff is exact only against the baseline the store still holds;
  // if another run finished meanwhile, reread it. External reads are not repeated.
  for (let attempt = 1; ; attempt++) {
    const baseline =
      mode === "all"
        ? new Map(
            sources.map((source) => {
              const prior =
                attempt === 1 && decidedBaseline
                  ? source === "catalog-records"
                    ? decidedBaseline.catalog
                    : source === coreSource
                      ? decidedBaseline.core
                      : undefined
                  : undefined;
              return [source, prior ?? latestMembers(options.environment, source)];
            }),
          )
        : undefined;
    // Reuse binds the considered baselines. The transaction confirms that the
    // first attempt still has those exact runs, and retries verify them again.
    if (
      plan.reused.size &&
      (baseline?.get("catalog-records")?.run !== decidedBaseline?.catalog.run ||
        baseline?.get(coreSource)?.run !== decidedBaseline?.core.run)
    )
      throw new MaintenanceStoreError(
        "A newer maintenance collection finished while reuse was being decided; this one replaced nothing. Rerun.",
      );
    try {
      runSql(options.environment, record(baseline), { timeoutMs: collectionTimeoutMs });
      break;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      if (staleCollectionPattern.test(message))
        throw new MaintenanceStoreError(
          `A newer maintenance collection finished first; this one replaced nothing. ${message.slice(0, 1000)}`,
        );
      if (attempt < 3 && baselineChangedPattern.test(message)) continue;
      throw error;
    }
  }
  return {
    mode,
    revision,
    reassessment: {
      requested,
      mode: plan.reassessment.mode,
      reuse_key: plan.reassessment.reuseKey,
      reused: plan.reused.size,
      reason: plan.reason,
      mechanism: scope?.mechanism.mode ?? null,
      ...(scope?.mechanism.reason ? { mechanism_reason: scope.mechanism.reason } : {}),
      due: due ? dueReasons(due) : null,
    },
    core_read: {
      subjects: toRead.length,
      batch: coreBatch,
      processes: coreProcesses,
      seconds: Math.round(coreReadSeconds * 10) / 10,
      largest_output_bytes: coreLargestOutput,
      splits: coreSplits,
    },
    cli_sha256: cliSha256,
    subjects: subjects.length,
    issues: issueInventory?.issues.length ?? null,
    backlog_lifecycle: issueInventory?.roadmap_project_id
      ? backlogLifecycleReview(issueFacts(issueInventory), issueInventory.roadmap_project_id)
      : null,
    /** Sources whose read failed alone; their runs record the gap and prior facts stay current. */
    failed_sources: [
      ...(issueRead && !issueRead.ok ? ["issues-project"] : []),
      ...(healthRead && !healthRead.ok ? ["release-health"] : []),
      ...(artworkRead && !artworkRead.ok ? ["cover-artwork-health"] : []),
      ...(mediaRead && !mediaRead.ok ? ["media-artwork-health"] : []),
      ...(contentRead && !contentRead.ok ? ["release-content"] : []),
      ...(upstream?.failed ? ["upstream-observations"] : []),
      ...(hostedIntake?.failed ? ["hosted-intake"] : []),
      ...(publicationRead && !publicationRead.ok ? ["definition-publication"] : []),
      ...(deliveryRead && !deliveryRead.ok ? ["definition-delivery"] : []),
      ...(clientRead && (!clientRead.ok || clientRead.value.gaps.length)
        ? ["released-client"]
        : []),
      ...(targetsRead && !targetsRead.ok ? ["core-target-routes"] : []),
    ],
    /** What the appointed location served this time; not served or an outage erases nothing. */
    delivery: deliveryRead?.ok
      ? {
          serving: deliveryRead.value.gaps[0]?.code ?? "verified",
          published: deliveryRead.value.facts.size,
        }
      : deliveryRead
        ? { serving: "inspection-unavailable", published: 0 }
        : null,
    artwork_health: artworkRead?.ok
      ? {
          coverage: artworkRead.value.complete ? "complete" : "partial",
          rows: artworkRead.value.rows,
          counts: artworkRead.value.counts,
        }
      : artworkRead
        ? { coverage: "failed" }
        : null,
    media_artwork_health: mediaRead?.ok
      ? {
          coverage: mediaRead.value.complete ? "complete" : "partial",
          expected: mediaRead.value.expected,
          counts: mediaRead.value.counts,
          image_requests: mediaRead.value.image_requests,
          image_bytes: mediaRead.value.image_bytes,
          retry_at: mediaRead.value.retry_at,
        }
      : mediaRead
        ? { coverage: "failed" }
        : null,
    release_content: contentRead
      ? contentRead.ok
        ? {
            revision: contentRead.value.revision,
            coverage: contentRead.value.gaps.length ? "partial" : "complete",
            facts: contentRead.value.facts.size,
            gaps: contentRead.value.gaps.length,
          }
        : { revision: "release-content:unavailable", coverage: "failed", facts: 0, gaps: 1 }
      : null,
    upstream: upstream
      ? {
          revision: upstream.revision,
          coverage: upstream.failed ? "failed" : upstream.gaps.length ? "partial" : "complete",
          facts: upstream.facts.size,
          gaps: upstream.gaps.length,
        }
      : null,
    hosted_intake: hostedIntake
      ? {
          revision: hostedIntake.revision,
          coverage: hostedIntake.failed
            ? "failed"
            : hostedIntake.gaps.length
              ? "partial"
              : "complete",
          ...(options.intakeReceiptRevision !== undefined
            ? { receipt_fence: receiptFenceReason ? "deferred" : "verified" }
            : {}),
          ...(receiptFenceReason ? { receipt_fence_reason: receiptFenceReason } : {}),
          requests: hostedIntake.expected,
          facts: hostedIntake.facts.size,
          gaps: hostedIntake.gaps.length,
        }
      : null,
    core_gaps: subjects.filter(
      ({ capabilities: fact }) =>
        fact !== null && !fact.ok && !subjectScopedRefusals.has(fact.error?.code ?? ""),
    ).length,
  };
}

const corePrefix = "core-port-capabilities-";

export const reportHistoryLimit = 12;

const reportQuery = (
  from: string,
  through: string,
  withInterventionEvidence: boolean,
) => `WITH latest_issue AS (
    SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload
      FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
      WHERE r.source = 'issues-project' AND r.coverage <> 'in_progress'
      ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC
  ), present_issue AS (
    SELECT subject_key, payload FROM latest_issue WHERE payload <> portcove_maintenance.absent_payload()
  ), latest_health AS (
    SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload
      FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
      WHERE r.source = 'release-health' AND r.coverage <> 'in_progress'
      ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC
  ), latest_content AS (
    SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload
      FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
      WHERE r.source = 'release-content' AND r.coverage <> 'in_progress'
      ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC
  ), latest_upstream AS (
    SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload, o.content_sha256
      FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
      WHERE r.source = 'upstream-observations' AND r.coverage <> 'in_progress'
      ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC
  ), latest_targets AS (
    SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload
      FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
      WHERE r.source = 'core-target-routes' AND r.coverage <> 'in_progress'
      ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC
  ), latest_hosted AS (
    SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload
      FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
      WHERE r.source = 'hosted-intake' AND r.coverage <> 'in_progress'
      ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC
  ), latest_catalog AS (
    SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload
      FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
      WHERE r.source = 'catalog-records' AND r.coverage <> 'in_progress'
      ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC
  ), core_latest AS (
    -- The latest finished Core run of each host platform.
    SELECT DISTINCT ON (source) source, substring(source FROM ${corePrefix.length + 1}) AS platform,
           run_id, member_digest, gaps
      FROM portcove_maintenance.collection_runs
      WHERE source LIKE '${corePrefix}%' AND coverage <> 'in_progress'
      ORDER BY source, acquisition DESC
  ), core_member AS (
    SELECT cl.platform, m.subject_key
      FROM core_latest cl CROSS JOIN LATERAL portcove_maintenance.run_members(cl.run_id) m
      WHERE cl.member_digest IS NOT NULL
    UNION
    SELECT cl.platform, o.subject_key
      FROM core_latest cl JOIN portcove_maintenance.observations o ON o.run_id = cl.run_id
      WHERE cl.member_digest IS NULL
  ), core_gap AS (
    SELECT cl.platform, g ->> 'subject_key' AS subject_key, g ->> 'code' AS code, g ->> 'message' AS message
      FROM core_latest cl CROSS JOIN LATERAL jsonb_array_elements(cl.gaps) g
  ), latest_gap_runs AS (
    SELECT scope.source, latest.gaps
      FROM (VALUES ('hosted-intake'), ('release-health'), ('release-content'),
                   ('upstream-observations')) scope(source)
      CROSS JOIN LATERAL (
        SELECT r.gaps FROM portcove_maintenance.collection_runs r
          WHERE r.source = scope.source AND r.coverage NOT IN ('in_progress', 'failed')
          ORDER BY r.acquisition DESC LIMIT 1
      ) latest
  ), report_gaps AS (
    -- Match the first gap per subject in the latest eligible run, retaining array order.
    SELECT DISTINCT ON (r.source, gap.value ->> 'subject_key')
           r.source, gap.value ->> 'subject_key' AS subject_key, gap.value
      FROM latest_gap_runs r
      CROSS JOIN LATERAL jsonb_array_elements(r.gaps) WITH ORDINALITY AS gap(value, position)
      WHERE gap.value ->> 'subject_key' IS NOT NULL
      ORDER BY r.source, gap.value ->> 'subject_key', gap.position
  ), assessed AS (
    SELECT c.*, split_part(c.subject_key, '@', 1) AS port_key, split_part(c.subject_key, '@', 2) AS platform
      FROM portcove_maintenance.subject_current c
      -- Handoffs and hold wakes (A49) are not ports.
      WHERE NOT starts_with(c.subject_key, 'handoff:') AND NOT starts_with(c.subject_key, 'wake:')
  ), assessed_ports AS (
    SELECT DISTINCT port_key FROM assessed
  ), issue_catalog_keys AS (
    -- Match jsonb's top-level membership for retained array, string or object values.
    SELECT i.subject_key, marker.value #>> '{}' AS catalog_id
      FROM present_issue i
      CROSS JOIN LATERAL jsonb_array_elements(
        CASE jsonb_typeof(i.payload -> 'catalog_ids')
          WHEN 'array' THEN i.payload -> 'catalog_ids'
          WHEN 'string' THEN jsonb_build_array(i.payload -> 'catalog_ids')
          ELSE '[]'::jsonb
        END
      ) marker(value)
      WHERE jsonb_typeof(marker.value) = 'string'
    UNION ALL
    SELECT i.subject_key, marker.catalog_id
      FROM present_issue i
      CROSS JOIN LATERAL jsonb_object_keys(
        CASE WHEN jsonb_typeof(i.payload -> 'catalog_ids') = 'object'
          THEN i.payload -> 'catalog_ids' ELSE '{}'::jsonb END
      ) marker(catalog_id)
  ), issue_links AS (
    SELECT p.port_key, k.subject_key
      FROM assessed_ports p
      JOIN issue_catalog_keys k ON k.catalog_id = substring(p.port_key FROM 6)
    UNION
    SELECT p.port_key, i.subject_key
      FROM assessed_ports p
      JOIN latest_catalog c ON c.subject_key = p.port_key
      JOIN present_issue i
        ON i.payload ->> 'number' = c.payload -> 'authored_record' -> 'listing' ->> 'issue_number'
  ), port_work AS (
    SELECT l.port_key, json_agg(json_build_object(
        'number', (i.payload ->> 'number')::integer,
        'state', i.payload ->> 'state',
        'title', i.payload ->> 'title',
        'project', i.payload -> 'project',
        'blocked_by', i.payload -> 'blocked_by',
        'canonical', i.payload ->> 'number' = c.payload -> 'authored_record' -> 'listing' ->> 'issue_number'
      ) ORDER BY (i.payload ->> 'number')::integer) AS work
      FROM issue_links l
      JOIN present_issue i ON i.subject_key = l.subject_key
      LEFT JOIN latest_catalog c ON c.subject_key = l.port_key
      GROUP BY l.port_key
  )
SELECT json_build_object(
  'handoffs', ${openHandoffsSql},
  'hosted_intake', (SELECT coalesce(json_agg(json_build_object('subject_key', h.subject_key, 'facts', h.payload,
        'latest_gap', hg.value ->> 'code',
        'issues', (SELECT coalesce(json_agg(json_build_object('number', (i.payload ->> 'number')::integer,
                     'state', i.payload ->> 'state', 'status', i.payload -> 'project' -> 0 -> 'fields' ->> 'Status')
                     ORDER BY (i.payload ->> 'number')::integer), '[]')
                     FROM present_issue i
                     WHERE (i.payload ->> 'number')::bigint IN (
                       SELECT (s ->> 'linked_issue')::bigint FROM jsonb_array_elements(h.payload -> 'slots') s
                        WHERE jsonb_typeof(s -> 'linked_issue') = 'number')))
        ORDER BY (h.payload ->> 'request_comment')::bigint), '[]')
      FROM latest_hosted h
      LEFT JOIN report_gaps hg ON hg.source = 'hosted-intake' AND hg.subject_key = h.subject_key
      WHERE h.payload <> portcove_maintenance.absent_payload()),
  'publication', (SELECT coalesce(json_agg(json_build_object('definition', p.subject_key, 'facts', p.payload)
        ORDER BY p.subject_key), '[]')
      FROM (SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload
              FROM portcove_maintenance.observations o
              JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
              WHERE r.source = 'definition-publication' AND r.coverage <> 'in_progress'
              ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC) p
      WHERE p.payload <> portcove_maintenance.absent_payload()),
  -- Last verified publication only: a run that did not verify records no facts.
  -- A withdrawal (absent after a verified read) stays visible as such.
  'delivery', (SELECT coalesce(json_agg(json_build_object('definition', d.subject_key, 'facts', d.payload)
        ORDER BY d.subject_key), '[]')
      FROM (SELECT DISTINCT ON (o.subject_key) o.subject_key, o.payload
              FROM portcove_maintenance.observations o
              JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
              WHERE r.source = 'definition-delivery' AND r.coverage = 'complete'
              ORDER BY o.subject_key, r.acquisition DESC, o.observation_id DESC) d),
  'delivery_verified', (SELECT json_build_object('run_id', run_id, 'source_revision', source_revision,
        'completed_at', completed_at)
      FROM portcove_maintenance.collection_runs
      WHERE source = 'definition-delivery' AND coverage = 'complete'
      ORDER BY acquisition DESC LIMIT 1),
  'universe_inputs', json_build_object(
    -- buildUniverse needs identity and lineage, while assessment explanations use the full stored facts.
    'records', (SELECT coalesce(json_agg(
        jsonb_build_object('listing', CASE WHEN jsonb_typeof(record.value -> 'listing') = 'object' THEN (
          SELECT coalesce(jsonb_object_agg(field.key,
            CASE WHEN field.key = 'original_game' AND jsonb_typeof(field.value) = 'object'
              THEN jsonb_build_object('id', field.value -> 'id') ELSE field.value END), '{}')
          FROM jsonb_each(record.value -> 'listing') field
          WHERE field.key IN ('id', 'name', 'issue_number', 'project_url', 'original_game_title', 'original_game')
        ) ELSE record.value -> 'listing' END) || (
          SELECT coalesce(jsonb_object_agg(field.key, field.value), '{}')
          FROM jsonb_each(record.value) field
          WHERE field.key IN ('upstream_lineage', 'original_game_review')
        ) ORDER BY lc.subject_key), '[]')
      FROM latest_catalog lc
      CROSS JOIN LATERAL (VALUES (lc.payload -> 'authored_record')) record(value)
      WHERE lc.payload <> portcove_maintenance.absent_payload()
        AND jsonb_typeof(record.value) = 'object'),
    'issues', (SELECT coalesce(json_object_agg('issue:' || (i.payload ->> 'number'), i.payload), '{}')
                 FROM present_issue i),
    'intake', (SELECT coalesce(json_object_agg(h.subject_key, h.payload), '{}')
                 FROM latest_hosted h WHERE h.payload <> portcove_maintenance.absent_payload())),
  -- Every pending condition, and the most recent resolutions as history.
  'reconsiderations', (SELECT coalesce(json_agg(x ORDER BY x.status <> 'pending', x.resolved_at DESC NULLS FIRST, x.reconsideration_id), '[]')
      FROM (SELECT reconsideration_id, subject_key, kind, status, revisit_authority, condition, created_at,
                   resolved_at, resolution
              FROM portcove_maintenance.reconsiderations
             WHERE status = 'pending'
            UNION ALL
            (SELECT reconsideration_id, subject_key, kind, status, revisit_authority, condition, created_at,
                    resolved_at, resolution
               FROM portcove_maintenance.reconsiderations
              WHERE status <> 'pending' ORDER BY resolved_at DESC LIMIT 200)) x),
  -- Per source: the latest attempt and the latest read that did not fail.
  -- A serving observation (verified, or a typed not-served, incomplete or expired
  -- result) observes the source; an outage or a failed tool does not.
  'freshness', (SELECT coalesce(json_agg(json_build_object('source', f.source, 'attempted_at', f.attempted_at,
        'last_good_at', f.last_good_at, 'observed_at', f.observed_at) ORDER BY f.source), '[]')
      FROM (SELECT source, max(completed_at) AS attempted_at,
                   max(completed_at) FILTER (WHERE coverage IN ('complete', 'partial')) AS last_good_at,
                   max(completed_at) FILTER (WHERE coverage IN ('complete', 'partial')
                     OR (coverage = 'failed' AND gaps -> 0 ->> 'code' IN ('not_served', 'incomplete', 'expired')))
                     AS observed_at
              FROM portcove_maintenance.collection_runs
             WHERE coverage <> 'in_progress' GROUP BY source) f),
  'managed_route_inputs', (SELECT coalesce(json_agg(json_build_object(
        'port_key', c.subject_key, 'targets', t.payload, 'upstream', u.payload,
        'definition_sha256', c.payload ->> 'observation_definition_sha256',
        'curated_platforms', c.payload -> 'curated_platforms')
        ORDER BY c.subject_key), '[]')
      FROM latest_catalog c
      -- Assessed ports already return these two payloads in subject_port_facts.
      LEFT JOIN assessed_ports a ON a.port_key = c.subject_key
      LEFT JOIN latest_targets t ON t.subject_key = c.subject_key AND a.port_key IS NULL
      LEFT JOIN latest_upstream u ON u.subject_key = c.subject_key AND a.port_key IS NULL
      WHERE c.payload -> 'operational_definition' = 'true'::jsonb),
  'upstream_present_members', (SELECT coalesce(json_object_agg(u.subject_key, u.content_sha256), '{}')
      FROM latest_upstream u WHERE u.payload <> portcove_maintenance.absent_payload()),
  'managed_release_observations', (
    SELECT coalesce(json_agg(candidate.value || jsonb_build_object('recorded_at', o.observed_at${
      withInterventionEvidence
        ? `, 'port_key', o.subject_key, 'observer_revision', r.source_revision,
             'definition_sha256', source.value ->> 'catalog_definition_sha256'`
        : ""
    })
                             ORDER BY o.observed_at, o.observation_id), '[]')
    FROM portcove_maintenance.observations o
    JOIN portcove_maintenance.collection_runs r ON r.run_id = o.run_id
    CROSS JOIN LATERAL jsonb_array_elements(CASE WHEN jsonb_typeof(o.payload -> 'sources') = 'array'
          THEN o.payload -> 'sources' ELSE '[]'::jsonb END) AS source(value)
    CROSS JOIN LATERAL jsonb_array_elements(CASE WHEN jsonb_typeof(source.value -> 'managed_release_candidates') = 'array'
          THEN source.value -> 'managed_release_candidates' ELSE '[]'::jsonb END) AS candidate(value)
    WHERE r.source = 'upstream-observations' AND r.coverage IN ('complete', 'partial')
      AND o.observed_at BETWEEN ${literal(from)}::timestamptz AND ${literal(through)}::timestamptz
  ),
  'progress', ${progressReportQuery},
  'generation', (SELECT coalesce(max(acquisition), 0) FROM portcove_maintenance.collection_runs
      WHERE coverage <> 'in_progress'),
  'runs', (SELECT coalesce(json_agg(r ORDER BY r.source, r.acquisition DESC), '[]') FROM (
      SELECT DISTINCT ON (source) source, run_id, runner, source_revision, started_at, acquisition, completed_at, coverage,
             reassessment, reused_count,
             expected_count, observed_count, gaps, member_count, member_digest
        FROM portcove_maintenance.collection_runs WHERE coverage <> 'in_progress' ORDER BY source, acquisition DESC) r),
  'unassessed_gaps', (SELECT coalesce(json_agg(json_build_object('subject_key', g.subject_key || '@' || g.platform,
        'port_key', g.subject_key, 'platform', g.platform, 'code', g.code, 'message', g.message)
        ORDER BY g.platform, g.subject_key), '[]')
      FROM core_gap g
      WHERE NOT EXISTS (SELECT 1 FROM assessed a WHERE a.port_key = g.subject_key AND a.platform = g.platform)),
  'subjects', (SELECT coalesce(json_agg(s ORDER BY s.subject_key), '[]') FROM (
      SELECT c.subject_key, c.port_key, c.platform, c.sequence, a.state, a.policy_version, a.input_digest,
        a.assessed_at, a.explanation,
        -- Last material transition, separate from the latest applicable assessment and verification.
        c.updated_at AS changed_at, c.updated_at, c.assessment_id AS transition_assessment_id,
        c.applicable_assessment_id AS assessment_id, c.verified_at, c.verified_run_id,
        -- The binary, source and binding of the run that last verified this subject.
        (SELECT r.source_revision FROM portcove_maintenance.collection_runs r
          WHERE r.run_id = c.verified_run_id) AS verified_by,
        (SELECT json_agg(json_build_object('sequence', t.sequence, 'state', t.state, 'recorded_at', t.recorded_at,
                 'returns_to_earlier_result', t.returns_to_earlier_result) ORDER BY t.sequence)
           FROM (SELECT sequence, state, recorded_at, returns_to_earlier_result
               FROM portcove_maintenance.subject_transitions
               WHERE subject_key = c.subject_key ORDER BY sequence DESC LIMIT ${reportHistoryLimit}) t) AS history,
        c.sequence > ${reportHistoryLimit} AS earlier_history_available,
        (SELECT json_agg(json_build_object('source', o.source, 'run_id', o.run_id, 'input_revision', o.input_revision,
                 'scope', o.scope, 'observed_at', o.observed_at, 'content_sha256', o.content_sha256,
                 'absent', o.payload = portcove_maintenance.absent_payload(),
                 'changes_only', o.changes_only) ORDER BY o.source)
           FROM (SELECT DISTINCT ON (r.source) r.source, ob.run_id, ob.input_revision,
                        ob.scope, ob.observed_at, ob.content_sha256, ob.payload,
                        r.member_digest IS NOT NULL AND r.coverage IN ('complete', 'partial') AS changes_only
                   FROM portcove_maintenance.observations ob
                   JOIN portcove_maintenance.collection_runs r ON r.run_id = ob.run_id
                   WHERE ob.subject_key = c.port_key AND r.coverage <> 'in_progress'
                     AND (r.source = 'catalog-records' OR r.source = '${corePrefix}' || c.platform)
                   ORDER BY r.source, r.acquisition DESC, ob.observation_id DESC) o) AS observations,
        m.subject_key IS NOT NULL AS in_latest_core_run,
        (SELECT json_build_object('code', g.code, 'message', g.message) FROM core_gap g
          WHERE g.platform = c.platform AND g.subject_key = c.port_key LIMIT 1) AS latest_core_gap
        FROM assessed c
        JOIN portcove_maintenance.assessments a ON a.assessment_id = c.applicable_assessment_id
        LEFT JOIN core_member m ON m.platform = c.platform AND m.subject_key = c.port_key) s),
  'subject_port_facts', (SELECT coalesce(json_agg(f ORDER BY f.port_key), '[]') FROM (
      SELECT p.port_key,
        lc.payload = portcove_maintenance.absent_payload() AS removed,
        (SELECT CASE WHEN h.payload = portcove_maintenance.absent_payload() THEN NULL ELSE h.payload END
           FROM latest_health h WHERE h.subject_key = p.port_key) AS release_health,
        health_gap.value ->> 'code' AS latest_health_gap,
        (SELECT CASE WHEN rc.payload = portcove_maintenance.absent_payload() THEN NULL ELSE rc.payload END
           FROM latest_content rc WHERE rc.subject_key = p.port_key) AS release_content,
        content_gap.value AS latest_content_gap,
        u.payload AS upstream,
        u.payload = portcove_maintenance.absent_payload() AS upstream_absent,
        t.payload AS target_routes,
        t.payload = portcove_maintenance.absent_payload() AS target_routes_absent,
        upstream_gap.value AS latest_upstream_gap,
        json_build_object(
          'name', lc.payload -> 'authored_record' -> 'listing' ->> 'name',
          'game', lc.payload -> 'authored_record' -> 'listing' ->> 'original_game_title',
          'platforms', lc.payload -> 'authored_record' -> 'listing' -> 'platforms',
          'operational_definition', lc.payload -> 'operational_definition',
          'target_key', lc.payload -> 'authored_record' -> 'upstream_lineage' ->> 'target_key',
          'lineage', (SELECT coalesce(json_agg(json_build_object('relationship', d ->> 'relationship',
                        'outcome', d ->> 'outcome', 'related_port', d -> 'related_port' ->> 'id')), '[]')
                        FROM jsonb_array_elements(coalesce(lc.payload -> 'authored_record' -> 'upstream_lineage' -> 'decisions', '[]')) d),
          'qualification', (SELECT coalesce(json_agg(json_build_object('platform', q -> 'scope' ->> 'platform',
                        'outcome', q ->> 'outcome', 'check_version', q -> 'scope' ->> 'check_version',
                        'artifact_sha256', q -> 'scope' ->> 'artifact_sha256')), '[]')
                        FROM jsonb_array_elements(coalesce(lc.payload -> 'scoped_qualification', '[]')) q)
        ) AS identity,
        coalesce(w.work, '[]') AS work
        FROM assessed_ports p
        LEFT JOIN latest_catalog lc ON lc.subject_key = p.port_key
        LEFT JOIN latest_upstream u ON u.subject_key = p.port_key
        LEFT JOIN latest_targets t ON t.subject_key = p.port_key
        LEFT JOIN report_gaps health_gap
          ON health_gap.source = 'release-health' AND health_gap.subject_key = p.port_key
        LEFT JOIN report_gaps content_gap
          ON content_gap.source = 'release-content' AND content_gap.subject_key = p.port_key
        LEFT JOIN report_gaps upstream_gap
          ON upstream_gap.source = 'upstream-observations' AND upstream_gap.subject_key = p.port_key
        LEFT JOIN port_work w ON w.port_key = p.port_key) f)
);`;

export interface InventoryReport {
  format: "portcove-maintenance-inventory";
  format_version: typeof inventoryFormatVersion;
  generated_at: string;
  /**
   * The newest finished collection acquisition the report reflects. A report
   * never replaces one with a greater generation, whatever the clocks say.
   */
  generation: number;
  scope: "declared-sample" | "complete-authored-catalog";
  /**
   * Every known game and implementation from canonical identities, with their
   * relationships as edges. Absent from reports made before #4129's universe.
   */
  universe?: UniverseEntry[];
  publication: {
    status: "unknown" | "observed";
    reason: string;
    /** What the appointed location served at the latest read, separate from what was last verified. */
    serving?: PublicationServing | null;
    definitions?: PublicationEntry[];
  };
  unsupported_sources: { source: string; reason: string }[];
  runs: unknown[];
  progress?: ReturnType<typeof visibleProgress>;
  managed_release_eligibility?: ReturnType<typeof managedReleaseEligibilityWindow>;
  managed_intervention_evidence?: ReturnType<typeof scopedManagedInterventions>;
  managed_route_observation_coverage?: ReturnType<typeof managedRouteObservationCoverage>;
  /** Per source: when it was last attempted and last read successfully, aged against this report. */
  freshness?: SourceFreshness[];
  subjects: unknown[];
  unassessed_gaps?: { subject_key: string; code: string; message: string }[];
  /** Latest facts per `intake:<request>`, with linked issues joined to issue facts. */
  hosted_intake?: HostedIntakeEntry[];
  /** Open executor handoffs with their registry entry and newest open operation; dispatch is disabled. */
  handoffs?: OpenHandoff[];
  /** Pending holds and deferrals with their revisit authority, then the latest resolutions. */
  reconsiderations?: ReconsiderationEntry[];
}

export interface ReconsiderationEntry {
  reconsideration_id: string;
  subject_key: string;
  kind: string;
  status: "pending" | "satisfied" | "withdrawn";
  revisit_authority: string;
  condition: Record<string, unknown>;
  created_at: string;
  resolved_at: string | null;
  resolution: Record<string, unknown> | null;
  /**
   * For a pending deferral: linked port assessments that changed since it was
   * recorded. Shown for its authority to reconsider; never applied automatically.
   */
  technical_changes?: { subject_key: string; state: string; changed_at: string }[];
  /** Derived from a complete issue read; never changes the recorded condition or status. */
  dependency_wake?: "waiting" | "review-ready" | "unknown";
  /** Verified post-hold evidence for the recorded owner to review. */
  material_evidence?: HoldEvidence[];
}

interface HoldEvidence {
  port_key: string;
  source: "upstream-observations" | "core-capabilities";
  platform?: string;
  provider?: "github" | "gitlab";
  repository_id?: number;
  changed_at: string;
  content_sha256: string;
}

interface HoldEvidenceSubject {
  port_key: string;
  platform?: string | null;
  removed?: boolean | null;
  work?: { number?: number; canonical?: boolean; state?: string }[];
  upstream?: unknown;
  latest_upstream_gap?: unknown;
  in_latest_core_run?: boolean;
  latest_core_gap?: unknown;
  verified_at?: string | null;
  observations?:
    | {
        source: string;
        observed_at: string;
        content_sha256: string;
        absent: boolean;
        changes_only: boolean;
      }[]
    | null;
}

const evidenceDigest = (value: unknown): value is string =>
  typeof value === "string" && /^[a-f0-9]{64}$/u.test(value);

export function holdEvidence(
  entries: readonly ReconsiderationEntry[],
  subjects: readonly HoldEvidenceSubject[],
  {
    completeIssueRead,
    upstreamMembershipVerified,
    upstreamRead,
    now,
  }: {
    completeIssueRead: boolean;
    upstreamMembershipVerified: boolean;
    upstreamRead?: { coverage: string; completed_at: string | null } | undefined;
    now: Date;
  },
): ReconsiderationEntry[] {
  const ownerIssue = (entry: ReconsiderationEntry) => {
    const issue = /^issue:([1-9][0-9]*)$/u.exec(entry.subject_key)?.[1];
    return completeIssueRead &&
      issue &&
      entry.condition.source === "issues-project" &&
      entry.condition.project_status === "Blocked"
      ? Number(issue)
      : undefined;
  };
  const directPorts = new Set<string>();
  const portByIssue = new Map<number, Set<string>>();
  for (const entry of entries) {
    if (entry.status !== "pending" || entry.kind !== "technical_hold") continue;
    if (entry.condition.source === "core-target-routes") directPorts.add(entry.subject_key);
    const issue = ownerIssue(entry);
    if (issue !== undefined) portByIssue.set(issue, new Set());
  }
  if (!directPorts.size && !portByIssue.size) return [...entries];
  const byPort = new Map<string, Map<string, HoldEvidence>>();
  const nowMs = now.getTime();
  const fresh = (time: number) =>
    Number.isFinite(time) && time <= nowMs && nowMs - time <= staleSourceHours * 3_600_000;
  const upstreamAt = Date.parse(upstreamRead?.completed_at ?? "");
  const upstreamCurrent =
    upstreamMembershipVerified &&
    fresh(upstreamAt) &&
    (upstreamRead?.coverage === "complete" || upstreamRead?.coverage === "partial");

  for (const subject of subjects) {
    if (subject.removed) continue;
    let hasHold = directPorts.has(subject.port_key);
    for (const work of subject.work ?? []) {
      if (work.canonical !== true || work.state !== "OPEN" || work.number === undefined) continue;
      const ports = portByIssue.get(work.number);
      if (!ports) continue;
      ports.add(subject.port_key);
      hasHold = true;
    }
    if (!hasHold) continue;
    const evidence = byPort.get(subject.port_key) ?? new Map<string, HoldEvidence>();
    if (upstreamCurrent && subject.latest_upstream_gap === null && isRecord(subject.upstream)) {
      const sources = subject.upstream.sources;
      if (Array.isArray(sources)) {
        for (const fact of sources as unknown[]) {
          if (
            !isRecord(fact) ||
            typeof fact.repository_id !== "number" ||
            !Number.isSafeInteger(fact.repository_id) ||
            fact.repository_id <= 0 ||
            (fact.provider !== "github" && fact.provider !== "gitlab") ||
            fact.exception_key != null ||
            typeof fact.last_material_facts_change_at !== "string" ||
            !evidenceDigest(fact.last_complete_facts_sha256)
          )
            continue;
          const at = Date.parse(fact.last_material_facts_change_at);
          if (!Number.isFinite(at) || at > upstreamAt) continue;
          const entry: HoldEvidence = {
            port_key: subject.port_key,
            source: "upstream-observations",
            provider: fact.provider,
            repository_id: fact.repository_id,
            changed_at: new Date(at).toISOString(),
            content_sha256: fact.last_complete_facts_sha256,
          };
          evidence.set(
            `${entry.provider}:${entry.repository_id}:${entry.changed_at}:${entry.content_sha256}`,
            entry,
          );
        }
      }
    }
    const verifiedAt = Date.parse(subject.verified_at ?? "");
    const platform = subject.platform;
    if (
      platform &&
      subject.in_latest_core_run === true &&
      !subject.latest_core_gap &&
      fresh(verifiedAt)
    ) {
      const observation = subject.observations?.find(
        (fact) => fact.source === coreSourceName(platform),
      );
      if (
        observation?.absent === false &&
        observation.changes_only === true &&
        evidenceDigest(observation.content_sha256) &&
        Date.parse(observation.observed_at) <= verifiedAt
      ) {
        evidence.set(`core:${platform}`, {
          port_key: subject.port_key,
          source: "core-capabilities",
          platform,
          changed_at: new Date(observation.observed_at).toISOString(),
          content_sha256: observation.content_sha256,
        });
      }
    }
    if (evidence.size) byPort.set(subject.port_key, evidence);
  }

  return entries.map((entry) => {
    if (entry.status !== "pending" || entry.kind !== "technical_hold") return entry;
    const issue = ownerIssue(entry);
    const ports =
      entry.condition.source === "core-target-routes"
        ? [entry.subject_key]
        : ((issue !== undefined ? portByIssue.get(issue) : undefined) ?? []);
    const since = Date.parse(entry.created_at);
    const material_evidence = [...ports]
      .flatMap((port) => [...(byPort.get(port)?.values() ?? [])])
      .filter(({ changed_at }) => Date.parse(changed_at) > since)
      .sort(
        (left, right) =>
          left.port_key.localeCompare(right.port_key) ||
          left.source.localeCompare(right.source) ||
          (left.platform ?? "").localeCompare(right.platform ?? "") ||
          (left.provider ?? "").localeCompare(right.provider ?? "") ||
          (left.repository_id ?? 0) - (right.repository_id ?? 0) ||
          left.changed_at.localeCompare(right.changed_at) ||
          left.content_sha256.localeCompare(right.content_sha256),
      );
    return material_evidence.length ? { ...entry, material_evidence } : entry;
  });
}

/** Adds, to each pending deferral, the linked assessments that changed after it. */
export function deferralChanges(
  entries: readonly ReconsiderationEntry[],
  subjects: readonly {
    subject_key: string;
    state?: string;
    changed_at?: string;
    work?: { number?: number }[];
  }[],
): ReconsiderationEntry[] {
  return entries.map((entry) => {
    const issue = /^issue:([1-9][0-9]*)$/u.exec(entry.subject_key)?.[1];
    if (entry.kind !== "intentional_deferral" || entry.status !== "pending" || !issue) return entry;
    const since = Date.parse(entry.created_at);
    return {
      ...entry,
      technical_changes: subjects
        .filter(
          (subject) =>
            (subject.work ?? []).some(({ number }) => String(number) === issue) &&
            typeof subject.changed_at === "string" &&
            Date.parse(subject.changed_at) > since,
        )
        .map(({ subject_key, state, changed_at }) => ({
          subject_key,
          state: state ?? "unknown",
          changed_at: changed_at!,
        })),
    };
  });
}

/**
 * What a subject's Core assessment depends on and what would reassess it.
 * Every full run re-reads Core for every port (an opt-in selective run reuses
 * unchanged results under the same Core semantics), but only a change in one of
 * these inputs records a new assessment; only a changed result records a
 * transition. A rebuild with the same output, a failed run, or a port Core
 * could not read in a partial run records neither.
 */
export const reassessmentTriggers = [
  "its catalog fact changes (authored record, operational definition or scoped qualification at the pinned revision)",
  "Core's output for the port changes (embedded catalog and listings, Core code, catalog-wide hold policy, or clock-dated recommendation observations)",
  "the assessment policy changes (Core API schema or projection version)",
] as const;

export interface SubjectReassessment {
  depends_on: string[];
  /** When the catalog fact last changed: its latest changes-only observation. */
  catalog_changed_at: string | null;
  /** When Core's output for this port and platform last changed. */
  core_output_changed_at: string | null;
  /**
   * The latest of the catalog change, the Core output change and the
   * assessment time. Assessments are deduplicated by input, so after inputs
   * return to an earlier value the assessment time alone would be too early.
   */
  inputs_unchanged_since: string | null;
  /** The latest Core run that re-read the subject and found the same inputs. */
  last_verified_at: string | null;
}

/** Derives a subject's reassessment basis from its stored provenance and observations. */
export function subjectReassessment(subject: {
  platform?: string | null;
  assessed_at?: string | null;
  verified_at?: string | null;
  observations?: { source: string; observed_at: string }[] | null;
}): SubjectReassessment {
  const observed = (source: string) =>
    (subject.observations ?? []).find((observation) => observation.source === source)
      ?.observed_at ?? null;
  const core = subject.platform ? coreSourceName(subject.platform) : null;
  return {
    depends_on: ["catalog-records", ...(core ? [core] : []), "assessment policy"],
    catalog_changed_at: observed("catalog-records"),
    core_output_changed_at: core ? observed(core) : null,
    inputs_unchanged_since:
      [observed("catalog-records"), core ? observed(core) : null, subject.assessed_at ?? null]
        .filter(
          (value): value is string => typeof value === "string" && !Number.isNaN(Date.parse(value)),
        )
        .sort((left, right) => Date.parse(left) - Date.parse(right))
        .at(-1) ?? null,
    last_verified_at: subject.verified_at ?? null,
  };
}

/** A source older than this, relative to the report, is flagged stale (the schedule is daily). */
export const staleSourceHours = 36;

/**
 * Sources whose only good read is a verified one: any other outcome (such as
 * nothing served yet) is recorded as a failed run with its reason. Their
 * freshness is their latest serving observation (verified, not served,
 * incomplete or expired); an outage or failed tool is not one. The source's own
 * section shows what was last verified.
 */
const verifiedOnlySources = new Set(["definition-delivery"]);

export interface SourceFreshness {
  source: string;
  attempted_at: string | null;
  /** The latest complete or partial read; failed reads never refresh it. */
  last_good_at: string | null;
  /** Hours from the last good read to this report's generation; null when never read. */
  age_hours: number | null;
  /** The latest typed serving observation, for verified-only sources. */
  observed_at: string | null;
  /** Hours from that observation to this report's generation. */
  observation_age_hours: number | null;
  /** Only a verified read counts as good; freshness is the latest serving observation. */
  verified_only: boolean;
  stale: boolean;
}

/** Ages each source's last good read against the report's own generation time. */
export function sourceFreshness(
  rows: readonly {
    source: string;
    attempted_at: string | null;
    last_good_at: string | null;
    observed_at?: string | null;
  }[],
  generatedAt: Date,
): SourceFreshness[] {
  const hours = (value: string | null) => {
    const time = value === null ? Number.NaN : Date.parse(value);
    return Number.isFinite(time)
      ? Math.max(0, Math.round(((generatedAt.getTime() - time) / 3_600_000) * 10) / 10)
      : null;
  };
  return rows.map(({ source, attempted_at, last_good_at, observed_at = null }) => {
    const age_hours = hours(last_good_at);
    const observation_age_hours = hours(observed_at);
    const verified_only = verifiedOnlySources.has(source);
    const freshest = verified_only ? observation_age_hours : age_hours;
    return {
      source,
      attempted_at,
      last_good_at,
      age_hours,
      observed_at,
      observation_age_hours,
      verified_only,
      stale: freshest === null || freshest > staleSourceHours,
    };
  });
}

export interface PublicationServing {
  /** `verified`, or why the latest read did not verify (not served, unreachable, ...). */
  status: string;
  observed_at: string | null;
  /** The latest run that verified the appointed location, if any ever did. */
  last_verified_at: string | null;
  last_verified_revision: string | null;
}

export interface PublicationEntry {
  definition: string;
  /** Main facts (`{ main }`) from the committed bundle, when observed. */
  facts: unknown;
  /** Last verified published facts; never cleared by a failed or unserved read. */
  published: unknown;
  comparison:
    | "published-matches-main"
    | "published-differs-from-main"
    | "never-verified-published"
    | "published-withdrawn"
    | "published-not-on-main"
    | "main-unobserved";
}

const revisionLabel = (value: unknown) =>
  typeof value === "number" || typeof value === "string" ? String(value) : "none";

type MainDefinition = { main?: { revision?: unknown; definition_target?: unknown } };
type PublishedDefinitionFact = { published?: { revision?: unknown; target?: unknown } };

/** Joins main and last verified publication per definition; titles never join. */
export function publicationEntries(
  main: readonly { definition: string; facts: unknown }[],
  published: readonly { definition: string; facts: unknown }[],
  mainObserved: boolean,
): PublicationEntry[] {
  const mainByKey = new Map(main.map(({ definition, facts }) => [definition, facts]));
  const publishedByKey = new Map(published.map(({ definition, facts }) => [definition, facts]));
  const withdrawn = (facts: unknown) =>
    (facts as { absent?: unknown } | undefined)?.absent === true;
  const entries: PublicationEntry[] = [];
  for (const definition of [...new Set([...mainByKey.keys(), ...publishedByKey.keys()])].sort()) {
    const onMain = mainByKey.get(definition) as MainDefinition | undefined;
    const servedFacts = publishedByKey.get(definition);
    // Gone from main and withdrawn from the location: nothing left to compare.
    if (!onMain && withdrawn(servedFacts)) continue;
    const served = withdrawn(servedFacts)
      ? undefined
      : (servedFacts as PublishedDefinitionFact | undefined);
    const comparison: PublicationEntry["comparison"] = !onMain
      ? mainObserved
        ? "published-not-on-main"
        : "main-unobserved"
      : withdrawn(servedFacts)
        ? "published-withdrawn"
        : !served
          ? "never-verified-published"
          : onMain.main?.revision === served.published?.revision &&
              onMain.main?.definition_target === served.published?.target
            ? "published-matches-main"
            : "published-differs-from-main";
    entries.push({ definition, facts: onMain ?? null, published: served ?? null, comparison });
  }
  return entries;
}

export interface HostedIntakeEntry {
  subject_key: string;
  facts: unknown;
  /** This request's gap code in the latest run that was not `failed`, if any. */
  latest_gap?: string | null;
  issues: { number: number; state: string | null; status: string | null }[];
}

interface ManagedRouteCoverageRun {
  source: string;
  source_revision: string | null;
  acquisition: number;
  completed_at: string;
  coverage: string;
  expected_count: number | null;
  observed_count: number;
  member_count: number | null;
  member_digest: string | null;
  gaps: { subject_key: string; code: string }[];
}

interface ManagedRouteCoverageInput {
  port_key: string;
  targets: TargetRoutesFact | null;
  upstream: unknown;
  definition_sha256: string | null;
  curated_platforms?: string[] | null;
}

type ManagedRouteCandidateEvidence = { candidate_key: string } & (
  | { channel: (typeof channels)[number]; state: "eligible" | "pending" }
  | { state: "ambiguous" }
);

type ManagedRouteEvidence = { port_key: string; platform: string } & (
  | { evidence: "fixed" }
  | { evidence: "exact-observation"; candidates: ManagedRouteCandidateEvidence[] }
  | { evidence: "gap"; reason: string }
);

/** Count distinct definition/platform pairs for which Core reported both operations. */
function catalogOperationOffers(ports: readonly ManagedRouteCoverageInput[]) {
  const platforms = new Map<
    string,
    {
      managed_install_only: number;
      external_registration_only: number;
      both_operations: number;
      neither_operation: number;
    }
  >();
  for (const { targets } of ports) {
    if (targets?.presence !== "operational") return null;
    const seen = new Set<string>();
    for (const target of targets.targets) {
      if (seen.has(target.platform)) return null;
      seen.add(target.platform);
      const installs = target.routes.filter(({ action }) => action === "install");
      const registrations = target.routes.filter(({ action }) => action === "register_external");
      if (installs.length !== 1 || registrations.length !== 1) return null;
      const managed = installs[0]!.offered;
      const external = registrations[0]!.offered;
      if (typeof managed !== "boolean" || typeof external !== "boolean") return null;
      if (!managed && !external && !targets.declared_platforms.includes(target.platform)) continue;
      const counts = platforms.get(target.platform) ?? {
        managed_install_only: 0,
        external_registration_only: 0,
        both_operations: 0,
        neither_operation: 0,
      };
      if (managed && external) counts.both_operations++;
      else if (managed) counts.managed_install_only++;
      else if (external) counts.external_registration_only++;
      else counts.neither_operation++;
      platforms.set(target.platform, counts);
    }
    if (targets.declared_platforms.some((platform) => !seen.has(platform))) return null;
  }
  return Array.from(platforms, ([platform, counts]) => ({
    platform,
    ...counts,
    distinct_offered_pairs:
      counts.managed_install_only + counts.external_registration_only + counts.both_operations,
  })).sort((left, right) => left.platform.localeCompare(right.platform));
}

/** Joins Core's offered install platforms to the latest authenticated checkpoint facts. */
export function managedRouteObservationCoverage(
  ports: readonly ManagedRouteCoverageInput[],
  runs: readonly ManagedRouteCoverageRun[],
  upstreamPresentMembers: Readonly<Record<string, string>>,
) {
  const catalog = runs.find(({ source }) => source === "catalog-records");
  const targets = runs.find(({ source }) => source === "core-target-routes");
  const upstream = runs.find(({ source }) => source === "upstream-observations");
  const targetScopeKnown =
    catalog?.coverage === "complete" &&
    catalog.member_digest !== null &&
    targets?.coverage === "complete" &&
    targets.member_digest !== null &&
    targets.acquisition === catalog.acquisition &&
    targets.observed_count === catalog.observed_count &&
    catalog.source_revision !== null &&
    targets.source_revision?.includes(`;source=${catalog.source_revision};`) === true &&
    targets.source_revision.endsWith(";binding=verified;catalog=verified");

  const gaps = new Map(upstream?.gaps.map(({ subject_key, code }) => [subject_key, code]));
  // Partial collections retain older rows. Remove precisely the reported gaps
  // and verify the original collection digest before counting any inherited row.
  const members = new Map(
    Object.entries(upstreamPresentMembers).filter(([port]) => !gaps.has(port)),
  );
  const membershipVerified =
    upstream !== undefined &&
    ["complete", "partial"].includes(upstream.coverage) &&
    upstream.member_count === members.size &&
    upstream.member_digest === membershipDigest(members);
  const observerFailure = !upstream
    ? "no-observer-collection"
    : upstream.coverage === "failed"
      ? "observer-collection-failed"
      : membershipVerified
        ? null
        : "observer-membership-unverified";

  let missingTargets = 0;
  let retainedCandidates = 0;
  const platforms = new Map<
    string,
    { offered: number; fixed: number; candidate_observed: number }
  >();
  const reasons = new Map<string, number>();
  const routes: ManagedRouteEvidence[] = [];
  for (const port of ports) {
    if (!targetScopeKnown || port.targets?.presence !== "operational") {
      missingTargets++;
      continue;
    }
    const offered = new Map(
      port.targets.targets
        .filter(({ routes }) =>
          routes.some(({ action, offered }) => action === "install" && offered),
        )
        .map(({ platform, qualification }) => [
          platform,
          qualification.offered_artifact.state === "fixed" ||
            port.curated_platforms?.includes(platform) === true,
        ]),
    );
    const observed = new Map<string, Map<string, ManagedRouteCandidateEvidence>>();
    const retained = new Set<string>();
    if (membershipVerified && members.has(port.port_key) && isRecord(port.upstream)) {
      const sources = port.upstream.sources;
      if (Array.isArray(sources))
        for (const source of sources)
          if (isRecord(source) && Array.isArray(source.managed_release_candidates))
            for (const candidate of source.managed_release_candidates)
              if (
                isRecord(candidate) &&
                typeof candidate.platform === "string" &&
                typeof candidate.candidate_key === "string" &&
                /^[a-f0-9]{64}$/u.test(candidate.candidate_key) &&
                (candidate.state === "eligible" || candidate.state === "pending")
              ) {
                retained.add(candidate.platform);
                if (
                  port.definition_sha256 &&
                  source.catalog_definition_sha256 === port.definition_sha256
                ) {
                  const candidates =
                    observed.get(candidate.platform) ??
                    new Map<string, ManagedRouteCandidateEvidence>();
                  observed.set(candidate.platform, candidates);
                  const { candidate_key, state } = candidate;
                  const channel = channels.find((value) => value === candidate.channel);
                  if (channel) {
                    const previous = candidates.get(candidate_key);
                    const conflict =
                      previous &&
                      (previous.state === "ambiguous" ||
                        previous.channel !== channel ||
                        previous.state !== state);
                    candidates.set(
                      candidate_key,
                      conflict
                        ? { candidate_key, state: "ambiguous" }
                        : { candidate_key, channel, state },
                    );
                  }
                }
              }
    }
    for (const [platform, fixed] of offered) {
      const route = { port_key: port.port_key, platform };
      const counts = platforms.get(platform) ?? { offered: 0, fixed: 0, candidate_observed: 0 };
      counts.offered++;
      if (fixed) {
        counts.fixed++;
        routes.push({ ...route, evidence: "fixed" });
      } else {
        if (retained.has(platform)) retainedCandidates++;
        const candidates = observed.get(platform);
        if (candidates) {
          counts.candidate_observed++;
          routes.push({
            ...route,
            evidence: "exact-observation",
            candidates: [...candidates.values()].sort((a, b) =>
              a.candidate_key.localeCompare(b.candidate_key),
            ),
          });
        } else {
          const reason =
            observerFailure ??
            gaps.get(port.port_key) ??
            (retained.has(platform)
              ? port.definition_sha256
                ? "definition-scope-unverified"
                : "current-definition-unbound"
              : members.has(port.port_key)
                ? "no-managed-candidate"
                : "outside-observer-scope");
          reasons.set(reason, (reasons.get(reason) ?? 0) + 1);
          routes.push({ ...route, evidence: "gap", reason });
        }
      }
      platforms.set(platform, counts);
    }
  }

  const completeOffering = targetScopeKnown && missingTargets === 0;
  const byPlatform = [...platforms.entries()]
    .sort(([left], [right]) => left.localeCompare(right))
    .map(([platform, { offered, fixed, candidate_observed }]) => ({
      platform,
      offered,
      fixed,
      candidate_observed: membershipVerified ? candidate_observed : null,
    }));
  return {
    catalog_collection_complete: catalog?.coverage === "complete" && catalog.member_digest !== null,
    target_scope_known: completeOffering,
    operational_definitions: ports.length,
    operational_definitions_without_target_projection: missingTargets,
    catalog_operation_offers_by_platform: completeOffering ? catalogOperationOffers(ports) : null,
    offered_managed_platforms: completeOffering
      ? byPlatform.reduce((total, { offered }) => total + offered, 0)
      : null,
    offered_following_platforms: completeOffering
      ? byPlatform.reduce((total, { offered, fixed }) => total + offered - fixed, 0)
      : null,
    fixed_managed_platforms: completeOffering
      ? byPlatform.reduce((total, { fixed }) => total + fixed, 0)
      : null,
    platforms_with_candidate_observed:
      membershipVerified && completeOffering
        ? byPlatform.reduce((total, { candidate_observed }) => total + (candidate_observed ?? 0), 0)
        : null,
    platforms_with_retained_candidate:
      membershipVerified && completeOffering ? retainedCandidates : null,
    by_platform: byPlatform,
    gaps: [...reasons.entries()]
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([reason, offered_platforms]) => ({ reason, offered_platforms })),
    routes: completeOffering
      ? routes.sort(
          (a, b) => a.port_key.localeCompare(b.port_key) || a.platform.localeCompare(b.platform),
        )
      : null,
    observer_revision: upstream?.source_revision ?? null,
    observer_checkpoint_imported_at: upstream?.completed_at ?? null,
    observer_membership_verified: membershipVerified,
  };
}

export function buildReport(
  environment: NodeJS.ProcessEnv,
  now = new Date(),
  interventionEvidence?: ManagedInterventionEvidence,
): InventoryReport {
  const { from, through } = managedReleaseEligibilityWindow([], now);
  const data = JSON.parse(
    runSql(environment, reportQuery(from, through, interventionEvidence !== undefined)).trim(),
  ) as {
    generation: number;
    universe_inputs: {
      records: Parameters<typeof buildUniverse>[0]["records"];
      issues: Record<string, unknown>;
      intake: Record<string, unknown>;
    };
    runs: ManagedRouteCoverageRun[];
    progress?: StoredProgress[];
    managed_release_observations: unknown[];
    managed_route_inputs: ManagedRouteCoverageInput[];
    upstream_present_members: Record<string, string>;
    freshness: {
      source: string;
      attempted_at: string | null;
      last_good_at: string | null;
      observed_at: string | null;
    }[];
    subjects: {
      subject_key: string;
      port_key: string;
      platform?: string | null;
      verified_at?: string | null;
      observations: NonNullable<HoldEvidenceSubject["observations"]> | null;
      state?: string;
      changed_at?: string;
      in_latest_core_run?: boolean;
      latest_core_gap?: { code: string; message: string } | null;
    }[];
    subject_port_facts: {
      port_key: string;
      removed?: boolean | null;
      identity?: { target_key?: string | null };
      work: NonNullable<HoldEvidenceSubject["work"]>;
      upstream: unknown;
      latest_upstream_gap?: unknown;
      upstream_absent: boolean | null;
      target_routes: TargetRoutesFact | null;
      target_routes_absent: boolean | null;
    }[];
    unassessed_gaps: { subject_key: string; code: string; message: string }[];
    publication: { definition: string; facts: unknown }[];
    delivery: { definition: string; facts: unknown }[];
    delivery_verified: { run_id: string; source_revision: string; completed_at: string } | null;
    hosted_intake: HostedIntakeEntry[];
    handoffs: unknown;
    reconsiderations: ReconsiderationEntry[];
  };
  // Membership-verified catalog runs cover every authored record at their revision.
  const catalogScope = (data.runs as { source: string; member_digest: string | null }[]).some(
    ({ source, member_digest }) => source === "catalog-records" && member_digest !== null,
  )
    ? "complete-authored-catalog"
    : "declared-sample";
  // Both sets come from the same report statement and use the same assessed port keys.
  const portFacts = new Map(
    data.subject_port_facts.map(({ port_key, ...facts }) => [port_key, facts]),
  );
  const subjects = data.subjects.map((subject) => {
    const facts = portFacts.get(subject.port_key);
    if (!facts) throw new Error(`Maintenance report is missing facts for ${subject.port_key}`);
    const { upstream_absent, target_routes_absent, ...port } = facts;
    return {
      ...subject,
      ...port,
      upstream: upstream_absent ? null : port.upstream,
      target_routes: target_routes_absent ? null : port.target_routes,
    };
  });
  const managedRouteInputs = data.managed_route_inputs.map((input) => {
    const facts = portFacts.get(input.port_key);
    return facts ? { ...input, upstream: facts.upstream, targets: facts.target_routes } : input;
  });
  // Alternatives: other implementations sharing the authored lineage target key.
  const byTarget = new Map<string, string[]>();
  for (const subject of subjects) {
    const target = subject.identity?.target_key;
    if (target && !(byTarget.get(target) ?? []).includes(subject.port_key))
      byTarget.set(target, [...(byTarget.get(target) ?? []), subject.port_key]);
  }
  // Once read, the source is observed: a later failed read shows as that run's gap,
  // while the last verified facts stay current.
  const issuesObserved = (data.runs as { source: string; coverage: string }[]).some(
    ({ source }) => source === "issues-project",
  );
  const latestRun = (source: string) =>
    (
      data.runs as {
        source: string;
        coverage: string;
        completed_at: string | null;
        gaps?: { code: string }[];
      }[]
    ).find((run) => run.source === source);
  // A failed bundle read keeps the last main facts current; the reason names that read.
  const latestPublicationRun = latestRun("definition-publication");
  const latestDeliveryRun = latestRun("definition-delivery");
  // A complete run that found no committed definitions is an observation, not an unknown.
  const mainObserved = !!(data.publication.length || latestPublicationRun?.coverage === "complete");
  const serving: PublicationServing | null = latestDeliveryRun
    ? {
        status:
          latestDeliveryRun.coverage === "complete"
            ? "verified"
            : (latestDeliveryRun.gaps?.map(({ code }) => code).join(", ") ?? "unknown"),
        observed_at: latestDeliveryRun.completed_at,
        last_verified_at: data.delivery_verified?.completed_at ?? null,
        last_verified_revision: data.delivery_verified?.source_revision ?? null,
      }
    : null;
  const publication = publicationEntries(data.publication, data.delivery, mainObserved);
  const mainNote =
    latestPublicationRun && latestPublicationRun.coverage !== "complete"
      ? ` (latest main read failed: ${latestPublicationRun.gaps?.map(({ code }) => code).join(", ") ?? "unknown"})`
      : "";
  const servingNote = serving
    ? `; appointed location at the latest read: ${serving.status}${
        serving.last_verified_at
          ? `, last verified ${serving.last_verified_at}`
          : ", never verified"
      }`
    : "; appointed location not read";
  const healthObserved = (data.runs as { source: string }[]).some(
    ({ source }) => source === "release-health",
  );
  const contentObserved = (data.runs as { source: string }[]).some(
    ({ source }) => source === "release-content",
  );
  const upstreamObserved = (data.runs as { source: string }[]).some(
    ({ source }) => source === "upstream-observations",
  );
  const hostedObserved = (data.runs as { source: string }[]).some(
    ({ source }) => source === "hosted-intake",
  );
  const managedRouteCoverage = managedRouteObservationCoverage(
    managedRouteInputs,
    data.runs,
    data.upstream_present_members,
  );
  return {
    format: "portcove-maintenance-inventory",
    format_version: inventoryFormatVersion,
    generated_at: now.toISOString(),
    generation: data.generation,
    scope: catalogScope,
    universe: buildUniverse({
      records: data.universe_inputs.records,
      issues: new Map(Object.entries(data.universe_inputs.issues)),
      intake: new Map(Object.entries(data.universe_inputs.intake)),
      definitions: publication.map(({ definition }) => definition),
      catalogComplete: catalogScope === "complete-authored-catalog",
    }),
    publication:
      mainObserved || serving
        ? {
            status: "observed",
            reason:
              (publication.length
                ? publication
                    .map(({ definition, facts, published, comparison }) => {
                      const main = (facts as MainDefinition | null)?.main;
                      const served = (published as PublishedDefinitionFact | null)?.published;
                      return `${definition}: ${comparison} (main revision ${revisionLabel(main?.revision)}, last verified published revision ${revisionLabel(served?.revision)})`;
                    })
                    .join("; ")
                : mainObserved
                  ? "observed: no committed definitions"
                  : "main not observed") +
              mainNote +
              servingNote,
            serving,
            definitions: publication,
          }
        : {
            status: "unknown",
            reason: unsupportedSources.find(([source]) => source === "definition-publication")![1],
          },
    unsupported_sources: unsupportedSources
      .filter(([source]) => !(issuesObserved && (source === "issues" || source === "project")))
      .filter(([source]) => !(healthObserved && source === "release-health"))
      .filter(([source]) => !(contentObserved && source === "release-content"))
      .filter(([source]) => !(upstreamObserved && source === "upstream-observations"))
      .filter(([source]) => !(hostedObserved && source === "hosted-intake"))
      .filter(([source]) => !(mainObserved && source === "definition-publication"))
      .filter(([source]) => !(serving && source === "definition-delivery"))
      .map(([source, reason]) => ({ source, reason })),
    runs: data.runs,
    progress: visibleProgress(data.progress ?? [], now),
    managed_release_eligibility: managedReleaseEligibilityWindow(
      data.managed_release_observations,
      now,
    ),
    ...(interventionEvidence
      ? {
          managed_intervention_evidence: scopedManagedInterventions(
            interventionEvidence,
            data.managed_release_observations,
            from,
            through,
          ),
        }
      : {}),
    managed_route_observation_coverage: managedRouteCoverage,
    freshness: sourceFreshness(data.freshness, now),
    subjects: subjects.map((subject) => {
      const target = subject.identity?.target_key;
      return {
        ...subject,
        reassessment: subjectReassessment(subject),
        alternatives: target
          ? (byTarget.get(target) ?? []).filter((key) => key !== subject.port_key)
          : [],
        latest_core_gap: subject.latest_core_gap ?? null,
        // Gap and membership both come from this subject's own platform's latest Core run.
        latest_core_run: subject.removed
          ? "removed"
          : subject.latest_core_gap
            ? "gap"
            : subject.in_latest_core_run === true
              ? "assessed"
              : "not-included",
      };
    }),
    unassessed_gaps: data.unassessed_gaps,
    ...(hostedObserved ? { hosted_intake: data.hosted_intake } : {}),
    handoffs: openHandoffs(data.handoffs),
    reconsiderations: (() => {
      const issues = new Map(Object.entries(data.universe_inputs.issues));
      const issueRun = latestRun("issues-project");
      const complete = issueRun?.coverage === "complete";
      const issueReadAge = now.getTime() - Date.parse(issueRun?.completed_at ?? "");
      const reviewed = holdEvidence(deferralChanges(data.reconsiderations, subjects), subjects, {
        completeIssueRead:
          complete && issueReadAge >= 0 && issueReadAge <= staleSourceHours * 3_600_000,
        upstreamMembershipVerified: managedRouteCoverage.observer_membership_verified,
        upstreamRead: latestRun("upstream-observations"),
        now,
      });
      return reviewed.map((entry) => {
        if (entry.status !== "pending") return entry;
        const wake = dependencyWake(
          entry.condition,
          issues.get(entry.subject_key),
          issues,
          complete,
        );
        return wake === null ? entry : { ...entry, dependency_wake: wake };
      });
    })(),
  };
}

const escapeHtml = (value: unknown) =>
  String(value).replace(/[&<>"']/gu, (character) => `&#${character.charCodeAt(0)};`);

/** "Next action" texts for the open handoffs of these source subjects. */
function nextActions(report: InventoryReport, ...sources: unknown[]) {
  return (report.handoffs ?? [])
    .filter(({ source_subject }) => sources.includes(source_subject))
    .map((handoff) => `${handoff.kind}: ${nextAction(handoff)}`);
}

/**
 * The source-level gap codes of a source's latest run when that run failed.
 * Per-subject gaps then come from the latest run that did not fail.
 */
function failedAttempt(report: InventoryReport, name: string) {
  const run = (
    report.runs as { source: string; coverage: string; gaps?: { code: string }[] }[]
  ).find(({ source }) => source === name);
  return run?.coverage === "failed"
    ? (run.gaps ?? []).map(({ code }) => code).join(", ") || "unknown"
    : null;
}

/** Hosted-intake requests with their linked work and the executor's own attention conditions. */
function sourceAge(report: InventoryReport, source: string) {
  const entry = report.freshness?.find((value) => value.source === source);
  if (!entry) return "";
  if (entry.verified_only) {
    const observed =
      entry.observation_age_hours === null
        ? "no serving observation yet"
        : `latest serving observation ${entry.observation_age_hours} h ago`;
    const verified =
      entry.age_hours === null ? "no verified read yet" : `last verified ${entry.age_hours} h ago`;
    return `<span${entry.stale ? ' class="unknown"' : ""}>${escapeHtml(`${verified}; ${observed}`)}${entry.stale ? " (stale)" : ""}</span>`;
  }
  if (entry.age_hours === null) return '<span class="unknown">never read successfully</span>';
  const age = `${entry.age_hours} h`;
  return entry.stale ? `<span class="unknown">${escapeHtml(age)} (stale)</span>` : escapeHtml(age);
}

/** Report and data age: when this report was made, and the oldest last good source read. */
function freshnessSummary(report: InventoryReport) {
  const entries = report.freshness ?? [];
  if (!entries.length) return "";
  const stale = entries.filter(({ stale: value }) => value).map(({ source }) => source);
  const ages = entries.flatMap(({ age_hours, verified_only }) =>
    verified_only || age_hours === null ? [] : [age_hours],
  );
  const oldest = ages.length ? Math.max(...ages) : null;
  return `<p>Data age: the oldest last good source read (excluding verified-only sources such as definition-delivery, aged by their serving observation) is ${
    oldest === null ? "unknown" : escapeHtml(`${oldest} h`)
  } before this report. ${
    stale.length
      ? `<span class="unknown">Stale (over ${staleSourceHours} h, or never read): ${escapeHtml(stale.join(", "))}.</span> Their last known facts stay current.`
      : `Every source was read within ${staleSourceHours} h.`
  }</p>`;
}

function publicationSection(report: InventoryReport) {
  const serving = report.publication.serving;
  const definitions = report.publication.definitions ?? [];
  if (!serving && !definitions.length) return "";
  const target = (value: unknown, field: "main" | "published") => {
    const facts = (value as Record<string, Record<string, unknown>> | null)?.[field];
    if (!facts) return "none";
    return `revision ${escapeHtml(revisionLabel(facts.revision))} <code>${escapeHtml(field === "main" ? facts.definition_target : facts.target)}</code>`;
  };
  return `<h2>Definition publication</h2>
<p>Main is what the repository commits; published is the last content Core verified at the appointed location as a client would. ${
    serving
      ? `Latest read: <span class="${serving.status === "verified" ? "" : "unknown"}">${escapeHtml(serving.status)}</span> at ${escapeHtml(serving.observed_at ?? "unknown")}; last verified: ${escapeHtml(serving.last_verified_at ?? "never")}. A read that did not verify changes nothing published.`
      : "The appointed location has not been read."
  }</p>
<table><thead><tr><th>Definition</th><th>Comparison</th><th>Main</th><th>Last verified published</th></tr></thead><tbody>
${definitions
  .map(
    (entry) =>
      `<tr><td>${escapeHtml(entry.definition)}</td><td>${escapeHtml(entry.comparison)}</td><td>${target(entry.facts, "main")}</td><td>${target(entry.published, "published")}</td></tr>`,
  )
  .join("\n")}
</tbody></table>`;
}

function reconsiderationSection(report: InventoryReport) {
  const entries = report.reconsiderations ?? [];
  if (!entries.length) return "";
  const condition = (entry: ReconsiderationEntry) => {
    const value = entry.condition;
    const resume =
      typeof value.resume_condition === "string"
        ? `Resume condition: ${value.resume_condition}`
        : value.source === "issues-project"
          ? "No explicit resume condition recorded on the issue."
          : "";
    const hold = typeof value.acquisition_hold === "string" ? value.acquisition_hold : "";
    const dependencyUrls = Array.isArray(value.dependency_refs)
      ? value.dependency_refs.flatMap((ref: unknown) =>
          isRecord(ref) && typeof ref.url === "string" ? [ref.url] : [],
        )
      : [];
    const dependencyLabels =
      dependencyUrls.length || !Array.isArray(value.dependency_issues)
        ? dependencyUrls
        : value.dependency_issues.map((id) => `#${id}`);
    const dependency = dependencyLabels.length
      ? `Recorded dependency issues: ${dependencyLabels.join(", ")}. ${entry.dependency_wake === "review-ready" ? "All observed closed; owner review is due." : entry.dependency_wake === "waiting" ? "Waiting for dependencies." : "Current readiness is unknown."}`
      : "";
    return [
      hold,
      typeof value.blocker === "string" ? `Blocker: ${value.blocker}` : "",
      resume,
      dependency,
    ]
      .filter(Boolean)
      .map(escapeHtml)
      .join("<br>");
  };
  return `<h2>Holds and deferrals</h2>
<p>Recorded by their owners: Project Status Deferred or Blocked on an open issue, and reviewed catalog acquisition holds. Only the named authority reconsiders a deferral; a technical change is shown for that authority and never lifts it. Closed dependencies and verified changes to upstream facts or Core capability output give the recorded owner evidence to review. The report leaves the hold and Project Status in place.</p>
<table><thead><tr><th>Subject</th><th>Kind</th><th>Status</th><th>Condition</th><th>Revisit authority</th><th>Since</th><th>Evidence since</th></tr></thead><tbody>
${entries
  .map(
    (entry) =>
      `<tr><td>${escapeHtml(entry.subject_key)}</td><td>${escapeHtml(entry.kind)}</td><td>${escapeHtml(entry.status)}${
        entry.resolved_at
          ? ` ${escapeHtml(entry.resolved_at)} (${escapeHtml(entry.resolution?.outcome ?? "")})`
          : ""
      }</td><td>${condition(entry)}</td><td>${escapeHtml(entry.revisit_authority)}</td><td>${escapeHtml(entry.created_at)}</td><td>${
        [
          ...(entry.technical_changes ?? []).map(
            (change) =>
              `${escapeHtml(change.subject_key)}: ${escapeHtml(change.state)} at ${escapeHtml(change.changed_at)}`,
          ),
          ...(entry.material_evidence ?? []).map((evidence) =>
            escapeHtml(
              `${evidence.port_key}: ${evidence.source === "upstream-observations" ? `Upstream facts changed (${evidence.provider} repository ${evidence.repository_id})` : `Core capability output changed (${evidence.platform})`} at ${evidence.changed_at}`,
            ),
          ),
        ].join("<br>") ||
        (entry.kind === "intentional_deferral" && entry.status === "pending" ? "none observed" : "")
      }</td></tr>`,
  )
  .join("\n")}
</tbody></table>`;
}

function managedRouteCoverageSection(report: InventoryReport) {
  const coverage = report.managed_route_observation_coverage;
  if (!coverage) return "";
  const gaps = coverage.routes?.filter((route) => route.evidence === "gap") ?? [];
  return `<h2>Managed installation observation coverage</h2>
<p>The latest checkpoint recorded candidates that match the current definition for ${escapeHtml(coverage.platforms_with_candidate_observed ?? "unknown")} of ${escapeHtml(coverage.offered_following_platforms ?? "unknown")} offered release-following port and platform pairs. Fixed package offers account for ${escapeHtml(coverage.fixed_managed_platforms ?? "unknown")} pairs. The maintenance collector imported the checkpoint at ${escapeHtml(coverage.observer_checkpoint_imported_at ?? "an unknown time")}. Released-client availability requires separate receipts.</p>
<p><a href="inventory.json">JSON report with route and channel evidence</a></p>
${
  gaps.length
    ? `<details>
<summary>Show ${gaps.length} route observation gaps</summary>
<div class="scrollable-table" tabindex="0" role="region" aria-labelledby="managed-route-gaps-caption"><table>
<caption id="managed-route-gaps-caption">Offered routes without exact candidate evidence</caption>
<thead><tr><th scope="col">Port</th><th scope="col">Platform</th><th scope="col">Evidence gap</th></tr></thead><tbody>
${gaps
  .map(
    ({ port_key, platform, reason }) =>
      `<tr><th scope="row"><code>${escapeHtml(port_key)}</code></th><td>${escapeHtml(platform)}</td><td>${escapeHtml(reason)}</td></tr>`,
  )
  .join("\n")}
</tbody></table></div>
</details>`
    : ""
}`;
}

function hostedIntakeSection(report: InventoryReport) {
  if (!report.hosted_intake) return "";
  const attempt = failedAttempt(report, "hosted-intake");
  return `<h2>Hosted intake</h2>
<table><thead><tr><th>Request</th><th>State</th><th>Linked work</th><th>Needs attention</th><th>Next action</th></tr></thead><tbody>
${report.hosted_intake
  .map(({ subject_key, facts, issues, latest_gap: gap }) => {
    const work = issues
      .map(
        ({ number, state, status }) =>
          `#${number} ${state ?? "unknown"}${status ? ` · ${status}` : ""}`,
      )
      .join("; ");
    return `<tr><td>${escapeHtml(subject_key)}</td><td>${escapeHtml(
      [
        hostedIntakeSummary(facts),
        attempt ? `latest attempt failed: ${attempt}` : "",
        gap ? `${attempt ? "previous read" : "latest read"}: ${gap}` : "",
      ]
        .filter(Boolean)
        .join("; "),
    )}</td><td>${escapeHtml(work || "no linked issue observed")}</td><td>${escapeHtml(
      hostedIntakeAttention(facts).join("; "),
    )}</td><td>${escapeHtml(nextActions(report, subject_key).join("; "))}</td></tr>`;
  })
  .join("\n")}
</tbody></table>`;
}

/**
 * Flagged release packages per listing: from its stored release-content facts,
 * and from the latest scan that did not fail while that scan has not yet
 * covered every target of the port. Each package names its evidence.
 */
function releaseContentSection(report: InventoryReport) {
  const observed = (report.runs as { source: string }[]).some(
    ({ source }) => source === "release-content",
  );
  if (!observed) return "";
  const attempt = failedAttempt(report, "release-content");
  const seen = new Set<string>();
  const rows: string[] = [];
  const unscannable: string[] = [];
  for (const subject of report.subjects as Record<string, unknown>[]) {
    const port = String(subject.port_key);
    if (seen.has(port)) continue;
    seen.add(port);
    const listing = `${escapeHtml(port)}${
      (subject.identity as { name?: string } | undefined)?.name
        ? `<br>${escapeHtml((subject.identity as { name: string }).name)}`
        : ""
    }`;
    for (const target of releaseContentUnscannable(
      subject.release_content,
      subject.latest_content_gap,
    ))
      unscannable.push(
        `<tr><td>${listing}</td><td>${escapeHtml(target.platform)}</td><td><code>${escapeHtml(target.code)}</code></td><td>${
          target.attention
            ? '<span class="unknown">needs attention: a package exists that the scan could not inspect</span>'
            : "coverage note: no package to scan"
        }</td><td>${
          target.attention
            ? escapeHtml(nextActions(report, port, subject.subject_key).join("; "))
            : ""
        }</td></tr>`,
      );
    const stored = new Set(
      releaseContentFindings(subject.release_content).map(
        ({ platform, asset, sha256: digest }) => `${platform}\t${asset}\t${digest}`,
      ),
    );
    const name = (subject.identity as { name?: string } | undefined)?.name;
    for (const entry of releaseContentFindings(subject.release_content, subject.latest_content_gap))
      rows.push(
        `<tr><td>${escapeHtml(port)}${name ? `<br>${escapeHtml(name)}` : ""}</td><td>${escapeHtml(entry.platform)}: ${escapeHtml(entry.repository)} ${escapeHtml(entry.tag)}<br><code>${escapeHtml(entry.asset)}</code><br>sha256 <code>${escapeHtml(entry.sha256)}</code> · rules ${escapeHtml(entry.rules)}</td><td>${entry.signals
          .map(
            (signal) =>
              `<code>${escapeHtml(signal.path)}</code>: ${escapeHtml(signal.reason)} (${escapeHtml(signal.kind)})`,
          )
          .join("<br>")}${
          (entry.signal_count ?? entry.signals.length) > entry.signals.length
            ? `<br>and ${escapeHtml((entry.signal_count ?? 0) - entry.signals.length)} more`
            : ""
        }</td><td>${[
          entry.accounted
            ? `accounted (${escapeHtml(entry.accounted.reason)}, <a href="${escapeHtml(entry.accounted.evidence)}">${escapeHtml(entry.accounted.evidence)}</a>)`
            : "",
          stored.has(`${entry.platform}\t${entry.asset}\t${entry.sha256}`)
            ? "stored fact"
            : '<span class="unknown">latest scan; not every target of the listing scanned yet</span>',
        ]
          .filter(Boolean)
          .join("<br>")}</td><td>${
          entry.accounted
            ? ""
            : escapeHtml(nextActions(report, port, subject.subject_key).join("; "))
        }</td></tr>`,
      );
  }
  return `<h2>Release content findings</h2>
<p>Game-data signals the scheduled release-content scan found in upstream release packages. A finding is review evidence: a person confirms it, and only a reviewed catalog change sets the listing's download hold. An accounted finding is a confirmed false positive dismissed by a reviewed entry in <code>.github/release-content-accounting.json</code>; it needs no attention.${
    attempt
      ? ` <span class="unknown">Latest read failed: ${escapeHtml(attempt)}; earlier facts stay current.</span>`
      : ""
  }</p>
${
  rows.length
    ? `<table><thead><tr><th>Listing</th><th>Package</th><th>Evidence</th><th>Basis</th><th>Next action</th></tr></thead><tbody>
${rows.join("\n")}
</tbody></table>`
    : "<p>No flagged release packages.</p>"
}
<h3>Not scannable</h3>
<p>Targets no run scans under the current release and limits. A digest mismatch, an encrypted or unlistable archive, an asset over the size limit or an unavailable release leaves a package nobody has inspected, so it needs the same review; no release or no single hinted asset is a coverage note.</p>
${
  unscannable.length
    ? `<table><thead><tr><th>Listing</th><th>Platform</th><th>Code</th><th>Meaning</th><th>Next action</th></tr></thead><tbody>
${unscannable.join("\n")}
</tbody></table>`
    : "<p>No not-scannable targets.</p>"
}`;
}

/**
 * Core's per-target offering in words: the managed or external route per
 * platform, the reviewed hold or restriction, and Core's own unknowns.
 */
export function targetSummary(fact: TargetRoutesFact | null | undefined) {
  if (!fact) return null;
  if (fact.presence !== "operational")
    return `${fact.presence.replaceAll("_", " ")}; no route offered`;
  const offered = fact.targets.flatMap(({ platform, routes }) =>
    routes
      .filter(({ offered: yes }) => yes)
      .map(
        ({ action }) =>
          `${action === "install" ? "managed install" : "external registration"} on ${platform}`,
      ),
  );
  return [
    offered.length ? offered.join(", ") : "no route offered on any inspected platform",
    fact.acquisition_hold ? `held: ${fact.acquisition_hold}` : "",
    fact.download_restriction ? `download restricted: ${fact.download_restriction}` : "",
    "trust eligibility and readiness not assessed",
  ]
    .filter(Boolean)
    .join("; ");
}

/**
 * Core's qualification state per target in words. Core decides every state
 * and applicability; this only words them and keeps unknown codes verbatim.
 */
export function qualificationSummary(fact: TargetRoutesFact | null | undefined) {
  if (!fact || fact.presence !== "operational") return null;
  const parts: string[] = [];
  let routeUnrecorded = false;
  for (const { platform, qualification } of fact.targets) {
    if (!qualification) continue;
    const refs = qualification.qualified_refs.join(", ");
    const statement =
      qualification.state === "offered_artifact_qualified"
        ? `qualified for the offered artifact ${refs} on ${platform}`
        : qualification.state === "reviewed_binding_qualified"
          ? `qualified for reviewed release ${refs} on ${platform} only if the provider resolves it`
          : qualification.state === "structural_only"
            ? `structural checks only on ${platform}`
            : qualification.state === "applicable_not_passed"
              ? `evidence recorded for what is offered on ${platform}, none passed`
              : qualification.state === "historical_only"
                ? `historical qualification only on ${platform}`
                : qualification.state === "unqualified"
                  ? ""
                  : `${qualification.state} on ${platform}`;
    if (
      statement &&
      qualification.state !== "historical_only" &&
      qualification.evidence_route === "unrecorded"
    )
      routeUnrecorded = true;
    if (statement) parts.push(statement.replace(/ {2,}/gu, " "));
    if (qualification.known_failure) parts.push(`known failure recorded on ${platform}`);
    if (qualification.legacy_coverage.length)
      parts.push(
        `legacy port-wide coverage (${qualification.legacy_coverage.join(", ")}) on ${platform}, not artifact-bound`,
      );
  }
  if (routeUnrecorded) parts.push("evidence does not record which route it exercised");
  return parts.length ? parts.join("; ") : "no recorded qualification";
}

/**
 * The report page's subject filter, as plain JavaScript source: the page embeds
 * exactly this text, and tests evaluate the same text. It decides only what is
 * shown; every value comes from the report.
 */
export const subjectFilterSource = `function subjectRowText(subject) {
  return [subject.subject_key, subject.name, subject.game, subject.target_key,
    ...(subject.alternatives || []), subject.state, String(subject.sequence ?? ""),
    subject.verified_at, subject.changed_at, subject.latest_core_run,
    ...(subject.work || []), subject.inputs, subject.upstream, subject.offered, subject.qualified,
    subject.latest_health_gap, ...(subject.attention || []), ...(subject.next_actions || []),
    subject.latest_core_gap ? subject.latest_core_gap.code : ""]
    .filter((value) => typeof value === "string" && value).join(" ").toLowerCase();
}
function subjectNeedsAttention(subject) {
  return Boolean((subject.attention || []).length || subject.port_health_gap ||
    (subject.next_actions || []).length || subject.latest_core_gap);
}
function subjectMatches(subject, filters, generatedAt) {
  const text = subjectRowText(subject);
  for (const token of (filters.text || "").toLowerCase().split(/\\s+/u).filter(Boolean))
    if (!text.includes(token)) return false;
  if (filters.platform && !String(subject.subject_key).endsWith("@" + filters.platform)) return false;
  if (filters.state && subject.state !== filters.state) return false;
  if (filters.attention && !subjectNeedsAttention(subject)) return false;
  if (filters.changedWithinDays) {
    const changed = Date.parse(subject.changed_at);
    const since = Date.parse(generatedAt) - filters.changedWithinDays * 86400000;
    if (!(changed >= since)) return false;
  }
  return true;
}`;

/** A self-contained, searchable page; data is embedded as escaped JSON, never as markup. */
export function renderHtml(report: InventoryReport) {
  // The page embeds only what it renders; inventory.json keeps every explanation.
  const upstreamAttempt = failedAttempt(report, "upstream-observations");
  const healthAttempt = failedAttempt(report, "release-health");
  const view = {
    subjects: (report.subjects as Record<string, unknown>[]).map(
      ({
        subject_key,
        port_key,
        state,
        sequence,
        verified_at,
        changed_at,
        latest_core_gap,
        latest_core_run,
        work,
        identity,
        alternatives,
        release_health,
        latest_health_gap,
        release_content,
        latest_content_gap,
        upstream,
        latest_upstream_gap,
        target_routes,
        reassessment,
      }) => ({
        inputs: (() => {
          const value = reassessment as SubjectReassessment | undefined;
          if (!value) return null;
          return [
            `catalog fact changed ${value.catalog_changed_at ?? "never observed"}`,
            `Core output changed ${value.core_output_changed_at ?? "never observed"}`,
            `inputs unchanged since ${value.inputs_unchanged_since ?? "never"}`,
          ].join("; ");
        })(),
        offered: targetSummary(target_routes as TargetRoutesFact | null | undefined),
        qualified: qualificationSummary(target_routes as TargetRoutesFact | null | undefined),
        attention: [
          ...(attentionConditions(release_health) as { rule?: string; operation?: string }[]).map(
            ({ rule, operation }) => `${rule ?? "unknown"} (${operation ?? "unknown"})`,
          ),
          ...upstreamAttention(upstream, latest_upstream_gap),
          ...releaseContentAttention(release_content, latest_content_gap),
        ],
        // A failed latest read is visible; per-port gaps come from the latest read that did not fail.
        latest_health_gap:
          [
            healthAttempt ? `latest read failed: ${healthAttempt}` : "",
            typeof latest_health_gap === "string"
              ? `${healthAttempt ? "previous read" : "latest read"}: ${latest_health_gap}`
              : "",
          ]
            .filter(Boolean)
            .join("; ") || null,
        next_actions: nextActions(report, port_key, subject_key),
        // A source-wide failed read is shown, but only a per-port gap needs this port's attention.
        port_health_gap: typeof latest_health_gap === "string" ? latest_health_gap : null,
        upstream: upstreamSummary(upstream, latest_upstream_gap, upstreamAttempt),
        subject_key,
        name: (identity as { name?: string } | undefined)?.name ?? null,
        game: (identity as { game?: string } | undefined)?.game ?? null,
        target_key: (identity as { target_key?: string } | undefined)?.target_key ?? null,
        alternatives,
        state,
        sequence,
        verified_at,
        changed_at,
        latest_core_gap,
        latest_core_run,
        work: Array.isArray(work)
          ? (
              work as {
                number: number;
                state: string;
                canonical: boolean;
                project: { fields: Record<string, string> }[];
              }[]
            ).map(
              ({ number, state: issueState, canonical, project }) =>
                `#${number}${canonical ? " (canonical)" : ""} ${issueState}${project[0]?.fields.Status ? ` · ${project[0].fields.Status}` : ""}`,
            )
          : [],
      }),
    ),
    generated_at: report.generated_at,
    unassessed_gaps: report.unassessed_gaps ?? [],
    universe: (report.universe ?? []).map(
      ({
        key,
        kind,
        name,
        game,
        target_key,
        original_game_id,
        grouping_gap,
        grouping_disposition,
        grouping_reason,
        port_keys,
        relations,
        identity_gap,
      }) => ({
        key,
        kind,
        label: [name, game].filter(Boolean).join(" — "),
        target_key,
        original_game_id,
        grouping_gap,
        grouping_disposition,
        grouping_reason,
        port_keys,
        relations: relations.map(({ type, key: related }) => `${type} ${related}`),
        identity_gap,
      }),
    ),
  };
  const embedded = JSON.stringify(view).replace(/</gu, "\\u003c");
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Portcove maintenance inventory</title>
<style>
:root { color-scheme: light dark; font-family: system-ui, sans-serif; }
body { margin: 0 auto; max-width: 72rem; padding: 1rem; }
table { border-collapse: collapse; width: 100%; }
th, td { border-bottom: 1px solid #8884; padding: .4rem; text-align: left; vertical-align: top; }
.unknown { color: #b26b00; }
input { width: 100%; padding: .5rem; font: inherit; }
.scrollable-table { overflow: auto; max-inline-size: 100%; }
.scrollable-table th, .scrollable-table td { min-inline-size: 12rem; overflow-wrap: anywhere; }
</style>
</head>
<body>
<h1>Portcove maintenance inventory</h1>
<p>Generated ${escapeHtml(report.generated_at)}. Scope: ${escapeHtml(report.scope)} (not the complete inventory).
Published delivery: <span class="unknown">${escapeHtml(report.publication.status)}</span> — ${escapeHtml(report.publication.reason)}</p>
<p>Core assessments come from a fully isolated CLI run on the collecting host; the CLI binary is bound by digest, and each Core run's revision states whether its build source is verified (<code>binding=verified</code>) or only claimed.</p>
${freshnessSummary(report)}
<h2>Sources</h2>
<table><thead><tr><th>Source</th><th>Coverage</th><th>Revision</th><th>Observed</th><th>Completed</th><th>Age of last good read</th><th>Gaps</th></tr></thead><tbody>
${(report.runs as Record<string, unknown>[])
  .map(
    (run) =>
      `<tr><td>${escapeHtml(run.source)}</td><td>${escapeHtml(run.coverage)}${
        run.reassessment === "selective"
          ? ` (selective: ${escapeHtml(run.reused_count)} unchanged subjects reused, not re-read by Core)`
          : ""
      }</td><td><code>${escapeHtml(run.source_revision)}</code></td><td>${escapeHtml(run.observed_count)} of ${escapeHtml(run.expected_count ?? "unknown")} declared</td><td>${escapeHtml(run.completed_at)}</td><td>${sourceAge(report, String(run.source))}</td><td>${(Array.isArray(run.gaps) ? (run.gaps as { subject_key: string; code: string }[]) : []).map((gap) => `${escapeHtml(gap.subject_key)}: ${escapeHtml(gap.code)}`).join("<br>")}</td></tr>`,
  )
  .join("\n")}
${report.unsupported_sources
  .map(
    (source) =>
      `<tr><td>${escapeHtml(source.source)}</td><td class="unknown">unknown</td><td colspan="5">${escapeHtml(source.reason)}</td></tr>`,
  )
  .join("\n")}
</tbody></table>
${managedRouteCoverageSection(report)}
${publicationSection(report)}
${reconsiderationSection(report)}
${hostedIntakeSection(report)}
${releaseContentSection(report)}
<h2 id="research-progress-heading">Research progress</h2>
<p>Optional source-backed research observations. Matching, fuzzy similarity and linked code measure different work. They do not establish playable packages or support. Failed reads preserve the last dated observation.</p>
${
  report.progress?.length
    ? `<div class="scrollable-table" tabindex="0" role="region" aria-labelledby="research-progress-heading"><table>
<caption>Observed project and edition progress</caption><thead><tr><th scope="col">Project and edition</th><th scope="col">Metrics</th><th scope="col">Source and freshness</th></tr></thead><tbody>
${report.progress.map((p) => `<tr><th scope="row">${escapeHtml(p.repository)} · ${escapeHtml(p.game_key)} · ${escapeHtml(p.version)}</th><td>${escapeHtml(p.display)}<br>${escapeHtml(p.methodology)}</td><td><a href="${escapeHtml(p.source_url)}">${escapeHtml(p.provider)} report for ${escapeHtml(p.repository)}</a><br><a href="${escapeHtml(p.evidence_url)}">Source evidence for ${escapeHtml(p.repository)}</a><br>Observed ${escapeHtml(p.observed_at ?? "unknown")}; checked ${escapeHtml(p.checked_at)} (${escapeHtml(p.freshness)}; latest attempt ${escapeHtml(p.latest_attempt)} at ${escapeHtml(p.last_attempt_at)})<br>${escapeHtml(p.commit ?? "commit unavailable")}</td></tr>`).join("\n")}
</tbody></table></div>`
    : "<p>No optional progress observations are available.</p>"
}
<p>Next actions are executor handoffs. Disabled: ${escapeHtml(disabledCapabilities.join("; "))}.</p>
<h2>Games and implementations</h2>
<p>Every known port, implementation identity, issue-only implementation, intake request and definition. Related entries are linked, never merged; names are labels, not identity.</p>
<label for="universe-search">Search games and implementations</label>
<input id="universe-search" type="search" placeholder="Name, game, port key or identity">
<table><thead><tr><th>Identity</th><th>Kind</th><th>Name and game</th><th>Original game ID</th><th>Lineage target</th><th>Port keys</th><th>Related</th></tr></thead><tbody id="universe"></tbody></table>
<h2>Subjects</h2>
<p>Every full run re-reads Core for every port; an opt-in selective run (marked in Sources) reuses unchanged results under the same Core semantics without re-reading them, so their "Last verified" does not move. A port is reassessed, recording a new assessment, only when ${reassessmentTriggers.map(escapeHtml).join("; or ")}. Only a changed result records a change; a rebuild with the same output, a failed run, or a port Core could not read in a partial run records nothing. "Last verified" is the latest run that re-read the port and found the same inputs.</p>
<form id="filters" role="search" onsubmit="return false">
<label for="search">Search every column</label>
<input id="search" type="search" placeholder="Port, game, issue, upstream, offering, attention or action">
<label for="platform">Platform</label>
<select id="platform"><option value="">All platforms</option></select>
<label for="state">Core assessment</label>
<select id="state"><option value="">All states</option></select>
<label for="changed">Last changed</label>
<select id="changed"><option value="">Any time</option><option value="1">Within a day of this report</option><option value="7">Within 7 days</option><option value="30">Within 30 days</option></select>
<label><input id="attention" type="checkbox"> Needs attention or has a next action</label>
</form>
<p id="shown" aria-live="polite"></p>
<table><thead><tr><th>Subject</th><th>Name and game</th><th>Alternatives</th><th>Core assessment</th><th>Changes</th><th>Last verified</th><th>Last changed</th><th>Inputs last changed</th><th>Latest Core run</th><th>Work</th><th>Upstream</th><th>Offered for a fresh library</th><th>Qualification for the offered artifact (Core)</th><th>Needs attention</th><th>Next action</th></tr></thead><tbody id="subjects"></tbody></table>
<script id="inventory" type="application/json">${embedded}</script>
<script>
const report = JSON.parse(document.getElementById("inventory").textContent);
const body = document.getElementById("subjects");
${subjectFilterSource}
const allSubjects = [...report.subjects, ...(report.unassessed_gaps ?? []).map((gap) => ({ subject_key: gap.subject_key, state: "unknown", sequence: 0, verified_at: "never", changed_at: "never", latest_core_gap: gap }))];
for (const [id, values] of [
  ["platform", [...new Set(allSubjects.map((subject) => String(subject.subject_key).split("@")[1]).filter(Boolean))].sort()],
  ["state", [...new Set(allSubjects.map((subject) => subject.state).filter(Boolean))].sort()],
]) {
  const select = document.getElementById(id);
  for (const value of values) select.add(new Option(value, value));
}
function currentFilters() {
  return {
    text: document.getElementById("search").value.trim(),
    platform: document.getElementById("platform").value,
    state: document.getElementById("state").value,
    changedWithinDays: Number(document.getElementById("changed").value) || 0,
    attention: document.getElementById("attention").checked,
  };
}
function render() {
  body.replaceChildren();
  const filters = currentFilters();
  let shown = 0;
  for (const subject of allSubjects) {
    if (!subjectMatches(subject, filters, report.generated_at)) continue;
    shown += 1;
    const row = body.insertRow();
    const gap = subject.latest_core_gap
      ? "not assessed: " + subject.latest_core_gap.code
      : subject.latest_core_run === "assessed" ? "assessed"
      : subject.latest_core_run === "removed" ? "removed from the catalog" : "not in latest run";
    for (const value of [subject.subject_key, [subject.name, subject.game].filter(Boolean).join(" — "), (subject.alternatives ?? []).join(", "), subject.state, String(subject.sequence), subject.verified_at, subject.changed_at, subject.inputs || "not observed", gap, (subject.work ?? []).join("; ") || "no linked issue observed", subject.upstream || "not observed", subject.offered || "not observed", subject.qualified || "not observed", [subject.latest_health_gap ? "health not fresh: " + subject.latest_health_gap : "", ...(subject.attention ?? [])].filter(Boolean).join("; "), (subject.next_actions ?? []).join("; ")])
      row.insertCell().textContent = value;
  }
  document.getElementById("shown").textContent = shown + " of " + allSubjects.length + " subjects shown.";
}
document.getElementById("filters").addEventListener("input", render);
document.getElementById("filters").addEventListener("change", render);
render();
const universe = document.getElementById("universe");
function renderUniverse(filter) {
  universe.replaceChildren();
  const entries = report.universe ?? [];
  for (const entry of entries) {
    const text = [entry.key, entry.label, entry.original_game_id, entry.target_key, entry.grouping_gap, entry.grouping_disposition, entry.grouping_reason, entry.identity_gap, ...entry.port_keys, ...entry.relations].join(" ").toLowerCase();
    if (filter && !text.includes(filter)) continue;
    const row = universe.insertRow();
    for (const value of [entry.key, entry.kind, entry.label || "unnamed", entry.original_game_id || "not reviewed", entry.target_key || "not recorded", entry.port_keys.join(", "), [...entry.relations, ...(entry.identity_gap ? ["identity unknown: " + entry.identity_gap] : []), ...(entry.grouping_gap ? ["grouping review: " + entry.grouping_gap] : []), ...(entry.grouping_disposition ? [entry.grouping_disposition + (entry.grouping_reason ? ": " + entry.grouping_reason : "")] : [])].join("; ")])
      row.insertCell().textContent = value;
  }
  if (!entries.length) universe.insertRow().insertCell().textContent = "No identities observed yet.";
  else if (!universe.rows.length) universe.insertRow().insertCell().textContent = "No identity matches this search.";
}
document.getElementById("universe-search").addEventListener("input", (event) => renderUniverse(event.target.value.trim().toLowerCase()));
renderUniverse("");
</script>
</body>
</html>
`;
}

/** Writes inventory.json and index.html atomically into a new directory. */
export function writeReport(
  report: InventoryReport,
  output: string,
  /** The report this one supersedes; a late producer of an older generation is refused. */
  previous?: string,
) {
  if (existsSync(output))
    throw new MaintenanceStoreError(`Report destination already exists: ${output}`);
  if (previous) {
    const priorFile = path.join(previous, "inventory.json");
    if (!existsSync(priorFile))
      throw new MaintenanceStoreError(`The previous report has no inventory.json: ${previous}`);
    const prior = parseJson(readFileSync(priorFile, "utf8"), "previous maintenance report") as {
      format?: unknown;
      generation?: unknown;
    };
    if (prior.format !== "portcove-maintenance-inventory")
      throw new MaintenanceStoreError("The previous report is not a maintenance inventory");
    const generation = typeof prior.generation === "number" ? prior.generation : 0;
    if (generation > report.generation)
      throw new MaintenanceStoreError(
        `The previous report reflects newer collections (generation ${generation} > ${report.generation}); it is kept`,
      );
  }
  mkdirSync(path.dirname(output), { recursive: true });
  const staging = mkdtempSync(`${output}.partial-`);
  try {
    writeFileSync(path.join(staging, "inventory.json"), `${JSON.stringify(report, null, 2)}\n`);
    writeFileSync(path.join(staging, "index.html"), renderHtml(report));
    renameSync(staging, output);
  } catch (error) {
    rmSync(staging, { recursive: true, force: true });
    throw error;
  }
}

export interface DigestEntry {
  notification_key: string;
  subject_key: string;
  sequence: number;
  previous_state: string | null;
  state: string;
  returns_to_earlier_result: boolean;
  recorded_at: string;
  /** The recorded handoff condition for a `handoff:` subject; null otherwise. */
  handoff_condition?: unknown;
  /** A hold's revisit authority and dependency states for a `wake:` subject (A49); null otherwise. */
  wake?: {
    reconsideration_subject?: unknown;
    revisit_authority?: unknown;
    dependencies?: unknown;
  } | null;
}

/** Pending changes-only notifications; an unchanged subject never appears here. */
export function buildDigest(environment: NodeJS.ProcessEnv) {
  const entries = parseJson(
    runSql(
      environment,
      `SELECT coalesce(json_agg(json_build_object('notification_key', n.notification_key, 'subject_key', n.subject_key,
          'sequence', t.sequence, 'previous_state', p.state, 'state', t.state,
          'returns_to_earlier_result', t.returns_to_earlier_result, 'recorded_at', t.recorded_at,
          'handoff_condition', CASE WHEN starts_with(n.subject_key, 'handoff:') THEN a.explanation -> 'condition' END,
          'wake', CASE WHEN starts_with(n.subject_key, 'wake:') THEN a.explanation END)
          ORDER BY t.recorded_at, n.subject_key COLLATE "C"), '[]')
         FROM portcove_maintenance.notifications n
         JOIN portcove_maintenance.subject_transitions t
           ON t.subject_key = n.subject_key AND t.sequence = n.transition_sequence
         JOIN portcove_maintenance.assessments a ON a.assessment_id = t.assessment_id
         LEFT JOIN portcove_maintenance.subject_transitions p
           ON p.subject_key = t.subject_key AND p.sequence = t.sequence - 1
        WHERE n.status = 'pending' AND NOT (starts_with(n.subject_key,'progress:') AND lower(a.explanation ->> 'repository') IN ${progressOptedOutRepositoriesQuery});`,
    ).trim(),
    "maintenance digest",
  ) as DigestEntry[];
  return { format: "portcove-maintenance-digest", format_version: 1, entries };
}

/** A hold's dependency wake (A49) names who reconsiders it and lifts nothing. */
function wakeAction(entry: DigestEntry) {
  if (!entry.subject_key.startsWith("wake:") || !entry.wake) return "";
  const authority =
    typeof entry.wake.revisit_authority === "string" ? entry.wake.revisit_authority : "its owner";
  const dependencies = Array.isArray(entry.wake.dependencies)
    ? entry.wake.dependencies
        .filter(isRecord)
        .map(
          (dependency) => `#${String(dependency.number)} ${String(dependency.state).toLowerCase()}`,
        )
        .join(", ")
    : "";
  const summary = dependencies ? `; dependencies: ${dependencies}` : "";
  return entry.state === "review-ready"
    ? `; every recorded dependency is closed: review due by ${authority}; nothing is lifted automatically${summary}`
    : entry.state === "waiting"
      ? `; a recorded dependency is open again; ${authority} keeps the hold${summary}`
      : `; dependency readiness is unknown; ${authority} keeps the hold${summary}`;
}

export function renderDigestMarkdown(digest: ReturnType<typeof buildDigest>) {
  if (!digest.entries.length) return "No maintenance changes since the last delivered digest.\n";
  const line = (entry: DigestEntry) => {
    const handoff = parseHandoffSubject(entry.subject_key);
    const registered = handoff && handoffEntry(handoff.kind);
    const route = registered ? registered.agent_route : undefined;
    const routeLabel = route
      ? `agent route: ${route.scope}${route.scope === "prepare" ? ` — ${route.description}` : ""}`
      : "owner action; dispatch disabled";
    const action =
      handoff && entry.state === "needs-attention"
        ? `; next action: ${registered ? handoffGuidance(registered, entry.handoff_condition ?? null).action : "unregistered handoff kind"} (${routeLabel})`
        : "";
    return `- \`${entry.subject_key}\`: ${entry.previous_state ?? "none"} → ${entry.state}${entry.returns_to_earlier_result ? " (returns to an earlier result)" : ""}${action}${wakeAction(entry)}`;
  };
  return `${digest.entries.length} maintenance change${digest.entries.length === 1 ? "" : "s"}:\n\n${digest.entries.map(line).join("\n")}\n`;
}

/** Writes digest.json and digest.md to a new directory; marks nothing delivered. */
export function writeDigest(digest: ReturnType<typeof buildDigest>, output: string) {
  if (existsSync(output))
    throw new MaintenanceStoreError(`Digest destination already exists: ${output}`);
  mkdirSync(path.dirname(output), { recursive: true });
  const staging = mkdtempSync(`${output}.partial-`);
  try {
    writeFileSync(path.join(staging, "digest.json"), `${JSON.stringify(digest, null, 2)}\n`);
    writeFileSync(path.join(staging, "digest.md"), renderDigestMarkdown(digest));
    renameSync(staging, output);
  } catch (error) {
    rmSync(staging, { recursive: true, force: true });
    throw error;
  }
}

/**
 * Records delivery of exactly the digest's notifications against the delivering
 * executor's own receipt (for example the issue-comment URL it created). Only
 * still-pending notifications change; a replay with the same receipt is a no-op.
 */
export function acknowledgeDigest(
  environment: NodeJS.ProcessEnv,
  digest: ReturnType<typeof buildDigest>,
  receipt: string,
) {
  if (!/^\S{1,500}$/u.test(receipt))
    throw new MaintenanceStoreError("Delivery receipt must be one reference");
  const keys = digest.entries.map(({ notification_key }) => notification_key);
  if (!keys.length) return { delivered: 0 };
  const delivered = runSql(
    environment,
    `SET LOCAL standard_conforming_strings = on;
     WITH updated AS (
       UPDATE portcove_maintenance.notifications SET status = 'delivered', delivered_at = clock_timestamp(),
         delivery_receipt = ${literal(receipt)}
        WHERE status = 'pending' AND notification_key IN (${keys.map(literal).join(", ")})
        RETURNING 1)
     SELECT count(*) FROM updated;`,
    { executor: true },
  ).trim();
  return { delivered: Number(delivered) };
}

/**
 * The admission request for one hosted acknowledgement. The default key
 * `github:<run>:inspect:<revision>` also names the run's migration, so sharing
 * it would read as an equivalent completed request and defer acknowledgement.
 */
export function acknowledgeRequest(environment: NodeJS.ProcessEnv) {
  const run = environment.GITHUB_RUN_ID;
  return run
    ? `github:${run}:acknowledge:${environment.GITHUB_SHA ?? "unknown"}:${environment.GITHUB_RUN_ATTEMPT ?? "1"}`
    : undefined;
}

function option(args: string[], name: string) {
  const index = args.indexOf(name);
  if (index < 0) return undefined;
  const value = args[index + 1];
  if (!value || value.startsWith("--")) throw new MaintenanceStoreError(`${name} requires a value`);
  args.splice(index, 2);
  return value;
}

const usage = `usage: node scripts/maintenance-inventory.mts <command> [options]

commands:
  collect --cli PATH [--sample FILE | --all] [--concurrency N]
                                       read the declared sample (or, with --all, every authored
                                       port) at the checkout's HEAD and the Core port-capabilities
                                       assessment into the store; --all stores changes only;
                                       --issues (with --all) adds the verified issue and Project
                                       inventory through the maintained read-only roadmap collector;
                                       --issues-token-env NAME (with --issues) reads that collector's
                                       credential from NAME instead of GH_TOKEN, never falling back;
                                       --targets (with --all) adds Core's per-target route
                                       offering for a fresh library (catalog inspect-targets);
                                       --release-health (with --all) adds the latest scheduled
                                       main upstream-health report, bound by run and digest;
                                       --release-content (with --all) adds the latest scheduled
                                       main release-content scan report, bound by run and digest;
                                       --upstream (with --all) adds the newest retained upstream
                                       observer checkpoint snapshot from a completed schedule or
                                       push main run, bound by run, source and artifact digest;
                                       --hosted-intake (with --all) adds every #177 hosted-intake
                                       request through the executor's read-only status, bound by
                                       the #177 revision and a digest of every comment;
                                       --publication (with --all) adds the definitions committed
                                       on main; --delivery (with --all) adds what the appointed
                                       definition location serves, verified by Core as a client
                                       would (catalog inspect-definition-delivery);
                                       --released-client (with --all) reads the live catalog
                                       through the official released Preview and records the
                                       listing revision and definitions it adopted;
                                       --reassess changed (with --all and --targets) reuses
                                       unchanged Core results under the same Core semantics
                                       after a full read within 7 days; full (default) reads all
                                       --catalog-only reads only the pinned catalog and Core sources
                                       --progress FILE adds a reviewed format-1 progress-source
                                       manifest through bounded provider/project report reads;
                                       failures retain last-good research observations
  report --output DIR [--previous DIR]  write inventory.json and index.html to a new DIR; with
                                       --previous, refuse if that report reflects newer collections
                                       --intervention-evidence FILE --intervention-evidence-sha256 DIGEST
                                       optionally include operator-supplied intervention assertions in JSON
  digest --output DIR                  write the pending changes-only digest (digest.json, digest.md)
  status                               read counts and last completed collection time
  history --subject KEY [--before N]   read up to 100 retained transitions for one subject
  acknowledge --digest FILE --receipt REF
                                       record delivery of that digest's notifications against the
                                       delivering executor's receipt (executor role)
  handoffs [--json]                    list open executor handoffs with their registry entry and
                                       open operation (read-only; dispatch is disabled)
  handoffs --reconcile-intake          record original executor receipts for finished hosted-intake handoffs
  handoffs --record                    plan one operation per open handoff at its current fence and
                                       abandon planned operations whose handoff moved on (executor
                                       role, local store only; never dispatches)

  observer-usage --report FILE --output FILE

options:
  --database-env NAME   environment variable holding the database URL (default ${defaultDatabaseEnvironment})
  --database-env-file PATH   read that variable from an env file

PORTCOVE_MAINTENANCE_RUNNER optionally names the runner recorded with each collection run.`;

export async function main(argv = process.argv.slice(2)) {
  const args = [...argv];
  const command = args.shift();
  if (command === "observer-usage") {
    const report = option(args, "--report");
    const output = option(args, "--output");
    if (!report || !output || args.length)
      throw new MaintenanceStoreError("observer-usage requires --report FILE --output FILE");
    const source = path.resolve(report);
    const bytes = await readBoundedPublicBuildInputFile(
      path.dirname(source),
      path.basename(source),
      64 * 1024 * 1024,
    );
    const usage = await readObserverOperatingUsage(
      parseJson(new TextDecoder("utf-8", { fatal: true }).decode(bytes), "maintenance report"),
    );
    const evidence = { ...usage, inventory_sha256: sha256(bytes) };
    writeFileSync(output, `${JSON.stringify(evidence, null, 2)}\n`, { flag: "wx" });
    return;
  }

  if (!command || command === "--help" || command === "-h") {
    console.log(usage);
    return command ? 0 : 2;
  }
  const databaseEnvironment = option(args, "--database-env") ?? defaultDatabaseEnvironment;
  const environment = connectionFromEnvironment(
    databaseEnvironment,
    process.env,
    option(args, "--database-env-file"),
  );
  // Core CLI, Git and libpq children receive only the libpq translation, never the URL.
  delete process.env[databaseEnvironment];
  delete process.env.PORTCOVE_NEON_METER_TOKEN;
  const cli = option(args, "--cli");
  const sample = option(args, "--sample");
  const output = option(args, "--output");
  const previous = option(args, "--previous");
  const interventionFile = option(args, "--intervention-evidence");
  const interventionSha256 = option(args, "--intervention-evidence-sha256");
  if (
    (interventionFile !== undefined || interventionSha256 !== undefined) &&
    (command !== "report" || !interventionFile || !interventionSha256)
  )
    throw new MaintenanceStoreError("Intervention evidence requires both flags on report");
  const digestFile = option(args, "--digest");
  const receipt = option(args, "--receipt");
  const concurrency = option(args, "--concurrency");
  const progressManifest = option(args, "--progress");
  const artworkHealth = option(args, "--artwork-health");
  if (artworkHealth !== undefined && command !== "collect")
    throw new MaintenanceStoreError("--artwork-health applies only to collect");
  const mediaArtworkHealth = option(args, "--media-artwork-health");
  if (mediaArtworkHealth !== undefined && command !== "collect")
    throw new MaintenanceStoreError("--media-artwork-health applies only to collect");
  const historySubject = option(args, "--subject");
  const historyBefore = option(args, "--before");
  if ((historySubject || historyBefore) && command !== "history")
    throw new MaintenanceStoreError("--subject and --before apply only to history");
  if (progressManifest !== undefined && command !== "collect")
    throw new MaintenanceStoreError("--progress applies only to collect");
  const requestedReassessment = option(args, "--reassess");
  const reassess =
    requestedReassessment === "full" || requestedReassessment === "changed"
      ? requestedReassessment
      : undefined;
  if (requestedReassessment !== undefined && reassess === undefined)
    throw new MaintenanceStoreError("--reassess must be full or changed");
  const issuesTokenEnvironment = option(args, "--issues-token-env");
  const allIndex = args.indexOf("--all");
  const all = allIndex >= 0;
  if (all) args.splice(allIndex, 1);
  const targetsIndex = args.indexOf("--targets");
  const targets = targetsIndex >= 0;
  if (targets) args.splice(targetsIndex, 1);
  const deliveryIndex = args.indexOf("--delivery");
  const delivery = deliveryIndex >= 0;
  if (delivery) args.splice(deliveryIndex, 1);
  const clientIndex = args.indexOf("--released-client");
  const releasedClient = clientIndex >= 0;
  if (releasedClient) args.splice(clientIndex, 1);
  const publicationIndex = args.indexOf("--publication");
  const publication = publicationIndex >= 0;
  if (publication) args.splice(publicationIndex, 1);
  const healthIndex = args.indexOf("--release-health");
  const releaseHealth = healthIndex >= 0;
  if (releaseHealth) args.splice(healthIndex, 1);
  const contentIndex = args.indexOf("--release-content");
  const releaseContent = contentIndex >= 0;
  if (releaseContent) args.splice(contentIndex, 1);
  const upstreamIndex = args.indexOf("--upstream");
  const upstreamSource = upstreamIndex >= 0;
  if (upstreamSource) args.splice(upstreamIndex, 1);
  const hostedIndex = args.indexOf("--hosted-intake");
  const hostedSource = hostedIndex >= 0;
  if (hostedSource) args.splice(hostedIndex, 1);
  const flag = (name: string) => {
    const index = args.indexOf(name);
    if (index >= 0) args.splice(index, 1);
    return index >= 0;
  };
  const json = flag("--json");
  const record = flag("--record");
  const reconcileIntake = flag("--reconcile-intake");
  const intakeReceiptRevision = option(args, "--intake-receipt-revision");
  const catalogOnly = flag("--catalog-only");
  const issuesIndex = args.indexOf("--issues");
  const issues = issuesIndex >= 0;
  if (issues) args.splice(issuesIndex, 1);
  if (
    catalogOnly &&
    (command !== "collect" ||
      !all ||
      !targets ||
      reassess !== "changed" ||
      issues ||
      delivery ||
      publication ||
      releaseHealth ||
      releaseContent ||
      upstreamSource ||
      artworkHealth ||
      mediaArtworkHealth ||
      hostedSource ||
      progressManifest)
  )
    throw new MaintenanceStoreError(
      "--catalog-only takes --all --targets --reassess changed without external sources",
    );
  if (all && sample) throw new MaintenanceStoreError("--all and --sample are exclusive");
  if (concurrency !== undefined && !/^[1-9][0-9]?$/u.test(concurrency))
    throw new MaintenanceStoreError("--concurrency must be 1-99");
  if (intakeReceiptRevision !== undefined && !(command === "collect" && all && hostedSource))
    throw new MaintenanceStoreError(
      "--intake-receipt-revision requires collect --all --hosted-intake",
    );
  if (reconcileIntake && !(command === "handoffs" && !record && !json))
    throw new MaintenanceStoreError("--reconcile-intake requires handoffs");
  if ((json || record) && command !== "handoffs")
    throw new MaintenanceStoreError("--json and --record apply only to handoffs");
  if (issuesTokenEnvironment !== undefined && (!issues || command !== "collect"))
    throw new MaintenanceStoreError("--issues-token-env applies only to collect --issues");
  if (previous !== undefined && command !== "report")
    throw new MaintenanceStoreError("--previous applies only to report");
  if (args.length)
    throw new MaintenanceStoreError(`Unexpected arguments: ${args.join(" ")}\n${usage}`);
  const operation =
    command === "collect" || command === "report" || command === "digest" || command === "handoffs"
      ? command
      : "inspect";
  let complete = true;
  let request: string | undefined;
  // An acknowledgement is its own delivery request. The run's earlier migration
  // is also an inspect operation, and the shared default key would read as an
  // equivalent completed request and defer every scheduled acknowledgement.
  if (command === "acknowledge") request = acknowledgeRequest(environment);
  if (
    catalogOnly &&
    environment.GITHUB_SHA &&
    environment.GITHUB_WORKFLOW === "Maintenance inventory"
  ) {
    const revision = git(["rev-parse", "HEAD"]).trim();
    if (revision !== environment.GITHUB_SHA)
      throw new MaintenanceStoreError(
        "Hosted catalog-only request does not match its checked-out revision",
      );
    const started = Math.floor(Date.now() / 1000);
    const window = Math.floor(started / 600) * 600;
    const documents = ["catalog.json", "listings.json"].map((file): unknown =>
      JSON.parse(git(["show", `${revision}:crates/portcove-core/catalog/${file}`])),
    );
    // If a dated fact became effective inside this window, use the exact event
    // run identity so a prior completion can never obscure the change.
    if (!clockWindowCrossed(documents, window, started))
      request = `github:catalog-only:${revision}:${window}`;
  }
  const { withMaintenanceAdmission, MaintenanceResourceDeferred, MaintenanceRequestCoalesced } =
    await import("./maintenance-resource-policy.mts");
  try {
    return await withMaintenanceAdmission(environment, operation, run, {
      executor: command === "acknowledge" || (command === "handoffs" && reconcileIntake),
      request,
      completed: () => complete,
    });
  } catch (error) {
    if (error instanceof MaintenanceRequestCoalesced) {
      console.log(JSON.stringify({ outcome: "coalesced", request }));
      return 0;
    }
    if (!(error instanceof MaintenanceResourceDeferred)) throw error;
    console.error(`Maintenance deferred: ${error.message}`);
    return 75;
  }

  async function run() {
    if (command === "collect") {
      if (!cli) throw new MaintenanceStoreError("collect requires --cli PATH");
      const issueCredential =
        issuesTokenEnvironment === undefined
          ? undefined
          : takeIssueCredential(issuesTokenEnvironment);
      const collected = await collect({
        cli: path.resolve(cli),
        sample,
        all,
        concurrency: concurrency === undefined ? undefined : Number(concurrency),
        issues: issues ? () => readIssueInventory(issueCredential) : undefined,
        releaseHealth: releaseHealth ? readReleaseHealth : undefined,
        artworkHealth,
        mediaArtworkHealth,
        releaseContent: releaseContent ? readReleaseContent : undefined,
        upstream: upstreamSource ? () => readUpstreamObservations(committedBytes) : undefined,
        progress: progressManifest
          ? validateProgressSources(
              JSON.parse(
                new TextDecoder("utf-8", { fatal: true }).decode(
                  await readBoundedPublicBuildInputFile(
                    path.dirname(path.resolve(progressManifest)),
                    path.basename(progressManifest),
                    64 * 1024,
                  ),
                ),
              ),
            )
          : undefined,
        hostedIntake: hostedSource ? readHostedIntake : undefined,
        intakeReceiptRevision,
        publication: publication || undefined,
        delivery: delivery || undefined,
        releasedClient: releasedClient || undefined,
        targets: targets || undefined,
        reassess,
        bindCatalogDefinitions: catalogOnly,
        environment,
      });
      complete = collected.failed_sources.length === 0 && collected.core_gaps === 0;
      console.log(JSON.stringify(collected, null, 2));
    } else if (command === "report") {
      if (!output) throw new MaintenanceStoreError("report requires --output DIR");
      const interventionPath = interventionFile && path.resolve(interventionFile);
      const evidence =
        interventionPath && interventionSha256
          ? readManagedInterventionEvidence(
              await readBoundedPublicBuildInputFile(
                path.dirname(interventionPath),
                path.basename(interventionPath),
                managedInterventionEvidenceLimit,
              ),
              interventionSha256,
            )
          : undefined;
      const report = buildReport(environment, new Date(), evidence);
      writeReport(report, path.resolve(output), previous ? path.resolve(previous) : undefined);
      console.log(
        JSON.stringify({ output: path.resolve(output), subjects: report.subjects.length }, null, 2),
      );
    } else if (command === "digest") {
      if (!output) throw new MaintenanceStoreError("digest requires --output DIR");
      const digest = buildDigest(environment);
      writeDigest(digest, path.resolve(output));
      console.log(
        JSON.stringify({ output: path.resolve(output), changes: digest.entries.length }, null, 2),
      );
    } else if (command === "acknowledge") {
      if (!digestFile || !receipt)
        throw new MaintenanceStoreError("acknowledge requires --digest FILE and --receipt REF");
      const digest = parseJson(
        readFileSync(path.resolve(digestFile), "utf8"),
        "digest",
      ) as ReturnType<typeof buildDigest>;
      if (digest.format !== "portcove-maintenance-digest" || !Array.isArray(digest.entries))
        throw new MaintenanceStoreError("Unsupported digest file");
      console.log(JSON.stringify(acknowledgeDigest(environment, digest, receipt), null, 2));
    } else if (command === "handoffs") {
      if (record && json) throw new MaintenanceStoreError("handoffs takes --json or --record");
      if (reconcileIntake) {
        const { reconcileIntakeHandoffReceipts } =
          await import("./maintenance-intake-receipts.mts");
        console.log(JSON.stringify(await reconcileIntakeHandoffReceipts(environment), null, 2));
      } else if (record) console.log(JSON.stringify(recordHandoffOperations(environment), null, 2));
      else {
        const handoffs = readOpenHandoffs(environment);
        if (json)
          console.log(
            JSON.stringify(
              {
                format: "portcove-maintenance-handoffs",
                format_version: 1,
                dispatch: "disabled",
                disabled: disabledCapabilities,
                without_handoff: withoutHandoff.map(([source, reason]) => ({ source, reason })),
                handoffs,
              },
              null,
              2,
            ),
          );
        else process.stdout.write(renderHandoffs(handoffs));
      }
    } else if (command === "status") {
      process.stdout.write(
        runSql(
          environment,
          `SELECT json_build_object(
      'subjects', (SELECT count(*) FROM portcove_maintenance.subject_current),
      'latest_collection', (SELECT max(completed_at) FROM portcove_maintenance.collection_runs),
      'pending_notifications', (SELECT count(*) FROM portcove_maintenance.notifications WHERE status = 'pending'));`,
        ),
      );
    } else if (command === "history") {
      const before = historyBefore ?? "9223372036854775807";
      if (!historySubject || historySubject.length > 512 || !/^[0-9]{1,19}$/u.test(before))
        throw new MaintenanceStoreError("history requires --subject KEY and optionally --before N");
      process.stdout.write(
        runSql(
          environment,
          `SELECT coalesce(json_agg(t ORDER BY sequence DESC), '[]')
      FROM (SELECT sequence, state, recorded_at, returns_to_earlier_result
        FROM portcove_maintenance.subject_transitions WHERE subject_key = ${literal(historySubject)}
        AND sequence < ${before} ORDER BY sequence DESC LIMIT 100) t;`,
        ),
      );
    } else throw new MaintenanceStoreError(`Unknown command: ${command}\n${usage}`);
    return 0;
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().then(
    (code) => {
      process.exitCode = code;
    },
    (error: unknown) => {
      console.error(error instanceof MaintenanceStoreError ? error.message : error);
      process.exitCode = 1;
    },
  );
}
