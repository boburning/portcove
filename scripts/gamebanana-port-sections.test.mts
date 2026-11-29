import assert from "node:assert/strict";
import test from "node:test";
import {
  acceptGameBananaSections,
  comparableTitle,
  gameBananaPortal,
  gameBananaReader,
  observeGameBananaSections,
  validateGameBananaSectionsProgress,
  type GameBananaSectionsProgress,
} from "./gamebanana-port-sections.mts";

const listing = (id: string, name: string, original: string, project: string) => ({
  id,
  name,
  summary: "Fixture",
  project_url: project,
  original_game_title: original,
  availability: "unknown",
  platforms: ["windows-x86-64"],
});
const starship = listing("starship", "Starship", "Star Fox 64", "https://github.com/o/Starship");
const twoShip = listing(
  "two-ship",
  "2Ship2Harkinian",
  "The Legend of Zelda: Majora's Mask",
  "https://github.com/a/2ship",
);
const unleashed = listing(
  "unleashed",
  "Sonic Unleashed Recompiled",
  "Sonic Unleashed",
  "https://github.com/hedge-dev/UnleashedRecomp",
);

void test("two exact rules accept a section; similar names alone do not", () => {
  const accepted = acceptGameBananaSections(
    [
      { id: 1, name: "Starship (Star Fox 64 PC Port)", homepage: "" },
      { id: 2, name: "2Ship2Harkinian (Majora's Mask PC Port)", homepage: "" },
      {
        id: 3,
        name: "Unleashed Recompiled",
        homepage: "https://github.com/hedge-dev/UnleashedRecomp/",
      },
      // Same port name but another original game: not this listing.
      { id: 4, name: "Lighthouse (Banjo-Tooie PC Port)", homepage: "" },
      { id: 5, name: "Marathon Recompiled", homepage: "https://marathon.example" },
    ],
    [
      starship,
      twoShip,
      unleashed,
      listing("lighthouse", "Lighthouse", "Banjo-Kazooie", "https://github.com/o/Lighthouse"),
    ],
  );
  assert.deepEqual(Object.fromEntries(accepted), {
    starship: { id: 1, rule: "port-section-name" },
    "two-ship": { id: 2, rule: "port-section-name" },
    unleashed: { id: 3, rule: "section-homepage" },
  });
  // Two sections for one port name, two listings for one name, and two
  // sections for one listing each establish nothing.
  assert.equal(
    acceptGameBananaSections(
      [
        { id: 1, name: "Starship (Star Fox 64 PC Port)", homepage: "" },
        { id: 9, name: "Starship (Star Fox 64 Native Port)", homepage: "" },
      ],
      [starship],
    ).size,
    0,
  );
  assert.equal(
    acceptGameBananaSections(
      [{ id: 1, name: "Starship (Star Fox 64 PC Port)", homepage: "" }],
      [starship, { ...starship, id: "starship-fork" }],
    ).size,
    0,
  );
  assert.equal(
    acceptGameBananaSections(
      [
        { id: 1, name: "Starship (Star Fox 64 PC Port)", homepage: "" },
        { id: 7, name: "Other", homepage: "https://github.com/o/starship" },
      ],
      [starship],
    ).size,
    0,
  );
});

type Answer = { status: number; body?: unknown; retryAfter?: string };
function provider(pages: unknown[][], profiles: Record<number, unknown>, total?: number) {
  const requests: string[] = [];
  const read = async (url: string): Promise<Answer> => {
    requests.push(url);
    const page = /_nPage=(\d+)/u.exec(url)?.[1];
    if (page) {
      const index = Number(page) - 1;
      return {
        status: 200,
        body: {
          _aMetadata: {
            _nRecordCount: total ?? pages.flat().length,
            _bIsComplete: index === pages.length - 1,
            _nPerpage: 50,
          },
          _aRecords: pages[index] ?? [],
        },
      };
    }
    const id = Number(/Game\/(\d+)\/ProfilePage/u.exec(url)?.[1]);
    return profiles[id] === undefined
      ? { status: 404 }
      : { status: 200, body: { _idRow: id, _sHomepage: profiles[id] } };
  };
  return { read, requests };
}
const now = Date.parse("2026-11-28T12:00:00Z");
const options = (read: (url: string) => Promise<Answer>) => ({
  now: () => now,
  deadline: now + 60_000,
  cadenceMs: 7 * 86_400_000,
  staleAfterMs: 28 * 86_400_000,
  listingNames: new Set(["starship"]),
  read,
});

