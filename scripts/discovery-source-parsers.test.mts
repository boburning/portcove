import assert from "node:assert/strict";
import test from "node:test";
import {
  parseDecompBuddyCatalog,
  parseDecompBuddyWaiting,
  parseDecompFunGames,
  parseDecompFunProjects,
  parsePortIssues,
  parseRecompendiumCatalog,
  parseUnbakedGame,
  parseUnbakedInventory,
} from "./discovery-source-parsers.mts";
import type { DiscoverySession as Session } from "./daily-discovery-session.mts";
import { parseLeadState } from "./discovery-leads.mts";
import {
  completeExternalInventory,
  currentPortIndexes,
  externalListIds,
  dueExternalInventoryItems,
  externalHintSummary,
  mergeExternalInventoryItem,
  mergeExternalList,
  parseExternalLeadState,
  recordExternalInventory,
  recordExternalInventoryItemFailure,
} from "./discovery-external-lists.mts";

const now = "2026-11-23T17:00:00.000Z";
const day = 86400000;
const later = (days: number) => new Date(Date.parse(now) + days * day).toISOString();

// Shapes observed live on 2026-11-23; identities are anonymized.
const catalog = (games: unknown[], count = games.length) =>
  JSON.stringify({
    schema: 1,
    generatedAt: "2026-11-23T14:24:32.842Z",
    count,
    sources: { finds: { label: "Individual Finds", count: 1 } },
    games,
  });
const catalogGame = (id: string, repoUrl: string, extra: Record<string, unknown> = {}) => ({
  id,
  slug: id.split("#")[1] ?? "game",
  title: "Game",
  console: "Wii",
  repoUrl,
  host: "github",
  platforms: ["Linux", "Windows"],
  version: "v1.0.0",
  latestVersion: "v1.4.0",
  status: "latest",
  sources: ["portsdr", "finds"],
  facts: { completeness: "playable", takedown: false },
  ...extra,
});

void test("Decomp Buddy's catalog keeps per-game claims, lineage and unsupported hosts", () => {
  const parsed = parseDecompBuddyCatalog(
    catalog([
      catalogGame("github:owner/driftdroid#mario-kart-wii", "https://github.com/owner/driftdroid"),
      catalogGame("github:owner/driftdroid#other-game", "https://github.com/owner/driftdroid", {
        title: "Other Game",
      }),
      catalogGame("magicbean:team/port", "https://git.magicbean.dev/team/port", {
        sources: ["list:https://tanookistudios.com/decomp-buddy/magicbean.json"],
        takedown: true,
      }),
    ]),
  );
  assert.deepEqual(
    parsed.entries.map((entry) => [entry.key, entry.host]),
    [
      ["https://git.magicbean.dev/team/port", "web"],
      ["https://github.com/owner/driftdroid", "github"],
    ],
  );
  const shared = parsed.entries[1]!.source_entries!;
  assert.equal(shared.length, 2, "a multi-game repository keeps each game's claim");
  assert.deepEqual(shared[0]!.origin, ["decomp-buddy-finds", "portsdr"]);
  assert.deepEqual(shared[0]!.targets, ["Linux", "Windows"]);
  assert.equal(shared[0]!.latest_release, "v1.4.0");
  assert.equal(shared[0]!.method, "playable");
  assert.equal(parsed.entries[0]!.source_entries![0]!.status, "latest,takedown");
  assert.throws(() => parseDecompBuddyCatalog(catalog([], 2)), /Incomplete/u);
  assert.throws(
    () => parseDecompBuddyCatalog(JSON.stringify({ schema: 2, count: 0, games: [] })),
    /Unsupported Decomp Buddy catalog schema/u,
  );
  assert.throws(() => parseDecompBuddyCatalog("{"), /Malformed/u);
});

void test("Decomp Buddy's waiting projects are hints and its own rejections are excluded", () => {
  const parsed = parseDecompBuddyWaiting(
    JSON.stringify({
      updatedAt: now,
      games: [{ repo: "owner/piney", title: ".hack", console: "PlayStation 2" }],
      hidden: [{ repo: "owner/list", title: "awesome list", reason: "Not a game" }],
    }),
  );
  assert.equal(parsed.entries[0]!.key, "https://github.com/owner/piney");
  assert.equal(parsed.entries[0]!.source_entries![0]!.status, "waiting");
  assert.equal(parsed.excluded, 1);
});

