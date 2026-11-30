import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { execFileSync } from "node:child_process";
import {
  type Api,
  type Git,
  type PauseRecord,
  checkPause,
  controllers,
  followTags,
  heldWriters,
  localGit,
  pagesPaths,
  pause,
  PauseError,
  publishers,
  readRecord,
  reconcileProducers,
  resume,
} from "./pages-publishing-pause.mts";

const base = "0".repeat(40);
const rehearsal = "a".repeat(40);
const repo = "/repos/boburning/portcove";

type Run = { id: number; head_sha: string; status: string; conclusion: string | null };

/** A GitHub stand-in: workflow states and run counts, a linear `main` history
 * with the newest commit per path, release tags (lightweight or annotated),
 * runs per tag, releases, the Pages source and the `pages-state` tip. */
function fakeGitHub() {
  const state: Record<string, string> = Object.fromEntries(
    [...publishers, ...heldWriters, ...controllers].map((file) => [file, "active"]),
  );
  state["application-update-production.yml"] = "disabled_manually";
  const running: Record<string, number> = {};
  const failing = new Set<string>();
  const history = [base, rehearsal];
  const touches: Record<string, string[]> = {};
  let gitBroken = false;
  let spanPages = false;
  let main = rehearsal;
  let build = "legacy";
  let tip = "c".repeat(40);
  let ignoreDisable = false;
  let loseDisableResponse = false;
  const tags: Record<string, string> = { "refs/tags/v0.1.0": "1".repeat(40) };
  const tagObjects: Record<string, { sha: string; type: string }> = {};
  const tagRuns: Record<string, Run[]> = {};
  const releases: Record<string, unknown> = {};
  const calls: string[] = [];
  // GitHub's clock (B1): each read returns the time, then advances it by the
  // step. By default every read is 11 minutes later, so a quiet period
  // anchored on one read has passed by the next.
  let clock = Date.parse("2026-11-30T10:00:00Z");
  let clockStep = 11 * 60_000;
  let onEnable: (file: string) => void = () => {};
  const unreadableAfterEnable = new Set<string>();
  const unreadable = new Set<string>();
  const git: Git = {
    fetch: () => {
      if (gitBroken) throw new PauseError("could not fetch: unreachable");
    },
    isAncestor: (a, b) => {
      const ia = history.indexOf(a);
      const ib = history.indexOf(b);
      return ia >= 0 && ib >= 0 && ia <= ib;
    },
    touching: (from, to, paths) => {
      const commits = history.slice(history.indexOf(from) + 1, history.indexOf(to) + 1);
      const reviewed = new Set(paths);
      return [
        ...new Set(commits.flatMap((sha) => (touches[sha] ?? []).filter((f) => reviewed.has(f)))),
      ];
    },
  };
  const api: Api = (method, pathname) => {
    calls.push(`${method} ${pathname}`);
    if (failing.has(pathname.split("?")[0]!))
      return Promise.reject(new PauseError(`${method} ${pathname} returned 502`));
    const workflow = /\/actions\/workflows\/([^/?]+)(\/[a-z]+)?(?:\?(.*))?$/u.exec(pathname);
    if (workflow) {
      const [, file, action, query] = workflow as unknown as [string, string, string?, string?];
      if (action === "/disable") {
        if (!ignoreDisable) state[file] = "disabled_manually";
        return loseDisableResponse
          ? Promise.reject(new PauseError(`${method} ${pathname} failed: socket hang up`))
          : Promise.resolve(null);
      }
      if (action === "/enable") {
        state[file] = "active";
        onEnable(file);
        if (unreadableAfterEnable.delete(file)) unreadable.add(file);
        return Promise.resolve(null);
      }
      if (action === "/runs") {
        const params = new URLSearchParams(query);
        const branch = params.get("branch");
        if (branch) return Promise.resolve({ workflow_runs: tagRuns[branch] ?? [] });
        // Exact per-workflow count for one status (the fallback).
        return Promise.resolve({
          total_count: params.get("status") === "in_progress" ? (running[file] ?? 0) : 0,
          workflow_runs: [],
        });
      }
      if (unreadable.delete(file))
        return Promise.reject(new PauseError(`${method} ${pathname} returned 502`));
      return Promise.resolve({ state: state[file] });
    }
    if (pathname === `${repo}/commits/main`) return Promise.resolve({ sha: main });
    if (pathname.startsWith(`${repo}/actions/runs?`)) {
      // Repository-wide, one status per request; only in_progress carries runs here.
      const params = new URLSearchParams(pathname.split("?")[1]);
      let id = 1000;
      const runs =
        params.get("status") === "in_progress"
          ? Object.entries(running).flatMap(([file, count]) =>
              Array.from({ length: count }, () => ({
                id: id++,
                path: `.github/workflows/${file}`,
              })),
            )
          : [];
      // spanPages: the status reports more runs than its first page holds
      // (one of ours moved to a later page as another run completed).
      return Promise.resolve({
        total_count: runs.length + (spanPages ? 150 : 0),
        workflow_runs: spanPages ? runs.slice(1) : runs,
      });
    }
    if (pathname === `${repo}/git/matching-refs/tags/v`)
      return Promise.resolve(Object.entries(tags).map(([ref, sha]) => ({ ref, object: { sha } })));
    const tagObject = /\/git\/tags\/([0-9a-f]+)$/u.exec(pathname);
    if (tagObject) {
      const value = tagObjects[tagObject[1]!];
      return value
        ? Promise.resolve({ object: value })
        : Promise.reject(new PauseError("GET returned 404"));
    }
    const release = /\/releases\/tags\/(.+)$/u.exec(pathname);
    if (release) {
      const value = releases[decodeURIComponent(release[1]!)];
      return value ? Promise.resolve(value) : Promise.reject(new PauseError("GET returned 404"));
    }
    if (pathname === `${repo}/git/ref/heads/pages-state`)
      return Promise.resolve({ object: { sha: tip } });
    if (pathname === `${repo}/pages`) return Promise.resolve({ build_type: build });
    return Promise.reject(new PauseError(`unexpected ${method} ${pathname}`));
  };
  api.serverTime = () => {
    calls.push("clock");
    const now = clock;
    clock += clockStep;
    return Promise.resolve(new Date(now));
  };
  return {
    api,
    git,
    state,
    running,
    failing,
    tags,
    tagObjects,
    tagRuns,
    releases,
    calls,
    /** Sets GitHub's clock and how far each read advances it. */
    setClock: (iso: string, step = 0) => {
      clock = Date.parse(iso);
      clockStep = step;
    },
    /** A new commit on main touching `files`. */
    commit: (sha: string, files: string[] = []) => {
      history.push(sha);
      touches[sha] = files;
      main = sha;
    },
    breakGit: () => (gitBroken = true),
    spanPages: () => (spanPages = true),
    diverge: (sha: string) => (main = sha),
    setBuild: (value: string) => (build = value),
    setTip: (value: string) => (tip = value),
    ignoreDisable: () => (ignoreDisable = true),
    loseDisableResponse: () => (loseDisableResponse = true),
    onEnable: (hook: (file: string) => void) => (onEnable = hook),
    /** The next state read of `file` after its enable fails. */
    unreadableAfterEnable: (file: string) => unreadableAfterEnable.add(file),
  };
}

