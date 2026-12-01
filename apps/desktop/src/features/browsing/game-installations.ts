import { gameProjectLabel } from "../../port-identity";
import type { PortStatus } from "../../types";
import type { CatalogEntry } from "./catalog-entry";

/** Who maintains this option's local copy, from the facts Core already reports. */
export type GameInstallationOwnership =
  | { kind: "managed"; version: string; path: string }
  | { kind: "external"; version: string; path: string }
  | { kind: "downloaded-setup"; path: string }
  | { kind: "not-installed" }
  | { kind: "unknown" };

export type GameInstallationRow = {
  portId: string;
  label: string;
  ownership: GameInstallationOwnership;
  viewing: boolean;
  preferred: boolean;
};

/**
 * One row per port of the open game. Core allows one active installation per
 * port, so choosing an installation of this game is choosing among its ports;
 * game grouping and the preferred port stay with the catalog and organization.
 */
export function gameInstallationRows({
  viewing,
  ports,
  statuses,
  preferredPortId,
}: {
  viewing: string;
  ports: readonly CatalogEntry[];
  statuses: ReadonlyMap<string, PortStatus>;
  preferredPortId: string | undefined;
}): GameInstallationRow[] {
  return ports.map((port) => ({
    portId: port.id,
    label: gameProjectLabel(port) || port.name,
    ownership: ownership(port, statuses.get(port.id)),
    viewing: port.id === viewing,
    preferred: port.id === preferredPortId,
  }));
}

function ownership(port: CatalogEntry, status: PortStatus | undefined): GameInstallationOwnership {
  if (status?.active)
    return { kind: "managed", version: status.active.version, path: status.active.path };
  if (status?.external_runtime)
    return {
      kind: "external",
      version: status.external_runtime.version,
      path: status.external_runtime.path,
    };
  if (port.pendingSetup) return { kind: "downloaded-setup", path: port.pendingSetup.path };
  return status ? { kind: "not-installed" } : { kind: "unknown" };
}