const project = (owner: string, repo: string, extra: Record<string, unknown> = {}) => ({
  owner,
  repo,
  name: repo,
  repository: `https://github.com/${owner}/${repo}`,
  game_title: "Battle Game",
  platform: { key: "gc", name: "GameCube" },
  slot: "gc:battle-game",
  leader: true,
  listed_as: `${owner}/${repo}`,
  archived: false,
  versions: [{ id: "GQPE78", default: true, decompiled_percent: 38.06 }],
  ...extra,
});

void test("decomp.fun keeps alternate implementations and treats progress in bands", () => {
  const projects = parseDecompFunProjects(
    JSON.stringify({
      api_version: 1,
      projects: [
        project("lead", "game"),
        project("other", "game", { leader: false, listed_as: "lead/game" }),
      ],
    }),
  );
  assert.equal(projects.entries.length, 2, "a leader never suppresses another project");
  const [leader, alternate] = projects.entries.map((entry) => entry.source_entries![0]!);
  assert.equal(leader!.status, "leader");
  assert.equal(alternate!.status, "alternate-of:lead/game");
  assert.deepEqual(leader!.games, ["gc:battle-game"]);
  assert.equal(leader!.progress_band, 3);
  const moved = parseDecompFunProjects(
    JSON.stringify({
      api_version: 1,
      projects: [
        project("lead", "game", { versions: [{ default: true, decompiled_percent: 39.9 }] }),
      ],
    }),
  );
  assert.equal(
    moved.entries[0]!.source_entries![0]!.fingerprint,
    leader!.fingerprint,
    "a small percentage move is not a change",
  );
  assert.throws(
    () => parseDecompFunProjects(JSON.stringify({ api_version: 2, projects: [] })),
    /API version/u,
  );

  const games = parseDecompFunGames(
    JSON.stringify({
      api_version: 1,
      count: 1,
      games: {
        "gc:battle-game": {
          platform: "gc",
          title: "Battle Game",
          leader: "lead/game",
          decompiled_percent: 38.06,
          others: ["other/game"],
        },
      },
    }),
  );
  assert.deepEqual(
    games.entries.map((entry) => [entry.key, entry.source_entries![0]!.status]),
    [
      ["https://github.com/lead/game", "leader"],
      ["https://github.com/other/game", "alternate-of:lead/game"],
    ],
  );
  assert.throws(
    () => parseDecompFunGames(JSON.stringify({ api_version: 1, count: 2, games: {} })),
    /Incomplete/u,
  );
});

const inventoryRow = (slug: string, extra: Record<string, unknown> = {}) => ({
  slug,
  title: slug,
  platform: "PC",
  has_public_code: true,
  stars: 1,
  last_push: "2026-11-15",
  runs_on: ["Windows"],
  url: `https://unbaked.games/games/${slug}/`,
  json: `https://unbaked.games/api/games/${slug}.json`,
  ...extra,
});
const gameRecord = (slug: string, projects: unknown[], extra: Record<string, unknown> = {}) =>
  JSON.stringify({ slug, title: slug, platform: "DOS", has_public_code: true, projects, ...extra });

