import { useOperationPresentation } from "../features/operations/operation-presentation";
import {
  applyReviewedSourceImport,
  sourceImportApplyError,
  sourceImportCancelledWithoutChanges,
} from "../features/source-intake/source-registration-receipt";
import { gameIdentityLabel } from "../port-identity";
import { countMessage, useAppTranslation } from "../localization";
import { FolderSetupChoice } from "./FolderSetupChoice";
import { SettingsRow } from "./ui/patterns";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { desktopApi } from "../api";
import { pickGameFileFolder } from "../file-picker";
import { useSetupSource } from "../features/app-shell/use-setup-source";
import {
  useGameFileScanObserver,
  matchesSavedScanResult,
  isCurrentSavedScanResult,
  type ScanResultRequest,
  gameFileScanLimits as scanLimits,
  type GameFileScan,
} from "../features/game-file-discovery/use-game-file-scan";
import { LatestRequestGeneration } from "../shared/concurrency-state";
import type {
  GameFileRoot,
  GameFileScanMatchPage,
  GameFileScanRegisteredMatches,
  GameFileScanSnapshot,
  PortDefinition,
  PortStatus,
  SourceImportPlan,
  SourceProfile,
  SourceRecord,
} from "../types";
import { errorText, formatBytes, isCancellation, type DetailDestination } from "../view-model";
import { focusableControls, focusAndReveal, navigationScope } from "../focus";
import { OperationCancellation } from "./OperationCancellation";
import { PreliminarySourceSelections } from "./PreliminarySourceSelections";
import {
  SourceImportReview,
  sourceDiscoveryLimitLabel,
  sourceImportNotice,
  sourceImportRefreshNotice,
} from "./SourceDiscovery";
import { Button } from "./ui/button";
import { GameFileSetupReviews } from "./GameFileSetupReviews";
import { InstallBatchPanel } from "./InstallBatchPanel";
import { ReadyGameNotices } from "./ReadyGameNotices";
import { ReadyNoticesSetting } from "./ReadyNoticesSetting";

const setupReturnOrigin = "game-file-libraries-setup";

function portSetupLabel(status?: PortStatus) {
  if (!status) return "Can't check right now; check again from the game's details";
  if (status.active || status.external_runtime) return "Already in your library";
  const install = status.port_actions?.find((action) => action.action === "install");
  const external = status.port_actions?.find((action) => action.action === "register_external");
  const action = install?.reason === "route_not_offered" ? external : install;
  if (!action) return "Can't check right now; check again from the game's details";
  if (action.reason === "unsupported_platform") return "Unavailable on this platform";
  if (action.reason === "missing_bios") return "BIOS file needed";
  if (action.reason === "missing_source") return "Needs game files";
  if (action.reason === "definition_ineligible") return "Setup on hold";
  if (action.availability === "allowed") return "Ready for setup review";
  if (action.action === "register_external" && action.reason === "review_required")
    return "Choose an existing installation";
  return "Review setup requirements in game details";
}

function savedRootLimitGuidance(limit: string) {
  if (limit === "file_size")
    return `Files above ${formatBytes(scanLimits.max_file_bytes)} were skipped. Check a suspected file from its game details.`;
  if (limit === "depth") return "Update a saved folder to a deeper subfolder, then search again.";
  return "Remove or update saved folders to narrower subfolders, then search again. You can also use Find required files for one game.";
}

function CandidateIdentity({
  candidate,
  profiles,
}: {
  candidate: Pick<SourceRecord, "profile_id" | "path" | "size">;
  profiles: SourceProfile[];
}) {
  return (
    <>
      <strong>
        {profiles.find((profile) => profile.id === candidate.profile_id)?.label ??
          candidate.profile_id}
      </strong>
      <code dir="ltr" className="saved-file-path">
        {candidate.path}
      </code>
      <span>{formatBytes(candidate.size)}</span>
    </>
  );
}

function CatalogPortAssociations({
  profileId,
  ports,
}: {
  profileId: string;
  ports: PortDefinition[];
}) {
  return (
    <span className="block">
      Catalog ports using this profile:{" "}
      {ports
        .filter(
          (port) => port.source_profile === profileId || port.bios_source_profile === profileId,
        )
        .map((port) => port.name)
        .join(", ") || "No catalog port currently uses this profile"}
    </span>
  );
}

function CandidateAction({
  candidate,
  registeredSources,
  statuses,
  ports,
  onOpenPort,
  busy,
  registrationConfirmed,
  workspaceRefreshFailed,
  stale = false,
  review,
  reviewLabel,
}: {
  candidate: Pick<SourceRecord, "profile_id" | "path" | "sha256">;
  registeredSources: SourceRecord[];
  statuses: ReadonlyMap<string, PortStatus>;
  ports: PortDefinition[];
  onOpenPort?: ((portId: string, originKey: string) => void) | undefined;
  busy: boolean;
  registrationConfirmed: boolean;
  workspaceRefreshFailed: boolean;
  stale?: boolean;
  review: () => void;
  reviewLabel: string;
}) {
  const alreadyAdded = registeredSources.some(
    (source) =>
      source.profile_id === candidate.profile_id &&
      source.path === candidate.path &&
      source.sha256 === candidate.sha256,
  );
  if (alreadyAdded) {
    const status = workspaceRefreshFailed
      ? "An earlier library view listed these game files. Refresh the workspace before continuing."
      : registrationConfirmed
        ? "Already added. Review game requirements in details."
        : "Already added. Refresh the library before continuing to a game.";
    const matchingPorts = ports.filter(
      (port) =>
        port.source_profile === candidate.profile_id ||
        port.bios_source_profile === candidate.profile_id,
    );
    return (
      <div className="source-candidate-actions flex min-w-0 flex-wrap justify-start gap-2 @min-[38rem]/row:justify-end">
        <span className="basis-full text-start text-pc-muted-foreground @min-[38rem]/row:text-end">
          {status}
        </span>
        {registrationConfirmed &&
          !workspaceRefreshFailed &&
          matchingPorts.map((port) => (
            <span
              className="basis-full text-start text-pc-muted-foreground @min-[38rem]/row:text-end"
              key={`${port.id}-readiness`}
            >
              {port.name}: {portSetupLabel(statuses.get(port.id))}
            </span>
          ))}
        {onOpenPort &&
          matchingPorts.map((port) => (
            <Button
              key={port.id}
              data-focusable
              className="source-candidate-action h-auto min-h-(--control-height-md) max-w-full text-center [overflow-wrap:anywhere] whitespace-normal"
              variant="outline"
              disabled={busy || stale || !registrationConfirmed}
              onClick={() => onOpenPort(port.id, setupReturnOrigin)}
            >
              View {port.name} details
            </Button>
          ))}
        <Button
          data-focusable
          data-candidate-review
          className="source-candidate-action h-auto min-h-(--control-height-md) max-w-full text-center [overflow-wrap:anywhere] whitespace-normal"
          variant="outline"
          disabled={busy || stale}
          onClick={review}
        >
          {reviewLabel}
        </Button>
      </div>
    );
  }
  return (
    <Button
      data-focusable
      data-candidate-review
      variant="outline"
      disabled={busy || stale}
      onClick={review}
    >
      {reviewLabel}
    </Button>
  );
}

function ContinueToGame({
  registeredSource,
  sourceVisible,
  busy,
  retryRefresh,
  ports,
  onOpenPort,
}: {
  registeredSource?: SourceRecord | undefined;
  sourceVisible: boolean;
  busy: boolean;
  retryRefresh?: ((trigger: HTMLButtonElement) => void) | undefined;
  ports: PortDefinition[];
  onOpenPort?: ((portId: string, originKey: string) => void) | undefined;
}) {
  if (!registeredSource || !onOpenPort) return null;
  const matchingPorts = ports.filter(
    (port) =>
      port.source_profile === registeredSource.profile_id ||
      port.bios_source_profile === registeredSource.profile_id,
  );
  if (matchingPorts.length === 0) return null;
  return (
    <section className="source-discovery-results" aria-label="Continue to a game">
      <h3>Continue with a game</h3>
      <p>
        {sourceVisible
          ? "The game-file location is saved. Open a game to review its remaining requirements and setup options."
          : "The game files were added, but this view has not refreshed. Use Retry refresh before continuing to a game."}
      </p>
      {!sourceVisible && retryRefresh && (
        <Button
          data-focusable
          variant="outline"
          disabled={busy}
          onClick={(event) => retryRefresh(event.currentTarget)}
        >
          Retry refresh
        </Button>
      )}
      <div className="actions flex flex-wrap gap-2">
        {matchingPorts.map((port) => (
          <Button
            key={port.id}
            data-focusable
            variant="outline"
            disabled={!sourceVisible}
            data-source-setup-action
            onClick={() => onOpenPort(port.id, setupReturnOrigin)}
          >
            Open {port.name} details
          </Button>
        ))}
      </div>
    </section>
  );
}

