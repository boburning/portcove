import { countMessage } from "../localization";
import { ActionRow, MetadataGrid } from "./ui/patterns";
import {
  useCallback,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type Ref,
} from "react";
import { AlertTriangle, FolderOpen, HardDrive, RotateCcw, ShieldCheck } from "lucide-react";
import { desktopApi } from "../api";
import { pickGameOutputFolder } from "../file-picker";
import type {
  OutputDestinationPreview,
  OutputRelocationPlan,
  OutputRelocationResult,
  OutputRelocationStatus,
  PortOutputLocation,
} from "../types";
import { errorText, formatBytes } from "../view-model";
import { navigationScope } from "../focus";
import { Icon } from "./ui";
import { Button } from "./ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from "./ui/dialog";
import { Input } from "./ui/input";
import { Field } from "./ui/field";

const outputReviewClass =
  "output-location-review grid gap-3 rounded-pc-md border border-pc-border bg-[var(--color-bg-inset)] p-4";
const outputReviewTitleClass =
  "output-review-title flex flex-wrap items-start justify-between gap-3";
const outputCodeClass =
  "path-value block rounded-pc-md bg-[var(--color-bg-inset)] p-2 text-[var(--color-interactive-text)]";
const outputReviewCodeClass =
  "path-value block rounded-pc-md bg-[var(--color-bg-subtle)] p-2 text-[var(--color-interactive-text)]";
const outputReviewCopyClass =
  "m-0 flex items-center gap-2 text-xs text-[var(--color-text-secondary)]";
const outputProblemClass =
  "output-location-error m-0 flex items-start gap-2 text-xs leading-[var(--leading-relaxed)] text-pc-warning-foreground";

function OutputFact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-xs text-pc-muted-foreground uppercase">{label}</dt>
      <dd className="m-0 mt-1 text-xs [overflow-wrap:anywhere] text-[var(--color-text-secondary)]">
        {children}
      </dd>
    </div>
  );
}

type OutputLocationProps = {
  portId: string;
  gameName?: string | undefined;
  generation: number;
  busy?: string | undefined;
  onChanged?: (() => void) | undefined;
  onApplying?: (applying: boolean) => void;
};

export function OutputLocationControl(props: OutputLocationProps) {
  return (
    <BoundOutputLocationControl key={JSON.stringify([props.portId, props.generation])} {...props} />
  );
}