void test("a complete index and candidate profiles form one observation", async () => {
  const fixture = provider(
    [
      [
        { _idRow: 1, _sName: "Starship (Star Fox 64 PC Port)" },
        { _idRow: 2, _sName: "Unrelated Game" },
      ],
      [{ _idRow: 3, _sName: "Unleashed Recompiled" }],
    ],
    { 1: "", 3: "https://github.com/hedge-dev/UnleashedRecomp" },
  );
  const result = await observeGameBananaSections(undefined, options(fixture.read));
  assert.equal(result.progress.exception, null);
  assert.deepEqual(result.progress.last_complete?.sections, [
    { id: 1, name: "Starship (Star Fox 64 PC Port)", homepage: "" },
    {
      id: 3,
      name: "Unleashed Recompiled",
      homepage: "https://github.com/hedge-dev/UnleashedRecomp",
    },
  ]);
  assert.equal(result.progress.last_complete?.indexed, 3);
  // Two index pages and two candidate profiles; no profile for the unrelated game.
  assert.equal(result.requests, 4);
  validateGameBananaSectionsProgress(result.progress, now);

  // A short index, a rate limit or a failed profile keeps the prior evidence.
  const short = provider([[{ _idRow: 1, _sName: "Starship (Star Fox 64 PC Port)" }]], { 1: "" }, 5);
  const shortResult = await observeGameBananaSections(result.progress, options(short.read));
  assert.equal(shortResult.progress.exception, "index-changed");
  assert.deepEqual(shortResult.progress.last_complete, result.progress.last_complete);
  const limited = await observeGameBananaSections(
    result.progress,
    options(async () => ({ status: 429, retryAfter: "2026-11-28T13:00:00.000Z" })),
  );
  assert.equal(limited.progress.exception, "rate-limit");
  assert.equal(limited.progress.next_due_at, "2026-11-28T13:00:00.000Z");
  const missing = provider([[{ _idRow: 1, _sName: "Starship (Star Fox 64 PC Port)" }]], {});
  assert.equal(
    (await observeGameBananaSections(result.progress, options(missing.read))).progress.exception,
    "unavailable",
  );
  assert.throws(() => validateGameBananaSectionsProgress({ ...result.progress, extra: true }, now));
});

void test("a changed total or missing final page refuses the index before reading profiles", async () => {
  const record = { _idRow: 1, _sName: "Starship (Star Fox 64 PC Port)" };
  const earlier = provider([[record]], { 1: "" });
  const prior = (await observeGameBananaSections(undefined, options(earlier.read))).progress;
  assert.ok(prior.last_complete);
  for (const failure of ["total-changed", "missing-final-page"] as const) {
    const requests: string[] = [];
    const read = async (url: string): Promise<Answer> => {
      requests.push(url);
      const page = Number(/_nPage=(\d+)/u.exec(url)?.[1]);
      if (!page) return { status: 200, body: { _idRow: 1, _sHomepage: "" } };
      return {
        status: 200,
        body: {
          _aMetadata: {
            _nRecordCount: failure === "total-changed" ? (page === 1 ? 2 : 3) : 1,
            _bIsComplete: failure === "total-changed" && page === 2,
          },
          _aRecords:
            page === 1
              ? [record]
              : failure === "total-changed"
                ? [{ _idRow: 2, _sName: "Other" }]
                : [],
        },
      };
    };
    const result = await observeGameBananaSections(prior, options(read));
    assert.equal(result.progress.exception, "index-changed", failure);
    assert.deepEqual(result.progress.last_complete, prior.last_complete, failure);
    assert.equal(result.requests, 2, failure);
    assert.ok(
      requests.every((url) => url.includes("/Game/Index")),
      failure,
    );
  }
});

