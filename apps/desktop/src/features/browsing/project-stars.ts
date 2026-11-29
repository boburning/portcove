import type { CatalogEntry } from "./catalog-entry";

/**
 * GitHub stars of one implementation's own project repository. This is a
 * labeled project-interest fact: it never ranks quality, readiness or a
 * recommendation, and grouped games never sum their implementations.
 */
export type ProjectStars =
  | {
      state: "current" | "stale";
      count: number;
      repository: string;
      url: string;
      observedAt: Date;
      /** The latest refresh failed; the count is the last successful one. */
      refreshFailed: boolean;
    }
  | { state: "unavailable" | "held"; repository: string; url: string };

/** Absent means unknown: not observed yet, or not a GitHub project. */
export function projectStars(port: CatalogEntry, now = Date.now()): ProjectStars | undefined {
  const fact = port.listing?.project_popularity;
  if (!fact || fact.provider !== "github") return undefined;
  const url = `https://github.com/${fact.repository}`;
  if (fact.status === "held") return { state: "held", repository: fact.repository, url };
  const observedAt = new Date(fact.observed_at ?? Number.NaN);
  const freshUntil = Date.parse(fact.fresh_until ?? "");
  if (
    typeof fact.stargazers !== "number" ||
    !Number.isSafeInteger(fact.stargazers) ||
    fact.stargazers < 0 ||
    !Number.isFinite(observedAt.getTime()) ||
    observedAt.getTime() > now
  )
    return { state: "unavailable", repository: fact.repository, url };
  return {
    state: Number.isFinite(freshUntil) && now < freshUntil ? "current" : "stale",
    count: fact.stargazers,
    repository: fact.repository,
    url,
    observedAt,
    refreshFailed: fact.status === "unavailable",
  };
}

/** A sortable count; stale counts still sort by their last known value. */
export function projectStarCount(port: CatalogEntry, now = Date.now()) {
  const stars = projectStars(port, now);
  return stars && "count" in stars ? stars.count : undefined;
}

/**
 * GitHub-stars order: higher known counts first, a real zero before unknown,
 * and ties keep the caller's stable order. Unknown never sorts as zero.
 */
export function compareProjectStars(left: CatalogEntry, right: CatalogEntry, now = Date.now()) {
  const a = projectStarCount(left, now);
  const b = projectStarCount(right, now);
  if (a === undefined || b === undefined) return Number(a === undefined) - Number(b === undefined);
  return b - a;
}