function BoundOutputLocationControl({
  portId,
  gameName,
  generation,
  busy,
  onChanged,
  onApplying,
}: OutputLocationProps) {
  const [location, setLocation] = useState<PortOutputLocation>();
  const [draft, setDraft] = useState("");
  const [currentPreview, setCurrentPreview] = useState<OutputDestinationPreview>();
  const [currentPreviewError, setCurrentPreviewError] = useState<string>();
  const [currentPreviewPending, setCurrentPreviewPending] = useState(true);
  const [preview, setPreview] = useState<OutputDestinationPreview>();
  const [relocation, setRelocation] = useState<OutputRelocationPlan>();
  const [relocationStatus, setRelocationStatus] = useState<OutputRelocationStatus>();
  const [relocationResult, setRelocationResult] = useState<OutputRelocationResult>();
  const [error, setError] = useState<string>();
  const [pending, setPending] = useState<"load" | "pick" | "review" | "apply" | undefined>("load");
  const request = useRef(0);
  const currentInspection = useRef(0);
  const applying = useRef(false);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const resetButton = useRef<HTMLButtonElement>(null);
  const retryButton = useRef<HTMLButtonElement>(null);
  const currentFolder = useRef<HTMLElement>(null);
  const loadFocusRequest = useRef<
    { request: number; scope: HTMLElement | Document; removedWhileFocused: boolean } | undefined
  >(undefined);
  // Capture focus before a successful retry is removed, without reclaiming a user's later choice.
  const captureRetryButton = useCallback((node: HTMLButtonElement | null) => {
    const previous = retryButton.current;
    const focus = loadFocusRequest.current;
    if (
      !node &&
      previous &&
      focus?.request === request.current &&
      document.activeElement === previous &&
      navigationScope() === focus.scope &&
      focus.scope.contains(previous)
    )
      focus.removedWhileFocused = true;
    retryButton.current = node;
  }, []);
  const focusReturn = useRef<"review" | "reset">("review");

  const inspectCurrentDestination = useCallback(
    async (nextLocation: PortOutputLocation) => {
      const currentRequest = ++currentInspection.current;
      setCurrentPreview(undefined);
      setCurrentPreviewError(undefined);
      setCurrentPreviewPending(true);
      try {
        const result = await desktopApi.previewOutputLocation(
          portId,
          nextLocation.configured_output_directory,
          generation,
        );
        if (currentInspection.current !== currentRequest) return;
        setCurrentPreview(result);
        setCurrentPreviewPending(false);
      } catch (value) {
        if (currentInspection.current !== currentRequest) return;
        setCurrentPreviewError(errorText(value));
        setCurrentPreviewPending(false);
      }
    },
    [generation, portId],
  );

  const loadLocation = useCallback(
    (focusAfterRead = false) => {
      const currentRequest = ++request.current;
      loadFocusRequest.current = focusAfterRead
        ? { request: currentRequest, scope: navigationScope(), removedWhileFocused: false }
        : undefined;
      currentInspection.current += 1;
      void Promise.all([
        desktopApi.outputLocation(portId, generation),
        desktopApi.outputRelocationStatus(portId, generation),
      ])
        .then(([result, status]) => {
          if (request.current !== currentRequest) return;
          setLocation(result);
          setRelocationStatus(status ?? undefined);
          setDraft(result.configured_output_directory ?? result.effective_output_directory);
          setPending(undefined);
          void inspectCurrentDestination(result);
        })
        .catch((value) => {
          if (request.current !== currentRequest) return;
          setError(errorText(value));
          setPending(undefined);
        });
    },
    [generation, inspectCurrentDestination, portId],
  );

  const finishApplying = useEffectEvent(() => {
    if (!applying.current) return;
    applying.current = false;
    onApplying?.(false);
  });

  useEffect(() => {
    loadLocation();
    return () => {
      request.current += 1;
      currentInspection.current += 1;
      loadFocusRequest.current = undefined;
      finishApplying();
    };
  }, [loadLocation]);

  useLayoutEffect(() => {
    if (pending === "load") return;
    const focus = loadFocusRequest.current;
    loadFocusRequest.current = undefined;
    const target = currentFolder.current;
    if (
      location &&
      target &&
      focus?.request === request.current &&
      focus.removedWhileFocused &&
      document.activeElement === document.body &&
      navigationScope() === focus.scope &&
      focus.scope.contains(target) &&
      target.getClientRects().length > 0 &&
      getComputedStyle(target).visibility !== "hidden" &&
      !target.closest("[inert], [hidden], [aria-hidden=true]")
    )
      target.focus();
  }, [location, pending]);

  const invalidate = (path: string) => {
    request.current += 1;
    setDraft(path);
    setPreview(undefined);
    setRelocation(undefined);
    setRelocationResult(undefined);
    setError(undefined);
    setPending(undefined);
  };

  const pick = async () => {
    const currentRequest = ++request.current;
    setPending("pick");
    setError(undefined);
    try {
      const path = await pickGameOutputFolder(draft);
      if (request.current !== currentRequest) return;
      setPending(undefined);
      if (path) invalidate(path);
    } catch (value) {
      if (request.current !== currentRequest) return;
      setPending(undefined);
      setError(errorText(value));
    }
  };

  const review = async (path: string | null) => {
    const selectedPath = path?.trim() ?? null;
    if (path !== null && !selectedPath) {
      setError("Choose an absolute install folder before reviewing the change.");
      return;
    }
    const currentRequest = ++request.current;
    focusReturn.current = path === null ? "reset" : "review";
    setPreview(undefined);
    setRelocation(undefined);
    setError(undefined);
    setPending("review");
    try {
      const result = await desktopApi.previewOutputLocation(portId, selectedPath, generation);
      if (request.current !== currentRequest) return;
      setPreview(result);
      setPending(undefined);
    } catch (value) {
      if (request.current !== currentRequest) return;
      setPending(undefined);
      setError(errorText(value));
    }
  };

  const reviewRelocation = async () => {
    if (!preview) return;
    focusReturn.current = "review";
    const reviewedDestination = preview.proposed.effective_output_directory;
    const currentRequest = ++request.current;
    setPending("review");
    setError(undefined);
    try {
      const result = await desktopApi.planOutputRelocation(portId, reviewedDestination, generation);
      if (request.current !== currentRequest) return;
      setRelocation(result);
      setPending(undefined);
    } catch (value) {
      if (request.current !== currentRequest) return;
      setPending(undefined);
      setPreview(undefined);
      setError(`${errorText(value)} Review the current destination again.`);
    }
  };

  const applyRelocation = async () => {
    if (!relocation) return;
    focusReturn.current = "review";
    const reviewed = relocation;
    const currentRequest = ++request.current;
    setPending("apply");
    setError(undefined);
    applying.current = true;
    onApplying?.(true);
    try {
      const result = await desktopApi.relocateOutput(
        portId,
        reviewed.destination_root,
        reviewed.plan_sha256,
        generation,
      );
      if (request.current !== currentRequest) return;
      setLocation(result.output_location);
      setDraft(
        result.output_location.configured_output_directory ??
          result.output_location.effective_output_directory,
      );
      setRelocationResult(result);
      setRelocationStatus(undefined);
      setRelocation(undefined);
      setPreview(undefined);
      setPending(undefined);
      void inspectCurrentDestination(result.output_location);
      applying.current = false;
      onApplying?.(false);
      onChanged?.();
    } catch (value) {
      if (request.current !== currentRequest) return;
      setPending(undefined);
      setRelocation(undefined);
      setPreview(undefined);
      applying.current = false;
      onApplying?.(false);
      setError(`${errorText(value)} Review the current destination again.`);
    }
  };

  const apply = async () => {
    if (!preview) return;
    const reviewed = preview;
    const currentRequest = ++request.current;
    setPending("apply");
    setError(undefined);
    applying.current = true;
    onApplying?.(true);
    try {
      const result = reviewed.reset_to_default
        ? await desktopApi.resetOutputLocation(portId, reviewed.preview_sha256, generation)
        : await desktopApi.setOutputLocation(
            portId,
            reviewed.proposed.effective_output_directory,
            reviewed.preview_sha256,
            generation,
          );
      if (request.current !== currentRequest) return;
      // A confirmed reset removes the library-default trigger on this render.
      focusReturn.current = "review";
      setLocation(result);
      setDraft(result.configured_output_directory ?? result.effective_output_directory);
      setPreview(undefined);
      setPending(undefined);
      void inspectCurrentDestination(result);
      applying.current = false;
      onApplying?.(false);
      onChanged?.();
    } catch (value) {
      if (request.current !== currentRequest) return;
      setPending(undefined);
      setPreview(undefined);
      applying.current = false;
      onApplying?.(false);
      setError(`${errorText(value)} Review the current destination again.`);
    }
  };

  const cancelReview = () => {
    request.current += 1;
    setPreview(undefined);
    setRelocation(undefined);
    setError(undefined);
    setPending(undefined);
  };
  const finalReviewFocus = () =>
    (focusReturn.current === "reset" ? resetButton.current : null) ?? reviewButton.current;

  const controlsDisabled =
    !location || Boolean(busy) || pending === "load" || pending === "pick" || pending === "apply";
  const browseDisabled = controlsDisabled || pending === "review";
  return (
    <section
      className="output-location-control my-5 grid gap-3 rounded-pc-lg border border-pc-border bg-[var(--color-bg-subtle)] p-4"
      data-focus-group
      aria-labelledby={`output-location-${portId}`}
    >
      <CurrentOutputFolder
        portId={portId}
        location={location}
        folderRef={currentFolder}
        retryRef={captureRetryButton}
        loading={pending === "load"}
        onRetry={() => {
          setPending("load");
          setError(undefined);
          loadLocation(true);
        }}
      />
      {location && (
        <CurrentOutputDestination
          preview={currentPreview}
          pending={currentPreviewPending}
          error={currentPreviewError}
        />
      )}
      <p className="m-0 text-xs leading-[var(--leading-relaxed)] text-pc-muted-foreground">
        Future installs use this folder by default. Existing versions will not move. Relocation is a
        separate reviewed action.
      </p>
      <Field
        label="Folder for future installs"
        fieldError={
          preview && !preview.reset_to_default && preview.validation_errors.length > 0
            ? preview.validation_errors.join(" ")
            : undefined
        }
        description="Portcove will check whether this folder can be used. Checking does not create or move files."
      >
        <div className="grid min-w-0 gap-2 sm:grid-cols-[minmax(0,1fr)_auto] [&_input]:min-w-0">
          <Input
            id={`output-location-path-${portId}`}
            data-focusable
            value={draft}
            disabled={controlsDisabled}
            onChange={(event) => invalidate(event.target.value)}
          />
          <Button
            data-focusable
            variant="outline"
            type="button"
            disabled={browseDisabled}
            onClick={() => {
              void pick();
            }}
          >
            <Icon glyph={FolderOpen} />
            Browse
          </Button>
        </div>
      </Field>
      <ActionRow>
        <Button
          ref={reviewButton}
          data-focusable
          variant="primary"
          disabled={controlsDisabled || !draft.trim()}
          onClick={() => {
            void review(draft);
          }}
        >
          {pending === "review" ? "Checking folder…" : "Review future folder"}
        </Button>
        {location?.configured_output_directory && (
          <Button
            ref={resetButton}
            data-focusable
            variant="outline"
            disabled={browseDisabled}
            onClick={() => {
              void review(null);
            }}
          >
            <Icon glyph={RotateCcw} />
            Review library default
          </Button>
        )}
      </ActionRow>
      {preview && (
        <OutputLocationReview
          gameName={gameName}
          preview={preview}
          relocation={relocation}
          pending={pending}
          apply={() => {
            void apply();
          }}
          reviewRelocation={() => {
            void reviewRelocation();
          }}
          applyRelocation={() => {
            void applyRelocation();
          }}
          cancel={cancelReview}
          finalFocus={finalReviewFocus}
        />
      )}
      <OutputLocationStatus result={relocationResult} status={relocationStatus} error={error} />
    </section>
  );
}

