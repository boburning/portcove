import { useId, useState } from "react";
import { CheckCircle2, ListFilter, Puzzle, RefreshCw, X } from "lucide-react";
import { Trans } from "react-i18next";
import { useFilterPanel } from "../features/browsing/useFilterPanel";
import { useAppTranslation } from "../localization";
import type { ProviderCatalog, ProviderProjectView } from "../types";
import { ChoiceSelect } from "./ChoiceSelect";
import { CollectionLayoutToggle } from "./CollectionLayoutToggle";
import { ExternalLink } from "./ExternalLink";
import { PortSearch } from "./PortSearch";
import { useProviderArtwork } from "./ProviderArtwork";
import { Icon } from "./ui";
import { Button } from "./ui/button";
import { Checkbox } from "./ui/checkbox";
import { ChipButton } from "./ui/chip";

type Project = ProviderProjectView["project"];
type Sort = "downloads" | "likes" | "ratings" | "updated" | "newest" | "name";
type Installation = "all" | "hide" | "only";
type Layout = "covers" | "rows";
const PAGE_SIZE = 20;

function preference<T extends string>(key: string, values: readonly T[], fallback: T) {
  try {
    const stored = localStorage.getItem(key);
    return values.find((value) => value === stored) ?? fallback;
  } catch {
    return fallback;
  }
}

function savePreference(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // A session still works when the browser cannot store preferences.
  }
}

function metric(project: Project, sort: Sort) {
  if (sort === "updated") return project.updated_at || undefined;
  if (sort === "newest") return project.listing?.created_at ?? undefined;
  if (sort === "name") return undefined;
  return project.listing?.[sort] ?? undefined;
}

function catalogSearchText(value: string) {
  return value
    .toLocaleLowerCase()
    .replace(/[\s_-]+/gu, " ")
    .trim();
}

export function modProjectKey(
  provider: string,
  project: string,
  gameId: string | null | undefined,
) {
  return JSON.stringify([provider, gameId ?? null, project]);
}

function isInstalledProject(installed: ReadonlySet<string> | undefined, project: Project) {
  return (
    installed?.has(modProjectKey(project.provider, project.project_id, project.game_id)) ?? false
  );
}

function matchingProjects({
  projects,
  source,
  query,
  sort,
  installed,
  installation,
  categories,
  language,
}: {
  projects: readonly Project[];
  source: string;
  query: string;
  sort: Sort;
  installed: ReadonlySet<string> | undefined;
  installation: Installation;
  categories: readonly string[];
  language: string | undefined;
}) {
  const term = catalogSearchText(query);
  const matching = projects.filter((project) => {
    if (
      installation !== "all" &&
      isInstalledProject(installed, project) !== (installation === "only")
    )
      return false;
    if (
      categories.length &&
      !categories.some((category) => project.listing?.categories.includes(category))
    )
      return false;
    return (
      !term ||
      [project.name, project.submitter, project.version, project.project_id].some(
        (value) => value != null && catalogSearchText(value).includes(term),
      )
    );
  });
  if (!(source === "gamebanana" && sort === "downloads")) {
    const byName = new Intl.Collator(language, { numeric: true, sensitivity: "base" });
    matching.sort((a, b) => {
      const aMetric = metric(a, sort);
      const bMetric = metric(b, sort);
      if (aMetric !== bMetric) {
        if (aMetric === undefined) return 1;
        if (bMetric === undefined) return -1;
        return bMetric - aMetric;
      }
      return byName.compare(a.name, b.name) || a.project_id.localeCompare(b.project_id);
    });
  }
  return matching;
}

export function ModArtwork({
  project,
  generation,
  active = true,
}: {
  project: Project;
  generation: number;
  active?: boolean;
}) {
  const { image, ref } = useProviderArtwork(
    project.provider,
    project.listing?.artwork,
    generation,
    active,
  );
  return (
    <span ref={ref} className="mod-catalog-art" data-provider={project.provider} aria-hidden="true">
      {image ? (
        <img alt="" src={image} width={530} height={300} />
      ) : (
        <Icon glyph={Puzzle} size="lg" />
      )}
    </span>
  );
}

type ModCatalogAccess =
  | {
      installed: ReadonlySet<string>;
      showProject: (project: Project) => void;
      action: (project: Project) => React.ReactNode;
      openProject?: never;
    }
  | {
      installed?: never;
      showProject?: never;
      action?: never;
      openProject: (project: Project) => Promise<void>;
    };