void test("accepted sections project once, with the registry's linked community", async () => {
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { observationHash } = await import("./upstream-observer.mts");
  const listings = [starship, twoShip];
  const catalog = { ports: [] };
  const sections: GameBananaSectionsProgress = {
    last_complete: {
      policy: "gamebanana-port-sections/1",
      observed_at: new Date(now).toISOString(),
      expires_at: new Date(now + 28 * 86_400_000).toISOString(),
      indexed: 2,
      sections: [
        { id: 21612, name: "Starship (Star Fox 64 PC Port)", homepage: "" },
        { id: 20371, name: "2Ship2Harkinian (Majora's Mask PC Port)", homepage: "" },
      ],
    },
    next_due_at: new Date(now + 7 * 86_400_000).toISOString(),
    exception: null,
  };
  const communities = [
    {
      community: "2-ship-2-harkinian",
      game_uuid: "12345678-9abc-4def-8123-123456789abc",
      listed: true,
      gamebanana_game: 20371,
    },
  ];
  const registry = {
    last_complete: {
      format: 1 as const,
      source:
        "https://thunderstore.io/api/experimental/schema/ecosystem-json-data/latest/" as const,
      schema: "0.3.0" as const,
      observed_at: new Date(now).toISOString(),
      expires_at: new Date(now + 6 * 3600_000).toISOString(),
      response_sha256: "a".repeat(64),
      communities_sha256: observationHash(communities),
      communities,
    },
    next_due_at: new Date(now + 3600_000).toISOString(),
    exception: null,
  };
  const state = { sources: {}, gamebanana_sections: sections, mod_provider_registry: registry };
  const project = (
    selected: Record<string, unknown>,
    checkpoint: unknown,
    previous?: Record<string, unknown>,
    excluded = new Set<string>(),
  ) =>
    firstPartyListingModDefaults(catalog, listings, checkpoint, excluded, now)(selected, previous);

  assert.deepEqual(project(starship, state), [gameBananaPortal(21612)]);
  const two = project(twoShip, state);
  assert.deepEqual(
    two.map(({ id, url }) => [id, url]),
    [
      ["obs-gb-20371", "https://gamebanana.com/games/20371"],
      [
        "obs-ts-20371-12345678-9abc-4def-8123-123456789abc",
        "https://thunderstore.io/c/2-ship-2-harkinian/",
      ],
    ],
  );
  // A different authored GameBanana game keeps the listing's existing identity,
  // so neither the section nor its linked community is added.
  const authored = {
    ...twoShip,
    mod_portals: [
      {
        id: "own",
        site: "community_site",
        name: "GameBanana",
        url: "https://gamebanana.com/games/1",
        instructions: "x",
      },
    ],
  };
  assert.deepEqual(project(authored, state), []);
  assert.deepEqual(project(starship, state, undefined, new Set(["starship"])), []);
  // Expired evidence withdraws; an unreadable checkpoint keeps identical signed links.
  const expired = {
    ...state,
    gamebanana_sections: {
      ...sections,
      last_complete: {
        ...sections.last_complete!,
        observed_at: new Date(now - 30 * 86_400_000).toISOString(),
        expires_at: new Date(now - 1).toISOString(),
      },
    },
  };
  assert.deepEqual(project(starship, expired), []);
  const signed = { ...starship, mod_portals: [gameBananaPortal(21612)] };
  assert.deepEqual(project(starship, undefined, signed), [gameBananaPortal(21612)]);
  assert.deepEqual(
    project(starship, undefined, { ...signed, project_url: "https://github.com/x/y" }),
    [],
  );
});

