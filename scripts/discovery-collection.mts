import {
  FrameworkForkPaginationChanged,
  frameworkForkNetworks,
  frameworkForkRequest,
  parseFrameworkForkPage,
} from "./discovery-framework-forks.mts";
import path from "node:path";
import { GitHubApiError } from "./github-operation.mts";
import { errorMessage, isRecord } from "./runtime-values.mts";
import { observationHash } from "./upstream-observer.mts";
import type { DiscoveryBudget } from "./discovery-budget.mts";
import { advanceDiscovery } from "./discovery-checkpoint.mts";
import type { DiscoveryCheckpoint } from "./discovery-checkpoint.mts";
import {
  collectDiscoverySources,
  resolveDiscoveryDefaultRevision,
  resolveDiscoveryRevision,
  repoName,
} from "./daily-discovery-sources.mts";
import type { CollectedSource, SourceContext } from "./daily-discovery-sources.mts";
import {
  acceptBackfillPage,
  nextBackfillPage,
  passBackfillFamily,
  skipBackfillWindow,
  acceptLeadPage,
  advanceLeadFamily,
  leadSearchFamilyCount,
  leadPageSize,
  LeadSearchChanged,
  linkExternalHints,
  nextLeadPage,
  observedLeadReleases,
  pendingLeads,
  resolveExternalHint,
  restartLeadSlice,
  retainLeadResults,
  selectLeadReleaseChecks,
  leadPathConflicts,
} from "./discovery-leads.mts";
import type { ExternalResolution, LeadState } from "./discovery-leads.mts";
import type { ParsedExternalList } from "./discovery-external-lists.mts";
import {
  bindExternalListSource,
  externalHintSummary,
  externalLeadLists,
  externalListDue,
  externalListValidators,
  expectedListBytes,
  markExternalListUnchanged,
  responseValidator,
  applyExternalInventoryItem,
  applyExternalInventoryItemFailure,
  completeExternalInventory,
  dueExternalInventoryItems,
  externalInventoryCurrent,
  inventoryItemKey,
  externalInventoryDue,
  markExternalInventoryUnchanged,
  parseExternalInventoryItem,
  parseFlathubCategoryPage,
  parseUnbakedInventory,
  recordExternalInventory,
  leadPaths,
  mergeExternalList,
  parseExternalList,
  recordExternalListFailure,
  selectExternalResolutions,
} from "./discovery-external-lists.mts";

/**
 * Deterministic source collection shared by the interactive discovery session and
 * the unattended maintenance worker. It reads approved sources through the bounded
 * transport and records leads, hints and source checkpoints; it never writes to
 * GitHub, the catalog or the Roadmap. Canonical ownership is optional input: when a
 * host cannot read the Roadmap inventory it reports overlap as unknown instead of
 * blocking collection.
 */
export interface DiscoveryCollectionHost {
  leads: LeadState;
  checkpoint: DiscoveryCheckpoint;
  readonly budget: DiscoveryBudget;
  readonly source: SourceContext;
  readonly runDir: string;
  readonly journal: {
    started_at: string;
    notes: unknown[];
    sources: CollectedSource[];
    collection_done: boolean;
    coverage: string;
  };
  externalCollectionAttempted: boolean;
  leadCollectionAttempted: boolean;
  leadFamilies: Set<string>;
  deferredLeadFamilies: Set<string>;
  leadPages: number;
  searches: number;
  /** Durably records leads, checkpoint and notes before the next external read. */
  persist(): void;
  save(name: string, value: unknown): void;
  /** Upstream URLs already owned by canonical issues (lowercase). */
  knownLeadUrls(): Set<string>;
  /** Normalized external-hint keys already covered by canonical issues or catalog lineage. */
  externalCovered(): Set<string>;
  leadSummary(): { external: ReturnType<typeof externalHintSummary> | null };
  /**
   * Unattended collection does no in-run research or delivery. It holds back no
   * capacity for them and applies no per-run counts: it continues fairly until
   * provider quota, time or bytes run out, and resumes from there next run.
   */
  readonly unattended?: boolean;
}

/** Capacity held back after an operation for in-run research and delivery. */
const researchReserve = (host: DiscoveryCollectionHost, interactive: number) =>
  host.unattended ? { requests: 1, bytes: 0 } : { requests: interactive, bytes: 1024 * 1024 };

const object = (v: unknown): Record<string, unknown> => {
  if (!isRecord(v)) throw new Error("Expected structured discovery message");
  return v;
};

/** Curated community lists add lead hints only. Each due list is read once per run
 * and a bounded number of uncovered GitHub hints is bound to primary repository IDs.
 */
/**
 * Every YAML file directly in one directory of a repository at an exact revision:
 * one listing read, then one bounded raw read per file at that revision.
 */
async function readRevisionDirectory(
  host: DiscoveryCollectionHost,
  repository: string,
  revision: string,
  directory: string,
  cap: number,
) {
  const listing = await host.source.sdk.request({
    method: "GET",
    url: new URL(
      `repos/${repository}/contents/${directory}?ref=${revision}`,
      "https://api.github.com/",
    ).href,
  });
  if (!Array.isArray(listing.data)) throw new Error("External source directory unavailable");
  const files: Record<string, string> = {};
  for (const raw of listing.data as unknown[]) {
    const entry = object(raw);
    if (entry.type !== "file" || typeof entry.name !== "string") continue;
    if (!/^[A-Za-z0-9_-]+\.ya?ml$/u.test(entry.name)) continue;
    // Each file is one more request: keep the research reserve intact, and stop
    // as a budget boundary (the list stays due) rather than eating into it.
    const reserve = researchReserve(host, 22);
    const left = host.budget.remaining();
    if (left.requests <= reserve.requests || left.bytes < cap + reserve.bytes)
      throw new GitHubApiError(
        "budget_exhausted",
        "External source directory does not fit the remaining run budget",
      );
    const response = await host.source.http.request(
      "GET",
      `https://raw.githubusercontent.com/${repository}/${revision}/${directory}/${entry.name}`,
      undefined,
      false,
      cap,
    );
    if (response.status !== 200)
      throw new Error(`External source file returned HTTP ${String(response.status)}`);
    files[entry.name] = response.text;
  }
  if (!Object.keys(files).length) throw new Error("External source directory has no files");
  return files;
}

