import {
  useEffect,
  useEffectEvent,
  useId,
  useRef,
  useState,
  type Dispatch,
  type ReactNode,
  type RefObject,
  type SetStateAction,
} from "react";
import { Trans } from "react-i18next";
import { desktopApi } from "../api";
import {
  changeModEdit,
  draftHasRoom,
  draftSize,
  emptyModDraft,
  MOD_SETUP_CAPACITY,
  type LocalModSelection,
  type ModDraft,
} from "../features/mod-setups/mod-draft";
import { useAppTranslation } from "../localization";
import { LatestRequestGeneration } from "../shared/concurrency-state";
import type {
  ModSetupDraftPreview,
  ModSetupRevision,
  ModSetupView,
  ModSetupsView,
  ProviderCatalog,
  ProviderInstallPlan,
  ProviderProjectView,
} from "../types";
import { errorText, failurePresentation, formatBytes } from "../view-model";
import { ExternalLink } from "./ExternalLink";
import { ModArtwork, ModProviderCatalog, modProjectKey } from "./ModProviderCatalog";
import { Button } from "./ui/button";
import { ModUpdateControl, type ModUpdateControlProps } from "./ModUpdateControl";
import { ActionRow, Notice } from "./ui/patterns";
import { Icon } from "./ui";
import { Layers } from "lucide-react";
import { ModReviewDock } from "./ModReviewDock";

type Project = ProviderProjectView["project"];
type File = Project["files"][number];

function eligibleProjectFiles(view: ProviderProjectView) {
  if (view.freshness === "stale" || view.project.obsolete || view.project.status_unknown) return [];
  return view.project.files.filter(
    (file) => !file.status_unknown && view.eligible_file_ids?.includes(file.file_id),
  );
}

function unambiguousProjectFile(view: ProviderProjectView) {
  if (view.eligible_file_ids?.length !== 1 || view.project.unreadable_files !== 0) return;
  if (view.project.files.some((file) => file.status_unknown)) return;
  const eligible = eligibleProjectFiles(view);
  if (eligible.length === 1) return eligible[0];
}

export type ModDraftReviewState = { headingId: string; open: boolean };

type Props = {
  portId: string;
  generation: number;
  sources: readonly string[];
  selected: ModSetupView;
  browsing: boolean;
  active?: boolean;
  onBrowse: () => void;
  /** Opens Installed mods; offered from the staged-changes dock while browsing. */
  onShowInstalled?: (() => void) | undefined;
  /** Drops every staged change; offered from the staged-changes dock. */
  onDiscard?: (() => void) | undefined;
  disabled: boolean;
  draft: ModDraft;
  localFiles?: readonly LocalModSelection[];
  undoLocal?: (digest: string) => void;
  setDraft: Dispatch<SetStateAction<ModDraft>>;
  onBusyChange: (busy: boolean) => void;
  onReviewChange?: (state: ModDraftReviewState | undefined) => void;
  onInstalled: (receipt: ModSetupRevision) => void;
  onRefresh?: () => void;
  onApplying?: (applying: boolean) => void;
  reviewFromPlay?: number | undefined;
  onAppliedFromPlay?: (() => void) | undefined;
  updates?: Pick<
    ModUpdateControlProps,
    "policy" | "setPolicy" | "automaticChecks" | "automaticChecksIncomplete"
  >;
};

/**
 * Joins a continuation read onto the catalog read so far. The merged snapshot is
 * complete only when the provider total stayed the same, the listing ended and
 * the merged count matches that total; otherwise it stays labeled partial.
 */
export function mergeCatalogReads(
  previous: ProviderCatalog,
  next: ProviderCatalog,
): ProviderCatalog {
  const known = new Set(previous.projects.map((project) => project.project_id));
  const projects = [
    ...previous.projects,
    ...next.projects.filter((project) => !known.has(project.project_id)),
  ];
  const sameTotal = previous.expected_total === next.expected_total;
  const ended = next.next_page === undefined || next.next_page === null;
  return {
    ...previous,
    projects,
    next_page: sameTotal ? (next.next_page ?? null) : null,
    complete:
      sameTotal && ended && next.complete && projects.length === Number(next.expected_total),
    observed_at: Math.min(previous.observed_at, next.observed_at),
    freshness: previous.freshness === "stale" ? "stale" : next.freshness,
  };
}

export function providerName(provider: string) {
  if (provider === "gamebanana") return "GameBanana";
  if (provider === "thunderstore") return "Thunderstore";
  return provider;
}

function useProviderCatalogs(
  portId: string,
  generation: number,
  source: string | undefined,
  active: boolean,
) {
  const [catalogs, setCatalogs] = useState<Record<string, ProviderCatalog>>({});
  const [catalogFailures, setCatalogFailures] = useState<
    Record<string, { browseUrl?: string } | undefined>
  >({});
  const [loading, setLoading] = useState(new Set<string>());
  const requests = useRef(new Map<string, AbortController>());
  useEffect(() => {
    const pending = requests.current;
    return () => {
      for (const request of pending.values()) request.abort();
      pending.clear();
    };
  }, []);
  const loadCatalog = (provider: string) => {
    if (requests.current.has(provider)) return;
    const request = new AbortController();
    requests.current.set(provider, request);
    setLoading((current) => new Set(current).add(provider));
    setCatalogFailures((current) => ({ ...current, [provider]: undefined }));
    void desktopApi
      .modProviderCatalog(portId, provider, generation)
      .then(async (result) => {
        if (request.signal.aborted) return;
        setCatalogs((current) => ({ ...current, [provider]: result }));
        // A large catalog arrives in bounded reads. Keep showing what is known,
        // labeled partial, while later reads continue from the provider page.
        let merged = result;
        while (merged.next_page !== undefined && merged.next_page !== null) {
          let next: ProviderCatalog;
          try {
            next = await desktopApi.modProviderCatalog(
              portId,
              provider,
              generation,
              merged.next_page,
            );
          } catch {
            merged = { ...merged, next_page: null, complete: false };
            if (!request.signal.aborted)
              setCatalogs((current) => ({ ...current, [provider]: merged }));
            return;
          }
          if (request.signal.aborted) return;
          merged = mergeCatalogReads(merged, next);
          setCatalogs((current) => ({ ...current, [provider]: merged }));
        }
      })
      .catch((error: unknown) => {
        if (request.signal.aborted) return;
        const url = failurePresentation(error)?.technical_context.provider_browse_url;
        const verifiedUrl =
          provider === "thunderstore" &&
          typeof url === "string" &&
          /^https:\/\/thunderstore\.io\/c\/[a-zA-Z0-9_-]{1,128}\/$/u.test(url);
        setCatalogFailures((current) => ({
          ...current,
          [provider]: verifiedUrl ? { browseUrl: url } : {},
        }));
      })
      .finally(() => {
        if (request.signal.aborted) return;
        requests.current.delete(provider);
        setLoading((current) => {
          const next = new Set(current);
          next.delete(provider);
          return next;
        });
      });
  };
  const refreshVisible = useEffectEvent(() => {
    if (active && source && !catalogs[source] && !catalogFailures[source]) loadCatalog(source);
  });
  useEffect(() => {
    refreshVisible();
  }, [active, source]);
  return { catalogs, catalogFailures, loading, loadCatalog };
}

