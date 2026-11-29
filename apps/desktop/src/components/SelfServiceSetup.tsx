import { readablePendingRecord } from "../features/browsing/download-identity";
import { upstreamUpdatesDestination } from "../features/browsing/upstream-links";
import { Play } from "lucide-react";
import {
  useCallback,
  useContext,
  useId,
  useMemo,
  useRef,
  useState,
  type ComponentProps,
  type ReactNode,
} from "react";
import {
  CurrentGamePlayControl,
  currentGamePlayKey,
} from "../features/app-shell/current-game-play";
import { desktopApi } from "../api";
import { useAppTranslation } from "../localization";
import { listingActionAssessment, type CatalogEntry } from "../features/browsing/catalog-entry";
import {
  presentPortAction,
  useOperationPresentation,
} from "../features/operations/operation-presentation";
import type { Perform } from "../features/operations/use-operation-state";
import { gameIdentityLabel } from "../port-identity";
import type { PortDefinition, PortStatus } from "../types";
import { ExternalLaunchWarnings } from "./AuthoredSetupWarnings";
import { CatalogDownloadControl, PendingSetupActions } from "./CatalogDownload";
import { AuthoredPreparationGuidance, UserSelectedRuntimeControl } from "./ExternalRuntime";
import { ExternalLink } from "./ExternalLink";
import { ManagedRouteChangeControl } from "./ManagedRouteChange";
import { Icon } from "./ui";
import { Button } from "./ui/button";
import { ActionRow, Notice } from "./ui/patterns";

export interface SelfServiceSetupProps {
  entry: CatalogEntry;
  devicePlatform?: PortDefinition["platforms"][number] | undefined;
  libraryRoot?: string | undefined;
  status?: PortStatus | undefined;
  generation: number;
  perform: Perform;
  onChanged: () => void | Promise<unknown>;
  render?: ((slots: { play: ReactNode; setup: ReactNode }) => ReactNode) | undefined;
}

