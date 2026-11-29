#!/usr/bin/env node
// Publishing pause around the Pages source switch (#1422; REPOSITORY-SETTINGS
// "Publishing pause around the switch"). Merges to `main` continue; only the
// workflows that publish are paused, and every step reads its result back and
// fails closed on any failed or unknown answer.
//
//   pause  --record <file> --rehearsal-commit <sha> [--wait-minutes 30]
//   check  --record <file> [--after-switch] [--accept-tip <sha>]
//   resume --record <file> [--abort] [--accept-tip <sha>] [--wait-minutes 30]
//          [--pending restored|retry]   (only to settle an uncertain enable)
//   tags   --record <file> [--wait-minutes 30]   (read-only tag follow-up)
//
// The record is a journal, saved atomically before every mutation. It keeps
// each workflow's initial state, read at execution time; the publishers this
// operation disables (each recorded before its disable request, so a lost
// response never loses ownership); the rehearsal commit the pre-switch gate ran
// on; the release-tag snapshot; one epoch (Pages source and `pages-state` tip)
// per verified transition; each completed restore; the tag snapshots bracketing
// the `app-release.yml` enable; and, once restoration completes, the tag delta
// and catch-up lines, after which only the read-only `tags` follow-up runs.
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { classifyRelease } from "./app-release.mts";
import { errorMessage, isRecord } from "./runtime-values.mts";

export const repository = "boburning/portcove";
export const feedBase = "https://boburning.github.io/portcove/updates";

/** Workflows that publish and are paused for the switch. */
export const publishers = [
  "catalog-publish.yml",
  "catalog-publish-after-observation.yml",
  "nightly-preview.yml",
  "app-release.yml",
  "withdraw-release.yml",
] as const;

/** Writers already held by a separate decision: they must keep their exact
 * recorded state and stay idle through the pause, its success and its abort,
 * and are never enabled here. `application-update-production.yml` has its own
 * `github-pages` job. */
export const heldWriters = ["application-update-production.yml"] as const;

/** The only state admitted as an existing hold: an operator's explicit disable.
 * `disabled_inactivity` or any other inactive-looking state is not that decision. */
export const heldState = "disabled_manually";

/** Controllers that stay enabled (the lead dispatches the one intended
 * reconcile) but write `pages-state` in several modes: reconcile (deploy or
 * legacy dry run, either may repair the pointer), refresh and pin-sync
 * (`pages-maintenance`), restore (`pages-catalog-restore`) and genesis (no
 * group). Each transition requires them drained: no run of any mode in flight. */
export const controllers = ["pages-deploy.yml"] as const;

/** Paths whose change invalidates the pre-switch rehearsal. */
export const pagesPaths = [
  "scripts/pages-site.mts",
  ".github/actions/pages-generation/action.yml",
  ".github/workflows/pages-deploy.yml",
  ".github/workflows/catalog-publish.yml",
  ".github/workflows/app-release-build.yml",
  ".github/workflows/withdraw-release.yml",
  ".github/workflows/nightly-preview.yml",
  ".github/workflows/app-release.yml",
] as const;

/** Run statuses that are not completed. */
export const activeStatuses = [
  "requested",
  "queued",
  "pending",
  "waiting",
  "action_required",
  "in_progress",
] as const;

/** Catch-up dispatches, each made only when the pause re-enabled that workflow. */
export const catchUp: Partial<Record<(typeof publishers)[number], string>> = {
  "catalog-publish.yml": "gh workflow run catalog-publish.yml --ref main",
  "nightly-preview.yml":
    "gh workflow run nightly-preview.yml --ref main   # only if the pause covered 05:37 UTC",
};

export type TagWindow = "disabled" | "ambiguous";

export type PauseRecord = {
  schema_version: 3;
  started_at: string;
  rehearsal_commit: string;
  initial: Record<string, string>;
  disabled_by_pause: string[];
  tags: Record<string, string>;
  epochs: PauseEpoch[];
  /** Publishers whose enable completed and was read back; never replayed. */
  restored: string[];
  /** A publisher whose enable was requested but not confirmed: uncertain until
   * the operator settles it with `--pending restored|retry`. */
  pending_enable?: string;
  /** Tags read once the `app-release.yml` disable was confirmed: the start of
   * the proven disabled interval. Absent when it was never proven. */
  release_disabled?: { tags: Record<string, string> };
  /** Tag snapshots just before and just after the `app-release.yml` enable. */
  release_bracket?: { before: Record<string, string>; after?: Record<string, string> };
  /** Set once restoration completes; resume then refuses and `tags` follows up. */
  restoration?: {
    completed_at: string;
    tag_delta: Record<string, { object: string; window: TagWindow }>;
    dispatches: string[];
  };
};