export function reviewedProviderChoices(
  view: Pick<ModSetupsView, "provider" | "providers"> | undefined,
): readonly string[] {
  if (view?.providers?.length) return view.providers;
  return view?.provider ? [view.provider] : [];
}

export function ReadOnlyModProviderBrowser({
  portId,
  generation,
  sources,
  active,
}: {
  portId: string;
  generation: number;
  sources: readonly string[];
  active: boolean;
}) {
  const [choice, setSource] = useState<string>();
  const source =
    choice && sources.includes(choice) ? choice : sources.length === 1 ? sources[0] : undefined;
  const { catalogs, catalogFailures, loading, loadCatalog } = useProviderCatalogs(
    portId,
    generation,
    source,
    active,
  );
  return (
    <ModProviderCatalog
      catalog={source ? catalogs[source] : undefined}
      source={source ?? ""}
      sources={sources}
      locked={false}
      loading={Boolean(source && loading.has(source))}
      failed={Boolean(source && catalogFailures[source])}
      browseUrl={source ? catalogFailures[source]?.browseUrl : undefined}
      setSource={setSource}
      refresh={() => {
        if (source) loadCatalog(source);
      }}
      openProject={(project) =>
        desktopApi.openProviderModProject(portId, project.project_id, generation, project.provider)
      }
      providerLabel={providerName}
      active={active}
      generation={generation}
    />
  );
}

function useModProviderBrowser({
  portId,
  generation,
  sources,
  selected,
  browsing,
  active = true,
  onBrowse,
  disabled,
  draft,
  localFiles,
  setDraft,
  onBusyChange,
  onReviewChange,
  onInstalled,
  onRefresh,
  onApplying,
  reviewFromPlay,
  onAppliedFromPlay,
}: Props & { localFiles: readonly LocalModSelection[] }) {
  const { t } = useAppTranslation("gameSettings");
  const { id: profileId, current_revision: revision } = selected.profile;
  const [sourceChoice, setSource] = useState<string>();
  const source =
    sourceChoice && sources.includes(sourceChoice)
      ? sourceChoice
      : sources.length === 1
        ? sources[0]
        : undefined;
  const providerCatalogs = useProviderCatalogs(portId, generation, source, active && browsing);
  const [working, setWorking] = useState<ProviderWork>();
  const [failure, setFailure] = useState<string>();
  const reviewId = useId();
  const reviewHeadingId = `${reviewId}-heading`;
  const detailHeading = useRef<HTMLHeadingElement>(null);
  const reviewHeading = useRef<HTMLHeadingElement>(null);
  const alive = useRef(true);
  const requestId = useRef(new LatestRequestGeneration());
  const draftReview = useProviderDraftReview({
    portId,
    generation,
    profileId,
    revision,
    draft,
    localFiles,
    setDraft,
    onInstalled,
    onRefresh,
    onApplying,
    reviewFromPlay,
    onAppliedFromPlay,
    alive,
    requestId,
    setWorking,
    setFailure,
  });
  const { review, closeReview } = draftReview;
  const busy = Boolean(working) || review;
  useEffect(() => {
    onBusyChange(busy);
  }, [busy, onBusyChange]);
  useEffect(() => () => onBusyChange(false), [onBusyChange]);
  useEffect(() => {
    onReviewChange?.({ headingId: reviewHeadingId, open: review });
  }, [onReviewChange, review, reviewHeadingId]);
  useEffect(() => () => onReviewChange?.(undefined), [onReviewChange]);
  useEffect(() => {
    if (review) reviewHeading.current?.focus();
  }, [review]);

  const installed = installedProviderProjects(
    selected.revision.packages,
    providerCatalogs.catalogs,
  );
  const lookup = (item: Project) => modProjectKey(item.provider, item.project_id, item.game_id);
  const queued = (item: Project) =>
    draft.additions.some(
      (entry) => modProjectKey(entry.provider, entry.project, entry.gameId) === lookup(item),
    );
  const queue = (item: Project, file: File) => {
    if (!item.game_id) return;
    const gameId = item.game_id;
    if (!draftHasRoom(draft.additions.length + localFiles.length)) {
      setFailure(t("mods.workspace.draftLimit", { limit: MOD_SETUP_CAPACITY }));
      return;
    }
    setDraft((current) => ({
      ...current,
      additions: [
        ...current.additions.filter(
          (entry) => modProjectKey(entry.provider, entry.project, entry.gameId) !== lookup(item),
        ),
        {
          provider: item.provider,
          gameId,
          project: item.project_id,
          file: file.file_id,
          fileName: file.file_name,
          name: item.name,
        },
      ],
    }));
  };
  const undo = (provider: string, projectId: string, gameId: string | null | undefined) =>
    setDraft((current) => ({
      ...current,
      additions: current.additions.filter(
        (item) =>
          modProjectKey(item.provider, item.project, item.gameId) !==
          modProjectKey(provider, projectId, gameId),
      ),
    }));
  const projectDetails = useProviderProjectDetails({
    portId,
    generation,
    sources,
    onBrowse,
    setSource,
    setWorking,
    setFailure,
    queue,
    alive,
    requestId,
  });
  const { project, inspect, closeDetails } = projectDetails;
  useEffect(() => {
    if (project) detailHeading.current?.focus();
  }, [project]);

  const projectKey = project ? lookup(project) : undefined;
  const installedIds = projectKey ? installed.get(projectKey) : undefined;
  const count = draftSize(draft);
  const pendingAction = (item: Project) => (
    <>
      <span className="mod-catalog-pending">{t("mods.workspace.pendingAddition")}</span>
      <Button
        variant="outline"
        size="sm"
        disabled={disabled || busy}
        onClick={() => undo(item.provider, item.project_id, item.game_id)}
      >
        {t("mods.workspace.undo")}
      </Button>
    </>
  );
  const rowAction = (item: Project) =>
    queued(item) ? (
      pendingAction(item)
    ) : (
      <Button
        variant="outline"
        size="sm"
        disabled={disabled || Boolean(working)}
        onClick={() => void inspect(item, !installed.has(lookup(item)))}
      >
        {t(installed.has(lookup(item)) ? "mods.workspace.details" : "mods.workspace.add")}
      </Button>
    );
  const root = useRef<HTMLDivElement>(null);
  const onEscape = useEffectEvent((event: KeyboardEvent) => {
    if (!active || event.key !== "Escape" || event.defaultPrevented) return;
    if (review && !working) closeReview();
    else if (project && !review) closeDetails();
    else return;
    event.preventDefault();
    event.stopPropagation();
  });
  useEffect(() => {
    const owner = root.current;
    const onKey = (event: KeyboardEvent) => onEscape(event);
    owner?.addEventListener("keydown", onKey);
    return () => owner?.removeEventListener("keydown", onKey);
  }, []);
  return {
    root,
    working,
    failure,
    installed,
    profileId,
    busy,
    count,
    undo,
    catalog: { source, setSource, providerCatalogs, rowAction },
    details: { ...projectDetails, detailHeading, installedIds, queued, pendingAction, queue },
    reviewState: { ...draftReview, reviewId, reviewHeadingId, reviewHeading },
  };
}

