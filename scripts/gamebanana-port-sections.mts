// GameBanana game sections that exactly identify a listed port.
//
// GameBanana runs separate mod sections for many native ports, for example
// "Starship (Star Fox 64 PC Port)". One weekly read of its game index, plus the
// profile page of each candidate section, lets the observer associate a
// section with a listing by two exact rules. Name similarity alone only makes
// a candidate. Accepted sections become descriptive listing websites, which
// released clients already browse read-only. Nothing here grants acquisition.
import { gameBananaPortalPrefix } from "./catalog-authoring.mts";
import { boundedDiscoveryRequest } from "./discovery-http.mts";
import { isRecord } from "./runtime-values.mts";

export const gameBananaSectionPolicy = "gamebanana-port-sections/1";
const indexPageSize = 50;
const maximumIndexPages = 400;
const maximumCandidates = 256;
/** Requests in flight at once; each takes most of a second through the provider's edge. */
const readConcurrency = 6;
const sectionName = /^(.*?)\s*\((.*?)\s+(?:PC|Native)\s+Port\)\s*$/iu;

export interface GameBananaSection {
  id: number;
  name: string;
  /** The section's declared homepage, empty when it declares none. */
  homepage: string;
}

export interface GameBananaSectionsProgress {
  last_complete: {
    policy: typeof gameBananaSectionPolicy;
    observed_at: string;
    expires_at: string;
    /** Every game the index listed. Only candidates appear in `sections`. */
    indexed: number;
    sections: GameBananaSection[];
    /**
     * Index entries whose exact title is the original game of some listing.
     * Only ports that declare a compatible mod format use them.
     */
    original_games?: { id: number; name: string }[];
  } | null;
  next_due_at: string;
  exception:
    | "unavailable"
    | "blocked"
    | "deadline"
    | "rate-limit"
    | "unrecognized-schema"
    | "index-changed"
    | "candidate-capacity"
    | null;
}

export type GameBananaRule = "section-homepage" | "port-section-name";

export const gameBananaInstructions =
  "GameBanana runs a mod section for this port. Check that a mod supports this port before you use it.";

/** Lowercase words only, so punctuation and spacing differences do not matter. */
export function comparableTitle(value: unknown) {
  return (typeof value === "string" ? value : "")
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}]+/gu, " ")
    .trim();
}

function githubSlug(value: string) {
  const match =
    /^https?:\/\/(?:www\.)?github\.com\/([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+?)(?:\.git)?\/?$/iu.exec(
      value.trim(),
    );
  return match ? `${match[1]}/${match[2]}`.toLowerCase() : undefined;
}

/** A section worth one profile read: a port-style name or a listing's exact name. */
export function gameBananaCandidate(name: string, listingNames: ReadonlySet<string>) {
  const base = comparableTitle(name.replace(/\s*\([^)]*\)\s*$/u, ""));
  return (
    sectionName.test(name) ||
    /\brecomp(?:iled)?\b/iu.test(name) ||
    listingNames.has(comparableTitle(name)) ||
    listingNames.has(base)
  );
}

/** The original title, or its subtitle after the last colon, equals `named`. */
function sameOriginal(listingTitle: unknown, named: string) {
  const wanted = comparableTitle(named);
  if (!wanted) return false;
  const title = typeof listingTitle === "string" ? listingTitle : "";
  return (
    comparableTitle(title) === wanted ||
    comparableTitle(title.slice(title.lastIndexOf(":") + 1)) === wanted
  );
}

/**
 * Accepted section per listing ID. A rule applies only when it identifies
 * exactly one listing and that listing exactly one section.
 */
