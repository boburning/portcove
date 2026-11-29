import { controlledAct as act } from "../../test/controlled-react-act";
import { cleanup, render } from "vitest-browser-react";
import { afterEach, beforeEach, expect, it, vi } from "vite-plus/test";
import { page, userEvent } from "vite-plus/test/browser";
import { desktopApi } from "../api";
import { catalogEntries } from "../features/browsing/catalog-entry";
import type { DownloadHold } from "../features/browsing/DownloadHoldNotice";
import type { Perform } from "../features/operations/use-operation-state";
import { portStatus } from "../test-fixtures";
import type {
  CatalogDownloadCandidates,
  PortListing,
  PortListingStatus,
  PortStatus,
} from "../types";
import { ListingDetailPanel } from "./ListingDetailPanel";

// The reference case from #9503: a whole-listing hold for bundled game data,
// whose authored explanation is a technical rights note.
const authored =
  "Fresh bundled-package acquisition remains held for the documented mixed/uncertain game-data, music and soundfont permissions.";
const staleLabel =
  "Upstream packages. Release assets observed; package availability unknown (stale observation)";

const listing: PortListing = {
  id: "abuse-abuse-2025",
  name: "Abuse 2025",
  summary: "Use a permitted existing Abuse player with its compatible game data.",
  project_url: "https://github.com/example/abuse",
  release_url: "https://github.com/example/abuse/releases",
  platforms: ["windows-x86-64"],
  availability: "packages",
  // An old, complete observation without platform hints: stale optional evidence.
  upstream_observation: {
    provider: "github",
    repository: "example/abuse",
    repository_id: 7,
    status: "complete",
    attempted_at: "2026-01-01T00:01:00Z",
    observed_at: "2026-01-01T00:00:00Z",
    fresh_until: "2026-01-01T12:00:00Z",
    facts_sha256: "a".repeat(64),
    release_limit: 4,
    releases: [
      {
        id: 11,
        version: "v1",
        release_url: "https://github.com/example/abuse/releases/tag/v1",
        published_at: "2025-12-31T00:00:00Z",
        provider_prerelease: false,
        assets_complete: true,
        assets: [
          {
            id: 21,
            name: "abuse-data.zip",
            url: "https://github.com/example/abuse/releases/download/v1/abuse-data.zip",
            size: 42,
            sha256: null,
            platform_hints: [],
          },
        ],
      },
    ],
  },
};
const status = { ...portStatus(), port_id: listing.id };
const whole: DownloadHold = {
  extent: "listing",
  offer_withheld: true,
  reason: "bundled-game-data",
  explanation: authored,
  tracking_issue: 2913,
};
const candidates: CatalogDownloadCandidates = {
  port_id: listing.id,
  allowed: true,
  releases: [{ id: 42, tag: "v1.2", preview: false, assets_complete: true }],
  selected_release_id: 42,
  recommended_asset_id: 7,
  packages: [{ asset_id: 7, suitability: "suitable", reason: "Native platform portable package." }],
  recommendation_reason: "Recommended for this host.",
  candidates: [
    {
      release_id: 42,
      asset_id: 7,
      release_tag: "v1.2",
      release_url: `${listing.project_url}/releases/tag/v1.2`,
      name: "game.zip",
      size: 2048,
      download_url: `${listing.project_url}/releases/download/v1.2/game.zip`,
      can_extract: true,
      sha256: null,
    },
  ],
  coverage: {
    release_limit: 10,
    candidate_limit: 200,
    releases_checked: 1,
    release_history_complete: true,
    candidates_complete: true,
  },
  default_destination_parent: "/home/player/Games",
  upstream_url: `${listing.project_url}/releases`,
  reason: null,
};
/** Core's offer for a hold that withholds it: the authored note is the reason. */
const withheld: CatalogDownloadCandidates = {
  ...candidates,
  allowed: false,
  reason: authored,
  download_hold: whole,
  candidates: [],
  releases: [],
  selected_release_id: null,
  recommended_asset_id: null,
  packages: [],
  coverage: null,
};
const perform: Perform = async (_name, task) => task(vi.fn());

function entryWith(
  hold: DownloadHold | undefined,
  attachAllowed = true,
  change: Partial<PortListing> = {},
) {
  const listingStatus: PortListingStatus = {
    port_id: listing.id,
    status,
    actions: [
      {
        action: "attach-existing",
        allowed: attachAllowed,
        ...(attachAllowed ? {} : { reason: "Close the game before selecting an installation." }),
      },
    ],
    ...(hold ? { download_hold: hold } : {}),
  };
  return catalogEntries(
    undefined,
    { format_version: 1, listings: [{ ...listing, ...change }] },
    [listingStatus],
    [],
  )[0]!;
}

async function renderDetail(hold: DownloadHold | undefined, attachAllowed = true) {
  return render(
    <ListingDetailPanel
      entry={entryWith(hold, attachAllowed)}
      status={status}
      generation={3}
      perform={perform}
      onChanged={vi.fn()}
      close={vi.fn()}
    />,
  );
}

