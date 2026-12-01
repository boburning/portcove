import { SetupLaunchDraftsProvider } from "./features/browsing/setup-launch-drafts";
import { useLibraryCapacity } from "./features/library/use-library-capacity";
import {
  LibraryRecoveryBundleContinuation,
  LibraryRecoveryBundleProvider,
} from "./components/LibraryRecoveryBundle";
import {
  EditCollectionButton,
  FavoriteGameButton,
  FavoritePreferenceFailure,
} from "./features/organization/OrganizationControls";
import { LatestRequestGeneration } from "./shared/concurrency-state";
import { readyToPlayAfter } from "./features/operations/ready-to-play";
import { TooltipProvider } from "./components/ui/tooltip";
import { ArrowLeft } from "lucide-react";
import { gameGroupId } from "./features/browsing/original-game";
import {
  addRequiredSource,
  replaceRegisteredSource,
} from "./features/source-health/source-actions";
import desktopPackage from "../package.json";
import { detailSections } from "./features/game-details/detail-sections";
import { AddGames } from "./components/AddGames";
import { SavedScanFeedback, savedScanSummary } from "./components/SavedScanFeedback";
import { useAppTranslation } from "./localization";
import { scrollWorkspaceTo, workspaceScrollTop } from "./workspace-scroll";
import { InterfaceSizeProvider } from "./InterfaceSize";
import { ApplicationUpdateNotices } from "./features/application-update/ApplicationUpdateNotices";
import { ApplicationUpdateSettings } from "./features/application-update/ApplicationUpdates";
import { ActionRow, Notice } from "./components/ui/patterns";
import { updateNoticeHidden } from "./features/organization/organization";
import { useOrganization } from "./features/organization/use-organization";
import { useFavorites } from "./features/favorites/use-favorites";
import { useApplicationUpdate } from "./features/application-update/use-application-update";
import {
  useCallback,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { usePortcoveData } from "./features/workspace/use-workspace-data";
import { SettingsExportResultsProvider } from "./features/workspace/settings-export-results";
import {
  sourcesKey,
  useStandingSetupCatchUp,
} from "./features/game-file-discovery/use-standing-setup";
import { useGithubAuth } from "./features/github-auth/use-github-auth";
import { useSourceHealth } from "./features/source-health/use-source-health";
import { useSourceIntakeState } from "./features/source-intake/use-source-intake-state";
import { usePortBackups } from "./features/backups/use-port-backups";
import { useUpdateCenter } from "./features/port-updates/use-update-center";
import { useOperationState } from "./features/operations/use-operation-state";
import { useOfficialCatalogAutoRefresh } from "./features/catalog-updates/use-official-catalog-auto-refresh";
import {
  canOpenExternalRegistration,
  canOpenInstalledResult,
  matchingSavedSource,
  targetInvocationContext,
} from "./features/operations/invocation-state";
import {
  useAdoptionPlanning,
  useInstallPlanning,
} from "./features/installation/use-installation-planning";
import { detailActions } from "./features/game-details/detail-actions";
import {
  libraryBrowsingKey,
  useLibraryBrowsingContext,
  type LibraryBrowsingContext,
} from "./features/app-shell/use-library-browsing-context";
import { useDetailWorkspaceNavigation } from "./features/app-shell/use-detail-workspace-navigation";
import { CurrentGamePlayControl, currentGamePlayKey } from "./features/app-shell/current-game-play";
import type { DetailOpening } from "./features/game-details/detail-sections";
import { focusDiscTool } from "./features/app-shell/focus-disc-tool";
import {
  focusSettingsTarget,
  revealSettingsHeading,
  settingsCategoryForTarget,
} from "./features/app-shell/focus-settings-target";
import {
  GameFileScanProvider,
  useGameFileScanObserver,
  type ScanResultRequest,
} from "./features/game-file-discovery/use-game-file-scan";
import {
  SetupReviewSelectionProvider,
  useSetupReviewSelection,
  usePendingSetupReview,
} from "./features/game-file-discovery/setup-review-selection";
import { useSetupSource } from "./features/app-shell/use-setup-source";
import { useStartupPlayRequest } from "./features/app-shell/use-startup-play-request";
import { focusApplicationUpdate } from "./features/application-update/focus-application-update";
import {
  useLibrarySelectionLanding,
  useLibrarySelectionReturn,
} from "./features/app-shell/use-library-selection-return";
import { useBootstrapState, type StartupFailure } from "./features/bootstrap/use-bootstrap-state";
import { AdoptionModal } from "./components/AdoptionModal";
import { LauncherLibraryImport } from "./components/LauncherLibraryImport";
import { useLauncherAdoptionChoice } from "./features/installation/use-launcher-adoption-choice";
import {
  LibraryMoveRecovery,
  transferRecoveryCanKeepOriginal,
  transferRecoveryRoot,
} from "./components/LibraryMove";
import { LibraryImportRecovery } from "./components/LibraryImport";
import {
  PageHeader,
  SettingsView,
  Sidebar,
  StatusLayer,
  WorkspaceToolbar,
  type HostToolActions,
} from "./components/Chrome";
import { CommandPalette } from "./components/CommandPalette";
import { DetailPanel } from "./components/DetailPanel";
import { GameAlternatives } from "./features/browsing/GameAlternatives";
import {
  type GameSourceDropReview,
  PortBrowser,
  SteamBatchLibraryAction,
  visibleRecentPort,
} from "./components/PortBrowser";
import { ListingDetailPanel } from "./components/ListingDetailPanel";
import { SelfServiceSetup } from "./components/SelfServiceSetup";
import { catalogEntries, usesSelfServiceDetail } from "./features/browsing/catalog-entry";
import { evaluateCatalogQuery, type CatalogQueryContext } from "./features/browsing/catalog-query";
import {
  useGameFileFilterContext,
  type GameFileFilterState,
} from "./features/browsing/use-game-file-filter-context";
import { ArtworkProvider } from "./artwork";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from "./components/ui/dialog";
import { SourceIntakeDialog, type SourceIntakeRequest } from "./components/SourceIntake";
import { OfficialDefinitionUpdates } from "./components/OfficialDefinitionUpdates";
import { UpdateCenter } from "./components/UpdateCenter";
import { FailureDetails } from "./components/FailureDetails";
import { SupportBundleExport } from "./components/SupportBundleExport";
import { Button } from "./components/ui/button";
import { WorkspaceRefreshNotice } from "./features/workspace/WorkspaceRefreshNotice";
import {
  pickHostToolExecutable,
  pickInstallFolder,
  pickLibraryFolder,
  pickMetadataExportPath,
  pickSourceArchivePath,
  pickSourcePath,
  type SourcePickerPurpose,
} from "./file-picker";
import { desktopApi } from "./api";
import { useThemePreference } from "./theme";
import { useGamepadNavigation } from "./gamepad";
import { focusRegion } from "./focus";
import { overlayBackAction } from "./overlay-stack";
import { useNativeSourceDrop } from "./native-source-drop";
import { useCommandSurface, withLibraryVisibility } from "./use-command-surface";
import type {
  ActivityRecord,
  BootstrapStatus,
  HostToolStatus,
  PortDefinition,
  SourceRecord,
} from "./types";
import {
  currentUpdateSnapshot,
  errorText,
  filterPorts,
  indexStatuses,
  mostRecentPort,
  preparationRecoveryPort,
  searchCatalogPorts,
  requiredSourceNeeds,
  summarizeLibrary,
  type DetailDestination,
  type View,
} from "./view-model";
import { gameIdentityLabel, gameTitle } from "./port-identity";
import { AutomaticSnapshotsProvider } from "./components/AutomaticSnapshotsSetting";
import { OperationPresentationProvider } from "./features/operations/operation-presentation";
import { referenceIdentity } from "./shared/reference-identity";
import { activeSourceHeroMediaContext, canCheckEditionArtwork } from "./hero-media";
import { useCollectionLayout } from "./features/browsing/use-collection-layout";
import { InvocationOwnerProvider } from "./features/operations/invocation-owner";
import { withoutVerbatimPrefix } from "./path-presentation";

export const missingBootstrapError = {
  code: "state",
  message: "Portcove could not start, and no error details were provided.",
  details: {},
} as const;

export default function App() {
  return (
    <TooltipProvider>
      <InterfaceSizeProvider>
        <InvocationOwnerProvider>
          <LibraryRecoveryBundleProvider>
            <PortcoveApp />
          </LibraryRecoveryBundleProvider>
        </InvocationOwnerProvider>
      </InterfaceSizeProvider>
    </TooltipProvider>
  );
}

function PortcoveApp() {
  const [browsingContexts, setBrowsingContexts] = useState(
    () => new Map<string, LibraryBrowsingContext>(),
  );
  const rememberBrowsingContext = useCallback((root: string, context: LibraryBrowsingContext) => {
    setBrowsingContexts((current) => {
      const next = new Map(current);
      const key = libraryBrowsingKey(root);
      next.delete(key);
      next.set(key, context);
      if (next.size > 8) next.delete(next.keys().next().value!);
      return next;
    });
  }, []);
  const { bootstrap, bootstrapError, recoveryPending, switchLibrary, resetLibrary } =
    useBootstrapState();
  const {
    switchFromSettings,
    resetFromSettings,
    returnToSelection,
    consume: consumeLibrarySelectionReturn,
  } = useLibrarySelectionReturn(bootstrap?.generation, switchLibrary, resetLibrary);
  if (bootstrapError)
    return (
      <BootstrapRecovery
        error={bootstrapError}
        recoveryPending={recoveryPending}
        switchLibrary={switchLibrary}
        resetLibrary={resetLibrary}
      />
    );
  if (!bootstrap) return <BootstrapLoading />;
  if (!bootstrap.ready)
    return (
      <BootstrapRecovery
        key={bootstrap.generation}
        error={bootstrap.error ?? missingBootstrapError}
        recoveryPending={recoveryPending}
        switchLibrary={switchLibrary}
        resetLibrary={resetLibrary}
      />
    );
  return (
    <GameFileScanProvider key={bootstrap.generation} generation={bootstrap.generation}>
      <SetupReviewSelectionProvider>
        <SetupLaunchDraftsProvider>
          <Workspace
            bootstrap={bootstrap}
            initialBrowsingContext={
              bootstrap.library_root
                ? browsingContexts.get(libraryBrowsingKey(bootstrap.library_root))
                : undefined
            }
            rememberBrowsingContext={rememberBrowsingContext}
            switchLibrary={switchFromSettings}
            resetLibrary={resetFromSettings}
            returnToSelection={returnToSelection}
            consumeLibrarySelectionReturn={consumeLibrarySelectionReturn}
          />
        </SetupLaunchDraftsProvider>
      </SetupReviewSelectionProvider>
    </GameFileScanProvider>
  );
}

function BootstrapLoading() {
  return (
    <main
      className="bootstrap-state m-[0_auto] flex min-h-[100vh] w-[min(42rem,_calc(100%_-_2_*_var(--space-8)))] flex-col justify-center gap-4"
      aria-live="polite"
    >
      <p className="eyebrow mb-[6px] text-[length:var(--text-xs)] font-bold tracking-[0.16em] text-[var(--color-primary-text)] [&:not(.eyebrow)]:text-[var(--color-text-muted)]">
        Portcove
      </p>
      <h1>Opening your Portcove library</h1>
      <p className="[&:not(.eyebrow)]:text-[var(--color-text-muted)]">
        Loading the catalog, recovery history, and release information.
      </p>
    </main>
  );
}

export function BootstrapRecovery({
  error,
  recoveryPending = false,
  switchLibrary,
  chooseFolder = pickLibraryFolder,
  resetLibrary,
}: {
  error: StartupFailure;
  recoveryPending?: boolean;
  switchLibrary?: (path: string) => Promise<void>;
  chooseFolder?: (current: string) => Promise<string | null>;
  resetLibrary?: () => Promise<void>;
}) {
  const { t } = useAppTranslation("common");
  const [actionError, setActionError] = useState<string>();
  const [transferPending, setTransferPending] = useState(false);
  const [readingDestination, setReadingDestination] = useState(false);
  const [selectionReview, setSelectionReview] = useState<{
    kind: "switch" | "reset";
    path: string;
  }>();
  const invalidPreferences = error.details.invalid_host_preference_document === "true";
  const reviewSelection = async (kind: "switch" | "reset") => {
    setActionError(undefined);
    setReadingDestination(true);
    try {
      const path = await (kind === "switch" ? chooseFolder("") : desktopApi.defaultLibraryRoot());
      if (path?.trim()) setSelectionReview({ kind, path });
      else if (kind === "reset") throw new Error("The default library location is unavailable.");
    } catch (value) {
      setActionError(errorText(value));
    } finally {
      setReadingDestination(false);
    }
  };
  const applySelection = async () => {
    if (!selectionReview) return;
    try {
      if (selectionReview.kind === "switch") await switchLibrary?.(selectionReview.path);
      else await resetLibrary?.();
    } catch (value) {
      setActionError(errorText(value));
    } finally {
      setSelectionReview(undefined);
    }
  };
  useGamepadNavigation(() => {});
  const recoveryRoot = transferRecoveryRoot(error);
  const canKeepOriginal = transferRecoveryCanKeepOriginal(error);
  const importRoot = transferRecoveryRoot(error, "import_destination");
  const pending = recoveryPending || transferPending || readingDestination;
  const hasGenericUncertainty =
    error.presentation?.presentation_key === "state_unavailable" &&
    error.presentation.mutation_state === "unknown";
  return (
    <main className="bootstrap-state bootstrap-error startup-recovery">
      <header className="startup-recovery-heading">
        <h1>Portcove couldn’t start</h1>
        <p className="text-pc-muted-foreground" role="alert">
          {hasGenericUncertainty ? t("failure.outcome.unknown") : errorText(error)}
        </p>
      </header>
      {error.presentation ? (
        <FailureDetails
          presentation={error.presentation}
          code={error.code}
          contextLabel={startupDetailLabel}
          contextValue={startupDetailValue}
          showMutationSummary={!hasGenericUncertainty}
        />
      ) : (
        <StartupTechnicalDetails error={error} />
      )}
      {(recoveryRoot || importRoot) && (
        <section className="startup-recovery-resolution" aria-label="Unfinished library change">
          {recoveryRoot && (
            <LibraryMoveRecovery
              source={recoveryRoot}
              canKeepOriginal={canKeepOriginal}
              disabled={pending}
              onBusyChange={setTransferPending}
            />
          )}
          {importRoot && (
            <LibraryImportRecovery
              destination={importRoot}
              bundle={error.details.recovery_action === "resume_library_recovery_restore"}
              onOpenRestored={
                switchLibrary && !invalidPreferences
                  ? () => setSelectionReview({ kind: "switch", path: importRoot })
                  : undefined
              }
              disabled={pending}
              onBusyChange={setTransferPending}
            />
          )}
        </section>
      )}
      <p className="text-pc-muted-foreground">
        {recoveryRoot || importRoot
          ? "Review the recovery above first. Retry startup after resolving the unfinished transfer, or choose a different library."
          : "Review the error details, then retry startup. If the current library is the cause, choose another library or return to the platform default."}
      </p>
      <ActionRow aria-busy={pending}>
        <Button
          className="[align-self:flex-start]"
          type="button"
          variant={recoveryRoot || importRoot ? "outline" : "primary"}
          disabled={pending}
          onClick={() => window.location.reload()}
        >
          Retry startup
        </Button>
        <Button
          className="[align-self:flex-start]"
          type="button"
          variant="outline"
          disabled={pending || !switchLibrary || invalidPreferences}
          onClick={() => {
            void reviewSelection("switch");
          }}
        >
          Choose library
        </Button>
        <Button
          className="[align-self:flex-start]"
          type="button"
          variant="outline"
          disabled={pending || !resetLibrary}
          onClick={() => {
            void reviewSelection("reset");
          }}
        >
          Use platform default
        </Button>
      </ActionRow>
      {invalidPreferences && (
        <p>
          Use the platform default to replace the invalid preferences before choosing another
          library.
        </p>
      )}
      {actionError && <p role="alert">{actionError}</p>}
      {selectionReview && (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open && !pending) setSelectionReview(undefined);
          }}
        >
          <DialogContent showCloseButton={false}>
            <DialogTitle>Open this library at startup?</DialogTitle>
            <DialogDescription>
              Portcove will open this location now and on future launches. Existing files stay in
              place.
            </DialogDescription>
            <code className="block wrap-anywhere" dir="ltr">
              {selectionReview.path}
            </code>
            {selectionReview.kind === "reset" && (
              <p>
                {invalidPreferences
                  ? "This replaces the invalid preferences and resets saved language and tool paths."
                  : "Valid language and tool preferences are kept. If Portcove finds an invalid preference document, it resets language and tool paths."}
              </p>
            )}
            <DialogFooter>
              <Button
                variant="outline"
                disabled={pending}
                onClick={() => setSelectionReview(undefined)}
              >
                Cancel
              </Button>
              <Button variant="primary" disabled={pending} onClick={() => void applySelection()}>
                Open reviewed library
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
      <section
        aria-label="Support report"
        className="grid min-w-0 gap-3 border-t border-pc-border pt-4"
        data-focus-group
      >
        <h2>Create support report</h2>
        <SupportBundleExport
          disabled={pending}
          createSupportBundle={desktopApi.createSupportBundle}
        />
      </section>
    </main>
  );
}

