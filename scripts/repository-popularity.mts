/**
 * GitHub stars for each listing's own project repository (#251, #1553).
 *
 * Popularity is a labeled repository fact, never a quality, release or
 * admission input. It has its own checkpoint lane, clocks and freshness, so a
 * star-count change cannot invalidate release facts, artifact identity or a
 * recommendation. One read serves every listing whose project URL names the
 * same repository; the count stays attributed to that exact repository.
 */
import { isRecord } from "./runtime-values.mts";

export const repositoryPopularityPolicy = "github-project-stars-v1";
/** Listing format that can carry `project_popularity`. */
export const projectPopularityListingFormat = 22;
/** A delivered count is current for this long after its last successful read. */
export const repositoryPopularityFreshDays = 7;
/** Bounded number of tracked projects; the catalog holds about 2,500. */
export const repositoryPopularityMaximum = 16384;

/** Repositories per verified GraphQL read; one admitted request each. */
export const repositoryPopularityBatchSize = 100;

const slugPattern = /^[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}\/[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}$/u;
const reasonPattern = /^[a-z0-9-]{1,96}$/u;

export type RepositoryPopularityOutcome = "observed" | "unavailable" | "held";

export interface RepositoryPopularityProgress {
  /** Provider identity pinned at the first successful read; never rebaselined. */
  repository_id: number | null;
  last_attempt_at: string;
  outcome: RepositoryPopularityOutcome;
  reason: string | null;
  next_due_at: string;
  /** Validator of the complete response that produced `last_success`. */
  etag: string | null;
  last_success: {
    /** Last successful read or conditional revalidation. */
    observed_at: string;
    /** Current canonical location; may differ from the listing URL after a rename. */
    full_name: string;
    stargazers_count: number;
  } | null;
}

export type RepositoryPopularityRead =
  | { status: "observed"; etag: string | null; body: unknown }
  | { status: "not-modified" }
  | { status: "unavailable"; reason: string };

export interface RepositoryPopularitySubject {
  /** Lowercase `owner/name` from the listing's GitHub project URL. */
  key: string;
  slug: string;
  port_ids: string[];
}

/** The project repository named by a listing's GitHub project URL, or nothing. */
export function listingProjectRepository(listing: unknown): string | undefined {
  if (!isRecord(listing) || typeof listing.project_url !== "string") return undefined;
  let url: URL;
  try {
    url = new URL(listing.project_url);
  } catch {
    return undefined;
  }
  if (url.protocol !== "https:" || url.hostname.toLowerCase() !== "github.com") return undefined;
  const parts = url.pathname.split("/").filter(Boolean);
  if (parts.length < 2) return undefined;
  const slug = `${parts[0]}/${parts[1]!.replace(/\.git$/iu, "")}`;
  return slugPattern.test(slug) ? slug : undefined;
}

/** Every GitHub project repository in the listing directory, with all its listings. */
export function repositoryPopularitySubjects(listings: readonly unknown[]) {
  const subjects = new Map<string, RepositoryPopularitySubject>();
  for (const listing of listings) {
    if (!isRecord(listing) || typeof listing.id !== "string") continue;
    const slug = listingProjectRepository(listing);
    if (!slug) continue;
    const key = slug.toLowerCase();
    const subject = subjects.get(key) ?? { key, slug, port_ids: [] };
    subject.port_ids.push(listing.id);
    subjects.set(key, subject);
  }
  for (const subject of subjects.values()) subject.port_ids.sort();
  return [...subjects.values()].sort((a, b) => a.key.localeCompare(b.key, "en"));
}

/**
 * Spread renewals so the catalog does not return as one burst. About 2,500
 * projects over a 72–95 hour cycle needs roughly 30 reads an hour; unchanged
 * repositories answer conditional reads with 304.
 */
export function repositoryPopularityCadenceHours(key: string) {
  let spread = 0;
  for (const character of key) spread = (spread * 31 + character.charCodeAt(0)) % 24;
  return 72 + spread;
}

/** New projects first, then the longest-unattempted due ones; nothing starves. */
export function dueRepositoryPopularitySubjects(
  subjects: readonly RepositoryPopularitySubject[],
  progress: Readonly<Record<string, RepositoryPopularityProgress>>,
  now: number,
) {
  return subjects
    .filter(({ key }) => {
      const entry = progress[key];
      return !entry || Date.parse(entry.next_due_at) <= now;
    })
    .sort(
      (a, b) =>
        (progress[a.key]?.last_attempt_at ?? "").localeCompare(
          progress[b.key]?.last_attempt_at ?? "",
        ) || a.key.localeCompare(b.key, "en"),
    );
}