void test("review repairs: identity precedence, reader delays and title normalization", async () => {
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { observationHash } = await import("./upstream-observer.mts");
  // An authored GameBanana game other than the accepted section keeps both the
  // GameBanana and the Thunderstore identity with the existing reviewed choice.
  const communities = [
    {
      community: "port-community",
      game_uuid: "12345678-9abc-4def-8123-123456789abc",
      listed: true,
      gamebanana_game: 21612,
    },
  ];
  const state = {
    sources: {},
    gamebanana_sections: {
      last_complete: {
        policy: "gamebanana-port-sections/1",
        observed_at: new Date(now).toISOString(),
        expires_at: new Date(now + 86_400_000).toISOString(),
        indexed: 1,
        sections: [{ id: 21612, name: "Starship (Star Fox 64 PC Port)", homepage: "" }],
      },
      next_due_at: new Date(now + 86_400_000).toISOString(),
      exception: null,
    },
    mod_provider_registry: {
      last_complete: {
        format: 1,
        source: "https://thunderstore.io/api/experimental/schema/ecosystem-json-data/latest/",
        schema: "0.3.0",
        observed_at: new Date(now).toISOString(),
        expires_at: new Date(now + 3600_000).toISOString(),
        response_sha256: "a".repeat(64),
        communities_sha256: observationHash(communities),
        communities,
      },
      next_due_at: new Date(now + 3600_000).toISOString(),
      exception: null,
    },
  };
  const project = (
    selected: Record<string, unknown>,
    catalog: Record<string, unknown> = { ports: [] },
  ) =>
    firstPartyListingModDefaults(catalog, [starship], state, new Set(), now)(selected, undefined);
  const other = {
    ...starship,
    mod_portals: [
      {
        id: "own",
        site: "community_site",
        name: "GameBanana",
        url: "https://gamebanana.com/games/9",
        instructions: "x",
      },
    ],
  };
  assert.deepEqual(project(other), []);
  // The same game already present (for example from a README) still brings its community.
  const same = {
    ...other,
    mod_portals: [{ ...other.mod_portals[0]!, url: "https://gamebanana.com/games/21612" }],
  };
  assert.deepEqual(
    project(same).map(({ url }) => url),
    ["https://thunderstore.io/c/port-community/"],
  );
  // A definition that already declares the community is not repeated.
  assert.deepEqual(
    project(starship, {
      ports: [
        {
          id: "starship",
          release: { repository: "o/Starship" },
          channels: ["stable"],
          mod_sources: [
            {
              source: {
                kind: "external_portal",
                site: "community_site",
                url: "https://thunderstore.io/c/port-community/",
              },
            },
          ],
        },
      ],
    }).map(({ url }) => url),
    ["https://gamebanana.com/games/21612"],
  );

  // A rate limit with an HTML body keeps the provider's delay.
  const reader = (response: Response) =>
    gameBananaReader(
      async () => response,
      () => 10_000,
    );
  const limited = await reader(
    new Response("<html>slow down</html>", { status: 429, headers: { "retry-after": "120" } }),
  )("https://gamebanana.com/apiv11/Game/Index?_nPage=1&_nPerpage=50");
  assert.equal(limited.status, 429);
  assert.match(String(limited.retryAfter), /^\d{4}-\d{2}-\d{2}T/u);
  const html = await reader(new Response("<html>", { status: 200 }))(
    "https://gamebanana.com/apiv11/Game/1/ProfilePage",
  );
  assert.equal(html.status, 0);
  assert.equal(
    (
      await gameBananaReader(
        async () => new Response("{}"),
        () => 500,
      )("https://gamebanana.com/x")
    ).status,
    0,
  );

  // NFKC keeps accented letters whole; a shared subtitle alone matches nothing.
  assert.equal(comparableTitle("Pokémon: Ｒｅｄ"), "pokémon red");
  assert.equal(
    acceptGameBananaSections(
      [{ id: 5, name: "Other (Director's Cut PC Port)", homepage: "" }],
      [listing("x", "Starship", "Some Game: Director's Cut", "https://github.com/o/x")],
    ).size,
    0,
  );
});

