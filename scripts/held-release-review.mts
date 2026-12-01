import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { readCatalogSource, type AuthoredPort } from "./catalog-authoring.mts";
import type { AcquisitionRestriction } from "./catalog-acquisition-restrictions.mts";
import { GitHubApiError } from "./github-operation.mts";
import { isRecord } from "./runtime-values.mts";

/**
 * Read-only review report for repositories with a release-scoped download hold
 * (design: docs/design/RELEASE-CLASS-HOLDS.md, section 2.1, slice S0).
 *
 * A person, or an authorized agent session, runs it on demand at each review
 * pass (twice a day, owner decision D2). No workflow, schedule, observer or
 * publication pipeline runs it. It derives every repository whose listings
 * carry a download hold scoped by exact release tags from the committed catalog
 * source, reads each repository's upstream release list directly from the
 * provider REST API, and lists every release that no hold names and that was
 * published since `--since`. It writes nothing and decides nothing: a listed
 * release is a prompt for the reviewer, who prepares any "hold this tag" change
 * as an ordinary reviewed pull request.
 *
 * Reading: GitHub orders the release list by creation time (the release
 * commit's date), not by publication, so a release published in the window
 * can sit lower on a page or on a later page. Every page is therefore read
 * until a short page ends the list, and each page is filtered by
 * `published_at` as a whole.
 *
 * Release text, tags and asset names are upstream content and untrusted. They
 * are reduced to one line without control or invisible format characters and
 * without backticks, bounded in length, and in the human form quoted as code
 * so markdown, HTML, mentions, issue references and closing keywords stay
 * inert when the report is pasted into an issue.
 */

/** GitHub's maximum `per_page` for the release list (provider fact). */
export const releasePageSize = 100;
/**
 * Pages read per repository in one pass: its whole release list up to 1,000
 * releases. At the bound the repository is reported as `page-budget`
 * (incomplete) for review by hand, never truncated silently.
 */
export const maximumReleasePages = 10;
/** Characters (grapheme clusters) kept of one upstream text line; the release page has the rest. */
export const maximumEvidenceCharacters = 240;
/** Default `--since`: one missed pass of a twice-daily, uneven schedule. */
export const defaultSinceHours = 36;
const hour = 3_600_000;

export interface HeldListing {
  port_id: string;
  carrier: "listing" | "managed";
  hold_ids: string[];
  tracking_issues: number[];
  tags: string[];
}
export interface HeldRepository {
  /** `provider:owner/name`, lowercase; one entry per upstream repository. */
  key: string;
  provider: "github" | "unsupported";
  repository: string;
  listings: HeldListing[];
}

export interface UpstreamAsset {
  name: string;
  size: number;
}
export interface UpstreamRelease {
  tag: string;
  draft: boolean;
  prerelease: boolean;
  published_at: string | null;
  html_url: string | null;
  body: string | null;
  assets: UpstreamAsset[];
}
export type ReadErrorKind =
  | "not-found"
  | "rate-limited"
  | "forbidden"
  | "transport"
  | "invalid-response"
  | "page-budget"
  | "unsupported-provider";
export class ReleaseReadError extends Error {
  readonly kind: ReadErrorKind;
  readonly status: number | null;
  constructor(kind: ReadErrorKind, message: string, status: number | null = null) {
    super(message);
    this.name = "ReleaseReadError";
    this.kind = kind;
    this.status = status;
  }
}
/** One provider page (1-based) of the repository's release list, newest created first. */
export type ReleasePageReader = (repository: string, page: number) => Promise<unknown>;

