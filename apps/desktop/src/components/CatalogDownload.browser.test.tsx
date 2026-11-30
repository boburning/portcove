import { openAdvancedFilters } from "../../test/filter-fields";
import { captureParityState as captureRenderedState } from "../../test/parity-capture";
import { prepareCaptureTarget } from "../../test/capture-target";
import { observeVisibleTarget } from "../../scripts/browser-readiness.mts";
import { controlledAct as act } from "../../test/controlled-react-act";
import { cleanup, render, type RenderResult } from "vitest-browser-react";
import { afterEach, beforeEach, expect, it, vi } from "vite-plus/test";
import { page, userEvent } from "vite-plus/test/browser";
import { useState } from "react";
import { desktopApi } from "../api";
import { catalogEntries } from "../features/browsing/catalog-entry";
import type { Perform, PerformOptions } from "../features/operations/use-operation-state";
import { pickInstallFolder, pickHostToolExecutable } from "../file-picker";
import { portDefinition, portStatus } from "../test-fixtures";
import type {
  CatalogDownloadCandidate,
  CatalogDownloadCandidates,
  CatalogDownloadPreview,
  CatalogDownloadRequest,
  PendingSetupRecord,
  PortListing,
  PortStatus,
} from "../types";
import { filterPorts, summarizeLibrary } from "../view-model";
import { CatalogDownloadControl } from "./CatalogDownload";
import { PortBrowser } from "./PortBrowser";
import { SelfServiceSetup } from "./SelfServiceSetup";
import { ListingDetailPanel } from "./ListingDetailPanel";

vi.mock("../file-picker", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../file-picker")>()),
  pickInstallFolder: vi.fn(),
  pickHostToolExecutable: vi.fn(),
}));

const listing: PortListing = {
  id: "new-project",
  name: "New Project",
  summary: "An upstream game.",
  project_url: "https://github.com/example/game",
  platforms: [],
  availability: "unknown",
};
const artifact: CatalogDownloadCandidate = {
  release_id: 42,
  asset_id: 7,
  release_tag: "v1.2",
  release_url: `${listing.project_url}/releases/tag/v1.2`,
  name: "game.zip",
  size: 2048,
  download_url: `${listing.project_url}/releases/download/v1.2/game.zip`,
  can_extract: true,
  sha256: null,
};
const selection: CatalogDownloadRequest = {
  port_id: listing.id,
  release_id: artifact.release_id,
  asset_id: artifact.asset_id,
  destination_parent: "/home/player/Games",
  extract_archive: true,
};
const preview: CatalogDownloadPreview = {
  request: selection,
  artifact,
  destination_path: "/home/player/Games/new-project-v1.2",
  preview_sha256: "a".repeat(64),
};
const saved: PendingSetupRecord = {
  id: "setup-1",
  port_id: listing.id,
  listing,
  path: preview.destination_path,
  state: "downloaded",
  artifact,
  archive_sha256: "b".repeat(64),
  downloaded_at: "2026-10-22T12:00:00Z",
  reason: null,
};
const status = { ...portStatus(), port_id: listing.id };
const listingStatus = {
  port_id: listing.id,
  status,
  actions: [{ action: "attach-existing" as const, allowed: true }],
};
const entry = catalogEntries(
  undefined,
  { format_version: 1, listings: [listing] },
  [listingStatus],
  [],
)[0]!;
const candidates: CatalogDownloadCandidates = {
  port_id: listing.id,
  allowed: true,
  releases: [{ id: 42, tag: "v1.2", preview: false, assets_complete: true }],
  selected_release_id: 42,
  recommended_asset_id: 7,
  packages: [{ asset_id: 7, suitability: "suitable", reason: "Native platform portable package." }],
  recommendation_reason: "Recommended for this host.",
  candidates: [artifact],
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
let root: RenderResult;
const reportEvent = vi.fn();
const performCalls = vi.fn<(name: string, options?: Pick<PerformOptions, "context">) => void>();
const perform: Perform = async (name, task, options) => {
  performCalls(name, options);
  return task(reportEvent);
};
const changed = vi.fn();

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((accept) => {
    resolve = accept;
  });
  return { promise, resolve };
}
async function click(label: string) {
  const candidates = [...document.body.querySelectorAll("button")];
  const button =
    candidates.find(
      (item) => item.closest('[data-slot="dialog-content"]') && item.textContent?.trim() === label,
    ) ?? candidates.find((item) => item.textContent?.trim() === label);
  expect(button).toBeDefined();
  await act(async () => {
    button?.click();
  });
}
async function chooseSingleDownload() {
  await click("Check upstream downloads");
  await click("Change download options");
  await click("Change download folder…");
  await click("Review download");
}
beforeEach(async () => {
  performCalls.mockClear();
  reportEvent.mockClear();
  changed.mockClear();
  vi.mocked(pickInstallFolder).mockReset().mockResolvedValue(selection.destination_parent);
  vi.spyOn(desktopApi, "catalogDownloadCandidates").mockResolvedValue(candidates);
  vi.spyOn(desktopApi, "previewCatalogDownload").mockResolvedValue(preview);
  vi.spyOn(desktopApi, "downloadCatalogPackage").mockResolvedValue(saved);
  vi.spyOn(desktopApi, "discoverSetupLaunchTargets").mockResolvedValue({
    port_id: listing.id,
    pending_id: saved.id,
    candidates: [],
    recommended_executable: null,
    complete: true,
    entries_checked: 1,
    explanation: "No native application found; choose the installed executable elsewhere.",
  });
  vi.spyOn(desktopApi, "previewUserSelectedRuntime").mockImplementation(
    async (id, executable, path, args) => ({
      port_id: id,
      executable,
      path,
      version: "user-managed",
      archive_sha256: "",
      immutable_tree_sha256: "",
      immutable_file_count: 0,
      user_selected: { arguments: args },
      shared_preferences: null,
      preview_sha256: "current-review",
    }),
  );
  vi.spyOn(desktopApi, "registerUserSelectedRuntime").mockResolvedValue(null);
  vi.spyOn(desktopApi, "openPendingSetupFolder").mockResolvedValue(undefined);
  vi.spyOn(desktopApi, "openPendingSetupResource").mockResolvedValue(undefined);
  vi.spyOn(desktopApi, "openCatalogDownloadReleaseNotes").mockResolvedValue(undefined);
  vi.spyOn(desktopApi, "forgetPendingSetup").mockResolvedValue(undefined);
  root = await render(
    <CatalogDownloadControl entry={entry} generation={9} busy={false} perform={perform} />,
  );
});
afterEach(async () => {
  await cleanup();
  await page.viewport(1280, 800);
  delete document.documentElement.dataset.theme;
  vi.restoreAllMocks();
});

