// Mod ecosystems that whole families of ports share.
//
// Many ports load mods from a catalog their engine's community already runs:
// classic Doom source ports and the /idgames archive, Quake engines and
// Quaddicted, Luanti and ContentDB. One reviewed registry entry describes each
// family's catalog. A port record declares, with pinned upstream evidence,
// which families it belongs to. The generator then derives ordinary listing
// mod websites, so a new member of a family gains its catalog by declaring
// membership, and nobody maintains per-port links.
import { readFileSync } from "node:fs";
import { isRecord } from "./runtime-values.mts";

export const modEcosystemRegistryName = "mod-ecosystems.json";
const familyId = /^[a-z0-9]+(?:-[a-z0-9]+)*$/u;
const maximumFamilies = 64;
const maximumDeclaredFamilies = 4;
const maximumEvidence = 4;
const pinnedGithubEvidence =
  /^https:\/\/github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/blob\/[0-9a-f]{40}\/[^?#\s]+(?:#L[1-9]\d*)?$/u;

export interface ModEcosystemPortal {
  id: string;
  site: "community_site" | "nexus_mods" | "mod_io" | "mod_db";
  name: string;
  url: string;
  instructions: string;
}

export interface ModEcosystemFamily {
  id: string;
  /** Reviewer-facing description of who belongs to this family. */
  members: string;
  portals: ModEcosystemPortal[];
}

export interface ModEcosystemRegistry {
  format_version: 1;
  families: ModEcosystemFamily[];
}

/** A port record's reviewed membership in one or more families. */
export interface ModEcosystemDeclaration {
  families: string[];
  /** Commit-pinned upstream lines that establish membership. */
  evidence_urls: string[];
}

function text(value: unknown, maximum: number) {
  return (
    typeof value === "string" &&
    value.trim() === value &&
    value.length > 0 &&
    value.length <= maximum &&
    !/[<>\p{Cc}]/u.test(value)
  );
}

export function checkModEcosystemRegistry(value: unknown): ModEcosystemRegistry {
  if (
    !isRecord(value) ||
    value.format_version !== 1 ||
    Object.keys(value).length !== 2 ||
    !Array.isArray(value.families) ||
    value.families.length > maximumFamilies
  )
    throw new Error("Invalid mod ecosystem registry.");
  const ids = new Set<string>();
  const portalIds = new Set<string>();
  for (const family of value.families as unknown[]) {
    if (
      !isRecord(family) ||
      Object.keys(family).length !== 3 ||
      typeof family.id !== "string" ||
      !familyId.test(family.id) ||
      ids.has(family.id) ||
      !text(family.members, 400) ||
      !Array.isArray(family.portals) ||
      family.portals.length < 1 ||
      family.portals.length > 4
    )
      throw new Error("Invalid mod ecosystem family.");
    ids.add(family.id);
    for (const portal of family.portals as unknown[]) {
      if (
        !isRecord(portal) ||
        Object.keys(portal).length !== 5 ||
        typeof portal.id !== "string" ||
        !portal.id.startsWith("family-") ||
        portal.id.length > 64 ||
        !/^[a-z0-9]+(?:-[a-z0-9]+)*$/u.test(portal.id) ||
        portalIds.has(portal.id) ||
        !["community_site", "nexus_mods", "mod_io", "mod_db"].includes(portal.site as string) ||
        !text(portal.name, 80) ||
        !text(portal.instructions, 400) ||
        typeof portal.url !== "string" ||
        portal.url.length > 256
      )
        throw new Error("Invalid mod ecosystem portal.");
      const url = URL.parse(portal.url);
      if (
        !url ||
        url.protocol !== "https:" ||
        url.href !== portal.url ||
        url.search ||
        url.hash ||
        url.port ||
        url.username ||
        portal.url.includes("%")
      )
        throw new Error("Invalid mod ecosystem portal address.");
      portalIds.add(portal.id);
    }
  }
  return value as unknown as ModEcosystemRegistry;
}

let committed: ModEcosystemRegistry | null | undefined;
/**
 * The reviewed registry committed beside the catalog source. A tree without
 * the file (an isolated generator fixture) derives no family links.
 */
export function committedModEcosystemRegistry() {
  if (committed === undefined) {
    let text: string | undefined;
    try {
      text = readFileSync(
        new URL(`../crates/portcove-core/catalog/${modEcosystemRegistryName}`, import.meta.url),
        "utf8",
      );
    } catch (error) {
      if (!(isRecord(error) && error.code === "ENOENT")) throw error;
    }
    committed = text === undefined ? null : checkModEcosystemRegistry(JSON.parse(text));
  }
  return committed ?? undefined;
}

/** Shape of a record's declaration; family names are checked against the registry later. */
export function checkModEcosystemDeclaration(value: unknown): ModEcosystemDeclaration {
  if (
    !isRecord(value) ||
    Object.keys(value).length !== 2 ||
    !Array.isArray(value.families) ||
    value.families.length < 1 ||
    value.families.length > maximumDeclaredFamilies ||
    !value.families.every((id) => typeof id === "string" && familyId.test(id)) ||
    new Set(value.families).size !== value.families.length ||
    !Array.isArray(value.evidence_urls) ||
    value.evidence_urls.length < 1 ||
    value.evidence_urls.length > maximumEvidence ||
    !value.evidence_urls.every(
      (url) => typeof url === "string" && url.length <= 512 && pinnedGithubEvidence.test(url),
    )
  )
    throw new Error(
      "mod_ecosystem_v1 requires known families and commit-pinned GitHub evidence lines.",
    );
  return value as unknown as ModEcosystemDeclaration;
}

function comparable(url: string) {
  const parsed = URL.parse(url);
  return parsed
    ? `${parsed.hostname.toLowerCase().replace(/^www\./u, "")}${parsed.pathname.replace(/\/+$/u, "")}`
    : url;
}

/**
 * Add each declared family's catalog links to the listing. Authored links and
 * the port's own declared sources take priority; `no_observed_mod_portals`
 * suppresses these links like other derived websites.
 */
export function projectModEcosystemWebsites<T extends { mod_portals?: ModEcosystemPortal[] }>(
  listing: T,
  record: {
    mod_ecosystem_v1?: ModEcosystemDeclaration;
    no_observed_mod_portals?: true;
    integration?: Record<string, unknown>;
  },
  registry: ModEcosystemRegistry | undefined,
): T {
  const declaration = record.mod_ecosystem_v1;
  // Validation-only assembly has no registry; generation always supplies it.
  if (!declaration || record.no_observed_mod_portals || !registry) return listing;
  const families = new Map(registry.families.map((family) => [family.id, family]));
  const portals = [...(listing.mod_portals ?? [])];
  const taken = new Set(portals.map(({ url }) => comparable(url)));
  const ids = new Set(portals.map(({ id }) => id));
  // The port's own definition sources already describe these destinations.
  const declared = Array.isArray(record.integration?.mod_sources)
    ? (record.integration.mod_sources as unknown[])
    : [];
  for (const entry of declared) {
    const source = isRecord(entry) && isRecord(entry.source) ? entry.source : undefined;
    if (source?.kind === "quaddicted") taken.add("quaddicted.com/db/v2");
    if (typeof source?.url === "string") taken.add(comparable(source.url));
  }
  for (const id of declaration.families) {
    const family = families.get(id);
    if (!family) throw new Error(`mod_ecosystem_v1 names unknown family ${id}.`);
    for (const portal of family.portals) {
      if (portals.length >= 8) break;
      const key = comparable(portal.url);
      if (taken.has(key) || ids.has(portal.id)) continue;
      taken.add(key);
      ids.add(portal.id);
      portals.push(structuredClone(portal));
    }
  }
  return portals.length === (listing.mod_portals ?? []).length
    ? listing
    : { ...listing, mod_portals: portals };
}
