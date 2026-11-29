import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vite-plus/test";
import { desktopApi } from "../api";
import { ModArtwork, ModProviderCatalog } from "./ModProviderCatalog";
import { resetProviderArtwork } from "./ProviderArtwork";
import type { ProviderProjectView } from "../types";

// 1x1 transparent PNG.
const png =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
const remote = "https://images.gamebanana.com/img/ss/mods/530-90_a.jpg";

function project(artwork: string | null): ProviderProjectView["project"] {
  return {
    files: [],
    game_id: "1",
    listing: {
      categories: [],
      artwork,
      created_at: null,
      downloads: null,
      likes: null,
      ratings: null,
    },
    name: "Example",
    obsolete: false,
    profile_url: "https://gamebanana.com/mods/1",
    project_id: "1",
    provider: "gamebanana",
    submitter: null,
    unreadable_files: 0,
    updated_at: 1,
    version: null,
  };
}

let root: Root;
let host: HTMLElement;
beforeEach(() => {
  resetProviderArtwork();
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  vi.restoreAllMocks();
});

function images() {
  return [...host.querySelectorAll("img")].map((image) => image.getAttribute("src") ?? "");
}

it("shows a natively fetched thumbnail and never gives the webview the provider URL", async () => {
  const read = vi
    .spyOn(desktopApi, "providerArtworkThumbnail")
    .mockResolvedValue({ asset_sha256: "a".repeat(64), choice_revision: 0, png_base64: png });
  await act(async () => root.render(<ModArtwork project={project(remote)} generation={3} />));
  await vi.waitFor(() => expect(images()).toHaveLength(1));
  expect(read).toHaveBeenCalledExactlyOnceWith("gamebanana", remote, 3);
  expect(images()[0]).toMatch(/^data:image\/png;base64,/);
  expect(host.innerHTML).not.toContain("gamebanana.com");
});

it("requests nothing for an inactive view and keeps the placeholder when downloads are off", async () => {
  const read = vi
    .spyOn(desktopApi, "providerArtworkThumbnail")
    .mockRejectedValue({ code: "not_found", details: { artwork_downloads_off: "true" } });
  await act(async () =>
    root.render(<ModArtwork project={project(remote)} generation={3} active={false} />),
  );
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(read).not.toHaveBeenCalled();
  await act(async () => root.render(<ModArtwork project={project(remote)} generation={3} />));
  await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
  expect(images()).toHaveLength(0);
  expect(host.querySelector("svg")).not.toBeNull();
});

it("does not request a thumbnail that is out of view", async () => {
  const read = vi.spyOn(desktopApi, "providerArtworkThumbnail");
  host.style.display = "none";
  await act(async () => root.render(<ModArtwork project={project(remote)} generation={3} />));
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(read).not.toHaveBeenCalled();
});

it("keeps catalog thumbnail requests scoped to the active view and exact generation", async () => {
  const read = vi
    .spyOn(desktopApi, "providerArtworkThumbnail")
    .mockResolvedValue({ asset_sha256: "a".repeat(64), choice_revision: 0, png_base64: png });
  const catalog = {
    projects: [project(remote)],
    complete: true,
    legacy_game_id: "1",
    observed_at: 1,
    freshness: "fresh" as const,
  };
  const render = (generation: number, active: boolean) =>
    act(async () =>
      root.render(
        <ModProviderCatalog
          catalog={catalog}
          source="gamebanana"
          sources={["gamebanana"]}
          locked={false}
          loading={false}
          failed={false}
          setSource={vi.fn()}
          refresh={vi.fn()}
          providerLabel={() => "GameBanana"}
          openProject={vi.fn(async () => {})}
          generation={generation}
          active={active}
        />,
      ),
    );
  await render(3, true);
  await vi.waitFor(() => expect(images()).toHaveLength(1));
  expect(read).toHaveBeenCalledExactlyOnceWith("gamebanana", remote, 3);

  await render(4, false);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(images()).toEqual([]);
  expect(read).toHaveBeenCalledOnce();

  await render(4, true);
  await vi.waitFor(() => expect(images()).toEqual([`data:image/png;base64,${png}`]));
  expect(read.mock.calls).toEqual([
    ["gamebanana", remote, 3],
    ["gamebanana", remote, 4],
  ]);
});
