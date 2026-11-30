import { mkdtempSync, rmSync, writeFileSync, readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { fixtureGitHub } from "./fixtures/github-sdk-fixtures.mts";
import {
  closingInventoryCheckName,
  closingInventoryFindings,
  closingInventoryWorkflowPath,
  readClosingRelationships,
} from "./closure-intent.mts";
import { isRecord, errorMessage } from "./runtime-values.mts";
import type {
  DeliveryPull,
  DeliveryWorkflow,
  DeliveryQueueSnapshot,
  DeliveryQueueClient,
  WatchContext,
  WatchState,
  DeliveryJob,
} from "./pr-delivery.mts";
import { DeliveryOutcomeError, isMergeMutationPath } from "./pr-delivery.mts";
import { spawnSync as spawnHelp } from "node:child_process";
import assert from "node:assert/strict";
import test from "node:test";
import {
  PullRequestDeliveryClient,
  createWatchClient,
  createWatchProgress,
  deliveryHelp,
  parseArguments,
  parsePullRequestReference,
  renovateCheckEnvelope,
  requiredCheckContexts,
  requiredContextsFromConfigs,
  watchRequiredChecks,
  inspectRenovateQueue,
  baselineTimingWindow,
  retainMergeReceipt,
  inspectDelivery,
  parseInspectionReferences,
  renderDeliveryInspection,
} from "./pr-delivery.mts";

function requiredFixture<T>(value: T | undefined | null): T {
  assert.ok(value !== undefined && value !== null, "Required fixture value is missing");
  return value;
}
function record(value: unknown): Record<string, unknown> {
  assert.ok(isRecord(value));
  return value;
}
function array(value: unknown): unknown[] {
  assert.ok(Array.isArray(value));
  return value;
}
function deliveryError(error: unknown): DeliveryOutcomeError {
  assert.ok(error instanceof DeliveryOutcomeError);
  return error;
}
function evidence(error: unknown) {
  return record(deliveryError(error).operationEvidence);
}
type QueueOverrides = Omit<Partial<DeliveryQueueSnapshot>, "pull"> & {
  pull?: Partial<DeliveryPull>;
};

const required = ["catalog", "dependency-review", "frontend", "rust", "rust-quality"];
const head = "a".repeat(40);
const repository = "boburning/portcove";
const base = "b".repeat(40);
const merge = "c".repeat(40);

void test("postmerge receipt retention failure preserves confirmed completion and forbids retry", () => {
  const packet = {
    number: 7,
    head,
    result: { merged: true, sha: merge },
    readback: { merged: true, merge_commit_sha: merge },
  };
  for (const phase of ["mkdirSync", "writeFileSync"] as const) {
    const io = { mkdirSync() {}, writeFileSync() {} };
    io[phase] = () => {
      throw new Error("ENOSPC");
    };
    assert.throws(
      () => retainMergeReceipt("unused", packet, io),
      (error) =>
        /Merge completed.*receipt retention failed; do not retry/.test(errorMessage(error)) &&
        evidence(error).merge_completed === true &&
        record(evidence(error).result).sha === merge &&
        record(evidence(error).readback).merge_commit_sha === merge,
    );
  }
});
const emptyIntent = { format_version: 1, allowed_targets: [] };
const squashMessage = { title: "fix: safe delivery", body: "Related to #244." };
function closingPage(overrides = {}) {
  return {
    data: {
      repository: {
        pullRequest: {
          number: 7,
          headRefOid: head,
          title: "fix: safe delivery",
          body: "Related to #244.",
          closingIssuesReferences: {
            totalCount: 0,
            nodes: [],
            pageInfo: { hasNextPage: false, endCursor: null },
          },
          ...overrides,
        },
      },
    },
  };
}

void test("baseline timings separate initial queue and all required gate completion", () => {
  const workflow = { created_at: "2026-10-09T00:00:00Z", run_started_at: "2026-10-09T00:00:10Z" };
  const jobs = required.map((name, index) => ({
    name,
    completed_at: `2026-10-09T00:01:${10 + index}Z`,
  }));
  const timing = baselineTimingWindow(
    workflow,
    jobs,
    required.map((context) => ({ context })),
  );
  assert.equal(timing.queue_ms, 10000);
  assert.equal(timing.baseline_elapsed_ms, 64000);
  assert.equal(
    baselineTimingWindow(
      workflow,
      jobs.slice(1),
      required.map((context) => ({ context })),
    ).baseline_elapsed_ms,
    null,
  );
  assert.equal(baselineTimingWindow({}, jobs, []).measurement, "unavailable");
});

type DeliveryFixtureRequest = Parameters<Parameters<typeof fixtureGitHub>[0]>[0];
async function deliveryFixture(
  respond: (request: DeliveryFixtureRequest) => unknown = ({ endpoint }) => {
    if (endpoint === "graphql") return Response.json(closingPage());
    assert.fail(`Unexpected delivery HTTP request: ${endpoint}`);
  },
) {
  const sdk = await fixtureGitHub(respond);
  return new PullRequestDeliveryClient(sdk, {
    credential: { kind: "anonymous" },
    deadline: performance.now() + 60000,
  });
}

function pull(overrides: Partial<DeliveryPull> = {}): DeliveryPull {
  return {
    number: 7,
    title: "fix: safe delivery",
    body: "Related to #244.",
    commits: 1,
    changed_files: 2,
    head: { sha: head },
    base: { sha: base },
    draft: false,
    mergeable: true,
    merged: false,
    state: "open",
    merge_commit_sha: null,
    ...overrides,
  };
}

function successfulRuns() {
  return required.map((name, index) => ({
    id: index + 1,
    name,
    status: "completed",
    conclusion: "success",
    html_url: `https://github.test/check/${index + 1}`,
  }));
}

void test("queue inventory follows all open-PR pages and rejects duplicate identities", async () => {
  const client = await deliveryFixture(({ endpoint }) => {
    if (endpoint.includes("page=2"))
      return Response.json([{ number: 9, user: { login: "app/renovate" } }]);
    return Response.json(
      [
        { number: 7, user: { login: "renovate[bot]" } },
        { number: 8, user: { login: "contributor" } },
      ],
      {
        headers: {
          link: '<https://api.github.com/repos/boburning/portcove/pulls?page=2>; rel="next"',
        },
      },
    );
  });
  assert.deepEqual(
    (await client.openRenovatePulls()).map(({ number }) => number),
    [7, 9],
  );
  const duplicate = await deliveryFixture(({ endpoint }) =>
    Response.json(
      [{ number: 7, user: { login: "renovate[bot]" } }],
      endpoint.includes("page=2")
        ? {}
        : {
            headers: {
              link: '<https://api.github.com/repos/boburning/portcove/pulls?page=2>; rel="next"',
            },
          },
    ),
  );
  await assert.rejects(async () => await duplicate.openRenovatePulls(), /duplicate/);
});

function queueClient(overrides: QueueOverrides = {}): DeliveryQueueClient {
  const age = [{ context: "renovate/stability-days", state: "success" }];
  const snapshot: DeliveryQueueSnapshot = {
    pull: pull({
      number: 7,
      user: { login: "renovate[bot]" },
      title: "update crc32fast",
      labels: [],
      base: { sha: base, ref: "main" },
      head: { sha: head, ref: "renovate/crc32fast" },
      assignees: [],
      body: "| Package | Update | Change |\n|---|---|---|\n| crc32fast | patch | `1.5.1` → `1.5.2` |\n",
    }),
    commits: [{ sha: head, author: { login: "renovate[bot]" } }],
    files: [
      { filename: "Cargo.toml", status: "modified" },
      { filename: "Cargo.lock", status: "modified" },
    ],
    statuses: age,
    contexts: requiredCheckContexts(successfulRuns(), [], required),
    target: { commit: { sha: base } },
    checkRuns: successfulRuns(),
  };
  return {
    branch: async () => ({ commit: { sha: base } }),
    openRenovatePulls: async () => [snapshot.pull],
    sourceWorkflowRuns: async () => [
      {
        id: 42,
        run_attempt: 1,
        name: "CI",
        status: "completed",
        conclusion: "success",
        run_started_at: "2026-10-01T00:00:00Z",
      },
    ],
    renovateSnapshot: async () => ({
      ...snapshot,
      ...overrides,
      pull: { ...snapshot.pull, ...overrides.pull },
    }),
  };
}
const queueConfig = {
  automerge: false,
  internalChecksFilter: "strict",
  minimumReleaseAge: "1 day",
  minimumReleaseAgeBehaviour: "timestamp-required",
  packageRules: [],
};
const queueBase = () => ({
  currentTarget: base,
  currentMergeBase: base,
  targetPaths: [],
  targetDependencyPaths: [],
});

void test("queue recommends only an actionable exact-head candidate and never supplies merge authority", async () => {
  const queue = await inspectRenovateQueue(queueClient(), queueConfig, required, queueBase);
  assert.equal(queue.selected, 7);
  assert.equal(requiredFixture(queue.candidates[0]).path, "routine-fast-lane-candidate");
  assert.match(requiredFixture(queue.candidates[0]).next_action, /renovate-check --pr 7 --head/);
  assert.equal(requiredFixture(requiredFixture(queue.candidates[0]).runs[0]).id, 42);
  assert.equal(requiredFixture(requiredFixture(queue.candidates[0]).runs[0]).attempt, 1);
  assert.match(
    queue.selection_boundary,
    /Candidate delivery requires actual writer and source-ownership checks/,
  );
  await assert.rejects(
    async () =>
      await inspectRenovateQueue(
        queueClient({ target: { commit: { sha: "d".repeat(40) } } }),
        queueConfig,
        required,
        queueBase,
      ),
    /target changed/,
  );
  await assert.rejects(
    async () =>
      await inspectRenovateQueue(queueClient(), queueConfig, required, () => ({
        ...queueBase(),
        changedHead: "d".repeat(40),
      })),
    /candidate changed/,
  );
});

void test("cooldown draft failed CI and rejected targets cannot become actionable controlled candidates", async () => {
  for (const overrides of [
    {
      statuses: [
        { context: "renovate/stability-days", state: "pending", description: "missing timestamp" },
      ],
    },
    { pull: { draft: true } },
    { contexts: [{ context: "rust", outcome: "failure", conclusion: "failure" }] },
    { pull: { base: { sha: base, ref: "different" } } },
    { pull: { mergeable: null } },
  ] satisfies QueueOverrides[]) {
    const queue = await inspectRenovateQueue(
      queueClient(overrides),
      queueConfig,
      required,
      queueBase,
    );
    assert.equal(queue.selected, null);
    assert.equal(requiredFixture(queue.candidates[0]).actionable, false);
    assert.ok(requiredFixture(queue.candidates[0]).next_action);
  }
});

void test("branch-only security intent uses controlled expedited assessment without asserting vulnerability", async () => {
  const queue = await inspectRenovateQueue(
    queueClient({
      pull: { head: { sha: head, ref: "renovate/security/crc32fast" } },
      statuses: [{ context: "renovate/stability-days", state: "pending" }],
    }),
    queueConfig,
    required,
    queueBase,
  );
  assert.equal(requiredFixture(queue.candidates[0]).path, "urgent-remediation-assessment");
  assert.equal(requiredFixture(queue.candidates[0]).verdict, "manual-review-required");
  assert.match(
    requiredFixture(queue.candidates[0]).next_action,
    /inspect advisory\/graph\/features/,
  );
});

void test("required contexts are loaded from both checked-in authorities", () => {
  const ruleset = {
    rules: [
      {
        type: "required_status_checks",
        parameters: { required_status_checks: required.map((context) => ({ context })) },
      },
    ],
  };
  assert.deepEqual(
    requiredContextsFromConfigs(ruleset, { protected_contexts: [...required].reverse() }),
    required,
  );
  assert.throws(
    () => requiredContextsFromConfigs(ruleset, { protected_contexts: required.slice(1) }),
    /differ/,
  );
});

void test("pull request references are repository-bound and exact", () => {
  assert.equal(parsePullRequestReference("7"), 7);
  assert.equal(parsePullRequestReference("https://github.com/boburning/portcove/pull/7"), 7);
  for (const value of ["0", "#7", "https://github.com/other/repo/pull/7"])
    assert.throws(() => parsePullRequestReference(value), /invalid/);
});

void test("delivery arguments accept opt-in JSON without changing required values", () => {
  assert.deepEqual(
    parseArguments([
      "watch",
      "--pr",
      "7",
      "--json",
      "--head",
      head,
      "--run",
      "42",
      "--attempt",
      "1",
      "--deadline",
      "2026-10-01T22:00:00Z",
    ]),
    {
      command: "watch",
      options: {
        "--pr": "7",
        "--json": true,
        "--head": head,
        "--run": "42",
        "--attempt": "1",
        "--deadline": "2026-10-01T22:00:00Z",
      },
    },
  );
  assert.deepEqual(parseArguments(["renovate-check", "--pr", "7", "--head", head]), {
    command: "renovate-check",
    options: { "--pr": "7", "--head": head },
  });
  assert.throws(() => parseArguments(["merge", "--pr", "7", "--head"]), /invalid argument/);
  assert.throws(() => parseArguments(["watch", "--run", "42", "--run", "43"]), /duplicate option/);
});

void test("Renovate verdicts have matching human and JSON output", () => {
  const result = {
    verdict: "waiting",
    reason: "minimum release age is still pending",
    evidence: { release_age: { state: "pending" } },
  };
  const output = renovateCheckEnvelope({
    number: 7,
    head,
    result,
    snapshot: { commits: [{ sha: head }], files: [{ filename: "Cargo.lock" }] },
  });
  assert.match(output.summary, /waiting: minimum release age is still pending/);
  assert.equal(output.evidence.verdict, "waiting");
  assert.equal(output.evidence.release_age.state, "pending");
  const roundTrip: unknown = JSON.parse(JSON.stringify(output));
  assert.equal(record(record(roundTrip).evidence).head, head);
});

void test("check-run pagination requires complete unique totals", async () => {
  const calls: string[] = [];
  const client = await deliveryFixture(({ endpoint }) => {
    calls.push(endpoint);
    if (endpoint.includes("page=2"))
      return Response.json({
        total_count: 2,
        check_runs: [{ id: 2, name: "two", status: "completed" }],
      });
    return Response.json(
      { total_count: 2, check_runs: [{ id: 1, name: "one", status: "completed" }] },
      {
        headers: {
          link: '<https://api.github.com/repos/boburning/portcove/commits/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/check-runs?page=2>; rel="next"',
        },
      },
    );
  });
  assert.deepEqual(
    (await client.checkRuns(head)).map((run) => run.id),
    [1, 2],
  );
  assert.equal(calls.length, 2);
});

void test("delivery refuses a malformed provider identity before collecting another page", async () => {
  let calls = 0;
  const client = await deliveryFixture(() => {
    calls++;
    return Response.json(
      { total_count: 2, check_runs: [{ id: "unsafe", name: "catalog", status: "completed" }] },
      {
        headers: {
          link: `<https://api.github.com/repos/boburning/portcove/commits/${head}/check-runs?page=2>; rel="next"`,
        },
      },
    );
  });
  await assert.rejects(client.checkRuns(head), /missing or duplicate ID/u);
  assert.equal(calls, 1);
});

void test("provider nulls and unconsumed metadata survive the delivery boundary", async () => {
  const retained = { provider_note: "preserved raw metadata" };
  const client = await deliveryFixture(({ endpoint }) => {
    if (endpoint === "repos/boburning/portcove/pulls/7")
      return Response.json({ ...pull({ user: null, body: null }), ...retained });
    if (endpoint.includes("/commits?"))
      return Response.json([
        { sha: head, author: null, commit: { message: "fixture" }, ...retained },
      ]);
    if (endpoint.includes("/jobs?"))
      return Response.json({
        total_count: required.length,
        jobs: workflowJobs().map((job) => ({ ...job, completed_at: null })),
      });
    if (endpoint.includes("/actions/runs/42"))
      return Response.json({
        ...workflow({ created_at: null, run_started_at: null }),
        repository: { full_name: "boburning/portcove" },
        ...retained,
      });
    return Response.json([
      { number: 7, user: { login: "renovate[bot]" }, head: { sha: head }, ...retained },
    ]);
  });
  const request = await client.pull(7);
  assert.equal(request.user, null);
  assert.equal(request.body, null);
  assert.equal(record(request).provider_note, retained.provider_note);
  const commit = requiredFixture((await client.pullCommits(7))[0]);
  assert.equal(commit.author, null);
  assert.equal(record(commit).provider_note, retained.provider_note);
  const run = await client.workflowRun(42);
  assert.equal(run.created_at, null);
  assert.equal(run.run_started_at, null);
  assert.equal(record(run).provider_note, retained.provider_note);
  assert.ok((await client.workflowJobs(42, 1)).every((job) => job.completed_at === null));
  assert.equal(
    record(requiredFixture((await client.openRenovatePulls())[0])).provider_note,
    retained.provider_note,
  );
});

void test("delivery response projections reject malformed known metadata without inventing valid facts", async () => {
  for (const malformed of [
    { user: 7 },
    { head: { sha: 7 } },
    { commits: "1" },
    { mergeable: "true" },
    { assignees: [{ login: 7 }] },
  ]) {
    const client = await deliveryFixture(() => Response.json({ ...pull(), ...malformed }));
    await assert.rejects(async () => await client.pull(7));
  }
});

void test("Renovate snapshot inventories every commit and file page exactly once", async () => {
  const calls: string[] = [];
  const client = await deliveryFixture(({ endpoint }) => {
    calls.push(endpoint);
    if (endpoint === "repos/boburning/portcove/pulls/7")
      return Response.json(
        pull({ commits: 2, changed_files: 2, base: { sha: base, ref: "main" } }),
      );
    if (endpoint.includes("check-runs"))
      return Response.json({ total_count: required.length, check_runs: successfulRuns() });
    if (endpoint.includes("/status?")) return Response.json({ total_count: 0, statuses: [] });
    if (endpoint.includes("/commits?") && endpoint.includes("page=2"))
      return Response.json([{ sha: "d".repeat(40) }]);
    if (endpoint.includes("/commits?"))
      return Response.json([{ sha: head }], {
        headers: {
          link: '<https://api.github.com/repos/boburning/portcove/pulls/7/commits?page=2>; rel="next"',
        },
      });
    if (endpoint.includes("/files?") && endpoint.includes("page=2"))
      return Response.json([{ filename: "Cargo.lock" }]);
    if (endpoint.includes("/files?"))
      return Response.json([{ filename: "Cargo.toml" }], {
        headers: {
          link: '<https://api.github.com/repos/boburning/portcove/pulls/7/files?page=2>; rel="next"',
        },
      });
    if (endpoint.endsWith("/branches/main")) return Response.json({ commit: { sha: base } });
    throw new Error(`unexpected endpoint ${endpoint}`);
  });
  const result = await client.renovateSnapshot(7, head, required);
  assert.deepEqual(
    result.commits.map((commit) => commit.sha),
    [head, "d".repeat(40)],
  );
  assert.deepEqual(
    result.files.map((file) => file.filename),
    ["Cargo.toml", "Cargo.lock"],
  );
  assert.equal(
    calls.filter((endpoint) => endpoint === "repos/boburning/portcove/pulls/7").length,
    1,
  );
});

void test("Renovate snapshot rejects incomplete commit and file inventories", async () => {
  for (const mismatch of [
    { commits: 2, changed_files: 2 },
    { commits: 1, changed_files: 3 },
  ]) {
    const client = await deliveryFixture();
    client.pull = async () => pull({ ...mismatch, base: { sha: base, ref: "main" } });
    client.checkRuns = async () => successfulRuns();
    client.commitStatuses = async () => [];
    client.pullCommits = async () => [{ sha: head }];
    client.pullFiles = async () => [{ filename: "Cargo.toml" }, { filename: "Cargo.lock" }];
    client.branch = async () => ({ commit: { sha: base } });
    await assert.rejects(
      async () => await client.renovateSnapshot(7, head, required),
      /inventory is incomplete/,
    );
  }
});

void test("required context reduction fails closed on missing and duplicate producers", () => {
  const successful = requiredCheckContexts(successfulRuns(), [], required);
  assert.ok(successful.every((context) => context.outcome === "success"));
  const missing = requiredCheckContexts(successfulRuns().slice(1), [], required);
  assert.equal(requiredFixture(missing[0]).conclusion, "missing");
  const duplicate = requiredCheckContexts(
    successfulRuns(),
    [{ id: 99, context: "rust", state: "success", target_url: "https://github.test/status" }],
    required,
  );
  assert.equal(
    requiredFixture(duplicate.find((context) => context.context === "rust")).conclusion,
    "ambiguous",
  );
});

void test("a bound run tolerates only successful duplicate check runs from another run on the same head", () => {
  const bound = successfulRuns().map((run) => ({ ...run, head_sha: head }));
  const binding = { head, run: 42, attempt: 1, jobs: workflowJobs() };
  const foreign = (overrides: Record<string, unknown> = {}) => ({
    id: 100,
    name: "rust",
    status: "completed",
    conclusion: "success",
    head_sha: head,
    html_url: "https://github.test/check/100",
    ...overrides,
  });
  const accepted = requiredCheckContexts([...bound, foreign()], [], required, binding);
  assert.ok(accepted.every((context) => context.outcome === "success"));
  assert.equal(
    requiredFixture(accepted.find((context) => context.context === "rust")).check_run_id,
    required.indexOf("rust") + 1,
  );
  for (const overrides of [{ conclusion: "failure" }, { status: "in_progress", conclusion: null }])
    assert.throws(
      () => requiredCheckContexts([...bound, foreign(overrides)], [], required, binding),
      /unjoined or conflicting observations/u,
    );
  assert.throws(
    () => requiredCheckContexts([...bound, foreign({ head_sha: base })], [], required, binding),
    /differs from expected head/u,
  );
  // A foreign success never stands in for a context the bound run has no job for.
  const withoutRust = { ...binding, jobs: workflowJobs().filter((job) => job.name !== "rust") };
  assert.throws(
    () =>
      requiredCheckContexts(
        [...bound.filter((run) => run.name !== "rust"), foreign()],
        [],
        required,
        withoutRust,
      ),
    /unjoined or conflicting observations/u,
  );
  // The bound job decides: its failure is not hidden and its missing observation refuses.
  const failing = bound.map((run) =>
    run.name === "rust" ? { ...run, conclusion: "failure" } : run,
  );
  const failingJobs = {
    ...binding,
    jobs: workflowJobs().map((job) =>
      job.name === "rust" ? { ...job, conclusion: "failure" } : job,
    ),
  };
  assert.equal(
    requiredFixture(
      requiredCheckContexts([...failing, foreign()], [], required, failingJobs).find(
        (context) => context.context === "rust",
      ),
    ).outcome,
    "failure",
  );
  assert.throws(
    () =>
      requiredCheckContexts(
        [...bound.filter((run) => run.name !== "rust"), foreign()],
        [],
        required,
        binding,
      ),
    /job has no check observation/u,
  );
  assert.throws(
    () =>
      requiredCheckContexts(
        bound,
        [{ id: 99, context: "rust", state: "success", target_url: "https://github.test/status" }],
        required,
        binding,
      ),
    /unjoined or conflicting observations/u,
  );
});

function compositionRepository() {
  const directory = mkdtempSync(path.join(os.tmpdir(), "portcove-merge-local-"));
  const git = (args: string[]) => {
    const result = spawnHelp(
      "git",
      [
        "-c",
        "user.name=Delivery fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "-c",
        "commit.gpgsign=false",
        ...args,
      ],
      {
        cwd: directory,
        encoding: "utf8",
        timeout: 15_000,
        env: {
          ...process.env,
          GIT_CONFIG_NOSYSTEM: "1",
          GIT_CONFIG_GLOBAL: process.platform === "win32" ? "NUL" : "/dev/null",
        },
      },
    );
    assert.equal(result.status, 0, result.stderr);
    return result.stdout.trim();
  };
  const save = (name: string, body: string) => {
    writeFileSync(path.join(directory, name), body);
    git(["add", name]);
    git(["commit", "-m", name]);
    return git(["rev-parse", "HEAD"]);
  };
  git(["init", "-b", "main"]);
  save("shared.txt", "one\ntwo\n");
  git(["checkout", "-b", "candidate"]);
  const source = save("candidate.txt", "candidate\n");
  git(["checkout", "main"]);
  const previousTarget = save("earlier.txt", "earlier\n");
  const previewTree = git(["merge-tree", "--write-tree", previousTarget, source]);
  const preview = git([
    "commit-tree",
    previewTree,
    "-p",
    previousTarget,
    "-p",
    source,
    "-m",
    "Historical preview",
  ]);
  const target = save("later.txt", "later\n");
  const tree = git(["merge-tree", "--write-tree", target, source]);
  git(["checkout", "candidate"]);
  return { directory, source, previousTarget, preview, previewTree, target, tree };
}

void test("REST merge verifies a lagging preview locally against the live target", async () => {
  const repo = compositionRepository();
  try {
    const merge = "f".repeat(40);
    for (const scenario of ["success", "tree", "moved", "strict"] as const) {
      let mutations = 0;
      const client = await deliveryFixture(({ endpoint }) => {
        if (endpoint === "graphql") return Response.json(closingPage({ headRefOid: repo.source }));
        if (endpoint === "repos/boburning/portcove/pulls/7/commits?per_page=100")
          return Response.json([{ sha: repo.source, commit: { message: squashMessage.title } }]);
        if (endpoint === "repos/boburning/portcove/pulls/7")
          return Response.json(
            mutations
              ? pull({
                  head: { sha: repo.source },
                  base: { sha: repo.previousTarget, ref: "main" },
                  merged: true,
                  state: "closed",
                  merge_commit_sha: merge,
                })
              : pull({
                  head: { sha: repo.source },
                  base: { sha: repo.previousTarget, ref: "main" },
                  merge_commit_sha: repo.preview,
                }),
          );
        if (endpoint.includes("check-runs"))
          return Response.json({ total_count: required.length, check_runs: successfulRuns() });
        if (endpoint.includes("/status?")) return Response.json({ total_count: 0, statuses: [] });
        if (endpoint === `repos/boburning/portcove/git/commits/${repo.preview}`)
          return Response.json({
            sha: repo.preview,
            tree: { sha: repo.previewTree },
            parents: [{ sha: repo.previousTarget }, { sha: repo.source }],
          });
        if (endpoint === "repos/boburning/portcove/branches/main")
          return Response.json({
            commit: { sha: scenario === "moved" ? "1".repeat(40) : repo.target },
          });
        if (endpoint === "repos/boburning/portcove/pulls/7/merge") {
          mutations++;
          return Response.json({ merged: true, sha: merge });
        }
        if (endpoint === `repos/boburning/portcove/git/commits/${merge}`)
          return Response.json({
            sha: merge,
            message: `${squashMessage.title}\n\n${squashMessage.body}`,
            tree: { sha: repo.tree },
            parents: [{ sha: repo.target }],
          });
        throw new Error(`unexpected endpoint ${endpoint}`);
      });
      const composition = {
        target: repo.target,
        tree: scenario === "tree" ? "1".repeat(40) : repo.tree,
      };
      const operation = client.merge(
        7,
        repo.source,
        required,
        emptyIntent,
        squashMessage,
        undefined,
        composition,
        scenario === "strict" ? undefined : repo.directory,
      );
      if (scenario === "success") {
        const result = await operation;
        assert.equal(result.result.sha, merge);
        assert.equal(result.verified_composition?.method, "local-git-merge-tree");
        assert.equal(result.verified_composition?.preview_target, repo.previousTarget);
        assert.equal(mutations, 1);
      } else {
        await assert.rejects(
          operation,
          scenario === "tree"
            ? /independently reviewed tree/u
            : scenario === "moved"
              ? /target differs/u
              : /composition differs/u,
        );
        assert.equal(mutations, 0, scenario);
      }
    }
  } finally {
    rmSync(repo.directory, { recursive: true, force: true });
  }
});

void test("REST merge local composition requires the reviewed target and tree", async () => {
  assert.deepEqual(
    parseArguments([
      "merge",
      "--target",
      base,
      "--tree",
      "e".repeat(40),
      "--verify-local-composition",
    ]).options["--verify-local-composition"],
    true,
  );
  const client = await deliveryFixture();
  await assert.rejects(
    client.merge(7, head, required, emptyIntent, squashMessage, undefined, undefined, "/tmp"),
    /requires --target and --tree/u,
  );
});

void test("required check observation is exact-head and fails closed on ambiguity", async () => {
  const client = await deliveryFixture();
  client.pull = async () => pull();
  client.checkRuns = async () => successfulRuns();
  client.commitStatuses = async () => [];
  assert.ok(
    (await client.requiredCheckState(7, head, required)).contexts.every(
      (item) => item.outcome === "success",
    ),
  );
  client.commitStatuses = async () => [
    { id: 99, context: "rust", state: "success", target_url: "https://github.test/status" },
  ];
  assert.equal(
    requiredFixture(
      (await client.requiredCheckState(7, head, required)).contexts.find(
        (item) => item.context === "rust",
      ),
    ).conclusion,
    "ambiguous",
  );
  client.pull = async () => pull({ head: { sha: "d".repeat(40) } });
  await assert.rejects(
    async () => await client.requiredCheckState(7, head, required),
    /head changed/,
  );
});

const watchOptions = {
  number: 7,
  head,
  requiredContexts: required,
  run: 42,
  attempt: 1,
  deadline: "2026-10-01T22:00:00Z",
  now: () => Date.parse("2026-10-01T21:00:00Z"),
};
function workflow(overrides: Partial<DeliveryWorkflow> = {}): DeliveryWorkflow {
  return {
    id: 42,
    head_sha: head,
    run_attempt: 1,
    status: "in_progress",
    conclusion: null,
    created_at: "2026-10-01T20:55:00Z",
    run_started_at: "2026-10-01T21:00:00Z",
    html_url: "https://github.com/boburning/portcove/actions/runs/42",
    ...overrides,
  };
}
function checkState(outcome: WatchContext["outcome"] = "pending"): WatchState {
  return {
    contexts: required.map((context, index) => ({
      context,
      source: "check-run",
      check_run_id: index + 1,
      outcome,
      conclusion: outcome === "pending" ? "missing" : outcome,
    })),
  };
}
function workflowJobs() {
  return required.map((name, index) => ({
    id: index + 1,
    name,
    run_id: 42,
    run_attempt: 1,
    head_sha: head,
    status: "completed",
    conclusion: "success",
    check_run_url: `https://api.github.com/repos/boburning/portcove/check-runs/${index + 1}`,
  }));
}

void test("watcher waits quietly on one run and requires both terminal success and exact-head gates", async () => {
  let calls = 0;
  const pauses: number[] = [];
  const pendingThenSuccess = {
    workflowJobs: async () => workflowJobs(),
    async workflowRun(id: number) {
      assert.equal(id, 42);
      return workflow(calls >= 1 ? { status: "completed", conclusion: "success" } : {});
    },
    async requiredCheckState(): Promise<WatchState> {
      calls += 1;
      return {
        contexts: required.map((context, index) => ({
          context,
          source: "check-run",
          check_run_id: index + 1,
          outcome: calls === 1 ? "pending" : "success",
          conclusion: calls === 1 ? "missing" : "success",
        })),
      };
    },
  };
  const state = await watchRequiredChecks(pendingThenSuccess, {
    ...watchOptions,
    sleep: async (milliseconds) => pauses.push(milliseconds),
  });
  assert.ok(state.contexts.every((context) => context.outcome === "success"));
  assert.deepEqual(pauses, [180_000]);
  assert.equal(state.watch.deadline, watchOptions.deadline);
  assert.ok(state.watch.workflow);
  assert.equal(state.watch.workflow.created_at, "2026-10-01T20:55:00Z");
  assert.equal(state.watch.workflow.run_started_at, "2026-10-01T21:00:00Z");
  assert.match(state.watch.next_action, /guarded merge/);

  for (const conclusion of [
    "failure",
    "cancelled",
    "timed_out",
    "skipped",
    "stale",
    "action_required",
  ]) {
    await assert.rejects(
      watchRequiredChecks(
        {
          workflowRun: async () => workflow(),
          requiredCheckState: async () => ({
            contexts: [{ context: "rust", outcome: "failure", conclusion }],
          }),
        },
        { ...watchOptions, requiredContexts: ["rust"] },
      ),
      new RegExp(conclusion),
    );
  }
});

void test("watcher waits on the prior aggregate failure during an active selective retry", async () => {
  const name = "rust";
  const prior = { ...workflowJobs().find((job) => job.name === name)!, conclusion: "failure" };
  const current = {
    ...prior,
    id: 99,
    run_attempt: 2,
    check_run_url: "https://api.github.com/repos/boburning/portcove/check-runs/99",
  };
  const jobs = [prior];
  let pauses = 0;
  await assert.rejects(
    watchRequiredChecks(
      {
        workflowRun: async () => workflow({ run_attempt: 2 }),
        requiredCheckState: async () => ({
          jobs,
          contexts: [
            {
              context: name,
              source: "check-run",
              check_run_id: pauses ? current.id : prior.id,
              outcome: "failure",
              conclusion: "failure",
            },
          ],
        }),
      },
      {
        ...watchOptions,
        attempt: 2,
        requiredContexts: [name],
        sleep: async () => {
          assert.equal(pauses++, 0, "must stop on a current-attempt failure");
          jobs.push(current);
        },
      },
    ),
    /required checks failed: rust=failure/,
  );
  assert.equal(pauses, 1);
});

void test("resuming an expired deadline reads evidence once and never creates another wait", async () => {
  for (let resume = 0; resume < 2; resume += 1) {
    let reads = 0;
    await assert.rejects(
      watchRequiredChecks(
        {
          workflowRun: async () => workflow(),
          requiredCheckState: async () => {
            reads += 1;
            return checkState();
          },
        },
        {
          ...watchOptions,
          now: () => Date.parse("2026-10-01T22:01:00Z"),
          sleep: async () => assert.fail("expired watcher must not sleep"),
        },
      ),
      (error) => {
        assert.match(errorMessage(error), /timed out/);
        assert.equal(evidence(error).run, 42);
        assert.equal(evidence(error).attempt, 1);
        assert.equal(evidence(error).deadline, watchOptions.deadline);
        assert.equal(array(evidence(error).contexts).length, required.length);
        assert.match(String(evidence(error).next_action), /artifacts/);
        return true;
      },
    );
    assert.equal(reads, 1);
  }
});

void test("watcher caps its final sleep to the retained deadline", async () => {
  let current = Date.parse(watchOptions.deadline) - 2500;
  const pauses: number[] = [];
  await assert.rejects(
    watchRequiredChecks(
      { workflowRun: async () => workflow(), requiredCheckState: async () => checkState() },
      {
        ...watchOptions,
        now: () => current,
        sleep: async (ms) => {
          pauses.push(ms);
          current += ms;
        },
      },
    ),
    /timed out/,
  );
  assert.deepEqual(pauses, [2500]);
});

void test("watcher stops on replacement identity, failed workflow, absent gates or monitoring failure", async () => {
  for (const [runState, pattern] of [
    [{ head_sha: base }, /run\/source\/attempt changed/],
    [{ run_attempt: 2 }, /run\/source\/attempt changed/],
    [{ status: "unknown" }, /status is missing or unknown/],
    [{ created_at: "unknown" }, /creation time/],
    [{ status: "completed", conclusion: "failure" }, /completed with failure/],
    [{ status: "completed", conclusion: "cancelled" }, /completed with cancelled/],
    [{ status: "completed", conclusion: null }, /no conclusion/],
    [{ status: "completed", conclusion: "success" }, /gates remain missing/],
  ] as const)
    await assert.rejects(
      watchRequiredChecks(
        {
          workflowRun: async () => workflow(runState),
          requiredCheckState: async () => checkState(),
        },
        { ...watchOptions, sleep: async () => assert.fail("terminal state must stop") },
      ),
      pattern,
    );
  await assert.rejects(
    watchRequiredChecks(
      // @ts-expect-error Deliberately omit later capabilities; the first read must retain its failure.
      {
        workflowRun: async () => {
          throw new Error("403 readback unavailable");
        },
      },
      watchOptions,
    ),
    (error) => {
      assert.match(errorMessage(error), /monitoring failed/);
      assert.equal(evidence(error).head, head);
      return true;
    },
  );
});

void test("managed watch samples keep queued jobs and absent gates quiet until the original deadline", async () => {
  let queued = true;
  const client = {
    workflowRun: async () =>
      workflow(
        queued
          ? { status: "queued", run_started_at: null }
          : { status: "completed", conclusion: "success" },
      ),
    requiredCheckState: async () => ({
      ...checkState(),
      jobs: workflowJobs().map((job) => ({
        ...job,
        status: queued ? "queued" : "completed",
        started_at: queued ? null : "2026-10-01T21:00:03Z",
      })),
    }),
  };
  const options = { ...watchOptions, sample: true, sleep: async () => assert.fail("one sample") };
  await assert.rejects(watchRequiredChecks(client, options), (error) => {
    assert.equal(evidence(error).watch_condition, "pending");
    assert.equal(evidence(error).job_started_at, undefined);
    return true;
  });
  queued = false;
  await assert.rejects(watchRequiredChecks(client, options), (error) => {
    assert.equal(evidence(error).watch_condition, "pending");
    assert.equal(evidence(error).job_started_at, "2026-10-01T21:00:03Z");
    return true;
  });
  await assert.rejects(
    watchRequiredChecks(client, { ...options, now: () => Date.parse(options.deadline) }),
    (error) => {
      assert.equal(evidence(error).watch_condition, "deadline");
      assert.equal(evidence(error).deadline, options.deadline);
      return true;
    },
  );
});

void test("watcher rejects missing identity/deadline before querying and does not accept old green gates while the run is pending", async () => {
  const client = {
    workflowRun: async () => assert.fail("invalid options must stop before API access"),
  };
  for (const overrides of [
    { run: 0 },
    { attempt: 0 },
    { deadline: undefined },
    { deadline: "in one hour" },
    { deadline: "2026-02-30T22:00:00Z" },
    { deadline: "2026-10-01T22:00:00+00:00" },
  ])
    // @ts-expect-error Deliberately incomplete client and malformed deadline exercise rejection before API access.
    await assert.rejects(watchRequiredChecks(client, { ...watchOptions, ...overrides }));
  await assert.rejects(
    watchRequiredChecks(
      {
        workflowRun: async () => workflow(),
        requiredCheckState: async () => checkState("success"),
      },
      { ...watchOptions, now: () => Date.parse(watchOptions.deadline) },
    ),
    /timed out/,
  );
});

void test("workflow REST readback validates repository and opaque run identity", async () => {
  let body = { ...workflow(), repository: { full_name: "boburning/portcove" } };
  const client = await deliveryFixture(({ endpoint }) => {
    assert.equal(endpoint, "repos/boburning/portcove/actions/runs/42");
    return Response.json(body);
  });
  assert.equal((await client.workflowRun(42)).id, 42);
  body = { ...body, id: 43 };
  await assert.rejects(async () => await client.workflowRun(42), /identity/);
  body = { ...body, id: 42, repository: { full_name: "other/portcove" } };
  await assert.rejects(async () => await client.workflowRun(42), /identity/);
});

void test("watcher rejects green checks from another run/attempt or incomplete job inventory", async () => {
  for (const change of [
    (jobs: DeliveryJob[]) => jobs.slice(1),
    (jobs: DeliveryJob[]) => [{ ...requiredFixture(jobs[0]), run_id: 43 }, ...jobs.slice(1)],
    (jobs: DeliveryJob[]) => [{ ...requiredFixture(jobs[0]), run_attempt: 2 }, ...jobs.slice(1)],
    (jobs: DeliveryJob[]) => [{ ...requiredFixture(jobs[0]), head_sha: base }, ...jobs.slice(1)],
    (jobs: DeliveryJob[]) => [{ ...requiredFixture(jobs[0]), name: "other" }, ...jobs.slice(1)],
    (jobs: DeliveryJob[]) => [
      { ...requiredFixture(jobs[0]), conclusion: "skipped" },
      ...jobs.slice(1),
    ],
    (jobs: DeliveryJob[]) => [
      {
        ...requiredFixture(jobs[0]),
        check_run_url: requiredFixture(requiredFixture(jobs[1]).check_run_url),
      },
      ...jobs.slice(1),
    ],
    (jobs: DeliveryJob[]) => [
      {
        ...requiredFixture(jobs[0]),
        check_run_url: "https://api.github.com/repos/other/repo/check-runs/1",
      },
      ...jobs.slice(1),
    ],
  ])
    await assert.rejects(
      watchRequiredChecks(
        {
          workflowRun: async () => workflow({ status: "completed", conclusion: "success" }),
          requiredCheckState: async () => checkState("success"),
          workflowJobs: async () => change(workflowJobs()),
        },
        watchOptions,
      ),
      /inventory|not a successful job/,
    );
  await assert.rejects(
    watchRequiredChecks(
      {
        workflowRun: async () => workflow({ status: "completed", conclusion: "success" }),
        requiredCheckState: async () => checkState("success"),
        workflowJobs: async () => {
          throw new Error("incomplete paginated jobs");
        },
      },
      watchOptions,
    ),
    /job readback failed/,
  );
});

void test("check-run pagination follows only this repository's bound numeric-id Link, by owner/name", async () => {
  const repositoryId = 1354613114;
  const runs = successfulRuns();
  const split = Math.ceil(runs.length / 2);
  const pagePath = (id: number) =>
    `/repositories/${id}/commits/${head}/check-runs?filter=all&per_page=100&page=2`;
  const scenario = async (linkedId: number, boundId = repositoryId, fullName = repository) => {
    const requests: string[] = [];
    const client = await PullRequestDeliveryClient.connect({
      credential: { kind: "anonymous" },
      deadline: performance.now() + 60000,
      fetch: async (input) => {
        const url = new URL(input instanceof Request ? input.url : String(input));
        requests.push(url.pathname + url.search);
        if (url.pathname === `/repos/${repository}`)
          return Response.json({ id: boundId, full_name: fullName });
        assert.ok(!url.pathname.startsWith("/repositories/"), "numeric-id path was requested");
        assert.equal(url.pathname, `/repos/${repository}/commits/${head}/check-runs`);
        if (url.searchParams.get("page") === "2")
          return Response.json({ total_count: runs.length, check_runs: runs.slice(split) });
        return Response.json(
          { total_count: runs.length, check_runs: runs.slice(0, split) },
          { headers: { link: `<https://api.github.com${pagePath(linkedId)}>; rel="next"` } },
        );
      },
    });
    return { client, requests };
  };
  const admitted = await scenario(repositoryId);
  assert.equal((await admitted.client.checkRuns(head)).length, runs.length);
  assert.deepEqual(admitted.requests, [
    `/repos/${repository}/commits/${head}/check-runs?filter=all&per_page=100`,
    `/repos/${repository}`,
    `/repos/${repository}/commits/${head}/check-runs?filter=all&per_page=100&page=2`,
  ]);
  // The identity is bound once per client; later collections reuse it.
  admitted.requests.length = 0;
  await admitted.client.checkRuns(head);
  assert.equal(admitted.requests.filter((path) => path === `/repos/${repository}`).length, 0);

  for (const [linked, bound, fullName] of [
    [repositoryId + 1, repositoryId, repository],
    [repositoryId, repositoryId + 1, repository],
    [repositoryId, repositoryId, "other/repo"],
    // A bound id never admits a longer id sharing its digits.
    [12, 1, repository],
  ] as const) {
    const refused = await scenario(linked, bound, fullName);
    await assert.rejects(
      refused.client.checkRuns(head),
      /outside the admitted scope|identity is incomplete or differs/u,
    );
    assert.ok(!refused.requests.some((path) => path.includes("page=2")));
  }
});

void test("the merge mutation allow-list escapes the repository name", () => {
  assert.ok(isMergeMutationPath("owner/repo.name", "/repos/owner/repo.name/pulls/7/merge"));
  // An unescaped `.` would admit any character in its place.
  assert.ok(!isMergeMutationPath("owner/repo.name", "/repos/owner/repoXname/pulls/7/merge"));
  assert.ok(!isMergeMutationPath("owner/repo.name", "/repos/owner/repo.name/pulls/0/merge"));
  assert.ok(!isMergeMutationPath("owner/repo.name", "/repos/owner/repo.name/pulls/7/merge/x"));
  assert.ok(!isMergeMutationPath("owner/repo.name", "/repos/owner/repo.name/pulls/7"));
  assert.ok(isMergeMutationPath(repository, `/repos/${repository}/pulls/12/merge`));
});

void test("a separate merge credential carries the merge mutation alone", async () => {
  const seen: { method: string; path: string; authorization: string | null }[] = [];
  const client = await PullRequestDeliveryClient.connect({
    credential: { kind: "explicit", token: "read-token" },
    mergeCredential: { kind: "explicit", token: "merge-token" },
    deadline: performance.now() + 60000,
    fetch: async (input, init) => {
      const request = input instanceof Request ? input : new Request(String(input), init);
      const url = new URL(request.url);
      seen.push({
        method: request.method,
        path: url.pathname,
        authorization: new Headers(init?.headers ?? request.headers).get("authorization"),
      });
      return Response.json({ merged: true });
    },
  });
  const internal = client as unknown as {
    request(method: "GET" | "PUT", endpoint: string, data?: unknown): Promise<unknown>;
    mergeSdk: { request(options: { method: string; url: string }): Promise<unknown> };
  };
  await internal.request("GET", `repos/${repository}/pulls/7`);
  await internal.request("PUT", `repos/${repository}/pulls/7/merge`, { sha: head });
  assert.deepEqual(
    seen.map(({ method, path }) => `${method} ${path}`),
    [`GET /repos/${repository}/pulls/7`, `PUT /repos/${repository}/pulls/7/merge`],
  );
  assert.match(String(seen[0]!.authorization), /read-token/u);
  assert.doesNotMatch(String(seen[0]!.authorization), /merge-token/u);
  assert.match(String(seen[1]!.authorization), /merge-token/u);
  // The merge credential admits nothing but the merge mutation.
  await assert.rejects(
    internal.mergeSdk.request({
      method: "GET",
      url: `https://api.github.com/repos/${repository}/pulls/7`,
    }),
    /outside the admitted scope/u,
  );
  assert.equal(seen.length, 2);
});

void test("workflow attempt job inventory follows pagination and rejects incomplete totals", async () => {
  let incomplete = false;
  const client = await deliveryFixture(({ endpoint }) => {
    assert.match(endpoint, /actions\/runs\/42\/jobs\?filter=all&per_page=25(?:&|$)/u);
    if (new URL(endpoint, "https://api.github.com").searchParams.get("page") === "2")
      return Response.json({ total_count: 5, jobs: workflowJobs().slice(1) });
    return Response.json(
      { total_count: incomplete ? 6 : 5, jobs: workflowJobs().slice(0, 1) },
      {
        headers: {
          link: '<https://api.github.com/repos/boburning/portcove/actions/runs/42/jobs?filter=all&per_page=25&page=2>; rel="next"',
        },
      },
    );
  });
  assert.equal((await client.workflowJobs(42, 1)).length, 5);
  incomplete = true;
  await assert.rejects(async () => await client.workflowJobs(42, 1), /incomplete|total/);
});

void test("watch SDK reads retain per-request and whole-observation bounds", async (t) => {
  let time = 1000;
  const timeouts: number[] = [];
  t.mock.method(AbortSignal, "timeout", (milliseconds: number) => {
    timeouts.push(milliseconds);
    return new AbortController().signal;
  });
  const client = await createWatchClient({
    credential: { kind: "anonymous" },
    deadline: 121000,
    now: () => time,
    fetch: async () =>
      Response.json({ ...workflow(), repository: { full_name: "boburning/portcove" } }),
  });
  await assert.rejects(client.workflowRun(42), { code: "deadline_exceeded" });
  timeouts.length = 0;
  client.beginObservation();
  await client.workflowRun(42);
  time += 59500;
  await client.workflowRun(42);
  time += 500;
  await assert.rejects(client.workflowRun(42), { code: "deadline_exceeded" });
  assert.deepEqual(timeouts, [15000, 500]);
});

void test("SDK timeout retains a failed observation and original watch deadline without replay", async (t) => {
  const keepAlive = setInterval(() => {}, 1000);
  t.after(() => clearInterval(keepAlive));
  let calls = 0;
  const client = await createWatchClient({
    credential: { kind: "anonymous" },
    deadline: performance.now() + 5000,
    requestTimeoutMs: 20,
    fetch: async (_input, init) => {
      calls++;
      const signal = init?.signal;
      assert.ok(signal instanceof AbortSignal);
      await new Promise<void>((resolve) => {
        if (signal.aborted) resolve();
        else signal.addEventListener("abort", () => resolve(), { once: true });
      });
      signal.throwIfAborted();
      assert.fail("The request must be cancelled");
    },
  });
  await assert.rejects(watchRequiredChecks(client, watchOptions), (error) => {
    assert.match(errorMessage(error), /monitoring failed/u);
    assert.equal(evidence(error).deadline, watchOptions.deadline);
    return true;
  });
  assert.equal(calls, 1);
});

void test("watcher rejects an attempt changed during otherwise successful job collection", async () => {
  let reads = 0;
  await assert.rejects(
    watchRequiredChecks(
      {
        workflowRun: async () =>
          workflow({
            status: "completed",
            conclusion: "success",
            run_attempt: ++reads === 1 ? 1 : 2,
          }),
        requiredCheckState: async () => checkState("success"),
        workflowJobs: async () => workflowJobs(),
      },
      watchOptions,
    ),
    (error) => {
      assert.match(errorMessage(error), /changed during job collection/);
      assert.equal(record(evidence(error).workflow).run_attempt, 2);
      return true;
    },
  );
  assert.equal(reads, 2);
});

void test("REST merge uses the exact SHA and verifies remote completion", async () => {
  for (const binding of [undefined, { run: 42, attempt: 2 }]) {
    let workflowReads = 0;
    const jobs = [
      ...workflowJobs(),
      ...workflowJobs().map((job) => ({
        ...job,
        id: job.id + 100,
        run_attempt: 2,
        check_run_url: job.check_run_url.replace(/\d+$/u, String(job.id + 100)),
      })),
    ];
    const calls: { method: string | undefined; endpoint: string; payload: unknown }[] = [];
    let merged = false;
    const client = await deliveryFixture(({ method, endpoint, body: payload }) => {
      calls.push({ method, endpoint, payload });
      if (endpoint === "repos/boburning/portcove/actions/runs/42") {
        workflowReads++;
        return Response.json({
          ...workflow({ status: "completed", conclusion: "success", run_attempt: 2 }),
          repository: { full_name: "boburning/portcove" },
        });
      }
      if (endpoint.includes("/actions/runs/42/jobs?"))
        return Response.json({ total_count: jobs.length, jobs });
      if (endpoint === "graphql") return Response.json(closingPage());
      if (endpoint === "repos/boburning/portcove/pulls/7/commits?per_page=100")
        return Response.json([{ sha: head, commit: { message: squashMessage.title } }]);
      if (endpoint === `repos/boburning/portcove/git/commits/${merge}`)
        return Response.json({
          sha: merge,
          message: `${squashMessage.title}\n\n${squashMessage.body}`,
        });
      if (endpoint === "repos/boburning/portcove/pulls/7") {
        return Response.json(
          merged ? pull({ merged: true, state: "closed", merge_commit_sha: merge }) : pull(),
        );
      }
      if (endpoint.includes("check-runs"))
        return Response.json({
          total_count: binding ? jobs.length : required.length,
          check_runs: binding
            ? jobs.map((job) => ({
                id: job.id,
                name: job.name,
                status: job.status,
                conclusion: job.conclusion,
                head_sha: head,
              }))
            : successfulRuns(),
        });
      if (endpoint.includes("/status?")) return Response.json({ total_count: 0, statuses: [] });
      if (endpoint === "repos/boburning/portcove/pulls/7/merge") {
        merged = true;
        assert.deepEqual(payload, {
          merge_method: "squash",
          sha: head,
          commit_title: squashMessage.title,
          commit_message: squashMessage.body,
        });
        return Response.json({
          merged: true,
          sha: merge,
          message: "Pull Request successfully merged",
        });
      }
      throw new Error(`unexpected endpoint ${endpoint}`);
    });
    const result = await client.merge(7, head, required, emptyIntent, squashMessage, binding);
    assert.equal(result.result.sha, merge);
    assert.equal(calls.filter((call) => call.method === "PUT").length, 1);
    assert.equal(
      calls.some((call) => call.endpoint === "graphql"),
      true,
    );
    assert.equal(workflowReads, binding ? 2 : 0);
  }
});

void test("REST-only merge readback survives GitHub clearing the inventory run's pull request", async () => {
  let merged = false;
  // The same closing-inventory run, before and after GitHub merges the pull request.
  const closing = restClosureResponder([[committedHead]]);
  const cleared = restClosureResponder([[committedHead]], {
    inventory: { runs: inventoryRun({ pull_requests: [] }) },
  });
  const calls: string[] = [];
  const client = await deliveryFixture((request) => {
    const { method, endpoint, body: payload } = request;
    calls.push(`${method} ${endpoint}`);
    if (endpoint === "repos/boburning/portcove/pulls/7")
      return Response.json(
        merged ? pull({ merged: true, state: "closed", merge_commit_sha: merge }) : pull(),
      );
    const closingResponse = (merged ? cleared : closing).respond(request);
    if (closingResponse) return closingResponse;
    if (endpoint === "repos/boburning/portcove/pulls/7/commits?per_page=100")
      return Response.json([{ sha: head, commit: { message: squashMessage.title } }]);
    if (endpoint === `repos/boburning/portcove/git/commits/${merge}`)
      return Response.json({
        sha: merge,
        message: `${squashMessage.title}\n\n${squashMessage.body}`,
      });
    if (endpoint.includes("check-runs"))
      return Response.json({ total_count: required.length, check_runs: successfulRuns() });
    if (endpoint.includes("/status?")) return Response.json({ total_count: 0, statuses: [] });
    if (endpoint === "repos/boburning/portcove/pulls/7/merge") {
      merged = true;
      assert.equal((payload as { sha?: string }).sha, head);
      return Response.json({
        merged: true,
        sha: merge,
        message: "Pull Request successfully merged",
      });
    }
    throw new Error(`unexpected endpoint ${endpoint}`);
  });
  const result = await client.merge(7, head, required, emptyIntent, squashMessage);
  assert.equal(result.result.sha, merge);
  assert.equal(result.closure_readback.closing?.source, "rest");
  assert.equal(result.closure_readback.closing?.inventory_suite, 91);
  assert.equal(calls.filter((call) => call.startsWith("PUT")).length, 1);
});

void test("bound merge refuses stale, pending, failed and invalid workflow identities", async () => {
  for (const change of [
    { id: 43 },
    { head_sha: "d".repeat(40) },
    { run_attempt: 3 },
    { status: "in_progress", conclusion: null },
    { conclusion: "failure" },
  ]) {
    const client = await deliveryFixture();
    client.workflowRun = async () => ({
      ...workflow({
        status: "completed",
        conclusion: "success",
        run_attempt: 2,
        ...change,
      }),
    });
    await assert.rejects(
      client.merge(7, head, required, emptyIntent, squashMessage, { run: 42, attempt: 2 }),
      /Merge workflow/u,
    );
  }
  for (const binding of [
    { run: 0, attempt: 2 },
    { run: 42, attempt: NaN },
  ]) {
    const client = await deliveryFixture();
    await assert.rejects(
      client.merge(7, head, required, emptyIntent, squashMessage, binding),
      /positive run and attempt/u,
    );
  }
});

void test("REST merge checks the reviewed composition before and after mutation", async () => {
  const preview = "d".repeat(40);
  const tree = "e".repeat(40);
  const moved = "f".repeat(40);
  const baseRef = { sha: base, ref: "main" };
  for (const scenario of [
    "success",
    "preview",
    "first-branch",
    "first-retargeted",
    "branch",
    "parent",
    "tree",
    "retargeted",
  ]) {
    let mutations = 0;
    let branchReads = 0;
    let lastEndpoint = "";
    const client = await deliveryFixture(({ endpoint }) => {
      const previousEndpoint = lastEndpoint;
      lastEndpoint = endpoint;
      if (endpoint === "graphql") return Response.json(closingPage());
      if (endpoint === "repos/boburning/portcove/pulls/7/commits?per_page=100")
        return Response.json([{ sha: head, commit: { message: squashMessage.title } }]);
      if (endpoint === "repos/boburning/portcove/pulls/7")
        return Response.json(
          mutations
            ? pull({
                merged: true,
                state: "closed",
                merge_commit_sha: merge,
                base: scenario === "retargeted" ? { ...baseRef, ref: "other" } : baseRef,
              })
            : pull({
                merge_commit_sha: preview,
                base: scenario === "first-retargeted" ? { ...baseRef, ref: "other" } : baseRef,
              }),
        );
      if (endpoint.includes("check-runs"))
        return Response.json({ total_count: required.length, check_runs: successfulRuns() });
      if (endpoint.includes("/status?")) return Response.json({ total_count: 0, statuses: [] });
      if (endpoint === `repos/boburning/portcove/git/commits/${preview}`)
        return Response.json({
          sha: preview,
          tree: { sha: scenario === "preview" ? moved : tree },
          parents: [{ sha: base }, { sha: head }],
        });
      if (endpoint === "repos/boburning/portcove/branches/main") {
        branchReads++;
        const drifted =
          scenario === "first-branch"
            ? branchReads === 1
            : scenario === "branch" && branchReads === 2;
        return Response.json({ commit: { sha: drifted ? moved : base } });
      }
      if (endpoint === "repos/boburning/portcove/pulls/7/merge") {
        assert.equal(previousEndpoint, "repos/boburning/portcove/branches/main");
        mutations++;
        return Response.json({ merged: true, sha: merge });
      }
      if (endpoint === `repos/boburning/portcove/git/commits/${merge}`)
        return Response.json({
          sha: merge,
          message: `${squashMessage.title}\n\n${squashMessage.body}`,
          tree: { sha: scenario === "tree" ? moved : tree },
          parents: [{ sha: scenario === "parent" ? moved : base }],
        });
      throw new Error(`unexpected endpoint ${endpoint}`);
    });
    const expected = { head, target: base, tree };
    const operation = client.merge(
      7,
      head,
      required,
      emptyIntent,
      squashMessage,
      undefined,
      { target: base, tree },
      undefined,
      "main",
    );
    if (scenario === "success") {
      const result = await operation;
      assert.equal(result.result.sha, merge);
      assert.deepEqual(result.expected_composition, expected);
    } else if (["preview", "first-branch", "branch"].includes(scenario)) {
      await assert.rejects(operation, /composition differs|target advanced|target differs/u);
      assert.equal(branchReads, scenario === "branch" ? 2 : 1);
      assert.equal(mutations, 0);
      continue;
    } else if (scenario === "first-retargeted") {
      await assert.rejects(operation, /authorized target ref/u);
      assert.equal(branchReads, 0);
      assert.equal(mutations, 0);
      continue;
    } else {
      await assert.rejects(operation, (error) => {
        assert.equal(deliveryError(error).operationStatus, "unknown");
        assert.equal(evidence(error).merge_commit_sha, merge);
        assert.deepEqual(evidence(error).expected_composition, expected);
        const actual = record(record(evidence(error).closure_readback).actual_commit);
        assert.equal(actual.sha, merge);
        assert.deepEqual(actual.parents, [{ sha: scenario === "parent" ? moved : base }]);
        assert.deepEqual(actual.tree, { sha: scenario === "tree" ? moved : tree });
        return true;
      });
    }
    assert.equal(mutations, 1);
  }
});

void test("REST merge CLI takes target and tree together", () => {
  const tree = "e".repeat(40);
  assert.deepEqual(parseArguments(["merge", "--target", base, "--tree", tree]).options, {
    "--target": base,
    "--tree": tree,
  });
  assert.throws(() => parseArguments(["merge", "--target", base]), /supplied together/u);
  assert.throws(() => parseArguments(["merge", "--tree", tree]), /supplied together/u);
});

void test("bound merge refuses an attempt change after check and closure collection", async () => {
  const client = await deliveryFixture();
  let reads = 0;
  client.workflowRun = async () => ({
    ...workflow({
      status: "completed",
      conclusion: "success",
      run_attempt: ++reads === 1 ? 2 : 3,
    }),
  });
  client.requiredCheckState = async () => ({
    pull: pull(),
    head,
    contexts: requiredCheckContexts(successfulRuns(), [], required),
    jobs: workflowJobs(),
  });
  client.pullCommits = async () => [{ sha: head, commit: { message: squashMessage.title } }];
  await assert.rejects(
    client.merge(7, head, required, emptyIntent, squashMessage, { run: 42, attempt: 2 }),
    /Merge workflow/u,
  );
  assert.equal(reads, 2);
});

void test("merge command errors are reconciled through remote readback before retry", async () => {
  let merged = false;
  const client = await deliveryFixture(({ endpoint }) => {
    if (endpoint === "graphql") return Response.json(closingPage());
    if (endpoint === "repos/boburning/portcove/pulls/7/commits?per_page=100")
      return Response.json([{ sha: head, commit: { message: squashMessage.title } }]);
    if (endpoint === `repos/boburning/portcove/git/commits/${merge}`)
      return Response.json({
        sha: merge,
        message: `${squashMessage.title}\n\n${squashMessage.body}`,
      });
    if (endpoint === "repos/boburning/portcove/pulls/7")
      return Response.json(
        merged ? pull({ merged: true, state: "closed", merge_commit_sha: merge }) : pull(),
      );
    if (endpoint.includes("check-runs"))
      return Response.json({ total_count: required.length, check_runs: successfulRuns() });
    if (endpoint.includes("/status?")) return Response.json({ total_count: 0, statuses: [] });
    if (endpoint === "repos/boburning/portcove/pulls/7/merge") {
      merged = true;
      throw new Error("local cleanup failed after request");
    }
    throw new Error(`unexpected endpoint ${endpoint}`);
  });
  const result = await client.merge(7, head, required, emptyIntent, squashMessage);
  assert.equal(result.result.sha, merge);
  assert.match(String(result.result.message), /readback confirmed/);
});

void test("merge reports unknown when mutation and remote readback are both ambiguous", async () => {
  const client = await deliveryFixture(({ endpoint }) => {
    if (endpoint === "graphql") return Response.json(closingPage());
    throw new Error("connection closed");
  });
  client.pullCommits = async () => [{ sha: head, commit: { message: squashMessage.title } }];
  client.requiredCheckState = async () => ({
    head,
    pull: pull(),
    contexts: requiredCheckContexts(successfulRuns(), [], required),
  });
  client.pull = async () => {
    throw new Error("readback unavailable");
  };
  await assert.rejects(
    async () => await client.merge(7, head, required, emptyIntent, squashMessage),
    (error) =>
      deliveryError(error).operationStatus === "unknown" &&
      evidence(error).pull_request === 7 &&
      /outcome is unknown/.test(errorMessage(error)),
  );
});

void test("merge refuses draft conflict and incomplete-check states before mutation", async () => {
  for (const overrides of [{ draft: true }, { mergeable: false }, { mergeable: null }]) {
    const client = await deliveryFixture();
    client.pull = async () => pull(overrides);
    client.checkRuns = async () => successfulRuns();
    client.commitStatuses = async () => [];
    await assert.rejects(
      async () => await client.merge(7, head, required),
      /draft|conflict|determined/,
    );
  }
  const client = await deliveryFixture();
  client.pull = async () => pull();
  client.checkRuns = async () => successfulRuns().slice(1);
  client.commitStatuses = async () => [];
  await assert.rejects(async () => await client.merge(7, head, required), /not successful/);
});

async function closureGuardClient(
  pages: unknown[],
  commits = [{ sha: head, commit: { message: "fix: scoped component" } }],
  respond?: (request: DeliveryFixtureRequest) => unknown,
) {
  let index = 0;
  const client = await deliveryFixture((request) => {
    if (request.endpoint === "graphql")
      return Response.json(requiredFixture(pages[Math.min(index++, pages.length - 1)]));
    if (respond) return respond(request);
    assert.fail("Closure refusal must precede merge mutation");
  });
  client.requiredCheckState = async () => ({
    head,
    pull: pull(),
    contexts: requiredCheckContexts(successfulRuns(), [], required),
  });
  client.pullCommits = async () => commits;
  return client;
}

void test("empty component intent refuses keyword-free manual closure relationships", async () => {
  const page = closingPage({
    closingIssuesReferences: {
      totalCount: 1,
      nodes: [
        { id: "manual-issue", number: 244, repository: { nameWithOwner: "boburning/portcove" } },
      ],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  const client = await closureGuardClient([page]);
  await assert.rejects(
    async () => await client.merge(7, head, required, emptyIntent, squashMessage),
    /Undeclared closing relationship/,
  );
});

void test("unchanged source head does not hide PR body or relationship changes", async () => {
  for (const second of [
    closingPage({ body: "Related to #202." }),
    closingPage({
      closingIssuesReferences: {
        totalCount: 1,
        nodes: [
          { id: "manual-issue", number: 244, repository: { nameWithOwner: "boburning/portcove" } },
        ],
        pageInfo: { hasNextPage: false, endCursor: null },
      },
    }),
  ]) {
    await assert.rejects(
      async () =>
        await (
          await closureGuardClient([closingPage(), second])
        ).merge(7, head, required, emptyIntent, squashMessage),
      /changed before merge/,
    );
  }
});

const committedHead = { event: "committed", sha: head };
const timelineUrl = (page: number) =>
  `https://api.github.com/repositories/1/issues/7/timeline?per_page=100&page=${page}`;

type RestClosureOptions = {
  body?: string;
  pulls?: readonly Record<string, unknown>[];
  inventory?: { checks?: unknown; runs?: unknown };
};

function inventoryCheck(overrides: Record<string, unknown> = {}) {
  return {
    id: 90,
    name: "closing-inventory",
    head_sha: head,
    status: "completed",
    conclusion: "success",
    app: { slug: "github-actions" },
    check_suite: { id: 91 },
    ...overrides,
  };
}

function inventoryRun(overrides: Record<string, unknown> = {}) {
  return {
    total_count: 1,
    workflow_runs: [
      {
        check_suite_id: 91,
        path: ".github/workflows/closing-inventory.yml",
        event: "pull_request_target",
        status: "completed",
        conclusion: "success",
        pull_requests: [{ number: 7 }],
        ...overrides,
      },
    ],
  };
}

function restClosureResponder(
  timeline: unknown[][],
  { body = "Related to #244.", pulls = [], inventory = {} }: RestClosureOptions = {},
) {
  const requests: string[] = [];
  let pullReads = 0;
  return {
    requests,
    respond({ method, endpoint }: DeliveryFixtureRequest) {
      requests.push(`${method} ${endpoint}`);
      if (endpoint === "graphql")
        return Response.json(
          { message: "GitHub GraphQL is not available from this session" },
          { status: 403 },
        );
      if (endpoint === "repos/boburning/portcove/pulls/7")
        return Response.json({
          number: 7,
          title: "fix: safe delivery",
          body,
          head: { sha: head },
          ...pulls[pullReads++],
        });
      if (
        endpoint ===
        `repos/boburning/portcove/commits/${head}/check-runs?check_name=closing-inventory&filter=all&per_page=100`
      )
        return Response.json(
          inventory.checks ?? { total_count: 1, check_runs: [inventoryCheck()] },
        );
      if (endpoint === "repos/boburning/portcove/actions/runs?check_suite_id=91&per_page=1")
        return Response.json(inventory.runs ?? inventoryRun());
      const page =
        /^repos\/boburning\/portcove\/issues\/7\/timeline\?per_page=100&page=(\d+)$/u.exec(
          endpoint,
        );
      if (page) {
        const index = Number(page[1]) - 1;
        return Response.json(timeline[index] ?? [], {
          headers:
            index < timeline.length - 1 ? { link: `<${timelineUrl(index + 2)}>; rel="next"` } : {},
        });
      }
      return undefined;
    },
  };
}

const fullPage = () => Array.from({ length: 100 }, () => ({ event: "commented" }));

void test("a merged REST readback accepts only the closing-inventory suite verified before merge", async () => {
  // GitHub clears a workflow run's pull_requests once its pull request merges.
  const merged = { runs: inventoryRun({ pull_requests: [] }) };
  const read = async (options?: { mergedSuite?: number }) =>
    await readClosingRelationships(
      await fixtureGitHub(restClosureResponder([[committedHead]], { inventory: merged }).respond),
      "boburning/portcove",
      7,
      options,
    );
  const before = await readClosingRelationships(
    await fixtureGitHub(restClosureResponder([[committedHead]]).respond),
    "boburning/portcove",
    7,
  );
  assert.equal(before.inventory_suite, 91, "the pre-merge read records its verified suite");
  const after = await read({ mergedSuite: before.inventory_suite });
  assert.equal(after.fingerprint, before.fingerprint, "the suite is evidence, not identity");
  await assert.rejects(read(), /did not run for this pull request/);
  await assert.rejects(
    read({ mergedSuite: 92 }),
    /did not run for this pull request/,
    "a different suite cannot vouch for the merged pull request",
  );
});

void test("REST closure reconstruction replaces refused GraphQL and fails closed on manual links", async () => {
  const read = async (responder: ReturnType<typeof restClosureResponder>) =>
    await readClosingRelationships(await fixtureGitHub(responder.respond), "boburning/portcove", 7);
  const quiet = restClosureResponder([[committedHead, { event: "cross-referenced" }]]);
  const observed = await read(quiet);
  assert.equal(observed.source, "rest");
  assert.deepEqual(observed.relationships, []);
  assert.equal(observed.head, head);
  assert.equal(
    observed.fingerprint,
    (
      await readClosingRelationships(
        await fixtureGitHub(() => Response.json(closingPage())),
        "boburning/portcove",
        7,
      )
    ).fingerprint,
    "GraphQL and REST observations of the same pull request share one fingerprint",
  );
  assert.deepEqual(quiet.requests, [
    "POST graphql",
    "GET repos/boburning/portcove/pulls/7",
    "GET repos/boburning/portcove/issues/7/timeline?per_page=100&page=1",
    `GET repos/boburning/portcove/commits/${head}/check-runs?check_name=closing-inventory&filter=all&per_page=100`,
    "GET repos/boburning/portcove/actions/runs?check_suite_id=91&per_page=1",
    "GET repos/boburning/portcove/pulls/7",
  ]);

  for (const [inventory, pattern] of [
    [{ checks: { total_count: 0, check_runs: [] } }, /has not succeeded on this head/],
    [
      {
        checks: {
          total_count: 2,
          check_runs: [inventoryCheck(), inventoryCheck({ id: 95, conclusion: "failure" })],
        },
      },
      /has not succeeded on this head/,
    ],
    [
      {
        checks: {
          total_count: 1,
          check_runs: [inventoryCheck({ status: "in_progress", conclusion: null })],
        },
      },
      /has not succeeded on this head/,
    ],
    [
      { checks: { total_count: 1, check_runs: [inventoryCheck({ head_sha: base })] } },
      /has not succeeded/,
    ],
    [
      { checks: { total_count: 1, check_runs: [inventoryCheck({ app: { slug: "other-app" } })] } },
      /has not succeeded/,
    ],
    [{ runs: inventoryRun({ event: "pull_request" }) }, /trusted default-branch workflow/],
    [
      { runs: inventoryRun({ path: ".github/workflows/ci.yml" }) },
      /trusted default-branch workflow/,
    ],
    [{ runs: inventoryRun({ check_suite_id: 92 }) }, /trusted default-branch workflow/],
    [{ runs: { total_count: 0, workflow_runs: [] } }, /trusted default-branch workflow/],
    [
      { runs: inventoryRun({ pull_requests: [{ number: 8 }] }) },
      /did not run for this pull request/,
    ],
    [{ runs: inventoryRun({ pull_requests: [] }) }, /did not run for this pull request/],
    [
      { runs: inventoryRun({ pull_requests: [{ number: 7 }, { number: 8 }] }) },
      /did not run for this pull request/,
    ],
  ] as const)
    await assert.rejects(
      async () => await read(restClosureResponder([[committedHead]], { inventory })),
      pattern,
    );

  assert.deepEqual(
    (
      await read(
        restClosureResponder([[committedHead]], { body: "Closes #244 and fixes other/repo#3" }),
      )
    ).relationships,
    ["boburning/portcove#244", "other/repo#3"],
  );
  assert.deepEqual(
    (await read(restClosureResponder([fullPage(), [committedHead]]))).relationships,
    [],
    "Pagination follows the Link header across a full page",
  );

  for (const [timeline, options, pattern] of [
    [[fullPage(), [committedHead, { event: "connected" }]], {}, /manual Development link/],
    [[[committedHead, { event: "disconnected" }]], {}, /manual Development link/],
    [[[{ event: "committed", sha: base }]], {}, /not bound to the pull request head/],
    [[["not an event"]], {}, /incomplete/],
    [Array.from({ length: 31 }, () => fullPage()), {}, /timeline is incomplete/],
    [[[committedHead]], { body: "Fixes **#244**" }, /cannot interpret exactly/],
    [[[committedHead]], { body: "Fixes GH-244, closes #3" }, /cannot interpret exactly/],
    [[[committedHead]], { body: "_Fixes #244_" }, /cannot interpret exactly/],
    [[[committedHead]], { body: "Fixes &#35;244" }, /cannot interpret exactly/],
    [[[committedHead]], { body: "**Fixes**: #244" }, /cannot interpret exactly/],
    [[[committedHead]], { body: "_Fixes_: #244" }, /cannot interpret exactly/],
    [[[committedHead]], { body: 'Fixes <a href="x">#244</a>' }, /cannot interpret exactly/],
    [[[committedHead]], { body: 'Fixes "#244"' }, /cannot interpret exactly/],
    [[[committedHead]], { body: "Fixes \uff03244" }, /cannot interpret exactly/],
    [[[committedHead]], { body: "Fixes\u200b#244" }, /cannot interpret exactly/],
    [[[committedHead]], { pulls: [{}, { body: "Closes #9" }] }, /changed during pagination/],
  ] as const)
    await assert.rejects(
      async () => await read(restClosureResponder(timeline as unknown[][], options)),
      pattern,
    );

  const merged = restClosureResponder([[committedHead, { event: "connected" }]]);
  const client = await deliveryFixture(
    (request) =>
      merged.respond(request) ?? assert.fail("Closure refusal must precede merge mutation"),
  );
  client.requiredCheckState = async () => ({
    head,
    pull: pull(),
    contexts: requiredCheckContexts(successfulRuns(), [], required),
  });
  client.pullCommits = async () => [{ sha: head, commit: { message: "fix: scoped component" } }];
  await assert.rejects(
    async () => await client.merge(7, head, required, emptyIntent, squashMessage),
    /manual Development link is unknown over REST/,
  );
  assert.equal(
    merged.requests.some((request) => request.startsWith("PUT")),
    false,
  );
});

void test("GraphQL closure integrity failures never fall back to REST", async () => {
  for (const respond of [
    () => Response.json(closingPage({ headRefOid: "not-a-sha" })),
    () => Response.json({ message: "unavailable" }, { status: 502 }),
    () => Response.json({ data: null, errors: [{ message: "Something went wrong" }] }),
  ]) {
    const requests: string[] = [];
    await assert.rejects(
      async () =>
        await readClosingRelationships(
          await fixtureGitHub((request) => {
            requests.push(request.endpoint);
            return respond();
          }),
          "boburning/portcove",
          7,
        ),
    );
    assert.ok(requests.length > 0 && requests.every((endpoint) => endpoint === "graphql"));
  }
});

void test("candidate commit and actual proposed squash text require explicit closure permission", async () => {
  for (const text of [
    "Fixes https://github.com/boburning/portcove/issues/244",
    "Fixes https://github.com/other/repo/issues/244",
  ]) {
    await assert.rejects(
      async () =>
        await (
          await closureGuardClient([closingPage()], [{ sha: head, commit: { message: text } }])
        ).merge(7, head, required, emptyIntent, squashMessage),
      /Undeclared/,
    );
    await assert.rejects(
      async () =>
        await (
          await closureGuardClient([closingPage()])
        ).merge(7, head, required, emptyIntent, {
          ...squashMessage,
          body: text,
        }),
      /Undeclared/,
    );
  }
  await assert.rejects(
    async () =>
      await (
        await closureGuardClient(
          [closingPage()],
          [{ sha: head, commit: { message: "Closes #244" } }],
        )
      ).merge(7, head, required, emptyIntent, squashMessage),
    /Undeclared/,
  );
  await assert.rejects(
    async () =>
      await (
        await closureGuardClient([closingPage()])
      ).merge(7, head, required, emptyIntent, {
        ...squashMessage,
        body: "Fixes: #244",
      }),
    /Undeclared/,
  );
  await assert.rejects(
    async () =>
      await (
        await closureGuardClient([closingPage()])
      ).merge(7, head, required, undefined, squashMessage),
    /independent/,
  );
});

void test("unexpected actual squash message preserves a merged outcome without retry", async () => {
  let writes = 0;
  const client = await closureGuardClient([closingPage()], undefined, ({ method }) => {
    if (method === "PUT") {
      writes++;
      return Response.json({ merged: true, sha: merge, message: "merged" });
    }
    return Response.json({ sha: merge, message: "Unexpected Closes #244" });
  });
  client.pull = async () => pull({ merged: true, state: "closed", merge_commit_sha: merge });
  await assert.rejects(
    async () => await client.merge(7, head, required, emptyIntent, squashMessage),
    (error) =>
      deliveryError(error).operationStatus === "unknown" &&
      evidence(error).merge_commit_sha === merge &&
      /Actual merged commit message differs/.test(errorMessage(error)) &&
      record(record(evidence(error).closure_readback).actual_commit).message ===
        "Unexpected Closes #244" &&
      record(record(evidence(error).closure_readback).mutation).merged === true &&
      record(record(evidence(error).closure_readback).pull).merge_commit_sha === merge,
  );
  assert.equal(writes, 1);
});

void test("delivery help shares supported flags and performs no API work", () => {
  assert.match(deliveryHelp("watch"), /--progress/);
  assert.match(deliveryHelp("renovate-check"), /--summary/);
  assert.deepEqual(parseArguments(["watch", "--help"]), {
    command: "watch",
    options: { "--help": true },
  });
  assert.throws(() => parseArguments(["merge", "--progress"]), /unsupported/);
  assert.throws(() => deliveryHelp("unknown"), /unknown command/);
});
void test("progress is change-only and preserves source/run/attempt identity", () => {
  const output: string[] = [];
  const progress = createWatchProgress((text) => output.push(text));
  const observation: import("./pr-delivery.mts").WatchObservation = {
    kind: "delivery-observation",
    head,
    run: 42,
    attempt: 1,
    workflow: { head_sha: head, run_attempt: 1, status: "in_progress", conclusion: null },
    contexts: [{ context: "frontend", outcome: "pending", conclusion: "pending" }],
  };
  progress(observation);
  progress({ ...observation, recorded_at: "later" });
  assert.equal(output.length, 1);
  progress({
    ...observation,
    contexts: [{ context: "frontend", outcome: "success", conclusion: "success" }],
  });
  assert.equal(output.length, 2);
  progress({ ...observation, workflow: { ...observation.workflow, head_sha: base } });
  assert.equal(output.length, 3);
  assert.match(requiredFixture(output[2]), new RegExp(head));
  assert.match(requiredFixture(output[2]), new RegExp(base));
  assert.match(requiredFixture(output[2]), /42\/1/);
  assert(output.every((text) => Buffer.byteLength(text + "\n") <= 16 * 1024));
});

void test("command help and incompatible output modes fail offline before network access", () => {
  for (const command of ["watch", "renovate-check", "merge"]) {
    const result = spawnHelp(process.execPath, ["scripts/pr-delivery.mts", command, "--help"], {
      encoding: "utf8",
      timeout: 5000,
      env: { ...process.env, PATH: "" },
    });
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /usage:/);
    assert.equal(result.stderr, "");
  }
  const incompatible = spawnHelp(
    process.execPath,
    ["scripts/pr-delivery.mts", "renovate-check", "--queue", "--json", "--summary"],
    { encoding: "utf8", timeout: 5000, env: { ...process.env, PATH: "" } },
  );
  assert.equal(incompatible.status, 1);
  assert.match(incompatible.stderr, /mutually exclusive/);
});
void test("all authored Renovate next-action branches preserve current execution authority", () => {
  assert.doesNotMatch(
    inspectRenovateQueue.toString(),
    /configured operational board|Accepted coordinator assignments|Confirm the accepted assignment/,
  );
});

void test("selective retry retains independent success but refuses newer authoritative executions", async () => {
  const old = workflowJobs();
  const rerun = {
    ...requiredFixture(old[0]),
    id: 100,
    run_attempt: 2,
    check_run_url: "https://api.github.com/repos/boburning/portcove/check-runs/100",
  };
  const state = checkState("success");
  requiredFixture(state.contexts[0]).check_run_id = 100;
  const client = {
    workflowRun: async () =>
      workflow({ run_attempt: 2, status: "completed", conclusion: "success" }),
    requiredCheckState: async () => state,
    workflowJobs: async () => [...old, rerun],
  };
  await watchRequiredChecks(client, { ...watchOptions, attempt: 2 });
  for (const newer of [
    { ...rerun, conclusion: "failure" },
    { ...rerun, status: "in_progress", conclusion: null },
  ]) {
    await assert.rejects(
      watchRequiredChecks(
        { ...client, workflowJobs: async () => [...old, newer] },
        { ...watchOptions, attempt: 2 },
      ),
    );
    const stale = checkState("success");
    await assert.rejects(
      watchRequiredChecks(
        {
          ...client,
          requiredCheckState: async () => stale,
          workflowJobs: async () => [...old, newer],
        },
        { ...watchOptions, attempt: 2 },
      ),
    );
  }
  await assert.rejects(
    watchRequiredChecks(
      {
        ...client,
        workflowJobs: async () => [
          ...old,
          rerun,
          {
            ...rerun,
            id: 101,
            check_run_url: "https://api.github.com/repos/boburning/portcove/check-runs/101",
          },
        ],
      },
      { ...watchOptions, attempt: 2 },
    ),
    /invalid or duplicate/,
  );
});

async function inspectionClient(
  options: {
    pull?: Partial<DeliveryPull>;
    checks?: ReturnType<typeof successfulRuns>;
    changeHead?: boolean;
    changeTarget?: boolean;
    incomplete?: boolean;
    paginated?: boolean;
    workflow?: Partial<DeliveryWorkflow>;
    workflowAfter?: Partial<DeliveryWorkflow>;
    jobs?: ReturnType<typeof workflowJobs>;
  } = {},
) {
  let pullReads = 0;
  let targetReads = 0;
  let workflowReads = 0;
  const calls: string[] = [];
  const client = await deliveryFixture(({ endpoint, method }) => {
    assert.equal(method, "GET", "inspection must issue only GETs");
    calls.push(endpoint);
    if (endpoint.endsWith("/pulls/7")) {
      pullReads++;
      return Response.json(
        pull({
          base: { sha: base, ref: "main" },
          ...options.pull,
          ...(options.changeHead && pullReads > 1 ? { head: { sha: merge } } : {}),
        }),
      );
    }
    if (endpoint.endsWith("/branches/main")) {
      targetReads++;
      return Response.json({
        commit: { sha: options.changeTarget && targetReads > 1 ? merge : base },
      });
    }
    if (endpoint.includes("/check-runs?")) {
      const runs = (options.checks ?? successfulRuns()).map((check) => ({
        head_sha: head,
        ...check,
      }));
      if (options.paginated)
        return Response.json(
          {
            total_count: runs.length,
            check_runs: endpoint.includes("page=2") ? runs.slice(3) : runs.slice(0, 3),
          },
          endpoint.includes("page=2")
            ? {}
            : {
                headers: {
                  link:
                    "<https://api.github.com/repos/boburning/portcove/commits/" +
                    head +
                    '/check-runs?filter=all&per_page=100&page=2>; rel="next"',
                },
              },
        );
      return Response.json({
        total_count: runs.length + (options.incomplete ? 1 : 0),
        check_runs: runs,
      });
    }
    if (endpoint.includes("/status?")) return Response.json({ total_count: 0, statuses: [] });
    if (endpoint.includes("/actions/runs/42/jobs?")) {
      const jobs =
        options.jobs ??
        workflowJobs().filter((job) =>
          (options.checks ?? successfulRuns()).some((check) => check.id === job.id),
        );
      return Response.json({ total_count: jobs.length, jobs });
    }
    if (endpoint.endsWith("/actions/runs/42"))
      return Response.json({
        id: 42,
        run_attempt: 1,
        head_sha: head,
        repository: { full_name: "boburning/portcove" },
        status: "in_progress",
        conclusion: null,
        ...options.workflow,
        ...(workflowReads++ > 0 ? options.workflowAfter : {}),
      });
    throw new Error(`Unexpected inspection read: ${endpoint}`);
  });
  return { client, calls };
}
const inspectOptions = { number: 7, head, contexts: required };

void test("inspection observes pending, failure, success, changed head and confirmed merge without mutations", async () => {
  for (const [checks, expected] of [
    [[], "Inspect the retained"],
    [successfulRuns().map((run) => ({ ...run, conclusion: "failure" })), "Inspect failed"],
    [successfulRuns(), "Complete or reconcile independent review"],
  ] as const) {
    const fixture = await inspectionClient({ checks: [...checks] });
    const result = await inspectDelivery(fixture.client, inspectOptions);
    assert.equal(result.observation, "complete");
    assert.ok(result.next_action.startsWith(expected));
    assert.equal(result.review.state, "unknown");
    assert.equal(fixture.calls.length, 6);
  }
  const changed = await inspectDelivery(
    (await inspectionClient({ pull: { head: { sha: merge } } })).client,
    inspectOptions,
  );
  assert.equal(changed.source.matches, false);
  assert.match(changed.next_action, /observed source head/);
  const merged = await inspectDelivery(
    (await inspectionClient({ pull: { state: "closed", merged: true, merge_commit_sha: merge } }))
      .client,
    inspectOptions,
  );
  assert.equal(merged.pull.merge_commit_sha, merge);
  assert.match(merged.next_action, /Reconcile the owning issue/);
  const paginated = await inspectionClient({ paginated: true });
  assert.ok(
    (await inspectDelivery(paginated.client, inspectOptions)).checks.every(
      (check) => check.outcome === "success",
    ),
  );
  assert.equal(paginated.calls.length, 7);
});

void test("actual inspect CLI accepts its documented arguments and completes SDK reads without a watch deadline", (t) => {
  const root = mkdtempSync(path.join(os.tmpdir(), "sdk-inspect-cli-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const preload = path.join(root, "fetch.mjs");
  const observed = pull({ base: { sha: base, ref: "main" } });
  writeFileSync(
    preload,
    `import assert from "node:assert/strict";
    const pull=${JSON.stringify(observed)},checks=${JSON.stringify(successfulRuns())};
    globalThis.fetch=async(input,init)=>{
      const url=new URL(input instanceof Request?input.url:String(input));
      assert.equal(url.origin,"https://api.github.com");assert.equal(init.method,"GET");
      if(url.pathname.endsWith("/pulls/7"))return Response.json(pull);
      if(url.pathname.endsWith("/branches/main"))return Response.json({commit:{sha:${JSON.stringify(base)}}});
      if(url.pathname.endsWith("/check-runs"))return Response.json({total_count:checks.length,check_runs:checks});
      if(url.pathname.endsWith("/status"))return Response.json({total_count:0,statuses:[]});
      throw Error("Unexpected controlled inspector read");
    };`,
  );
  const result = spawnHelp(
    process.execPath,
    [
      "--import",
      pathToFileURL(preload).href,
      fileURLToPath(new URL("./pr-delivery.mts", import.meta.url)),
      "inspect",
      "--pr",
      "7",
      "--head",
      head,
      "--json",
    ],
    {
      encoding: "utf8",
      timeout: 10000,
      env: { ...process.env, GH_TOKEN: "synthetic-inspect-only", GITHUB_TOKEN: "", CI: "true" },
    },
  );
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  const report = record(JSON.parse(result.stdout));
  assert.equal(report.observation, "complete");
  assert.equal(record(report.source).matches, true);
  assert.equal(record(report.review).state, "unknown");
});

void test("inspection refuses incomplete pagination, contradictory PR fields and source/target changes during collection", async () => {
  for (const options of [
    { incomplete: true },
    { changeHead: true },
    { changeTarget: true },
    { pull: { merged: true, state: "open", merge_commit_sha: null } },
    { pull: { base: { sha: base } } },
  ] satisfies Parameters<typeof inspectionClient>[0][]) {
    await assert.rejects(
      inspectDelivery((await inspectionClient(options)).client, inspectOptions),
      (error) =>
        deliveryError(error).operationStatus === "unknown" &&
        evidence(error).observation === "unknown",
    );
  }
});

void test("inspection verifies hashed finite references without converting declarations into approval", async (t) => {
  const root = mkdtempSync(path.join(os.tmpdir(), "delivery-inspection-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const file = path.join(root, "review Ω.txt");
  writeFileSync(file, "retained reviewer output Ω\n");
  const reference = {
    path: file,
    sha256: createHash("sha256").update(readFileSync(file)).digest("hex"),
  };
  const declaration = {
    format_version: 1,
    pull_request: 7,
    review: { head, target: base, result: "clear", reference },
    acceptance: { head, result: "passed", reference },
    watcher: { head, run: 42, attempt: 1, deadline: "2026-10-19T00:00:00Z", reference },
  };
  const inspect = async (
    value = declaration,
    options: Parameters<typeof inspectionClient>[0] = {},
    now = Date.parse("2026-10-18T00:00:00Z"),
  ) =>
    inspectDelivery((await inspectionClient(options)).client, {
      ...inspectOptions,
      references: parseInspectionReferences(JSON.stringify(value), 7),
      now: () => now,
    });
  const valid = await inspect(declaration, {
    workflow: { status: "completed", conclusion: "success" },
  });
  assert.equal(valid.review.state, "referenced");
  assert.equal(valid.acceptance.result, "passed");
  assert.equal(valid.watcher.state, "referenced");
  assert.match(valid.next_action, /Verify current authority/);
  assert.match(valid.boundary, /no approval/);
  assert.match((await inspect(declaration, { checks: [] })).next_action, /Continue the existing/);
  assert.match(
    (
      await inspect(declaration, {
        checks: [],
        workflow: { status: "completed", conclusion: "failure" },
      })
    ).next_action,
    /terminal workflow.*cannot resume/,
  );
  const previous = successfulRuns().map((check) => ({ ...check, conclusion: "failure" }));
  const retried = successfulRuns().map((check) => ({ ...check, id: check.id + 100 }));
  const jobs = workflowJobs();
  const failed = jobs.map((job) => ({ ...job, conclusion: "failure" }));
  const retryJobs = jobs.map((job) => ({
    ...job,
    id: job.id + 100,
    run_attempt: 2,
    check_run_url: `https://api.github.com/repos/boburning/portcove/check-runs/${job.id + 100}`,
  }));
  const retry = { ...declaration, watcher: { ...declaration.watcher, attempt: 2 } };
  const finished = {
    workflow: { run_attempt: 2, status: "completed", conclusion: "success" },
    checks: [...previous, ...retried],
    jobs: [...failed, ...retryJobs],
  };
  const resolved = await inspect(retry, finished);
  assert.ok(resolved.checks.every((check) => check.outcome === "success"));
  assert.match(resolved.next_action, /Verify current authority/);
  const unbound = await inspect(declaration, finished);
  assert.ok(unbound.checks.every((check) => check.outcome === "failure"));
  const active = await inspect(retry, {
    workflow: { run_attempt: 2 },
    checks: previous,
    jobs: failed,
  });
  assert.ok(active.checks.every((check) => check.outcome === "pending"));
  assert.match(active.next_action, /Continue the existing/);
  await assert.rejects(
    inspect(retry, { ...finished, workflowAfter: { run_attempt: 3 } }),
    /workflow changed during inspection/,
  );
  let timeReads = 0;
  await assert.rejects(
    inspectDelivery((await inspectionClient({ checks: [] })).client, {
      ...inspectOptions,
      references: parseInspectionReferences(JSON.stringify(declaration), 7),
      now: () => Date.parse(declaration.watcher.deadline) - (timeReads++ === 0 ? 1 : 0),
    }),
    /watcher deadline expired during inspection/,
  );
  for (const [options, now] of [
    [{ checks: [], workflow: { run_attempt: 2 } }, Date.parse("2026-10-18T00:00:00Z")],
    [{ checks: [] }, Date.parse(declaration.watcher.deadline)],
  ] as const) {
    const result = await inspect(declaration, { ...options, checks: [] }, now);
    assert.equal(result.watcher.state, "unknown");
    assert.match(result.next_action, /do not resume a stale wait or renew/);
  }
  for (const workflow of [
    { status: "in_progress", conclusion: "success" },
    { status: "completed", conclusion: null },
    { status: "completed", conclusion: "made-up" },
  ])
    await assert.rejects(
      inspect(declaration, { workflow }),
      (error) => deliveryError(error).operationStatus === "unknown",
    );
  for (const result of [["clear"], { value: "clear" }])
    assert.throws(() =>
      parseInspectionReferences(
        JSON.stringify({ ...declaration, review: { ...declaration.review, result } }),
        7,
      ),
    );
  for (const result of [["passed"], { value: "passed" }])
    assert.throws(() =>
      parseInspectionReferences(
        JSON.stringify({ ...declaration, acceptance: { ...declaration.acceptance, result } }),
        7,
      ),
    );
  assert.equal(
    (await inspect({ ...declaration, review: { ...declaration.review, target: merge } })).review
      .reason,
    "target-changed",
  );
  assert.equal(
    (await inspect(declaration, { pull: { head: { sha: merge } } })).acceptance.reason,
    "source-changed",
  );
  assert.equal(
    (await inspect(declaration, { workflow: { run_attempt: 2 } })).watcher.reason,
    "watcher-stale",
  );
  assert.equal(
    (await inspect(declaration, {}, Date.parse(declaration.watcher.deadline))).watcher.reason,
    "watcher-stale",
  );
  writeFileSync(file, "corrupt");
  assert.equal((await inspect()).review.reason, "reference-unavailable-or-corrupt");
  assert.match(
    (await inspect(declaration, { checks: [] })).next_action,
    /do not resume a stale wait or renew/,
  );
  rmSync(file);
  assert.equal((await inspect()).acceptance.state, "unknown");
});

void test("inspection declaration schema and full CLI serialization include UTF-8 newline in bounds", async () => {
  for (const text of [
    "{}",
    JSON.stringify({ format_version: 1, pull_request: 8 }),
    "Ω".repeat(4097),
    JSON.stringify({ format_version: 1, pull_request: 7, approval: true }),
  ])
    assert.throws(() => parseInspectionReferences(text, 7));
  const inspection = await inspectDelivery((await inspectionClient()).client, inspectOptions);
  const moduleUrl = new URL("./pr-delivery.mts", import.meta.url).href;
  for (const json of [true, false]) {
    const result = spawnHelp(
      process.execPath,
      [
        "--input-type=module",
        "-e",
        `import { renderDeliveryInspection } from ${JSON.stringify(moduleUrl)}; console.log(renderDeliveryInspection(JSON.parse(process.argv[1]),${json}));`,
        JSON.stringify(inspection),
      ],
      { encoding: "utf8" },
    );
    assert.equal(result.status, 0, result.stderr);
    assert.ok(Buffer.byteLength(result.stdout) <= 16384);
    assert.ok(result.stdout.endsWith("\n"));
    if (json) assert.equal(record(JSON.parse(result.stdout)).observation, "complete");
  }
  const oversized = { ...inspection, target: { ...inspection.target, ref: "Ω".repeat(8192) } };
  assert.throws(() => renderDeliveryInspection(oversized, true), /including newline/);
  const bounded = { ...inspection, boundary: "" };
  const remaining = 16384 - Buffer.byteLength(JSON.stringify(bounded)) - 1;
  bounded.boundary = "Ω".repeat(Math.floor(remaining / 2)) + "x".repeat(remaining % 2);
  const serializer = `import { renderDeliveryInspection } from ${JSON.stringify(moduleUrl)}; console.log(renderDeliveryInspection(JSON.parse(process.argv[1]),true));`;
  const nearLimit = spawnHelp(
    process.execPath,
    ["--input-type=module", "-e", serializer, JSON.stringify(bounded)],
    { encoding: "utf8" },
  );
  assert.equal(nearLimit.status, 0, nearLimit.stderr);
  assert.equal(Buffer.byteLength(nearLimit.stdout), 16384);
  const beyondLimit = spawnHelp(
    process.execPath,
    [
      "--input-type=module",
      "-e",
      serializer,
      JSON.stringify({ ...bounded, boundary: bounded.boundary + "x" }),
    ],
    { encoding: "utf8" },
  );
  assert.notEqual(beyondLimit.status, 0);
  assert.equal(beyondLimit.stdout, "");
  assert.match(beyondLimit.stderr, /including newline/);
  const cli = new URL("./pr-delivery.mts", import.meta.url);
  const help = spawnHelp(process.execPath, [fileURLToPath(cli), "inspect", "--help"], {
    encoding: "utf8",
  });
  assert.equal(help.status, 0, help.stderr);
  assert.match(help.stdout, /--evidence-file/);
  const incompatible = spawnHelp(
    process.execPath,
    [fileURLToPath(cli), "inspect", "--json", "--summary"],
    { encoding: "utf8" },
  );
  assert.equal(incompatible.status, 1);
  assert.match(incompatible.stderr, /mutually exclusive/);
});

void test("queue exposes age uncertainty without changing the pending-status gate", async () => {
  const statuses = [
    {
      context: "renovate/stability-days",
      state: "pending",
      description: "Updates have not met minimum release age requirement",
    },
  ];
  const queue = await inspectRenovateQueue(
    queueClient({ statuses }),
    queueConfig,
    required,
    queueBase,
  );
  const candidate = requiredFixture(queue.candidates[0]);
  assert.equal(candidate.release_age_diagnosis.classification, "pending-unexplained");
  assert.deepEqual(candidate.release_age, statuses);
  assert.equal(candidate.actionable, false);
  assert.equal(queue.selected, null);
  assert.match(candidate.next_action, /hosted lookup\/branch inputs/);
  assert.equal(
    (await inspectRenovateQueue(queueClient(), queueConfig, required, queueBase)).selected,
    7,
  );
});

void test("watch REST collection resolves complete replay lineage without hiding raw observations", async () => {
  const old: DeliveryJob[] = workflowJobs();
  const newer: DeliveryJob = {
    ...old[0]!,
    id: 100,
    run_attempt: 2,
    check_run_url: "https://api.github.com/repos/boburning/portcove/check-runs/100",
  };
  const jobs = [...old, newer];
  const checks = jobs.map((job) => ({
    id: Number(job.check_run_url!.split("/").at(-1)),
    name: job.name,
    head_sha: head,
    status: job.status,
    conclusion: job.conclusion,
  }));
  let runState = workflow({ run_attempt: 2, status: "completed", conclusion: "success" });
  const client = await deliveryFixture(({ endpoint }) => {
    if (endpoint === "repos/boburning/portcove/pulls/7") return Response.json(pull());
    if (endpoint === "repos/boburning/portcove/actions/runs/42")
      return Response.json({ ...runState, repository: { full_name: "boburning/portcove" } });
    if (endpoint.includes("/jobs?")) return Response.json({ total_count: jobs.length, jobs });
    if (endpoint.includes("/check-runs?")) {
      assert.match(endpoint, /filter=all/);
      return Response.json({ total_count: checks.length, check_runs: checks });
    }
    if (endpoint.includes("/status?")) return Response.json({ total_count: 0, statuses: [] });
    throw new Error(`unexpected endpoint ${endpoint}`);
  });
  const observations: import("./pr-delivery.mts").WatchObservation[] = [];
  const result = await watchRequiredChecks(client, {
    ...watchOptions,
    attempt: 2,
    observe: (observation) => observations.push(observation),
  });
  assert.equal(result.contexts[0]!.check_run_id, 100);
  const raw = record(observations[0]);
  assert.equal(array(raw.jobs).length, 6);
  assert.equal(array(record(array(raw.contexts)[0]).observations).length, 2);
  assert.equal(
    (await client.requiredCheckState(7, head, required)).contexts[0]!.conclusion,
    "ambiguous",
    "unbound live route must still refuse duplicate observations",
  );
  for (const status of ["invented", "in_progress"]) {
    old[0]!.status = checks[0]!.status = status;
    old[0]!.conclusion = status === "invented" ? null : "success";
    checks[0]!.conclusion = old[0]!.conclusion;
    await assert.rejects(
      watchRequiredChecks(client, { ...watchOptions, attempt: 2 }),
      /incomplete or contradictory/,
    );
  }
  old[0]!.status = checks[0]!.status = "completed";
  old[0]!.conclusion = checks[0]!.conclusion = "success";
  for (const conclusion of ["failure", "cancelled"]) {
    newer.conclusion = checks.at(-1)!.conclusion = conclusion;
    await assert.rejects(
      watchRequiredChecks(client, { ...watchOptions, attempt: 2 }),
      /required checks failed/,
    );
  }
  const currentCheck = checks.at(-1)!;
  for (const lagging of [newer, currentCheck]) {
    newer.conclusion = currentCheck.conclusion = "success";
    lagging.status = "in_progress";
    lagging.conclusion = null;
    await assert.rejects(
      client.requiredCheckState(7, head, required, { run: 42, attempt: 2 }),
      /disagrees with its workflow job/,
    );
    await assert.rejects(
      watchRequiredChecks(client, {
        ...watchOptions,
        attempt: 2,
        now: () => Date.parse(watchOptions.deadline),
      }),
      /deadline expired.*catalog=awaiting-check-publication/,
    );
    const pauses: number[] = [];
    const recovered = await watchRequiredChecks(client, {
      ...watchOptions,
      attempt: 2,
      sleep: async (milliseconds) => {
        pauses.push(milliseconds);
        lagging.status = "completed";
        lagging.conclusion = "success";
      },
    });
    assert.deepEqual(pauses, [2000]);
    assert.equal(recovered.contexts[0]!.check_run_id, 100);
    assert.equal(recovered.watch.deadline, watchOptions.deadline);
  }
  currentCheck.status = "in_progress";
  currentCheck.conclusion = null;
  old[1]!.conclusion = checks[1]!.conclusion = "failure";
  await assert.rejects(
    watchRequiredChecks(client, { ...watchOptions, attempt: 2 }),
    /required checks failed/,
  );
  old[1]!.conclusion = checks[1]!.conclusion = "success";
  newer.conclusion = "failure";
  await assert.rejects(
    watchRequiredChecks(client, { ...watchOptions, attempt: 2 }),
    /disagrees with its workflow job/,
  );
  newer.status = checks.at(-1)!.status = "in_progress";
  newer.conclusion = checks.at(-1)!.conclusion = null;
  runState = workflow({ run_attempt: 2 });
  await assert.rejects(
    watchRequiredChecks(client, {
      ...watchOptions,
      attempt: 2,
      now: () => Date.parse(watchOptions.deadline),
    }),
    /timed out/,
  );
  newer.status = checks.at(-1)!.status = "completed";
  newer.conclusion = checks.at(-1)!.conclusion = "success";
  newer.run_id = 99;
  await assert.rejects(
    watchRequiredChecks(client, { ...watchOptions, attempt: 2 }),
    /invalid or duplicate/,
  );
});

void test("the hosted closing inventory reports only links the body does not name", () => {
  const repository = "boburning/portcove";
  assert.deepEqual(
    closingInventoryFindings(
      {
        body: "Closes #244 and fixes other/repo#3",
        relationships: ["boburning/portcove#244", "other/repo#3"],
      },
      repository,
    ),
    [],
  );
  assert.deepEqual(
    closingInventoryFindings(
      { body: "Related to #244.", relationships: ["boburning/portcove#244"] },
      repository,
    ),
    ["boburning/portcove#244"],
    "a manual Development link is a finding",
  );
  assert.deepEqual(
    closingInventoryFindings({ body: "Closes #244", relationships: [] }, repository),
    [],
    "a keyword GitHub does not link only makes REST stricter",
  );
});

void test("the closing-inventory workflow is the trusted check the REST path accepts", () => {
  const workflow = readFileSync(
    fileURLToPath(new URL(`../${closingInventoryWorkflowPath}`, import.meta.url)),
    "utf8",
  );
  assert.deepEqual(
    workflow
      .match(/^ {2}pull_request_target:\s+types:\s+\[([^\]]*)\]/m)?.[1]
      ?.split(",")
      .map((value) => value.trim()),
    ["opened", "edited", "synchronize", "reopened", "ready_for_review"],
  );
  assert.doesNotMatch(workflow, /^ {2}(?:pull_request|push|workflow_dispatch):/m);
  assert.match(
    workflow,
    /^permissions:\r?\n {2}contents: read\r?\n {2}issues: read\r?\n {2}pull-requests: read$/m,
  );
  assert.match(workflow, new RegExp(`^ {4}name: ${closingInventoryCheckName}$`, "m"));
  assert.match(workflow, /ref: \$\{\{ github\.sha \}\}/);
  assert.match(workflow, /persist-credentials: false/);
  const install = workflow.indexOf(
    "run: pnpm install --filter portcove-repository --frozen-lockfile --ignore-scripts --ignore-pnpmfile",
  );
  assert.ok(install > 0 && workflow.indexOf("GH_TOKEN:") > install);
  assert.doesNotMatch(workflow.slice(0, install), /GH_TOKEN:|GITHUB_TOKEN:/u);
  assert.match(workflow, /EXPECTED_HEAD_SHA: \$\{\{ github\.event\.pull_request\.head\.sha \}\}/);
  assert.match(workflow, /run: node scripts\/closing-inventory\.mts$/m);
});
