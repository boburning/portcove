import assert from "node:assert/strict";
import { join, dirname } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { readCatalogSource, type AuthoredPort } from "./catalog-authoring.mts";
import {
  defaultSinceHours,
  firstBodyLine,
  githubReleasePageReader,
  heldReleaseReview,
  heldRepositories,
  maximumEvidenceCharacters,
  maximumReleasePages,
  neutralizeUpstreamText,
  parseArguments,
  parseSince,
  readToken,
  readReleasesSince,
  releasePageSize,
  renderHeldReleaseReview,
  type HeldRepository,
  type ReleasePageReader,
} from "./held-release-review.mts";

const hour = 3_600_000;
const now = Date.parse("2026-11-30T16:00:00Z");
const iso = (time: number) => new Date(time).toISOString().replace(".000Z", "Z");

const hold = (id: string, releases: string[], tracking_issue: number, extra = {}) => ({
  id,
  effect: "hold",
  operations: ["download"],
  scope: { releases },
  reason: "no-useful-route",
  explanation: "Held.",
  tracking_issue,
  ...extra,
});
const port = (id: string, release_url: string, restrictions: unknown[], integration?: unknown) =>
  ({
    listing: { id, project_url: release_url, release_url, restrictions },
    ...(integration === undefined ? {} : { integration }),
  }) as unknown as AuthoredPort;

const overlayTags = ["test-2026-11-27-windows", "test-2026-11-28-windows"];
const fixtureCatalog = [
  port("cps2-a", "https://github.com/Upstream/Collection/releases/tag/v1.0.0", [
    hold("overlays", overlayTags, 11),
  ]),
  port("cps2-b", "https://github.com/upstream/collection", [hold("overlays", overlayTags, 12)]),
  port("cps2-c", "https://github.com/upstream/collection.git", [
    hold("overlays", overlayTags, 13),
    { id: "whole", effect: "hold", operations: ["download"], reason: "package-facts-unresolved" },
  ]),
  port("other-plain", "https://github.com/other/plain", [
    { id: "whole", effect: "hold", operations: ["download"], reason: "package-facts-unresolved" },
  ]),
  port("artifact-only", "https://github.com/other/artifacts", [
    {
      id: "bad",
      effect: "hold",
      operations: ["download"],
      scope: { artifacts: [{ version: "v1", sha256: "0".repeat(64) }] },
    },
  ]),
  port("launch-only", "https://github.com/other/launch", [
    hold("not-download", ["v1"], 14, { operations: ["install"] }),
  ]),
  port("permit", "https://github.com/other/permit", [
    { id: "ok", effect: "permit", operations: ["download"], scope: { releases: ["v1"] } },
  ]),
  port("managed", "https://github.com/listing/page", [], {
    release: { provider: "github", repository: "managed/upstream" },
    acquisition_restrictions: [hold("defective", ["v0.4.6"], 15)],
  }),
  port("gitlab-row", "https://gitlab.com/group/project/-/releases/v1", [hold("gl", ["v1"], 16)]),
];

void test("repositories are derived from catalog data, once per repository across listings", () => {
  const derived = heldRepositories(fixtureCatalog);
  assert.deepEqual(
    derived.map((entry) => [entry.key, entry.listings.map((listing) => listing.port_id)]),
    [
      ["github:managed/upstream", ["managed"]],
      ["github:upstream/collection", ["cps2-a", "cps2-b", "cps2-c"]],
      ["unsupported:gitlab.com/group/project/-/releases/v1", ["gitlab-row"]],
    ],
  );
  const collection = derived[1]!;
  assert.equal(collection.repository, "Upstream/Collection");
  assert.deepEqual(collection.listings[2], {
    port_id: "cps2-c",
    carrier: "listing",
    hold_ids: ["overlays"],
    tracking_issues: [13],
    tags: overlayTags,
  });
  assert.equal(derived[0]!.listings[0]!.carrier, "managed");
});

