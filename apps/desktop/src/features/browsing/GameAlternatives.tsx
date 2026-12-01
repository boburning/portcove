import { useId, useLayoutEffect, useRef } from "react";
import { Trans } from "react-i18next";
import { useAppTranslation } from "../../localization";
import { Button } from "../../components/ui/button";
import { useDetailPendingChanges } from "../../components/detail-pending-changes";
import { ChoiceSelect } from "../../components/ChoiceSelect";
import { gameProjectLabel } from "../../port-identity";
import { platformLabel } from "../../view-model";
import type { PortStatus } from "../../types";
import type { Organization } from "../organization/OrganizationControls";
import { availablePlatforms } from "./catalog-entry";
import { gameInstallationRows, type GameInstallationRow } from "./game-installations";
import type { CatalogEntry } from "./catalog-entry";
import { ImplementationChoice, ownsChoiceFocus } from "./ImplementationChoice";
import { originalGame } from "./original-game";
import { ProjectStarsBadge } from "./ProjectStars";

export function ImplementationFacts({
  port,
  status,
}: {
  port: CatalogEntry;
  status?: PortStatus | undefined;
}) {
  const { t } = useAppTranslation("browsing");
  const editions = originalGame(port)?.source_editions ?? [];
  // Catalog requirement labels; an all-empty list falls back like before.
  const requirements = port.presentation?.source_requirements
    ?.map((requirement) => requirement.label)
    .join("; ");
  return (
    <div className="grid gap-1 text-xs text-pc-muted-foreground">
      <p>{port.summary}</p>
      {/* Lists, requirement labels, edition titles and versions are exact values. */}
      <p>
        {availablePlatforms(port).length ? (
          <Trans
            t={t}
            i18nKey="alternatives.runsOn"
            components={{
              platforms: <>{availablePlatforms(port).map(platformLabel).join(", ")}</>,
            }}
          />
        ) : (
          t("alternatives.runsOnUnknown")
        )}
      </p>
      <p>
        {requirements ? (
          <Trans
            t={t}
            i18nKey="alternatives.originalFiles"
            components={{ files: <bdi>{requirements}</bdi> }}
          />
        ) : (
          t("alternatives.originalFilesUnknown")
        )}
      </p>
      {editions.length > 0 && (
        <p>
          <Trans
            t={t}
            i18nKey="alternatives.sourceEditions"
            components={{
              editions: <bdi>{editions.map((edition) => edition.title).join("; ")}</bdi>,
            }}
          />
        </p>
      )}
      <p>
        {status?.active ? (
          <Trans
            t={t}
            i18nKey="alternatives.managed"
            components={{ version: <bdi>{status.active.version}</bdi> }}
          />
        ) : status?.external_runtime ? (
          <Trans
            t={t}
            i18nKey="alternatives.external"
            components={{ version: <bdi>{status.external_runtime.version}</bdi> }}
          />
        ) : status ? (
          t("alternatives.notInstalled")
        ) : (
          t("alternatives.stateUnavailable")
        )}
      </p>
    </div>
  );
}

// Held options stay focusable so their explanation is reachable by keyboard.
const heldStyle =
  "aria-disabled:pointer-events-none aria-disabled:border-pc-border aria-disabled:bg-pc-surface-muted aria-disabled:text-pc-muted-foreground aria-disabled:opacity-70 aria-disabled:shadow-none";

