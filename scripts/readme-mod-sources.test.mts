import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { gitlabReadmeProjects, observeGitlabReadmeProject } from "./gitlab-readme-mod-sources.mts";
import { firstPartyListingModDefaults } from "./listing-mod-portal-projection.mts";
import { recordReadmeProjectAttempt } from "./readme-project-sources.mts";
import {
  classifyReadmeModLink,
  observeReadmeModSources,
  assessReadmeModDestinations,
  readmeModInstructions,
  readmeModPortalId,
  readmeModSubjects,
  recordReadmeModAttempt,
  validateReadmeModProgress,
  type ReadmeModDestination,
  type ReadmeModObservation,
} from "./readme-mod-sources.mts";

const subject = "owner/game";

void test("GitLab wiki links require the canonical GitLab project and retry clocks survive unbound reads", async () => {
  const wiki = "https://gitlab.com/owner/game/-/wikis/Mods";
  const text = [
    "## Mods",
    `[Official wiki](${wiki})`,
    "[Different host](https://github.com/owner/game/wiki/Mods)",
    "[Different project](https://gitlab.com/owner/other/-/wikis/Mods)",
  ].join("\n");
  const choices = await assessReadmeModDestinations(text, subject, "gitlab");
  assert.deepEqual(
    choices.destinations.map(({ url, rule }) => [url, rule]),
    [[wiki, "project-wiki"]],
  );
  const project = { slug: subject, provider: "gitlab" as const, port_ids: ["new-port"] };
  const now = Date.parse("2026-11-28T12:00:00Z");
  const observation = await observeGitlabReadmeProject(
    project,
    undefined,
    {
      admitRequest: () => {},
      observeResponse: () => {},
      consumeResponseBytes: () => {},
    },
    {
      now: () => now,
      fetch: async () => new Response(null, { status: 429, headers: { "Retry-After": "86400" } }),
    },
  );
  const retry = recordReadmeProjectAttempt(
    project,
    undefined,
    observation.id,
    observation.result,
    now,
    6,
  );
  assert.equal(retry.repository_id, null);
  assert.equal(retry.next_due_at, "2026-11-29T12:00:00.000Z");
});