void test("the committed catalog derives held repositories, one entry per shared repository", () => {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  const { records } = readCatalogSource(join(root, "crates/portcove-core/catalog"));
  const derived = heldRepositories(records);
  assert.ok(derived.length >= 1);
  for (const entry of derived)
    for (const listing of entry.listings) assert.ok(listing.tags.length > 0, listing.port_id);
  assert.equal(new Set(derived.map((entry) => entry.key)).size, derived.length);
  const listings = derived.flatMap((entry) =>
    entry.listings.map((l) => `${l.port_id}/${l.carrier}`),
  );
  assert.equal(new Set(listings).size, listings.length, "each listing belongs to one repository");
  assert.ok(
    derived.some((entry) => entry.listings.length > 1),
    "a repository shared by several held listings gives one entry",
  );
});

interface Fixture {
  tag: string;
  published?: number | null;
  draft?: boolean;
  prerelease?: boolean;
  body?: string | null;
  assets?: { name: string; size: number }[];
}
const release = (entry: Fixture) => ({
  tag_name: entry.tag,
  draft: entry.draft ?? false,
  prerelease: entry.prerelease ?? false,
  published_at: entry.published === null ? null : iso(entry.published ?? now - 1000 * hour),
  html_url: `https://github.com/Upstream/Collection/releases/tag/${entry.tag}`,
  body: entry.body ?? null,
  assets: entry.assets ?? [{ name: "CPS2Recomp-windows-x64.zip", size: 177_646_797 }],
});
const filler = (prefix: string, count: number, published: number) =>
  Array.from({ length: count }, (_, index) => release({ tag: `${prefix}-${index}`, published }));
function pagedReader(pages: unknown[][]) {
  const reads: number[] = [];
  const reader: ReleasePageReader = async (_repository, page) => {
    reads.push(page);
    return pages[page - 1] ?? [];
  };
  return { reader, reads };
}
const collection = (): HeldRepository[] =>
  heldRepositories(fixtureCatalog).filter((entry) => entry.key === "github:upstream/collection");

