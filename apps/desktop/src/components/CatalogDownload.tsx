import { upstreamUpdatesDestination } from "../features/browsing/upstream-links";
import {
  assetKey,
  releaseKey,
  sameAsset,
  validCandidate,
  isReleaseReference,
  readablePendingRecord,
  type ReleaseReference,
} from "../features/browsing/download-identity";
import { AuthoredSetupWarnings } from "./AuthoredSetupWarnings";
import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { desktopApi } from "../api";
import {
  readDownloadChoice,
  writeDownloadChoice,
  type DownloadChoice,
} from "../features/browsing/download-choice";
import type { CatalogEntry } from "../features/browsing/catalog-entry";
import {
  DownloadHoldDetails,
  DownloadHoldNotice,
  distinctReleaseHolds,
  downloadHoldRoute,
  useReleaseHoldCopy,
} from "../features/browsing/DownloadHoldNotice";
import type { Perform } from "../features/operations/use-operation-state";
import { pickInstallFolder } from "../file-picker";
import { gameIdentityLabel } from "../port-identity";
import { LatestRequestGeneration } from "../shared/concurrency-state";
import type {
  CatalogDownloadCandidate,
  CatalogDownloadCandidates,
  CatalogDownloadRequest,
  PendingSetupRecord,
} from "../types";
import { useActionReview } from "../use-action-review";
import { formatBytes } from "../view-model";
import { ActionReviewFailure } from "./ActionReviewFailure";
import { ChoiceSelect } from "./ChoiceSelect";
import { ExternalLink } from "./ExternalLink";
import { Button } from "./ui/button";
import { Checkbox } from "./ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from "./ui/dialog";
import { ActionRow } from "./ui/patterns";

interface DownloadControlProps {
  entry: CatalogEntry;
  generation: number;
  busy: boolean;
  perform: Perform;
  autoCheck?: boolean;
  libraryRoot?: string | undefined;
}

function ReleaseSetupLink({
  artifact,
  portId,
  generation,
  pendingId,
}: {
  artifact: CatalogDownloadCandidate;
  portId: string;
  generation: number;
  pendingId?: string;
}) {
  const { asset_id, release_id } = artifact;
  const openUrl = useCallback(
    (url: string) =>
      pendingId
        ? desktopApi.openPendingSetupResource(portId, pendingId, url, generation)
        : desktopApi.openCatalogDownloadReleaseNotes(portId, release_id, asset_id, url, generation),
    [asset_id, generation, pendingId, portId, release_id],
  );
  return (
    <ExternalLink href={artifact.release_url} openUrl={openUrl}>
      Release notes for <bdi>{artifact.release_tag}</bdi>
    </ExternalLink>
  );
}

export function CatalogDownloadControl(props: DownloadControlProps) {
  return (
    <DownloadChoices
      key={JSON.stringify([props.entry.id, props.generation, props.libraryRoot])}
      {...props}
    />
  );
}

function initialDownloadChoices(
  libraryRoot: string | undefined,
  entry: CatalogEntry,
  upstream: string,
) {
  const { choice, warning } = readDownloadChoice(libraryRoot, entry.id, upstream);
  const channel: DownloadChoice["channel"] =
    choice?.channel ?? (entry.listing?.recommended_download_channel === "beta" ? "beta" : "stable");
  return {
    warning,
    channel,
    release: choice?.release ?? undefined,
    package: choice?.package ?? "",
    destination: choice?.destination ?? "",
    extract: choice?.extract ?? true,
  };
}

