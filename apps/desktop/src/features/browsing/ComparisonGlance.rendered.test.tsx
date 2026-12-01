import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vite-plus/test";
import type { CatalogEntry } from "./catalog-entry";
import { ComparisonGlance } from "./GroupedDiscover";

const entry = (id: string, extra: Record<string, unknown>) =>
  ({
    id,
    name: id,
    summary: "",
    platforms: ["windows-x86-64"],
    channels: ["stable"],
    presentation: { source_requirements: [{ profile_id: "disc", label: "Original disc" }] },
    ...extra,
  }) as unknown as CatalogEntry;

it("keeps optional files and launch-notice setups distinct from the plain table facts", async () => {
  const { initializeLocalization } = await import("../../localization");
  initializeLocalization(["en-US"]);
  const required = entry("required", {});
  const optional = entry("optional", { optional_game_source: true, bios_source_profile: null });
  const described = entry("described", {
    listingStatus: {
      capabilities: {
        format_version: 1,
        port_id: "described",
        advisories: [
          {
            applicability: "current-route",
            notice: { launch_behavior: { stages: [] }, platform: "windows-x86-64" },
          },
        ],
      },
    },
  });
  const html = renderToStaticMarkup(
    <ComparisonGlance
      ports={[required, optional, described]}
      statuses={new Map()}
      platform="windows-x86-64"
      explicitOtherPlatform={false}
    />,
  );
  const cells = [...html.matchAll(/<td>(.*?)<\/td>/g)].map(([, cell]) => cell);
  // Rows: runs on, channel, setup, game files, updates; three ports each.
  const setup = cells.slice(6, 9);
  const files = cells.slice(9, 12);
  expect(setup[0]).toBe("Unavailable in this catalog");
  expect(setup[2]).toBe("Described in the details below");
  expect(files[0]).toBe("Original disc");
  expect(files[1]).toBe("Optional: Original disc");
  expect(html).toContain("Game files");
  expect(html).not.toContain("Required files");
});