/** The run's budget ended a directory listing; nothing partial is recorded. */
class InventoryDeferred extends Error {}
/**
 * Lists one repository directory at its current default revision. The
 * repository's provider ID is pinned on the first read and must match later.
 * An unchanged revision keeps the retained listing; a new one is listed in
 * full (subdirectories to the configured depth) before it replaces it, so a
 * listing the budget cut short records nothing.
 */
async function readDirectoryInventory(
  host: DiscoveryCollectionHost,
  id: string,
  directory: { repository: string; path: string; depth: number; files: RegExp },
  fits: () => boolean,
) {
  const at = host.journal.started_at;
  const retained = host.leads.external?.inventories?.[id];
  const resolved = await resolveDiscoveryRevision(
    host.source,
    directory.repository,
    retained?.repository_id,
  );
  if (retained && retained.revision === resolved.revision) {
    host.leads = {
      ...host.leads,
      external: markExternalInventoryUnchanged(host.leads.external!, id, at),
    };
    return;
  }
  const rows: { slug: string; fingerprint: string; public_code: boolean }[] = [];
  let skipped = 0;
  const list = async (path: string, depth: number) => {
    if (!fits()) throw new InventoryDeferred();
    const listing = await host.source.sdk.request({
      method: "GET",
      url: new URL(
        `repos/${directory.repository}/contents/${path}?ref=${resolved.revision}`,
        "https://api.github.com/",
      ).href,
    });
    if (!Array.isArray(listing.data)) throw new Error("External source directory unavailable");
    for (const raw of listing.data as unknown[]) {
      const entry = object(raw);
      if (typeof entry.path !== "string" || typeof entry.sha !== "string") continue;
      if (entry.type === "dir" && depth > 1) await list(entry.path, depth - 1);
      else if (entry.type === "file" && directory.files.test(entry.path)) {
        // A path outside the item key form is counted, never allowed to fail
        // the whole listing.
        if (inventoryItemKey.test(entry.path) && !entry.path.split("/").includes(".."))
          rows.push({ slug: entry.path, fingerprint: entry.sha, public_code: true });
        else skipped++;
      }
    }
  };
  await list(directory.path, directory.depth);
  if (!rows.length) throw new Error("External source directory has no definitions");
  if (skipped)
    host.journal.notes.push({
      phase: "external-inventory",
      source: id,
      status: "partial",
      skipped_paths: skipped,
      resume: "Definitions with unsupported file names are not read",
    });
  host.leads = {
    ...host.leads,
    external: recordExternalInventory(
      host.leads.external,
      id,
      rows.sort((a, b) => a.slug.localeCompare(b.slug)),
      at,
      observationHash(rows),
      { revision: resolved.revision, repository_id: resolved.id },
    ),
  };
}
/**
 * Reads a paged JSON inventory (Flathub's category) in full before replacing
 * the retained one; a listing the budget cut short records nothing.
 */
async function readPagedInventory(
  host: DiscoveryCollectionHost,
  id: string,
  url: string,
  cap: number,
  fits: (bytes?: number) => boolean,
) {
  const rows: ReturnType<typeof parseFlathubCategoryPage>["rows"] = [];
  const pages: string[] = [];
  for (let page = 1; ; page++) {
    if (!fits(cap)) throw new InventoryDeferred();
    const pageUrl = `${url}?page=${page}&per_page=250`;
    const response = await host.source.http.request("GET", pageUrl, undefined, false, cap);
    if (response.status !== 200)
      throw new Error(`External inventory page returned HTTP ${String(response.status)}`);
    const parsed = parseFlathubCategoryPage(response.text);
    if (parsed.page !== page) throw new Error("External inventory page out of order");
    rows.push(...parsed.rows);
    pages.push(response.text);
    if (page >= parsed.totalPages) break;
  }
  if (!rows.length) throw new Error("External inventory has no items");
  if (new Set(rows.map((row) => row.slug)).size !== rows.length)
    throw new Error("External inventory repeats an item across pages");
  host.leads = {
    ...host.leads,
    external: recordExternalInventory(
      host.leads.external,
      id,
      rows.sort((a, b) => a.slug.localeCompare(b.slug)),
      host.journal.started_at,
      observationHash(pages),
    ),
  };
}
/** Records between durable saves while an inventory baseline reads item records. */
const inventorySaveEvery = 25;
/**
 * One inventory baseline step: the inventory on its refresh interval (a
 * conditional read), then every due item record while the run's budget
 * allows. Each record's findings merge as it is read and are saved in
 * batches, so an interrupted run resumes from the next due item. The list's
 * complete clock moves only once no item is due. Returns false at a budget or
 * provider boundary, which ends list collection for this run.
 */