function useDownloadChoices({
  entry,
  generation,
  busy,
  perform,
  autoCheck = false,
  libraryRoot,
}: DownloadControlProps) {
  const upstream = entry.listing?.project_url ?? entry.definition?.project_url ?? "";
  const [initial] = useState(() => initialDownloadChoices(libraryRoot, entry, upstream));
  const [choiceWarning, setChoiceWarning] = useState(initial.warning);
  const extractionId = useId();
  const optionsId = useId();
  const downloadRegion = useRef<HTMLElement>(null);
  const checkButton = useRef<HTMLButtonElement>(null);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const [result, setResult] = useState<CatalogDownloadCandidates>();
  const [selectedKey, setSelectedKey] = useState("");
  const [releaseChoice, setReleaseChoice] = useState(initial.release);
  const [packageChoice, setPackageChoice] = useState(initial.package);
  const [channel, setChannel] = useState(initial.channel);
  const [showOther, setShowOther] = useState(false);
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [destination, setDestination] = useState(initial.destination);
  const [extract, setExtract] = useState(initial.extract);
  const initialChoice = useRef({ releaseChoice, channel, packageChoice });
  const remember = (change: Partial<DownloadChoice>) => {
    setChoiceWarning(
      writeDownloadChoice(libraryRoot, entry.id, upstream, {
        channel,
        release: releaseChoice ?? null,
        package: packageChoice,
        destination,
        extract,
        ...change,
      }),
    );
  };
  const [checking, setChecking] = useState(autoCheck);
  const [checkingFromButton, setCheckingFromButton] = useState(false);
  /** Releases to list; undefined keeps Core's default window. */
  const [releaseWindow, setReleaseWindow] = useState<number>();
  const [choosingFolder, setChoosingFolder] = useState(false);
  const [error, setError] = useState<unknown>();
  const [request, setRequest] = useState<CatalogDownloadRequest>();
  const requests = useRef(new LatestRequestGeneration());
  useLayoutEffect(() => {
    const current = requests.current;
    return () => {
      current.begin();
    };
  }, []);

  const { candidates, concise, displayed, selected } = downloadSelection(
    result,
    selectedKey,
    showOther,
  );
  const controlsBusy = busy || checking || choosingFolder;
  const loadCandidates = useCallback(
    (
      releaseId?: ReleaseReference,
      selectedChannel = "stable",
      retainedPackage?: string,
      window?: number,
    ) => {
      const observation = requests.current.begin();
      const lookup = (release?: ReleaseReference) =>
        window === undefined
          ? desktopApi.catalogDownloadCandidates(entry.id, generation, release, selectedChannel)
          : desktopApi.catalogDownloadCandidates(
              entry.id,
              generation,
              release,
              selectedChannel,
              window,
            );
      return Promise.resolve()
        .then(() => lookup(releaseId))
        .then((next) => {
          // A saved release that Core now holds is a stale preference, not a
          // choice: forget it and use the current recommendation.
          const chosen = next.releases.find(
            (release) =>
              next.selected_release_id != null &&
              releaseKey(release.id) === releaseKey(next.selected_release_id),
          );
          if (releaseId === undefined || !chosen?.hold || !requests.current.isCurrent(observation))
            return { next, forgotten: false };
          return lookup(undefined).then((fresh) => ({ next: fresh, forgotten: true }));
        })
        .then(({ next, forgotten }) => {
          if (!requests.current.isCurrent(observation)) return;
          const retained = forgotten ? undefined : retainedPackage;
          if (forgotten) {
            setReleaseChoice(undefined);
            setPackageChoice("");
            const { choice } = readDownloadChoice(libraryRoot, entry.id, upstream);
            if (choice)
              setChoiceWarning(
                writeDownloadChoice(libraryRoot, entry.id, upstream, {
                  ...choice,
                  release: null,
                  package: "",
                }),
              );
          }
          if (
            next.port_id !== entry.id ||
            !next.candidates.every(validCandidate) ||
            !next.releases.every((release) => isReleaseReference(release.id))
          )
            throw new Error("The download list no longer matches this game. Check again.");
          // The refusal replaces the check control. Hand focus to the same region
          // only while that control still owns it.
          if (next.refusal && document.activeElement === checkButton.current)
            downloadRegion.current?.focus();
          setResult(next);
          const retainedCandidate = retained
            ? next.candidates.find((candidate) => assetKey(candidate) === retained)
            : undefined;
          const recommended = next.candidates.find((candidate) =>
            sameAsset(candidate.asset_id, next.recommended_asset_id),
          );
          if (next.allowed && retainedCandidate) setSelectedKey(assetKey(retainedCandidate));
          else if (next.allowed && retained)
            setError(
              new Error(
                "Your selected package is no longer available in this release. Choose another file or review upstream releases.",
              ),
            );
          else if (next.allowed && recommended) setSelectedKey(assetKey(recommended));
          setDestination((current) => current || next.default_destination_parent || "");
        })
        .catch((failure: unknown) => {
          if (requests.current.isCurrent(observation)) setError(failure);
        })
        .finally(() => {
          if (!requests.current.isCurrent(observation)) return;
          setChecking(false);
          setCheckingFromButton(false);
        });
    },
    [entry.id, generation, libraryRoot, upstream],
  );
  const check = (
    releaseId?: ReleaseReference,
    selectedChannel = channel,
    fromCheckButton = false,
  ) => {
    if (controlsBusy) return;
    setChecking(true);
    setCheckingFromButton(fromCheckButton);
    setError(undefined);
    setResult(undefined);
    setSelectedKey("");
    return loadCandidates(
      releaseId,
      selectedChannel,
      fromCheckButton ? packageChoice : undefined,
      releaseWindow,
    );
  };
  // Offer older releases only while history continues and the window can still
  // grow: Core lists at most 1,000, and a provider that keeps its own fixed
  // window (GitLab) reports a smaller limit than requested.
  const listedLimit = result?.coverage?.release_limit ?? 0;
  const canShowOlderReleases =
    result?.coverage?.release_history_complete === false &&
    listedLimit < 1000 &&
    (releaseWindow === undefined || listedLimit >= releaseWindow);
  /** List 25 more releases, keeping the chosen release and package. */
  const showOlderReleases = () => {
    if (controlsBusy || !result) return;
    // Step from the window Core actually honoured, so a failed request does
    // not skip releases on the next attempt.
    const window = (result.coverage?.release_limit ?? 10) + 25;
    setReleaseWindow(window);
    setChecking(true);
    setError(undefined);
    return loadCandidates(
      result.selected_release_id ?? undefined,
      channel,
      selectedKey || undefined,
      window,
    );
  };
  const chooseFolder = async () => {
    if (controlsBusy) return;
    const observation = requests.current.begin();
    setChoosingFolder(true);
    setError(undefined);
    try {
      const path = await pickInstallFolder(destination || result?.default_destination_parent || "");
      if (requests.current.isCurrent(observation) && typeof path === "string") {
        setDestination(path);
        remember({ destination: path });
      }
    } catch (failure) {
      if (requests.current.isCurrent(observation)) setError(failure);
    } finally {
      if (requests.current.isCurrent(observation)) setChoosingFolder(false);
    }
  };
  useEffect(() => {
    if (autoCheck) {
      const initial = initialChoice.current;
      void loadCandidates(
        initial.releaseChoice,
        initial.channel,
        initial.packageChoice || undefined,
      );
    }
  }, [autoCheck, loadCandidates]);

  return {
    entry,
    generation,
    busy,
    perform,
    choiceWarning,
    updates: upstreamUpdatesDestination(upstream, result?.upstream_url),
    extractionId,
    optionsId,
    downloadRegion,
    checkButton,
    reviewButton,
    result,
    selectedKey,
    setSelectedKey,
    releaseChoice,
    setReleaseChoice,
    setPackageChoice,
    channel,
    setChannel,
    showOther,
    setShowOther,
    optionsOpen,
    setOptionsOpen,
    destination,
    extract,
    setExtract,
    remember,
    checking,
    checkingFromButton,
    error,
    request,
    setRequest,
    candidates,
    concise,
    displayed,
    selected,
    controlsBusy,
    check,
    showOlderReleases,
    canShowOlderReleases,
    chooseFolder,
  };
}

