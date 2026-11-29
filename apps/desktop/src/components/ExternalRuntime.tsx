import { AuthoredSetupWarnings, setupWarningsBeforeAction } from "./AuthoredSetupWarnings";
import { ActionReviewFailure } from "./ActionReviewFailure";
import { FolderOpen } from "lucide-react";
import { gameIdentityLabel } from "../port-identity";
import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { desktopApi } from "../api";
import { useOperationPresentation } from "../features/operations/operation-presentation";
import { targetInvocationContext } from "../features/operations/invocation-state";
import { useSetupLaunchDrafts } from "../features/browsing/setup-launch-drafts";
import {
  readSetupChoice,
  writeSetupChoice,
  type SetupChoice,
} from "../features/browsing/setup-choice";
import {
  catalogSetupPresentation,
  removalReviewPresentation,
} from "../features/port-actions/port-action-presentation";
import { pickInstallFolder, pickHostToolExecutable } from "../file-picker";
import { LatestRequestGeneration } from "../shared/concurrency-state";
import { ChoiceSelect } from "./ChoiceSelect";
import type {
  ExternalRuntimePreview,
  ExternalRuntimeRecord,
  PortDefinition,
  PortListingStatus,
  PortStatus,
} from "../types";
import { listingActionAssessment, type CatalogEntry } from "../features/browsing/catalog-entry";
import { useActionReview } from "../use-action-review";
import { Icon } from "./ui";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from "./ui/dialog";
import { ExternalLink } from "./ExternalLink";
import { failurePresentation, platformLabel } from "../view-model";
import { sharedRuntimeDisclosure } from "../shared/external-runtime-disclosure";
import { usesUserSelectedRuntime } from "../shared/external-runtime-trust";
import { ManagedRouteChangeControl } from "./ManagedRouteChange";

function ReviewCancelButton({
  pending,
  dismiss,
  cancelRef,
}: {
  pending: boolean;
  dismiss: () => void;
  cancelRef: React.Ref<HTMLButtonElement>;
}) {
  return (
    <Button ref={cancelRef} data-focusable variant="outline" disabled={pending} onClick={dismiss}>
      Cancel
    </Button>
  );
}

type ExternalRuntimeControlProps = {
  port: PortDefinition;
  status?: PortStatus | undefined;
  generation: number;
  busy: boolean;
  onChanged?: (() => void | Promise<unknown>) | undefined;
  libraryRoot?: string | undefined;
};

export function ExternalRuntimeControl(props: ExternalRuntimeControlProps) {
  const owner = useOperationPresentation();
  if (props.status?.active) return null;
  if (owner?.generation === props.generation && owner.unreadInstallPorts?.has(props.port.id))
    return <p role="status">Refresh the library to confirm the current installation.</p>;
  if (owner?.generation === props.generation && owner.unreadExternalPorts?.has(props.port.id))
    return <ExternalRegistrationReadback />;
  return (
    <>
      <ExternalRuntimeContext
        key={JSON.stringify([props.port.id, props.generation, props.status?.external_runtime?.id])}
        {...props}
      />
      {props.port.adapter === "native-portable" && props.status?.external_runtime && (
        <ManagedRouteChangeControl
          key={JSON.stringify([props.port.id, props.generation, props.status.external_runtime])}
          port={props.port}
          generation={props.generation}
          busy={props.busy}
          onChanged={props.onChanged}
        />
      )}
    </>
  );
}

export function AuthoredPreparationGuidance({
  port,
  ownership = "external",
  setup,
  openGuide,
}: {
  port: CatalogEntry;
  ownership?: "managed" | "external";
  setup?:
    | Pick<NonNullable<PortDefinition["presentation"]>, "manual_setup" | "manual_preparation">
    | null
    | undefined;
  openGuide?: ((url: string) => Promise<void>) | undefined;
}) {
  const guide = setup === undefined ? port.presentation?.manual_setup : setup?.manual_setup;
  const note =
    setup === undefined ? port.presentation?.manual_preparation : setup?.manual_preparation;
  // A managed definition also offers external registration. Its managed-data
  // instructions cannot grant ownership of that external copy.
  const externalManaged =
    ownership === "external" && Boolean(port.adapter) && port.release?.provider !== "user-prepared";
  return (
    <>
      {guide ? (
        <>
          <AuthoredSetupWarnings warnings={setupWarningsBeforeAction(port.id, guide.warnings)} />
          <ol className="grid min-w-0 list-decimal gap-4 pl-5 wrap-anywhere marker:font-semibold">
            {guide.steps.map((step, index) => (
              <li key={`${index}:${step.title}`} className="pl-1">
                <h4 className="font-semibold">{step.title}</h4>
                <p>{step.instruction}</p>
              </li>
            ))}
          </ol>
          {!!guide.references?.length && (
            <details className="min-w-0 text-sm wrap-anywhere">
              <summary data-focusable className="cursor-pointer font-medium">
                Save locations and version notes
              </summary>
              <div className="mt-2 grid gap-3">
                {guide.references.map((reference, index) => (
                  <section key={`${index}:${reference.title}`}>
                    <h4 className="font-semibold">{reference.title}</h4>
                    <p>{reference.instruction}</p>
                  </section>
                ))}
              </div>
            </details>
          )}
          {guide.help_url && (
            <ExternalLink href={guide.help_url} {...(openGuide ? { openUrl: openGuide } : {})}>
              Detailed preparation guide
            </ExternalLink>
          )}
          {note && !externalManaged && (
            <details className="text-xs">
              <summary data-focusable className="cursor-pointer font-medium">
                Compatibility and technical notes
              </summary>
              <p className="mt-2">{note}</p>
            </details>
          )}
        </>
      ) : externalManaged ? (
        port.project_url ? (
          <ExternalLink href={port.project_url}>Setup guide on the project’s website</ExternalLink>
        ) : null
      ) : note ? (
        <p>{note}</p>
      ) : null}
    </>
  );
}

function ExternalPreparationRequirements({ port }: { port: PortDefinition }) {
  return (
    <section aria-label="Prepare this port" className="grid gap-4 text-sm leading-relaxed">
      <h3 className="text-base font-semibold">Set up using your own files</h3>
      <p>
        You need your own original game files; the port download does not include them. Prepare the
        required version, then choose its folder below for a checked review.
      </p>
      <AuthoredPreparationGuidance port={port} />
      <p>
        Portcove checks required files before using the folder and at every launch. You manage this
        installation and its updates. Portcove does not copy, back up, or delete these files.
      </p>
      <ul>
        {Object.entries(port.release.user_prepared).map(([platform, required]) => (
          <li key={platform}>
            {platformLabel(platform)}: Prepare {required.archive_name} version {required.version},
            then choose the folder containing this file:{" "}
            <code dir="ltr" className="path-value block w-full whitespace-normal">
              {required.executable}
            </code>
            <details>
              <summary>File details</summary>Archive SHA-256: <code>{required.archive_sha256}</code>
            </details>
          </li>
        ))}
      </ul>
    </section>
  );
}