void test("declared emulator formats reach the original game's section, and nothing else does", async () => {
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { gameBananaSectionsDue, originalGameSection } =
    await import("./gamebanana-port-sections.mts");
  const port = (id: string, original: string) => ({
    id,
    name: id,
    summary: "Fixture",
    project_url: `https://github.com/o/${id}`,
    original_game_title: original,
    availability: "unknown",
    platforms: ["windows-x86-64"],
  });
  const melee = port("melee-port", "Super Smash Bros. Melee");
  const ambiguous = port("doubled-port", "Twin Title");
  const undeclared = port("plain-port", "Super Smash Bros. Melee");
  const sections: GameBananaSectionsProgress = {
    last_complete: {
      policy: "gamebanana-port-sections/1",
      observed_at: new Date(now).toISOString(),
      expires_at: new Date(now + 86_400_000).toISOString(),
      indexed: 3,
      sections: [],
      original_games: [
        { id: 5706, name: "Super Smash Bros. Melee" },
        { id: 1, name: "Twin Title" },
        { id: 2, name: "Twin Title" },
      ],
    },
    next_due_at: new Date(now + 86_400_000).toISOString(),
    exception: null,
  };
  validateGameBananaSectionsProgress(sections, now);
  assert.equal(originalGameSection(sections.last_complete, "super smash bros  melee")?.id, 5706);
  assert.equal(originalGameSection(sections.last_complete, "Twin Title"), undefined);
  // An older snapshot without original games is read again once.
  const { original_games: _, ...older } = sections.last_complete!;
  assert.equal(gameBananaSectionsDue({ ...sections, last_complete: older }, now), true);
  assert.equal(gameBananaSectionsDue(sections, now), false);

  const format = {
    id: "dolphin-texture-pack",
    name: "Dolphin texture packs",
    instructions: "This port loads texture packs made for the Dolphin emulator.",
  };
  const listings = [melee, ambiguous, undeclared];
  const project = (
    selected: Record<string, unknown>,
    checkpoint: unknown,
    previous?: Record<string, unknown>,
    excluded = new Set<string>(),
  ) =>
    firstPartyListingModDefaults({ ports: [] }, listings, checkpoint, excluded, now, {
      declarations: new Map([
        ["melee-port", ["dolphin-texture-pack"]],
        ["doubled-port", ["dolphin-texture-pack"]],
      ]),
      formats: [format],
    })(selected, previous);
  const state = { sources: {}, gamebanana_sections: sections };
  const linked = project(melee, state);
  assert.deepEqual(linked, [{ ...gameBananaPortal(5706), instructions: format.instructions }]);
  assert.deepEqual(project(undeclared, state), []);
  assert.deepEqual(project(ambiguous, state), []);
  assert.deepEqual(project(melee, state, undefined, new Set(["melee-port"])), []);
  // An existing GameBanana link keeps the listing's identity.
  const own = {
    ...melee,
    mod_portals: [
      {
        id: "own",
        site: "community_site",
        name: "GameBanana",
        url: "https://gamebanana.com/games/9",
        instructions: "x",
      },
    ],
  };
  assert.deepEqual(project(own, state), []);
  // A repository-exact Quiver curation outranks the original-title match.
  const curatedState = {
    ...state,
    quiver_mod_sources: {
      last_complete: {
        policy: "quiver-curated-mod-sources/1",
        observed_at: new Date(now).toISOString(),
        expires_at: new Date(now + 86_400_000).toISOString(),
        catalog_apps: 1,
        apps: [{ app: "a", repository: "o/melee-port", thunderstore: [], gamebanana: [77] }],
      },
      next_due_at: new Date(now + 86_400_000).toISOString(),
      exception: null,
    },
  };
  assert.deepEqual(project(melee, curatedState), [gameBananaPortal(77)]);
  // A shared repository gets no Quiver link, so it keeps the format link.
  const sibling = { ...port("sibling-port", "Other"), project_url: melee.project_url };
  assert.deepEqual(
    firstPartyListingModDefaults({ ports: [] }, [melee, sibling], curatedState, new Set(), now, {
      declarations: new Map([["melee-port", ["dolphin-texture-pack"]]]),
      formats: [format],
    })(melee, undefined),
    linked,
  );
  // Without a readable checkpoint only the identical signed link survives.
  assert.deepEqual(project(melee, undefined, { ...melee, mod_portals: linked }), linked);
  assert.deepEqual(project(melee, undefined, { ...melee, mod_portals: [gameBananaPortal(5706)] }), [
    gameBananaPortal(5706),
  ]);
});

