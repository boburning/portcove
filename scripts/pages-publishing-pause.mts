#!/usr/bin/env node
// Publishing pause around the Pages source switch (#1422; REPOSITORY-SETTINGS
// "Publishing pause around the switch"). Merges to `main` continue; only the
// workflows that publish are paused, and every step reads its result back and
// fails closed on any failed or unknown answer.
//
//   pause  --record <file> --rehearsal-commit <sha> [--wait-minutes 30]
//   check  --record <file> [--after-switch] [--accept-tip <sha>]
//   resume --record <file> [--accept-tip <sha>]
//
// The record keeps each workflow's initial state, read at execution time; the
// workflows this operation disabled (only those are re-enabled); the rehearsal
// commit the pre-switch gate ran on; the release-tag snapshot; and one epoch
// (Pages source and `pages-state` tip) per verified transition.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { errorMessage, isRecord } from "./runtime-values.mts";

export const repository = "boburning/portcove";

/** Workflows that publish and are paused for the switch. */
export const publishers = [
  "catalog-publish.yml",
  "catalog-publish-after-observation.yml",
  "nightly-preview.yml",
  "app-release.yml",
  "withdraw-release.yml",
] as const;

/** Writers already held by a separate decision: they must stay disabled and
 * idle through the pause, its success and its abort, and are never enabled
 * here. `application-update-production.yml` has its own `github-pages` job. */
export const heldWriters = ["application-update-production.yml"] as const;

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

