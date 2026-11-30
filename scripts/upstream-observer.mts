import type {
  createGitHubClient,
  GitHubRequestPolicy,
  GitHubDeferralState,
  GitHubAttemptObservation,
} from "./github-client.mts";
import { GitHubApiError } from "./github-operation.mts";
import { orderedJsonSha256 as observationHash } from "./json-values.mts";
import { bodyFirstLine } from "./release-text.mts";
import { isRecord } from "./runtime-values.mts";

/** Existing observer metadata contracts retain exact received bytes through the SDK. */
export async function readObserverMetadata(
  sdk: Awaited<ReturnType<typeof createGitHubClient>>,
  endpoint: string,
  policy: GitHubRequestPolicy = { replay: "once", attempts: 0 },
  headers: Record<string, string> = {},
) {
  const evidence: { attempt?: GitHubAttemptObservation } = {};
  const previousObserve = policy.observe;
  policy.observe = (attempt) => {
    evidence.attempt = attempt;
    previousObserve?.(attempt);
  };
  try {
    const response = await sdk.request({
      method: "GET",
      url: new URL(endpoint, "https://api.github.com/").href,
      headers,
      request: { portcove: policy },
    });
    if (!evidence.attempt)
      throw new GitHubApiError("invalid_response", "Observer response evidence is unavailable");
    return {
      status: response.status,
      headers: new Map(Object.entries(evidence.attempt.headers)),
      body: response.data as unknown,
      bodyBytes: evidence.attempt.bytes,
    };
  } catch (error) {
    if (error instanceof GitHubApiError)
      throw new GitHubApiError(error.code, error.message, {
        status: evidence.attempt?.status ?? error.status,
        responseBytes: evidence.attempt?.bytes ?? error.responseBytes,
        rateLimit: error.rateLimit,
        retryAfter: error.retryAfter,
        requestId: error.requestId,
        responseDate: error.responseDate,
      });
    throw error;
  } finally {
    if (previousObserve) policy.observe = previousObserve;
    else delete policy.observe;
  }
}

export { orderedJsonSha256 as observationHash } from "./json-values.mts";

export interface ObserverBudget {
  requests: number;
  pages_per_collection: number;
  response_bytes: number;
  total_bytes: number;
  duration_ms: number;
  retries: number;
}
export interface ObserverConfig {
  format: number;
  port_id: string;
  repository: string;
  repository_id: number;
  cadence_hours: number;
  stale_after_hours: number;
  budget: ObserverBudget;
  asset_scope?: "core-channel-candidates";
  policy_input_sha256?: string;
  /**
   * Keep the newest releases' own text in the facts (`releaseListFact`):
   * set for a source whose consumers are all descriptive listings, the only
   * ones whose generated registration reads it.
   */
  release_text?: "listing-window";
}
export interface GithubPinScope {
  repository: string;
  repository_id: number;
  archived: boolean;
  release_id: number;
  tag: string;
  release_facts_sha256: string;
  url: string;
  asset_id: number;
  name: string;
  size: number;
  sha256: string;
  asset_facts_sha256: string;
}
export interface GithubSourceArchiveScope {
  repository: string;
  repository_id: number;
  archived: boolean;
  url: string;
  size: number;
  sha256: string;
  commit_sha: string;
  tree_sha: string;
  commit_facts_sha256: string;
}
interface CachedPage {
  etag: string;
  link: string;
  body: unknown;
  sha256: string;
  representation?: "observer-facts-v1" | "observer-facts-v2";
  facts_sha256?: string;
}
export interface ObserverRequestOptions {
  headers: Record<string, string>;
  redirect: "error" | "manual";
  signal: AbortSignal;
}
export type ObserverFetch = (url: string, options: ObserverRequestOptions) => Promise<Response>;
export interface ProviderObservation extends Record<string, unknown> {
  format: number;
  config_sha256: string;
  port_id: string;
  started_at: string;
  completed_at: string;
  validation_started_at?: string | null;
  facts_sha256: string;
  facts: {
    repository: ReturnType<typeof repositoryFact>;
    releases: (ReturnType<typeof releaseListFact> & { assets: ReturnType<typeof assetFact>[] })[];
    checksum_sidecars?: ChecksumText[];
  };
  consumed: { requests: number; response_bytes: number; conditional_hits: number };
  batch_consumed?: ProviderObservation["consumed"];
  interval_semantics?: string;
  coverage?: {
    kind: "channel-candidate-assets";
    complete_release_headers: true;
    asset_release_ids: number[];
  };
  authority: "provider-observation-only";
}
export interface ObservationContinuation {
  format: 1;
  config_sha256: string;
  started_at: string;
  phase: "collect" | "validate" | "restart";
  pages: Record<string, CachedPage>;
  validation_cursor: number;
  last_validated_at: string | null;
  first_validated_at: string | null;
  validation_order_sha256: string | null;
  selected_asset_release_ids?: number[];
  /** Collection inputs from the last complete read that still need current verification. */
  tentative_pages?: string[];
  /** Operation-owned transport progress; never integrity or eligibility authority. */
  asset_redirects?: Record<string, string[]>;
  consumed: { requests: number; response_bytes: number; conditional_hits: number };
}
/** One invocation owns transport allowances across continued source batches. */
export interface ObserverGitHubScope {
  deadline: number;
  failedReads: Map<string, GitHubRequestPolicy>;
  deferral: GitHubDeferralState;
}
export interface ObserveOptions {
  cache?: unknown;
  continuation?: unknown;
  /** Use matching cached pages as input to complete current provider validation. */
  reuseValidatedPages?: boolean;
  onCheckpoint?: (continuation: ObservationContinuation) => void | Promise<void>;
  signal?: AbortSignal;
  selectAssetReleases?: (headers: ProviderObservation) => Promise<readonly number[]>;
  selectChecksumSources?: (observation: ProviderObservation) => Promise<readonly ChecksumSource[]>;
  /** Additional invocation-wide admission; cannot relax configured operation bounds. */
  admitRequest?: () => void;
  observeResponse?: (response: Response) => void;
  consumeResponseBytes?: (bytes: number | null) => void;
  /** Report the operation's measured provider usage even when it cannot checkpoint. */
  onAttemptUsage?: (consumed: ProviderObservation["consumed"]) => void;
  fetch?: ObserverFetch;
  now?: () => number;
  /** Absolute caller boundary may only shorten this operation. */
  deadline?: number;
  sleep?: (milliseconds: number) => Promise<unknown>;
  token?: string;
  githubScope?: ObserverGitHubScope;
}
export interface ChecksumSource {
  release_id: number;
  asset_id: number;
}
interface ChecksumText extends ChecksumSource {
  text: string;
}
function checksumDeliveryUrl(value: unknown): boolean {
  if (typeof value !== "string" || value.length > 8192) return false;
  try {
    const url = new URL(value);
    return (
      url.protocol === "https:" &&
      !url.username &&
      !url.password &&
      !url.port &&
      !url.hash &&
      ["release-assets.githubusercontent.com", "objects.githubusercontent.com"].includes(
        url.hostname,
      )
    );
  } catch {
    return false;
  }
}

/** Read Core's selected integrity dependencies without duplicating its checksum rules. */
export function checksumSourcesFromProjections(projections: readonly unknown[]): ChecksumSource[] {
  const sources = new Map<number, ChecksumSource>();
  for (const projection of projections) {
    if (!isRecord(projection))
      throw new ObservationFailure("core-binding", "Invalid Core projection");
    if (
      Array.isArray(projection.hold_reasons) &&
      projection.hold_reasons.includes("channel-not-offered")
    )
      continue;
    if (projection.checksum_sources === undefined) continue; // older projections remain held
    requireFact(
      Array.isArray(projection.checksum_sources),
      "core-binding",
      "Invalid checksum dependencies",
    );
    for (const source of projection.checksum_sources) {
      requireFact(
        isRecord(source) &&
          Number.isSafeInteger(source.release_id) &&
          Number(source.release_id) > 0 &&
          Number.isSafeInteger(source.asset_id) &&
          Number(source.asset_id) > 0,
        "core-binding",
        "Invalid checksum identity",
      );
      const exact = { release_id: Number(source.release_id), asset_id: Number(source.asset_id) };
      requireFact(
        !sources.has(exact.asset_id) ||
          sources.get(exact.asset_id)!.release_id === exact.release_id,
        "core-binding",
        "Checksum identity appears in distinct releases",
      );
      sources.set(exact.asset_id, exact);
    }
  }
  requireFact(sources.size <= 128, "budget", "Checksum dependency set exceeds its bound");
  return [...sources.values()].sort((a, b) => a.asset_id - b.asset_id);
}

const apiRoot = "https://api.github.com";

export class ObservationFailure extends Error {
  rule: string;
  retryAt: string | null;
  /** Provider HTTP status behind a status failure; distinguishes an outage from a rejection. */
  httpStatus: number | null = null;
  /** Coverage already stated by the producer (for example Core); overrides rule mapping. */
  statedCoverage?: "partial" | "unavailable" | "failed";
  continuation?: ObservationContinuation;
  restartContinuation?: boolean;
  constructor(rule: string, details: string, retryAt: string | null = null) {
    super(details);
    this.rule = rule;
    this.retryAt = retryAt;
  }
}
/** A stop that retained progress (for example a truncated nonterminal page)
 * rather than an integrity failure that shares its rule. */
export function partialObservationFailure(rule: string, details: string) {
  const failure = new ObservationFailure(rule, details);
  failure.statedCoverage = "partial";
  return failure;
}
/** Longest a provider-supplied retry or reset clock may defer a source (#8569). */
export const providerRetryHorizonMs = 24 * 3600_000;
/**
 * Bounded earliest retry time (epoch ms) from a provider's `Retry-After` value
 * (delta seconds or HTTP-date) or a numeric reset clock in epoch ms. Absent,
 * negative, fractional or unparsable values yield null; a time in the past is
 * `now`; a time beyond `providerRetryHorizonMs` is clamped to that horizon.
 */
export function boundedProviderRetryTime(
  now: number,
  value: string | number | null | undefined,
): number | null {
  let at: number;
  if (typeof value === "number") at = value;
  else if (typeof value === "string") {
    const text = value.trim();
    if (/^\d+$/u.test(text))
      at = now + Math.min(Number(text), providerRetryHorizonMs / 1000) * 1000;
    // Delta-seconds must be a non-negative integer; anything else that starts
    // like a number is garbage rather than an HTTP-date.
    else if (!text || /^[-+.\d]/u.test(text)) return null;
    else at = Date.parse(text);
  } else return null;
  if (!Number.isFinite(at)) return null;
  return Math.min(Math.max(at, now), now + providerRetryHorizonMs);
}
/**
 * A retained retry/reset clock beyond the horizon from `now` can only predate
 * the horizon. Re-clamping it to `now + horizon` would defer it again on every
 * run, so it is discarded and the source is attempted.
 */
export function boundedRetainedRetryClock(now: number, clock: string | null): string | null {
  return clock === null || Date.parse(clock) <= now + providerRetryHorizonMs ? clock : null;
}
/** A provider status failure that keeps the HTTP status for stated coverage. */
export function providerStatusFailure(status: number, retryAt: string | null = null) {
  const failure = new ObservationFailure(
    "provider-status",
    `provider returned HTTP ${status}`,
    retryAt,
  );
  failure.httpStatus = status;
  return failure;
}