void test("GitLab README proofs reach an exact listing without borrowing a GitHub repository ID", async () => {
  const listing = { id: "new-port", project_url: "https://gitlab.com/owner/subgroup/new-port" };
  const other = { id: "other-port", project_url: "https://github.com/owner/new-port" };
  const project = gitlabReadmeProjects([listing, other]).get("owner/subgroup/new-port");
  assert.ok(project);
  const metadata = {
    id: 7,
    visibility: "public",
    path_with_namespace: project.slug,
    web_url: listing.project_url,
    default_branch: "stable/main",
    readme_url: listing.project_url + "/-/blob/stable/main/docs/README.md",
  };
  const community = "https://thunderstore.io/c/new-port/";
  const bytes = Buffer.from(`## Mods\n[Mods](${community})`);
  const file = {
    file_path: "docs/README.md",
    size: bytes.length,
    encoding: "base64",
    content: bytes.toString("base64"),
    blob_id: createHash("sha1").update(`blob ${bytes.length}\0`).update(bytes).digest("hex"),
  };
  const requests: string[] = [];
  let admitted = 0;
  let charged = 0;
  const account = {
    admitRequest: () => {
      admitted++;
    },
    observeResponse: () => {},
    consumeResponseBytes: (size: number | null) => {
      charged += size ?? 0;
    },
  };
  const fetcher: typeof fetch = async (input) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    requests.push(url);
    if (url.endsWith("owner%2Fsubgroup%2Fnew-port")) return Response.json(metadata);
    assert.equal(
      url,
      "https://gitlab.com/api/v4/projects/7/repository/files/docs%2FREADME.md?ref=stable%2Fmain",
    );
    return Response.json(file);
  };
  const observed = await observeGitlabReadmeProject(project, 7, account, { fetch: fetcher });
  assert.equal(observed.id, 7);
  assert.equal(observed.result.state, "observed");
  assert.equal(admitted, 2);
  assert.ok(charged > bytes.length);
  const now = Date.parse("2026-11-28T12:00:00Z");
  const row = recordReadmeProjectAttempt(project, undefined, observed.id, observed.result, now, 6);
  const state = { sources: {}, readme_gitlab_projects: { [project.slug]: row } };
  const defaults = firstPartyListingModDefaults(
    { ports: [] },
    [listing, other],
    state,
    new Set(),
    now,
  );
  const portals = defaults(listing, undefined);
  assert.equal(portals.length, 1);
  assert.equal(portals[0]?.url, community);
  assert.match(portals[0]?.id ?? "", /^obs-rd-[a-f0-9]{20}$/u);
  assert.deepEqual(defaults(other, undefined), []);
  const held = await observeGitlabReadmeProject(project, 4, account, { fetch: fetcher });
  assert.deepEqual(held, {
    id: 7,
    result: { state: "held", reason: "project-repository-id-changed" },
  });
  assert.equal(requests.length, 3);
  const conflicting = firstPartyListingModDefaults(
    { ports: [] },
    [listing],
    {
      ...state,
      sources: {
        replacement: { provider: "gitlab", repository: project.slug, repository_id: 4 },
      },
    },
    new Set(),
    now,
  );
  assert.deepEqual(conflicting(listing, { ...listing, mod_portals: portals }), []);
});
const urls = async (text: string) =>
  (await assessReadmeModDestinations(text, subject)).destinations.map(
    ({ rule, url }) => `${rule} ${url}`,
  );

void test("provider community pages normalize to one canonical destination", () => {
  const cases: [string, string, string][] = [
    ["https://gamebanana.com/games/6173", "community_site", "https://gamebanana.com/games/6173"],
    [
      "https://gamebanana.com/mods/games/17088",
      "community_site",
      "https://gamebanana.com/games/17088",
    ],
    [
      "https://thunderstore.io/c/banjo-recompiled",
      "community_site",
      "https://thunderstore.io/c/banjo-recompiled/",
    ],
    [
      "https://www.nexusmods.com/daggerfallunity",
      "nexus_mods",
      "https://www.nexusmods.com/games/daggerfallunity/mods",
    ],
    [
      "https://www.nexusmods.com/games/banished/mods",
      "nexus_mods",
      "https://www.nexusmods.com/games/banished/mods",
    ],
    [
      "https://www.moddb.com/games/openra/mods",
      "mod_db",
      "https://www.moddb.com/games/openra/mods",
    ],
    ["https://openxcom.mod.io/", "mod_io", "https://mod.io/g/openxcom"],
    ["https://mod.io/g/cccp", "mod_io", "https://mod.io/g/cccp"],
    [
      "https://steamcommunity.com/app/220/workshop/",
      "community_site",
      "https://steamcommunity.com/app/220/workshop/",
    ],
  ];
  for (const [raw, site, url] of cases) {
    const found = classifyReadmeModLink(raw, { modContext: false, subject });
    assert.equal(found?.site, site, raw);
    assert.equal(found?.url, url, raw);
    assert.equal(found?.rule, "provider-community", raw);
  }
  // Individual mods identify their community, but not as a direct link.
  assert.equal(
    classifyReadmeModLink("https://www.nexusmods.com/hollowknightsilksong/mods/26", {
      modContext: true,
      subject,
    })?.rule,
    "provider-item-community",
  );
  for (const raw of [
    "https://gamebanana.com/mods/604666",
    "https://www.moddb.com/mods/arcane-dimensions",
    "https://www.nexusmods.com/users/12",
    "https://thunderstore.io/package/x/y",
    "https://gamebanana.com/games/0",
    "https://www.nexusmods.com:8443/games/x",
    "ftp://gamebanana.com/games/12",
  ])
    assert.equal(classifyReadmeModLink(raw, { modContext: true, subject }), undefined, raw);
});