export function ModProviderBrowser(props: Props) {
  const {
    portId,
    generation,
    sources,
    selected,
    browsing,
    active = true,
    disabled,
    draft,
    localFiles = [],
    undoLocal,
    setDraft,
    updates,
    onShowInstalled,
    onDiscard,
  } = props;
  const {
    root,
    working,
    failure,
    installed,
    catalog,
    details,
    reviewState,
    profileId,
    busy,
    count,
    undo,
  } = useModProviderBrowser({ ...props, localFiles });
  const { source, setSource, providerCatalogs, rowAction } = catalog;
  const {
    project,
    files,
    updateFiles,
    closeDetails,
    showUpdatedProject,
    inspect,
    detailHeading,
    installedIds,
    queued,
    pendingAction,
    queue,
  } = details;
  const {
    review,
    reviewButton,
    checkedDraft,
    clearPlans,
    closeReview,
    toggleReview,
    prepare,
    apply,
    reviewId,
    reviewHeadingId,
    reviewHeading,
  } = reviewState;
  return (
    <div className="grid min-w-0 gap-3" ref={root}>
      <ProviderReviewHeader
        count={count}
        working={working}
        disabled={disabled}
        reviewButton={reviewButton}
        review={review}
        reviewId={reviewId}
        toggleReview={toggleReview}
        failure={failure}
        showInstalled={browsing ? onShowInstalled : undefined}
        discard={onDiscard}
        draft={draft}
      />
      <ProviderCatalogRegion
        source={source}
        sources={sources}
        providerCatalogs={providerCatalogs}
        working={working}
        disabled={disabled}
        visible={browsing && !review && !project}
        active={active}
        setSource={setSource}
        installed={installed}
        inspect={inspect}
        rowAction={rowAction}
        generation={generation}
      />
      {!review && browsing && project && (
        <ProviderProjectDetails
          portId={portId}
          generation={generation}
          active={active}
          project={project}
          files={files}
          detailHeading={detailHeading}
          closeDetails={closeDetails}
          installedIds={installedIds}
          queued={queued(project)}
          pendingAction={pendingAction(project)}
          disabled={disabled}
          draft={draft}
          setDraft={setDraft}
          updateFiles={updateFiles}
          queue={queue}
        />
      )}
      {!browsing && !review && updates && sources.length > 0 && (
        <ModUpdateControl
          portId={portId}
          profileId={profileId}
          generation={generation}
          disabled={disabled || busy}
          {...updates}
          providerForPackage={(nativeId) =>
            selected.revision.packages?.find((item) => item.native_id === nativeId)?.provider
              ?.provider
          }
          showProject={showUpdatedProject}
        />
      )}
      {review && (
        <ProviderDraftReview
          reviewId={reviewId}
          reviewHeadingId={reviewHeadingId}
          reviewHeading={reviewHeading}
          profileName={selected.profile.display_name}
          draft={draft}
          count={count}
          localFiles={localFiles}
          undoLocal={undoLocal}
          setDraft={setDraft}
          checkedDraft={checkedDraft}
          working={working}
          disabled={disabled}
          clearPlans={clearPlans}
          undo={undo}
          closeReview={closeReview}
          apply={apply}
          prepare={prepare}
        />
      )}
    </div>
  );
}

