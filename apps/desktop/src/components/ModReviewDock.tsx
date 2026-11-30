import { createContext, useContext, type ReactNode } from "react";
import { createPortal } from "react-dom";

/**
 * The mod workspace's end slot; staged mod changes dock there in both views.
 * `slot` is null until the workspace has mounted its slot element.
 */
export const ModReviewDockContext = createContext<{ slot: HTMLElement | null } | undefined>(
  undefined,
);

/**
 * Pending mod changes stay reachable while the player browses or reorders.
 * The dock is the workspace's last element, so reading and focus order match
 * its position. Inside the workspace it waits for the slot rather than
 * rendering in place first; outside any workspace it renders in place.
 */
export function ModReviewDock({ children }: { children: ReactNode }) {
  const workspace = useContext(ModReviewDockContext);
  const dock = <div className="mod-review-dock">{children}</div>;
  if (!workspace) return dock;
  return workspace.slot ? createPortal(dock, workspace.slot) : null;
}