function requireFact(condition: unknown, rule: string, details: string): asserts condition {
  if (!condition) throw new ObservationFailure(rule, details);
}

function keys(
  value: unknown,
  names: readonly string[],
  label: string,
): asserts value is Record<string, unknown> {
  requireFact(isRecord(value), "invalid-metadata", `${label} must be an object`);
  requireFact(
    Object.keys(value).every((key) => names.includes(key)) &&
      names.every((key) => Object.hasOwn(value, key)),
    "invalid-metadata",
    `${label} has unexpected or missing fields`,
  );
}

function assertObserverConfig(config: unknown): asserts config is ObserverConfig {
  keys(
    config,
    [
      "format",
      "port_id",
      "repository",
      "repository_id",
      "cadence_hours",
      "stale_after_hours",
      "budget",
      ...(isRecord(config) && config.format === 2
        ? [
            "asset_scope",
            "policy_input_sha256",
            ...(Object.hasOwn(config, "release_text") ? ["release_text"] : []),
          ]
        : []),
    ],
    "observer configuration",
  );
  requireFact(
    (config.format === 1 || config.format === 2) &&
      typeof config.port_id === "string" &&
      /^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(config.port_id),
    "invalid-config",
    "unsupported observer format or port identity",
  );
  requireFact(
    typeof config.repository === "string" &&
      config.repository.length <= 200 &&
      /^[A-Za-z0-9][A-Za-z0-9_.-]*\/[A-Za-z0-9][A-Za-z0-9_.-]*$/.test(config.repository),
    "invalid-config",
    "invalid configured repository",
  );
  requireFact(
    typeof config.repository_id === "number" &&
      Number.isSafeInteger(config.repository_id) &&
      config.repository_id > 0,
    "invalid-config",
    "repository numeric identity is required",
  );
  requireFact(
    typeof config.cadence_hours === "number" &&
      Number.isInteger(config.cadence_hours) &&
      config.cadence_hours >= 1 &&
      config.cadence_hours <= 24 &&
      typeof config.stale_after_hours === "number" &&
      Number.isInteger(config.stale_after_hours) &&
      config.stale_after_hours >= config.cadence_hours &&
      config.stale_after_hours <= 48,
    "invalid-config",
    "invalid observation cadence",
  );
  if (config.format === 2)
    requireFact(
      config.asset_scope === "core-channel-candidates" &&
        typeof config.policy_input_sha256 === "string" &&
        /^[a-f0-9]{64}$/u.test(config.policy_input_sha256),
      "invalid-config",
      "scoped observation requires an exact Core policy input identity",
    );
  if (Object.hasOwn(config, "release_text"))
    requireFact(
      config.format === 2 && config.release_text === "listing-window",
      "invalid-config",
      "release text is kept only for a scoped listing window",
    );
  const limits = {
    requests: 512,
    pages_per_collection: 20,
    response_bytes: 4 * 1024 * 1024,
    total_bytes: 32 * 1024 * 1024,
    duration_ms: 300_000,
    retries: 2,
  };
  keys(config.budget, Object.keys(limits), "observer budget");
  for (const [name, maximum] of Object.entries(limits))
    requireFact(
      typeof config.budget[name] === "number" &&
        Number.isInteger(config.budget[name]) &&
        config.budget[name] >= (name === "retries" ? 0 : 1) &&
        config.budget[name] <= maximum,
      "invalid-config",
      `invalid ${name} budget`,
    );
  return;
}
export function observerGitHubRateLimit(error: GitHubApiError, now: number): ObservationFailure {
  const resume = Math.max(
    now + 60_000,
    boundedProviderRetryTime(now, error.retryAfter) ?? 0,
    boundedProviderRetryTime(
      now,
      error.rateLimit?.resetAt ? Date.parse(error.rateLimit.resetAt) : null,
    ) ?? 0,
  );
  return new ObservationFailure(
    "rate-limit",
    "provider rate limit defers observation without advancing the last complete snapshot",
    new Date(resume).toISOString(),
  );
}

export function validateObserverConfig(config: unknown): ObserverConfig {
  assertObserverConfig(config);
  return config;
}

/** Bind the configured artifact's scoped collection to the committed template.
 * Keep the template itself unchanged so its retained checkpoint graph still restores.
 */
export function configuredCandidateObserverConfig(template: ObserverConfig): ObserverConfig {
  if (template.format === 2) return template;
  return validateObserverConfig({
    ...template,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: observationHash({
      kind: "configured-core-candidate-assets-v1",
      template: observationHash(template),
    }),
  });
}

function textFact(value: unknown, label: string, maximum = 1024) {
  const hasControlCharacter =
    typeof value === "string" &&
    Array.from(value).some((character: string) => {
      const code = character.charCodeAt(0);
      return code <= 0x1f || code === 0x7f;
    });
  requireFact(
    typeof value === "string" &&
      value.length > 0 &&
      Buffer.byteLength(value) <= maximum &&
      !hasControlCharacter,
    "invalid-metadata",
    `invalid ${label}`,
  );
  return value;
}

function identity(value: unknown, label: string) {
  requireFact(
    typeof value === "number" && Number.isSafeInteger(value) && value > 0,
    "invalid-metadata",
    `invalid ${label} identity`,
  );
  return value;
}

function timestamp(value: unknown, label: string, nullable?: false): string;
function timestamp(value: unknown, label: string, nullable: true): string | null;
function timestamp(value: unknown, label: string, nullable = false) {
  if (nullable && value === null) return null;
  requireFact(
    typeof value === "string" &&
      /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z$/.test(value) &&
      Number.isFinite(Date.parse(value)),
    "invalid-metadata",
    `invalid ${label} timestamp`,
  );
  return value;
}

/** GitHub owner and repository names are ASCII and case-insensitive. Tags and filenames are not. */
export function githubRepositoryMatches(observed: unknown, repository: string) {
  return (
    typeof observed === "string" &&
    /^[A-Za-z0-9][A-Za-z0-9_.-]*\/[A-Za-z0-9][A-Za-z0-9_.-]*$/u.test(observed) &&
    observed.toLowerCase() === repository.toLowerCase()
  );
}

function downloadUrl(value: unknown, config: { repository: string }, tag: string, name: string) {
  const observed = textFact(value, "asset URL", 4096);
  const url = new URL(observed);
  const repoEnd = config.repository.length + 1;
  const path = url.pathname.slice(repoEnd);
  const prefix = "/releases/download/";
  const filename = encodeURIComponent(name);
  const encodedPath = `${prefix}${encodeURIComponent(tag)}/${filename}`;
  const tagSegments = tag.split("/");
  // GitHub's asset metadata can keep slashes literal in an exact release tag.
  const matchingSegmentedTag =
    tagSegments.length > 1 &&
    tagSegments.every((segment) => segment !== "" && segment !== "." && segment !== "..") &&
    path === `${prefix}${tagSegments.map(encodeURIComponent).join("/")}/${filename}`;
  requireFact(
    url.origin === "https://github.com" &&
      !url.username &&
      !url.password &&
      !observed.includes("?") &&
      !observed.includes("#") &&
      githubRepositoryMatches(url.pathname.slice(1, repoEnd), config.repository) &&
      (path === encodedPath || matchingSegmentedTag),
    "asset-scope",
    "asset URL does not match the configured repository, tag and filename",
  );
  const declaredRoot = `${url.origin}/${config.repository}`;
  return {
    observed,
    // A plain link changes only its literal repository spelling. Preserve other
    // input spellings for the existing Core boundary.
    declared: observed === `${url.origin}${url.pathname}` ? `${declaredRoot}${path}` : observed,
    encoded: `${declaredRoot}${encodedPath}`,
  };
}

/** Keep the declared GitHub spelling. Signed delivery also requires an encoded tag segment. */
export function compatibleGithubListingAssetUrl(
  value: string,
  repository: string,
  tag: string,
  name: string,
  form: "declared" | "encoded" = "encoded",
) {
  try {
    const links = downloadUrl(value, { repository }, tag, name);
    return form === "encoded" && tag.includes("/") ? links.encoded : links.declared;
  } catch (error) {
    // Leave an invalid observation to the existing Core verification boundary.
    if (
      error instanceof ObservationFailure ||
      error instanceof TypeError ||
      error instanceof URIError
    )
      return value;
    throw error;
  }
}

export function assetFact(asset: unknown, config: { repository: string }, tag: string) {
  return checkedAssetFact(asset, config, tag, "uploaded");
}

// GitHub's dedicated release asset collection can retain failed-upload placeholders.
// Keep their exact typed metadata in page proofs, including across pagination and
// continuation, while excluding them from every observed package candidate.
function collectedAssetFact(asset: unknown, config: { repository: string }, tag: string) {
  return isRecord(asset) && asset.state === "starter"
    ? checkedAssetFact(asset, config, tag, "starter")
    : assetFact(asset, config, tag);
}

function isUploadedAsset(
  asset: ReturnType<typeof collectedAssetFact>,
): asset is ReturnType<typeof assetFact> {
  return asset.state === "uploaded";
}

function checkedAssetFact<State extends "uploaded" | "starter">(
  asset: unknown,
  config: { repository: string },
  tag: string,
  state: State,
) {
  requireFact(isRecord(asset), "invalid-metadata", "invalid asset object");
  const name = textFact(asset.name, "asset filename", 255);
  requireFact(
    !/[\\/]/.test(name) && name !== "." && name !== "..",
    "invalid-metadata",
    "asset filename is not a single component",
  );
  requireFact(
    typeof asset.size === "number" &&
      Number.isSafeInteger(asset.size) &&
      asset.size >= 0 &&
      asset.state === state,
    "invalid-metadata",
    "asset size or upload state is invalid",
  );
  requireFact(
    asset.digest === null ||
      asset.digest === undefined ||
      (typeof asset.digest === "string" && /^sha256:[a-fA-F0-9]{64}$/.test(asset.digest)),
    "invalid-metadata",
    "unsupported asset digest",
  );
  return {
    id: identity(asset.id, "asset"),
    name,
    size: asset.size,
    state,
    digest: asset.digest ?? null,
    browser_download_url: downloadUrl(asset.browser_download_url, config, tag, name).observed,
    created_at: timestamp(asset.created_at, "asset creation"),
    updated_at: timestamp(asset.updated_at, "asset update"),
  };
}

export function releaseFact(release: unknown) {
  requireFact(
    isRecord(release) &&
      typeof release.draft === "boolean" &&
      typeof release.prerelease === "boolean",
    "invalid-metadata",
    "release flags must be explicit booleans",
  );
  const published = timestamp(release.published_at, "release publication", true);
  requireFact(
    release.draft || published !== null,
    "invalid-metadata",
    "published release has no publication clock",
  );
  return {
    id: identity(release.id, "release"),
    tag_name: textFact(release.tag_name, "release tag", 255),
    draft: release.draft,
    prerelease: release.prerelease,
    created_at: timestamp(release.created_at, "release creation"),
    published_at: published,
  };
}

/**
 * How many releases of a release list keep their own text in the facts: the
 * newest non-draft releases by publication time, then id, as many as a
 * descriptive listing observes (`listingReleaseLimit` restates this window).
 * A bounded unit: only those releases are ever judged by their text.
 */
export const releaseTextWindow = 4;
/**
 * The catalog checkpoint's byte bound (`catalogCheckpointByteLimit` in
 * `catalog-upstream-observer.mts`, pinned equal by a test).
 */