it.each([
  { theme: "dark", savedArguments: ["--fullscreen"] },
  { theme: "light", savedArguments: ["--profile", "", "first\nsecond"] },
])(
  "preserves listing Manage launch facts and their edit identity in compact RTL $theme",
  async ({ theme, savedArguments }) => {
    await page.viewport(430, 896);
    document.documentElement.dataset.theme = theme;
    const executable = String.raw`\\?\C:\Player\External runtime installations\نسخة محفوظة\Original game folder\game.exe`;
    const directory = String.raw`\\مخدم\ألعاب\External runtime installations\Original game folder`;
    const registeredStatus: PortStatus = {
      ...status,
      external_runtime: {
        id: "listing-manage-selected-runtime",
        port_id: listing.id,
        path: directory,
        executable,
        version: "user-managed",
        platform: "windows-x86-64",
        archive_sha256: "",
        immutable_tree_sha256: "",
        registered_at: 1,
        user_selected: { arguments: savedArguments },
      },
    };
    const [registeredEntry] = catalogEntries(
      undefined,
      { format_version: 1, listings: [listing] },
      [
        {
          port_id: listing.id,
          status: registeredStatus,
          actions: [{ action: "relink-existing", allowed: true }],
        },
      ],
      [],
    );
    const previewLaunch = vi
      .spyOn(desktopApi, "previewUserSelectedRuntimeRelink")
      .mockRejectedValue(new Error("Read-only consumer fixture: review reached"));
    const mutations = [
      vi
        .spyOn(desktopApi, "relinkUserSelectedRuntime")
        .mockRejectedValue(new Error("Unexpected mutation")),
      vi
        .spyOn(desktopApi, "removeExternalRuntime")
        .mockRejectedValue(new Error("Unexpected mutation")),
      vi.spyOn(desktopApi, "launch").mockRejectedValue(new Error("Unexpected launch")),
    ];
    await root.rerender(
      <div dir="rtl" style={{ padding: 16 }}>
        <ListingDetailPanel
          entry={registeredEntry!}
          status={registeredStatus}
          generation={19}
          perform={perform}
          onChanged={changed}
          close={vi.fn()}
        />
      </div>,
    );
    await page.getByRole("tab", { name: "Manage", exact: true }).click();
    const heading = page.getByRole("heading", { name: "Installation", exact: true });
    await expect.element(heading).toBeVisible();
    const facts = heading.element().closest("section")!.querySelector("dl")!;
    expect(getComputedStyle(facts).direction).toBe("rtl");
    expect([...facts.querySelectorAll("dt")].map((label) => label.textContent)).toEqual([
      "Game program",
      "Start in folder",
      "Launch options (advanced)",
    ]);
    const paths = [...facts.querySelectorAll<HTMLElement>("dd.path-value")];
    expect(paths.map((value) => value.textContent)).toEqual([executable, directory]);
    expect([...facts.querySelectorAll("code")].map((value) => value.textContent)).toEqual(
      savedArguments.filter(Boolean),
    );
    expect(facts.textContent?.includes("Empty argument")).toBe(savedArguments.includes(""));
    for (const argument of facts.querySelectorAll("code")) {
      expect(getComputedStyle(argument).whiteSpace).toBe("pre-wrap");
    }
    facts.scrollIntoView({ block: "center" });
    await document.fonts.ready;
    for (const value of [...paths, ...facts.querySelectorAll("code")]) {
      expect(value.getAttribute("dir")).toBe("ltr");
      expect(getComputedStyle(value).direction).toBe("ltr");
      expect(getComputedStyle(value).unicodeBidi).not.toContain("override");
      const bounds = value.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(value);
      for (const rect of [...range.getClientRects()].filter((rect) => rect.width > 0)) {
        expect(rect.left).toBeGreaterThanOrEqual(0);
        expect(rect.right).toBeLessThanOrEqual(innerWidth);
        expect(rect.top).toBeGreaterThanOrEqual(0);
        expect(rect.bottom).toBeLessThanOrEqual(innerHeight);
        expect(rect.left).toBeGreaterThanOrEqual(bounds.left - 1);
        expect(rect.right).toBeLessThanOrEqual(bounds.right + 1);
      }
    }
    const prefix = document.createRange();
    prefix.setStart(paths[0]!.firstChild!, 0);
    prefix.setEnd(paths[0]!.firstChild!, 7);
    expect(prefix.toString()).toBe("\\\\?\\C:\\");
    expect(prefix.getClientRects()).toHaveLength(1);
    const serverPrefix = [0, 1, 2].map((index) => {
      const glyph = document.createRange();
      glyph.setStart(paths[1]!.firstChild!, index);
      glyph.setEnd(paths[1]!.firstChild!, index + 1);
      return glyph.getBoundingClientRect().top;
    });
    expect(directory.slice(0, 3)).toBe("\\\\م");
    expect(Math.max(...serverPrefix) - Math.min(...serverPrefix)).toBeLessThanOrEqual(1);
    expect(previewLaunch).not.toHaveBeenCalled();
    await captureRenderedState("listing-manage-selected-launch-facts");
    await page.getByRole("button", { name: "Edit launch details", exact: true }).click();
    await expect
      .element(page.getByRole("tab", { name: "Game files", exact: true }))
      .toHaveAttribute("aria-selected", "true");
    expect(
      document.querySelector("[data-detail-workspace]")?.getAttribute("data-detail-port-id"),
    ).toBe(listing.id);
    await page.getByRole("button", { name: "Edit launch details…", exact: true }).click();
    await expect
      .element(page.getByRole("textbox", { name: "Start in folder", exact: true }))
      .toHaveValue(directory);
    await page
      .getByRole("region", { name: "Set up and launch", exact: true })
      .getByRole("button", { name: "Review launch details", exact: true })
      .click();
    await expect
      .poll(() => previewLaunch.mock.calls)
      .toEqual([[listing.id, executable, directory, savedArguments, 19]]);
    for (const mutation of mutations) expect(mutation).not.toHaveBeenCalled();
    expect(desktopApi.registerUserSelectedRuntime).not.toHaveBeenCalled();
    expect(desktopApi.catalogDownloadCandidates).not.toHaveBeenCalled();
    expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
    expect(changed).not.toHaveBeenCalled();
  },
);

it("shows Core's acquisition restriction without offering a download mutation", async () => {
  const reason =
    "Download is unavailable until upstream establishes permission for the linked frontend.";
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    allowed: false,
    reason,
    candidates: [],
    recommended_asset_id: null,
    packages: [],
  });
  await click("Check upstream downloads");
  await expect.element(page.getByText(reason, { exact: true })).toBeVisible();
  await expect.element(page.getByRole("link", { name: "View upstream releases" })).toBeVisible();
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .not.toBeInTheDocument();
  await expect
    .element(page.getByRole("button", { name: "Change download options", exact: true }))
    .not.toBeInTheDocument();
  expect(desktopApi.previewCatalogDownload).not.toHaveBeenCalled();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it.each(["check", "another control"] as const)(
  "explains a managed-route refusal while focus is on %s",
  async (focus) => {
    const reason =
      "Portcove installs and updates this game on your system. Use Install instead of downloading the upstream package.";
    const pending = deferred<CatalogDownloadCandidates>();
    vi.mocked(desktopApi.catalogDownloadCandidates).mockReturnValue(pending.promise);
    await root.rerender(
      <>
        <CatalogDownloadControl entry={entry} generation={9} busy={false} perform={perform} />
        <button type="button">Another control</button>
      </>,
    );
    const other = page.getByRole("button", { name: "Another control", exact: true });
    const check = page.getByRole("button", { name: "Check upstream downloads", exact: true });
    (check.element() as HTMLButtonElement).focus();
    await userEvent.keyboard("{Enter}");
    const checking = page.getByRole("button", {
      name: "Checking upstream downloads…",
      exact: true,
    });
    expect(document.activeElement).toBe(checking.element());
    await expect.element(checking).toHaveAttribute("aria-disabled", "true");
    await userEvent.keyboard("{Enter}");
    expect(desktopApi.catalogDownloadCandidates).toHaveBeenCalledTimes(1);
    if (focus === "another control") (other.element() as HTMLButtonElement).focus();
    await act(async () =>
      pending.resolve({
        ...candidates,
        allowed: false,
        reason,
        refusal: "managed-route",
        candidates: [],
        recommended_asset_id: null,
        packages: [],
        coverage: null,
      }),
    );
    await expect.element(page.getByText(reason, { exact: true })).toBeVisible();
    const region = page.getByRole("region", { name: "Download from upstream", exact: true });
    await expect.element(focus === "check" ? region : other).toHaveFocus();
    await expect
      .element(page.getByRole("button", { name: "Check downloads again", exact: true }))
      .not.toBeInTheDocument();
    await expect
      .element(page.getByRole("button", { name: "Review download", exact: true }))
      .not.toBeInTheDocument();
    await expect
      .element(page.getByRole("link", { name: "View upstream releases" }))
      .not.toBeInTheDocument();
    expect(desktopApi.previewCatalogDownload).not.toHaveBeenCalled();
  },
);

it("accepts Core's recommended package and location together without a folder decision", async () => {
  await click("Check upstream downloads");
  expect(document.querySelector('[role="combobox"]')).toBeNull();
  await expect.element(page.getByRole("region", { name: "Recommended download" })).toBeVisible();
  await click("Review download");
  expect(pickInstallFolder).not.toHaveBeenCalled();
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(selection, 9);
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("reviews a recommended upstream installer as a download without executing or extracting it", async () => {
  const installer = { ...artifact, name: "game-windows-x64-setup.exe", can_extract: false };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    candidates: [installer],
  });
  await click("Check upstream downloads");
  await expect.element(page.getByRole("region", { name: "Recommended download" })).toBeVisible();
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(
    { ...selection, extract_archive: false },
    9,
  );
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
  expect(desktopApi.registerUserSelectedRuntime).not.toHaveBeenCalled();
});

it("keeps a recommendation beyond eight packages and an explicitly selected alternative visible", async () => {
  const others = Array.from({ length: 9 }, (_, index) => ({
    ...artifact,
    asset_id: 100 + index,
    name: `alternative-${index}.zip`,
  }));
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    candidates: [...others, artifact],
    packages: [
      ...candidates.packages,
      ...others.map((item) => ({
        asset_id: item.asset_id,
        suitability: "suitable",
        reason: "Supported alternative.",
      })),
    ],
  });
  await click("Check upstream downloads");
  await click("Change download options");
  await vi.waitFor(() =>
    expect(
      [...document.querySelectorAll('[role="combobox"]')].some(
        (item) =>
          item.textContent?.includes("Recommended") && item.textContent.includes("game.zip"),
      ),
    ).toBe(true),
  );
  await click("Other downloads — compatibility not confirmed");
  await page.getByRole("combobox", { name: /^Package/ }).click();
  await page.getByRole("option", { name: /alternative-8.zip/ }).click();
  await click("Show recommended packages");
  await vi.waitFor(() =>
    expect(
      [...document.querySelectorAll('[role="combobox"]')].some((item) =>
        item.textContent?.includes("alternative-8.zip"),
      ),
    ).toBe(true),
  );
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(
    { ...selection, asset_id: 108 },
    9,
  );
});