function StartupTechnicalDetails({ error }: { error: StartupFailure }) {
  return (
    <details>
      <summary data-focusable>Technical details</summary>
      <dl className="grid gap-3 rounded-pc-md border border-pc-border bg-[var(--color-bg-inset)] p-4">
        <div>
          <dt className="text-xs text-pc-muted-foreground">Error code</dt>
          <dd className="m-0 min-w-0 font-mono [overflow-wrap:anywhere] whitespace-pre-wrap [unicode-bidi:plaintext]">
            {error.code}
          </dd>
        </div>
        {Object.entries(error.details).map(([key, value]) => {
          const label = startupDetailLabel(key);
          return (
            <div key={key}>
              <dt className="text-xs text-pc-muted-foreground">{label ?? <code>{key}</code>}</dt>
              <dd className="m-0 min-w-0 font-mono [overflow-wrap:anywhere] whitespace-pre-wrap [unicode-bidi:plaintext]">
                {startupDetailValue(key, value)}
              </dd>
            </div>
          );
        })}
      </dl>
    </details>
  );
}

const startupPathDetails = new Set([
  "path",
  "library_root",
  "lock_path",
  "import_destination",
  "retained_source",
]);

/** Shows recorded paths as the player knows them; recovery actions keep Core's raw value. */
function startupDetailValue(key: string, value: string) {
  return startupPathDetails.has(key) ? withoutVerbatimPrefix(value) : value;
}

function startupDetailLabel(key: string) {
  const labels: Record<string, string> = {
    path: "Path",
    library_root: "Library folder",
    lock_path: "Library lock file",
    cause: "Cause",
    expected_version: "Expected version",
    actual_version: "Actual version",
    library_schema_version: "Library format version",
    supported_schema_version: "Supported library format version",
    migration_version: "Migration version",
    migration_name: "Migration",
    recovery_action: "Recovery action",
    transfer_id: "Transfer ID",
    import_destination: "Import destination",
    retained_source: "Original library folder",
  };
  return Object.hasOwn(labels, key) ? labels[key] : undefined;
}

type WorkspaceProps = {
  bootstrap: BootstrapStatus;
  initialBrowsingContext?: LibraryBrowsingContext | undefined;
  rememberBrowsingContext: (root: string, context: LibraryBrowsingContext) => void;
  switchLibrary: (path: string, review?: string) => Promise<void>;
  resetLibrary: (review?: string) => Promise<void>;
  returnToSelection?: "switch" | "reset" | undefined;
  consumeLibrarySelectionReturn: () => void;
};

function workspaceDetailBackLabel(view: View, addGamesOpen: boolean, origin: string | undefined) {
  const fromInstallResult = origin?.startsWith("install-result:") ?? false;
  if (
    addGamesOpen &&
    (origin?.startsWith("add-games:") ||
      origin?.startsWith("add-games-folders") ||
      (fromInstallResult && view === "library"))
  )
    return "Back to Add games";
  const destination = fromInstallResult ? view : origin?.split(":", 1)[0];
  if (destination === "library") return "Back to Library";
  if (destination === "catalog") return "Back to Discover";
  if (destination === "updates") return "Back to Activity";
  if (fromInstallResult && destination === "settings") return "Back to Settings";
  return undefined;
}

function workspaceSourceIntakeReturnFocus(portId: string) {
  const detail = [...document.querySelectorAll<HTMLElement>("[data-detail-port-id]")].find(
    (element) => element.dataset.detailPortId === portId,
  );
  return (
    detail?.querySelector<HTMLButtonElement>(".primary-actions button:not(:disabled)") ??
    detail?.querySelector<HTMLButtonElement>(".detail-back") ??
    null
  );
}

function checkSourceSetupHandoff(
  request: SourceIntakeRequest,
  registered: SourceRecord,
  model: Pick<ReturnType<typeof useAppModel>, "port" | "status" | "source" | "bios">,
  selectedId: string | undefined,
  libraryGeneration: number,
  refreshFailed: boolean,
) {
  const { setup, portId, generation, purpose, profile } = request;
  const status = model.status;
  if (
    !setup ||
    selectedId !== portId ||
    model.port?.id !== portId ||
    generation !== libraryGeneration ||
    status?.channel !== setup.channel ||
    status.active ||
    status.external_runtime ||
    refreshFailed
  )
    return {
      refusal: "This setup has changed. Close this check and review setup on the game page.",
    };

  const current = purpose === "bios" ? model.bios : model.source;
  const other = purpose === "bios" ? model.source : model.bios;
  if (
    registered.profile_id !== profile.id ||
    JSON.stringify(registered) !== JSON.stringify(current) ||
    JSON.stringify(setup.other) !== JSON.stringify(other)
  )
    return {
      refusal:
        "The saved files have changed. Close this check and check the current files before continuing.",
    };

  return {
    channel: setup.channel,
    install: status.port_actions?.find((action) => action.action === "install"),
  };
}

function nextSourceSetupProfile(
  install: ReturnType<typeof checkSourceSetupHandoff>["install"],
  purpose: SourceIntakeRequest["purpose"],
  model: Pick<ReturnType<typeof useAppModel>, "sourceProfile" | "biosProfile">,
) {
  if (install?.availability !== "waiting") return;
  if (install.reason === "missing_bios" && purpose === "game") return model.biosProfile;
  if (install.reason === "missing_source" && purpose === "bios") return model.sourceProfile;
}

type WorkspaceLibraryState = ReturnType<typeof useWorkspaceLibrary>;

function workspaceArtworkRead({
  artworkPort,
  artworkStatus,
  artworkProfile,
  artworkSource,
  data,
  ui,
  generation,
}: {
  artworkPort: ReturnType<typeof useAppModel>["entry"];
  artworkStatus: ReturnType<typeof useAppModel>["status"];
  artworkProfile: string | null | undefined;
  artworkSource: SourceRecord | undefined;
  data: WorkspaceLibraryState["data"];
  ui: Pick<UiState, "selectedId" | "sourcePath">;
  generation: number;
}) {
  return artworkPort &&
    artworkProfile &&
    artworkSource &&
    !data.refreshFailure &&
    (artworkStatus?.active
      ? artworkStatus.readiness?.active_game_source_profile === artworkProfile &&
        (artworkStatus.readiness.source === "current" ||
          artworkStatus.readiness.source === "not_checked")
      : !artworkStatus?.external_runtime) &&
    (!ui.selectedId || !ui.sourcePath.trim() || ui.sourcePath === artworkSource.path) &&
    canCheckEditionArtwork(artworkPort, artworkPort.listing?.original_game)
    ? { profileId: artworkProfile, generation: generation }
    : undefined;
}

function workspaceSourcePort(
  data: WorkspaceLibraryState["data"],
  selectedId: UiState["selectedId"],
) {
  return data.statuses.some(
    (status) => status.port_id === selectedId && status.external_runtime?.user_selected,
  )
    ? undefined
    : data.catalog?.ports.find((port) => port.id === selectedId);
}

function useWorkspaceSourceHealth({
  bootstrap,
  data,
  ui,
  model,
  favorites,
  organization,
  operations,
}: Pick<WorkspaceProps, "bootstrap"> &
  Pick<WorkspaceLibraryState, "data" | "ui" | "favorites" | "organization" | "operations"> & {
    model: ReturnType<typeof useAppModel>;
  }) {
  const selectedPort = workspaceSourcePort(data, ui.selectedId);
  const recentArtworkPort =
    ui.view === "library" && !ui.selectedId && !favorites.only
      ? visibleRecentPort(model.recent, organization, model.entries, model.statusMap)?.port
      : undefined;
  const artworkPort = selectedPort && model.entry ? model.entry : recentArtworkPort;
  const artworkStatus = artworkPort && model.statusMap.get(artworkPort.id);
  const artworkProfile = artworkPort?.source_profile;
  const artworkSource = data.sources.find(({ profile_id }) => profile_id === artworkProfile);
  const artworkRead = workspaceArtworkRead({
    artworkPort,
    artworkStatus,
    artworkProfile,
    artworkSource,
    data,
    ui,
    generation: bootstrap.generation,
  });
  const inspectionProfiles =
    ui.view === "settings"
      ? data.sources.map((source) => source.profile_id)
      : [
          selectedPort?.source_profile,
          selectedPort?.bios_source_profile,
          artworkRead?.profileId,
        ].filter((profile): profile is string => Boolean(profile));
  const inspectionScope = [
    bootstrap.generation,
    referenceIdentity(data.catalog?.source_catalog ?? null),
    referenceIdentity(data.listingCatalog ?? null),
    Boolean(data.refreshFailure),
    artworkPort?.id,
    artworkStatus?.active?.id,
    artworkStatus?.readiness?.source,
  ].join("|");
  return useSourceHealth(
    operations.perform,
    data.sources,
    inspectionProfiles,
    inspectionScope,
    data.queryClient,
    artworkRead,
  );
}

function useWorkspaceSourceDrop({
  bootstrap,
  data,
  ui,
  model,
  openSourceIntake,
}: Pick<WorkspaceProps, "bootstrap"> &
  Pick<WorkspaceLibraryState, "data" | "ui"> & {
    model: ReturnType<typeof useAppModel>;
    openSourceIntake: ReturnType<typeof useSourceIntakeState>["open"];
  }) {
  const [groupDrop, setGroupDrop] = useState<{
    request: { gameId: string; paths: string[] };
    generation: number;
    catalog: typeof data.catalog;
    query: string;
    filter: typeof ui.filter;
    listings: typeof data.listingCatalog;
  }>();
  const canReviewGroupedDrop = (gameId: string) =>
    ui.view === "catalog" &&
    !model.queryPending &&
    model.visible.some((entry) => gameGroupId(entry) === gameId);
  const pendingGroupDrop =
    groupDrop?.generation === bootstrap.generation &&
    groupDrop.catalog === data.catalog &&
    groupDrop.listings === data.listingCatalog &&
    groupDrop.query === ui.query &&
    groupDrop.filter === ui.filter &&
    canReviewGroupedDrop(groupDrop.request.gameId)
      ? groupDrop.request
      : undefined;
  if (groupDrop && !pendingGroupDrop) setGroupDrop(undefined);
  const gameSourceDropReview: GameSourceDropReview = {
    pending: pendingGroupDrop,
    dismiss: () => setGroupDrop((current) => (current === groupDrop ? undefined : current)),
    select: (drop) => {
      const port = data.catalog?.ports.find((candidate) => candidate.id === drop.portId);
      if (
        !pendingGroupDrop ||
        !port ||
        gameGroupId(model.entries.find((entry) => entry.id === port.id) ?? port) !==
          pendingGroupDrop.gameId ||
        port.source_profile !== drop.profileId
      )
        return;
      setGroupDrop(undefined);
      openSourceIntake(drop.portId, drop.profileId, pendingGroupDrop.paths);
    },
  };
  const nativeSourceDrag = useNativeSourceDrop((drop) => {
    if ("gameId" in drop) {
      if (!canReviewGroupedDrop(drop.gameId)) return;
      setGroupDrop({
        request: drop,
        generation: bootstrap.generation,
        catalog: data.catalog,
        listings: data.listingCatalog,
        query: ui.query,
        filter: ui.filter,
      });
    } else {
      setGroupDrop(undefined);
      openSourceIntake(drop.portId, drop.profileId, drop.paths);
    }
  });
  return { nativeSourceDrag, gameSourceDropReview };
}

