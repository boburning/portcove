import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import {
  type Api,
  type PauseRecord,
  checkPause,
  controllers,
  followTags,
  heldWriters,
  pause,
  PauseError,
  publishers,
  readRecord,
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
  const pathHead: Record<string, string> = {};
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
  let onEnable: (file: string) => void = () => {};
  const unreadableAfterEnable = new Set<string>();
  const unreadable = new Set<string>();
  const relation = (a: string, b: string) => {
    const ia = history.indexOf(a);
    const ib = history.indexOf(b);
    if (ia < 0 || ib < 0) return "diverged";
    return ia === ib ? "identical" : ia < ib ? "ahead" : "behind";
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
        return Promise.resolve({
          total_count: params.get("status") === "in_progress" ? (running[file] ?? 0) : 0,
        });
      }
      if (unreadable.delete(file))
        return Promise.reject(new PauseError(`${method} ${pathname} returned 502`));
      return Promise.resolve({ state: state[file] });
    }
    if (pathname === `${repo}/commits/main`) return Promise.resolve({ sha: main });
    if (pathname.startsWith(`${repo}/commits?`)) {
      const params = new URLSearchParams(pathname.split("?")[1]);
      return Promise.resolve([{ sha: pathHead[params.get("path")!] ?? base }]);
    }
    const compare = /\/compare\/([0-9a-f]+)\.\.\.([0-9a-f]+)$/u.exec(pathname);
    if (compare) return Promise.resolve({ status: relation(compare[1]!, compare[2]!) });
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
  return {
    api,
    state,
    running,
    failing,
    tags,
    tagObjects,
    tagRuns,
    releases,
    calls,
    /** A new commit on main touching `files`. */
    commit: (sha: string, files: string[] = []) => {
      history.push(sha);
      for (const file of files) pathHead[file] = sha;
      main = sha;
    },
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
  await assert.rejects(pause(gh.api, file, rehearsal, { log: quiet }), /socket hang up/u);
  assert.equal(gh.state["catalog-publish.yml"], "disabled_manually", "GitHub applied it");
  assert.deepEqual(readRecord(file).disabled_by_pause, ["catalog-publish.yml"]);
  await resume(gh.api, file, { abort: true, log: quiet });
  assert.equal(gh.state["catalog-publish.yml"], "active");
  assert.deepEqual(enables(gh.calls), [
    "PUT /repos/boburning/portcove/actions/workflows/catalog-publish.yml/enable",
  ]);
});

void test("pause fails closed on a disable that did not take, an unreadable answer or a writer that is not held", async () => {
  const ignored = fakeGitHub();
  ignored.ignoreDisable();
  await assert.rejects(
    pause(ignored.api, recordFile(), rehearsal, { log: quiet }),
    /catalog-publish\.yml still reads active after disable/u,
  );
  // A run-list read that fails is never an empty queue.
  const unreadable = fakeGitHub();
  unreadable.failing.add(`${repo}/actions/workflows/nightly-preview.yml/runs`);
  await assert.rejects(
    pause(unreadable.api, recordFile(), rehearsal, { log: quiet, sleep: noWait }),
    /runs\?status=requested&per_page=1 returned 502/u,
  );
  // Only the operator's explicit disable is an existing hold.
  for (const held of ["active", "disabled_inactivity"]) {
    const unheld = fakeGitHub();
    unheld.state["application-update-production.yml"] = held;
    await assert.rejects(
      pause(unheld.api, recordFile(), rehearsal, { log: quiet }),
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
    pause(noState.api, recordFile(), rehearsal, { log: quiet }),
    /returned 502/u,
  );
  // A held writer with a run in flight stops the pause before anything is disabled.
  const busy = fakeGitHub();
  busy.running["application-update-production.yml"] = 1;
  await assert.rejects(
    pause(busy.api, recordFile(), rehearsal, { log: quiet }),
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
  await pause(gh.api, file, rehearsal, { log: quiet });
  const record = readRecord(file);
  // Unrelated merges keep the rehearsal valid.
  gh.commit("b".repeat(40), ["crates/portcove-core/catalog/catalog.json"]);
  assert.equal((await checkPause(gh.api, record, { log: quiet })).live, "b".repeat(40));
  // A reviewed-path change followed by its revert leaves no net change but still counts.
  gh.commit("d".repeat(40), ["scripts/pages-site.mts"]);
  gh.commit("e".repeat(40), ["scripts/pages-site.mts"]);
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, afterSwitch: true }),
    /scripts\/pages-site\.mts changed on live main e{40} after it; flip back/u,
  );
  // A rename away from a reviewed path touches that path.
  const renamed = fakeGitHub();
  const renamedFile = recordFile();
  await pause(renamed.api, renamedFile, rehearsal, { log: quiet });
  renamed.commit("f".repeat(40), [".github/workflows/pages-deploy.yml", "x.yml"]);
  await assert.rejects(
    checkPause(renamed.api, readRecord(renamedFile), { log: quiet }),
    /pages-deploy\.yml/u,
  );
  // A main that does not descend from the rehearsal fails.
  const diverged = fakeGitHub();
  const divergedFile = recordFile();
  await pause(diverged.api, divergedFile, rehearsal, { log: quiet });
  diverged.diverge("9".repeat(40));
  await assert.rejects(
    checkPause(diverged.api, readRecord(divergedFile), { log: quiet }),
    /not a descendant/u,
  );
  // An unreadable history is inconclusive, never a pass.
  const blind = fakeGitHub();
  const blindFile = recordFile();
  await pause(blind.api, blindFile, rehearsal, { log: quiet });
  blind.failing.add(`${repo}/commits`);
  await assert.rejects(checkPause(blind.api, readRecord(blindFile), { log: quiet }), /502/u);
});