void test("unbaked's inventory and records keep projects, candidates and official sites", () => {
  const rows = parseUnbakedInventory(
    JSON.stringify({ count: 2, games: [inventoryRow("doom"), inventoryRow("spelunky-2")] }),
  );
  assert.deepEqual(
    rows.map((row) => row.slug),
    ["doom", "spelunky-2"],
  );
  const starred = parseUnbakedInventory(
    JSON.stringify({ count: 1, games: [inventoryRow("doom", { stars: 99 })] }),
  );
  assert.equal(starred[0]!.fingerprint, rows[0]!.fingerprint, "popularity is not a change");
  const pushed = parseUnbakedInventory(
    JSON.stringify({ count: 1, games: [inventoryRow("doom", { last_push: "2026-11-23" })] }),
  );
  assert.notEqual(pushed[0]!.fingerprint, rows[0]!.fingerprint);
  for (const bad of [
    { count: 3, games: [inventoryRow("doom")] },
    { games: [inventoryRow("doom", { json: "https://evil.example/doom.json" })] },
    { games: [inventoryRow("doom"), inventoryRow("doom")] },
  ])
    assert.throws(() => parseUnbakedInventory(JSON.stringify(bad)), /unbaked inventory/u);

  const doom = parseUnbakedGame(
    gameRecord("doom", [
      {
        name: "a",
        url: "https://github.com/owner/a",
        methods: ["Source port"],
        runs_on: ["Linux"],
      },
      { name: "b", url: "https://sourceforge.net/projects/b/files/", methods: ["Source port"] },
      { name: "c", url: null, website: "https://c.example.org/", methods: ["Source port"] },
      { name: "d", url: null, website: null },
      { name: "tool", url: "https://github.com/owner/tool", general_tool: true },
    ]),
    "doom",
  );
  assert.deepEqual(
    doom.entries.map((entry) => [entry.key, entry.host]),
    [
      ["https://c.example.org", "web"],
      ["https://github.com/owner/a", "github"],
      ["https://sourceforge.net/projects/b", "web"],
    ],
  );
  assert.equal(doom.unlinked, 1);
  assert.equal(doom.excluded, 1, "a general tool is outside native-port scope");
  const candidate = parseUnbakedGame(
    gameRecord(
      "spelunky-2",
      [{ name: "overlay", url: "https://github.com/owner/overlay", methods: ["RE candidate"] }],
      { has_public_code: false },
    ),
    "spelunky-2",
  );
  assert.match(candidate.entries[0]!.source_entries![0]!.status, /candidate-without-public-code/u);
  assert.throws(() => parseUnbakedGame(gameRecord("other", []), "doom"), /Unsupported/u);
  // A game whose only projects are general tools is a complete, empty read.
  const toolsOnly = parseUnbakedGame(
    gameRecord("3-d-tetris", [
      { name: "vbrecomp", url: "https://github.com/owner/vbrecomp", general_tool: true },
    ]),
    "3-d-tetris",
  );
  assert.deepEqual([toolsOnly.entries.length, toolsOnly.excluded], [0, 1]);
});

