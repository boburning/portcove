import { describe, expect, it } from "vite-plus/test";
import { currentUpstreamModSupport } from "./upstream-mod-support";

const support = {
  provider: "github" as const,
  repository_id: 42,
  repository: "owner/port",
  readme_path: "README.md",
  readme_blob_sha: "1".repeat(40),
  line: 7,
  statement_sha256: "a".repeat(64),
  observed_at: "2026-11-29T00:00:00Z",
  fresh_until: "2026-12-27T00:00:00Z",
};

describe("upstream mod support freshness", () => {
  it("shows a statement only before its fresh_until instant", () => {
    const listing = { upstream_mod_support: support };
    expect(currentUpstreamModSupport(listing, Date.parse("2026-12-26T23:59:59.999Z"))).toBe(
      support,
    );
    // The exact boundary and later, as after a restart with an old cache.
    expect(currentUpstreamModSupport(listing, Date.parse("2026-12-27T00:00:00Z"))).toBeUndefined();
    expect(currentUpstreamModSupport(listing, Date.parse("2027-01-15T00:00:00Z"))).toBeUndefined();
  });

  it("treats a missing fact or unreadable clock as absent", () => {
    expect(currentUpstreamModSupport(undefined, 0)).toBeUndefined();
    expect(currentUpstreamModSupport({ upstream_mod_support: null }, 0)).toBeUndefined();
    expect(
      currentUpstreamModSupport({ upstream_mod_support: { ...support, fresh_until: "soon" } }, 0),
    ).toBeUndefined();
  });
});
