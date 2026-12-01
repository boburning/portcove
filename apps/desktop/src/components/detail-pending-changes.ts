import { createContext, useContext } from "react";

/**
 * Unsaved game-settings and mod changes on the open game page. The editors that
 * own them are keyed by port, so viewing another port would discard them.
 */
const DetailPendingChanges = createContext(0);

export const DetailPendingChangesProvider = DetailPendingChanges.Provider;

export function useDetailPendingChanges(): number {
  return useContext(DetailPendingChanges);
}