function header() {
  const action = document.querySelector<HTMLElement>(".detail-attention");
  expect(action).not.toBeNull();
  return action!;
}

/** Elements whose own text is `text` and that sit outside every disclosure. */
function outsideDetails(text: string) {
  return [...document.querySelectorAll<HTMLElement>("body *")].filter(
    (node) =>
      node.textContent === text &&
      ![...node.children].some((child) => child.textContent === text) &&
      !node.closest("details"),
  );
}

beforeEach(() => {
  vi.spyOn(desktopApi, "catalogDownloadCandidates").mockResolvedValue(candidates);
  vi.spyOn(desktopApi, "previewCatalogDownload");
});
afterEach(async () => {
  await cleanup();
  vi.restoreAllMocks();
});

it("leads a held listing with the player explanation and names the remaining route", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(withheld);
  await renderDetail(whole);
  // The known mandatory hold replaces the stale optional observation as the header status.
  await expect
    .element(page.getByText("Portcove can’t download this game", { exact: true }))
    .toBeVisible();
  expect(outsideDetails(staleLabel)).toEqual([]);
  await expect
    .element(page.getByRole("button", { name: "Set up game", exact: true }))
    .not.toBeInTheDocument();
  const primary = page.getByRole("button", { name: "Use an existing installation" }).first();
  await expect.element(primary).toBeVisible();
  const attention = header();
  expect(attention.textContent).toContain("Portcove can’t download this game.");
  expect(attention.textContent).toContain(
    "The packages include original game files, and permission to download them isn’t confirmed.",
  );
  expect(attention.textContent).toContain(
    "If you already have the game, choose Use an existing installation.",
  );
  // The authored note and tracking issue stay in Technical details.
  const details = attention.querySelector("details[data-download-hold-details]");
  expect(details).not.toBeNull();
  expect(details!.hasAttribute("open")).toBe(false);
  expect(details!.textContent).toContain(authored);
  expect(details!.textContent).toContain("Tracking issue #2913");
  expect(attention.querySelector("p")?.textContent).not.toContain(authored);
});

it("keeps the stale observation as evidence, not the current check", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(withheld);
  await renderDetail(whole);
  await page.getByRole("tab", { name: "Overview", exact: true }).click();
  const evidence = page.getByText("Project status and compatibility qualifications");
  await evidence.click();
  // Recorded availability still reports the observation and its stale limit.
  await expect.element(page.getByText(staleLabel, { exact: true })).toBeInTheDocument();
  // ...but nowhere outside that disclosure, including the header readiness line.
  expect(outsideDetails(staleLabel)).toEqual([]);
});

it("opens existing-installation setup from the header with the keyboard", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(withheld);
  await renderDetail(whole);
  // The header action is the same action as Game files' own control.
  const primary = [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (button) =>
      button.textContent?.trim() === "Use an existing installation" &&
      !button.hasAttribute("data-self-service-continue"),
  );
  expect(primary).toBeDefined();
  primary!.focus();
  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() => expect(document.activeElement?.textContent).toBe("Launch details"));
  expect(document.activeElement?.tagName).toBe("H2");
  await expect
    .element(page.getByRole("button", { name: "Use an existing installation", expanded: true }))
    .toHaveAttribute("data-self-service-continue");
});

it("shows the player explanation in Download from upstream without download choices", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(withheld);
  await renderDetail(whole);
  await page.getByRole("tab", { name: "Game files", exact: true }).click();
  const region = page.getByRole("region", { name: "Download from upstream", exact: true });
  await vi.waitFor(() =>
    expect(region.element().querySelector("[data-download-hold]")).not.toBeNull(),
  );
  const section = region.element();
  const status = section.querySelector('[data-download-hold] [role="status"]');
  expect(status?.textContent).toContain("Portcove can’t download this game.");
  expect(status?.textContent).not.toContain(authored);
  // The raw authored reason is never the status line.
  expect(
    [...section.querySelectorAll('[role="status"]')].some(
      (node) => node.textContent?.trim() === authored,
    ),
  ).toBe(false);
  expect(section.querySelector("details")?.textContent).toContain(authored);
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .not.toBeInTheDocument();
  await expect
    .element(page.getByRole("button", { name: "Change download options", exact: true }))
    .not.toBeInTheDocument();
  expect(desktopApi.previewCatalogDownload).not.toHaveBeenCalled();
});

it("describes a platform hold as this device, not every device", async () => {
  await renderDetail({ ...whole, extent: "platform" });
  await expect
    .element(page.getByText("Portcove can’t download this game on this device", { exact: true }))
    .toBeVisible();
});

