import { expect, it } from "vite-plus/test";
import type { PortStatus } from "../../types";
import type { CatalogEntry } from "./catalog-entry";
import { gameInstallationRows } from "./game-installations";

const entry = (id: string, extra: Partial<CatalogEntry> = {}) =>
  ({ id, name: `Project ${id}`, summary: "", platforms: [], ...extra }) as CatalogEntry;

it("describes each port of the game from Core's installation facts", () => {
  const statuses = new Map<string, PortStatus>([
    ["managed", { active: { version: "1.2", path: "lib/managed" } } as unknown as PortStatus],
    [
      "external",
      {
        external_runtime: { version: "user-managed", path: "C:/Games/ext" },
      } as unknown as PortStatus,
    ],
    ["setup", {} as PortStatus],
    ["absent", {} as PortStatus],
  ]);
  const rows = gameInstallationRows({
    viewing: "external",
    ports: [
      entry("managed"),
      entry("external"),
      entry("setup", {
        pendingSetup: { path: "downloads/setup" } as NonNullable<CatalogEntry["pendingSetup"]>,
      }),
      entry("absent"),
      entry("unread"),
    ],
    statuses,
    preferredPortId: "managed",
  });
  expect(rows).toEqual([
    {
      portId: "managed",
      label: "Project managed",
      ownership: { kind: "managed", version: "1.2", path: "lib/managed" },
      viewing: false,
      preferred: true,
    },
    {
      portId: "external",
      label: "Project external",
      ownership: { kind: "external", version: "user-managed", path: "C:/Games/ext" },
      viewing: true,
      preferred: false,
    },
    {
      portId: "setup",
      label: "Project setup",
      ownership: { kind: "downloaded-setup", path: "downloads/setup" },
      viewing: false,
      preferred: false,
    },
    {
      portId: "absent",
      label: "Project absent",
      ownership: { kind: "not-installed" },
      viewing: false,
      preferred: false,
    },
    {
      portId: "unread",
      label: "Project unread",
      ownership: { kind: "unknown" },
      viewing: false,
      preferred: false,
    },
  ]);
});
