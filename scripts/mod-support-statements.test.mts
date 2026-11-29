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
