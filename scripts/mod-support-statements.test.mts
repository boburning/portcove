import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  checkModSupportStatementRegistry,
  findModSupportStatements,
  modSupportStatementDigest,
  statementDigestsByRepository,
} from "./mod-support-statements.mts";
import {
  readmeModDocument,
  recordReadmeModAttempt,
  validateReadmeModProgress,
  type ReadmeModSubject,
} from "./readme-mod-sources.mts";

const statement = "Mods can replace files under `game/data`.";
const digest = modSupportStatementDigest(statement);
const entry = {
  listing: "port",
  repository: "owner/port",
  readme_path: "README.md",
  readme_blob_sha: "0".repeat(40),
  line: 3,
  statement_sha256: digest,
};

void test("a statement is found by its normalized text wherever it moves", () => {
  assert.equal(
    modSupportStatementDigest(`  Mods can  replace\tfiles under \`game/data\`. `),
    digest,
  );
  // NFKC folds compatibility forms such as full-width letters.
  assert.equal(modSupportStatementDigest("Ｍods can replace files under `game/data`."), digest);
  assert.notEqual(modSupportStatementDigest("Mods can replace files under `game/`."), digest);
  // Pinned: the committed registry was computed with this exact normalization.
  assert.equal(
    modSupportStatementDigest("  Mods\tload from the `mods` folder. "),
    "848629217708a92cff018be24994ed74411c07ac1ac4fb6e5b8218041ae2e5bc",
  );
  const other = modSupportStatementDigest("Other");
  assert.deepEqual(
    findModSupportStatements(`# Port\n\nIntro\n${statement}\r\n`, [digest, other]),
    [
      { sha256: digest, line: 4 },
      { sha256: other, line: null },
    ].sort((a, b) => (a.sha256 < b.sha256 ? -1 : 1)),
  );
  assert.deepEqual(findModSupportStatements("", [digest]), [{ sha256: digest, line: null }]);
  assert.deepEqual(findModSupportStatements(statement, []), []);
});

void test("the registry refuses unsafe, duplicate or unsorted entries", () => {
  const registry = (statements: unknown[]) => ({ format_version: 1, method: "m", statements });
  assert.equal(checkModSupportStatementRegistry(registry([entry])).statements.length, 1);
  for (const bad of [
    { ...entry, listing: "Port" },
    { ...entry, repository: "owner" },
    { ...entry, readme_path: ".github/README.md" },
    { ...entry, readme_path: "../README.md" },
    { ...entry, readme_blob_sha: "x".repeat(40) },
    { ...entry, line: 0 },
    { ...entry, statement_sha256: "a".repeat(63) },
    { ...entry, extra: true },
  ])
    assert.throws(() => checkModSupportStatementRegistry(registry([bad])), JSON.stringify(bad));
  assert.throws(() => checkModSupportStatementRegistry(registry([entry, entry])));
  assert.throws(() =>
    checkModSupportStatementRegistry(registry([{ ...entry, listing: "z" }, entry])),
  );
  assert.throws(() => checkModSupportStatementRegistry({ ...registry([entry]), extra: 1 }));
  // One README carries at most 16 distinct statements.
  const crowded = Array.from({ length: 17 }, (_, index) => ({
    ...entry,
    listing: `port-${String(index).padStart(2, "0")}`,
    statement_sha256: modSupportStatementDigest(`Statement ${index}`),
  }));
  assert.throws(() => checkModSupportStatementRegistry(registry(crowded)), /Too many/u);
  assert.equal(checkModSupportStatementRegistry(registry(crowded.slice(1))).statements.length, 16);
  assert.deepEqual(
    statementDigestsByRepository(
      checkModSupportStatementRegistry(
        registry([entry, { ...entry, listing: "port-b", repository: "Owner/Port" }]),
      ),
    ),
    new Map([["owner/port", [digest]]]),
  );
});

