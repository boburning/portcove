// Mod sources that Quiver Launcher's catalog curates for an exact port.
//
// Quiver's catalog maintainers record, per app, the Thunderstore communities
// and GameBanana games its launcher installs mods from (`launcher.mods`). That
// is a maintained, implementation-scoped statement that the port takes those
// mods. The observer reads the public catalog weekly and keeps only apps with
// such sources, joined to their exact release repository. Only provider
// coordinates are kept, with Quiver as the attributed source.
import { boundedDiscoveryRequest } from "./discovery-http.mts";
import { isRecord } from "./runtime-values.mts";

export const quiverModSourcePolicy = "quiver-curated-mod-sources/1";
const api = "https://api.quiverlauncher.com/api/v1";
const maximumPages = 200;
const maximumCurated = 512;
const community = /^[a-z0-9]+(?:[-_][a-z0-9]+)*$/u;
const repository = /^[a-z0-9_.-]+\/[a-z0-9_.-]+$/u;

export interface QuiverCuratedApp {
  /** Quiver's stable app ID. */
  app: string;
  /** Lowercase `owner/name` of the app's GitHub release repository. */
  repository: string;
  thunderstore: string[];
  gamebanana: number[];
}

export interface QuiverModSourcesProgress {
  last_complete: {
    policy: typeof quiverModSourcePolicy;
    observed_at: string;
    expires_at: string;
    /** Every app the catalog listed; only curated ones appear in `apps`. */
    catalog_apps: number;
    apps: QuiverCuratedApp[];
  } | null;
  next_due_at: string;
  exception: "unavailable" | "rate-limit" | "unrecognized-schema" | "catalog-changed" | null;
}

/** Thunderstore community or GameBanana game from one curated source. */
export function quiverSourceCoordinate(value: unknown) {
  if (!isRecord(value) || typeof value.sourceUrl !== "string") return undefined;
  const url = URL.parse(value.sourceUrl.trim());
  if (!url || url.protocol !== "https:" || url.search || url.hash) return undefined;
  const path = url.pathname.replace(/\/+$/u, "").split("/").slice(1);
  if (value.provider === "thunderstore" && url.hostname === "thunderstore.io") {
    const slug = path[0] === "c" && path.length === 2 ? path[1]!.toLowerCase() : undefined;
    return slug && community.test(slug) && slug.length <= 128
      ? ({ provider: "thunderstore", community: slug } as const)
      : undefined;
  }
  if (value.provider === "gamebanana" && url.hostname === "gamebanana.com") {
    const id =
      path[0] === "games" && path.length === 2
        ? path[1]
        : path[0] === "mods" && path[1] === "games" && path.length === 3
          ? path[2]
          : undefined;
    return id && /^[1-9]\d{0,9}$/u.test(id)
      ? ({ provider: "gamebanana", game: Number(id) } as const)
      : undefined;
  }
  return undefined;
}

type Read = (url: string) => Promise<{ status: number; body?: unknown; retryAfter?: string }>;

async function pages(
  read: Read,
  path: string,
): Promise<
  | { items: Record<string, unknown>[] }
  | { failure: "unavailable" | "rate-limit" | "unrecognized-schema"; retryAfter?: string }
> {
  const items: Record<string, unknown>[] = [];
  let cursor: string | undefined;
  for (let page = 0; page < maximumPages; page++) {
    const response = await read(
      `${api}/${path}?limit=100${path === "apps" ? "&sort=added" : ""}${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ""}`,
    );
    if (response.status === 429 || (response.status === 503 && response.retryAfter))
      return {
        failure: "rate-limit",
        ...(response.retryAfter ? { retryAfter: response.retryAfter } : {}),
      };
    if (response.status !== 200) return { failure: "unavailable" };
    const body = response.body;
    if (!isRecord(body) || !Array.isArray(body.items) || typeof body.isDone !== "boolean")
      return { failure: "unrecognized-schema" };
    for (const item of body.items) {
      if (!isRecord(item) || typeof item.id !== "string" || !item.id || item.id.length > 128)
        return { failure: "unrecognized-schema" };
      items.push(item);
    }
    if (body.isDone) return { items };
    if (typeof body.nextCursor !== "string" || !body.nextCursor || body.nextCursor.length > 1024)
      return { failure: "unrecognized-schema" };
    cursor = body.nextCursor;
  }
  return { failure: "unrecognized-schema" };
}