function ExternalRuntimeContext({
  port,
  status,
  generation,
  busy,
  onChanged,
  libraryRoot,
}: ExternalRuntimeControlProps) {
  const [review, setReview] = useState<
    { kind: "register" | "relink"; path: string } | { kind: "remove" }
  >();
  const pickerRequests = useRef(new LatestRequestGeneration());
  useLayoutEffect(() => {
    const requests = pickerRequests.current;
    return () => {
      requests.begin();
    };
  }, []);
  if (usesUserSelectedRuntime(port, status)) {
    return (
      <UserSelectedRuntimeControl
        port={port}
        status={status}
        generation={generation}
        busy={busy}
        onChanged={onChanged}
        libraryRoot={libraryRoot}
      />
    );
  }
  if (port.release.provider !== "user-prepared" && !status?.external_runtime) return null;
  const registered = status?.external_runtime;
  const removal = removalReviewPresentation(status, "remove_external");
  const { registration, canRegister } = externalRegistration(status);
  const select = async (kind: "register" | "relink" = "register") => {
    const request = pickerRequests.current.begin();
    const path = await pickInstallFolder("");
    if (pickerRequests.current.isCurrent(request) && typeof path === "string")
      setReview({ kind, path });
  };
  return (
    <>
      {registered ? (
        <div>
          <div className="grid min-w-0 gap-2">
            <p>Portcove uses version {registered.version} in place at:</p>
            <code dir="ltr" className="path-value block w-full whitespace-normal">
              {registered.path}
            </code>
            <p>It does not copy, update, back up, or delete these files.</p>
          </div>
          <Button
            data-focusable
            data-external-runtime-next-action
            variant="outline"
            disabled={busy}
            onClick={() => void select("relink")}
          >
            Change game folder…
          </Button>
          <Button
            data-focusable
            variant="outline"
            disabled={busy || removal.blocked}
            onClick={() => setReview({ kind: "remove" })}
          >
            Stop using this installation
          </Button>
          {removal.blocked && <p role="status">{removal.reason}</p>}
        </div>
      ) : (
        <div>
          <ExternalPreparationRequirements port={port} />
          {!canRegister && <p role="status">{registration?.reason}</p>}
          <Button
            data-focusable
            variant="primary"
            disabled={busy || !canRegister}
            onClick={() => void select()}
          >
            <Icon glyph={FolderOpen} />
            Choose game folder
          </Button>
        </div>
      )}
      {(review?.kind === "register" || review?.kind === "relink") && (
        <RegisterExternalDialog
          key={`${port.id}:${review.path}:${generation}`}
          port={port}
          mode={review.kind}
          path={review.path}
          generation={generation}
          close={() => setReview(undefined)}
          onChanged={onChanged}
        />
      )}
      {review?.kind === "remove" && (
        <RemoveExternalDialog
          key={`${port.id}:${registered?.id}:${generation}`}
          port={port}
          generation={generation}
          close={() => setReview(undefined)}
          onChanged={onChanged}
        />
      )}
    </>
  );
}

type SelectedLaunch = { executable: string; workingDirectory: string; arguments: string[] };

type UserSelectedRuntimeProps = Omit<ExternalRuntimeControlProps, "port"> & {
  port: CatalogEntry;
  devicePlatform?: PortDefinition["platforms"][number] | undefined;
  listingStatus?: PortListingStatus | undefined;
  initialDirectory?: string | undefined;
  openGuide?: ((url: string) => Promise<void>) | undefined;
};

export function UserSelectedRuntimeControl(props: UserSelectedRuntimeProps) {
  const owner = useOperationPresentation();
  if (owner?.generation === props.generation && owner.unreadExternalPorts?.has(props.port.id))
    return <ExternalRegistrationReadback />;
  const scope = JSON.stringify([
    props.port.id,
    props.generation,
    props.status?.external_runtime,
    props.initialDirectory,
    props.port.pendingSetup?.id,
    props.port.pendingSetup?.state,
    props.port.listing?.project_url ?? props.port.project_url,
    props.libraryRoot,
  ]);
  return <UserSelectedRuntimeEditor key={scope} {...props} scope={scope} />;
}