async function collectExternalInventory(
  host: DiscoveryCollectionHost,
  list: (typeof externalLeadLists)[number],
) {
  const { id, cap } = list;
  // Item records are small; they are admitted and capped by their own size.
  const itemCap = "item_cap" in list ? list.item_cap : cap;
  const directory =
    "inventory_directory" in list && "revision_repository" in list
      ? {
          repository: list.revision_repository,
          path: list.inventory_directory,
          depth: list.inventory_depth,
          files: new RegExp(list.inventory_files, "u"),
        }
      : undefined;
  const url = directory
    ? `https://github.com/${directory.repository}/tree/HEAD/${directory.path}`
    : "url" in list
      ? list.url
      : "";
  const at = host.journal.started_at;
  const note = (status: string, extra: Record<string, unknown>) =>
    host.journal.notes.push({ phase: "external-inventory", source: id, status, ...extra });
  // As for list reads: a read that fails once the run's time is spent says
  // nothing about the source.
  const boundary = (error: unknown) =>
    host.budget.remaining().milliseconds <= 0 ||
    (error instanceof GitHubApiError &&
      [
        "budget_exhausted",
        "rate_limited",
        "quota_unknown",
        "quota_stale",
        "deadline_exceeded",
        "cancelled",
      ].includes(error.code));
  const fits = (bytes = itemCap) => {
    const reserve = researchReserve(host, 22);
    const left = host.budget.remaining();
    return left.requests > reserve.requests && left.bytes >= bytes + reserve.bytes;
  };
  try {
    if (externalInventoryDue(host.leads.external, id, at)) {
      if (!fits(directory ? itemCap : expectedListBytes(host.leads.external, id))) {
        note("deferred", { resume: "Read the inventory on a later admitted run" });
        return false;
      }
      if (directory) await readDirectoryInventory(host, id, directory, fits);
      else if (list.format === "flathub-games") await readPagedInventory(host, id, url, cap, fits);
      else {
        const etag = host.leads.external?.inventories?.[id]?.etag;
        const response = await host.source.http.request(
          "GET",
          url,
          undefined,
          false,
          cap,
          etag ? { conditional: { etag } } : {},
        );
        host.save(`external-inventory-${id}`, {
          url,
          status: response.status,
          headers: response.headers,
          text: response.text,
        });
        if (response.status === 304 && etag && response.requests === 1)
          host.leads = {
            ...host.leads,
            external: markExternalInventoryUnchanged(host.leads.external!, id, at),
          };
        else {
          if (response.status !== 200)
            throw new Error(`External inventory returned HTTP ${String(response.status)}`);
          host.leads = {
            ...host.leads,
            external: recordExternalInventory(
              host.leads.external,
              id,
              parseUnbakedInventory(response.text),
              at,
              observationHash(response.text),
              {
                etag:
                  response.requests === 1 ? responseValidator(response.headers.etag) : undefined,
              },
            ),
          };
        }
      }
      host.persist();
    }
  } catch (error) {
    if (error instanceof InventoryDeferred) {
      note("deferred", { resume: "List the repository directory on a later admitted run" });
      host.persist();
      return false;
    }
    if (boundary(error)) {
      host.persist();
      return false;
    }
    host.leads = {
      ...host.leads,
      external: recordExternalListFailure(host.leads.external, id, at, errorMessage(error)),
    };
    note("partial", {
      evidence: url,
      error: errorMessage(error),
      resume: "Retained items, hints and the last complete clock are unchanged",
    });
    host.persist();
    return true;
  }
  const inventory = host.leads.external?.inventories?.[id];
  if (!inventory) return true;
  // One working copy takes a batch of records in place; each save links the
  // batch's hints to leads and persists it.
  let working = structuredClone(host.leads.external!);
  let unsaved = 0;
  const save = () => {
    host.leads = linkExternalHints({ ...host.leads, external: working }, at);
    working = structuredClone(host.leads.external!);
    unsaved = 0;
    host.persist();
  };
  for (const slug of dueExternalInventoryItems(host.leads.external, id, at)) {
    if (!fits()) {
      note("deferred", { next: slug, resume: "Read the remaining item records on a later run" });
      save();
      return false;
    }
    // A repository file is read at the exact revision its listing described.
    const recordUrl = directory
      ? `https://raw.githubusercontent.com/${directory.repository}/${inventory.revision}/${slug}`
      : list.format === "flathub-games"
        ? `https://flathub.org/api/v2/appstream/${slug}`
        : `https://unbaked.games/api/games/${slug}.json`;
    try {
      const response = await host.source.http.request("GET", recordUrl, undefined, false, itemCap);
      if (response.status !== 200)
        throw new Error(`External inventory record returned HTTP ${String(response.status)}`);
      host.save(`external-inventory-${id}-${observationHash(slug).slice(0, 16)}`, {
        url: recordUrl,
        text: response.text,
      });
      applyExternalInventoryItem(
        working,
        id,
        slug,
        parseExternalInventoryItem(id, response.text, slug),
        at,
      );
    } catch (error) {
      if (boundary(error)) {
        save();
        return false;
      }
      applyExternalInventoryItemFailure(working, id, slug, at);
      note("partial", {
        evidence: recordUrl,
        error: errorMessage(error),
        resume: "Retry this record after a day",
      });
    }
    if (++unsaved >= inventorySaveEvery) save();
  }
  save();
  // Complete only when every item has a record for its current row: an item
  // waiting out a failed read keeps the list incomplete.
  if (
    !dueExternalInventoryItems(host.leads.external, id, at).length &&
    externalInventoryCurrent(host.leads.external, id)
  ) {
    host.leads = {
      ...host.leads,
      external: completeExternalInventory(host.leads.external!, id, at, url),
    };
    host.persist();
  }
  return true;
}

/**
 * Requests to hold back before a complete read of open issues, 50 per page:
 * the last read's pages with a quarter's headroom, or a first-read estimate.
 * The read itself is bounded by the list's byte cap.
 */
function issueReadReserve(host: DiscoveryCollectionHost, id: string) {
  const last = host.leads.external?.lists[id]?.requests;
  return Math.ceil((last ?? 81) * 1.25);
}
/** Issue body lines the `[Port]` issue parser reads; nothing else is kept. */
const issueEvidenceLine = /^<!--\s*portcove-[a-z-]+:.*-->$|GitHub repository ID:/iu;
const issueApiHeaders = {
  accept: "application/vnd.github+json",
  "X-GitHub-Api-Version": "2022-11-28",
};
/**
 * Reads every open issue of one repository through the GitHub API, oldest
 * first, 50 per page. Pages are numbered, so an issue that closes during the
 * read shifts later issues back: a still-open issue could be missed and the
 * closed one kept. After the pages, one read of issues closed since the read
 * began proves membership was stable. An unstable read is repeated once; if
 * that is unstable too, or any page is missing, the read throws and the
 * retained list and its completion clock stay as they were.
 */