const quiet = () => {};
const noWait = () => Promise.resolve();
const recordFile = () =>
  path.join(mkdtempSync(path.join(os.tmpdir(), "pages-pause-")), "pause.json");
const enables = (calls: string[]) => calls.filter((call) => call.endsWith("/enable"));

void test("pause records intent before each disable, reads it back, waits for runs and keeps holds", async () => {
  const gh = fakeGitHub();
  gh.state["withdraw-release.yml"] = "disabled_manually"; // held before the pause
  gh.running["catalog-publish.yml"] = 1;
  const file = recordFile();
  let polls = 0;
  await pause(gh.api, file, rehearsal, {
    git: gh.git,
    log: quiet,
    sleep: () => {
      polls += 1;
      gh.running["catalog-publish.yml"] = 0;
      return Promise.resolve();
    },
  });
  assert.equal(polls, 1, "waited for the in-progress run");
  const record = readRecord(file);
  assert.equal(record.schema_version, 3);
  assert.deepEqual(record.disabled_by_pause, [
    "catalog-publish.yml",
    "catalog-publish-after-observation.yml",
    "nightly-preview.yml",
    "app-release.yml",
  ]);
  assert.equal(record.initial["withdraw-release.yml"], "disabled_manually");
  assert.equal(record.initial["application-update-production.yml"], "disabled_manually");
  assert.deepEqual(record.tags, { "refs/tags/v0.1.0": "1".repeat(40) });
  assert.ok(!gh.calls.some((call) => call.includes("withdraw-release.yml/disable")));
  assert.ok(!gh.calls.some((call) => call.includes("application-update-production.yml/disable")));
  rmSync(path.dirname(file), { recursive: true, force: true });
});

void test("a lost disable response leaves the journal owning the publisher, and the abort restores it", async () => {
  const gh = fakeGitHub();
  gh.loseDisableResponse();
  const file = recordFile();
  await assert.rejects(
    pause(gh.api, file, rehearsal, { git: gh.git, log: quiet }),
    /socket hang up/u,
  );
  assert.equal(gh.state["catalog-publish.yml"], "disabled_manually", "GitHub applied it");
  assert.deepEqual(readRecord(file).disabled_by_pause, ["catalog-publish.yml"]);
  await resume(gh.api, file, { git: gh.git, abort: true, log: quiet });
  assert.equal(gh.state["catalog-publish.yml"], "active");
  assert.deepEqual(enables(gh.calls), [
    "PUT /repos/boburning/portcove/actions/workflows/catalog-publish.yml/enable",
  ]);
});

void test("pause fails closed on a disable that did not take, an unreadable answer or a writer that is not held", async () => {
  const ignored = fakeGitHub();
  ignored.ignoreDisable();
  await assert.rejects(
    pause(ignored.api, recordFile(), rehearsal, { git: ignored.git, log: quiet }),
    /catalog-publish\.yml still reads active after disable/u,
  );
  // A run-list read that fails is never an empty queue.
  const unreadable = fakeGitHub();
  unreadable.failing.add(`${repo}/actions/runs`);
  await assert.rejects(
    pause(unreadable.api, recordFile(), rehearsal, {
      git: unreadable.git,
      log: quiet,
      sleep: noWait,
    }),
    /actions\/runs\?status=requested&per_page=100 returned 502/u,
  );
  // Only the operator's explicit disable is an existing hold.
  for (const held of ["active", "disabled_inactivity"]) {
    const unheld = fakeGitHub();
    unheld.state["application-update-production.yml"] = held;
    await assert.rejects(
      pause(unheld.api, recordFile(), rehearsal, { git: unheld.git, log: quiet }),
      new RegExp(
        `application-update-production\\.yml is ${held}, but it must be held \\(disabled_manually\\)`,
        "u",
      ),
    );
    assert.ok(!unheld.calls.some((call) => call.endsWith("/disable")));
  }
  const noState = fakeGitHub();
  noState.failing.add(`${repo}/actions/workflows/app-release.yml`);
  await assert.rejects(
    pause(noState.api, recordFile(), rehearsal, { git: noState.git, log: quiet }),
    /returned 502/u,
  );
  // A held writer with a run in flight stops the pause before anything is disabled.
  const busy = fakeGitHub();
  busy.running["application-update-production.yml"] = 1;
  await assert.rejects(
    pause(busy.api, recordFile(), rehearsal, { git: busy.git, log: quiet }),
    /application-update-production\.yml has 1 run/u,
  );
  assert.ok(!busy.calls.some((call) => call.endsWith("/disable")));
  const file = recordFile();
  writeFileSync(file, "{}");
  await assert.rejects(pause(fakeGitHub().api, file, rehearsal, { log: quiet }), /exists/u);
});

void test("the gate inspects each reviewed path's history: a revert, a rename and divergence all invalidate", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  const record = readRecord(file);
  // Unrelated merges keep the rehearsal valid.
  gh.commit("b".repeat(40), ["crates/portcove-core/catalog/catalog.json"]);
  assert.equal(
    (await checkPause(gh.api, record, { git: gh.git, log: quiet })).live,
    "b".repeat(40),
  );
  // A reviewed-path change followed by its revert leaves no net change but still counts.
  gh.commit("d".repeat(40), ["scripts/pages-site.mts"]);
  gh.commit("e".repeat(40), ["scripts/pages-site.mts"]);
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet, afterSwitch: true }),
    /scripts\/pages-site\.mts changed on live main e{40} after it; flip back/u,
  );
  // A rename away from a reviewed path touches that path.
  const renamed = fakeGitHub();
  const renamedFile = recordFile();
  await pause(renamed.api, renamedFile, rehearsal, { git: renamed.git, log: quiet });
  renamed.commit("f".repeat(40), [".github/workflows/pages-deploy.yml", "x.yml"]);
  await assert.rejects(
    checkPause(renamed.api, readRecord(renamedFile), { git: renamed.git, log: quiet }),
    /pages-deploy\.yml/u,
  );
  // A main that does not descend from the rehearsal fails.
  const diverged = fakeGitHub();
  const divergedFile = recordFile();
  await pause(diverged.api, divergedFile, rehearsal, { git: diverged.git, log: quiet });
  diverged.diverge("9".repeat(40));
  await assert.rejects(
    checkPause(diverged.api, readRecord(divergedFile), { git: diverged.git, log: quiet }),
    /not a descendant/u,
  );
  // An unreadable history is inconclusive, never a pass.
  const blind = fakeGitHub();
  const blindFile = recordFile();
  await pause(blind.api, blindFile, rehearsal, { git: blind.git, log: quiet });
  blind.commit("b".repeat(40), []);
  blind.breakGit();
  await assert.rejects(
    checkPause(blind.api, readRecord(blindFile), { git: blind.git, log: quiet }),
    /could not fetch/u,
  );
});