void test("check refuses a re-enabled publisher or a changed hold", async () => {
  const gh = fakeGitHub();
  gh.state["withdraw-release.yml"] = "disabled_inactivity";
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { log: quiet });
  const record = readRecord(file);
  gh.state["nightly-preview.yml"] = "active";
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet }),
    /nightly-preview\.yml is active/u,
  );
  gh.state["nightly-preview.yml"] = "disabled_manually";
  gh.state["withdraw-release.yml"] = "disabled_manually";
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet }),
    /withdraw-release\.yml reads disabled_manually, but it was disabled_inactivity/u,
  );
  gh.state["withdraw-release.yml"] = "disabled_inactivity";
  gh.state["application-update-production.yml"] = "disabled_inactivity";
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet }),
    /recorded hold is disabled_manually/u,
  );
});

void test("every transition drains pages-deploy.yml and verifies the Pages source and pages-state tip", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  gh.running["pages-deploy.yml"] = 1;
  let polls = 0;
  await pause(gh.api, file, rehearsal, {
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
    checkPause(gh.api, record, { log: quiet }),
    /pages-deploy\.yml has 1 run\(s\) not completed/u,
  );
  gh.running["pages-deploy.yml"] = 0;
  gh.setTip("d".repeat(40));
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet }),
    /pages-state moved from c{40} \(pause\) to d{40}/u,
  );
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, accept: "e".repeat(40) }),
    /pages-state moved/u,
  );
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, afterSwitch: true, accept: "d".repeat(40) }),
    /the Pages source is legacy, but workflow is expected/u,
  );
  gh.setBuild("workflow");
  await checkPause(gh.api, record, { log: quiet, afterSwitch: true, accept: "d".repeat(40) });
  assert.equal(record.epochs.at(-1)?.tip, "d".repeat(40));
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, afterSwitch: true, accept: "e".repeat(40) }),
    /is not the pages-state tip/u,
  );
  gh.failing.add(`${repo}/git/ref/heads/pages-state`);
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, afterSwitch: true }),
    /returned 502/u,
  );
});