it("retains a deliberate older release and package across refresh", async () => {
  const older = {
    ...artifact,
    release_id: 41,
    asset_id: 8,
    release_tag: "v1.1",
    release_url: `${listing.project_url}/releases/tag/v1.1`,
    name: "game-variant.zip",
  };
  const previous = {
    ...candidates,
    selected_release_id: 41,
    candidates: [older, { ...older, asset_id: 9, name: "other.zip" }],
    recommended_asset_id: 9,
  };
  vi.mocked(desktopApi.catalogDownloadCandidates)
    .mockResolvedValueOnce({
      ...candidates,
      releases: [
        ...candidates.releases,
        { id: 41, tag: "v1.1", preview: false, assets_complete: true },
      ],
    })
    .mockResolvedValue(previous);
  await click("Check upstream downloads");
  await expect
    .element(page.getByRole("link", { name: "Release notes for v1.2" }))
    .toHaveAttribute("href", artifact.release_url);
  await click("Change download options");
  await page.getByRole("combobox", { name: /^Release v/ }).click();
  await page.getByRole("option", { name: /v1.1/ }).click();
  await click("Other downloads — compatibility not confirmed");
  await page.getByRole("combobox", { name: /^Package/ }).click();
  await page.getByRole("option", { name: /game-variant.zip/ }).click();
  await click("Check downloads again");
  expect(desktopApi.catalogDownloadCandidates).toHaveBeenLastCalledWith(
    listing.id,
    9,
    41,
    "stable",
  );
  await expect
    .element(page.getByRole("link", { name: "Release notes for v1.1" }))
    .toHaveAttribute("href", older.release_url);
  await page.getByRole("link", { name: "Release notes for v1.1" }).click();
  expect(desktopApi.openCatalogDownloadReleaseNotes).toHaveBeenCalledExactlyOnceWith(
    listing.id,
    older.release_id,
    older.asset_id,
    older.release_url,
    9,
  );
  expect(document.querySelector(`a[href="${artifact.release_url}"]`)).toBeNull();
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(
    { ...selection, release_id: 41, asset_id: 8 },
    9,
  );
});

it("lists a held release as unavailable with the player explanation and never chooses it", async () => {
  const hold = {
    extent: "releases" as const,
    offer_withheld: false,
    reason: "no-useful-route" as const,
    explanation:
      "This CPS-2 Recomp test build needs an existing copy. Choose a full collection release for a new setup.",
    tracking_issue: 7385,
  };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    releases: [
      { id: 43, tag: "test-2026-11-28-windows", preview: true, assets_complete: false, hold },
      ...candidates.releases,
    ],
  });
  await click("Check upstream downloads");
  await click("Change download options");
  const picker = page.getByRole("combobox", { name: /^Release v1.2/ });
  await expect
    .element(picker)
    .toHaveAccessibleDescription(
      "Portcove can’t download versions marked Unavailable. These packages don’t provide a usable copy of this game.",
    );
  // The authored note and tracking issue stay in Technical details.
  const details = [...document.querySelectorAll("[data-download-hold-details]")];
  expect(details.map((node) => node.textContent)).toEqual([
    `Technical details${hold.explanation}Tracking issue #7385`,
  ]);
  const calls = vi.mocked(desktopApi.catalogDownloadCandidates).mock.calls.length;
  await picker.click();
  const held = page.getByRole("option", { name: "test-2026-11-28-windows · Unavailable" });
  await expect.element(held).toHaveAttribute("aria-disabled", "true");
  await userEvent.keyboard("{ArrowUp}");
  await expect.element(held).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  await userEvent.keyboard("{Escape}");
  await expect.element(picker).toHaveFocus();
  await expect.element(page.getByRole("combobox", { name: /^Release v1.2/ })).toBeVisible();
  expect(vi.mocked(desktopApi.catalogDownloadCandidates).mock.calls).toHaveLength(calls);
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeEnabled();
});

it("requires a new choice when an explicitly selected package disappears", async () => {
  await click("Check upstream downloads");
  // Selecting a listed file is a deliberate preference even if it was recommended.
  const alternative = { ...artifact, asset_id: 8, name: "variant.zip" };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    candidates: [artifact, alternative],
  });
  await click("Check downloads again");
  await click("Change download options");
  await click("Other downloads — compatibility not confirmed");
  await page.getByRole("combobox", { name: /^Package/ }).click();
  await page.getByRole("option", { name: /variant.zip/ }).click();
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(candidates);
  await click("Check downloads again");
  expect(document.body.textContent).toContain("Your selected package is no longer available");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeDisabled();
});

it("passes independently decoded GitLab references through review and explicit download", async () => {
  const release = { provider: "gitlab" as const, project_id: 42, tag: "v1/日本" };
  const asset = { ...release, link_id: 7, file_id: 17 };
  const selected = { ...selection, release_id: release, asset_id: asset };
  const file = {
    ...artifact,
    release_id: release,
    asset_id: asset,
    release_tag: release.tag,
    sha256: "b".repeat(64),
  };
  const checked = { ...preview, request: selected, artifact: file };
  const offered: CatalogDownloadCandidates = {
    ...candidates,
    releases: [{ id: release, tag: release.tag, preview: false, assets_complete: true }],
    selected_release_id: release,
    recommended_asset_id: asset,
    candidates: [file],
    packages: [{ asset_id: asset, suitability: "suitable", reason: "Reviewed package." }],
  };
  // Independent objects model separate decoded IPC replies, without shared identity.
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(structuredClone(offered));
  vi.mocked(desktopApi.previewCatalogDownload).mockResolvedValue(structuredClone(checked));
  vi.mocked(desktopApi.downloadCatalogPackage).mockResolvedValue({
    ...saved,
    artifact: file,
    format_version: 2,
  });
  await click("Check upstream downloads");
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(selected, 9);
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
  await click("Download");
  expect(desktopApi.downloadCatalogPackage).toHaveBeenCalledExactlyOnceWith(
    selected,
    checked.preview_sha256,
    9,
    reportEvent,
  );
  expect(desktopApi.registerUserSelectedRuntime).not.toHaveBeenCalled();
});