async function readOpenIssues(host: DiscoveryCollectionHost, repository: string, cap: number) {
  // What the budget charged for the read: the size that admits the next one.
  const charged = () => host.budget.usage.bytes + host.budget.usage.accounting_bytes;
  let requests = 0;
  // The complete cost of the last attempt: its pages, the closed-items check
  // and their accounting. A repeat starts only if both budgets still hold it.
  let attemptRequests = 0;
  let attemptBytes = 0;
  let largest = 0;
  for (let attempt = 1; attempt <= 2; attempt++) {
    if (attempt > 1) {
      const left = host.budget.remaining();
      if (left.requests < attemptRequests || left.bytes < attemptBytes * 1.25) break;
    }
    const startRequests = requests;
    const startCharged = charged();
    const issues = new Map<number, Record<string, unknown>>();
    let began: number | undefined;
    let bytes = 0;
    for (let page = 1; ; page++) {
      const response = await host.source.sdk.request({
        method: "GET",
        url: `https://api.github.com/repos/${repository}/issues`,
        headers: issueApiHeaders,
        state: "open",
        sort: "created",
        direction: "asc",
        // Fifty keeps each page well inside the client's per-response limit.
        per_page: 50,
        page,
      });
      requests++;
      // The provider's clock, a minute early, bounds the stability check.
      const headers: unknown = response.headers;
      const date = isRecord(headers) ? headers.date : undefined;
      const served = typeof date === "string" ? Date.parse(date) : Number.NaN;
      began ??= (Number.isFinite(served) ? served : Date.now()) - 60_000;
      const rows: unknown = response.data;
      if (!Array.isArray(rows)) throw new Error("Open issue page is not a list");
      bytes += Buffer.byteLength(JSON.stringify(rows));
      if (bytes > cap) throw new Error("Open issues exceed the list cap");
      for (const row of rows as unknown[]) {
        if (!isRecord(row) || !Number.isSafeInteger(row.number) || !isRecord(row.user))
          throw new Error("Malformed open issue");
        if (row.pull_request !== undefined) continue;
        issues.set(Number(row.number), {
          number: row.number,
          title: typeof row.title === "string" ? row.title : "",
          author: row.user.login,
          author_type: row.user.type,
          author_association: row.author_association,
          body: (typeof row.body === "string" ? row.body : "")
            .split(/\r?\n/u)
            .map((line) => line.trim())
            .filter((line) => issueEvidenceLine.test(line))
            .join("\n"),
        });
      }
      if (rows.length < 50) break;
    }
    const closed = await host.source.sdk.request({
      method: "GET",
      url: `https://api.github.com/repos/${repository}/issues`,
      headers: issueApiHeaders,
      state: "closed",
      since: new Date(began ?? Date.now()).toISOString(),
      sort: "updated",
      direction: "desc",
      per_page: 100,
    });
    requests++;
    const changed: unknown = closed.data;
    if (!Array.isArray(changed)) throw new Error("Closed issue page is not a list");
    // Pull requests hold page slots too, so any item closed during the read
    // could have shifted the pages.
    const stable =
      changed.length < 100 &&
      !(changed as unknown[]).some(
        (row) =>
          !isRecord(row) ||
          !(typeof row.closed_at === "string" && Date.parse(row.closed_at) < (began ?? 0)),
      );
    attemptRequests = requests - startRequests;
    attemptBytes = Math.max(bytes, charged() - startCharged);
    largest = Math.max(largest, attemptBytes);
    if (stable)
      return {
        issues: [...issues.values()].sort((a, b) => Number(a.number) - Number(b.number)),
        // One complete attempt is what the next read is expected to cost.
        bytes: largest,
        requests: attemptRequests,
      };
  }
  throw new Error("Open issues changed during the read; membership is unproven");
}
/** Records search rows refused because another retained lead ID holds their path. */
function noteLeadPathConflicts(host: DiscoveryCollectionHost, name: string, rows: unknown) {
  const conflicts = leadPathConflicts(host.leads, rows);
  if (conflicts.length)
    host.journal.notes.push({
      phase: "lead-search",
      status: "identity-conflict",
      evidence: path.join(host.runDir, `${name}.json`),
      conflicts,
      resume: "The retained lead keeps its path until its own ID is observed again",
    });
}
export async function collectExternalLeadLists(host: DiscoveryCollectionHost) {
  if (host.externalCollectionAttempted) return host.leadSummary().external;
  host.externalCollectionAttempted = true;
  const at = host.journal.started_at;
  // Provider-wide refusals stop this run. Only a typed GitHub answer about one
  // repository path is recorded on that hint; anything unclassified stops too.
  const providerWide = (error: unknown) =>
    !(error instanceof GitHubApiError) ||
    error.status === 401 ||
    (error.status ?? 0) >= 500 ||
    // Without an HTTP answer (DNS, TLS or another network failure) GitHub said
    // nothing about this path; only refusals and malformed answers are per-hint.
    (error.status === null &&
      !["redirect_refused", "invalid_response", "response_limit"].includes(error.code)) ||
    [
      "budget_exhausted",
      "rate_limited",
      "deadline_exceeded",
      "cancelled",
      "credential_unavailable",
      "invalid_configuration",
      "request_refused",
      "quota_unknown",
      "quota_stale",
      "retry_exhausted",
    ].includes(error.code);
  let listsStopped = false;
  for (const list of externalLeadLists) {
    // Inventory baselines run after every list and hint resolution.
    if ("inventory" in list) continue;
    if (!externalListDue(host.leads.external, list.id, at)) continue;
    const left = host.budget.remaining();
    // One list read may follow up to four redirects; keep the research reserve after them.
    if (
      left.requests <
        researchReserve(host, 22).requests +
          ("revision_repository" in list ? 3 : 0) +
          ("issue_repository" in list ? issueReadReserve(host, list.id) : 0) ||
      left.bytes < expectedListBytes(host.leads.external, list.id) + researchReserve(host, 22).bytes
    ) {
      host.journal.notes.push({
        phase: "external-list",
        source: list.id,
        status: "deferred",
        resume: "Read this list on a later admitted run; retained hints are unchanged",
      });
      continue;
    }
    const name = `external-list-${list.id}`;
    try {
      let sourceUrl: string;
      let revision: string | undefined;
      let parsed: ParsedExternalList;
      let responseText: string;
      let read: Parameters<typeof mergeExternalList>[5] = {};
      if ("issue_repository" in list) {
        // Every open issue, oldest first, so issues opened during the read
        // append instead of shifting earlier pages. Only the fields the parser
        // judges are kept; the complete read replaces the retained one.
        sourceUrl = `https://api.github.com/repos/${list.issue_repository}/issues?state=open&sort=created&direction=asc`;
        const issues = await readOpenIssues(host, list.issue_repository, list.cap);
        responseText = JSON.stringify({ issues: issues.issues });
        host.save(name, { url: sourceUrl, text: responseText });
        // An issue whose upstream is already listed needs no hint.
        const covered = host.externalCovered();
        const all = parseExternalList(list.id, responseText);
        parsed = { ...all, entries: all.entries.filter(({ key }) => !covered.has(key)) };
        // The transferred bytes, which admit the next read.
        read = { bytes: issues.bytes, requests: issues.requests };
      } else if ("revision_directory" in list) {
        // A directory of files at one exact revision. The repository identity is
        // pinned on the first complete read and must match on every later read.
        const pinned = host.leads.external?.lists[list.id]?.source?.repository_id;
        const resolved = await resolveDiscoveryRevision(
          host.source,
          list.revision_repository,
          pinned,
        );
        revision = resolved.revision;
        sourceUrl = `https://github.com/${list.revision_repository}/tree/${revision}/${list.revision_directory}`;
        responseText = JSON.stringify({
          files: await readRevisionDirectory(
            host,
            list.revision_repository,
            revision,
            list.revision_directory,
            list.cap,
          ),
        });
        host.save(name, { url: sourceUrl, revision, text: responseText });
        parsed = {
          ...parseExternalList(list.id, responseText),
          source: {
            url: sourceUrl,
            revision,
            content_sha256: observationHash(responseText),
            repository_id: resolved.id,
          },
        };
      } else {
        if ("revision_repository" in list) {
          revision = await resolveDiscoveryDefaultRevision(
            host.source,
            list.revision_repository,
            list.repository_id,
          );
          sourceUrl = `https://raw.githubusercontent.com/${list.revision_repository}/${revision}/${list.revision_path}`;
        } else {
          sourceUrl = list.url;
        }
        const conditional = revision
          ? undefined
          : externalListValidators(host.leads.external, list.id);
        const response = await host.source.http.request(
          "GET",
          sourceUrl,
          undefined,
          false,
          list.cap,
          conditional ? { conditional } : {},
        );
        host.save(name, { url: sourceUrl, revision, ...response });
        // A 304 describes the retained copy only for the URL that was asked
        // conditionally; after a redirect it is not trusted.
        if (response.status === 304 && conditional && response.requests === 1) {
          // Unchanged since the retained read: its entries and hints stand.
          host.leads = {
            ...host.leads,
            external: markExternalListUnchanged(host.leads.external, list.id, at, response.bytes),
          };
          host.persist();
          continue;
        }
        if (response.status !== 200)
          throw new Error(`External list returned HTTP ${String(response.status)}`);
        responseText = response.text;
        // Validators belong to the URL that answered; keep them only when the
        // configured URL answered directly.
        const direct = response.requests === 1;
        read = {
          bytes: response.bytes,
          etag: direct ? responseValidator(response.headers.etag) : undefined,
          last_modified: direct ? responseValidator(response.headers["last-modified"]) : undefined,
        };
        parsed = parseExternalList(list.id, response.text);
        if (revision) parsed = bindExternalListSource(parsed, response.text, sourceUrl, revision);
      }
      if (
        "reviewed_revision" in list &&
        revision !== list.reviewed_revision &&
        !host.leads.external?.lists[list.id]
      ) {
        const baselineUrl = `https://raw.githubusercontent.com/${list.revision_repository}/${list.reviewed_revision}/${list.revision_path}`;
        const baseline = await host.source.http.request(
          "GET",
          baselineUrl,
          undefined,
          false,
          list.cap,
        );
        host.save(`${name}-reviewed-baseline`, { url: baselineUrl, ...baseline });
        if (baseline.status !== 200)
          throw new Error(
            "Reviewed external source baseline unavailable; retain canonical overlap as unknown",
          );
        const baselineParsed = bindExternalListSource(
          parseExternalList(list.id, baseline.text),
          baseline.text,
          baselineUrl,
          list.reviewed_revision,
        );
        host.leads = {
          ...host.leads,
          // Just before the head read, so entries only the baseline names are
          // retained as leads but not as the list's current membership.
          external: mergeExternalList(
            host.leads.external,
            list.id,
            baselineParsed,
            new Date(Date.parse(at) - 1).toISOString(),
            path.join(host.runDir, `${name}-reviewed-baseline.json`),
          ),
        };
      }
      host.leads = linkExternalHints(
        {
          ...host.leads,
          external: mergeExternalList(
            host.leads.external,
            list.id,
            parsed,
            at,
            path.join(host.runDir, `${name}.json`),
            read,
          ),
        },
        at,
      );
    } catch (error) {
      // A list-specific failure waits before its next read; a budget or provider
      // refusal leaves the list due for the next admitted run.
      // The run deadline and cancellation end the whole run; a bounded read that
      // fails once the run's time is spent says nothing about the list either.
      const timeSpent = host.budget.remaining().milliseconds <= 0;
      const budgetRefusal =
        // A worker killed after the run's time is spent throws a plain Error.
        (!(error instanceof GitHubApiError) && timeSpent) ||
        (error instanceof GitHubApiError &&
          ([
            "budget_exhausted",
            "rate_limited",
            "quota_unknown",
            "quota_stale",
            "deadline_exceeded",
            "cancelled",
          ].includes(error.code) ||
            (error.code === "download_failed" && timeSpent)));
      if (!budgetRefusal)
        host.leads = {
          ...host.leads,
          external: recordExternalListFailure(
            host.leads.external,
            list.id,
            at,
            errorMessage(error),
          ),
        };
      host.journal.notes.push({
        phase: "external-list",
        source: list.id,
        status: "partial",
        evidence:
          "revision_repository" in list
            ? `https://github.com/${list.revision_repository}`
            : "issue_repository" in list
              ? `https://github.com/${list.issue_repository}/issues`
              : list.url,
        error: errorMessage(error),
        resume: "Retained hints and the last successful list clock are unchanged",
      });
      if (budgetRefusal) {
        host.persist();
        listsStopped = true;
        break;
      }
    }
    host.persist();
  }
  const picks = host.leads.external
    ? selectExternalResolutions(
        host.leads.external,
        host.externalCovered(),
        leadPaths(Object.values(host.leads.records)),
        at,
        host.unattended ? Number.POSITIVE_INFINITY : undefined,
        host.unattended ? "fair" : "newest",
      )
    : [];
  for (const pick of picks) {
    // Keep the same capacity for two upstream investigations that lead searches keep.
    const reserve = researchReserve(host, 18);
    if (
      host.budget.remaining().requests < reserve.requests ||
      host.budget.remaining().bytes < reserve.bytes
    ) {
      host.journal.notes.push({
        phase: "external-resolution",
        status: "deferred",
        next: pick.repository,
        resume: "Resolve remaining curated-list hints on a later admitted run",
      });
      break;
    }
    const name = `external-resolution-${observationHash(pick.key).slice(0, 16)}`;
    let outcome: ExternalResolution;
    try {
      // Admission failures are budget/quota state, never evidence about this hint.
      await host.budget.admit(1, 1);
    } catch (error) {
      host.journal.notes.push({
        phase: "external-resolution",
        status: "deferred",
        next: pick.repository,
        error: errorMessage(error),
        resume: "Resolve remaining curated-list hints on a later admitted run",
      });
      break;
    }
    try {
      const response = await host.source.sdk.request({
        method: "GET",
        url: new URL(`repos/${repoName(pick.repository)}`, "https://api.github.com/").href,
      });
      host.save(name, response.data);
      outcome = { status: "found", repository: response.data };
    } catch (error) {
      if (providerWide(error)) {
        host.journal.notes.push({
          phase: "external-resolution",
          status: "partial",
          next: pick.repository,
          error: errorMessage(error),
          resume: "Resolve remaining curated-list hints on a later admitted run",
        });
        break;
      }
      const status = error instanceof GitHubApiError ? error.status : undefined;
      outcome =
        error instanceof GitHubApiError && error.code === "redirect_refused"
          ? {
              status: "unavailable",
              reason:
                "GitHub redirected this path (renamed or transferred repository); research its new location manually",
            }
          : status === 404 || status === 410
            ? { status: "unavailable", reason: `Repository metadata returned HTTP ${status}` }
            : status === 451 || status === 403
              ? {
                  status: "unavailable",
                  reason: `Repository access is blocked (HTTP ${status})`,
                }
              : {
                  status: "failed",
                  reason: `Repository metadata read failed: ${errorMessage(error).slice(0, 200)}`,
                };
    }
    try {
      host.leads = resolveExternalHint(
        host.leads,
        pick.key,
        outcome,
        at,
        path.join(host.runDir, `${name}.json`),
      );
    } catch (error) {
      // Malformed provider metadata: record a short retry so this hint cannot block others.
      host.leads = resolveExternalHint(
        host.leads,
        pick.key,
        { status: "failed", reason: `Malformed repository metadata: ${errorMessage(error)}` },
        at,
        path.join(host.runDir, `${name}.json`),
      );
    }
    host.persist();
  }
  // A resumable inventory baseline takes what remains; hints it creates are
  // resolved on the next pass or run.
  // Inventory baselines are bulk work for unattended collection; interactive
  // runners take their results from the shared store.
  if (host.unattended && !listsStopped && host.budget.remaining().milliseconds > 0)
    for (const list of externalLeadLists)
      if ("inventory" in list && !(await collectExternalInventory(host, list))) break;
  host.persist();
  return host.leadSummary().external;
}

