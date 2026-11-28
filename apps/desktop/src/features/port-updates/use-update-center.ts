import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { desktopApi } from "../../api";
import { LatestRequestGeneration } from "../../shared/concurrency-state";
import type {
  AutomaticInstalledUpdateCheck,
  AutomaticUpdateCheckTrigger,
  GithubAuthStatus,
  PortStatus,
  UpdateCheckForecast,
  UpdateCheckOutcome,
} from "../../types";
import {
  busyRetryMilliseconds,
  firstCheckDelayMilliseconds,
  heartbeatMilliseconds,
  jitterMilliseconds,
  mergeAutomaticOutcomes,
  nextAutomaticCheckDelay,
  reconnectSettleMilliseconds,
  resumeGapMilliseconds,
} from "./automatic-update-schedule";
import { failurePresentation, isCancellation, type FailureDisplay } from "../../view-model";

/** Offered before a check that would likely outrun the anonymous GitHub allowance. */
export type SignInOffer = {
  countedRequests: number;
  remainingRequests: number;
};

/** Mirrors `UpdateCheckForecast::sign_in_would_help` in Core; an unknown allowance never offers.
 * True only when the check is forecast to exceed what is left and sign-in would relieve it. */
export function signInOfferFor(
  forecast: UpdateCheckForecast,
  auth: GithubAuthStatus,
): SignInOffer | undefined {
  const remaining = auth.rate_limit?.remaining;
  if (auth.authenticated || remaining === undefined) return undefined;
  if (forecast.sign_in_relief_requests > 0 && forecast.counted_requests > remaining)
    return { countedRequests: forecast.counted_requests, remainingRequests: remaining };
  return undefined;
}

export type UpdateBatchRead = {
  status: "idle" | "pending" | "current" | "failed" | "cancelled";
  hasResults: boolean;
  failure?: FailureDisplay;
};

type UpdateCheckOperation = <T>(
  name: string,
  task: () => Promise<T>,
  options?: { refresh?: "workspace" | "activities" | "none"; invalidateDiagnostics?: boolean },
) => Promise<T | undefined>;

const automaticCheckRequests = new EventTarget();

/**
 * Ask for a scheduled installed-game check soon, for example after the catalog
 * delivered newer signed observations. Core still decides which games are due.
 */
export function requestAutomaticInstalledUpdateCheck() {
  automaticCheckRequests.dispatchEvent(new Event("request"));
}

/** What the scheduled checks need from the shell; omit to keep checks manual only. */
export type AutomaticUpdateChecks = {
  /** The selected library; a result for another library is never shown. */
  generation: number;
  /** The workspace has loaded. */
  ready: boolean;
  /** Another task is using the library; scheduled checks wait for it. */
  busy: boolean;
  /** Reload statuses so each game's durable last check is shown. */
  refresh: () => void | Promise<unknown>;
};

/** The latest scheduled check while Portcove runs, for the Updates summary. */
export type AutomaticUpdateRead = {
  /** Undefined until Core's saved choice is read. */
  enabled: boolean | undefined;
  /** Reading the saved choice failed; it stays undefined. */
  choiceUnavailable: boolean;
  checking: boolean;
  /** Milliseconds since the epoch of the latest scheduled answer from Core. */
  lastAnsweredAt?: number;
  /** Unix seconds when Core said the next game becomes due. */
  nextDueAt?: number;
  /** The latest scheduled check could not run (for example offline or a closed library). */
  failed: boolean;
  /** Games the latest scheduled check could not finish; their earlier results stay shown. */
  unfinished: number;
};

type ScheduledRead = Omit<AutomaticUpdateRead, "enabled" | "choiceUnavailable">;
const idleScheduledRead: ScheduledRead = { checking: false, failed: false, unfinished: 0 };

