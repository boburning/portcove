import {
  listingUpdatesForReport,
  withoutListingReleaseText,
} from "./listing-upstream-observation.mts";
import type { RepositoryPopularityRead } from "./repository-popularity.mts";
import {
  repositoryPopularityQuery,
  verifiedRepositoryPopularityReads,
} from "./repository-popularity.mts";
import {
  acceptedObservationPosition,
  acceptedObservationAdvanced,
  catalogProgressPosition,
  catalogPositionAdvanced,
  continueCatalogBatches,
} from "./catalog-observer-continuation.mts";
import { fileIdentity, readBoundedEvidenceFile } from "./development-evidence.mts";
import { randomUUID, createHash } from "node:crypto";
import { mkdir, lstat, rm, appendFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { GitHubMetadataResponse, GitHubRateLimit } from "./github-operation.mts";
import { createGitHubClient } from "./github-client.mts";
import { localDeveloperCredential } from "./github-cli.mts";
import type { GitHubAttemptObservation, GitHubRequestPolicy } from "./github-client.mts";
import type { ObserveOptions } from "./upstream-observer.mts";
import type { CatalogObserverCheckpoint } from "./catalog-upstream-observer.mts";
import { GitHubApiError } from "./github-operation.mts";
import { downloadGitHubWorkflowStepLog } from "./github-artifact-download.mts";
import { isRecord } from "./runtime-values.mts";
import { advanceCatalogObservations } from "./catalog-upstream-observer.mts";
import {
  atomicJson,
  atomicJsonText,
  boundedJson,
  projectObservation,
  projectProviderObservation,
  inspectCatalogDefinitions,
  withCheckpointLock,
  validateObserverCheckpoint,
} from "./observe-configured-upstream.mts";
import {
  observationHash,
  readObserverMetadata,
  observerGitHubRateLimit,
  boundedProviderRetryTime,
  ObservationFailure,
  validateObserverConfig,
  githubRepositoryMatches,
} from "./upstream-observer.mts";
import type { ObserverConfig } from "./upstream-observer.mts";
import { observedHealthRepositoryIdentity } from "./upstream-health-monitor.mts";
import { assertOwnedUnlinkedPath } from "./release-path-safety.mts";
import {
  observerSnapshotLimit,
  observerStreamingSnapshotLimit,
} from "./observer-checkpoint-artifact.mts";
import { decodeStoredObserverCheckpoint } from "./observer-checkpoint-storage.mts";
import { isUpstreamBuildMetadataUrl } from "./upstream-github-build-output.mts";
import { listingDirectoryTextMaximum } from "./listing-directory-carrier.mts";
import {
  observeLauncherModPortals,
  observeReciprocalThunderstoreDocument,
} from "./port-upstream-facts.mts";
import { observeReadmeModSources } from "./readme-mod-sources.mts";
import { readmeProjectIdentity } from "./readme-project-sources.mts";
import { observeGitlabReadmeProject } from "./gitlab-readme-mod-sources.mts";
import {
  launcherRootBatchSize,
  launcherRootQuery,
  verifiedLauncherRootReads,
} from "./launcher-mod-root-batch.mts";

const defaultRoot = fileURLToPath(new URL("../", import.meta.url));

interface LauncherRootAvailability {
  rate?: GitHubRateLimit;
  unavailable?: true;
}

export function omitOversizedBindingInputs<T extends { scope_binding_inputs: unknown }>(
  summary: T,
  maximumBytes: number,
): T | Omit<T, "scope_binding_inputs"> {
  if (Buffer.byteLength(JSON.stringify(summary)) <= maximumBytes) return summary;
  const { scope_binding_inputs: _diagnostics, ...base } = summary;
  return base;
}

function launcherModMetadataUrl(url: URL) {
  if (url.origin !== "https://api.github.com" || url.username || url.password) return false;
  const endpoint = url.pathname + url.search;
  return (
    /^\/repositories\/[1-9][0-9]*(?:\/readme|\/commits\?per_page=1|\/git\/trees\/[a-f0-9]{40}|\/contents\/recomplauncher\.json\?ref=[a-f0-9]{40})?$/u.test(
      endpoint,
    ) ||
    (/^\?ref=[a-f0-9]{40}$/u.test(url.search) &&
      /^\/repositories\/[1-9][0-9]*\/(?:readme|contents\/(?:[A-Za-z0-9_-][A-Za-z0-9_.-]*\/)*[A-Za-z0-9_-][A-Za-z0-9_.-]*\.md)$/iu.test(
        url.pathname,
      ))
  );
}

/** One eligible command selects credentials lazily, once, for fresh repository identity reads. */
export function repositoryMetadataReader(
  maxBytes: number,
  scope: NonNullable<ObserveOptions["githubScope"]>,
  token: string | undefined,
  signal?: AbortSignal,
) {
  let sdk: ReturnType<typeof createGitHubClient> | undefined;
  const failed = new Map<string, GitHubRequestPolicy>();
  return async (repository: string, sourceEndpoint?: string, etag?: string) => {
    if (!sdk) {
      const credential = localDeveloperCredential({ deadline: scope.deadline });
      sdk = createGitHubClient({
        credential,
        ...(signal ? { signal } : {}),
        deadline: scope.deadline,
        maxBytes,
        ...(credential.kind === "explicit" && credential.token === token
          ? { deferral: scope.deferral }
          : {}),
        headers: { accept: "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28" },
        allowRequest: (method, url) =>
          method === "GET" &&
          (/^\/repos\/[^/]+\/[^/]+$/u.test(url.pathname) ||
            /^\/repositories\/[1-9]\d{0,15}$/u.test(url.pathname) ||
            isUpstreamBuildMetadataUrl(url) ||
            launcherModMetadataUrl(url) ||
            /^\/repos\/[^/]+\/[^/]+\/git\/(?:ref\/tags\/[^/]+|tags\/[a-f0-9]{40})$/u.test(
              url.pathname,
            ) ||
            ((/^\/repos\/[^/]+\/[^/]+\/contents\/(?:docs\/supportedHashes\.json|src\/main(?:\/main)?\.cpp|lib\/N64ModernRuntime|librecomp\/src\/recomp\.cpp)$/u.test(
              url.pathname,
            ) ||
              url.pathname === "/repos/N64Recomp/N64ModernRuntime/contents/thirdparty/xxHash" ||
              /^\/repos\/Cyan4973\/xxHash\/contents\/(?:xxh3|xxhash)\.h$/u.test(url.pathname)) &&
              /^\?ref=[a-f0-9]{40}$/u.test(url.search))),
      });
    }
    const endpoint = sourceEndpoint ?? `/repos/${repository}`;
    const policy = failed.get(endpoint) ?? { replay: "once" as const, attempts: 0 };
    failed.set(endpoint, policy);
    const response = await readObserverMetadata(
      await sdk,
      endpoint,
      policy,
      etag ? { "if-none-match": etag } : {},
    );
    failed.delete(endpoint);
    return response;
  };
}

export async function retireObserverConfigurations(
  root: string,
  statePath: string,
  checkpoint: CatalogObserverCheckpoint,
  deadline: number,
  now = Date.now,
  standaloneConfig?: ObserverConfig,
) {
  const standaloneHash = standaloneConfig ? observationHash(standaloneConfig) : null;
  const cleanupDeferred: string[] = [];
  const directory = (config: ObserverConfig) =>
    path.join(root, "work/upstream-observer", observationHash(config));
  for (const progress of Object.values(checkpoint.sources)) {
    for (const retired of [...progress.retired_configs]) {
      if (now() >= deadline) break;
      const digest = observationHash(retired);
      if (
        [progress.current_config, progress.last_complete_config].some(
          (config) => config && observationHash(config) === digest,
        )
      )
        continue;
      const checkpointFile = path.join(directory(retired), "checkpoint.json");
      try {
        // The scheduled scope no longer references the standalone checkpoint.
        // Forget that dependency without modifying the standalone files.
        if (digest === standaloneHash) {
          progress.retired_configs = progress.retired_configs.filter(
            (config) => observationHash(config) !== digest,
          );
          await atomicJson(statePath, checkpoint);
          continue;
        }
        await withCheckpointLock(checkpointFile, async () => {
          validateObserverCheckpoint(
            decodeStoredObserverCheckpoint(
              await boundedJson(checkpointFile, 32 * 1024 * 1024, true),
              deadline,
              now,
            ),
            retired,
          );
          const files: string[] = [];
          for (const name of ["checkpoint.json", "report.json", "observation.json"]) {
            const filename = await assertOwnedUnlinkedPath(
              path.join(root, "work"),
              path.join(directory(retired), name),
              "retired observation cache",
            );
            const stored = await boundedJson(filename, 32 * 1024 * 1024, true);
            const document =
              name === "checkpoint.json"
                ? decodeStoredObserverCheckpoint(stored, deadline, now)
                : stored;
            if (document === null) continue;
            const metadata = await lstat(filename);
            if (
              !metadata.isFile() ||
              metadata.nlink !== 1 ||
              !isRecord(document) ||
              document.config_sha256 !== digest
            )
              throw new Error("Retired cache ownership changed; preserve it");
            files.push(filename);
          }
          for (const filename of files) await rm(filename);
        });
        progress.retired_configs = progress.retired_configs.filter(
          (config) => observationHash(config) !== digest,
        );
        await atomicJson(statePath, checkpoint);
      } catch {
        cleanupDeferred.push(digest);
      }
    }
  }
  return cleanupDeferred;
}

/**
 * Hosted opportunity budgets. GitHub delays or drops many scheduled runs on this
 * repository (#4779), so each run gets a longer finite window, a handoff budget
 * proportionate to it, and a request ceiling that leaves most of the shared
 * hourly token allowance to upstream-health and other workflows.
 */
export const hostedOpportunityMs = 40 * 60000;
export const hostedHandoffByteLimit = 32 * 1024 * 1024;
export const hostedRequestLimit = 1800;
/** Push runs only fill schedule gaps (#4779). Half the ceiling keeps the
 * worst case of a gap-filling push followed by the next schedule within the
 * same hour at about half of the shared hourly allowance. */
export const pushRequestLimit = hostedRequestLimit / 2;
export function hostedRequestCeiling(event: string | undefined) {
  return event === "push" ? pushRequestLimit : hostedRequestLimit;
}

/** First-party metadata shares the existing hosted GitHub allowance. The
 * per-operation share keeps release watches moving even in a large backfill. */
export function hostedLauncherModRequestLimit(total: number) {
  return Math.floor(total / 10);
}

/** README mod sources take one request per repository. A sixth of the hosted
 * allowance backfills the catalog within a day and then renews it weekly. */
export function hostedReadmeModRequestLimit(total: number) {
  return Math.floor(total / 6);
}

/** GitHub stars take one conditional read per project repository. About
 * 2,500 projects on a 72–95 hour cycle need about 30 reads an hour; a twelfth
 * of the hosted allowance (150) also covers delayed hosted runs and backfill. */
type PopularityRead = (
  endpoint: string | undefined,
  validator: string | undefined,
) => Promise<RepositoryPopularityRead | "moved">;

export function hostedRepositoryPopularityRequestLimit(total: number) {
  return Math.floor(total / 12);
}

export async function runCatalogUpstreams(
  args: string[],
  runtime: {
    root?: string;
    now?: () => number;
    observer?: Pick<ObserveOptions, "fetch" | "sleep" | "signal" | "githubScope" | "token">;
    project?: typeof projectObservation;
    projectProvider?: typeof projectProviderObservation;
    providerFetch?: typeof fetch;
    modProviderRegistryFetch?: typeof fetch;
    gameBananaFetch?: typeof fetch;
    quiverFetch?: typeof fetch;
    observeFirstPartyModLinks?: boolean;
    /** Production opportunities only: batched GraphQL star reads. */
    batchRepositoryPopularity?: boolean;
    launcherRootAvailability?: LauncherRootAvailability;
    launcherModRequestLimit?: number;
    reciprocalModRequestLimit?: number;
    readmeModRequestLimit?: number;
    repositoryPopularityRequestLimit?: number;
    /** Injected stars reader; defaults to the live client only when metadata is live. */
    repositoryPopularityMetadata?: (
      repository: string,
      sourceEndpoint: string | undefined,
      etag?: string,
    ) => Promise<GitHubMetadataResponse>;
    inspectCatalog?: typeof inspectCatalogDefinitions;
    repositoryMetadata?: (repository: string) => Promise<GitHubMetadataResponse>;
    log?: (value: string) => void;
    deadline?: number;
    excludedSources?: ReadonlySet<string>;
    requestLimit?: number;
    offlinePolicyOnly?: boolean;
    rotateStaleSources?: boolean;
    prioritizeConfigured?: boolean;
    scheduledPrioritySources?: ReadonlySet<string>;
    handoff?: { directory: string; sizes: Map<string, number>; bytes: number };
    handoffByteLimit?: number;
  } = {},
) {
  const root = runtime.root ?? defaultRoot;
  const now = runtime.now ?? Date.now;
  if (args.length !== 2 || args[0] !== "--cli" || !args[1])
    throw new Error("usage: observe-catalog-upstreams.mts --cli REVIEWED_EXECUTABLE");
  const cli = path.resolve(args[1]);
  const config = validateObserverConfig(
    await boundedJson(path.join(root, "release/upstream-observer.json"), 16384),
  );
  const operationDeadline = Math.min(
    now() + config.budget.duration_ms,
    runtime.deadline ?? Infinity,
  );
  if (!Number.isFinite(operationDeadline) || operationDeadline <= now())
    throw new ObservationFailure("budget", "Observer opportunity deadline unavailable");
  const githubScope = runtime.observer?.githubScope ?? {
    deadline: performance.now() + Math.max(0, operationDeadline - now()),
    failedReads: new Map<string, GitHubRequestPolicy>(),
    deferral: { primary: new Map<string, number>(), secondary: 0 },
  };
  const observationToken = runtime.observer?.token ?? process.env.GITHUB_TOKEN;

  const catalogInput = await readBoundedEvidenceFile(
    path.join(root, "crates/portcove-core/catalog/catalog.json"),
    16 * 1024 * 1024,
  );
  const operational: unknown = JSON.parse(catalogInput.bytes.toString("utf8"));
  const listingInput = await readBoundedEvidenceFile(
    path.join(root, "crates/portcove-core/catalog/listings.json"),
    listingDirectoryTextMaximum,
  );
  const listingDirectory: unknown = JSON.parse(listingInput.bytes.toString("utf8"));
  if (
    !isRecord(operational) ||
    !isRecord(listingDirectory) ||
    !Array.isArray(listingDirectory.listings)
  )
    throw new Error("A reviewed catalog and descriptive listing directory are required");
  const catalog = { ...operational, listings: listingDirectory.listings };
  const directory = (config: ObserverConfig) =>
    path.join(root, "work/upstream-observer", observationHash(config));
  const statePath = path.join(root, "work/upstream-observer/catalog/checkpoint.json");
  await mkdir(path.dirname(statePath), { recursive: true });
  const githubMetadata = repositoryMetadataReader(
    config.budget.response_bytes,
    githubScope,
    observationToken,
    runtime.observer?.signal,
  );
  const repositoryMetadata = runtime.repositoryMetadata ?? githubMetadata;
  // Stars keep their own reader: a failed read's retained request policy must
  // never be inherited by the release identity lookup of the same repository.
  const popularityMetadata =
    runtime.repositoryPopularityMetadata ??
    (runtime.repositoryMetadata
      ? undefined
      : repositoryMetadataReader(
          config.budget.response_bytes,
          githubScope,
          observationToken,
          runtime.observer?.signal,
        ));
  const launcherModMetadata = repositoryMetadataReader(
    Math.min(256 * 1024, config.budget.response_bytes),
    githubScope,
    observationToken,
    runtime.observer?.signal,
  );
  // A README of up to 256 KiB arrives base64-encoded inside its JSON envelope.
  const readmeModMetadata = repositoryMetadataReader(
    Math.min(512 * 1024, config.budget.response_bytes),
    githubScope,
    observationToken,
    runtime.observer?.signal,
  );
  let launcherRoots = new Map<string, unknown>();
  const launcherRootAvailability = runtime.launcherRootAvailability ?? {};
  const launcherRootToken = process.env.GH_TOKEN || process.env.GITHUB_TOKEN;
  const readBoundModMetadata =
    (
      slug: string,
      account: Required<
        Pick<ObserveOptions, "admitRequest" | "observeResponse" | "consumeResponseBytes">
      >,
      useLauncherRoots = false,
      reader = launcherModMetadata,
    ) =>
    async (endpoint: string) => {
      if (useLauncherRoots && launcherRoots.has(endpoint))
        return { status: "observed", body: launcherRoots.get(endpoint) } as const;
      account.admitRequest();
      try {
        const response = await reader(slug, endpoint);
        account.observeResponse(
          new Response(null, { headers: Object.fromEntries(response.headers) }),
        );
        account.consumeResponseBytes(response.bodyBytes ?? null);
        return response.status === 200 && response.bodyBytes !== undefined
          ? ({ status: "observed", body: response.body } as const)
          : ({ status: "unavailable", reason: "provider-response-unavailable" } as const);
      } catch (error) {
        if (!(error instanceof GitHubApiError)) throw error;
        account.consumeResponseBytes(error.responseBytes);
        if (error.code === "rate_limited") throw observerGitHubRateLimit(error, now());
        if (error.code === "cancelled")
          throw new ObservationFailure("cancelled", "First-party mod metadata read cancelled");
        return {
          status: "unavailable",
          reason: error.status === 404 ? "provider-not-found" : "provider-transport",
        } as const;
      }
    };
  let stepLogCredential: ReturnType<typeof localDeveloperCredential> | undefined;
  let health: unknown = null;
  try {
    health = await boundedJson(
      path.join(root, "work/upstream-health/checkpoint.json"),
      16 * 1024 * 1024,
      true,
    );
    observedHealthRepositoryIdentity(health, "validation-only");
  } catch {
    console.error(
      "Optional health metadata reuse unavailable; preserving that input and requiring fresh primary-provider identity.",
    );
    health = null;
  }
  const summaryByteLimit = config.budget.response_bytes;
  const handoffByteLimit =
    runtime.handoffByteLimit ??
    config.budget.total_bytes - summaryByteLimit - observerSnapshotLimit;
  if (!Number.isSafeInteger(handoffByteLimit) || handoffByteLimit <= 0)
    throw new ObservationFailure("budget", "Checkpoint, summary and handoff envelopes unavailable");
  const artifactByteLimit = handoffByteLimit + summaryByteLimit + observerStreamingSnapshotLimit;
  // One source file keeps the standalone envelope: prepare-port reads each listing
  // observation handoff with a sixteen-MiB bound, and the aggregate may be larger.
  const sourceHandoffByteLimit = Math.min(
    handoffByteLimit,
    config.budget.total_bytes - summaryByteLimit - observerSnapshotLimit,
  );
  const handoff = runtime.handoff ?? {
    directory: path.join(root, "work/upstream-observer-handoff", randomUUID()),
    sizes: new Map<string, number>(),
    bytes: 0,
  };
  const handoffDirectory = handoff.directory,
    artifactSizes = handoff.sizes;
  let artifactBytes = handoff.bytes,
    handoffExhausted = false,
    acceptedProgress = false;
  const sourcePositions = new Map<string, ReturnType<typeof acceptedObservationPosition>>();
  return await withCheckpointLock(statePath, async () => {
    const coreEntry = await lstat(cli, { bigint: true });
    const assertCoreEntry = async () => {
      const current = await lstat(cli, { bigint: true });
      if (
        !coreEntry.isFile() ||
        !current.isFile() ||
        current.isSymbolicLink() ||
        (["dev", "ino", "size", "mtimeNs", "ctimeNs"] as const).some(
          (key) => current[key] !== coreEntry[key],
        )
      )
        throw new ObservationFailure(
          "core-identity",
          "Core executable identity changed; retain checkpoints and rebind the next invocation",
        );
    };
    const coreIdentity = await fileIdentity(cli, {
      signal: AbortSignal.timeout(Math.max(1, Math.min(30000, operationDeadline - now()))),
    });
    await assertCoreEntry();
    const definitionHashes = await (runtime.inspectCatalog ?? inspectCatalogDefinitions)(
      cli,
      path.dirname(statePath),
      catalogInput.bytes,
      { deadline: operationDeadline, now },
    );
    await assertCoreEntry();
    const prior = await boundedJson(statePath, 32 * 1024 * 1024, true);
    const beforePosition = catalogProgressPosition(prior);
    let controllerProgressWrites = 0;
    const result = await advanceCatalogObservations(catalog, prior, {
      config,
      now,
      deadline: operationDeadline,
      ...(runtime.rotateStaleSources && runtime.deadline !== undefined
        ? { listingFreshnessDeadline: runtime.deadline }
        : {}),
      ...(runtime.excludedSources ? { excludedSources: runtime.excludedSources } : {}),
      ...(runtime.requestLimit === undefined ? {} : { requestLimit: runtime.requestLimit }),
      offlinePolicyOnly: runtime.offlinePolicyOnly === true,
      rotateStaleSources: runtime.rotateStaleSources === true,
      prioritizeConfigured: runtime.prioritizeConfigured === true,
      ...(runtime.scheduledPrioritySources
        ? { scheduledPrioritySources: runtime.scheduledPrioritySources }
        : {}),
      ...runtime.observer,
      ...(runtime.launcherModRequestLimit === undefined
        ? {}
        : { launcherModRequestLimit: runtime.launcherModRequestLimit }),
      ...(runtime.reciprocalModRequestLimit === undefined
        ? {}
        : { reciprocalModRequestLimit: runtime.reciprocalModRequestLimit }),
      ...(runtime.repositoryPopularityRequestLimit === undefined
        ? {}
        : { repositoryPopularityRequestLimit: runtime.repositoryPopularityRequestLimit }),
      ...(runtime.readmeModRequestLimit === undefined
        ? {}
        : { readmeModRequestLimit: runtime.readmeModRequestLimit }),
      ...(runtime.modProviderRegistryFetch
        ? { modProviderRegistryFetch: runtime.modProviderRegistryFetch }
        : {}),
      ...(runtime.gameBananaFetch ? { gameBananaFetch: runtime.gameBananaFetch } : {}),
      ...(runtime.quiverFetch ? { quiverFetch: runtime.quiverFetch } : {}),
      githubScope,
      policyIdentity: coreIdentity.sha256,
      definitionHash: (portId) => definitionHashes.get(portId) ?? "",
      ...(observationToken === undefined ? {} : { token: observationToken }),
      withSourceLock: (sourceConfig, operation) =>
        withCheckpointLock(path.join(directory(sourceConfig), "checkpoint.json"), operation),
      load: async (sourceConfig) => {
        const value = decodeStoredObserverCheckpoint(
          await boundedJson(
            path.join(directory(sourceConfig), "checkpoint.json"),
            32 * 1024 * 1024,
            true,
          ),
          operationDeadline,
          now,
        );
        sourcePositions.set(observationHash(sourceConfig), acceptedObservationPosition(value));
        return value;
      },
      save: async (sourceConfig, checkpoint) => {
        const key = observationHash(sourceConfig),
          before = sourcePositions.get(key);
        await atomicJson(path.join(directory(sourceConfig), "checkpoint.json"), checkpoint);
        if (acceptedObservationAdvanced(before, acceptedObservationPosition(checkpoint)))
          acceptedProgress = true;
        sourcePositions.set(key, acceptedObservationPosition(checkpoint));
      },
      commit: async (contents) => {
        await atomicJsonText(statePath, contents);
        controllerProgressWrites++;
      },
      repositoryId: async (source, transport) => {
        const equivalent = observedHealthRepositoryIdentity(health, source.repository);
        if (equivalent !== null) return equivalent;
        transport.admitRequest();
        try {
          const response = await repositoryMetadata(source.repository);
          transport.observeResponse(
            new Response(null, { headers: Object.fromEntries(response.headers) }),
          );
          transport.consumeResponseBytes(response.bodyBytes ?? null);
          if (response.bodyBytes === undefined || response.bodyBytes > config.budget.response_bytes)
            throw new ObservationFailure(
              "budget",
              "Repository identity metadata exceeds its bounded response envelope",
            );
          if (
            response.status !== 200 ||
            !isRecord(response.body) ||
            !Number.isSafeInteger(response.body.id) ||
            Number(response.body.id) <= 0 ||
            !githubRepositoryMatches(response.body.full_name, source.repository) ||
            typeof response.body.archived !== "boolean"
          )
            throw new ObservationFailure(
              "repository-identity",
              "Primary provider metadata did not establish the exact declared repository",
            );
          return Number(response.body.id);
        } catch (error) {
          if (error instanceof GitHubApiError) transport.consumeResponseBytes(error.responseBytes);
          if (
            runtime.observer?.signal?.aborted ||
            (error instanceof GitHubApiError && error.code === "cancelled")
          )
            throw new ObservationFailure(
              "cancelled",
              "Repository identity lookup cancelled; retain existing observations",
            );
          if (error instanceof GitHubApiError && error.code === "rate_limited")
            throw new ObservationFailure(
              "rate-limit",
              "Repository identity lookup is provider-deferred",
              error.rateLimit?.resetAt ?? null,
            );
          if (error instanceof GitHubApiError)
            throw new ObservationFailure(
              error.status === 404
                ? "repository-unavailable"
                : error.status === 401 || error.status === 403
                  ? "authentication-or-access"
                  : "provider-transport",
              error.status === null
                ? "Primary repository identity transport is unavailable; retry a bounded fresh lookup without changing the retained source."
                : `Primary repository identity returned HTTP ${error.status}; preserve the declared source and reconcile its current primary-provider availability.`,
              error.status === 404
                ? new Date(now() + config.cadence_hours * 3600_000).toISOString()
                : null,
            );
          throw error;
        }
      },
      observeN64Runtime: true,
      readN64BuildStepLog: async (repository, job, step, account) => {
        const deadline = Math.min(githubScope.deadline, performance.now() + 20_000);
        stepLogCredential ??= localDeveloperCredential({ deadline });
        try {
          return await downloadGitHubWorkflowStepLog(
            "repos/" + repository + "/actions/jobs/" + job + "/steps/" + step + "/logs",
            {
              credential: stepLogCredential,
              deadline,
              maxBytes: Math.min(512 * 1024, config.budget.response_bytes),
              ...(runtime.observer?.signal ? { signal: runtime.observer.signal } : {}),
              lookup: {
                reserve() {
                  account.admitRequest();
                  return {
                    consumeBytes: (bytes) => account.consumeResponseBytes(bytes),
                    settle(attempt) {
                      if (attempt.dispatched)
                        account.observeResponse(new Response(null, { headers: attempt.headers }));
                    },
                  };
                },
              },
            },
            (bytes) => account.consumeResponseBytes(bytes),
          );
        } catch (error) {
          if (error instanceof GitHubApiError && error.code === "rate_limited")
            throw observerGitHubRateLimit(error, now());
          throw error;
        }
      },
      ...(runtime.observeFirstPartyModLinks
        ? {
            ...(observationToken && launcherRootToken === observationToken
              ? {
                  prepareLauncherModReads: async (
                    repositories: Parameters<typeof launcherRootQuery>[0],
                    account: Pick<
                      Required<ObserveOptions>,
                      "admitRequest" | "consumeResponseBytes"
                    > & {
                      settleRequest: (points: number | null) => void;
                      availableBytes: number;
                      timeoutMs: number;
                    },
                  ) => {
                    const quota = launcherRootAvailability.rate;
                    if (
                      launcherRootAvailability.unavailable ||
                      account.availableBytes < 4096 ||
                      (githubScope.deferral.primary.get("graphql") ?? 0) > Date.now() ||
                      (quota?.limit != null &&
                        quota.remaining != null &&
                        quota.remaining <= Math.max(1, Math.ceil(quota.limit * 0.05)) &&
                        Date.parse(quota.resetAt ?? "") > now())
                    )
                      return;
                    const sample = repositories.slice(0, launcherRootBatchSize);
                    const launcherRootClient = createGitHubClient({
                      credential: { kind: "explicit", token: observationToken },
                      deadline: Math.min(
                        githubScope.deadline,
                        performance.now() + account.timeoutMs,
                      ),
                      maxBytes: Math.min(
                        256 * 1024,
                        config.budget.response_bytes,
                        account.availableBytes,
                      ),
                      deferral: githubScope.deferral,
                      ...(runtime.observer?.signal ? { signal: runtime.observer.signal } : {}),
                      allowRequest: (method, url) =>
                        method === "POST" && url.href === "https://api.github.com/graphql",
                    });
                    let accountingFailure: ObservationFailure | undefined;
                    try {
                      const response = await (
                        await launcherRootClient
                      ).request({
                        method: "POST",
                        url: "https://api.github.com/graphql",
                        data: { query: launcherRootQuery(sample) },
                        request: {
                          portcove: {
                            replay: "pure-query",
                            attempts: 0,
                            maxAttempts: 1,
                            reserve: () => {
                              account.admitRequest();
                              return {
                                consumeBytes: (bytes: number) => {
                                  try {
                                    account.consumeResponseBytes(bytes);
                                  } catch (error) {
                                    if (error instanceof ObservationFailure)
                                      accountingFailure = error;
                                    throw error;
                                  }
                                },
                                settle: ({ dispatched, rate }: GitHubAttemptObservation) => {
                                  if (dispatched) account.settleRequest(rate?.cost ?? null);
                                  if (rate?.resource === "graphql")
                                    launcherRootAvailability.rate = rate;
                                },
                              };
                            },
                          },
                        },
                      });
                      const envelope: unknown = response.data;
                      if (response.status === 200 && isRecord(envelope) && !envelope.errors) {
                        launcherRoots = verifiedLauncherRootReads(sample, envelope.data);
                        return new Set(
                          sample
                            .filter(({ id }) => launcherRoots.has(`repositories/${id}`))
                            .map(({ id }) => id),
                        );
                      }
                    } catch (error) {
                      // GraphQL and REST have separate primary limits. The
                      // shared client still applies any secondary deferral.
                      if (accountingFailure) throw accountingFailure;
                      if (!(error instanceof GitHubApiError)) throw error;
                      if (
                        error.code === "rate_limited" &&
                        githubScope.deferral.secondary > Date.now()
                      ) {
                        const retryAt = boundedProviderRetryTime(
                          Date.now(),
                          githubScope.deferral.secondary,
                        );
                        throw new ObservationFailure(
                          "rate-limit",
                          "GitHub secondary quota defers the shared observer",
                          retryAt === null ? undefined : new Date(retryAt).toISOString(),
                        );
                      }
                      if (error.status === 401 || error.status === 403)
                        launcherRootAvailability.unavailable = true;
                    }
                  },
                }
              : {}),
            observeLauncherMods: (repository, account) =>
              observeLauncherModPortals(
                repository,
                readBoundModMetadata(repository.slug, account, true),
              ),
            observeReciprocalMods: (subject, account) =>
              observeReciprocalThunderstoreDocument(
                { id: subject.repository_id, slug: subject.slug },
                subject.document,
                subject.community,
                readBoundModMetadata(subject.slug, account),
              ),
            readmeProjectId: async (slug, account) => {
              const metadata = await readBoundModMetadata(
                slug,
                account,
                false,
                readmeModMetadata,
              )(`repos/${slug}`);
              if (metadata.status !== "observed" && metadata.reason !== "provider-not-found")
                throw new ObservationFailure(
                  "provider-transport",
                  "Could not verify the README project repository",
                );
              return readmeProjectIdentity(metadata.body, slug);
            },
            observeReadmeMods: (subject, account) =>
              observeReadmeModSources(
                { id: subject.repository_id, slug: subject.slug },
                readBoundModMetadata(subject.slug, account, false, readmeModMetadata),
              ),
            observeGitlabReadmeProject: (project, pinnedId, account) =>
              observeGitlabReadmeProject(project, pinnedId, account, {
                deadline: operationDeadline,
                now,
                ...(runtime.providerFetch ? { fetch: runtime.providerFetch } : {}),
                ...(runtime.observer?.signal ? { signal: runtime.observer.signal } : {}),
              }),
          }
        : {}),
      ...(popularityMetadata
        ? {
            // One verified GraphQL read for many projects. It shares the
            // launcher root query's GraphQL quota view. Projects without a
            // verified result stay due for their ordinary REST read below.
            ...(runtime.batchRepositoryPopularity &&
            observationToken &&
            launcherRootToken === observationToken
              ? {
                  observeRepositoryPopularityBatch: async (subjects, account) => {
                    const quota = launcherRootAvailability.rate;
                    if (launcherRootAvailability.unavailable)
                      return { unavailable: "shared-provider-unavailable" };
                    if (
                      (githubScope.deferral.primary.get("graphql") ?? 0) > Date.now() ||
                      (quota?.limit != null &&
                        quota.remaining != null &&
                        quota.remaining <= Math.max(1, Math.ceil(quota.limit * 0.05)) &&
                        Date.parse(quota.resetAt ?? "") > now())
                    )
                      return { unavailable: "shared-quota-reserve" };
                    // A slow batch must not consume the release lanes' time.
                    const batchDeadline = Math.min(githubScope.deadline, performance.now() + 5000);
                    const client = await createGitHubClient({
                      credential: { kind: "explicit", token: observationToken },
                      deadline: batchDeadline,
                      maxBytes: Math.min(256 * 1024, config.budget.response_bytes),
                      deferral: githubScope.deferral,
                      ...(runtime.observer?.signal ? { signal: runtime.observer.signal } : {}),
                      allowRequest: (method, url) =>
                        method === "POST" && url.href === "https://api.github.com/graphql",
                    });
                    let accountingFailure: ObservationFailure | undefined;
                    let partialReads:
                      | ReturnType<typeof verifiedRepositoryPopularityReads>
                      | undefined;
                    try {
                      const response = await client.request({
                        method: "POST",
                        url: "https://api.github.com/graphql",
                        data: { query: repositoryPopularityQuery(subjects) },
                        request: {
                          portcove: {
                            replay: "pure-query",
                            attempts: 0,
                            maxAttempts: 1,
                            retainResponse: ({
                              status,
                              data,
                            }: {
                              status: number;
                              data: unknown;
                            }) => {
                              if (status === 200 && isRecord(data) && Array.isArray(data.errors))
                                partialReads = verifiedRepositoryPopularityReads(
                                  subjects,
                                  data.data,
                                );
                              return Promise.resolve();
                            },
                            reserve: () => {
                              account.admitRequest();
                              return {
                                consumeBytes: (bytes: number) => {
                                  try {
                                    account.consumeResponseBytes(bytes);
                                  } catch (error) {
                                    if (error instanceof ObservationFailure)
                                      accountingFailure = error;
                                    throw error;
                                  }
                                },
                                settle: ({ rate }: GitHubAttemptObservation) => {
                                  if (rate?.resource === "graphql")
                                    launcherRootAvailability.rate = rate;
                                },
                              };
                            },
                          },
                        },
                      });
                      const envelope: unknown = response.data;
                      // Partial GraphQL errors (for example one missing
                      // repository) still verify every answered alias; an
                      // error that answered nothing stops batching this run.
                      if (response.status !== 200 || !isRecord(envelope))
                        return { unavailable: "invalid-response" };
                      const reads = verifiedRepositoryPopularityReads(subjects, envelope.data);
                      if (envelope.errors !== undefined && reads.size === 0)
                        return { unavailable: "no-verified-aliases" };
                      return { reads };
                    } catch (error) {
                      if (accountingFailure) throw accountingFailure;
                      if (!(error instanceof GitHubApiError)) throw error;
                      // The shared client reports HTTP 200 GraphQL errors after retaining
                      // the bounded response. Commit only independently verified aliases
                      // from a timely response without a rate-limit error.
                      if (
                        error.code === "graphql_error" &&
                        error.status === 200 &&
                        partialReads?.size &&
                        !runtime.observer?.signal?.aborted &&
                        performance.now() < batchDeadline
                      )
                        return { reads: partialReads };
                      if (
                        error.code === "rate_limited" &&
                        githubScope.deferral.secondary > Date.now()
                      ) {
                        const retryAt = boundedProviderRetryTime(
                          Date.now(),
                          githubScope.deferral.secondary,
                        );
                        throw new ObservationFailure(
                          "rate-limit",
                          "GitHub secondary quota defers the shared observer",
                          retryAt === null ? undefined : new Date(retryAt).toISOString(),
                        );
                      }
                      if (error.status === 401 || error.status === 403)
                        launcherRootAvailability.unavailable = true;
                      return { unavailable: error.code };
                    }
                  },
                }
              : {}),
            observeRepositoryPopularity: async (subject, etag, pinnedId, account) => {
              const read: PopularityRead = async (endpoint, validator) => {
                account.admitRequest();
                try {
                  const response = await popularityMetadata(subject.slug, endpoint, validator);
                  account.observeResponse(
                    new Response(null, { headers: Object.fromEntries(response.headers) }),
                  );
                  account.consumeResponseBytes(response.bodyBytes ?? null);
                  if (response.status === 304) return { status: "not-modified" };
                  if (response.status === 301 || response.status === 302) return "moved";
                  if (response.status !== 200)
                    return { status: "unavailable", reason: "provider-response-unavailable" };
                  const header = response.headers.get("etag");
                  return {
                    status: "observed",
                    etag: typeof header === "string" ? header : null,
                    body: response.body,
                  };
                } catch (error) {
                  if (!(error instanceof GitHubApiError)) throw error;
                  account.consumeResponseBytes(error.responseBytes);
                  if (error.code === "rate_limited") throw observerGitHubRateLimit(error, now());
                  if (error.code === "cancelled")
                    throw new ObservationFailure(
                      "cancelled",
                      "Repository popularity read cancelled",
                    );
                  if (error.status === 301 || error.status === 302) return "moved";
                  return {
                    status: "unavailable",
                    reason: error.status === 404 ? "provider-not-found" : "provider-transport",
                  };
                }
              };
              const first = await read(undefined, etag);
              if (first !== "moved") return first;
              // GitHub redirects a renamed or transferred repository. Only the pinned
              // numeric identity may answer; an unpinned path stays unavailable.
              if (pinnedId === null) return { status: "unavailable", reason: "provider-redirect" };
              const moved = await read(`/repositories/${pinnedId}`, etag);
              return moved === "moved"
                ? { status: "unavailable", reason: "provider-redirect" }
                : moved;
            },
          }
        : {}),
      readOriginalRecognition: async (repository, endpoint, account) => {
        account.admitRequest();
        try {
          const response = await githubMetadata(repository, endpoint);
          account.observeResponse(
            new Response(null, { headers: Object.fromEntries(response.headers) }),
          );
          account.consumeResponseBytes(response.bodyBytes ?? null);
          if (
            response.status !== 200 ||
            response.bodyBytes === undefined ||
            response.bodyBytes > config.budget.response_bytes
          )
            throw new ObservationFailure(
              "original-source-unavailable",
              "Exact original recognition metadata is unavailable",
            );
          return response.body;
        } catch (error) {
          if (error instanceof GitHubApiError) {
            const deferred =
              error.code === "rate_limited" ? observerGitHubRateLimit(error, now()) : null;
            try {
              account.consumeResponseBytes(error.responseBytes);
            } catch (chargeError) {
              if (
                !(
                  deferred &&
                  chargeError instanceof ObservationFailure &&
                  chargeError.rule === "budget"
                )
              )
                throw chargeError;
            }
            if (deferred) throw deferred;
          }
          throw error;
        }
      },
      ...(runtime.providerFetch ? { providerFetch: runtime.providerFetch } : {}),
      projectProvider: async (portId, observation) => {
        await assertCoreEntry();
        const report = await (runtime.projectProvider ?? projectProviderObservation)(
          cli,
          portId,
          path.dirname(statePath),
          observation,
          { deadline: operationDeadline, now },
        );
        await assertCoreEntry();
        return report;
      },
      exportProvider: async (source, observations, policies, failure) => {
        const filename = path.join(handoffDirectory, `${source.key}.json`);
        const report = {
          format: 2,
          authority: "provider-observation-only",
          provider: source.provider,
          execution: {
            kind: process.env.GITHUB_EVENT_NAME ?? "local",
            source_commit: process.env.GITHUB_SHA ?? null,
            run_id: process.env.GITHUB_RUN_ID ?? null,
            run_attempt: process.env.GITHUB_RUN_ATTEMPT ?? null,
          },
          source_port_ids: source.ports.map((p) => p.id),
          observations,
          // Release text stays in the checkpoint's projections, never in the handoff.
          catalog_policies: policies.map(withoutListingReleaseText),
          descriptive_listing_candidates: listingUpdatesForReport(
            policies,
            failure ?? {},
            new Date(now()).toISOString(),
            source,
          ),
          descriptive_listing_preimages: Object.fromEntries(
            source.ports.flatMap((consumer) =>
              consumer.listing
                ? [[consumer.id, observationHash(consumer.listing.upstream_observation ?? null)]]
                : [],
            ),
          ),
          descriptive_candidate_scope:
            "Unaccepted descriptive corrections only; existing protected acceptance and signed listing delivery are required. No managed eligibility is granted.",
          catalog_policies_scope: failure
            ? "retained-historical-projections"
            : "complete-current-Core-projections",
          unassessed_current_port_ids: failure ? source.ports.map((port) => port.id) : [],
          ...(failure ?? {}),
          artifact_bytes_verified: false,
          catalog_admission_assessed: false,
          player_update_eligibility_assessed: false,
          protected_publication: "not-authorized",
        };
        const bytes = Buffer.byteLength(JSON.stringify(report));
        if (bytes > sourceHandoffByteLimit)
          throw new ObservationFailure(
            "handoff-size",
            "Provider source handoff exceeds the physical byte envelope; complete checkpoint retained",
          );
        if (artifactBytes - (artifactSizes.get(filename) ?? 0) + bytes > handoffByteLimit) {
          handoffExhausted = true;
          throw new ObservationFailure(
            "budget",
            "Provider handoff envelope exhausted; completed source retained for continuation",
          );
        }
        await atomicJson(filename, report);
        artifactBytes += bytes - (artifactSizes.get(filename) ?? 0);
        artifactSizes.set(filename, bytes);
        handoff.bytes = artifactBytes;
      },
      project: async (portId, repositoryId, observation) => {
        await assertCoreEntry();
        const policy = await (runtime.project ?? projectObservation)(
          cli,
          {
            ...config,
            port_id: portId,
            repository_id: repositoryId,
            repository: observation.facts.repository.full_name,
          },
          path.dirname(statePath),
          observation,
          { deadline: operationDeadline, now },
        );
        await assertCoreEntry();
        return policy;
      },
      export: async (source, sourceConfig, observation, policies) => {
        const configured =
          sourceConfig.port_id === config.port_id &&
          sourceConfig.repository === config.repository &&
          sourceConfig.repository_id === config.repository_id;
        const filename = path.join(handoffDirectory, `${observationHash(sourceConfig)}.json`);
        // Only the configured report carries the full list of unmonitored ports.
        const { unmonitored_port_ids: _inventory, ...sourceReport } = observation.report;
        const report = {
          ...sourceReport,
          execution: {
            kind: process.env.GITHUB_EVENT_NAME ?? "local",
            source_commit: process.env.GITHUB_SHA ?? null,
            run_id: process.env.GITHUB_RUN_ID ?? null,
            run_attempt: process.env.GITHUB_RUN_ATTEMPT ?? null,
          },
          source_port_ids: source.ports.map((port) => port.id),
          // Release text stays in the checkpoint's projections, never in the handoff.
          catalog_policies: policies.map(withoutListingReleaseText),
          descriptive_listing_candidates: listingUpdatesForReport(
            policies,
            observation.report,
            new Date(now()).toISOString(),
            source,
          ),
          descriptive_listing_preimages: Object.fromEntries(
            source.ports.flatMap((consumer) =>
              consumer.listing
                ? [[consumer.id, observationHash(consumer.listing.upstream_observation ?? null)]]
                : [],
            ),
          ),
          descriptive_candidate_scope:
            "Unaccepted descriptive corrections only; existing protected acceptance and signed listing delivery are required. No managed eligibility is granted.",
          unassessed_current_port_ids: observation.report.exception
            ? source.ports.map((port) => port.id)
            : [],
          catalog_policies_scope: observation.report.exception
            ? "last-complete-historical-fallback; current state unknown"
            : "complete-current-consumer-projections; managed eligibility remains Core-only",
        };
        if (configured)
          await atomicJson(path.join(root, "work/upstream-observer-configured/report.json"), {
            ...observation.report,
            execution: report.execution,
          });
        const bytes = Buffer.byteLength(JSON.stringify(report));
        if (bytes > sourceHandoffByteLimit)
          throw new ObservationFailure(
            "handoff-size",
            "A single source handoff exceeds the physical response envelope; retain its complete provider/Core checkpoint. A reviewed framed handoff capability is required before this scope can be exported.",
          );
        if (artifactBytes - (artifactSizes.get(filename) ?? 0) + bytes > handoffByteLimit) {
          handoffExhausted = true;
          throw new ObservationFailure(
            "budget",
            "Catalog handoff byte envelope exhausted; retain source and Core checkpoints for the next automatic batch",
          );
        }
        await atomicJson(filename, report);
        artifactBytes += bytes - (artifactSizes.get(filename) ?? 0);
        artifactSizes.set(filename, bytes);
        handoff.bytes = artifactBytes;
      },
    });
    await atomicJson(statePath, result.checkpoint);
    const cleanupDeferred = await retireObserverConfigurations(
      root,
      statePath,
      result.checkpoint,
      operationDeadline,
      now,
      config,
    );
    let summary: unknown = omitOversizedBindingInputs(
      {
        ...result.report,
        artifact_bytes: artifactBytes,
        artifact_byte_limit: artifactByteLimit,
        cleanup_deferred_configurations: cleanupDeferred,
      },
      summaryByteLimit,
    );
    if (Buffer.byteLength(JSON.stringify(summary)) > summaryByteLimit)
      summary = {
        format: 1,
        authority: "catalog-upstream-observation-only",
        generated_at: result.report.generated_at,
        coverage:
          "partial diagnostic export; complete operation scope remains in the runtime checkpoint and reviewed catalog",
        checkpoint_sha256: observationHash(result.checkpoint),
        total_sources: result.report.total_sources,
        attempted_sources: result.report.attempted_source_keys.length,
        completed_sources: result.report.completed_source_keys.length,
        pending_sources: result.report.pending_source_keys.length,
        held_ports: result.report.held.length,
        failure_events: result.report.failures.length,
        requests: result.report.requests,
        uncharged_conditional_requests: result.report.uncharged_conditional_requests ?? 0,
        artifact_bytes: artifactBytes,
        artifact_byte_limit: artifactByteLimit,
        global_eligibility: "not-assessed",
        protected_publication: "not-authorized",
      };
    await atomicJson(path.join(handoffDirectory, "summary.json"), summary);
    (runtime.log ?? console.log)(JSON.stringify(summary));
    const readme = result.report.readme_mod_sources;
    return {
      ...result,
      summary,
      handoff_directory: handoffDirectory,
      handoff_exhausted: handoffExhausted,
      controller_progress_writes: controllerProgressWrites,
      made_progress:
        acceptedProgress ||
        (result.report.launcher_mod_sources?.attempted ?? 0) > 0 ||
        (result.report.reciprocal_mod_sources?.attempted ?? 0) > 0 ||
        (!!readme &&
          readme.observed + readme.held + readme.unavailable + readme.identity_bound > 0) ||
        catalogPositionAdvanced(beforePosition, catalogProgressPosition(result.checkpoint)),
    };
  });
}

/** Use only a positively bounded caller opportunity; retain the same per-operation config. */
export async function runCatalogOpportunity(
  args: string[],
  runtime: NonNullable<Parameters<typeof runCatalogUpstreams>[1]> & {
    deadline: number;
    /** Fixture override of the trigger's hosted request ceiling. */
    requestCeiling?: number;
  },
) {
  const root = runtime.root ?? defaultRoot,
    now = runtime.now ?? Date.now;
  if (args.length !== 2 || args[0] !== "--cli" || !args[1])
    throw new Error("An exact reviewed Core inspector is required");
  const fixedArgs = [...args],
    cli = path.resolve(args[1]);
  if (
    !Number.isFinite(runtime.deadline) ||
    runtime.deadline <= now() ||
    runtime.deadline - now() > hostedOpportunityMs
  )
    throw new ObservationFailure(
      "budget",
      "Hosted observation opportunity is unavailable or exceeds its existing job boundary",
    );
  const inputs = async () => {
    const values = await Promise.all([
      readBoundedEvidenceFile(path.join(root, "release/upstream-observer.json"), 16384),
      readBoundedEvidenceFile(
        path.join(root, "crates/portcove-core/catalog/catalog.json"),
        16 * 1024 * 1024,
      ),
      readBoundedEvidenceFile(
        path.join(root, "crates/portcove-core/catalog/listings.json"),
        listingDirectoryTextMaximum,
      ),
    ]);
    const hash = createHash("sha256");
    for (const value of values) hash.update(value.bytes);
    return hash.digest("hex");
  };
  const identity = await inputs(),
    entry = await lstat(cli, { bigint: true });
  const assertInputs = async () => {
    const current = await lstat(cli, { bigint: true });
    if (
      !entry.isFile() ||
      entry.isSymbolicLink() ||
      !current.isFile() ||
      current.isSymbolicLink() ||
      (["dev", "ino", "size", "mtimeNs", "ctimeNs"] as const).some(
        (key) => entry[key] !== current[key],
      ) ||
      (await inputs()) !== identity
    )
      throw new ObservationFailure(
        "operation-input-changed",
        "Catalog, configuration or Core object changed between bounded batches; preserved progress cannot authorize another scope",
      );
  };
  const config = validateObserverConfig(
    await boundedJson(path.join(root, "release/upstream-observer.json"), 16384),
  );
  const githubScope = runtime.observer?.githubScope ?? {
    deadline: performance.now() + Math.max(0, runtime.deadline - now()),
    failedReads: new Map<string, import("./github-client.mts").GitHubRequestPolicy>(),
    deferral: { primary: new Map<string, number>(), secondary: 0 },
  };
  const observationToken = runtime.observer?.token ?? process.env.GITHUB_TOKEN;
  const repositoryMetadata =
    runtime.repositoryMetadata ??
    repositoryMetadataReader(
      config.budget.response_bytes,
      githubScope,
      observationToken,
      runtime.observer?.signal,
    );
  // Fixtures that stub repository metadata must also stub stars explicitly;
  // the live reader is used only with live repository metadata.
  // Separate request-policy state from the release identity reader above.
  const repositoryPopularityMetadata =
    runtime.repositoryPopularityMetadata ??
    (runtime.repositoryMetadata
      ? undefined
      : repositoryMetadataReader(
          config.budget.response_bytes,
          githubScope,
          observationToken,
          runtime.observer?.signal,
        ));
  const handoff = {
    directory: path.join(root, "work/upstream-observer-handoff", randomUUID()),
    sizes: new Map<string, number>(),
    bytes: 0,
  };
  await mkdir(handoff.directory, { recursive: true });
  if (process.env.GITHUB_OUTPUT) {
    if (/[\r\n]/u.test(handoff.directory)) throw new Error("Invalid handoff output path");
    await appendFile(process.env.GITHUB_OUTPUT, `catalog_handoff_directory=${handoff.directory}\n`);
  }
  try {
    const { modProviderRegistryFetch, gameBananaFetch, quiverFetch, ...batchRuntime } = runtime;
    let prioritizeConfigured = true;
    let offlinePolicyCompleted = 0;
    const maxRequests =
      runtime.requestCeiling ?? hostedRequestCeiling(process.env.GITHUB_EVENT_NAME);
    let launcherRequestsRemaining = hostedLauncherModRequestLimit(maxRequests);
    let reciprocalRequestsRemaining = Math.min(maxRequests, 12);
    let readmeRequestsRemaining = hostedReadmeModRequestLimit(maxRequests);
    let popularityRequestsRemaining = hostedRepositoryPopularityRequestLimit(maxRequests);
    const launcherRootAvailability: LauncherRootAvailability = {};
    const result = await continueCatalogBatches(
      async (excluded, requestLimit) => {
        await assertInputs();
        const batch = await runCatalogUpstreams(fixedArgs, {
          ...batchRuntime,
          launcherRootAvailability,
          // One registry request per hosted opportunity, including partial responses.
          ...(prioritizeConfigured && modProviderRegistryFetch ? { modProviderRegistryFetch } : {}),
          ...(prioritizeConfigured && gameBananaFetch ? { gameBananaFetch } : {}),
          ...(prioritizeConfigured && quiverFetch ? { quiverFetch } : {}),
          launcherModRequestLimit: Math.min(
            launcherRequestsRemaining,
            hostedLauncherModRequestLimit(config.budget.requests),
          ),
          reciprocalModRequestLimit: Math.min(reciprocalRequestsRemaining, requestLimit),
          readmeModRequestLimit: Math.min(readmeRequestsRemaining, requestLimit),
          repositoryPopularityRequestLimit: Math.min(popularityRequestsRemaining, requestLimit),
          observer: {
            ...runtime.observer,
            githubScope,
            ...(observationToken === undefined ? {} : { token: observationToken }),
          },
          repositoryMetadata,
          ...(repositoryPopularityMetadata ? { repositoryPopularityMetadata } : {}),
          handoff,
          excludedSources: excluded,
          requestLimit,
          offlinePolicyOnly: requestLimit === 0,
          rotateStaleSources: true,
          prioritizeConfigured,
          handoffByteLimit: hostedHandoffByteLimit,
          log: () => {},
        });
        await assertInputs();
        prioritizeConfigured = false;
        return batch;
      },
      {
        deadline: runtime.deadline,
        maxRequests,
        finishOffline: true,
        now,
        ...(runtime.observer?.signal ? { signal: runtime.observer.signal } : {}),
        onBatch: (batch, allowance) => {
          const offlinePolicyOnly = allowance === 0;
          if (offlinePolicyOnly) offlinePolicyCompleted = batch.report.completed_source_keys.length;
          for (const failure of batch.report.failures) {
            const evidence = JSON.stringify({
              format: 1,
              kind: "catalog-observation-batch-failure",
              failure,
            });
            if (Buffer.byteLength(evidence) > config.budget.response_bytes)
              throw new ObservationFailure(
                "handoff-size",
                "An individual failure diagnostic exceeds the response envelope; checkpoint and original provider failure remain held",
              );
            (runtime.log ?? console.log)(evidence);
          }
          launcherRequestsRemaining -= batch.report.launcher_mod_sources?.requests ?? 0;
          reciprocalRequestsRemaining -= batch.report.reciprocal_mod_sources?.requests ?? 0;
          popularityRequestsRemaining = batch.report.repository_popularity?.capacity_blocked
            ? 0
            : popularityRequestsRemaining - (batch.report.repository_popularity?.requests ?? 0);
          if (batch.report.readme_mod_sources?.capacity_blocked) {
            readmeRequestsRemaining = 0;
          } else {
            readmeRequestsRemaining -= batch.report.readme_mod_sources?.requests ?? 0;
          }
          (runtime.log ?? console.log)(
            JSON.stringify({
              format: 1,
              kind: "catalog-observation-batch",
              offline_policy_only: offlinePolicyOnly,
              gamebanana_sections: batch.report.gamebanana_sections,
              quiver_mod_sources: batch.report.quiver_mod_sources,
              launcher_mod_sources: batch.report.launcher_mod_sources,
              reciprocal_mod_sources: batch.report.reciprocal_mod_sources,
              readme_mod_sources: batch.report.readme_mod_sources,
              repository_popularity: batch.report.repository_popularity,
              requests: batch.report.requests,
              uncharged_conditional_requests: batch.report.uncharged_conditional_requests ?? 0,
              response_bytes: batch.report.response_bytes_charged,
              completed: batch.report.completed_source_keys.length,
              pending: batch.report.pending_source_keys.length,
              controller_progress_writes: batch.controller_progress_writes,
              made_progress: batch.made_progress,
              handoff_exhausted: batch.handoff_exhausted,
            }),
          );
        },
      },
    );
    // Report the envelope the batches actually enforced, not a recomputed value.
    const batchSummary: unknown = result.summary;
    const artifactByteLimit =
      typeof batchSummary === "object" &&
      batchSummary !== null &&
      "artifact_byte_limit" in batchSummary &&
      typeof batchSummary.artifact_byte_limit === "number"
        ? batchSummary.artifact_byte_limit
        : null;
    let summary: unknown = omitOversizedBindingInputs(
      {
        ...result.report,
        bounded_batches: result.batches,
        offline_policy_completed_sources: offlinePolicyCompleted,
        artifact_bytes: handoff.bytes,
        artifact_byte_limit: artifactByteLimit,
      },
      config.budget.response_bytes,
    );
    if (Buffer.byteLength(JSON.stringify(summary)) > config.budget.response_bytes)
      summary = {
        format: 1,
        authority: "catalog-upstream-observation-only",
        coverage:
          "partial diagnostic export; full obligations remain in current checkpoint and catalog",
        checkpoint_sha256: observationHash(result.checkpoint),
        ...(result.report.gamebanana_sections
          ? { gamebanana_sections: result.report.gamebanana_sections }
          : {}),
        ...(result.report.quiver_mod_sources
          ? { quiver_mod_sources: result.report.quiver_mod_sources }
          : {}),
        bounded_batches: result.batches,
        offline_policy_completed_sources: offlinePolicyCompleted,
        total_sources: result.report.total_sources,
        pending_sources: result.report.pending_source_keys.length,
        failure_events: result.report.failures.length,
        requests: result.report.requests,
        uncharged_conditional_requests: result.report.uncharged_conditional_requests ?? 0,
        response_bytes: result.report.response_bytes_charged,
        artifact_bytes: handoff.bytes,
        global_eligibility: "not-assessed",
        protected_publication: "not-authorized",
      };
    await atomicJson(path.join(handoff.directory, "summary.json"), summary);
    (runtime.log ?? console.log)(JSON.stringify(summary));
    return { ...result, summary };
  } catch (error) {
    // Keep completed source files even if a later batch cannot start or finish.
    const summary = {
      format: 1,
      authority: "catalog-upstream-observation-only",
      coverage: "partial; operation failed and prior source files/checkpoints remain evidence only",
      failure: error instanceof Error ? error.message.slice(0, 2048) : "Unknown operation failure",
      artifact_bytes: handoff.bytes,
      global_eligibility: "not-assessed",
      protected_publication: "not-authorized",
    };
    await atomicJson(path.join(handoff.directory, "summary.json"), summary);
    throw error;
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const deadline = process.env.PORTCOVE_OBSERVER_OPPORTUNITY_DEADLINE_UTC;
    const scheduledPrioritySource =
      // Gap-filling push runs stand in for skipped schedules (#4779).
      ["schedule", "push"].includes(process.env.GITHUB_EVENT_NAME ?? "")
        ? process.env.PORTCOVE_OBSERVER_SCHEDULED_PRIORITY_SOURCE
        : undefined;
    if (scheduledPrioritySource !== undefined && !/^[a-f0-9]{64}$/u.test(scheduledPrioritySource))
      throw new Error("Scheduled observer priority requires an exact catalog source key");
    const scheduledPrioritySources = new Set(
      scheduledPrioritySource ? [scheduledPrioritySource] : [],
    );
    // Keep the existing Chameleon appointment and give the reviewed OpenTyrian
    // repeat-acquisition scope the same bounded first-batch opportunity.
    if (
      scheduledPrioritySource === "df91a1c7d9af20e76a6ff5dda131dcd6d7d70c601361ebbfbee37a9a292618cd"
    )
      scheduledPrioritySources.add(
        "b30c38d5129509990b6c041ff0113326a2eacb011c8a0aca4d98de9a462ae1d8",
      );
    const result =
      deadline === undefined
        ? await runCatalogUpstreams(process.argv.slice(2), { modProviderRegistryFetch: fetch })
        : await runCatalogOpportunity(process.argv.slice(2), {
            deadline: Date.parse(deadline),
            scheduledPrioritySources,
            modProviderRegistryFetch: fetch,
            gameBananaFetch: fetch,
            quiverFetch: fetch,
            observeFirstPartyModLinks: true,
            batchRepositoryPopularity: true,
          });
    if (process.env.GITHUB_OUTPUT && deadline === undefined) {
      if (/[\r\n]/u.test(result.handoff_directory)) throw new Error("Invalid artifact output path");
      await appendFile(
        process.env.GITHUB_OUTPUT,
        `catalog_handoff_directory=${result.handoff_directory}\n`,
      );
    }
    if (result.notify_exception) process.exitCode = 1;
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 1;
  }
}