function useUserSelectedRuntimeEditor({
  port,
  devicePlatform,
  status,
  generation,
  busy,
  onChanged,
  listingStatus,
  initialDirectory,
  libraryRoot,
  openGuide,
  scope,
}: UserSelectedRuntimeProps & { scope: string }) {
  const workingDirectoryId = useId();
  const launchDetailsId = useId();
  const registered = status?.external_runtime;
  const finishingDownload = port.pendingSetup?.state === "downloaded";
  const workspaceDrafts = useSetupLaunchDrafts();
  const pendingId = port.pendingSetup?.id;
  const drafts = pendingId ? undefined : workspaceDrafts;
  const slot = port.id;
  const [restored] = useState(() => {
    const choice = drafts?.read(slot, scope);
    return choice ? { choice } : readSetupChoice(libraryRoot, port.id, pendingId);
  });
  useLayoutEffect(
    () => workspaceDrafts?.retireOtherTarget(slot, scope),
    [workspaceDrafts, slot, scope],
  );
  const [choiceWarning, setChoiceWarning] = useState(restored.warning);
  const defaults = initialRuntimeValues(restored, registered, finishingDownload, initialDirectory);
  const [executable, setExecutable] = useState(defaults.executable);
  const [workingDirectory, setWorkingDirectory] = useState(defaults.workingDirectory);
  const [argumentLines, setArgumentLines] = useState(defaults.argumentLines);
  const [argumentsEdited, setArgumentsEdited] = useState(defaults.argumentsEdited);
  const savedArguments = registered?.user_selected?.arguments ?? [];
  const preserveStructuredArguments =
    !argumentsEdited && savedArguments.some((argument) => !argument || /[\r\n]/u.test(argument));
  const [editing, setEditing] = useState(finishingDownload || Boolean(drafts && restored.choice));
  const [launchDetailsOpen, setLaunchDetailsOpen] = useState(!finishingDownload);
  const [selected, setSelected] = useState<SelectedLaunch>();
  const [removing, setRemoving] = useState(false);
  const [pickerError, setPickerError] = useState<unknown>();
  const targetEdited = useRef(restored.choice?.targetEdited ?? false);
  const markTargetEdited = () => {
    targetEdited.current = true;
  };
  const pendingState = port.pendingSetup?.state;
  const hasRegistered = Boolean(registered && !finishingDownload);
  const rememberSetup = (change: Partial<SetupChoice>) => {
    const choice = {
      executable,
      workingDirectory,
      argumentLines,
      argumentsEdited,
      targetEdited: targetEdited.current,
      ...change,
    };
    drafts?.write(slot, scope, choice);
    setChoiceWarning(writeSetupChoice(libraryRoot, port.id, pendingId, choice));
  };
  const clearDraft = () => drafts?.clear(slot, scope);
  const registrationChanged = () => {
    clearDraft();
    return onChanged?.();
  };
  const { suggestions, scanning, refreshTargets } = useRuntimeLaunchTargets({
    portId: port.id,
    pendingId,
    pendingState,
    hasRegistered,
    initialDirectory,
    generation,
    targetEdited,
    setExecutable,
    setWorkingDirectory,
    setPickerError,
  });
  const pickerRequests = useRef(new LatestRequestGeneration());
  useLayoutEffect(() => {
    const requests = pickerRequests.current;
    return () => {
      requests.begin();
    };
  }, []);
  const {
    removal,
    registration,
    assessment,
    requiresListingAssessment,
    canEdit,
    removeAssessment,
    canRemove,
  } = runtimeEditPermissions(port, status, listingStatus);
  const chooseExecutable = async () => {
    targetEdited.current = true;
    const request = pickerRequests.current.begin();
    setPickerError(undefined);
    try {
      const path = await pickHostToolExecutable("game", executable || workingDirectory);
      if (pickerRequests.current.isCurrent(request) && typeof path === "string") {
        const parent = path.slice(0, Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")));
        const platform = devicePlatform ?? registered?.platform;
        const bundle = path.slice(parent.length + 1);
        const reviewedBundle =
          (platform === "macos-aarch64" || platform === "macos-x86-64") &&
          path.startsWith("/") &&
          port.definition?.executable_hints?.[platform]?.some((hint) =>
            hint.startsWith(`${bundle}/Contents/MacOS/`),
          );
        const directory = reviewedBundle ? `${path}/Contents/MacOS` : parent;
        setExecutable(path);
        setWorkingDirectory(directory);
        rememberSetup({ executable: path, workingDirectory: directory });
      }
    } catch (value) {
      if (pickerRequests.current.isCurrent(request)) setPickerError(value);
    }
  };
  const chooseDirectory = async () => {
    targetEdited.current = true;
    const request = pickerRequests.current.begin();
    setPickerError(undefined);
    try {
      const path = await pickInstallFolder(workingDirectory);
      if (pickerRequests.current.isCurrent(request) && typeof path === "string") {
        setWorkingDirectory(path);
        rememberSetup({ workingDirectory: path });
      }
    } catch (value) {
      if (pickerRequests.current.isCurrent(request)) setPickerError(value);
    }
  };
  return {
    port,
    generation,
    busy,
    onChanged: registrationChanged,
    clearDraft,
    workingDirectoryId,
    launchDetailsId,
    registered,
    finishingDownload,
    choiceWarning,
    executable,
    setExecutable,
    workingDirectory,
    setWorkingDirectory,
    argumentLines,
    setArgumentLines,
    argumentsEdited,
    setArgumentsEdited,
    savedArguments,
    preserveStructuredArguments,
    editing,
    setEditing,
    launchDetailsOpen,
    setLaunchDetailsOpen,
    selected,
    setSelected,
    removing,
    setRemoving,
    pickerError,
    suggestions,
    scanning,
    markTargetEdited,
    pendingId,
    pendingState,
    rememberSetup,
    refreshTargets,
    pickerRequests,
    removal,
    registration,
    assessment,
    requiresListingAssessment,
    canEdit,
    removeAssessment,
    canRemove,
    chooseExecutable,
    chooseDirectory,
    openGuide,
  };
}

function UserSelectedRuntimeEditor(props: Parameters<typeof useUserSelectedRuntimeEditor>[0]) {
  return <UserSelectedRuntimeEditorView {...useUserSelectedRuntimeEditor(props)} />;
}

function UserSelectedRuntimeEditorView(model: ReturnType<typeof useUserSelectedRuntimeEditor>) {
  return (
    <section className="grid gap-3" aria-label="Your existing installation">
      <ActionReviewFailure error={model.pickerError} />
      {model.choiceWarning && (
        <p role="status" className="text-sm">
          {model.choiceWarning}
        </p>
      )}
      {<RuntimeRegistrationForm {...model} />}
      {model.selected && (
        <SelectedRuntimeDialog
          port={model.port}
          generation={model.generation}
          selected={model.selected}
          relink={Boolean(model.registered)}
          close={() => model.setSelected(undefined)}
          onChanged={model.onChanged}
        />
      )}
      {model.removing && (
        <RemoveExternalDialog
          port={model.port}
          generation={model.generation}
          close={() => model.setRemoving(false)}
          onChanged={model.onChanged}
        />
      )}
    </section>
  );
}

export function RuntimeLaunchFacts({
  executable,
  workingDirectory,
  launchArguments,
}: {
  executable: string;
  workingDirectory: string;
  launchArguments?: readonly string[] | undefined;
}) {
  return (
    <dl className="grid min-w-0 gap-2 [overflow-wrap:anywhere]">
      <dt>Game program</dt>
      <dd dir="ltr" className="path-value whitespace-normal">
        {executable}
      </dd>
      <dt>Start in folder</dt>
      <dd dir="ltr" className="path-value whitespace-normal">
        {workingDirectory}
      </dd>
      {launchArguments && (
        <>
          <dt>Launch options (advanced)</dt>
          <dd>
            {launchArguments.length
              ? launchArguments.map((argument, index) => (
                  <div key={index}>
                    <span className="text-xs text-pc-muted-foreground">Argument {index + 1}</span>
                    {argument ? (
                      <code dir="ltr" className="block whitespace-pre-wrap">
                        {argument}
                      </code>
                    ) : (
                      <span className="block">Empty argument</span>
                    )}
                  </div>
                ))
              : "None"}
          </dd>
        </>
      )}
    </dl>
  );
}

function ExternalRegistrationReadback() {
  return (
    <p role="status">
      Launch details saved. Waiting for the library to confirm the current registration.
    </p>
  );
}

function useExternalRegistration(
  port: Pick<PortDefinition, "id" | "name">,
  generation: number,
  relink: boolean,
) {
  const owner = useOperationPresentation();
  const run = async (
    apply: () => Promise<ExternalRuntimeRecord | null>,
    onChanged?: () => void | Promise<unknown>,
  ) => {
    const task = async () => {
      const record = await apply();
      if (record && (!record.id || record.port_id !== port.id))
        throw new Error(
          "Portcove could not confirm the registration for this game. Refresh the library.",
        );
      return record;
    };
    if (!owner?.perform) {
      const result = await task();
      if (result) void onChanged?.();
      return result;
    }
    const action = relink ? "Save external launch details" : "Register external installation";
    return owner.perform(action, task, {
      ...(onChanged
        ? {
            invalidateDiagnostics: false,
            refresh: async (record) => {
              if (record) await onChanged();
            },
          }
        : {}),
      cancelledResult: (result) => result === null,
      externalRegistrationResult: (result) => result ?? undefined,
      context: {
        ...targetInvocationContext(
          action,
          { kind: "port", id: port.id, label: gameIdentityLabel(port) },
          generation,
        ),
        operation: "register_external",
      },
      propagateFailure: true,
    });
  };
  return run;
}

function selectedRuntimeConfirmLabel(finished: boolean, inline: boolean, relink: boolean) {
  if (finished) return "Added";
  if (inline) return relink ? "Use downloaded copy" : "Finish adding game";
  return relink ? "Save launch details" : "Use this installation";
}

function SelectedRuntimeDialog({
  port,
  generation,
  selected,
  relink,
  close,
  onChanged,
  inline = false,
  busy = false,
}: {
  port: Pick<PortDefinition, "id" | "name">;
  generation: number;
  selected: SelectedLaunch;
  relink: boolean;
  inline?: boolean;
  busy?: boolean;
  close: () => void;
  onChanged?: (() => void | Promise<unknown>) | undefined;
}) {
  const cancelButton = useRef<HTMLButtonElement>(null);
  const register = useExternalRegistration(port, generation, relink);
  const [finished, setFinished] = useState(false);
  const { preview, pending, error, review, execute, dismiss } = useActionReview({
    identity: JSON.stringify([port.id, generation, selected, relink]),
    retainOnCancel: true,
    load: async () => {
      if (relink) {
        const value = await desktopApi.previewUserSelectedRuntimeRelink(
          port.id,
          selected.executable,
          selected.workingDirectory,
          selected.arguments,
          generation,
        );
        return { ...value.proposed, preview_sha256: value.preview_sha256 };
      }
      return desktopApi.previewUserSelectedRuntime(
        port.id,
        selected.executable,
        selected.workingDirectory,
        selected.arguments,
        generation,
      );
    },
    apply: async (value) => {
      const mutate = relink
        ? desktopApi.relinkUserSelectedRuntime
        : desktopApi.registerUserSelectedRuntime;
      const record = await register(
        () =>
          mutate(
            port.id,
            selected.executable,
            selected.workingDirectory,
            selected.arguments,
            value.preview_sha256,
            generation,
          ),
        onChanged,
      );
      if (record) setFinished(true);
      return record ? true : record === null ? "cancelled" : false;
    },
    close,
    failureMessage:
      "Portcove couldn't register these launch details. Review the selected executable and working directory.",
  });
  const launchArguments = preview?.user_selected?.arguments ?? selected.arguments;
  const content = (
    <>
      {inline ? (
        <p className="text-sm">
          Add this game to Portcove. It won’t start until you choose Play. You or upstream provide
          updates; Portcove does not authenticate, replace, back up or delete these external files.
          {relink &&
            " This changes the saved launch target; the previous copy stays untouched and can be selected again."}
        </p>
      ) : (
        <>
          <DialogTitle>
            {relink ? "Change launch details for" : "Use this"} {gameIdentityLabel(port)}
            {relink ? "?" : " installation?"}
          </DialogTitle>
          <DialogDescription id="selected-runtime-description">
            You selected this executable. Portcove has not authenticated it as an official package.
            You’ll handle setup and updates yourself, or through the game’s own launcher. Portcove
            saves launch details and can remove their registration. It will not replace, back up,
            restore, roll back or delete the external files. Changing the target leaves the previous
            copy untouched.
          </DialogDescription>
        </>
      )}
      <RuntimeLaunchFacts
        executable={preview?.executable ?? selected.executable}
        workingDirectory={preview?.path ?? selected.workingDirectory}
        launchArguments={launchArguments}
      />
      {pending === "review" && <p role="status">Checking executable and paths…</p>}
      <ActionReviewFailure error={error} />
      <DialogFooter>
        {!inline && (
          <ReviewCancelButton
            cancelRef={cancelButton}
            pending={pending === "apply"}
            dismiss={dismiss}
          />
        )}
        {preview ? (
          <Button
            variant="primary"
            disabled={Boolean(pending) || finished || busy}
            onClick={() => void execute()}
          >
            {selectedRuntimeConfirmLabel(finished, inline, relink)}
          </Button>
        ) : (
          <Button disabled={Boolean(pending)} onClick={() => void review()}>
            Check again
          </Button>
        )}
      </DialogFooter>
    </>
  );
  if (inline)
    return (
      <section aria-label="Finish setup" className="grid gap-3">
        {content}
      </section>
    );
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) dismiss();
      }}
    >
      <DialogContent
        initialFocus={cancelButton}
        showCloseButton={false}
        aria-describedby="selected-runtime-description"
      >
        {content}
      </DialogContent>
    </Dialog>
  );
}