export type PauseRecord = {
  schema_version: 1;
  started_at: string;
  rehearsal_commit: string;
  initial: Record<string, string>;
  disabled_by_pause: string[];
  tags: Record<string, string>;
  epochs: PauseEpoch[];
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

const workflowPath = (file: string) => `/repos/${repository}/actions/workflows/${file}`;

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

export async function releaseTags(api: Api) {
  const tags: Record<string, string> = {};
  const value = await api("GET", `/repos/${repository}/git/matching-refs/tags/v`);
  if (!Array.isArray(value)) throw new PauseError("the release tags are unreadable");
  for (const entry of value) {
    const ref = isRecord(entry) ? entry.ref : undefined;
    const object = isRecord(entry) && isRecord(entry.object) ? entry.object : null;
    if (typeof ref !== "string" || typeof object?.sha !== "string")
      throw new PauseError("a release tag is unreadable");
    tags[ref] = object.sha;
  }
  return tags;
}

/** Live `main` and whether a path the rehearsal covered changed since it. */
export async function rehearsalGate(api: Api, rehearsal: string) {
  const head = await api("GET", `/repos/${repository}/commits/main`);
  const live = isRecord(head) && typeof head.sha === "string" ? head.sha : null;
  if (!live) throw new PauseError("live main is unreadable");
  if (live === rehearsal) return { live, changed: [] as string[] };
  const compare = await api("GET", `/repos/${repository}/compare/${rehearsal}...${live}`);
  if (!isRecord(compare) || compare.status !== "ahead" || !Array.isArray(compare.files))
    throw new PauseError(
      `main ${live} is not a descendant of the rehearsal commit ${rehearsal} (or the comparison is unreadable)`,
    );
  // The compare API lists at most 300 files: a longer list cannot prove absence.
  if (compare.files.length >= 300)
    throw new PauseError("too many files changed since the rehearsal to verify the reviewed paths");
  const reviewed = new Set<string>(pagesPaths);
  const changed = compare.files.flatMap((file) => {
    const name = isRecord(file) && typeof file.filename === "string" ? file.filename : null;
    const previous =
      isRecord(file) && typeof file.previous_filename === "string" ? file.previous_filename : null;
    if (name === null) throw new PauseError("a changed file is unreadable");
    return [name, previous].filter((n): n is string => n !== null && reviewed.has(n));
  });
  return { live, changed: [...new Set(changed)] };
}

/** The live Pages source; anything but the two known values is unreadable. */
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
  if (typeof sha !== "string" || !/^[0-9a-f]{40}$/u.test(sha))
    throw new PauseError("the pages-state tip is unreadable");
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
  options: { source?: "legacy" | "workflow"; accept?: string | undefined; now?: () => Date } = {},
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

function readRecord(file: string): PauseRecord {
  if (!existsSync(file)) throw new PauseError(`no pause record at ${file}`);
  const value = JSON.parse(readFileSync(file, "utf8")) as PauseRecord;
  if (
    value.schema_version !== 1 ||
    !Array.isArray(value.disabled_by_pause) ||
    !Array.isArray(value.epochs)
  )
    throw new PauseError(`${file} is not a pause record`);
  return value;
}

function saveRecord(file: string, record: PauseRecord) {
  writeFileSync(file, `${JSON.stringify(record, null, 2)}\n`);
}

/** Verifies the pause holds: every publisher and held writer is disabled and
 * idle, no reviewed path changed on live `main` since the rehearsal, the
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
  for (const file of [...publishers, ...heldWriters]) {
    const state = await workflowState(api, file);
    if (state === "active") throw new PauseError(`${file} is active; the pause does not hold`);
    const running = await activeRuns(api, file);
    if (running) throw new PauseError(`${file} has ${running} run(s) not completed`);
  }
  const gate = await rehearsalGate(api, record.rehearsal_commit);
  if (gate.changed.length)
    throw new PauseError(
      `the rehearsal is invalidated: ${gate.changed.join(", ")} changed on live main ${gate.live}` +
        (options.afterSwitch
          ? "; flip back (REPOSITORY-SETTINGS, abort after O-H4) before resuming"
          : "; resume and repeat the pre-switch gate"),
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
  if (!/^[0-9a-f]{40}$/u.test(rehearsal))
    throw new PauseError("--rehearsal-commit must be a full commit ID");
  if (existsSync(file)) throw new PauseError(`${file} exists; resume or remove it first`);
  const initial: Record<string, string> = {};
  for (const writer of heldWriters) {
    initial[writer] = await workflowState(api, writer);
    if (initial[writer] === "active")
      throw new PauseError(`${writer} is active, but it must stay held through the switch`);
  }
  for (const publisher of publishers) initial[publisher] = await workflowState(api, publisher);
  const record: PauseRecord = {
    schema_version: 1,
    started_at: (options.now?.() ?? new Date()).toISOString(),
    rehearsal_commit: rehearsal,
    initial,
    disabled_by_pause: [],
    tags: await releaseTags(api),
    epochs: [],
  };
  saveRecord(file, record);
  for (const publisher of publishers) {
    if (initial[publisher] !== "active") {
      log(`${publisher} was already ${initial[publisher]}; it is left as it was.`);
      continue;
    }
    await api("PUT", `${workflowPath(publisher)}/disable`);
    record.disabled_by_pause.push(publisher);
    saveRecord(file, record);
    const state = await workflowState(api, publisher);
    if (state === "active") throw new PauseError(`${publisher} still reads active after disable`);
    log(`${publisher}: disabled (${state}).`);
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
  sha: string;
  verdict: "published" | "recover";
  detail: string;
};

/** Each tag created or moved since the snapshot, reconciled against its
 * `app-release.yml` run and its release: a tag whose release was published
 * by a successful run needs nothing; any other needs owner recovery. */
export async function reconcileTags(api: Api, before: Record<string, string>) {
  const after = await releaseTags(api);
  const reports: TagReport[] = [];
  for (const [ref, sha] of Object.entries(after)) {
    if (before[ref] === sha) continue;
    const tag = ref.replace(/^refs\/tags\//u, "");
    const runs = await api(
      "GET",
      `${workflowPath("app-release.yml")}/runs?branch=${encodeURIComponent(tag)}&event=push&per_page=20`,
    );
    const list = isRecord(runs) && Array.isArray(runs.workflow_runs) ? runs.workflow_runs : null;
    if (!list) throw new PauseError(`the app-release runs of ${tag} are unreadable`);
    const succeeded = list.some(
      (run) => isRecord(run) && run.head_sha === sha && run.conclusion === "success",
    );
    let release: unknown = null;
    try {
      release = await api("GET", `/repos/${repository}/releases/tags/${encodeURIComponent(tag)}`);
    } catch (error) {
      if (!/returned 404$/u.test(errorMessage(error))) throw error;
    }
    const published =
      isRecord(release) &&
      release.draft === false &&
      Array.isArray(release.assets) &&
      release.assets.length > 0;
    reports.push(
      succeeded && published
        ? {
            tag,
            sha,
            verdict: "published",
            detail: "app-release run succeeded and the release has assets; check its feed entry",
          }
        : {
            tag,
            sha,
            verdict: "recover",
            detail: `${succeeded ? "run succeeded" : "no successful app-release run for this commit"}, ${published ? "release published" : "release missing, draft or without assets"}`,
          },
    );
  }
  return reports;
}

export async function resume(
  api: Api,
  file: string,
  options: { accept?: string | undefined; log?: (line: string) => void } = {},
) {
  const log = options.log ?? console.log;
  const record = readRecord(file);
  for (const file_ of [...publishers, ...heldWriters]) {
    const running = await activeRuns(api, file_);
    if (running) throw new PauseError(`${file_} has ${running} run(s) not completed`);
  }
  // An invalidated rehearsal is fine to resume from only while the branch
  // source still serves: after the switch it needs the flip-back first.
  const gate = await rehearsalGate(api, record.rehearsal_commit);
  const { build_type: build, tip } = await verifyEpoch(api, record, "resume", {
    accept: options.accept,
  });
  saveRecord(file, record);
  if (gate.changed.length) {
    if (build === "workflow")
      throw new PauseError(
        `the rehearsal is invalidated (${gate.changed.join(", ")}) and the Actions source serves; flip back before resuming`,
      );
    log(
      `::warning title=Pages gate::${gate.changed.join(", ")} changed since the rehearsal; repeat the pre-switch gate before the next attempt.`,
    );
  }
  log(`Pages source: ${build}; pages-state tip ${tip}; live main ${gate.live}.`);
  for (const publisher of record.disabled_by_pause) {
    await api("PUT", `${workflowPath(publisher)}/enable`);
    const state = await workflowState(api, publisher);
    if (state !== "active") throw new PauseError(`${publisher} reads ${state} after enable`);
    log(`${publisher}: enabled.`);
  }
  for (const publisher of publishers)
    if (!record.disabled_by_pause.includes(publisher))
      log(`${publisher}: left ${record.initial[publisher]}, as it was before the pause.`);
  for (const writer of heldWriters) {
    const state = await workflowState(api, writer);
    if (state === "active") throw new PauseError(`${writer} became active; its hold was lost`);
    log(`${writer}: still held (${state}).`);
  }
  const tags = await reconcileTags(api, record.tags);
  for (const report of tags)
    log(
      `${report.verdict === "recover" ? "::error title=Release tag::" : ""}${report.tag} (${report.sha}): ${report.verdict}: ${report.detail}`,
    );
  if (!tags.length) log("No release tag was created or moved during the pause.");
  return tags;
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
    },
  });
  const file = path.resolve(values.record ?? "pages-publishing-pause.json");
  const api = restApi();
  const command = positionals[0];
  if (command === "pause") {
    await pause(api, file, values["rehearsal-commit"] ?? "", {
      waitMinutes: values["wait-minutes"] ? Number(values["wait-minutes"]) : 30,
    });
  } else if (command === "check") {
    const record = readRecord(file);
    await checkPause(api, record, {
      afterSwitch: values["after-switch"] ?? false,
      accept: values["accept-tip"],
      step: values["after-switch"] ? "check after the switch" : "check",
    });
    saveRecord(file, record);
  } else if (command === "resume") {
    const tags = await resume(api, file, { accept: values["accept-tip"] });
    if (tags.some((report) => report.verdict === "recover")) process.exitCode = 2;
  } else
    throw new PauseError("usage: pages-publishing-pause.mts pause|check|resume --record <file>");
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    await main(process.argv.slice(2));
  } catch (error) {
    console.log(`::error title=Publishing pause::${errorMessage(error)}`);
    process.exitCode = 1;
  }
}