export function ModProviderCatalog({
  catalog,
  source,
  sources,
  locked,
  loading,
  failed,
  browseUrl,
  setSource,
  refresh,
  installed,
  showProject,
  openProject,
  action,
  providerLabel,
  active,
  generation,
}: {
  catalog?: ProviderCatalog | undefined;
  source: string;
  sources: readonly string[];
  locked: boolean;
  loading: boolean;
  failed: boolean;
  browseUrl?: string | undefined;
  setSource: (source: string) => void;
  refresh: () => void;
  providerLabel: (source: string) => string;
  active: boolean;
  generation: number;
} & ModCatalogAccess) {
  const { t, i18n } = useAppTranslation("gameSettings");
  const [query, setQuery] = useState("");
  const [categoriesBySource, setCategoriesBySource] = useState<Record<string, string[]>>({});
  const categories = categoriesBySource[source] ?? [];
  const setCategories = (values: string[]) => {
    setCategoriesBySource((current) => ({ ...current, [source]: values }));
    setPage(1);
  };
  const [installationPreference, setInstallation] = useState<Installation>(() =>
    preference("portcove.mods.installation", ["all", "hide", "only"], "all"),
  );
  const installation = installed ? installationPreference : "all";
  const [layout, setLayout] = useState<Layout>(() =>
    preference("portcove.mods.layout", ["covers", "rows"], "covers"),
  );
  const sortOptions: Sort[] =
    source === "thunderstore"
      ? ["downloads", "ratings", "updated", "newest", "name"]
      : ["downloads", "likes", "updated", "newest", "name"];
  const sortKey = `portcove.mods.sort.${source}`;
  const [sorts, setSorts] = useState<Record<string, Sort>>({});
  const sort = sorts[source] ?? preference(sortKey, sortOptions, "downloads");
  const [page, setPage] = useState(1);
  const searchId = useId();
  const resultHeading = useId();
  const filterPanel = useFilterPanel();
  const { open, setOpen, panelId, trigger, close } = filterPanel;
  const projects = catalog?.projects ?? [];
  const availableCategories = [
    ...new Set([
      ...categories,
      ...projects.flatMap((project) => project.listing?.categories ?? []),
    ]),
  ].sort((a, b) => a.localeCompare(b, i18n.resolvedLanguage));
  const activeCount = categories.length + Number(installation !== "all");
  const updateInstallation = (next: Installation) => {
    if (!installed) return;
    savePreference("portcove.mods.installation", next);
    setInstallation(next);
    setPage(1);
  };

  const matching = matchingProjects({
    projects,
    source,
    query,
    sort,
    installed,
    installation,
    categories,
    language: i18n.resolvedLanguage,
  });
  const lastPage = Math.max(1, Math.ceil(matching.length / PAGE_SIZE));
  const currentPage = Math.min(lastPage, page);
  const visible = matching.slice((currentPage - 1) * PAGE_SIZE, currentPage * PAGE_SIZE);
  const alternative = sources.find((entry) => entry !== source);
  const checked = catalog ? new Date(catalog.observed_at * 1000) : undefined;
  const switchSource = (next: string) => {
    setPage(1);
    setSource(next);
  };
  const removeChip = (event: React.MouseEvent, remove: () => void) => {
    const focused = document.activeElement === event.currentTarget;
    remove();
    if (focused) trigger.current?.focus();
  };
  return (
    <section className="mod-catalog min-w-0" aria-labelledby={resultHeading}>
      <div className="library-query-tools mb-4">
        <search
          className="browse-toolbar flex flex-wrap items-center gap-2"
          data-active-mod-search={active ? "" : undefined}
        >
          <PortSearch
            id={searchId}
            searchLabel={t("mods.workspace.search")}
            placeholder={t("mods.workspace.search")}
            query={query}
            setQuery={(next) => {
              setQuery(next);
              setPage(1);
            }}
          />
          <Button
            ref={trigger}
            type="button"
            data-focusable
            variant="outline"
            size="sm"
            aria-expanded={open}
            aria-controls={panelId}
            onClick={() => (open ? close() : setOpen(true))}
          >
            <ListFilter aria-hidden="true" /> {t("mods.workspace.filters")}
            {activeCount > 0 && <span className="catalog-filter-count">({activeCount})</span>}
          </Button>
          <div className="browse-sort w-[13rem] max-w-full min-w-0">
            <ChoiceSelect
              inline
              label={t("mods.workspace.sort")}
              value={sort}
              options={sortOptions.map((value) => ({
                value,
                label: t(`mods.workspace.sorts.${value}`),
              }))}
              onChange={(next) => {
                savePreference(sortKey, next);
                setSorts((current) => ({ ...current, [source]: next }));
                setPage(1);
              }}
            />
          </div>
          <CollectionLayoutToggle
            layout={layout}
            labels={{
              group: t("mods.workspace.view"),
              view: t("mods.workspace.view"),
              covers: t("mods.workspace.covers"),
              rows: t("mods.workspace.rows"),
              rowsName: t("mods.workspace.rows"),
            }}
            onChange={(next) => {
              savePreference("portcove.mods.layout", next);
              setLayout(next);
            }}
          />
        </search>
        {open && (
          <ModCatalogFilters
            availableCategories={availableCategories}
            categories={categories}
            setCategories={setCategories}
            installation={installed ? installation : undefined}
            updateInstallation={updateInstallation}
            filterPanel={filterPanel}
          />
        )}
        <div className="collection-result-summary mod-catalog-summary">
          <span id={resultHeading} role="status">
            {catalog &&
              t(catalog.complete ? "mods.workspace.count" : "mods.workspace.partialCount", {
                count: matching.length,
              })}
            {!catalog && t("mods.workspace.browse")}
          </span>
          <ModCatalogSource
            source={source}
            sources={sources}
            switchSource={switchSource}
            locked={locked}
            providerLabel={providerLabel}
          />
          <ModCatalogActiveFilters
            categories={categories}
            installation={installation}
            setCategories={setCategories}
            updateInstallation={updateInstallation}
            removeChip={removeChip}
          />
          <span className="mod-catalog-refresh">
            {checked && Number.isFinite(checked.getTime()) && (
              <span>
                {t("mods.workspace.checked", {
                  time: new Intl.DateTimeFormat(i18n.resolvedLanguage, {
                    dateStyle: "short",
                    timeStyle: "short",
                  }).format(checked),
                })}
              </span>
            )}
            <Button
              type="button"
              variant="ghost"
              size="sm"
              disabled={locked || loading || !source}
              onClick={refresh}
            >
              <RefreshCw aria-hidden="true" /> {t("mods.workspace.refresh")}
            </Button>
          </span>
        </div>
      </div>
      <ModCatalogNotices
        catalog={catalog}
        emptyPage={visible.length === 0}
        source={source}
        alternative={alternative}
        switchSource={switchSource}
        locked={locked}
        loading={loading}
        failed={failed}
        browseUrl={browseUrl}
        providerLabel={providerLabel}
      />
      <ModCatalogResults
        {...(openProject ? { openProject } : { installed, showProject, action })}
        visible={visible}
        layout={layout}
        sort={sort}
        generation={generation}
        active={active}
        currentPage={currentPage}
        lastPage={lastPage}
        setPage={setPage}
      />
    </section>
  );
}

