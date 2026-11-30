import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  applyReviewedGameAssignments,
  catalogGameIdentityReport,
  catalogSemanticReview,
  type ReviewedGameAssignment,
} from "./catalog-game-identity.mts";
import {
  catalogSourceNames,
  readCatalogSource,
  type AuthoredListing,
  type AuthoredPort,
} from "./catalog-authoring.mts";
import { checkListingFactsTable, digestOf } from "./catalog-generated-registration.mts";

const game = (id = "original-game") => ({
  format_version: 1 as const,
  id,
  evidence_urls: ["https://example.org/reviewed-original"],
  source_editions: [],
});
const record = (id: string, target: string, known = false): AuthoredPort => ({
  format_version: 1,
  listing: {
    id,
    issue_number: id === "alpha" ? 1 : id === "beta" ? 2 : 3,
    name: `Implementation ${id}`,
    summary: "A synthetic test implementation.",
    project_url: `https://github.com/test/${id}`,
    original_game_title: "Shared Name",
    ...(known ? { original_game: game() } : {}),
  },
  upstream_lineage: {
    format_version: 1,
    target_key: target,
    origin: { project_url: `https://github.com/test/${id}` },
    decisions: [],
  },
});
const json = (value: unknown) => `${JSON.stringify(value, null, 2)}\n`;
const hash = (value: Buffer) => createHash("sha256").update(value).digest("hex");