void test("project collections and pages need HTTPS and mod context", () => {
  const collection = "https://github.com/someone/game-mods";
  assert.equal(classifyReadmeModLink(collection, { modContext: false, subject }), undefined);
  assert.equal(
    classifyReadmeModLink(collection, { modContext: true, subject })?.rule,
    "project-collection",
  );
  for (const raw of [
    "https://github.com/someone/game-mod-template",
    "https://github.com/someone/switch-pchtxt-mods",
    "https://github.com/someone/PS2-Game-Mods",
    "https://github.com/someone/game/blob/main/MODS.md",
    "http://example.org/mods",
    "https://example.org/mods?page=2",
    "https://discord.gg/mods",
  ])
    assert.equal(classifyReadmeModLink(raw, { modContext: true, subject }), undefined, raw);
  assert.equal(
    classifyReadmeModLink("https://github.com/owner/game/wiki/Community-Mods", {
      modContext: true,
      subject,
    })?.rule,
    "project-wiki",
  );
  // A wiki belongs to the project only on the project's own repository.
  assert.equal(
    classifyReadmeModLink("https://github.com/other/game/wiki/Mods", { modContext: true, subject }),
    undefined,
  );
  assert.deepEqual(
    classifyReadmeModLink("https://dhewm3.org/mods.html", { modContext: true, subject }),
    {
      rule: "project-mods-page",
      site: "community_site",
      name: "dhewm3.org",
      url: "https://dhewm3.org/mods.html",
      key: "https://dhewm3.org/mods.html",
    },
  );
});

void test("README context excludes credits, quotes and code, and holds conflicting communities", async () => {
  assert.deepEqual(
    await urls(
      [
        "# Game",
        "Mod support: download levels from [our ModDB page](https://www.moddb.com/games/colobot-gold-edition).",
        '<a href="https://gamebanana.com/games/720"><img alt="GameBanana"></a>',
        "## Mods",
        "Find more in [game-mods](https://github.com/someone/game-mods).",
        "## Credits",
        "- The 60 FPS patch comes from [their mods](https://github.com/x/fps-mods).",
        "- [Nexus](https://www.nexusmods.com/games/other/mods)",
        "## Usage",
        "> Quoted https://thunderstore.io/c/quoted/",
        "`https://thunderstore.io/c/code/`",
        "<code>https://thunderstore.io/c/html-code/</code>",
      ].join("\n"),
    ),
    [
      "provider-community https://www.moddb.com/games/colobot-gold-edition/mods",
      "provider-community https://gamebanana.com/games/720",
      "project-collection https://github.com/someone/game-mods",
    ],
  );
  // Two different communities on one provider establish neither.
  assert.deepEqual(
    await urls("[A](https://gamebanana.com/games/1) and [B](https://gamebanana.com/games/2)"),
    [],
  );
  // A direct community link outranks one inferred from an individual mod.
  assert.deepEqual(
    await urls(
      "Get [a mod](https://thunderstore.io/c/other/p/a/b/) from [the community](https://thunderstore.io/c/game/).",
    ),
    ["provider-community https://thunderstore.io/c/game/"],
  );
  assert.deepEqual(await urls("[Mod](https://www.nexusmods.com/skyrim/mods/1)"), [
    "provider-item-community https://www.nexusmods.com/games/skyrim/mods",
  ]);
});

function readmeResponse(text: string, options: { htmlUrl?: string; sha?: string } = {}) {
  const bytes = Buffer.from(text);
  const sha = createHash("sha1").update(`blob ${bytes.length}\0`).update(bytes).digest("hex");
  return {
    status: "observed",
    body: {
      type: "file",
      path: "README.md",
      encoding: "base64",
      size: bytes.length,
      content: bytes.toString("base64"),
      sha: options.sha ?? sha,
      html_url: options.htmlUrl ?? "https://github.com/Owner/Game/blob/main/README.md",
    },
  } as const;
}