export interface ReportedRelease {
  tag: string;
  published_at: string;
  age_hours: number;
  prerelease: boolean;
  /** Present only when some, but not all, holding listings name the tag. */
  held_on?: { listings: number; of: number };
  url: string | null;
  assets: UpstreamAsset[];
  /** First non-blank body line, neutralised; null when the body is empty. */
  first_body_line: string | null;
}
export interface RepositoryReport {
  repository: string;
  provider: HeldRepository["provider"];
  listings: string[];
  hold_ids: string[];
  held_tags: string[];
  tracking_issues: number[];
  read:
    | {
        status: "read";
        pages: number;
        releases: number;
        held_releases: number;
        unpublished: number;
      }
    | { status: "error"; kind: ReadErrorKind; http_status: number | null; message: string };
  new_releases: ReportedRelease[];
}
export interface ReviewReport {
  format_version: 1;
  pass_time: string;
  since: string;
  since_source: "explicit" | "default";
  /** Every repository was read; the exit status follows this. */
  complete: boolean;
  repositories: RepositoryReport[];
}

const sorted = (values: Iterable<string>) =>
  [...new Set(values)].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
const numeric = (values: Iterable<number>) => [...new Set(values)].sort((a, b) => a - b);

/**
 * The repository a listing downloads from, as Core resolves it
 * (`release_url`, else `project_url`). Only github.com is read here; any other
 * host is kept and reported as `unsupported-provider` rather than skipped.
 */
export function listingRepository(url: unknown): Pick<HeldRepository, "provider" | "repository"> {
  if (typeof url !== "string") return { provider: "unsupported", repository: "(no upstream URL)" };
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return { provider: "unsupported", repository: url };
  }
  const parts = parsed.pathname.split("/").filter(Boolean);
  const name = parts[1]?.replace(/\.git$/u, "");
  const segment = /^[A-Za-z0-9_.-]{1,100}$/u;
  if (
    parsed.protocol === "https:" &&
    parsed.hostname === "github.com" &&
    !parsed.username &&
    !parsed.password &&
    !parsed.port &&
    parts[0] &&
    name &&
    segment.test(parts[0]) &&
    segment.test(name) &&
    ![".", ".."].includes(parts[0]) &&
    ![".", ".."].includes(name)
  )
    return { provider: "github", repository: `${parts[0]}/${name}` };
  return { provider: "unsupported", repository: `${parsed.hostname}${parsed.pathname}` };
}

function releaseHolds(list: unknown) {
  return (Array.isArray(list) ? (list as AcquisitionRestriction[]) : []).filter(
    (restriction) =>
      restriction.effect === "hold" &&
      (restriction.operations === undefined || restriction.operations.includes("download")) &&
      (restriction.scope?.releases?.length ?? 0) > 0,
  );
}

/**
 * Every repository with a release-scoped download hold, from catalog data.
 * Listing holds use the listing's download repository; managed holds use the
 * definition's release repository. Several listings sharing a repository give
 * one entry.
 */
export function heldRepositories(records: readonly AuthoredPort[]): HeldRepository[] {
  const byKey = new Map<string, HeldRepository>();
  const add = (target: Pick<HeldRepository, "provider" | "repository">, listing: HeldListing) => {
    const key = `${target.provider}:${target.repository.toLowerCase()}`;
    const entry = byKey.get(key) ?? { key, ...target, listings: [] };
    entry.listings.push(listing);
    byKey.set(key, entry);
  };
  const held = (
    port_id: string,
    carrier: HeldListing["carrier"],
    holds: AcquisitionRestriction[],
  ): HeldListing => ({
    port_id,
    carrier,
    hold_ids: sorted(holds.map((hold) => hold.id)),
    tracking_issues: numeric(
      holds.flatMap((hold) =>
        typeof hold.tracking_issue === "number" ? [hold.tracking_issue] : [],
      ),
    ),
    tags: sorted(holds.flatMap((hold) => hold.scope?.releases ?? [])),
  });
  for (const record of records) {
    const listing = record.listing as Record<string, unknown>;
    const id = String(listing.id);
    const listed = releaseHolds(listing.restrictions);
    if (listed.length)
      add(
        listingRepository(listing.release_url ?? listing.project_url),
        held(id, "listing", listed),
      );
    const integration = isRecord(record.integration) ? record.integration : undefined;
    const managed = releaseHolds(integration?.acquisition_restrictions);
    if (managed.length) {
      const release = isRecord(integration?.release) ? integration.release : {};
      const provider = release.provider ?? "github";
      add(
        provider === "github" && typeof release.repository === "string"
          ? listingRepository(`https://github.com/${release.repository}`)
          : {
              provider: "unsupported",
              repository: `${JSON.stringify(provider)}:${JSON.stringify(release.repository)}`,
            },
        held(id, "managed", managed),
      );
    }
  }
  return [...byKey.values()]
    .map((entry) => ({
      ...entry,
      listings: entry.listings.toSorted((a, b) =>
        `${a.port_id}\u0000${a.carrier}` < `${b.port_id}\u0000${b.carrier}` ? -1 : 1,
      ),
    }))
    .toSorted((a, b) => (a.key < b.key ? -1 : 1));
}

