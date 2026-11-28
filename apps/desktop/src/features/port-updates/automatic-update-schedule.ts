import type { AutomaticInstalledUpdateCheck, UpdateCheckOutcome } from "../../types";

/** The first check waits until the workspace is up, so it never slows startup. */
export const firstCheckDelayMilliseconds = 20_000;
/** Look again at least this often, so new installations and choices are noticed. */
export const longestWaitMilliseconds = 60 * 60 * 1000;
/** Never ask Core again sooner than this after it answered. */
export const shortestWaitMilliseconds = 2 * 60 * 1000;
/** How long to wait while another task is using the library or another check runs. */
export const busyRetryMilliseconds = 60_000;
/** A reconnect or wake settles briefly before checking. */
export const reconnectSettleMilliseconds = 5_000;
/** Spread windows and computers apart so they do not ask at the same moment. */
export const jitterMilliseconds = 30_000;
/** A heartbeat gap this much longer than expected means the computer slept. */
export const resumeGapMilliseconds = 3 * 60 * 1000;
export const heartbeatMilliseconds = 60_000;

/**
 * When to ask Core again after one scheduled request, in milliseconds from `now`.
 * Core says which games are due; this only spaces the requests.
 */
export function nextAutomaticCheckDelay(
  result: AutomaticInstalledUpdateCheck | "failed",
  now: number,
  failures: number,
  random: () => number = Math.random,
): number {
  const jitter = Math.floor(random() * jitterMilliseconds);
  if (result === "failed")
    return Math.min(longestWaitMilliseconds, shortestWaitMilliseconds * 2 ** failures) + jitter;
  switch (result.outcome) {
    case "already_running":
      return busyRetryMilliseconds + jitter;
    case "turned_off":
      return longestWaitMilliseconds + jitter;
    case "nothing_due":
    case "checked": {
      if (result.next_due_at === null || result.next_due_at === undefined)
        return longestWaitMilliseconds + jitter;
      const untilDue = result.next_due_at * 1000 - now;
      return (
        Math.min(longestWaitMilliseconds, Math.max(shortestWaitMilliseconds, untilDue)) + jitter
      );
    }
  }
}

/**
 * Merge a scheduled check's results into results the player is already looking at.
 * Only successful checks replace an earlier row: a failed, throttled or incomplete
 * scheduled check never clears a known update or turns a game "up to date".
 */
export function mergeAutomaticOutcomes(
  previous: readonly UpdateCheckOutcome[],
  automatic: readonly UpdateCheckOutcome[],
): UpdateCheckOutcome[] {
  const succeeded = new Map(
    automatic.filter((outcome) => outcome.ok).map((outcome) => [outcome.port_id, outcome]),
  );
  return previous.map((outcome) => succeeded.get(outcome.port_id) ?? outcome);
}
