import { createContext, useContext, type ReactNode } from "react";
import { createPortal } from "react-dom";

/** The mod workspace's end slot; staged mod changes dock there in both views. */
export const ModReviewDockContext = createContext<HTMLElement | null>(null);

/**
 * Pending mod changes stay reachable while the player browses or reorders.
 * The dock is the workspace's last element, so reading and focus order match
 * its position. Without a workspace slot it renders in place.
 */
export function ModReviewDock({ children }: { children: ReactNode }) {
  const slot = useContext(ModReviewDockContext);
  const dock = <div className="mod-review-dock">{children}</div>;
  return slot ? createPortal(dock, slot) : dock;
}