/** Bounded lead-search families with fixed windows, overlap and continuation. */
export async function searchLeadFamilies(host: DiscoveryCollectionHost) {
  if (host.leadCollectionAttempted) return host.leadSummary();
  host.leadCollectionAttempted = true;
  host.leadFamilies ??= new Set();
  host.deferredLeadFamilies ??= new Set();
  // A full idle rotation terminates even when every family is current, capped or
  // deferred. Successful pages reset it; request/time/byte admission bounds work.
  let idleTurns = 0;
  while (idleTurns < leadSearchFamilyCount) {
    idleTurns++;
    const plan = nextLeadPage(host.leads, host.journal.started_at);
    if (host.deferredLeadFamilies.has(plan.family)) {
      host.leads.next_family = advanceLeadFamily(host.leads.next_family);
      continue;
    }
    if (plan.current) {
      host.leadFamilies.add(plan.family);
      host.leads.next_family = advanceLeadFamily(host.leads.next_family);
      continue;
    }
    if (plan.capped) {
      host.leadFamilies.add(plan.family);
      host.journal.notes.push({
        phase: "lead-search",
        status: "capped",
        ...plan,
        resume:
          "Narrow this capped time slice before a fresh bounded search; no complete coverage claim",
      });
      host.leads.next_family = advanceLeadFamily(host.leads.next_family);
      host.persist();
      continue;
    }
    // Leave bounded capacity for two upstream investigations as well as the existing delivery reserve.
    const reserve = researchReserve(host, 17);
    if (
      host.budget.remaining().requests < reserve.requests ||
      host.budget.remaining().bytes < reserve.bytes
    ) {
      host.journal.notes.push({
        phase: "lead-search",
        status: "deferred",
        ...plan,
        resume: "Continue this exact query/page on the next admitted run before quiet rotation",
      });
      break;
    }
    await host.budget.admit(1, 1);
    const response = await host.source.sdk.request({
      method: "GET",
      url: new URL(
        `search/repositories?q=${encodeURIComponent(plan.query)}&per_page=${leadPageSize}&page=${plan.page}${plan.sort ? `&sort=${plan.sort}&order=desc` : ""}`,
        "https://api.github.com/",
      ).href,
    });
    const name = `lead-search-${++host.searches}`;
    host.save(name, {
      ...object(response.data),
      query: plan.query,
      sort: plan.sort ?? "best-match",
      order: plan.sort ? "desc" : undefined,
      page: plan.page,
    });
    noteLeadPathConflicts(host, name, object(response.data).items);
    try {
      host.leads = acceptLeadPage(
        host.leads,
        plan,
        response.data,
        host.journal.started_at,
        path.join(host.runDir, `${name}.json`),
      );
    } catch (error) {
      if (!(error instanceof LeadSearchChanged)) throw error;
      // Keep independently validated positive identities, never the refused pagination.
      host.leads = retainLeadResults(
        host.leads,
        object(response.data).items as unknown[],
        host.journal.started_at,
        path.join(host.runDir, `${name}.json`),
        plan.family,
        "refuse",
      );
      host.leads = restartLeadSlice(host.leads, plan, errorMessage(error));
      host.leadFamilies.add(plan.family);
      host.deferredLeadFamilies.add(plan.family);
      host.leads.next_family = advanceLeadFamily(host.leads.next_family);
      host.journal.notes.push({
        phase: "lead-search",
        status: "partial",
        error: errorMessage(error),
        query: plan.query,
        page: plan.page,
        evidence: path.join(host.runDir, `${name}.json`),
        resume:
          "Discard failed pagination and recollect this fixed slice on a later admitted run; no same-run retry",
      });
      host.persist();
      continue;
    }
    host.leadFamilies.add(plan.family);
    host.leadPages++;
    idleTurns = 0;
    host.persist();
  }
  await collectLeadReleaseHints(host);
  host.persist();
  return host.leadSummary();
}