export function acceptGameBananaSections(
  sections: readonly GameBananaSection[],
  listings: readonly Record<string, unknown>[],
) {
  const byProject = new Map<string, string[]>();
  const byName = new Map<string, Record<string, unknown>[]>();
  for (const listing of listings) {
    if (typeof listing.id !== "string") continue;
    const slug =
      typeof listing.project_url === "string" ? githubSlug(listing.project_url) : undefined;
    if (slug) byProject.set(slug, [...(byProject.get(slug) ?? []), listing.id]);
    const name = comparableTitle(listing.name);
    if (name) byName.set(name, [...(byName.get(name) ?? []), listing]);
  }
  const sectionsByPort = new Map<string, number>();
  for (const section of sections) {
    const match = sectionName.exec(section.name);
    if (match) {
      const port = comparableTitle(match[1]);
      sectionsByPort.set(port, (sectionsByPort.get(port) ?? 0) + 1);
    }
  }
  const accepted = new Map<string, { id: number; rule: GameBananaRule }[]>();
  const add = (listingId: string, id: number, rule: GameBananaRule) => {
    const entries = accepted.get(listingId) ?? [];
    if (!entries.some((entry) => entry.id === id)) entries.push({ id, rule });
    accepted.set(listingId, entries);
  };
  for (const section of sections) {
    const slug = githubSlug(section.homepage);
    const owners = slug ? byProject.get(slug) : undefined;
    if (owners?.length === 1) add(owners[0]!, section.id, "section-homepage");
    const match = sectionName.exec(section.name);
    if (!match) continue;
    const port = comparableTitle(match[1]);
    const named = byName.get(port);
    const listing = named?.length === 1 ? named[0]! : undefined;
    if (
      listing &&
      sectionsByPort.get(port) === 1 &&
      sameOriginal(listing.original_game_title, match[2]!)
    )
      add(String(listing.id), section.id, "port-section-name");
  }
  // Two different sections for one listing establish neither.
  return new Map(
    [...accepted].flatMap(([listingId, entries]) =>
      entries.length === 1 ? [[listingId, entries[0]!] as const] : [],
    ),
  );
}

export function gameBananaPortal(id: number) {
  return {
    id: `${gameBananaPortalPrefix}${id}`,
    site: "community_site" as const,
    name: "GameBanana",
    url: `https://gamebanana.com/games/${id}`,
    instructions: gameBananaInstructions,
  };
}

export function gameBananaSectionsDue(
  progress: GameBananaSectionsProgress | undefined,
  now: number,
) {
  // An older healthy snapshot without original games is upgraded once.
  return (
    !progress ||
    Date.parse(progress.next_due_at) <= now ||
    (progress.exception === null &&
      progress.last_complete !== null &&
      progress.last_complete.original_games === undefined)
  );
}

const maximumOriginalGames = 4096;

/** The exact, unique index entry for a listing's original game title. */
export function originalGameSection(
  progress: GameBananaSectionsProgress["last_complete"] | undefined,
  originalTitle: unknown,
) {
  const wanted = comparableTitle(originalTitle);
  if (!wanted || !progress?.original_games) return undefined;
  const matches = progress.original_games.filter(({ name }) => comparableTitle(name) === wanted);
  return matches.length === 1 ? matches[0] : undefined;
}

type Read = (url: string) => Promise<{ status: number; body?: unknown; retryAfter?: string }>;