void test("one README read yields a pinned proof, a confirmed absence or a precise hold", async () => {
  const requests: string[] = [];
  const read = (response: unknown) => async (endpoint: string) => {
    requests.push(endpoint);
    return response as { status: string };
  };
  const repository = { id: 42, slug: "owner/game" };
  const found = await observeReadmeModSources(
    repository,
    read(readmeResponse("Mods: https://gamebanana.com/games/9")),
  );
  assert.equal(found.state, "observed");
  if (found.state === "observed") {
    assert.equal(found.path, "README.md");
    assert.match(found.blob, /^[a-f0-9]{40}$/u);
    assert.deepEqual(
      found.destinations.map(({ url }) => url),
      ["https://gamebanana.com/games/9"],
    );
  }
  assert.deepEqual(requests, ["repositories/42/readme"]);
  assert.deepEqual(
    await observeReadmeModSources(
      repository,
      read({ status: "unavailable", reason: "provider-not-found" }),
    ),
    { state: "observed", repository_id: 42, path: "", blob: "", destinations: [], ambiguities: [] },
  );
  assert.deepEqual(
    await observeReadmeModSources(
      repository,
      read(readmeResponse("x", { htmlUrl: "https://github.com/else/where/blob/main/README.md" })),
    ),
    { state: "held", reason: "repository-binding-unresolved" },
  );
  assert.deepEqual(
    await observeReadmeModSources(repository, read(readmeResponse("x", { sha: "f".repeat(40) }))),
    { state: "unavailable", reason: "project-document-unverified" },
  );
  assert.deepEqual(
    await observeReadmeModSources(
      repository,
      read({ status: "unavailable", reason: "provider-transport", retry_after: "x" }),
    ),
    { state: "unavailable", reason: "provider-transport", retry_after: "x" },
  );
});

void test("a conflicting provider stays explicit while another provider succeeds", async () => {
  const repository = { id: 42, slug: "owner/game" };
  const now = Date.parse("2026-11-28T12:00:00Z");
  const subject = {
    repository_id: repository.id,
    slug: repository.slug,
    port_ids: ["a"],
    binding: "a".repeat(64),
  };
  const read = async (text: string) =>
    observeReadmeModSources(repository, async () => readmeResponse(text));
  const original = await read(
    "Mods: [first](https://gamebanana.com/games/9), [second](https://gamebanana.com/games/14), and [Thunderstore](https://thunderstore.io/c/own-game/).",
  );
  assert.equal(original.state, "observed");
  if (original.state !== "observed") return;
  assert.deepEqual(original.ambiguities, [
    {
      provider: "gamebanana",
      urls: ["https://gamebanana.com/games/14", "https://gamebanana.com/games/9"],
    },
  ]);
  assert.deepEqual(
    original.destinations.map(({ url }) => url),
    ["https://thunderstore.io/c/own-game/"],
  );
  const entry = recordReadmeModAttempt(subject, original, undefined, now, 6);
  validateReadmeModProgress({ 42: entry }, now);
  const falsePositive = recordReadmeModAttempt(
    subject,
    {
      ...original,
      destinations: [
        ...original.destinations,
        {
          rule: "provider-community",
          site: "community_site",
          name: "GameBanana",
          url: "https://gamebanana.com/games/9",
        },
      ],
    },
    undefined,
    now,
    6,
  );
  assert.throws(
    () => validateReadmeModProgress({ 42: falsePositive }, now),
    /invalid README mod proof/iu,
  );

  const unavailable = recordReadmeModAttempt(
    subject,
    { state: "unavailable", reason: "provider-transport" },
    entry,
    now + 1000,
    6,
  );
  assert.deepEqual(unavailable.last_success?.proof.ambiguities, original.ambiguities);
  assert.deepEqual(unavailable.last_success?.proof.destinations, original.destinations);

  const corrected = await read(
    "Mods: [GameBanana](https://gamebanana.com/games/9) and [Thunderstore](https://thunderstore.io/c/own-game/).",
  );
  const refreshed = recordReadmeModAttempt(subject, corrected, unavailable, now + 2000, 6);
  assert.deepEqual(refreshed.last_success?.proof.ambiguities, []);
  assert.equal(refreshed.last_success?.proof.destinations.length, 2);
  validateReadmeModProgress({ 42: refreshed }, now + 2000);
});