function unavailable(
  previous: RepositoryPopularityProgress | undefined,
  at: string,
  reason: string,
  next: number,
): RepositoryPopularityProgress {
  // A held identity conflict stays held until a read proves the pinned ID again.
  if (previous?.outcome === "held")
    return {
      ...previous,
      last_attempt_at: at,
      // Held conflicts need a catalog correction; keep their weekly cadence.
      next_due_at: new Date(Date.parse(at) + 7 * 24 * 3_600_000).toISOString(),
    };
  return {
    repository_id: previous?.repository_id ?? null,
    last_attempt_at: at,
    outcome: "unavailable",
    reason,
    next_due_at: new Date(next).toISOString(),
    // Last-good values stay with their own clock and validator.
    etag: previous?.etag ?? null,
    last_success: previous?.last_success ?? null,
  };
}

/** One attempt's durable result. Identity is pinned; a different repository
 * at the same path is held and never inherits the earlier history. */
export function recordRepositoryPopularityAttempt(
  subject: RepositoryPopularitySubject,
  read: RepositoryPopularityRead,
  previous: RepositoryPopularityProgress | undefined,
  now: number,
  retryHours: number,
): RepositoryPopularityProgress {
  const at = new Date(now).toISOString();
  const renewed = now + repositoryPopularityCadenceHours(subject.key) * 3_600_000;
  if (read.status === "unavailable")
    return unavailable(
      previous,
      at,
      reasonPattern.test(read.reason) ? read.reason : "provider-unavailable",
      now + retryHours * 3_600_000,
    );
  if (read.status === "not-modified") {
    // A 304 proves only that the exact representation behind the stored
    // validator is unchanged. Without that retained count it proves nothing.
    if (!previous?.etag || !previous.last_success || previous.outcome === "held")
      return unavailable(previous, at, "conditional-without-count", now + retryHours * 3_600_000);
    return {
      ...previous,
      last_attempt_at: at,
      outcome: "observed",
      reason: null,
      next_due_at: new Date(renewed).toISOString(),
      last_success: { ...previous.last_success, observed_at: at },
    };
  }
  const body = read.body;
  if (
    !isRecord(body) ||
    !Number.isSafeInteger(body.id) ||
    Number(body.id) <= 0 ||
    typeof body.full_name !== "string" ||
    !slugPattern.test(body.full_name) ||
    !Number.isSafeInteger(body.stargazers_count) ||
    Number(body.stargazers_count) < 0
  )
    return unavailable(previous, at, "invalid-metadata", now + retryHours * 3_600_000);
  const id = Number(body.id);
  if (previous?.repository_id != null && previous.repository_id !== id)
    return {
      repository_id: previous.repository_id,
      last_attempt_at: at,
      outcome: "held",
      reason: "repository-identity-changed",
      next_due_at: new Date(now + 7 * 24 * 3_600_000).toISOString(),
      etag: null,
      last_success: null,
    };
  const etag =
    typeof read.etag === "string" && read.etag.length <= 512 && !/[\r\n]/u.test(read.etag)
      ? read.etag
      : null;
  return {
    repository_id: id,
    last_attempt_at: at,
    outcome: "observed",
    reason: null,
    next_due_at: new Date(renewed).toISOString(),
    etag,
    last_success: {
      observed_at: at,
      full_name: body.full_name,
      stargazers_count: Number(body.stargazers_count),
    },
  };
}

const progressKeys = [
  "etag",
  "last_attempt_at",
  "last_success",
  "next_due_at",
  "outcome",
  "reason",
  "repository_id",
].join(",");

export function validateRepositoryPopularityProgress(
  value: unknown,
  now: number,
): asserts value is Record<string, RepositoryPopularityProgress> {
  if (!isRecord(value) || Object.keys(value).length > repositoryPopularityMaximum)
    throw new Error("Invalid repository popularity checkpoint");
  for (const [key, entry] of Object.entries(value)) {
    const attempted = isRecord(entry) ? Date.parse(String(entry.last_attempt_at)) : NaN;
    if (
      key !== key.toLowerCase() ||
      !slugPattern.test(key) ||
      !isRecord(entry) ||
      Object.keys(entry).sort().join(",") !== progressKeys ||
      (entry.repository_id !== null &&
        (!Number.isSafeInteger(entry.repository_id) || Number(entry.repository_id) <= 0)) ||
      typeof entry.last_attempt_at !== "string" ||
      !Number.isFinite(attempted) ||
      attempted > now ||
      typeof entry.next_due_at !== "string" ||
      !(Date.parse(entry.next_due_at) > attempted) ||
      !["observed", "unavailable", "held"].includes(entry.outcome as string) ||
      (entry.outcome === "observed"
        ? entry.reason !== null || !entry.last_success || entry.repository_id === null
        : typeof entry.reason !== "string" || !reasonPattern.test(entry.reason)) ||
      (entry.outcome === "held" &&
        (entry.last_success !== null || entry.etag !== null || entry.repository_id === null)) ||
      (entry.etag !== null &&
        (typeof entry.etag !== "string" || entry.etag.length > 512 || /[\r\n]/u.test(entry.etag)))
    )
      throw new Error("Invalid repository popularity checkpoint entry");
    const success = entry.last_success;
    if (success === null) continue;
    if (
      !isRecord(success) ||
      Object.keys(success).sort().join(",") !== "full_name,observed_at,stargazers_count" ||
      entry.repository_id === null ||
      typeof success.full_name !== "string" ||
      !slugPattern.test(success.full_name) ||
      !Number.isSafeInteger(success.stargazers_count) ||
      Number(success.stargazers_count) < 0 ||
      typeof success.observed_at !== "string" ||
      !Number.isFinite(Date.parse(success.observed_at)) ||
      Date.parse(success.observed_at) > attempted ||
      (entry.outcome === "observed" && success.observed_at !== entry.last_attempt_at)
    )
      throw new Error("Invalid repository popularity success");
  }
}