/** Read the complete game index and each candidate's profile page. */
export async function observeGameBananaSections(
  prior: GameBananaSectionsProgress | undefined,
  options: {
    now: () => number;
    deadline: number;
    cadenceMs: number;
    staleAfterMs: number;
    listingNames: ReadonlySet<string>;
    /** Comparable original game titles of listings. */
    originalTitles?: ReadonlySet<string>;
    read: Read;
  },
): Promise<{ requests: number; progress: GameBananaSectionsProgress }> {
  let requests = 0;
  const failure = (
    exception: NonNullable<GameBananaSectionsProgress["exception"]>,
    requested?: string,
  ) => {
    // Honor a provider delay, but never beyond one week.
    const at = Date.parse(requested ?? "");
    const retryAt =
      Number.isFinite(at) && at > options.now()
        ? new Date(Math.min(at, options.now() + 7 * 86_400_000)).toISOString()
        : undefined;
    return {
      requests,
      progress: {
        last_complete: prior?.last_complete ?? null,
        next_due_at:
          retryAt ??
          new Date(options.now() + Math.min(options.cadenceMs, 6 * 3600_000)).toISOString(),
        exception,
      },
    };
  };
  const read = async (url: string) => {
    // Leave room for one bounded request before the lane's own deadline.
    if (options.deadline - options.now() < 1000) return undefined;
    requests++;
    return options.read(url);
  };
  // Several requests stay in flight: one at a time, the complete read takes
  // longer than the lane may run. Results keep address order, and no new
  // request starts after one fails.
  const readAll = async (urls: string[]) => {
    const results: (Awaited<ReturnType<Read>> | undefined)[] = [];
    let next = 0;
    let failed = false;
    await Promise.all(
      Array.from({ length: Math.min(readConcurrency, urls.length) }, async () => {
        while (!failed && next < urls.length) {
          const index = next++;
          let response: Awaited<ReturnType<Read>> | undefined;
          try {
            response = await read(urls[index]!);
          } catch {
            // A reader that throws stops the pool like any failed read.
            response = { status: 0 };
          }
          results[index] = response;
          if (response?.status !== 200) failed = true;
        }
      }),
    );
    return { results, failed };
  };
  // The first failure explains the whole read. Running out of lane time is
  // reported apart from the provider failing, so the two are not confused.
  const readFailure = (results: (Awaited<ReturnType<Read>> | undefined)[]) => {
    const failures = results.filter((response) => response?.status !== 200);
    const limited = failures.find((response) => response?.status === 429);
    if (limited) return failure("rate-limit", limited.retryAfter);
    if (failures.some((response) => response?.status === 401 || response?.status === 403))
      return failure("blocked");
    if (failures.some((response) => response && response.status !== 0))
      return failure("unavailable");
    return failure(options.deadline - options.now() < 1000 ? "deadline" : "unavailable");
  };
  const indexAddress = (page: number) =>
    `https://gamebanana.com/apiv11/Game/Index?_nPage=${page}&_nPerpage=${indexPageSize}`;
  const games: { id: number; name: string }[] = [];
  let expected: number | undefined;
  let complete = false;
  // The first page states how many pages follow; the rest are read together.
  const first = await readAll([indexAddress(1)]);
  if (first.failed) return readFailure(first.results);
  const firstBody = first.results[0]?.body;
  const firstMetadata = isRecord(firstBody) ? firstBody._aMetadata : undefined;
  const firstRecords = isRecord(firstBody) ? firstBody._aRecords : undefined;
  // The provider's own page size decides the page count. The validation
  // below refuses anything that does not end on a complete final page.
  const announced =
    !isRecord(firstMetadata) || firstMetadata._bIsComplete !== false
      ? 1
      : Math.max(
          2,
          Number.isSafeInteger(firstMetadata._nRecordCount) &&
            Array.isArray(firstRecords) &&
            firstRecords.length > 0
            ? Math.ceil(Number(firstMetadata._nRecordCount) / firstRecords.length)
            : 2,
        );
  const rest = await readAll(
    Array.from({ length: Math.min(announced, maximumIndexPages) - 1 }, (_, index) =>
      indexAddress(index + 2),
    ),
  );
  if (rest.failed) return readFailure(rest.results);
  for (const response of [...first.results, ...rest.results]) {
    const body = response?.body;
    const metadata = isRecord(body) ? body._aMetadata : undefined;
    const records = isRecord(body) ? body._aRecords : undefined;
    if (
      !isRecord(metadata) ||
      !Number.isSafeInteger(metadata._nRecordCount) ||
      typeof metadata._bIsComplete !== "boolean" ||
      !Array.isArray(records)
    )
      return failure("unrecognized-schema");
    const pageTotal = Number(metadata._nRecordCount);
    expected ??= pageTotal;
    if (pageTotal !== expected || (!metadata._bIsComplete && records.length === 0))
      return failure("index-changed");
    for (const record of records) {
      if (
        !isRecord(record) ||
        !Number.isSafeInteger(record._idRow) ||
        Number(record._idRow) < 1 ||
        typeof record._sName !== "string" ||
        record._sName.length > 256
      )
        return failure("unrecognized-schema");
      games.push({ id: Number(record._idRow), name: record._sName.trim() });
    }
    if (games.length > expected) return failure("index-changed");
    if (metadata._bIsComplete) {
      complete = true;
      break;
    }
  }
  // A shifted or partial index is not a complete observation.
  const ids = new Set(games.map(({ id }) => id));
  if (expected === undefined) return failure("unrecognized-schema");
  // The index moved while it was read; read it again later.
  if (!complete || ids.size !== games.length || games.length !== expected)
    return failure("index-changed");
  const candidates = games.filter(({ name }) => gameBananaCandidate(name, options.listingNames));
  // Visible capacity signal rather than a silent partial observation.
  if (candidates.length > maximumCandidates) return failure("candidate-capacity");
  const sections: GameBananaSection[] = [];
  const profiles = await readAll(
    candidates.map(({ id }) => `https://gamebanana.com/apiv11/Game/${id}/ProfilePage`),
  );
  if (profiles.failed) return readFailure(profiles.results);
  for (const [index, candidate] of candidates.entries()) {
    const response = profiles.results[index];
    if (!response || !isRecord(response.body)) return failure("unrecognized-schema");
    const homepage = response.body._sHomepage;
    if (
      response.body._idRow !== candidate.id &&
      String(response.body._idRow) !== String(candidate.id)
    )
      return failure("unrecognized-schema");
    sections.push({
      id: candidate.id,
      name: candidate.name,
      homepage: typeof homepage === "string" && homepage.length <= 512 ? homepage.trim() : "",
    });
  }
  const originalGames = games
    .filter(({ name }) => options.originalTitles?.has(comparableTitle(name)))
    .sort((a, b) => a.id - b.id);
  // Dropping entries could make an ambiguous title look unique; fail visibly.
  if (originalGames.length > maximumOriginalGames) return failure("candidate-capacity");
  const now = options.now();
  return {
    requests,
    progress: {
      last_complete: {
        policy: gameBananaSectionPolicy,
        observed_at: new Date(now).toISOString(),
        expires_at: new Date(now + options.staleAfterMs).toISOString(),
        indexed: games.length,
        sections: sections.sort((a, b) => a.id - b.id),
        original_games: originalGames,
      },
      next_due_at: new Date(now + options.cadenceMs).toISOString(),
      exception: null,
    },
  };
}