/** Non-owning setup and the explicit review of a separate managed copy. */
export function SelfServiceSetup({
  entry,
  devicePlatform,
  libraryRoot,
  status,
  generation,
  perform,
  onChanged,
  render,
}: SelfServiceSetupProps) {
  const { t } = useAppTranslation("installation");
  const pending = entry.pendingSetup;
  const { setupListing, routeEntry, openGuide } = useSetupListing(entry, generation);
  const [editorOpen, setEditorOpen] = useState(false);
  const editorId = useId();
  const editorHeading = useRef<HTMLHeadingElement>(null);
  const needsRecovery = pending?.state === "attention-required";
  const registered = Boolean(status?.external_runtime);
  const launch = listingActionAssessment(entry.listingStatus, "launch");
  const attach = listingActionAssessment(entry.listingStatus, "attach-existing");
  const operation = presentPortAction(useOperationPresentation(), entry.id, status, "launch");
  const busy = Boolean(operation.busy);
  const canStartSetup = !registered && !pending;
  const showRuntimeEditor =
    registered || ((editorOpen || pending?.state === "downloaded") && !needsRecovery);
  const download = { entry: routeEntry, libraryRoot, generation, busy, perform };
  const showEditor = () => {
    setEditorOpen(true);
    window.requestAnimationFrame(() => editorHeading.current?.focus());
  };
  const playAction = registered ? (
    <SelfServicePlay
      entry={entry}
      status={status}
      generation={generation}
      busy={busy}
      allowed={launch.allowed}
      palette={Boolean(render)}
      perform={perform}
    />
  ) : null;
  const setup = (
    <section
      id="detail-self-service-setup"
      tabIndex={-1}
      className="self-service-setup grid gap-4"
      aria-label={t("selfService.label")}
    >
      {!registered && setupListing?.manual_setup && (
        <section className="grid gap-3" aria-label={t("selfService.upstreamLabel")}>
          <h3>{t("selfService.upstreamHeading")}</h3>
          {/* External ownership is the guidance default for this non-owning route. */}
          <AuthoredPreparationGuidance
            port={entry}
            setup={{ manual_setup: setupListing.manual_setup }}
            openGuide={openGuide}
          />
        </section>
      )}
      {pending && <PendingSetupNotice pending={pending} />}
      {canStartSetup && (
        <div data-detail-download>
          <CatalogDownloadControl autoCheck {...download} />
        </div>
      )}
      <ActionRow>
        {!render && playAction}
        {canStartSetup && (
          <Button
            data-focusable
            data-self-service-continue
            variant="outline"
            disabled={!attach.allowed || busy}
            aria-expanded={editorOpen}
            aria-controls={editorId}
            onClick={showEditor}
          >
            {t("selfService.useExisting")}
          </Button>
        )}
        {!registered && setupListing?.setup_url && (
          <ExternalLink href={setupListing.setup_url} openUrl={openGuide}>
            {t("selfService.setupGuide")}
          </ExternalLink>
        )}
      </ActionRow>
      {pending && (
        <PendingSetupActions
          entry={entry}
          pending={pending}
          generation={generation}
          busy={busy}
          perform={perform}
        />
      )}
      {registered && (
        <RegisteredSetupActions
          entry={entry}
          status={status}
          download={download}
          routeReadbackRequired={operation.managedRouteReadbackRequired}
          launch={launch}
          onChanged={onChanged}
        />
      )}
      {!registered && !needsRecovery && !attach.allowed && (
        <p role="status" className="text-sm">
          {attach.reason}
        </p>
      )}
      {showRuntimeEditor && (
        <div id={editorId} className="grid gap-3 border-t border-pc-border pt-4">
          <h2 ref={editorHeading} tabIndex={-1} className="text-base">
            {t("selfService.launchDetails")}
          </h2>
          <UserSelectedRuntimeControl
            devicePlatform={devicePlatform}
            libraryRoot={libraryRoot}
            port={routeEntry}
            status={status}
            listingStatus={entry.listingStatus}
            generation={generation}
            initialDirectory={pending?.state === "downloaded" ? pending.path : undefined}
            busy={busy}
            onChanged={onChanged}
            openGuide={openGuide}
          />
        </div>
      )}
    </section>
  );
  return render ? render({ play: playAction, setup }) : setup;
}

function useSetupListing(entry: CatalogEntry, generation: number) {
  const pending = entry.pendingSetup;
  const pendingId = pending?.id;
  const openGuide = useCallback(
    (url: string) =>
      pendingId
        ? desktopApi.openPendingSetupResource(entry.id, pendingId, url, generation)
        : desktopApi.openExternalUrl(url),
    [entry.id, generation, pendingId],
  );
  const setupListing = pending
    ? readablePendingRecord(pending)
      ? pending.listing
      : undefined
    : entry.listing;
  // Only this explicitly selected non-owning surface uses listing guidance.
  // Keep the strict definition and the managed detail's retained guide intact.
  const routeEntry = useMemo(
    () => ({
      ...entry,
      presentation: {
        ...entry.presentation,
        manual_setup: setupListing?.manual_setup ?? null,
        manual_preparation: null,
      },
    }),
    [entry, setupListing],
  );
  return { setupListing, routeEntry, openGuide };
}