void test("progress keeps the last proof through outages and drops it on a hold", () => {
  const now = Date.parse("2026-11-28T12:00:00Z");
  const subjectRow = {
    repository_id: 42,
    slug: "owner/game",
    port_ids: ["a"],
    binding: "a".repeat(64),
  };
  const observed: ReadmeModObservation = {
    state: "observed",
    repository_id: 42,
    path: "README.md",
    blob: "b".repeat(40),
    destinations: [
      {
        rule: "provider-community",
        site: "community_site",
        name: "GameBanana",
        url: "https://gamebanana.com/games/9",
      },
    ],
  };
  const first = recordReadmeModAttempt(subjectRow, observed, undefined, now, 6);
  const outage = recordReadmeModAttempt(
    subjectRow,
    { state: "unavailable", reason: "provider-transport" },
    first,
    now + 1000,
    6,
  );
  assert.deepEqual(outage.last_success, first.last_success);
  assert.equal(Date.parse(outage.next_due_at) - (now + 1000), 6 * 3600_000);
  const held = recordReadmeModAttempt(
    subjectRow,
    { state: "held", reason: "repository-binding-unresolved" },
    outage,
    now + 2000,
    6,
  );
  assert.equal(held.last_success, null);
  validateReadmeModProgress({ 42: first, 43: { ...held, binding: "c".repeat(64) } }, now + 3000);
  assert.throws(() => validateReadmeModProgress({ "4x": first }, now));
  assert.throws(() =>
    validateReadmeModProgress(
      {
        42: {
          ...first,
          last_success: {
            ...first.last_success!,
            proof: {
              ...observed,
              destinations: [{ ...observed.destinations[0]!, url: "http://x.org/mods" }],
            },
          },
        },
      },
      now,
    ),
  );
  assert.throws(() =>
    recordReadmeModAttempt({ ...subjectRow, repository_id: 7 }, observed, undefined, now, 6),
  );
});

void test("subjects group listings by the exact repository they name", () => {
  const port = (id: string, project: string) => ({
    id,
    kind: "listing" as const,
    listing: { id, project_url: project },
    channels: [],
    definition_sha256: "",
    release: { repository: "x" },
  });
  const subjects = readmeModSubjects(
    [
      {
        key: "k1",
        repository: "Owner/Engine",
        scope_sha256: "",
        ports: [
          port("first-game", "https://github.com/owner/engine"),
          port("second-game", "https://github.com/Owner/Engine"),
          port("fork", "https://github.com/other/engine"),
        ],
      },
      {
        key: "k2",
        repository: "solo/port",
        scope_sha256: "",
        ports: [port("solo", "https://github.com/solo/port")],
      },
      {
        key: "k3",
        repository: "no/id",
        scope_sha256: "",
        ports: [port("unbound", "https://github.com/no/id")],
      },
    ],
    { k1: { repository_id: 9 }, k2: { repository_id: 3 }, k3: { repository_id: null } },
  );
  assert.deepEqual(
    subjects.map(({ repository_id, port_ids }) => [repository_id, port_ids]),
    [
      [3, ["solo"]],
      [9, ["first-game", "second-game"]],
    ],
  );
});