function fixture(
  t: { after: (callback: () => void) => void },
  originalGame: AuthoredListing["original_game"] = game(),
) {
  const root = mkdtempSync(join(tmpdir(), "portcove-game-identity-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  mkdirSync(join(root, "ports"));
  writeFileSync(
    join(root, "catalog-shared.json"),
    json({
      schema_version: 2,
      source_catalog: { identities: [], contracts: [], evidence: [], qualification: [] },
    }),
  );
  const managed = record("alpha", "shared-target", true);
  managed.listing.original_game = originalGame;
  managed.integration = {
    adapter: "native-portable",
    source_profile: "specific-originals",
    persistent_paths: ["saves"],
    release: { repository: "test/alpha" },
  };
  const records = [managed, record("beta", "shared-target"), record("remake", "remake-target")];
  for (const member of records)
    writeFileSync(join(root, "ports", `${member.listing.id}.json`), json(member));
  const projected = readCatalogSource(root);
  writeFileSync(join(root, "catalog.json"), json(projected.catalog));
  writeFileSync(join(root, "listings.json"), json(projected.directory));
  const assignment = (id: string): ReviewedGameAssignment => ({
    port_id: id,
    expected_sha256: hash(readFileSync(join(root, "ports", `${id}.json`))),
    original_game: game(),
  });
  return { root, records, assignment };
}

void test("the committed identity report verifies authored records with generated registrations", () => {
  const root = fileURLToPath(new URL("../crates/portcove-core/catalog/", import.meta.url));
  const { authored, generation } = readCatalogSource(root);
  const projected = new Map(generation.records.map((record) => [record.listing.id, record]));
  const enrolled = new Set(generation.enrollments.map(({ port_id }) => port_id));
  const raw = authored.find(
    ({ listing }) =>
      enrolled.has(listing.id) &&
      listing.platforms?.length &&
      !projected.get(listing.id)?.listing.platforms?.length,
  );
  assert.ok(
    raw,
    "expected an authored platform hint intentionally omitted by registration projection",
  );
  const id = raw.listing.id;
  const report = catalogGameIdentityReport(root);
  const port = report.ports.find(({ port_id }) => port_id === id);
  assert.ok(port?.operational);
  assert.ok(port.source_facts.setup);
  assert.equal(port.source_sha256, hash(readFileSync(join(root, "ports", `${id}.json`))));
  assert.ok(!report.semantic_review.missing_authored_metadata.platforms.includes(id));
  assert.equal(report.coverage.projection_identity_gaps, 0);
});

void test("reviewed assignments keep generated registrations out of authored files", (t) => {
  const { root } = fixture(t);
  const sample: unknown = JSON.parse(
    readFileSync(new URL("./fixtures/listing-package-facts-sample.json", import.meta.url), "utf8"),
  );
  checkListingFactsTable(sample);
  const id = "zz-sample-a-windows";
  const entries = sample.entries.filter(({ port_id }) => port_id === id);
  assert.equal(entries.length, 1);
  const raw: AuthoredPort = {
    format_version: 1,
    listing: {
      id,
      name: "Game",
      original_game_title: "Game",
      summary: "A native runtime observed only through release facts.",
      project_url: `https://github.com/fixture-owner/${id}`,
      availability: "packages",
      platforms: ["windows-x86-64"],
    },
  };
  writeFileSync(
    join(root, catalogSourceNames.listingPackageFacts),
    json({ ...sample, entries, entries_sha256: digestOf(entries) }),
  );
  const path = join(root, "ports", `${id}.json`);
  writeFileSync(path, json(raw));
  const before = readCatalogSource(root);
  assert.equal(before.generation.enrollments[0]?.port_id, id);
  const input = {
    format_version: 1 as const,
    assignments: [
      { port_id: id, expected_sha256: hash(readFileSync(path)), original_game: game() },
    ],
  };
  const expected = json({ ...raw, listing: { ...raw.listing, original_game: game() } });
  const dryRun = applyReviewedGameAssignments(root, input);
  assert.equal(dryRun.records[0]?.after_sha256, hash(Buffer.from(expected)));
  assert.equal(readFileSync(path, "utf8"), json(raw));
  assert.equal(applyReviewedGameAssignments(root, input, true).written, true);
  assert.equal(readFileSync(path, "utf8"), expected);
  const after = readCatalogSource(root);
  assert.equal(after.generation.enrollments[0]?.port_id, id);
  assert.deepEqual(
    after.records.find(({ listing }) => listing.id === id)?.listing.original_game,
    game(),
  );
});

void test("audit counts actual ports, exposes partial targets and same-title candidates without grouping them", (t) => {
  const { root } = fixture(t);
  const report = catalogGameIdentityReport(root);
  assert.deepEqual(report.coverage, {
    port_records: 3,
    operational_definitions: 1,
    mapped_ports: 1,
    original_game_ids: 1,
    unresolved_project_entries: 2,
    production_groups: 3,
    multi_port_lineage_targets: 1,
    multi_port_lineage_members: 2,
    projection_identity_gaps: 0,
  });
  assert.deepEqual(report.lineage_families, [
    {
      key: "target:shared-target",
      port_ids: ["alpha", "beta"],
      original_game_ids: ["original-game"],
      disposition: "review-partial-mapping",
    },
  ]);
  assert.deepEqual(report.title_candidates, [
    { title: "shared name", port_ids: ["alpha", "beta", "remake"] },
  ]);
  assert.equal(report.ports.find(({ port_id }) => port_id === "remake")?.original_game, null);
  const stale = structuredClone(readCatalogSource(root).catalog);
  const first = stale.ports[0]!;
  assert.ok(first.presentation);
  delete first.presentation.original_game;
  writeFileSync(join(root, "catalog.json"), json(stale));
  assert.equal(
    catalogGameIdentityReport(root).coverage.projection_identity_gaps,
    1,
    "an older operational definition must not mask a corrected listing unnoticed",
  );
});

void test("directory source bindings survive projection checks across the legacy definition", (t) => {
  const originalGame = {
    ...game(),
    source_editions: [
      {
        id: "retail",
        title: "Original retail",
        evidence_urls: ["https://example.org/retail"],
        verified_sources: [
          {
            game_id: "source-game",
            variant_id: "original-retail",
            representation_id: "original-file",
          },
        ],
      },
    ],
  };
  const { root } = fixture(t, originalGame);
  const report = catalogGameIdentityReport(root);
  assert.equal(report.coverage.projection_identity_gaps, 0);
  assert.deepEqual(report.ports[0]?.original_game, originalGame);

  const fresh = readCatalogSource(root);
  const staleEdition = fresh.directory.listings[0]!.original_game!.source_editions[0]!;
  delete staleEdition.verified_sources;
  writeFileSync(join(root, "listings.json"), json(fresh.directory));
  assert.deepEqual(catalogGameIdentityReport(root).ports[0]?.projection, {
    authored_definition: true,
    authored_listing: true,
    embedded_definition: true,
    generated_listing: false,
  });

  const legacy = fresh.catalog.ports[0]!;
  assert.ok(legacy.presentation);
  legacy.presentation.original_game = originalGame;
  writeFileSync(join(root, "catalog.json"), json(fresh.catalog));
  assert.equal(catalogGameIdentityReport(root).ports[0]?.projection.embedded_definition, false);
});

void test("reviewed batch refuses all stale or invalid work before source mutation", (t) => {
  const { root, assignment } = fixture(t);
  const alpha = readFileSync(join(root, "ports", "alpha.json"));
  const beta = assignment("beta");
  const stale = { ...beta, expected_sha256: "0".repeat(64) };
  assert.throws(
    () =>
      applyReviewedGameAssignments(
        root,
        { format_version: 1, assignments: [assignment("alpha"), stale] },
        true,
      ),
    /Stale authored input/u,
  );
  assert.ok(readFileSync(join(root, "ports", "alpha.json")).equals(alpha));
  const invalid = {
    ...beta,
    original_game: { ...game(), evidence_urls: ["http://example.org/unreviewed"] },
  };
  assert.throws(
    () =>
      applyReviewedGameAssignments(
        root,
        { format_version: 1, assignments: [assignment("alpha"), invalid] },
        true,
      ),
    /HTTPS/u,
  );
  assert.ok(readFileSync(join(root, "ports", "alpha.json")).equals(alpha));
  assert.throws(
    () =>
      applyReviewedGameAssignments(
        root,
        {
          format_version: 1,
          assignments: [{ ...assignment("alpha"), original_game: game("replacement-id") }],
        },
        true,
      ),
    /Core preference\/media compatibility/u,
  );
});

void test("explicit assignments preserve source, lineage and unknown fields, then expose generation drift", (t) => {
  const { root, assignment } = fixture(t);
  const before = readCatalogSource(root);
  const input = { format_version: 1 as const, assignments: [assignment("beta")] };
  const source = readFileSync(join(root, "ports", "beta.json"));
  assert.equal(applyReviewedGameAssignments(root, input).written, false);
  assert.ok(readFileSync(join(root, "ports", "beta.json")).equals(source));
  assert.equal(applyReviewedGameAssignments(root, input, true).written, true);
  const after = readCatalogSource(root);
  const betaBefore = before.records.find(({ listing }) => listing.id === "beta")!;
  const betaAfter = after.records.find(({ listing }) => listing.id === "beta")!;
  assert.deepEqual(betaAfter, {
    ...betaBefore,
    listing: { ...betaBefore.listing, original_game: game() },
  });
  assert.deepEqual(
    after.records.find(({ listing }) => listing.id === "alpha"),
    before.records.find(({ listing }) => listing.id === "alpha"),
  );
  const report = catalogGameIdentityReport(root);
  assert.equal(report.coverage.production_groups, 2);
  assert.equal(report.coverage.projection_identity_gaps, 1);
  assert.equal(report.lineage_families[0]?.disposition, "mapped");
  assert.throws(() => applyReviewedGameAssignments(root, input, true), /Stale authored input/u);
});

void test("reviewed unresolved and non-single-game decisions remain authoring-only", (t) => {
  const { root } = fixture(t);
  const path = join(root, "ports", "remake.json");
  const before = JSON.parse(readFileSync(path, "utf8")) as AuthoredPort;
  const review = {
    disposition: "unresolved" as const,
    reason:
      "Primary source facts are unavailable; the same-name remake relation needs upstream evidence.",
    evidence_urls: ["https://example.org/retained-missing-source"],
  };
  applyReviewedGameAssignments(
    root,
    {
      format_version: 1,
      assignments: [
        {
          port_id: "remake",
          expected_sha256: hash(readFileSync(path)),
          original_game_review: review,
        },
      ],
    },
    true,
  );
  const after = readCatalogSource(root);
  assert.equal(
    after.directory.listings.find(({ id }) => id === "remake")?.original_game,
    undefined,
  );
  assert.deepEqual(
    after.records.find(({ listing }) => listing.id === "remake"),
    { ...before, original_game_review: review },
  );

  const resolved = {
    port_id: "remake",
    expected_sha256: hash(readFileSync(path)),
    original_game: game("reviewed-remake"),
    original_game_review: null,
  } satisfies ReviewedGameAssignment;
  assert.throws(
    () =>
      applyReviewedGameAssignments(
        root,
        {
          format_version: 1,
          assignments: [
            {
              port_id: resolved.port_id,
              expected_sha256: resolved.expected_sha256,
              original_game_review: null,
            },
          ],
        },
        true,
      ),
    /Assignments require/u,
  );
  const input = { format_version: 1 as const, assignments: [resolved] };
  assert.equal(applyReviewedGameAssignments(root, input).written, false);
  assert.equal(hash(readFileSync(path)), resolved.expected_sha256);
  assert.equal(applyReviewedGameAssignments(root, input, true).written, true);
  assert.deepEqual(
    readCatalogSource(root).records.find(({ listing }) => listing.id === "remake"),
    { ...before, listing: { ...before.listing, original_game: resolved.original_game } },
  );
});

void test("semantic review flags candidate relationships without assigning or merging identities", () => {
  const a = record("alpha", "target-a", true);
  const b = record("beta", "target-b", true);
  const c = record("remake", "target-c", true);
  const d = record("other-route", "target-d", true);
  a.listing.project_url = "https://github.com/Test/Shared.git/";
  b.listing.project_url = "https://github.com/test/shared";
  d.listing.project_url = "https://github.com/test/shared";
  for (const member of [a, b, d])
    member.upstream_lineage!.origin.project_url = member.listing.project_url;
  a.listing.original_game_title = "Regional A";
  b.listing.original_game_title = "Regional B";
  d.listing.original_game_title = "Regional A";
  c.listing.original_game = game("different-game");
  d.listing.original_game = game("different-game");
  a.listing.artwork = { game_id: 42 };
  b.listing.artwork = { game_id: 43 };
  c.listing.artwork = { game_id: 42 };
  a.listing.original_game!.source_editions = [
    { id: "edition-a", title: "Edition A", evidence_urls: ["https://example.org/source"] },
  ];
  a.listing.platforms = ["windows-x86-64"];
  a.listing.availability = "packages";
  const records = [a, b, c, d];
  const before = structuredClone(records);
  const report = catalogSemanticReview(records);
  assert.deepEqual(report.same_game_repository, [
    { game_id: "original-game", repository: "test/shared", port_ids: ["alpha", "beta"] },
  ]);
  assert.deepEqual(report.same_game_different_titles, [
    {
      game_id: "different-game",
      titles: ["Regional A", "Shared Name"],
      port_ids: ["other-route", "remake"],
    },
    { game_id: "original-game", titles: ["Regional A", "Regional B"], port_ids: ["alpha", "beta"] },
  ]);
  assert.deepEqual(report.same_game_different_artwork, [
    { game_id: "original-game", artwork_ids: ["42", "43"], port_ids: ["alpha", "beta"] },
  ]);
  assert.deepEqual(report.shared_artwork_different_games, [
    {
      artwork_id: "42",
      game_ids: ["different-game", "original-game"],
      port_ids: ["alpha", "remake"],
    },
  ]);
  assert.deepEqual(report.missing_authored_metadata.source_editions, [
    "beta",
    "other-route",
    "remake",
  ]);
  assert.deepEqual(report.missing_authored_metadata.edition_system, ["alpha"]);
  assert.deepEqual(report.missing_authored_metadata.platforms, ["beta", "other-route", "remake"]);
  assert.deepEqual(report.missing_authored_metadata.availability, [
    "beta",
    "other-route",
    "remake",
  ]);
  assert.deepEqual(report.missing_authored_metadata.artwork, ["other-route"]);
  assert.deepEqual(records, before);
  assert.deepEqual(catalogSemanticReview([...records].reverse()), report);
});

void test("semantic review distinguishes immutable repositories from recycled paths", () => {
  const reviewed = (port: string, address: string, repositoryId: string) => {
    const member = record(port, port, true);
    member.listing.project_url = "https://github.com/test/" + address;
    member.upstream_lineage!.origin = {
      project_url: member.listing.project_url,
      repository: { host: "github.com", id: repositoryId },
    };
    return member;
  };
  const original = reviewed("old-address", "shared", "1021");
  const relocated = reviewed("new-address", "renamed", "1021");
  const recycled = reviewed("new-repository", "shared", "2042");
  const anotherGame = reviewed("different-game", "renamed", "1021");
  anotherGame.listing.original_game = game("different-game");
  const legacy = record("unreviewed-path", "unreviewed-path", true);
  legacy.listing.project_url = original.listing.project_url;
  delete legacy.upstream_lineage;
  const opaqueIds = [
    reviewed("opaque-a-old", "opaque-a-old", "\u00e9"),
    reviewed("opaque-a-new", "opaque-a-new", "\u00e9"),
    reviewed("opaque-b-old", "opaque-b-old", "e\u0301"),
    reviewed("opaque-b-new", "opaque-b-new", "e\u0301"),
  ];
  const records = [original, relocated, recycled, anotherGame, legacy, ...opaqueIds];
  const report = catalogSemanticReview(records);
  assert.deepEqual(catalogSemanticReview(records.toReversed()), report);
  assert.deepEqual(report.same_game_immutable_repository, [
    {
      game_id: "original-game",
      host: "github.com",
      repository_id: "1021",
      port_ids: ["new-address", "old-address"],
    },
    {
      game_id: "original-game",
      host: "github.com",
      repository_id: "e\u0301",
      port_ids: ["opaque-b-new", "opaque-b-old"],
    },
    {
      game_id: "original-game",
      host: "github.com",
      repository_id: "\u00e9",
      port_ids: ["opaque-a-new", "opaque-a-old"],
    },
  ]);
  assert.deepEqual(report.same_game_repository, [
    {
      game_id: "original-game",
      repository: "test/shared",
      port_ids: ["new-repository", "old-address", "unreviewed-path"],
    },
  ]);
  assert.deepEqual(report.same_game_reused_github_path, [
    {
      game_id: "original-game",
      repository: "test/shared",
      reviewed_ports: [
        { port_id: "new-repository", repository_id: "2042" },
        { port_id: "old-address", repository_id: "1021" },
      ],
    },
  ]);
});