function useContinuationSource(
  registeredSources: SourceRecord[],
  setupSource?: SourceRecord,
  setSetupSource?: (source?: SourceRecord) => void,
) {
  const [localSource, setLocalSource] = useSetupSource(registeredSources);
  return setSetupSource
    ? ([setupSource, setSetupSource] as const)
    : ([localSource, setLocalSource] as const);
}

function savedScanAction(
  snapshot: GameFileScanSnapshot | null | undefined,
  readConfirmed: boolean,
) {
  if (!readConfirmed) return "Scan saved folders";
  if (snapshot?.coverage?.restart_required) return "Start new scan";
  if (snapshot?.freshness !== "inputs_match") return "Scan saved folders";
  if (snapshot.coverage?.can_resume) return "Continue scan";
  return "Scan saved folders";
}

function CandidateRow({
  candidate,
  profiles,
  ports,
  completed,
  children,
}: {
  candidate: Pick<SourceRecord, "profile_id" | "path" | "size">;
  profiles: SourceProfile[];
  ports: PortDefinition[];
  completed: boolean;
  children: import("react").ReactNode;
}) {
  return (
    <div
      className="source-health-row grid grid-cols-[minmax(0,1fr)] items-center gap-x-3 gap-y-1 border-pc-border py-4 not-last:border-b @min-[38rem]/row:grid-cols-[minmax(0,1fr)_minmax(0,18rem)]"
      data-candidate-row
      data-completed-candidate={completed || undefined}
      data-live-candidate={!completed || undefined}
      data-profile-id={candidate.profile_id}
      data-path={candidate.path}
    >
      <div className="min-w-0">
        <CandidateIdentity candidate={candidate} profiles={profiles} />
        <CatalogPortAssociations profileId={candidate.profile_id} ports={ports} />
      </div>
      {children}
    </div>
  );
}

const matchPageSize = 64;

/** Matches beyond the snapshot preview, read in pages for one recorded scan. */
interface MoreMatches {
  /** The snapshot the pages extend. A continued scan keeps its scan ID but
   * can change its preview, so pages from before it are dropped. */
  key: string;
  candidates: GameFileScanMatchPage["candidates"];
  preliminary: GameFileScanMatchPage["preliminary_selections"];
}

function isConflict(error: unknown) {
  return (
    typeof error === "object" && error !== null && "code" in error && error.code === "conflict"
  );
}

function scanMatchIdentity(snapshot: GameFileScanSnapshot | null | undefined) {
  const report = snapshot?.report;
  const scanId = snapshot?.matches?.scan_id;
  const key = scanId
    ? [
        scanId,
        report?.candidates.length ?? 0,
        report?.preliminary_selections?.length ?? 0,
        snapshot?.matches?.exact_matches ?? 0,
        snapshot?.matches?.preliminary_selections ?? 0,
      ].join(":")
    : undefined;
  return { report, scanId, key };
}

function scanMatchCounts(
  snapshot: GameFileScanSnapshot | null | undefined,
  report: GameFileScanSnapshot["report"] | undefined,
  current: MoreMatches | undefined,
) {
  const exactShown = (report?.candidates.length ?? 0) + (current?.candidates.length ?? 0);
  const preliminaryShown =
    (report?.preliminary_selections?.length ?? 0) + (current?.preliminary.length ?? 0);
  const exactTotal = snapshot?.matches?.exact_matches ?? report?.candidates.length ?? 0;
  const preliminaryTotal =
    snapshot?.matches?.preliminary_selections ?? report?.preliminary_selections?.length ?? 0;
  const remaining = exactTotal - exactShown + (preliminaryTotal - preliminaryShown);
  return { exactShown, preliminaryShown, exactTotal, remaining };
}

function useMoreMatches(
  snapshot: GameFileScanSnapshot | null | undefined,
  generation: number,
  onReload: () => void,
  expected?: string,
) {
  const [more, setMore] = useState<MoreMatches>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();
  const { report, scanId, key: matchKey } = scanMatchIdentity(snapshot);
  const key = matchKey && (expected ? matchKey + ":" + expected : matchKey);
  const currentKey = useRef(key);
  useLayoutEffect(() => {
    currentKey.current = key;
  }, [key]);
  const current = more && more.key === key ? more : undefined;
  const { exactShown, preliminaryShown, exactTotal, remaining } = scanMatchCounts(
    snapshot,
    report,
    current,
  );
  const showMore = async () => {
    if (!scanId || !key || loading) return;
    const kind = exactShown < exactTotal ? "exact" : "preliminary";
    setLoading(true);
    setError(undefined);
    try {
      const page = await desktopApi.gameFileScanMatches(
        {
          scan_id: scanId,
          kind,
          offset: kind === "exact" ? exactShown : preliminaryShown,
          limit: matchPageSize,
        },
        generation,
      );
      // Core appends matches to the same scan ID when another batch is saved.
      // Confirm the exact revision before extending a retained result.
      if (currentKey.current !== key) return;
      if (expected && !(await isCurrentSavedScanResult(expected, generation))) {
        if (currentKey.current === key) onReload();
        return;
      }
      if (currentKey.current !== key) return;
      setMore((previous) => {
        const base = previous?.key === key ? previous : { key, candidates: [], preliminary: [] };
        return {
          key,
          candidates: [...base.candidates, ...page.candidates],
          preliminary: [...base.preliminary, ...page.preliminary_selections],
        };
      });
    } catch (failure) {
      // A newer scan replaced this one; show it instead of mixing two scans.
      if (isConflict(failure)) {
        setMore(undefined);
        onReload();
      } else setError(errorText(failure));
    } finally {
      setLoading(false);
    }
  };
  return {
    candidates: current?.candidates ?? [],
    preliminary: current?.preliminary ?? [],
    exactTotal,
    remaining: scanId ? Math.max(remaining, 0) : 0,
    loading,
    error,
    showMore,
  };
}

type ShownMatches = ReturnType<typeof useMoreMatches>;

function completedScanCoverage(
  snapshot: GameFileScanSnapshot,
  report: NonNullable<GameFileScanSnapshot["report"]>,
  readConfirmed: boolean,
) {
  const coverage = snapshot.coverage;
  const canContinue = savedScanAction(snapshot, readConfirmed) === "Continue scan";
  const matchCeilingReached =
    coverage !== undefined &&
    coverage !== null &&
    !coverage.can_resume &&
    !coverage.frontier_exhausted &&
    !coverage.restart_required &&
    report.limits_reached.includes("candidates");
  return { coverage, canContinue, matchCeilingReached };
}

function ScanCoverageNotice({
  coverage,
  canContinue,
}: {
  coverage: GameFileScanSnapshot["coverage"];
  canContinue: boolean;
}) {
  if (!coverage) return null;
  return (
    <p>
      {countMessage(coverage.batches, "scanBatches")}{" "}
      {coverage.restart_required
        ? "The saved scan cannot continue. Start a new scan to check the current folders."
        : coverage.frontier_exhausted
          ? "No more entries remain in this scan's folder list. Skipped files and search limits still apply."
          : coverage.remaining_entries === null
            ? "The number of remaining entries is unknown."
            : countMessage(coverage.remaining_entries, "remainingEntries")}{" "}
      {canContinue && "Continue the scan to check another bounded batch without moving your files."}
    </p>
  );
}