/** The Pages source and `pages-state` tip verified at one transition. */
export type PauseEpoch = { at: string; step: string; build_type: string; tip: string };

export class PauseError extends Error {}

/** The REST calls this script makes; every non-success answer throws. */
export type Api = (method: string, pathname: string) => Promise<unknown>;

export function restApi(
  base = process.env.GITHUB_API_URL ?? "https://api.github.com",
  token = process.env.GH_TOKEN ?? process.env.GITHUB_TOKEN ?? "",
): Api {
  return async (method, pathname) => {
    let response: Response;
    try {
      response = await fetch(`${base.replace(/\/+$/u, "")}${pathname}`, {
        method,
        headers: {
          accept: "application/vnd.github+json",
          "x-github-api-version": "2022-11-28",
          ...(token ? { authorization: `Bearer ${token}` } : {}),
        },
        signal: AbortSignal.timeout(60_000),
      });
    } catch (error) {
      throw new PauseError(`${method} ${pathname} failed: ${errorMessage(error)}`);
    }
    if (!response.ok) throw new PauseError(`${method} ${pathname} returned ${response.status}`);
    return response.status === 204 ? null : await response.json();
  };
}

/** Reads a published feed's version; a missing or unreadable feed throws. */
export type Feed = (channel: string) => Promise<string>;

export const liveFeed: Feed = async (channel) => {
  let response: Response;
  try {
    response = await fetch(`${feedBase}/${channel}/latest.json`, {
      cache: "no-store",
      signal: AbortSignal.timeout(60_000),
    });
  } catch (error) {
    throw new PauseError(`the ${channel} feed is unreachable: ${errorMessage(error)}`);
  }
  if (!response.ok) throw new PauseError(`the ${channel} feed returned ${response.status}`);
  const value: unknown = await response.json();
  if (!isRecord(value) || typeof value.version !== "string")
    throw new PauseError(`the ${channel} feed has no version`);
  return value.version;
};

const workflowPath = (file: string) => `/repos/${repository}/actions/workflows/${file}`;
const isCommit = (value: unknown): value is string =>
  typeof value === "string" && /^[0-9a-f]{40}$/u.test(value);

export async function workflowState(api: Api, file: string) {
  const value = await api("GET", workflowPath(file));
  const state = isRecord(value) ? value.state : undefined;
  if (typeof state !== "string" || !state)
    throw new PauseError(`${file}: the workflow state is unreadable`);
  return state;
}

/** Non-completed runs of `file`; an unreadable answer throws, never reads as none. */
export async function activeRuns(api: Api, file: string) {
  let total = 0;
  for (const status of activeStatuses) {
    const value = await api("GET", `${workflowPath(file)}/runs?status=${status}&per_page=1`);
    const count = isRecord(value) ? value.total_count : undefined;
    if (typeof count !== "number" || !Number.isSafeInteger(count) || count < 0)
      throw new PauseError(`${file}: the ${status} run count is unreadable`);
    total += count;
  }
  return total;
}

/** Every `v*` tag ref and the object it points at (a commit, or an annotated tag). */
export async function releaseTags(api: Api) {
  const tags: Record<string, string> = {};
  const value = await api("GET", `/repos/${repository}/git/matching-refs/tags/v`);
  if (!Array.isArray(value)) throw new PauseError("the release tags are unreadable");
  for (const entry of value) {
    const ref = isRecord(entry) ? entry.ref : undefined;
    const object = isRecord(entry) && isRecord(entry.object) ? entry.object : null;
    if (typeof ref !== "string" || !isCommit(object?.sha))
      throw new PauseError("a release tag is unreadable");
    tags[ref] = object.sha;
  }
  return tags;
}

/** The commit a tag ref's object names, peeling annotated tags. */
export async function peelTag(api: Api, sha: string) {
  let current = sha;
  for (let depth = 0; depth < 5; depth += 1) {
    let value: unknown;
    try {
      value = await api("GET", `/repos/${repository}/git/tags/${current}`);
    } catch (error) {
      // Only a lightweight tag (a commit) has no tag object.
      if (/returned 404$/u.test(errorMessage(error))) return current;
      throw error;
    }
    const object = isRecord(value) && isRecord(value.object) ? value.object : null;
    if (!isCommit(object?.sha) || typeof object.type !== "string")
      throw new PauseError(`tag object ${current} is unreadable`);
    if (object.type === "commit") return object.sha;
    if (object.type !== "tag") throw new PauseError(`tag object ${current} names a ${object.type}`);
    current = object.sha;
  }
  throw new PauseError(`tag object ${sha} is nested too deeply`);
}