export function useUpdateCenter(
  perform: UpdateCheckOperation,
  statuses: PortStatus[],
  automatic?: AutomaticUpdateChecks,
) {
  const installBaseline = JSON.stringify(
    statuses
      .filter((status) => status.active)
      .map(
        (status) =>
          [
            status.port_id,
            status.channel,
            status.active!.id,
            status.active!.version,
            status.active!.artifact.sha256,
            status.active!.runtime,
          ] as const,
      )
      .sort((a, b) => a[0].localeCompare(b[0])),
  );
  const selection = useMemo(() => ({ installBaseline }), [installBaseline]);
  const [checked, setChecked] = useState<{
    selection: typeof selection;
    outcomes?: UpdateCheckOutcome[];
    status: UpdateBatchRead["status"];
    failure?: FailureDisplay;
  }>();
  // An offer describes the library it was forecast for and is shown only for it.
  const [offered, setSignInOffer] = useState<{ selection: typeof selection; offer: SignInOffer }>();
  const requests = useRef(new LatestRequestGeneration());
  const currentSelection = useRef<typeof selection | undefined>(undefined);
  useLayoutEffect(() => {
    const generation = requests.current;
    currentSelection.current = selection;
    generation.begin();
    return () => {
      currentSelection.current = undefined;
      generation.begin();
    };
  }, [selection]);
  const current = checked?.selection === selection ? checked : undefined;
  const outcomes = current?.outcomes ?? [];
  const runCheck = useCallback(async () => {
    if (currentSelection.current !== selection) return;
    const request = requests.current.begin();
    const isCurrent = () =>
      requests.current.isCurrent(request) && currentSelection.current === selection;
    setChecked((previous) => ({
      selection,
      ...(previous?.selection === selection && previous.outcomes
        ? { outcomes: previous.outcomes }
        : {}),
      status: "pending",
    }));
    const result = await perform(
      "check installed",
      async () => {
        try {
          return await desktopApi.checkInstalled();
        } catch (error) {
          const failure = isCancellation(error) ? undefined : failurePresentation(error);
          if (isCurrent()) {
            setChecked((previous) => ({
              selection,
              ...(previous?.selection === selection && previous.outcomes
                ? { outcomes: previous.outcomes }
                : {}),
              status: isCancellation(error) ? "cancelled" : "failed",
              ...(failure ? { failure } : {}),
            }));
            throw error;
          }
          return undefined;
        }
      },
      {
        refresh: "workspace",
        invalidateDiagnostics: false,
      },
    );
    if (isCurrent()) {
      if (result !== undefined) setChecked({ selection, outcomes: result, status: "current" });
      else
        setChecked((previous) =>
          previous?.status === "pending" ? { ...previous, status: "failed" } : previous,
        );
    }
  }, [perform, selection]);
  const checkAll = useCallback(async () => {
    // The forecast and allowance are advisory: any failure to read them falls through to
    // the ordinary check rather than blocking it.
    const offer = await (async () => {
      const [forecast, auth] = await Promise.all([
        desktopApi.forecastInstalledUpdateChecks(),
        desktopApi.githubAuthStatus(),
      ]);
      return signInOfferFor(forecast, auth);
    })().catch(() => undefined);
    if (offer) {
      if (currentSelection.current === selection) setSignInOffer({ selection, offer });
      return;
    }
    setSignInOffer(undefined);
    await runCheck();
  }, [runCheck, selection]);
  const checkAnyway = useCallback(async () => {
    setSignInOffer(undefined);
    await runCheck();
  }, [runCheck]);
  const automaticRead = useAutomaticUpdateChecks(automatic, selection, (result, startedWith) => {
    // A scheduled result describes the library and installations it started with,
    // and never replaces a newer manual check or an unsuccessful row's earlier result.
    if (startedWith !== selection || currentSelection.current !== selection) return;
    setChecked((previous) =>
      previous?.selection === selection && previous.outcomes && previous.status !== "pending"
        ? { ...previous, outcomes: mergeAutomaticOutcomes(previous.outcomes, result.outcomes) }
        : previous,
    );
  });
  const signInOffer = offered?.selection === selection ? offered.offer : undefined;
  const dismissSignInOffer = useCallback(() => setSignInOffer(undefined), []);
  const batchRead: UpdateBatchRead = {
    status: current?.status ?? "idle",
    hasResults: current?.outcomes !== undefined,
    ...(current?.failure ? { failure: current.failure } : {}),
  };
  return {
    outcomes,
    batchRead,
    checkAll,
    signInOffer,
    checkAnyway,
    dismissSignInOffer,
    automaticRead,
    setAutomaticChecks: automaticRead.setEnabled,
  };
}