/** Reserve an early share of the existing admitted budget for retained release
 * checks, before an arbitrarily large community list can consume the pass.
 * A later sweep still uses the ordinary remaining budget for newly found leads. */
export async function collectLeadReleaseHints(host: DiscoveryCollectionHost, early = false) {
  const initial = host.budget.remaining();
  const requestShare = Math.max(1, Math.floor(initial.requests / 4));
  const byteShare = initial.bytes / 4;
  const timeShare = initial.milliseconds / 4;
  const initialUsage = host.budget.usage.requests;
  const initialBytes = host.budget.usage.bytes + host.budget.usage.accounting_bytes;
  let attempted = 0;
  let unavailable = 0;
  let malformed = 0;
  for (const lead of selectLeadReleaseChecks(
    host.leads,
    host.knownLeadUrls(),
    host.journal.started_at,
    host.unattended === true,
  )) {
    const reserve = researchReserve(host, 17);
    const left = host.budget.remaining();
    if (
      left.requests < reserve.requests + 1 ||
      left.bytes <= reserve.bytes ||
      left.milliseconds <= 0
    )
      break;
    if (
      early &&
      (host.budget.usage.requests - initialUsage >= requestShare ||
        host.budget.usage.bytes + host.budget.usage.accounting_bytes - initialBytes >= byteShare ||
        initial.milliseconds - left.milliseconds >= timeShare)
    )
      break;
    attempted++;
    let data: unknown;
    try {
      const response = await host.source.sdk.request({
        method: "GET",
        url: new URL(
          `repositories/${lead.id}/releases?per_page=${host.unattended ? 100 : 5}`,
          "https://api.github.com/",
        ).href,
      });
      data = response.data;
    } catch (error) {
      // Path-specific inaccessibility is not evidence of missing packages and
      // must not starve all later leads. Global quota/auth/transport failures
      // still propagate to the existing worker boundary.
      if (!(error instanceof GitHubApiError)) throw error;
      if ([404, 410, 451].includes(error.status ?? 0) || error.code === "redirect_refused") {
        lead.release_probe = { attempted_at: host.journal.started_at, outcome: "unavailable" };
        unavailable++;
      } else if (error.code === "invalid_response" || error.code === "response_limit") {
        lead.release_probe = { attempted_at: host.journal.started_at, outcome: "invalid-response" };
        malformed++;
      } else throw error;
      host.persist();
      continue;
    }
    const name = `lead-release-hint-${lead.id}`;
    host.save(name, data);
    let hints: ReturnType<typeof observedLeadReleases>;
    try {
      hints = observedLeadReleases(data, lead.url);
    } catch {
      lead.release_probe = { attempted_at: host.journal.started_at, outcome: "invalid-response" };
      malformed++;
      host.persist();
      continue;
    }
    lead.release_hint = {
      ...hints,
      observed_at: host.journal.started_at,
      evidence: path.join(host.runDir, `${name}.json`),
    };
    delete lead.release_probe;
    host.persist();
  }
  if (unavailable || malformed) {
    host.journal.notes.push({
      phase: "lead-release-hints",
      status: "partial",
      unavailable,
      malformed,
      resume:
        "Keep the last successful release observation; retry inaccessible or malformed paths in a later run.",
    });
    host.persist();
  }
  return { attempted, unavailable, malformed };
}