void test("the committed registry names current listings and their own projects", () => {
  const registry = checkModSupportStatementRegistry(
    JSON.parse(readFileSync("crates/portcove-core/catalog/mod-support-statements.json", "utf8")),
  );
  const listings = new Map<string, { project_url?: string }>(
    (
      JSON.parse(readFileSync("crates/portcove-core/catalog/listings.json", "utf8")) as {
        listings: { id: string; project_url?: string }[];
      }
    ).listings.map((listing) => [listing.id, listing]),
  );
  assert.ok(registry.statements.length > 0);
  for (const { listing, repository } of registry.statements) {
    const project = listings.get(listing)?.project_url ?? "";
    assert.equal(
      /^https:\/\/github\.com\/([^/]+\/[^/#?]+)/u.exec(project)?.[1]?.toLowerCase(),
      repository.toLowerCase(),
      listing,
    );
  }
});

void test("the README lane records each reviewed statement and withdraws a dropped one", async () => {
  const readme = (text: string) => {
    const bytes = Buffer.from(text);
    return {
      type: "file",
      encoding: "base64",
      path: "README.md",
      size: bytes.length,
      content: bytes.toString("base64"),
      sha: createHash("sha1").update(`blob ${bytes.length}\0`).update(bytes).digest("hex"),
    };
  };
  const repository = { id: 42, slug: "owner/port" };
  const present = await readmeModDocument(repository, readme(`# Port\n${statement}\n`), [digest]);
  assert.equal(present.state, "observed");
  assert.deepEqual(present.state === "observed" && present.statements, [
    { sha256: digest, line: 2 },
  ]);
  const dropped = await readmeModDocument(repository, readme("# Port\n"), [digest]);
  assert.deepEqual(dropped.state === "observed" && dropped.statements, [
    { sha256: digest, line: null },
  ]);
  // A repository without a reviewed statement keeps the earlier proof shape.
  const plain = await readmeModDocument(repository, readme("# Port\n"), []);
  assert.equal(plain.state === "observed" && "statements" in plain, false);

  const subject: ReadmeModSubject = {
    repository_id: 42,
    slug: "owner/port",
    port_ids: ["port"],
    binding: "b".repeat(64),
  };
  const now = Date.parse("2026-11-29T00:00:00Z");
  const progress = { "42": recordReadmeModAttempt(subject, present, undefined, now, 6) };
  validateReadmeModProgress(progress, now);
  // A legacy-shaped proof without ambiguities may still carry statements.
  const { ambiguities: _, ...withoutAmbiguities } = progress["42"].last_success!.proof;
  validateReadmeModProgress(
    {
      "42": {
        ...progress["42"],
        last_success: { ...progress["42"].last_success!, proof: withoutAmbiguities },
      },
    },
    now,
  );
  const proof = progress["42"].last_success!.proof;
  for (const statements of [
    [],
    [{ sha256: digest, line: 0 }],
    [{ sha256: digest, line: 2, extra: 1 }],
    [
      { sha256: digest, line: 2 },
      { sha256: digest, line: 2 },
    ],
  ])
    assert.throws(() =>
      validateReadmeModProgress(
        {
          "42": {
            ...progress["42"],
            last_success: { ...progress["42"].last_success!, proof: { ...proof, statements } },
          },
        },
        now,
      ),
    );
  // Without a README there is no line to point at.
  assert.throws(() =>
    validateReadmeModProgress(
      {
        "42": {
          ...progress["42"],
          last_success: {
            ...progress["42"].last_success!,
            proof: { ...proof, path: "", blob: "", destinations: [], ambiguities: [] },
          },
        },
      },
      now,
    ),
  );
});

void test("the listing fact follows the README proof that speaks for the listing", async () => {
  const {
    recordReadmeModAttempt: record,
    retainedUpstreamModSupport,
    upstreamModSupportDefaults,
  } = await import("./readme-mod-sources.mts");
  const { recordReadmeProjectAttempt } = await import("./readme-project-sources.mts");
  const { listingReadmeProofs } = await import("./listing-mod-portal-projection.mts");
  const registry = checkModSupportStatementRegistry({
    format_version: 1,
    method: "m",
    statements: [entry],
  });
  const now = Date.parse("2026-11-29T12:00:00Z");
  const observedAt = "2026-11-29T00:00:00.000Z";
  const subject: ReadmeModSubject = {
    repository_id: 42,
    slug: "Owner/Port",
    port_ids: ["port"],
    binding: "b".repeat(64),
  };
  const proof = (statements?: unknown, path = "README.md") => ({
    state: "observed" as const,
    repository_id: 42,
    path,
    blob: "1".repeat(40),
    destinations: [],
    ambiguities: [],
    ...(statements === undefined ? {} : { statements: statements as never }),
  });
  const chosen = (statements?: unknown, path?: string) => (id: string) =>
    id === "port"
      ? {
          state: "proof" as const,
          subject,
          progress: record(subject, proof(statements, path), undefined, Date.parse(observedAt), 6),
        }
      : undefined;
  const listing = { id: "port", project_url: "https://github.com/owner/port" };
  const fact = upstreamModSupportDefaults(
    chosen([{ sha256: digest, line: 7 }]),
    registry,
    now,
  )?.(listing);
  assert.deepEqual(fact, {
    provider: "github",
    repository_id: 42,
    repository: "Owner/Port",
    readme_path: "README.md",
    readme_blob_sha: "1".repeat(40),
    line: 7,
    statement_sha256: digest,
    observed_at: observedAt,
    fresh_until: "2026-12-27T00:00:00.000Z",
  });
  assert.ok(fact);
  // Withdrawn upstream, checked against another statement set, never checked,
  // held, an odd path, or another project: no fact.
  const other = modSupportStatementDigest("Other statement here now");
  const otherSet = [
    { sha256: digest, line: 7 },
    { sha256: other, line: 2 },
  ].sort((a, b) => (a.sha256 < b.sha256 ? -1 : 1));
  for (const [proofs, subjectListing] of [
    [chosen([{ sha256: digest, line: null }]), listing],
    [chosen(otherSet), listing],
    [chosen(undefined), listing],
    [chosen([{ sha256: digest, line: 7 }], ".github/README.md"), listing],
    [() => ({ state: "held" as const }), listing],
    [
      chosen([{ sha256: digest, line: 7 }]),
      { ...listing, project_url: "https://github.com/owner/fork" },
    ],
  ] as const)
    assert.equal(upstreamModSupportDefaults(proofs, registry, now)?.(subjectListing), undefined);
  // Past its freshness the statement is withdrawn even before the next read.
  const fresh = chosen([{ sha256: digest, line: 7 }]);
  assert.equal(
    upstreamModSupportDefaults(fresh, registry, Date.parse("2026-12-26T23:59:59Z"))?.(listing)
      ?.line,
    7,
  );
  assert.equal(
    upstreamModSupportDefaults(fresh, registry, Date.parse("2026-12-27T00:00:00Z"))?.(listing),
    undefined,
  );
  assert.equal(upstreamModSupportDefaults(undefined, registry, now), undefined);

  // A project-only README scope (no GitHub release) reaches the fact through
  // the same proof selection as README websites.
  const projectListing = {
    id: "port",
    project_url: "https://github.com/owner/port",
    release_url: "https://example.org/downloads",
  };
  const projectProgress = recordReadmeProjectAttempt(
    { slug: "owner/port", port_ids: ["port"] },
    undefined,
    42,
    proof([{ sha256: digest, line: 3 }]),
    Date.parse(observedAt),
    6,
  );
  const projectFact = upstreamModSupportDefaults(
    listingReadmeProofs(
      { ports: [] },
      [projectListing],
      { sources: {}, readme_project_sources: { "owner/port": projectProgress } },
      now,
    ),
    registry,
    now,
  )?.(projectListing);
  assert.equal(projectFact?.line, 3);
  assert.equal(projectFact?.repository_id, 42);

  // An unreadable checkpoint keeps a signed statement only for the same
  // project, while the current reviews still accept it, until it expires.
  const prior = { ...listing, upstream_mod_support: fact };
  assert.deepEqual(retainedUpstreamModSupport(listing, prior, now, registry), fact);
  const replaced = checkModSupportStatementRegistry({
    format_version: 1,
    method: "m",
    statements: [{ ...entry, statement_sha256: other }],
  });
  const removed = checkModSupportStatementRegistry({
    format_version: 1,
    method: "m",
    statements: [],
  });
  for (const reviews of [replaced, removed, undefined])
    assert.equal(retainedUpstreamModSupport(listing, prior, now, reviews), undefined);
  assert.equal(
    retainedUpstreamModSupport(listing, prior, Date.parse(fact.fresh_until), registry),
    undefined,
  );
  assert.equal(
    retainedUpstreamModSupport(
      { ...listing, project_url: "https://github.com/owner/fork" },
      prior,
      now,
      registry,
    ),
    undefined,
  );
});