/**
 * One inert line of untrusted upstream text: line breaks, control and
 * invisible format characters (including bidirectional overrides; joiners stay
 * inside emoji and scripts) removed,
 * backticks replaced so a code quote cannot be closed, whitespace collapsed and
 * the length bounded with a visible marker.
 */
const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });
export function neutralizeUpstreamText(value: string) {
  const text = value
    .replace(/(?![\u200C\u200D])[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, " ")
    .replaceAll("`", "'")
    .replace(/\s+/gu, " ")
    .trim();
  const characters = Array.from(graphemes.segment(text), (part) => part.segment);
  return characters.length > maximumEvidenceCharacters
    ? `${characters.slice(0, maximumEvidenceCharacters - 1).join("")}…`
    : text;
}

/** First non-blank line of a release body, neutralised; null when there is none. */
export function firstBodyLine(body: string | null) {
  const line = (body ?? "")
    .split(/\r\n|[\n\r\u0085\p{Zl}\p{Zp}]/u)
    .find((candidate) => neutralizeUpstreamText(candidate).length > 0);
  return line === undefined ? null : neutralizeUpstreamText(line);
}

const timestamp = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d{1,9})?)?(?:Z|[+-]\d{2}:\d{2})$/u;
const epoch = (value: string | null) =>
  value !== null && timestamp.test(value) ? Date.parse(value) : Number.NaN;

function upstreamRelease(value: unknown): UpstreamRelease {
  if (
    !isRecord(value) ||
    typeof value.tag_name !== "string" ||
    value.tag_name.length === 0 ||
    (value.published_at !== null &&
      (typeof value.published_at !== "string" || !timestamp.test(value.published_at))) ||
    (value.body !== null && value.body !== undefined && typeof value.body !== "string") ||
    !Array.isArray(value.assets)
  )
    throw new ReleaseReadError("invalid-response", "A release entry has an unexpected shape.");
  const assets = value.assets.map((asset: unknown) => {
    if (!isRecord(asset) || typeof asset.name !== "string" || !Number.isSafeInteger(asset.size))
      throw new ReleaseReadError("invalid-response", "A release asset has an unexpected shape.");
    return { name: asset.name, size: Number(asset.size) };
  });
  return {
    tag: value.tag_name,
    draft: value.draft === true,
    prerelease: value.prerelease === true,
    published_at: value.published_at,
    html_url: typeof value.html_url === "string" ? value.html_url : null,
    body: typeof value.body === "string" ? value.body : null,
    assets,
  };
}

/**
 * Releases published at or after `since`, newest published first. The whole
 * list is read, up to a short page, because creation order says nothing about
 * publication time; each page is filtered as a whole.
 */
export async function readReleasesSince(
  repository: string,
  since: number,
  readPage: ReleasePageReader,
) {
  const releases: UpstreamRelease[] = [];
  let pages = 0;
  let read = 0;
  let unpublished = 0;
  for (;;) {
    if (pages >= maximumReleasePages)
      throw new ReleaseReadError(
        "page-budget",
        `The release list is longer than ${maximumReleasePages} pages of ${releasePageSize}; review it on the provider's release page.`,
      );
    const page: unknown = await readPage(repository, ++pages);
    if (!Array.isArray(page))
      throw new ReleaseReadError("invalid-response", "The release list is not an array.");
    if (page.length > releasePageSize)
      throw new ReleaseReadError(
        "invalid-response",
        "The release list page is larger than requested.",
      );
    const entries = page.map(upstreamRelease);
    read += entries.length;
    unpublished += entries.filter(
      (release) => release.draft || release.published_at === null,
    ).length;
    const newer = entries.filter(
      (release) =>
        !release.draft && release.published_at !== null && epoch(release.published_at) >= since,
    );
    releases.push(...newer);
    if (entries.length < releasePageSize) break;
  }
  const unique = new Map(releases.map((release) => [release.tag, release]));
  return {
    pages,
    read,
    unpublished,
    releases: [...unique.values()].toSorted(
      (a, b) => epoch(b.published_at) - epoch(a.published_at) || (a.tag < b.tag ? -1 : 1),
    ),
  };
}