export interface ProjectPopularity {
  provider: "github";
  repository_id: number | null;
  repository: string;
  status: RepositoryPopularityOutcome;
  stargazers: number | null;
  attempted_at: string;
  observed_at: string | null;
  fresh_until: string | null;
}

/**
 * The delivered listing fact. No entry yet means unknown (no field). A held
 * identity never shows a count; an unavailable read keeps the last-good count
 * with its original clock, so the client can show it as stale.
 */
export function projectPopularity(
  subject: RepositoryPopularitySubject,
  entry: RepositoryPopularityProgress | undefined,
): ProjectPopularity | undefined {
  if (!entry) return undefined;
  const success = entry.outcome === "held" ? null : entry.last_success;
  return {
    provider: "github",
    repository_id: entry.repository_id,
    repository: success?.full_name ?? subject.slug,
    status: entry.outcome,
    stargazers: success?.stargazers_count ?? null,
    attempted_at: entry.last_attempt_at,
    observed_at: success?.observed_at ?? null,
    fresh_until: success
      ? new Date(
          Date.parse(success.observed_at) + repositoryPopularityFreshDays * 86_400_000,
        ).toISOString()
      : null,
  };
}

export interface RepositoryPopularityAccounting {
  enrolled_projects: number;
  enrolled_listings: number;
  observed: number;
  fresh: number;
  stale_retained: number;
  unavailable_without_count: number;
  held_identity: number;
  never_attempted: number;
  zero_stars: number;
  reasons: Record<string, number>;
}

export interface RepositoryPopularityReport extends RepositoryPopularityAccounting {
  attempted: number;
  requests: number;
  due: number;
  capacity_blocked: boolean;
  rest_requests: number;
  graphql: {
    requests: number;
    submitted_projects: number;
    verified_projects: number;
    stopped: string | null;
  };
}

/** Complete cohort accounting; unknown and failures are never counted as enriched. */
export function repositoryPopularityAccounting(
  subjects: readonly RepositoryPopularitySubject[],
  progress: Readonly<Record<string, RepositoryPopularityProgress>>,
  now: number,
): RepositoryPopularityAccounting {
  const result: RepositoryPopularityAccounting = {
    enrolled_projects: subjects.length,
    enrolled_listings: subjects.reduce((total, subject) => total + subject.port_ids.length, 0),
    observed: 0,
    fresh: 0,
    stale_retained: 0,
    unavailable_without_count: 0,
    held_identity: 0,
    never_attempted: 0,
    zero_stars: 0,
    reasons: {},
  };
  for (const subject of subjects) {
    const entry = progress[subject.key];
    if (!entry) {
      result.never_attempted++;
      continue;
    }
    if (entry.reason) result.reasons[entry.reason] = (result.reasons[entry.reason] ?? 0) + 1;
    const delivered = projectPopularity(subject, entry)!;
    if (entry.outcome === "held") result.held_identity++;
    else if (delivered.stargazers === null) result.unavailable_without_count++;
    else {
      if (entry.outcome === "observed") result.observed++;
      if (Date.parse(delivered.fresh_until!) > now) result.fresh++;
      else result.stale_retained++;
      if (delivered.stargazers === 0) result.zero_stars++;
    }
  }
  return result;
}

/**
 * Delivery projection from the observer checkpoint. Each listing receives only
 * its own project repository's fact; nothing is summed or inherited.
 */
