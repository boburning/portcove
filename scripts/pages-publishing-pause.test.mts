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
  heldWriters,
  pause,
  PauseError,
  publishers,
  resume,
} from "./pages-publishing-pause.mts";

const rehearsal = "a".repeat(40);
const later = "b".repeat(40);

/** A GitHub stand-in: workflow states, run counts, live main, a comparison,
 * release tags, runs per tag, releases and the Pages source. */
function fakeGitHub() {
  const state: Record<string, string> = Object.fromEntries(
    [...publishers, ...heldWriters, ...controllers].map((file) => [file, "active"]),
  );
  state["application-update-production.yml"] = "disabled_manually";
  const running: Record<string, number> = {};
  const failing = new Set<string>();
  let main = rehearsal;
  let changed: { filename: string; previous_filename?: string }[] = [];
  let compareStatus = "ahead";
  let build = "legacy";
  let tip = "c".repeat(40);
  let ignoreDisable = false;
  const tags: Record<string, string> = { "refs/tags/v0.1.0": "1".repeat(40) };
  const tagRuns: Record<string, { head_sha: string; conclusion: string }[]> = {};
  const releases: Record<string, unknown> = {};
  const calls: string[] = [];
  const api: Api = (method, pathname) => {
    calls.push(`${method} ${pathname}`);
    if (failing.has(pathname.split("?")[0]!))
      return Promise.reject(new PauseError(`${method} ${pathname} returned 502`));
    const workflow = /\/actions\/workflows\/([^/?]+)(\/[a-z]+)?(?:\?(.*))?$/u.exec(pathname);
    if (workflow) {
      const [, file, action, query] = workflow as unknown as [string, string, string?, string?];
      if (action === "/disable") {
        if (!ignoreDisable) state[file] = "disabled_manually";
        return Promise.resolve(null);
      }
      if (action === "/enable") {
        state[file] = "active";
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
      return Promise.resolve({ state: state[file] });
    }
    if (pathname.endsWith("/commits/main")) return Promise.resolve({ sha: main });
    if (pathname.includes("/compare/"))
      return Promise.resolve({ status: compareStatus, files: changed });
    if (pathname.endsWith("/git/matching-refs/tags/v"))
      return Promise.resolve(Object.entries(tags).map(([ref, sha]) => ({ ref, object: { sha } })));
    const release = /\/releases\/tags\/(.+)$/u.exec(pathname);
    if (release) {
      const value = releases[decodeURIComponent(release[1]!)];
      return value ? Promise.resolve(value) : Promise.reject(new PauseError("GET returned 404"));
    }
    if (pathname.endsWith("/git/ref/heads/pages-state"))
      return Promise.resolve({ object: { sha: tip } });
    if (pathname.endsWith("/pages")) return Promise.resolve({ build_type: build });
    return Promise.reject(new PauseError(`unexpected ${method} ${pathname}`));
  };
  return {
    api,
    state,
    running,
    failing,
    tags,
    tagRuns,
    releases,
    calls,
    setMain: (sha: string, files: typeof changed, status = "ahead") => {
      main = sha;
      changed = files;
      compareStatus = status;
    },
    setBuild: (value: string) => (build = value),
    setTip: (value: string) => (tip = value),
    ignoreDisable: () => (ignoreDisable = true),
  };
}

const quiet = () => {};
const recordFile = () =>
  path.join(mkdtempSync(path.join(os.tmpdir(), "pages-pause-")), "pause.json");

void test("pause disables only active publishers, reads each back, waits for runs and keeps holds", async () => {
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
  const record = JSON.parse(readFileSync(file, "utf8")) as PauseRecord;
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

void test("pause fails closed on a disable that did not take, an unreadable run list or an active held writer", async () => {
  // A disable request that is accepted but not applied.
  const ignored = fakeGitHub();
  ignored.ignoreDisable();
  await assert.rejects(
    pause(ignored.api, recordFile(), rehearsal, { log: quiet }),
    /catalog-publish\.yml still reads active after disable/u,
  );
  // A run-list read that fails is never an empty queue.
  const unreadable = fakeGitHub();
  unreadable.failing.add("/repos/boburning/portcove/actions/workflows/nightly-preview.yml/runs");
  await assert.rejects(
    pause(unreadable.api, recordFile(), rehearsal, { log: quiet, sleep: () => Promise.resolve() }),
    /runs\?status=requested&per_page=1 returned 502/u,
  );
  // The held Pages writer must be held before anything is disabled.
  const unheld = fakeGitHub();
  unheld.state["application-update-production.yml"] = "active";
  await assert.rejects(
    pause(unheld.api, recordFile(), rehearsal, { log: quiet }),
    /application-update-production\.yml is active, but it must stay held/u,
  );
  assert.ok(!unheld.calls.some((call) => call.endsWith("/disable")));
  // An unreadable workflow state stops it too.
  const noState = fakeGitHub();
  noState.failing.add("/repos/boburning/portcove/actions/workflows/app-release.yml");
  await assert.rejects(
    pause(noState.api, recordFile(), rehearsal, { log: quiet }),
    /returned 502/u,
  );
  // A held writer with a run in flight keeps the pause from completing.
  const busy = fakeGitHub();
  busy.running["application-update-production.yml"] = 1;
  await assert.rejects(
    pause(busy.api, recordFile(), rehearsal, {
      log: quiet,
      waitMinutes: 0,
      sleep: () => Promise.resolve(),
    }),
    /application-update-production\.yml \(1\)/u,
  );
  // A second pause never overwrites a record.
  const file = recordFile();
  writeFileSync(file, "{}");
  await assert.rejects(pause(fakeGitHub().api, file, rehearsal, { log: quiet }), /exists/u);
});

void test("the gate reads live main and refuses a reviewed path, a rename or a non-descendant", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { log: quiet });
  const record = JSON.parse(readFileSync(file, "utf8")) as PauseRecord;
  // Unrelated merges keep the rehearsal valid.
  gh.setMain(later, [{ filename: "crates/portcove-core/catalog/catalog.json" }]);
  assert.equal((await checkPause(gh.api, record, { log: quiet })).live, later);
  // A reviewed path invalidates it; after the switch the remedy is the flip-back.
  gh.setMain(later, [{ filename: "scripts/pages-site.mts" }]);
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, afterSwitch: true }),
    /scripts\/pages-site\.mts changed on live main .*flip back/u,
  );
  gh.setMain(later, [
    { filename: "x.mts", previous_filename: ".github/workflows/pages-deploy.yml" },
  ]);
  await assert.rejects(checkPause(gh.api, record, { log: quiet }), /pages-deploy\.yml/u);
  // A main that does not descend from the rehearsal is unknown, so it fails.
  gh.setMain(later, [], "diverged");
  await assert.rejects(checkPause(gh.api, record, { log: quiet }), /not a descendant/u);
  // A publisher re-enabled by someone else breaks the pause.
  gh.setMain(rehearsal, []);
  gh.state["nightly-preview.yml"] = "active";
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet }),
    /nightly-preview\.yml is active/u,
  );
});

