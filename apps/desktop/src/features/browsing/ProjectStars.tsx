import { ExternalLink } from "../../components/ExternalLink";
import { useAppTranslation } from "../../localization";
import type { CatalogEntry } from "./catalog-entry";
import { projectStars } from "./project-stars";

/** Detail fact row: exact count, attributed repository link and freshness. */
export function ProjectStarsFacts({ port }: { port: CatalogEntry }) {
  const { t, i18n } = useAppTranslation("browsing");
  const stars = projectStars(port);
  if (!stars) return null;
  const repository = <ExternalLink href={stars.url}>{stars.repository}</ExternalLink>;
  let description: string;
  if (!("count" in stars))
    description = t(stars.state === "held" ? "projectStars.held" : "projectStars.unavailable");
  else {
    const values = {
      count: stars.count,
      formatted: stars.count.toLocaleString(i18n.language),
      checked: stars.observedAt.toLocaleDateString(i18n.language),
    };
    description =
      stars.state === "stale"
        ? t("projectStars.stale", values)
        : stars.refreshFailed
          ? t("projectStars.retained", values)
          : t("projectStars.current", values);
  }
  return (
    <div>
      <dt>{t("projectStars.label")}</dt>
      <dd>
        {description} <bdi>{repository}</bdi>
      </dd>
    </div>
  );
}

/** Compact count beside one attributed implementation; never a game-wide total. */
export function ProjectStarsBadge({ port }: { port: CatalogEntry }) {
  const { t, i18n } = useAppTranslation("browsing");
  const stars = projectStars(port);
  if (!stars || !("count" in stars)) return null;
  const compact = new Intl.NumberFormat(i18n.language, {
    notation: "compact",
    maximumFractionDigits: 1,
  }).format(stars.count);
  const label = t(stars.state === "stale" ? "projectStars.badgeStale" : "projectStars.badge", {
    count: stars.count,
    formatted: stars.count.toLocaleString(i18n.language),
    repository: stars.repository,
  });
  return (
    <span className="text-xs text-pc-muted-foreground" role="img" aria-label={label} title={label}>
      <span aria-hidden="true">★ {compact}</span>
    </span>
  );
}