function renderWorkspaceExtraSetup({
  model,
  bootstrap,
  operations,
  data,
}: Pick<WorkspaceProps, "bootstrap"> &
  Pick<WorkspaceLibraryState, "data" | "operations"> & {
    model: ReturnType<typeof useAppModel>;
  }) {
  return (
    model.entry?.listing &&
    !model.status?.active &&
    !model.status?.staged &&
    !model.status?.external_runtime && (
      <div className="mt-6 border-t border-pc-border pt-4">
        <SelfServiceSetup
          devicePlatform={model.queryContext.devicePlatform}
          libraryRoot={bootstrap.library_root ?? undefined}
          key={`${model.entry.id}:${bootstrap.generation}`}
          entry={model.entry}
          status={model.status}
          generation={bootstrap.generation}
          perform={operations.perform}
          onChanged={data.refreshAfterMutation}
        />
      </div>
    )
  );
}

type WorkspaceContentProps = Pick<WorkspaceProps, "bootstrap"> &
  Pick<
    WorkspaceLibraryState,
    | "data"
    | "collection"
    | "organization"
    | "favorites"
    | "github"
    | "updates"
    | "switchLibraryWithContext"
    | "resetLibraryWithContext"
    | "setupSource"
    | "setSetupSource"
    | "ui"
    | "operations"
  > & {
    model: ReturnType<typeof useAppModel>;
    sourceHealth: SourceHealthState;
    installPlanning: InstallPlanningState;
    backups: BackupState;
    detailBackLabel: string | undefined;
    switchPortDetails: ReturnType<typeof useDetailWorkspaceNavigation>["replace"];
    setPrimaryView: UiState["setView"];
    detailOpening: ReturnType<typeof useDetailWorkspaceNavigation>["opening"];
    closePortDetails: ReturnType<typeof useDetailWorkspaceNavigation>["close"];
    openSourceIntake: ReturnType<typeof useSourceIntakeState>["open"];
    setupOriginalRequests: { current: LatestRequestGeneration };
    openHostTool: (toolId: string) => void;
    addGamesOpen: boolean;
    openAddGames: () => void;
    openGameFileScan: () => void;
    organizationViews: { library: string; catalog: string };
    organizationKey: "library" | "catalog";
    setOrganizationView: (value: string) => void;
    nativeSourceDrag: ReturnType<typeof useNativeSourceDrop>;
    gameSourceDropReview: GameSourceDropReview;
    hostToolActions: HostToolActions;
    applicationUpdate: ReturnType<typeof useApplicationUpdate>;
    openPortDetails: ReturnType<typeof useDetailWorkspaceNavigation>["open"];
    appearance: ReturnType<typeof useThemePreference>;
  };

function renderWorkspaceDetail({
  model,
  bootstrap,
  ui,
  operations,
  sourceHealth,
  installPlanning,
  backups,
  detailBackLabel,
  switchPortDetails,
  setPrimaryView,
  detailOpening,
  closePortDetails,
  openSourceIntake,
  setupOriginalRequests,
  openHostTool,
  data,
  organization,
  favorites,
}: WorkspaceContentProps) {
  const implementationControl = model.entry && (
    <>
      <GameAlternatives
        port={model.entry}
        ports={model.entries.filter(
          (candidate) => gameGroupId(candidate) === gameGroupId(model.entry!),
        )}
        statuses={model.statusMap}
        organization={organization}
        onSelect={(portId) => switchPortDetails(portId)}
      />
    </>
  );
  const setupAvailabilityControl = model.entry && (
    <>
      <OfficialDefinitionUpdates
        portId={model.entry.id}
        portName={model.entry.name}
        expectedSetupId={model.entry.officialSetupId}
        generation={bootstrap.generation}
        busy={Boolean(operations.busy)}
        perform={operations.perform}
        onChanged={data.refreshAfterMutation}
        openSettings={() => {
          ui.setSettingsCategory("updates");
          setPrimaryView("settings");
          window.requestAnimationFrame(() => focusRegion("workspace"));
        }}
      />
    </>
  );
  if (model.entry && usesSelfServiceDetail(model.entry, model.status))
    return (
      <ListingDetailPanel
        backLabel={detailBackLabel}
        libraryRoot={bootstrap.library_root ?? undefined}
        organization={organization}
        openSupport={() => {
          ui.setSettingsCategory("advanced");
          setPrimaryView("settings");
        }}
        key={model.entry.id}
        opening={detailOpening}
        entry={model.entry}
        groupPorts={model.entries.filter(
          (candidate) => gameGroupId(candidate) === gameGroupId(model.entry!),
        )}
        implementationControl={implementationControl}
        managementSupplement={setupAvailabilityControl}
        favorites={favorites}
        status={model.status}
        generation={bootstrap.generation}
        perform={operations.perform}
        onChanged={data.refreshAfterMutation}
        close={closePortDetails}
      />
    );
  if (model.port)
    return (
      <>
        <SelectedPortPanel
          implementationControl={implementationControl}
          managementSupplement={setupAvailabilityControl}
          backLabel={detailBackLabel}
          favorites={favorites}
          extraFiles={renderWorkspaceExtraSetup({ model, bootstrap, operations, data })}
          organization={organization}
          openSupport={() => {
            ui.setSettingsCategory("advanced");
            setPrimaryView("settings");
          }}
          openActivity={() => setPrimaryView("updates")}
          opening={detailOpening}
          model={model}
          ui={ui}
          operations={operations}
          sourceHealth={sourceHealth}
          installPlanning={installPlanning}
          backups={backups}
          activities={data.activities}
          libraryGeneration={bootstrap.generation}
          libraryRoot={bootstrap.library_root ?? undefined}
          refreshAfterMutation={data.refreshAfterMutation}
          checkAgain={data.refresh}
          openSourceIntake={openSourceIntake}
          setupOriginalRequests={setupOriginalRequests}
          openHostTool={openHostTool}
          openLibraryStorage={() => {
            ui.setSettingsCategory("library-storage");
            setPrimaryView("settings");
            window.requestAnimationFrame(() => focusSettingsTarget("library-storage"));
          }}
          close={closePortDetails}
        />
      </>
    );
}

function renderWorkspaceContent(props: WorkspaceContentProps) {
  const detail = renderWorkspaceDetail(props);
  if (detail) return detail;
  const {
    model,
    bootstrap,
    ui,
    operations,
    sourceHealth,
    setPrimaryView,
    addGamesOpen,
    openAddGames,
    openGameFileScan,
    organizationViews,
    organizationKey,
    setOrganizationView,
    nativeSourceDrag,
    gameSourceDropReview,
    hostToolActions,
    applicationUpdate,
    openPortDetails,
    data,
    collection,
    organization,
    favorites,
    github,
    updates,
    switchLibraryWithContext,
    resetLibraryWithContext,
    setupSource,
    setSetupSource,
    appearance,
  } = props;
  if (addGamesOpen && ui.view === "library") return null;
  return (
    <CurrentView
      onAddGames={openAddGames}
      onOpenGameFileScan={openGameFileScan}
      collection={collection}
      organization={organization}
      organizationSelection={{
        value: organizationViews[organizationKey],
        onChange: setOrganizationView,
      }}
      favorites={favorites}
      data={data}
      ui={{ ...ui, setView: setPrimaryView }}
      model={model}
      operations={operations}
      github={github}
      updates={updates}
      sourceHealth={sourceHealth}
      appearance={appearance}
      bootstrap={bootstrap}
      switchLibrary={switchLibraryWithContext}
      resetLibrary={resetLibraryWithContext}
      nativeSourceDrag={nativeSourceDrag}
      gameSourceDropReview={gameSourceDropReview}
      hostToolActions={hostToolActions}
      applicationUpdates={
        <ApplicationUpdateSettings
          update={applicationUpdate}
          currentVersion={desktopPackage.version}
          generation={bootstrap.generation}
          disabled={Boolean(operations.busy)}
        />
      }
      openPortDetails={openPortDetails}
      setupSource={setupSource}
      setSetupSource={setSetupSource}
    />
  );
}

function continueWorkspaceSourceSetup({
  request,
  registered,
  model,
  ui,
  bootstrap,
  data,
  openSourceIntake,
  closeSourceIntake,
  setupReviews,
  setupInputs,
}: Pick<WorkspaceProps, "bootstrap"> &
  Pick<WorkspaceLibraryState, "data" | "ui"> & {
    request: SourceIntakeRequest;
    registered: SourceRecord;
    model: ReturnType<typeof useAppModel>;
    openSourceIntake: ReturnType<typeof useSourceIntakeState>["open"];
    closeSourceIntake: ReturnType<typeof useSourceIntakeState>["close"];
    setupReviews: ReturnType<typeof useSetupReviewSelection>;
    setupInputs: Parameters<ReturnType<typeof useSetupReviewSelection>["requestReview"]>[3];
  }) {
  const { portId, purpose } = request;
  const handoff = checkSourceSetupHandoff(
    request,
    registered,
    model,
    ui.selectedId,
    bootstrap.generation,
    Boolean(data.refreshFailure),
  );
  if (handoff.refusal !== undefined) return handoff.refusal;
  const { channel, install } = handoff;
  const next = nextSourceSetupProfile(install, purpose, model);
  if (next) {
    const draft = purpose === "bios" ? ui.sourcePath : ui.biosPath;
    if (purpose === "bios") ui.setBiosPath("");
    else ui.setSourcePath("");
    openSourceIntake(portId, next.id, draft.trim() ? [draft] : [], {
      channel,
      other: registered,
    });
    return;
  }
  if (
    install?.availability !== "allowed" ||
    (purpose === "game" && ui.biosPath && ui.biosPath !== model.bios?.path) ||
    (purpose === "bios" && ui.sourcePath && ui.sourcePath !== model.source?.path)
  )
    return "Review the remaining setup requirements on the game page.";

  ui.setSourcePath("");
  ui.setBiosPath("");
  closeSourceIntake();
  setupReviews.requestReview(portId, channel, undefined, setupInputs);
}

function useWorkspaceNavigation({
  data,
  organization,
  ui,
  switchView,
  workspace,
  model,
  availablePortIds,
  detailOpening,
  invalidatePortDetails,
  captureDetailReturn,
}: Pick<WorkspaceLibraryState, "data" | "organization" | "ui" | "switchView" | "workspace"> & {
  model: ReturnType<typeof useAppModel>;
  availablePortIds: ReadonlySet<string> | undefined;
  detailOpening: ReturnType<typeof useDetailWorkspaceNavigation>["opening"];
  invalidatePortDetails: ReturnType<typeof useDetailWorkspaceNavigation>["invalidate"];
  captureDetailReturn: ReturnType<typeof useDetailWorkspaceNavigation>["captureReturn"];
}) {
  const { setSelectedId, setView } = ui;
  const [pendingToolId, setPendingToolId] = useState<string>();
  const [addGamesOpen, setAddGamesOpen] = useState(false);
  const [scanRequest, setScanRequest] = useState<ScanResultRequest>();
  const [scanOrigin, setScanOrigin] = useState<{
    view: View;
    game?: string | undefined;
    resumeDetail?: (() => void) | undefined;
    history: boolean;
    identity: string;
  }>();
  const [addGamesStarted, setAddGamesStarted] = useState(false);
  const [organizationViews, setOrganizationViews] = useState({ library: "all", catalog: "all" });
  const pageHeading = useRef<HTMLHeadingElement>(null);
  const collectionId = organizationViews.library.startsWith("collection:")
    ? organizationViews.library.slice("collection:".length)
    : "";
  const selectedCollection =
    ui.view === "library" && collectionId
      ? organization.snapshot?.collections[collectionId]
      : undefined;
  const organizationKey: "catalog" | "library" = ui.view === "catalog" ? "catalog" : "library";
  const setOrganizationView = (value: string) =>
    setOrganizationViews((current) => ({ ...current, [organizationKey]: value }));
  const selectLibraryCollection = (value: string) => {
    setOrganizationViews((current) => ({ ...current, library: value }));
    setAddGamesOpen(false);
    setPrimaryView("library");
  };
  const detailBackLabel = workspaceDetailBackLabel(ui.view, addGamesOpen, detailOpening?.originKey);
  const addGamesReturn = useRef(0);
  const [addGamesFromSettings, setAddGamesFromSettings] = useState(false);
  const { setActivitySection } = ui;
  const setPrimaryView = useCallback(
    (next: Parameters<typeof setView>[0], activitySection?: "history") => {
      const nextView = typeof next === "function" ? next(ui.view) : next;
      if (nextView === "updates") setActivitySection(activitySection ?? "tasks");
      if (nextView !== "settings") setPendingToolId(undefined);
      const detailReturn = invalidatePortDetails();
      switchView(
        nextView,
        () => {
          if (detailReturn) setSelectedId(undefined);
          setView(nextView);
        },
        detailReturn && {
          scrollTop: detailReturn.scrollTop,
          focusOrigin: detailReturn.originKey,
          collection: {
            originKey: detailReturn.originKey,
            portId: detailReturn.returnPortId,
            groupKey: detailReturn.groupKey,
            viewportTop: detailReturn.viewportTop,
          },
        },
        activitySection === undefined,
      );
    },
    [invalidatePortDetails, setSelectedId, setView, switchView, ui.view, setActivitySection],
  );
  const openHostTool = (toolId: string) => {
    setPendingToolId(toolId);
    ui.setSettingsCategory("game-files");
    setPrimaryView("settings");
    window.requestAnimationFrame(() => focusDiscTool());
  };
  const openAddGamesFrom = (fromSettings: boolean, focusHeading = true) => {
    setAddGamesFromSettings(fromSettings);
    addGamesReturn.current = workspaceScrollTop(workspace.current);
    setAddGamesStarted(true);
    setAddGamesOpen(true);
    setPrimaryView("library");
    if (!focusHeading) return;
    requestAnimationFrame(() => {
      scrollWorkspaceTo(workspace.current, 0);
      workspace.current?.querySelector<HTMLElement>("h1")?.focus();
    });
  };
  const openAddGames = () => {
    setScanOrigin(undefined);
    setScanRequest((request) => request && { sequence: request.sequence });
    openAddGamesFrom(false);
  };
  const openGameFileScan = () => {
    setScanOrigin(undefined);
    setScanRequest((request) => ({ sequence: (request?.sequence ?? 0) + 1 }));
    openAddGamesFrom(true);
  };
  const openSavedScanResult = (identity: string) => {
    const section =
      workspace.current?.querySelector<HTMLElement>("[data-detail-section]")?.dataset.detailSection;
    setScanOrigin({
      view: ui.view,
      game: model.entry?.id,
      resumeDetail: captureDetailReturn(detailSections.find((candidate) => candidate === section)),
      history: ui.activitySection === "history",
      identity,
    });
    setScanRequest((request) => ({ sequence: (request?.sequence ?? 0) + 1, expected: identity }));
    openAddGamesFrom(false, false);
  };
  const closeAddGames = () => {
    setAddGamesOpen(false);
    setScanRequest((request) => request && { sequence: request.sequence });
    setScanOrigin(undefined);
    if (scanOrigin) {
      setPrimaryView(scanOrigin.view, scanOrigin.history ? "history" : undefined);
      if (scanOrigin.game && availablePortIds?.has(scanOrigin.game)) scanOrigin.resumeDetail?.();
    } else if (addGamesFromSettings) {
      ui.setSettingsCategory("game-files");
      setPrimaryView("settings");
    }
    requestAnimationFrame(() => {
      scrollWorkspaceTo(workspace.current, addGamesReturn.current);
      const target = scanOrigin
        ? [
            ...(workspace.current?.querySelectorAll<HTMLElement>("[data-scan-result-trigger]") ??
              []),
          ].find((item) => item.dataset.scanResultTrigger === scanOrigin.identity)
        : workspace.current?.querySelector<HTMLElement>(
            addGamesFromSettings ? "[data-open-game-file-scan]" : "[data-add-games-trigger]",
          );
      (target ?? workspace.current?.querySelector<HTMLElement>("h1"))?.focus({
        preventScroll: true,
      });
    });
  };
  usePendingHostToolFocus(data, ui.view, pendingToolId, setPendingToolId);
  return {
    addGamesOpen,
    scanRequest,
    scanOrigin,
    addGamesStarted,
    organizationViews,
    pageHeading,
    collectionId,
    selectedCollection,
    organizationKey,
    setOrganizationView,
    selectLibraryCollection,
    detailBackLabel,
    addGamesFromSettings,
    setPrimaryView,
    openHostTool,
    openAddGames,
    openGameFileScan,
    openSavedScanResult,
    closeAddGames,
  };
}