void test("mixed download channels share one README scope and explicit project holds withdraw old portals", async () => {
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const { recordReadmeProjectAttempt } = await import("./readme-project-sources.mts");
  const { readmeProjects } = await import("./readme-mod-sources.mts");
  const now = Date.parse("2026-11-28T12:00:00Z");
  const listing = { id: "first", project_url: "https://github.com/owner/project" };
  const other = { ...listing, id: "second", release_url: "https://example.org/downloads" };
  const listings = [listing, other];
  const catalog = { ports: [] };
  const sources = catalogObservationSources({ ...catalog, listings }).sources;
  const [source] = sources;
  assert.ok(source);
  const [subject] = readmeModSubjects(
    sources,
    { [source.key]: { repository_id: 55 } },
    readmeProjects(listings, sources),
  );
  assert.deepEqual(subject?.port_ids, ["first", "second"]);
  const proof = {
    state: "observed" as const,
    repository_id: 55,
    path: "README.md",
    blob: "a".repeat(40),
    destinations: [
      {
        rule: "provider-item-community" as const,
        site: "nexus_mods" as const,
        name: "Nexus Mods",
        url: "https://www.nexusmods.com/project",
      },
    ],
    ambiguities: [],
  };
  const progress = recordReadmeModAttempt(subject, proof, undefined, now, 6);
  const project = firstPartyListingModDefaults(
    catalog,
    listings,
    {
      sources: { [source.key]: { repository: "owner/project", repository_id: 55 } },
      readme_mod_sources: { 55: progress },
    },
    new Set(),
    now,
  );
  assert.deepEqual(project(listing, undefined), []);
  assert.deepEqual(project(other, undefined), []);

  const separate = { slug: "owner/project", port_ids: [other.id] };
  const acceptable = {
    ...proof,
    destinations: [
      {
        rule: "provider-community" as const,
        site: "mod_io" as const,
        name: "mod.io",
        url: "https://mod.io/g/project",
      },
    ],
  };
  const available = recordReadmeProjectAttempt(separate, undefined, 55, acceptable, now, 6);
  const observed = firstPartyListingModDefaults(
    catalog,
    [other],
    {
      sources: {},
      readme_project_sources: { "owner/project": available },
    },
    new Set(),
    now,
  );
  const previous = { ...other, mod_portals: observed(other, undefined) };
  assert.equal(previous.mod_portals.length, 1);
  const holdCheckpoint = {
    sources: {},
    readme_project_sources: {
      "owner/project": {
        repository_id: null,
        progress: null,
        next_due_at: new Date(now + 60_000).toISOString(),
        reason: "repository-binding-unresolved",
      },
    },
  };
  const ordinary = { ...other, release_url: "https://github.com/owner/project/releases" };
  for (const current of [other, ordinary]) {
    const held = firstPartyListingModDefaults(catalog, [current], holdCheckpoint, new Set(), now);
    assert.deepEqual(held(current, previous), []);
  }
  const changedAt = now + 1000;
  for (const urls of [[], ["https://mod.io/g/replacement"]]) {
    const changed = recordReadmeProjectAttempt(
      separate,
      available,
      55,
      { ...acceptable, destinations: urls.map((url) => ({ ...acceptable.destinations[0]!, url })) },
      changedAt,
      6,
    );
    const after = firstPartyListingModDefaults(
      catalog,
      [ordinary],
      {
        sources: {},
        readme_project_sources: { "owner/project": changed },
      },
      new Set(),
      changedAt,
    );
    assert.deepEqual(
      after(ordinary, previous).map(({ url }) => url),
      urls,
    );
  }
});