void test("check refuses a re-enabled publisher or a changed hold", async () => {
  const gh = fakeGitHub();
  gh.state["withdraw-release.yml"] = "disabled_inactivity";
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  const record = readRecord(file);
  gh.state["nightly-preview.yml"] = "active";
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet }),
    /nightly-preview\.yml is active/u,
  );
  gh.state["nightly-preview.yml"] = "disabled_manually";
  gh.state["withdraw-release.yml"] = "disabled_manually";
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet }),
    /withdraw-release\.yml reads disabled_manually, but it was disabled_inactivity/u,
  );
  gh.state["withdraw-release.yml"] = "disabled_inactivity";
  gh.state["application-update-production.yml"] = "disabled_inactivity";
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet }),
    /recorded hold is disabled_manually/u,
  );
});

void test("every transition drains pages-deploy.yml and verifies the Pages source and pages-state tip", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  gh.running["pages-deploy.yml"] = 1;
  let polls = 0;
  await pause(gh.api, file, rehearsal, {
    git: gh.git,
    log: quiet,
    sleep: () => {
      polls += 1;
      gh.running["pages-deploy.yml"] = 0;
      return Promise.resolve();
    },
  });
  assert.equal(polls, 1);
  assert.equal(gh.state["pages-deploy.yml"], "active", "the controller stays enabled");
  const record = readRecord(file);
  assert.deepEqual(
    record.epochs.map(({ step, build_type, tip }) => [step, build_type, tip]),
    [["pause", "legacy", "c".repeat(40)]],
  );
  gh.running["pages-deploy.yml"] = 1;
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet }),
    /runs not completed: pages-deploy\.yml \(1\)/u,
  );
  gh.running["pages-deploy.yml"] = 0;
  gh.setTip("d".repeat(40));
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet }),
    /pages-state moved from c{40} \(pause\) to d{40}/u,
  );
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet, accept: "e".repeat(40) }),
    /pages-state moved/u,
  );
  await assert.rejects(
    checkPause(gh.api, record, {
      git: gh.git,
      log: quiet,
      afterSwitch: true,
      accept: "d".repeat(40),
    }),
    /the Pages source is legacy, but workflow is expected/u,
  );
  gh.setBuild("workflow");
  await checkPause(gh.api, record, {
    git: gh.git,
    log: quiet,
    afterSwitch: true,
    accept: "d".repeat(40),
  });
  assert.equal(record.epochs.at(-1)?.tip, "d".repeat(40));
  await assert.rejects(
    checkPause(gh.api, record, {
      git: gh.git,
      log: quiet,
      afterSwitch: true,
      accept: "e".repeat(40),
    }),
    /is not the pages-state tip/u,
  );
  gh.failing.add(`${repo}/git/ref/heads/pages-state`);
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet, afterSwitch: true }),
    /returned 502/u,
  );
});

void test("resume verifies the exact holds and the journal before the first enable, and catches up only what it re-enabled", async () => {
  // A held writer that changed state stops resume before any enable.
  const changed = fakeGitHub();
  const changedFile = recordFile();
  await pause(changed.api, changedFile, rehearsal, { git: changed.git, log: quiet });
  changed.state["application-update-production.yml"] = "disabled_inactivity";
  await assert.rejects(
    resume(changed.api, changedFile, { git: changed.git, abort: true, log: quiet }),
    /recorded hold is disabled_manually/u,
  );
  assert.deepEqual(enables(changed.calls), []);
  // A journal claiming a publisher that was not active when the pause began is refused.
  const tampered = fakeGitHub();
  tampered.state["withdraw-release.yml"] = "disabled_manually";
  const tamperedFile = recordFile();
  await pause(tampered.api, tamperedFile, rehearsal, { git: tampered.git, log: quiet });
  const record = JSON.parse(readFileSync(tamperedFile, "utf8")) as PauseRecord;
  record.disabled_by_pause.push("withdraw-release.yml");
  writeFileSync(tamperedFile, JSON.stringify(record));
  await assert.rejects(
    resume(tampered.api, tamperedFile, { git: tampered.git, abort: true, log: quiet }),
    /withdraw-release\.yml is not a publisher this pause could own/u,
  );
  assert.deepEqual(enables(tampered.calls), []);
  // Catch-up follows the saved ownership: a catalog publisher held before stays unprompted.
  const held = fakeGitHub();
  held.state["catalog-publish.yml"] = "disabled_manually";
  const heldFile = recordFile();
  await pause(held.api, heldFile, rehearsal, { git: held.git, log: quiet });
  const { dispatches } = await resume(held.api, heldFile, {
    git: held.git,
    abort: true,
    log: quiet,
  });
  assert.equal(held.state["catalog-publish.yml"], "disabled_manually");
  assert.deepEqual(dispatches, [
    "gh workflow run nightly-preview.yml --ref main   # does nothing if the newest main commit is already tagged",
  ]);
});

void test("forward resume needs the Actions source and a clean gate; an abort needs the branch source and tolerates an inconclusive gate", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  await assert.rejects(
    resume(gh.api, file, { git: gh.git, log: quiet }),
    /the branch source serves; use resume --abort/u,
  );
  gh.setBuild("workflow");
  gh.commit("b".repeat(40), [".github/workflows/catalog-publish.yml"]);
  await assert.rejects(
    resume(gh.api, file, { git: gh.git, log: quiet }),
    /rehearsal is invalidated .*flip back, then resume --abort/u,
  );
  await assert.rejects(
    resume(gh.api, file, { git: gh.git, abort: true, log: quiet }),
    /the Actions source serves; flip back before resume --abort/u,
  );
  assert.deepEqual(enables(gh.calls), []);
  // After the flip-back the abort proceeds even with an unreadable history.
  gh.setBuild("legacy");
  gh.breakGit();
  const lines: string[] = [];
  await resume(gh.api, file, { git: gh.git, abort: true, log: (line) => lines.push(line) });
  assert.equal(gh.state["catalog-publish.yml"], "active");
  assert.ok(lines.some((line) => /the gate is inconclusive/u.test(line)));
  // A clean forward resume under the Actions source.
  const forward = fakeGitHub();
  const forwardFile = recordFile();
  await pause(forward.api, forwardFile, rehearsal, { git: forward.git, log: quiet });
  forward.setBuild("workflow");
  forward.setTip("d".repeat(40));
  await assert.rejects(
    resume(forward.api, forwardFile, { git: forward.git, log: quiet }),
    /pages-state moved/u,
  );
  const { dispatches } = await resume(forward.api, forwardFile, {
    git: forward.git,
    accept: "d".repeat(40),
    log: quiet,
  });
  assert.equal(dispatches[0], "gh workflow run catalog-publish.yml --ref main");
});