function DownloadChoices(props: Parameters<typeof useDownloadChoices>[0]) {
  return <DownloadChoicesView {...useDownloadChoices(props)} />;
}

type DownloadChoiceModel = Omit<
  ReturnType<typeof useDownloadChoices>,
  "downloadRegion" | "checkButton" | "reviewButton"
>;

function DownloadChoicesView({
  downloadRegion,
  checkButton,
  reviewButton,
  ...model
}: ReturnType<typeof useDownloadChoices>) {
  // Core refused this host's download because another route serves it. Explain
  // that route instead of offering a check that can only repeat the refusal.
  const refusal = model.result?.refusal;
  if (refusal && model.result) {
    return (
      <section
        ref={downloadRegion}
        tabIndex={-1}
        className="grid gap-3"
        aria-label="Download from upstream"
        data-download-refusal={refusal}
      >
        <p role="status">{model.result.reason}</p>
      </section>
    );
  }
  return (
    <section
      ref={downloadRegion}
      tabIndex={-1}
      className="grid gap-3"
      aria-label="Download from upstream"
    >
      <ActionRow>
        <Button
          ref={checkButton}
          data-focusable
          variant={model.result ? "outline" : "primary"}
          disabled={model.controlsBusy}
          focusableWhenDisabled={model.checkingFromButton}
          onClick={() => void model.check(model.releaseChoice, model.channel, true)}
        >
          {model.checking
            ? "Checking upstream downloads…"
            : model.result
              ? "Check downloads again"
              : "Check upstream downloads"}
        </Button>
        {model.result && (
          <ExternalLink href={model.updates.url}>
            {model.updates.releases ? "View upstream releases" : "Project website"}
          </ExternalLink>
        )}
      </ActionRow>
      <ActionReviewFailure error={model.error} />
      <DownloadAvailabilityFeedback model={model} />
      {model.result?.allowed && (
        <AvailableDownloadChoices model={model} result={model.result} reviewButton={reviewButton} />
      )}
      {model.request && (
        <DownloadReview
          entry={model.entry}
          generation={model.generation}
          busy={model.busy}
          perform={model.perform}
          request={model.request}
          close={() => model.setRequest(undefined)}
          returnFocus={() =>
            reviewButton.current?.disabled ? downloadRegion.current : reviewButton.current
          }
        />
      )}
    </section>
  );
}