export const catalogCheckpointBytes = 32 * 1024 * 1024;
/**
 * The source population the catalog checkpoint's capacity model holds (the
 * fact-growth model test), which keeps half the bound as headroom.
 */
export const modeledCatalogSources = 1_295;
/**
 * The bytes of release text (titles and judged lines, as JSON) one source may
 * keep: the half of the checkpoint the capacity model leaves as headroom,
 * shared by every modeled source, for the two copies the checkpoint holds
 * (the page facts and the listing projection). A bounded unit: a source over
 * it keeps no text, and its releases read as unobserved
 * (`overflow_bytes` records how much it had), never as stating nothing.
 */
export const releaseTextSourceBytes = Math.floor(
  catalogCheckpointBytes / 2 / 2 / modeledCatalogSources,
);
/**
 * A release's own text as the facts keep it: its name (`title`) and, of its
 * body, only the line the generated-registration release-text rule judges
 * (`bodyFirstLine`: null when the body holds no readable line or there is no
 * body). `line_complete` is false only for a source over
 * `releaseTextSourceBytes`, whose title and line are then null and
 * `overflow_bytes` says how much text it had.
 */
export interface ReleaseTextFact {
  title: string | null;
  line: string | null;
  line_complete: boolean;
  overflow_bytes?: number;
}
/**
 * The release's own text from a provider release row (its name and the
 * body's judged line), or undefined when the row states neither field
 * (UNKNOWN, never empty text). A row the observer already projected
 * carries `text` and is returned as kept, after checking its shape.
 */
export function releaseTextFact(release: Record<string, unknown>): ReleaseTextFact | undefined {
  if (Object.hasOwn(release, "text")) {
    const text: unknown = release.text;
    requireFact(
      isReleaseTextFact(text),
      "invalid-metadata",
      "release text is not a bounded projection",
    );
    return text.overflow_bytes === undefined
      ? { title: text.title, line: text.line, line_complete: text.line_complete }
      : { ...overflowText(text.overflow_bytes) };
  }
  if (!Object.hasOwn(release, "name") && !Object.hasOwn(release, "body")) return undefined;
  return {
    title: typeof release.name === "string" ? release.name : null,
    line: typeof release.body === "string" ? bodyFirstLine(release.body) : null,
    line_complete: true,
  };
}
/** The text a source over `releaseTextSourceBytes` keeps: none, read as unobserved. */
const overflowText = (bytes: number): ReleaseTextFact => ({
  title: null,
  line: null,
  line_complete: false,
  overflow_bytes: bytes,
});
/** A projected release text: a judged line or none, or a source's overflow. */
function isReleaseTextFact(text: unknown): text is ReleaseTextFact {
  if (!isRecord(text)) return false;
  if (Object.hasOwn(text, "overflow_bytes"))
    return (
      Object.keys(text).length === 4 &&
      text.title === null &&
      text.line === null &&
      text.line_complete === false &&
      Number.isSafeInteger(text.overflow_bytes) &&
      Number(text.overflow_bytes) > releaseTextSourceBytes
    );
  return (
    Object.keys(text).length === 3 &&
    (text.title === null || typeof text.title === "string") &&
    (text.line === null || (typeof text.line === "string" && !/[\r\n]/u.test(text.line))) &&
    text.line_complete === true
  );
}
/**
 * One row of a release list: `releaseFact`, with its own text when `text`
 * asks for it (`release_text` in the configuration) and the row states it.
 */
export function releaseListFact(
  release: unknown,
  text = true,
): ReturnType<typeof releaseFact> & { text?: ReleaseTextFact } {
  const fact = releaseFact(release);
  const kept = text ? releaseTextFact(release as Record<string, unknown>) : undefined;
  return kept === undefined ? fact : { ...fact, text: kept };
}
/** The ids of the newest `releaseTextWindow` non-draft rows: publication time, then id. */
function textWindowIds(
  rows: readonly { id: number; draft: boolean; published_at: string | null }[],
) {
  return new Set(
    rows
      .filter((row) => !row.draft)
      .toSorted(
        (left, right) =>
          (Date.parse(right.published_at ?? "") || 0) -
            (Date.parse(left.published_at ?? "") || 0) || right.id - left.id,
      )
      .slice(0, releaseTextWindow)
      .map((row) => row.id),
  );
}
/**
 * A release list's rows as facts (`releaseListFact`), reading release text
 * only for the rows inside the text window, so untrusted text outside it is
 * never parsed; with `text` false, no row keeps text.
 */
export function releaseListFacts(
  rows: readonly unknown[],
  text: boolean,
): (ReturnType<typeof releaseFact> & { text?: ReleaseTextFact })[] {
  const facts = rows.map((row) => releaseFact(row));
  const kept = text ? textWindowIds(facts) : new Set<number>();
  const listed: (ReturnType<typeof releaseFact> & { text?: ReleaseTextFact })[] = rows.map(
    (row, index) => (kept.has(facts[index]!.id) ? releaseListFact(row) : facts[index]!),
  );
  // One source's kept text, as the checkpoint stores it, within its share.
  const bytes = listed.reduce(
    (sum, row) => sum + (row.text ? Buffer.byteLength(JSON.stringify(row.text)) : 0),
    0,
  );
  if (bytes <= releaseTextSourceBytes) return listed;
  return listed.map((row) => (row.text ? { ...row, text: overflowText(bytes) } : row));
}
/**
 * Whether a release list page keeps text: only the first. The provider lists
 * releases newest first, so the newest `releaseTextWindow` published releases
 * are on it; a release of that window on a later page (behind more drafts
 * than the page holds) reads as unobserved text. Keeping text on one page
 * makes the page copy one window, so a source stores at most
 * `releaseTextSourceBytes` of text per copy.
 */
const textPage = (address: string) => new URL(address).searchParams.get("page") === "1";
/** Whether a configuration keeps release text (`release_text`). */
const keepsText = (config: Pick<ObserverConfig, "release_text">) =>
  config.release_text === "listing-window";

export function repositoryFact(
  repository: unknown,
  config: Pick<ObserverConfig, "repository" | "repository_id">,
) {
  requireFact(
    isRecord(repository) &&
      repository.id === config.repository_id &&
      githubRepositoryMatches(repository.full_name, config.repository) &&
      typeof repository.archived === "boolean",
    "repository-identity",
    "configured repository identity changed",
  );
  return {
    id: repository.id,
    full_name: config.repository,
    archived: repository.archived,
  };
}

// A fixed declared download URL selects metadata, never a redirect destination.
export function githubDirectPin(url: string) {
  const parsed = new URL(url);
  const parts = parsed.pathname.split("/");
  requireFact(
    parts.length === 7 && parts[3] === "releases" && parts[4] === "download",
    "asset-scope",
    "not an exact GitHub release asset URL",
  );
  const repository = `${parts[1]}/${parts[2]}`;
  requireFact(
    /^[A-Za-z0-9][A-Za-z0-9_.-]*\/[A-Za-z0-9][A-Za-z0-9_.-]*$/u.test(repository),
    "asset-scope",
    "invalid declared repository",
  );
  const tag = textFact(decodeURIComponent(parts[5] ?? ""), "release tag", 255);
  const name = textFact(decodeURIComponent(parts[6] ?? ""), "asset filename", 255);
  requireFact(
    !/[\\/]/u.test(name) && name !== "." && name !== "..",
    "asset-scope",
    "invalid declared asset filename",
  );
  downloadUrl(url, { repository }, tag, name);
  return { repository, tag, name };
}

// Generated source archives have no uploaded-asset digest claim. These facts
// establish only the exact source commit's provider-reported presence.
export function githubSourceArchive(url: string) {
  const match = url.match(
    /^https:\/\/github\.com\/([A-Za-z0-9][A-Za-z0-9_.-]*\/[A-Za-z0-9][A-Za-z0-9_.-]*)\/archive\/([a-f0-9]{40})\.zip$/u,
  );
  requireFact(match?.[1] && match[2], "asset-scope", "not an exact GitHub source archive URL");
  return { repository: match[1], commit_sha: match[2] };
}

export function validateGithubSourceArchiveMetadata(
  repository: unknown,
  commit: unknown,
  expected: GithubSourceArchiveScope,
) {
  const scope = githubSourceArchive(expected.url);
  requireFact(
    scope.repository === expected.repository && scope.commit_sha === expected.commit_sha,
    "asset-scope",
    "source archive scope differs",
  );
  const repo = repositoryFact(repository, expected);
  requireFact(repo.archived === expected.archived, "repository-identity", "archive state changed");
  const sha = (value: unknown): value is string =>
    typeof value === "string" && /^[a-f0-9]{40}$/u.test(value);
  const api = `https://api.github.com/repos/${expected.repository}/git`;
  const html = `https://github.com/${expected.repository}/commit`;
  requireFact(
    isRecord(commit) &&
      sha(commit.sha) &&
      commit.sha === expected.commit_sha &&
      commit.url === `${api}/commits/${commit.sha}` &&
      commit.html_url === `${html}/${commit.sha}` &&
      isRecord(commit.tree) &&
      sha(commit.tree.sha) &&
      commit.tree.sha === expected.tree_sha &&
      commit.tree.url === `${api}/trees/${commit.tree.sha}` &&
      Array.isArray(commit.parents) &&
      commit.parents.length <= 16,
    "invalid-metadata",
    "source commit identity, tree or parent collection differs",
  );
  const parents = commit.parents.map((parent: unknown) => {
    requireFact(
      isRecord(parent) &&
        sha(parent.sha) &&
        parent.url === `${api}/commits/${parent.sha}` &&
        parent.html_url === `${html}/${parent.sha}`,
      "invalid-metadata",
      "invalid source parent identity",
    );
    return parent.sha;
  });
  const facts = { sha: commit.sha, tree_sha: commit.tree.sha, parents };
  requireFact(
    new Set(parents).size === parents.length &&
      !parents.includes(commit.sha) &&
      observationHash(facts) === expected.commit_facts_sha256,
    "invalid-metadata",
    "source commit graph facts changed",
  );
  return { repository: repo, commit: facts };
}

export type GithubDeclaredPin = Pick<
  GithubPinScope,
  "repository" | "tag" | "url" | "name" | "size" | "sha256"
>;

// An accepted catalog pin can be observed without registering a redirect
// exception. Numeric identities returned here are observations, not approvals.
export function validateGithubDeclaredPinMetadata(
  repository: unknown,
  release: unknown,
  assets: unknown,
  expected: GithubDeclaredPin,
) {
  requireFact(isRecord(repository), "invalid-metadata", "invalid repository object");
  const config = {
    repository: expected.repository,
    repository_id: identity(repository.id, "repository"),
  };
  const repo = repositoryFact(repository, config);
  const selectedRelease = releaseFact(release);
  requireFact(
    selectedRelease.tag_name === expected.tag && !selectedRelease.draft,
    "release-identity",
    "declared release identity differs",
  );
  requireFact(
    Array.isArray(assets) &&
      assets.length > 0 &&
      assets.length < 100 &&
      isRecord(release) &&
      Array.isArray(release.assets) &&
      release.assets.length === assets.length,
    "invalid-metadata",
    "asset collection is empty, capped or incomplete",
  );
  const normalized = assets.map((asset: unknown) => assetFact(asset, config, expected.tag));
  const embedded = release.assets.map((asset: unknown) => assetFact(asset, config, expected.tag));
  const ids = normalized.map((asset) => asset.id);
  requireFact(
    new Set(ids).size === ids.length &&
      new Set(embedded.map((asset) => asset.id)).size === embedded.length &&
      observationHash(normalized.toSorted((a, b) => a.id - b.id)) ===
        observationHash(embedded.toSorted((a, b) => a.id - b.id)),
    "invalid-metadata",
    "asset collections differ or repeat an identity",
  );
  const matches = normalized.filter((asset) => asset.browser_download_url === expected.url);
  requireFact(
    matches.length === 1 && matches[0] !== undefined,
    "asset-scope",
    "declared asset is missing or ambiguous",
  );
  const asset = matches[0];
  requireFact(
    asset.name === expected.name &&
      asset.size === expected.size &&
      asset.digest === `sha256:${expected.sha256}`,
    "asset-scope",
    "declared asset facts changed",
  );
  return { repository: repo, release: selectedRelease, asset };
}