void test("resume reconciles each tag delta read through re-enablement: peeled, run waited to terminal, release and feed always read back", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  const commit = (digit: string) => digit.repeat(40);
  // v0.2.0: annotated, released, feed agrees after the run finishes.
  gh.tags["refs/tags/v0.2.0"] = "7".repeat(40);
  gh.tagObjects["7".repeat(40)] = { sha: commit("2"), type: "commit" };
  const v2: Run = { id: 2, head_sha: commit("2"), status: "in_progress", conclusion: null };
  gh.tagRuns["v0.2.0"] = [v2];
  gh.releases["v0.2.0"] = { draft: false, assets: [{ name: "x" }] };
  // v0.3.0: never built (its push event was dropped).
  gh.tags["refs/tags/v0.3.0"] = commit("3");
  // v0.4.0: built, but the beta feed names another version.
  gh.tags["refs/tags/v0.4.0"] = commit("4");
  gh.tagRuns["v0.4.0"] = [
    { id: 4, head_sha: commit("4"), status: "completed", conclusion: "success" },
  ];
  gh.releases["v0.4.0"] = { draft: false, assets: [{ name: "x" }] };
  // v0.5.0: its run failed.
  gh.tags["refs/tags/v0.5.0"] = commit("5");
  gh.tagRuns["v0.5.0"] = [
    { id: 5, head_sha: commit("5"), status: "completed", conclusion: "failure" },
  ];
  // v0.9.0-preview.1: its run failed a final check after publishing release and feed.
  gh.tags["refs/tags/v0.9.0-preview.1"] = commit("9");
  gh.tagRuns["v0.9.0-preview.1"] = [
    { id: 9, head_sha: commit("9"), status: "completed", conclusion: "failure" },
  ];
  gh.releases["v0.9.0-preview.1"] = { draft: false, assets: [{ name: "x" }] };
  // v0.6.0: pushed around the app-release.yml enable, with no run visible. It is
  // captured, but its missing run is not attributed to the disabled window.
  gh.onEnable((file) => {
    if (file === "app-release.yml") gh.tags["refs/tags/v0.6.0"] = commit("6");
  });
  const feeds: Record<string, string> = { beta: "0.2.0", preview: "0.9.0-preview.1" };
  let polls = 0;
  const { reports } = await resume(gh.api, file, {
    git: gh.git,
    abort: true,
    log: quiet,
    feed: (channel) => Promise.resolve(feeds[channel]!),
    sleep: () => {
      polls += 1;
      v2.status = "completed";
      v2.conclusion = "success";
      return Promise.resolve();
    },
  });
  assert.ok(polls >= 2, "waited for v0.2.0's run, and for v0.6.0's run to appear");
  assert.deepEqual(
    reports.map(({ tag, commit: sha, verdict }) => [tag, sha, verdict]),
    [
      ["v0.2.0", commit("2"), "published"],
      ["v0.3.0", commit("3"), "recover"],
      ["v0.4.0", commit("4"), "check"],
      ["v0.5.0", commit("5"), "recover"],
      ["v0.9.0-preview.1", commit("9"), "check"],
      ["v0.6.0", commit("6"), "check"],
    ],
  );
  // An unreadable feed never yields recovery.
  const blind = fakeGitHub();
  const blindFile = recordFile();
  await pause(blind.api, blindFile, rehearsal, { git: blind.git, log: quiet });
  blind.tags["refs/tags/v0.3.0"] = commit("3");
  const unread = await resume(blind.api, blindFile, {
    git: blind.git,
    abort: true,
    log: quiet,
    feed: () => Promise.reject(new PauseError("the beta feed returned 503")),
    sleep: noWait,
  });
  assert.equal(unread.reports[0]?.verdict, "check");
  // A run still going at the deadline is pending, not recovery.
  const slow = fakeGitHub();
  const slowFile = recordFile();
  await pause(slow.api, slowFile, rehearsal, { git: slow.git, log: quiet });
  slow.tags["refs/tags/v0.7.0"] = commit("8");
  slow.tagRuns["v0.7.0"] = [{ id: 8, head_sha: commit("8"), status: "queued", conclusion: null }];
  const pending = await resume(slow.api, slowFile, {
    git: slow.git,
    abort: true,
    log: quiet,
    waitMinutes: 0,
  });
  assert.equal(pending.reports[0]?.verdict, "pending");
});

void test("an ambiguous tag whose run appears after the enable is reconciled from that run", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  const late = "e".repeat(40);
  gh.onEnable((workflow) => {
    if (workflow === "app-release.yml") gh.tags["refs/tags/v0.6.1-preview.1"] = late;
  });
  gh.releases["v0.6.1-preview.1"] = { draft: false, assets: [{ name: "x" }] };
  let polls = 0;
  const { reports } = await resume(gh.api, file, {
    git: gh.git,
    abort: true,
    log: quiet,
    feed: () => Promise.resolve("0.6.1-preview.1"),
    sleep: () => {
      polls += 1;
      if (polls === 2)
        gh.tagRuns["v0.6.1-preview.1"] = [
          { id: 61, head_sha: late, status: "completed", conclusion: "success" },
        ];
      return Promise.resolve();
    },
  });
  assert.equal(polls, 2, "waited for the run to appear");
  assert.deepEqual(
    reports.map(({ tag, verdict }) => [tag, verdict]),
    [["v0.6.1-preview.1", "published"]],
  );
  assert.deepEqual(readRecord(file).restoration?.tag_delta, {
    "refs/tags/v0.6.1-preview.1": { object: late, window: "ambiguous" },
  });
});