it.each([
  [
    "releases",
    "Portcove can’t download some releases of this game.",
    "This doesn’t apply to the game’s other releases.",
  ],
  [
    "packages",
    "Portcove can’t download some packages for this game.",
    "This doesn’t apply to the game’s other packages.",
  ],
  [
    "reviewed-packages-only",
    "Portcove can download only reviewed packages for this game.",
    "This doesn’t apply to packages Portcove has reviewed.",
  ],
] as const)(
  "keeps the download offer for a %s-scoped hold and says so",
  async (extent, lead, next) => {
    const scoped: DownloadHold = {
      extent,
      offer_withheld: false,
      reason: "no-useful-route",
      explanation: "OpenGromada 0.1.0 and 0.1.1 ship the Alien Shooter build.",
      tracking_issue: 7393,
    };
    vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
      ...candidates,
      download_hold: scoped,
    });
    await renderDetail(scoped);
    // The header keeps its setup action and availability; the hold is scoped.
    await expect
      .element(page.getByRole("button", { name: "Set up game", exact: true }))
      .toBeVisible();
    await expect.element(page.getByText(staleLabel, { exact: true }).first()).toBeVisible();
    expect(header().textContent).toContain(lead);
    expect(header().textContent).toContain(next);
    expect(header().textContent).not.toContain("Portcove can’t download this game.");
    await page.getByRole("tab", { name: "Game files", exact: true }).click();
    await expect
      .element(page.getByRole("button", { name: "Review download", exact: true }))
      .toBeVisible();
    const region = page
      .getByRole("region", { name: "Download from upstream", exact: true })
      .element();
    expect(region.querySelector('[data-download-hold] [role="status"]')?.textContent).toContain(
      lead,
    );
  },
);

it("renders an unheld listing exactly as before", async () => {
  await renderDetail(undefined);
  await expect
    .element(page.getByRole("button", { name: "Set up game", exact: true }))
    .toBeVisible();
  await expect.element(page.getByText(staleLabel, { exact: true }).first()).toBeVisible();
  expect(header().textContent).toContain("Review available downloads and setup instructions.");
  expect(document.querySelector("[data-download-hold]")).toBeNull();
  expect(document.body.textContent).not.toContain("Portcove can’t download");
});

it.each([
  [undefined, "Check the project’s website for other ways to get the game."],
  ["https://example.com/abuse/setup", "Follow the project’s setup guide to get the game."],
] as const)(
  "names only a route that exists when Core refuses an existing installation (guide %s)",
  async (setupUrl, next) => {
    vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(withheld);
    await render(
      <ListingDetailPanel
        entry={entryWith(whole, false, setupUrl ? { setup_url: setupUrl } : {})}
        status={status}
        generation={3}
        perform={perform}
        onChanged={vi.fn()}
        close={vi.fn()}
      />,
    );
    await expect
      .element(page.getByText("Portcove can’t download this game", { exact: true }))
      .toBeVisible();
    expect(header().textContent).toContain(next);
    expect(header().textContent).not.toContain("choose Use an existing installation");
    await expect
      .element(page.getByRole("button", { name: "Open Game files" }).first())
      .toBeVisible();
    await act(async () => undefined);
  },
);

it("never sends a registered player elsewhere when they check another download", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(withheld);
  const registeredStatus: PortStatus = {
    ...status,
    external_runtime: {
      id: "registered-abuse",
      port_id: listing.id,
      path: "/home/player/Games/Abuse",
      executable: "/home/player/Games/Abuse/abuse",
      version: "user-managed",
      platform: "linux-x86-64",
      archive_sha256: "",
      immutable_tree_sha256: "",
      registered_at: 1,
      user_selected: { arguments: [] },
    },
  };
  // Core refuses attach-existing whenever the listing is already registered.
  const [entry] = catalogEntries(
    undefined,
    { format_version: 1, listings: [listing] },
    [
      {
        port_id: listing.id,
        status: registeredStatus,
        actions: [
          {
            action: "attach-existing",
            allowed: false,
            reason: "This port already has an external registration.",
          },
          { action: "relink-existing", allowed: true },
        ],
        download_hold: whole,
      },
    ],
    [],
  );
  await render(
    <ListingDetailPanel
      entry={entry!}
      status={registeredStatus}
      generation={3}
      perform={perform}
      onChanged={vi.fn()}
      close={vi.fn()}
    />,
  );
  // The registered header keeps its own route and copy.
  expect(document.body.textContent).not.toContain("Portcove can’t download this game on");
  expect(document.querySelector(".detail-attention [data-download-hold]")).toBeNull();
  await page.getByRole("tab", { name: "Game files", exact: true }).click();
  await page.getByText("Download another version or package", { exact: true }).click();
  await page.getByRole("button", { name: "Check upstream downloads", exact: true }).click();
  const notice = page.getByRole("region", { name: "Download from upstream", exact: true });
  await vi.waitFor(() =>
    expect(notice.element().querySelector('[data-download-hold] [role="status"]')).not.toBeNull(),
  );
  const text = notice.element().querySelector('[data-download-hold] [role="status"]')!.textContent;
  expect(text).toContain("Portcove can’t download this game.");
  expect(text).toContain("Your current installation stays as it is.");
  expect(text).not.toMatch(/get the game|Use an existing installation/u);
});