// Previously reviewed identities remain independent comparison inputs. A
// generic observation never replaces these bindings with its own fresh IDs.
export function validateGithubPinMetadata(
  repository: unknown,
  release: unknown,
  assets: unknown,
  expected: GithubPinScope,
) {
  const facts = validateGithubDeclaredPinMetadata(repository, release, assets, expected);
  requireFact(
    facts.repository.id === expected.repository_id &&
      facts.repository.archived === expected.archived,
    "repository-identity",
    "configured repository identity or archive state changed",
  );
  requireFact(
    facts.release.id === expected.release_id &&
      observationHash(facts.release) === expected.release_facts_sha256,
    "release-identity",
    "declared release identity differs",
  );
  requireFact(
    facts.asset.id === expected.asset_id &&
      observationHash(facts.asset) === expected.asset_facts_sha256,
    "asset-scope",
    "declared asset facts changed",
  );
  return facts;
}

function nextPage(link: string, pathname: string, page: number, config: ObserverConfig) {
  if (!link) return false;
  const namedRoot = `/repos/${config.repository}`;
  const numericPath = pathname.replace(namedRoot, `/repositories/${config.repository_id}`);
  const relations = new Set();
  for (const part of link.split(",")) {
    const match = part.trim().match(/^<([^>]+)>; rel="(next|prev|first|last)"$/);
    requireFact(match, "pagination", "malformed pagination link");
    requireFact(
      match[1] !== undefined && match[2] !== undefined,
      "pagination",
      "malformed pagination capture",
    );
    const url = new URL(match[1]);
    const number = Number(url.searchParams.get("page"));
    requireFact(
      url.origin === apiRoot &&
        !url.username &&
        !url.password &&
        !url.hash &&
        (url.pathname === numericPath ||
          (pathname.startsWith(namedRoot) &&
            url.pathname.startsWith("/repos/") &&
            githubRepositoryMatches(
              url.pathname.slice("/repos/".length, namedRoot.length),
              config.repository,
            ) &&
            url.pathname.slice(namedRoot.length) === pathname.slice(namedRoot.length))) &&
        url.searchParams.get("per_page") === "100" &&
        [...url.searchParams.keys()].length === 2 &&
        Number.isInteger(number) &&
        number > 0,
      "pagination",
      "pagination link escaped its configured collection",
    );
    requireFact(!relations.has(match[2]), "pagination", "duplicate pagination relation");
    relations.add(match[2]);
    if (match[2] === "next")
      requireFact(number === page + 1, "pagination", "pagination did not advance exactly one page");
  }
  return relations.has("next");
}

function validatedCache(cache: unknown, configHash: string): Record<string, unknown> {
  if (!cache) return {};
  keys(cache, ["format", "config_sha256", "pages"], "observation cache");
  requireFact(
    cache.format === 1 && cache.config_sha256 === configHash && isRecord(cache.pages),
    "invalid-cache",
    "cache configuration identity differs",
  );
  return cache.pages;
}

// This revision is the exact field contract consumed by repositoryFact,
// releaseFact and assetFact. A changed fact schema requires a new revision;
// old projections cannot establish newly requested fields.
function observerPageFacts(
  address: string,
  body: unknown,
  config: ObserverConfig,
  pages: Record<string, unknown>,
) {
  const tail = new URL(address).pathname.slice(`/repos/${config.repository}`.length);
  if (tail === "") return repositoryFact(body, config);
  if (/^\/releases\/assets\/\d+$/u.test(tail)) {
    const id = Number(tail.split("/")[3]);
    const matches = Object.entries(pages).flatMap(([url, page]) => {
      if (
        !/\/releases\/\d+\/assets$/u.test(new URL(url).pathname) ||
        !isRecord(page) ||
        !Array.isArray(page.body)
      )
        return [];
      const assets: unknown[] = page.body;
      return assets.filter((asset) => isRecord(asset) && asset.id === id);
    });
    requireFact(
      matches.length === 1 && typeof body === "string" && Buffer.byteLength(body) <= 1024 * 1024,
      "invalid-checkpoint",
      "checksum text lacks its exact asset context or exceeds its bound",
    );
    return body;
  }
  requireFact(
    Array.isArray(body) && body.length <= 100,
    "invalid-checkpoint",
    "page collection differs",
  );
  if (tail === "/releases") return releaseListFacts(body, keepsText(config) && textPage(address));
  requireFact(/^\/releases\/\d+\/assets$/u.test(tail), "invalid-checkpoint", "page kind differs");
  const releaseId = Number(tail.split("/")[2]);
  const tags = new Set<string>();
  for (const [url, page] of Object.entries(pages)) {
    if (new URL(url).pathname !== `/repos/${config.repository}/releases`) continue;
    requireFact(
      isRecord(page) && Array.isArray(page.body),
      "invalid-checkpoint",
      "release context missing",
    );
    for (const release of page.body) {
      const fact = releaseFact(release);
      if (fact.id === releaseId) tags.add(fact.tag_name);
    }
  }
  requireFact(tags.size === 1, "invalid-checkpoint", "asset release context differs");
  return body.map((asset: unknown) => collectedAssetFact(asset, config, [...tags][0]!));
}

function observerPageRepresentation(body: unknown) {
  return Array.isArray(body) && body.some((row) => isRecord(row) && row.state === "starter")
    ? "observer-facts-v2"
    : "observer-facts-v1";
}

function validatedPage(
  page: unknown,
  address: string,
  config: ObserverConfig,
  pages: Record<string, unknown>,
): CachedPage {
  const projected = isRecord(page) && Object.hasOwn(page, "representation");
  keys(
    page,
    ["etag", "link", "body", "sha256", ...(projected ? ["representation", "facts_sha256"] : [])],
    "cached response",
  );
  requireFact(
    typeof page.etag === "string" &&
      page.etag.length <= 512 &&
      !/[\r\n]/u.test(page.etag) &&
      typeof page.link === "string" &&
      page.link.length <= 8192 &&
      typeof page.sha256 === "string" &&
      /^[a-f0-9]{64}$/u.test(page.sha256) &&
      Buffer.byteLength(JSON.stringify(page.body)) <= config.budget.response_bytes,
    "invalid-checkpoint",
    "cached response fields differ",
  );
  if (projected) {
    requireFact(
      (page.representation === "observer-facts-v1" ||
        page.representation === "observer-facts-v2") &&
        page.facts_sha256 === observationHash(page.body),
      "invalid-checkpoint",
      "projected page facts or schema differ",
    );
    const facts = observerPageFacts(address, page.body, config, pages);
    requireFact(
      page.representation === observerPageRepresentation(facts) &&
        page.facts_sha256 === observationHash(facts),
      "invalid-checkpoint",
      "projected page facts or schema differ",
    );
  } else
    requireFact(
      page.sha256 === observationHash(page.body),
      "invalid-checkpoint",
      "continued page digest differs",
    );
  return page as unknown as CachedPage;
}

function compactPage(
  page: CachedPage,
  address: string,
  config: ObserverConfig,
  pages: Record<string, unknown>,
): CachedPage {
  validatedPage(page, address, config, pages);
  if (page.representation) return page;
  const body = observerPageFacts(address, page.body, config, pages);
  return {
    ...page,
    body,
    representation: observerPageRepresentation(body),
    facts_sha256: observationHash(body),
  };
}

/** Explicit semantic projection, not recovery of the removed raw JSON. The
 * original canonical parsed-body digest remains provenance; facts have their
 * own independently checked digest. Raw input is validated before projection. */
export function validateObserverCache(cache: unknown, config: ObserverConfig) {
  if (cache === undefined) return undefined;
  const pages = validatedCache(cache, observationHash(config));
  const proof = validateObservationContinuation(
    {
      format: 1,
      config_sha256: observationHash(config),
      started_at: "1970-01-01T00:00:00Z",
      phase: "collect",
      pages,
      validation_cursor: 0,
      last_validated_at: null,
      first_validated_at: null,
      validation_order_sha256: null,
      consumed: { requests: 0, response_bytes: 0, conditional_hits: 0 },
    },
    config,
  )!;
  return proof.pages;
}

export function compactObserverCache(cache: unknown, config: ObserverConfig) {
  if (cache === null) return null;
  requireFact(cache === undefined || isRecord(cache), "invalid-cache", "cache is not an object");
  const pages = validateObserverCache(cache, config);
  if (pages === undefined) return undefined;
  return {
    format: 1,
    config_sha256: observationHash(config),
    pages: Object.fromEntries(
      Object.entries(pages).map(([address, page]) => [
        address,
        compactPage(page, address, config, pages),
      ]),
    ),
  };
}