function ModCatalogSource({
  source,
  sources,
  switchSource,
  locked,
  providerLabel,
}: {
  source: string;
  sources: readonly string[];
  switchSource: (source: string) => void;
  locked: boolean;
  providerLabel: (source: string) => string;
}) {
  const { t } = useAppTranslation("gameSettings");
  return sources.length > 1 ? (
    <div className="mod-catalog-source min-w-0">
      <ChoiceSelect
        inline
        label={t("mods.workspace.source")}
        value={source}
        onChange={switchSource}
        disabled={locked}
        options={[
          ...(source ? [] : [{ value: "", label: t("mods.workspace.chooseSource") }]),
          ...sources.map((value) => ({ value, label: providerLabel(value) })),
        ]}
      />
    </div>
  ) : (
    <span>{t("mods.workspace.oneSource", { provider: providerLabel(source) })}</span>
  );
}

function ModCatalogActiveFilters({
  categories,
  installation,
  setCategories,
  updateInstallation,
  removeChip,
}: {
  categories: string[];
  installation: Installation;
  setCategories: (values: string[]) => void;
  updateInstallation: (next: Installation) => void;
  removeChip: (event: React.MouseEvent, remove: () => void) => void;
}) {
  const { t } = useAppTranslation("gameSettings");
  return (
    <>
      {categories.map((category) => (
        <ChipButton
          key={category}
          size="sm"
          variant="selected"
          aria-label={t("mods.workspace.removeFilter", { filter: category })}
          onClick={(event) =>
            removeChip(event, () =>
              setCategories(categories.filter((existing) => existing !== category)),
            )
          }
        >
          <bdi>{category}</bdi> <X aria-hidden="true" />
        </ChipButton>
      ))}
      {installation !== "all" && (
        <ChipButton
          size="sm"
          variant="selected"
          aria-label={t("mods.workspace.removeFilter", {
            filter: t(`mods.workspace.status.${installation}`),
          })}
          onClick={(event) => removeChip(event, () => updateInstallation("all"))}
        >
          {t(`mods.workspace.status.${installation}`)} <X aria-hidden="true" />
        </ChipButton>
      )}
      {(categories.length > 0 || installation !== "all") && (
        <Button
          variant="ghost"
          size="sm"
          onClick={(event) =>
            removeChip(event, () => {
              setCategories([]);
              updateInstallation("all");
            })
          }
        >
          {t("mods.workspace.clearFilters")}
        </Button>
      )}
    </>
  );
}