function ScanLimitNotices({
  limits,
  canContinue,
  matchCeilingReached,
}: {
  limits: NonNullable<GameFileScanSnapshot["report"]>["limits_reached"];
  canContinue: boolean;
  matchCeilingReached: boolean;
}) {
  if (limits.length === 0) return null;
  return (
    <ul>
      {limits.map((limit) => (
        <li key={limit}>
          {sourceDiscoveryLimitLabel(limit)}:{" "}
          {(limit === "entries" || limit === "hash_bytes" || limit === "candidates") && canContinue
            ? "Continue the scan to check the next batch. Earlier matches were kept."
            : limit === "candidates" && matchCeilingReached
              ? "This scan reached its safety limit for matches, so it stopped. The matches found so far were kept. Save narrower subfolders, then scan again to check the rest."
              : savedRootLimitGuidance(limit)}
        </li>
      ))}
    </ul>
  );
}

function CompletedScan({
  heading,
  snapshot,
  more,
  readConfirmed,
  roots,
  ports,
  profiles,
  registeredSources,
  statuses,
  registrationConfirmed,
  workspaceRefreshFailed,
  onOpenPort,
  busy,
  review,
}: {
  heading: React.RefObject<HTMLHeadingElement | null>;
  snapshot?: GameFileScanSnapshot | null | undefined;
  more: ShownMatches;
  readConfirmed: boolean;
  roots?: GameFileRoot[] | undefined;
  ports: PortDefinition[];
  profiles: SourceProfile[];
  registeredSources: SourceRecord[];
  statuses: ReadonlyMap<string, PortStatus>;
  registrationConfirmed: boolean;
  workspaceRefreshFailed: boolean;
  onOpenPort?: ((portId: string, originKey: string) => void) | undefined;
  busy: boolean;
  review: (candidate: Pick<SourceRecord, "profile_id" | "path">) => void;
}) {
  const report = snapshot?.report;
  if (!snapshot || !report) return null;
  const { coverage, canContinue, matchCeilingReached } = completedScanCoverage(
    snapshot,
    report,
    readConfirmed,
  );
  const candidates = [...report.candidates, ...more.candidates];
  const preliminarySelections = [...(report.preliminary_selections ?? []), ...more.preliminary];
  return (
    <section className="source-discovery-results" aria-label="Saved folder scan results">
      <h3 ref={heading} tabIndex={-1}>
        Last completed scan
      </h3>
      <p>
        {!readConfirmed
          ? "This saved-folder view needs a refresh before using scan results. Use Refresh folders to check the current state."
          : snapshot.freshness === "inputs_match"
            ? "Saved roots and catalog match this snapshot. Files may have changed since the scan."
            : "Saved roots, availability, catalog, or search rules changed. Scan again before using these results."}
      </p>
      <ScanCoverageNotice coverage={coverage} canContinue={canContinue} />
      <p>
        Checked {report.entries_examined} entries in {report.searched_roots.length} available
        folders. {countMessage(more.exactTotal, "exactMatches")} This scan does not assess every
        source format or establish gameplay support.
      </p>
      {more.remaining > 0 && (
        <p data-match-preview-notice>
          Showing {candidates.length + preliminarySelections.length} of{" "}
          {candidates.length + preliminarySelections.length + more.remaining} matches. Show more to
          see the rest.
        </p>
      )}
      {roots?.some((root) => root.availability === "unavailable") && (
        <p>Unavailable saved folders were not searched.</p>
      )}
      <ScanLimitNotices
        limits={report.limits_reached}
        canContinue={canContinue}
        matchCeilingReached={matchCeilingReached}
      />
      {candidates.map((candidate) => (
        <CandidateRow
          candidate={candidate}
          profiles={profiles}
          ports={ports}
          completed={true}
          key={`${candidate.profile_id}:${candidate.path}`}
        >
          <CandidateAction
            candidate={candidate}
            registeredSources={registeredSources}
            statuses={statuses}
            registrationConfirmed={registrationConfirmed}
            workspaceRefreshFailed={workspaceRefreshFailed}
            ports={ports}
            onOpenPort={onOpenPort}
            busy={busy}
            stale={!readConfirmed || snapshot.freshness !== "inputs_match"}
            review={() => review(candidate)}
            reviewLabel="Review game files"
          />
        </CandidateRow>
      ))}
      <PreliminarySourceSelections
        headingLevel={4}
        selections={preliminarySelections}
        profiles={profiles}
        disabled={busy || !readConfirmed || snapshot.freshness !== "inputs_match"}
        onReview={review}
        renderActions={(candidate) => (
          <>
            <CatalogPortAssociations profileId={candidate.profile_id} ports={ports} />
            <CandidateAction
              candidate={candidate}
              registeredSources={registeredSources}
              statuses={statuses}
              registrationConfirmed={registrationConfirmed}
              workspaceRefreshFailed={workspaceRefreshFailed}
              ports={ports}
              onOpenPort={onOpenPort}
              busy={busy}
              stale={!readConfirmed || snapshot.freshness !== "inputs_match"}
              review={() => review(candidate)}
              reviewLabel="Check these files"
            />
          </>
        )}
      />
      {more.remaining > 0 && (
        <Button
          type="button"
          variant="outline"
          disabled={more.loading}
          onClick={() => void more.showMore()}
        >
          {more.loading ? "Loading matches…" : "Show more matches"}
        </Button>
      )}
      {more.error && <p role="alert">{more.error}</p>}
      {report.issues.length > 0 && (
        <ul aria-label="Folder search issues" className="mt-3 grid min-w-0 list-none gap-2 p-0">
          {report.issues.map((issue, index) => {
            const profile = profiles.find((profile) => profile.id === issue.profile_id);
            const path = issue.path;
            const choices = issue.direct_check_profiles?.length
              ? ports.filter(
                  (port) =>
                    port.source_profile &&
                    issue.direct_check_profiles?.includes(port.source_profile),
                )
              : [];
            return (
              <li className="min-w-0" key={`${path}:${index}`}>
                <p className="min-w-0 wrap-anywhere">
                  {issue.profile_id && (
                    <strong>{profile?.label.trim() ? profile.label : issue.profile_id}: </strong>
                  )}
                  {issue.message}{" "}
                  {path && (
                    <code dir="ltr" className="path-value whitespace-normal">
                      {path}
                    </code>
                  )}
                </p>
                {path &&
                  choices.length > 0 &&
                  readConfirmed &&
                  snapshot.freshness === "inputs_match" && (
                    <details>
                      <summary data-focusable className="cursor-pointer">
                        Check this file
                      </summary>
                      <p>Choose the game this disc belongs to.</p>
                      <div className="flex flex-wrap gap-2">
                        {choices.map((port) => (
                          <Button
                            key={port.id}
                            variant="outline"
                            disabled={busy || workspaceRefreshFailed}
                            onClick={() => review({ path, profile_id: port.source_profile! })}
                          >
                            Check for {gameIdentityLabel(port)}
                          </Button>
                        ))}
                      </div>
                    </details>
                  )}
              </li>
            );
          })}
        </ul>
      )}
      {report.issues_omitted > 0 && <p>{report.issues_omitted} more scan issues were omitted.</p>}
    </section>
  );
}

/** Whole path components only, so `D:/Games` does not contain `D:/Games2/x`. */
function isInsideFolder(path: string, folder: string) {
  const normalize = (value: string) => value.replaceAll("\\", "/").replace(/\/+$/, "");
  return normalize(path).startsWith(`${normalize(folder)}/`);
}

