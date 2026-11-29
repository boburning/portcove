import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { listenDesktopEvent } from "../../desktop-events";
import type {
  ActivityRecord,
  ExternalRuntimeRecord,
  InstallRecord,
  OperationEvent,
  PortStatus,
  SourceRecord,
} from "../../types";
import { failurePresentation, isCancellation } from "../../view-model";
import {
  invocationFailure,
  pendingInvocationConflict,
  mutationNeedsReadback,
  sourceImportRecoveryGuidance,
  settleInvocationResult,
  type InvocationContext,
  type InvocationRecord,
} from "./invocation-state";
import { startManagedSubscription } from "../../shared/subscription-lifecycle";
import { useInvocationOwner } from "./invocation-owner";
import {
  activityIsTerminal,
  applyOperationEvent,
  mostRecentOperation,
  reconcileOperationEvents,
} from "./operation-state";

const noActivities: readonly ActivityRecord[] = [];
const noUnreadPorts: ReadonlySet<string> = new Set();
type SetupKind = "managed" | "external" | "managed_route";
type SetupReadback = { portId: string; kind: SetupKind; generation: number; afterRead: number };

export type OperationRefresh = "workspace" | "activities" | "none";
export type PerformOptions<Result = unknown> = {
  /** Explicit workspace readback may propagate failures unlike an ambient retry action. */
  refresh?: OperationRefresh | ((result: Result | undefined) => Promise<unknown>);
  invalidateDiagnostics?: boolean;
  /** Return a confirmed result while the invocation still owns both readbacks. */
  readbackAfterSuccess?: () => Promise<unknown>;
  /** Preserve the original task rejection after settlement for a current caller. */
  propagateFailure?: boolean;
  /** Only named nullable native-consent commands opt in; other null results retain their meaning. */
  cancelledResult?: (result: unknown) => boolean;
  context?: InvocationContext;
  /** Captures the exact installation returned by a managed setup command. */
  installedResult?: (result: Result) => InvocationRecord["installed"];
  /** Captures the exact external registration returned by a reviewed native command. */
  externalRegistrationResult?: (result: Result) => ExternalRuntimeRecord | undefined;
  /** Captures a source or BIOS registration returned by Core. */
  sourceRegistrationResult?: (result: Result) => SourceRecord | undefined;
};

export type ReportError = (value: unknown, context?: InvocationContext) => void;

export type Perform = <T>(
  name: string,
  task: (reportEvent?: (event: OperationEvent) => void) => Promise<T>,
  options?: PerformOptions<T>,
) => Promise<T | undefined>;

function invocationHold<T>(
  context: InvocationContext,
  options: PerformOptions<T>,
  invocations: ReadonlyMap<number, InvocationRecord>,
  importsNeedingRecovery: ReadonlySet<string>,
  unreadInstallPorts: ReadonlySet<string>,
  unreadExternalPorts: ReadonlySet<string>,
) {
  const conflict = pendingInvocationConflict(invocations, context);
  if (
    context.target.kind === "source" &&
    options.sourceRegistrationResult &&
    importsNeedingRecovery.has(context.target.id)
  )
    return { message: sourceImportRecoveryGuidance, propagate: options.propagateFailure };
  if (
    context.target.kind === "port" &&
    (context.operation === "change_managed_route" ||
      context.operation === "launch" ||
      context.operation === "register_external")
  ) {
    if (unreadInstallPorts.has(context.target.id))
      return { message: "Refresh the library to confirm the current installation." };
    if (unreadExternalPorts.has(context.target.id))
      return { message: "Refresh the library to confirm the current external launch details." };
  }
  if (conflict)
    return {
      message: `Wait for ${conflict.context.action} for ${conflict.context.target.label} before trying again.`,
    };
}