function SelfServicePlay({
  entry,
  status,
  generation,
  perform,
  allowed,
  busy,
  palette,
}: Pick<SelfServiceSetupProps, "entry" | "status" | "generation" | "perform"> & {
  allowed: boolean;
  busy: boolean;
  palette: boolean;
}) {
  const { t } = useAppTranslation("installation");
  const registerPlay = useContext(CurrentGamePlayControl);
  const paletteTarget =
    palette && allowed && !busy ? currentGamePlayKey(entry.id, generation, status) : undefined;
  const play = () => {
    if (!allowed || busy) return;
    void perform("launch", () => desktopApi.launch(entry.id, "", generation), {
      context: {
        action: "Launch",
        operation: "launch",
        target: { kind: "port", id: entry.id, label: gameIdentityLabel(entry) },
        libraryGeneration: generation,
        exclusionScope: "target",
      },
    });
  };
  return (
    <div className="grid min-w-0 justify-items-start gap-2 wrap-anywhere">
      <ExternalLaunchWarnings portId={entry.id} status={status} />
      <Button
        data-focusable
        variant="primary"
        size="lg"
        data-current-game-play={paletteTarget}
        ref={paletteTarget ? registerPlay : null}
        disabled={!allowed || busy}
        focusableWhenDisabled={allowed && busy}
        aria-busy={allowed && busy}
        onClick={play}
      >
        <Icon glyph={Play} className="fill-current" /> {t("selfService.play")}
      </Button>
    </div>
  );
}

function PendingSetupNotice({ pending }: { pending: NonNullable<CatalogEntry["pendingSetup"]> }) {
  const { t } = useAppTranslation("installation");
  const needsRecovery = pending.state === "attention-required";
  return (
    <Notice intent={needsRecovery ? "warning" : "info"}>
      <div data-slot="notice-body">
        <strong>
          {needsRecovery ? t("selfService.pending.attention") : t("selfService.pending.ready")}
        </strong>
        {needsRecovery ? (
          <>
            <p>{pending.reason || t("selfService.pending.notReady")}</p>
            <p>{t("selfService.pending.review")}</p>
          </>
        ) : (
          <p>{t("selfService.pending.readyBody")}</p>
        )}
        <code className="[overflow-wrap:anywhere]">{pending.path}</code>
      </div>
    </Notice>
  );
}

function RegisteredSetupActions({
  entry,
  status,
  download,
  routeReadbackRequired,
  launch,
  onChanged,
}: Pick<SelfServiceSetupProps, "entry" | "status" | "onChanged"> & {
  download: Pick<
    ComponentProps<typeof CatalogDownloadControl>,
    "entry" | "libraryRoot" | "generation" | "busy" | "perform"
  >;
  routeReadbackRequired: boolean;
  launch: ReturnType<typeof listingActionAssessment>;
}) {
  const { t } = useAppTranslation("installation");
  const registered = status?.external_runtime;
  const managedPort =
    entry.definition?.adapter === "native-portable" ? entry.definition : undefined;
  const canDownloadAnother = registered?.user_selected && !entry.pendingSetup;
  const canReviewManaged =
    canDownloadAnother && managedPort && !status?.active && !routeReadbackRequired;
  const updates =
    entry.listing &&
    upstreamUpdatesDestination(entry.listing.project_url, entry.listing.release_url);
  return (
    <>
      {canReviewManaged && (
        <ActionRow>
          <ManagedRouteChangeControl
            key={JSON.stringify([managedPort.id, download.generation, registered])}
            port={managedPort}
            generation={download.generation}
            busy={download.busy}
            onChanged={onChanged}
          />
        </ActionRow>
      )}
      {canDownloadAnother && (
        <details>
          <summary data-focusable className="disclosure-pad-2 cursor-pointer font-medium">
            {t("selfService.another.summary")}
          </summary>
          <div className="grid gap-3 pt-2">
            <p>{t("selfService.another.body")}</p>
            <CatalogDownloadControl {...download} />
          </div>
        </details>
      )}
      {!launch.allowed && (
        <p role="status" className="text-sm">
          {launch.reason}
        </p>
      )}
      {updates && (
        <div className="grid gap-2 text-sm">
          <p>{t("selfService.registeredNote")}</p>
          <ExternalLink href={updates.url}>
            {updates.releases ? t("selfService.versionsLink") : t("selfService.projectLink")}
          </ExternalLink>
        </div>
      )}
    </>
  );
}
