import { describe, expect, it } from "vite-plus/test";
import type { AutomaticInstalledUpdateCheck, UpdateCheckOutcome } from "../../types";
import {
  busyRetryMilliseconds,
  longestWaitMilliseconds,
  mergeAutomaticOutcomes,
  nextAutomaticCheckDelay,
  shortestWaitMilliseconds,
} from "./automatic-update-schedule";

const now = 1_800_000_000_000;
const noJitter = () => 0;
const answer = (
  outcome: AutomaticInstalledUpdateCheck["outcome"],
  nextDueAt: number | null,
): AutomaticInstalledUpdateCheck => ({ outcome, outcomes: [], next_due_at: nextDueAt });

describe("scheduled installed-update check spacing", () => {
  it("waits until Core says the next game is due, within the shortest and longest waits", () => {
    const inTwoHours = now / 1000 + 2 * 60 * 60;
    expect(nextAutomaticCheckDelay(answer("checked", inTwoHours), now, 0, noJitter)).toBe(
      longestWaitMilliseconds,
    );
    const inTenMinutes = now / 1000 + 10 * 60;
    expect(nextAutomaticCheckDelay(answer("nothing_due", inTenMinutes), now, 0, noJitter)).toBe(
      10 * 60 * 1000,
    );
    // Overdue games are not asked for in a tight loop.
    expect(nextAutomaticCheckDelay(answer("checked", now / 1000 - 60), now, 0, noJitter)).toBe(
      shortestWaitMilliseconds,
    );
    expect(nextAutomaticCheckDelay(answer("nothing_due", null), now, 0, noJitter)).toBe(
      longestWaitMilliseconds,
    );
  });

  it("retries soon when another check runs and backs off after failures", () => {
    expect(nextAutomaticCheckDelay(answer("already_running", null), now, 0, noJitter)).toBe(
      busyRetryMilliseconds,
    );
    expect(nextAutomaticCheckDelay(answer("turned_off", null), now, 0, noJitter)).toBe(
      longestWaitMilliseconds,
    );
    const failures = [1, 2, 3, 10].map((count) =>
      nextAutomaticCheckDelay("failed", now, count, noJitter),
    );
    expect(failures).toEqual([
      2 * shortestWaitMilliseconds,
      4 * shortestWaitMilliseconds,
      8 * shortestWaitMilliseconds,
      longestWaitMilliseconds,
    ]);
  });

  it("adds bounded jitter so windows and computers do not ask together", () => {
    const base = nextAutomaticCheckDelay(answer("nothing_due", null), now, 0, noJitter);
    const spread = nextAutomaticCheckDelay(answer("nothing_due", null), now, 0, () => 0.999);
    expect(spread).toBeGreaterThan(base);
    expect(spread - base).toBeLessThan(30_000);
  });
});

describe("merging scheduled results into results on screen", () => {
  const check = (portId: string, version: string, updateAvailable: boolean) =>
    ({
      port_id: portId,
      ok: true,
      error: null,
      result: { port_id: portId, update_available: updateAvailable, release: { version } },
    }) as unknown as UpdateCheckOutcome;
  const failure = (portId: string, deferred: boolean) =>
    ({
      port_id: portId,
      ok: false,
      result: null,
      error: { message: "offline" },
      ...(deferred ? { deferred: { resets_at: null, reset_reported: false } } : {}),
    }) as unknown as UpdateCheckOutcome;

  it("replaces a row only with a successful newer check", () => {
    const previous = [check("a", "1.0", false), check("b", "2.0", true), failure("c", false)];
    const merged = mergeAutomaticOutcomes(previous, [
      check("a", "1.1", true),
      check("c", "3.0", false),
    ]);
    expect(merged).toEqual([
      check("a", "1.1", true),
      check("b", "2.0", true),
      check("c", "3.0", false),
    ]);
  });

  it("keeps a known update when the scheduled check fails or is throttled", () => {
    const previous = [check("a", "2.0", true), check("b", "2.0", true)];
    expect(mergeAutomaticOutcomes(previous, [failure("a", false), failure("b", true)])).toEqual(
      previous,
    );
  });

  it("adds no rows the player has not checked", () => {
    expect(mergeAutomaticOutcomes([], [check("a", "1.0", true)])).toEqual([]);
  });
});