function renderWorkspacePageHeader({
  navigation,
  model,
  data,
  ui,
  organization,
}: Pick<WorkspaceLibraryState, "data" | "ui" | "organization"> & {
  navigation: ReturnType<typeof useWorkspaceNavigation>;
  model: ReturnType<typeof useAppModel>;
}) {
  const {
    addGamesOpen,
    closeAddGames,
    scanOrigin,
    addGamesFromSettings,
    pageHeading,
    selectedCollection,
    collectionId,
    openAddGames,
  } = navigation;
  return (
    !model.entry &&
    (addGamesOpen && ui.view === "library" ? (
      <div className="add-games-heading grid justify-items-start gap-2">
        <Button variant="ghost" size="sm" className="add-games-back" onClick={closeAddGames}>
          <ArrowLeft aria-hidden="true" className="size-3.5 rtl:-scale-x-100" />
          {scanOrigin
            ? scanOrigin.game
              ? "Back to game"
              : {
                  library: "Back to Library",
                  catalog: "Back to Discover",
                  updates: "Back to Activity",
                  settings: "Back to Settings",
                }[scanOrigin.view]
            : addGamesFromSettings
              ? "Back to Game files settings"
              : "Back to Library"}
        </Button>
        <h1 tabIndex={-1}>Add games</h1>
      </div>
    ) : (
      <PageHeader
        view={ui.view}
        query={ui.query}
        setQuery={ui.setQuery}
        portCount={model.entries.length}
        libraryCount={data.catalog ? model.libraryCount : undefined}
        headingRef={pageHeading}
        collectionHeading={selectedCollection?.name}
        collectionAction={
          ui.view === "library" &&
          collectionId && (
            <EditCollectionButton
              key={collectionId}
              collectionId={collectionId}
              organization={organization}
              fallbackFocus={pageHeading}
            />
          )
        }
        onAddGames={ui.view === "library" && model.libraryCount > 0 ? openAddGames : undefined}
      />
    ))
  );
}

function useWorkspaceCommands({
  model,
  bootstrap,
  organization,
  ui,
  operations,
  updates,
  setPrimaryView,
  openPortDetails,
  switchPortDetails,
  closePortDetails,
}: Pick<WorkspaceProps, "bootstrap"> &
  Pick<WorkspaceLibraryState, "organization" | "ui" | "operations" | "updates"> & {
    model: ReturnType<typeof useAppModel>;
    setPrimaryView: ReturnType<typeof useWorkspaceNavigation>["setPrimaryView"];
    openPortDetails: ReturnType<typeof useDetailWorkspaceNavigation>["open"];
    switchPortDetails: ReturnType<typeof useDetailWorkspaceNavigation>["replace"];
    closePortDetails: ReturnType<typeof useDetailWorkspaceNavigation>["close"];
  }) {
  const { adoptOpen, selectedId, setAdoptOpen } = ui;
  const hiddenPortIds = organization.snapshot?.hidden_port_ids;
  const paletteGames = useMemo(
    () => withLibraryVisibility(model.searchableGames, hiddenPortIds),
    [model.searchableGames, hiddenPortIds],
  );
  const currentGame = model.entry;
  const playKey = currentGame
    ? currentGamePlayKey(currentGame.id, bootstrap.generation, model.status)
    : undefined;
  const [playControl, setPlayControl] = useState<HTMLButtonElement | null>(null);
  const canActivatePlay = () =>
    playControl?.isConnected &&
    playControl.dataset.currentGamePlay === playKey &&
    !playControl.disabled &&
    playControl.getAttribute("aria-disabled") !== "true";
  const commandSurface = useCommandSurface({
    view: ui.view,
    recent: model.recent,
    games: paletteGames,
    preferredPortByGame: organization.snapshot?.preferred_port_by_game,
    installedCount: model.overview.installed,
    busy: Boolean(operations.busy),
    setView: setPrimaryView,
    setAdoptOpen: ui.setAdoptOpen,
    setSelectedId: (portId) => openPortDetails(portId, `command-trigger:${ui.view}`),
    // Show the Updates section first: a check that defers to the sign-in offer renders
    // its explanation there, and a started check shows its progress there.
    checkAll: () => {
      setPrimaryView("updates");
      ui.setActivitySection("updates");
      return updates.checkAll();
    },
    openUpdates: () => {
      setPrimaryView("updates");
      ui.setActivitySection("updates");
    },
    currentGame: currentGame
      ? {
          port: currentGame,
          destinations: model.status?.active
            ? ["files", "updates", "saves", "manage"]
            : model.status?.external_runtime
              ? ["files", "saves", "manage"]
              : ["files"],
          open: (destination) => switchPortDetails(currentGame.id, destination),
          play:
            playControl && canActivatePlay()
              ? () => {
                  if (canActivatePlay()) playControl.click();
                }
              : undefined,
        }
      : undefined,
    openSettingsCategory: (category) => {
      setPrimaryView("settings");
      ui.setSettingsCategory(category);
      revealSettingsHeading("settings-" + category + "-heading");
    },
  });
  const adopting = [...operations.pendingOperations.values()].some(
    (record) => record.name === "adopt",
  );
  const { open: commandOpen, setOpen: setCommandOpen } = commandSurface;
  const handleBack = useCallback(() => {
    const action = overlayBackAction({
      paletteOpen: commandOpen,
      adoptionOpen: adoptOpen,
      detailOpen: Boolean(selectedId),
    });
    if (action === "close-palette") setCommandOpen(false);
    else if (action === "close-adoption") {
      if (!adopting) setAdoptOpen(false);
    } else if (action === "close-detail") closePortDetails();
    else focusRegion("sidebar");
  }, [
    adoptOpen,
    adopting,
    closePortDetails,
    commandOpen,
    selectedId,
    setAdoptOpen,
    setCommandOpen,
  ]);
  const controller = useGamepadNavigation(handleBack, (offset) => {
    const destinations = ["library", "catalog", "updates", "settings"] as const;
    const index = destinations.indexOf(ui.view);
    setPrimaryView(destinations[(index + offset + destinations.length) % destinations.length]!);
    focusRegion("sidebar");
  });
  return { commandSurface, controller, setPlayControl };
}

function useWorkspace(props: WorkspaceProps) {
  const { bootstrap, returnToSelection, consumeLibrarySelectionReturn } = props;
  const {
    data,
    collection,
    favorites,
    organization,
    setupSource,
    setSetupSource,
    operations,
    github,
    updates,
    ui,
    switchView,
    workspace,
    switchLibraryWithContext,
    resetLibraryWithContext,
    preferenceFailure,
    saveBrowsingPreferences,
  } = useWorkspaceLibrary(props);
  const applicationUpdate = useApplicationUpdate();
  const setupOriginalRequests = useRef(new LatestRequestGeneration());
  const {
    request: sourceIntake,
    open: openIntake,
    close: closeSourceIntake,
  } = useSourceIntakeState(data.catalog, bootstrap.generation);
  const openSourceIntake = useCallback(
    (...args: Parameters<typeof openIntake>) => {
      setupOriginalRequests.current.begin();
      openIntake(...args);
    },
    [openIntake],
  );
  const appearance = useThemePreference();
  const gameFileQuery = useGameFileFilterContext({
    catalog: data.catalog,
    sources: data.sources,
    statuses: data.statuses,
    browsing: data.browsing,
    generation: bootstrap.generation,
    libraryKey: bootstrap.library_root,
  });
  const model = useAppModel(data, ui, bootstrap.library_root, gameFileQuery);
  const sourceHealth = useWorkspaceSourceHealth({
    bootstrap,
    data,
    ui,
    model,
    favorites,
    organization,
    operations,
  });
  const { nativeSourceDrag, gameSourceDropReview } = useWorkspaceSourceDrop({
    bootstrap,
    data,
    ui,
    model,
    openSourceIntake,
  });
  const installPlanning = useInstallPlanning(
    model.port?.id,
    model.status?.channel ?? model.port?.channels[0],
    operations.perform,
    model.port
      ? targetInvocationContext(
          "Review installation",
          { kind: "port", id: model.port.id, label: gameIdentityLabel(model.port) },
          bootstrap.generation,
          "library",
        )
      : undefined,
    model.source,
    ui.sourcePath,
    model.bios,
    ui.biosPath,
  );
  const setupReviews = useSetupReviewSelection();
  const setupInputs = {
    generation: bootstrap.generation,
    game: model.source,
    bios: model.bios,
  };
  usePendingSetupReview(
    setupReviews,
    ui.selectedId,
    model.port?.id,
    model.status,
    Boolean(data.refreshFailure) ||
      (model.port !== undefined && operations.unreadInstallPorts.has(model.port.id)),
    installPlanning.reviewSource,
    ui.sourcePath,
    ui.setSourcePath,
    setupInputs,
  );
  const backupRefreshIdentity = useMemo(
    () => [data.catalog, model.status, data.activityFeed],
    [data.catalog, model.status, data.activityFeed],
  );
  const backups = usePortBackups(model.port?.id, undefined, backupRefreshIdentity);
  useLibrarySelectionLanding(returnToSelection, workspace, consumeLibrarySelectionReturn);
  const { setSelectedId } = ui;
  const availablePortIds = useMemo(
    () => (data.catalog ? new Set(model.entries.map((port) => port.id)) : undefined),
    [data.catalog, model.entries],
  );
  const localPortForCanonical = useMemo(
    () =>
      new Map(
        model.entries.flatMap(({ id, listingStatus }) =>
          listingStatus?.canonical_port_id ? [[listingStatus.canonical_port_id, id] as const] : [],
        ),
      ),
    [model.entries],
  );
  const {
    close: closePortDetails,
    invalidate: invalidatePortDetails,
    open: openPortDetails,
    replace: switchPortDetails,
    opening: detailOpening,
    captureReturn: captureDetailReturn,
  } = useDetailWorkspaceNavigation(
    workspace,
    setSelectedId,
    availablePortIds,
    localPortForCanonical,
  );
  useStartupPlayRequest({
    ready: Boolean(data.catalog),
    entries: model.entries,
    statuses: model.statusMap,
    play: (port) => launchKnownPort(port.id, port, operations.perform, bootstrap.generation),
    openDetails: (portId) => openPortDetails(portId),
  });
  const navigation = useWorkspaceNavigation({
    data,
    organization,
    ui,
    switchView,
    workspace,
    model,
    availablePortIds,
    detailOpening,
    invalidatePortDetails,
    captureDetailReturn,
  });
  const {
    addGamesOpen,
    scanRequest,
    addGamesStarted,
    organizationViews,
    organizationKey,
    setOrganizationView,
    selectLibraryCollection,
    detailBackLabel,
    setPrimaryView,
    openHostTool,
    openAddGames,
    openGameFileScan,
    openSavedScanResult,
    closeAddGames,
  } = navigation;
  const { commandSurface, controller, setPlayControl } = useWorkspaceCommands({
    model,
    bootstrap,
    organization,
    ui,
    operations,
    updates,
    setPrimaryView,
    openPortDetails,
    switchPortDetails,
    closePortDetails,
  });
  const hostToolActions: HostToolActions = {
    locate: async (tool: HostToolStatus) => {
      const path = await pickHostToolExecutable(tool.display_name, tool.path ?? "");
      if (!path) return undefined;
      const result = await desktopApi.setHostToolPath(tool.id, path);
      await data.refreshDiagnosticsAfterMutation();
      return result;
    },
    clear: async (toolId: string) => {
      await desktopApi.clearHostToolPath(toolId);
      await data.refreshDiagnosticsAfterMutation();
    },
    recheck: async (toolId: string) => desktopApi.recheckHostTool(toolId),
    openOfficial: (toolId: string) => desktopApi.openHostToolOfficialSite(toolId),
  };
  const reviewApplicationUpdate = () => {
    ui.setSettingsCategory("updates");
    setPrimaryView("settings");
    window.requestAnimationFrame(() => focusApplicationUpdate());
  };
  const dismissApplicationUpdateNotice = () => {
    applicationUpdate.dismissNotice();
    window.requestAnimationFrame(() => focusRegion("workspace"));
  };

  const renderPageHeader = () =>
    renderWorkspacePageHeader({ navigation, model, data, ui, organization });
  const renderPreferenceFailure = () =>
    preferenceFailure && (
      <Notice intent="danger" className="" role="alert">
        <div data-slot="notice-body">
          <strong>Browsing choices are not saved</strong>
          <p>
            {preferenceFailure === "read"
              ? "Saved browsing choices for this library could not be read. The saved data has been kept. Save your current choices to replace these browsing preferences."
              : "Your browsing choices work for this session, but could not be saved for a restart."}
          </p>
          <Button
            data-focusable
            variant="outline"
            onClick={() => {
              if (saveBrowsingPreferences())
                window.requestAnimationFrame(() => focusRegion("workspace"));
            }}
          >
            {preferenceFailure === "read" ? "Save current browsing choices" : "Retry saving"}
          </Button>
        </div>
      </Notice>
    );
  const renderWorkspaceView = () => (
    <CurrentGamePlayControl.Provider value={setPlayControl}>
      {renderWorkspaceContent({
        model,
        bootstrap,
        ui,
        operations,
        sourceHealth,
        installPlanning,
        backups,
        detailBackLabel,
        switchPortDetails,
        setPrimaryView,
        detailOpening,
        closePortDetails,
        openSourceIntake,
        setupOriginalRequests,
        openHostTool,
        addGamesOpen,
        openAddGames,
        openGameFileScan,
        organizationViews,
        organizationKey,
        setOrganizationView,
        nativeSourceDrag,
        gameSourceDropReview,
        hostToolActions,
        applicationUpdate,
        openPortDetails,
        data,
        collection,
        organization,
        favorites,
        github,
        updates,
        switchLibraryWithContext,
        resetLibraryWithContext,
        setupSource,
        setSetupSource,
        appearance,
      })}
    </CurrentGamePlayControl.Provider>
  );
  const renderSourceIntake = () =>
    sourceIntake && (
      <SourceIntakeDialog
        request={sourceIntake}
        close={closeSourceIntake}
        onAdded={data.refreshAfterMutation}
        onContinueSetup={
          sourceIntake.setup
            ? (registered) =>
                continueWorkspaceSourceSetup({
                  request: sourceIntake,
                  registered,
                  model,
                  ui,
                  bootstrap,
                  data,
                  openSourceIntake,
                  closeSourceIntake,
                  setupReviews,
                  setupInputs,
                })
            : undefined
        }
        returnFocus={() => workspaceSourceIntakeReturnFocus(sourceIntake.portId)}
        openEvidence={(evidenceId) => {
          void operations.perform(
            "open source evidence",
            () => desktopApi.openSourceEvidence(evidenceId),
            { refresh: "none", invalidateDiagnostics: false },
          );
        }}
        hostTools={data.doctor?.host_tools}
        hostToolActions={hostToolActions}
      />
    );
  return {
    bootstrap,
    data,
    organization,
    organizationViews,
    selectLibraryCollection,
    setupSource,
    setSetupSource,
    operations,
    ui,
    workspace,
    applicationUpdate,
    openSourceIntake,
    model,
    openPortDetails,
    addGamesOpen,
    addGamesStarted,
    setPrimaryView,
    closeAddGames,
    scanRequest,
    openSavedScanResult,
    commandSurface,
    controller,
    reviewApplicationUpdate,
    dismissApplicationUpdateNotice,
    renderPageHeader,
    renderPreferenceFailure,
    renderWorkspaceView,
    renderSourceIntake,
  };
}