/** `base...head`: "identical", "ahead" (head descends from base), "behind" or "diverged". */
async function relation(api: Api, base: string, head: string) {
  if (base === head) return "identical";
  const compare = await api("GET", `/repos/${repository}/compare/${base}...${head}`);
  const status = isRecord(compare) ? compare.status : undefined;
  if (status !== "identical" && status !== "ahead" && status !== "behind" && status !== "diverged")
    throw new PauseError(`the relation of ${head} to ${base} is unreadable`);
  return status;
}

/** Live `main`, and every reviewed path a commit after the rehearsal touched.
 * Each path's newest commit on live `main` must be the rehearsal commit or one
 * of its ancestors, so a change later reverted still counts (a net comparison
 * would miss it), and so does a rename from or to a reviewed path. Any unreadable
 * answer throws: an inconclusive gate is never a pass. */
export async function rehearsalGate(api: Api, rehearsal: string) {
  const head = await api("GET", `/repos/${repository}/commits/main`);
  const live = isRecord(head) && isCommit(head.sha) ? head.sha : null;
  if (!live) throw new PauseError("live main is unreadable");
  const descent = await relation(api, rehearsal, live);
  if (descent !== "identical" && descent !== "ahead")
    throw new PauseError(`main ${live} is not a descendant of the rehearsal commit ${rehearsal}`);
  const changed: string[] = [];
  for (const file of pagesPaths) {
    const value = await api(
      "GET",
      `/repos/${repository}/commits?sha=${live}&path=${encodeURIComponent(file)}&per_page=1`,
    );
    const newest = Array.isArray(value) && isRecord(value[0]) ? value[0].sha : undefined;
    if (!isCommit(newest)) throw new PauseError(`the history of ${file} is unreadable`);
    const order = await relation(api, newest, rehearsal);
    if (order !== "identical" && order !== "ahead") changed.push(file);
  }
  return { live, changed };
}

/** The Pages source; anything but the two known values is unreadable. */
export async function pagesSource(api: Api) {
  const pages = await api("GET", `/repos/${repository}/pages`);
  const build = isRecord(pages) ? pages.build_type : undefined;
  if (build !== "legacy" && build !== "workflow")
    throw new PauseError("the Pages source is unreadable");
  return build;
}

/** The `pages-state` tip commit; a missing or unreadable ref throws. */
export async function pagesTip(api: Api) {
  const value = await api("GET", `/repos/${repository}/git/ref/heads/pages-state`);
  const sha = isRecord(value) && isRecord(value.object) ? value.object.sha : undefined;
  if (!isCommit(sha)) throw new PauseError("the pages-state tip is unreadable");
  return sha;
}

/** Verifies the controller is drained and the Pages source and tip are the
 * expected ones, then appends the epoch to the record. The tip may differ from
 * the previous epoch only when `accept` names the new tip: the lead reads the
 * run that wrote it (the one intended reconcile, or the flip-back checkpoint)
 * before accepting it. */
export async function verifyEpoch(
  api: Api,
  record: PauseRecord,
  step: string,
  options: {
    source?: "legacy" | "workflow" | undefined;
    accept?: string | undefined;
    now?: () => Date;
  } = {},
) {
  for (const controller of controllers) {
    const running = await activeRuns(api, controller);
    if (running)
      throw new PauseError(
        `${controller} has ${running} run(s) not completed; wait for it to finish, then repeat this step`,
      );
  }
  const build_type = await pagesSource(api);
  if (options.source && build_type !== options.source)
    throw new PauseError(`the Pages source is ${build_type}, but ${options.source} is expected`);
  const tip = await pagesTip(api);
  const previous = record.epochs.at(-1);
  if (previous && previous.tip !== tip && options.accept !== tip)
    throw new PauseError(
      `pages-state moved from ${previous.tip} (${previous.step}) to ${tip}; read the run that wrote it and pass --accept-tip ${tip} only if it was the intended reconcile`,
    );
  if (options.accept && options.accept !== tip)
    throw new PauseError(`--accept-tip ${options.accept} is not the pages-state tip ${tip}`);
  const epoch = { at: (options.now?.() ?? new Date()).toISOString(), step, build_type, tip };
  record.epochs.push(epoch);
  return epoch;
}

/** Reads and validates the journal: every named writer has a recorded initial
 * state, and the pause owns only publishers that were active when it began. */