function SavedRootRows({
  roots,
  busy,
  scanning,
  removingId,
  setRemovingId,
  relink,
  remove,
  renderSetup,
}: {
  renderSetup?: ((root: GameFileRoot) => ReactNode) | undefined;
  roots?: GameFileRoot[] | undefined;
  busy: boolean;
  scanning: boolean;
  removingId?: string | undefined;
  setRemovingId: (id?: string) => void;
  relink: (root: GameFileRoot) => void;
  remove: (root: GameFileRoot) => void;
}) {
  if (roots === undefined) return <p role="status">Loading saved folders…</p>;
  if (roots.length === 0) return <p>No folders saved yet.</p>;
  return (
    <div className="source-health-list my-4 grid gap-2">
      {roots.map((root) => (
        <div
          className="source-health-row grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 border-b border-pc-border py-4 max-[55rem]:grid-cols-[minmax(0,1fr)]"
          key={root.id}
          data-game-file-root={root.id}
        >
          <div className="min-w-0">
            <code dir="ltr" className="saved-file-path">
              {root.path}
            </code>
            <span>
              {root.availability === "available"
                ? "Available"
                : "Unavailable — reconnect or relink this folder"}
            </span>
            {renderSetup?.(root)}
          </div>
          <div className="actions flex flex-wrap gap-2">
            <Button
              data-focusable
              variant="outline"
              disabled={busy || scanning}
              onClick={() => relink(root)}
            >
              Update folder location
            </Button>
            {removingId === root.id ? (
              <>
                <Button
                  data-focusable
                  variant="destructive"
                  disabled={busy || scanning}
                  onClick={() => remove(root)}
                >
                  Stop scanning this folder
                </Button>
                <p>Only the saved folder location is removed. The files stay on your drive.</p>
                <Button data-focusable variant="outline" onClick={() => setRemovingId(undefined)}>
                  Keep scanning this folder
                </Button>
              </>
            ) : (
              <Button
                data-focusable
                variant="outline"
                disabled={busy || scanning}
                onClick={() => setRemovingId(root.id)}
              >
                Remove
              </Button>
            )}
          </div>
        </div>
      ))}
    </div>
  );
}

function LiveScanResults({
  candidates,
  profiles,
  registeredSources,
  statuses,
  registrationConfirmed,
  workspaceRefreshFailed,
  ports,
  onOpenPort,
  busy,
  review,
}: {
  candidates: Pick<SourceRecord, "profile_id" | "path" | "sha256" | "size">[];
  profiles: SourceProfile[];
  registeredSources: SourceRecord[];
  statuses: ReadonlyMap<string, PortStatus>;
  registrationConfirmed: boolean;
  workspaceRefreshFailed: boolean;
  ports: PortDefinition[];
  onOpenPort?: ((portId: string, originKey: string) => void) | undefined;
  busy: boolean;
  review: (candidate: Pick<SourceRecord, "profile_id" | "path">) => void;
}) {
  if (candidates.length === 0) return null;
  return (
    <section className="source-discovery-results" aria-label="Matches found during scan">
      <h3>Matches found so far</h3>
      <p>
        The scan is still running. You can check a match now; Portcove checks its current files
        again before adding it as a source.
      </p>
      {candidates.map((candidate) => (
        <CandidateRow
          candidate={candidate}
          profiles={profiles}
          ports={ports}
          completed={false}
          key={`${candidate.profile_id}:${candidate.path}`}
        >
          <CandidateAction
            candidate={candidate}
            registeredSources={registeredSources}
            statuses={statuses}
            registrationConfirmed={registrationConfirmed}
            workspaceRefreshFailed={workspaceRefreshFailed}
            ports={ports}
            onOpenPort={onOpenPort}
            busy={busy}
            review={() => review(candidate)}
            reviewLabel="Review game files now"
          />
        </CandidateRow>
      ))}
    </section>
  );
}

function useSavedFolderView(
  generation: number,
  active: boolean,
  requestSequence: number | undefined,
) {
  const [roots, setRoots] = useState<GameFileRoot[]>();
  const [snapshot, setSnapshot] = useState<GameFileScanSnapshot | null>();
  const [readConfirmed, setReadConfirmed] = useState(false);
  const [settledRead, setSettledRead] = useState<number>();
  const [readError, setReadError] = useState<string>();
  const requests = useRef(new LatestRequestGeneration());
  const refreshRoots = useCallback(async () => {
    const savedRoots = await desktopApi.gameFileRoots(generation);
    return savedRoots;
  }, [generation]);
  const refresh = useCallback(
    async (shouldReportError?: () => boolean) => {
      const request = requests.current.begin();
      setReadConfirmed(false);
      setSettledRead(undefined);
      setReadError(undefined);
      const [rootResult, snapshotResult] = await Promise.allSettled([
        refreshRoots().then((savedRoots) => {
          if (requests.current.isCurrent(request)) setRoots(savedRoots);
          return savedRoots;
        }),
        desktopApi.gameFileScanSnapshot(generation),
      ]);
      if (requests.current.isCurrent(request)) {
        if (rootResult.status === "fulfilled") setRoots(rootResult.value);
        if (snapshotResult.status === "fulfilled") setSnapshot(snapshotResult.value);
        setSettledRead(requestSequence);
        setReadConfirmed(
          rootResult.status === "fulfilled" && snapshotResult.status === "fulfilled",
        );
      }
      const failure =
        rootResult.status === "rejected"
          ? rootResult
          : snapshotResult.status === "rejected"
            ? snapshotResult
            : undefined;
      if (failure) {
        if (requests.current.isCurrent(request) && shouldReportError?.())
          setReadError(errorText(failure.reason));
        throw failure.reason;
      }
      if (rootResult.status === "rejected") throw rootResult.reason;
      return rootResult.value;
    },
    [generation, refreshRoots, requestSequence],
  );
  useEffect(() => {
    if (!active) return;
    const reads = requests.current;
    let observing = true;
    void Promise.resolve()
      .then(() => {
        if (observing) return refresh(() => observing);
      })
      .catch(() => {});
    return () => {
      // oxlint-disable-next-line react/immutability -- oxc#28401: effect-local binding.
      observing = false;
      reads.begin();
    };
  }, [active, refresh]);
  return {
    roots,
    snapshot,
    setSnapshot,
    readConfirmed: active && readConfirmed,
    settledRead,
    readError,
    refresh,
    refreshRoots,
    retireRead: () => {
      requests.current.begin();
      setReadError(undefined);
    },
    acceptRootPreflight: (savedRoots: GameFileRoot[]) => {
      setRoots(savedRoots);
      setReadConfirmed(false);
    },
  };
}

function useCompletedScanView(
  scanState: GameFileScan,
  { refresh, setSnapshot }: ReturnType<typeof useSavedFolderView>,
) {
  const [viewCompletion, setViewCompletion] = useState(0);
  const completed =
    scanState.receipt?.completion === scanState.completion
      ? scanState.receipt?.snapshot
      : undefined;
  useEffect(() => {
    if (!scanState.completion || scanState.scanning) return;
    let observing = true;
    if (completed) setSnapshot(completed);
    void refresh(() => observing)
      .catch(() => {})
      .finally(() => {
        if (observing) setViewCompletion(scanState.completion);
      });
    return () => {
      observing = false;
    };
  }, [scanState.completion, completed, scanState.scanning, refresh, setSnapshot]);
  return viewCompletion;
}