function ModCatalogFilters({
  availableCategories,
  categories,
  setCategories,
  installation,
  updateInstallation,
  filterPanel: { panelId, panel, heading, close },
}: {
  availableCategories: string[];
  categories: string[];
  setCategories: (values: string[]) => void;
  installation: Installation | undefined;
  updateInstallation: (next: Installation) => void;
  filterPanel: ReturnType<typeof useFilterPanel>;
}) {
  const { t } = useAppTranslation("gameSettings");
  return (
    <section
      id={panelId}
      ref={panel}
      className="catalog-filter-panel"
      aria-labelledby={`${panelId}-title`}
    >
      <h5 id={`${panelId}-title`} ref={heading} tabIndex={-1}>
        {t("mods.workspace.filters")}
      </h5>
      <div className="flex flex-wrap items-start gap-4">
        <fieldset className="grid max-w-full min-w-0 gap-1">
          <legend>{t("mods.workspace.category")}</legend>
          {availableCategories.length === 0 && <span>{t("mods.workspace.noCategories")}</span>}
          {availableCategories.map((category) => (
            <label key={category} className="mod-filter-choice flex items-center gap-2">
              <Checkbox
                checked={categories.includes(category)}
                onCheckedChange={(checked) =>
                  setCategories(
                    checked === true
                      ? [...categories, category]
                      : categories.filter((existing) => existing !== category),
                  )
                }
              />
              <bdi>{category}</bdi>
            </label>
          ))}
        </fieldset>
        {installation !== undefined && (
          <fieldset className="grid max-w-full min-w-0 gap-1">
            <legend>{t("mods.workspace.installation")}</legend>
            {(["all", "hide", "only"] as const).map((value) => (
              <label key={value} className="mod-filter-choice flex items-center gap-2">
                <input
                  type="radio"
                  name={`${panelId}-installed`}
                  value={value}
                  checked={installation === value}
                  onChange={() => updateInstallation(value)}
                />
                {t(`mods.workspace.status.${value}`)}
              </label>
            ))}
          </fieldset>
        )}
      </div>
      <Button variant="outline" size="sm" onClick={close}>
        {t("mods.workspace.done")}
      </Button>
    </section>
  );
}

function ModCatalogNotices({
  catalog,
  emptyPage,
  source,
  alternative,
  switchSource,
  locked,
  loading,
  failed,
  browseUrl,
  providerLabel,
}: {
  catalog: ProviderCatalog | undefined;
  emptyPage: boolean;
  source: string;
  alternative: string | undefined;
  switchSource: (source: string) => void;
  locked: boolean;
  loading: boolean;
  failed: boolean;
  browseUrl: string | undefined;
  providerLabel: (source: string) => string;
}) {
  const { t } = useAppTranslation("gameSettings");
  return (
    <>
      {catalog?.freshness === "stale" && <p role="status">{t("mods.workspace.cached")}</p>}
      {catalog && !catalog.complete && <p role="status">{t("mods.workspace.partial")}</p>}
      {failed && <p role="alert">{t("mods.workspace.refreshFailed")}</p>}
      {browseUrl && (
        <ExternalLink href={browseUrl}>
          {t("mods.browse.sourcePage", { provider: providerLabel(source) })}
        </ExternalLink>
      )}
      {loading && (
        <p role="status">{t("mods.browse.checking", { provider: providerLabel(source) })}</p>
      )}
      {catalog && !loading && emptyPage && (
        <div className="grid gap-2 text-sm">
          {catalog.complete && catalog.projects.length === 0 ? (
            <>
              <p>{t("mods.workspace.emptySource", { provider: providerLabel(source) })}</p>
              {alternative && (
                <div>
                  <Button
                    variant="outline"
                    disabled={locked}
                    onClick={() => switchSource(alternative)}
                  >
                    {t("mods.workspace.trySource", { provider: providerLabel(alternative) })}
                  </Button>
                </div>
              )}
            </>
          ) : (
            <p>{t(catalog.complete ? "mods.browse.noMatches" : "mods.workspace.noKnownMatches")}</p>
          )}
        </div>
      )}
    </>
  );
}