void test("README portals project once, after authored, bound and definition sources", async () => {
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const now = Date.parse("2026-11-28T12:00:00Z");
  const listing = {
    id: "solo",
    name: "Solo",
    summary: "Fixture",
    project_url: "https://github.com/solo/port",
    availability: "unknown",
    platforms: ["windows-x86-64"],
  };
  const second = { ...listing, id: "duo", project_url: "https://github.com/solo/port" };
  const catalog = {
    ports: [
      {
        id: "solo",
        release: { repository: "solo/port" },
        channels: ["stable"],
        mod_sources: [
          { source: { kind: "external_portal", site: "mod_io", url: "https://mod.io/g/game/" } },
        ],
      },
    ],
  };
  const listings = [listing, second];
  const { sources } = catalogObservationSources({ ...catalog, listings });
  const ids = Object.fromEntries(sources.map(({ key }) => [key, { repository_id: 5 }]));
  const [readmeSubject] = readmeModSubjects(sources, ids);
  assert.deepEqual(readmeSubject?.port_ids, ["duo", "solo"]);
  const destination = (
    url: string,
    site: ReadmeModDestination["site"] = "community_site",
    name = "Site",
  ): ReadmeModDestination => ({ rule: "provider-community", site, name, url });
  const proof = {
    state: "observed",
    repository_id: 5,
    path: "README.md",
    blob: "b".repeat(40),
    destinations: [
      destination("https://thunderstore.io/c/game/", "community_site", "Thunderstore"),
      destination("https://mod.io/g/game", "mod_io", "mod.io"),
      destination("https://dhewm3.org/mods.html"),
    ],
  } satisfies ReadmeModObservation;
  const entry = recordReadmeModAttempt(readmeSubject, proof, undefined, now, 6);
  const state = { sources: ids, readme_mod_sources: { 5: entry } };
  const project = (
    selected: Record<string, unknown>,
    checkpoint: unknown,
    previous?: Record<string, unknown>,
    excluded = new Set<string>(),
  ) =>
    firstPartyListingModDefaults(catalog, listings, checkpoint, excluded, now)(selected, previous);
  const engine = readmeModInstructions.engine;
  // The definition already offers mod.io for `solo`, so only `duo` gains it.
  assert.deepEqual(
    project(listing, state).map(({ url }) => url),
    ["https://thunderstore.io/c/game/", "https://dhewm3.org/mods.html"],
  );
  const duo = project(second, state);
  assert.deepEqual(
    duo.map(({ id, url, instructions }) => [id, url, instructions]),
    proof.destinations.map(({ url }) => [readmeModPortalId(url, 5), url, engine]),
  );
  // An authored community for the same provider takes priority.
  const authored = {
    ...second,
    mod_portals: [
      {
        id: "own",
        site: "community_site",
        name: "Thunderstore",
        url: "https://thunderstore.io/c/elsewhere/",
        instructions: "x",
      },
    ],
  };
  assert.deepEqual(
    project(authored, state).map(({ url }) => url),
    ["https://mod.io/g/game", "https://dhewm3.org/mods.html"],
  );
  assert.equal(duo[0]?.id, "obs-gh-thunderstore-5");
  // The catalog opt-out removes every generated link.
  assert.deepEqual(project(second, state, undefined, new Set(["duo"])), []);
  // Without a checkpoint, only the identical signed portals survive.
  const signed = { ...second, mod_portals: duo };
  assert.deepEqual(project(second, undefined, signed), duo);
  assert.deepEqual(
    project(second, undefined, { ...signed, project_url: "https://github.com/x/y" }),
    [],
  );
  // A hold withdraws the source for upgraded clients.
  const held = recordReadmeModAttempt(
    readmeSubject,
    { state: "held", reason: "repository-binding-unresolved" },
    entry,
    now,
    6,
  );
  assert.deepEqual(project(second, { ...state, readme_mod_sources: { 5: held } }, signed), []);
});