function useSavedFolderFocus({
  scanning,
  snapshot,
  viewCompletion,
  completion,
  plan,
  busy,
}: {
  scanning: boolean;
  snapshot: GameFileScanSnapshot | null | undefined;
  viewCompletion: GameFileScan["completion"] | undefined;
  completion: GameFileScan["completion"];
  plan: SourceImportPlan | undefined;
  busy: string;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  const focusAfterScan = useRef<{ profile_id: string; path: string } | undefined>(undefined);
  const reviewedCandidate = useRef<{ profile_id: string; path: string } | undefined>(undefined);
  const focusAfterReview = useRef(false);
  const focusToSetup = useRef<true | { trigger: HTMLButtonElement; accepts: () => boolean }>(
    undefined,
  );
  useEffect(() => {
    if (scanning || viewCompletion !== completion || !focusAfterScan.current) return;
    const candidate = focusAfterScan.current;
    focusAfterScan.current = undefined;
    const scope = heading.current?.closest<HTMLElement>("[data-saved-folders-workspace]");
    if (document.activeElement !== document.body || !scope?.getClientRects().length) return;
    const row = [...scope.querySelectorAll<HTMLElement>("[data-completed-candidate]")].find(
      (element) =>
        element.dataset.profileId === candidate.profile_id &&
        element.dataset.path === candidate.path,
    );
    (
      row?.querySelector<HTMLButtonElement>("[data-candidate-review]:not(:disabled)") ??
      heading.current
    )?.focus();
  }, [scanning, snapshot, viewCompletion, completion]);
  useEffect(() => {
    if (!plan || busy) return;
    const scope = heading.current?.closest<HTMLElement>("[data-saved-folders-workspace]");
    if (!scope?.getClientRects().length) return;
    scope
      .querySelector<HTMLButtonElement>('[aria-label="Source import review"] button:not(:disabled)')
      ?.focus();
  }, [plan, busy]);
  useEffect(() => {
    if (plan || busy || !focusAfterReview.current) return;
    const scope = heading.current?.closest<HTMLElement>("[data-saved-folders-workspace]");
    if (!scope?.getClientRects().length) return;
    focusAfterReview.current = false;
    const setupFocus = focusToSetup.current;
    focusToSetup.current = undefined;
    if (setupFocus) {
      const retry = setupFocus === true ? undefined : setupFocus;
      const focused = document.activeElement;
      if (retry && (!retry.accepts() || (focused !== retry.trigger && focused !== document.body)))
        return;
      const setup = scope.querySelector<HTMLButtonElement>(
        "[data-source-setup-action]:not(:disabled)",
      );
      if (setup) {
        setup.focus();
        return;
      }
      if (retry?.trigger.isConnected && !retry.trigger.disabled) {
        retry.trigger.focus();
        return;
      }
    }
    const candidate = reviewedCandidate.current;
    const rows = scope.querySelectorAll<HTMLElement>(
      scanning
        ? "[data-live-candidate], [data-preliminary-selection]"
        : "[data-completed-candidate], [data-preliminary-selection]",
    );
    const row = [...rows].find(
      (element) =>
        element.dataset.profileId === candidate?.profile_id &&
        element.dataset.path === candidate?.path,
    );
    (
      row?.querySelector<HTMLButtonElement>("[data-candidate-review]:not(:disabled)") ??
      heading.current
    )?.focus();
  }, [plan, busy, scanning, snapshot]);
  return {
    heading,
    rememberScanCandidate: (candidate: Pick<SourceRecord, "profile_id" | "path">) => {
      focusAfterScan.current = candidate;
    },
    rememberReviewedCandidate: (candidate: Pick<SourceRecord, "profile_id" | "path">) => {
      reviewedCandidate.current = candidate;
    },
    restoreReviewFocus: () => {
      focusAfterReview.current = true;
    },
    focusSetupAfterReview: (retry?: { trigger: HTMLButtonElement; accepts: () => boolean }) => {
      focusAfterReview.current = true;
      focusToSetup.current = retry ?? true;
    },
  };
}

type SavedScanLandingPhase = "checking" | "failed" | "unavailable" | "confirmed";

function SavedScanLanding({
  phase,
  readError,
  heading,
  headingId,
  retry,
  showCurrent,
}: {
  phase: Exclude<SavedScanLandingPhase, "confirmed">;
  readError: string | undefined;
  heading: RefObject<HTMLHeadingElement | null>;
  headingId: string;
  retry: () => void;
  showCurrent: () => void;
}) {
  const { t } = useAppTranslation("gameFiles");
  return (
    <SettingsRow className="col-span-full min-h-0" aria-labelledby={headingId}>
      <h2 id={headingId} ref={heading} tabIndex={-1}>
        {t("savedScan.heading")}
      </h2>
      {phase === "checking" ? (
        <p role="status">{t("savedScan.checking")}</p>
      ) : phase === "failed" ? (
        <>
          <p role="alert">
            {t("savedScan.failed")} {readError}
          </p>
          <Button data-focusable variant="outline" className="justify-self-start" onClick={retry}>
            {t("savedScan.retry")}
          </Button>
        </>
      ) : (
        <>
          <p role="status">{t("savedScan.unavailable")}</p>
          <Button
            data-focusable
            variant="outline"
            className="justify-self-start"
            onClick={showCurrent}
          >
            {t("savedScan.showCurrent")}
          </Button>
        </>
      )}
    </SettingsRow>
  );
}

function useSavedScanLanding(
  generation: number,
  active: boolean,
  headingId: string,
  scanRequest: ScanResultRequest | undefined,
) {
  const [releasedRequest, setReleasedRequest] = useState<number>();
  const requested =
    scanRequest?.expected && scanRequest.sequence !== releasedRequest ? scanRequest : undefined;
  const view = useSavedFolderView(generation, active, requested?.sequence);
  const { snapshot, readConfirmed, settledRead } = view;
  const scanLanding: SavedScanLandingPhase | undefined =
    requested &&
    (settledRead !== requested.sequence
      ? "checking"
      : !readConfirmed
        ? "failed"
        : requested.expected && matchesSavedScanResult(snapshot, requested.expected)
          ? "confirmed"
          : "unavailable");
  const completedHeading = useRef<HTMLHeadingElement>(null);
  const landingHeading = useRef<HTMLHeadingElement>(null);
  const focusCurrentResults = useRef(false);
  useLayoutEffect(() => {
    if (!active) return;
    if (!requested && focusCurrentResults.current) {
      focusCurrentResults.current = false;
      const target = completedHeading.current ?? document.getElementById(headingId);
      if (target) focusAndReveal(target);
      return;
    }
    if (!requested) return;
    const target = scanLanding === "confirmed" ? completedHeading.current : landingHeading.current;
    const focused = document.activeElement;
    if (
      !target ||
      (focused !== document.body &&
        !focused?.matches("main, main h1") &&
        focused !== landingHeading.current)
    )
      return;
    focusAndReveal(target);
  }, [active, requested, scanLanding, headingId]);
  const releaseResult = () => {
    if (requested) setReleasedRequest(requested.sequence);
  };
  const showCurrentResults = () => {
    focusCurrentResults.current = true;
    releaseResult();
  };
  return {
    requested,
    view,
    scanLanding,
    completedHeading,
    landingHeading,
    releaseResult,
    showCurrentResults,
  };
}

function useRetainedSetupReview({
  includeSetupReview,
  scanning,
  readConfirmed,
  snapshot,
  registeredSources,
  generation,
  expected,
  reloadScan,
}: {
  includeSetupReview: boolean;
  scanning: boolean;
  readConfirmed: boolean;
  snapshot: GameFileScanSnapshot | null | undefined;
  registeredSources: SourceRecord[];
  generation: number;
  expected: string | undefined;
  reloadScan: () => void;
}) {
  const retainedScope =
    includeSetupReview &&
    !scanning &&
    readConfirmed &&
    snapshot?.freshness === "inputs_match" &&
    snapshot.matches &&
    registeredSources.length
      ? snapshot.matches
      : undefined;
  const [retainedReview, setRetainedReview] = useState<{
    scope: NonNullable<GameFileScanSnapshot["matches"]>;
    generation: number;
    registrations: SourceRecord[];
    expected: string | undefined;
    matches?: GameFileScanRegisteredMatches;
    error?: string;
  }>();
  useEffect(() => {
    if (!retainedScope) return;
    let active = true;
    const request = {
      scope: retainedScope,
      generation,
      registrations: registeredSources,
      expected,
    };
    void desktopApi
      .gameFileScanRegisteredMatches(retainedScope, generation)
      .then(async (matches) => {
        if (!active) return;
        if (expected && !(await isCurrentSavedScanResult(expected, generation))) {
          if (active) reloadScan();
          return;
        }
        if (active) setRetainedReview({ ...request, matches });
      })
      .catch((error: unknown) => {
        if (active) setRetainedReview({ ...request, error: errorText(error) });
      });
    return () => {
      active = false;
    };
  }, [retainedScope, generation, registeredSources, expected, reloadScan]);
  const currentRetainedReview =
    retainedReview?.scope === retainedScope &&
    retainedReview?.generation === generation &&
    retainedReview?.registrations === registeredSources &&
    retainedReview.expected === expected
      ? retainedReview
      : undefined;
  return { retainedScope, currentRetainedReview };
}

function SavedFolderScanRoute({
  onOpenScan,
  snapshot,
  scanState,
  refreshFolders,
  scanActions,
  liveResults,
  completedScan,
}: {
  onOpenScan: (() => void) | undefined;
  snapshot: GameFileScanSnapshot | null | undefined;
  scanState: GameFileScan;
  refreshFolders: () => ReactNode;
  scanActions: () => ReactNode;
  liveResults: () => ReactNode;
  completedScan: () => ReactNode;
}) {
  const { scanning, operationId, completedBatches } = scanState;
  return onOpenScan ? (
    <div className="flex flex-wrap gap-2">
      {refreshFolders()}
      <Button data-focusable data-open-game-file-scan variant="outline" onClick={onOpenScan}>
        {scanning ? "View active scan" : snapshot ? "View scan results" : "Scan in Add games"}
      </Button>
    </div>
  ) : (
    <>
      {scanActions()}
      {scanning && (
        <p role="status">
          Scanning selected folders…
          {completedBatches &&
            ` ${completedBatches} ${completedBatches === 1 ? "batch" : "batches"} saved.`}
        </p>
      )}
      {operationId && <OperationCancellation operationId={operationId} label="Cancel scan" />}
      {liveResults()}
      {scanState.error && <p role="alert">{scanState.error}</p>}
      {scanState.notice && <p role="status">{scanState.notice}</p>}
      {completedScan()}
    </>
  );
}

function SavedFolderFeedback({
  busy,
  error,
  notice,
}: {
  busy: string;
  error: string | undefined;
  notice: string | undefined;
}) {
  return (
    <>
      {busy && <p role="status">{busy}</p>}
      {error && <p role="alert">{error}</p>}
      {notice && <p role="status">{notice}</p>}
    </>
  );
}

function useSavedFolderBatchReview(
  generation: number,
  heading: RefObject<HTMLHeadingElement | null>,
  accepts: () => boolean,
) {
  const [batchReview, setBatchReview] = useState<{
    portIds: string[];
    origin: HTMLButtonElement;
    owner: HTMLElement;
    generation: number;
  }>();
  const pendingBatchReturn = useRef<
    | {
        review: NonNullable<typeof batchReview>;
        departing: HTMLElement | null;
      }
    | undefined
  >(undefined);
  const currentBatchReview = batchReview?.generation === generation ? batchReview : undefined;
  useLayoutEffect(() => {
    const pending = pendingBatchReturn.current;
    pendingBatchReturn.current = undefined;
    if (!pending || batchReview || pending.review.generation !== generation) return;
    const { review, departing } = pending;
    if (document.activeElement !== document.body && !departing?.contains(document.activeElement))
      return;
    const controls = review.owner.isConnected ? focusableControls(review.owner) : [];
    const target = controls.includes(review.origin)
      ? review.origin
      : (controls[0] ?? heading.current);
    if (
      !target?.isConnected ||
      !navigationScope().contains(target) ||
      target.closest("[inert], [hidden], [aria-hidden=true]") ||
      !target.getClientRects().length ||
      getComputedStyle(target).visibility === "hidden"
    )
      return;
    focusAndReveal(target, { centerBeforeFocus: true });
  }, [batchReview, generation, heading]);
  const startBatchReview = (portIds: string[], origin: HTMLButtonElement, owner: HTMLElement) => {
    pendingBatchReturn.current = undefined;
    setBatchReview({ portIds, origin, owner, generation });
  };
  const cancelBatchReview = (departing: HTMLElement | null) => {
    if (!currentBatchReview || !accepts()) return;
    pendingBatchReturn.current = { review: currentBatchReview, departing };
    setBatchReview(undefined);
  };
  const finishBatchReview = (departing: HTMLElement | null) => {
    if (!accepts()) return;
    const target = heading.current;
    if (
      target?.getClientRects().length &&
      navigationScope().contains(target) &&
      !target.closest("[inert], [hidden], [aria-hidden=true]") &&
      departing?.contains(document.activeElement)
    )
      focusAndReveal(target);
    setBatchReview(undefined);
  };
  return { currentBatchReview, startBatchReview, cancelBatchReview, finishBatchReview };
}

function useSavedFolderActions({
  accepts,
  generation,
  releaseResult,
  scanAfterAdd,
  scanState,
  setPlan,
  view,
}: {
  accepts: () => boolean;
  generation: number;
  releaseResult: () => void;
  scanAfterAdd: boolean;
  scanState: GameFileScan;
  setPlan: (next: SourceImportPlan | undefined) => void;
  view: ReturnType<typeof useSavedFolderView>;
}) {
  const { refresh, refreshRoots, retireRead, acceptRootPreflight } = view;
  const [busy, setBusy] = useState("");
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const [removingId, setRemovingId] = useState<string>();
  const run = (
    label: string,
    task: () => Promise<void>,
    cancellationNotice = "Action cancelled. Refresh folders to confirm the current state.",
  ) => {
    setBusy(label);
    scanState.clearFeedback();
    setError(undefined);
    setNotice(undefined);
    return task()
      .catch((value: unknown) => {
        if (!accepts()) return;
        if (isCancellation(value)) setNotice(cancellationNotice);
        else setError(errorText(value));
      })
      .finally(() => {
        if (!accepts()) return;
        setBusy("");
      });
  };
  const refreshAfterRootChange = async (message: string) => {
    releaseResult();
    setNotice(message);
    try {
      await refresh();
    } catch {
      setNotice(
        `${message} The saved-folder view couldn't refresh. Use Refresh folders to check the current state.`,
      );
    }
  };
  const add = () => {
    const outcome = { saved: false };
    return run("Choosing folder…", async () => {
      const path = await pickGameFileFolder("");
      if (!path || !accepts()) return;
      const currentRoots = await refreshRoots();
      if (!accepts()) return;
      acceptRootPreflight(currentRoots);
      await desktopApi.addGameFileRoot(path, generation);
      if (!accepts()) return;
      outcome.saved = true;
      setPlan(undefined);
      await refreshAfterRootChange("Folder saved.");
    }).then(() => {
      if (outcome.saved && scanAfterAdd && accepts()) void scan();
    });
  };
  const relink = (root: GameFileRoot) =>
    run("Choosing replacement…", async () => {
      const path = await pickGameFileFolder(root.path);
      if (!path || !accepts()) return;
      await desktopApi.relinkGameFileRoot(root.id, path, generation);
      if (!accepts()) return;
      setPlan(undefined);
      await refreshAfterRootChange("Saved folder location updated.");
    });
  const remove = (root: GameFileRoot) =>
    run("Removing folder…", async () => {
      const removed = await desktopApi.removeGameFileRoot(root.id, generation);
      if (!accepts()) return;
      setRemovingId(undefined);
      setPlan(undefined);
      await refreshAfterRootChange(
        removed
          ? "Saved folder removed. The game files were kept."
          : "The folder was already absent from saved folders.",
      );
    });
  const scan = (finishScanId?: string) => {
    releaseResult();
    retireRead();
    setError(undefined);
    setNotice(undefined);
    return scanState.start(refreshRoots, finishScanId);
  };
  return {
    busy,
    error,
    notice,
    setNotice,
    removingId,
    setRemovingId,
    run,
    add,
    relink,
    remove,
    scan,
  };
}

type GameFileLibrariesProps = {
  instanceId?: string;
  active?: boolean;
  generation: number;
  ports: PortDefinition[];
  profiles: SourceProfile[];
  registeredSources?: SourceRecord[];
  statuses?: ReadonlyMap<string, PortStatus>;
  workspaceRefreshFailed?: boolean;
  onAdded?: (() => Promise<unknown>) | undefined;
  onOpenPort?:
    | ((portId: string, originKey: string, destination?: DetailDestination) => void)
    | undefined;
  setupSource?: SourceRecord | undefined;
  setSetupSource?: ((source?: SourceRecord) => void) | undefined;
  /** One intention: choosing a folder also scans the saved folders. */
  scanAfterAdd?: boolean;
  scanRequest?: ScanResultRequest | undefined;
  onOpenScan?: (() => void) | undefined;
};

function useGameFileLibraries({
  instanceId = "game-file-libraries",
  active = true,
  generation,
  ports,
  profiles,
  registeredSources,
  workspaceRefreshFailed = false,
  onAdded,
  onOpenPort,
  setupSource,
  setSetupSource,
  scanAfterAdd = false,
  scanRequest,
  onOpenScan,
}: GameFileLibrariesProps & { registeredSources: SourceRecord[] }) {
  const perform = useOperationPresentation()?.perform;
  const headingId = `${instanceId}-heading`;
  const returnOrigin = `${instanceId}-setup`;
  const openPort = onOpenPort ? (id: string) => onOpenPort(id, returnOrigin) : undefined;
  const readyNoticeSettings = useRef<HTMLDivElement>(null);
  const scanState = useGameFileScanObserver(generation);
  const { scanning } = scanState;
  const landing = useSavedScanLanding(generation, active, headingId, scanRequest);
  const { requested, view, releaseResult } = landing;
  const { snapshot, readConfirmed, refresh } = view;
  // Browsing shows the preview plus any pages the player has loaded.
  const reloadScan = useCallback(() => void refresh(() => true).catch(() => {}), [refresh]);
  const more = useMoreMatches(snapshot, generation, reloadScan, requested?.expected);
  const shownCandidates = [...(snapshot?.report.candidates ?? []), ...more.candidates];
  const shownPreliminary = snapshot
    ? [...(snapshot.report.preliminary_selections ?? []), ...more.preliminary]
    : undefined;
  const retainedReview = useRetainedSetupReview({
    includeSetupReview: !onOpenScan,
    scanning,
    readConfirmed,
    snapshot,
    registeredSources,
    generation,
    expected: requested?.expected,
    reloadScan,
  });
  const reviewCandidates =
    retainedReview.currentRetainedReview?.matches?.candidates ?? shownCandidates;
  const reviewPreliminary =
    retainedReview.currentRetainedReview?.matches?.preliminary_selections ?? shownPreliminary;
  const owner = useRef<number | undefined>(undefined);
  useLayoutEffect(() => {
    owner.current = generation;
    return () => {
      owner.current = undefined;
    };
  }, [generation]);
  const accepts = () => owner.current === generation;
  const viewCompletion = useCompletedScanView(scanState, view);
  const [reviewedPlan, setReviewedPlan] = useState<{
    generation: number;
    plan: SourceImportPlan;
  }>();
  const plan = reviewedPlan?.generation === generation ? reviewedPlan.plan : undefined;
  const setPlan = useCallback(
    (next: SourceImportPlan | undefined) => {
      if (owner.current !== generation) return;
      setReviewedPlan(next ? { generation, plan: next } : undefined);
    },
    [generation],
  );
  const folders = useSavedFolderActions({
    accepts,
    generation,
    releaseResult,
    scanAfterAdd,
    scanState,
    setPlan,
    view,
  });
  const { run, busy, setNotice } = folders;
  const [registeredSource, setRegisteredSource] = useContinuationSource(
    registeredSources,
    setupSource,
    setSetupSource,
  );
  const [refreshConfirmed, setRefreshConfirmed] = useState(true);
  const sourceVisible = Boolean(
    refreshConfirmed &&
    !workspaceRefreshFailed &&
    registeredSource &&
    registeredSources.some((source) => JSON.stringify(source) === JSON.stringify(registeredSource)),
  );
  const focus = useSavedFolderFocus({
    scanning,
    snapshot,
    viewCompletion,
    completion: scanState.completion,
    plan,
    busy,
  });
  const { rememberReviewedCandidate, restoreReviewFocus, focusSetupAfterReview } = focus;
  const batch = useSavedFolderBatchReview(generation, focus.heading, accepts);
  const review = (candidate: Pick<SourceRecord, "profile_id" | "path">) =>
    run(
      "Checking game files…",
      async () => {
        rememberReviewedCandidate(candidate);
        setRegisteredSource(undefined);
        setPlan(undefined);
        const reviewed = await desktopApi.planSourceImport(
          candidate.profile_id,
          candidate.path,
          "use_current_location",
        );
        if (accepts()) setPlan(reviewed);
      },
      "Game-file check cancelled. No location was saved.",
    );
  // Saves reviewed selections as Library entries only. Core acquires, registers,
  // installs and launches nothing; installed games are reported, not duplicated.
  const addToLibrary = (portIds: string[]) =>
    run("Adding to Library…", async () => {
      const requests = portIds.map((portId) => {
        const port = ports.find((candidate) => candidate.id === portId);
        const reviewed = reviewCandidates.filter(
          (candidate) => port?.source_profile === candidate.profile_id,
        );
        return {
          port_id: portId,
          origin: "game_file_discovery" as const,
          sources: reviewed.slice(0, 32).map((candidate) => ({
            profile_id: candidate.profile_id,
            sha256: candidate.sha256,
          })),
        };
      });
      const outcomes = await desktopApi.addGamesToLibrary(requests, generation);
      if (!accepts()) return;
      const added = outcomes.filter((item) => item.outcome === "added").length;
      const existing = outcomes.length - added;
      setNotice(
        `${added} ${added === 1 ? "game" : "games"} added to your Library${existing ? `; ${existing} already there` : ""}. Nothing was installed or changed on disk.`,
      );
      await onAdded?.();
    });
  const apply = () =>
    run(
      "Saving game-file location…",
      async () => {
        if (!plan) return;
        const { result, refreshFailed } = await applyReviewedSourceImport({
          perform,
          plan,
          generation,
          label:
            profiles.find((profile) => profile.id === plan.profile_id)?.label ?? plan.profile_id,
          action: "Save game-file location",
          refresh: onAdded,
        }).catch((value: unknown) => {
          if (sourceImportCancelledWithoutChanges(value)) throw value;
          setPlan(undefined);
          throw new Error(sourceImportApplyError(value));
        });
        if (!accepts() || result === undefined) return;
        if (!result) {
          setNotice(
            "Adding game files was cancelled. Check the current state before trying again.",
          );
          return;
        }
        restoreReviewFocus();
        setPlan(undefined);
        setNotice(refreshFailed ? sourceImportRefreshNotice(result) : sourceImportNotice(result));
        setRefreshConfirmed(!refreshFailed);
        setRegisteredSource(result.registered);
        if (!refreshFailed) focusSetupAfterReview();
      },
      "Adding game files was cancelled. Refresh the workspace to confirm the current state.",
    );
  const retryRefresh = (trigger: HTMLButtonElement) =>
    run("Refreshing library…", async () => {
      try {
        await onAdded?.();
        if (!accepts()) return;
        setRefreshConfirmed(true);
        setNotice("Library view refreshed. The game files were already added.");
        focusSetupAfterReview({ trigger, accepts });
      } catch {
        if (!accepts()) return;
        setNotice(
          "The game files were added, but the view still couldn't refresh. Try again later.",
        );
      }
    });
  const registrationConfirmed = refreshConfirmed && !workspaceRefreshFailed;
  return {
    identity: { headingId, returnOrigin, openPort, readyNoticeSettings },
    scanState,
    landing,
    matches: {
      more,
      reloadScan,
      shownCandidates,
      ...retainedReview,
      reviewCandidates,
      reviewPreliminary,
    },
    folders,
    focus,
    batch,
    registration: {
      plan,
      setPlan,
      registeredSource,
      registrationConfirmed,
      sourceVisible,
      review,
      apply,
      retryRefresh,
    },
    addToLibrary,
  };
}

export function GameFileLibraries(props: GameFileLibrariesProps) {
  const {
    generation,
    ports,
    profiles,
    registeredSources = [],
    statuses = new Map(),
    workspaceRefreshFailed = false,
    onAdded,
    onOpenPort,
    scanAfterAdd = false,
    onOpenScan,
  } = props;
  const {
    identity,
    scanState,
    landing,
    matches,
    folders,
    focus,
    batch,
    registration,
    addToLibrary,
  } = useGameFileLibraries({ ...props, registeredSources });
  const { headingId, returnOrigin, openPort, readyNoticeSettings } = identity;
  const { scanning, candidates: liveCandidates } = scanState;
  const { requested, view, scanLanding, completedHeading, landingHeading, showCurrentResults } =
    landing;
  const { roots, snapshot, readConfirmed, readError, refresh } = view;
  const {
    more,
    reloadScan,
    shownCandidates,
    retainedScope,
    currentRetainedReview,
    reviewCandidates,
    reviewPreliminary,
  } = matches;
  const { busy, error, notice, removingId, setRemovingId, run, add, relink, remove, scan } =
    folders;
  const { heading, rememberScanCandidate, restoreReviewFocus } = focus;
  const { currentBatchReview, startBatchReview, cancelBatchReview, finishBatchReview } = batch;
  const {
    plan,
    setPlan,
    registeredSource,
    registrationConfirmed,
    sourceVisible,
    review,
    apply,
    retryRefresh,
  } = registration;
  const renderHeading = () => (
    <div className="settings-title flex flex-wrap items-center justify-between gap-3">
      <h2 className="m-0 flex items-center gap-2" ref={heading} id={headingId} tabIndex={-1}>
        Folders Portcove scans
      </h2>
      <Button
        data-focusable
        data-settings-control="add-game-file-root"
        variant={scanAfterAdd && !roots?.length ? "primary" : "outline"}
        disabled={Boolean(busy) || scanning || roots === undefined}
        onClick={() => void add()}
      >
        {scanAfterAdd ? "Choose folder to scan" : "Add folder"}
      </Button>
    </div>
  );
  const finishScanId =
    savedScanAction(snapshot, readConfirmed) === "Continue scan"
      ? snapshot?.matches?.scan_id
      : undefined;
  const renderRefreshFolders = () => (
    <Button
      data-focusable
      variant="ghost"
      disabled={Boolean(busy) || scanning}
      onClick={() =>
        void run("Refreshing folders…", async () => {
          await refresh();
        })
      }
    >
      Refresh folders
    </Button>
  );
  const renderScanActions = () => (
    <div className="actions flex flex-wrap gap-2">
      {renderRefreshFolders()}
      <Button
        data-focusable
        variant={scanAfterAdd && roots?.length && !finishScanId ? "primary" : "outline"}
        disabled={Boolean(busy) || scanning || !roots?.length}
        onClick={() => void scan()}
      >
        {savedScanAction(snapshot, readConfirmed)}
      </Button>
      {finishScanId && (
        <Button
          data-focusable
          variant={scanAfterAdd ? "primary" : "outline"}
          disabled={Boolean(busy) || scanning}
          onClick={() => void scan(finishScanId)}
        >
          Finish scanning these folders
        </Button>
      )}
    </div>
  );
  const renderLiveResults = () =>
    scanning && (
      <LiveScanResults
        candidates={liveCandidates}
        profiles={profiles}
        registeredSources={registeredSources}
        statuses={statuses}
        registrationConfirmed={registrationConfirmed}
        workspaceRefreshFailed={workspaceRefreshFailed}
        ports={ports}
        onOpenPort={onOpenPort}
        busy={Boolean(busy)}
        review={(candidate) => void review(candidate)}
      />
    );
  const renderCompletedScan = () => (
    <CompletedScan
      heading={completedHeading}
      snapshot={snapshot}
      more={more}
      readConfirmed={readConfirmed}
      roots={roots}
      ports={ports}
      profiles={profiles}
      registeredSources={registeredSources}
      statuses={statuses}
      registrationConfirmed={registrationConfirmed}
      workspaceRefreshFailed={workspaceRefreshFailed}
      onOpenPort={openPort}
      busy={Boolean(busy)}
      review={(candidate) => void review(candidate)}
    />
  );
  const renderSetupReviews = () => (
    <>
      {retainedScope && !currentRetainedReview && (
        <p role="status">Checking setup choices across all scan results…</p>
      )}
      {currentRetainedReview?.error && (
        <p role="alert">
          Could not check setup choices across all scan results. Refresh folders to try again.{" "}
          {currentRetainedReview.error}
        </p>
      )}
      <GameFileSetupReviews
        ports={ports}
        statuses={statuses}
        candidates={scanning ? liveCandidates : reviewCandidates}
        preliminarySelections={scanning ? [] : reviewPreliminary}
        registeredSources={registeredSources}
        current={
          registrationConfirmed &&
          (scanning ||
            (readConfirmed &&
              snapshot?.freshness === "inputs_match" &&
              (!retainedScope || Boolean(currentRetainedReview?.matches))))
        }
        busy={Boolean(busy) || Boolean(plan)}
        onOpenPort={openPort}
        onAddToLibrary={(portIds) => void addToLibrary(portIds)}
        onReviewInstall={startBatchReview}
        focusFallback={() => heading.current}
      />
    </>
  );
  const renderInstallBatch = () => (
    <InstallBatchPanel
      key={`${generation}:${currentBatchReview?.portIds.join("\n") ?? ""}`}
      generation={generation}
      ports={ports}
      portIds={currentBatchReview?.portIds}
      reviewOrigin={currentBatchReview?.origin}
      onCancelReview={cancelBatchReview}
      onChanged={onAdded}
      onDone={finishBatchReview}
    />
  );
  const renderSourceReview = () => (
    <SourceImportReview
      plan={plan}
      profiles={profiles}
      busy={Boolean(busy)}
      onCancel={() => {
        restoreReviewFocus();
        setPlan(undefined);
      }}
      onApply={apply}
    />
  );
  const renderContinue = () => (
    <ContinueToGame
      registeredSource={registeredSource}
      sourceVisible={sourceVisible}
      busy={Boolean(busy)}
      retryRefresh={onAdded ? (trigger) => void retryRefresh(trigger) : undefined}
      ports={ports}
      onOpenPort={openPort}
    />
  );
  if (scanLanding && scanLanding !== "confirmed")
    return (
      <SavedScanLanding
        phase={scanLanding}
        readError={readError}
        heading={landingHeading}
        headingId={headingId}
        retry={reloadScan}
        showCurrent={showCurrentResults}
      />
    );
  return (
    <SettingsRow
      className="source-health col-span-full min-h-0"
      data-focus-group
      data-saved-folders-workspace
      data-detail-origin={returnOrigin}
      aria-labelledby={headingId}
      tabIndex={-1}
      onFocusCapture={(event) => {
        const row = event.target.closest<HTMLElement>("[data-live-candidate]");
        if (row?.dataset.profileId && row.dataset.path) {
          rememberScanCandidate({ profile_id: row.dataset.profileId, path: row.dataset.path });
        }
      }}
    >
      {renderHeading()}
      <p className="max-w-[65ch] text-pc-muted-foreground">
        Choose folders on this PC, a mounted network share, or a removable drive. Portcove searches
        only saved folders. Searching does not change the game files or save their locations.
      </p>
      <SavedRootRows
        roots={roots}
        busy={Boolean(busy)}
        scanning={scanning}
        removingId={removingId}
        setRemovingId={setRemovingId}
        relink={(root) => void relink(root)}
        remove={(root) => void remove(root)}
        renderSetup={(root) => (
          <FolderSetupChoice
            root={root}
            generation={generation}
            ports={ports}
            candidates={shownCandidates.filter((candidate) =>
              isInsideFolder(candidate.path, root.path),
            )}
            expectedScan={requested?.expected}
            onScanChanged={reloadScan}
            scanKey={snapshot ? `${snapshot.matches?.scan_id ?? ""}:${snapshot.completed_at}` : ""}
            disabled={Boolean(busy) || scanning}
          />
        )}
      />
      <SavedFolderScanRoute
        onOpenScan={onOpenScan}
        snapshot={snapshot}
        scanState={scanState}
        refreshFolders={renderRefreshFolders}
        scanActions={renderScanActions}
        liveResults={renderLiveResults}
        completedScan={renderCompletedScan}
      />
      <SavedFolderFeedback busy={busy} error={error ?? readError} notice={notice} />
      <div ref={readyNoticeSettings} className="border-t border-pc-border pt-4">
        <ReadyNoticesSetting generation={generation} />
      </div>
      <ReadyGameNotices
        generation={generation}
        ports={ports}
        onOpenPort={onOpenPort}
        fallbackFocus={() => {
          const setting = readyNoticeSettings.current;
          return (setting && focusableControls(setting)[0]) || heading.current;
        }}
      />
      {!onOpenScan && (
        <>
          {renderSetupReviews()}
          {renderInstallBatch()}
          {renderSourceReview()}
          {renderContinue()}
        </>
      )}
    </SettingsRow>
  );
}