void test("resume verifies the exact holds and the journal before the first enable, and catches up only what it re-enabled", async () => {
  // A held writer that changed state stops resume before any enable.
  const changed = fakeGitHub();
  const changedFile = recordFile();
  await pause(changed.api, changedFile, rehearsal, { log: quiet });
  changed.state["application-update-production.yml"] = "disabled_inactivity";
  await assert.rejects(
    resume(changed.api, changedFile, { abort: true, log: quiet }),
    /recorded hold is disabled_manually/u,
  );
  assert.deepEqual(enables(changed.calls), []);
  // A journal claiming a publisher that was not active when the pause began is refused.
  const tampered = fakeGitHub();
  tampered.state["withdraw-release.yml"] = "disabled_manually";
  const tamperedFile = recordFile();
  await pause(tampered.api, tamperedFile, rehearsal, { log: quiet });
  const record = JSON.parse(readFileSync(tamperedFile, "utf8")) as PauseRecord;
  record.disabled_by_pause.push("withdraw-release.yml");
  writeFileSync(tamperedFile, JSON.stringify(record));
  await assert.rejects(
    resume(tampered.api, tamperedFile, { abort: true, log: quiet }),
    /withdraw-release\.yml is not a publisher this pause could own/u,
  );
  assert.deepEqual(enables(tampered.calls), []);
  // Catch-up follows the saved ownership: a catalog publisher held before stays unprompted.
  const held = fakeGitHub();
  held.state["catalog-publish.yml"] = "disabled_manually";
  const heldFile = recordFile();
  await pause(held.api, heldFile, rehearsal, { log: quiet });
  const { dispatches } = await resume(held.api, heldFile, { abort: true, log: quiet });
  assert.equal(held.state["catalog-publish.yml"], "disabled_manually");
  assert.deepEqual(dispatches, [
    "gh workflow run nightly-preview.yml --ref main   # only if the pause covered 05:37 UTC",
  ]);
});

void test("forward resume needs the Actions source and a clean gate; an abort needs the branch source and tolerates an inconclusive gate", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { log: quiet });
  await assert.rejects(
    resume(gh.api, file, { log: quiet }),
    /the branch source serves; use resume --abort/u,
  );
  gh.setBuild("workflow");
  gh.commit("b".repeat(40), [".github/workflows/catalog-publish.yml"]);
  await assert.rejects(
    resume(gh.api, file, { log: quiet }),
    /rehearsal is invalidated .*flip back, then resume --abort/u,
  );
  await assert.rejects(
    resume(gh.api, file, { abort: true, log: quiet }),
    /the Actions source serves; flip back before resume --abort/u,
  );
  assert.deepEqual(enables(gh.calls), []);
  // After the flip-back the abort proceeds even with an unreadable history.
  gh.setBuild("legacy");
  gh.failing.add(`${repo}/commits`);
  const lines: string[] = [];
  await resume(gh.api, file, { abort: true, log: (line) => lines.push(line) });
  assert.equal(gh.state["catalog-publish.yml"], "active");
  assert.ok(lines.some((line) => /the gate is inconclusive/u.test(line)));
  // A clean forward resume under the Actions source.
  const forward = fakeGitHub();
  const forwardFile = recordFile();
  await pause(forward.api, forwardFile, rehearsal, { log: quiet });
  forward.setBuild("workflow");
  forward.setTip("d".repeat(40));
  await assert.rejects(resume(forward.api, forwardFile, { log: quiet }), /pages-state moved/u);
  const { dispatches } = await resume(forward.api, forwardFile, {
    accept: "d".repeat(40),
    log: quiet,
  });
  assert.equal(dispatches[0], "gh workflow run catalog-publish.yml --ref main");
});

void test("resume reconciles each tag delta read through re-enablement: peeled, run waited to terminal, release and feed always read back", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { log: quiet });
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
  await pause(blind.api, blindFile, rehearsal, { log: quiet });
  blind.tags["refs/tags/v0.3.0"] = commit("3");
  const unread = await resume(blind.api, blindFile, {
    abort: true,
    log: quiet,
    feed: () => Promise.reject(new PauseError("the beta feed returned 503")),
    sleep: noWait,
  });
  assert.equal(unread.reports[0]?.verdict, "check");
  // A run still going at the deadline is pending, not recovery.
  const slow = fakeGitHub();
  const slowFile = recordFile();
  await pause(slow.api, slowFile, rehearsal, { log: quiet });
  slow.tags["refs/tags/v0.7.0"] = commit("8");
  slow.tagRuns["v0.7.0"] = [{ id: 8, head_sha: commit("8"), status: "queued", conclusion: null }];
  const pending = await resume(slow.api, slowFile, { abort: true, log: quiet, waitMinutes: 0 });
  assert.equal(pending.reports[0]?.verdict, "pending");
});