void test("completed restores survive a retry, and follow-up after restoration is read-only", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  // The third enable fails: the first two are restored and journaled.
  gh.failing.add(`${repo}/actions/workflows/nightly-preview.yml/enable`);
  await assert.rejects(
    resume(gh.api, file, { git: gh.git, abort: true, log: quiet }),
    /returned 502/u,
  );
  assert.deepEqual(readRecord(file).restored, [
    "catalog-publish.yml",
    "catalog-publish-after-observation.yml",
  ]);
  // An operator places a separate hold on a restored publisher before the retry.
  gh.state["catalog-publish.yml"] = "disabled_manually";
  gh.failing.clear();
  // The failed enable request is uncertain: a retry needs the operator's decision.
  assert.equal(readRecord(file).pending_enable, "nightly-preview.yml");
  await assert.rejects(
    resume(gh.api, file, { git: gh.git, abort: true, log: quiet }),
    /enable of nightly-preview\.yml was requested but not confirmed/u,
  );
  gh.calls.length = 0;
  const { dispatches } = await resume(gh.api, file, {
    git: gh.git,
    abort: true,
    pending: "retry",
    log: quiet,
  });
  assert.equal(gh.state["catalog-publish.yml"], "disabled_manually", "the separate hold stands");
  assert.deepEqual(enables(gh.calls), [
    `PUT ${repo}/actions/workflows/nightly-preview.yml/enable`,
    `PUT ${repo}/actions/workflows/app-release.yml/enable`,
    `PUT ${repo}/actions/workflows/withdraw-release.yml/enable`,
  ]);
  assert.equal(dispatches.length, 2);
  // Restoration is complete: resume refuses, and tag follow-up writes nothing.
  await assert.rejects(
    resume(gh.api, file, { git: gh.git, abort: true, log: quiet }),
    /restoration completed at .*use the read-only tags command/u,
  );
  gh.calls.length = 0;
  await followTags(gh.api, readRecord(file), { log: quiet });
  assert.ok(gh.calls.every((call) => call.startsWith("GET ")));
});

void test("an enable that applied but could not be read back is never replayed over a later hold", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  gh.unreadableAfterEnable("nightly-preview.yml");
  await assert.rejects(
    resume(gh.api, file, { git: gh.git, abort: true, log: quiet }),
    /returned 502/u,
  );
  assert.equal(gh.state["nightly-preview.yml"], "active", "GitHub applied the enable");
  assert.equal(readRecord(file).pending_enable, "nightly-preview.yml");
  // An operator holds it again; the retry settles the uncertain enable as restored.
  gh.state["nightly-preview.yml"] = "disabled_manually";
  gh.calls.length = 0;
  await resume(gh.api, file, { git: gh.git, abort: true, pending: "restored", log: quiet });
  assert.equal(gh.state["nightly-preview.yml"], "disabled_manually", "the later hold stands");
  assert.ok(!enables(gh.calls).some((call) => call.includes("nightly-preview.yml")));
  assert.ok(readRecord(file).restored.includes("nightly-preview.yml"));
});

void test("without a proven disabled interval for app-release.yml every new tag stays ambiguous", async () => {
  // The pause stops at its first disable, before app-release.yml was ever disabled.
  const gh = fakeGitHub();
  gh.loseDisableResponse();
  const file = recordFile();
  await assert.rejects(
    pause(gh.api, file, rehearsal, { git: gh.git, log: quiet }),
    /socket hang up/u,
  );
  assert.equal(readRecord(file).release_disabled, undefined);
  gh.tags["refs/tags/v0.3.0"] = "3".repeat(40); // its run may simply not be visible yet
  const { reports } = await resume(gh.api, file, {
    git: gh.git,
    abort: true,
    log: quiet,
    feed: () => Promise.resolve("0.1.0"),
    sleep: noWait,
  });
  assert.deepEqual(
    reports.map(({ tag, verdict }) => [tag, verdict]),
    [["v0.3.0", "check"]],
  );
  assert.equal(readRecord(file).restoration?.tag_delta["refs/tags/v0.3.0"]?.window, "ambiguous");
  // With a completed pause the interval is proven, and the same tag is disabled-window.
  const proven = fakeGitHub();
  const provenFile = recordFile();
  await pause(proven.api, provenFile, rehearsal, { git: proven.git, log: quiet });
  assert.ok(readRecord(provenFile).release_disabled);
  proven.tags["refs/tags/v0.3.0"] = "3".repeat(40);
  const settled = await resume(proven.api, provenFile, {
    git: proven.git,
    abort: true,
    log: quiet,
    feed: () => Promise.resolve("0.1.0"),
    sleep: noWait,
  });
  assert.equal(settled.reports[0]?.verdict, "recover");
});

/** Module specifiers a source loads: static `import … from` and `export … from`,
 * side-effect `import "./x"`, and `import()` with a literal specifier (quoted,
 * or a template literal without substitutions). A computed `import()` cannot be
 * resolved statically, so it fails the test instead of being skipped. */