/** Hosted transport: one bounded GET per address, no redirects to other hosts. */
export function gameBananaReader(
  fetcher: typeof fetch,
  /** Remaining time for this request; recomputed per request. */
  timeout: () => number,
  signal?: AbortSignal,
): Read {
  return async (url) => {
    const remaining = Math.min(15_000, Math.floor(timeout()));
    if (remaining < 1000) return { status: 0 };
    const response = await boundedDiscoveryRequest(
      { url, method: "GET", cap: 2 * 1024 * 1024, timeout: remaining, maxRequests: 1 },
      async (target, init) =>
        fetcher(target, {
          ...init,
          signal: signal ? AbortSignal.any([signal, init!.signal!]) : init!.signal!,
        }),
    );
    if ("error" in response) return { status: 0 };
    // The transport parses Retry-After (seconds or HTTP date) for any status.
    const retry = response.backoff_until ? { retryAfter: response.backoff_until } : {};
    if (response.status !== 200) return { status: response.status, ...retry };
    try {
      return { status: 200, body: JSON.parse(response.text) as unknown, ...retry };
    } catch {
      return { status: 0 };
    }
  };
}

export function validateGameBananaSectionsProgress(
  value: unknown,
  now: number,
): asserts value is GameBananaSectionsProgress {
  if (
    !isRecord(value) ||
    Object.keys(value).length !== 3 ||
    typeof value.next_due_at !== "string" ||
    !Number.isFinite(Date.parse(value.next_due_at)) ||
    ![
      null,
      "unavailable",
      "blocked",
      "deadline",
      "rate-limit",
      "unrecognized-schema",
      "index-changed",
      "candidate-capacity",
    ].includes(value.exception as string | null)
  )
    throw new Error("Invalid GameBanana section checkpoint");
  const complete = value.last_complete;
  if (complete === null) return;
  if (
    !isRecord(complete) ||
    complete.policy !== gameBananaSectionPolicy ||
    typeof complete.observed_at !== "string" ||
    typeof complete.expires_at !== "string" ||
    !(Date.parse(complete.observed_at) <= now) ||
    !(Date.parse(complete.expires_at) > Date.parse(complete.observed_at)) ||
    !Number.isSafeInteger(complete.indexed) ||
    !Array.isArray(complete.sections) ||
    complete.sections.length > maximumCandidates ||
    !complete.sections.every(
      (section) =>
        isRecord(section) &&
        Object.keys(section).length === 3 &&
        Number.isSafeInteger(section.id) &&
        Number(section.id) > 0 &&
        typeof section.name === "string" &&
        section.name.length <= 256 &&
        typeof section.homepage === "string" &&
        section.homepage.length <= 512,
    ) ||
    (complete.original_games !== undefined &&
      (!Array.isArray(complete.original_games) ||
        complete.original_games.length > maximumOriginalGames ||
        !complete.original_games.every(
          (game) =>
            isRecord(game) &&
            Object.keys(game).length === 2 &&
            Number.isSafeInteger(game.id) &&
            Number(game.id) > 0 &&
            typeof game.name === "string" &&
            game.name.length <= 256,
        )))
  )
    throw new Error("Invalid GameBanana section checkpoint");
}