function ModCatalogResults({
  visible,
  layout,
  sort,
  generation,
  active,
  currentPage,
  lastPage,
  setPage,
  installed,
  openProject,
  showProject,
  action,
}: {
  visible: Project[];
  layout: Layout;
  sort: Sort;
  generation: number;
  active: boolean;
  currentPage: number;
  lastPage: number;
  setPage: (page: number) => void;
} & ModCatalogAccess) {
  const { t } = useAppTranslation("gameSettings");
  return (
    <>
      {layout === "rows" && visible.length > 0 && (
        // Visual column labels; each row already names its own facts.
        <div className="mod-catalog-columns" aria-hidden="true">
          <span>{t("mods.workspace.columnMod")}</span>
          <span>{t(`mods.workspace.columnMetric.${sort}`)}</span>
          {installed && <span>{t("mods.workspace.columnStatus")}</span>}
        </div>
      )}
      <ul className="mod-catalog-results" data-layout={layout}>
        {visible.map((project) => {
          const content = (
            <>
              <ModArtwork project={project} generation={generation} active={active} />
              <span className="mod-catalog-identity">
                <span className="mod-catalog-category">
                  <bdi>{project.listing?.categories[0] ?? t("mods.workspace.uncategorized")}</bdi>
                </span>
                <strong>
                  <bdi>{project.name}</bdi>
                </strong>
                {project.submitter && (
                  <span className="mod-catalog-credit">
                    <Trans
                      t={t}
                      i18nKey="mods.browse.submittedBy"
                      components={{ name: <bdi>{project.submitter}</bdi> }}
                    />
                  </span>
                )}
              </span>
            </>
          );
          return (
            <li
              className="mod-catalog-item"
              key={modProjectKey(project.provider, project.project_id, project.game_id)}
            >
              {openProject ? (
                <ExternalLink
                  href={project.profile_url}
                  className="mod-catalog-project"
                  openUrl={() => openProject(project)}
                >
                  {content}
                </ExternalLink>
              ) : (
                <button
                  type="button"
                  className="mod-catalog-project"
                  aria-label={project.name}
                  onClick={() => showProject(project)}
                >
                  {content}
                </button>
              )}
              <span className="mod-catalog-metric">
                <ModMetric project={project} sort={sort} />
              </span>
              {installed && (
                <span className="mod-catalog-status">
                  {isInstalledProject(installed, project) && (
                    <span className="mod-catalog-installed">
                      <Icon glyph={CheckCircle2} size="sm" />
                      {t("mods.workspace.installed")}
                    </span>
                  )}
                </span>
              )}
              {action && <span className="mod-catalog-action">{action(project)}</span>}
            </li>
          );
        })}
      </ul>
      {lastPage > 1 && (
        <nav aria-label={t("mods.workspace.pages")} className="flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            disabled={currentPage <= 1}
            onClick={() => setPage(currentPage - 1)}
          >
            {t("mods.browse.previous")}
          </Button>
          <span>{t("mods.workspace.page", { page: currentPage, total: lastPage })}</span>
          <Button
            variant="outline"
            disabled={currentPage >= lastPage}
            onClick={() => setPage(currentPage + 1)}
          >
            {t("mods.browse.next")}
          </Button>
        </nav>
      )}
    </>
  );
}

function ModMetric({ project, sort }: { project: Project; sort: Sort }) {
  const { t, i18n } = useAppTranslation("gameSettings");
  const value = metric(project, sort);
  if (value === undefined || sort === "name") return <bdi>{project.version ?? "—"}</bdi>;
  if (sort === "updated" || sort === "newest") {
    const date = new Date(value * 1000);
    return Number.isFinite(date.getTime()) ? (
      new Intl.DateTimeFormat(i18n.resolvedLanguage, { dateStyle: "medium" }).format(date)
    ) : (
      <bdi>{project.version ?? "—"}</bdi>
    );
  }
  const values = {
    count: value,
    value: new Intl.NumberFormat(i18n.resolvedLanguage).format(value),
  };
  switch (sort) {
    case "downloads":
      return t("mods.workspace.metrics.downloads", values);
    case "likes":
      return t("mods.workspace.metrics.likes", values);
    case "ratings":
      return t("mods.workspace.metrics.ratings", values);
  }
}
