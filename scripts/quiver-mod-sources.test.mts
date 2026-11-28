import assert from "node:assert/strict";
import test from "node:test";
import {
  observeQuiverModSources,
  quiverCuratedByRepository,
  quiverSourceCoordinate,
  quiverThunderstoreInstructions,
  validateQuiverModSourcesProgress,
  type QuiverModSourcesProgress,
} from "./quiver-mod-sources.mts";

const now = Date.parse("2026-11-28T12:00:00Z");

void test("curated sources normalize to exact provider coordinates", () => {
  assert.deepEqual(
    quiverSourceCoordinate({
      provider: "thunderstore",
      sourceUrl: "https://thunderstore.io/c/Banjo-Recompiled/",
    }),
    { provider: "thunderstore", community: "banjo-recompiled" },
  );
  assert.deepEqual(
    quiverSourceCoordinate({
      provider: "gamebanana",
      sourceUrl: "https://gamebanana.com/mods/games/24774",
    }),
    { provider: "gamebanana", game: 24774 },
  );
  for (const source of [
    { provider: "gamebanana", sourceUrl: "https://gamebanana.com/mods/604666" },
    { provider: "thunderstore", sourceUrl: "https://thunderstore.io/c/x/p/a/b/" },
    { provider: "thunderstore", sourceUrl: "http://thunderstore.io/c/x/" },
    { provider: "nexus", sourceUrl: "https://www.nexusmods.com/games/x" },
    { provider: "gamebanana", sourceUrl: "https://thunderstore.io/c/x/" },
  ])
    assert.equal(quiverSourceCoordinate(source), undefined, source.sourceUrl);
  // Two different communities for one repository establish neither provider.
  assert.deepEqual(
    Object.fromEntries(
      quiverCuratedByRepository([
        { app: "a", repository: "o/r", thunderstore: ["one"], gamebanana: [1] },
        { app: "b", repository: "o/r", thunderstore: ["two"], gamebanana: [1] },
      ]),
    ),
    { "o/r": { thunderstore: undefined, gamebanana: 1 } },
  );
});

function catalog(apps: unknown[], status: unknown[]) {
  return async (url: string) => {
    const offset = Number(new URL(url).searchParams.get("cursor") ?? 0);
    const items = (url.includes("/apps?") ? apps : status).slice(offset, offset + 100);
    const total = (url.includes("/apps?") ? apps : status).length;
    return {
      status: 200,
      body: { items, isDone: offset + 100 >= total, nextCursor: String(offset + 100) },
    };
  };
}
const options = (
  read: (url: string) => Promise<{ status: number; body?: unknown; retryAfter?: string }>,
) => ({
  now: () => now,
  deadline: now + 60_000,
  cadenceMs: 7 * 86_400_000,
  staleAfterMs: 28 * 86_400_000,
  read,
});

void test("both catalog indexes form one observation of curated apps", async () => {
  const apps = [
    {
      id: "a",
      launcher: {
        mods: {
          sources: [{ provider: "thunderstore", sourceUrl: "https://thunderstore.io/c/game/" }],
        },
      },
    },
    { id: "b", launcher: { folderName: "x" } },
    {
      id: "c",
      launcher: {
        mods: {
          sources: [{ provider: "gamebanana", sourceUrl: "https://gamebanana.com/games/7" }],
        },
      },
    },
  ];
  const status = [
    { id: "a", provider: "github", repository: "Owner/Port" },
    { id: "b", provider: "github", repository: "o/b" },
    { id: "c", provider: "gitlab", repository: "g/c" },
  ];
  const result = await observeQuiverModSources(undefined, options(catalog(apps, status)));
  assert.equal(result.progress.exception, null);
  assert.equal(result.requests, 2);
  // The GitLab app has no GitHub repository to bind, so it is not kept.
  assert.deepEqual(result.progress.last_complete?.apps, [
    { app: "a", repository: "owner/port", thunderstore: ["game"], gamebanana: [] },
  ]);
  validateQuiverModSourcesProgress(result.progress, now);
  // A catalog that changes between its two indexes keeps the prior evidence.
  const changed = await observeQuiverModSources(
    result.progress,
    options(catalog(apps, status.slice(0, 2))),
  );
  assert.equal(changed.progress.exception, "catalog-changed");
  assert.deepEqual(changed.progress.last_complete, result.progress.last_complete);
  const repeated = await observeQuiverModSources(
    result.progress,
    options(catalog(apps, [status[0], status[0], status[2]])),
  );
  assert.equal(repeated.progress.exception, "catalog-changed");
  assert.deepEqual(repeated.progress.last_complete, result.progress.last_complete);
  const limited = await observeQuiverModSources(
    result.progress,
    options(async () => ({ status: 429, retryAfter: "2026-12-30T00:00:00.000Z" })),
  );
  assert.equal(limited.progress.exception, "rate-limit");
  // Provider delays are honored for at most a week.
  assert.equal(limited.progress.next_due_at, new Date(now + 7 * 86_400_000).toISOString());
  assert.throws(() => validateQuiverModSourcesProgress({ ...result.progress, extra: 1 }, now));
});