function CurrentOutputFolder({
  portId,
  location,
  folderRef,
  retryRef,
  loading,
  onRetry,
}: {
  portId: string;
  location: PortOutputLocation | undefined;
  folderRef: Ref<HTMLElement>;
  retryRef: Ref<HTMLButtonElement>;
  loading: boolean;
  onRetry: () => void;
}) {
  const source = location ? outputSourceLabel(location.selection_source) : "Location not loaded";
  return (
    <>
      <div className="output-location-heading flex flex-wrap items-start justify-between gap-3">
        <div>
          <p className="eyebrow mb-1 text-[length:var(--text-xs)] font-bold tracking-[0.16em] text-[var(--color-primary-text)]">
            STORAGE LOCATION
          </p>
          <h3 id={`output-location-${portId}`} className="m-0 flex items-center gap-2 text-base">
            <Icon glyph={HardDrive} />
            Install folder
          </h3>
        </div>
        <span
          className={`output-location-source rounded-full px-2 py-1 text-xs font-bold ${location?.selection_source === "port_setting" ? "custom bg-[var(--color-interactive-subtle)] text-pc-interactive-foreground" : "inherited bg-[var(--color-bg-inset)] text-[var(--color-text-secondary)]"}`}
        >
          {source}
        </span>
      </div>
      {location ? (
        <code
          ref={folderRef}
          tabIndex={-1}
          dir="ltr"
          className={outputCodeClass}
          title={location.effective_output_directory}
        >
          {location.effective_output_directory}
        </code>
      ) : (
        <>
          <p className="m-0 rounded-pc-md bg-[var(--color-bg-inset)] p-2 text-xs text-[var(--color-interactive-text)]">
            {loading ? "Loading current folder…" : "Current folder unavailable"}
          </p>
          <ActionRow>
            <Button
              ref={retryRef}
              data-focusable
              variant="outline"
              type="button"
              aria-busy={loading}
              focusableWhenDisabled={loading}
              onClick={() => {
                if (!loading) onRetry();
              }}
            >
              <Icon glyph={RotateCcw} />
              {loading ? "Reading current folder…" : "Retry current folder"}
            </Button>
          </ActionRow>
        </>
      )}
    </>
  );
}