function recordInvocationReceipt<T>(
  record: InvocationRecord,
  result: T,
  options: PerformOptions<T>,
  isOwned: () => boolean,
  noteSetupCommitted: (portId: string, kind: SetupKind) => void,
  startedWorkspaceReadRevision: (() => number) | undefined,
): InvocationRecord {
  const { target, operation } = record.context;
  if (target.kind === "port" && options.installedResult) {
    const installed = options.installedResult(result);
    if (installed?.id && installed.port_id === target.id) {
      const { id, port_id, version } = installed;
      if (operation === "change_managed_route" && isOwned())
        noteSetupCommitted(port_id, "managed_route");
      return { ...record, installed: { id, port_id, version } };
    }
  } else if (target.kind === "port" && options.externalRegistrationResult) {
    const registration = options.externalRegistrationResult(result);
    if (registration?.id && registration.port_id === target.id) {
      noteSetupCommitted(registration.port_id, "external");
      return { ...record, externalRegistration: registration };
    }
  } else if (target.kind === "source" && options.sourceRegistrationResult) {
    const source = options.sourceRegistrationResult(result);
    if (source?.profile_id === target.id && source.path)
      return {
        ...record,
        sourceRegistration: { source, afterRead: startedWorkspaceReadRevision?.() },
      };
  }
  return record;
}

function reconcileInvocationRejection(
  record: InvocationRecord,
  value: unknown,
  isOwned: () => boolean,
  noteSetupCommitted: (portId: string, kind: SetupKind) => void,
  importsNeedingRecovery: Set<string>,
): InvocationRecord {
  const { target, operation } = record.context;
  if (
    operation === "change_managed_route" &&
    target.kind === "port" &&
    mutationNeedsReadback(value) &&
    isOwned()
  ) {
    noteSetupCommitted(target.id, "managed_route");
    return { ...record, reviewCurrentState: true };
  }
  if (
    operation === "import_source" &&
    target.kind === "source" &&
    mutationNeedsReadback(value) &&
    isOwned()
  ) {
    importsNeedingRecovery.add(target.id);
    return { ...record, reviewCurrentState: true };
  }
  return record;
}

async function refreshInvocation<T>(
  options: PerformOptions<T>,
  result: T | undefined,
  refresh: () => Promise<unknown>,
  refreshActivities: () => Promise<unknown>,
) {
  const effect = options.refresh ?? "workspace";
  if (typeof effect === "function") await effect(result);
  else if (effect === "workspace") await refresh();
  else if (effect === "activities") await refreshActivities();
}

function readInvocationFollowup(
  workspaceRead: Promise<void>,
  isCurrent: () => boolean,
  followup: () => Promise<unknown>,
) {
  const followupRead = workspaceRead
    .catch(() => undefined)
    .then(() => (isCurrent() ? followup() : undefined));
  return Promise.allSettled([workspaceRead, followupRead]);
}