export function listingPopularityDefaults(
  checkpoint: unknown,
  listings: readonly unknown[],
  now: number,
) {
  const raw = isRecord(checkpoint) ? checkpoint.repository_popularity : undefined;
  if (raw === undefined) return undefined;
  validateRepositoryPopularityProgress(raw, now);
  const subjects = new Map(
    repositoryPopularitySubjects(listings).flatMap((subject) =>
      subject.port_ids.map((id) => [id, subject] as const),
    ),
  );
  return (listing: Record<string, unknown>) => {
    const subject = typeof listing.id === "string" ? subjects.get(listing.id) : undefined;
    if (!subject || listingProjectRepository(listing)?.toLowerCase() !== subject.key)
      return undefined;
    return projectPopularity(subject, raw[subject.key]);
  };
}

/**
 * A previously delivered fact still applies only to the same project URL.
 * The newer attempt wins; an older client-held value is never re-timed.
 */
export function deliveredProjectPopularity(
  listing: Record<string, unknown>,
  previous: Record<string, unknown> | undefined,
  generated: ProjectPopularity | undefined,
): unknown {
  const prior =
    previous &&
    isRecord(previous.project_popularity) &&
    typeof previous.project_url === "string" &&
    listingProjectRepository(previous)?.toLowerCase() ===
      listingProjectRepository(listing)?.toLowerCase()
      ? previous.project_popularity
      : undefined;
  if (!generated) return prior;
  if (!prior || typeof prior.attempted_at !== "string") return generated;
  if (Date.parse(prior.attempted_at) > Date.parse(generated.attempted_at)) return prior;
  // A lost checkpoint followed by a failed first read must not erase a count
  // already delivered for the same repository; it keeps its original clocks.
  if (
    generated.status === "unavailable" &&
    generated.stargazers === null &&
    typeof prior.stargazers === "number" &&
    typeof prior.observed_at === "string" &&
    typeof prior.fresh_until === "string" &&
    typeof prior.repository_id === "number" &&
    (generated.repository_id === null || generated.repository_id === prior.repository_id)
  )
    return {
      ...generated,
      repository_id: prior.repository_id,
      repository: typeof prior.repository === "string" ? prior.repository : generated.repository,
      stargazers: prior.stargazers,
      observed_at: prior.observed_at,
      fresh_until: prior.fresh_until,
    };
  return generated;
}

/** A due project for one batched read; the pinned ID must answer if present. */
export interface RepositoryPopularityBatchSubject {
  key: string;
  slug: string;
  pinnedId: number | null;
}

/**
 * One GraphQL query for up to `repositoryPopularityBatchSize` repositories.
 * Only public identity and the star count are requested.
 */
export function repositoryPopularityQuery(subjects: readonly RepositoryPopularityBatchSubject[]) {
  if (subjects.length < 1 || subjects.length > repositoryPopularityBatchSize)
    throw new Error(
      `Repository popularity query must contain one to ${repositoryPopularityBatchSize} repositories`,
    );
  const aliases = subjects.map(({ slug }, index) => {
    if (!slugPattern.test(slug)) throw new Error("Invalid repository popularity binding");
    const [owner, name] = slug.split("/");
    return `project${index}: repository(owner: ${JSON.stringify(owner)}, name: ${JSON.stringify(name)}) { databaseId nameWithOwner isPrivate stargazerCount }`;
  });
  return `query PortcoveRepositoryPopularity { ${aliases.join("\n")} rateLimit { cost } }`;
}

/**
 * REST-shaped bodies for the batched repositories GraphQL answered for exactly
 * the listed public project: the same name (GraphQL silently follows renames,
 * which only the ID-bound REST path may accept) and, once pinned, the same
 * numeric identity. Anything else is omitted and stays due for its REST read.
 */
export function verifiedRepositoryPopularityReads(
  subjects: readonly RepositoryPopularityBatchSubject[],
  data: unknown,
) {
  const reads = new Map<string, { id: number; full_name: string; stargazers_count: number }>();
  if (!isRecord(data)) return reads;
  subjects.forEach(({ key, slug, pinnedId }, index) => {
    const project = data[`project${index}`];
    if (
      !isRecord(project) ||
      project.isPrivate !== false ||
      !Number.isSafeInteger(project.databaseId) ||
      Number(project.databaseId) <= 0 ||
      (pinnedId !== null && project.databaseId !== pinnedId) ||
      typeof project.nameWithOwner !== "string" ||
      project.nameWithOwner.toLowerCase() !== slug.toLowerCase() ||
      !slugPattern.test(project.nameWithOwner) ||
      !Number.isSafeInteger(project.stargazerCount) ||
      Number(project.stargazerCount) < 0
    )
      return;
    reads.set(key, {
      id: Number(project.databaseId),
      full_name: project.nameWithOwner,
      stargazers_count: Number(project.stargazerCount),
    });
  });
  return reads;
}