void test("resume re-enables only what the pause disabled, keeps holds and reconciles each tag delta", async () => {
  const gh = fakeGitHub();
  gh.state["withdraw-release.yml"] = "disabled_manually";
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { log: quiet });
  // Two tags appeared: one released normally, one never built.
  gh.tags["refs/tags/v0.2.0"] = "2".repeat(40);
  gh.tagRuns["v0.2.0"] = [{ head_sha: "2".repeat(40), conclusion: "success" }];
  gh.releases["v0.2.0"] = { draft: false, assets: [{ name: "x" }] };
  gh.tags["refs/tags/v0.3.0"] = "3".repeat(40);
  const lines: string[] = [];
  const reports = await resume(gh.api, file, { log: (line) => lines.push(line) });
  for (const publisher of publishers)
    assert.equal(
      gh.state[publisher],
      publisher === "withdraw-release.yml" ? "disabled_manually" : "active",
      publisher,
    );
  assert.equal(gh.state["application-update-production.yml"], "disabled_manually");
  assert.deepEqual(
    reports.map(({ tag, verdict }) => [tag, verdict]),
    [
      ["v0.2.0", "published"],
      ["v0.3.0", "recover"],
    ],
  );
  assert.ok(lines.some((line) => line.startsWith("::error title=Release tag::v0.3.0")));
});