void test("an ambiguous tag whose run appears after the enable is reconciled from that run", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { log: quiet });
  const late = "e".repeat(40);
  gh.onEnable((workflow) => {
    if (workflow === "app-release.yml") gh.tags["refs/tags/v0.6.1-preview.1"] = late;
  });
  gh.releases["v0.6.1-preview.1"] = { draft: false, assets: [{ name: "x" }] };
  let polls = 0;
  const { reports } = await resume(gh.api, file, {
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
  await pause(gh.api, file, rehearsal, { log: quiet });
  // The third enable fails: the first two are restored and journaled.
  gh.failing.add(`${repo}/actions/workflows/nightly-preview.yml/enable`);
  await assert.rejects(resume(gh.api, file, { abort: true, log: quiet }), /returned 502/u);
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
    resume(gh.api, file, { abort: true, log: quiet }),
    /enable of nightly-preview\.yml was requested but not confirmed/u,
  );
  gh.calls.length = 0;
  const { dispatches } = await resume(gh.api, file, { abort: true, pending: "retry", log: quiet });
  assert.equal(gh.state["catalog-publish.yml"], "disabled_manually", "the separate hold stands");
  assert.deepEqual(enables(gh.calls), [
    `PUT ${repo}/actions/workflows/nightly-preview.yml/enable`,
    `PUT ${repo}/actions/workflows/app-release.yml/enable`,
    `PUT ${repo}/actions/workflows/withdraw-release.yml/enable`,
  ]);
  assert.equal(dispatches.length, 2);
  // Restoration is complete: resume refuses, and tag follow-up writes nothing.
  await assert.rejects(
    resume(gh.api, file, { abort: true, log: quiet }),
    /restoration completed at .*use the read-only tags command/u,
  );
  gh.calls.length = 0;
  await followTags(gh.api, readRecord(file), { log: quiet });
  assert.ok(gh.calls.every((call) => call.startsWith("GET ")));
});

void test("an enable that applied but could not be read back is never replayed over a later hold", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { log: quiet });
  gh.unreadableAfterEnable("nightly-preview.yml");
  await assert.rejects(resume(gh.api, file, { abort: true, log: quiet }), /returned 502/u);
  assert.equal(gh.state["nightly-preview.yml"], "active", "GitHub applied the enable");
  assert.equal(readRecord(file).pending_enable, "nightly-preview.yml");
  // An operator holds it again; the retry settles the uncertain enable as restored.
  gh.state["nightly-preview.yml"] = "disabled_manually";
  gh.calls.length = 0;
  await resume(gh.api, file, { abort: true, pending: "restored", log: quiet });
  assert.equal(gh.state["nightly-preview.yml"], "disabled_manually", "the later hold stands");
  assert.ok(!enables(gh.calls).some((call) => call.includes("nightly-preview.yml")));
  assert.ok(readRecord(file).restored.includes("nightly-preview.yml"));
});

void test("without a proven disabled interval for app-release.yml every new tag stays ambiguous", async () => {
  // The pause stops at its first disable, before app-release.yml was ever disabled.
  const gh = fakeGitHub();
  gh.loseDisableResponse();
  const file = recordFile();
  await assert.rejects(pause(gh.api, file, rehearsal, { log: quiet }), /socket hang up/u);
  assert.equal(readRecord(file).release_disabled, undefined);
  gh.tags["refs/tags/v0.3.0"] = "3".repeat(40); // its run may simply not be visible yet
  const { reports } = await resume(gh.api, file, {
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
  await pause(proven.api, provenFile, rehearsal, { log: quiet });
  assert.ok(readRecord(provenFile).release_disabled);
  proven.tags["refs/tags/v0.3.0"] = "3".repeat(40);
  const settled = await resume(proven.api, provenFile, {
    abort: true,
    log: quiet,
    feed: () => Promise.resolve("0.1.0"),
    sleep: noWait,
  });
  assert.equal(settled.reports[0]?.verdict, "recover");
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
      (error: unknown) => error instanceof PauseError && /returned 502/u.test(error.message),
    );
  } finally {
    server.close();
  }
  await assert.rejects(restApi("http://127.0.0.1:9", "x")("GET", "/x"), PauseError);
});