function classify(error: unknown): ReleaseReadError {
  if (error instanceof ReleaseReadError) return error;
  if (error instanceof GitHubApiError) {
    const status = error.status;
    if (error.code === "rate_limited" || status === 429)
      return new ReleaseReadError("rate-limited", "The provider rate limit is exhausted.", status);
    if (status === 404)
      return new ReleaseReadError(
        "not-found",
        "The repository or its release list was not found.",
        status,
      );
    if (status === 401 || status === 403)
      return new ReleaseReadError(
        "forbidden",
        "The provider refused the read; check this session's GitHub REST access or GITHUB_TOKEN / GH_TOKEN.",
        status,
      );
    if (error.code === "invalid_response" || error.code === "response_limit")
      return new ReleaseReadError(
        "invalid-response",
        "The provider response was not usable.",
        status,
      );
    return new ReleaseReadError(
      "transport",
      `The release list could not be read (${error.code}).`,
      status,
    );
  }
  return new ReleaseReadError("transport", "The release list could not be read.");
}

const releaseUrl = (repository: string, release: UpstreamRelease) => {
  const prefix = `https://github.com/${repository}/releases/tag/`;
  return release.html_url?.toLowerCase().startsWith(prefix.toLowerCase()) &&
    !/[\s`<>"]/u.test(release.html_url)
    ? release.html_url
    : null;
};

export async function heldReleaseReview(input: {
  repositories: readonly HeldRepository[];
  readPage: ReleasePageReader;
  now: number;
  since?: number;
}): Promise<ReviewReport> {
  const since = input.since ?? input.now - defaultSinceHours * hour;
  const repositories: RepositoryReport[] = [];
  for (const entry of input.repositories) {
    const holders = entry.listings.length;
    const namedBy = new Map<string, number>();
    for (const listing of entry.listings)
      for (const tag of listing.tags) namedBy.set(tag, (namedBy.get(tag) ?? 0) + 1);
    const base = {
      repository: entry.repository,
      provider: entry.provider,
      listings: sorted(entry.listings.map((listing) => listing.port_id)),
      hold_ids: sorted(entry.listings.flatMap((listing) => listing.hold_ids)),
      held_tags: sorted(namedBy.keys()),
      tracking_issues: numeric(entry.listings.flatMap((listing) => listing.tracking_issues)),
    };
    try {
      if (entry.provider !== "github")
        throw new ReleaseReadError(
          "unsupported-provider",
          "This report reads GitHub release lists only; review this repository by hand.",
        );
      const result = await readReleasesSince(entry.repository, since, input.readPage);
      const fresh = result.releases.filter((release) => namedBy.get(release.tag) !== holders);
      repositories.push({
        ...base,
        read: {
          status: "read",
          pages: result.pages,
          releases: result.read,
          held_releases: result.releases.length - fresh.length,
          unpublished: result.unpublished,
        },
        new_releases: fresh.map((release) => {
          const named = namedBy.get(release.tag) ?? 0;
          return {
            tag: neutralizeUpstreamText(release.tag),
            published_at: release.published_at!,
            age_hours: Math.floor((input.now - epoch(release.published_at)) / hour),
            prerelease: release.prerelease,
            ...(named ? { held_on: { listings: named, of: holders } } : {}),
            url: releaseUrl(entry.repository, release),
            assets: release.assets.map((asset) => ({
              name: neutralizeUpstreamText(asset.name),
              size: asset.size,
            })),
            first_body_line: firstBodyLine(release.body),
          };
        }),
      });
    } catch (error) {
      const failure = classify(error);
      repositories.push({
        ...base,
        read: {
          status: "error",
          kind: failure.kind,
          http_status: failure.status,
          message: failure.message,
        },
        new_releases: [],
      });
    }
  }
  return {
    format_version: 1,
    pass_time: new Date(input.now).toISOString(),
    since: new Date(since).toISOString(),
    since_source: input.since === undefined ? "default" : "explicit",
    complete: repositories.every((entry) => entry.read.status === "read"),
    repositories,
  };
}

const code = (value: string) => `\`${value || "(empty)"}\``;
const age = (hours: number) =>
  hours < 48 ? `${hours} h` : `${Math.floor(hours / 24)} d ${hours % 24} h`;
const size = (bytes: number) =>
  bytes >= 1024 * 1024
    ? `${(bytes / (1024 * 1024)).toFixed(1)} MiB`
    : bytes >= 1024
      ? `${(bytes / 1024).toFixed(1)} KiB`
      : `${bytes} B`;

/**
 * Markdown for the review comment on the tracking issue. Every upstream value
 * is a code quote and issue numbers are quoted too, so pasting it creates no
 * mention, cross-reference or closing keyword.
 */
export function renderHeldReleaseReview(report: ReviewReport) {
  const lines = [
    `**Held-release review pass ${report.pass_time}**`,
    "",
    `Since ${report.since} (${report.since_source === "explicit" ? "--since" : `default ${defaultSinceHours} h`}). Next pass: \`--since ${report.pass_time}\``,
  ];
  for (const entry of report.repositories) {
    lines.push(
      "",
      `### ${code(entry.repository)}`,
      "",
      `Holds ${entry.hold_ids.map(code).join(", ")} name ${entry.held_tags.length} tags on ${entry.listings.length} listings. Tracking: ${entry.tracking_issues.map((issue) => code(`#${issue}`)).join(", ") || "none"}.`,
    );
    if (entry.read.status === "error") {
      lines.push(
        "",
        `**Not read: ${entry.read.kind}${entry.read.http_status === null ? "" : ` (HTTP ${entry.read.http_status})`}.** ${entry.read.message}`,
      );
      continue;
    }
    const { read } = entry;
    lines.push(
      `Read ${read.pages} page(s) holding ${read.releases} releases${read.unpublished ? ` (${read.unpublished} unpublished drafts ignored)` : ""}. Published since then and named by the holds: ${read.held_releases}.`,
    );
    if (!entry.new_releases.length) {
      lines.push(
        "",
        `Nothing new: no release outside the holds was published since ${report.since}.`,
      );
      continue;
    }
    lines.push(
      "",
      `New releases not named by a hold (${entry.new_releases.length}), newest first:`,
      "",
    );
    for (const release of entry.new_releases) {
      lines.push(
        `- ${code(release.tag)}: published ${release.published_at} (${age(release.age_hours)} ago), ${release.prerelease ? "prerelease" : "not prerelease"}${release.held_on ? `, held on ${release.held_on.listings} of ${release.held_on.of} listings` : ""}`,
        ...(release.url ? [`  - Release: <${release.url}>`] : []),
        `  - Assets: ${release.assets.map((asset) => `${code(asset.name)} ${size(asset.size)}`).join(", ") || "none"}`,
        `  - First body line (upstream text, untrusted): ${release.first_body_line === null ? "none" : code(release.first_body_line)}`,
      );
    }
  }
  return `${lines.join("\n")}\n`;
}

/** Strict `--since`: an ISO 8601 time with a zone, or a relative `<N>h` / `<N>d`. */
export function parseSince(value: string, now: number) {
  const relative = /^([1-9][0-9]{0,5})([hd])$/u.exec(value);
  const time = relative
    ? now - Number(relative[1]) * (relative[2] === "d" ? 24 : 1) * hour
    : epoch(value);
  if (!Number.isFinite(time))
    throw new Error(
      `--since needs an ISO 8601 time with a zone (2026-11-30T06:00:00Z) or a relative 36h / 14d; got ${JSON.stringify(value)}.`,
    );
  if (time > now) throw new Error("--since is in the future.");
  return time;
}

const usage =
  "Usage: node scripts/held-release-review.mts [--since TIME|<N>h|<N>d] [--json]\n" +
  `Without --since the window is the last ${defaultSinceHours} hours. Sends GITHUB_TOKEN (or GH_TOKEN) if set, for reading only; otherwise anonymous.`;

export function parseArguments(argv: readonly string[], now: number) {
  const options: { json: boolean; since?: number; help: boolean } = { json: false, help: false };
  for (let index = 0; index < argv.length; index++) {
    const argument = argv[index];
    if (argument === "--json" && !options.json) options.json = true;
    else if (argument === "--help" || argument === "-h") options.help = true;
    else if (argument === "--since" && options.since === undefined) {
      const value = argv[++index];
      if (!value) throw new Error(usage);
      options.since = parseSince(value, now);
    } else throw new Error(usage);
  }
  return options;
}

/** The live GitHub reader: anonymous unless a token is given, GET of release lists only. */
export async function githubReleasePageReader(options: {
  token?: string;
  fetch?: typeof globalThis.fetch;
  deadlineMs?: number;
}): Promise<ReleasePageReader> {
  const { createGitHubClient } = await import("./github-client.mts");
  const deadline = performance.now() + (options.deadlineMs ?? 120_000);
  const sdk = await createGitHubClient({
    credential: options.token ? { kind: "explicit", token: options.token } : { kind: "anonymous" },
    deadline,
    environmentProxy: !options.fetch,
    ...(options.fetch ? { fetch: options.fetch } : {}),
    headers: { accept: "application/vnd.github+json", "x-github-api-version": "2022-11-28" },
    allowRequest: (method, url) =>
      method === "GET" &&
      /^\/repos\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/releases$/u.test(url.pathname),
  });
  return async (repository, page) => {
    const response = await sdk.request({
      method: "GET",
      url: `/repos/${repository}/releases`,
      per_page: releasePageSize,
      page,
      request: { portcove: { replay: "safe-read", attempts: 0 } },
    });
    return response.data as unknown;
  };
}

/** The optional read token: `GITHUB_TOKEN`, else `GH_TOKEN`; blank values are absent. */
export function readToken(environment: NodeJS.ProcessEnv) {
  return environment.GITHUB_TOKEN?.trim() || environment.GH_TOKEN?.trim() || undefined;
}

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

export async function main(
  argv: readonly string[],
  environment: NodeJS.ProcessEnv = process.env,
  repositoryRoot = root,
  now = Date.now(),
): Promise<{ output: string; exitCode: number }> {
  const options = parseArguments(argv, now);
  if (options.help) return { output: `${usage}\n`, exitCode: 0 };
  const { records } = readCatalogSource(join(repositoryRoot, "crates/portcove-core/catalog"));
  const token = readToken(environment);
  let readPage: ReleasePageReader;
  try {
    readPage = await githubReleasePageReader(token ? { token } : {});
  } catch (error) {
    if (isRecord(error) && error.code === "ERR_MODULE_NOT_FOUND")
      throw new Error(
        "Reading release lists needs the repository's installed packages; run pnpm install.",
        { cause: error },
      );
    throw error;
  }
  const report = await heldReleaseReview({
    repositories: heldRepositories(records),
    readPage,
    now,
    ...(options.since === undefined ? {} : { since: options.since }),
  });
  return {
    output: options.json ? `${JSON.stringify(report, null, 2)}\n` : renderHeldReleaseReview(report),
    exitCode: report.complete ? 0 : 1,
  };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const { output, exitCode } = await main(process.argv.slice(2));
    process.stdout.write(output);
    process.exitCode = exitCode;
  } catch (error) {
    process.stderr.write(`${error instanceof Error ? error.message : String(error)}\n`);
    process.exitCode = 2;
  }
}