function ProviderReviewHeader({
  count,
  working,
  disabled,
  reviewButton,
  review,
  reviewId,
  toggleReview,
  failure,
  showInstalled,
  discard,
  draft,
}: {
  count: number;
  working: ProviderWork | undefined;
  disabled: boolean;
  reviewButton: RefObject<HTMLButtonElement | null>;
  review: boolean;
  reviewId: string;
  toggleReview: () => void;
  failure: string | undefined;
  /** Present while browsing: opens Installed mods, where staged changes are listed. */
  showInstalled?: (() => void) | undefined;
  /** Drops every staged change after an inline confirmation. */
  discard?: (() => void) | undefined;
  /** The current staged draft; a discard confirmation applies only to it. */
  draft: ModDraft;
}) {
  const { t } = useAppTranslation("gameSettings");
  // The confirmation belongs to the exact draft it was asked about: any edit,
  // including undoing to nothing, ends it, and opening Review clears it.
  const [confirmingFor, setConfirmingFor] = useState<ModDraft>();
  const asking = confirmingFor === draft && count > 0 && !review;
  const setConfirming = (value: boolean) => setConfirmingFor(value ? draft : undefined);
  const discardButton = useRef<HTMLButtonElement>(null);
  const keepButton = useRef<HTMLButtonElement>(null);
  // Discard is replaced by the confirmation; keep focus on its safe choice.
  useEffect(() => {
    if (asking) keepButton.current?.focus();
  }, [asking]);
  const locked = disabled || Boolean(working);
  return (
    <>
      {count > 0 && (
        <ModReviewDock>
          <Icon glyph={Layers} />
          <span role="status" className="mod-review-dock-count">
            {asking
              ? t("mods.workspace.discardConfirm", { count })
              : t("mods.workspace.pendingCount", { count })}
          </span>
          {asking ? (
            <>
              <Button
                variant="destructive"
                disabled={locked}
                onClick={() => {
                  setConfirming(false);
                  discard?.();
                }}
              >
                {t("mods.workspace.discardAll")}
              </Button>
              <Button
                ref={keepButton}
                variant="ghost"
                onClick={() => {
                  setConfirming(false);
                  requestAnimationFrame(() => discardButton.current?.focus());
                }}
              >
                {t("mods.workspace.keepChanges")}
              </Button>
            </>
          ) : (
            <>
              {showInstalled && !review && (
                <Button variant="ghost" disabled={locked} onClick={showInstalled}>
                  {t("mods.workspace.showInstalled")}
                </Button>
              )}
              {discard && !review && (
                <Button
                  ref={discardButton}
                  variant="ghost"
                  disabled={locked}
                  onClick={() => setConfirming(true)}
                >
                  {t("mods.workspace.discard")}
                </Button>
              )}
            </>
          )}
          <Button
            ref={reviewButton}
            disabled={disabled || Boolean(working)}
            aria-expanded={review}
            aria-controls={review ? reviewId : undefined}
            onClick={() => {
              setConfirming(false);
              toggleReview();
            }}
          >
            {t("mods.workspace.review")}
          </Button>
        </ModReviewDock>
      )}
      {failure && (
        <p role="alert">
          <bdi>{failure}</bdi>
        </p>
      )}
    </>
  );
}

function ProviderCatalogRegion({
  source,
  sources,
  providerCatalogs,
  working,
  disabled,
  visible,
  active,
  setSource,
  installed,
  inspect,
  rowAction,
  generation,
}: Pick<Props, "sources" | "disabled" | "generation"> & {
  source: string | undefined;
  providerCatalogs: ReturnType<typeof useProviderCatalogs>;
  working: ProviderWork | undefined;
  visible: boolean;
  active: boolean;
  setSource: (provider: string) => void;
  installed: ReadonlyMap<string, readonly string[]>;
  inspect: (item: Project, add: boolean) => Promise<void>;
  rowAction: (item: Project) => ReactNode;
}) {
  const { t } = useAppTranslation("gameSettings");
  const { catalogs, catalogFailures, loading, loadCatalog } = providerCatalogs;
  return (
    <>
      {working === "files" && source && (
        <p role="status">{t("mods.browse.checking", { provider: providerName(source) })}</p>
      )}
      <div hidden={!visible}>
        {sources.length > 0 && (
          <ModProviderCatalog
            catalog={source ? catalogs[source] : undefined}
            source={source ?? ""}
            sources={sources}
            loading={Boolean(source && loading.has(source))}
            failed={Boolean(source && catalogFailures[source])}
            browseUrl={source ? catalogFailures[source]?.browseUrl : undefined}
            locked={disabled}
            setSource={setSource}
            refresh={() => {
              if (source) loadCatalog(source);
            }}
            installed={new Set(installed.keys())}
            showProject={(item) => void inspect(item, false)}
            action={rowAction}
            providerLabel={providerName}
            active={active && visible}
            generation={generation}
          />
        )}
      </div>
    </>
  );
}