export function readRecord(file: string): PauseRecord {
  if (!existsSync(file)) throw new PauseError(`no pause record at ${file}`);
  let value: unknown;
  try {
    value = JSON.parse(readFileSync(file, "utf8"));
  } catch (error) {
    throw new PauseError(`${file} is unreadable: ${errorMessage(error)}`);
  }
  const invalid = (reason: string) =>
    new PauseError(`${file} is not a valid pause record: ${reason}`);
  if (!isRecord(value) || value.schema_version !== 3) throw invalid("schema");
  const record = value as PauseRecord;
  if (!isCommit(record.rehearsal_commit)) throw invalid("rehearsal commit");
  if (!isRecord(record.initial) || !isRecord(record.tags) || !Array.isArray(record.epochs))
    throw invalid("fields");
  for (const writer of [...publishers, ...heldWriters])
    if (typeof record.initial[writer] !== "string" || !record.initial[writer])
      throw invalid(`no initial state for ${writer}`);
  for (const writer of heldWriters)
    if (record.initial[writer] !== heldState) throw invalid(`${writer} was not held`);
  if (
    !Array.isArray(record.disabled_by_pause) ||
    new Set(record.disabled_by_pause).size !== record.disabled_by_pause.length
  )
    throw invalid("disabled_by_pause");
  for (const entry of record.disabled_by_pause)
    if (!(publishers as readonly string[]).includes(entry) || record.initial[entry] !== "active")
      throw invalid(`${String(entry)} is not a publisher this pause could own`);
  if (
    !Array.isArray(record.restored) ||
    new Set(record.restored).size !== record.restored.length ||
    record.restored.some((entry) => !record.disabled_by_pause.includes(entry))
  )
    throw invalid("restored");
  if (
    record.pending_enable !== undefined &&
    (!record.disabled_by_pause.includes(record.pending_enable) ||
      record.restored.includes(record.pending_enable))
  )
    throw invalid("pending_enable");
  if (
    record.release_disabled !== undefined &&
    (!isRecord(record.release_disabled) || !isRecord(record.release_disabled.tags))
  )
    throw invalid("release_disabled");
  if (
    record.release_bracket !== undefined &&
    (!isRecord(record.release_bracket) ||
      !isRecord(record.release_bracket.before) ||
      (record.release_bracket.after !== undefined && !isRecord(record.release_bracket.after)))
  )
    throw invalid("release_bracket");
  if (
    record.restoration !== undefined &&
    (!isRecord(record.restoration) ||
      !isRecord(record.restoration.tag_delta) ||
      !Array.isArray(record.restoration.dispatches) ||
      record.pending_enable !== undefined ||
      record.restored.length !== record.disabled_by_pause.length)
  )
    throw invalid("restoration");
  return record;
}

/** Saves the journal atomically: a crash leaves the old or the new record. */
export function saveRecord(file: string, record: PauseRecord) {
  const temporary = `${file}.tmp-${process.pid}`;
  writeFileSync(temporary, `${JSON.stringify(record, null, 2)}\n`);
  renameSync(temporary, file);
}

/** Each held writer keeps its exact recorded state and has no run in flight. */
async function verifyHolds(api: Api, record: PauseRecord) {
  for (const writer of heldWriters) {
    const state = await workflowState(api, writer);
    if (state !== record.initial[writer])
      throw new PauseError(
        `${writer} reads ${state}, but its recorded hold is ${record.initial[writer]}`,
      );
    const running = await activeRuns(api, writer);
    if (running) throw new PauseError(`${writer} has ${running} run(s) not completed`);
  }
}

/** Verifies the pause holds: every publisher this pause owns is disabled and
 * every other one keeps its initial state, all of them and the held writers
 * are idle, no reviewed path changed on live `main` since the rehearsal, the
 * controller is drained, and the Pages source and tip are the expected ones.
 * The verified epoch is appended to `record`. */
