import assert from "node:assert/strict";
import test from "node:test";
import { renderRequalificationPlan, requalificationPlan } from "./requalification-targets.mts";

const port = (id: string, editions: string[], extra: Record<string, unknown> = {}) => ({
  id,
  platforms: ["windows-x86-64"],
  channels: ["stable"],
  release: { provider: "github" },
  presentation: {
    original_game: { id: "game", source_editions: editions.map((edition) => ({ id: edition })) },
  },
  ...extra,
});
const full = ["install", "verify", "launch"];
const record = (
  portId: string,
  ref: string,
  coverage: string[] = full,
  extra: Record<string, unknown> = {},
) => ({
  scope: { port_id: portId, platform: "windows-x86-64", upstream_ref: ref },
  kind: "automated_lifecycle",
  outcome: "passed",
  observed_at: 10,
  setup_coverage: coverage,
  ...extra,
});
const listing = (id: string, ...versions: [string, boolean][]) => ({
  id,
  upstream_observation: {
    releases: versions.map(([version, prerelease]) => ({
      version,
      provider_prerelease: prerelease,
    })),
  },
});

void test("plans competing same-edition ports against the default channel's candidate", () => {
  const catalog = {
    ports: [
      // In two editions: listed in both groups, counted once.
      port("current", ["usa", "japan"]),
      port("stale", ["usa"]),
      port("never", ["usa"]),
      port("partial", ["usa"]),
      port("unobserved", ["usa"]),
      port("beta", ["usa"], { channels: ["beta"] }),
      port("rolling", ["usa"], { release: { rolling_tag: "nightly" } }),
      port("streams", ["japan"], {
        release: { github_other_stream_tag_prefixes: { "windows-x86-64": ["alt-"] } },
      }),
      // Lone, user-prepared and other-platform ports are not competing here.
      port("lone", ["europe"]),
      port("prepared", ["usa"], { release: { provider: "user-prepared" } }),
      port("linux", ["usa"], { platforms: ["linux-x86-64"] }),
    ],
    source_catalog: {
      qualification: [
        // Two records on one release combine; an older-release record observed
        // later does not hide that the candidate is qualified.
        record("current", "v2", ["install", "verify"]),
        record("current", "v2", ["launch"]),
        record("current", "v1", full, { observed_at: 99 }),
        record("stale", "v1"),
        record("stale", "v2", full, { outcome: "failed" }),
        record("never", "v1", full, { kind: "structural_check" }),
        // Without verify there is no setup evidence, as in recommendations.
        record("partial", "v1", ["install", "launch", "update", "rollback"]),
        record("beta", "v3-rc"),
      ],
    },
  };
  const listings = {
    ok: true,
    data: {
      listings: [
        listing("current", ["v3-rc", true], ["v2", false]),
        listing("stale", ["v2", false]),
        listing("never", ["v1", false]),
        listing("partial", ["v1", false]),
        { id: "unobserved" },
        listing("beta", ["v3-rc", true], ["v2", false]),
        listing("rolling", ["nightly", false]),
        listing("streams", ["v1", false]),
      ],
    },
  };
  const plan = requalificationPlan(catalog, listings);
  const rows = plan.groups.flatMap((group) =>
    group.ports.map((target) => [
      group.edition_id,
      target.port_id,
      target.status,
      target.candidate_version,
    ]),
  );
  assert.deepEqual(rows, [
    ["japan", "current", "current", "v2"],
    ["japan", "streams", "unknown", null],
    ["usa", "beta", "current", "v3-rc"],
    ["usa", "current", "current", "v2"],
    ["usa", "never", "never", "v1"],
    ["usa", "partial", "never", "v1"],
    ["usa", "rolling", "unknown", null],
    ["usa", "stale", "stale", "v2"],
    ["usa", "unobserved", "unobserved", null],
  ]);
  assert.deepEqual(plan.counts, { current: 2, stale: 1, never: 2, unobserved: 1, unknown: 2 });
  assert.match(renderRequalificationPlan(plan), /: 2 competing groups, 8 ports\n/u);
  // A bare listings document works the same as the CLI envelope.
  assert.deepEqual(requalificationPlan(catalog, listings.data), plan);
  // Failed or mistaken inputs are refused rather than planned as unobserved.
  assert.throws(() => requalificationPlan(catalog, { ok: false, data: null }), /failed CLI/u);
  assert.throws(() => requalificationPlan(catalog, catalog), /no listings array/u);
  assert.throws(() => requalificationPlan({}, listings), /no ports/u);
});