void test("a release named by every hold is omitted and the first body line is shown neutralised", async () => {
  const { reader } = pagedReader([
    [
      release({
        tag: "test-2026-11-29-windows",
        published: now - 3 * hour,
        prerelease: true,
        body: "\n  \r\n## Fresh build: extract to a new folder @someone fixes #9627 <img src=x> `code`\u202Eevil\nSecond line",
      }),
      release({ tag: "test-2026-11-28-windows", published: now - 20 * hour, prerelease: true }),
      release({ tag: "v2.0.0", published: now - 30 * hour, body: null, assets: [] }),
    ],
  ]);
  const report = await heldReleaseReview({ repositories: collection(), readPage: reader, now });
  const [entry] = report.repositories;
  assert.ok(entry);
  assert.deepEqual(
    entry.new_releases.map((r) => r.tag),
    ["test-2026-11-29-windows", "v2.0.0"],
  );
  assert.deepEqual(entry.read, {
    status: "read",
    pages: 1,
    releases: 3,
    held_releases: 1,
    unpublished: 0,
  });
  const fresh = entry.new_releases[0]!;
  assert.equal(
    fresh.first_body_line,
    "## Fresh build: extract to a new folder @someone fixes #9627 <img src=x> 'code' evil",
  );
  assert.equal(fresh.age_hours, 3);
  assert.equal(fresh.prerelease, true);
  assert.deepEqual(fresh.assets, [{ name: "CPS2Recomp-windows-x64.zip", size: 177_646_797 }]);
  assert.equal(entry.new_releases[1]!.first_body_line, null);

  const text = renderHeldReleaseReview(report);
  assert.ok(
    text.includes(
      "First body line (upstream text, untrusted): `## Fresh build: extract to a new folder @someone fixes #9627 <img src=x> 'code' evil`",
    ),
    text,
  );
  // Outside code quotes the comment carries no mention, issue reference or HTML.
  const outside = text
    .replace(/`[^`\n]*`/gu, "")
    .replace(/<https:\/\/github\.com\/[^\s<>`"]+>/gu, "");
  assert.doesNotMatch(outside, /@|#\d|<|fixes/u);
  assert.ok(text.includes("Next pass: `--since 2026-11-30T16:00:00.000Z`"));
  assert.ok(text.includes("`#11`, `#12`, `#13`"));
  assert.ok(text.includes("`CPS2Recomp-windows-x64.zip` 169.4 MiB"));
  assert.ok(
    text.includes(
      "  - Release: <https://github.com/Upstream/Collection/releases/tag/test-2026-11-29-windows>",
    ),
  );
});

void test("upstream text is reduced to one bounded inert line", () => {
  assert.equal(neutralizeUpstreamText("a\u0000b\u001b[31mc\u200Bd\u2066e\tf"), "a b [31mc d e f");
  assert.equal(neutralizeUpstreamText("```x```"), "'''x'''");
  const long = neutralizeUpstreamText("é".repeat(maximumEvidenceCharacters + 5));
  const segments = new Intl.Segmenter(undefined, { granularity: "grapheme" });
  assert.equal(Array.from(segments.segment(long)).length, maximumEvidenceCharacters);
  // A cluster is never split: a family emoji stays whole at the bound.
  const family = "\u{1F468}\u200D\u{1F469}\u200D\u{1F467}";
  const emoji = neutralizeUpstreamText(family.repeat(maximumEvidenceCharacters + 1));
  assert.equal(emoji, `${family.repeat(maximumEvidenceCharacters - 1)}…`);
  assert.ok(long.endsWith("…"));
  assert.equal(firstBodyLine("\u2028\n  \nfirst\u2029second"), "first");
  assert.equal(firstBodyLine("   "), null);
});

void test("a tag held on only some listings is listed with how many hold it", async () => {
  const [entry] = collection();
  const partial: HeldRepository = {
    ...entry!,
    listings: entry!.listings.map((listing, index) =>
      index === 0 ? { ...listing, tags: [...listing.tags, "v1.6.0-beta.7"] } : listing,
    ),
  };
  const { reader } = pagedReader([[release({ tag: "v1.6.0-beta.7", published: now - hour })]]);
  const report = await heldReleaseReview({ repositories: [partial], readPage: reader, now });
  assert.deepEqual(report.repositories[0]!.new_releases[0]!.held_on, { listings: 1, of: 3 });
});

void test("published_at filters a whole page, including a later-published draft lower on it", async () => {
  const since = now - 12 * hour;
  const page = [
    ...filler("old-top", 50, now - 200 * hour),
    // Created long ago as a draft, published after --since: lower on the page.
    release({ tag: "late-published", published: now - 2 * hour }),
    release({ tag: "still-draft", published: null, draft: true }),
    ...filler("old-bottom", 20, now - 300 * hour),
  ];
  const { reader, reads } = pagedReader([page]);
  const result = await readReleasesSince("upstream/collection", since, reader);
  assert.deepEqual(
    result.releases.map((r) => r.tag),
    ["late-published"],
  );
  assert.equal(result.unpublished, 1);
  assert.deepEqual(reads, [1]);
});

void test("every page is read until a short page, wherever a newly published release sits", async () => {
  const since = now - 12 * hour;
  // Page 1 is full; its only newer release sits at the bottom.
  const first = [...filler("p1-old", releasePageSize - 1, now - 100 * hour)];
  first.push(release({ tag: "p1-new", published: now - hour }));
  // Page 2 is full and holds a newer release in the middle.
  const second = [
    ...filler("p2-old-a", 40, now - 100 * hour),
    release({ tag: "p2-new", published: now - 2 * hour }),
    ...filler("p2-old-b", releasePageSize - 41, now - 100 * hour),
  ];
  // Page 3 is full and holds nothing newer; page 4 is short and holds a
  // release published in the window on an older commit.
  const third = filler("p3-old", releasePageSize, now - 100 * hour);
  const fourth = [release({ tag: "late-on-old-commit", published: now - 3 * hour })];
  const { reader, reads } = pagedReader([first, second, third, fourth, []]);
  const result = await readReleasesSince("upstream/collection", since, reader);
  assert.deepEqual(reads, [1, 2, 3, 4]);
  assert.deepEqual(
    result.releases.map((r) => r.tag),
    ["p1-new", "p2-new", "late-on-old-commit"],
  );

  // A short page ends the list.
  const short = pagedReader([[release({ tag: "only", published: now - hour })], fourth]);
  await readReleasesSince("upstream/collection", since, short.reader);
  assert.deepEqual(short.reads, [1]);

  // A full page with nothing newer does not end the list: the next page can
  // hold a release published in the window.
  const stale = pagedReader([filler("old", releasePageSize, now - 100 * hour), fourth]);
  assert.deepEqual(
    (await readReleasesSince("upstream/collection", since, stale.reader)).releases.map(
      (r) => r.tag,
    ),
    ["late-on-old-commit"],
  );
  assert.deepEqual(stale.reads, [1, 2]);

  // A list ending exactly on a full page is ended by the empty page after it.
  const exact = pagedReader([filler("old", releasePageSize, now - 100 * hour), []]);
  await readReleasesSince("upstream/collection", since, exact.reader);
  assert.deepEqual(exact.reads, [1, 2]);
});

void test("the page budget is reported as a typed error, never a silent truncation", async () => {
  const pages = Array.from({ length: maximumReleasePages + 1 }, (_, index) => [
    release({ tag: `new-${index}`, published: now - hour }),
    ...filler(`old-${index}`, releasePageSize - 1, now - 100 * hour),
  ]);
  const { reader, reads } = pagedReader(pages);
  const report = await heldReleaseReview({
    repositories: collection(),
    readPage: reader,
    now,
    since: now - 12 * hour,
  });
  assert.equal(reads.length, maximumReleasePages);
  assert.equal(report.complete, false);
  assert.deepEqual(
    { ...report.repositories[0]!.read, message: undefined },
    { status: "error", kind: "page-budget", http_status: null, message: undefined },
  );
  assert.deepEqual(report.repositories[0]!.new_releases, []);
});

void test("the 36-hour default covers one missed pass, including a 16-hour overnight gap", async () => {
  // Passes at 08:00 and 16:00: an 8-hour day gap and a 16-hour overnight gap.
  const lastPass = Date.parse("2026-11-28T16:00:00Z");
  const missed = lastPass + 16 * hour; // 08:00, missed
  const current = missed + 8 * hour; // 16:00
  assert.equal(defaultSinceHours, 36);
  const published = lastPass + 60_000; // just after the last completed pass
  for (const passTime of [current, current + 11 * hour /* a late pass */]) {
    const { reader } = pagedReader([[release({ tag: "overlay", published })]]);
    const report = await heldReleaseReview({
      repositories: collection(),
      readPage: reader,
      now: passTime,
    });
    assert.equal(report.since_source, "default");
    assert.deepEqual(
      report.repositories[0]!.new_releases.map((r) => r.tag),
      ["overlay"],
      iso(passTime),
    );
  }
  // Two missed passes (a full day plus the overnight gap) need an explicit --since.
  const twoMissed = current + 16 * hour;
  const { reader } = pagedReader([[release({ tag: "overlay", published })]]);
  const late = await heldReleaseReview({
    repositories: collection(),
    readPage: reader,
    now: twoMissed,
  });
  assert.deepEqual(late.repositories[0]!.new_releases, []);
  assert.ok(renderHeldReleaseReview(late).includes("Nothing new:"));
});

void test("an explicit --since replaces the default window", async () => {
  const since = parseSince("2026-11-16T16:00:00Z", now);
  const { reader } = pagedReader([
    [
      release({ tag: "inside", published: now - 10 * 24 * hour }),
      release({ tag: "outside", published: now - 15 * 24 * hour }),
    ],
  ]);
  const report = await heldReleaseReview({
    repositories: collection(),
    readPage: reader,
    now,
    since,
  });
  assert.equal(report.since_source, "explicit");
  assert.equal(report.since, "2026-11-16T16:00:00.000Z");
  assert.deepEqual(
    report.repositories[0]!.new_releases.map((r) => r.tag),
    ["inside"],
  );
  assert.equal(parseSince("14d", now), now - 14 * 24 * hour);
  assert.equal(parseSince("36h", now), now - 36 * hour);
  assert.equal(parseSince("2026-11-30T10:00:00+02:00", now), Date.parse("2026-11-30T08:00:00Z"));
});

void test("the read token is GITHUB_TOKEN, else GH_TOKEN, and optional", () => {
  assert.equal(readToken({ GITHUB_TOKEN: "a", GH_TOKEN: "b" }), "a");
  assert.equal(readToken({ GITHUB_TOKEN: "  ", GH_TOKEN: "b" }), "b");
  assert.equal(readToken({ GH_TOKEN: "b" }), "b");
  assert.equal(readToken({}), undefined);
});

void test("arguments are validated", () => {
  for (const bad of [
    ["--since"],
    ["--since", "yesterday"],
    ["--since", "2026-11-30"],
    ["--since", "2026-11-30T10:00:00"],
    ["--since", "0h"],
    ["--since", "1000000d"],
    ["--since", "2026-12-01T00:00:00Z"],
    ["--since", "1h", "--since", "2h"],
    ["--json", "--json"],
    ["--write"],
  ])
    assert.throws(() => parseArguments(bad, now), Error, bad.join(" "));
  assert.deepEqual(parseArguments(["--json", "--since", "12h"], now), {
    json: true,
    help: false,
    since: now - 12 * hour,
  });
});

void test("read errors are typed per repository without hiding the others", async () => {
  const repositories: HeldRepository[] = [
    ...heldRepositories(fixtureCatalog),
    { key: "github:gone/away", provider: "github", repository: "gone/away", listings: [] },
    { key: "github:refused/repo", provider: "github", repository: "refused/repo", listings: [] },
    { key: "github:broken/net", provider: "github", repository: "broken/net", listings: [] },
    { key: "github:odd/shape", provider: "github", repository: "odd/shape", listings: [] },
    { key: "github:limited/repo", provider: "github", repository: "limited/repo", listings: [] },
    // The exhausted quota is shared, so a later read is deferred, not sent.
    { key: "github:after/limit", provider: "github", repository: "after/limit", listings: [] },
  ];
  const requested: string[] = [];
  const fetch: typeof globalThis.fetch = async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input));
    requested.push(`${url.pathname}${url.search}`);
    const json = (status: number, body: unknown, headers: Record<string, string> = {}) =>
      new Response(JSON.stringify(body), {
        status,
        headers: { "content-type": "application/json", ...headers },
      });
    if (url.pathname.startsWith("/repos/gone/")) return json(404, { message: "Not Found" });
    if (url.pathname.startsWith("/repos/limited/"))
      return json(
        403,
        { message: "API rate limit exceeded" },
        {
          "x-ratelimit-remaining": "0",
          "x-ratelimit-reset": String(Math.ceil(Date.now() / 1000) + 3600),
          "x-ratelimit-resource": "core",
        },
      );
    if (url.pathname.startsWith("/repos/refused/")) return json(403, { message: "Forbidden" });
    if (url.pathname.startsWith("/repos/broken/")) throw new TypeError("network down");
    if (url.pathname.startsWith("/repos/odd/")) return json(200, { not: "a list" });
    return json(200, [release({ tag: "fresh", published: now - hour })]);
  };
  const readPage = await githubReleasePageReader({ fetch, deadlineMs: 30_000 });
  const report = await heldReleaseReview({ repositories, readPage, now });
  const status = Object.fromEntries(
    report.repositories.map((entry) => [
      entry.repository,
      entry.read.status === "read"
        ? `read ${entry.new_releases.length}`
        : `${entry.read.kind} ${entry.read.http_status}`,
    ]),
  );
  assert.deepEqual(status, {
    "managed/upstream": "read 1",
    "Upstream/Collection": "read 1",
    "gitlab.com/group/project/-/releases/v1": "unsupported-provider null",
    "gone/away": "not-found 404",
    "refused/repo": "forbidden 403",
    "broken/net": "transport null",
    "odd/shape": "invalid-response null",
    "limited/repo": "rate-limited 403",
    "after/limit": "rate-limited null",
  });
  assert.ok(!requested.some((path) => path.startsWith("/repos/after/")));
  assert.equal(report.complete, false);
  assert.ok(requested.includes("/repos/Upstream/Collection/releases?per_page=100&page=1"));
  assert.ok(requested.every((path) => /^\/repos\/[^/]+\/[^/]+\/releases\?/u.test(path)));
  const text = renderHeldReleaseReview(report);
  assert.ok(text.includes("**Not read: not-found (HTTP 404).**"));
  assert.ok(text.includes("**Not read: unsupported-provider.**"));
  assert.ok(text.includes("`fresh`"), "a failure elsewhere does not hide a readable repository");
});