void test("an unbaked baseline resumes after interruption, reconciles changes and keeps hints", () => {
  const rows = parseUnbakedInventory(
    JSON.stringify({
      count: 3,
      games: [inventoryRow("a"), inventoryRow("b"), inventoryRow("c", { has_public_code: false })],
    }),
  );
  let state = recordExternalInventory(undefined, "unbaked-registry", rows, now, "f".repeat(64));
  assert.deepEqual(dueExternalInventoryItems(state, "unbaked-registry", now), ["a", "b", "c"]);
  const record = (slug: string) =>
    parseUnbakedGame(
      gameRecord(slug, [{ name: slug, url: `https://github.com/owner/${slug}` }]),
      slug,
    );
  // A run stops after one record: its findings stand and the rest stay due.
  state = mergeExternalInventoryItem(state, "unbaked-registry", "a", record("a"), now);
  assert.ok(state.hints["https://github.com/owner/a"]);
  assert.deepEqual(dueExternalInventoryItems(state, "unbaked-registry", now), ["b", "c"]);
  assert.throws(
    () => completeExternalInventory(state, "unbaked-registry", now, "games.json"),
    /due items/u,
  );
  assert.equal(
    state.lists["unbaked-registry"],
    undefined,
    "no complete claim over unfinished work",
  );
  // A failed record waits a day; a later run finishes the rest.
  state = recordExternalInventoryItemFailure(state, "unbaked-registry", "b", now);
  assert.deepEqual(dueExternalInventoryItems(state, "unbaked-registry", now), ["c"]);
  state = mergeExternalInventoryItem(state, "unbaked-registry", "c", record("c"), now);
  assert.deepEqual(dueExternalInventoryItems(state, "unbaked-registry", now), []);
  assert.throws(
    () => completeExternalInventory(state, "unbaked-registry", now, "games.json"),
    /due items/u,
    "an item waiting out a failed read keeps the list incomplete",
  );
  const next = later(1);
  assert.deepEqual(dueExternalInventoryItems(state, "unbaked-registry", next), ["b"]);
  state = mergeExternalInventoryItem(state, "unbaked-registry", "b", record("b"), next);
  state = completeExternalInventory(state, "unbaked-registry", next, "games.json");
  assert.equal(state.lists["unbaked-registry"]?.entries, 3);
  assert.deepEqual(parseExternalLeadState(state), state);
  const summary = externalHintSummary(state, new Set(), new Map(), next);
  assert.deepEqual(summary.inventories["unbaked-registry"], {
    inventory_at: now,
    items: 3,
    read: 3,
    due: 0,
    candidates_without_public_code: 1,
  });

  // A changed row is due again; an unchanged one waits for reconciliation.
  const changed = parseUnbakedInventory(
    JSON.stringify({
      count: 2,
      games: [inventoryRow("a", { last_push: "2026-11-24" }), inventoryRow("b")],
    }),
  );
  state = recordExternalInventory(state, "unbaked-registry", changed, later(2), "e".repeat(64));
  assert.deepEqual(dueExternalInventoryItems(state, "unbaked-registry", later(2)), ["a"]);
  assert.deepEqual(dueExternalInventoryItems(state, "unbaked-registry", later(31)), ["a", "b"]);
  // A record read by another parser version is read again.
  const reparsed = structuredClone(state);
  reparsed.inventories!["unbaked-registry"]!.items.b!.parser = 0;
  assert.deepEqual(dueExternalInventoryItems(reparsed, "unbaked-registry", later(2)), ["a", "b"]);
  assert.ok(state.hints["https://github.com/owner/c"], "leaving the registry keeps the hint");
  assert.equal(state.inventories?.["unbaked-registry"]?.items.c, undefined);

  // A record naming the same project as another source joins its hint.
  const merged = mergeExternalList(
    state,
    "unbaked-additions",
    {
      entries: [
        {
          key: "https://github.com/owner/a",
          url: "https://github.com/owner/a",
          host: "github",
          title: "a",
        },
      ],
      unlinked: 0,
    },
    later(2),
    "additions.json",
  );
  assert.deepEqual(merged.hints["https://github.com/owner/a"]?.lists, [
    "unbaked-additions",
    "unbaked-registry",
  ]);
});

void test("Recompendium keeps identities and attributed claims, never its prose", () => {
  const parsed = parseRecompendiumCatalog(
    JSON.stringify({
      formato: 1,
      generado: now,
      entradas: [
        {
          entry: "recomps/007-agent-under-fire",
          juego: "007-agent-under-fire",
          nombre: "007: Agent Under Fire",
          proyecto: "007: Agent Under Fire",
          repo: "owner/007-recomp",
          consola: "xbox",
          estado: "playable",
          metodo: "recomp",
          toolchain: "XboxXBE-Recomp",
          retirado: false,
          sin_enlace: false,
          version: "v1.0.3",
          desc: { es: "Texto con licencia", en: "Licensed text" },
          requisitos: { en: "Windows 10" },
        },
        {
          entry: "ports/re3",
          juego: "gta3",
          nombre: "re3",
          repo: "GTAmodding/re3",
          retirado: true,
        },
        { entry: "ports/nolink", juego: "x", nombre: "x", repo: "", sin_enlace: true },
      ],
    }),
  );
  assert.deepEqual(
    parsed.entries.map((entry) => entry.key),
    ["https://github.com/gtamodding/re3", "https://github.com/owner/007-recomp"],
  );
  const claim = parsed.entries[1]!.source_entries![0]!;
  assert.equal(claim.method, "recomp,XboxXBE-Recomp");
  assert.equal(claim.latest_release, "v1.0.3");
  assert.deepEqual(claim.games, ["007-agent-under-fire"]);
  assert.doesNotMatch(JSON.stringify(parsed), /Licensed text|Windows 10/u);
  assert.match(parsed.entries[0]!.source_entries![0]!.status, /retired/u);
  assert.equal(parsed.unlinked, 1);
  assert.throws(
    () => parseRecompendiumCatalog(JSON.stringify({ formato: 2, entradas: [] })),
    /Unsupported/u,
  );
});