void test("reads overlap within a bound and failures name their cause", async () => {
  // 120 index entries over three pages, every one a candidate.
  const records = Array.from({ length: 120 }, (_, index) => ({
    _idRow: index + 1,
    _sName: `Port ${index + 1} (Game PC Port)`,
  }));
  const pages = [records.slice(0, 50), records.slice(50, 100), records.slice(100)];
  const profiles = Object.fromEntries(records.map(({ _idRow }) => [_idRow, ""]));
  const base = provider(pages, profiles);
  let inFlight = 0;
  let peak = 0;
  const slow = async (url: string) => {
    inFlight++;
    peak = Math.max(peak, inFlight);
    await new Promise((resolve) => setTimeout(resolve, 1));
    inFlight--;
    return base.read(url);
  };
  const result = await observeGameBananaSections(undefined, options(slow));
  assert.equal(result.progress.exception, null);
  assert.equal(result.progress.last_complete?.indexed, 120);
  assert.equal(result.progress.last_complete?.sections.length, 120);
  assert.equal(result.requests, 123);
  assert.ok(peak > 1 && peak <= 6, `peak ${peak}`);

  const failing = (status: number) => async (url: string) =>
    url.includes("ProfilePage") ? { status } : base.read(url);
  for (const [status, exception] of [
    [403, "blocked"],
    [401, "blocked"],
    [503, "unavailable"],
    [0, "unavailable"],
  ] as const)
    assert.equal(
      (await observeGameBananaSections(undefined, options(failing(status)))).progress.exception,
      exception,
      String(status),
    );
  // A rate limit inside the pool keeps its delay; a throwing reader is a failure.
  let afterLimit = 0;
  let limited = false;
  const limitedRead = async (url: string) => {
    if (limited) afterLimit++;
    if (url.includes("ProfilePage/") || !url.includes("/Game/60/")) return base.read(url);
    limited = true;
    return { status: 429, retryAfter: new Date(now + 3_600_000).toISOString() };
  };
  const rateLimited = await observeGameBananaSections(undefined, options(limitedRead));
  assert.equal(rateLimited.progress.exception, "rate-limit");
  assert.equal(rateLimited.progress.next_due_at, new Date(now + 3_600_000).toISOString());
  assert.ok(afterLimit <= 5, `started ${afterLimit} after the limit`);
  const throwing = async (url: string): Promise<Answer> => {
    if (url.includes("ProfilePage")) throw new Error("reader failed");
    return base.read(url);
  };
  assert.equal(
    (await observeGameBananaSections(undefined, options(throwing))).progress.exception,
    "unavailable",
  );
  // The lane ran out of time: reads stop and the cause is the deadline.
  let clock = now;
  const late = await observeGameBananaSections(undefined, {
    ...options(async (url) => {
      clock += 30_000;
      return base.read(url);
    }),
    now: () => clock,
  });
  assert.equal(late.progress.exception, "deadline");
  assert.ok(late.requests < 123);
});
