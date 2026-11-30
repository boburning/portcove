import assert from "node:assert/strict";
import test from "node:test";
import { renderRequalificationPlan, requalificationPlan } from "./requalification-targets.mts";

const port = (id: string, edition: string, extra: Record<string, unknown> = {}) => ({
  id,
  platforms: ["windows-x86-64"],
  release: { provider: "github" },
  presentation: {
    original_game: { id: "game", source_editions: [{ id: edition }] },
  },
  ...extra,
});
const record = (portId: string, ref: string, extra: Record<string, unknown> = {}) => ({
  scope: { port_id: portId, platform: "windows-x86-64", upstream_ref: ref },
  kind: "automated_lifecycle",
  outcome: "passed",
  observed_at: 10,
  setup_coverage: ["install", "verify", "launch"],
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

void test("plans only competing same-edition groups and compares the newest stable release", () => {
  const catalog = {
    ports: [
      port("current", "usa"),
      port("stale", "usa"),
      port("never", "usa"),
      port("unobserved", "usa"),
      // A lone port is not competing; a user-prepared or other-platform port
      // has no offered download to qualify here.
      port("lone", "japan"),
      port("prepared", "usa", { release: { provider: "user-prepared" } }),
      port("linux", "usa", { platforms: ["linux-x86-64"] }),
    ],
    source_catalog: {
      qualification: [
        record("current", "v2"),
        record("stale", "v1"),
        // Newer but failed, or without coverage: neither counts.
        record("stale", "v3", { outcome: "failed", observed_at: 20 }),
        record("never", "v1", { setup_coverage: [] }),
        record("never", "v1", { kind: "structural_check" }),
      ],
    },
  };
  const listings = {
    ok: true,
    data: {
      listings: [
        // A prerelease never displaces the newest stable release.
        listing("current", ["v3-rc", true], ["v2", false]),
        listing("stale", ["v2", false]),
        listing("never", ["v1", false]),
        { id: "unobserved" },
      ],
    },
  };
  const plan = requalificationPlan(catalog, listings);
  assert.equal(plan.groups.length, 1);
  assert.deepEqual(
    plan.groups[0]!.ports.map(({ port_id, status, observed_version, qualified_version }) => [
      port_id,
      status,
      observed_version,
      qualified_version,
    ]),
    [
      ["current", "current", "v2", "v2"],
      ["never", "never", "v1", null],
      ["stale", "stale", "v2", "v1"],
      ["unobserved", "unobserved", null, null],
    ],
  );
  assert.deepEqual(plan.counts, { current: 1, stale: 1, never: 1, unobserved: 1 });
  assert.match(renderRequalificationPlan(plan), /: 1 competing groups\n/u);
  // A bare listings document works the same as the CLI envelope.
  assert.deepEqual(requalificationPlan(catalog, listings.data), plan);
});