void test("a first baseline read is discovery, not change, even for a shared repository", () => {
  const rows = parseUnbakedInventory(
    JSON.stringify({ count: 2, games: [inventoryRow("doom"), inventoryRow("heretic")] }),
  );
  let state = recordExternalInventory(undefined, "unbaked-registry", rows, now, "f".repeat(64));
  const shared = (slug: string, methods = ["Source port"]) =>
    parseUnbakedGame(
      gameRecord(slug, [{ name: "engine", url: "https://github.com/owner/engine", methods }]),
      slug,
    );
  state = mergeExternalInventoryItem(state, "unbaked-registry", "doom", shared("doom"), now);
  state = mergeExternalInventoryItem(state, "unbaked-registry", "heretic", shared("heretic"), now);
  const hint = state.hints["https://github.com/owner/engine"]!;
  assert.equal(hint.source_entries!["unbaked-registry"]!.length, 2, "both games are kept");
  assert.equal(hint.source_change, undefined, "a second game's first read is not a change");
  // A re-read whose claim really differs is a change.
  const changed = parseUnbakedInventory(
    JSON.stringify({
      count: 2,
      games: [inventoryRow("doom", { last_push: "2026-11-30" }), inventoryRow("heretic")],
    }),
  );
  state = recordExternalInventory(state, "unbaked-registry", changed, later(1), "e".repeat(64));
  state = mergeExternalInventoryItem(
    state,
    "unbaked-registry",
    "doom",
    shared("doom", ["Decompilation"]),
    later(1),
  );
  assert.ok(state.hints["https://github.com/owner/engine"]!.source_change);
});

const portIssue = (
  number: number,
  upstream: string,
  extra: Record<string, unknown> = {},
  lines: string[] = [],
) => ({
  number,
  title: `[Port] Game ${number}`,
  author: "boburning",
  author_type: "User",
  author_association: "OWNER",
  body: [`<!-- portcove-upstream: ${upstream} -->`, ...lines].join("\n"),
  ...extra,
});

void test("Portcove port issues count only trusted authors naming one GitHub upstream", () => {
  const parsed = parsePortIssues(
    JSON.stringify({
      issues: [
        portIssue(1, "https://github.com/ports/owner-filed", {}, ["GitHub repository ID: 101"]),
        portIssue(2, "https://github.com/ports/intake-filed", {
          author: "github-actions[bot]",
          author_type: "Bot",
          author_association: "CONTRIBUTOR",
        }),
        // Anyone can open an issue; an outside author is never read.
        portIssue(3, "https://github.com/ports/outsider", {
          author: "someone",
          author_association: "NONE",
        }),
        // A bot other than this repository's Actions bot is not trusted.
        portIssue(4, "https://github.com/ports/other-bot", {
          author: "other[bot]",
          author_type: "Bot",
          author_association: "NONE",
        }),
        // Not a port issue.
        { ...portIssue(5, "https://github.com/ports/bug"), title: "Fix the library view" },
        // Ambiguous or non-GitHub upstreams are excluded.
        portIssue(6, "https://github.com/ports/a", {}, [
          "<!-- portcove-upstream: https://github.com/ports/b -->",
        ]),
        portIssue(7, "https://gitlab.com/ports/elsewhere"),
        portIssue(8, "https://github.com/ports/two-ids", {}, [
          "GitHub repository ID: 1",
          "GitHub repository ID: 2",
        ]),
        // Intake usually states the ID inline in prose.
        portIssue(9, "https://github.com/ports/inline", {}, [
          "Exact implementation: **Inline**. GitHub repository ID: 909.",
        ]),
      ],
    }),
  );
  assert.deepEqual(
    parsed.entries.map(({ key }) => key),
    [
      "https://github.com/ports/inline",
      "https://github.com/ports/intake-filed",
      "https://github.com/ports/owner-filed",
    ],
  );
  assert.equal(parsed.excluded, 5);
  const owner = parsed.entries.find(({ key }) => key.endsWith("/owner-filed"))!;
  assert.equal(owner.title, "Game 1");
  assert.equal(owner.source_entries?.[0]?.id, "issue-1");
  assert.equal(owner.source_entries?.[0]?.repository_id, 101);
  assert.equal(
    parsed.entries.find(({ key }) => key.endsWith("/inline"))?.source_entries?.[0]?.repository_id,
    909,
  );
  assert.throws(
    () => parsePortIssues(JSON.stringify({ issues: [portIssue(1, "x"), portIssue(1, "y")] })),
    /repeated/u,
  );
  assert.throws(() => parsePortIssues(JSON.stringify({ pages: [] })), /Unsupported/u);
});