function importSpecifiers(source: string) {
  const specifiers: string[] = [];
  for (const match of source.matchAll(
    /(?:\bfrom\s+|\bimport\s+|\bimport\s*\(\s*)(?:(["'])([^"'\n]+)\1|`([^`$\n]+)`)/gu,
  ))
    specifiers.push(match[2] ?? match[3]!);
  const computed = /\bimport\s*\(\s*(?!["'][^"'\n]+["']\s*\)|`[^`$\n]+`\s*\))/u.exec(source);
  assert.equal(computed, null, `a computed import() cannot be resolved: ${computed?.[0]}`);
  return specifiers;
}

void test("the import scan covers static, re-export, side-effect and literal dynamic imports", () => {
  assert.deepEqual(
    importSpecifiers(
      [
        'import { a } from "./a.mts";',
        "export { b } from './b.mts';",
        'import "./side-effect.mts";',
        "import './single.mts';",
        'const c = await import("./c.mts");',
        "const d = await import(`./d.mts`);",
        'import type { E } from "./e.mts";',
      ].join("\n"),
    ),
    ["./a.mts", "./b.mts", "./side-effect.mts", "./single.mts", "./c.mts", "./d.mts", "./e.mts"],
  );
  assert.throws(() => importSpecifiers("await import(name);"), /computed import\(\)/u);
  assert.throws(() => importSpecifiers("await import(`./${name}.mts`);"), /computed import\(\)/u);
});

void test("the gate paths are exactly the Pages workflows, the runtime manifests and the import closure of pages-site.mts", () => {
  const root = path.resolve(import.meta.dirname, "..");
  const closure = new Set<string>();
  const external = new Set<string>();
  const queue = ["scripts/pages-site.mts"];
  while (queue.length) {
    const file = queue.pop()!;
    if (closure.has(file)) continue;
    closure.add(file);
    const source = readFileSync(path.join(root, file), "utf8");
    for (const specifier of importSpecifiers(source)) {
      if (specifier.startsWith(".")) {
        const target = path.posix.normalize(path.posix.join(path.posix.dirname(file), specifier));
        assert.ok(existsSync(path.join(root, target)), `${file} imports a missing ${specifier}`);
        queue.push(target);
      } else if (!specifier.startsWith("node:")) external.add(specifier);
    }
  }
  const expected = new Set([
    ...closure,
    ".github/actions/pages-generation/action.yml",
    ".github/workflows/app-release-build.yml",
    ".github/workflows/app-release.yml",
    ".github/workflows/catalog-publish.yml",
    ".github/workflows/nightly-preview.yml",
    ".github/workflows/pages-deploy.yml",
    ".github/workflows/withdraw-release.yml",
    ".node-version",
    // npm packages in the closure make the manifests part of what runs.
    ...(external.size ? ["package.json", "pnpm-lock.yaml"] : []),
  ]);
  assert.ok(closure.has("scripts/catalog-publish.mts") && closure.has("scripts/app-release.mts"));
  assert.deepEqual([...pagesPaths].sort(), [...expected].sort());
  for (const file of pagesPaths) assert.ok(existsSync(path.join(root, file)), file);
});

void test("the local gate reads real history: reverts, renames and merges count; divergence and gaps fail", () => {
  const scratch = mkdtempSync(path.join(os.tmpdir(), "pages-gate-"));
  const run = (cwd: string, ...args: string[]) =>
    execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  try {
    const origin = path.join(scratch, "origin.git");
    const work = path.join(scratch, "work");
    run(scratch, "init", "--quiet", "--bare", origin);
    run(scratch, "clone", "--quiet", origin, work);
    for (const [key, value] of [
      ["user.name", "t"],
      ["user.email", "t@example.invalid"],
      ["commit.gpgsign", "false"],
    ] as const)
      run(work, "config", key, value);
    const commit = (file: string, text: string) => {
      mkdirSync(path.dirname(path.join(work, file)), { recursive: true });
      writeFileSync(path.join(work, file), text);
      run(work, "add", "-A");
      run(work, "commit", "--quiet", "-m", file);
      return run(work, "rev-parse", "HEAD");
    };
    commit("scripts/pages-site.mts", "one");
    const rehearsalCommit = commit("README.md", "unrelated");
    // A clone that has only the rehearsal; the live commits arrive by fetch.
    run(work, "push", "--quiet", "origin", "HEAD:refs/heads/main");
    const lead = path.join(scratch, "lead");
    run(scratch, "clone", "--quiet", origin, lead);
    commit("docs/other.md", "unrelated");
    commit("scripts/pages-site.mts", "two");
    const reverted = commit("scripts/pages-site.mts", "one");
    run(work, "push", "--quiet", "origin", "HEAD:refs/heads/main");
    const git = localGit(lead);
    git.fetch(reverted);
    assert.ok(git.isAncestor(rehearsalCommit, reverted));
    assert.deepEqual(git.touching(rehearsalCommit, reverted, pagesPaths), [
      "scripts/pages-site.mts",
    ]);
    // A rename away from a reviewed path names it.
    run(work, "mv", "scripts/pages-site.mts", "scripts/moved.mts");
    run(work, "commit", "--quiet", "-m", "rename");
    const renamed = run(work, "rev-parse", "HEAD");
    run(work, "push", "--quiet", "origin", "HEAD:refs/heads/main");
    git.fetch(renamed);
    assert.deepEqual(git.touching(reverted, renamed, pagesPaths), ["scripts/pages-site.mts"]);
    // A merged topic that changes a reviewed path and restores it: a
    // path-limited log simplifies the topic away; the gate must not.
    const topicBase = commit(".node-version", "22");
    run(work, "checkout", "--quiet", "-b", "topic");
    commit(".node-version", "24");
    commit(".node-version", "22");
    run(work, "checkout", "--quiet", "-");
    commit("docs/elsewhere.md", "unrelated");
    run(work, "merge", "--quiet", "--no-ff", "-m", "merge topic", "topic");
    const merged = run(work, "rev-parse", "HEAD");
    run(work, "push", "--quiet", "origin", "HEAD:refs/heads/main");
    git.fetch(merged);
    // History simplification prunes the topic from a path-limited log
    // (without -m here; with -m it depends on the git version), so the gate
    // passes no pathspec at all.
    assert.equal(
      run(
        lead,
        "log",
        "--format=",
        "--name-only",
        `${topicBase}..${merged}`,
        "--",
        ".node-version",
      ),
      "",
      "the fixture defeats a path-limited log",
    );
    assert.deepEqual(git.touching(topicBase, merged, pagesPaths), [".node-version"]);
    // Divergence is not ancestry; an unknown commit is unknown, not "no".
    run(work, "checkout", "--quiet", "--orphan", "other");
    const orphan = commit("x.md", "x");
    run(work, "push", "--quiet", "origin", "HEAD:refs/heads/other");
    git.fetch(orphan);
    assert.equal(git.isAncestor(rehearsalCommit, orphan), false);
    assert.throws(() => git.isAncestor(rehearsalCommit, "f".repeat(40)), PauseError);
    assert.throws(() => git.fetch("e".repeat(40)), /could not fetch/u);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

void test("one poll reads six repository-wide status lists, whatever the number of workflows", async () => {
  const gh = fakeGitHub();
  gh.running["catalog-publish.yml"] = 1;
  gh.running["pages-deploy.yml"] = 1;
  let polls = 0;
  let before = 0;
  const perPoll: number[] = [];
  const runsCalls = () => gh.calls.filter((call) => call.includes("/actions/runs?")).length;
  await pause(gh.api, recordFile(), rehearsal, {
    git: gh.git,
    log: quiet,
    sleep: () => {
      polls += 1;
      perPoll.push(runsCalls() - before);
      before = runsCalls();
      if (polls === 2) gh.running["catalog-publish.yml"] = gh.running["pages-deploy.yml"] = 0;
      return Promise.resolve();
    },
  });
  // Each wait-loop poll is one round of the 6 statuses (the first sample also
  // carries the admission check's round).
  assert.deepEqual(perPoll, [12, 6]);
});

void test("a status whose runs span pages falls back to exact per-workflow counts, never a false drain", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  const record = readRecord(file);
  // The run of ours that "moved" off the first page is still counted.
  gh.running["pages-deploy.yml"] = 1;
  gh.spanPages();
  gh.calls.length = 0;
  await assert.rejects(
    checkPause(gh.api, record, { git: gh.git, log: quiet }),
    /runs not completed: pages-deploy\.yml \(1\)/u,
  );
  assert.ok(
    gh.calls.some((call) =>
      call.endsWith("/actions/workflows/pages-deploy.yml/runs?status=in_progress&per_page=1"),
    ),
    "the exact per-workflow count was read",
  );
  // A duplicated run on a single page is inconsistent too.
  const dup = fakeGitHub();
  const dupFile = recordFile();
  await pause(dup.api, dupFile, rehearsal, { git: dup.git, log: quiet });
  dup.running["pages-deploy.yml"] = 1;
  const inner = dup.api;
  const api: Api = async (method, pathname) => {
    const value = await inner(method, pathname);
    if (pathname.includes("/actions/runs?status=in_progress")) {
      const page = value as { total_count: number; workflow_runs: unknown[] };
      return { total_count: 2, workflow_runs: [page.workflow_runs[0], page.workflow_runs[0]] };
    }
    return value;
  };
  api.serverTime = inner.serverTime!;
  await assert.rejects(
    checkPause(api, readRecord(dupFile), { git: dup.git, log: quiet }),
    /runs not completed: pages-deploy\.yml \(1\)/u,
  );
});

void test("B1: the quiet period runs on GitHub's clock from the drain, whatever the run inventory or local clock shows", async () => {
  const gh = fakeGitHub();
  gh.setClock("2026-11-30T10:00:00Z");
  const file = recordFile();
  // pause anchors the quiet period after the drain, then waits it out.
  const log: string[] = [];
  let polls = 0;
  await pause(gh.api, file, rehearsal, {
    git: gh.git,
    log: (line) => log.push(line),
    sleep: () => {
      polls += 1;
      gh.setClock(polls < 10 ? `2026-11-30T10:0${polls}:00Z` : "2026-11-30T10:10:01Z");
      return Promise.resolve();
    },
  });
  const record = readRecord(file);
  // The Date header has whole seconds: the anchor is rounded up.
  assert.equal(record.producers_drained_at, "2026-11-30T10:00:01.000Z");
  assert.equal(polls, 10, "waited the quiet period out");
  assert.equal(
    log.find((line) => line.startsWith("Waiting for")),
    "Waiting for: a reconcile of the last producer runs (until 2026-11-30T10:10:01.000Z, GitHub time)",
  );
  // No run inventory is read. A newly completed retry on a later page, an
  // earlier attempt still due while the latest attempt's reconcile completed,
  // or completions out of order cannot shorten the period: every completion
  // precedes the anchor.
  assert.ok(!gh.calls.some((call) => /status=completed|event=workflow_run/u.test(call)));
  // A check inside the period fails and names the GitHub time it ends; a local
  // clock eleven minutes fast does not shorten it.
  // A record without an anchor (a check is the first to verify the drain).
  const freshRecord = readRecord(file);
  delete freshRecord.producers_drained_at;
  freshRecord.epochs = [];
  const fresh = gh;
  fresh.setClock("2026-11-30T10:00:00Z");
  const localFast = () => new Date("2026-11-30T10:11:00Z");
  await assert.rejects(
    checkPause(fresh.api, freshRecord, { git: fresh.git, log: quiet, now: localFast }),
    /the producers drained at 2026-11-30T10:00:01\.000Z \(GitHub time\), and a reconcile their last runs start may appear until 2026-11-30T10:10:01\.000Z; repeat this step then/u,
  );
  assert.equal(freshRecord.producers_drained_at, "2026-11-30T10:00:01.000Z", "anchor kept");
  assert.equal(freshRecord.epochs.length, 0, "no epoch while unsettled");
  fresh.setClock("2026-11-30T10:10:00Z");
  await assert.rejects(
    checkPause(fresh.api, freshRecord, { git: fresh.git, log: quiet, now: localFast }),
    /until 2026-11-30T10:10:01\.000Z/u,
  );
  fresh.setClock("2026-11-30T10:10:01Z");
  await checkPause(fresh.api, freshRecord, { git: fresh.git, log: quiet });
  assert.equal(freshRecord.epochs.length, 1);
  // The drain is read after the settle check, so a reconcile that appeared in
  // the period and is still running stops the step.
  fresh.running["pages-deploy.yml"] = 1;
  fresh.calls.length = 0;
  await assert.rejects(
    checkPause(fresh.api, freshRecord, { git: fresh.git, log: quiet }),
    /runs not completed: pages-deploy\.yml \(1\)/u,
  );
  const clockRead = fresh.calls.indexOf("clock");
  const lastDrain = fresh.calls.findLastIndex((call) => call.includes("/actions/runs?status="));
  assert.ok(clockRead >= 0 && lastDrain > clockRead, "the controller drain is read last");
  // Every producer whose completion starts a reconcile is a publisher.
  for (const producer of reconcileProducers)
    assert.ok((publishers as readonly string[]).includes(producer), producer);
});

void test("B1: an active or running producer, or a lost hold, restarts the quiet period in pause and in a persisted check", async () => {
  const { checkRecorded } = await import("./pages-publishing-pause.mts");
  // The looping pause: a producer run seen after the first anchor clears it,
  // and the next confirmed drain takes a fresh one.
  const gh = fakeGitHub();
  gh.setClock("2026-11-30T10:00:00Z");
  const file = recordFile();
  const anchors: (string | undefined)[] = [];
  const waits: string[] = [];
  const steps: (() => void)[] = [
    () => {
      gh.running["catalog-publish.yml"] = 1; // a re-run, against the runbook
      gh.setClock("2026-11-30T10:05:00Z");
    },
    () => {
      gh.running["catalog-publish.yml"] = 0;
      gh.setClock("2026-11-30T10:09:00Z");
    },
    () => gh.setClock("2026-11-30T10:12:00Z"), // past the first anchor's period
    () => gh.setClock("2026-11-30T10:19:01Z"),
  ];
  await pause(gh.api, file, rehearsal, {
    git: gh.git,
    log: (line) => {
      if (line.startsWith("Waiting for")) waits.push(line);
    },
    sleep: () => {
      anchors.push(readRecord(file).producers_drained_at);
      steps.shift()!();
      return Promise.resolve();
    },
  });
  assert.equal(steps.length, 0, "waited through every step");
  assert.deepEqual(anchors, [
    "2026-11-30T10:00:01.000Z",
    undefined, // cleared and persisted while the producer ran
    "2026-11-30T10:09:01.000Z",
    "2026-11-30T10:09:01.000Z",
  ]);
  assert.deepEqual(waits, [
    "Waiting for: a reconcile of the last producer runs (until 2026-11-30T10:10:01.000Z, GitHub time)",
    "Waiting for: catalog-publish.yml (1)",
    "Waiting for: a reconcile of the last producer runs (until 2026-11-30T10:19:01.000Z, GitHub time)",
    "Waiting for: a reconcile of the last producer runs (until 2026-11-30T10:19:01.000Z, GitHub time)",
  ]);
  assert.equal(readRecord(file).producers_drained_at, "2026-11-30T10:09:01.000Z");
  // The persisted standalone check: each observation clears the saved anchor,
  // and a later check after the drain starts a fresh period.
  const observations: [string, () => void, () => void, RegExp][] = [
    [
      "a running producer",
      () => (gh.running["nightly-preview.yml"] = 1),
      () => (gh.running["nightly-preview.yml"] = 0),
      /nightly-preview\.yml has 1 run/u,
    ],
    [
      "an active producer",
      () => (gh.state["withdraw-release.yml"] = "active"),
      () => (gh.state["withdraw-release.yml"] = "disabled_manually"),
      /withdraw-release\.yml is active/u,
    ],
    [
      "a lost hold",
      () => (gh.state["application-update-production.yml"] = "active"),
      () => (gh.state["application-update-production.yml"] = "disabled_manually"),
      /application-update-production\.yml reads active/u,
    ],
  ];
  let hour = 11;
  for (const [name, observe, restore, refusal] of observations) {
    gh.setClock(`2026-11-30T${hour}:00:00Z`);
    await checkRecorded(gh.api, file, { git: gh.git, log: quiet }).catch(() => {});
    assert.ok(readRecord(file).producers_drained_at, `${name}: anchored before`);
    observe();
    await assert.rejects(checkRecorded(gh.api, file, { git: gh.git, log: quiet }), refusal);
    assert.equal(readRecord(file).producers_drained_at, undefined, `${name}: cleared and saved`);
    restore();
    // The previous anchor's period has long passed, but the check after the
    // drain anchors afresh and is unsettled for 10 minutes.
    gh.setClock(`2026-11-30T${hour}:30:00Z`);
    await assert.rejects(
      checkRecorded(gh.api, file, { git: gh.git, log: quiet }),
      new RegExp(`until 2026-11-30T${hour}:40:01\\.000Z`, "u"),
    );
    assert.equal(readRecord(file).producers_drained_at, `2026-11-30T${hour}:30:01.000Z`);
    gh.setClock(`2026-11-30T${hour}:40:01Z`);
    await checkRecorded(gh.api, file, { git: gh.git, log: quiet });
    hour += 1;
  }
});

void test("B1: pause's final check persists a cleared anchor, so a later check re-anchors", async () => {
  const { checkRecorded } = await import("./pages-publishing-pause.mts");
  const gh = fakeGitHub();
  gh.setClock("2026-11-30T10:00:00Z", 11 * 60_000);
  // The wait loop anchors and settles (two clock reads); a producer then
  // starts before the final check, which must clear the anchor and save it.
  let reads = 0;
  const api: Api = (method, pathname) => gh.api(method, pathname);
  api.serverTime = () => {
    reads += 1;
    if (reads === 2) gh.running["catalog-publish.yml"] = 1;
    return gh.api.serverTime!();
  };
  const file = recordFile();
  await assert.rejects(
    pause(api, file, rehearsal, { git: gh.git, log: quiet, sleep: noWait }),
    /catalog-publish\.yml has 1 run/u,
  );
  // Read back from the journal, not from memory.
  assert.equal(readRecord(file).producers_drained_at, undefined);
  // Once the producer finishes, a standalone check anchors afresh and holds.
  gh.running["catalog-publish.yml"] = 0;
  gh.setClock("2026-11-30T11:00:00Z");
  await assert.rejects(
    checkRecorded(api, file, { git: gh.git, log: quiet }),
    /until 2026-11-30T11:10:01\.000Z/u,
  );
  assert.equal(readRecord(file).producers_drained_at, "2026-11-30T11:00:01.000Z");
  gh.setClock("2026-11-30T11:10:01Z");
  await checkRecorded(api, file, { git: gh.git, log: quiet });
});

void test("B1: an unreadable GitHub clock or anchor fails closed", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { git: gh.git, log: quiet });
  const record = readRecord(file);
  const blind: Api = (method, pathname) => gh.api(method, pathname);
  await assert.rejects(
    checkPause(blind, record, { git: gh.git, log: quiet }),
    /GitHub's clock is unavailable/u,
  );
  blind.serverTime = () => Promise.reject(new PauseError("GET /rate_limit returned 502"));
  await assert.rejects(checkPause(blind, record, { git: gh.git, log: quiet }), /returned 502/u);
  const text = JSON.parse(readFileSync(file, "utf8")) as Record<string, unknown>;
  writeFileSync(file, JSON.stringify({ ...text, producers_drained_at: "yesterday" }));
  assert.throws(() => readRecord(file), /producers_drained_at/u);
});

void test("F3: a transient run-list failure is retried within the poll; any other fails at once", async () => {
  const { ApiError, runsInFlight, transientRetryDelays } =
    await import("./pages-publishing-pause.mts");
  const gh = fakeGitHub();
  gh.running["pages-deploy.yml"] = 1;
  const flaky = (statuses: (number | null)[]): Api => {
    const queue = [...statuses];
    return (method, pathname) => {
      if (pathname.includes("/actions/runs?status=requested") && queue.length) {
        const status = queue.shift()!;
        return Promise.reject(new ApiError(`${method} ${pathname} returned ${status}`, status));
      }
      return gh.api(method, pathname);
    };
  };
  for (const statuses of [[503, 403], [null], [429, 502]]) {
    const slept: number[] = [];
    const counts = await runsInFlight(flaky(statuses), controllers, (ms) => {
      slept.push(ms);
      return Promise.resolve();
    });
    assert.deepEqual(counts, { "pages-deploy.yml": 1 });
    assert.deepEqual(slept, transientRetryDelays.slice(0, statuses.length));
  }
  // Exhausted retries fail closed, never an empty queue.
  await assert.rejects(runsInFlight(flaky([503, 503, 503]), controllers, noWait), /returned 503/u);
  // A permanent answer is not retried.
  let slept = 0;
  await assert.rejects(
    runsInFlight(flaky([404]), controllers, () => {
      slept += 1;
      return Promise.resolve();
    }),
    /returned 404/u,
  );
  assert.equal(slept, 0);
});

void test("the REST adapter turns any failed or unreachable answer into a PauseError", async () => {
  const { restApi } = await import("./pages-publishing-pause.mts");
  const { createServer } = await import("node:http");
  const server = createServer((request, response) => {
    if (request.url === "/ok") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end('{"state":"active"}');
    } else {
      response.writeHead(502);
      response.end();
    }
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as { port: number };
  try {
    const api = restApi(`http://127.0.0.1:${port}`, "x");
    assert.deepEqual(await api("GET", "/ok"), { state: "active" });
    await assert.rejects(
      api("GET", "/runs"),
      (error: unknown) =>
        error instanceof PauseError &&
        /returned 502/u.test(error.message) &&
        (error as PauseError & { status?: unknown }).status === 502,
    );
  } finally {
    server.close();
  }
  await assert.rejects(
    restApi("http://127.0.0.1:9", "x")("GET", "/x"),
    (error: unknown) =>
      error instanceof PauseError && (error as PauseError & { status?: unknown }).status === null,
  );
});