/**
 * Schedules installed-game update checks: shortly after a library loads, after the
 * network or the computer comes back, and whenever Core says a game is next due
 * (at least hourly while Portcove runs). Core owns the player's choice, which games
 * are due, provider throttles and one check at a time across every window; this
 * hook only asks. A scheduled check never downloads or installs anything, and its
 * failures stay quiet: the Updates summary shows them instead of an error notice.
 */
function useAutomaticUpdateChecks<Selection>(
  automatic: AutomaticUpdateChecks | undefined,
  selection: Selection,
  onChecked: (result: AutomaticInstalledUpdateCheck, startedWith: Selection) => void,
) {
  const [enabled, setEnabledState] = useState<boolean>();
  const [choiceUnavailable, setChoiceUnavailable] = useState(false);
  const [readback, setReadback] = useState<{
    generation: number;
    selection: Selection;
    value: ScheduledRead;
  }>();
  // The latest preference request owns the choice, and reads wait for an explicit save.
  const preferenceOwner = useRef<{ kind: "read" | "write" | "idle" }>({ kind: "idle" });
  const latest = useRef({ automatic, selection, onChecked });
  useLayoutEffect(() => {
    latest.current = { automatic, selection, onChecked };
  });
  const generation = automatic?.generation;
  const ready = Boolean(automatic?.ready);
  const request = useRef<((trigger: AutomaticUpdateCheckTrigger) => void) | undefined>(undefined);

  const readPreference = useCallback(() => {
    if (preferenceOwner.current.kind === "write") return;
    const read = { kind: "read" } as const;
    preferenceOwner.current = read;
    void desktopApi.automaticInstalledUpdateChecks().then(
      (value) => {
        if (preferenceOwner.current !== read) return;
        setEnabledState(value);
        setChoiceUnavailable(false);
      },
      () => {
        if (preferenceOwner.current === read) setChoiceUnavailable(true);
      },
    );
  }, []);

  useEffect(() => {
    readPreference();
    return () => {
      preferenceOwner.current = { kind: "idle" };
    };
  }, [readPreference]);

  useEffect(() => {
    if (generation === undefined || !ready) return;
    const updateRead = (
      startedWith: Selection,
      update: (previous: ScheduledRead) => ScheduledRead,
    ) => {
      if (latest.current.selection !== startedWith) return;
      setReadback((previous) => ({
        generation,
        selection: startedWith,
        value: update(
          previous && previous.generation === generation && previous.selection === startedWith
            ? previous.value
            : idleScheduledRead,
        ),
      }));
    };
    const lifetime: {
      active: boolean;
      running: boolean;
      failures: number;
      pending: AutomaticUpdateCheckTrigger | undefined;
      timer?: ReturnType<typeof setTimeout>;
    } = { active: true, running: false, failures: 0, pending: undefined };
    const isCurrent = () =>
      lifetime.active &&
      latest.current.automatic?.generation === generation &&
      latest.current.automatic.ready;
    const schedule = (delay: number, trigger: AutomaticUpdateCheckTrigger) => {
      clearTimeout(lifetime.timer);
      lifetime.timer = setTimeout(() => void check(trigger), delay);
    };
    async function check(trigger: AutomaticUpdateCheckTrigger): Promise<void> {
      if (!isCurrent()) return;
      if (lifetime.running || latest.current.automatic?.busy) {
        // A reconnect that arrives while busy keeps its meaning for the retry.
        lifetime.pending = lifetime.pending === "reconnected" ? "reconnected" : trigger;
        if (!lifetime.running) schedule(busyRetryMilliseconds, lifetime.pending);
        return;
      }
      lifetime.running = true;
      lifetime.pending = undefined;
      const startedWith = latest.current.selection;
      const owner = preferenceOwner.current;
      updateRead(startedWith, (previous) => ({ ...previous, checking: true }));
      let next: number;
      try {
        const result = await desktopApi.checkInstalledAutomatically(generation!, trigger);
        if (!isCurrent()) return;
        lifetime.failures = 0;
        if (preferenceOwner.current === owner && result.outcome !== "already_running")
          readPreference();
        if (result.outcome === "checked" || result.outcome === "nothing_due")
          updateRead(startedWith, () => ({
            checking: false,
            failed: false,
            lastAnsweredAt: Date.now(),
            ...(typeof result.next_due_at === "number" ? { nextDueAt: result.next_due_at } : {}),
            unfinished: result.outcomes.filter((outcome) => !outcome.ok).length,
          }));
        else updateRead(startedWith, (previous) => ({ ...previous, checking: false }));
        if (result.outcome === "checked") {
          latest.current.onChecked(result, startedWith);
          await Promise.resolve(latest.current.automatic?.refresh()).catch(() => undefined);
        }
        next = nextAutomaticCheckDelay(result, Date.now(), 0);
      } catch {
        if (!isCurrent()) return;
        lifetime.failures += 1;
        updateRead(startedWith, (previous) => ({ ...previous, checking: false, failed: true }));
        next = nextAutomaticCheckDelay("failed", Date.now(), lifetime.failures);
      } finally {
        lifetime.running = false;
      }
      if (!isCurrent()) return;
      // A request that arrived while this check ran is answered soon, not at the next turn.
      if (lifetime.pending) schedule(reconnectSettleMilliseconds, lifetime.pending);
      else schedule(next, "periodic");
    }
    const soon = (trigger: AutomaticUpdateCheckTrigger) => {
      // A pending reconnect keeps its meaning when another request arrives.
      lifetime.pending = lifetime.pending === "reconnected" ? "reconnected" : trigger;
      if (lifetime.running) return;
      trigger = lifetime.pending;
      schedule(
        reconnectSettleMilliseconds + Math.floor(Math.random() * jitterMilliseconds),
        trigger,
      );
    };
    request.current = soon;
    schedule(
      firstCheckDelayMilliseconds + Math.floor(Math.random() * jitterMilliseconds),
      "startup",
    );
    const online = () => soon("reconnected");
    window.addEventListener("online", online);
    const requested = () => soon("periodic");
    automaticCheckRequests.addEventListener("request", requested);
    // Timers stop while the computer sleeps; a long heartbeat gap means it woke.
    const clock = { beat: Date.now() };
    const heartbeat = setInterval(() => {
      const now = Date.now();
      if (now - clock.beat > heartbeatMilliseconds + resumeGapMilliseconds) soon("reconnected");
      clock.beat = now;
    }, heartbeatMilliseconds);
    return () => {
      lifetime.active = false;
      request.current = undefined;
      clearTimeout(lifetime.timer);
      clearInterval(heartbeat);
      window.removeEventListener("online", online);
      automaticCheckRequests.removeEventListener("request", requested);
    };
  }, [generation, ready, readPreference]);

  const setEnabled = useCallback(async (value: boolean) => {
    const write = { kind: "write" } as const;
    preferenceOwner.current = write;
    try {
      const saved = await desktopApi.setAutomaticInstalledUpdateChecks(value);
      if (preferenceOwner.current === write) {
        setEnabledState(saved);
        setChoiceUnavailable(false);
        if (saved) request.current?.("periodic");
      }
      return saved;
    } finally {
      if (preferenceOwner.current === write) preferenceOwner.current = { kind: "idle" };
    }
  }, []);

  const read =
    ready && readback && readback.generation === generation && readback.selection === selection
      ? readback.value
      : idleScheduledRead;
  return { ...read, enabled, choiceUnavailable, setEnabled } satisfies AutomaticUpdateRead & {
    setEnabled: (value: boolean) => Promise<boolean>;
  };
}