void test("an open Port issue is a current port index only for the repository it states", () => {
  const read = (issues: unknown[]) =>
    mergeExternalList(
      undefined,
      "portcove-port-issues",
      parsePortIssues(JSON.stringify({ issues })),
      now,
      "issues.json",
    );
  const key = "https://github.com/ports/game";
  const bind = (state: ReturnType<typeof read>, id: number) => {
    state.hints[key]!.resolution = { status: "queued", id, checked_at: now };
    state.hints[key]!.bound_id = id;
    return state;
  };
  const stated = bind(read([portIssue(12, key, {}, ["GitHub repository ID: 7"])]), 7);
  assert.deepEqual(currentPortIndexes(stated, key, 7, now), [
    {
      list: "portcove-port-issues",
      observed_at: now,
      completed_at: now,
      confirmed_at: now,
      issues: [12],
    },
  ]);
  // An issue stating another repository ID never counts for this one.
  assert.deepEqual(
    currentPortIndexes(
      bind(read([portIssue(12, key, {}, ["GitHub repository ID: 8"])]), 7),
      key,
      7,
      now,
    ),
    [],
  );
  // The index describes only its latest read: a closed duplicate issue is neither
  // cited nor checked once a later read leaves it out.
  const both = bind(
    read([
      portIssue(12, key, {}, ["GitHub repository ID: 7"]),
      portIssue(14, key, {}, ["GitHub repository ID: 8"]),
    ]),
    7,
  );
  assert.deepEqual(currentPortIndexes(both, key, 7, now), []);
  const later = mergeExternalList(
    both,
    "portcove-port-issues",
    parsePortIssues(
      JSON.stringify({ issues: [portIssue(12, key, {}, ["GitHub repository ID: 7"])] }),
    ),
    "2026-11-24T17:00:00.000Z",
    "issues.json",
  );
  assert.deepEqual(
    currentPortIndexes(later, key, 7, "2026-11-24T17:00:00.000Z").map(({ issues }) => issues),
    [[12]],
  );
  // Without a stated ID the issue stays a discovery hint but is not admission
  // evidence: a path reused before the first read would bind to the new owner.
  assert.deepEqual(currentPortIndexes(bind(read([portIssue(13, key)]), 200), key, 200, now), []);
  // Beside an issue that states the ID, an unpinned duplicate does not block.
  assert.equal(
    currentPortIndexes(
      bind(read([portIssue(13, key), portIssue(15, key, {}, ["GitHub repository ID: 7"])]), 7),
      key,
      7,
      now,
    ).length,
    1,
  );
});