export function useOperationState(configuration: {
  refresh: () => Promise<unknown>;
  refreshActivities?: (priority?: "progress" | "prompt") => Promise<unknown>;
  invalidateDiagnostics?: () => void;
  activities?: readonly ActivityRecord[];
  libraryGeneration?: number;
  libraryLabel?: string;
  /** The latest accepted full snapshot, unchanged by activity-only reads. */
  workspaceReadRevision?: number | undefined;
  workspaceStatuses?: readonly PortStatus[] | undefined;
  /** Read only at a mutation's async boundary; includes in-flight/failed full reads. */
  startedWorkspaceReadRevision?: () => number;
}) {
  const refresh = configuration.refresh;
  const refreshActivities = configuration.refreshActivities ?? configuration.refresh;
  const invalidateDiagnostics = configuration.invalidateDiagnostics;
  const { invocations, currentInvocations, nextId, active, updateInvocations } =
    useInvocationOwner();
  const generation = configuration.libraryGeneration ?? 0;
  const startedWorkspaceReadRevision = configuration.startedWorkspaceReadRevision;
  const [committedSetups, setCommittedSetups] = useState<ReadonlyMap<string, SetupReadback>>(
    new Map(),
  );
  const activeOwner = useRef<number | undefined>(generation);
  const sourceImportsNeedingRecovery = useRef(new Set<string>());
  const sourceWriteOnHold = useCallback(
    (profileId: string) => sourceImportsNeedingRecovery.current.has(profileId),
    [],
  );
  useLayoutEffect(() => {
    activeOwner.current = generation;
    const imports = sourceImportsNeedingRecovery.current;
    return () => {
      activeOwner.current = undefined;
      setCommittedSetups(new Map());
      imports.clear();
    };
  }, [generation]);
  const noteSetupCommitted = useCallback(
    (portId: string, kind: SetupKind) => {
      if (!active.current || activeOwner.current !== generation || !startedWorkspaceReadRevision)
        return;
      const afterRead = startedWorkspaceReadRevision();
      setCommittedSetups((previous) => {
        const next = new Map([...previous].filter(([, value]) => value.generation === generation));
        next.set(kind + ":" + portId, { portId, kind, generation, afterRead });
        return next;
      });
    },
    [active, startedWorkspaceReadRevision, generation],
  );
  const noteInstallCommitted = useCallback(
    (install: InstallRecord) => noteSetupCommitted(install.port_id, "managed"),
    [noteSetupCommitted],
  );
  // An older external row can survive a full read while a lost native reply is
  // still settling. A published managed route is affirmative readback.
  const { workspaceReadRevision = 0, workspaceStatuses } = configuration;
  const [lastSetupReadRevision, setLastSetupReadRevision] = useState(workspaceReadRevision);
  if (lastSetupReadRevision !== workspaceReadRevision) {
    setLastSetupReadRevision(workspaceReadRevision);
    const current = new Map(committedSetups);
    for (const [key, value] of committedSetups) {
      if (value.kind !== "managed_route" || workspaceReadRevision <= value.afterRead) continue;
      const status = workspaceStatuses?.find((entry) => entry.port_id === value.portId);
      if (status?.active?.port_id === value.portId && !status.external_runtime) current.delete(key);
    }
    if (current.size !== committedSetups.size) setCommittedSetups(current);
  }

  // Only a full read started after commit can confirm the setup receipt.
  const { unreadInstallPorts, unreadExternalPorts, unreadManagedRoutePorts } = useMemo(() => {
    const managed = new Set<string>();
    const external = new Set<string>();
    const managedRoutes = new Set<string>();
    for (const value of committedSetups.values()) {
      if (
        value.generation === generation &&
        (value.kind === "managed_route" || workspaceReadRevision <= value.afterRead)
      ) {
        (value.kind === "external" ? external : managed).add(value.portId);
        if (value.kind === "managed_route") managedRoutes.add(value.portId);
      }
    }
    return {
      unreadInstallPorts: managed.size ? managed : noUnreadPorts,
      unreadExternalPorts: external.size ? external : noUnreadPorts,
      unreadManagedRoutePorts: managedRoutes.size ? managedRoutes : noUnreadPorts,
    };
  }, [committedSetups, workspaceReadRevision, generation]);
  const pendingOperations = useMemo(
    () => new Map([...invocations].filter(([, record]) => record.phase === "pending")),
    [invocations],
  );
  const busy = [...pendingOperations.values()].at(-1)?.name;
  // Compatibility selector for feature-specific recovery. The records, rather
  // than this projection, own all independently attributable failures.
  const error = [...invocations.values()]
    .reverse()
    .map(invocationFailure)
    .find((value) => value !== undefined);
  const defaultContext = useCallback(
    (action: string): InvocationContext => ({
      action,
      target: {
        kind: "library",
        id: "current-library",
        label: configuration.libraryLabel ?? "Current library",
      },
      libraryGeneration: generation,
      exclusionScope: "library",
    }),
    [configuration.libraryLabel, generation],
  );
  const dismissInvocation = useCallback(
    (id: number) =>
      updateInvocations((current) => {
        if (current.get(id)?.phase === "pending") return current;
        const next = new Map(current);
        next.delete(id);
        return next;
      }),
    [updateInvocations],
  );
  const setError = useCallback(
    (value: unknown, suppliedContext?: InvocationContext) => {
      const context = suppliedContext ?? defaultContext("Review");
      if (activeOwner.current !== generation || context.libraryGeneration !== generation) return;
      updateInvocations((current) => {
        if (value === undefined)
          return new Map([...current].filter(([, record]) => record.phase === "pending"));
        const id = nextId();
        return new Map(current).set(id, {
          id,
          name: "review",
          context,
          phase: "settled",
          outcome: "failed",
          failure: value,
        });
      });
    },
    [defaultContext, generation, nextId, updateInvocations],
  );
  const [operationEvents, setOperationEvents] = useState<ReadonlyMap<string, OperationEvent>>(
    new Map(),
  );
  const [subscriptionFailure, setSubscriptionFailure] = useState<unknown>();
  const activities = configuration.activities ?? noActivities;
  const currentActivities = useRef(activities);
  // Remember only observed event identities retired by durable readback, until
  // this workspace owner ends. History pagination must not revive queued events.
  const retiredOperations = useRef(new Set<string>());
  const observedGeneration = useRef<number | undefined>(undefined);
  useLayoutEffect(() => {
    if (observedGeneration.current !== generation) {
      observedGeneration.current = generation;
      // Dropping outgoing presentation does not cancel its Core work. Its
      // continuation cannot publish or refresh the replacement workspace.
      updateInvocations(
        (current) =>
          new Map(
            [...current].filter(
              ([, record]) =>
                record.context.exclusionScope === "application" ||
                record.context.libraryGeneration === generation,
            ),
          ),
      );
      retiredOperations.current.clear();
      setOperationEvents(new Map());
    }
    currentActivities.current = activities;
    setOperationEvents((current) => {
      const next = reconcileOperationEvents(current, activities);
      for (const id of current.keys()) if (!next.has(id)) retiredOperations.current.add(id);
      return next;
    });
  }, [activities, generation, updateInvocations]);
  const operation = mostRecentOperation(operationEvents);
  useEffect(() => {
    const subscription = startManagedSubscription<OperationEvent>({
      register: (accept) => listenDesktopEvent("portcove://operation", accept),
      onEvent: (payload) => {
        if (
          retiredOperations.current.has(payload.operation_id) ||
          currentActivities.current.some(
            (activity) => activity.id === payload.operation_id && activityIsTerminal(activity),
          )
        ) {
          retiredOperations.current.add(payload.operation_id);
          return;
        }
        setOperationEvents((current) => applyOperationEvent(current, payload));
        void refreshActivities(
          payload.type === "started" || payload.type === "finished" ? "prompt" : "progress",
        );
      },
      onFailure: setSubscriptionFailure,
    });
    return () => subscription.stop();
  }, [refreshActivities]);
  const perform = useCallback(
    async <T>(
      name: string,
      task: (reportEvent?: (event: OperationEvent) => void) => Promise<T>,
      options: PerformOptions<T> = {},
    ): Promise<T | undefined> => {
      const context = options.context ?? defaultContext(name);
      const isCurrent = () =>
        activeOwner.current === generation && context.libraryGeneration === generation;
      const isOwned = () =>
        active.current && (context.exclusionScope === "application" || isCurrent());
      if (!isCurrent()) return undefined;
      const pendingId = nextId();
      let record: InvocationRecord = { id: pendingId, name, context, phase: "pending" };
      const hold = invocationHold(
        context,
        options,
        currentInvocations.current,
        sourceImportsNeedingRecovery.current,
        unreadInstallPorts,
        unreadExternalPorts,
      );
      if (hold) {
        updateInvocations((current) =>
          new Map(current).set(pendingId, {
            ...record,
            phase: "settled",
            outcome: "failed",
            failure: new Error(hold.message),
          }),
        );
        if (hold.propagate) throw new Error(hold.message);
        return undefined;
      }
      updateInvocations((current) => new Map(current).set(pendingId, record));
      let outcome: NonNullable<InvocationRecord["outcome"]> = "succeeded";
      let failure: unknown;
      // Quiet cancellation can have no displayed failure; even undefined is a task rejection.
      let taskFailure: { value: unknown } | undefined;
      let result: T | undefined;
      let acceptingEvents = true;
      try {
        result = await task((event) => {
          if (!acceptingEvents || !isOwned()) return;
          // This callback belongs to this invocation's API channel. Global events
          // cannot assign identity, and a nested operation cannot replace its root.
          if (
            event.type === "started" &&
            event.parent_operation_id === null &&
            !record.context.activityId
          ) {
            // oxlint-disable-next-line react/immutability -- oxc#28401: invocation-local binding.
            record = { ...record, context: { ...record.context, activityId: event.operation_id } };
            updateInvocations((current) => new Map(current).set(pendingId, record));
          }
          if (
            retiredOperations.current.has(event.operation_id) ||
            currentActivities.current.some(
              (activity) => activity.id === event.operation_id && activityIsTerminal(activity),
            )
          ) {
            retiredOperations.current.add(event.operation_id);
            return;
          }
          setOperationEvents((current) => applyOperationEvent(current, event));
          void refreshActivities(
            event.type === "started" || event.type === "finished" ? "prompt" : "progress",
          );
        });
        if (options.cancelledResult?.(result)) outcome = "cancelled";
        else
          record = recordInvocationReceipt(
            record,
            result,
            options,
            isOwned,
            noteSetupCommitted,
            startedWorkspaceReadRevision,
          );
      } catch (value) {
        taskFailure = { value };
        record = reconcileInvocationRejection(
          record,
          value,
          isOwned,
          noteSetupCommitted,
          sourceImportsNeedingRecovery.current,
        );
        ({ outcome, failure } = classifyInvocationFailure(value));
      } finally {
        acceptingEvents = false;
        if (isOwned()) {
          // Report an early task failure immediately, even if its independent
          // snapshot refresh is slow. Local exclusion lasts through readback.
          updateInvocations((current) =>
            new Map(current).set(pendingId, {
              ...record,
              outcome,
              ...(failure !== undefined ? { failure } : {}),
            }),
          );
          const followup = outcome === "succeeded" ? options.readbackAfterSuccess : undefined;
          const settleReadback = async () => {
            let refreshFailure: unknown;
            try {
              if (isCurrent()) {
                if (options.invalidateDiagnostics ?? true) invalidateDiagnostics?.();
                const workspaceRead = refreshInvocation(
                  options,
                  result,
                  refresh,
                  refreshActivities,
                );
                if (followup) {
                  const reads = await readInvocationFollowup(workspaceRead, isCurrent, followup);
                  const rejected = reads.find((read) => read.status === "rejected");
                  if (rejected) throw rejected.reason;
                } else await workspaceRead;
              }
            } catch (value) {
              refreshFailure = value ?? new Error("Current state could not be refreshed.");
            }
            if (isOwned())
              updateInvocations((current) =>
                new Map(current).set(pendingId, {
                  ...record,
                  phase: "settled",
                  outcome,
                  ...(failure !== undefined ? { failure } : {}),
                  ...(refreshFailure !== undefined ? { refreshFailure } : {}),
                }),
              );
          };
          if (followup) void settleReadback();
          else await settleReadback();
        }
      }
      return settleInvocationResult({ isCurrent, options, taskFailure, result });
    },
    [
      defaultContext,
      active,
      currentInvocations,
      nextId,
      generation,
      invalidateDiagnostics,
      refresh,
      refreshActivities,
      noteSetupCommitted,
      startedWorkspaceReadRevision,
      unreadInstallPorts,
      unreadExternalPorts,
      updateInvocations,
    ],
  );
  return {
    busy,
    error,
    operation,
    operationEvents,
    pendingOperations,
    unreadInstallPorts,
    unreadExternalPorts,
    unreadManagedRoutePorts,
    sourceWriteOnHold,
    noteInstallCommitted,
    invocations,
    dismissInvocation,
    perform,
    setError,
    subscriptionFailure,
  };
}

function classifyInvocationFailure(value: unknown): {
  outcome: "cancelled" | "failed";
  failure: unknown;
} {
  const mutation = failurePresentation(value)?.mutation_state;
  const quietCancellation =
    isCancellation(value) && (mutation === "not_started" || mutation === "no_changes");
  const outcome = isCancellation(value) ? "cancelled" : "failed";
  const failure = quietCancellation
    ? undefined
    : (value ?? new Error("The task failed without diagnostic details."));
  return { outcome, failure };
}