/**
 * Historical backfill and repair sweeps (unattended only), after forward
 * searches and release rechecks, until every family is done for this run or a
 * physical budget stops it. Each page commits through the same persistence.
 */
async function backfillLeadFamilies(host: DiscoveryCollectionHost) {
  const deferred = new Set<string>();
  let idle = 0;
  while (idle < leadSearchFamilyCount) {
    const plan = nextBackfillPage(host.leads, host.journal.started_at);
    if (!plan || deferred.has(plan.family)) {
      host.leads = passBackfillFamily(host.leads);
      idle++;
      continue;
    }
    if (plan.capped) {
      host.leads = skipBackfillWindow(
        host.leads,
        plan,
        "Narrower windows still exceed the provider's result ceiling; no complete coverage claim",
        false,
        host.journal.started_at,
      );
      host.journal.notes.push({
        phase: "backfill",
        status: "capped",
        family: plan.family,
        query: plan.query,
      });
      host.persist();
      continue;
    }
    const reserve = researchReserve(host, 17);
    if (
      host.budget.remaining().requests < reserve.requests ||
      host.budget.remaining().bytes < reserve.bytes
    )
      // A budget boundary: the exact window resumes on the next admitted pass.
      break;
    await host.budget.admit(1, 1);
    const response = await host.source.sdk.request({
      method: "GET",
      url: new URL(
        `search/repositories?q=${encodeURIComponent(plan.query)}&per_page=${leadPageSize}&page=${plan.page}${plan.sort ? `&sort=${plan.sort}&order=desc` : ""}`,
        "https://api.github.com/",
      ).href,
    });
    const name = `backfill-search-${++host.searches}`;
    host.save(name, { ...object(response.data), query: plan.query, page: plan.page });
    noteLeadPathConflicts(host, name, object(response.data).items);
    try {
      host.leads = acceptBackfillPage(
        host.leads,
        plan,
        response.data,
        host.journal.started_at,
        path.join(host.runDir, `${name}.json`),
      );
    } catch (error) {
      // A page whose membership moved, or that the provider marked incomplete, says
      // nothing about coverage: keep its validated identities and recollect later.
      const incomplete = /Incomplete or malformed lead search page/u.test(errorMessage(error));
      if (!(error instanceof LeadSearchChanged) && !incomplete) throw error;
      const items: unknown = object(response.data).items;
      if (Array.isArray(items))
        host.leads = retainLeadResults(
          host.leads,
          items,
          host.journal.started_at,
          path.join(host.runDir, `${name}.json`),
          plan.family,
          "refuse",
        );
      host.leads = skipBackfillWindow(
        host.leads,
        plan,
        errorMessage(error),
        true,
        host.journal.started_at,
      );
      host.journal.notes.push({
        phase: "backfill",
        status: "partial",
        family: plan.family,
        query: plan.query,
        error: errorMessage(error),
        resume: "Recollect this backfill window on a later run",
      });
      deferred.add(plan.family);
    }
    idle = 0;
    host.persist();
  }
}