function Workspace(props: Parameters<typeof useWorkspace>[0]) {
  const model = useWorkspace(props);
  return (
    <AutomaticSnapshotsProvider generation={model.bootstrap.generation}>
      <SettingsExportResultsProvider key={props.bootstrap.generation}>
        <WorkspaceView {...model} />
      </SettingsExportResultsProvider>
    </AutomaticSnapshotsProvider>
  );
}

type WorkspaceModel = ReturnType<typeof useWorkspace>;

function WorkspaceSidebar({ model }: { model: Omit<WorkspaceModel, "workspace"> }) {
  const steamBatchPorts = installedSteamBatchPorts(model.data, model.model);
  // Statuses change after installs and removals, which change free space.
  const capacity = useLibraryCapacity(
    model.bootstrap.library_root ? model.bootstrap.generation : undefined,
    model.data.statuses,
  );
  return (
    <Sidebar
      view={model.ui.view}
      setView={model.setPrimaryView}
      controller={model.controller}
      libraryCount={model.data.catalog ? model.model.libraryCount : undefined}
      updateCount={
        model.data.statuses.filter((status) => {
          const check = currentUpdateSnapshot(status)?.check;
          const release = check?.release;
          return (
            check?.update_available &&
            !updateNoticeHidden(
              model.organization.snapshot?.update_notices[status.port_id],
              release?.asset.sha256
                ? { version: release.version, artifact_sha256: release.asset.sha256 }
                : undefined,
            )
          );
        }).length
      }
      activities={model.data.activities}
      organization={model.organization}
      collectionView={model.organizationViews.library}
      onSelectCollection={model.selectLibraryCollection}
      libraryRoot={model.bootstrap.library_root ?? undefined}
      capacity={capacity}
      collectionActions={
        steamBatchPorts.length >= 2 ? (
          <SteamBatchLibraryAction
            ports={steamBatchPorts}
            generation={model.bootstrap.generation}
          />
        ) : undefined
      }
    />
  );
}

function WorkspaceView({ workspace, ...model }: WorkspaceModel) {
  return (
    <OperationPresentationProvider
      generation={model.bootstrap.generation}
      pending={model.operations.pendingOperations}
      unreadInstallPorts={model.operations.unreadInstallPorts}
      unreadExternalPorts={model.operations.unreadExternalPorts}
      unreadManagedRoutePorts={model.operations.unreadManagedRoutePorts}
      sourceWriteOnHold={model.operations.sourceWriteOnHold}
      perform={model.operations.perform}
    >
      <ArtworkProvider
        generation={model.bootstrap.generation}
        catalog={model.data.catalog}
        listings={model.data.listingCatalog}
      >
        <div className="app-shell grid h-[100vh] grid-cols-[var(--layout-sidebar)_minmax(0,_1fr)] bg-[var(--color-bg)]">
          <WorkspaceSidebar model={model} />
          <main
            className="workspace-main min-h-0 w-full min-w-0 overflow-auto pb-12 max-[75rem]:pb-10"
            ref={workspace}
            data-focus-region="workspace"
            data-workspace-continuity-scope={JSON.stringify([
              model.bootstrap.generation,
              model.ui.view,
              model.model.entry?.id ?? null,
              model.addGamesOpen,
            ])}
            tabIndex={-1}
          >
            <WorkspaceToolbar
              view={model.ui.view}
              detailTitle={
                model.model.entry
                  ? gameTitle(model.model.entry)
                  : model.addGamesOpen && model.ui.view === "library"
                    ? "Add games"
                    : undefined
              }
              onOpenCommands={() => model.commandSurface.setOpen(true)}
            />
            <div
              className={
                !model.model.entry &&
                (model.ui.view === "catalog" ||
                  (model.ui.view === "library" && !model.addGamesOpen))
                  ? "w-full min-w-0"
                  : "w-full max-w-(--layout-content-max) min-w-0"
              }
            >
              {model.renderPageHeader()}
              <WorkspaceFeedback model={model} />
              {model.renderWorkspaceView()}
              {model.addGamesStarted && (
                <AddGames
                  key={model.bootstrap.generation}
                  scanRequest={model.scanRequest}
                  active={model.addGamesOpen && model.ui.view === "library" && !model.model.entry}
                  generation={model.bootstrap.generation}
                  ports={model.data.catalog?.ports ?? []}
                  profiles={model.data.catalog?.source_profiles ?? []}
                  statuses={model.model.statusMap}
                  sources={model.data.sources}
                  refreshFailed={Boolean(model.data.refreshFailure)}
                  perform={model.operations.perform}
                  onAdded={model.data.refreshAfterMutation}
                  onOpenPort={model.openPortDetails}
                  onBrowseCatalog={() => model.setPrimaryView("catalog")}
                  onCopyInstallation={() => model.ui.setAdoptOpen(true)}
                  setupSource={model.setupSource}
                  setSetupSource={model.setSetupSource}
                />
              )}
            </div>
          </main>
          <AdoptionOverlay
            ui={model.ui}
            operations={model.operations}
            libraryGeneration={model.bootstrap.generation}
            ports={model.data.catalog?.ports ?? []}
          />
          <CommandPalette
            open={model.commandSurface.open}
            commands={model.commandSurface.commands}
            close={() => model.commandSurface.setOpen(false)}
          />
          {model.renderSourceIntake()}
        </div>
      </ArtworkProvider>
    </OperationPresentationProvider>
  );
}

type WorkspaceFeedbackModel = Pick<
  WorkspaceModel,
  | "operations"
  | "data"
  | "openPortDetails"
  | "openSavedScanResult"
  | "addGamesOpen"
  | "setPrimaryView"
  | "applicationUpdate"
  | "reviewApplicationUpdate"
  | "dismissApplicationUpdateNotice"
  | "renderPreferenceFailure"
> & {
  ui: Pick<WorkspaceModel["ui"], "view" | "selectedId" | "revealActivity" | "setSettingsCategory">;
  model: Pick<WorkspaceModel["model"], "entries" | "statusMap">;
  bootstrap: Pick<WorkspaceModel["bootstrap"], "generation">;
};

function WorkspaceFeedback({ model }: { model: WorkspaceFeedbackModel }) {
  const { t } = useAppTranslation("gameFiles");
  const scan = useGameFileScanObserver(model.bootstrap.generation);
  const savedScan = scan.scanning ? undefined : scan.receipt?.snapshot;
  return (
    <div className="flow-root min-w-0" data-workspace-feedback>
      <LibraryRecoveryBundleContinuation />
      <StatusLayer
        scanResultAnnouncement={savedScan ? savedScanSummary(t, savedScan) : undefined}
        invocations={model.operations.invocations}
        operationEvents={model.operations.operationEvents}
        dismissInvocation={model.operations.dismissInvocation}
        onActivity={model.ui.view === "updates"}
        openActivity={(id, section) => {
          model.ui.revealActivity(id);
          model.setPrimaryView("updates", section);
        }}
        error={model.operations.error}
        clearError={() => model.operations.setError(undefined)}
        reviewCurrentState={model.data.retryRefresh}
        preparationRecovery={(record) => {
          const id = preparationRecoveryPort(
            record.failure,
            model.data.catalog?.ports ?? [],
            model.data.statuses,
          );
          return id ? () => model.openPortDetails(id, "error:preparation-review") : undefined;
        }}
        openInstalledGame={(record) => {
          const { target } = record.context;
          if (
            !model.model.entries.some((entry) => entry.id === target.id) ||
            !canOpenInstalledResult(
              record,
              model.model.statusMap.get(target.id),
              model.bootstrap.generation,
              model.ui.selectedId,
              model.operations.unreadInstallPorts,
            )
          )
            return undefined;
          return () => model.openPortDetails(target.id, `install-result:${record.id}`);
        }}
        openExternalGame={(record) => {
          const { target } = record.context;
          if (
            !model.model.entries.some((entry) => entry.id === target.id) ||
            !canOpenExternalRegistration(
              record,
              model.model.statusMap.get(target.id),
              model.bootstrap.generation,
              model.ui.selectedId,
              model.operations.unreadExternalPorts,
            )
          )
            return undefined;
          return () => model.openPortDetails(target.id, "external-result:" + record.id);
        }}
        openSavedSource={(record) => {
          if (model.data.refreshFailure) return undefined;
          const source = matchingSavedSource(
            record,
            model.data.sources,
            model.bootstrap.generation,
            model.data.workspaceReadRevision,
          );
          if (!source) return undefined;
          const identity = referenceIdentity(source);
          return () => {
            model.ui.setSettingsCategory("game-files");
            model.setPrimaryView("settings");
            window.requestAnimationFrame(() =>
              focusSettingsTarget("saved-source-result", source.profile_id, identity),
            );
          };
        }}
        completedActivityAvailable={(id) =>
          model.data.activities.some(
            (activity) => activity.id === id && activity.status === "succeeded",
          )
        }
        readyToPlay={(record) => {
          const { target } = record.context;
          const port = model.data.catalog?.ports.find((entry) => entry.id === target.id);
          if (!readyToPlayAfter(record, model.model.statusMap.get(target.id), port))
            return undefined;
          return () =>
            launchKnownPort(target.id, port, model.operations.perform, model.bootstrap.generation);
        }}
        operation={model.operations.operation}
        busy={model.operations.busy}
        featureNotices={
          <ApplicationUpdateNotices
            version={model.applicationUpdate.noticeVersion}
            review={model.reviewApplicationUpdate}
            dismiss={model.dismissApplicationUpdateNotice}
          />
        }
      />
      <SavedScanFeedback
        snapshot={savedScan}
        show={!model.addGamesOpen || model.ui.view !== "library" || Boolean(model.ui.selectedId)}
        open={model.openSavedScanResult}
      />
      <WorkspaceRefreshNotice
        failure={model.data.refreshFailure}
        recoveryFailure={model.data.recoveryFailure}
        hasSnapshot={Boolean(model.data.catalog)}
        refreshing={model.data.refreshing}
        retry={model.data.retryRefresh}
        retryRecovery={model.data.retryRecovery}
        subscriptionFailure={
          model.data.subscriptionFailure?.error ?? model.operations.subscriptionFailure
        }
      />
      {model.renderPreferenceFailure()}
    </div>
  );
}