function useProviderProjectDetails({
  portId,
  generation,
  sources,
  onBrowse,
  setSource,
  setWorking,
  setFailure,
  queue,
  alive,
  requestId,
}: Pick<Props, "portId" | "generation" | "sources" | "onBrowse"> & {
  setSource: (provider: string) => void;
  setWorking: Dispatch<SetStateAction<ProviderWork | undefined>>;
  setFailure: Dispatch<SetStateAction<string | undefined>>;
  queue: (item: Project, file: File) => void;
  alive: RefObject<boolean>;
  requestId: RefObject<LatestRequestGeneration>;
}) {
  const { t } = useAppTranslation("gameSettings");
  const [project, setProject] = useState<Project>();
  const [updateFiles, setUpdateFiles] = useState<readonly string[]>();
  const [files, setFiles] = useState<ProviderProjectView>();
  const returnFocus = useRef<HTMLElement | null>(null);
  const inspect = async (item: Project, add: boolean) => {
    const id = requestId.current.begin();
    const isCurrent = () => alive.current && requestId.current.isCurrent(id);
    returnFocus.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    setFailure(undefined);
    setWorking("files");
    if (!add) {
      setUpdateFiles(undefined);
      setProject(item);
      setFiles(undefined);
    }
    try {
      const read = await desktopApi.providerProject(
        portId,
        item.project_id,
        generation,
        item.provider,
      );
      if (!isCurrent()) return;
      if (
        read.port_id !== portId ||
        read.project.provider !== item.provider ||
        read.project.project_id !== item.project_id ||
        read.project.game_id !== item.game_id
      ) {
        throw new Error(t("mods.gameChanged"));
      }
      const singleFile = add ? unambiguousProjectFile(read) : undefined;
      if (singleFile) {
        queue(item, singleFile);
        return;
      }
      setProject(item);
      setFiles(read);
    } catch (error) {
      if (isCurrent()) setFailure(errorText(error));
    } finally {
      if (isCurrent()) setWorking(undefined);
    }
  };
  const closeDetails = () => {
    requestId.current.begin();
    setWorking(undefined);
    setProject(undefined);
    setUpdateFiles(undefined);
    setFiles(undefined);
    setFailure(undefined);
    requestAnimationFrame(() => returnFocus.current?.focus());
  };
  const showUpdatedProject = (
    projectId: string,
    provider: string,
    candidateFiles: readonly string[],
  ) => {
    if (!sources.includes(provider)) return;
    onBrowse();
    const request = requestId.current.begin();
    setWorking("files");
    setProject(undefined);
    setFiles(undefined);
    setFailure(undefined);
    setSource(provider);
    void desktopApi
      .providerProject(portId, projectId, generation, provider)
      .then((item) => {
        if (!alive.current || !requestId.current.isCurrent(request)) return;
        if (item.project.provider !== provider || item.project.project_id !== projectId) {
          throw new Error(t("mods.gameChanged"));
        }
        setProject(item.project);
        setFiles(item);
        setUpdateFiles(candidateFiles);
      })
      .catch((error) => {
        if (alive.current && requestId.current.isCurrent(request)) setFailure(errorText(error));
      })
      .finally(() => {
        if (alive.current && requestId.current.isCurrent(request)) setWorking(undefined);
      });
  };
  return { project, updateFiles, files, inspect, closeDetails, showUpdatedProject };
}

function installedProviderProjects(
  packages: ModSetupView["revision"]["packages"],
  catalogs: Record<string, ProviderCatalog>,
) {
  const installed = new Map<string, string[]>();
  for (const item of packages ?? []) {
    if (!item.provider) continue;
    const { provider, project: projectId, binding } = item.provider;
    const gameId = binding
      ? binding.provider === "gamebanana"
        ? String(binding.game_id)
        : binding.community
      : catalogs[provider]?.legacy_game_id;
    if (!gameId) continue;
    const key = modProjectKey(provider, projectId, gameId);
    installed.set(key, [...(installed.get(key) ?? []), item.native_id]);
  }
  return installed;
}