it("requires fresh review when a GitLab link is reuploaded as a different registry file", async () => {
  const release = { provider: "gitlab" as const, project_id: 42, tag: "v1" };
  const asset = { ...release, link_id: 7, file_id: 17 };
  const alternative = { ...release, link_id: 8, file_id: 19 };
  const response = {
    ...candidates,
    releases: [{ id: release, tag: release.tag, preview: false, assets_complete: true }],
    selected_release_id: release,
    recommended_asset_id: alternative,
    candidates: [
      { ...artifact, release_id: release, asset_id: asset, release_tag: release.tag },
      {
        ...artifact,
        name: "alternative.zip",
        release_id: release,
        asset_id: alternative,
        release_tag: release.tag,
      },
    ],
    packages: [asset, alternative].map((asset_id) => ({
      asset_id,
      suitability: "suitable" as const,
      reason: "Reviewed package.",
    })),
  };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(response);
  await click("Check upstream downloads");
  await click("Change download options");
  await page.getByRole("combobox", { name: /^Package/ }).click();
  await page.getByRole("option", { name: /game.zip/ }).click();
  const reuploaded = { ...asset, file_id: 18 };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...response,
    candidates: [
      { ...artifact, release_id: release, asset_id: reuploaded, release_tag: release.tag },
      response.candidates[1]!,
    ],
    packages: [{ ...response.packages[0]!, asset_id: reuploaded }, response.packages[1]!],
  });
  await click("Check downloads again");
  expect(document.body.textContent).toContain("Your selected package is no longer available");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeDisabled();
  expect(desktopApi.previewCatalogDownload).not.toHaveBeenCalled();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("suggests Core's native target and preserves a manual installation outside the download folder", async () => {
  const executable = `${saved.path}/bin/Harbor.exe`;
  vi.mocked(desktopApi.discoverSetupLaunchTargets).mockResolvedValue({
    port_id: listing.id,
    pending_id: saved.id,
    complete: true,
    entries_checked: 4,
    candidates: [
      {
        executable,
        working_directory: `${saved.path}/bin`,
        supporting_program: false,
        reason: "Native game application.",
      },
    ],
    recommended_executable: executable,
    explanation: "Confirm the game or upstream launcher.",
  });
  await root.rerender(
    <SelfServiceSetup
      entry={{ ...entry, pendingSetup: saved }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  await expect
    .element(page.getByRole("button", { name: "Finish adding game", exact: true }))
    .toBeVisible();
  expect(document.querySelector('input[aria-label="Start in folder"]')).toBeNull();
  expect(document.body.textContent).not.toContain("Continue setup");
  expect(desktopApi.discoverSetupLaunchTargets).toHaveBeenCalledExactlyOnceWith(
    listing.id,
    saved.id,
    9,
  );
  vi.mocked(pickHostToolExecutable).mockResolvedValue("C:/Games/Harbor/Harbor.exe");
  await click("Change launch details");
  await click("Choose game executable…");
  expect(document.body.textContent).toContain("Game program: C:/Games/Harbor/Harbor.exe");
  expect(
    document.querySelector<HTMLInputElement>('input[aria-label="Start in folder"]')?.value,
  ).toBe("C:/Games/Harbor");
  await click("Refresh launch suggestions");
  expect(document.body.textContent).toContain("Game program: C:/Games/Harbor/Harbor.exe");
  const launchTarget = page.getByRole("combobox", {
    name: "Launch target Selected game program",
    exact: true,
  });
  await expect.element(launchTarget).toBeVisible();
  await launchTarget.click();
  await expect
    .element(page.getByRole("option", { name: "Selected game program", exact: true }))
    .toHaveAttribute("aria-selected", "true");
  await expect.element(page.getByRole("option", { name: executable, exact: true })).toBeVisible();
  await captureRenderedState("external-selected-manual-launch-target");
  await userEvent.keyboard("{Escape}");
  await expect.element(launchTarget).toHaveFocus();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("discards a late launch suggestion when the selected game or library changes", async () => {
  const scan = deferred<Awaited<ReturnType<typeof desktopApi.discoverSetupLaunchTargets>>>();
  vi.mocked(desktopApi.discoverSetupLaunchTargets).mockReturnValueOnce(scan.promise);
  await root.rerender(
    <SelfServiceSetup
      key="old"
      entry={{ ...entry, pendingSetup: saved }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  await root.rerender(
    <SelfServiceSetup
      key="new"
      entry={{ ...entry, id: "other" }}
      status={status}
      generation={10}
      perform={perform}
      onChanged={changed}
    />,
  );
  await act(async () =>
    scan.resolve({
      port_id: listing.id,
      pending_id: saved.id,
      candidates: [
        {
          executable: "C:/stale.exe",
          working_directory: "C:/",
          supporting_program: false,
          reason: "old",
        },
      ],
      recommended_executable: "C:/stale.exe",
      complete: true,
      entries_checked: 1,
      explanation: "old context",
    }),
  );
  expect(document.body.textContent).not.toContain("stale.exe");
  expect(document.body.textContent).not.toContain("old context");
});

it("keeps long package names, keyboard review and narrow layouts usable", async () => {
  const long = { ...artifact, name: `Harbor-${"portable-build-".repeat(8)}windows-x64.zip` };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    candidates: [long],
  });
  await page.viewport(1280, 800);
  await root.rerender(
    <ListingDetailPanel
      entry={entry}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
      close={vi.fn()}
    />,
  );
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeEnabled();
  const wideCapture = await page.screenshot({
    element: page.getByRole("region", { name: "Download from upstream" }),
    path: "../../../../work/installation-rendered/recommendation-wide.png",
  });
  expect(wideCapture.replaceAll("\\", "/")).toMatch(
    /(?:^|\/)work\/installation-rendered\/recommendation-wide\.png$/,
  );
  await page.viewport(360, 740);
  expect(document.documentElement.scrollWidth).toBeLessThanOrEqual(window.innerWidth);
  const narrowCapture = await page.screenshot({
    element: page.getByRole("region", { name: "Download from upstream" }),
    path: "../../../../work/installation-rendered/recommendation-narrow.png",
  });
  expect(narrowCapture.replaceAll("\\", "/")).toMatch(
    /(?:^|\/)work\/installation-rendered\/recommendation-narrow\.png$/,
  );
  await click("Review download");
  await expect.element(page.getByRole("button", { name: "Cancel", exact: true })).toHaveFocus();
  const reviewCapture = await page.screenshot({
    element: page.getByRole("dialog"),
    path: "../../../../work/installation-rendered/review-narrow.png",
  });
  expect(reviewCapture.replaceAll("\\", "/")).toMatch(
    /(?:^|\/)work\/installation-rendered\/review-narrow\.png$/,
  );
  await userEvent.keyboard("{Escape}");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toHaveFocus();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("shows Core's refusal and does not turn observed assets into download permission", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    allowed: false,
    reason: "This project has no supported direct download route.",
  });
  expect(desktopApi.catalogDownloadCandidates).not.toHaveBeenCalled();
  await click("Check upstream downloads");
  expect(document.body.textContent).toContain(
    "This project has no supported direct download route.",
  );
  expect(document.body.textContent).not.toContain("Review download");
  expect(pickInstallFolder).not.toHaveBeenCalled();
  expect(desktopApi.previewCatalogDownload).not.toHaveBeenCalled();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it.each(["loading", "loaded"] as const)(
  "keeps %s listing downloads through all four production detail tabs",
  async (phase) => {
    const initial = deferred<CatalogDownloadCandidates>();
    vi.mocked(desktopApi.catalogDownloadCandidates).mockReturnValueOnce(initial.promise);
    await root.rerender(
      <ListingDetailPanel
        entry={entry}
        status={status}
        generation={9}
        perform={perform}
        onChanged={changed}
        close={vi.fn()}
      />,
    );
    await vi.waitFor(() => expect(desktopApi.catalogDownloadCandidates).toHaveBeenCalledTimes(1));
    await expect
      .element(page.getByRole("button", { name: "Checking upstream downloads…", exact: true }))
      .toBeDisabled();
    if (phase === "loaded") await act(async () => initial.resolve(candidates));
    const phaseControl = page.getByRole("button", {
      name: phase === "loaded" ? "Review download" : "Checking upstream downloads…",
      exact: true,
    });
    await vi.waitFor(() =>
      expect(phaseControl.element().matches(":disabled")).toBe(phase === "loading"),
    );
    if (phase === "loaded") await page.getByRole("tab", { name: "Overview", exact: true }).click();
    await click("Set up game");
    await expect
      .element(page.getByRole("region", { name: "Set up and launch", exact: true }))
      .toHaveFocus();
    if (phase === "loading") await act(async () => initial.resolve(candidates));
    await vi.waitFor(() =>
      expect(desktopApi.catalogDownloadCandidates).toHaveBeenCalledExactlyOnceWith(
        entry.id,
        9,
        undefined,
        "stable",
      ),
    );
    await click("Change download options");
    await click("Change download folder…");
    await page.getByRole("tab", { name: "Saves & backups", exact: true }).click();
    await expect
      .element(page.getByRole("button", { name: "Back up now", exact: true }))
      .not.toBeInTheDocument();
    await page.getByRole("tab", { name: "Versions & updates", exact: true }).click();
    await expect
      .element(page.getByRole("button", { name: "Check for updates", exact: true }))
      .not.toBeInTheDocument();
    await page.getByRole("tab", { name: "Overview", exact: true }).click();
    await expect.element(page.getByText(listing.summary, { exact: true })).toBeVisible();
    await page.getByRole("tab", { name: "Game files", exact: true }).click();
    await click("Review download");
    expect(desktopApi.catalogDownloadCandidates).toHaveBeenCalledExactlyOnceWith(
      entry.id,
      9,
      undefined,
      "stable",
    );
    expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(selection, 9);
    expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
  },
);

it("reveals pending setup through the header without restarting the download", async () => {
  await root.rerender(
    <ListingDetailPanel
      entry={{ ...entry, pendingSetup: saved }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
      close={vi.fn()}
    />,
  );
  await page.getByRole("button", { name: "Continue setup", exact: true }).first().click();
  await expect
    .element(page.getByRole("heading", { name: "Launch details", exact: true }))
    .toBeVisible();
  await page.getByRole("tab", { name: "Versions & updates", exact: true }).click();
  await page.getByRole("tab", { name: "Game files", exact: true }).click();
  await expect
    .element(page.getByRole("heading", { name: "Launch details", exact: true }))
    .toBeVisible();
  expect(desktopApi.catalogDownloadCandidates).not.toHaveBeenCalled();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("requires a package choice for ambiguous builds while retaining the default folder", async () => {
  const second = { ...artifact, asset_id: 8, name: "other-system.zip" };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    candidates: [artifact, second],
    recommended_asset_id: null,
    packages: [
      ...candidates.packages,
      { asset_id: 8, suitability: "suitable", reason: "Another plausible build." },
    ],
  });
  await click("Check upstream downloads");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeDisabled();
  await click("Change download options");
  await click("Change download folder…");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeDisabled();
  await page.getByRole("combobox", { name: /^Package/ }).click();
  await page.getByRole("option", { name: /other-system\.zip/ }).click();
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(
    { ...selection, asset_id: 8 },
    9,
  );
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("uses selected-release evidence even when older history is unchecked", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    coverage: { ...candidates.coverage!, release_history_complete: false },
    reason: "Older downloads may be available upstream.",
  });
  await click("Check upstream downloads");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeEnabled();
  expect(pickInstallFolder).not.toHaveBeenCalled();
  expect(document.body.textContent).toContain("Older downloads may be available upstream.");
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(selection, 9);
});
it("requires a package choice when selected asset coverage is insufficient", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    recommended_asset_id: null,
    coverage: { ...candidates.coverage!, candidates_complete: false },
    reason: "More downloads may be available upstream.",
  });
  await click("Check upstream downloads");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeDisabled();
  await page.getByRole("combobox", { name: /^Package/ }).click();
  await page.getByRole("option", { name: /game\.zip/ }).click();
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(selection, 9);
});

it("lists older releases on request when the release history continues", async () => {
  const partial = {
    ...candidates,
    recommended_asset_id: null,
    coverage: { ...candidates.coverage!, release_history_complete: false },
  };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(partial);
  await click("Check upstream downloads");
  await expect.element(page.getByRole("button", { name: "Show older releases" })).toBeVisible();
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...partial,
    coverage: { ...partial.coverage, release_limit: 35, release_history_complete: true },
  });
  await click("Show older releases");
  expect(desktopApi.catalogDownloadCandidates).toHaveBeenLastCalledWith(
    expect.any(String),
    expect.any(Number),
    partial.selected_release_id,
    expect.any(String),
    35,
  );
  await expect
    .element(page.getByRole("button", { name: "Show older releases" }))
    .not.toBeInTheDocument();
});