export async function checkPause(
  api: Api,
  record: PauseRecord,
  options: {
    afterSwitch?: boolean;
    accept?: string | undefined;
    step?: string;
    log?: (line: string) => void;
  } = {},
) {
  const log = options.log ?? console.log;
  await verifyHolds(api, record);
  for (const file of publishers) {
    const state = await workflowState(api, file);
    if (state === "active") throw new PauseError(`${file} is active; the pause does not hold`);
    if (!record.disabled_by_pause.includes(file) && state !== record.initial[file])
      throw new PauseError(`${file} reads ${state}, but it was ${record.initial[file]}`);
    const running = await activeRuns(api, file);
    if (running) throw new PauseError(`${file} has ${running} run(s) not completed`);
  }
  const gate = await rehearsalGate(api, record.rehearsal_commit);
  if (gate.changed.length)
    throw new PauseError(
      `the rehearsal is invalidated: ${gate.changed.join(", ")} changed on live main ${gate.live} after it` +
        (options.afterSwitch
          ? "; flip back (REPOSITORY-SETTINGS, abort after O-H4), then resume --abort"
          : "; resume --abort and repeat the pre-switch gate"),
    );
  const epoch = await verifyEpoch(api, record, options.step ?? "check", {
    source: options.afterSwitch ? "workflow" : "legacy",
    accept: options.accept,
  });
  log(`Publishing pause holds; live main ${gate.live} keeps the rehearsal valid.`);
  log(
    `Pages source ${epoch.build_type}; pages-state tip ${epoch.tip}; ${controllers.join(", ")} drained.`,
  );
  return { ...gate, epoch };
}

export async function pause(
  api: Api,
  file: string,
  rehearsal: string,
  options: {
    waitMinutes?: number;
    sleep?: (ms: number) => Promise<void>;
    log?: (line: string) => void;
    now?: () => Date;
  } = {},
) {
  const log = options.log ?? console.log;
  const sleep = options.sleep ?? ((ms) => new Promise((resolve) => setTimeout(resolve, ms)));
  if (!isCommit(rehearsal)) throw new PauseError("--rehearsal-commit must be a full commit ID");
  if (existsSync(file)) throw new PauseError(`${file} exists; resume or remove it first`);
  const initial: Record<string, string> = {};
  for (const writer of heldWriters) {
    initial[writer] = await workflowState(api, writer);
    if (initial[writer] !== heldState)
      throw new PauseError(
        `${writer} is ${initial[writer]}, but it must be held (${heldState}) through the switch`,
      );
  }
  for (const publisher of publishers) initial[publisher] = await workflowState(api, publisher);
  const record: PauseRecord = {
    schema_version: 3,
    started_at: (options.now?.() ?? new Date()).toISOString(),
    rehearsal_commit: rehearsal,
    initial,
    disabled_by_pause: [],
    tags: await releaseTags(api),
    epochs: [],
    restored: [],
  };
  await verifyHolds(api, record);
  saveRecord(file, record);
  for (const publisher of publishers) {
    if (initial[publisher] !== "active") {
      log(`${publisher} was already ${initial[publisher]}; it is left as it was.`);
      continue;
    }
    // Intent first: if the response is lost after GitHub applied the disable,
    // the journal still owns it, and resume re-enables it (enable is idempotent).
    record.disabled_by_pause.push(publisher);
    saveRecord(file, record);
    await api("PUT", `${workflowPath(publisher)}/disable`);
    const state = await workflowState(api, publisher);
    if (state === "active") throw new PauseError(`${publisher} still reads active after disable`);
    log(`${publisher}: disabled (${state}).`);
    if (publisher === "app-release.yml") {
      // The proven disabled interval for release tags starts here.
      record.release_disabled = { tags: await releaseTags(api) };
      saveRecord(file, record);
    }
  }
  const deadline = Date.now() + (options.waitMinutes ?? 30) * 60_000;
  for (;;) {
    const busy: string[] = [];
    for (const writer of [...publishers, ...heldWriters, ...controllers]) {
      const running = await activeRuns(api, writer);
      if (running) busy.push(`${writer} (${running})`);
    }
    if (!busy.length) break;
    if (Date.now() >= deadline)
      throw new PauseError(`runs still not completed: ${busy.join(", ")}`);
    log(`Waiting for: ${busy.join(", ")}`);
    await sleep(15_000);
  }
  const result = await checkPause(api, record, { log, step: "pause" });
  saveRecord(file, record);
  return result;
}

export type TagReport = {
  tag: string;
  commit: string;
  verdict: "published" | "pending" | "check" | "recover";
  detail: string;
};

/** Reconciles one tag created or moved during the pause against its exact
 * `app-release.yml` push run (waited to a terminal state), its release and the
 * feed of its own channel. Recovery is given only when the feed was read and
 * neither it nor the release shows the version, and the run is absent or red;
 * any other mismatch is for the lead to read. */
