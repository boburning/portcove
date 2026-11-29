import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  checkModEcosystemDeclaration,
  checkModEcosystemRegistry,
  projectModEcosystemWebsites,
  type ModEcosystemPortal,
} from "./mod-ecosystems.mts";

const registry = checkModEcosystemRegistry({
  format_version: 1,
  families: [
    {
      id: "idgames",
      members: "Classic Doom-engine source ports.",
      portals: [
        {
          id: "family-idgames",
          site: "community_site",
          name: "/idgames archive",
          url: "https://www.doomworld.com/idgames/",
          instructions: "Levels and mods for Doom-engine games.",
        },
      ],
    },
    {
      id: "quaddicted",
      members: "Single-player Quake 1 engines.",
      portals: [
        {
          id: "family-quaddicted",
          site: "community_site",
          name: "Quaddicted",
          url: "https://www.quaddicted.com/db/v2/",
          instructions: "Single-player Quake maps and mods.",
        },
      ],
    },
  ],
});
const evidence = [
  "https://github.com/owner/port/blob/0123456789abcdef0123456789abcdef01234567/README.md#L4",
];

void test("the committed registry and every declaration are valid", () => {
  const committed = checkModEcosystemRegistry(
    JSON.parse(readFileSync("crates/portcove-core/catalog/mod-ecosystems.json", "utf8")),
  );
  assert.ok(committed.families.length >= 7);
  for (const family of committed.families)
    for (const portal of family.portals) assert.ok(portal.id.startsWith("family-"));
});

void test("registry and declaration shapes refuse unsafe or unpinned data", () => {
  const family = {
    id: "x",
    members: "m",
    portals: [
      {
        id: "family-x",
        site: "community_site",
        name: "X",
        url: "https://x.example/",
        instructions: "i",
      },
    ],
  };
  for (const bad of [
    { ...family, portals: [{ ...family.portals[0], url: "http://x.example/" }] },
    { ...family, portals: [{ ...family.portals[0], url: "https://x.example/?q=1" }] },
    { ...family, portals: [{ ...family.portals[0], id: "obs-gb-1" }] },
    { ...family, portals: [{ ...family.portals[0], name: "<b>X</b>" }] },
    { ...family, portals: [] },
  ])
    assert.throws(() => checkModEcosystemRegistry({ format_version: 1, families: [bad] }));
  assert.throws(() => checkModEcosystemRegistry({ format_version: 1, families: [family, family] }));
  assert.deepEqual(
    checkModEcosystemDeclaration({ families: ["idgames"], evidence_urls: evidence }),
    {
      families: ["idgames"],
      evidence_urls: evidence,
    },
  );
  for (const bad of [
    { families: [], evidence_urls: evidence },
    { families: ["idgames", "idgames"], evidence_urls: evidence },
    { families: ["idgames"], evidence_urls: [] },
    // Evidence must be pinned to an exact commit.
    { families: ["idgames"], evidence_urls: ["https://github.com/o/r/blob/main/README.md#L4"] },
    { families: ["idgames"], evidence_urls: ["https://example.com/readme"] },
    { families: ["idgames"], evidence_urls: evidence, extra: true },
  ])
    assert.throws(() => checkModEcosystemDeclaration(bad), JSON.stringify(bad));
});