/** One collection pass: curated lists, lead searches, then reviewed source collectors. */
/** Give reviewed fork networks one page per unattended opportunity after release watches. */
export async function collectFrameworkForkPage(host: DiscoveryCollectionHost) {
  const now = host.journal.started_at;
  const progress = (host.leads.framework_forks ??= {});
  const sweepInterval = 7 * 86400000;
  const network = [...frameworkForkNetworks]
    .filter(({ key, repositoryId }) => {
      const previous = progress[key];
      return (
        previous?.repository_id !== repositoryId ||
        !previous.completed_at ||
        Date.parse(now) - Date.parse(previous.completed_at) >= sweepInterval
      );
    })
    .sort((a, b) => (progress[a.key]?.turn ?? 0) - (progress[b.key]?.turn ?? 0))[0];
  if (!network || host.budget.remaining().requests < 1) return;

  const prior = progress[network.key];
  const turn = 1 + Math.max(0, ...Object.values(progress).map((entry) => entry.turn));
  const conflicts = { ...(prior?.repository_id === network.repositoryId ? prior.conflicts : {}) };
  const continuing =
    prior?.repository_id === network.repositoryId &&
    prior.next_page &&
    prior.advanced_at &&
    Date.parse(now) - Date.parse(prior.advanced_at) < 2 * sweepInterval
      ? prior
      : undefined;
  progress[network.key] = {
    repository_id: network.repositoryId,
    turn,
    conflicts,
    next_page: continuing?.next_page ?? null,
    seen: continuing?.seen ?? [],
    ...(continuing?.advanced_at ? { advanced_at: continuing.advanced_at } : {}),
    attempted_at: now,
  };
  host.persist();

  try {
    const response = await host.source.sdk.request({
      method: "GET",
      url: new URL(
        frameworkForkRequest(network.repositoryId, continuing?.next_page ?? 1),
        "https://api.github.com/",
      ).href,
    });
    const page = parseFrameworkForkPage(network, response, continuing);
    const retainedPaths = new Map(
      Object.values(host.leads.records).map((lead) => [lead.repository.toLowerCase(), lead.id]),
    );
    const eligibleRows = page.rows.filter(({ id, full_name }) => {
      const retainedId = retainedPaths.get(full_name.toLowerCase());
      if (retainedId !== undefined && retainedId !== id) {
        conflicts[String(id)] = { repository: full_name, retained_id: retainedId };
        return false;
      }
      delete conflicts[String(id)];
      return true;
    });
    const name = `framework-forks-${network.key}`;
    host.save(name, {
      repository_id: network.repositoryId,
      rows: page.rows,
      next_page: page.next_page,
      enumerated: page.seen.length,
    });
    const next = retainLeadResults(
      host.leads,
      eligibleRows,
      now,
      path.join(host.runDir, `${name}.json`),
    );
    for (const { id } of eligibleRows) {
      const lead = next.records[String(id)]!;
      lead.framework_forks ??= [];
      if (!lead.framework_forks.includes(network.key)) lead.framework_forks.push(network.key);
    }
    next.framework_forks![network.key] = {
      repository_id: network.repositoryId,
      turn,
      conflicts,
      next_page: page.next_page,
      seen: page.seen,
      attempted_at: now,
      advanced_at: now,
      ...(page.next_page === null ? { completed_at: now } : {}),
    };
    host.leads = next;
    if (page.next_page !== null || Object.keys(conflicts).length > 0) {
      host.journal.notes.push({
        phase: "framework-forks",
        repository_id: network.repositoryId,
        recorded: eligibleRows.length,
        identity_conflicts: Object.keys(conflicts).length,
        enumerated: page.seen.length,
        status: "partial",
      });
    }
  } catch (error) {
    if (error instanceof FrameworkForkPaginationChanged) {
      progress[network.key] = {
        repository_id: network.repositoryId,
        turn,
        conflicts,
        next_page: null,
        seen: [],
        attempted_at: now,
      };
    }
    host.journal.notes.push({
      phase: "framework-forks",
      repository_id: network.repositoryId,
      status: "partial",
      error: errorMessage(error),
      resume: "Keep positive leads and resume the framework inventory on the next admitted turn",
    });
  }
  host.persist();
}

export async function collectDiscoveryRun(host: DiscoveryCollectionHost) {
  if (host.journal.collection_done)
    throw new Error("Source collection already completed in this run");
  if (host.unattended) {
    await collectLeadReleaseHints(host, true);
    await collectFrameworkForkPage(host);
  }
  try {
    await collectExternalLeadLists(host);
  } catch (error) {
    // Curated hints are optional lead input; their failure never blocks collection.
    host.journal.notes.push({
      phase: "external-list",
      status: "partial",
      error: errorMessage(error),
      resume: "Retained hints are unchanged; retry on a later run",
    });
    host.persist();
  }
  await searchLeadFamilies(host);
  const reserve = host.budget.reserve;
  const pending = pendingLeads(host.leads, host.knownLeadUrls());
  if (pending.length && !host.unattended) {
    const left = host.budget.remaining();
    host.budget.reserve = {
      requests: reserve.requests + Math.min(16, Math.max(0, left.requests)),
      bytes: reserve.bytes + Math.min(1024 * 1024, Math.max(0, left.bytes)),
    };
  }
  try {
    await collectDiscoverySources(host.source, host.checkpoint);
  } finally {
    host.budget.reserve = reserve;
  }
  // Historical backfill takes what remains once the reviewed sources have run.
  if (host.unattended) await backfillLeadFamilies(host);
  host.checkpoint = advanceDiscovery(host.checkpoint, {
    observed_at: new Date().toISOString(),
    sources: host.journal.sources,
  });
  host.journal.collection_done = true;
  // Reference and suspended sources are reported with their reason; they make
  // no automated coverage claim, so they do not make a run partial.
  host.journal.coverage =
    host.journal.sources.some(
      (s) =>
        s.status !== "complete" &&
        s.coverage_role !== "reference" &&
        s.coverage_role !== "suspended",
    ) || host.journal.notes.length
      ? "partial"
      : "complete";
  host.persist();
  return {
    sources: host.journal.sources.map((s) => ({
      id: s.id,
      status: s.status,
      next_path: s.next_path,
    })),
    pending: Object.keys(host.checkpoint.pending).length,
  };
}

/** The open-issue reader, for tests of its membership proof. */
export const readOpenIssuesForTest = readOpenIssues;