function useProviderDraftReview({
  portId,
  generation,
  profileId,
  revision,
  draft,
  localFiles,
  setDraft,
  onInstalled,
  onRefresh,
  onApplying,
  reviewFromPlay,
  onAppliedFromPlay,
  alive,
  requestId,
  setWorking,
  setFailure,
}: Pick<Props, "portId" | "generation" | "draft" | "setDraft" | "onInstalled"> & {
  profileId: string;
  revision: number;
  localFiles: readonly LocalModSelection[];
  onRefresh: Props["onRefresh"];
  onApplying: Props["onApplying"];
  reviewFromPlay: Props["reviewFromPlay"];
  onAppliedFromPlay: Props["onAppliedFromPlay"];
  alive: RefObject<boolean>;
  requestId: RefObject<LatestRequestGeneration>;
  setWorking: Dispatch<SetStateAction<ProviderWork | undefined>>;
  setFailure: Dispatch<SetStateAction<string | undefined>>;
}) {
  const { t } = useAppTranslation("gameSettings");
  const [review, setReview] = useState(false);
  const [playOrigin, setPlayOrigin] = useState(false);
  const [lastPlayRequest, setLastPlayRequest] = useState(reviewFromPlay);
  if (lastPlayRequest !== reviewFromPlay) {
    setLastPlayRequest(reviewFromPlay);
    if (draftSize(draft) > 0) {
      setPlayOrigin(true);
      setReview(true);
    }
  }
  const [checkedDraft, setCheckedDraft] = useState<CheckedProviderDraft>();
  const plans = checkedDraft?.plans;
  const edits = {
    packages: draft.packages.map(({ native_id, enabled }) => ({ native_id, enabled })),
    order: draft.order,
    local_files: localFiles.map(({ path, review }) => ({
      path,
      expected_plan_sha256: review.plan_sha256,
    })),
  };
  const reviewButton = useRef<HTMLButtonElement>(null);
  const staged = useRef<ProviderInstallPlan[]>([]);
  const cleanup = useRef<Promise<unknown>>(Promise.resolve());
  const applying = useRef(false);
  const discard = (items: readonly ProviderInstallPlan[]) => {
    if (!items.length) return;
    cleanup.current = cleanup.current.then(() =>
      Promise.allSettled(
        items.map((plan) => desktopApi.discardProviderInstall(portId, plan, generation)),
      ),
    );
  };
  useEffect(() => {
    alive.current = true;
    const request = requestId.current;
    return () => {
      alive.current = false;
      request.begin();
      if (!applying.current) discard(staged.current);
      staged.current = [];
    };
    // The component belongs to a single library generation.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const clearPlans = () => {
    discard(staged.current);
    staged.current = [];
    setCheckedDraft(undefined);
  };
  const closeReview = () => {
    clearPlans();
    setReview(false);
    setPlayOrigin(false);
    setFailure(undefined);
    requestAnimationFrame(() => reviewButton.current?.focus());
  };
  const prepare = async () => {
    setFailure(undefined);
    setWorking("review");
    const prepared: ProviderInstallPlan[] = [];
    try {
      await cleanup.current;
      if (!alive.current) return;
      for (const entry of draft.additions) {
        if (!entry.gameId) throw new Error(t("mods.workspace.chooseFileAgain"));
        const result = await desktopApi.planProviderInstall(
          portId,
          profileId,
          entry.project,
          entry.file,
          generation,
          entry.provider,
          entry.gameId,
        );
        prepared.push(result);
        if (!alive.current) {
          discard(prepared);
          return;
        }
        if (
          result.expected_revision !== revision ||
          result.profile_id !== profileId ||
          result.port_id !== portId ||
          result.provider.provider !== entry.provider ||
          result.provider.project !== entry.project ||
          result.file.file_id !== entry.file
        ) {
          throw new Error(t("mods.workspace.staleDraft"));
        }
      }
      const preview = await desktopApi.previewModSetupDraft(
        portId,
        profileId,
        revision,
        prepared,
        edits,
        generation,
      );
      if (!alive.current) {
        discard(prepared);
        return;
      }
      staged.current = prepared;
      setCheckedDraft({ plans: prepared, preview });
    } catch (error) {
      discard(prepared);
      if (alive.current) setFailure(errorText(error));
    } finally {
      if (alive.current) setWorking(undefined);
    }
  };
  const apply = async (allowCode: boolean) => {
    if (!plans || applying.current) return;
    setFailure(undefined);
    setWorking("apply");
    applying.current = true;
    onApplying?.(true);
    try {
      const receipt = await desktopApi.applyModSetupDraft(
        portId,
        profileId,
        revision,
        plans,
        edits,
        generation,
        allowCode,
      );
      setDraft(emptyModDraft);
      if (alive.current) {
        staged.current = [];
        closeReview();
        onInstalled(receipt);
        if (playOrigin) onAppliedFromPlay?.();
      }
    } catch (error) {
      if (alive.current) {
        clearPlans();
        const presentation = failurePresentation(error);
        if (
          presentation &&
          (presentation.mutation_state === "committed" ||
            presentation.mutation_state === "recovery_required")
        ) {
          const committedRevision = Number(presentation.technical_context.setup_revision);
          const digest = presentation.technical_context.setup_revision_digest ?? "";
          if (
            Number.isSafeInteger(committedRevision) &&
            committedRevision > revision &&
            /^[a-f0-9]{64}$/u.test(digest)
          ) {
            setDraft((current) => ({
              ...current,
              receipt: { revision: committedRevision, digest },
            }));
            setReview(false);
            setPlayOrigin(false);
          }
        }
        setFailure(errorText(error));
        onRefresh?.();
      } else {
        discard(plans);
      }
    } finally {
      applying.current = false;
      onApplying?.(false);
      if (alive.current) setWorking(undefined);
    }
  };

  const toggleReview = () => {
    if (review) closeReview();
    else {
      setFailure(undefined);
      setReview(true);
    }
  };
  return {
    review,
    reviewButton,
    checkedDraft,
    clearPlans,
    closeReview,
    toggleReview,
    prepare,
    apply,
  };
}

type CheckedProviderDraft = { plans: ProviderInstallPlan[]; preview: ModSetupDraftPreview };
type ProviderWork = "files" | "review" | "apply";

function ProviderDraftReview({
  reviewId,
  reviewHeadingId,
  reviewHeading,
  profileName,
  draft,
  count,
  localFiles,
  undoLocal,
  setDraft,
  checkedDraft,
  working,
  disabled,
  clearPlans,
  undo,
  closeReview,
  apply,
  prepare,
}: Pick<Props, "draft" | "setDraft" | "disabled"> & {
  reviewId: string;
  reviewHeadingId: string;
  reviewHeading: RefObject<HTMLHeadingElement | null>;
  profileName: string;
  undoLocal: Props["undoLocal"];
  count: number;
  localFiles: readonly LocalModSelection[];
  checkedDraft: CheckedProviderDraft | undefined;
  working: ProviderWork | undefined;
  clearPlans: () => void;
  undo: (provider: string, projectId: string, gameId: string | null | undefined) => void;
  closeReview: () => void;
  apply: (allowCode: boolean) => Promise<void>;
  prepare: () => Promise<void>;
}) {
  const { t } = useAppTranslation("gameSettings");
  const plans = checkedDraft?.plans;
  const codeMembers = (plan: ProviderInstallPlan) =>
    plan.members.filter((item) => item.runs_code?.length).map((item) => item.file_name);
  const needsPermission =
    Boolean(plans?.some((plan) => codeMembers(plan).length > 0)) ||
    Boolean(checkedDraft?.preview.local_code_packages?.length);
  return (
    <Notice intent="info">
      <div id={reviewId} data-slot="notice-body" className="grid gap-3">
        <h4 id={reviewHeadingId} ref={reviewHeading} tabIndex={-1} className="font-semibold">
          {t("mods.workspace.review")}
        </h4>
        <p>
          <bdi>{profileName}</bdi>
        </p>
        <ul className="m-0 grid list-none gap-2 p-0">
          {draft.additions.map((entry) => (
            <li key={modProjectKey(entry.provider, entry.project, entry.gameId)}>
              <ActionRow>
                <span>
                  {t("mods.workspace.pendingAddition")} <bdi>{entry.name}</bdi> ·{" "}
                  <bdi>{entry.fileName}</bdi>
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={Boolean(working)}
                  onClick={() => {
                    clearPlans();
                    undo(entry.provider, entry.project, entry.gameId);
                    if (count === 1) closeReview();
                  }}
                >
                  {t("mods.workspace.undo")}
                </Button>
              </ActionRow>
            </li>
          ))}
          {localFiles.map(({ review }) => (
            <li key={review.plan_sha256}>
              <ActionRow>
                <span>
                  {t("mods.workspace.pendingAddition")} <bdi>{review.native_id}</bdi>
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={Boolean(working)}
                  onClick={() => {
                    clearPlans();
                    undoLocal?.(review.plan_sha256);
                    if (count === 1) closeReview();
                  }}
                >
                  {t("mods.workspace.undo")}
                </Button>
              </ActionRow>
              {checkedDraft?.preview.local_code_packages?.includes(review.native_id) && (
                <Notice intent="warning">
                  <div data-slot="notice-body">
                    <p>
                      <Trans
                        t={t}
                        i18nKey="mods.browse.code"
                        count={1}
                        components={{ names: <bdi>{review.native_id}</bdi> }}
                      />
                    </p>
                    <code dir="ltr">{review.sha256}</code>
                  </div>
                </Notice>
              )}
            </li>
          ))}
          {draft.packages.map((edit) => (
            <li key={edit.native_id}>
              <ActionRow>
                <span>
                  {t(
                    edit.enabled === null
                      ? "mods.workspace.pendingRemoval"
                      : edit.enabled
                        ? "mods.workspace.pendingEnable"
                        : "mods.workspace.pendingDisable",
                  )}{" "}
                  <bdi>{edit.native_id}</bdi>
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={Boolean(working)}
                  onClick={() => {
                    clearPlans();
                    setDraft((current) => changeModEdit(current, [edit.native_id], undefined));
                    if (count === 1 && edit.beforeRemoval === undefined) closeReview();
                  }}
                >
                  {t("mods.workspace.undo")}
                </Button>
              </ActionRow>
            </li>
          ))}
          {draft.order && (
            <li>
              <ActionRow>
                <span>
                  {t("mods.workspace.pendingOrder")} <bdi>{draft.order.join(" · ")}</bdi>
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={Boolean(working)}
                  onClick={() => {
                    clearPlans();
                    setDraft((current) => ({ ...current, order: null }));
                    if (count === 1) closeReview();
                  }}
                >
                  {t("mods.workspace.undo")}
                </Button>
              </ActionRow>
            </li>
          )}
        </ul>
        {checkedDraft && <ModDraftPrecedence preview={checkedDraft.preview} />}
        {plans?.map((plan) => (
          <div key={plan.plan_sha256} className="grid gap-2">
            <h5 className="font-semibold">
              <bdi>{plan.project_name}</bdi>
            </h5>
            <ProviderInstallDetails plan={plan} codeMembers={codeMembers(plan)} />
          </div>
        ))}
        {working && (
          <p role="status">
            {t(working === "apply" ? "mods.browse.installing" : "mods.workspace.checkingFiles")}
          </p>
        )}
        <ActionRow>
          {plans ? (
            <Button
              disabled={disabled || Boolean(working)}
              onClick={() => void apply(needsPermission)}
            >
              {t(needsPermission ? "mods.workspace.applyCode" : "mods.workspace.apply")}
            </Button>
          ) : (
            <Button disabled={disabled || Boolean(working)} onClick={() => void prepare()}>
              {t("mods.workspace.checkFiles")}
            </Button>
          )}
          <Button variant="outline" disabled={Boolean(working)} onClick={closeReview}>
            {t("mods.browse.cancel")}
          </Button>
        </ActionRow>
      </div>
    </Notice>
  );
}

function ProviderProjectDetails({
  portId,
  generation,
  active,
  project,
  files,
  detailHeading,
  closeDetails,
  installedIds,
  queued,
  pendingAction,
  disabled,
  draft,
  setDraft,
  updateFiles,
  queue,
}: Pick<Props, "portId" | "generation" | "disabled" | "draft" | "setDraft"> & {
  active: boolean;
  project: Project;
  files: ProviderProjectView | undefined;
  detailHeading: RefObject<HTMLHeadingElement | null>;
  closeDetails: () => void;
  installedIds: readonly string[] | undefined;
  queued: boolean;
  pendingAction: ReactNode;
  updateFiles: readonly string[] | undefined;
  queue: (project: Project, file: File) => void;
}) {
  const { t } = useAppTranslation("gameSettings");
  return (
    <section className="mod-project-detail grid gap-3">
      <ActionRow>
        <Button variant="outline" size="sm" onClick={closeDetails}>
          {t("mods.browse.back")}
        </Button>
      </ActionRow>
      <h4 ref={detailHeading} tabIndex={-1} className="font-semibold">
        <bdi>{project.name}</bdi>
      </h4>
      {project.listing?.description && (
        // The provider's own plain-text summary; absent when it supplies none.
        <p className="mod-project-description">
          <bdi>{project.listing.description}</bdi>
        </p>
      )}
      <ModArtwork project={project} generation={generation} active={active} />
      {project.submitter && (
        <p>
          <Trans
            t={t}
            i18nKey="mods.browse.submittedBy"
            components={{ name: <bdi>{project.submitter}</bdi> }}
          />
        </p>
      )}
      <div>
        <ExternalLink
          href={project.profile_url}
          openUrl={() =>
            desktopApi.openProviderModProject(
              portId,
              project.project_id,
              generation,
              project.provider,
            )
          }
        >
          {t("mods.browse.sourcePage", { provider: providerName(project.provider) })}
        </ExternalLink>
      </div>
      {files?.freshness === "stale" && <p>{t("mods.workspace.cached")}</p>}
      {files?.project.status_unknown ? (
        <p>{t("mods.browse.eligibilityUnknown")}</p>
      ) : files?.project.obsolete ? (
        <p>{t("mods.browse.obsolete")}</p>
      ) : null}
      {installedIds && (
        <ActionRow>
          <span>{t("mods.workspace.installed")}</span>
          <Button
            variant="outline"
            disabled={disabled}
            onClick={() => {
              setDraft((current) =>
                changeModEdit(
                  current,
                  installedIds,
                  installedIds.every((id) =>
                    current.packages.some((edit) => edit.native_id === id && edit.enabled === null),
                  )
                    ? undefined
                    : null,
                ),
              );
            }}
          >
            {t(
              installedIds.every((id) =>
                draft.packages.some((edit) => edit.native_id === id && edit.enabled === null),
              )
                ? "mods.workspace.undoRemoval"
                : "mods.workspace.remove",
            )}
          </Button>
        </ActionRow>
      )}
      {queued ? (
        <ActionRow>{pendingAction}</ActionRow>
      ) : (
        files &&
        (!installedIds || updateFiles) && (
          <>
            {eligibleProjectFiles(files).length === 0 && <p>{t("mods.workspace.browseOnly")}</p>}
            {files.project.unreadable_files > 0 && (
              <p>
                {t("mods.browse.unreadable", {
                  count: files.project.unreadable_files,
                  provider: providerName(project.provider),
                })}
              </p>
            )}
            <ul className="m-0 grid list-none gap-2 p-0">
              {files.project.files
                .filter((file) => file.status_unknown)
                .map((file) => (
                  <li key={file.file_id} className="flex flex-wrap items-center gap-2">
                    <bdi>{file.file_name}</bdi>
                    <span>{t("mods.browse.eligibilityUnknown")}</span>
                  </li>
                ))}
              {eligibleProjectFiles(files)
                .filter((file) => !updateFiles || updateFiles.includes(file.file_id))
                .map((file) => (
                  <li key={file.file_id} className="flex flex-wrap items-center gap-2">
                    <bdi>{file.file_name}</bdi>
                    <span>{formatBytes(file.size)}</span>
                    <Button
                      variant="outline"
                      disabled={disabled}
                      onClick={() => queue(project, file)}
                    >
                      {t("mods.workspace.addFile", { file: file.file_name })}
                    </Button>
                  </li>
                ))}
            </ul>
          </>
        )
      )}
    </section>
  );
}

function ModDraftPrecedence({ preview }: { preview: ModSetupDraftPreview }) {
  const { t } = useAppTranslation("gameSettings");
  return (
    <>
      {preview.order.length > 0 && (
        <div>
          <p className="font-semibold">{t("mods.workspace.pendingOrder")}</p>
          <ol className="list-decimal ps-5">
            {preview.order.map((id) => (
              <li key={id}>
                <bdi>{id}</bdi>
              </li>
            ))}
          </ol>
        </div>
      )}
      {(preview.conflicts.length > 0 || preview.conflicts_truncated) && (
        <div>
          <p className="font-semibold">{t("mods.browse.conflictsHeading")}</p>
          <ul className="list-disc ps-5">
            {preview.conflicts.map((conflict) => (
              <li key={conflict.path}>
                <Trans
                  t={t}
                  i18nKey="mods.browse.conflict"
                  components={{
                    path: <bdi>{conflict.path}</bdi>,
                    providers: <bdi>{conflict.providers.join(t("mods.separator"))}</bdi>,
                    winner: <bdi>{conflict.winner}</bdi>,
                  }}
                />
              </li>
            ))}
          </ul>
          {preview.conflicts_truncated && <p>{t("mods.browse.truncated")}</p>}
        </div>
      )}
    </>
  );
}

function ProviderInstallDetails({
  plan,
  codeMembers,
}: {
  plan: ProviderInstallPlan;
  codeMembers: string[];
}) {
  const { t } = useAppTranslation("gameSettings");
  return (
    <>
      <p className="font-semibold">{t("mods.browse.installs")}</p>
      <ul className="m-0 list-disc ps-5 [overflow-wrap:anywhere]">
        {plan.members.map((member) => (
          <li key={member.file_name}>
            <Trans
              t={t}
              i18nKey="mods.browse.member"
              values={{ size: formatBytes(member.size) }}
              components={{ file: <bdi>{member.file_name}</bdi> }}
            />
          </li>
        ))}
        {plan.replaces.map((replaced) => (
          <li key={`replaces-${replaced}`}>
            <Trans
              t={t}
              i18nKey="mods.browse.replaces"
              components={{ name: <bdi>{replaced}</bdi> }}
            />
          </li>
        ))}
      </ul>
      {(plan.wrappers?.length ?? 0) > 1 && (
        <ul className="m-0 list-disc ps-5 [overflow-wrap:anywhere]">
          {plan.wrappers?.map((wrapper) => (
            <li key={wrapper.provider.project}>
              <Trans
                t={t}
                i18nKey="mods.browse.entryVersion"
                components={{
                  name: <bdi>{wrapper.provider.project}</bdi>,
                  version: <bdi>{wrapper.file.file_id}</bdi>,
                }}
              />
              <ul className="m-0 list-disc ps-5">
                {Object.keys(wrapper.members).map((member) => (
                  <li key={member}>
                    <bdi>{member}</bdi>
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ul>
      )}
      {plan.ignored_entries > 0 && (
        <p>{t("mods.browse.ignored", { count: plan.ignored_entries })}</p>
      )}
      {plan.unverified_claims.length > 0 && (
        <>
          <p className="font-semibold">{t("mods.browse.unverifiedHeading")}</p>
          <ul className="m-0 list-disc ps-5 [overflow-wrap:anywhere]">
            {plan.unverified_claims.map((claim) => (
              <li key={`claim-${claim}`}>
                <bdi>{claim}</bdi>
              </li>
            ))}
          </ul>
        </>
      )}
      <p className="text-sm [overflow-wrap:anywhere] text-pc-muted-foreground">
        <Trans
          t={t}
          i18nKey="mods.browse.digests"
          components={{
            download: <code dir="ltr">{plan.download_sha256}</code>,
            review: <code dir="ltr">{plan.plan_sha256}</code>,
          }}
        />
      </p>
      {codeMembers.length > 0 && (
        <Notice intent="warning">
          <div data-slot="notice-body">
            <p className="[overflow-wrap:anywhere]">
              <Trans
                t={t}
                i18nKey="mods.browse.code"
                count={codeMembers.length}
                components={{
                  names: <bdi>{codeMembers.join(t("mods.separator"))}</bdi>,
                }}
              />
            </p>
          </div>
        </Notice>
      )}
    </>
  );
}