function CurrentOutputDestination({
  preview,
  pending,
  error,
}: {
  preview?: OutputDestinationPreview | undefined;
  pending: boolean;
  error?: string | undefined;
}) {
  const safe =
    preview?.availability === "available" &&
    preview.validation_errors.length === 0 &&
    ["library_default", "unclaimed", "owned_by_port"].includes(preview.ownership);
  const blocked = Boolean(preview) && !safe;
  const stateClass = safe ? "safe" : blocked ? "blocked" : "";
  return (
    <div
      className={`${outputReviewClass} current-output-destination ${stateClass} ${safe ? "border-[var(--color-success-border)]" : blocked ? "border-[var(--color-warning-border)] bg-pc-warning-subtle" : ""}`}
      role="group"
      aria-label="Current install folder"
    >
      <div className={outputReviewTitleClass} aria-live="polite">
        <strong>Current destination</strong>
        <span className="text-xs font-bold text-[var(--color-text-secondary)]">
          {pending
            ? "Checking availability…"
            : preview
              ? outputDestinationCheckLabel(preview.availability, safe)
              : "Availability not checked"}
        </span>
      </div>
      {preview && (
        <MetadataGrid className="max-[48rem]:grid-cols-1">
          <OutputFact label="Capacity">{outputCapacityLabel(preview)}</OutputFact>
          <OutputFact label="Ownership">{outputOwnershipLabel(preview.ownership)}</OutputFact>
        </MetadataGrid>
      )}
      {preview && preview.validation_errors.length > 0 && (
        <ul
          className="output-validation-errors m-0 pl-5 text-xs text-pc-warning-foreground"
          aria-label="Current destination problems"
        >
          {preview.validation_errors.map((message) => (
            <li key={message}>{message}</li>
          ))}
        </ul>
      )}
      {blocked && (
        <p className={outputReviewCopyClass}>
          <Icon glyph={AlertTriangle} size="sm" />
          This destination stays selected. Choose an available folder below and review the change
          before applying it.
        </p>
      )}
      {error && (
        <p className={outputProblemClass} role="status">
          <Icon glyph={AlertTriangle} size="sm" />
          Current availability could not be checked: {error}. You can still review this folder or
          choose another one below.
        </p>
      )}
    </div>
  );
}