/** Read the complete app catalog and release index, and keep curated apps. */
export async function observeQuiverModSources(
  prior: QuiverModSourcesProgress | undefined,
  options: {
    now: () => number;
    deadline: number;
    cadenceMs: number;
    staleAfterMs: number;
    read: Read;
  },
): Promise<{ requests: number; progress: QuiverModSourcesProgress }> {
  let requests = 0;
  const failure = (
    exception: NonNullable<QuiverModSourcesProgress["exception"]>,
    requested?: string,
  ) => {
    const at = Date.parse(requested ?? "");
    const retryAt =
      Number.isFinite(at) && at > options.now()
        ? Math.min(at, options.now() + 7 * 86_400_000)
        : options.now() + Math.min(options.cadenceMs, 6 * 3600_000);
    return {
      requests,
      progress: {
        last_complete: prior?.last_complete ?? null,
        next_due_at: new Date(retryAt).toISOString(),
        exception,
      },
    };
  };
  const read: Read = async (url) => {
    if (options.deadline - options.now() < 1000) return { status: 0 };
    requests++;
    return options.read(url);
  };
  const apps = await pages(read, "apps");
  if ("failure" in apps) return failure(apps.failure, apps.retryAfter);
  const status = await pages(read, "release-status");
  if ("failure" in status) return failure(status.failure, status.retryAfter);
  // Both indexes describe the same catalog, or neither is complete evidence.
  const appIds = new Set(apps.items.map(({ id }) => id as string));
  const statusIds = new Set<string>();
  const repositories = new Map<string, string>();
  for (const entry of status.items) {
    const id = entry.id as string;
    statusIds.add(id);
    if (entry.provider !== "github" || typeof entry.repository !== "string") continue;
    const slug = entry.repository.toLowerCase();
    if (repository.test(slug)) repositories.set(id, slug);
  }
  if (
    appIds.size !== apps.items.length ||
    statusIds.size !== status.items.length ||
    statusIds.size !== appIds.size ||
    status.items.some(({ id }) => !appIds.has(id as string))
  )
    return failure("catalog-changed");
  const curated: QuiverCuratedApp[] = [];
  for (const app of apps.items) {
    const launcher = isRecord(app.launcher) ? app.launcher : undefined;
    const mods = launcher && isRecord(launcher.mods) ? launcher.mods : undefined;
    if (!mods || !Array.isArray(mods.sources) || !mods.sources.length) continue;
    const slug = repositories.get(app.id as string);
    if (!slug) continue;
    const thunderstore = new Set<string>();
    const gamebanana = new Set<number>();
    for (const source of mods.sources) {
      const coordinate = quiverSourceCoordinate(source);
      if (coordinate?.provider === "thunderstore") thunderstore.add(coordinate.community);
      if (coordinate?.provider === "gamebanana") gamebanana.add(coordinate.game);
    }
    if (!thunderstore.size && !gamebanana.size) continue;
    curated.push({
      app: app.id as string,
      repository: slug,
      thunderstore: [...thunderstore].sort(),
      gamebanana: [...gamebanana].sort((a, b) => a - b),
    });
  }
  if (curated.length > maximumCurated) return failure("unrecognized-schema");
  const now = options.now();
  return {
    requests,
    progress: {
      last_complete: {
        policy: quiverModSourcePolicy,
        observed_at: new Date(now).toISOString(),
        expires_at: new Date(now + options.staleAfterMs).toISOString(),
        catalog_apps: apps.items.length,
        apps: curated.sort((a, b) => a.app.localeCompare(b.app)),
      },
      next_due_at: new Date(now + options.cadenceMs).toISOString(),
      exception: null,
    },
  };
}

/**
 * Curated coordinates per lowercase repository. A repository Quiver lists as
 * two apps with different curations establishes neither.
 */