void test("review repairs: every recorded destination is one Core accepts", async () => {
  const long = "community-mods-" + "x".repeat(61);
  assert.equal(long.length, 76);
  const {
    destinations: [collection],
  } = await assessReadmeModDestinations(`## Mods\n[m](https://github.com/o/${long})`, subject);
  assert.equal(collection?.name, long);
  for (const host of [
    "192.168.1.10",
    "0x7f.1",
    "example.com.",
    "my_site.example",
    "foo.local",
    "-bad.example.com",
    "bad-.example.com",
    "[::1]",
  ])
    assert.deepEqual(await urls(`## Mods\n[m](https://${host}/mods)`), [], host);
  assert.deepEqual(await urls("## Mods\n[m](https://good.example.com/mods)"), [
    "project-mods-page https://good.example.com/mods",
  ]);
  // The proof validator accepts everything the classifier records.
  const now = Date.parse("2026-11-28T12:00:00Z");
  const { destinations } = await assessReadmeModDestinations(
    `## Mods\n[a](https://github.com/o/${long}) [b](https://good.example.com/mods)`,
    subject,
  );
  validateReadmeModProgress(
    {
      1: recordReadmeModAttempt(
        { repository_id: 1, slug: subject, port_ids: ["a"], binding: "a".repeat(64) },
        {
          state: "observed",
          repository_id: 1,
          path: "README.md",
          blob: "b".repeat(40),
          destinations,
        },
        undefined,
        now,
        6,
      ),
    },
    now,
  );
});

void test("review repairs: context, nesting, comments and single-mod inference", async () => {
  // Individual mod pages need mod context.
  assert.deepEqual(
    await urls("Uses [BepInEx](https://thunderstore.io/c/lethal-company/p/a/b/)."),
    [],
  );
  assert.deepEqual(await urls("Other work: [x](https://www.nexusmods.com/skyrim/mods/2)"), []);
  // A subsection of an excluded section stays excluded; a subsection of Mods keeps context.
  assert.deepEqual(
    await urls(
      [
        "## Credits",
        "### Tools",
        "[a](https://gamebanana.com/games/1)",
        "## Mods",
        "### Install",
        "[c](https://github.com/o/game-mods)",
      ].join("\n"),
    ),
    ["project-collection https://github.com/o/game-mods"],
  );
  assert.deepEqual(
    await urls('<!-- <a href="https://gamebanana.com/games/3">x</a> -->\n\nText'),
    [],
  );
});

void test("review repairs: holds and bounded retention", async () => {
  const big = readmeResponse("x");
  const oversized = { ...big, body: { ...big.body, size: 300 * 1024 } };
  assert.deepEqual(
    await observeReadmeModSources({ id: 42, slug: "owner/game" }, async () => oversized),
    { state: "held", reason: "project-document-too-large" },
  );
  const { readmeModPortals } = await import("./readme-mod-sources.mts");
  const now = Date.parse("2026-11-28T12:00:00Z");
  const single = { repository_id: 5, slug: "o/r", port_ids: ["a"], binding: "a".repeat(64) };
  const shared = { ...single, port_ids: ["a", "b"] };
  const item: ReadmeModObservation = {
    state: "observed",
    repository_id: 5,
    path: "README.md",
    blob: "b".repeat(40),
    destinations: [
      {
        rule: "provider-item-community",
        site: "nexus_mods",
        name: "Nexus Mods",
        url: "https://www.nexusmods.com/games/skyrim/mods",
      },
    ],
  };
  const first = recordReadmeModAttempt(single, item, undefined, now, 6);
  assert.equal(readmeModPortals(single, first, now).length, 1);
  // An engine shared by several games does not inherit a single-mod community.
  assert.equal(readmeModPortals(shared, { ...first, binding: shared.binding }, now).length, 0);
  const outage = recordReadmeModAttempt(
    single,
    { state: "unavailable", reason: "provider-transport" },
    first,
    now,
    6,
  );
  assert.equal(readmeModPortals(single, outage, now + 20 * 86_400_000).length, 1);
  assert.equal(readmeModPortals(single, outage, now + 22 * 86_400_000).length, 0);
});