it("keeps empty partial-search guidance distinct from unavailable upstream packages", async () => {
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    allowed: false,
    candidates: [],
    coverage: { ...candidates.coverage!, release_history_complete: false },
    reason:
      "No release assets were found in the recent releases checked here. Older downloads may be available upstream.",
  });
  await click("Check upstream downloads");
  expect(document.body.textContent).toContain("in the recent releases checked here");
  expect(document.body.textContent).toContain("Older downloads may be available upstream");
  expect(document.body.textContent).not.toContain("Review download");
  await expect.element(page.getByRole("link", { name: "View upstream releases" })).toBeVisible();
});

it("reviews the exact file and destination, then hands an unexecuted installer to the operation owner", async () => {
  const installer = { ...artifact, name: "setup.exe", can_extract: false };
  const installerRequest = { ...selection, extract_archive: false };
  const checked = { ...preview, artifact: installer, request: installerRequest };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    candidates: [installer],
  });
  vi.mocked(desktopApi.previewCatalogDownload).mockResolvedValue(checked);
  const transfer = deferred<PendingSetupRecord>();
  vi.mocked(desktopApi.downloadCatalogPackage).mockReturnValue(transfer.promise);
  const launch = vi.spyOn(desktopApi, "launch");
  await chooseSingleDownload();
  expect(pickInstallFolder).toHaveBeenCalledExactlyOnceWith(candidates.default_destination_parent);
  expect(desktopApi.previewCatalogDownload).toHaveBeenCalledExactlyOnceWith(installerRequest, 9);
  expect(document.body.textContent).toContain(preview.destination_path);
  expect(document.body.textContent).toContain("will not run setup automatically");
  expect(document.body.textContent).toContain("Not supplied. Portcove will record a SHA-256");
  expect(document.querySelector('[role="checkbox"]')).toBeNull();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
  await click("Download");
  expect(desktopApi.downloadCatalogPackage).toHaveBeenCalledExactlyOnceWith(
    installerRequest,
    checked.preview_sha256,
    9,
    reportEvent,
  );
  expect(performCalls.mock.calls[0]?.[1]?.context).toMatchObject({
    target: { kind: "port", id: listing.id },
    libraryGeneration: 9,
    exclusionScope: "target",
  });
  expect(document.querySelector('[data-slot="dialog-content"]')).toBeNull();
  await act(async () => {
    transfer.resolve({ ...saved, artifact: installer });
  });
  expect(launch).not.toHaveBeenCalled();
  expect(desktopApi.openPendingSetupFolder).not.toHaveBeenCalled();
  expect(desktopApi.forgetPendingSetup).not.toHaveBeenCalled();
});