void test("resume after an invalidated rehearsal: allowed under the branch source, refused after the switch", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  await pause(gh.api, file, rehearsal, { log: quiet });
  gh.setMain(later, [{ filename: ".github/workflows/catalog-publish.yml" }]);
  gh.setBuild("workflow");
  await assert.rejects(resume(gh.api, file, { log: quiet }), /flip back before resuming/u);
  assert.equal(gh.state["catalog-publish.yml"], "disabled_manually", "nothing was re-enabled");
  gh.setBuild("legacy");
  const lines: string[] = [];
  await resume(gh.api, file, { log: (line) => lines.push(line) });
  assert.equal(gh.state["catalog-publish.yml"], "active");
  assert.ok(lines.some((line) => /repeat the pre-switch gate/u.test(line)));
});

void test("every transition drains pages-deploy.yml and verifies the Pages source and pages-state tip", async () => {
  const gh = fakeGitHub();
  const file = recordFile();
  // pause waits for an in-flight controller run (any mode: restore, genesis, refresh, reconcile).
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
  const record = JSON.parse(readFileSync(file, "utf8")) as PauseRecord;
  assert.deepEqual(
    record.epochs.map(({ step, build_type, tip }) => [step, build_type, tip]),
    [["pause", "legacy", "c".repeat(40)]],
  );
  // check refuses while a controller run is in flight; it never waits it out silently.
  gh.running["pages-deploy.yml"] = 1;
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet }),
    /pages-deploy\.yml has 1 run\(s\) not completed/u,
  );
  gh.running["pages-deploy.yml"] = 0;
  // A tip that moved is refused unless the lead accepts exactly that tip.
  gh.setTip("d".repeat(40));
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet }),
    /pages-state moved from c{40} \(pause\) to d{40}/u,
  );
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, accept: "e".repeat(40) }),
    /pages-state moved/u,
  );
  // The source must match the transition: legacy before O-H4, workflow after it.
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, afterSwitch: true, accept: "d".repeat(40) }),
    /the Pages source is legacy, but workflow is expected/u,
  );
  gh.setBuild("workflow");
  await checkPause(gh.api, record, { log: quiet, afterSwitch: true, accept: "d".repeat(40) });
  assert.equal(record.epochs.at(-1)?.tip, "d".repeat(40));
  // An accepted tip that is not the live one is refused even when nothing moved.
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, afterSwitch: true, accept: "e".repeat(40) }),
    /is not the pages-state tip/u,
  );
  // An unreadable tip fails closed.
  gh.failing.add("/repos/boburning/portcove/git/ref/heads/pages-state");
  await assert.rejects(
    checkPause(gh.api, record, { log: quiet, afterSwitch: true }),
    /returned 502/u,
  );
  gh.failing.clear();
  // resume verifies the tip too, then records it.
  gh.setBuild("legacy");
  gh.setTip("f".repeat(40));
  await assert.rejects(resume(gh.api, file, { log: quiet }), /pages-state moved/u);
  assert.equal(gh.state["catalog-publish.yml"], "disabled_manually", "nothing was re-enabled");
  await resume(gh.api, file, { log: quiet, accept: "f".repeat(40) });
  assert.equal(gh.state["catalog-publish.yml"], "active");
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