export async function reconcileTag(
  api: Api,
  ref: string,
  object: string,
  window: TagWindow,
  options: { feed: Feed; waitMinutes: number; sleep: (ms: number) => Promise<void> },
): Promise<TagReport> {
  const tag = ref.replace(/^refs\/tags\//u, "");
  const commit = await peelTag(api, object);
  const deadline = Date.now() + options.waitMinutes * 60_000;
  let run: Record<string, unknown> | undefined;
  // Only a tag that appeared around the app-release.yml enable can still get a
  // run: give it two minutes (bounded by the wait) to become visible.
  let appearPolls = window === "ambiguous" ? Math.min(8, Math.floor(options.waitMinutes * 4)) : 0;
  for (;;) {
    const runs = await api(
      "GET",
      `${workflowPath("app-release.yml")}/runs?branch=${encodeURIComponent(tag)}&event=push&per_page=20`,
    );
    const list = isRecord(runs) && Array.isArray(runs.workflow_runs) ? runs.workflow_runs : null;
    if (!list) throw new PauseError(`the app-release runs of ${tag} are unreadable`);
    const exact = list.filter(
      (entry): entry is Record<string, unknown> => isRecord(entry) && entry.head_sha === commit,
    );
    run = exact.find((entry) => entry.status !== "completed") ?? exact[0];
    if (!run && appearPolls > 0) {
      appearPolls -= 1;
      await options.sleep(15_000);
      continue;
    }
    if (!run || run.status === "completed") break;
    if (Date.now() >= deadline)
      return {
        tag,
        commit,
        verdict: "pending",
        detail: `run ${String(run.id)} is ${String(run.status)}`,
      };
    await options.sleep(15_000);
  }
  // The release and the feed are read whatever the run says: a build can fail a
  // final check after it published, and a missing run can be a re-pushed tag.
  let release: unknown = null;
  try {
    release = await api("GET", `/repos/${repository}/releases/tags/${encodeURIComponent(tag)}`);
  } catch (error) {
    if (!/returned 404$/u.test(errorMessage(error))) throw error;
  }
  const released =
    isRecord(release) &&
    release.draft === false &&
    Array.isArray(release.assets) &&
    release.assets.length > 0;
  const version = tag.replace(/^v/u, "");
  const { channel } = classifyRelease(version);
  let served: string | null = null;
  let feedError = "";
  try {
    served = await options.feed(channel);
  } catch (error) {
    feedError = errorMessage(error);
  }
  const fed = served === version;
  const runText = run
    ? `run ${String(run.id)} concluded ${String(run.conclusion)}`
    : "no app-release run for this commit";
  const feedText = feedError
    ? `the ${channel} feed is unreadable (${feedError})`
    : `the ${channel} feed names ${String(served)}`;
  const releaseText = released
    ? "the release has assets"
    : "the release is missing, a draft or without assets";
  if (released && fed)
    return run?.conclusion === "success"
      ? { tag, commit, verdict: "published", detail: `run, release and the ${channel} feed agree` }
      : {
          tag,
          commit,
          verdict: "check",
          detail: `the release and the ${channel} feed are published, but ${runText}; read it before anything else`,
        };
  // Recovery only when nothing was published, the feed was read, and the run's
  // absence is attributable to the disabled window.
  if (released || fed || feedError || run?.conclusion === "success")
    return { tag, commit, verdict: "check", detail: `${runText}; ${releaseText}; ${feedText}` };
  if (!run && window === "ambiguous")
    return {
      tag,
      commit,
      verdict: "check",
      detail: `pushed around the app-release.yml enable, and no run is visible yet; nothing is published (${feedText}); read it again with the tags command`,
    };
  return {
    tag,
    commit,
    verdict: "recover",
    detail: run
      ? `${runText}, and nothing was published (${feedText}): read its log, then re-run it, or take owner recovery`
      : `${runText} (its push event was dropped while app-release.yml was disabled), and nothing was published (${feedText}): owner recovery, re-push the tag where the version-tag rulesets allow it, or tag the next version`,
  };
}

export async function resume(
  api: Api,
  file: string,
  options: {
    abort?: boolean;
    accept?: string | undefined;
    pending?: "restored" | "retry" | undefined;
    feed?: Feed;
    waitMinutes?: number;
    sleep?: (ms: number) => Promise<void>;
    log?: (line: string) => void;
  } = {},
) {
  const log = options.log ?? console.log;
  const record = readRecord(file);
  if (record.restoration)
    throw new PauseError(
      `restoration completed at ${record.restoration.completed_at}; use the read-only tags command to follow up`,
    );
  // An enable requested but never confirmed is uncertain: it may have applied,
  // and an operator may have placed a hold since. Only the operator settles it.
  const interrupted = record.restored.length > 0 || record.pending_enable !== undefined;
  if (record.pending_enable !== undefined) {
    const uncertain = record.pending_enable;
    if (!options.pending)
      throw new PauseError(
        `the enable of ${uncertain} was requested but not confirmed; read its state, then rerun with --pending restored (count it as restored and leave it as it is) or --pending retry (enable it again)`,
      );
    if (options.pending === "restored") record.restored.push(uncertain);
    delete record.pending_enable;
    saveRecord(file, record);
    log(`${uncertain}: the uncertain enable is settled as ${options.pending}.`);
  }
  const pending = record.disabled_by_pause.filter((entry) => !record.restored.includes(entry));
  // Before any enable: exact holds, recorded states and empty queues. A
  // publisher already restored is the operator's again and is not touched.
  await verifyHolds(api, record);
  for (const publisher of publishers) {
    if (record.restored.includes(publisher)) {
      log(`${publisher}: restored by an earlier resume; left as it is.`);
      continue;
    }
    const state = await workflowState(api, publisher);
    if (record.disabled_by_pause.includes(publisher)) {
      if (state === "active")
        log(`${publisher} reads active; its disable was recorded but did not apply.`);
    } else if (state !== record.initial[publisher])
      throw new PauseError(`${publisher} reads ${state}, but it was ${record.initial[publisher]}`);
    const running = await activeRuns(api, publisher);
    if (running) throw new PauseError(`${publisher} has ${running} run(s) not completed`);
  }
  if (interrupted) {
    // The transition was committed by the earlier resume; restored publishers
    // may already have moved the tip, so only the remaining restores follow.
    log(`Continuing an interrupted restoration: ${record.restored.join(", ")} already restored.`);
  } else {
    // Forward resume needs a clean gate under the Actions source. An abort needs
    // the branch source; there an invalidated or inconclusive gate is reported,
    // and the pre-switch gate is repeated before the next attempt.
    const source = await pagesSource(api);
    if (options.abort) {
      if (source !== "legacy")
        throw new PauseError("the Actions source serves; flip back before resume --abort");
      try {
        const gate = await rehearsalGate(api, record.rehearsal_commit);
        if (gate.changed.length)
          log(
            `::warning title=Pages gate::${gate.changed.join(", ")} changed since the rehearsal; repeat the pre-switch gate before the next attempt.`,
          );
      } catch (error) {
        log(
          `::warning title=Pages gate::the gate is inconclusive (${errorMessage(error)}); repeat the pre-switch gate before the next attempt.`,
        );
      }
    } else {
      if (source !== "workflow")
        throw new PauseError("the branch source serves; use resume --abort for an aborted switch");
      const gate = await rehearsalGate(api, record.rehearsal_commit);
      if (gate.changed.length)
        throw new PauseError(
          `the rehearsal is invalidated (${gate.changed.join(", ")}); flip back, then resume --abort`,
        );
    }
    const { tip } = await verifyEpoch(api, record, options.abort ? "resume --abort" : "resume", {
      source: options.abort ? "legacy" : "workflow",
      accept: options.accept,
    });
    saveRecord(file, record);
    log(`Pages source: ${source}; pages-state tip ${tip}.`);
  }
  for (const publisher of pending) {
    // Bracket the exact app-release.yml enable: a tag absent before it but
    // present after it may have been pushed after the workflow resumed.
    if (publisher === "app-release.yml" && !record.release_bracket) {
      record.release_bracket = { before: await releaseTags(api) };
      saveRecord(file, record);
    }
    // Intent first; the confirmed restore is journaled before any other read.
    record.pending_enable = publisher;
    saveRecord(file, record);
    await api("PUT", `${workflowPath(publisher)}/enable`);
    const state = await workflowState(api, publisher);
    if (state !== "active") throw new PauseError(`${publisher} reads ${state} after enable`);
    record.restored.push(publisher);
    delete record.pending_enable;
    saveRecord(file, record);
    log(`${publisher}: enabled.`);
    if (publisher === "app-release.yml" && record.release_bracket) {
      record.release_bracket.after = await releaseTags(api);
      saveRecord(file, record);
    }
  }
  for (const publisher of publishers)
    if (!record.disabled_by_pause.includes(publisher))
      log(`${publisher}: left ${record.initial[publisher]}, as it was before the pause.`);
  await verifyHolds(api, record);
  for (const writer of heldWriters) log(`${writer}: still held (${record.initial[writer]}).`);
  // A tag belongs to the disabled window only when it appeared inside the
  // proven interval: after app-release.yml's disable was confirmed (or from the
  // start, when it was held before the pause) and before its enable. Any other
  // delta tag, including every one when no interval was proven, is ambiguous.
  const start =
    record.initial["app-release.yml"] !== "active" ? record.tags : record.release_disabled?.tags;
  const now = await releaseTags(api);
  const before = record.release_bracket?.before ?? now;
  const after = record.release_bracket?.after ?? now;
  const tagDelta: Record<string, { object: string; window: TagWindow }> = {};
  for (const [ref, object] of Object.entries(after))
    if (record.tags[ref] !== object)
      tagDelta[ref] = {
        object,
        window: start && start[ref] !== object && before[ref] === object ? "disabled" : "ambiguous",
      };
  const dispatches = record.disabled_by_pause.flatMap((publisher) => {
    const command = catchUp[publisher as (typeof publishers)[number]];
    return command ? [command] : [];
  });
  record.restoration = {
    completed_at: new Date().toISOString(),
    tag_delta: tagDelta,
    dispatches,
  };
  saveRecord(file, record);
  for (const command of dispatches) log(`Catch-up: ${command}`);
  if (!dispatches.length)
    log("Catch-up: none; the pause re-enabled no catalog or nightly publisher.");
  const reports = await followTags(api, record, options);
  return { reports, dispatches };
}

/** Read-only tag follow-up against the delta saved when restoration completed:
 * no enable, no catch-up, no other write. */
export async function followTags(
  api: Api,
  record: PauseRecord,
  options: {
    feed?: Feed;
    waitMinutes?: number;
    sleep?: (ms: number) => Promise<void>;
    log?: (line: string) => void;
  } = {},
) {
  const log = options.log ?? console.log;
  const sleep = options.sleep ?? ((ms) => new Promise((resolve) => setTimeout(resolve, ms)));
  if (!record.restoration) throw new PauseError("restoration has not completed; run resume first");
  const reports: TagReport[] = [];
  const delta = Object.entries(record.restoration.tag_delta);
  for (const [ref, { object, window }] of delta) {
    let report: TagReport;
    try {
      report = await reconcileTag(api, ref, object, window, {
        feed: options.feed ?? liveFeed,
        waitMinutes: options.waitMinutes ?? 30,
        sleep,
      });
    } catch (error) {
      report = {
        tag: ref.replace(/^refs\/tags\//u, ""),
        commit: object,
        verdict: "check",
        detail: `unreadable: ${errorMessage(error)}`,
      };
    }
    reports.push(report);
    log(
      `${report.verdict === "published" ? "" : `::error title=Release tag ${report.verdict}::`}${report.tag} (${report.commit}): ${report.verdict}: ${report.detail}`,
    );
  }
  if (!delta.length) log("No release tag was created or moved during the pause.");
  return reports;
}

async function main(argv: string[]) {
  const { values, positionals } = parseArgs({
    args: argv,
    allowPositionals: true,
    options: {
      record: { type: "string" },
      "rehearsal-commit": { type: "string" },
      "wait-minutes": { type: "string" },
      "after-switch": { type: "boolean" },
      "accept-tip": { type: "string" },
      abort: { type: "boolean" },
      pending: { type: "string" },
    },
  });
  const file = path.resolve(values.record ?? "pages-publishing-pause.json");
  const api = restApi();
  const waitMinutes = values["wait-minutes"] ? Number(values["wait-minutes"]) : 30;
  if (!Number.isFinite(waitMinutes) || waitMinutes < 0)
    throw new PauseError("--wait-minutes must be a non-negative number");
  const command = positionals[0];
  if (command === "pause") {
    await pause(api, file, values["rehearsal-commit"] ?? "", { waitMinutes });
  } else if (command === "check") {
    const record = readRecord(file);
    await checkPause(api, record, {
      afterSwitch: values["after-switch"] ?? false,
      accept: values["accept-tip"],
      step: values["after-switch"] ? "check after the switch" : "check",
    });
    saveRecord(file, record);
  } else if (command === "resume") {
    if (values.pending !== undefined && values.pending !== "restored" && values.pending !== "retry")
      throw new PauseError("--pending must be restored or retry");
    const { reports } = await resume(api, file, {
      abort: values.abort ?? false,
      accept: values["accept-tip"],
      pending: values.pending,
      waitMinutes,
    });
    if (reports.some((report) => report.verdict !== "published")) process.exitCode = 2;
  } else if (command === "tags") {
    const reports = await followTags(api, readRecord(file), { waitMinutes });
    if (reports.some((report) => report.verdict !== "published")) process.exitCode = 2;
  } else
    throw new PauseError(
      "usage: pages-publishing-pause.mts pause|check|resume|tags --record <file> [options]",
    );
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    await main(process.argv.slice(2));
  } catch (error) {
    console.log(`::error title=Publishing pause::${errorMessage(error)}`);
    process.exitCode = 1;
  }
}
