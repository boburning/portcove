import type { TFunction } from "i18next";
import { useAppTranslation } from "../../localization";
import type { PortListingStatus } from "../../types";
import { listingActionAssessment, type CatalogEntry } from "./catalog-entry";

/** Core's summary of the download hold that applies on this device. */
export type DownloadHold = NonNullable<PortListingStatus["download_hold"]>;

export interface DownloadHoldCopy {
  /** What is held, in the scope Core reported. */
  lead: string;
  /** Why, from the typed reason code; the authored note stays in details. */
  reason: string;
  /** The route that still works. */
  next: string;
}

/** Static keys so extraction keeps every form and a live language change re-renders. */
function lead(t: TFunction<"installation">, extent: DownloadHold["extent"]): string {
  switch (extent) {
    case "listing":
      return t("downloadHold.lead.listing");
    case "platform":
      return t("downloadHold.lead.platform");
    case "reviewed-packages-only":
      return t("downloadHold.lead.reviewedPackagesOnly");
    case "releases":
      return t("downloadHold.lead.releases");
    case "packages":
      return t("downloadHold.lead.packages");
  }
}

function reason(t: TFunction<"installation">, code: DownloadHold["reason"]): string {
  switch (code) {
    case "bundled-game-data":
      return t("downloadHold.reason.bundledGameData");
    case "upstream-owned-route":
      return t("downloadHold.reason.upstreamOwnedRoute");
    case "package-facts-unresolved":
      return t("downloadHold.reason.packageFactsUnresolved");
    case "legacy-rights-review":
      return t("downloadHold.reason.legacyRightsReview");
    case "no-useful-route":
      return t("downloadHold.reason.noUsefulRoute");
    case "upstream-prohibition":
      return t("downloadHold.reason.upstreamProhibition");
    case "safety-evidence-mismatch":
      return t("downloadHold.reason.safetyEvidenceMismatch");
    case "third-party-component-terms":
      return t("downloadHold.reason.thirdPartyComponentTerms");
    case "known-defective-artifact":
      return t("downloadHold.reason.knownDefectiveArtifact");
    case "upstream-transition-unreviewed":
      return t("downloadHold.reason.upstreamTransitionUnreviewed");
    case "legacy-unclassified":
      return t("downloadHold.reason.legacyUnclassified");
  }
}

/**
 * The route the explanation names, from Core facts only: a registered
 * installation stays as it is; otherwise Core's attach-existing assessment,
 * then the listing's own setup guide, then the project's website.
 */
export type DownloadHoldRoute = "registered" | "existing" | "setup-guide" | "project-website";

export function downloadHoldRoute(entry: CatalogEntry): DownloadHoldRoute {
  if (entry.listingStatus?.status.external_runtime) return "registered";
  if (listingActionAssessment(entry.listingStatus, "attach-existing").allowed) return "existing";
  return entry.listing?.setup_url ? "setup-guide" : "project-website";
}

function next(t: TFunction<"installation">, hold: DownloadHold, route: DownloadHoldRoute): string {
  // A registered copy is unaffected by any download hold.
  if (route === "registered") return t("downloadHold.next.registered");
  switch (hold.extent) {
    // Core does not know whether an unheld release or package exists, so
    // these state only the hold's scope.
    case "reviewed-packages-only":
      return t("downloadHold.next.reviewedPackages");
    case "releases":
      return t("downloadHold.next.otherReleases");
    case "packages":
      return t("downloadHold.next.otherPackages");
    case "listing":
    case "platform":
      switch (route) {
        case "existing":
          return t("downloadHold.next.existing");
        case "setup-guide":
          return t("downloadHold.next.setupGuide");
        case "project-website":
          return t("downloadHold.next.projectWebsite");
      }
  }
}

/** Player copy for Core's typed hold; this decides no eligibility of its own. */
export function downloadHoldCopy(
  t: TFunction<"installation">,
  hold: DownloadHold,
  route: DownloadHoldRoute,
): DownloadHoldCopy {
  return {
    lead: lead(t, hold.extent),
    reason: reason(t, hold.reason),
    next: next(t, hold, route),
  };
}

/** The short header status for a hold that withholds the whole offer. */
export function downloadHoldStatus(
  t: TFunction<"installation">,
  hold: DownloadHold,
): string | undefined {
  if (!hold.offer_withheld) return undefined;
  return hold.extent === "platform"
    ? t("downloadHold.status.platform")
    : t("downloadHold.status.listing");
}

/** The authored explanation and tracking issue, as supporting evidence. */
export function DownloadHoldDetails({ hold }: { hold: DownloadHold }) {
  const { t } = useAppTranslation("installation");
  return (
    <details data-download-hold-details>
      <summary data-focusable className="disclosure-pad-2 cursor-pointer font-medium">
        {t("downloadHold.details.summary")}
      </summary>
      <div className="grid gap-2 pt-2 text-sm">
        <p className="[overflow-wrap:anywhere]">{hold.explanation}</p>
        {hold.tracking_issue != null && (
          <p>{t("downloadHold.details.tracking", { issue: hold.tracking_issue })}</p>
        )}
      </div>
    </details>
  );
}

/** The hold explanation in Game files: situation, reason and the route that still works. */
export function DownloadHoldNotice({
  hold,
  route,
}: {
  hold: DownloadHold;
  route: DownloadHoldRoute;
}) {
  const { t } = useAppTranslation("installation");
  const copy = downloadHoldCopy(t, hold, route);
  return (
    <div className="grid gap-2" data-download-hold={hold.extent}>
      <div role="status" className="grid gap-1">
        <strong>{copy.lead}</strong>
        <p>
          {copy.reason} {copy.next}
        </p>
      </div>
      <DownloadHoldDetails hold={hold} />
    </div>
  );
}

/** Picker copy for releases Core marks as held; it decides nothing itself. */
export function useReleaseHoldCopy() {
  const { t } = useAppTranslation("installation");
  return {
    /** The option label of a release that can't be chosen. */
    label: (tag: string) => t("downloadHold.release.unavailable", { tag }),
    /**
     * The picker description when it lists held releases: a lead from the
     * extent, then each distinct reason line. The authored notes stay in
     * Technical details.
     */
    description: (holds: readonly DownloadHold[]) => {
      const [first] = holds;
      if (!first) return undefined;
      const lead =
        first.extent === "reviewed-packages-only"
          ? t("downloadHold.release.lead.reviewedPackagesOnly")
          : t("downloadHold.release.lead.releases");
      const reasons = [...new Set(holds.map((hold) => reason(t, hold.reason)))];
      return [lead, ...reasons].join(" ");
    },
  };
}

/** Distinct holds among listed releases, in list order. */
export function distinctReleaseHolds(
  releases: readonly { hold?: DownloadHold | null | undefined }[],
): DownloadHold[] {
  const holds = new Map<string, DownloadHold>();
  for (const { hold } of releases) {
    if (hold) holds.set(`${hold.reason}\n${hold.explanation}\n${hold.tracking_issue ?? ""}`, hold);
  }
  return [...holds.values()];
}