type DataState = ReturnType<typeof usePortcoveData>;
type UiState = ReturnType<typeof useLibraryBrowsingContext>["ui"];
type OperationState = ReturnType<typeof useOperationState>;
type GithubState = ReturnType<typeof useGithubAuth>;
type UpdateState = ReturnType<typeof useUpdateCenter>;
type SourceHealthState = ReturnType<typeof useSourceHealth>;
type AppearanceState = ReturnType<typeof useThemePreference>;
type InstallPlanningState = ReturnType<typeof useInstallPlanning>;
type BackupState = ReturnType<typeof usePortBackups>;

function useAppModel(
  data: DataState,
  ui: UiState,
  libraryRoot?: string | null,
  gameFileQuery?: GameFileFilterState,
) {
  const { selectedId, setBiosPath, setSourcePath } = ui;
  // Typing stays responsive; result filtering follows at React's deferred priority.
  const query = useDeferredValue(ui.query);
  const { catalog, sources, statuses, browsing, listingCatalog, listingStatuses, pendingSetups } =
    data;
  const entries = useMemo(
    () => catalogEntries(catalog, listingCatalog, listingStatuses, pendingSetups),
    [catalog, listingCatalog, listingStatuses, pendingSetups],
  );
  const [listingAvailabilityTime, setListingAvailabilityTime] = useState(() => Date.now());
  useEffect(() => {
    const transitions = entries
      .filter((entry) => !entry.listing?.availability_override_reason)
      .flatMap((entry) => {
        const observation = entry.listing?.upstream_observation;
        return [
          Date.parse(observation?.observed_at ?? ""),
          Date.parse(observation?.fresh_until ?? ""),
        ];
      })
      .filter(Number.isFinite)
      .sort((left, right) => left - right);
    let timer: ReturnType<typeof setTimeout> | undefined;
    const schedule = () => {
      clearTimeout(timer);
      const now = Date.now();
      const next = transitions.find((time) => time > now);
      if (next !== undefined) {
        timer = setTimeout(refresh, Math.min(next - now, 2_147_483_647));
      }
    };
    const refresh = () => {
      setListingAvailabilityTime(Date.now());
      schedule();
    };
    if (transitions.length) {
      timer = setTimeout(refresh, 0);
      document.addEventListener("visibilitychange", refresh);
    }
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [entries]);
  const statusMap = useMemo(
    () => indexStatuses([...listingStatuses.map(({ status }) => status), ...statuses]),
    [statuses, listingStatuses],
  );
  // Structurally shared workspace reads keep references for unchanged values.
  const gameFileQueryContext = useMemo(
    () =>
      JSON.stringify([
        referenceIdentity(catalog),
        referenceIdentity(sources),
        referenceIdentity(statuses),
        browsing?.workspace_binding_sha256,
      ]),
    [catalog, sources, statuses, browsing?.workspace_binding_sha256],
  );
  // Catalog and statuses arrive together in the accepted generation-bound snapshot.
  const queryContext = useMemo<CatalogQueryContext>(
    () =>
      catalog && libraryRoot
        ? {
            library: { id: libraryRoot, statuses: statusMap },
            catalogUniverse: entries,
            gameFiles: gameFileQuery?.context,
            browsing: browsing ?? undefined,
            devicePlatform: browsing?.host_platform,
          }
        : {},
    [catalog, libraryRoot, statusMap, gameFileQuery?.context, browsing, entries],
  );
  const filteredPorts = useMemo(
    () =>
      filterPorts(
        ui.view === "library"
          ? ["all", "ready", "setup"].includes(ui.libraryReadiness)
            ? filterPorts(
                entries,
                statusMap,
                "library",
                ui.libraryReadiness as "all" | "ready" | "setup",
                "",
              )
            : []
          : entries,
        statusMap,
        ui.view,
        ui.filter,
        "",
        ui.view === "library" ? ui.librarySort : ui.catalogSort,
        queryContext,
        listingAvailabilityTime,
      ),
    [
      entries,
      statusMap,
      listingAvailabilityTime,
      ui.view,
      ui.filter,
      ui.libraryReadiness,
      ui.catalogSort,
      ui.librarySort,
      queryContext,
    ],
  );
  const visible = useMemo(() => searchCatalogPorts(filteredPorts, query), [filteredPorts, query]);
  const catalogFilterCandidates = useMemo(
    () => (ui.view === "catalog" && data.catalog ? entries : undefined),
    [data.catalog, entries, ui.view],
  );
  const libraryFilterCandidates = useMemo(
    () =>
      ui.view === "library" && data.catalog
        ? filterPorts(entries, statusMap, "library", "all", query)
        : undefined,
    [data.catalog, entries, statusMap, ui.view, query],
  );
  const overview = useMemo(() => summarizeLibrary(entries, statusMap), [entries, statusMap]);
  const recent = useMemo(() => mostRecentPort(entries, statusMap), [entries, statusMap]);
  // Library membership includes Core's add-only entries. Keep this unfiltered
  // total separate from installation/readiness counts and organization choices.
  const libraryPortIds = useMemo(
    () => new Set(filterPorts(entries, statusMap, "library", "all", "").map((entry) => entry.id)),
    [entries, statusMap],
  );
  const searchableGames = useMemo(
    () => entries.map((port) => ({ port, inLibrary: libraryPortIds.has(port.id) })),
    [entries, libraryPortIds],
  );
  const sourceNeeds = useMemo(
    () =>
      requiredSourceNeeds(
        data.catalog?.ports ?? [],
        data.catalog?.source_profiles ?? [],
        statusMap,
        data.sources,
      ),
    [data.catalog, data.sources, statusMap],
  );
  const selection = useMemo(
    () => selectedPort(catalog, sources, selectedId, statusMap),
    [catalog, selectedId, sources, statusMap],
  );
  const browsingMatch = useMemo(
    () =>
      selection.port && queryContext.browsing
        ? evaluateCatalogQuery(
            [selection.port],
            typeof ui.filter === "string"
              ? { version: 1, channels: ui.filter === "all" ? [] : [ui.filter] }
              : ui.filter,
            queryContext,
          )
        : undefined,
    [selection.port, ui.filter, queryContext],
  );
  useEffect(() => {
    setSourcePath(selection.source?.path ?? "");
  }, [selectedId, selection.source?.path, setSourcePath]);
  useEffect(() => {
    setBiosPath(selection.bios?.path ?? "");
  }, [selectedId, selection.bios?.path, setBiosPath]);
  return {
    queryPending: query !== ui.query,
    entries,
    statusMap,
    queryContext,
    gameFileQueryContext,
    gameFileQuery,
    visible,
    catalogFilterCandidates,
    libraryFilterCandidates,
    libraryCount: libraryPortIds.size,
    overview,
    recent,
    searchableGames,
    sourceNeeds,
    ...selection,
    entry: entries.find((entry) => entry.id === selectedId),
    status: selectedId ? statusMap.get(selectedId) : undefined,
    browsingMatch,
  };
}

function selectedPort(
  catalog: DataState["catalog"],
  sources: DataState["sources"],
  selectedId: string | undefined,
  statuses: ReturnType<typeof indexStatuses>,
) {
  const port = catalog?.ports.find((candidate) => candidate.id === selectedId);
  if (!port)
    return {
      port: undefined,
      status: undefined,
      source: undefined,
      sourceProfile: undefined,
      bios: undefined,
      biosProfile: undefined,
    };
  return {
    port,
    status: statuses.get(port.id),
    source: sources.find((source) => source.profile_id === port.source_profile),
    sourceProfile: catalog?.source_profiles?.find((profile) => profile.id === port.source_profile),
    bios: sources.find((source) => source.profile_id === port.bios_source_profile),
    biosProfile: catalog?.source_profiles?.find(
      (profile) => profile.id === port.bios_source_profile,
    ),
  };
}

function launchKnownPort(
  portId: string,
  port: Parameters<typeof gameIdentityLabel>[0] | undefined,
  perform: OperationState["perform"],
  generation: BootstrapStatus["generation"],
) {
  if (!port) return;
  void perform("launch", () => desktopApi.launch(portId, "", generation), {
    context: {
      action: "Launch",
      operation: "launch",
      target: { kind: "port", id: portId, label: gameIdentityLabel(port) },
      libraryGeneration: generation,
      exclusionScope: "target",
    },
  });
}

function CurrentView({
  onAddGames,
  onOpenGameFileScan,
  collection,
  favorites,
  organization,
  organizationSelection,
  data,
  ui,
  model,
  operations,
  github,
  updates,
  sourceHealth,
  appearance,
  bootstrap,
  switchLibrary,
  resetLibrary,
  nativeSourceDrag,
  gameSourceDropReview,
  hostToolActions,
  applicationUpdates,
  openPortDetails,
  setupSource,
  setSetupSource,
}: {
  onAddGames: () => void;
  onOpenGameFileScan: () => void;
  collection: ReturnType<typeof useCollectionLayout>;
  favorites: ReturnType<typeof useFavorites>;
  organization: ReturnType<typeof useOrganization>;
  organizationSelection: { value: string; onChange: (value: string) => void };
  data: DataState;
  ui: UiState;
  model: ReturnType<typeof useAppModel>;
  operations: OperationState;
  github: GithubState;
  updates: UpdateState;
  sourceHealth: SourceHealthState;
  appearance: AppearanceState;
  bootstrap: BootstrapStatus;
  switchLibrary: (path: string, review?: string) => Promise<void>;
  resetLibrary: (review?: string) => Promise<void>;
  nativeSourceDrag: ReturnType<typeof useNativeSourceDrop>;
  gameSourceDropReview: GameSourceDropReview;
  hostToolActions: HostToolActions;
  applicationUpdates: ReactNode;
  openPortDetails: (portId: string, originKey?: string, destination?: DetailDestination) => void;
  setupSource?: SourceRecord | undefined;
  setSetupSource: (source?: SourceRecord) => void;
}) {
  const [returnFromGithub, setReturnFromGithub] = useState<UpdateState["signInOffer"]>();
  const { setReviewedActivityId, setView, setActivitySection } = ui;
  const openTask = useCallback(
    (activityId?: string) => {
      setReviewedActivityId(activityId);
      setView("updates");
      setActivitySection("tasks");
      window.requestAnimationFrame(() => document.querySelector<HTMLElement>("main h1")?.focus());
    },
    [setReviewedActivityId, setView, setActivitySection],
  );
  if (ui.view === "updates")
    return (
      <UpdateCenter
        operationEvents={operations.operationEvents}
        section={ui.activitySection}
        onSectionChange={ui.setActivitySection}
        generation={bootstrap.generation}
        ports={data.catalog?.ports ?? []}
        activityPorts={model.entries}
        sourceProfiles={data.catalog?.source_profiles ?? []}
        statuses={model.statusMap}
        activities={data.activities}
        activityFeed={data.activityFeed}
        reviewedActivityId={ui.reviewedActivityId}
        reviewedActivityRequest={ui.reviewedActivityRequest}
        claimActivityReveal={ui.claimActivityReveal}
        onReviewActivity={ui.setReviewedActivityId}
        outcomes={updates.outcomes}
        batchRead={updates.batchRead}
        automaticRead={updates.automaticRead}
        onAutomaticChecksChange={updates.setAutomaticChecks}
        busy={operations.busy}
        repair={data.doctor?.repair}
        diagnosticsRefreshing={data.diagnosticRefreshing}
        diagnosticsStale={data.diagnosticsStale}
        diagnosticFailure={data.diagnosticFailure?.error}
        refreshDiagnostics={data.refreshDiagnostics}
        cleanupChanged={() =>
          Promise.allSettled([data.refresh(), data.refreshDiagnosticsAfterMutation()])
        }
        checkAll={updates.checkAll}
        signInOffer={updates.signInOffer}
        githubStatus={github.status}
        onCheckAnyway={updates.checkAnyway}
        onDismissSignInOffer={updates.dismissSignInOffer}
        onReviewGithub={() => {
          setReturnFromGithub(updates.signInOffer);
          ui.setSettingsCategory("integrations");
          ui.setView("settings");
          requestAnimationFrame(() =>
            document.getElementById("settings-github-connection")?.focus(),
          );
        }}
        perform={operations.perform}
        onLaunch={(portId) =>
          launchKnownPort(
            portId,
            data.catalog?.ports.find((port) => port.id === portId),
            operations.perform,
            bootstrap.generation,
          )
        }
        onSelect={openPortDetails}
        onOpenSettings={(target, sourceProfileId) => {
          ui.setSettingsCategory(settingsCategoryForTarget(target));
          ui.setView("settings");
          window.requestAnimationFrame(() => focusSettingsTarget(target, sourceProfileId));
        }}
      />
    );
  if (ui.view === "settings")
    return (
      <CurrentSettingsView
        onReturnToUpdateDecision={
          returnFromGithub && returnFromGithub === updates.signInOffer
            ? () => {
                setReturnFromGithub(undefined);
                ui.setView("updates");
                ui.setActivitySection("updates");
                requestAnimationFrame(() =>
                  document.querySelector<HTMLElement>("[data-github-check-decision]")?.focus(),
                );
              }
            : undefined
        }
        onOpenGameFileScan={onOpenGameFileScan}
        data={data}
        ui={ui}
        model={model}
        operations={operations}
        github={github}
        sourceHealth={sourceHealth}
        appearance={appearance}
        bootstrap={bootstrap}
        switchLibrary={switchLibrary}
        resetLibrary={resetLibrary}
        hostToolActions={hostToolActions}
        applicationUpdates={applicationUpdates}
        openPortDetails={openPortDetails}
        setupSource={setupSource}
        setSetupSource={setSetupSource}
      />
    );
  if (!data.catalog && data.refreshFailure) return null;
  return (
    <PortBrowser
      resultsReady={!model.queryPending}
      collectionLayout={collection.value}
      setCollectionLayout={collection.set}
      collectionLayoutFailure={collection.failure}
      favorites={favorites}
      organization={organization}
      organizationSelection={organizationSelection}
      catalogUniverse={model.entries}
      view={ui.view}
      ports={model.visible}
      catalogFilterCandidates={model.catalogFilterCandidates}
      libraryFilterCandidates={model.libraryFilterCandidates}
      queryContext={model.queryContext}
      gameFileQuery={model.gameFileQuery}
      libraryReadiness={ui.libraryReadiness}
      setLibraryReadiness={ui.setLibraryReadiness}
      statuses={model.statusMap}
      overview={model.overview}
      libraryCount={model.libraryCount}
      recent={model.recent}
      recentArtwork={({ port, status }) => {
        const profile = port.source_profile;
        const read = profile && sourceHealth.inspectionReads.get(profile)?.status;
        if (!profile || (read && read !== "idle" && read !== "current")) return {};
        return activeSourceHeroMediaContext(
          port,
          status,
          data.sources.find((source) => source.profile_id === profile),
          sourceHealth.inspections.get(profile),
          port.listing?.original_game,
        );
      }}
      filter={ui.filter}
      query={ui.query}
      setQuery={ui.setQuery}
      catalogSort={ui.view === "library" ? ui.librarySort : ui.catalogSort}
      setCatalogSort={ui.view === "library" ? ui.setLibrarySort : ui.setCatalogSort}
      setFilter={ui.setFilter}
      onSelect={openPortDetails}
      onContinue={(portId) =>
        launchKnownPort(
          portId,
          model.entries.find((port) => port.id === portId),
          operations.perform,
          bootstrap.generation,
        )
      }
      onTask={openTask}
      onBrowseCatalog={onAddGames}
      onDiscover={() => {
        ui.setView("catalog");
        window.requestAnimationFrame(() => document.querySelector<HTMLElement>("main h1")?.focus());
      }}
      onConnectGameFiles={() => {
        ui.setSettingsCategory("game-files");
        ui.setView("settings");
        window.requestAnimationFrame(() => focusSettingsTarget("add-game-file-root"));
      }}
      steamBatch={{
        ports: installedSteamBatchPorts(data, model),
        generation: bootstrap.generation,
      }}
      clearFilters={() => {
        ui.setFilter("all");
        if (ui.view === "library") ui.setLibraryReadiness("all");
        ui.setQuery("");
      }}
      loading={!data.catalog}
      nativeSourceDrag={nativeSourceDrag}
      gameSourceDropReview={gameSourceDropReview}
    />
  );
}

function CurrentSettingsView({
  onOpenGameFileScan,
  onReturnToUpdateDecision,
  data,
  ui,
  model,
  operations,
  github,
  sourceHealth,
  appearance,
  bootstrap,
  switchLibrary,
  resetLibrary,
  hostToolActions,
  applicationUpdates,
  openPortDetails,
  setupSource,
  setSetupSource,
}: Pick<
  Parameters<typeof CurrentView>[0],
  | "onOpenGameFileScan"
  | "data"
  | "ui"
  | "model"
  | "operations"
  | "github"
  | "sourceHealth"
  | "appearance"
  | "bootstrap"
  | "switchLibrary"
  | "resetLibrary"
  | "hostToolActions"
  | "applicationUpdates"
  | "openPortDetails"
  | "setupSource"
  | "setSetupSource"
> & { onReturnToUpdateDecision?: (() => void) | undefined }) {
  return (
    <SettingsView
      steamPorts={installedSteamBatchPorts(data, model)}
      category={ui.settingsCategory}
      onCategoryChange={ui.setSettingsCategory}
      generation={bootstrap.generation}
      onOpenGameFileScan={onOpenGameFileScan}
      onReturnToUpdateDecision={onReturnToUpdateDecision}
      ports={data.catalog?.ports ?? []}
      statuses={model.statusMap}
      doctor={data.doctor}
      libraryRoot={bootstrap.library_root ?? ""}
      storage={data.storage}
      github={github}
      busy={operations.busy}
      sources={data.sources}
      workspaceRefreshFailed={Boolean(data.refreshFailure)}
      appearance={appearance}
      librarySelection={bootstrap.selection ?? undefined}
      chooseLibrary={pickLibraryFolder}
      switchLibrary={switchLibrary}
      resetLibrary={resetLibrary}
      sourceProfiles={data.catalog?.source_profiles ?? []}
      onSourceAdded={data.refreshAfterMutation}
      onOpenPort={openPortDetails}
      onReviewSaves={(portId, origin) => openPortDetails(portId, origin, "saves")}
      onOpenActivity={() => {
        ui.setView("updates");
        ui.setActivitySection("tasks");
        window.requestAnimationFrame(() => document.querySelector<HTMLElement>("main h1")?.focus());
      }}
      setupSource={setupSource}
      setSetupSource={setSetupSource}
      onCatalogChanged={data.refreshAfterMutation}
      onOpenGameUpdates={() => {
        ui.setView("updates");
        ui.setActivitySection("updates");
        window.requestAnimationFrame(() => {
          const heading = document.querySelector<HTMLElement>("main h1");
          heading?.scrollIntoView({ block: "start" });
          heading?.focus({ preventScroll: true });
        });
      }}
      hostToolActions={hostToolActions}
      applicationUpdates={applicationUpdates}
      diagnosticsRefreshing={data.diagnosticRefreshing}
      diagnosticsStale={data.diagnosticsStale}
      diagnosticFailure={data.diagnosticFailure?.error}
      refreshDiagnostics={data.refreshDiagnostics}
      createSupportBundle={() =>
        operations.perform(
          "support report",
          () => desktopApi.createSupportBundle(bootstrap.generation),
          {
            refresh: "none",
            invalidateDiagnostics: false,
            propagateFailure: true,
          },
        )
      }
      exportMetadata={() =>
        operations.perform(
          "export library metadata",
          async () => {
            const path = await pickMetadataExportPath();
            return path ? desktopApi.exportLibraryMetadata(path, bootstrap.generation) : undefined;
          },
          {
            refresh: "none",
            invalidateDiagnostics: false,
            propagateFailure: true,
            cancelledResult: (result) => result === undefined,
          },
        )
      }
      sourceOutcomes={sourceHealth.outcomes}
      sourceInspections={{
        reports: sourceHealth.inspections,
        reads: sourceHealth.inspectionReads,
        retry: sourceHealth.inspectSource,
      }}
      verifySources={() => {
        void sourceHealth.verifyAll();
      }}
      openSourceEvidence={(evidenceId) => {
        void operations.perform(
          "open source evidence",
          () => desktopApi.openSourceEvidence(evidenceId),
          { refresh: "none", invalidateDiagnostics: false },
        );
      }}
      replaceSource={(source) => {
        const profile = data.catalog?.source_profiles?.find(
          (candidate) => candidate.id === source.profile_id,
        );
        void replaceRegisteredSource(
          profile,
          source,
          sourcePickerPurpose(source.profile_id, data.catalog?.ports ?? []),
          operations.perform,
          operations.setError,
          bootstrap.generation,
          data.refreshAfterMutation,
        );
      }}
      sourceNeeds={model.sourceNeeds}
      installedCount={model.overview.installed}
      sourceRequirementsState={
        data.catalog ? "available" : data.refreshFailure ? "unavailable" : "loading"
      }
      addSource={(profile, archive) => {
        void addRequiredSource(
          profile,
          archive,
          sourcePickerPurpose(profile.id, data.catalog?.ports ?? []),
          operations.perform,
          operations.setError,
          bootstrap.generation,
          data.refreshAfterMutation,
        );
      }}
    />
  );
}

function installedSteamBatchPorts(data: DataState, model: ReturnType<typeof useAppModel>) {
  return (data.catalog?.ports ?? []).filter((port) => model.statusMap.get(port.id)?.active);
}

async function savedSetupOriginals(profileId: string, generation: number) {
  const snapshot = await desktopApi.gameFileScanSnapshot(generation);
  if (!snapshot || snapshot.freshness !== "inputs_match") return undefined;
  const limit = 32;
  const scanId = snapshot.matches?.scan_id;
  if (!scanId) {
    const paths = snapshot.report.candidates
      .filter((candidate) => candidate.profile_id === profileId)
      .map((candidate) => candidate.path);
    return { paths: paths.slice(0, limit), limited: paths.length > limit };
  }
  const matches = await desktopApi.gameFileScanMatches(
    { scan_id: scanId, kind: "exact", offset: 0, limit, profile_id: profileId },
    generation,
  );
  const paths = matches.candidates.map((candidate) => candidate.path);
  return { paths, limited: matches.next_offset !== null };
}

type SelectedPortPanelProps = {
  implementationControl?: ReactNode;
  managementSupplement?: ReactNode;
  favorites: ReturnType<typeof useFavorites>;
  organization: ReturnType<typeof useOrganization>;
  openSupport: () => void;
  extraFiles?: ReactNode;
  openActivity: () => void;
  opening?: DetailOpening | undefined;
  backLabel?: string | undefined;
  model: ReturnType<typeof useAppModel>;
  ui: UiState;
  operations: OperationState;
  sourceHealth: SourceHealthState;
  installPlanning: InstallPlanningState;
  backups: BackupState;
  activities: ActivityRecord[];
  libraryGeneration: number;
  libraryRoot?: string | undefined;
  refreshAfterMutation: () => void | Promise<unknown>;
  checkAgain: () => Promise<unknown>;
  openSourceIntake: ReturnType<typeof useSourceIntakeState>["open"];
  setupOriginalRequests: { current: LatestRequestGeneration };
  openHostTool: (toolId: string) => void;
  openLibraryStorage: () => void;
  close: () => void;
};

function selectedPortSourceControls({
  model,
  port,
  ui,
  operations,
  installPlanning,
  libraryGeneration,
  installReadbackPending,
  installAvailability,
  openSourceIntake,
  setupOriginalRequests,
}: Pick<
  SelectedPortPanelProps,
  | "model"
  | "ui"
  | "operations"
  | "installPlanning"
  | "libraryGeneration"
  | "openSourceIntake"
  | "setupOriginalRequests"
> & {
  port: PortDefinition;
  installReadbackPending: boolean;
  installAvailability:
    | NonNullable<
        NonNullable<SelectedPortPanelProps["model"]["status"]>["port_actions"]
      >[number]["availability"]
    | undefined;
}) {
  const setSourcePath = (path: string) => {
    ui.setSourcePath(path);
    installPlanning.invalidate();
  };
  const pickSource = model.sourceProfile
    ? () => {
        setupOriginalRequests.current.begin();
        return applyPathChoice(
          pickSourcePath(model.sourceProfile!, ui.sourcePath),
          setSourcePath,
          operations.setError,
        );
      }
    : undefined;
  const status = model.status;
  const managedSetup =
    status &&
    !installReadbackPending &&
    !status.active &&
    !status.external_runtime &&
    (installAvailability === "allowed" || installAvailability === "waiting");
  const inspectSource = (
    profile: NonNullable<typeof model.sourceProfile>,
    suggestions?: Pick<
      NonNullable<Parameters<typeof openSourceIntake>[3]>,
      "storeOriginals" | "savedOriginals"
    >,
  ) => {
    const isBios = profile.id === port.bios_source_profile;
    const path = isBios ? ui.biosPath : ui.sourcePath;
    openSourceIntake(
      port.id,
      profile.id,
      path.trim() ? [path] : [],
      managedSetup
        ? { channel: status.channel, other: isBios ? model.source : model.bios, ...suggestions }
        : undefined,
    );
  };
  const originalProfile = model.sourceProfile;
  const chooseSetupSource =
    managedSetup && originalProfile && !ui.sourcePath.trim()
      ? async () => {
          const requests = setupOriginalRequests.current;
          const request = requests.begin();
          const savedOriginals = await savedSetupOriginals(
            originalProfile.id,
            libraryGeneration,
          ).catch(() => undefined);
          if (!requests.isCurrent(request)) return;
          if (savedOriginals?.paths.length) {
            inspectSource(originalProfile, { savedOriginals });
            return;
          }
          if (originalProfile.kind !== "file-set" && originalProfile.kind !== "relative-file-set") {
            await pickSource?.();
            return;
          }
          const report = await desktopApi
            .storeGameInstalls(libraryGeneration, originalProfile.id)
            .catch(() => null);
          if (!requests.isCurrent(request)) return;
          const matches = report?.installs.filter(
            (install) => install.original_folder?.profile_id === originalProfile.id,
          );
          if (matches?.length) inspectSource(originalProfile, { storeOriginals: matches });
          else await pickSource?.();
        }
      : undefined;
  const pickArchive =
    model.sourceProfile?.kind === "file-set" || model.sourceProfile?.kind === "relative-file-set"
      ? () => {
          setupOriginalRequests.current.begin();
          void applyPathChoice(
            pickSourceArchivePath(ui.sourcePath),
            setSourcePath,
            operations.setError,
          );
        }
      : undefined;
  const pickBios = model.biosProfile
    ? () => {
        setupOriginalRequests.current.begin();
        return applyPathChoice(
          pickSourcePath(model.biosProfile!, ui.biosPath, "bios"),
          ui.setBiosPath,
          operations.setError,
        );
      }
    : undefined;
  return {
    setSourcePath,
    pickSource,
    pickSourceArchive: pickArchive,
    pickBios,
    inspectSource,
    chooseSetupSource,
  };
}

function selectedPortSourceContext(
  model: SelectedPortPanelProps["model"],
  port: PortDefinition,
  sourcePath: string,
  sourceHealth: SourceHealthState,
) {
  const status = model.status;
  const inspectionProfile = port.source_profile ?? undefined;
  const inspectionRead = inspectionProfile
    ? sourceHealth.inspectionReads.get(inspectionProfile)
    : undefined;
  const inspection = inspectionProfile
    ? sourceHealth.inspections.get(inspectionProfile)
    : undefined;
  const displayPort = model.entry ?? port;
  const reviewedGame = model.entry?.listing?.original_game;
  const savedSource =
    !sourcePath.trim() || sourcePath === model.source?.path ? model.source : undefined;

  return {
    mediaContext:
      !inspectionRead || inspectionRead.status === "idle" || inspectionRead.status === "current"
        ? activeSourceHeroMediaContext(displayPort, status, savedSource, inspection, reviewedGame)
        : {},
    sourceInspection: inspection,
    savedSourceCheck:
      inspectionProfile && savedSource && canCheckEditionArtwork(displayPort, reviewedGame)
        ? {
            status: inspectionRead?.status ?? "idle",
            run: () => sourceHealth.inspectSource(inspectionProfile),
          }
        : undefined,
    biosInspection: port.bios_source_profile
      ? sourceHealth.inspections.get(port.bios_source_profile)
      : undefined,
  };
}

function SelectedPortPanel({
  implementationControl,
  managementSupplement,
  favorites,
  organization,
  openSupport,
  extraFiles,
  openActivity,
  opening,
  backLabel,
  model,
  ui,
  operations,
  sourceHealth,
  installPlanning,
  backups,
  activities,
  libraryGeneration,
  libraryRoot,
  refreshAfterMutation,
  checkAgain,
  openSourceIntake,
  setupOriginalRequests,
  openHostTool,
  openLibraryStorage,
  close,
}: SelectedPortPanelProps) {
  const selectedRoute = model.port?.id;
  const selectedChannel = model.status?.channel;
  const installReadbackPending =
    selectedRoute !== undefined && operations.unreadInstallPorts.has(selectedRoute);
  const installAction = model.status?.port_actions?.find((action) => action.action === "install");
  useLayoutEffect(() => {
    const requests = setupOriginalRequests.current;
    return () => {
      requests.begin();
    };
  }, [
    libraryGeneration,
    selectedRoute,
    selectedChannel,
    model.sourceProfile?.id,
    model.biosProfile?.id,
    installAction?.availability,
    installAction?.reason,
    model.status?.active?.id,
    model.status?.external_runtime?.id,
    installReadbackPending,
    setupOriginalRequests,
    ui.sourcePath,
    ui.biosPath,
  ]);
  if (!model.port) return null;
  const sourceControls = selectedPortSourceControls({
    model,
    port: model.port,
    ui,
    operations,
    installPlanning,
    libraryGeneration,
    installReadbackPending,
    installAvailability: installAction?.availability,
    openSourceIntake,
    setupOriginalRequests,
  });
  const sourceContext = selectedPortSourceContext(model, model.port, ui.sourcePath, sourceHealth);
  return (
    <DetailPanel
      backLabel={backLabel}
      managementSupplement={managementSupplement}
      gameOptions={implementationControl}
      favoriteControl={
        <>
          <FavoriteGameButton
            favorites={favorites}
            organization={organization}
            port={model.entry ?? model.port}
            groupPorts={model.entries.filter(
              (candidate) => gameGroupId(candidate) === gameGroupId(model.entry ?? model.port),
            )}
          />
          <FavoritePreferenceFailure favorites={favorites} organization={organization} />
        </>
      }
      organization={organization}
      openSupport={openSupport}
      extraFiles={extraFiles}
      openActivity={openActivity}
      opening={opening}
      perform={operations.perform}
      prepare={(expectedPlan, onEvent) =>
        operations.perform(
          "prepare game data",
          (reportEvent) =>
            desktopApi.prepare(model.port.id, expectedPlan, libraryGeneration, (event) => {
              reportEvent?.(event);
              onEvent(event);
            }),
          {
            context: {
              action: "Finish setup",
              target: { kind: "port", id: model.port.id, label: gameIdentityLabel(model.port) },
              libraryGeneration,
              exclusionScope: "target",
            },
          },
        )
      }
      port={model.port}
      displayPort={model.entry}
      status={model.status}
      installPlan={installPlanning.plan}
      backups={backups.backups}
      backupProblems={backups.inventory.problems}
      backupState={backups.inventory.state}
      backupProtection={backups.inventory.protection}
      backupCreateAssessment={backups.inventory.create_assessment}
      backupRestoreAssessment={backups.inventory.restore_assessment}
      backupReadState={backups.readState}
      retryBackupRead={backups.refresh}
      source={model.source}
      {...sourceContext}
      {...sourceControls}
      sourceProfile={model.sourceProfile}
      sourcePath={ui.sourcePath}
      cancellableActivities={activities.filter(
        (activity) => activity.target_id === model.port?.id && activity.cancellation,
      )}
      finishedLaunchActivityId={
        activities.find(
          (activity) =>
            activity.target_id === model.port.id &&
            activity.operation === "launch" &&
            activity.finished_at != null,
        )?.id
      }
      libraryGeneration={libraryGeneration}
      libraryRoot={libraryRoot}
      gameFileQueryContext={model.gameFileQueryContext}
      gameFileFilterContext={model.gameFileQuery?.context}
      gameFileObservation={model.gameFileQuery?.observation}
      browsingMatch={model.browsingMatch}
      browsingBinding={model.queryContext.browsing?.workspace_binding_sha256}
      outputLocationChanged={installPlanning.invalidate}
      externalRuntimeChanged={() => {
        installPlanning.invalidate();
        return refreshAfterMutation();
      }}
      checkAgain={checkAgain}
      busy={operations.busy}
      bios={model.bios}
      biosProfile={model.biosProfile}
      biosPath={ui.biosPath}
      setBiosPath={ui.setBiosPath}
      openSourceEvidence={(evidenceId) => {
        void operations.perform(
          "open source evidence",
          () => desktopApi.openSourceEvidence(evidenceId),
          { refresh: "none", invalidateDiagnostics: false },
        );
      }}
      openHostTool={openHostTool}
      openLibraryStorage={openLibraryStorage}
      actions={detailActions({
        port: model.port,
        status: model.status,
        sourcePath: ui.sourcePath,
        sourceReference: installPlanning.sourceReference,
        biosPath: ui.biosPath,
        perform: operations.perform,
        close: close,
        reviewInstall: installPlanning.review,
        backupsChanged: backups.refresh,
        refreshRestoredBackups: backups.refreshAfterCommit,
        libraryGeneration: libraryGeneration,
        dismissInstallReview: installPlanning.invalidate,
        onInstallCommitted: operations.noteInstallCommitted,
      })}
    />
  );
}

function AdoptionOverlay({
  ui,
  operations,
  libraryGeneration,
  ports,
}: {
  ui: UiState;
  operations: OperationState;
  libraryGeneration: number;
  ports: readonly PortDefinition[];
}) {
  const launcher = useLauncherAdoptionChoice(ui.adoptPath, ui.selectedId);
  const finish = () => {
    launcher.reset();
    ui.setAdoptOpen(false);
    ui.setAdoptPath("");
  };
  const planning = useAdoptionPlanning(
    ui.adoptPath,
    launcher.portId,
    ui.adoptOpen,
    libraryGeneration,
    operations.perform,
    finish,
    ports,
  );
  const setPath = (path: string) => {
    planning.invalidate();
    ui.setAdoptPath(path);
  };
  // Choosing a launcher app opens the ordinary copy review once its folder is set.
  useEffect(() => {
    if (launcher.takePendingReview()) void planning.review();
  });
  if (!ui.adoptOpen) return null;
  return (
    <AdoptionModal
      path={ui.adoptPath}
      setPath={setPath}
      ports={ports}
      preview={planning.preview}
      copyFailed={planning.copyFailed}
      applying={planning.applying}
      refreshing={planning.refreshing}
      busy={operations.busy}
      close={() => {
        planning.invalidate();
        launcher.reset();
        ui.setAdoptOpen(false);
      }}
      pickFolder={() => {
        void applyPathChoice(pickInstallFolder(ui.adoptPath), setPath, operations.setError);
      }}
      launcherImport={
        <LauncherLibraryImport
          disabled={Boolean(operations.busy) || planning.applying}
          inspect={(kind, dataRoot, appsRoot) =>
            operations.perform(
              "list launcher apps",
              () => desktopApi.inspectLauncherLibrary(kind, dataRoot, libraryGeneration, appsRoot),
              {
                refresh: "none",
                invalidateDiagnostics: false,
                context: targetInvocationContext(
                  "List launcher apps",
                  { kind: "source", id: dataRoot, label: "Launcher data folder" },
                  libraryGeneration,
                ),
              },
            )
          }
          pickFolder={async (current) => {
            try {
              return await pickInstallFolder(current);
            } catch (value) {
              operations.setError(errorText(value));
              return null;
            }
          }}
          choose={(entry) => launcher.choose(entry, setPath)}
          gameName={(portId) => {
            const port = ports.find((candidate) => candidate.id === portId);
            return port ? `${gameIdentityLabel(port)} (${portId})` : portId;
          }}
          reviewBatch={(items) =>
            operations.perform(
              "review several launcher apps",
              () => desktopApi.previewAdoptionBatch(items, libraryGeneration),
              {
                refresh: "none",
                invalidateDiagnostics: false,
                context: targetInvocationContext(
                  "Review copying several apps",
                  {
                    kind: "source",
                    id: items.map((item) => item.source).join("\n"),
                    label: "Selected launcher apps",
                  },
                  libraryGeneration,
                ),
              },
            )
          }
          copyBatch={(items, batchSha256) =>
            operations.perform(
              "adopt",
              () => desktopApi.adoptBatch(items, batchSha256, libraryGeneration),
              {
                cancelledResult: (value) => value === null,
                context: targetInvocationContext(
                  "Copy several apps",
                  {
                    kind: "source",
                    id: items.map((item) => item.source).join("\n"),
                    label: "Selected launcher apps",
                  },
                  libraryGeneration,
                  "library",
                ),
              },
            )
          }
        />
      }
      review={(selectedPortId) => {
        void planning.review(selectedPortId);
      }}
      adopt={() => {
        void planning.adopt();
      }}
    />
  );
}

async function applyPathChoice(
  choice: Promise<string | null>,
  setPath: (path: string) => void,
  setError: (error?: string) => void,
) {
  try {
    const path = await choice;
    if (path) setPath(path);
  } catch (value) {
    setError(errorText(value));
  }
}

function sourcePickerPurpose(
  profileId: string,
  ports: readonly PortDefinition[],
): SourcePickerPurpose {
  return ports.some((port) => port.bios_source_profile === profileId) ? "bios" : "game";
}

function usePendingHostToolFocus(
  data: DataState,
  view: UiState["view"],
  pendingToolId: string | undefined,
  setPendingToolId: (value: string | undefined) => void,
) {
  useEffect(() => {
    if (
      !pendingToolId ||
      view !== "settings" ||
      (!data.doctor && (!data.diagnosticFailure || data.diagnosticRefreshing))
    )
      return;
    const frame = window.requestAnimationFrame(() => {
      const heading = document.getElementById("disc-tools-heading");
      if (document.activeElement !== heading && document.activeElement !== document.body) {
        setPendingToolId(undefined);
        return;
      }
      focusDiscTool(pendingToolId);
      setPendingToolId(undefined);
    });
    return () => window.cancelAnimationFrame(frame);
  }, [
    data.diagnosticFailure,
    data.diagnosticRefreshing,
    data.doctor,
    pendingToolId,
    setPendingToolId,
    view,
  ]);
}

function useWorkspaceLibrary({
  bootstrap,
  initialBrowsingContext,
  rememberBrowsingContext,
  switchLibrary,
  resetLibrary,
  returnToSelection,
}: WorkspaceProps) {
  const data = usePortcoveData(bootstrap.generation);
  useStandingSetupCatchUp(
    bootstrap.generation,
    Boolean(data.catalog) && !data.recoveryFailure,
    data.catalog,
    sourcesKey(data.sources),
    data.refreshAfterMutation,
  );
  const favorites = useFavorites(bootstrap.generation);
  const organization = useOrganization(bootstrap.generation);
  const [setupSource, setSetupSource] = useSetupSource(data.sources);
  const operations = useOperationState({
    libraryGeneration: bootstrap.generation,
    libraryLabel: bootstrap.library_root ?? "Current library",
    refresh: data.retryRefresh,
    refreshActivities: data.refreshActivities,
    invalidateDiagnostics: data.invalidateDiagnostics,
    activities: data.activities,
    workspaceReadRevision: data.workspaceReadRevision,
    workspaceStatuses: data.statuses,
    startedWorkspaceReadRevision: data.startedWorkspaceReadRevision,
  });
  useOfficialCatalogAutoRefresh(
    bootstrap.generation,
    Boolean(data.catalog) && !data.recoveryFailure,
    Boolean(operations.busy),
    data.refreshAfterMutation,
  );
  const github = useGithubAuth(operations.perform, operations.setError, bootstrap.generation);
  const updates = useUpdateCenter(operations.perform, data.statuses, {
    generation: bootstrap.generation,
    ready: Boolean(data.catalog) && !data.recoveryFailure,
    busy: Boolean(operations.busy),
    refresh: data.refreshAfterMutation,
  });
  const {
    ui,
    switchView,
    workspace,
    switchLibraryWithContext,
    resetLibraryWithContext,
    preferenceFailure,
    saveBrowsingPreferences,
  } = useLibraryBrowsingContext({
    root: bootstrap.library_root,
    initial: initialBrowsingContext,
    returnToSelection,
    remember: rememberBrowsingContext,
    switchLibrary,
    resetLibrary,
    ready: Boolean(data.catalog),
    installedCount: data.catalog
      ? new Set([
          ...data.statuses
            .filter((status) => status.active || status.external_runtime)
            .map((status) => status.port_id),
          ...data.listingStatuses
            .filter(({ status }) => status.active || status.external_runtime)
            .map(({ port_id }) => port_id),
          ...data.pendingSetups.map(({ port_id }) => port_id),
        ]).size
      : undefined,
    catalogCount: data.catalog
      ? new Set([
          ...data.catalog.ports.map(({ id }) => id),
          ...(data.listingCatalog?.listings.map(({ id }) => id) ?? []),
        ]).size
      : undefined,
  });
  const collection = useCollectionLayout(
    bootstrap.library_root,
    ui.view === "catalog" ? "catalog" : "library",
  );
  const { catalog, diagnosticRevision, diagnosticsStale, doctor, refreshDiagnostics } = data;
  useEffect(() => {
    if (
      catalog &&
      (ui.view === "settings" || ui.view === "updates") &&
      (diagnosticsStale || !doctor)
    )
      void refreshDiagnostics();
  }, [catalog, diagnosticRevision, diagnosticsStale, doctor, refreshDiagnostics, ui.view]);

  return {
    data,
    collection,
    favorites,
    organization,
    setupSource,
    setSetupSource,
    operations,
    github,
    updates,
    ui,
    switchView,
    workspace,
    switchLibraryWithContext,
    resetLibraryWithContext,
    preferenceFailure,
    saveBrowsingPreferences,
  };
}