function OutputLocationStatus({
  result,
  status,
  error,
}: {
  result?: OutputRelocationResult | undefined;
  status?: OutputRelocationStatus | undefined;
  error?: string | undefined;
}) {
  return (
    <>
      {result && (
        <p
          className="output-location-success m-0 flex items-start gap-2 text-xs leading-[var(--leading-relaxed)] text-pc-success-foreground"
          role="status"
        >
          <Icon glyph={ShieldCheck} size="sm" />
          {result.cleanup_pending
            ? countMessage(result.old_paths_retained.length, "retainedFolders")
            : countMessage(result.relocated_installs.length, "movedVersions")}
        </p>
      )}
      {result && result.old_paths_retained.length > 0 && (
        <ul aria-label="Retained old folders" className="grid gap-1 text-xs">
          {result.old_paths_retained.map((path) => (
            <li key={path}>
              <code dir="ltr" className="break-all">
                {path}
              </code>
            </li>
          ))}
        </ul>
      )}
      {status && (
        <p className={outputProblemClass} role="status">
          <Icon glyph={AlertTriangle} size="sm" />
          {countMessage(status.cleanup_pending_paths.length, "pendingCleanup")}
        </p>
      )}
      {status && status.cleanup_pending_paths.length > 0 && (
        <ul aria-label="Folders awaiting safe cleanup" className="grid gap-1 text-xs">
          {status.cleanup_pending_paths.map((path) => (
            <li key={path}>
              <code dir="ltr" className="break-all">
                {path}
              </code>
            </li>
          ))}
        </ul>
      )}
      {error && (
        <p className={outputProblemClass} role="alert">
          <Icon glyph={AlertTriangle} size="sm" />
          {error}
        </p>
      )}
    </>
  );
}

