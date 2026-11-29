import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { isBuiltin } from "node:module";
import { readFixtureModuleClosure } from "./fixtures/module-closure.mts";
import os from "node:os";
import path from "node:path";
import ruleset from "../.github/repository-ruleset.json" with { type: "json" };
import security from "../.github/repository-security.json" with { type: "json" };
import { isRecord } from "./runtime-values.mts";
function requiredFixture<T>(value: T): NonNullable<T> {
  assert.ok(value !== undefined && value !== null);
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
function parameters(value: unknown, type: string) {
  const rules = array(record(value).rules).map(record);
  return record(requiredFixture(rules.find((rule) => rule.type === type)).parameters);
}

import test from "node:test";
import type { RepositorySettingsOperations } from "./repository-settings-policy.mts";
import { GitHubApiError } from "./github-operation.mts";

import {
  classifyPagesCutover,
  pagesCutoverStep,
  pagesCutoverSteps,
  planReleaseRulesets,
  releaseRulesetCheckPasses,
  requireReceiptTagProtection,
  projectRuleset,
  repositoryApplyPlan,
  repositorySettingsMigration,
  rulesetMigration,
  validateRepositorySettings,
  reconcileRepositorySettings,
} from "./repository-settings-policy.mts";

void test("repository-settings help does not read artifacts or contact GitHub", (t) => {
  const root = mkdtempSync(path.join(os.tmpdir(), "portcove-repository-help-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const closure = readFixtureModuleClosure(
    fileURLToPath(new URL("../", import.meta.url)),
    ["scripts/repository-settings.mts"],
    { includeDynamicImports: false },
  );
  assert.ok(closure.external.every(isBuiltin));
  for (const module of closure.modules) {
    mkdirSync(path.dirname(path.join(root, module.path)), { recursive: true });
    writeFileSync(path.join(root, module.path), module.bytes);
  }
  const result = spawnSync(
    process.execPath,
    [path.join(root, "scripts/repository-settings.mts"), "--help"],
    {
      encoding: "utf8",
      timeout: 5000,
      env: { ...process.env, PATH: "" },
      cwd: root,
    },
  );
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /^Usage:/u);
  assert.match(result.stdout, /--plan.*JSON/u);
  assert.match(result.stdout, /explicit owner authorization/u);
  assert.match(result.stdout, /Example:/u);
  assert.equal(result.stderr, "");
  const invalid = spawnSync(
    process.execPath,
    [path.join(root, "scripts/repository-settings.mts"), "--help", "--apply"],
    {
      encoding: "utf8",
      timeout: 5000,
      env: { ...process.env, PATH: "" },
      cwd: root,
    },
  );
  assert.equal(invalid.status, 1);
  assert.match(invalid.stderr, /Usage:/u);
  assert.doesNotMatch(invalid.stderr, /ENOENT/u);
  mkdirSync(path.join(root, ".github"));
  writeFileSync(path.join(root, ".github/repository-ruleset.json"), JSON.stringify(ruleset));
  writeFileSync(path.join(root, ".github/repository-security.json"), JSON.stringify(security));
  const local = spawnSync(
    process.execPath,
    [path.join(root, "scripts/repository-settings.mts"), "--validate"],
    {
      encoding: "utf8",
      timeout: 5000,
      env: { ...process.env, PATH: "" },
      cwd: root,
    },
  );
  assert.equal(local.status, 0, local.stderr);
  assert.match(local.stdout, /artifacts are valid/u);
});

void test("checked-in repository settings enforce the exact main contract", () => {
  assert.doesNotThrow(() => validateRepositorySettings(ruleset, security));
  assert.deepEqual(projectRuleset({ id: 42, ...ruleset }), ruleset);
});

void test("repository settings require standardized merge commits without narrowing merge methods", () => {
  const classicMergeTitle = structuredClone(security);
  classicMergeTitle.merge_commit_title = "MERGE_MESSAGE";
  assert.throws(() => validateRepositorySettings(ruleset, classicMergeTitle), /pull request title/);

  const repeatedMergeBody = structuredClone(security);
  repeatedMergeBody.merge_commit_message = "PR_TITLE";
  assert.throws(
    () => validateRepositorySettings(ruleset, repeatedMergeBody),
    /blank generated body/,
  );

  const narrowedMethods = structuredClone(ruleset);
  parameters(narrowedMethods, "pull_request").allowed_merge_methods = ["merge"];
  assert.throws(
    () => validateRepositorySettings(narrowedMethods, security),
    /preserve merge, squash and rebase/,
  );
});

void test("validation rejects approval gates, unresolved threads, or weakened status requirements", () => {
  const addedApproval = structuredClone(ruleset);
  parameters(addedApproval, "pull_request").required_approving_review_count = 1;
  assert.throws(() => validateRepositorySettings(addedApproval, security), /zero approvals/);

  const lastPushApproval = structuredClone(ruleset);
  parameters(lastPushApproval, "pull_request").require_last_push_approval = true;
  assert.throws(() => validateRepositorySettings(lastPushApproval, security), /zero approvals/);

  const unresolvedThreads = structuredClone(ruleset);
  parameters(unresolvedThreads, "pull_request").required_review_thread_resolution = false;
  assert.throws(
    () => validateRepositorySettings(unresolvedThreads, security),
    /resolved review threads/,
  );

  const missingCheck = structuredClone(ruleset);
  array(parameters(missingCheck, "required_status_checks").required_status_checks).pop();
  assert.throws(() => validateRepositorySettings(missingCheck, security), /required status checks/);

  const strictChecks = structuredClone(ruleset);
  parameters(strictChecks, "required_status_checks").strict_required_status_checks_policy = true;
  assert.throws(
    () => validateRepositorySettings(strictChecks, security),
    /allow independently reviewed behind-main heads/,
  );

  const enforceOnCreate = structuredClone(ruleset);
  parameters(enforceOnCreate, "required_status_checks").do_not_enforce_on_create = false;
  assert.throws(
    () => validateRepositorySettings(enforceOnCreate, security),
    /required status checks/,
  );

  const missingAdminBypass = structuredClone(ruleset);
  missingAdminBypass.bypass_actors = [];
  assert.throws(
    () => validateRepositorySettings(missingAdminBypass, security),
    /repository-admin bypass/,
  );

  const widenedAdminBypass = structuredClone(ruleset);
  requiredFixture(widenedAdminBypass.bypass_actors[0]).bypass_mode = "always";
  assert.throws(
    () => validateRepositorySettings(widenedAdminBypass, security),
    /repository-admin bypass/,
  );
});

void test("bounded migration changes only status-check strictness and is idempotent", () => {
  const old = structuredClone(ruleset);
  parameters(old, "required_status_checks").strict_required_status_checks_policy = true;
  const migration = rulesetMigration(old, ruleset);
  assert.deepEqual(migration.payload, ruleset);
  assert.deepEqual(
    migration.changes.map((change) => change.path),
    ["required_status_checks.strict_required_status_checks_policy"],
  );
  assert.deepEqual(migration.changes.at(-1), {
    path: "required_status_checks.strict_required_status_checks_policy",
    from: true,
    to: false,
  });
  assert.deepEqual(rulesetMigration(ruleset, ruleset).changes, []);

  for (const [name, value] of [
    ["required_approving_review_count", 1],
    ["require_last_push_approval", true],
    ["require_code_owner_review", true],
  ] as const) {
    const reviewDrift = structuredClone(old);
    parameters(reviewDrift, "pull_request")[name] = value;
    assert.throws(() => rulesetMigration(reviewDrift, ruleset), /out-of-scope drift/);
  }

  const drifted = structuredClone(old);
  array(parameters(drifted, "required_status_checks").required_status_checks).pop();
  assert.throws(() => rulesetMigration(drifted, ruleset), /out-of-scope drift/);

  const statusPolicyDrift = structuredClone(old);
  parameters(statusPolicyDrift, "required_status_checks").do_not_enforce_on_create = false;
  assert.throws(() => rulesetMigration(statusPolicyDrift, ruleset), /out-of-scope drift/);

  const futureParameter = structuredClone(old);
  parameters(futureParameter, "pull_request").future_review_gate = true;
  assert.throws(() => rulesetMigration(futureParameter, ruleset), /unexpected parameters/);

  const futureStatusParameter = structuredClone(old);
  parameters(futureStatusParameter, "required_status_checks").future_status_gate = true;
  assert.throws(() => rulesetMigration(futureStatusParameter, ruleset), /unexpected parameters/);
  assert.throws(() => rulesetMigration(null, ruleset), /refusing to create/);
});

void test("canonical owners declare required review, hosted baseline and guarded merge", async () => {
  const root = await readFile(new URL("../AGENTS.md", import.meta.url), "utf8");
  const conventions = await readFile(
    new URL("../docs/CONTRIBUTION-CONVENTIONS.md", import.meta.url),
    "utf8",
  );
  assert.match(root, /QUALITY\.md#required-hosted-baseline/u);
  assert.match(root, /CONTRIBUTION-CONVENTIONS\.md#review-and-merge/u);
  assert.match(conventions, /just pr-merge-rest --pr <number-or-url> --head <reviewed-head>/u);
});

void test("application plan preserves stable identity and scopes repository changes", () => {
  const summaries = [{ id: 99, name: "Protect main", target: "branch" }];
  const desiredRepository = {
    allow_auto_merge: security.allow_auto_merge,
    merge_commit_title: security.merge_commit_title,
    merge_commit_message: security.merge_commit_message,
  };
  const plan = repositoryApplyPlan({
    rulesets: summaries,
    actualRuleset: ruleset,
    securityStatus: { enabled: true },
    repositoryStatus: {
      allow_auto_merge: false,
      merge_commit_title: "MERGE_MESSAGE",
      merge_commit_message: "PR_TITLE",
    },
    desiredRuleset: ruleset,
    desiredRepository,
  });
  assert.equal(plan.rulesetEndpoint, "rulesets/99");
  assert.deepEqual(plan.rulesetChanges, []);
  assert.equal(plan.enablePrivateReporting, false);
  assert.deepEqual(
    plan.repositoryChanges.map((change) => change.path),
    ["allow_auto_merge", "merge_commit_title", "merge_commit_message"],
  );
  assert.deepEqual(plan.repositoryPayload, desiredRepository);
  assert.throws(
    () =>
      repositoryApplyPlan({
        rulesets: [],
        actualRuleset: null,
        securityStatus: { enabled: true },
        repositoryStatus: desiredRepository,
        desiredRuleset: ruleset,
        desiredRepository,
      }),
    /refusing to create/,
  );
});

void test("repository setting migration is exact, idempotent and rejects an expanded desired contract", () => {
  const desired = {
    allow_auto_merge: true,
    merge_commit_title: "PR_TITLE",
    merge_commit_message: "BLANK",
  };
  const current = {
    allow_auto_merge: true,
    merge_commit_title: "MERGE_MESSAGE",
    merge_commit_message: "PR_TITLE",
    unrelated_live_setting: true,
  };
  assert.deepEqual(repositorySettingsMigration(current, desired), {
    changes: [
      { path: "merge_commit_title", from: "MERGE_MESSAGE", to: "PR_TITLE" },
      { path: "merge_commit_message", from: "PR_TITLE", to: "BLANK" },
    ],
    payload: { merge_commit_title: "PR_TITLE", merge_commit_message: "BLANK" },
  });
  assert.deepEqual(repositorySettingsMigration({ ...current, ...desired }, desired), {
    changes: [],
    payload: {},
  });
  assert.throws(
    () =>
      repositorySettingsMigration(current, {
        ...desired,
        future_setting: true,
      }),
    /unexpected parameters/,
  );
});

void test("production automation has no routine administrator merge path", async () => {
  const scriptRoot = new URL("./", import.meta.url);
  const workflowRoot = new URL("../.github/workflows/", import.meta.url);
  const files = [
    ...(await readdir(scriptRoot))
      .filter(
        (name: string) =>
          /\.(?:[cm]?[jt]s|ps1|sh)$/.test(name) && !/\.test\.[cm]?[jt]s$/u.test(name),
      )
      .map((name) => new URL(name, scriptRoot)),
    ...(await readdir(workflowRoot))
      .filter((name) => /\.ya?ml$/.test(name))
      .map((name) => new URL(name, workflowRoot)),
  ];
  const combined = (await Promise.all(files.map((file) => readFile(file, "utf8")))).join("\n");
  assert.doesNotMatch(combined, /gh\s+pr\s+merge[^\n]*--admin|--admin[^\n]*gh\s+pr\s+merge/i);
});

void test("ruleset validation rejects malformed exclusion collections", () => {
  for (const exclude of ["refs/heads/other", "", {}, null]) {
    const candidate = structuredClone(ruleset);
    record(candidate.conditions.ref_name).exclude = exclude;
    assert.throws(
      () => validateRepositorySettings(candidate, security),
      /include only refs\/heads\/main/,
    );
  }
});

function settingsOperations(
  options: {
    outcome?: "applied-error" | "unapplied-error" | "lost-readback";
    oldRuleset?: boolean;
  } = {},
) {
  const calls: string[] = [];
  let writes = 0;
  let current = {
    allow_auto_merge: false,
    merge_commit_title: "MERGE_MESSAGE",
    merge_commit_message: "PR_TITLE",
  };
  const desired = {
    allow_auto_merge: security.allow_auto_merge,
    merge_commit_title: security.merge_commit_title,
    merge_commit_message: security.merge_commit_message,
  };
  const actualRuleset = structuredClone(ruleset);
  if (options.oldRuleset)
    parameters(actualRuleset, "required_status_checks").strict_required_status_checks_policy = true;
  const api: RepositorySettingsOperations = {
    async readRulesets() {
      calls.push("rulesets");
      if (writes && options.outcome === "lost-readback") throw new Error("readback unavailable");
      return [{ id: 99, name: ruleset.name, target: ruleset.target }];
    },
    async readPrivateReporting() {
      calls.push("security");
      return { enabled: true };
    },
    async readRepository() {
      calls.push("repository");
      return { ...current };
    },
    async readRuleset(id) {
      calls.push(`ruleset:${id}`);
      return { ...structuredClone(actualRuleset), id };
    },
    async updateRuleset(id, payload) {
      calls.push(`write-ruleset:${id}`);
      writes++;
      Object.assign(actualRuleset, payload);
    },
    async updateRepository(payload) {
      calls.push("write-repository");
      writes++;
      if (options.outcome !== "unapplied-error") current = { ...current, ...record(payload) };
      if (options.outcome)
        throw new GitHubApiError("request_failed", "Ambiguous fixture write", {
          status: 500,
          requestId: "settings-write",
        });
    },
    async enablePrivateReporting() {
      calls.push("enable-private");
      writes++;
    },
  };
  return {
    api,
    calls,
    desired,
    get writes() {
      return writes;
    },
  };
}

void test("settings plan and check use awaited operations and preserve JSON/guard contracts", async () => {
  const f = settingsOperations();
  const plan = await reconcileRepositorySettings(ruleset, security, "--plan", f.api);
  assert.equal(plan.kind, "plan");
  assert.deepEqual(f.calls, ["rulesets", "security", "repository", "ruleset:99"]);
  assert.equal(f.writes, 0);
  if (plan.kind === "plan")
    assert.deepEqual(plan.output, {
      ruleset: [],
      repository: [
        { path: "allow_auto_merge", from: false, to: security.allow_auto_merge },
        { path: "merge_commit_title", from: "MERGE_MESSAGE", to: security.merge_commit_title },
        { path: "merge_commit_message", from: "PR_TITLE", to: security.merge_commit_message },
      ],
      privateVulnerabilityReporting: [],
    });
  await assert.rejects(
    reconcileRepositorySettings(ruleset, security, "--check", f.api),
    /repository settings differ/u,
  );
  assert.equal(f.writes, 0);
});

void test("settings apply awaits writes and readback, reconciles once, and refuses unknown outcomes", async () => {
  for (const outcome of [undefined, "applied-error", "unapplied-error", "lost-readback"] as const) {
    const f = settingsOperations(outcome ? { outcome } : {});
    const work = reconcileRepositorySettings(ruleset, security, "--apply", f.api);
    if (outcome === "unapplied-error" || outcome === "lost-readback")
      await assert.rejects(
        work,
        (error: unknown) =>
          error instanceof GitHubApiError &&
          error.code === "mutation_unknown" &&
          error.status === 500 &&
          error.requestId === "settings-write",
      );
    else assert.deepEqual(await work, { kind: "checked", repository: security.repository });
    assert.equal(f.writes, 1);
    assert.deepEqual(f.calls.slice(0, 5), [
      "rulesets",
      "security",
      "repository",
      "ruleset:99",
      "write-repository",
    ]);
    assert.equal(f.calls[5], "rulesets");
  }
});

void test("settings apply preserves protected identity and mutation sequencing", async () => {
  const f = settingsOperations({ oldRuleset: true });
  await reconcileRepositorySettings(ruleset, security, "--apply", f.api);
  assert.deepEqual(f.calls, [
    "rulesets",
    "security",
    "repository",
    "ruleset:99",
    "write-ruleset:99",
    "write-repository",
    "rulesets",
    "security",
    "repository",
    "ruleset:99",
  ]);
  const invalid = settingsOperations();
  invalid.api.readRulesets = async () => [
    { id: 99, name: ruleset.name, target: ruleset.target },
    { id: 100, name: ruleset.name, target: ruleset.target },
  ];
  await assert.rejects(
    reconcileRepositorySettings(ruleset, security, "--apply", invalid.api),
    /ambiguous/u,
  );
  assert.equal(invalid.writes, 0);
});

void test(
  "settings readback waits for the actual asynchronous write to settle",
  { timeout: 5000 },
  async () => {
    const f = settingsOperations();
    const gate = Promise.withResolvers<void>(),
      began = Promise.withResolvers<void>();
    const update = f.api.updateRepository;
    f.api.updateRepository = async (payload) => {
      began.resolve();
      await gate.promise;
      return update(payload);
    };
    const work = reconcileRepositorySettings(ruleset, security, "--apply", f.api);
    await began.promise;
    let assertion: unknown;
    try {
      await new Promise<void>((resolve) => setImmediate(resolve));
      assert.deepEqual(f.calls, ["rulesets", "security", "repository", "ruleset:99"]);
    } catch (error) {
      assertion = error;
    } finally {
      gate.resolve();
    }
    const result = await work;
    if (assertion instanceof Error) throw assertion;
    assert.deepEqual(result, { kind: "checked", repository: security.repository });
    assert.equal(f.writes, 1);
  },
);

void test("release ruleset migration expands live coverage before retiring equivalent policies", () => {
  const source = { source: "boburning/portcove", source_type: "Repository" };
  const branches = [
    "refs/heads/portcove-production-coordinator-state",
    "refs/heads/portcove-release-inputs",
    "refs/heads/portcove-release-pause",
  ];
  const tags = Array.from(
    { length: 67 },
    (_, index) => `refs/tags/portcove-production-controller-test-r${index}`,
  );
  const refs = Object.fromEntries([...branches, ...tags].map((ref) => [ref, "a".repeat(40)]));
  const make = (id: number, name: string, ref: string, rules: string[], actors: object[] = []) => ({
    ...source,
    id,
    name,
    target: ref.startsWith("refs/tags/") ? "tag" : "branch",
    enforcement: "active",
    conditions: { ref_name: { include: [ref], exclude: [] } },
    rules: rules.map((type) => ({ type })),
    bypass_actors: actors,
  });
  const writer = { actor_id: 5632044, actor_type: "Integration", bypass_mode: "always" };
  const owner = { actor_id: 43177418, actor_type: "User", bypass_mode: "always" };
  const versionTags = make(2, "Protect release tags", "refs/tags/v*", ["update", "deletion"]);
  let inventory: Record<string, unknown>[] = [
    { ...ruleset, ...source, id: 1 },
    versionTags,
    make(3, "Portcove publication pause owner update", branches[2]!, ["update"], [owner]),
    ...branches
      .slice(0, 2)
      .map((ref, i) => make(4 + i, `old writer ${i}`, ref, ["update"], [writer])),
    ...branches.map((ref, i) =>
      make(6 + i, `old retention ${i}`, ref, ["creation", "deletion", "non_fast_forward"]),
    ),
    ...tags.map((ref, i) => make(9 + i, `old tag ${i}`, ref, ["creation", "update", "deletion"])),
  ];
  const missing = { ...refs };
  delete missing[tags[0]!];
  assert.throws(() => planReleaseRulesets(inventory, missing, ruleset), /absent or unverified/u);
  const wrongWriter = structuredClone(inventory);
  wrongWriter[3]!.bypass_actors = [{ ...writer, actor_id: 15368 }];
  assert.throws(
    () => planReleaseRulesets(wrongWriter, refs, ruleset),
    /Unrecognized release ruleset/u,
  );
  for (const index of [0, 1]) {
    const disabled = structuredClone(inventory);
    disabled[index]!.enforcement = "disabled";
    assert.throws(
      () => planReleaseRulesets(disabled, refs, ruleset),
      /differs|Unexpected drift|unexpected out-of-scope drift/u,
    );
  }
  const extendedMain = structuredClone(inventory);
  parameters(extendedMain[0], "pull_request").dismissal_restriction = true;
  assert.throws(() => planReleaseRulesets(extendedMain, refs, ruleset), /unexpected parameters/u);
  refs["refs/tags/v1.0.0"] = "b".repeat(40);
  const original = planReleaseRulesets(inventory, refs, ruleset);
  const revised = structuredClone(inventory);
  revised[0]!.updated_at = "2026-11-11T00:00:00Z";
  assert.notEqual(planReleaseRulesets(revised, refs, ruleset).observation, original.observation);
  assert.equal(original.count, 75);
  const actions: string[] = [];
  for (let stage = 0; stage < 15; stage++) {
    const { next } = planReleaseRulesets(inventory, refs, ruleset);
    assert.ok(next);
    actions.push(next.action);
    if (next.action === "update") {
      const index = inventory.findIndex((row) => row.id === next.id);
      inventory[index] = { ...source, id: next.id, ...next.payload };
    } else if (next.action === "create") {
      assert.ok(inventory.length < 75);
      inventory.push({ ...source, id: 76 + stage, ...next.payload });
    } else {
      const deleted = new Set(next.policies.map(({ id }) => id));
      for (const id of next.replacements) assert.ok(inventory.some((row) => row.id === id));
      inventory = inventory.filter((row) => !deleted.has(Number(row.id)));
    }
  }
  assert.deepEqual(actions, [
    "update",
    "delete",
    "update",
    "delete",
    "create",
    "create",
    "delete",
    "create",
    "create",
    "create",
    "create",
    "create",
    // Receipt bare name denial (2026-11-29), before every publication-hosting stage.
    "create",
    // Publication hosting (O-H3): Pages pointer retention, then main tag denial.
    "create",
    "create",
  ]);
  const final = planReleaseRulesets(inventory, refs, ruleset);
  assert.equal(final.count, 15);
  assert.deepEqual(final.pending, ["Portcove legacy Pages freeze"]);
  // Release receipts: immutable for everyone, created only by the state writer.
  assert.deepEqual(final.stable.receiptImmutable?.bypass_actors, []);
  assert.deepEqual(final.stable.receiptImmutable?.rules, [
    { type: "update" },
    { type: "deletion" },
  ]);
  assert.deepEqual(final.stable.receiptCreator?.bypass_actors, [writer]);
  assert.deepEqual(final.stable.receiptCreator?.rules, [{ type: "creation" }]);
  for (const policy of [final.stable.receiptImmutable, final.stable.receiptCreator])
    assert.deepEqual(policy?.conditions, {
      ref_name: {
        include: [
          "refs/tags/portcove-production-prepared/*",
          "refs/tags/portcove-production-prepared-source/*",
        ],
        exclude: [],
      },
    });
  requireReceiptTagProtection(inventory);
  // Immutability is created and read back before creation is restricted.
  const withoutReceipts = inventory.filter((row) => !String(row.name).includes("receipt"));
  const receiptStage = planReleaseRulesets(withoutReceipts, refs, ruleset).next;
  assert.equal(
    receiptStage?.action === "create" && receiptStage.payload.name,
    "Portcove release receipt tag immutability",
  );
  assert.throws(() => requireReceiptTagProtection(withoutReceipts), /absent or weaker/u);
  const creatorStage = planReleaseRulesets(
    inventory.filter((row) => row.name !== "Portcove release receipt tag creation"),
    refs,
    ruleset,
  ).next;
  assert.equal(
    creatorStage?.action === "create" && creatorStage.payload.name,
    "Portcove release receipt tag creation",
  );
  // Owner decision on #1422 (2026-11-24): nobody may create a name nested
  // below a receipt name. The denial has no bypass actor at all.
  const nestedName = "Portcove release receipt nested name denial";
  assert.deepEqual(final.stable.receiptNestedDenial?.bypass_actors, []);
  assert.deepEqual(final.stable.receiptNestedDenial?.rules, [{ type: "creation" }]);
  assert.equal(final.stable.receiptNestedDenial?.enforcement, "active");
  assert.equal(final.stable.receiptNestedDenial?.target, "tag");
  assert.deepEqual(final.stable.receiptNestedDenial?.conditions, {
    ref_name: {
      include: [
        "refs/tags/portcove-production-prepared/*/**/*",
        "refs/tags/portcove-production-prepared-source/*/**/*",
      ],
      exclude: [],
    },
  });
  const withoutNested = inventory.filter((row) => row.name !== nestedName);
  const nestedStage = planReleaseRulesets(withoutNested, refs, ruleset).next;
  assert.equal(nestedStage?.action, "create");
  assert.deepEqual(
    nestedStage.action === "create" && nestedStage.payload,
    final.stable.receiptNestedDenial && {
      name: nestedName,
      target: "tag",
      enforcement: "active",
      bypass_actors: [],
      conditions: final.stable.receiptNestedDenial.conditions,
      rules: [{ type: "creation" }],
    },
  );
  // Consumers do not require the nested-name denial; the receipt policy holds without it.
  assert.doesNotThrow(() => requireReceiptTagProtection(withoutNested));
  // Applying the proposed payload converges to the stable, idempotent plan.
  const applied = [...withoutNested, { ...source, id: 200, ...nestedStage.payload }];
  const converged = planReleaseRulesets(applied, refs, ruleset);
  assert.equal(converged.next, null);
  assert.equal(planReleaseRulesets(applied, refs, ruleset).observation, converged.observation);
  // The live inventory also holds the catalog admission branch fence (ID
  // 28295974, owned by catalog admission). The release planner preserves it
  // only in its exact reviewed shape and never acts on or counts it.
  const admission = {
    ...source,
    id: 28295974,
    name: "Lock generated catalog admission proposals",
    target: "branch",
    enforcement: "active",
    conditions: {
      ref_name: { include: ["refs/heads/automation/catalog-admission-*"], exclude: [] },
    },
    rules: [{ type: "update" }, { type: "deletion" }],
    bypass_actors: [],
  };
  const live = [...withoutNested, admission];
  const liveStage = planReleaseRulesets(live, refs, ruleset);
  assert.equal(liveStage.next?.action, "create");
  assert.equal(liveStage.next.action === "create" && liveStage.next.payload.name, nestedName);
  assert.deepEqual(liveStage.preserved, { catalogAdmission: [28295974] });
  assert.equal(liveStage.count, withoutNested.length + 1);
  const liveApplied = [...live, { ...source, id: 200, ...liveStage.next.payload }];
  const liveFinal = planReleaseRulesets(liveApplied, refs, ruleset);
  assert.equal(liveFinal.next, null);
  assert.deepEqual(liveFinal.stable, converged.stable);
  assert.deepEqual(liveFinal.preserved, { catalogAdmission: [28295974] });
  assert.doesNotThrow(() => requireReceiptTagProtection(liveApplied));
  // GitHub may report the default restrictive update parameter explicitly.
  const explicit = structuredClone(liveApplied);
  explicit.find((row) => row.id === 28295974)!.rules = [
    { type: "update", parameters: { update_allows_fetch_and_merge: false } },
    { type: "deletion" },
  ];
  assert.equal(planReleaseRulesets(explicit, refs, ruleset).next, null);
  for (const change of [
    { enforcement: "evaluate" },
    { bypass_actors: [owner] },
    { bypass_actors: [writer] },
    { target: "tag" },
    { rules: [{ type: "update" }] },
    { rules: [{ type: "deletion" }] },
    { rules: [{ type: "update" }, { type: "deletion" }, { type: "creation" }] },
    {
      rules: [
        { type: "update", parameters: { update_allows_fetch_and_merge: true } },
        { type: "deletion" },
      ],
    },
    {
      conditions: {
        ref_name: { include: ["refs/heads/automation/catalog-admission-*"], exclude: ["x"] },
      },
    },
    {
      conditions: {
        ref_name: {
          include: ["refs/heads/automation/catalog-admission-*", "refs/heads/other"],
          exclude: [],
        },
      },
    },
    { conditions: { ref_name: { include: ["refs/heads/automation/*"], exclude: [] } } },
  ]) {
    const weakened = structuredClone(liveApplied);
    Object.assign(
      weakened.find((row) => row.id === 28295974)!,
      change,
    );
    assert.throws(
      () => planReleaseRulesets(weakened, refs, ruleset),
      /Unrecognized release ruleset 28295974; preserve it for review/u,
      JSON.stringify(change),
    );
  }
  assert.throws(
    () => planReleaseRulesets([...liveApplied, { ...admission, id: 28295975 }], refs, ruleset),
    /Multiple catalog admission branch rulesets/u,
  );
  for (const change of [
    { enforcement: "evaluate" },
    { enforcement: "disabled" },
    { bypass_actors: [writer] },
    { bypass_actors: [owner] },
    { rules: [{ type: "update" }] },
    { rules: [{ type: "creation" }, { type: "update" }] },
    {
      conditions: {
        ref_name: {
          include: ["refs/tags/portcove-production-prepared/*/**/*"],
          exclude: [],
        },
      },
    },
    {
      conditions: {
        ref_name: {
          include: [
            "refs/tags/portcove-production-prepared/*/**/*",
            "refs/tags/portcove-production-prepared-source/*/**/*",
          ],
          exclude: ["refs/tags/portcove-production-prepared/*/x"],
        },
      },
    },
    // The 349f0f33 shape: a trailing `**` acts as `*`, so it misses depth 2+.
    {
      conditions: {
        ref_name: {
          include: [
            "refs/tags/portcove-production-prepared/*/**",
            "refs/tags/portcove-production-prepared-source/*/**",
          ],
          exclude: [],
        },
      },
    },
  ]) {
    const drifted = structuredClone(inventory);
    Object.assign(
      drifted.find((row) => row.name === nestedName)!,
      change,
    );
    assert.throws(
      () => planReleaseRulesets(drifted, refs, ruleset),
      /Unexpected drift/u,
      JSON.stringify(change),
    );
  }
  // Owner decision on #1422 (2026-11-29): nobody may create a tag named
  // exactly a receipt prefix. Exact refs, no wildcard, no bypass actor at all.
  const bareName = "Portcove release receipt bare name denial";
  const bareConditions = {
    ref_name: {
      include: [
        "refs/tags/portcove-production-prepared",
        "refs/tags/portcove-production-prepared-source",
      ],
      exclude: [],
    },
  };
  assert.deepEqual(
    { ...final.stable.receiptBareDenial, id: undefined },
    {
      id: undefined,
      name: bareName,
      target: "tag",
      enforcement: "active",
      conditions: bareConditions,
      rules: [{ type: "creation" }],
      bypass_actors: [],
    },
  );
  const withoutBare = inventory.filter((row) => row.name !== bareName);
  const bareStage = planReleaseRulesets(withoutBare, refs, ruleset).next;
  assert.equal(bareStage?.action, "create");
  assert.deepEqual(bareStage.action === "create" && bareStage.payload, {
    name: bareName,
    target: "tag",
    enforcement: "active",
    bypass_actors: [],
    conditions: bareConditions,
    rules: [{ type: "creation" }],
  });
  // Consumers do not require the bare-name denial; the receipt policy holds without it.
  assert.doesNotThrow(() => requireReceiptTagProtection(withoutBare));
  // The nested-name denial is staged first when both are absent.
  const bothAbsent = withoutBare.filter((row) => row.name !== nestedName);
  const firstReceiptDenial = planReleaseRulesets(bothAbsent, refs, ruleset).next;
  assert.equal(
    firstReceiptDenial?.action === "create" && firstReceiptDenial.payload.name,
    nestedName,
  );
  // Applying the proposed payload converges to the stable, idempotent plan.
  const bareApplied = [...withoutBare, { ...source, id: 201, ...bareStage.payload }];
  const bareConverged = planReleaseRulesets(bareApplied, refs, ruleset);
  assert.equal(bareConverged.next, null);
  assert.equal(bareConverged.stable.receiptBareDenial?.id, 201);
  assert.equal(
    planReleaseRulesets(bareApplied, refs, ruleset).observation,
    bareConverged.observation,
  );
  // A weaker or different live bare-name policy is drift.
  for (const change of [
    { enforcement: "evaluate" },
    { enforcement: "disabled" },
    { bypass_actors: [writer] },
    { bypass_actors: [owner] },
    { target: "branch" },
    { rules: [{ type: "update" }] },
    { rules: [{ type: "creation" }, { type: "update" }] },
    { rules: [{ type: "creation" }, { type: "deletion" }] },
    // A missing name.
    {
      conditions: {
        ref_name: { include: ["refs/tags/portcove-production-prepared"], exclude: [] },
      },
    },
    {
      conditions: {
        ref_name: { include: ["refs/tags/portcove-production-prepared-source"], exclude: [] },
      },
    },
    // An extra include, a wildcard in place of an exact name, or an exclusion.
    {
      conditions: {
        ref_name: {
          include: [...bareConditions.ref_name.include, "refs/tags/portcove-production-prepared/*"],
          exclude: [],
        },
      },
    },
    {
      conditions: {
        ref_name: {
          include: [
            "refs/tags/portcove-production-prepared*",
            "refs/tags/portcove-production-prepared-source",
          ],
          exclude: [],
        },
      },
    },
    {
      conditions: {
        ref_name: {
          include: bareConditions.ref_name.include,
          exclude: ["refs/tags/portcove-production-prepared-source"],
        },
      },
    },
  ]) {
    const drifted = structuredClone(inventory);
    Object.assign(
      drifted.find((row) => row.name === bareName)!,
      change,
    );
    assert.throws(
      () => planReleaseRulesets(drifted, refs, ruleset),
      /Unexpected drift in Portcove release receipt bare name denial/u,
      JSON.stringify(change),
    );
  }
  assert.throws(
    () =>
      planReleaseRulesets(
        [...inventory, { ...source, id: 202, ...bareStage.payload }],
        refs,
        ruleset,
      ),
    /Unexpected drift in Portcove release receipt bare name denial/u,
  );
  // A weaker live receipt policy is drift, never a satisfied contract.
  for (const [name, change] of [
    ["Portcove release receipt tag immutability", { bypass_actors: [owner] }],
    ["Portcove release receipt tag immutability", { rules: [{ type: "update" }] }],
    [
      "Portcove release receipt tag immutability",
      {
        conditions: {
          ref_name: { include: ["refs/tags/portcove-production-prepared/*"], exclude: [] },
        },
      },
    ],
    ["Portcove release receipt tag creation", { bypass_actors: [] }],
    ["Portcove release receipt tag creation", { enforcement: "evaluate" }],
  ] as const) {
    const drifted = structuredClone(inventory);
    Object.assign(
      drifted.find((row) => row.name === name)!,
      change,
    );
    assert.throws(() => planReleaseRulesets(drifted, refs, ruleset), /Unexpected drift/u, name);
  }
  assert.equal(final.next, null);
  assert.notEqual(final.observation, original.observation);
  assert.deepEqual(final.identities, original.identities);
  assert.deepEqual(final.stable.immutable?.bypass_actors, []);
  assert.deepEqual(final.stable.creator?.bypass_actors, [owner]);
  assert.deepEqual(final.stable.creator?.rules, [{ type: "creation" }]);
  // Every v* tag, previews included, is owner-only to create.
  assert.deepEqual(final.stable.versionCreator?.bypass_actors, [owner]);
  assert.deepEqual(final.stable.versionCreator?.conditions, {
    ref_name: { include: ["refs/tags/v*"], exclude: [] },
  });
  // Nightly tags: creation stays open for GitHub Actions; only the owner moves or deletes one.
  assert.deepEqual(final.stable.nightlyImmutable?.bypass_actors, [owner]);
  assert.deepEqual(final.stable.nightlyImmutable?.conditions, {
    ref_name: { include: ["refs/tags/nightly-*"], exclude: [] },
  });
  assert.deepEqual(final.stable.nightlyImmutable?.rules, [
    { type: "update" },
    { type: "deletion" },
  ]);
  const missingNightly = inventory.filter(
    (row) => row.name !== "Portcove nightly tag immutability",
  );
  const nightlyStage = planReleaseRulesets(missingNightly, refs, ruleset).next;
  assert.equal(nightlyStage?.action, "create");
  assert.equal(
    nightlyStage.action === "create" && nightlyStage.payload.name,
    "Portcove nightly tag immutability",
  );
  for (const change of [
    { bypass_actors: [] },
    { rules: [{ type: "update" }, { type: "deletion" }, { type: "creation" }] },
    { conditions: { ref_name: { include: ["refs/tags/*"], exclude: [] } } },
  ]) {
    const drifted = structuredClone(inventory);
    Object.assign(
      drifted.find((row) => row.name === "Portcove nightly tag immutability")!,
      change,
    );
    assert.throws(() => planReleaseRulesets(drifted, refs, ruleset), /Unexpected drift/u);
  }
  // The live 2026-11-13 policy excluded preview tags; it is widened in place.
  const narrow = structuredClone(inventory);
  const versions = narrow.find((row) => row.name === "Portcove release tag creation")!;
  versions.conditions = {
    ref_name: { include: ["refs/tags/v*"], exclude: ["refs/tags/v*-preview.*"] },
  };
  const widening = planReleaseRulesets(narrow, refs, ruleset);
  assert.equal(widening.next?.action, "update");
  assert.equal(widening.next.action === "update" && widening.next.id, versions.id);
  assert.deepEqual(widening.next.action === "update" && widening.next.payload.conditions, {
    ref_name: { include: ["refs/tags/v*"], exclude: [] },
  });
  for (const drift of [["refs/tags/v*-beta.*"], ["refs/tags/other"]]) {
    versions.conditions = { ref_name: { include: ["refs/tags/v*"], exclude: drift } };
    assert.throws(() => planReleaseRulesets(narrow, refs, ruleset), /Unexpected drift/u);
  }
  const ownerless = structuredClone(inventory);
  const opened = ownerless.find((row) => row.name === "Portcove release tag creation")!;
  opened.conditions = {
    ref_name: { include: ["refs/tags/v*"], exclude: ["refs/tags/v*-preview.*"] },
  };
  opened.bypass_actors = [];
  assert.throws(() => planReleaseRulesets(ownerless, refs, ruleset), /Unexpected drift/u);
  for (const suffix of ["next-r1", "next-r2"]) {
    refs[`refs/tags/portcove-production-controller-${suffix}`] = "b".repeat(40);
    const successor = planReleaseRulesets(inventory, refs, ruleset);
    assert.equal(successor.next, null);
    assert.deepEqual(successor.stable, final.stable);
  }
});

void test("publication hosting rulesets are staged after release stages and recognised by exact shape", () => {
  const source = { source: "boburning/portcove", source_type: "Repository" };
  const branches = [
    "refs/heads/portcove-production-coordinator-state",
    "refs/heads/portcove-release-inputs",
    "refs/heads/portcove-release-pause",
  ];
  const refs = Object.fromEntries(branches.map((ref) => [ref, "a".repeat(40)]));
  const owner = { actor_id: 43177418, actor_type: "User", bypass_mode: "always" };
  const writer = { actor_id: 5632044, actor_type: "Integration", bypass_mode: "always" };
  const make = (
    id: number,
    name: string,
    include: string[],
    rules: string[],
    actors: object[] = [],
  ) => ({
    ...source,
    id,
    name,
    target: include[0]!.startsWith("refs/tags/") ? "tag" : "branch",
    enforcement: "active",
    conditions: { ref_name: { include, exclude: [] } },
    rules: rules.map((type) => ({ type })),
    bypass_actors: actors,
  });
  const inventory: Record<string, unknown>[] = [
    { ...ruleset, ...source, id: 1 },
    make(2, "Protect release tags", ["refs/tags/v*"], ["update", "deletion"]),
    make(3, "Portcove publication pause owner update", [branches[2]!], ["update"], [owner]),
    make(4, "Portcove release state writer", branches.slice(0, 2), ["update"], [writer]),
    make(5, "Portcove release branch retention", branches, [
      "creation",
      "deletion",
      "non_fast_forward",
    ]),
  ];
  const created: string[] = [];
  for (let id = 100; id < 120; id++) {
    const { next } = planReleaseRulesets(inventory, refs, ruleset);
    if (!next) break;
    assert.equal(next.action, "create");
    if (next.action !== "create") break;
    created.push(next.payload.name);
    inventory.push({ ...source, id, ...next.payload });
  }
  const pagesState = "Portcove Pages pointer retention";
  const mainTag = "Portcove main tag denial";
  const freeze = "Portcove legacy Pages freeze";
  const bareName = "Portcove release receipt bare name denial";
  // Every existing stage first, the receipt denials included, then the
  // pointer, then the main tag denial.
  assert.deepEqual(created.slice(-4), [
    "Portcove release receipt nested name denial",
    bareName,
    pagesState,
    mainTag,
  ]);
  assert.ok(!created.includes(freeze));
  const settled = planReleaseRulesets(inventory, refs, ruleset);
  assert.equal(settled.next, null);
  assert.deepEqual(settled.pending, [freeze]);
  assert.ok(releaseRulesetCheckPasses(settled));
  // Exact reviewed shapes: no bypass actor for anyone.
  assert.deepEqual(
    { ...settled.stable.pagesState, id: undefined },
    {
      id: undefined,
      name: pagesState,
      target: "branch",
      enforcement: "active",
      conditions: { ref_name: { include: ["refs/heads/pages-state"], exclude: [] } },
      rules: [{ type: "deletion" }, { type: "non_fast_forward" }],
      bypass_actors: [],
    },
  );
  assert.deepEqual(
    { ...settled.stable.mainTagDenial, id: undefined },
    {
      id: undefined,
      name: mainTag,
      target: "tag",
      enforcement: "active",
      conditions: { ref_name: { include: ["refs/tags/main"], exclude: [] } },
      rules: [{ type: "creation" }],
      bypass_actors: [],
    },
  );
  // Staged order: the pointer before the main tag, after every release stage.
  const without = (...names: string[]) =>
    inventory.filter((row) => !names.includes(String(row.name)));
  const nextName = (rows: unknown[]) => {
    const { next } = planReleaseRulesets(rows, refs, ruleset);
    return next?.action === "create" ? next.payload.name : next;
  };
  assert.equal(nextName(without(pagesState, mainTag)), pagesState);
  assert.equal(nextName(without(mainTag)), mainTag);
  assert.equal(nextName(without(pagesState)), pagesState);
  assert.equal(
    nextName(without("Portcove release receipt nested name denial", pagesState, mainTag)),
    "Portcove release receipt nested name denial",
  );
  // The bare-name denial never waits behind a pending publication-hosting stage.
  assert.equal(nextName(without(bareName, pagesState, mainTag)), bareName);
  assert.equal(nextName(without(bareName, mainTag)), bareName);
  assert.equal(nextName(without(bareName)), bareName);
  // The check passes with the staged policies absent, but not with a release stage pending.
  for (const rows of [without(pagesState, mainTag), without(mainTag), without(pagesState)]) {
    const plan = planReleaseRulesets(rows, refs, ruleset);
    assert.ok(releaseRulesetCheckPasses(plan));
    assert.ok(plan.pending.includes(freeze));
  }
  assert.deepEqual(planReleaseRulesets(without(pagesState, mainTag), refs, ruleset).pending, [
    pagesState,
    mainTag,
    freeze,
  ]);
  assert.ok(
    !releaseRulesetCheckPasses(
      planReleaseRulesets(
        without("Portcove release receipt nested name denial", pagesState),
        refs,
        ruleset,
      ),
    ),
  );
  // A missing bare-name denial is a pending release stage, not a staged policy.
  for (const rows of [without(bareName, pagesState, mainTag), without(bareName)]) {
    const plan = planReleaseRulesets(rows, refs, ruleset);
    assert.ok(!releaseRulesetCheckPasses(plan));
    assert.ok(!plan.pending.includes(bareName));
  }
  // A present but drifted policy is refused, as for every release policy.
  for (const [name, change] of [
    [pagesState, { bypass_actors: [owner] }],
    [pagesState, { bypass_actors: [writer] }],
    [pagesState, { enforcement: "evaluate" }],
    [pagesState, { rules: [{ type: "deletion" }] }],
    [
      pagesState,
      { rules: [{ type: "deletion" }, { type: "non_fast_forward" }, { type: "update" }] },
    ],
    [pagesState, { conditions: { ref_name: { include: ["refs/heads/pages-*"], exclude: [] } } }],
    [
      pagesState,
      { conditions: { ref_name: { include: ["refs/heads/pages-state"], exclude: ["x"] } } },
    ],
    [mainTag, { bypass_actors: [owner] }],
    [mainTag, { target: "branch" }],
    [mainTag, { rules: [{ type: "creation" }, { type: "update" }] }],
    [mainTag, { conditions: { ref_name: { include: ["refs/tags/ma*"], exclude: [] } } }],
  ] as const) {
    const drifted = structuredClone(inventory);
    Object.assign(
      drifted.find((row) => row.name === name)!,
      change,
    );
    assert.throws(
      () => planReleaseRulesets(drifted, refs, ruleset),
      /Unexpected drift/u,
      `${name} ${JSON.stringify(change)}`,
    );
  }
  // The legacy Pages freeze is proposed only for the explicit stage, last, and
  // only once Pages deploys from GitHub Actions.
  const stage = "legacy-pages-freeze" as const;
  for (const pagesBuildType of ["legacy", undefined, "Workflow", null])
    assert.throws(
      () => planReleaseRulesets(inventory, refs, ruleset, { stage, pagesBuildType }),
      /requires the Pages source to be GitHub Actions/u,
    );
  assert.throws(
    () =>
      planReleaseRulesets(without(mainTag), refs, ruleset, { stage, pagesBuildType: "workflow" }),
    /staged last; earlier stages are pending/u,
  );
  assert.throws(
    () =>
      planReleaseRulesets(inventory, refs, ruleset, {
        stage: "other" as typeof stage,
        pagesBuildType: "workflow",
      }),
    /Unknown release ruleset stage/u,
  );
  const freezeStage = planReleaseRulesets(inventory, refs, ruleset, {
    stage,
    pagesBuildType: "workflow",
  });
  assert.notEqual(freezeStage.observation, settled.observation);
  assert.equal(freezeStage.next?.action, "create");
  assert.deepEqual(freezeStage.next.action === "create" && freezeStage.next.payload, {
    name: freeze,
    target: "branch",
    enforcement: "active",
    bypass_actors: [],
    conditions: { ref_name: { include: ["refs/heads/gh-pages"], exclude: [] } },
    rules: [{ type: "update" }, { type: "deletion" }, { type: "non_fast_forward" }],
  });
  const frozen = [...inventory, { ...source, id: 300, ...freezeStage.next.payload }];
  const frozenPlan = planReleaseRulesets(frozen, refs, ruleset);
  assert.equal(frozenPlan.next, null);
  assert.deepEqual(frozenPlan.pending, []);
  assert.equal(frozenPlan.stable.legacyPagesFreeze?.id, 300);
  assert.equal(
    planReleaseRulesets(frozen, refs, ruleset, { stage, pagesBuildType: "workflow" }).next,
    null,
  );
  for (const change of [
    { bypass_actors: [owner] },
    { rules: [{ type: "update" }, { type: "deletion" }] },
    { enforcement: "disabled" },
    { conditions: { ref_name: { include: ["refs/heads/gh-*"], exclude: [] } } },
  ]) {
    const drifted = structuredClone(frozen);
    Object.assign(
      drifted.find((row) => row.name === freeze)!,
      change,
    );
    assert.throws(
      () => planReleaseRulesets(drifted, refs, ruleset),
      /Unexpected drift/u,
      JSON.stringify(change),
    );
  }
  // The catalog admission fence stays preserved; the count covers every live
  // ruleset. The 2026-11-29 live state has 13 with the bare-name denial
  // absent (the check fails until it is applied), 14 once it is applied,
  // 16 after O-H3 and 17 after O-H5.
  const admission = {
    ...source,
    id: 28295974,
    name: "Lock generated catalog admission proposals",
    target: "branch",
    enforcement: "active",
    conditions: {
      ref_name: { include: ["refs/heads/automation/catalog-admission-*"], exclude: [] },
    },
    rules: [{ type: "update" }, { type: "deletion" }],
    bypass_actors: [],
  };
  assert.deepEqual(
    [
      [...without(bareName, pagesState, mainTag), admission],
      [...without(pagesState, mainTag), admission],
      [...inventory, admission],
      [...frozen, admission],
    ]
      .map((rows) => planReleaseRulesets(rows, refs, ruleset))
      .map((plan) => [
        plan.count,
        releaseRulesetCheckPasses(plan),
        plan.next?.action === "create" ? plan.next.payload.name : plan.next,
        plan.pending,
        plan.preserved,
      ]),
    [
      [13, false, bareName, [pagesState, mainTag, freeze], { catalogAdmission: [28295974] }],
      [14, true, pagesState, [pagesState, mainTag, freeze], { catalogAdmission: [28295974] }],
      [16, true, null, [freeze], { catalogAdmission: [28295974] }],
      [17, true, null, [], { catalogAdmission: [28295974] }],
    ],
  );
  requireReceiptTagProtection(frozen);
});

void test("Pages cutover stages are classified from the Pages source and environment policies", () => {
  const legacyPages = { build_type: "legacy", source: { branch: "gh-pages", path: "/" } };
  const workflowPages = { build_type: "workflow", source: { branch: "gh-pages", path: "/" } };
  const controllerTags = [
    { id: 41, name: "portcove-production-controller-*", type: "tag" },
    { id: 42, name: "v*", type: "tag" },
  ];
  const policies = (...branches: [number, string][]) => {
    const branch_policies = [
      ...branches.map(([id, name]) => ({ id, node_id: `n${id}`, name, type: "branch" })),
      ...controllerTags,
    ];
    return { total_count: branch_policies.length, branch_policies };
  };
  const ghPages: [number, string] = [10, "gh-pages"];
  const main: [number, string] = [11, "main"];
  const cases: [unknown, unknown, string][] = [
    [legacyPages, policies(ghPages), "legacy"],
    [legacyPages, policies(ghPages, main), "O-H2a"],
    [legacyPages, policies(main, ghPages), "O-H2a"],
    [workflowPages, policies(ghPages, main), "switched"],
    [{ build_type: "workflow" }, policies(main), "O-H2b"],
    [workflowPages, policies(main), "O-H2b"],
    // Unrecognised shapes.
    [legacyPages, policies(main), "unrecognised"],
    [legacyPages, policies(), "unrecognised"],
    [workflowPages, policies(ghPages), "unrecognised"],
    [legacyPages, policies(ghPages, main, [12, "release"]), "unrecognised"],
    [workflowPages, policies(main, [12, "pages-state"]), "unrecognised"],
    [
      { build_type: "legacy", source: { branch: "main", path: "/" } },
      policies(ghPages),
      "unrecognised",
    ],
    [
      { build_type: "legacy", source: { branch: "gh-pages", path: "/docs" } },
      policies(ghPages),
      "unrecognised",
    ],
    [{ build_type: "legacy" }, policies(ghPages), "unrecognised"],
    [{ build_type: "other", source: legacyPages.source }, policies(ghPages), "unrecognised"],
  ];
  for (const [pages, listing, stage] of cases) {
    const observed = classifyPagesCutover(pages, listing);
    assert.equal(observed.stage, stage, JSON.stringify([pages, listing]));
    // Controller tag policies are reported and never decide the stage.
    assert.deepEqual(
      observed.tagPolicies,
      controllerTags.map(({ id, name }) => ({ id, name })),
    );
  }
  assert.throws(
    () => classifyPagesCutover(legacyPages, { ...policies(ghPages), total_count: 4 }),
    /incomplete/u,
  );
  for (const row of [
    { id: 0, name: "x", type: "branch" },
    { id: 1, name: "x", type: "other" },
    { id: 1, type: "branch" },
  ])
    assert.throws(
      () => classifyPagesCutover(legacyPages, { total_count: 1, branch_policies: [row] }),
      /Unexpected github-pages deployment branch policy/u,
    );
  // Each step runs only from its expected stage and names its exact requests.
  const legacy = classifyPagesCutover(legacyPages, policies(ghPages));
  const added = classifyPagesCutover(legacyPages, policies(ghPages, main));
  const switched = classifyPagesCutover(workflowPages, policies(ghPages, main));
  const restricted = classifyPagesCutover(workflowPages, policies(main));
  const unrecognised = classifyPagesCutover(legacyPages, policies(main));
  const path = "/environments/github-pages/deployment-branch-policies";
  assert.deepEqual(pagesCutoverStep("O-H2a", legacy), {
    step: "O-H2a",
    from: "legacy",
    expect: "O-H2a",
    requests: [{ method: "POST", path, body: { name: "main", type: "branch" } }],
  });
  assert.deepEqual(pagesCutoverStep("O-H4", added).requests, [
    { method: "PUT", path: "/pages", body: { build_type: "workflow" } },
  ]);
  assert.equal(pagesCutoverStep("O-H4", added).expect, "switched");
  assert.deepEqual(pagesCutoverStep("O-H2b", switched).requests, [
    { method: "DELETE", path: `${path}/10` },
  ]);
  assert.equal(pagesCutoverStep("O-H2b", switched).expect, "O-H2b");
  const flipBack = {
    method: "PUT",
    path: "/pages",
    body: { build_type: "legacy", source: { branch: "gh-pages", path: "/" } },
  };
  assert.deepEqual(pagesCutoverStep("O-H4r", switched).requests, [flipBack]);
  assert.deepEqual(pagesCutoverStep("O-H4r", restricted).requests, [
    { method: "POST", path, body: { name: "gh-pages", type: "branch" } },
    flipBack,
  ]);
  assert.equal(pagesCutoverStep("O-H4r", restricted).expect, "O-H2a");
  const allowed = new Map([
    ["O-H2a", [legacy]],
    ["O-H4", [added]],
    ["O-H2b", [switched]],
    ["O-H4r", [switched, restricted]],
  ]);
  for (const step of pagesCutoverSteps)
    for (const observed of [legacy, added, switched, restricted, unrecognised])
      if (!allowed.get(step)!.includes(observed))
        assert.throws(
          () => pagesCutoverStep(step, observed),
          new RegExp(`step ${step} requires stage .*; observed ${observed.stage}`, "u"),
        );
});

void test("receipt tag patterns match real slash-separated receipt names and refuse near misses", async () => {
  const { matchesReceiptTagPattern, receiptTagPatternList } =
    await import("./release-ref-rulesets.mts");
  const [versions, sources] = receiptTagPatternList;
  assert.equal(versions, "refs/tags/portcove-production-prepared/*");
  assert.equal(sources, "refs/tags/portcove-production-prepared-source/*");
  const source = "27328c8a1b30bf92868bcf3cde313f2720c8fd1e";
  for (const [pattern, ref] of [
    [versions, "refs/tags/portcove-production-prepared/v0.1.0-alpha.3"],
    [versions, "refs/tags/portcove-production-prepared/v1.0.0"],
    [sources, `refs/tags/portcove-production-prepared-source/${source}`],
  ] as const)
    assert.equal(matchesReceiptTagPattern(pattern, ref), true, ref);
  for (const [pattern, ref] of [
    // GitHub fnmatch: `*` does not cross `/`.
    [versions, "refs/tags/portcove-production-prepared/v1.0.0/extra"],
    // The bare namespace directory is not a receipt.
    [versions, "refs/tags/portcove-production-prepared/"],
    // A sibling prefix is not covered by the version pattern.
    [versions, `refs/tags/portcove-production-prepared-source/${source}`],
    [versions, "refs/tags/portcove-production-preparedv1.0.0"],
    [sources, `refs/tags/portcove-production-prepared-source/${source}/x`],
    [sources, "refs/tags/portcove-public-prepared-source/abc"],
    // An unratified pattern is never treated as receipt coverage.
    ["refs/tags/portcove-production-*", "refs/tags/portcove-production-prepared"],
  ] as const)
    assert.equal(matchesReceiptTagPattern(pattern, ref), false, ref);
});

void test("receipt nested-name patterns cover every depth below a receipt name and no receipt", async () => {
  const {
    matchesReceiptNestedNamePattern,
    matchesReceiptTagPattern,
    receiptNestedNamePatternList,
  } = await import("./release-ref-rulesets.mts");
  const [versions, sources] = receiptNestedNamePatternList;
  assert.equal(versions, "refs/tags/portcove-production-prepared/*/**/*");
  assert.equal(sources, "refs/tags/portcove-production-prepared-source/*/**/*");
  const source = "27328c8a1b30bf92868bcf3cde313f2720c8fd1e";
  const prepared = "refs/tags/portcove-production-prepared";
  const prepSource = "refs/tags/portcove-production-prepared-source";
  // Expected values are Ruby `File.fnmatch(pattern, ref, File::FNM_PATHNAME)`,
  // which GitHub documents for ruleset ref matching (checked with Ruby 2026-11-29).
  // A live probe remains the only confirmation of GitHub's evaluator.
  for (const [pattern, ref, expected] of [
    // Depth 0: real receipts stay creatable by the release state writer.
    [versions, `${prepared}/v1.0.0`, false],
    [versions, `${prepared}/v0.1.0-alpha.3`, false],
    [sources, `${prepSource}/${source}`, false],
    // Depth 1, 2 and 5 below a receipt-shaped name.
    [versions, `${prepared}/v1.0.0/x`, true],
    [versions, `${prepared}/v1.0.0/x/y`, true],
    [versions, `${prepared}/v1.0.0/a/b/c/d/e`, true],
    [versions, `${prepared}/not-a-version/x`, true],
    [sources, `${prepSource}/${source}/x`, true],
    [sources, `${prepSource}/${source}/x/y`, true],
    [sources, `${prepSource}/${source}/a/b/c/d/e`, true],
    // The bare namespace, with and without a trailing slash.
    [versions, prepared, false],
    [versions, `${prepared}/`, false],
    [sources, prepSource, false],
    [sources, `${prepSource}/`, false],
    // Sibling prefixes.
    [versions, `${prepSource}/${source}/x`, false],
    [versions, `${prepared}v1.0.0/x`, false],
    [sources, `${prepSource}x/${source}/x`, false],
    // Other namespaces and branch refs.
    [versions, "refs/tags/portcove-public-prepared/v1.0.0/x", false],
    [sources, `refs/tags/portcove-public-prepared-source/${source}/x/y`, false],
    [versions, "refs/heads/portcove-production-prepared/v1.0.0/x", false],
    [sources, `refs/heads/portcove-production-prepared-source/${source}/x/y`, false],
    // Components Git refuses: a wildcard never matches a leading dot.
    [versions, `${prepared}/v1.0.0/.x`, false],
    [versions, `${prepared}/v1.0.0/.d/x`, false],
    // Only the ratified patterns are interpreted.
    ["refs/tags/portcove-production-*/**/*", `${prepared}/v1.0.0/x`, false],
    [`${prepared}/*/**`, `${prepared}/v1.0.0/x`, false],
  ] as const) {
    assert.equal(matchesReceiptNestedNamePattern(pattern, ref), expected, `${pattern} ${ref}`);
    // The one-component receipt patterns never cover a nested name.
    if (expected)
      assert.equal(matchesReceiptTagPattern(pattern.slice(0, -"/**/*".length), ref), false, ref);
  }
});

void test("an added nested-name denial leaves existing receipt and controller checks unchanged", async () => {
  const { hasControllerTagProtection, hasReceiptTagProtection, activeRefRuleset } =
    await import("./release-ref-rulesets.mts");
  const writer = {
    actor_id: 5632044,
    actor_type: "Integration",
    bypass_mode: "always",
  };
  const owner = {
    actor_id: 43177418,
    actor_type: "User",
    bypass_mode: "always",
  };
  const row = (id: number, name: string, include: string[], rules: string[], actors: object[]) => ({
    id,
    name,
    source: "boburning/portcove",
    source_type: "Repository",
    target: "tag",
    enforcement: "active",
    conditions: { ref_name: { include, exclude: [] } },
    rules: rules.map((type) => ({ type })),
    bypass_actors: actors,
  });
  const receipts = [
    "refs/tags/portcove-production-prepared/*",
    "refs/tags/portcove-production-prepared-source/*",
  ];
  const controllers = [
    "refs/tags/portcove-production-controller-*",
    "refs/tags/portcove-upstream-rehearsal-*",
    "refs/tags/portcove-controller-canary-*",
  ];
  const before = [
    row(
      27947790,
      "Portcove release receipt tag immutability",
      receipts,
      ["update", "deletion"],
      [],
    ),
    row(27947819, "Portcove release receipt tag creation", receipts, ["creation"], [writer]),
    row(1, "Portcove controller tag immutability", controllers, ["update", "deletion"], []),
    row(2, "Portcove controller tag creation", controllers, ["creation"], [owner]),
  ];
  const denial = row(
    3,
    "Portcove release receipt nested name denial",
    receipts.map((pattern) => `${pattern}/**/*`),
    ["creation"],
    [],
  );
  const after = [...before, denial];
  assert.equal(hasReceiptTagProtection(before, "portcove-production"), true);
  assert.equal(hasReceiptTagProtection(after, "portcove-production"), true);
  assert.doesNotThrow(() => requireReceiptTagProtection(after));
  const controller = "refs/tags/portcove-production-controller-windows-20261113r87";
  assert.equal(hasControllerTagProtection(after, controller), true);
  // The existing reader ignores a policy whose patterns it does not interpret,
  // so the denial can neither satisfy nor weaken any existing requirement.
  for (const ref of [
    "refs/tags/portcove-production-prepared/v1.0.0",
    "refs/tags/portcove-production-prepared/v1.0.0/x",
    `refs/tags/portcove-production-prepared-source/${"0".repeat(40)}`,
    controller,
  ])
    assert.equal(activeRefRuleset(denial, "tag", ref), undefined, ref);
  // The denial cannot stand in for either existing receipt policy.
  assert.equal(hasReceiptTagProtection([before[0]!, denial], "portcove-production"), false);
  assert.equal(hasReceiptTagProtection([before[1]!, denial], "portcove-production"), false);
});

void test("receipt bare-name refs are exact and match no receipt, nested name or sibling", async () => {
  const {
    matchesReceiptBareName,
    matchesReceiptNestedNamePattern,
    matchesReceiptTagPattern,
    receiptBareNameRefList,
    receiptNestedNamePatternList,
    receiptTagPatternList,
  } = await import("./release-ref-rulesets.mts");
  const prepared = "refs/tags/portcove-production-prepared";
  const prepSource = "refs/tags/portcove-production-prepared-source";
  assert.deepEqual(receiptBareNameRefList, [prepared, prepSource]);
  // Exact refs: no fnmatch metacharacter, so GitHub compares the whole name.
  for (const ref of receiptBareNameRefList) assert.doesNotMatch(ref, /[*?[\]\\{}]/u);
  const source = "27328c8a1b30bf92868bcf3cde313f2720c8fd1e";
  for (const [pattern, ref, expected] of [
    [prepared, prepared, true],
    [prepSource, prepSource, true],
    // Never a real receipt, a nested name or the sibling namespace by prefix.
    [prepared, `${prepared}/v1.0.0`, false],
    [prepared, `${prepared}/v1.0.0/x`, false],
    [prepared, prepSource, false],
    [prepared, `${prepSource}/${source}`, false],
    [prepSource, `${prepSource}/${source}`, false],
    [prepSource, `${prepSource}/${source}/x`, false],
    [prepSource, prepared, false],
    // Near misses and other namespaces.
    [prepared, `${prepared}/`, false],
    [prepared, `${prepared}x`, false],
    [prepared, "refs/tags/portcove-production-prepare", false],
    [prepared, "refs/tags/portcove-public-prepared", false],
    [prepared, "refs/heads/portcove-production-prepared", false],
    // Only the ratified names are interpreted.
    ["refs/tags/portcove-production-prepared*", prepared, false],
    ["refs/tags/main", "refs/tags/main", false],
  ] as const)
    assert.equal(matchesReceiptBareName(pattern, ref), expected, `${pattern} ${ref}`);
  // No receipt or nested-name pattern covers a bare name: the gap this closes.
  for (const ref of receiptBareNameRefList) {
    for (const pattern of receiptTagPatternList)
      assert.equal(matchesReceiptTagPattern(pattern, ref), false, `${pattern} ${ref}`);
    for (const pattern of receiptNestedNamePatternList)
      assert.equal(matchesReceiptNestedNamePattern(pattern, ref), false, `${pattern} ${ref}`);
  }
});

void test("an added bare-name denial leaves existing receipt and controller checks unchanged", async () => {
  const { hasControllerTagProtection, hasReceiptTagProtection, activeRefRuleset } =
    await import("./release-ref-rulesets.mts");
  const writer = {
    actor_id: 5632044,
    actor_type: "Integration",
    bypass_mode: "always",
  };
  const owner = {
    actor_id: 43177418,
    actor_type: "User",
    bypass_mode: "always",
  };
  const row = (id: number, name: string, include: string[], rules: string[], actors: object[]) => ({
    id,
    name,
    source: "boburning/portcove",
    source_type: "Repository",
    target: "tag",
    enforcement: "active",
    conditions: { ref_name: { include, exclude: [] } },
    rules: rules.map((type) => ({ type })),
    bypass_actors: actors,
  });
  const receipts = [
    "refs/tags/portcove-production-prepared/*",
    "refs/tags/portcove-production-prepared-source/*",
  ];
  const controllers = [
    "refs/tags/portcove-production-controller-*",
    "refs/tags/portcove-upstream-rehearsal-*",
    "refs/tags/portcove-controller-canary-*",
  ];
  const before = [
    row(
      27947790,
      "Portcove release receipt tag immutability",
      receipts,
      ["update", "deletion"],
      [],
    ),
    row(27947819, "Portcove release receipt tag creation", receipts, ["creation"], [writer]),
    row(
      28319576,
      "Portcove release receipt nested name denial",
      receipts.map((pattern) => `${pattern}/**/*`),
      ["creation"],
      [],
    ),
    row(1, "Portcove controller tag immutability", controllers, ["update", "deletion"], []),
    row(2, "Portcove controller tag creation", controllers, ["creation"], [owner]),
  ];
  const bare = receipts.map((pattern) => pattern.slice(0, -"/*".length));
  const denial = row(3, "Portcove release receipt bare name denial", bare, ["creation"], []);
  const after = [...before, denial];
  assert.equal(hasReceiptTagProtection(before, "portcove-production"), true);
  assert.equal(hasReceiptTagProtection(after, "portcove-production"), true);
  assert.doesNotThrow(() => requireReceiptTagProtection(after));
  const controller = "refs/tags/portcove-production-controller-windows-20261113r87";
  assert.equal(hasControllerTagProtection(after, controller), true);
  // Exact includes are readable by `activeRefRuleset`, as for every exact tag
  // policy, but they apply only to the bare names themselves. A controller
  // pinned before this policy runs the same unchanged reader and sees the
  // denial for no receipt, nested name or controller ref, so it can neither
  // satisfy nor weaken any existing requirement.
  for (const ref of [
    "refs/tags/portcove-production-prepared/v1.0.0",
    "refs/tags/portcove-production-prepared/v0.1.0-alpha.3",
    "refs/tags/portcove-production-prepared/v1.0.0/x",
    `refs/tags/portcove-production-prepared-source/${"0".repeat(40)}`,
    controller,
  ])
    assert.equal(activeRefRuleset(denial, "tag", ref), undefined, ref);
  for (const ref of bare)
    assert.deepEqual(activeRefRuleset(denial, "tag", ref)?.includes, bare, ref);
  // The denial cannot stand in for either existing receipt policy.
  assert.equal(
    hasReceiptTagProtection([before[0]!, before[2]!, denial], "portcove-production"),
    false,
  );
  assert.equal(
    hasReceiptTagProtection([before[1]!, before[2]!, denial], "portcove-production"),
    false,
  );
  // Nor for the controller policies.
  assert.equal(hasControllerTagProtection([before[3]!, denial], controller), false);
  assert.equal(hasControllerTagProtection([before[4]!, denial], controller), false);
});

void test("receipt tag protection fails closed when absent, weaker or narrower", async () => {
  const { hasReceiptTagProtection } = await import("./release-ref-rulesets.mts");
  const writer = { actor_id: 5632044, actor_type: "Integration", bypass_mode: "always" };
  const owner = { actor_id: 43177418, actor_type: "User", bypass_mode: "always" };
  const include = [
    "refs/tags/portcove-production-prepared/*",
    "refs/tags/portcove-production-prepared-source/*",
  ];
  const policy = (rules: string[], actors: object[], refs = include, enforcement = "active") => ({
    target: "tag",
    enforcement,
    conditions: { ref_name: { include: refs, exclude: [] } },
    rules: rules.map((type) => ({ type })),
    bypass_actors: actors,
  });
  const immutable = policy(["update", "deletion"], []);
  const creator = policy(["creation"], [writer]);
  assert.equal(hasReceiptTagProtection([immutable, creator], "portcove-production"), true);
  assert.doesNotThrow(() => requireReceiptTagProtection([immutable, creator]));
  for (const [label, rulesets] of [
    ["absent", []],
    ["creation only", [creator]],
    ["immutability only", [immutable]],
    ["owner bypass on immutability", [policy(["update", "deletion"], [owner]), creator]],
    ["update without deletion", [policy(["update"], []), creator]],
    [
      "evaluate-only enforcement",
      [policy(["update", "deletion"], [], include, "evaluate"), creator],
    ],
    ["version prefix only", [policy(["update", "deletion"], [], [include[0]!]), creator]],
    [
      "one exact receipt instead of the namespace",
      [
        policy(
          ["update", "deletion"],
          [],
          ["refs/tags/portcove-production-prepared/v0.1.0-alpha.3"],
        ),
        creator,
      ],
    ],
    ["creation without the writer", [immutable, policy(["creation"], [])]],
    ["writer and owner creation", [immutable, policy(["creation"], [writer, owner])]],
    ["owner creation", [immutable, policy(["creation"], [owner])]],
  ] as const) {
    assert.equal(
      hasReceiptTagProtection(rulesets as readonly unknown[], "portcove-production"),
      false,
      label,
    );
    assert.throws(
      () => requireReceiptTagProtection(rulesets as readonly unknown[]),
      /absent or weaker/u,
      label,
    );
  }
  // An additional restriction can only narrow access.
  assert.equal(
    hasReceiptTagProtection([immutable, creator, policy(["creation"], [])], "portcove-production"),
    true,
  );
  assert.throws(() => hasReceiptTagProtection([], "portcove-fixture"), /ratified/u);
});