void test("families project once, after authored and declared sources", () => {
  const listing = (portals?: ModEcosystemPortal[]) => ({
    id: "port",
    ...(portals ? { mod_portals: portals } : {}),
  });
  const declared = {
    mod_ecosystem_v1: { families: ["idgames", "quaddicted"], evidence_urls: evidence },
  };
  assert.deepEqual(
    projectModEcosystemWebsites(listing(), declared, registry).mod_portals?.map(({ id }) => id),
    ["family-idgames", "family-quaddicted"],
  );
  // An authored link to the same destination keeps its own ID and wins.
  const authored = {
    id: "own",
    site: "community_site" as const,
    name: "idgames",
    url: "https://doomworld.com/idgames",
    instructions: "x",
  };
  assert.deepEqual(
    projectModEcosystemWebsites(listing([authored]), declared, registry).mod_portals?.map(
      ({ id }) => id,
    ),
    ["own", "family-quaddicted"],
  );
  // A typed Quaddicted definition source already offers that catalog.
  assert.deepEqual(
    projectModEcosystemWebsites(
      listing(),
      {
        ...declared,
        integration: { mod_sources: [{ source: { kind: "quaddicted", engine: "vk_quake" } }] },
      },
      registry,
    ).mod_portals?.map(({ id }) => id),
    ["family-idgames"],
  );
  // The catalog opt-out, no declaration and validation-only assembly add nothing.
  const unchanged = listing();
  assert.equal(
    projectModEcosystemWebsites(
      unchanged,
      { ...declared, no_observed_mod_portals: true },
      registry,
    ),
    unchanged,
  );
  assert.equal(projectModEcosystemWebsites(unchanged, {}, registry), unchanged);
  assert.equal(projectModEcosystemWebsites(unchanged, declared, undefined), unchanged);
  assert.throws(() =>
    projectModEcosystemWebsites(
      listing(),
      { mod_ecosystem_v1: { families: ["unknown"], evidence_urls: evidence } },
      registry,
    ),
  );
  // Never more than eight links.
  const full = Array.from({ length: 8 }, (_, index) => ({
    ...authored,
    id: `own-${index}`,
    url: `https://x${index}.example/`,
  }));
  assert.equal(
    projectModEcosystemWebsites(listing(full), declared, registry).mod_portals?.length,
    8,
  );
});

void test("every reassembly derives the same family links or refuses", async () => {
  const { assembleCatalogRecords, readCatalogSource } = await import("./catalog-authoring.mts");
  const { observationHash } = await import("./upstream-observer.mts");
  const source = readCatalogSource("crates/portcove-core/catalog");
  assert.ok(source.mod_ecosystems);
  const shared: Record<string, unknown> = structuredClone(source.catalog);
  delete shared.ports;
  // Discovery preparation reassembles the authored source this way.
  const again = assembleCatalogRecords(
    shared,
    source.authored,
    source.generation.facts,
    source.mod_ecosystems,
  );
  assert.equal(
    observationHash(again.directory.listings),
    observationHash(source.directory.listings),
  );
  // Without an explicit registry, assembly uses the committed one.
  assert.equal(
    observationHash(
      assembleCatalogRecords(shared, source.authored, source.generation.facts).directory.listings,
    ),
    observationHash(source.directory.listings),
  );
  assembleCatalogRecords(shared, source.authored, source.generation.facts, "validation-only");
  const unknown = source.authored.map((record) =>
    record.mod_ecosystem_v1
      ? { ...record, mod_ecosystem_v1: { ...record.mod_ecosystem_v1, families: ["nope"] } }
      : record,
  );
  assert.throws(
    () => assembleCatalogRecords(shared, unknown, source.generation.facts, source.mod_ecosystems),
    /unknown family nope/u,
  );
  const unknownFormat = source.authored.map((record) =>
    record.mod_ecosystem_v1?.formats
      ? { ...record, mod_ecosystem_v1: { ...record.mod_ecosystem_v1, formats: ["nope"] } }
      : record,
  );
  assert.throws(
    () =>
      assembleCatalogRecords(shared, unknownFormat, source.generation.facts, source.mod_ecosystems),
    /unknown format nope/u,
  );
});

void test("formats are declared alone or beside families and must be known", () => {
  const withFormats = checkModEcosystemRegistry({
    format_version: 1,
    families: [],
    formats: [{ id: "dolphin-texture-pack", name: "Dolphin texture packs", instructions: "x" }],
  });
  assert.equal(withFormats.formats?.length, 1);
  assert.throws(() =>
    checkModEcosystemRegistry({
      format_version: 1,
      families: [],
      formats: [{ id: "x", name: "<b>", instructions: "x" }],
    }),
  );
  assert.deepEqual(
    checkModEcosystemDeclaration({ formats: ["dolphin-texture-pack"], evidence_urls: evidence }),
    { formats: ["dolphin-texture-pack"], evidence_urls: evidence },
  );
  for (const bad of [
    { evidence_urls: evidence },
    { formats: [], evidence_urls: evidence },
    { formats: ["a", "a"], evidence_urls: evidence },
  ])
    assert.throws(() => checkModEcosystemDeclaration(bad), JSON.stringify(bad));
});