it("keeps folder cancellation and closing a review free of mutations", async () => {
  vi.mocked(pickInstallFolder).mockResolvedValueOnce(null);
  await click("Check upstream downloads");
  await click("Change download options");
  await click("Change download folder…");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeEnabled();
  expect(document.querySelector('[role="alert"]')).toBeNull();
  await click("Change download folder…");
  await click("Review download");
  await click("Cancel");
  expect(document.querySelector('[data-slot="dialog-content"]')).toBeNull();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("discards lookup and native picker results from an earlier game or library", async () => {
  const lookup = deferred<CatalogDownloadCandidates>();
  vi.mocked(desktopApi.catalogDownloadCandidates).mockReturnValueOnce(lookup.promise);
  await click("Check upstream downloads");
  await root.rerender(
    <CatalogDownloadControl
      entry={{ ...entry, id: "another" }}
      generation={10}
      busy={false}
      perform={perform}
    />,
  );
  await act(async () => {
    lookup.resolve(candidates);
  });
  expect(document.body.textContent).not.toContain(artifact.name);
  await root.rerender(
    <CatalogDownloadControl entry={entry} generation={11} busy={false} perform={perform} />,
  );
  await click("Check upstream downloads");
  const picker = deferred<string | null>();
  vi.mocked(pickInstallFolder).mockReturnValueOnce(picker.promise);
  await click("Change download options");
  await click("Change download folder…");
  await root.rerender(
    <CatalogDownloadControl entry={entry} generation={12} busy={false} perform={perform} />,
  );
  await act(async () => {
    picker.resolve("/stale-folder");
  });
  await click("Check upstream downloads");
  expect(document.body.textContent).not.toContain("/stale-folder");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeEnabled();
});

it("resumes durable downloads and binds folder/reminder operations to the exact saved ID", async () => {
  await root.rerender(
    <SelfServiceSetup
      entry={{ ...entry, pendingSetup: saved }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  expect(desktopApi.catalogDownloadCandidates).not.toHaveBeenCalled();
  expect(document.body.textContent).not.toContain("Continue setup");
  const directory = document.querySelector('input[value="/home/player/Games/new-project-v1.2"]');
  expect(directory).not.toBeNull();
  await click("Open download folder");
  expect(desktopApi.openPendingSetupFolder).toHaveBeenCalledExactlyOnceWith(
    listing.id,
    saved.id,
    9,
  );
  await click("Remove setup reminder…");
  expect(document.body.textContent).toContain("all files inside it stay where they are");
  expect(desktopApi.forgetPendingSetup).not.toHaveBeenCalled();
  await click("Cancel");
  await click("Remove setup reminder…");
  await click("Remove setup entry");
  expect(desktopApi.forgetPendingSetup).toHaveBeenCalledExactlyOnceWith(listing.id, saved.id, 9);
});

it("counts a pending listing under Needs attention beside a ready registration without offering Play for the download", async () => {
  const readyListing = { ...listing, id: "ready-project", name: "Ready Project" };
  const readyStatus: PortStatus = {
    ...portStatus(),
    port_id: readyListing.id,
    external_runtime: {
      id: "registered-runtime",
      port_id: readyListing.id,
      platform: "linux-x86-64",
      path: "/home/player/Ready",
      executable: "/home/player/Ready/game",
      user_selected: { arguments: [] },
      archive_sha256: "",
      immutable_tree_sha256: "",
      version: "user-managed",
      registered_at: 1,
    },
    readiness: { launchable: true, pending_setup: false, blockers: [] },
  };
  const members = catalogEntries(
    undefined,
    { format_version: 1, listings: [listing, readyListing] },
    [
      listingStatus,
      {
        port_id: readyListing.id,
        status: readyStatus,
        actions: [{ action: "launch", allowed: true }],
      },
    ],
    [saved],
  );
  const statuses = new Map([
    [listing.id, status],
    [readyListing.id, readyStatus],
  ]);
  const launch = vi.fn();
  const select = vi.fn();
  function PendingLibrary() {
    const [selectedReadiness, setSelectedReadiness] = useState("all");
    return (
      <PortBrowser
        view="library"
        ports={filterPorts(
          members,
          statuses,
          "library",
          selectedReadiness as "all" | "ready" | "setup",
          "",
        )}
        libraryFilterCandidates={members}
        queryContext={{ library: { id: "/fixture/library", statuses } }}
        libraryReadiness={selectedReadiness}
        setLibraryReadiness={setSelectedReadiness}
        statuses={statuses}
        libraryCount={summarizeLibrary(members, statuses).installed}
        overview={summarizeLibrary(members, statuses)}
        filter="all"
        setFilter={() => {}}
        onSelect={select}
        onContinue={launch}
        loading={false}
      />
    );
  }
  await root.rerender(<PendingLibrary />);
  await openAdvancedFilters();
  const readiness = page.getByRole("combobox", { name: /^Readiness / });
  await expect.element(readiness).toHaveAccessibleName("Readiness All (2)");
  await expect.element(page.getByRole("button", { name: /^Play: / })).toBeVisible();
  await readiness.click();
  await expect
    .element(page.getByRole("option", { name: "Ready to play (1)", exact: true }))
    .toBeVisible();
  await page.getByRole("option", { name: "Needs attention (1)", exact: true }).click();
  await expect.element(readiness).toHaveAccessibleName("Readiness Needs attention (1)");
  expect(document.body.textContent).toContain("Downloaded · setup needed");
  expect(document.body.textContent).not.toContain(readyListing.name);
  await expect.element(page.getByRole("button", { name: /^Play: / })).not.toBeInTheDocument();
  await click("Continue setup");
  expect(select.mock.calls[0]?.[0]).toBe(listing.id);
  expect(launch).not.toHaveBeenCalled();
  expect(desktopApi.catalogDownloadCandidates).not.toHaveBeenCalled();
});

it("uses the downloaded package’s release and retained setup guide when the directory changes", async () => {
  const retained = {
    ...listing,
    setup_url: `${listing.project_url}/wiki/Original-setup`,
    manual_setup: {
      steps: [{ title: "Prepare the archive", instruction: "Use the companion data folder." }],
      warnings: [],
      help_url: `${listing.project_url}/blob/v1.2/guide.md`,
    },
  };
  const current = {
    ...listing,
    setup_url: `${listing.project_url}/wiki/New-installer`,
    manual_setup: {
      steps: [{ title: "New installer", instruction: "Follow the new setup wizard." }],
      warnings: [],
    },
  };
  const [resumed] = catalogEntries(
    undefined,
    { format_version: 1, listings: [current] },
    [listingStatus],
    [{ ...saved, listing: retained }],
  );
  await root.rerender(
    <ListingDetailPanel
      entry={resumed!}
      status={status}
      close={vi.fn()}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  await page.getByRole("tab", { name: "Game files", exact: true }).click();
  await expect
    .element(page.getByRole("link", { name: "Release notes for v1.2" }))
    .toHaveAttribute("href", artifact.release_url);
  expect(document.body.textContent).toContain("Use the companion data folder.");
  expect(document.body.textContent).not.toContain("Follow the new setup wizard.");
  expect(document.querySelector(`a[href="${retained.setup_url}"]`)).toBeTruthy();
  expect(document.querySelector(`a[href="${current.setup_url}"]`)).toBeNull();
  await page.getByRole("link", { name: "Release notes for v1.2" }).click();
  await page
    .getByRole("region", { name: "Upstream setup instructions" })
    .getByRole("link", { name: "Detailed preparation guide" })
    .click();
  await page
    .getByRole("region", { name: "Your existing installation" })
    .getByRole("link", { name: "Detailed preparation guide" })
    .click();
  await page.getByRole("link", { name: "Setup guide on the project’s website" }).click();
  expect(desktopApi.openPendingSetupResource).toHaveBeenCalledTimes(4);
  expect(desktopApi.openPendingSetupResource).toHaveBeenNthCalledWith(
    1,
    listing.id,
    saved.id,
    artifact.release_url,
    9,
  );
  expect(desktopApi.openPendingSetupResource).toHaveBeenNthCalledWith(
    2,
    listing.id,
    saved.id,
    retained.manual_setup.help_url,
    9,
  );
  expect(desktopApi.openPendingSetupResource).toHaveBeenNthCalledWith(
    3,
    listing.id,
    saved.id,
    retained.manual_setup.help_url,
    9,
  );
  expect(desktopApi.openPendingSetupResource).toHaveBeenNthCalledWith(
    4,
    listing.id,
    saved.id,
    retained.setup_url,
    9,
  );
  expect(desktopApi.catalogDownloadCandidates).not.toHaveBeenCalled();
});

it("presents interrupted downloads as recovery and never as launchable or ready setup", async () => {
  const attention = {
    ...saved,
    id: "setup-recovery",
    state: "attention-required" as const,
    reason: "The downloaded archive is incomplete.",
  };
  await root.rerender(
    <SelfServiceSetup
      entry={{ ...entry, pendingSetup: attention }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  expect(document.body.textContent).toContain(attention.reason);
  expect(
    [...document.querySelectorAll("button")].some((button) =>
      ["Play", "Continue setup", "Choose game executable…"].includes(
        button.textContent?.trim() ?? "",
      ),
    ),
  ).toBe(false);
  await click("Open download folder");
  expect(desktopApi.openPendingSetupFolder).toHaveBeenCalledExactlyOnceWith(
    listing.id,
    attention.id,
    9,
  );
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
  expect(desktopApi.forgetPendingSetup).not.toHaveBeenCalled();
});

it("forgets a saved release that Core now holds and uses the current recommendation", async () => {
  const older = {
    ...artifact,
    release_id: 41,
    asset_id: 8,
    release_tag: "v1.1",
    name: "older.zip",
  };
  const hold = {
    extent: "releases" as const,
    offer_withheld: false,
    reason: "no-useful-route" as const,
    explanation: "This test build needs an existing copy.",
    tracking_issue: 7385,
  };
  const libraryRoot = "E:/held-release-preference-test";
  for (const key of Object.keys(localStorage))
    if (key.includes("held-release-preference-test")) localStorage.removeItem(key);
  const listed = [
    ...candidates.releases,
    { id: 41, tag: "v1.1", preview: false, assets_complete: true },
  ];
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    releases: listed,
  });
  await root.rerender(
    <CatalogDownloadControl
      entry={entry}
      generation={9}
      libraryRoot={libraryRoot}
      busy={false}
      perform={perform}
    />,
  );
  await click("Check upstream downloads");
  await click("Change download options");
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    selected_release_id: 41,
    recommended_asset_id: 8,
    releases: listed,
    candidates: [older],
    packages: [{ asset_id: 8, suitability: "suitable", reason: "Native archive" }],
  });
  await page.getByRole("combobox", { name: /^Release v/ }).click();
  await page.getByRole("option", { name: /v1.1/ }).click();
  // The saved release is now held: an explicit lookup returns it unavailable.
  vi.mocked(desktopApi.catalogDownloadCandidates).mockImplementation(
    async (_port, _generation, release) =>
      release === undefined
        ? {
            ...candidates,
            releases: [
              ...candidates.releases,
              { id: 41, tag: "v1.1", preview: false, assets_complete: false, hold },
            ],
          }
        : {
            ...candidates,
            selected_release_id: 41,
            recommended_asset_id: null,
            releases: [{ id: 41, tag: "v1.1", preview: false, assets_complete: true, hold }],
            candidates: [],
            packages: [],
          },
  );
  await root.rerender(
    <CatalogDownloadControl
      autoCheck
      entry={entry}
      generation={10}
      libraryRoot={libraryRoot}
      busy={false}
      perform={perform}
    />,
  );
  await vi.waitFor(() =>
    expect(desktopApi.catalogDownloadCandidates).toHaveBeenLastCalledWith(
      entry.id,
      10,
      undefined,
      "stable",
    ),
  );
  expect(desktopApi.catalogDownloadCandidates).toHaveBeenCalledWith(entry.id, 10, 41, "stable");
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeEnabled();
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenLastCalledWith(
    { ...selection, destination_parent: candidates.default_destination_parent },
    10,
  );
  await click("Cancel");
  // The preference was forgotten, so the next visit asks for the recommendation.
  vi.mocked(desktopApi.catalogDownloadCandidates).mockClear();
  await root.rerender(
    <CatalogDownloadControl
      autoCheck
      entry={entry}
      generation={11}
      libraryRoot={libraryRoot}
      busy={false}
      perform={perform}
    />,
  );
  await vi.waitFor(() =>
    expect(desktopApi.catalogDownloadCandidates).toHaveBeenCalledExactlyOnceWith(
      entry.id,
      11,
      undefined,
      "stable",
    ),
  );
});

it("restores deliberate download inputs after remount and isolates another library", async () => {
  const older = {
    ...artifact,
    release_id: 41,
    asset_id: 8,
    release_tag: "v1.1",
    name: "older.zip",
  };
  const previous = {
    ...candidates,
    selected_release_id: 41,
    recommended_asset_id: 8,
    releases: [{ id: 41, tag: "v1.1", preview: false, assets_complete: true }],
    candidates: [older],
    packages: [{ asset_id: 8, suitability: "suitable", reason: "Native archive" }],
  };
  const libraryRoot = "E:/remember-download-test";
  for (const key of Object.keys(localStorage))
    if (key.includes("remember-download-test")) localStorage.removeItem(key);
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    releases: [...candidates.releases, ...previous.releases],
  });
  await root.rerender(
    <CatalogDownloadControl
      entry={entry}
      generation={9}
      libraryRoot={libraryRoot}
      busy={false}
      perform={perform}
    />,
  );
  await click("Check upstream downloads");
  await click("Change download options");
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(previous);
  await page.getByRole("combobox", { name: /^Release v/ }).click();
  await page.getByRole("option", { name: /v1.1/ }).click();
  await page.getByRole("combobox", { name: /^Package/ }).click();
  await page.getByRole("option", { name: /older.zip/ }).click();
  vi.mocked(pickInstallFolder).mockResolvedValue("E:/Personal games");
  await click("Change download folder…");
  await root.rerender(
    <CatalogDownloadControl
      autoCheck
      entry={entry}
      generation={10}
      libraryRoot={libraryRoot}
      busy={false}
      perform={perform}
    />,
  );
  await vi.waitFor(() =>
    expect(desktopApi.catalogDownloadCandidates).toHaveBeenLastCalledWith(
      entry.id,
      10,
      41,
      "stable",
    ),
  );
  await expect
    .element(page.getByRole("button", { name: "Review download", exact: true }))
    .toBeEnabled();
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenLastCalledWith(
    { ...selection, release_id: 41, asset_id: 8, destination_parent: "E:/Personal games" },
    10,
  );
  await click("Cancel");
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue(candidates);
  await root.rerender(
    <CatalogDownloadControl
      autoCheck
      entry={entry}
      generation={11}
      libraryRoot="E:/another-download-test"
      busy={false}
      perform={perform}
    />,
  );
  await vi.waitFor(() =>
    expect(desktopApi.catalogDownloadCandidates).toHaveBeenLastCalledWith(
      entry.id,
      11,
      undefined,
      "stable",
    ),
  );
  expect(document.body.textContent).not.toContain("E:/Personal games");
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("starts with the reviewed preview channel and retains an explicit stable choice", async () => {
  const recommended = {
    ...entry,
    listing: { ...listing, recommended_download_channel: "beta" as const },
  };
  const libraryRoot = "E:/recommended-preview-choice";
  for (const key of Object.keys(localStorage))
    if (key.includes("recommended-preview-choice")) localStorage.removeItem(key);
  await root.rerender(
    <CatalogDownloadControl
      autoCheck
      entry={recommended}
      libraryRoot={libraryRoot}
      generation={11}
      busy={false}
      perform={perform}
    />,
  );
  await expect.element(page.getByText("game.zip · 2.0 KiB", { exact: true })).toBeVisible();
  expect(desktopApi.catalogDownloadCandidates).toHaveBeenLastCalledWith(
    listing.id,
    11,
    undefined,
    "beta",
  );
  await click("Change download options");
  await page.getByRole("combobox", { name: /^Update channel/ }).click();
  await page.getByRole("option", { name: "Stable", exact: true }).click();
  await expect.element(page.getByText("game.zip · 2.0 KiB", { exact: true })).toBeVisible();
  expect(desktopApi.catalogDownloadCandidates).toHaveBeenLastCalledWith(
    listing.id,
    11,
    undefined,
    "stable",
  );
  await root.rerender(
    <CatalogDownloadControl
      autoCheck
      entry={recommended}
      libraryRoot={libraryRoot}
      generation={12}
      busy={false}
      perform={perform}
    />,
  );
  await expect.element(page.getByText("game.zip · 2.0 KiB", { exact: true })).toBeVisible();
  expect(desktopApi.catalogDownloadCandidates).toHaveBeenLastCalledWith(
    listing.id,
    12,
    undefined,
    "stable",
  );
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("persists an explicit package before any other option is changed", async () => {
  const libraryRoot = "E:/immediate-package-choice";
  for (const key of Object.keys(localStorage))
    if (key.includes("immediate-package-choice")) localStorage.removeItem(key);
  const alternative = { ...artifact, asset_id: 8, name: "alternative.zip" };
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    candidates: [artifact, alternative],
    packages: [
      ...candidates.packages,
      { asset_id: 8, suitability: "suitable", reason: "Alternative" },
    ],
  });
  await root.rerender(
    <CatalogDownloadControl
      entry={entry}
      libraryRoot={libraryRoot}
      generation={9}
      busy={false}
      perform={perform}
    />,
  );
  await click("Check upstream downloads");
  await click("Change download options");
  await page.getByRole("combobox", { name: /^Package/ }).click();
  await page.getByRole("option", { name: /alternative.zip/ }).click();
  await root.rerender(
    <CatalogDownloadControl
      autoCheck
      entry={entry}
      libraryRoot={libraryRoot}
      generation={10}
      busy={false}
      perform={perform}
    />,
  );
  await expect.element(page.getByText("alternative.zip · 2.0 KiB", { exact: true })).toBeVisible();
  await click("Review download");
  expect(desktopApi.previewCatalogDownload).toHaveBeenLastCalledWith(
    { ...selection, asset_id: 8 },
    10,
  );
  expect(pickInstallFolder).not.toHaveBeenCalled();
});

it("invalidates an automatic launch target when refreshed discovery becomes ambiguous", async () => {
  const first = {
    executable: `${saved.path}/game.exe`,
    working_directory: saved.path,
    supporting_program: false,
    reason: "Native game",
  };
  const second = { ...first, executable: `${saved.path}/other-game.exe` };
  vi.mocked(desktopApi.discoverSetupLaunchTargets)
    .mockResolvedValueOnce({
      port_id: entry.id,
      pending_id: saved.id,
      complete: true,
      entries_checked: 1,
      candidates: [first],
      recommended_executable: first.executable,
      explanation: "One game",
    })
    .mockResolvedValue({
      port_id: entry.id,
      pending_id: saved.id,
      complete: true,
      entries_checked: 2,
      candidates: [first, second],
      recommended_executable: null,
      explanation: "Choose between two games",
    });
  await root.rerender(
    <SelfServiceSetup
      entry={{ ...entry, pendingSetup: saved }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  await expect
    .element(page.getByRole("button", { name: "Finish adding game", exact: true }))
    .toBeEnabled();
  await click("Refresh launch suggestions");
  await expect
    .element(page.getByRole("button", { name: "Finish adding game", exact: true }))
    .not.toBeInTheDocument();
  await page.getByRole("combobox", { name: /^Launch target/ }).click();
  await expect
    .element(page.getByRole("option", { name: "Choose a native application…", exact: true }))
    .toBeVisible();
  expect(desktopApi.registerUserSelectedRuntime).not.toHaveBeenCalled();
});

it("retains a manually selected setup target and literal arguments across remount", async () => {
  const libraryRoot = "E:/retained-setup-choice";
  for (const key of Object.keys(localStorage))
    if (key.includes("retained-setup-choice")) localStorage.removeItem(key);
  const executable = "C:/Upstream installed/game.exe";
  vi.mocked(pickHostToolExecutable).mockResolvedValue(executable);
  await root.rerender(
    <SelfServiceSetup
      libraryRoot={libraryRoot}
      entry={{ ...entry, pendingSetup: saved }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  await click("Choose game executable…");
  await click("Change launch details");
  await page
    .getByRole("textbox", { name: "Start in folder", exact: true })
    .fill("C:/Upstream data");
  await page.getByText("Advanced launch options", { exact: true }).click();
  await page
    .getByRole("textbox", {
      name: "Launch options (advanced) (one per line, optional)",
      exact: true,
    })
    .fill("--data\nC:/Original files");
  await root.rerender(
    <SelfServiceSetup
      libraryRoot={libraryRoot}
      entry={{ ...entry, pendingSetup: saved }}
      status={status}
      generation={10}
      perform={perform}
      onChanged={changed}
    />,
  );
  await expect
    .element(page.getByRole("button", { name: "Finish adding game", exact: true }))
    .toBeEnabled();
  expect(desktopApi.previewUserSelectedRuntime).toHaveBeenLastCalledWith(
    entry.id,
    executable,
    "C:/Upstream data",
    ["--data", "C:/Original files"],
    10,
  );
  expect(pickHostToolExecutable).toHaveBeenCalledOnce();
  const launchReview = page.getByText("Game program", { exact: true }).element().closest("dl")!;
  for (const value of [executable, "C:/Upstream data", "--data", "C:/Original files"]) {
    await expect
      .element(page.elementLocator(launchReview).getByText(value, { exact: true }))
      .toBeVisible();
  }
});

it("shows save warnings without promoting an unscoped guide step to a download instruction", async () => {
  const warned = catalogEntries(
    undefined,
    {
      format_version: 6,
      listings: [
        {
          ...listing,
          manual_setup: {
            steps: [{ title: "Set up macOS", instruction: "Open the macOS disk image." }],
            warnings: ["Back up the shared save folder separately."],
            references: [
              { title: "Inspected version", instruction: "Version one used profile/save.bin." },
            ],
          },
        },
      ],
    },
    [],
    [],
  )[0]!;
  await root.rerender(
    <CatalogDownloadControl entry={warned} generation={9} busy={false} perform={perform} />,
  );
  await click("Check upstream downloads");
  await expect.element(page.getByRole("button", { name: "Review download" })).toBeVisible();
  expect(document.body.textContent).not.toContain("Open the macOS disk image.");
  const warning = page.getByText("Back up the shared save folder separately.", { exact: true });
  await expect.element(warning).toBeVisible();
  expect(warning.element().closest("details")).toBeNull();
  expect(warning.element().closest("ol")).toBeNull();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
});

it("uses only explicit listing guidance inside non-owning download and executable selection", async () => {
  const managed: ReturnType<typeof portDefinition> = {
    ...portDefinition(),
    id: listing.id,
    presentation: {
      installation_method: "portable-package",
      saves_and_settings: "portcove-managed",
      source_requirements: [],
      manual_setup: {
        steps: [
          {
            title: "Managed instructions",
            instruction: "MANAGED CONTRACT MUST STAY IN MANAGED DETAILS",
          },
        ],
        warnings: [],
      },
    },
  };
  const listed = {
    ...listing,
    manual_setup: {
      steps: [
        {
          title: "Upstream instructions",
          instruction: "Prepare the external copy using its official guide.",
        },
      ],
      warnings: ["Protect external saves yourself."],
    },
  };
  const status = { ...portStatus(), port_id: listing.id };
  const ownEntry = {
    ...managed,
    definition: managed,
    listing: listed,
    listingStatus: {
      port_id: listing.id,
      status,
      actions: [{ action: "attach-existing" as const, allowed: true }],
    },
  };
  await root.rerender(
    <SelfServiceSetup
      entry={ownEntry}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  await expect
    .element(page.getByRole("button", { name: "Use an existing installation", exact: true }))
    .toBeEnabled();
  await click("Use an existing installation");
  await expect
    .element(page.getByRole("heading", { name: "Use your existing installation" }))
    .toBeVisible();
  expect(document.body.textContent).not.toContain("MANAGED CONTRACT MUST STAY IN MANAGED DETAILS");
  expect(document.body.textContent).toContain(
    "Prepare the external copy using its official guide.",
  );
  expect(managed.presentation?.manual_setup?.steps[0]?.instruction).toBe(
    "MANAGED CONTRACT MUST STAY IN MANAGED DETAILS",
  );
  const withoutGuide: PortListing = { ...listed };
  delete withoutGuide.manual_setup;
  await root.rerender(
    <SelfServiceSetup
      entry={{ ...ownEntry, listing: withoutGuide }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
    />,
  );
  expect(document.body.textContent).not.toContain("MANAGED CONTRACT MUST STAY IN MANAGED DETAILS");
});

it("separates stable update navigation, selected-package notes and historical setup evidence", async () => {
  const historical = `${listing.project_url}/blob/v0.9/README.md`;
  vi.mocked(desktopApi.catalogDownloadCandidates).mockResolvedValue({
    ...candidates,
    upstream_url: `${listing.project_url}/releases/tag/v0.9`,
  });
  await root.rerender(
    <ListingDetailPanel
      entry={{
        ...entry,
        listing: {
          ...listing,
          release_url: `${listing.project_url}/releases/tag/v0.9`,
          setup_url: historical,
        },
      }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
      close={vi.fn()}
    />,
  );
  await expect
    .element(page.getByRole("link", { name: "Upstream releases", exact: true }))
    .toHaveAttribute("href", `${listing.project_url}/releases`);
  await expect
    .element(page.getByRole("link", { name: "Project setup guide", exact: true }))
    .toHaveAttribute("href", historical);
  await expect
    .element(page.getByRole("link", { name: "View upstream releases", exact: true }))
    .toHaveAttribute("href", `${listing.project_url}/releases`);
  await expect
    .element(page.getByRole("link", { name: "Release notes for v1.2", exact: true }))
    .toHaveAttribute("href", artifact.release_url);
});

it("renders accepted GitLab listing observations through the shared descriptive detail", async () => {
  const observedAt = new Date().toISOString();
  const observedListing: PortListing = {
    ...listing,
    project_url: "https://gitlab.com/example/subgroup/game",
    release_url: "https://gitlab.com/example/subgroup/game/-/releases",
    download_asset_hints: { "windows-x86-64": ["windows", "x64"] },
    upstream_observation: {
      provider: "gitlab",
      repository: "example/subgroup/game",
      repository_id: 7,
      status: "complete",
      attempted_at: observedAt,
      observed_at: observedAt,
      fresh_until: new Date(Date.now() + 3600000).toISOString(),
      facts_sha256: "a".repeat(64),
      release_limit: 4,
      releases: [
        {
          id: { provider: "gitlab", project_id: 7, tag: "v1" },
          version: "v1",
          release_url: "https://gitlab.com/example/subgroup/game/-/releases/v1",
          published_at: "2026-10-26T00:00:00Z",
          provider_prerelease: false,
          assets_complete: true,
          assets: [
            {
              id: 21,
              name: "game-windows-x64.zip",
              url: "https://gitlab.com/api/v4/projects/7/packages/generic/game/1/game-windows-x64.zip",
              size: 42,
              sha256: "b".repeat(64),
              platform_hints: ["windows-x86-64"],
            },
          ],
        },
      ],
    },
  };
  await root.rerender(
    <ListingDetailPanel
      entry={{ ...entry, listing: observedListing }}
      status={status}
      generation={9}
      perform={perform}
      onChanged={changed}
      close={vi.fn()}
    />,
  );
  await page.getByRole("tab", { name: "Overview", exact: true }).click();
  const evidence = page.getByRole("region", {
    name: "Project information and checks",
    exact: true,
  });
  await evidence
    .getByText("Project status and compatibility qualifications", { exact: true })
    .click();
  await expect
    .element(evidence.getByText("Package candidates observed", { exact: true }))
    .toBeVisible();
  await evidence.getByText("Release window and package candidates", { exact: true }).click();
  await expect
    .element(evidence.getByRole("link", { name: "v1", exact: true }))
    .toHaveAttribute("href", "https://gitlab.com/example/subgroup/game/-/releases/v1");
  await expect.element(evidence.getByText("game-windows-x64.zip", { exact: false })).toBeVisible();
  expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();

  const observation = observedListing.upstream_observation!;
  const variants: {
    name: string;
    theme: "dark" | "light";
    width: number;
    listing: PortListing;
    label: string;
    observedFirst: boolean;
  }[] = [
    {
      name: "fresh-package",
      theme: "dark",
      width: 1280,
      listing: observedListing,
      label: "Package candidates observed",
      observedFirst: true,
    },
    {
      name: "no-package",
      theme: "light",
      width: 430,
      listing: { ...observedListing, upstream_observation: { ...observation, releases: [] } },
      label: "No package observed in checked releases",
      observedFirst: false,
    },
    {
      name: "stale-package",
      theme: "dark",
      width: 960,
      listing: {
        ...observedListing,
        upstream_observation: {
          ...observation,
          attempted_at: new Date(Date.now() - 7200000).toISOString(),
          observed_at: new Date(Date.now() - 7200000).toISOString(),
          fresh_until: new Date(Date.now() - 3600000).toISOString(),
        },
      },
      label: "Package candidates observed (stale observation)",
      observedFirst: false,
    },
    {
      name: "unavailable-poll",
      theme: "light",
      width: 430,
      listing: {
        ...observedListing,
        upstream_observation: { ...observation, status: "unavailable" },
      },
      label: "Package candidates observed (check unavailable)",
      observedFirst: false,
    },
    {
      name: "reviewed-override",
      theme: "light",
      width: 960,
      listing: {
        ...observedListing,
        availability: "source-only",
        availability_override_reason:
          "Reviewed distribution restriction: use the upstream source instructions for this project.",
      },
      label: "Source only (catalog setting)",
      observedFirst: false,
    },
  ];
  const peerListing: PortListing = { ...listing, id: "unobserved-peer", name: "Unobserved peer" };
  const peer = catalogEntries(
    undefined,
    { format_version: 1, listings: [peerListing] },
    [],
    [],
  )[0]!;
  for (const variant of variants) {
    await page.viewport(variant.width, 800);
    document.documentElement.dataset.theme = variant.theme;
    const selected = { ...entry, listing: variant.listing };
    const statuses = new Map([[entry.id, status]]);
    const ordered = filterPorts([peer, selected], statuses, "catalog", "all", "", "catalog", {
      devicePlatform: "windows-x86-64",
    });
    expect(ordered[0]?.id).toBe(variant.observedFirst ? selected.id : peer.id);
    await root.rerender(
      <PortBrowser
        view="catalog"
        ports={ordered}
        statuses={statuses}
        libraryCount={summarizeLibrary(ordered, statuses).installed}
        overview={summarizeLibrary(ordered, statuses)}
        filter="all"
        setFilter={vi.fn()}
        onSelect={vi.fn()}
        loading={false}
        queryContext={{ devicePlatform: "windows-x86-64" }}
      />,
    );
    const cardSelector = `.discover-game:has([data-detail-game-id="${selected.id}"])`;
    const cards = [...document.querySelectorAll<HTMLElement>("[data-detail-game-id]")];
    expect(cards.map((card) => card.dataset.detailGameId)).toEqual(ordered.map((item) => item.id));
    expect(document.querySelector(cardSelector)?.textContent).toContain(variant.label);
    await prepareCaptureTarget({
      target: cardSelector,
      label: `availability ${variant.name} card`,
      scroll: () => document.querySelector(cardSelector)?.scrollIntoView({ block: "center" }),
      observe: () => observeVisibleTarget(cardSelector, "visual"),
    });
    await captureRenderedState(`availability-${variant.name}-discover`);
    await root.rerender(
      <ListingDetailPanel
        entry={selected}
        status={status}
        generation={9}
        perform={perform}
        onChanged={changed}
        close={vi.fn()}
      />,
    );
    await page.getByRole("tab", { name: "Overview", exact: true }).click();
    const currentEvidence = page.getByRole("region", {
      name: "Project information and checks",
      exact: true,
    });
    await currentEvidence
      .getByText("Project status and compatibility qualifications", { exact: true })
      .click();
    await expect.element(currentEvidence.getByText(variant.label, { exact: true })).toBeVisible();
    const facts = ".detail-evidence > details > .detail-facts";
    await prepareCaptureTarget({
      target: facts,
      label: `availability ${variant.name} detail facts`,
      scroll: () => document.querySelector(facts)?.scrollIntoView({ block: "center" }),
      observe: () => observeVisibleTarget(facts, "visual"),
    });
    await captureRenderedState(`availability-${variant.name}-detail`);
    expect(desktopApi.downloadCatalogPackage).not.toHaveBeenCalled();
  }
}, 30_000);

it("shows the saved-download setup state in the current language with an exact path", async () => {
  const { initializeLocalization } = await import("../localization");
  const localization = initializeLocalization(["en-US"]);
  try {
    await localization.changeLanguage("ar-XB");
    await root.rerender(
      <SelfServiceSetup
        entry={{ ...entry, pendingSetup: saved }}
        status={status}
        generation={9}
        perform={perform}
        onChanged={changed}
      />,
    );
    await expect.element(page.getByRole("region", { name: "الإعداد والتشغيل" })).toBeInTheDocument();
    expect(document.body.textContent).toContain("تم التنزيل · أكمل الإعداد");
    expect(document.body.textContent).toContain("تنزيلك جاهز للإعداد.");
    const paths = [...document.querySelectorAll("code")].map((node) => node.textContent);
    expect(paths).toContain(saved.path);
    expect(document.body.textContent).not.toContain("Downloaded · finish setup");
  } finally {
    await localization.changeLanguage("en");
  }
});