/** Focused detail-shell control; every alternative retains its own setup and action owner. */
export function GameAlternatives({
  port,
  ports,
  statuses,
  organization,
  onSelect,
}: {
  port: CatalogEntry;
  ports: readonly CatalogEntry[];
  statuses: ReadonlyMap<string, PortStatus>;
  organization: Organization;
  onSelect: (portId: string, originKey?: string) => void;
}) {
  const { t } = useAppTranslation("browsing");
  const root = useRef<HTMLDetailsElement>(null);
  // Viewing another port remounts this page's editors and would discard their changes.
  const pendingChanges = useDetailPendingChanges();
  const pendingNotice = useId();
  // A preferred-option commit settles later; read the pending count at that time.
  const latestPending = useRef(pendingChanges);
  useLayoutEffect(() => {
    latestPending.current = pendingChanges;
  }, [pendingChanges]);
  const binding = JSON.stringify([port.id, ports.map((entry) => entry.id)]);
  const current = useRef<string | undefined>(binding);
  useLayoutEffect(() => {
    current.current = binding;
    return () => {
      current.current = undefined;
    };
  }, [binding]);
  if (ports.length < 2) return null;
  const rows = gameInstallationRows({
    viewing: port.id,
    ports,
    statuses,
    preferredPortId: preferredPortFor(port, organization),
  });
  const viewing = rows.find((row) => row.viewing);
  return (
    <div className="game-installations grid min-w-0 gap-2 text-sm">
      <div className="game-installations-choice">
        <ChoiceSelect
          label={t("installations.label")}
          value={port.id}
          options={rows.map((row) => ({ value: row.portId, label: optionLabel(t, row) }))}
          disabled={pendingChanges > 0}
          description={
            pendingChanges > 0
              ? t("alternatives.pendingChanges", { count: pendingChanges })
              : undefined
          }
          onChange={(portId) => {
            if (portId !== port.id && !latestPending.current) onSelect(portId);
          }}
        />
        {viewing && <InstallationLocation row={viewing} />}
      </div>
      <details ref={root} className="min-w-0 text-sm">
        <summary data-focusable className="disclosure-pad-2 cursor-pointer">
          {t("alternatives.heading", { total: ports.length })}
        </summary>
        <p className="mb-2 text-xs text-pc-muted-foreground">{t("alternatives.independence")}</p>
        {pendingChanges > 0 && (
          <p id={pendingNotice} className="mb-2 text-xs text-pc-warning-foreground">
            {t("alternatives.pendingChanges", { count: pendingChanges })}
          </p>
        )}
        <div className="grid gap-3">
          {ports.map((candidate) => (
            <div
              key={candidate.id}
              className="grid gap-2 rounded-pc-md border border-pc-border p-3"
            >
              <strong>
                {candidate.id === port.id ? (
                  <Trans
                    t={t}
                    i18nKey="alternatives.viewing"
                    components={{
                      name: <bdi>{gameProjectLabel(candidate) || candidate.name}</bdi>,
                    }}
                  />
                ) : (
                  <bdi>{gameProjectLabel(candidate) || candidate.name}</bdi>
                )}
              </strong>
              <ProjectStarsBadge port={candidate} />
              <ImplementationFacts port={candidate} status={statuses.get(candidate.id)} />
              <ImplementationChoice
                port={candidate}
                organization={organization}
                onSelected={(trigger) => {
                  if (
                    !latestPending.current &&
                    current.current === binding &&
                    ownsChoiceFocus(trigger, root.current)
                  )
                    onSelect(candidate.id, `detail:alternative:${candidate.id}`);
                }}
              />
              <Button
                variant="ghost"
                size="sm"
                data-focusable
                data-detail-origin={`detail:alternative:${candidate.id}`}
                disabled={pendingChanges > 0 && candidate.id !== port.id}
                focusableWhenDisabled
                className={heldStyle}
                aria-describedby={
                  pendingChanges > 0 && candidate.id !== port.id ? pendingNotice : undefined
                }
                onClick={() => onSelect(candidate.id, `detail:alternative:${candidate.id}`)}
              >
                <Trans
                  t={t}
                  i18nKey="alternatives.view"
                  components={{ name: <bdi>{gameProjectLabel(candidate) || candidate.name}</bdi> }}
                />
              </Button>
            </div>
          ))}
        </div>
      </details>
    </div>
  );
}

function preferredPortFor(port: CatalogEntry, organization: Organization | undefined) {
  const game = originalGame(port);
  return game ? organization?.snapshot?.preferred_port_by_game?.[game.id] : undefined;
}

// Option text is a plain string, so exact values are isolated from the sentence's direction.
const isolate = (value: string) => `\u2068${value}\u2069`;

function optionLabel(
  t: ReturnType<typeof useAppTranslation<"browsing">>["t"],
  row: GameInstallationRow,
) {
  const name = isolate(row.label);
  const { ownership } = row;
  const state =
    ownership.kind === "managed"
      ? t("installations.option.managed", { name, version: isolate(ownership.version) })
      : ownership.kind === "external"
        ? t("installations.option.external", { name, version: isolate(ownership.version) })
        : ownership.kind === "downloaded-setup"
          ? t("installations.option.downloadedSetup", { name })
          : ownership.kind === "not-installed"
            ? t("installations.option.notInstalled", { name })
            : t("installations.option.unknown", { name });
  return row.preferred ? t("installations.option.preferred", { option: state }) : state;
}

/** Where the viewed option's copy is; the header already states who maintains it. */
function InstallationLocation({ row }: { row: GameInstallationRow }) {
  const { t } = useAppTranslation("browsing");
  const { ownership } = row;
  if (!("path" in ownership)) return null;
  return (
    <p className="game-installations-location text-xs wrap-anywhere text-pc-muted-foreground">
      <Trans
        t={t}
        i18nKey="installations.location"
        components={{ path: <bdi dir="ltr">{ownership.path}</bdi> }}
      />
    </p>
  );
}