void test("an issue closing during the read never yields an unproven issue index", async () => {
  const { readOpenIssuesForTest } = await import("./discovery-collection.mts");
  const raw = (number: number) => ({
    number,
    title: `[Port] Game ${number}`,
    user: { login: "boburning", type: "User" },
    author_association: "OWNER",
    body: `<!-- portcove-upstream: https://github.com/ports/game-${number} -->`,
  });
  const range = (from: number, to: number) =>
    Array.from({ length: to - from + 1 }, (_, index) => raw(from + index));
  const served = "Mon, 01 Dec 2026 12:00:00 GMT";
  // 51 open issues. After page 1, issue 1 closes and issue 52 opens: page 2
  // then returns only issue 52, and still-open issue 51 is never seen.
  const host = (
    closes: number,
    closedRow: (n: number) => unknown = (n) => ({
      ...raw(n),
      state: "closed",
      closed_at: "2026-12-01T12:00:30Z",
    }),
    remaining = Number.POSITIVE_INFINITY,
    requestsLeft = 1000,
  ) => {
    let pagesRead = 0;
    let closedChecks = 0;
    return {
      budget: {
        usage: { bytes: 0, accounting_bytes: 0 },
        remaining: () => ({ bytes: remaining, requests: requestsLeft, milliseconds: 60000 }),
      },
      source: {
        sdk: {
          request: async (request: Record<string, unknown>) => {
            if (request.state === "closed") {
              closedChecks++;
              return {
                headers: { date: served },
                data: closedChecks <= closes ? [closedRow(1)] : [],
              };
            }
            pagesRead++;
            const shifted = closedChecks > 0;
            const rows = request.page === 1 ? (shifted ? range(2, 51) : range(1, 50)) : [raw(52)];
            return { headers: { date: served }, data: rows };
          },
        },
      },
      reads: () => pagesRead,
    };
  };
  // The repeated read is stable: issue 1 is gone and 51 is present.
  const once = host(1);
  const result = await readOpenIssuesForTest(once as never, "boburning/portcove", 1 << 26);
  const numbers = result.issues.map(({ number }) => Number(number));
  assert.ok(!numbers.includes(1));
  assert.ok(numbers.includes(51));
  // The recorded cost is one complete attempt: two pages and the closed check.
  assert.equal(result.requests, 3);
  // Churn during both reads proves nothing: the read throws and the caller
  // keeps the retained list and its completion clock.
  await assert.rejects(
    readOpenIssuesForTest(host(2) as never, "boburning/portcove", 1 << 26),
    /membership is unproven/u,
  );
  // A pull request closing mid-read shifts pages too.
  const pr = host(2, (n) => ({
    ...raw(n),
    pull_request: {},
    state: "closed",
    closed_at: "2026-12-01T12:00:30Z",
  }));
  await assert.rejects(
    readOpenIssuesForTest(pr as never, "boburning/portcove", 1 << 26),
    /unproven/u,
  );
  // An item closed before the read began proves nothing changed.
  const earlier = await readOpenIssuesForTest(
    host(2, (n) => ({ ...raw(n), state: "closed", closed_at: "2026-12-01T11:00:00Z" })) as never,
    "boburning/portcove",
    1 << 26,
  );
  assert.equal(earlier.requests, 3);
  // A malformed or full closed listing is unstable.
  await assert.rejects(
    readOpenIssuesForTest(host(2, () => null) as never, "boburning/portcove", 1 << 26),
    /unproven/u,
  );
  // Without budget for a second full read, no repeat starts.
  const tight = host(1, undefined, 1);
  await assert.rejects(
    readOpenIssuesForTest(tight as never, "boburning/portcove", 1 << 26),
    /unproven/u,
  );
  assert.equal(tight.reads(), 2);
  // Nor when fewer requests remain than the first attempt took.
  const fewRequests = host(1, undefined, Number.POSITIVE_INFINITY, 2);
  await assert.rejects(
    readOpenIssuesForTest(fewRequests as never, "boburning/portcove", 1 << 26),
    /unproven/u,
  );
  assert.equal(fewRequests.reads(), 2);
});