function OutputLocationReview({
  gameName,
  preview,
  relocation,
  pending,
  apply,
  reviewRelocation,
  applyRelocation,
  cancel,
  finalFocus,
}: {
  preview: OutputDestinationPreview;
  gameName?: string | undefined;
  relocation?: OutputRelocationPlan | undefined;
  pending?: "load" | "pick" | "review" | "apply" | undefined;
  apply: () => void;
  reviewRelocation: () => void;
  applyRelocation: () => void;
  cancel: () => void;
  finalFocus: () => HTMLButtonElement | null;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  const safe =
    preview.availability === "available" &&
    preview.validation_errors.length === 0 &&
    ["library_default", "unclaimed", "owned_by_port"].includes(preview.ownership);
  const availability = outputDestinationCheckLabel(preview.availability, safe);
  const capacity = outputCapacityLabel(preview);
  const ownership = outputOwnershipLabel(preview.ownership);
  const action = preview.reset_to_default
    ? "Use library default for future installs"
    : "Use this folder for future installs";
  if (relocation)
    return (
      <Dialog
        open
        onOpenChange={(nextOpen) => {
          if (!nextOpen && !pending) cancel();
        }}
      >
        <OutputRelocationReview
          gameName={gameName}
          plan={relocation}
          pending={pending === "apply"}
          apply={applyRelocation}
          cancel={cancel}
          finalFocus={finalFocus}
        />
      </Dialog>
    );
  return (
    <Dialog
      open
      onOpenChange={(nextOpen) => {
        if (!nextOpen && !pending) cancel();
      }}
    >
      <DialogContent
        initialFocus={heading}
        finalFocus={finalFocus}
        showCloseButton={false}
        reviewSize="standard"
        aria-describedby="output-location-review-description"
      >
        <DialogTitle
          ref={heading}
          tabIndex={-1}
          id="output-location-review-title"
          className="mb-2 text-xl"
        >
          {preview.reset_to_default ? "Review library default" : "Review future folder"}
        </DialogTitle>
        <DialogDescription id="output-location-review-description" className="mb-4 leading-relaxed">
          <strong className="mb-2 block wrap-anywhere text-pc-foreground">
            {gameName ?? preview.port_id}
          </strong>
          Confirm the destination for future installs without moving any existing version.
        </DialogDescription>
        <div
          className={`${outputReviewClass} ${safe ? "safe border-[var(--color-success-border)]" : "blocked border-[var(--color-warning-border)] bg-pc-warning-subtle"}`}
          aria-label="Install folder review"
        >
          <div className={outputReviewTitleClass} aria-live="polite">
            <strong>Destination checks</strong>
            <span className="text-xs font-bold text-[var(--color-text-secondary)]">
              {availability}
            </span>
          </div>
          <code
            dir="ltr"
            className={outputReviewCodeClass}
            title={preview.proposed.effective_output_directory}
          >
            {preview.proposed.effective_output_directory}
          </code>
          <MetadataGrid className="max-[48rem]:grid-cols-1">
            <OutputFact label="Source">
              {outputSourceLabel(preview.proposed.selection_source)}
            </OutputFact>
            <OutputFact label="Capacity">{capacity}</OutputFact>
            <OutputFact label="Ownership">{ownership}</OutputFact>
            <OutputFact label="Existing installs">
              {preview.affected_installs.length === 0
                ? "None"
                : preview.affected_installs.length === 1
                  ? "1 remains at its recorded location"
                  : `${preview.affected_installs.length} remain at their recorded locations`}
            </OutputFact>
          </MetadataGrid>
          <p className={outputReviewCopyClass}>
            <Icon glyph={ShieldCheck} size="sm" />
            Future placement only; this review does not move an existing installation.
          </p>
          {preview.validation_errors.length > 0 && (
            <ul
              className="output-validation-errors m-0 pl-5 text-xs text-pc-warning-foreground"
              aria-label="Destination problems"
            >
              {preview.validation_errors.map((message) => (
                <li key={message}>{message}</li>
              ))}
            </ul>
          )}
        </div>
        <DialogFooter className="mt-4">
          <Button
            data-focusable
            variant="primary"
            disabled={!safe || Boolean(pending)}
            onClick={apply}
          >
            {pending === "apply" ? "Saving…" : action}
          </Button>
          {preview.affected_installs.length > 0 && (
            <Button
              data-focusable
              variant="outline"
              disabled={!safe || Boolean(pending)}
              onClick={reviewRelocation}
            >
              {pending === "review" ? "Checking versions…" : "Review moving existing versions"}
            </Button>
          )}
          <Button data-focusable variant="outline" disabled={Boolean(pending)} onClick={cancel}>
            Cancel review
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function outputDestinationCheckLabel(
  value: OutputDestinationPreview["availability"],
  safe: boolean,
) {
  const labels: Record<OutputDestinationPreview["availability"], string> = {
    full: "Full · no free space",
    available: safe ? "Checks passed" : "Needs attention",
    unavailable: "Unavailable",
  };
  return Object.hasOwn(labels, value)
    ? labels[value]
    : "Folder availability could not be confirmed";
}

function outputCapacityLabel(preview: OutputDestinationPreview) {
  if (preview.available_bytes == null) return "Capacity unavailable";
  return preview.total_bytes == null
    ? `${formatBytes(preview.available_bytes)} available`
    : `${formatBytes(preview.available_bytes)} available of ${formatBytes(preview.total_bytes)}`;
}

function OutputRelocationReview({
  gameName,
  plan,
  pending,
  apply,
  cancel,
  finalFocus,
}: {
  plan: OutputRelocationPlan;
  gameName?: string | undefined;
  pending: boolean;
  apply: () => void;
  cancel: () => void;
  finalFocus: () => HTMLButtonElement | null;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  const safe =
    plan.availability === "available" &&
    plan.validation_errors.length === 0 &&
    ["library_default", "unclaimed", "owned_by_port"].includes(plan.ownership) &&
    !plan.sources_will_move &&
    !plan.user_data_will_move &&
    !plan.backups_will_move;
  return (
    <DialogContent
      initialFocus={heading}
      finalFocus={finalFocus}
      showCloseButton={false}
      reviewSize="wide"
      aria-describedby="output-relocation-review-description"
    >
      <DialogTitle
        ref={heading}
        tabIndex={-1}
        id="output-relocation-review-title"
        className="mb-2 text-xl"
      >
        Review moving existing versions
      </DialogTitle>
      <DialogDescription id="output-relocation-review-description" className="mb-4 leading-relaxed">
        <strong className="mb-2 block wrap-anywhere text-pc-foreground">
          {gameName ?? plan.port_id}
        </strong>
        Copy and verify the reviewed application versions before changing their recorded locations.
      </DialogDescription>
      <div
        className={`${outputReviewClass} ${safe ? "safe border-[var(--color-success-border)]" : "blocked border-[var(--color-warning-border)] bg-pc-warning-subtle"}`}
        aria-label="Review moving installed versions"
      >
        <div className={outputReviewTitleClass} aria-live="polite">
          <strong>Versions and preserved data</strong>
          <span className="text-xs font-bold text-[var(--color-text-secondary)]">
            {plan.installs.length} version{plan.installs.length === 1 ? "" : "s"}
          </span>
        </div>
        <code dir="ltr" className={outputReviewCodeClass} title={plan.destination_root}>
          {plan.destination_root}
        </code>
        <MetadataGrid className="max-[48rem]:grid-cols-1">
          <OutputFact label="Copy required">{formatBytes(plan.required_bytes)}</OutputFact>
          <OutputFact label="Capacity">
            {plan.available_bytes == null
              ? "Capacity unavailable"
              : `${formatBytes(plan.available_bytes)} available`}
          </OutputFact>
          <OutputFact label="Ownership">{outputOwnershipLabel(plan.ownership)}</OutputFact>
          <OutputFact label="Original game files">
            {plan.sources_will_move ? "Unexpected move requested" : "Stay at their saved locations"}
          </OutputFact>
          <OutputFact label="Saves and backups">
            {plan.user_data_will_move || plan.backups_will_move
              ? "Unexpected move requested"
              : "Stay in their current folders"}
          </OutputFact>
        </MetadataGrid>
        <ul
          className="output-relocation-installs m-0 grid max-h-[210px] list-none gap-2 overflow-auto p-0"
          aria-label="Versions to move"
        >
          {plan.installs.map((item) => (
            <li
              key={item.install.id}
              className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-1 rounded-pc-sm bg-[var(--color-bg-subtle)] p-2"
            >
              <strong>{item.install.version}</strong>
              <span className="text-xs text-pc-muted-foreground">
                {[
                  item.active && "active",
                  item.previous && "previous",
                  item.staged && "saved for later",
                  item.retained && "kept for recovery",
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              <code
                dir="ltr"
                className="path-value col-span-full text-xs text-[var(--color-text-secondary)]"
                title={item.install.path}
              >
                {item.install.path}
              </code>
            </li>
          ))}
        </ul>
        <p className={outputReviewCopyClass}>
          <Icon glyph={ShieldCheck} size="sm" />
          Portcove copies and verifies every recorded version before atomically changing its
          records. Old folders are removed only when their reviewed contents are unchanged.
        </p>
        {plan.validation_errors.length > 0 && (
          <ul
            className="output-validation-errors m-0 pl-5 text-xs text-pc-warning-foreground"
            aria-label="Relocation problems"
          >
            {plan.validation_errors.map((message) => (
              <li key={message}>{message}</li>
            ))}
          </ul>
        )}
      </div>
      <DialogFooter className="mt-4">
        <Button data-focusable variant="primary" disabled={!safe || pending} onClick={apply}>
          {pending ? "Moving and verifying…" : "Move existing versions"}
        </Button>
        <Button data-focusable variant="outline" disabled={pending} onClick={cancel}>
          Cancel review
        </Button>
      </DialogFooter>
    </DialogContent>
  );
}

function outputOwnershipLabel(value: OutputDestinationPreview["ownership"]) {
  const labels: Record<OutputDestinationPreview["ownership"], string> = {
    library_default: "Portcove library default",
    unclaimed: "Empty or not yet created",
    owned_by_port: "Used by this game",
    owned_by_another_port: "Used by another game",
    unrelated_content: "Contains unrelated files",
    invalid: "Invalid destination",
    unknown: "Unknown",
  };
  return Object.hasOwn(labels, value) ? labels[value] : "Folder ownership could not be confirmed";
}

function outputSourceLabel(value: OutputDestinationPreview["proposed"]["selection_source"]) {
  if (value === "request_override") return "Selected for this game";
  if (value === "port_setting") return "Custom for this game";
  return value === "library_default"
    ? "Inherited from the Portcove library"
    : "Folder preference source unavailable";
}
