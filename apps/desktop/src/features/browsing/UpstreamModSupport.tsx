import { ExternalLink } from "../../components/ExternalLink";
import { useAppTranslation } from "../../localization";
import type { PortListing } from "../../types";

type UpstreamModSupport = NonNullable<PortListing["upstream_mod_support"]>;

/**
 * The upstream project says the port supports mods, and the catalog knows no
 * mod website for it. An explanation with its evidence; it offers no action.
 */
export function UpstreamModSupportNote({ support }: { support: UpstreamModSupport }) {
  const { t, i18n } = useAppTranslation("browsing");
  const checked = new Date(support.observed_at);
  const repository = (
    <ExternalLink href={`https://github.com/${support.repository}`}>
      {support.repository}
    </ExternalLink>
  );
  return (
    <section className="space-y-1" aria-label={t("upstreamModSupport.label")}>
      <p>{t("upstreamModSupport.statement")}</p>
      <p className="text-sm text-pc-muted-foreground">
        {t("upstreamModSupport.evidence", {
          path: support.readme_path,
          line: support.line,
          checked: Number.isFinite(checked.getTime())
            ? checked.toLocaleDateString(i18n.language)
            : support.observed_at,
        })}{" "}
        <bdi>{repository}</bdi>
      </p>
    </section>
  );
}
