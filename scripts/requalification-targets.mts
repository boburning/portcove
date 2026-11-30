/**
 * Dry-run planner for automatic re-qualification (#9649, step 1).
 *
 * Lists the ports where a recommendation matters: two or more managed ports of
 * the same game edition on one platform, each offering a download. For each it
 * compares the newest release the client-authenticated listing directory
 * observed with the newest passed `automated_lifecycle` qualification that
 * records `setup_coverage`. It reads two local files and nothing else: no
 * network, no original files, no token, and it executes nothing. A version
 * match only plans work; a real run still binds the exact artifact digest.
 */
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { isRecord } from "./runtime-values.mts";

export type RequalificationStatus = "current" | "stale" | "never" | "unobserved";

export interface RequalificationTarget {
  port_id: string;
  observed_version: string | null;
  qualified_version: string | null;
  status: RequalificationStatus;
}

export interface RequalificationGroup {
  game_id: string;
  edition_id: string;
  ports: RequalificationTarget[];
}

export interface RequalificationPlan {
  platform: string;
  groups: RequalificationGroup[];
  counts: Record<RequalificationStatus, number>;
}

const strings = (value: unknown) =>
  Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];

/** The CLI's `--json catalog listings` envelope, or a bare listings document. */
export function listingsFrom(document: unknown): Record<string, unknown>[] {
  const data = isRecord(document) && "data" in document ? document.data : document;
  const listings = isRecord(data) ? data.listings : data;
  return Array.isArray(listings) ? listings.filter(isRecord) : [];
}

/** Newest observed stable release, else the newest observed release. */
function observedVersion(listing: Record<string, unknown> | undefined) {
  const observation = listing?.upstream_observation;
  if (!isRecord(observation) || !Array.isArray(observation.releases)) return null;
  const releases = observation.releases.filter(isRecord);
  const pick = releases.find((release) => release.provider_prerelease === false) ?? releases[0];
  return typeof pick?.version === "string" ? pick.version : null;
}

export function requalificationPlan(
  catalog: unknown,
  listingsDocument: unknown,
  platform = "windows-x86-64",
): RequalificationPlan {
  const ports = isRecord(catalog) && Array.isArray(catalog.ports) ? catalog.ports : [];
  const source =
    isRecord(catalog) && isRecord(catalog.source_catalog) ? catalog.source_catalog : {};
  const records = Array.isArray(source.qualification) ? source.qualification.filter(isRecord) : [];
  const listings = new Map(
    listingsFrom(listingsDocument).map((listing) => [String(listing.id), listing] as const),
  );
  const groups = new Map<string, { game_id: string; edition_id: string; ids: string[] }>();
  for (const port of ports.filter(isRecord)) {
    const release = isRecord(port.release) ? port.release : {};
    const presentation = isRecord(port.presentation) ? port.presentation : {};
    const game = isRecord(presentation.original_game) ? presentation.original_game : undefined;
    if (
      typeof port.id !== "string" ||
      !strings(port.platforms).includes(platform) ||
      release.provider === "user-prepared" ||
      typeof game?.id !== "string" ||
      !Array.isArray(game.source_editions)
    )
      continue;
    for (const edition of game.source_editions.filter(isRecord)) {
      if (typeof edition.id !== "string") continue;
      const key = `${game.id}\u0000${edition.id}`;
      const group = groups.get(key) ?? { game_id: game.id, edition_id: edition.id, ids: [] };
      group.ids.push(port.id);
      groups.set(key, group);
    }
  }
  const counts: Record<RequalificationStatus, number> = {
    current: 0,
    stale: 0,
    never: 0,
    unobserved: 0,
  };
  const qualifiedVersion = (portId: string) => {
    const passed = records
      .filter((record) => {
        const scope = isRecord(record.scope) ? record.scope : {};
        return (
          scope.port_id === portId &&
          scope.platform === platform &&
          record.kind === "automated_lifecycle" &&
          record.outcome === "passed" &&
          strings(record.setup_coverage).length > 0
        );
      })
      .sort((left, right) => Number(right.observed_at) - Number(left.observed_at));
    const scope = isRecord(passed[0]?.scope) ? passed[0].scope : undefined;
    return typeof scope?.upstream_ref === "string" ? scope.upstream_ref : null;
  };
  const planned = [...groups.values()]
    .filter((group) => group.ids.length >= 2)
    .sort(
      (left, right) =>
        left.game_id.localeCompare(right.game_id) ||
        left.edition_id.localeCompare(right.edition_id),
    )
    .map((group) => ({
      game_id: group.game_id,
      edition_id: group.edition_id,
      ports: group.ids.toSorted().map((portId): RequalificationTarget => {
        const observed = observedVersion(listings.get(portId));
        const qualified = qualifiedVersion(portId);
        const status: RequalificationStatus =
          observed === null
            ? "unobserved"
            : qualified === null
              ? "never"
              : qualified === observed
                ? "current"
                : "stale";
        counts[status]++;
        return {
          port_id: portId,
          observed_version: observed,
          qualified_version: qualified,
          status,
        };
      }),
    }));
  return { platform, groups: planned, counts };
}

export function renderRequalificationPlan(plan: RequalificationPlan) {
  const lines = [
    `Re-qualification dry run (${plan.platform}): ${plan.groups.length} competing groups`,
    `current ${plan.counts.current}, stale ${plan.counts.stale}, never ${plan.counts.never}, unobserved ${plan.counts.unobserved}`,
  ];
  for (const group of plan.groups) {
    lines.push(`\n${group.game_id} / ${group.edition_id}`);
    for (const port of group.ports)
      lines.push(
        `  ${port.status.padEnd(10)} ${port.port_id}  observed ${port.observed_version ?? "-"}  qualified ${port.qualified_version ?? "-"}`,
      );
  }
  return lines.join("\n");
}

async function main(args: string[]) {
  const option = (name: string) => {
    const index = args.indexOf(name);
    return index >= 0 ? args[index + 1] : undefined;
  };
  const listingsPath = option("--listings");
  if (!listingsPath)
    throw new Error(
      "Usage: node scripts/requalification-targets.mts --listings LISTINGS.json [--catalog CATALOG.json] [--platform PLATFORM] [--json]",
    );
  const catalogPath = option("--catalog") ?? "crates/portcove-core/catalog/catalog.json";
  const plan = requalificationPlan(
    JSON.parse(await readFile(catalogPath, "utf8")),
    JSON.parse(await readFile(listingsPath, "utf8")),
    option("--platform") ?? "windows-x86-64",
  );
  console.log(
    args.includes("--json") ? JSON.stringify(plan, null, 2) : renderRequalificationPlan(plan),
  );
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1]))
  await main(process.argv.slice(2));