function DownloadAvailabilityFeedback({
  model: { choiceWarning, result, entry, candidates },
}: {
  model: Pick<DownloadChoiceModel, "choiceWarning" | "result" | "entry" | "candidates">;
}) {
  const hold = result?.download_hold;
  return (
    <>
      {choiceWarning && (
        <p role="status" className="text-sm">
          {choiceWarning}
        </p>
      )}
      {hold && <DownloadHoldNotice hold={hold} route={downloadHoldRoute(entry)} />}
      {result &&
        !hold?.offer_withheld &&
        (result.reason || !result.allowed || !candidates.length) && (
          <p role="status">
            {result.reason ||
              "No downloadable package is currently offered here. Check the upstream project for setup instructions."}
          </p>
        )}
    </>
  );
}

function AvailableDownloadChoices({
  model,
  result,
  reviewButton,
}: {
  model: DownloadChoiceModel;
  result: CatalogDownloadCandidates;
  reviewButton: React.RefObject<HTMLButtonElement | null>;
}) {
  return (
    <>
      <RecommendedDownload model={model} />
      <Button
        data-focusable
        variant="outline"
        aria-expanded={model.optionsOpen || !model.selected || !model.destination}
        aria-controls={model.optionsId}
        onClick={() => model.setOptionsOpen((value) => !value)}
      >
        Change download options
      </Button>
      <DownloadOptions {...model} result={result} />
      <ActionRow>
        <Button
          data-focusable
          variant="primary"
          disabled={model.controlsBusy || !model.selected || !model.destination}
          ref={reviewButton}
          onClick={() => {
            if (!model.selected || !model.destination) return;
            model.setRequest({
              port_id: model.entry.id,
              release_id: model.selected.release_id,
              asset_id: model.selected.asset_id,
              destination_parent: model.destination,
              extract_archive: model.selected.can_extract && model.extract,
            });
          }}
        >
          Review download
        </Button>
      </ActionRow>
    </>
  );
}