export function validateObservationContinuation(
  value: unknown,
  config: ObserverConfig,
): ObservationContinuation | undefined {
  if (value === undefined) return undefined;
  keys(
    value,
    [
      "format",
      "config_sha256",
      "started_at",
      "phase",
      "pages",
      "validation_cursor",
      "last_validated_at",
      "first_validated_at",
      "validation_order_sha256",
      "consumed",
      ...(isRecord(value) && Object.hasOwn(value, "selected_asset_release_ids")
        ? ["selected_asset_release_ids"]
        : []),
      ...(isRecord(value) && Object.hasOwn(value, "asset_redirects") ? ["asset_redirects"] : []),
      ...(isRecord(value) && Object.hasOwn(value, "tentative_pages") ? ["tentative_pages"] : []),
    ],
    "observation continuation",
  );
  const continuedUsage = value.consumed;
  requireFact(
    value.format === 1 &&
      value.config_sha256 === observationHash(config) &&
      typeof value.started_at === "string" &&
      Number.isFinite(Date.parse(value.started_at)) &&
      ["collect", "validate", "restart"].includes(String(value.phase)) &&
      isRecord(value.pages) &&
      Number.isSafeInteger(value.validation_cursor) &&
      Number(value.validation_cursor) >= 0 &&
      Number(value.validation_cursor) <= Object.keys(value.pages).length &&
      (value.last_validated_at === null ||
        (typeof value.last_validated_at === "string" &&
          Number.isFinite(Date.parse(value.last_validated_at)))) &&
      (value.first_validated_at === null ||
        (typeof value.first_validated_at === "string" &&
          Number.isFinite(Date.parse(value.first_validated_at)))) &&
      isRecord(continuedUsage) &&
      ["requests", "response_bytes", "conditional_hits"].every(
        (key) => Number.isSafeInteger(continuedUsage[key]) && Number(continuedUsage[key]) >= 0,
      ) &&
      Buffer.byteLength(JSON.stringify(value)) <= 32 * 1024 * 1024,
    "invalid-checkpoint",
    "continuation configuration, cursor or retained bytes are invalid",
  );
  requireFact(
    value.phase === "validate" || value.validation_cursor === 0,
    "invalid-checkpoint",
    "only complete collection can have validation progress",
  );
  requireFact(
    value.validation_cursor === 0
      ? value.first_validated_at === null && value.last_validated_at === null
      : typeof value.first_validated_at === "string" &&
          typeof value.last_validated_at === "string" &&
          Date.parse(value.started_at) <= Date.parse(value.first_validated_at) &&
          Date.parse(value.first_validated_at) <= Date.parse(value.last_validated_at),
    "invalid-checkpoint",
    "continuation validation clocks do not match its cursor",
  );
  requireFact(
    value.phase === "validate"
      ? typeof value.validation_order_sha256 === "string" &&
          /^[a-f0-9]{64}$/u.test(value.validation_order_sha256)
      : value.validation_order_sha256 === null,
    "invalid-checkpoint",
    "continuation validation order is invalid",
  );
  if (value.selected_asset_release_ids !== undefined)
    requireFact(
      config.format === 2 &&
        Array.isArray(value.selected_asset_release_ids) &&
        value.selected_asset_release_ids.every(
          (id) => Number.isSafeInteger(id) && Number(id) > 0,
        ) &&
        new Set(value.selected_asset_release_ids).size === value.selected_asset_release_ids.length,
      "invalid-checkpoint",
      "continued Core asset selection is invalid",
    );
  if (config.format === 2 && value.phase === "validate")
    requireFact(
      Array.isArray(value.selected_asset_release_ids),
      "invalid-checkpoint",
      "validated scoped observation has no asset selection",
    );
  const repositoryPath = `/repos/${config.repository}`;
  for (const [address, page] of Object.entries(value.pages)) {
    const url = new URL(address);
    const tail = url.pathname.slice(repositoryPath.length);
    requireFact(
      url.origin === apiRoot &&
        !url.username &&
        !url.password &&
        !url.hash &&
        url.pathname.startsWith(repositoryPath) &&
        ((tail === "" && url.search === "") ||
          (/^\/releases\/assets\/\d+$/u.test(tail) && url.search === "") ||
          (/^\/releases(?:\/\d+\/assets)?$/u.test(tail) &&
            url.searchParams.get("per_page") === "100" &&
            /^\d+$/u.test(url.searchParams.get("page") ?? "") &&
            Number.isSafeInteger(Number(url.searchParams.get("page"))) &&
            Number(url.searchParams.get("page")) > 0 &&
            [...url.searchParams.keys()].length === 2)),
      "invalid-checkpoint",
      "continued page escaped its configured collection",
    );
    validatedPage(page, address, config, value.pages);
  }
  if (value.tentative_pages !== undefined) {
    const pageAddresses = new Set(Object.keys(value.pages));
    requireFact(
      Array.isArray(value.tentative_pages) &&
        value.tentative_pages.length <= pageAddresses.size &&
        new Set(value.tentative_pages).size === value.tentative_pages.length &&
        value.tentative_pages.every(
          (url: unknown) =>
            typeof url === "string" &&
            pageAddresses.has(url) &&
            /\/releases(?:\/\d+\/assets)?\?per_page=100&page=\d+$/u.test(url),
        ),
      "invalid-checkpoint",
      "Tentative collection pages are outside their retained proof",
    );
  }
  if (value.asset_redirects !== undefined) {
    requireFact(
      isRecord(value.asset_redirects) && Object.keys(value.asset_redirects).length <= 128,
      "invalid-checkpoint",
      "Checksum redirect progress exceeds its bound",
    );
    for (const [address, chain] of Object.entries(value.asset_redirects)) {
      const url = new URL(address);
      requireFact(
        url.origin === apiRoot &&
          !url.search &&
          !url.hash &&
          !url.username &&
          !url.password &&
          url.pathname.startsWith(`${repositoryPath}/releases/assets/`) &&
          /^\d+$/u.test(url.pathname.slice(`${repositoryPath}/releases/assets/`.length)) &&
          Array.isArray(chain) &&
          chain.length > 0 &&
          chain.length <= 3 &&
          chain.every(checksumDeliveryUrl),
        "invalid-checkpoint",
        "Checksum redirect escaped its exact asset transport",
      );
      observerPageFacts(address, "", config, value.pages);
    }
  }
  return value as unknown as ObservationContinuation;
}

/** Reconstruct a previously complete provider snapshot from its bounded page proofs.
 * This does not reuse eligibility or refresh its original provider observation clock.
 */
export function reusableProviderObservation(
  input: unknown,
  observation: unknown,
  cache: unknown,
  continuation: unknown,
  now: number,
): ProviderObservation | null {
  const config = validateObserverConfig(input);
  if (!observation || !cache) return null;
  requireFact(
    isRecord(observation),
    "invalid-checkpoint",
    "Retained provider observation is malformed",
  );
  const configHash = observationHash(config);
  requireFact(
    observation.authority === "provider-observation-only" &&
      observation.format === config.format &&
      observation.config_sha256 === configHash &&
      observation.port_id === config.port_id,
    "invalid-checkpoint",
    "Retained provider scope differs",
  );
  const started = timestamp(observation.started_at, "observation start");
  const completed = timestamp(observation.completed_at, "observation completion");
  const validated =
    observation.validation_started_at == null
      ? completed
      : timestamp(observation.validation_started_at, "observation validation");
  requireFact(
    Date.parse(started) <= Date.parse(validated) &&
      Date.parse(validated) <= Date.parse(completed) &&
      Date.parse(completed) <= now,
    "invalid-checkpoint",
    "Retained provider clocks differ",
  );
  if (now - Date.parse(validated) >= config.stale_after_hours * 3600000) return null;
  const proof = validateObservationContinuation(
    {
      format: 1,
      config_sha256: configHash,
      started_at: started,
      phase: "collect",
      pages: validatedCache(cache, configHash),
      validation_cursor: 0,
      last_validated_at: null,
      first_validated_at: null,
      validation_order_sha256: null,
      consumed: { requests: 0, response_bytes: 0, conditional_hits: 0 },
    },
    config,
  )!;
  const pending = validateObservationContinuation(continuation, config);
  if (pending?.phase === "restart") return null;
  if (
    pending &&
    Object.entries(pending.pages).some(
      ([url, page]) =>
        !proof.pages[url] ||
        proof.pages[url].sha256 !== page.sha256 ||
        proof.pages[url].link !== page.link ||
        observationHash(observerPageFacts(url, proof.pages[url].body, config, proof.pages)) !==
          observationHash(observerPageFacts(url, page.body, config, pending.pages)),
    )
  )
    return null;
  const root = `/repos/${config.repository}`;
  const repositoryPage = proof.pages[`${apiRoot}${root}`];
  requireFact(
    repositoryPage,
    "invalid-checkpoint",
    "Complete provider snapshot has no repository proof",
  );
  const repository = repositoryFact(repositoryPage.body, config);
  const collection = (pathname: string) => {
    const records: unknown[] = [];
    for (let index = 1; ; index++) {
      const page = proof.pages[`${apiRoot}${pathname}?per_page=100&page=${index}`];
      requireFact(
        page && Array.isArray(page.body) && page.body.length <= 100,
        "invalid-checkpoint",
        "Complete provider snapshot has an incomplete page chain",
      );
      records.push(...(page.body as unknown[]));
      if (!nextPage(page.link, pathname, index, config)) return records;
    }
  };
  const releases = releaseListFacts(collection(`${root}/releases`), keepsText(config)).map(
    (fact) => ({ ...fact, assets: [] as ReturnType<typeof assetFact>[] }),
  );
  const releaseIds = new Set(releases.map((release) => release.id));
  requireFact(
    releaseIds.size === releases.length,
    "invalid-checkpoint",
    "Complete provider snapshot repeats release identities",
  );
  let selected = [...releaseIds];
  if (config.format === 2) {
    const coverage = observation.coverage;
    requireFact(
      isRecord(coverage) &&
        coverage.kind === "channel-candidate-assets" &&
        coverage.complete_release_headers === true &&
        Array.isArray(coverage.asset_release_ids),
      "invalid-checkpoint",
      "Retained scoped provider coverage is incomplete",
    );
    const ids: unknown[] = coverage.asset_release_ids;
    requireFact(
      ids.every((id) => Number.isSafeInteger(id) && Number(id) > 0 && releaseIds.has(Number(id))) &&
        new Set(ids).size === ids.length,
      "invalid-checkpoint",
      "Retained provider coverage has unknown or repeated release identities",
    );
    selected = ids.map(Number);
  }
  const assets = new Set<number>();
  for (const release of releases) {
    if (!selected.includes(release.id)) continue;
    const collected = collection(`${root}/releases/${release.id}/assets`).map((value) =>
      collectedAssetFact(value, config, release.tag_name),
    );
    for (const asset of collected) {
      requireFact(
        !assets.has(asset.id),
        "invalid-checkpoint",
        "Complete provider snapshot repeats asset identities",
      );
      assets.add(asset.id);
    }
    release.assets = collected.filter(isUploadedAsset);
  }
  const checksum_sidecars = Object.entries(proof.pages)
    .flatMap(([url, page]) => {
      const match = new URL(url).pathname.match(/\/releases\/assets\/(\d+)$/u);
      if (!match) return [];
      const asset_id = Number(match[1]);
      const release = releases.find((release) =>
        release.assets.some((asset) => asset.id === asset_id),
      );
      requireFact(
        release && typeof page.body === "string",
        "invalid-checkpoint",
        "checksum asset context differs",
      );
      return [{ release_id: release.id, asset_id, text: page.body }];
    })
    .sort((a, b) => a.asset_id - b.asset_id);
  const facts = {
    repository,
    releases,
    ...(checksum_sidecars.length ? { checksum_sidecars } : {}),
  };
  requireFact(
    observationHash(facts) === observation.facts_sha256 &&
      observationHash(observation.facts) === observation.facts_sha256,
    "invalid-checkpoint",
    "Complete provider facts differ from their validated page proofs",
  );
  const consumed = observation.consumed;
  requireFact(
    isRecord(consumed) &&
      [consumed.requests, consumed.response_bytes, consumed.conditional_hits].every(
        (value) => Number.isSafeInteger(value) && Number(value) >= 0,
      ),
    "invalid-checkpoint",
    "Retained provider accounting is invalid",
  );
  return {
    format: config.format,
    config_sha256: configHash,
    port_id: config.port_id,
    started_at: started,
    completed_at: completed,
    ...(typeof observation.validation_started_at === "string"
      ? { validation_started_at: validated }
      : {}),
    facts_sha256: observationHash(facts),
    facts,
    ...(config.format === 2
      ? {
          coverage: {
            kind: "channel-candidate-assets",
            complete_release_headers: true,
            asset_release_ids: selected,
          },
        }
      : {}),
    consumed: {
      requests: Number(consumed.requests),
      response_bytes: Number(consumed.response_bytes),
      conditional_hits: Number(consumed.conditional_hits),
    },
    batch_consumed: { requests: 0, response_bytes: 0, conditional_hits: 0 },
    interval_semantics:
      "Previously complete validated provider interval reused without refreshing its clock; eligibility is recomputed under current Core",
    authority: "provider-observation-only",
  };
}

