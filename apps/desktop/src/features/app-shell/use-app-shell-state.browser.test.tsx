import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vite-plus/test";
import { useAppShellState } from "./use-app-shell-state";
import type { BrowsingInputs } from "./use-app-shell-state";

let root: Root;
let host: HTMLDivElement;
let state: ReturnType<typeof useAppShellState>;
let initialInputs: BrowsingInputs | undefined;

function Fixture() {
  state = useAppShellState("library", initialInputs);
  return null;
}

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  initialInputs = undefined;
  host = document.createElement("div");
  root = createRoot(host);
  await act(async () => root.render(createElement(Fixture)));
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

describe("app shell state", () => {
  it("starts with the library and neutral transient inputs", () => {
    expect(state).toMatchObject({
      view: "library",
      filter: "all",
      query: "",
      catalogSort: "name",
      selectedId: undefined,
      sourcePath: "",
      biosPath: "",
      adoptOpen: false,
      adoptPath: "",
    });
  });

  it("isolates structured Catalog selections from Library shortcuts across remounts", async () => {
    await act(async () => state.setFilter("setup"));
    await act(async () => state.setView("catalog"));
    const filter = { version: 1, channels: ["stable", "beta"], platforms: ["windows-x86-64"] };
    await act(async () => state.setFilter(filter));
    initialInputs = state.browsingInputs;
    await act(async () => root.unmount());
    root = createRoot(host);
    await act(async () => root.render(createElement(Fixture)));
    expect(state.libraryReadiness).toBe("setup");
    await act(async () => state.setFilter("ready"));
    await act(async () => state.setView("catalog"));
    expect(state.filter).toEqual(filter);
    expect(state.selectedId).toBeUndefined();
    await act(async () => state.setView("library"));
    expect(state.libraryReadiness).toBe("ready");
  });

  it("retains unsupported legacy restored values as constrained queries", async () => {
    initialInputs = {
      ...state.browsingInputs,
      sections: {
        ...state.browsingInputs.sections,
        catalog: { filter: "retired-channel" as never, query: "" },
      },
    };
    await act(async () => root.unmount());
    root = createRoot(host);
    await act(async () => root.render(createElement(Fixture)));
    await act(async () => state.setView("catalog"));
    expect(state.filter).toEqual({ version: 1, channels: ["retired-channel"] });
  });

  it("preserves independent Library and Catalog browsing inputs", async () => {
    await act(async () => {
      state.setFilter("ready");
      state.setQuery("installed");
      state.setSelectedId("lighthouse");
    });
    expect(state.libraryReadiness).toBe("ready");

    await act(async () =>
      state.setView((current) => (current === "library" ? "catalog" : current)),
    );

    expect(state.view).toBe("catalog");
    expect(state.filter).toBe("all");
    expect(state.query).toBe("");
    expect(state.selectedId).toBeUndefined();

    await act(async () => {
      state.setFilter("beta");
      state.setQuery("discover");
      state.setCatalogSort("installed-first");
      state.setView("library");
    });

    expect(state.view).toBe("library");
    expect(state.libraryReadiness).toBe("ready");
    expect(state.query).toBe("installed");

    await act(async () => state.setView("catalog"));
    expect(state.filter).toBe("beta");
    expect(state.query).toBe("discover");
    expect(state.catalogSort).toBe("installed-first");
  });

  it("keeps independent shell inputs available to their owning surfaces", async () => {
    await act(async () => {
      state.setQuery("lighthouse");
      state.setSelectedId("lighthouse");
      state.setSourcePath("D:/games/source.iso");
      state.setBiosPath("D:/bios/system.bin");
      state.setAdoptOpen(true);
      state.setAdoptPath("D:/existing-port");
    });

    expect(state).toMatchObject({
      query: "lighthouse",
      selectedId: "lighthouse",
      sourcePath: "D:/games/source.iso",
      biosPath: "D:/bios/system.bin",
      adoptOpen: true,
      adoptPath: "D:/existing-port",
    });
  });

  it("restores only browsing inputs after a library generation remount", async () => {
    await act(async () => {
      state.setFilter("ready");
      state.setQuery("my ports");
      state.setSelectedId("old-detail");
      state.setAdoptOpen(true);
      state.setSourcePath("D:/old-source.iso");
      state.setView("catalog");
    });
    await act(async () => {
      state.setFilter("beta");
      state.setQuery("new ports");
      state.setCatalogSort("installed-first");
    });
    initialInputs = state.browsingInputs;
    await act(async () => root.unmount());
    root = createRoot(host);
    await act(async () => root.render(createElement(Fixture)));

    expect(state).toMatchObject({
      view: "library",
      filter: "all",
      libraryReadiness: "ready",
      query: "my ports",
      selectedId: undefined,
      adoptOpen: false,
      sourcePath: "",
    });
    await act(async () => state.setView("catalog"));
    expect(state).toMatchObject({
      filter: "beta",
      query: "new ports",
      catalogSort: "installed-first",
    });
  });
});

it("composes readiness and declared intent in either update order without changing the other section", async () => {
  const filter = { version: 1, platforms: ["linux-x86-64"], channels: ["beta"] };
  await act(async () => {
    state.setLibraryReadiness("ready");
    state.setFilter(filter);
  });
  expect(state).toMatchObject({ libraryReadiness: "ready", filter });
  await act(async () => {
    state.setFilter((current) => ({ ...(current as typeof filter), channels: ["stable"] }));
    state.setLibraryReadiness("setup");
  });
  expect(state).toMatchObject({
    libraryReadiness: "setup",
    filter: { ...filter, channels: ["stable"] },
  });
  await act(async () => state.setView("catalog"));
  expect(state.filter).toBe("all");
  await act(async () => state.setView("library"));
  expect(state.libraryReadiness).toBe("setup");
  expect(state.filter).toEqual({ ...filter, channels: ["stable"] });
});

it("defaults only an unset Library sort to Recently played and retains explicit legacy selections", async () => {
  expect(state.librarySort).toBe("recent");
  expect(state.catalogSort).toBe("name");
  await act(async () =>
    state.setLibrarySort((previous) => (previous === "recent" ? "name" : "catalog")),
  );
  expect(state.librarySort).toBe("name");
  for (const sort of ["catalog", "name", "name-desc"] as const) {
    initialInputs = {
      ...state.browsingInputs,
      sections: {
        ...state.browsingInputs.sections,
        library: { ...state.browsingInputs.sections.library, sort },
      },
    };
    await act(async () => root.unmount());
    root = createRoot(host);
    await act(async () => root.render(createElement(Fixture)));
    expect(state.librarySort).toBe(sort);
    // The saved Discover sort travels independently of the Library selection.
    expect(state.catalogSort).toBe("name");
  }
});

it("defaults only an unset Discover sort to Title A–Z and retains every saved Discover sort", async () => {
  expect(initialInputs).toBeUndefined();
  expect(state.catalogSort).toBe("name");
  for (const catalogSort of ["catalog", "name-desc", "installed-first", "name"] as const) {
    initialInputs = { ...state.browsingInputs, catalogSort };
    await act(async () => root.unmount());
    root = createRoot(host);
    await act(async () => root.render(createElement(Fixture)));
    expect(state.catalogSort).toBe(catalogSort);
    expect(state.browsingInputs.catalogSort).toBe(catalogSort);
  }
});