export function quiverCuratedByRepository(apps: readonly QuiverCuratedApp[]) {
  const grouped = new Map<string, QuiverCuratedApp[]>();
  for (const app of apps)
    grouped.set(app.repository, [...(grouped.get(app.repository) ?? []), app]);
  const result = new Map<
    string,
    { thunderstore: string | undefined; gamebanana: number | undefined }
  >();
  for (const [slug, entries] of grouped) {
    const thunderstore = new Set(entries.flatMap((entry) => entry.thunderstore));
    const gamebanana = new Set(entries.flatMap((entry) => entry.gamebanana));
    // One community per provider describes one port; several do not.
    result.set(slug, {
      thunderstore: thunderstore.size === 1 ? [...thunderstore][0] : undefined,
      gamebanana: gamebanana.size === 1 ? [...gamebanana][0] : undefined,
    });
  }
  return result;
}

export const quiverThunderstoreInstructions =
  "Quiver Launcher lists this community for this port's mods. Check that a mod supports this port before you use it.";

export function quiverModSourcesDue(progress: QuiverModSourcesProgress | undefined, now: number) {
  return !progress || Date.parse(progress.next_due_at) <= now;
}

/** Hosted transport: one bounded GET per address, no redirects. */
export function quiverReader(
  fetcher: typeof fetch,
  timeout: () => number,
  signal?: AbortSignal,
): Read {
  return async (url) => {
    const remaining = Math.min(15_000, Math.floor(timeout()));
    if (remaining < 1000) return { status: 0 };
    const response = await boundedDiscoveryRequest(
      { url, method: "GET", cap: 4 * 1024 * 1024, timeout: remaining, maxRequests: 1 },
      async (target, init) =>
        fetcher(target, {
          ...init,
          signal: signal ? AbortSignal.any([signal, init!.signal!]) : init!.signal!,
        }),
    );
    if ("error" in response) return { status: 0 };
    const retry = response.backoff_until ? { retryAfter: response.backoff_until } : {};
    if (response.status !== 200) return { status: response.status, ...retry };
    try {
      return { status: 200, body: JSON.parse(response.text) as unknown, ...retry };
    } catch {
      return { status: 0 };
    }
  };
}

export function validateQuiverModSourcesProgress(
  value: unknown,
  now: number,
): asserts value is QuiverModSourcesProgress {
  if (
    !isRecord(value) ||
    Object.keys(value).length !== 3 ||
    typeof value.next_due_at !== "string" ||
    !Number.isFinite(Date.parse(value.next_due_at)) ||
    ![null, "unavailable", "rate-limit", "unrecognized-schema", "catalog-changed"].includes(
      value.exception as string | null,
    )
  )
    throw new Error("Invalid Quiver mod source checkpoint");
  const complete = value.last_complete;
  if (complete === null) return;
  if (
    !isRecord(complete) ||
    complete.policy !== quiverModSourcePolicy ||
    typeof complete.observed_at !== "string" ||
    typeof complete.expires_at !== "string" ||
    !(Date.parse(complete.observed_at) <= now) ||
    !(Date.parse(complete.expires_at) > Date.parse(complete.observed_at)) ||
    !Number.isSafeInteger(complete.catalog_apps) ||
    Number(complete.catalog_apps) < 0 ||
    !Array.isArray(complete.apps) ||
    complete.apps.length > maximumCurated ||
    !complete.apps.every(
      (app) =>
        isRecord(app) &&
        Object.keys(app).length === 4 &&
        typeof app.app === "string" &&
        app.app.length <= 128 &&
        typeof app.repository === "string" &&
        repository.test(app.repository) &&
        Array.isArray(app.thunderstore) &&
        app.thunderstore.every(
          (slug) => typeof slug === "string" && community.test(slug) && slug.length <= 128,
        ) &&
        Array.isArray(app.gamebanana) &&
        app.gamebanana.every((id) => Number.isSafeInteger(id) && Number(id) > 0),
    )
  )
    throw new Error("Invalid Quiver mod source checkpoint");
}