function DownloadReview({
  entry,
  generation,
  busy,
  perform,
  request,
  close,
  returnFocus,
}: DownloadControlProps & {
  request: CatalogDownloadRequest;
  close: () => void;
  returnFocus: () => HTMLElement | null;
}) {
  const cancel = useRef<HTMLButtonElement>(null);
  const { preview, pending, error, review, execute, dismiss } = useActionReview({
    identity: JSON.stringify([request, generation]),
    load: async () => {
      const value = await desktopApi.previewCatalogDownload(request, generation);
      if (
        !validCandidate(value.artifact) ||
        !isReleaseReference(value.request.release_id) ||
        value.request.port_id !== request.port_id ||
        releaseKey(value.request.release_id) !== releaseKey(request.release_id) ||
        !sameAsset(value.request.asset_id, request.asset_id) ||
        value.request.destination_parent !== request.destination_parent ||
        value.request.extract_archive !== request.extract_archive ||
        releaseKey(value.artifact.release_id) !== releaseKey(request.release_id) ||
        !sameAsset(value.artifact.asset_id, request.asset_id)
      )
        throw new Error("The reviewed download no longer matches your selection. Check again.");
      return value;
    },
    apply: async (value) => {
      if (busy) return false;
      const transfer = perform(
        "download",
        (reportEvent) =>
          desktopApi.downloadCatalogPackage(
            value.request,
            value.preview_sha256,
            generation,
            reportEvent,
          ),
        {
          context: {
            action: "Download package",
            target: { kind: "port", id: entry.id, label: gameIdentityLabel(entry) },
            libraryGeneration: generation,
            exclusionScope: "target",
          },
        },
      );
      // The workspace operation owner keeps progress and recovery alive after this
      // review closes or the user navigates away from the game.
      close();
      return (await transfer) !== undefined;
    },
    close,
    failureMessage:
      "The download could not start. Check Activity for the reported reason, then review again.",
  });
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) dismiss();
      }}
    >
      <DialogContent initialFocus={cancel} finalFocus={returnFocus} showCloseButton={false}>
        <DialogTitle>Download for {gameIdentityLabel(entry)}?</DialogTitle>
        <DialogDescription>
          Download this upstream file into a new folder you own. After extraction, confirm the game
          or launcher to finish adding it. Follow upstream instructions if this package needs more
          setup. Portcove will not run setup automatically, manage updates or delete these files.
        </DialogDescription>
        {pending === "review" && <p role="status">Checking the upstream file and destination…</p>}
        <ActionReviewFailure error={error} />
        {preview && (
          <>
            <dl className="grid gap-2 [overflow-wrap:anywhere]">
              <dt>File</dt>
              <dd>
                {preview.artifact.name} · {formatBytes(preview.artifact.size)}
              </dd>
              <dt>Release</dt>
              <dd>
                <ExternalLink href={preview.artifact.release_url}>
                  {preview.artifact.release_tag}
                </ExternalLink>
              </dd>
              <dt>New folder</dt>
              <dd>
                <code>{preview.destination_path}</code>
              </dd>
              <dt>After downloading</dt>
              <dd>
                {preview.request.extract_archive
                  ? "Extract the archive in the new folder"
                  : "Keep the downloaded file for upstream setup"}
              </dd>
            </dl>
            {!preview.artifact.sha256 && (
              <p>No upstream checksum is supplied. Download authenticity is unverified.</p>
            )}
            <details className="min-w-0 [overflow-wrap:anywhere]">
              <summary data-focusable>Download verification details</summary>
              <dl className="mt-2 grid gap-2">
                <dt>Download URL</dt>
                <dd>
                  <code>{preview.artifact.download_url}</code>
                </dd>
                <dt>Upstream SHA-256</dt>
                <dd>
                  {preview.artifact.sha256 ? (
                    <code>{preview.artifact.sha256}</code>
                  ) : (
                    "Not supplied. Portcove will record a SHA-256 for the downloaded file."
                  )}
                </dd>
              </dl>
            </details>
          </>
        )}
        <DialogFooter>
          <Button
            ref={cancel}
            data-focusable
            variant="outline"
            disabled={pending === "apply"}
            onClick={dismiss}
          >
            Cancel
          </Button>
          {preview ? (
            <Button
              data-focusable
              variant="primary"
              disabled={Boolean(pending) || busy}
              onClick={() => void execute()}
            >
              Download
            </Button>
          ) : (
            <Button disabled={Boolean(pending) || busy} onClick={() => void review()}>
              Check again
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function PendingSetupActions(props: DownloadControlProps & { pending: PendingSetupRecord }) {
  if (!readablePendingRecord(props.pending))
    return (
      <p role="alert">
        This download record needs a compatible version of Portcove. Refresh or update the app
        before continuing setup.
      </p>
    );
  return <PendingActions key={`${props.pending.id}:${props.generation}`} {...props} />;
}

function PendingActions({
  entry,
  pending,
  generation,
  busy,
  perform,
}: DownloadControlProps & { pending: PendingSetupRecord }) {
  const [removing, setRemoving] = useState(false);
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState<unknown>();
  const cancel = useRef<HTMLButtonElement>(null);
  const inFlight = useRef(false);
  const current = useRef(true);
  useLayoutEffect(() => {
    current.current = true;
    return () => {
      current.current = false;
    };
  }, []);
  const context = {
    target: { kind: "port" as const, id: entry.id, label: gameIdentityLabel(entry) },
    libraryGeneration: generation,
    exclusionScope: "target" as const,
  };
  const forget = async () => {
    if (inFlight.current || busy) return;
    inFlight.current = true;
    setApplying(true);
    setError(undefined);
    let failure: unknown;
    const removed = await perform(
      "remove-setup-entry",
      async () => {
        try {
          await desktopApi.forgetPendingSetup(entry.id, pending.id, generation);
          return true;
        } catch (value) {
          // oxlint-disable-next-line react/immutability -- oxc#28401: invocation-local binding.
          failure = value;
          throw value;
        }
      },
      { context: { ...context, action: "Remove setup entry" } },
    );
    if (current.current) {
      setApplying(false);
      if (removed) setRemoving(false);
      else
        setError(
          failure ?? "The setup entry could not be removed. Refresh the workspace and try again.",
        );
    }
    inFlight.current = false;
  };
  return (
    <>
      <p className="grid gap-1 text-sm [overflow-wrap:anywhere]">
        <span>
          Downloaded file: <bdi>{pending.artifact.name}</bdi>
        </span>
        <ReleaseSetupLink
          artifact={pending.artifact}
          portId={entry.id}
          generation={generation}
          pendingId={pending.id}
        />
      </p>
      <ActionRow>
        <Button
          data-focusable
          variant={pending.state === "attention-required" ? "primary" : "outline"}
          disabled={busy}
          onClick={() =>
            void perform(
              "open-setup-folder",
              () => desktopApi.openPendingSetupFolder(entry.id, pending.id, generation),
              {
                refresh: "none",
                invalidateDiagnostics: false,
                context: { ...context, action: "Open download folder" },
              },
            )
          }
        >
          Open download folder
        </Button>
        <Button
          data-focusable
          variant="ghost"
          disabled={busy}
          onClick={() => {
            setError(undefined);
            setRemoving(true);
          }}
        >
          Remove setup reminder…
        </Button>
      </ActionRow>
      {removing && (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open && !inFlight.current) setRemoving(false);
          }}
        >
          <DialogContent initialFocus={cancel} showCloseButton={false}>
            <DialogTitle>Remove this setup entry?</DialogTitle>
            <DialogDescription>
              This removes Portcove’s saved setup reminder for {gameIdentityLabel(entry)}. The
              download folder and all files inside it stay where they are.
            </DialogDescription>
            <code className="[overflow-wrap:anywhere]">{pending.path}</code>
            <ActionReviewFailure error={error} />
            <DialogFooter>
              <Button
                ref={cancel}
                variant="outline"
                disabled={applying}
                onClick={() => setRemoving(false)}
              >
                Cancel
              </Button>
              <Button disabled={applying || busy} onClick={() => void forget()}>
                Remove setup entry
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </>
  );
}

function DownloadOptions({
  selected,
  ...model
}: Pick<
  ReturnType<typeof useDownloadChoices>,
  | "extractionId"
  | "optionsId"
  | "result"
  | "selectedKey"
  | "setSelectedKey"
  | "setReleaseChoice"
  | "setPackageChoice"
  | "channel"
  | "setChannel"
  | "showOther"
  | "setShowOther"
  | "optionsOpen"
  | "destination"
  | "extract"
  | "setExtract"
  | "remember"
  | "candidates"
  | "concise"
  | "displayed"
  | "selected"
  | "controlsBusy"
  | "check"
  | "showOlderReleases"
  | "canShowOlderReleases"
  | "chooseFolder"
> & { result: CatalogDownloadCandidates }) {
  const releaseHoldCopy = useReleaseHoldCopy();
  const releaseHolds = distinctReleaseHolds(model.result.releases);
  return (
    (model.optionsOpen || !selected || !model.destination) && (
      <div id={model.optionsId} className="grid min-w-0 gap-3 pt-2">
        <ChoiceSelect
          label="Update channel"
          value={model.channel}
          disabled={model.controlsBusy}
          options={[
            { value: "stable", label: "Stable" },
            { value: "beta", label: "Preview" },
          ]}
          onChange={(value) => {
            if (value !== "stable" && value !== "beta") return;
            model.remember({ channel: value, release: null, package: "" });
            model.setChannel(value);
            model.setReleaseChoice(undefined);
            model.setPackageChoice("");
            void model.check(undefined, value);
          }}
        />
        {model.result.releases.length > 0 && (
          <ChoiceSelect
            label="Release"
            value={
              model.result.selected_release_id == null
                ? ""
                : releaseKey(model.result.selected_release_id)
            }
            disabled={model.controlsBusy}
            options={[
              { value: "", label: "Choose a release" },
              // Core marks a held release; it stays listed but can't be chosen.
              ...model.result.releases.map((release) =>
                release.hold
                  ? {
                      value: releaseKey(release.id),
                      label: releaseHoldCopy.label(release.tag),
                      disabled: true,
                    }
                  : {
                      value: releaseKey(release.id),
                      label: `${release.tag}${release.preview ? " · Preview" : " · Stable"}`,
                    },
              ),
            ]}
            description={releaseHoldCopy.description(releaseHolds)}
            onChange={(value) => {
              const release = model.result.releases.find((item) => releaseKey(item.id) === value);
              if (release && !release.hold) {
                model.remember({ release: release.id, package: "" });
                model.setReleaseChoice(release.id);
                model.setPackageChoice("");
                void model.check(release.id);
              }
            }}
          />
        )}
        {model.result.releases.length > 0 &&
          releaseHolds.map((hold) => (
            <DownloadHoldDetails
              key={`${hold.reason}:${hold.explanation}:${hold.tracking_issue ?? ""}`}
              hold={hold}
            />
          ))}
        {model.result.releases.length > 0 && model.canShowOlderReleases && (
          <Button
            variant="outline"
            disabled={model.controlsBusy}
            onClick={() => void model.showOlderReleases()}
          >
            Show older releases
          </Button>
        )}
        <p role="status">{model.result.recommendation_reason}</p>
        {model.displayed.length > 0 && (
          <ChoiceSelect
            label="Package"
            value={model.selectedKey}
            disabled={model.controlsBusy}
            options={[
              { value: "", label: "Choose a file…" },
              ...model.displayed.map((candidate) => ({
                value: assetKey(candidate),
                label: `${sameAsset(candidate.asset_id, model.result.recommended_asset_id) ? "Recommended · " : ""}${candidate.name} · ${formatBytes(candidate.size)}`,
              })),
            ]}
            onChange={(value) => {
              model.setSelectedKey(value);
              model.setPackageChoice(value);
              const packageRelease = model.candidates.find(
                (candidate) => assetKey(candidate) === value,
              )?.release_id;
              if (packageRelease) model.setReleaseChoice(packageRelease);
              model.remember({ package: value, release: packageRelease ?? null, extract: true });
              model.setExtract(true);
            }}
            description="Packages belong to the selected release. Check its notes for setup requirements."
          />
        )}
        {model.candidates.length > model.concise.length && (
          <Button
            variant="outline"
            disabled={model.controlsBusy}
            aria-expanded={model.showOther}
            onClick={() => model.setShowOther((value) => !value)}
          >
            {model.showOther
              ? "Show recommended packages"
              : "Other downloads — compatibility not confirmed"}
          </Button>
        )}
        {selected && (
          <p className="text-sm">
            {
              model.result.packages.find((item) => sameAsset(item.asset_id, selected.asset_id))
                ?.reason
            }
          </p>
        )}
        <ActionRow>
          <Button
            data-focusable
            variant="outline"
            disabled={model.controlsBusy}
            onClick={() => void model.chooseFolder()}
          >
            {model.destination ? "Change download folder…" : "Choose download folder…"}
          </Button>
          {model.destination && (
            <code className="min-w-0 [overflow-wrap:anywhere]">{model.destination}</code>
          )}
        </ActionRow>
        <p className="text-sm text-pc-muted-foreground">
          Choose a folder outside your Portcove library. Portcove will create a new folder for this
          download without replacing existing files.
        </p>
        {selected?.can_extract && (
          <label htmlFor={model.extractionId} className="flex items-center gap-2 text-sm">
            <Checkbox
              id={model.extractionId}
              checked={model.extract}
              disabled={model.controlsBusy}
              onCheckedChange={(value) => {
                model.setExtract(value);
                model.remember({ extract: value });
              }}
            />
            Extract the archive after downloading
          </label>
        )}
      </div>
    )
  );
}

function downloadSelection(
  result: CatalogDownloadCandidates | undefined,
  selectedKey: string,
  showOther: boolean,
) {
  const candidates = result?.allowed ? result.candidates : [];
  const ordinary = candidates.filter((candidate) =>
    result?.packages.some(
      (item) => sameAsset(item.asset_id, candidate.asset_id) && item.suitability === "suitable",
    ),
  );
  // Keep Core's recommendation and the player's explicit choice visible even
  // when upstream publishes more packages than fit in the concise list.
  const preferred = candidates.filter(
    (candidate) =>
      sameAsset(candidate.asset_id, result?.recommended_asset_id) ||
      assetKey(candidate) === selectedKey,
  );
  const concise = [
    ...preferred,
    ...ordinary.filter((candidate) => !preferred.includes(candidate)),
  ].slice(0, 8);
  const displayed = showOther ? candidates : concise;
  const matches = candidates.filter((candidate) => assetKey(candidate) === selectedKey);
  const selected = matches.length === 1 ? matches[0] : undefined;
  return { candidates, concise, displayed, selected };
}

function RecommendedDownload({ model }: Pick<{ model: DownloadChoiceModel }, "model">) {
  return (
    model.selected && (
      <section className="grid min-w-0 gap-2" aria-label="Recommended download">
        <strong>
          {gameIdentityLabel(model.entry)} · {model.selected.release_tag}
        </strong>
        <p className="[overflow-wrap:anywhere]">
          {model.selected.name} · {formatBytes(model.selected.size)}
        </p>
        <ReleaseSetupLink
          artifact={model.selected}
          portId={model.entry.id}
          generation={model.generation}
        />
        <p className="text-sm">
          {model.selected.can_extract && model.extract
            ? "Portcove will extract this package. Choose the game program after setup."
            : "Portcove will save this file for manual setup. Follow the instructions for this release."}
        </p>
        {model.destination && (
          <p className="text-sm [overflow-wrap:anywhere]">
            Download to <code>{model.destination}</code>
          </p>
        )}
        <p className="text-sm">
          You or upstream provide runtime updates. Your game files and saves stay outside Portcove's
          managed backups.
        </p>
        <AuthoredSetupWarnings warnings={model.entry.presentation?.manual_setup?.warnings} />
      </section>
    )
  );
}
