import { describe, expect, it } from "vite-plus/test";
import { initializeLocalization } from "../../localization";
import type { CatalogEntry } from "./catalog-entry";
import { compareProjectStars, projectStars } from "./project-stars";

const now = Date.parse("2026-11-29T12:00:00Z");

function entry(id: string, popularity?: Record<string, unknown>): CatalogEntry {
  return {
    id,
    name: id,
    summary: "",
    platforms: [],
    listing: {
      id,
      name: id,
      summary: "",
      project_url: `https://github.com/owner/${id}`,
      ...(popularity ? { project_popularity: popularity } : {}),
    },
  } as unknown as CatalogEntry;
}

const observed = (count: number, observedAt = "2026-11-29T00:00:00Z") => ({
  provider: "github",
  repository_id: 1,
  repository: "owner/project",
  status: "observed",
  stargazers: count,
  attempted_at: observedAt,
  observed_at: observedAt,
  fresh_until: new Date(Date.parse(observedAt) + 7 * 86_400_000).toISOString(),
});

describe("project stars", () => {
  it("keeps unknown, zero, stale, failed refresh and held identity distinct", () => {
    expect(projectStars(entry("unknown"), now)).toBeUndefined();
    expect(projectStars(entry("zero", observed(0)), now)).toMatchObject({
      state: "current",
      count: 0,
      url: "https://github.com/owner/project",
    });
    expect(projectStars(entry("stale", observed(9, "2026-11-01T00:00:00Z")), now)).toMatchObject({
      state: "stale",
      count: 9,
    });
    expect(
      projectStars(
        entry("retained", {
          ...observed(4),
          status: "unavailable",
          attempted_at: "2026-11-29T06:00:00Z",
        }),
        now,
      ),
    ).toMatchObject({ state: "current", count: 4, refreshFailed: true });
    expect(
      projectStars(
        entry("failed", {
          ...observed(0),
          status: "unavailable",
          stargazers: null,
          observed_at: null,
          fresh_until: null,
        }),
        now,
      ),
    ).toMatchObject({ state: "unavailable" });
    expect(
      projectStars(
        entry("held", {
          ...observed(0),
          status: "held",
          stargazers: null,
          observed_at: null,
          fresh_until: null,
        }),
        now,
      ),
    ).toMatchObject({ state: "held" });
    // A future-dated observation is not trusted as a count.
    expect(projectStars(entry("future", observed(5, "2026-12-30T00:00:00Z")), now)).toMatchObject({
      state: "unavailable",
    });
  });

  it("names one star in the singular", () => {
    const i18n = initializeLocalization(["en"]);
    expect(
      i18n.t("projectStars.badge", { ns: "browsing", count: 1, formatted: "1", repository: "o/r" }),
    ).toBe("1 GitHub star for o/r");
    expect(
      i18n.t("projectStars.badge", { ns: "browsing", count: 2, formatted: "2", repository: "o/r" }),
    ).toBe("2 GitHub stars for o/r");
  });

  it("sorts known counts first, zero before unknown, and keeps ties stable", () => {
    const ports = [
      entry("unknown-a"),
      entry("zero", observed(0)),
      entry("ten-a", observed(10)),
      entry("unknown-b"),
      entry("hundred", observed(100)),
      entry("ten-b", observed(10)),
    ];
    const sorted = ports
      .map((port, index) => ({ port, index }))
      .sort((a, b) => compareProjectStars(a.port, b.port, now) || a.index - b.index)
      .map(({ port }) => port.id);
    expect(sorted).toEqual(["hundred", "ten-a", "ten-b", "zero", "unknown-a", "unknown-b"]);
  });
});
