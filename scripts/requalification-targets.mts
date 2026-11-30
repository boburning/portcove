/**
 * Dry-run planner for automatic re-qualification (#9649, step 1).
 *
 * Lists the ports where a recommendation can compare alternatives: two or more
 * managed (not user-prepared) ports of the same game edition on one platform.
 * For each it finds the candidate release on the port's default channel from
 * the client-authenticated listing directory, and whether passed
 * `automated_lifecycle` qualification of that release combines to the setup
 * coverage recommendations count (install, verify and launch). Where the
 * candidate cannot be named from tags (rolling tags, several tag streams) it
 * reports `unknown` with a reason instead of guessing. Platform asset
 * selection stays Core's: the real run asks Core for the exact offered release. It reads two local files and nothing else: no
 * network, no original files, no token, and it executes nothing. A version
 * match only plans work; a real run still binds the exact artifact digest.
 */
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { isRecord } from "./runtime-values.mts";

export type RequalificationStatus = "current" | "stale" | "never" | "unobserved" | "unknown";

export interface RequalificationTarget {
  port_id: string;
  channel: string;
  /** Newest release on the default channel; Core confirms the offered artifact. */
  candidate_version: string | null;
  /** Qualified releases whose combined coverage supports setup evidence. */
  qualified_versions: string[];
  status: RequalificationStatus;
  reason: string | null;
}

export interface RequalificationGroup {
  game_id: string;
  edition_id: string;
  ports: RequalificationTarget[];
}

export interface RequalificationPlan {
  platform: string;
  groups: RequalificationGroup[];
  /** Distinct ports per status; a port in several groups counts once. */
  counts: Record<RequalificationStatus, number>;
}

/** The steps recommendations require before a qualification is setup evidence. */
const requiredCoverage = ["install", "verify", "launch"];

const strings = (value: unknown) =>
  Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];

/** The CLI's successful `--json catalog listings` envelope, or a bare listings document. */
export function listingsFrom(document: unknown): Record<string, unknown>[] {
  if (isRecord(document) && "ok" in document && document.ok !== true)
    throw new Error("The listings export is a failed CLI response");
  const data = isRecord(document) && "data" in document ? document.data : document;
  const listings = isRecord(data) ? data.listings : data;
  if (!Array.isArray(listings)) throw new Error("The listings export has no listings array");
  return listings.filter(isRecord);
}

type Offered =
  | { status: "offered"; version: string }
  | { status: "unobserved" | "unknown"; reason: string };

/**
 * The candidate release on the default channel: the newest stable release, or
 * for a beta-only port the newest prerelease, in the provider's newest-first
 * order. Platform asset selection is Core's and is not repeated here; the real
 * run asks Core for the exact offered release and artifact.
 */
function candidateRelease(
  port: Record<string, unknown>,
  listing: Record<string, unknown> | undefined,
  channel: string,
): Offered {
  const release = isRecord(port.release) ? port.release : {};
  if (channel === "rolling" || typeof release.rolling_tag === "string")
    return { status: "unknown", reason: "rolling tag: the bytes change under one tag" };
  if (release.github_other_stream_tag_prefixes !== undefined)
    return { status: "unknown", reason: "several tag streams" };
  const observation = listing?.upstream_observation;
  if (!isRecord(observation) || !Array.isArray(observation.releases))
    return { status: "unobserved", reason: "no observed releases in the listing" };
  const candidates = observation.releases
    .filter(isRecord)
    .filter((item) => (channel === "beta") === (item.provider_prerelease === true));
  const newest = candidates[0];
  if (!newest || typeof newest.version !== "string")
    return { status: "unobserved", reason: `no observed ${channel} release` };
  return { status: "offered", version: newest.version };
}