/** Core emits both digests only when the accepted external release check fails. */
function isExternalRuntimeDigestMismatch(error: unknown) {
  if (typeof error !== "object" || !error || !("code" in error) || error.code !== "verification")
    return false;
  const context = failurePresentation(error)?.technical_context;
  const expected = context?.expected_tree_sha256;
  const actual = context?.actual_tree_sha256;
  const digest = /^[a-f0-9]{64}$/i;
  return (
    typeof expected === "string" &&
    typeof actual === "string" &&
    digest.test(expected) &&
    digest.test(actual) &&
    expected.toLowerCase() !== actual.toLowerCase()
  );
}

function RegisterExternalDialog({
  port,
  mode,
  path,
  generation,
  close,
  onChanged,
}: {
  port: PortDefinition;
  mode: "register" | "relink";
  path: string;
  generation: number;
  close: () => void;
  onChanged?: (() => void | Promise<unknown>) | undefined;
}) {
  const cancelButton = useRef<HTMLButtonElement>(null);
  const register = useExternalRegistration(port, generation, mode === "relink");
  const { preview, pending, error, failurePhase, review, execute, dismiss } = useActionReview({
    identity: JSON.stringify([mode, port.id, path, generation]),
    retainOnCancel: true,
    load: async (): Promise<ExternalRuntimePreview & { previous_path?: string }> => {
      if (mode === "relink") {
        const relink = await desktopApi.previewExternalRuntimeRelink(port.id, path, generation);
        if (relink.proposed.shared_preferences)
          sharedRuntimeDisclosure(relink.proposed.shared_preferences);
        return {
          ...relink.proposed,
          preview_sha256: relink.preview_sha256,
          previous_path: relink.previous_path,
        };
      }
      const value = await desktopApi.previewExternalRuntime(port.id, path, generation);
      if (value.shared_preferences) sharedRuntimeDisclosure(value.shared_preferences);
      return value;
    },
    apply: async (preview) => {
      if (preview.shared_preferences) sharedRuntimeDisclosure(preview.shared_preferences);
      const mutate =
        mode === "relink" ? desktopApi.relinkExternalRuntime : desktopApi.registerExternalRuntime;
      const record = await register(
        () => mutate(port.id, path, preview.preview_sha256, generation),
        onChanged,
      );
      return record ? true : record === null ? "cancelled" : false;
    },
    close,
    failureMessage:
      "Portcove couldn't use this installation. Check the folder before trying again.",
  });
  const mismatchedPreview = failurePhase === "review" && isExternalRuntimeDigestMismatch(error);
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) dismiss();
      }}
    >
      <DialogContent
        initialFocus={cancelButton}
        showCloseButton={false}
        aria-describedby="external-register-description"
      >
        <DialogTitle>
          {mode === "relink"
            ? `Change game folder for ${gameIdentityLabel(port)}?`
            : `Use this ${gameIdentityLabel(port)} installation?`}
        </DialogTitle>
        <DialogDescription id="external-register-description">
          Portcove will save this location and check the required files before each launch. It will
          not copy, update, back up, or delete the external folder.
        </DialogDescription>
        {pending === "review" && <p role="status">Checking runtime files…</p>}
        {preview?.previous_path && (
          <div className="grid min-w-0 gap-2">
            <p>Previous folder:</p>
            <code dir="ltr" className="path-value block w-full whitespace-normal">
              {preview.previous_path}
            </code>
            <p>Its files stay where they are.</p>
          </div>
        )}
        {preview && (
          <div
            className="metadata grid grid-cols-2 gap-[10px]"
            aria-label="External runtime review"
          >
            <span className="min-w-0 rounded-pc-md bg-[var(--color-bg-subtle)] p-[12px] text-[length:var(--text-xs)] [overflow-wrap:anywhere] text-[var(--color-text-secondary)]">
              <small className="mb-[5px] block text-[var(--color-text-muted)]">Version</small>
              {preview.version}
            </span>
            <span className="min-w-0 rounded-pc-md bg-[var(--color-bg-subtle)] p-[12px] text-[length:var(--text-xs)] [overflow-wrap:anywhere] text-[var(--color-text-secondary)]">
              <small className="mb-[5px] block text-[var(--color-text-muted)]">Checked files</small>
              {preview.immutable_file_count}
            </span>
            <span className="col-span-2 min-w-0 rounded-pc-md bg-[var(--color-bg-subtle)] p-[12px] text-[length:var(--text-xs)] text-[var(--color-text-secondary)]">
              <small className="mb-[5px] block text-[var(--color-text-muted)]">Folder</small>
              <code dir="ltr" className="path-value block w-full whitespace-normal">
                {preview.path}
              </code>
            </span>
            <span className="col-span-2 min-w-0 rounded-pc-md bg-[var(--color-bg-subtle)] p-[12px] text-[length:var(--text-xs)] text-[var(--color-text-secondary)]">
              <small className="mb-[5px] block text-[var(--color-text-muted)]">Game program</small>
              <code dir="ltr" className="path-value block w-full whitespace-normal">
                {preview.executable}
              </code>
            </span>
            {preview.shared_preferences && (
              <p className="col-span-2 [overflow-wrap:anywhere]">
                {sharedRuntimeDisclosure(preview.shared_preferences)}
              </p>
            )}
          </div>
        )}
        <ActionReviewFailure
          error={error}
          summary={
            mismatchedPreview
              ? "The files in this folder don’t match the required release. Prepare the required version and check again, or cancel to choose another folder."
              : undefined
          }
          showMutationSummary={!mismatchedPreview}
        />
        <DialogFooter>
          <ReviewCancelButton
            cancelRef={cancelButton}
            pending={pending === "apply"}
            dismiss={dismiss}
          />
          {!preview && (
            <Button data-focusable disabled={Boolean(pending)} onClick={() => void review()}>
              Check again
            </Button>
          )}
          {preview && (
            <Button data-focusable disabled={Boolean(pending)} onClick={() => void execute()}>
              {pending === "apply"
                ? "Saving location…"
                : mode === "relink"
                  ? "Change folder"
                  : "Use this installation"}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function RemoveExternalDialog({
  port,
  generation,
  close,
  onChanged,
}: {
  port: Pick<PortDefinition, "id" | "name">;
  generation: number;
  close: () => void;
  onChanged?: (() => void | Promise<unknown>) | undefined;
}) {
  const cancelButton = useRef<HTMLButtonElement>(null);
  const { preview, pending, error, review, execute, dismiss } = useActionReview({
    identity: `${port.id}:${generation}`,
    load: () => desktopApi.previewExternalRemoval(port.id, generation),
    apply: async (preview) => {
      const record = await desktopApi.removeExternalRuntime(
        port.id,
        preview.preview_sha256,
        generation,
      );
      if (record) void onChanged?.();
      return record ? true : "cancelled";
    },
    close,
    failureMessage:
      "Portcove couldn't stop using this installation. Check its current state before trying again.",
  });
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) dismiss();
      }}
    >
      <DialogContent
        initialFocus={cancelButton}
        showCloseButton={false}
        aria-describedby="external-remove-description"
      >
        <DialogTitle>Stop using this {gameIdentityLabel(port)} installation?</DialogTitle>
        <DialogDescription id="external-remove-description">
          This removes only Portcove's saved location. The files stay where they are, including
          settings and saves.
        </DialogDescription>
        {pending === "review" && <p role="status">Checking saved location…</p>}
        {preview && (
          <p>
            Files will stay in:{" "}
            <code dir="ltr" className="path-value block w-full whitespace-normal">
              {preview.path}
            </code>
          </p>
        )}
        <ActionReviewFailure error={error} />
        <DialogFooter>
          <ReviewCancelButton
            cancelRef={cancelButton}
            pending={pending === "apply"}
            dismiss={dismiss}
          />
          {!preview && (
            <Button data-focusable disabled={Boolean(pending)} onClick={() => void review()}>
              Check again
            </Button>
          )}
          {preview && (
            <Button
              data-focusable
              variant="destructive"
              disabled={Boolean(pending) || !preview.external_files_will_be_preserved}
              onClick={() => void execute()}
            >
              {pending === "apply" ? "Removing saved location…" : "Stop using this installation"}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function externalRegistration(status: PortStatus | undefined) {
  const registration = catalogSetupPresentation(status).routes.find(
    (action) => action.action === "register_external",
  );
  // Earlier status contracts omitted this projection or serialized an empty list.
  // A missing whole status or a partial current projection is not that legacy case.
  const legacyStatus =
    status !== undefined &&
    (status.port_actions === undefined ||
      (Array.isArray(status.port_actions) && status.port_actions.length === 0));
  const canRegister = legacyStatus || registration?.availability === "waiting";
  return { registration, canRegister };
}

function RuntimeArgumentEditor(
  model: Pick<
    ReturnType<typeof useUserSelectedRuntimeEditor>,
    | "busy"
    | "argumentLines"
    | "setArgumentLines"
    | "setArgumentsEdited"
    | "savedArguments"
    | "preserveStructuredArguments"
    | "rememberSetup"
  >,
) {
  return (
    <details>
      <summary data-focusable className="disclosure-pad-2 cursor-pointer font-medium">
        Advanced launch options
      </summary>
      {model.preserveStructuredArguments ? (
        <>
          <p className="text-sm">
            Your saved arguments include empty values or line breaks. They will be kept exactly when
            you change the executable or working directory. This editor can replace the list with
            one argument per line.
          </p>
          <pre dir="ltr" className="min-w-0 [overflow-wrap:anywhere] whitespace-pre-wrap">
            {JSON.stringify(model.savedArguments, null, 2)}
          </pre>
          <Button
            variant="outline"
            disabled={model.busy}
            onClick={() => {
              model.setArgumentLines("");
              model.setArgumentsEdited(true);
              model.rememberSetup({ argumentLines: "", argumentsEdited: true });
            }}
          >
            Replace saved arguments…
          </Button>
        </>
      ) : (
        <>
          <label className="grid gap-1">
            Launch options (advanced) (one per line, optional)
            <textarea
              dir="ltr"
              className="rounded-pc-md border border-pc-input bg-pc-surface p-2"
              value={model.argumentLines}
              disabled={model.busy}
              onChange={(event) => {
                model.setArgumentLines(event.target.value);
                model.setArgumentsEdited(true);
                model.rememberSetup({
                  argumentLines: event.target.value,
                  argumentsEdited: true,
                });
              }}
              rows={3}
            />
          </label>
          <p className="text-sm text-pc-muted-foreground">
            Enter each argument on a separate line. Spaces stay within one argument, and blank lines
            are empty arguments. Leave the entire field empty when no arguments are required.
          </p>
        </>
      )}
    </details>
  );
}

function RuntimeLaunchSuggestions({
  suggestions,
  ...model
}: Pick<
  ReturnType<typeof useUserSelectedRuntimeEditor>,
  | "busy"
  | "executable"
  | "setExecutable"
  | "workingDirectory"
  | "setWorkingDirectory"
  | "launchDetailsOpen"
  | "suggestions"
  | "scanning"
  | "markTargetEdited"
  | "pendingState"
  | "rememberSetup"
  | "refreshTargets"
  | "canEdit"
>) {
  return (
    model.pendingState === "downloaded" && (
      <div className="grid min-w-0 gap-2" aria-label="Launch target suggestions">
        <Button
          variant="outline"
          disabled={model.busy || model.scanning || !model.canEdit}
          onClick={() => void model.refreshTargets()}
        >
          {model.scanning ? "Looking for launch targets…" : "Refresh launch suggestions"}
        </Button>
        {suggestions && (
          <>
            <p role="status">{suggestions.explanation}</p>
            {suggestions.candidates.length > 0 &&
              (!suggestions.recommended_executable || model.launchDetailsOpen) && (
                <ChoiceSelect
                  label="Launch target"
                  value={model.executable}
                  disabled={model.busy || !model.canEdit}
                  options={[
                    { value: "", label: "Choose a native application…" },
                    ...(model.executable &&
                    !suggestions.candidates.some(
                      (candidate) => candidate.executable === model.executable,
                    )
                      ? [{ value: model.executable, label: "Selected game program" }]
                      : []),
                    ...suggestions.candidates.map((candidate) => ({
                      value: candidate.executable,
                      label: `${candidate.executable}${candidate.supporting_program ? " · Supporting program" : ""}`,
                    })),
                  ]}
                  onChange={(value) => {
                    const candidate = suggestions.candidates.find(
                      (item) => item.executable === value,
                    );
                    model.markTargetEdited();
                    model.setExecutable(value);
                    if (candidate) model.setWorkingDirectory(candidate.working_directory);
                    model.rememberSetup({
                      executable: value,
                      workingDirectory: candidate?.working_directory ?? model.workingDirectory,
                    });
                  }}
                />
              )}
            {model.executable === suggestions.recommended_executable && (
              <p className="[overflow-wrap:anywhere]">
                Game or launcher:{" "}
                <code dir="ltr" className="path-value block w-full whitespace-normal">
                  {model.executable}
                </code>
              </p>
            )}
          </>
        )}
      </div>
    )
  );
}

function RuntimeRegistrationForm({
  registered,
  ...model
}: Pick<
  ReturnType<typeof useUserSelectedRuntimeEditor>,
  | "port"
  | "generation"
  | "busy"
  | "onChanged"
  | "clearDraft"
  | "workingDirectoryId"
  | "launchDetailsId"
  | "registered"
  | "finishingDownload"
  | "executable"
  | "setExecutable"
  | "workingDirectory"
  | "setWorkingDirectory"
  | "argumentLines"
  | "setArgumentLines"
  | "argumentsEdited"
  | "setArgumentsEdited"
  | "savedArguments"
  | "preserveStructuredArguments"
  | "editing"
  | "setEditing"
  | "launchDetailsOpen"
  | "setLaunchDetailsOpen"
  | "setSelected"
  | "setRemoving"
  | "suggestions"
  | "scanning"
  | "markTargetEdited"
  | "pendingId"
  | "pendingState"
  | "rememberSetup"
  | "refreshTargets"
  | "pickerRequests"
  | "removal"
  | "registration"
  | "assessment"
  | "requiresListingAssessment"
  | "canEdit"
  | "removeAssessment"
  | "canRemove"
  | "chooseExecutable"
  | "chooseDirectory"
  | "openGuide"
>) {
  return registered && !model.editing ? (
    <ExistingRuntimeActions {...{ registered, model }} />
  ) : (
    <>
      <h3 className="font-semibold">
        {model.pendingId
          ? "Finish downloaded setup"
          : registered
            ? "Edit launch details"
            : "Use your existing installation"}
      </h3>
      <p>
        Confirm the game executable or its supported native launcher. You or upstream provide
        runtime updates. Adding it saves launch details; Play remains a separate action.
      </p>
      <AuthoredPreparationGuidance port={model.port} openGuide={model.openGuide} />
      {<RuntimeLaunchSuggestions {...model} />}
      {model.executable && model.executable !== model.suggestions?.recommended_executable && (
        <p className="[overflow-wrap:anywhere]">
          Game or launcher:{" "}
          <code dir="ltr" className="path-value block w-full whitespace-normal">
            {model.executable}
          </code>
        </p>
      )}
      <Button
        data-focusable
        variant="outline"
        aria-expanded={model.launchDetailsOpen || !model.executable}
        aria-controls={model.launchDetailsId}
        onClick={() => model.setLaunchDetailsOpen((value) => !value)}
      >
        Change launch details
      </Button>
      {<RuntimeLaunchDetails {...model} />}
      <p>
        Only choose an executable you trust. Portcove has not authenticated your selected files as
        an official package. Removing this registration preserves every external file.
      </p>
      {!model.canEdit && (
        <p role="status">
          {model.requiresListingAssessment ? model.assessment.reason : model.registration?.reason}
        </p>
      )}
      {<RuntimeReviewActions {...model} registered={registered} />}
      {registered && (
        <Button
          data-focusable
          variant="ghost"
          onClick={() => {
            model.pickerRequests.current.begin();
            model.clearDraft();
            model.setExecutable(registered.executable);
            model.setWorkingDirectory(registered.path);
            model.setArgumentLines(registered.user_selected?.arguments.join("\n") ?? "");
            model.setArgumentsEdited(false);
            model.setEditing(false);
          }}
        >
          Cancel editing
        </Button>
      )}
    </>
  );
}

function RuntimeLaunchDetails(
  model: Pick<
    ReturnType<typeof useUserSelectedRuntimeEditor>,
    | "busy"
    | "workingDirectoryId"
    | "launchDetailsId"
    | "executable"
    | "workingDirectory"
    | "setWorkingDirectory"
    | "argumentLines"
    | "setArgumentLines"
    | "setArgumentsEdited"
    | "savedArguments"
    | "preserveStructuredArguments"
    | "launchDetailsOpen"
    | "markTargetEdited"
    | "rememberSetup"
    | "canEdit"
    | "chooseExecutable"
    | "chooseDirectory"
  >,
) {
  return (
    (model.launchDetailsOpen || !model.executable) && (
      <div id={model.launchDetailsId} className="grid gap-3 pt-2">
        <Button
          variant="outline"
          data-focusable
          disabled={model.busy || !model.canEdit}
          onClick={() => void model.chooseExecutable()}
        >
          Choose game executable…
        </Button>
        {model.executable && (
          <p className="[overflow-wrap:anywhere]">
            Game program:{" "}
            <code dir="ltr" className="path-value block w-full whitespace-normal">
              {model.executable}
            </code>
          </p>
        )}
        <label className="grid gap-1" htmlFor={model.workingDirectoryId}>
          Start in folder
          <Input
            id={model.workingDirectoryId}
            dir="ltr"
            aria-label="Start in folder"
            value={model.workingDirectory}
            disabled={model.busy}
            onValueChange={(value) => {
              model.markTargetEdited();
              model.setWorkingDirectory(value);
              model.rememberSetup({ workingDirectory: value });
            }}
          />
        </label>
        <p className="text-sm text-pc-muted-foreground">
          This is the folder the game starts in. Use the folder named in the upstream setup
          instructions, or keep the executable's folder when no other folder is required.
        </p>
        <Button
          variant="outline"
          data-focusable
          disabled={model.busy}
          onClick={() => void model.chooseDirectory()}
        >
          Choose working directory…
        </Button>
        <RuntimeArgumentEditor {...model} />
      </div>
    )
  );
}

function RuntimeReviewActions(
  model: Pick<
    ReturnType<typeof useUserSelectedRuntimeEditor>,
    | "port"
    | "generation"
    | "busy"
    | "onChanged"
    | "registered"
    | "finishingDownload"
    | "executable"
    | "workingDirectory"
    | "argumentLines"
    | "argumentsEdited"
    | "savedArguments"
    | "launchDetailsOpen"
    | "setSelected"
    | "scanning"
    | "canEdit"
  >,
) {
  return model.finishingDownload &&
    model.executable &&
    model.workingDirectory &&
    model.canEdit &&
    !model.launchDetailsOpen ? (
    <SelectedRuntimeDialog
      key={JSON.stringify([
        model.executable,
        model.workingDirectory,
        model.argumentLines,
        model.argumentsEdited,
      ])}
      inline
      busy={model.busy || model.scanning}
      port={model.port}
      generation={model.generation}
      selected={{
        executable: model.executable,
        workingDirectory: model.workingDirectory,
        arguments: model.argumentsEdited
          ? model.argumentLines
            ? model.argumentLines.split(/\r?\n/u)
            : []
          : [...model.savedArguments],
      }}
      relink={Boolean(model.registered)}
      close={() => undefined}
      onChanged={model.onChanged}
    />
  ) : (
    <Button
      data-focusable
      disabled={model.busy || !model.canEdit || !model.executable || !model.workingDirectory}
      onClick={() =>
        model.setSelected({
          executable: model.executable,
          workingDirectory: model.workingDirectory,
          arguments: model.argumentsEdited
            ? model.argumentLines
              ? model.argumentLines.split(/\r?\n/u)
              : []
            : [...model.savedArguments],
        })
      }
    >
      Review launch details
    </Button>
  );
}

function useRuntimeLaunchTargets({
  portId,
  pendingId,
  pendingState,
  hasRegistered,
  initialDirectory,
  generation,
  targetEdited,
  setExecutable,
  setWorkingDirectory,
  setPickerError,
}: {
  portId: string;
  pendingId: string | undefined;
  pendingState: string | undefined;
  hasRegistered: boolean;
  initialDirectory: string | undefined;
  generation: number;
  targetEdited: import("react").RefObject<boolean>;
  setExecutable: import("react").Dispatch<import("react").SetStateAction<string>>;
  setWorkingDirectory: import("react").Dispatch<import("react").SetStateAction<string>>;
  setPickerError: import("react").Dispatch<import("react").SetStateAction<unknown>>;
}) {
  const [suggestions, setSuggestions] = useState<import("../types").SetupLaunchTargets>();
  const [scanning, setScanning] = useState(pendingState === "downloaded");
  const discoveryRequests = useRef(new LatestRequestGeneration());
  const discoveryInFlight = useRef<Promise<void> | undefined>(undefined);
  const loadTargets = useCallback(() => {
    if (!pendingId || hasRegistered || pendingState !== "downloaded") return Promise.resolve();
    if (discoveryInFlight.current) return discoveryInFlight.current;
    const request = discoveryRequests.current.begin();
    setScanning(true);
    const task = Promise.resolve()
      .then(() => desktopApi.discoverSetupLaunchTargets(portId, pendingId, generation))
      .then((next) => {
        if (!discoveryRequests.current.isCurrent(request)) return;
        if (next.port_id !== portId || next.pending_id !== pendingId)
          throw new Error("Setup changed. Refresh this game before continuing.");
        setSuggestions(next);
        setPickerError(undefined);
        const recommended = next.candidates.find(
          (candidate) => candidate.executable === next.recommended_executable,
        );
        if (!targetEdited.current) {
          setExecutable(recommended?.executable ?? "");
          setWorkingDirectory(recommended?.working_directory ?? initialDirectory ?? "");
        }
      })
      .catch((failure: unknown) => {
        if (discoveryRequests.current.isCurrent(request)) {
          setPickerError(failure);
          if (!targetEdited.current) {
            setExecutable("");
            setWorkingDirectory(initialDirectory ?? "");
          }
        }
      })
      .finally(() => {
        if (discoveryInFlight.current === task) discoveryInFlight.current = undefined;
        if (discoveryRequests.current.isCurrent(request)) setScanning(false);
      });
    discoveryInFlight.current = task;
    return task;
  }, [
    generation,
    hasRegistered,
    initialDirectory,
    pendingId,
    pendingState,
    portId,
    targetEdited,
    setExecutable,
    setWorkingDirectory,
    setPickerError,
  ]);
  const refreshTargets = () => {
    setScanning(true);
    setPickerError(undefined);
    return loadTargets();
  };
  useEffect(() => {
    void loadTargets();
    const refreshOnReturn = () => {
      if (document.visibilityState === "visible") void loadTargets();
    };
    window.addEventListener("focus", refreshOnReturn);
    document.addEventListener("visibilitychange", refreshOnReturn);
    const requests = discoveryRequests.current;
    return () => {
      requests.begin();
      discoveryInFlight.current = undefined;
      window.removeEventListener("focus", refreshOnReturn);
      document.removeEventListener("visibilitychange", refreshOnReturn);
    };
  }, [loadTargets]);
  return { suggestions, scanning, refreshTargets };
}

function runtimeEditPermissions(
  port: UserSelectedRuntimeProps["port"],
  status: UserSelectedRuntimeProps["status"],
  listingStatus: UserSelectedRuntimeProps["listingStatus"],
) {
  const registered = status?.external_runtime;
  const removal = removalReviewPresentation(status, "remove_external");
  const { registration, canRegister } = externalRegistration(status);
  const requestedAction = registered ? "relink-existing" : "attach-existing";
  const assessment = listingActionAssessment(listingStatus, requestedAction);
  const requiresListingAssessment = Boolean(listingStatus || !port.release);
  const canEdit = requiresListingAssessment
    ? assessment.allowed
    : registered
      ? Boolean(registered.user_selected)
      : canRegister;
  const removeAssessment = listingActionAssessment(listingStatus, "remove-registration");
  const canRemove = requiresListingAssessment ? removeAssessment.allowed : !removal.blocked;
  return {
    removal,
    registration,
    assessment,
    requiresListingAssessment,
    canEdit,
    removeAssessment,
    canRemove,
  };
}

function ExistingRuntimeActions({
  registered,
  model,
}: Pick<
  {
    model: Omit<Parameters<typeof RuntimeRegistrationForm>[0], "registered">;
    registered: NonNullable<Parameters<typeof RuntimeRegistrationForm>[0]["registered"]>;
  },
  "registered" | "model"
>) {
  return (
    <>
      <p>
        You or the upstream launcher manage this installation and its updates. Portcove launches
        using these details:
      </p>
      <dl className="grid min-w-0 gap-3">
        <div className="min-w-0">
          <dt>Game program</dt>
          <dd dir="ltr" className="path-value font-mono whitespace-normal">
            {registered.executable}
          </dd>
        </div>
        <div className="min-w-0">
          <dt>Start in folder</dt>
          <dd dir="ltr" className="path-value font-mono whitespace-normal">
            {registered.path}
          </dd>
        </div>
        {registered.setup_download && (
          <div className="min-w-0">
            <dt>Last recorded setup download</dt>
            <dd dir="auto" className="path-value font-mono whitespace-normal">
              {registered.setup_download.filename}
            </dd>
            <dd>
              Release <bdi>{registered.setup_download.release_tag}</bdi>
            </dd>
          </div>
        )}
      </dl>
      <p>
        It does not manage its files, settings or saves.
        {registered.user_selected && " It does not authenticate it as an official package."}
      </p>
      <Button
        variant="outline"
        data-focusable
        data-external-runtime-next-action
        disabled={model.busy || !model.canEdit}
        onClick={() => model.setEditing(true)}
      >
        Edit launch details…
      </Button>
      <Button
        variant="outline"
        data-focusable
        disabled={model.busy || !model.canRemove}
        onClick={() => model.setRemoving(true)}
      >
        Remove registration
      </Button>
      {!model.canEdit && <p role="status">{model.assessment.reason}</p>}
      {!model.canRemove &&
        (model.canEdit ||
          (model.requiresListingAssessment
            ? model.removeAssessment.reason
            : model.removal.reason) !== model.assessment.reason) && (
          <p role="status">
            {model.requiresListingAssessment ? model.removeAssessment.reason : model.removal.reason}
          </p>
        )}
    </>
  );
}

function initialRuntimeValues(
  restored: ReturnType<typeof readSetupChoice>,
  registered: NonNullable<UserSelectedRuntimeProps["status"]>["external_runtime"] | undefined,
  finishingDownload: boolean,
  initialDirectory: string | undefined,
) {
  return {
    executable:
      restored.choice?.executable ?? (finishingDownload ? "" : (registered?.executable ?? "")),
    workingDirectory:
      restored.choice?.workingDirectory ??
      (finishingDownload ? (initialDirectory ?? "") : (registered?.path ?? initialDirectory ?? "")),
    argumentLines:
      restored.choice?.argumentLines ?? registered?.user_selected?.arguments.join("\n") ?? "",
    argumentsEdited: restored.choice?.argumentsEdited ?? false,
  };
}