/** Read-only provider observations. No candidate data is executed or admitted. */
export async function observeUpstream(
  input: unknown,
  options: ObserveOptions = {},
): Promise<{
  observation: ProviderObservation;
  cache: { format: number; config_sha256: string; pages: Record<string, CachedPage> };
}> {
  const config = validateObserverConfig(input);
  if (config.format === 2)
    requireFact(
      options.selectAssetReleases,
      "invalid-config",
      "scoped observation requires the maintained Core channel selector",
    );
  const configHash = observationHash(config);
  const retained = validateObservationContinuation(options.continuation, config);
  const completePages = validatedCache(options.cache, configHash);
  const restartPages = retained?.phase === "restart" ? retained.pages : {};
  const prior = {
    ...completePages,
    ...restartPages,
  };
  // An old complete asset can coexist with newer restart headers. Validate the
  // cached representation under its own graph before requesting a replacement;
  // read()/collection() still validate the response against current headers.
  const priorContexts = new Map<string, Record<string, unknown>>();
  for (const url of Object.keys(completePages)) priorContexts.set(url, completePages);
  for (const url of Object.keys(restartPages)) priorContexts.set(url, restartPages);
  const fetcher = options.fetch ?? fetch;
  const now = options.now ?? Date.now;
  const sleep =
    options.sleep ?? ((ms: number) => new Promise((resolve) => setTimeout(resolve, ms)));
  const started = now();
  requireFact(
    options.deadline === undefined || Number.isFinite(options.deadline),
    "budget",
    "Observation opportunity is unknown",
  );
  const deadline = Math.min(started + config.budget.duration_ms, options.deadline ?? Infinity);
  requireFact(
    !retained ||
      (Date.parse(retained.started_at) <= started &&
        (retained.last_validated_at === null || Date.parse(retained.last_validated_at) <= started)),
    "clock-or-budget",
    "continued observation starts in the future",
  );
  const continuation: ObservationContinuation =
    retained && retained.phase !== "restart"
      ? structuredClone(retained)
      : {
          format: 1,
          config_sha256: configHash,
          started_at: new Date(started).toISOString(),
          phase: "collect",
          pages: {},
          validation_cursor: 0,
          last_validated_at: null,
          first_validated_at: null,
          validation_order_sha256: null,
          consumed: { requests: 0, response_bytes: 0, conditional_hits: 0 },
        };
  const pages = continuation.pages;
  const tentativePages = new Set(continuation.tentative_pages);
  const previouslyConsumed = { ...continuation.consumed };
  const consumed = { requests: 0, response_bytes: 0, conditional_hits: 0 };
  const requestOrder: {
    pathname: string;
    page: number | null;
    normalize: (value: unknown) => unknown;
    url: string;
    value: CachedPage;
  }[] = [];

  const recordProgress = () => {
    if (tentativePages.size) continuation.tentative_pages = [...tentativePages];
    else delete continuation.tentative_pages;
    continuation.consumed = {
      requests: previouslyConsumed.requests + consumed.requests,
      response_bytes: previouslyConsumed.response_bytes + consumed.response_bytes,
      conditional_hits: previouslyConsumed.conditional_hits + consumed.conditional_hits,
    };
  };
  const retain = async () => {
    recordProgress();
    await options.onCheckpoint?.(structuredClone(continuation));
  };

  if (options.signal?.aborted)
    throw new ObservationFailure(
      "cancelled",
      "Observation cancelled; retain the exact continuation",
    );
  const failedReads = options.githubScope?.failedReads ?? new Map<string, GitHubRequestPolicy>();
  const { createGitHubClient } = await import("./github-client.mts");
  const sdk = await createGitHubClient({
    credential:
      options.token === undefined
        ? { kind: "anonymous" }
        : { kind: "explicit", token: options.token },
    deadline: Math.min(
      options.githubScope?.deadline ?? Infinity,
      performance.now() + Math.max(0, deadline - now()),
    ),
    ...(options.githubScope ? { deferral: options.githubScope.deferral } : {}),
    maxBytes: config.budget.response_bytes,
    wallNow: now,
    ...(options.signal ? { signal: options.signal } : {}),
    headers: {
      accept: "application/vnd.github+json",
      "X-GitHub-Api-Version": "2022-11-28",
      "user-agent": "Portcove-upstream-observer",
    },
    fetch: async (input, init) =>
      fetcher(input instanceof Request ? input.url : String(input), {
        headers: Object.fromEntries(new Headers(init?.headers)),
        redirect: "manual",
        signal: init?.signal ?? AbortSignal.abort(),
      }),
    sleep: async (milliseconds) => {
      await sleep(milliseconds);
    },
    reserve: () => {
      if (now() >= deadline)
        throw new GitHubApiError("deadline_exceeded", "observation deadline exhausted");
      if (consumed.requests >= config.budget.requests)
        throw new GitHubApiError("budget_exhausted", "observation request count exhausted");
      try {
        options.admitRequest?.();
      } catch {
        throw new GitHubApiError("budget_exhausted", "observation request admission refused");
      }
      consumed.requests++;
      return {
        consumeBytes(bytes) {
          consumed.response_bytes += bytes;
          try {
            options.consumeResponseBytes?.(bytes);
          } catch {
            throw new GitHubApiError("budget_exhausted", "observation response accounting refused");
          }
          if (consumed.response_bytes > config.budget.total_bytes)
            throw new GitHubApiError("budget_exhausted", "provider response byte budget exhausted");
        },
        settle(observation) {
          if (observation.status !== null)
            options.observeResponse?.(
              new Response(null, {
                status: observation.status,
                headers: observation.headers,
              }),
            );
        },
      };
    },
  }).catch((error: unknown) => {
    if (error instanceof GitHubApiError) {
      if (error.code === "deadline_exceeded")
        throw new ObservationFailure(
          "budget",
          "Observation opportunity exhausted before provider setup",
        );
      if (error.code === "cancelled")
        throw new ObservationFailure(
          "cancelled",
          "Observation cancelled; retain the exact continuation",
        );
    }
    throw error;
  });

  async function requestChecksum(
    pathname: string,
    page: number | null = null,
    cached: unknown = null,
    replay = false,
  ): Promise<{ url: string; value: CachedPage }> {
    if (options.signal?.aborted)
      throw new ObservationFailure(
        "cancelled",
        "Observation cancelled; retain the exact continuation",
      );
    const url = `${apiRoot}${pathname}${page === null ? "" : `?per_page=100&page=${page}`}`;
    const candidate = cached ?? prior[url];
    let previous: CachedPage | undefined;
    if (candidate) {
      try {
        const context = cached ? pages : priorContexts.get(url);
        requireFact(context, "invalid-cache", "cached response context missing");
        previous = { ...validatedPage(candidate, url, config, context) };
      } catch {
        throw new ObservationFailure("invalid-cache", "cached response identity is invalid");
      }
    }
    if (replay) {
      requireFact(previous, "invalid-checkpoint", "continued page is missing");
      return { url, value: previous };
    }
    for (let attempt = 0; ; attempt++) {
      if (options.signal?.aborted)
        throw new ObservationFailure(
          "cancelled",
          "Observation cancelled; retain the exact continuation",
        );
      const remaining = deadline - now();
      requireFact(
        remaining > 0 && consumed.requests < config.budget.requests,
        "budget",
        "observation request or time budget exhausted",
      );
      const headers: Record<string, string> = {
        Accept: "application/octet-stream",
        "X-GitHub-Api-Version": "2022-11-28",
        "User-Agent": "Portcove-upstream-observer",
      };
      if (options.token) headers.Authorization = `Bearer ${options.token}`;
      if (previous?.etag) headers["If-None-Match"] = previous.etag;
      options.admitRequest?.();
      consumed.requests++;
      let response;
      try {
        const chain = [...(continuation.asset_redirects?.[url] ?? [])];
        let address = chain.at(-1) ?? url;
        for (let redirects = 0; ; redirects++) {
          const hopRemaining = deadline - now();
          requireFact(hopRemaining > 0, "budget", "checksum/provider deadline exhausted");
          if (redirects) {
            requireFact(
              redirects <= 3 && now() < deadline && consumed.requests < config.budget.requests,
              "budget",
              "checksum redirect/request boundary exhausted",
            );
            options.admitRequest?.();
            consumed.requests++;
          }
          response = await fetcher(address, {
            headers:
              new URL(address).origin === apiRoot
                ? headers
                : Object.fromEntries(
                    Object.entries(headers).filter(
                      ([key]) => !["Authorization", "X-GitHub-Api-Version"].includes(key),
                    ),
                  ),
            redirect: "manual",
            signal: options.signal
              ? AbortSignal.any([
                  options.signal,
                  AbortSignal.timeout(Math.ceil(Math.min(15_000, hopRemaining))),
                ])
              : AbortSignal.timeout(Math.ceil(Math.min(15_000, hopRemaining))),
          });
          if (![301, 302, 303, 307, 308].includes(response.status)) break;
          options.observeResponse?.(response);
          const location = response.headers.get("location");
          await response.body?.cancel();
          requireFact(location, "asset-scope", "checksum redirect has no location");
          const next = new URL(location, address);
          requireFact(
            checksumDeliveryUrl(next.href) && chain.length < 3,
            "asset-scope",
            "checksum redirect escaped GitHub asset delivery",
          );
          address = next.href;
          chain.push(address);
          continuation.asset_redirects ??= {};
          continuation.asset_redirects[url] = chain;
          await retain();
        }
      } catch (error) {
        if (error instanceof ObservationFailure) throw error;
        if (options.signal?.aborted)
          throw new ObservationFailure(
            "cancelled",
            "Observation cancelled; retain the exact continuation",
          );
        if (now() >= deadline)
          throw new ObservationFailure(
            "budget",
            "Observation opportunity exhausted during provider request",
          );
        if (attempt >= config.budget.retries)
          throw new ObservationFailure(
            "transport",
            "provider transport failed within its retry budget",
          );
        await sleep(Math.max(0, Math.min(250 * 2 ** attempt, deadline - now())));
        continue;
      }
      options.observeResponse?.(response);
      if (
        response.status === 429 ||
        (response.status === 403 &&
          (response.headers.has("retry-after") ||
            response.headers.get("x-ratelimit-remaining") === "0"))
      ) {
        const reset = response.headers.get("x-ratelimit-reset");
        const resume = Math.max(
          now() + 60_000,
          boundedProviderRetryTime(now(), response.headers.get("retry-after")) ?? 0,
          boundedProviderRetryTime(
            now(),
            reset && /^\d+$/u.test(reset) ? Number(reset) * 1000 : null,
          ) ?? 0,
        );
        await response.body?.cancel();
        throw new ObservationFailure(
          "rate-limit",
          "provider rate limit defers observation without advancing the last complete snapshot",
          new Date(resume).toISOString(),
        );
      }
      if (response.status >= 500 && attempt < config.budget.retries) {
        await response.body?.cancel();
        await sleep(Math.max(0, Math.min(250 * 2 ** attempt, deadline - now())));
        continue;
      }
      if (response.status === 304) {
        requireFact(
          previous?.etag,
          "invalid-cache",
          "provider returned 304 without a validated conditional response",
        );
        consumed.conditional_hits++;
        if (continuation.asset_redirects) delete continuation.asset_redirects[url];
        return { url, value: previous };
      }
      if (response.status !== 200) {
        await response.body?.cancel();
        if (continuation.asset_redirects?.[url]) delete continuation.asset_redirects[url];
        const failure = providerStatusFailure(response.status);
        failure.restartContinuation = true;
        throw failure;
      }
      const chunks: Uint8Array[] = [];
      let bytes = 0;
      requireFact(response.body, "invalid-metadata", "provider response has no body");
      for await (const chunk of response.body) {
        const bytesChunk: unknown = chunk;
        requireFact(
          bytesChunk instanceof Uint8Array,
          "invalid-metadata",
          "provider response chunk is not bytes",
        );
        bytes += bytesChunk.length;
        consumed.response_bytes += bytesChunk.length;
        options.consumeResponseBytes?.(bytesChunk.length);
        requireFact(
          bytes <= Math.min(config.budget.response_bytes, 1024 * 1024) &&
            consumed.response_bytes <= config.budget.total_bytes,
          "budget",
          "provider response byte budget exhausted",
        );
        chunks.push(bytesChunk);
      }
      let body: unknown;
      try {
        const text = new TextDecoder("utf-8", { fatal: true }).decode(Buffer.concat(chunks));
        body = text;
      } catch {
        throw new ObservationFailure("invalid-metadata", "provider returned malformed UTF-8 JSON");
      }
      if (continuation.asset_redirects) delete continuation.asset_redirects[url];
      return {
        url,
        value: {
          etag: response.headers.get("etag") ?? "",
          link: response.headers.get("link") ?? "",
          body,
          sha256: observationHash(body),
        },
      };
    }
  }

  async function request(
    pathname: string,
    page: number | null = null,
    cached: unknown = null,
    replay = false,
  ): Promise<{ url: string; value: CachedPage }> {
    if (options.signal?.aborted)
      throw new ObservationFailure(
        "cancelled",
        "Observation cancelled; retain the exact continuation",
      );
    const url = `${apiRoot}${pathname}${page === null ? "" : `?per_page=100&page=${page}`}`;
    if (/^\/repos\/[^/]+\/[^/]+\/releases\/assets\/\d+$/u.test(pathname))
      return requestChecksum(pathname, page, cached, replay);
    const candidate = cached ?? prior[url];
    let previous: CachedPage | undefined;
    if (candidate) {
      try {
        const context = cached ? pages : priorContexts.get(url);
        requireFact(context, "invalid-cache", "cached response context missing");
        previous = { ...validatedPage(candidate, url, config, context) };
      } catch {
        throw new ObservationFailure("invalid-cache", "cached response identity is invalid");
      }
    }
    if (replay) {
      requireFact(previous, "invalid-checkpoint", "continued page is missing");
      return { url, value: previous };
    }
    const retainedPolicy = failedReads.get(url);
    // The observer's fair turns can decline admission before the SDK charges an
    // attempt. Such a deferral must not age the later admitted request.
    const policy: GitHubRequestPolicy =
      retainedPolicy && retainedPolicy.attempts > 0
        ? retainedPolicy
        : { replay: "safe-read", attempts: 0, maxAttempts: config.budget.retries + 1 };
    failedReads.set(url, policy);
    const statusFailure = (status: number) =>
      providerStatusFailure(
        status,
        status === 404 && pathname === `/repos/${config.repository}`
          ? new Date(now() + config.cadence_hours * 3600_000).toISOString()
          : null,
      );
    try {
      const response = await sdk.request({
        method: "GET",
        url,
        headers: previous?.etag ? { "if-none-match": previous.etag } : {},
        request: { portcove: policy },
      });
      await policy.admissionSettled;
      if (response.status === 304) {
        requireFact(
          previous?.etag,
          "invalid-cache",
          "provider returned 304 without a validated conditional response",
        );
        consumed.conditional_hits++;
        failedReads.delete(url);
        return { url, value: previous };
      }
      if (response.status !== 200) throw statusFailure(response.status);
      requireFact(
        (response.headers["content-type"] ?? "").includes("application/json"),
        "invalid-metadata",
        "provider response is not JSON",
      );
      // Endpoint types do not establish usable runtime JSON or domain identity.
      const body: unknown = response.data;
      requireFact(
        typeof body === "object" && body !== null,
        "invalid-metadata",
        "provider returned malformed UTF-8 JSON",
      );
      failedReads.delete(url);
      return {
        url,
        value: {
          etag: response.headers.etag ?? "",
          link: response.headers.link ?? "",
          body,
          sha256: observationHash(body),
        },
      };
    } catch (error) {
      if (error instanceof ObservationFailure) throw error;
      if (options.signal?.aborted)
        throw new ObservationFailure(
          "cancelled",
          "Observation cancelled; retain the exact continuation",
        );
      if (now() >= deadline)
        throw new ObservationFailure(
          "budget",
          "Observation opportunity exhausted during provider request",
        );
      if (error instanceof GitHubApiError) {
        if (error.code === "rate_limited") {
          throw observerGitHubRateLimit(error, now());
        }
        if (error.code === "response_limit")
          throw new ObservationFailure(
            "budget",
            "provider response exceeds the per-response byte limit",
          );
        if (error.code === "deadline_exceeded")
          throw new ObservationFailure("budget", "provider request exceeded its available time");
        // Only the local reservation above emits this code. Preserve its reason
        // so a declined request and a failed byte charge remain distinguishable.
        if (error.code === "budget_exhausted")
          throw new ObservationFailure("budget", error.message);
        if (error.code === "invalid_response")
          throw new ObservationFailure(
            "invalid-metadata",
            "provider returned malformed UTF-8 JSON",
          );
        if (error.status !== null) throw statusFailure(error.status);
      }
      throw new ObservationFailure(
        "transport",
        "provider transport failed within its retry budget",
      );
    }
  }

  async function read(
    pathname: string,
    page: number | null,
    normalize: (value: unknown) => unknown,
    { deferCheckpoint = false, useCompletePage = false } = {},
  ) {
    const url = `${apiRoot}${pathname}${page === null ? "" : `?per_page=100&page=${page}`}`;
    const replay = Object.hasOwn(pages, url);
    const result = await request(
      pathname,
      page,
      replay ? pages[url] : null,
      replay || useCompletePage,
    );
    normalize(result.value.body);
    result.value = compactPage(result.value, result.url, config, pages);
    // A truncated nonterminal page retains progress; malformed, escaping or
    // repeating pagination stays an integrity failure under the same rule.
    if (
      page !== null &&
      nextPage(result.value.link, pathname, page, config) &&
      (!Array.isArray(result.value.body) || result.value.body.length !== 100)
    )
      throw partialObservationFailure("pagination", "nonterminal page is incomplete");
    pages[result.url] = result.value;
    if (useCompletePage && !replay) tentativePages.add(result.url);
    requestOrder.push({ pathname, page, normalize, ...result });
    if (!replay && !deferCheckpoint) await retain();
    return result.value;
  }

  async function revalidate(entry: (typeof requestOrder)[number]) {
    try {
      const current = await request(entry.pathname, entry.page, entry.value);
      requireFact(
        observationHash(entry.normalize(current.value.body)) ===
          observationHash(entry.normalize(entry.value.body)) &&
          current.value.link === entry.value.link,
        "concurrent-change",
        `provider collection changed during observation: ${entry.pathname}`,
      );
      entry.value = compactPage(current.value, current.url, config, pages);
      pages[entry.url] = entry.value;
      tentativePages.delete(entry.url);
    } catch (error) {
      if (
        error instanceof ObservationFailure &&
        error.rule === "provider-status" &&
        (error.httpStatus === 404 || error.httpStatus === 410) &&
        tentativePages.has(entry.url)
      )
        error.restartContinuation = true;
      throw error;
    }
  }

  const canReuseCompletePages = options.reuseValidatedPages === true && !retained;
  let matchingReleaseFront = false;
  async function collection(
    pathname: string,
    kind: "release-headers" | "release-assets",
    normalizeItem: (value: unknown) => unknown,
    normalizeRows: (rows: unknown[], url: string) => unknown[] = (rows) => rows,
    reuseAssetPages = false,
  ): Promise<unknown[]> {
    const all = [];
    const ids = new Set();
    let chargedPages = 0;
    for (let page = 1; ; page++) {
      const url = `${apiRoot}${pathname}?per_page=100&page=${page}`;
      if (!Object.hasOwn(pages, url)) chargedPages++;
      requireFact(
        chargedPages <= config.budget.pages_per_collection,
        "budget",
        "collection batch page budget exhausted; retain the exact continuation",
      );
      const fresh = !Object.hasOwn(pages, url);
      const response = await read(
        pathname,
        page,
        (body) => {
          requireFact(
            Array.isArray(body) && body.length <= 100,
            "invalid-metadata",
            "collection page must contain at most 100 objects",
          );
          return normalizeRows(
            body.map((value: unknown) => normalizeItem(value)),
            url,
          );
        },
        {
          deferCheckpoint: true,
          useCompletePage:
            Object.hasOwn(completePages, url) &&
            (kind === "release-assets" ? reuseAssetPages : matchingReleaseFront && page > 1),
        },
      );
      if (kind === "release-headers" && page === 1 && canReuseCompletePages) {
        const previous = completePages[url];
        // A changed frontier needs the ordinary release-header collection pass.
        // Raw metadata outside the kept facts can change independently.
        matchingReleaseFront =
          isRecord(previous) &&
          previous.link === response.link &&
          (previous.sha256 === response.sha256 ||
            (typeof previous.facts_sha256 === "string" &&
              previous.facts_sha256 === response.facts_sha256));
      }
      let more: boolean;
      try {
        requireFact(
          Array.isArray(response.body) && response.body.length <= 100,
          "invalid-metadata",
          "collection page must contain at most 100 objects",
        );
        for (const item of response.body as unknown[]) {
          const id = identity(isRecord(item) ? item.id : undefined, "collection item");
          requireFact(!ids.has(id), "pagination", "collection repeated an identity across pages");
          ids.add(id);
          all.push(item);
        }
        more = nextPage(response.link, pathname, page, config);
      } catch (error) {
        if (fresh) {
          delete pages[url];
          tentativePages.delete(url);
          requestOrder.pop();
        }
        throw error;
      }
      if (fresh) await retain();
      if (!more) return all;
    }
  }

  try {
    const repositoryPath = `/repos/${config.repository}`;
    const repository = repositoryFact(
      (await read(repositoryPath, null, (value) => repositoryFact(value, config))).body,
      config,
    );
    // The kept release text is compared on validation like every other
    // fact: a changed title or read body line is a concurrent change.
    const keep = keepsText(config);
    const headers = releaseListFacts(
      await collection(
        `${repositoryPath}/releases`,
        "release-headers",
        (row) => row,
        (rows, url) => releaseListFacts(rows, keep && textPage(url)),
      ),
      keep,
    );
    const retainedReleaseIdentities = new Map<number, string>();
    if (canReuseCompletePages && !matchingReleaseFront) {
      for (const [url, page] of Object.entries(completePages)) {
        if (new URL(url).pathname !== `${repositoryPath}/releases`) continue;
        const prior = validatedPage(page, url, config, completePages);
        requireFact(
          Array.isArray(prior.body),
          "invalid-checkpoint",
          "retained release rows differ",
        );
        for (const row of prior.body as unknown[]) {
          const fact = releaseFact(row);
          requireFact(
            !retainedReleaseIdentities.has(fact.id),
            "invalid-checkpoint",
            "retained release identities repeat",
          );
          retainedReleaseIdentities.set(fact.id, observationHash(fact));
        }
      }
    }
    let selectedAssets: Set<number> | null = null;
    const releases: ProviderObservation["facts"]["releases"] = headers.map((header) => ({
      ...header,
      assets: [],
    }));
    const collected = new Set<number>();
    const checksum_sidecars: ChecksumText[] = [];
    const assetIds = new Set();
    const previousSelection = continuation.selected_asset_release_ids;
    function probe(): ProviderObservation {
      const facts = {
        repository,
        releases,
        ...(checksum_sidecars.length ? { checksum_sidecars } : {}),
      };
      return {
        format: config.format,
        config_sha256: configHash,
        port_id: config.port_id,
        started_at: continuation.started_at,
        completed_at: new Date(now()).toISOString(),
        facts_sha256: observationHash(facts),
        facts,
        consumed: continuation.consumed,
        coverage: {
          kind: "channel-candidate-assets",
          complete_release_headers: true,
          asset_release_ids: [...collected].sort((a, b) => a - b),
        },
        interval_semantics:
          "Inert Core channel-selection probe; not a completed provider observation",
        authority: "provider-observation-only",
      };
    }
    async function selectAssets(): Promise<readonly number[]> {
      const selected = await options.selectAssetReleases!(probe());
      requireFact(
        Array.isArray(selected) &&
          new Set(selected).size === selected.length &&
          selected.every(
            (id) => Number.isSafeInteger(id) && headers.some((header) => header.id === id),
          ),
        "core-selection",
        "Core requested an unknown or duplicate release identity",
      );
      return selected as readonly number[];
    }
    if (config.format === 2) {
      // Resume at the retained collection/selection frontier. Repeating the
      // empty-assets probe would replace the catalog coordinator's separately
      // bound post-assets Core cursor on every finite invocation.
      const selected = previousSelection ?? (await selectAssets());
      requireFact(
        selected.every((id) => headers.some((header) => header.id === id)),
        "core-selection",
        "Retained Core selection names an unavailable release",
      );
      selectedAssets = new Set(selected);
    }
    // Core can only skip an explicit other-platform stream after its complete
    // assets are observed. Ask again after each collection, until every current
    // candidate is covered. Each turn adds a release from the bounded headers;
    // provider requests, bytes and continuation keep their existing budgets.
    for (;;) {
      if (selectedAssets && continuation.phase === "collect") {
        continuation.selected_asset_release_ids = [...selectedAssets].sort((a, b) => a - b);
        await retain();
      }
      for (const release of releases) {
        if (collected.has(release.id) || (selectedAssets && !selectedAssets.has(release.id)))
          continue;
        const normalizeAsset = (asset: unknown) =>
          collectedAssetFact(asset, config, release.tag_name);
        const retainedIdentity = retainedReleaseIdentities.get(release.id);
        const assets = (
          await collection(
            `${repositoryPath}/releases/${release.id}/assets`,
            "release-assets",
            normalizeAsset,
            undefined,
            matchingReleaseFront ||
              (retainedIdentity !== undefined &&
                retainedIdentity === observationHash(releaseFact(release))),
          )
        ).map(normalizeAsset);
        for (const asset of assets) {
          if (assetIds.has(asset.id)) {
            const failure = new ObservationFailure(
              "invalid-metadata",
              "asset identity appears in multiple releases",
            );
            failure.restartContinuation = true;
            throw failure;
          }
          assetIds.add(asset.id);
        }
        release.assets = assets.filter(isUploadedAsset);
        collected.add(release.id);
      }
      if (!selectedAssets) break;
      const requested = await selectAssets();
      const added = requested.filter((id) => !selectedAssets.has(id));
      if (added.length === 0) break;
      for (const id of added) selectedAssets.add(id);
    }
    if (selectedAssets) {
      const ordered = [...selectedAssets].sort((a, b) => a - b);
      if (previousSelection && observationHash(previousSelection) !== observationHash(ordered)) {
        continuation.phase = "collect";
        continuation.validation_cursor = 0;
        continuation.first_validated_at = null;
        continuation.last_validated_at = null;
        continuation.validation_order_sha256 = null;
      }
      continuation.selected_asset_release_ids = ordered;
      for (const [url, page] of Object.entries(pages)) {
        const id = new URL(url).pathname.match(/\/releases\/(\d+)\/assets$/u)?.[1];
        if (id && !selectedAssets.has(Number(id))) {
          prior[url] = page;
          priorContexts.set(url, pages);
          delete pages[url];
          tentativePages.delete(url);
        }
      }
      await retain();
    }
    const requestedChecksums = (await options.selectChecksumSources?.(probe())) ?? [];
    requireFact(
      requestedChecksums.length <= 128 &&
        new Set(requestedChecksums.map((s) => s.asset_id)).size === requestedChecksums.length,
      "core-selection",
      "Core checksum dependencies repeat or exceed their bound",
    );
    const expectedChecksumPaths = requestedChecksums
      .map((source) => `${apiRoot}${repositoryPath}/releases/assets/${source.asset_id}`)
      .sort();
    const retainedChecksumPaths = Object.keys(pages)
      .filter((url) => /\/releases\/assets\/\d+$/u.test(new URL(url).pathname))
      .sort();
    if (
      continuation.phase === "validate" &&
      observationHash(expectedChecksumPaths) !== observationHash(retainedChecksumPaths)
    ) {
      continuation.phase = "collect";
      continuation.validation_cursor = 0;
      continuation.first_validated_at = null;
      continuation.last_validated_at = null;
      continuation.validation_order_sha256 = null;
      await retain();
    }
    // Checksum transport needs current response identities before following an
    // exact asset reference. Keep the normal final validation pass as well.
    if (requestedChecksums.length && continuation.phase === "collect") {
      for (const entry of requestOrder) {
        if (!tentativePages.has(entry.url)) continue;
        await revalidate(entry);
        await retain();
      }
    }
    const checksumPaths = new Set<string>();
    for (const source of requestedChecksums) {
      const release = releases.find((release) => release.id === source.release_id);
      const asset = release?.assets.find((asset) => asset.id === source.asset_id);
      requireFact(
        asset && asset.size <= 1024 * 1024,
        "core-selection",
        "Core checksum dependency is outside collected assets or its byte bound",
      );
      const pathname = `${repositoryPath}/releases/assets/${source.asset_id}`;
      checksumPaths.add(`${apiRoot}${pathname}`);
      const page = await read(pathname, null, (body) => {
        requireFact(
          typeof body === "string" && Buffer.byteLength(body) <= 1024 * 1024,
          "invalid-metadata",
          "Checksum text exceeds its bound",
        );
        return body;
      });
      checksum_sidecars.push({ ...source, text: page.body as string });
    }
    for (const url of Object.keys(pages)) {
      if (/\/releases\/assets\/\d+$/u.test(new URL(url).pathname) && !checksumPaths.has(url))
        delete pages[url];
    }
    if (continuation.asset_redirects)
      for (const url of Object.keys(continuation.asset_redirects)) {
        if (!checksumPaths.has(url)) delete continuation.asset_redirects[url];
      }
    await retain();
    // GitHub provides no atomic repository snapshot. Revalidate every consumed
    // page and preserve the observation interval; any detected change aborts.
    if (selectedAssets) {
      // Adaptive rounds may collect [newest, rolling, preceding-stable], while
      // resume reconstructs the frontier in header order. Bind validation to a
      // canonical order, keeping repository/header pages ahead of their assets.
      const positions = new Map(headers.map((header, index) => [header.id, index]));
      const position = (entry: (typeof requestOrder)[number]) => {
        const id = entry.pathname.match(/\/releases\/(\d+)\/assets$/u)?.[1];
        if (/\/releases\/assets\/\d+$/u.test(entry.pathname)) return headers.length;
        return id ? positions.get(Number(id))! : -1;
      };
      requestOrder.sort(
        (left, right) => position(left) - position(right) || (left.page ?? 0) - (right.page ?? 0),
      );
    }
    if (continuation.phase === "collect") {
      continuation.phase = "validate";
      continuation.validation_order_sha256 = observationHash(
        requestOrder.map((entry) => entry.url),
      );
      await retain();
    }
    requireFact(
      continuation.validation_cursor <= requestOrder.length &&
        continuation.validation_order_sha256 ===
          observationHash(requestOrder.map((entry) => entry.url)),
      "invalid-checkpoint",
      "validation cursor exceeds the reconstructed collection",
    );
    for (let index = continuation.validation_cursor; index < requestOrder.length; index++) {
      const entry = requestOrder[index]!;
      await revalidate(entry);
      const validationClock = now();
      requireFact(
        validationClock >= started &&
          validationClock >= Date.parse(continuation.last_validated_at ?? continuation.started_at),
        "clock-or-budget",
        "observation clock moved backwards during validation",
      );
      continuation.validation_cursor = index + 1;
      continuation.last_validated_at = new Date(validationClock).toISOString();
      continuation.first_validated_at ??= continuation.last_validated_at;
      await retain();
    }
    if (options.signal?.aborted)
      throw new ObservationFailure("cancelled", "Observation cancelled before completion");
    const completed = Date.parse(continuation.last_validated_at!);
    requireFact(
      completed >= Date.parse(continuation.started_at) &&
        completed <= now() &&
        now() >= started &&
        now() - started <= config.budget.duration_ms,
      "clock-or-budget",
      "observation clock moved backwards or exceeded its deadline",
    );
    const facts = {
      repository,
      releases,
      ...(checksum_sidecars.length ? { checksum_sidecars } : {}),
    };
    return {
      observation: {
        format: config.format,
        config_sha256: configHash,
        port_id: config.port_id,
        started_at: continuation.started_at,
        completed_at: new Date(completed).toISOString(),
        validation_started_at: continuation.first_validated_at,
        facts_sha256: observationHash(facts),
        facts,
        ...(selectedAssets
          ? {
              coverage: {
                kind: "channel-candidate-assets" as const,
                complete_release_headers: true as const,
                asset_release_ids: [...selectedAssets].sort((a, b) => a - b),
              },
            }
          : {}),
        consumed: continuation.consumed,
        batch_consumed: consumed,
        interval_semantics:
          "Independently revalidated pages over the retained observation interval; not an atomic provider snapshot",
        authority: "provider-observation-only",
      },
      cache: { format: 1, config_sha256: configHash, pages },
    };
  } catch (error) {
    if (error instanceof ObservationFailure) {
      if (
        error.rule === "concurrent-change" ||
        error.restartContinuation ||
        (tentativePages.size > 0 &&
          error.statedCoverage !== "partial" &&
          ["core-selection", "invalid-metadata", "pagination"].includes(error.rule))
      ) {
        continuation.phase = "restart";
        continuation.validation_cursor = 0;
        continuation.last_validated_at = null;
        continuation.first_validated_at = null;
        continuation.validation_order_sha256 = null;
      }
      recordProgress();
      error.continuation = structuredClone(continuation);
    }
    throw error;
  } finally {
    options.onAttemptUsage?.({ ...consumed });
  }
}
