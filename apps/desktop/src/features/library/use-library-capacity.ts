import { useEffect, useState } from "react";
import { desktopApi } from "../../api";
import type { StorageSummary } from "../../types";

/**
 * The library volume's capacity for the shell. Read again whenever `revision`
 * changes (installs and removals change free space). A failed or stale read
 * shows nothing rather than an old or zero value.
 */
export function useLibraryCapacity(generation: number | undefined, revision: unknown) {
  const [capacity, setCapacity] = useState<{ generation: number; value: StorageSummary }>();
  useEffect(() => {
    if (generation === undefined) return;
    let current = true;
    desktopApi.libraryStorage(generation).then(
      (value) => {
        if (current) setCapacity({ generation, value });
      },
      () => {
        if (current) setCapacity(undefined);
      },
    );
    return () => {
      current = false;
    };
  }, [generation, revision]);
  return capacity && capacity.generation === generation ? capacity.value : undefined;
}