export function requalificationPlan(
  catalog: unknown,
  listingsDocument: unknown,
  platform = "windows-x86-64",
): RequalificationPlan {
  const ports = isRecord(catalog) && Array.isArray(catalog.ports) ? catalog.ports : [];
  if (ports.length === 0) throw new Error("The catalog has no ports");
  const source =
    isRecord(catalog) && isRecord(catalog.source_catalog) ? catalog.source_catalog : {};
  const records = Array.isArray(source.qualification) ? source.qualification.filter(isRecord) : [];
  const listings = new Map(
    listingsFrom(listingsDocument).map((listing) => [String(listing.id), listing] as const),
  );
  const byId = new Map<string, Record<string, unknown>>();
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
    byId.set(port.id, port);
    for (const edition of game.source_editions.filter(isRecord)) {
      if (typeof edition.id !== "string") continue;
      const key = `${game.id}\u0000${edition.id}`;
      const group = groups.get(key) ?? { game_id: game.id, edition_id: edition.id, ids: [] };
      group.ids.push(port.id);
      groups.set(key, group);
    }
  }
  // Like recommendations: passed lifecycle records on one release combine.
  const qualifiedVersions = (portId: string) => {
    const coverage = new Map<string, Set<string>>();
    for (const record of records) {
      const scope = isRecord(record.scope) ? record.scope : {};
      if (
        scope.port_id !== portId ||
        scope.platform !== platform ||
        record.kind !== "automated_lifecycle" ||
        record.outcome !== "passed" ||
        typeof scope.upstream_ref !== "string"
      )
        continue;
      const steps = coverage.get(scope.upstream_ref) ?? new Set<string>();
      for (const step of strings(record.setup_coverage)) steps.add(step);
      coverage.set(scope.upstream_ref, steps);
    }
    return [...coverage]
      .filter(([, steps]) => requiredCoverage.every((step) => steps.has(step)))
      .map(([version]) => version)
      .toSorted();
  };
  const statuses = new Map<string, RequalificationStatus>();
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
        const port = byId.get(portId)!;
        const channels = strings(port.channels);
        const channel = channels.includes("stable") ? "stable" : (channels[0] ?? "stable");
        const offered = candidateRelease(port, listings.get(portId), channel);
        const qualified = qualifiedVersions(portId);
        const status: RequalificationStatus =
          offered.status !== "offered"
            ? offered.status
            : qualified.includes(offered.version)
              ? "current"
              : qualified.length > 0
                ? "stale"
                : "never";
        statuses.set(portId, status);
        return {
          port_id: portId,
          channel,
          candidate_version: offered.status === "offered" ? offered.version : null,
          qualified_versions: qualified,
          status,
          reason: offered.status === "offered" ? null : offered.reason,
        };
      }),
    }));
  const counts: Record<RequalificationStatus, number> = {
    current: 0,
    stale: 0,
    never: 0,
    unobserved: 0,
    unknown: 0,
  };
  for (const status of statuses.values()) counts[status]++;
  return { platform, groups: planned, counts };
}

export function renderRequalificationPlan(plan: RequalificationPlan) {
  const ports = Object.values(plan.counts).reduce((sum, count) => sum + count, 0);
  const lines = [
    `Re-qualification dry run (${plan.platform}): ${plan.groups.length} competing groups, ${ports} ports`,
    Object.entries(plan.counts)
      .map(([status, count]) => `${status} ${count}`)
      .join(", "),
  ];
  for (const group of plan.groups) {
    lines.push(`\n${group.game_id} / ${group.edition_id}`);
    for (const port of group.ports)
      lines.push(
        `  ${port.status.padEnd(10)} ${port.port_id} (${port.channel})  candidate ${port.candidate_version ?? "-"}  qualified ${port.qualified_versions.join(", ") || "-"}${port.reason ? `  [${port.reason}]` : ""}`,
      );
  }
  return lines.join("\n");
}

async function main(args: string[]) {
  const option = (name: string) => {
    const index = args.indexOf(name);
    const value = index >= 0 ? args[index + 1] : undefined;
    if (index >= 0 && (value === undefined || value.startsWith("--")))
      throw new Error(`${name} needs a value`);
    return value;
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