void test("scheduled collection reads every open issue page before replacing the issue index", async (t) => {
  const { DiscoverySession } = await import("./daily-discovery-session.mts");
  const { DiscoveryBudget } = await import("./discovery-budget.mts");
  const { mkdtempSync, rmSync } = await import("node:fs");
  const os = await import("node:os"),
    path = await import("node:path");
  const root = mkdtempSync(path.join(os.tmpdir(), "port-issue-collection-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const session = Object.create(DiscoverySession.prototype) as Session;
  const leads = parseLeadState(undefined);
  leads.external = {
    lists: {},
    hints: {},
    // Every other configured list waits out a recent failed attempt.
    attempts: Object.fromEntries(
      externalListIds
        .filter((id) => id !== "portcove-port-issues")
        .map((id) => [id, { attempted_at: now, outcome: "partial" as const }]),
    ),
  };
  // The scheduled worker's profile: an ordinary session cannot admit this read.
  const budget = new DiscoveryBudget("hosted");
  Object.assign(session, {
    stateDir: root,
    runDir: root,
    journalFile: path.join(root, "journal.json"),
    checkpoint: {},
    checkpointPreimage: "fixture",
    inventory: { issues: [] },
    intakeRecords: [],
    journal: { format: 1, started_at: now, notes: [], candidates: {}, evidence: {} },
    leads,
    budget,
    leadPages: 0,
    searches: 0,
    leadCollectionAttempted: true,
    researchedLeads: new Set<number>(),
  });
  session.knownLeadUrls = () => new Set<string>();
  // An issue whose upstream is already listed creates no hint.
  session.externalCovered = () => new Set(["https://github.com/ports/listed"]);
  const raw = (number: number, upstream: string, extra: Record<string, unknown> = {}) => ({
    number,
    title: `[Port] Game ${number}`,
    user: { login: "boburning", type: "User" },
    author_association: "OWNER",
    body: `Notes\n<!-- portcove-upstream: ${upstream} -->\nGitHub repository ID: ${number}\nMore prose`,
    ...extra,
  });
  // A full first page, then a short last page; a pull request is skipped.
  const first: Record<string, unknown>[] = Array.from({ length: 100 }, (_, index) =>
    index === 0
      ? raw(1, "https://github.com/ports/first")
      : { ...raw(index + 1, "https://github.com/ports/x"), title: `Bug ${index + 1}` },
  );
  first[1] = { ...raw(2, "https://github.com/ports/pr"), pull_request: {} };
  const pages: Record<number, unknown[]> = {
    1: first,
    2: [raw(101, "https://github.com/ports/last"), raw(102, "https://github.com/ports/listed")],
  };
  let failSecondPage = true;
  const requests: Record<string, unknown>[] = [];
  Object.defineProperty(session, "source", {
    value: {
      budget,
      http: {
        request: async () => assert.fail("The issue index is read through the GitHub API"),
      },
      sdk: {
        request: async (request: Record<string, unknown>) => {
          requests.push(request);
          if (String(request.url).endsWith("/repos/boburning/portcove/issues")) {
            // Nothing closed during the read: membership is proven.
            if (request.state === "closed") return { data: [] };
            assert.equal(request.state, "open");
            assert.equal(request.direction, "asc");
            if (request.page === 2 && failSecondPage) throw new Error("page unavailable");
            return { data: pages[Number(request.page)] ?? [] };
          }
          // Hint resolution: the listed path's primary repository.
          const name = String(request.url).split("/").at(-1)!;
          return {
            data: {
              id: name === "first" ? 1 : 101,
              full_name: `ports/${name}`,
              html_url: `https://github.com/ports/${name}`,
              description: "native port",
            },
          };
        },
      },
    },
  });
  await session.collectExternalLists();
  // A read that stops short of the last page replaces nothing.
  assert.equal(session.leads.external?.lists["portcove-port-issues"], undefined);
  assert.equal(Object.keys(session.leads.external?.hints ?? {}).length, 0);
  failSecondPage = false;
  session.externalCollectionAttempted = false;
  session.leads.external!.attempts = {
    ...session.leads.external!.attempts,
    "portcove-port-issues": { attempted_at: "2026-11-01T00:00:00.000Z", outcome: "complete" },
  };
  await session.collectExternalLists();
  const lists: Record<string, { entries: number } | undefined> = session.leads.external!.lists;
  const clock = lists["portcove-port-issues"];
  assert.ok(clock, JSON.stringify(session.journal.notes));
  assert.equal(clock.entries, 2);
  // The read records its page count, which reserves the next read's requests.
  assert.equal((clock as { requests?: number }).requests, 3);
  assert.deepEqual(Object.keys(session.leads.external!.hints).sort(), [
    "https://github.com/ports/first",
    "https://github.com/ports/last",
  ]);
  assert.ok(requests.some((request) => request.page === 2));
});