void test("curated sources fill only providers nothing else supplied", async () => {
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const listing = {
    id: "port",
    name: "Port",
    summary: "Fixture",
    project_url: "https://github.com/owner/port",
    availability: "unknown",
    platforms: ["windows-x86-64"],
  };
  const catalogData = { ports: [] };
  const { sources } = catalogObservationSources({ ...catalogData, listings: [listing] });
  const ids = Object.fromEntries(sources.map(({ key }) => [key, { repository_id: 42 }]));
  const quiver: QuiverModSourcesProgress = {
    last_complete: {
      policy: "quiver-curated-mod-sources/1",
      observed_at: new Date(now).toISOString(),
      expires_at: new Date(now + 86_400_000).toISOString(),
      catalog_apps: 1,
      apps: [{ app: "a", repository: "owner/port", thunderstore: ["game"], gamebanana: [7] }],
    },
    next_due_at: new Date(now + 86_400_000).toISOString(),
    exception: null,
  };
  const state = { sources: ids, quiver_mod_sources: quiver };
  const project = (
    selected: Record<string, unknown>,
    checkpoint: unknown,
    previous?: Record<string, unknown>,
    excluded = new Set<string>(),
  ) =>
    firstPartyListingModDefaults(
      catalogData,
      [listing],
      checkpoint,
      excluded,
      now,
    )(selected, previous);
  const both = project(listing, state);
  assert.deepEqual(
    both.map(({ id, url }) => [id, url]),
    [
      ["obs-gb-7", "https://gamebanana.com/games/7"],
      ["obs-gh-thunderstore-42", "https://thunderstore.io/c/game/"],
    ],
  );
  assert.equal(both[1]?.instructions, quiverThunderstoreInstructions);
  // An authored community for a provider takes priority over the curation.
  const authored = {
    ...listing,
    mod_portals: [
      {
        id: "own",
        site: "community_site",
        name: "Thunderstore",
        url: "https://thunderstore.io/c/other/",
        instructions: "x",
      },
    ],
  };
  assert.deepEqual(
    project(authored, state).map(({ id }) => id),
    ["obs-gb-7"],
  );
  // Without a repository ID there is no stable community ID, so none is added.
  assert.deepEqual(
    project(listing, { ...state, sources: {} }).map(({ id }) => id),
    ["obs-gb-7"],
  );
  assert.deepEqual(project(listing, state, undefined, new Set(["port"])), []);
  // An unreadable checkpoint keeps only the identical signed community.
  const signed = { ...listing, mod_portals: both };
  assert.deepEqual(
    project(listing, undefined, signed)
      .map(({ id }) => id)
      .sort(),
    ["obs-gb-7", "obs-gh-thunderstore-42"],
  );
  // Expired evidence withdraws the curation.
  const expired = {
    ...state,
    quiver_mod_sources: {
      ...quiver,
      last_complete: {
        ...quiver.last_complete!,
        observed_at: new Date(now - 30 * 86_400_000).toISOString(),
        expires_at: new Date(now - 1).toISOString(),
      },
    },
  };
  assert.deepEqual(project(listing, expired), []);
});

void test("review repairs: shared repositories and registry precedence", async () => {
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const quiver = (repository: string): QuiverModSourcesProgress => ({
    last_complete: {
      policy: "quiver-curated-mod-sources/1",
      observed_at: new Date(now).toISOString(),
      expires_at: new Date(now + 86_400_000).toISOString(),
      catalog_apps: 1,
      apps: [{ app: "a", repository, thunderstore: ["game"], gamebanana: [7] }],
    },
    next_due_at: new Date(now + 86_400_000).toISOString(),
    exception: null,
  });

  // One curation for a repository behind two listings applies to neither.
  const red = { ...fixtureListing, id: "red", project_url: "https://github.com/owner/shared" };
  const gold = { ...red, id: "gold" };
  const shared = { ports: [] };
  const { sources } = catalogObservationSources({ ...shared, listings: [red, gold] });
  const ids = Object.fromEntries(sources.map(({ key }) => [key, { repository_id: 9 }]));
  const defaults = firstPartyListingModDefaults(
    shared,
    [red, gold],
    { sources: ids, quiver_mod_sources: quiver("owner/shared") },
    new Set(),
    now,
  );
  assert.deepEqual(defaults(red, undefined), []);
  assert.deepEqual(defaults(gold, undefined), []);

  // The registry's authenticated community replaces a Quiver-curated one.
  const catalogData = { ports: [] };
  const canonical = { format_version: 16, listings: [fixtureListing] };
  const fixtureSources = catalogObservationSources({
    ...catalogData,
    listings: canonical.listings,
  });
  const fixtureIds = Object.fromEntries(
    fixtureSources.sources.map(({ key }) => [key, { repository_id: 42 }]),
  );
  const registryPortal = {
    id: "obs-ts-7-12345678-9abc-4def-8123-123456789abc",
    site: "community_site" as const,
    name: "Thunderstore",
    url: "https://thunderstore.io/c/registry-community/",
    instructions: "Open the community to browse its mods.",
  };
  const delivered = projectListingDelivery(canonical, [fixturePolicy().listing_update], null, {
    now,
    firstPartyModDefaults: firstPartyListingModDefaults(
      catalogData,
      canonical.listings,
      { sources: fixtureIds, quiver_mod_sources: quiver("owner/game") },
      new Set(),
      now,
    ),
    modPortalDefaults: () => registryPortal,
  });
  const listing = (
    JSON.parse(delivered.bytes.toString()) as {
      directory: { listings: { mod_portals?: { id: string; url: string }[] }[] };
    }
  ).directory.listings[0]!;
  assert.deepEqual(
    listing.mod_portals?.map(({ id }) => id),
    ["obs-gb-7", registryPortal.id],
  );
});
