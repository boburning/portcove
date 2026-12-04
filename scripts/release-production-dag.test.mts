import { createHash } from "node:crypto";
import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { spawnSync, type SpawnSyncReturns } from "node:child_process";
import { runInNewContext } from "node:vm";
import { parse } from "yaml";
import { slice4CapacityResources } from "./release-capacity.mts";
import { retainedCatalogReviewRecoveryResources } from "./release-retained-catalog-review-resources.mts";
import { maximumProductionControllerWorkflowBytes } from "./production-controller-admission.mts";
import { sharedProtectionOriginalJobDeadline } from "./release-signing-job-budget.mts";
import { applicationProtectionObserver } from "./release-control-phases.mts";

void test("shared observer phases retain mode routing and the original ten-minute provider allocation", async () => {
  const workflow = parse(
    await readFile(
      new URL("../.github/workflows/application-update-production.yml", import.meta.url),
      "utf8",
    ),
  ) as Workflow;
  const job = workflow.jobs.protection_observation!;
  assert.deepEqual(job.needs, ["admission", "tool_bootstrap", "tool_attest", "coordinator"]);
  assert.equal(job["timeout-minutes"], 10);
  assert.equal(job.environment, "production-release-protection-observer");
  assert.deepEqual(job.permissions, {
    contents: "read",
    actions: "read",
    "id-token": "write",
    checks: "read",
  });
  for (const [mode, reused, published, expected] of [
    [
      "release",
      false,
      false,
      [
        "admission",
        "payload",
        "tuf-releases",
        "tuf-preview",
        "tuf-stable",
        "tuf-snapshot",
        "tuf-timestamp",
        "release-publication",
      ],
    ],
    ["release", true, false, ["admission", "release-publication"]],
    [
      "metadata",
      false,
      false,
      ["tuf-releases", "tuf-preview", "tuf-stable", "tuf-snapshot", "tuf-timestamp"],
    ],
    ["release", true, true, []],
    ["held", false, false, []],
  ] as const) {
    const needs = {
      admission: { outputs: { publication_purpose: "application" } },
      tool_attest: { result: "success" },
      coordinator: {
        result: "success",
        outputs: {
          mode,
          signing_custody: reused ? "reused" : "",
          publication_custody: published ? "reused" : "",
        },
      },
    };
    const evaluate = (expression: string) =>
      runInNewContext(expression.slice(3, -2), { needs, always: () => true }) as boolean;
    const phases = evaluate(job.if!)
      ? job.steps
          .filter((step) => step.with?.phase && evaluate(step.if!))
          .map((step) => step.with!.phase)
      : [];
    assert.deepEqual(phases, expected);
  }
  const now = Date.parse("2026-10-24T12:00:00Z");
  const identity = { run_id: "123", controller_revision: "a".repeat(40) };
  const inventory = {
    total_count: 1,
    jobs: [
      {
        id: 1,
        name: applicationProtectionObserver.name,
        run_id: 123,
        run_attempt: 1,
        head_sha: identity.controller_revision,
        status: "in_progress",
        started_at: new Date(now - 1000).toISOString(),
      },
    ],
  };
  assert.equal(sharedProtectionOriginalJobDeadline(inventory, identity, now, 100), 569100);
  assert.equal(sharedProtectionOriginalJobDeadline(inventory, identity, now + 2000, 2100), 569100);
  assert.throws(
    () => sharedProtectionOriginalJobDeadline(inventory, identity, now + 570000, 570100),
    /exhausted/u,
  );
  assert.throws(
    () => sharedProtectionOriginalJobDeadline({ ...inventory, total_count: 2 }, identity, now, 100),
    /inventory/u,
  );
  assert.equal(workflow.jobs.native_linux, undefined);
  assert.equal(workflow.jobs.native_windows?.["timeout-minutes"], 35);
  assert.equal(workflow.jobs.tool_bootstrap_windows?.["timeout-minutes"], 22);
  const completeAllocation =
    slice4CapacityResources.aggregate_job_minutes.reduce((a, b) => a + b, 0) +
    slice4CapacityResources.input_job_minutes.reduce((a, b) => a + b, 0) +
    slice4CapacityResources.wake_job_minutes.reduce((a, b) => a + b, 0);
  assert.equal(completeAllocation, 145);
  assert.equal(completeAllocation, slice4CapacityResources.declared_job_minutes);
  assert.equal(completeAllocation, slice4CapacityResources.total_job_minutes);
});

type Step = {
  name?: string;
  shell?: string;
  id?: string;
  if?: string;
  run?: string;
  uses?: string;
  with?: Record<string, string>;
  env?: Record<string, string>;
};
type Job = {
  name?: string;
  if?: string;
  steps: Step[];
  needs?: string | string[];
  environment?: string;
  permissions?: Record<string, string>;
  "runs-on": string;
  "timeout-minutes": number | string;
};
type Workflow = {
  on: unknown;
  "run-name"?: string;
  concurrency: Record<string, unknown>;
  jobs: Record<string, Job>;
};
const root = new URL("../", import.meta.url);
function assertLockedDependenciesBeforeCredentials(job: Job, credentialed: number) {
  const checkout = job.steps.findIndex((step) => step.uses?.startsWith("actions/checkout@"));
  const pnpm = job.steps.findIndex((step) => step.uses?.startsWith("pnpm/action-setup@"));
  const node = job.steps.findIndex((step) => step.uses?.startsWith("actions/setup-node@"));
  const install = job.steps.findIndex(
    (step) => step.run === "pnpm install --frozen-lockfile --ignore-scripts --ignore-pnpmfile",
  );
  assert.ok(
    checkout >= 0 && checkout < pnpm && pnpm < node && node < install && install < credentialed,
  );
  assert.equal(job.steps[checkout]!.with?.["persist-credentials"], false);
  assert.equal(job.steps[pnpm]!.with?.package_json_file, "package.json");
  assert.equal(job.steps[node]!.with?.["node-version-file"], ".node-version");
  for (const step of job.steps.slice(0, install + 1)) assert.equal(step.env?.GH_TOKEN, undefined);
}
void test("all fixed workers select credentials from their actual full source before minting and selected jobs receive no legacy App tokens", async () => {
  const workflow = parse(
    await readFile(new URL(".github/workflows/application-update-production.yml", root), "utf8"),
  ) as Workflow;
  let workers = 0;
  for (const [name, job] of Object.entries(workflow.jobs)) {
    const worker = job.steps.find(
      (step) => step.uses === "./.github/actions/release-controller-job",
    );
    if (!worker) continue;
    workers++;
    const phase = worker.with?.phase;
    const source = job.steps.find((step) => step.id === "authorities");
    assert.equal(source?.run, `node scripts/release-controller-job-credential-route.mts ${phase}`);
    assert.equal(job.permissions?.contents, "write");
    const index = job.steps.indexOf(source);
    const checkout = job.steps.findIndex((step) => step.uses?.startsWith("actions/checkout@"));
    const pnpm = job.steps.findIndex((step) => step.uses?.startsWith("pnpm/action-setup@"));
    const runtime = job.steps.findIndex((step) => step.uses?.startsWith("actions/setup-node@"));
    const install = job.steps.findIndex((step) => step.run?.includes("controller-clock-store"));
    assert.ok(
      checkout >= 0 && checkout < pnpm && pnpm < runtime && runtime < install && install < index,
      name,
    );
    assert.equal(job.steps[checkout]!.with?.["persist-credentials"], false);
    assert.equal(job.steps[pnpm]!.with?.package_json_file, "package.json");
    assert.equal(job.steps[pnpm]!.with?.run_install, false);
    for (const at of [pnpm, install]) {
      assert.equal(job.steps[at]!.env?.GH_TOKEN, "");
      assert.equal(job.steps[at]!.env?.GITHUB_TOKEN, "");
      assert.equal(job.steps[at]!.env?.PORTCOVE_RELEASE_READ_TOKEN, "");
    }
    assert.match(
      job.steps[install]!.run ?? "",
      /env -i .*pnpm --filter portcove-repository install --prod --frozen-lockfile --ignore-scripts --ignore-pnpmfile/u,
    );
    assert.match(
      job.steps[install]!.run ?? "",
      /git diff --quiet HEAD -- package.json pnpm-lock.yaml/u,
    );
    assert.ok(index >= 0);
    const legacy = job.steps.filter(
      (step) =>
        step.uses?.startsWith("actions/create-github-app-token@") ||
        step.env?.PORTCOVE_OBSERVED_INSTALLATION_ID,
    );
    assert.ok(legacy.length >= 2, name);
    const evaluate = (
      expression: string,
      transport: string,
      purpose: string,
      withdrawal = "",
    ): unknown =>
      runInNewContext(expression.slice(3, -2), {
        steps: {
          authorities: { outputs: { credential_transport: transport } },
          journal: { outputs: { token: "inert-journal" } },
          dispatch: { outputs: { token: purpose === "application" ? "inert-dispatch" : "" } },
          publication: { outputs: { token: "inert-publication" } },
        },
        needs: {
          admission: { outputs: { publication_purpose: purpose, review_withdrawal: withdrawal } },
        },
        github: { token: "inert-fixed-job" },
      });
    for (const step of legacy) {
      assert.ok(job.steps.indexOf(step) > index, name);
      assert.match(
        step.if ?? "",
        /steps\.authorities\.outputs\.credential_transport == 'legacy-app'/,
      );
      assert.ok(!step.if?.includes("always("));
      for (const transport of ["fixed-job", "", "malformed", "common3"])
        for (const purpose of ["application", "catalog-publication"])
          assert.equal(
            evaluate(step.if!, transport, purpose),
            false,
            `${name}/${transport}/${purpose}`,
          );
    }
    for (const purpose of ["application", "catalog-publication"]) {
      assert.equal(
        evaluate(worker.env!.PORTCOVE_COORDINATOR_JOURNAL_TOKEN!, "fixed-job", purpose),
        "",
      );
      assert.equal(
        evaluate(worker.env!.PORTCOVE_COORDINATOR_JOURNAL_TOKEN!, "legacy-app", purpose),
        "inert-journal",
      );
      if (worker.env?.PORTCOVE_RELEASE_DISPATCH_TOKEN) {
        assert.equal(name, "coordinator");
        for (const transport of ["fixed-job", "legacy-app"])
          assert.equal(
            evaluate(worker.env.PORTCOVE_RELEASE_DISPATCH_TOKEN, transport, purpose, "true"),
            "",
          );
        assert.equal(
          evaluate(worker.env.PORTCOVE_RELEASE_DISPATCH_TOKEN, "fixed-job", purpose),
          purpose === "application" ? "inert-fixed-job" : "",
        );
        assert.equal(
          evaluate(worker.env.PORTCOVE_RELEASE_DISPATCH_TOKEN, "legacy-app", purpose),
          purpose === "application" ? "inert-dispatch" : "",
        );
      }
      if (worker.env?.PORTCOVE_RELEASE_PUBLICATION_TOKEN) {
        assert.equal(name, "release_publication");
        assert.equal(
          evaluate(worker.env.PORTCOVE_RELEASE_PUBLICATION_TOKEN, "fixed-job", purpose),
          "inert-fixed-job",
        );
        assert.equal(
          evaluate(worker.env.PORTCOVE_RELEASE_PUBLICATION_TOKEN, "legacy-app", purpose),
          "inert-publication",
        );
      }
    }
  }
  assert.equal(workers, 14);
  assert.equal(workflow.jobs.coordinator?.permissions?.actions, "write");
});
void test("selected D1 workflow uses source-bound observer outputs and skips legacy writer credentials", async () => {
  const workflow = parse(
    await readFile(new URL(".github/workflows/application-update-production.yml", root), "utf8"),
  ) as Workflow;
  const writer = workflow.jobs.classification_writer!;
  assert.equal(writer.permissions?.contents, "write");
  for (const step of writer.steps.filter(
    (step) =>
      step.uses?.startsWith("actions/create-github-app-token") ||
      step.env?.PORTCOVE_OBSERVED_INSTALLATION_ID,
  )) {
    if (step.id === "storage") {
      assert.equal(step.with?.["app-id"], "${{ steps.probe.outputs.storage_app_id }}");
      assert.equal(step.with?.["private-key"], "${{ secrets.PORTCOVE_STORAGE_APP_PRIVATE_KEY }}");
      assert.equal(step.with?.["permission-contents"], "write");
      assert.match(step.if ?? "", /steps.probe.outputs.storage_app_id != ''/);
      assert.ok(
        writer.steps.findIndex((entry) => entry.id === "probe") < writer.steps.indexOf(step),
      );
    } else assert.match(step.if ?? "", /classification_transport == 'legacy-app'/);
  }
  const selected = writer.steps.find((step) =>
    step.if?.includes("classification_transport == 'fixed-job'"),
  );
  assert.ok(selected);
  assert.ok(selected.run?.includes("persist-production-request"));
  assert.equal(selected.env?.PORTCOVE_CONTROL_APP_TOKEN, undefined);
  assert.equal(selected.env?.GH_TOKEN, "${{ github.token }}");
  let observerCalls = 0;
  for (const job of Object.values(workflow.jobs))
    for (const step of job.steps) {
      if (step.uses === "./.github/actions/release-control-observer") {
        observerCalls++;
        assert.equal(step.with?.app_id, "${{ needs.admission.outputs.protection_app_id }}");
        assert.equal(
          step.with?.installation_id,
          "${{ needs.admission.outputs.protection_installation_id }}",
        );
      }
    }
  assert.equal(observerCalls, 14);
});
void test("installed workflows remain inert without configuration and preserve historical approved proposal identity", async () => {
  for (const [actual, proposal] of [
    [
      ".github/workflows/application-update-production.yml",
      "docs/qualification/application-update-production.windows-20261103.proposed.yml",
    ],
    [
      ".github/workflows/application-update-wake.yml",
      "docs/qualification/application-update-wake.held.yml",
    ],
  ] as const) {
    const source = await readFile(new URL(actual, root), "utf8");
    const historical = await readFile(new URL(proposal, root), "utf8");
    if (actual.endsWith("application-update-production.yml")) {
      // The November3 source/resource appointment is immutable historical
      // evidence. The separately approved storage amendment changes routing,
      // while the actual graph and empty-configuration holds are checked below.
      assert.equal(
        createHash("sha256").update(historical).digest("hex"),
        "1f99d082d4d2f9865a46bbb576ee05e4acbf05a25890a09b0df6478f1c58938c",
      );
    }
    const workflow = parse(source) as Workflow;
    const states: Record<string, { result: string; outputs: Record<string, string> }> = {};
    for (const [name, job] of Object.entries(workflow.jobs)) {
      const dependencies = typeof job.needs === "string" ? [job.needs] : (job.needs ?? []);
      const needs = Object.fromEntries(dependencies.map((key) => [key, states[key]]));
      const vars = new Proxy({}, { get: () => "" });
      const expression = (job.if ?? "${{ success() }}").slice(3, -2);
      const allowed: unknown = runInNewContext(expression, {
        vars,
        github: { sha: "a".repeat(40), ref: "refs/heads/main" },
        needs,
        always: () => true,
        cancelled: () => false,
        success: () => Object.values(needs).every((value) => value?.result === "success"),
      });
      assert.equal(
        allowed,
        false,
        `${actual}: ${name} must not start without separately approved configuration`,
      );
      states[name] = { result: "skipped", outputs: {} };
    }
  }
});
void test("held automatic wake uses one fixed job token without a dispatch App credential", async () => {
  const text = await readFile(
    new URL(".github/workflows/application-update-wake.yml", root),
    "utf8",
  );
  const wake = parse(text) as Workflow;
  const job = wake.jobs.wake!;
  assert.ok(job.if);
  for (const [application, catalog, allowed] of [
    ["", "", false],
    [JSON.stringify({ schema_version: 3 }), "", false],
    ["", JSON.stringify({ schema_version: 3 }), false],
    [JSON.stringify({ schema_version: 4 }), "", true],
    // Schema 5 dispatched the retired application-release workflow (#9620).
    [JSON.stringify({ schema_version: 5 }), "", false],
    ["", JSON.stringify({ schema_version: 5 }), false],
    ["", JSON.stringify({ schema_version: 4 }), true],
    [JSON.stringify({ schema_version: 3 }), JSON.stringify({ schema_version: 4 }), false],
    [JSON.stringify({ schema_version: 4 }), JSON.stringify({ schema_version: 3 }), false],
  ] as const)
    assert.equal(
      runInNewContext(job.if.slice(3, -2), {
        vars: { PORTCOVE_CONTROLLER_WAKE: application, PORTCOVE_CATALOG_CONTROLLER_WAKE: catalog },
        github: { event_name: "push" },
        fromJSON: JSON.parse,
      }),
      allowed,
      "legacy tuples must hold before checkout or job-token dispatch",
    );
  const owner = {
    event_name: "workflow_dispatch",
    actor_id: "43177418",
    ref: "refs/heads/main",
    ref_protected: true,
    run_attempt: "1",
    run_number: "42",
  };
  const appointed = { schema_version: 4, manual_actor_id: owner.actor_id, manual_run_number: 42 };
  for (const [github, config, allowed] of [
    [owner, appointed, true],
    [owner, { schema_version: 4 }, false],
    [{ ...owner, actor_id: "999" }, appointed, false],
    [{ ...owner, ref: "refs/heads/topic" }, appointed, false],
    [{ ...owner, ref_protected: false }, appointed, false],
    [{ ...owner, run_attempt: "2" }, appointed, false],
    [{ ...owner, run_number: "43" }, appointed, false],
    [{ ...owner, event_name: "push" }, appointed, false],
    [{ ...owner, event_name: "schedule" }, appointed, false],
  ] as const)
    assert.equal(
      runInNewContext(job.if.slice(3, -2), {
        vars: {
          PORTCOVE_CONTROLLER_WAKE: JSON.stringify(config),
          PORTCOVE_CATALOG_CONTROLLER_WAKE: "",
        },
        github,
        fromJSON: JSON.parse,
      }),
      allowed,
    );
  assert.equal(job["timeout-minutes"], slice4CapacityResources.wake_job_minutes[0]);
  assert.equal(wake.concurrency.group, slice4CapacityResources.wake_concurrency);
  assert.deepEqual(job.permissions, { contents: "read", actions: "write" });
  assert.ok(!text.includes("secrets.") && !text.includes("create-github-app-token"));
  const prepare = job.steps.findIndex(
    (step) => step.run === "node scripts/release-controller-wake.mts --prepare",
  );
  const intent = job.steps.findIndex((step) => step.uses?.startsWith("actions/upload-artifact@"));
  const dispatch = job.steps.findIndex(
    (step) => step.run === "node scripts/release-controller-wake.mts --dispatch",
  );
  assert.ok(prepare >= 0 && prepare < intent && intent < dispatch);
  assertLockedDependenciesBeforeCredentials(job, prepare);
  assert.equal(job.steps[dispatch]!.env?.GH_TOKEN, "${{ github.token }}");
  assert.equal(
    job.steps[prepare]!.env?.PORTCOVE_CONTROLLER_WAKE,
    "${{ vars.PORTCOVE_CONTROLLER_WAKE }}",
  );
  assert.equal(
    job.steps[prepare]!.env?.PORTCOVE_CATALOG_CONTROLLER_WAKE,
    "${{ vars.PORTCOVE_CATALOG_CONTROLLER_WAKE }}",
  );
});

void test("dispatch qualification is a bounded secret-free sender and inert receiver, separate from production", async () => {
  const text = await readFile(
    new URL(".github/workflows/job-token-dispatch-fixture.yml", root),
    "utf8",
  );
  const fixture = parse(text) as Workflow;
  assert.deepEqual(Object.keys(fixture.jobs), ["send", "receive"]);
  assert.deepEqual(Object.keys(fixture.on as object), ["workflow_dispatch"]);
  assert.deepEqual(fixture.jobs.send!.permissions, { contents: "read", actions: "write" });
  assert.equal(fixture.jobs.receive!.permissions, undefined);
  for (const job of Object.values(fixture.jobs)) {
    assert.equal(job["runs-on"], "ubuntu-24.04");
    assert.equal(job["timeout-minutes"], 2);
    assert.equal(
      job.steps.find((step) => step.uses?.startsWith("actions/checkout@"))!.with?.[
        "persist-credentials"
      ],
      false,
    );
    assert.equal(
      job.steps.find((step) => step.uses?.startsWith("actions/upload-artifact@"))!.with?.[
        "retention-days"
      ],
      7,
    );
    assert.ok(job.steps.some((step) => step.run === "node scripts/qualify-job-token-dispatch.mts"));
    assertLockedDependenciesBeforeCredentials(
      job,
      job.steps.findIndex((step) => step.run === "node scripts/qualify-job-token-dispatch.mts"),
    );
  }
  assert.doesNotMatch(
    text,
    /secrets\.|SIGNING|^\s+cache:|production-release|create-github-app-token/mu,
  );
});
void test("actual coordinator outputs bind every fixed composite declaration", async () => {
  const workflow = parse(
    await readFile(new URL(".github/workflows/application-update-production.yml", root), "utf8"),
  ) as { jobs: { coordinator: { outputs: Record<string, string> } } };
  const action = parse(
    await readFile(new URL(".github/actions/release-controller-job/action.yml", root), "utf8"),
  ) as { outputs: Record<string, { value: string }> };
  for (const [name, value] of Object.entries(workflow.jobs.coordinator.outputs)) {
    const match = /^\$\{\{ steps\.job\.outputs\.([a-z0-9_]+) \}\}$/u.exec(value);
    assert.ok(match, name);
    assert.equal(action.outputs[match[1]!]!.value, `\${{ steps.output.outputs.${match[1]} }}`);
  }
});
void test("actual held job conditions route retained custody without repeating signing and preserve renewal", async () => {
  const workflow = parse(
    await readFile(new URL(".github/workflows/application-update-production.yml", root), "utf8"),
  ) as Workflow;
  const permitted = (
    job: string,
    mode: string,
    reused: boolean,
    failed?: string,
    published = false,
    purpose = "application",
    transport = "fixed-job",
    profile = "initial-beta-windows-x86_64-v1",
    ref = "refs/tags/portcove-production-controller-fixture",
  ) => {
    const needs = Object.fromEntries(
      Object.keys(workflow.jobs).map((name) => [
        name,
        {
          result:
            name === failed
              ? "failure"
              : (published &&
                    [
                      "independent_admission",
                      "protection_observation",
                      "attest",
                      "release_publication",
                    ].includes(name)) ||
                  (reused && (name === "payload_signing" || name.startsWith("tuf_")))
                ? "skipped"
                : "success",
          outputs:
            name === "coordinator"
              ? {
                  mode,
                  signing_custody: reused ? "reused" : "",
                  publication_custody: published ? "reused" : "",
                }
              : name === "admission"
                ? {
                    publication_purpose: purpose,
                    classification_transport: transport,
                    release_profile: profile,
                  }
                : {},
        },
      ]),
    );
    const condition = workflow.jobs[job]?.if;
    assert.ok(condition);
    return runInNewContext(condition.slice(3, -2), {
      needs,
      github: { ref },
      always: () => true,
    }) as boolean;
  };
  for (const name of [
    "payload_signing",
    ...["releases", "preview", "stable", "snapshot", "timestamp"].map((role) => `tuf_${role}`),
  ]) {
    assert.equal(permitted(name, "release", true), false, name);
    assert.equal(permitted(name, "release", false), true, name);
  }
  for (const name of [
    "independent_admission",
    "protection_observation",
    "attest",
    "release_publication",
    "site_publication",
    "site_protection_observation",
  ]) {
    assert.equal(permitted(name, "release", true), true, name);
    assert.equal(permitted(name, "held", false), false, name);
  }
  for (const role of ["releases", "preview", "stable", "snapshot", "timestamp"]) {
    assert.equal(permitted(`tuf_${role}`, "metadata", false), true);
    assert.equal(permitted(`tuf_${role}`, "release", false, "payload_signing"), false);
  }
  assert.equal(permitted("tuf_preview", "metadata", false, "tuf_releases"), false);
  assert.equal(permitted("release_publication", "release", true, "attest"), false);
  assert.equal(permitted("release_publication", "release", false, "native_windows"), false);
  assert.equal(permitted("release_publication", "release", true, "native_windows"), true);
  for (const transport of ["legacy-app", "", "unknown"]) {
    assert.equal(
      permitted("native_windows", "release", false, undefined, false, "application", transport),
      false,
    );
    assert.equal(
      permitted(
        "release_publication",
        "release",
        false,
        "native_windows",
        false,
        "application",
        transport,
      ),
      transport === "legacy-app",
    );
  }
  assert.equal(permitted("native_windows", "release", false), true);
  for (const profile of ["", "unknown", "initial-beta-win-linux", "full"])
    assert.equal(
      permitted(
        "native_windows",
        "release",
        false,
        undefined,
        false,
        "application",
        "fixed-job",
        profile,
      ),
      false,
      profile,
    );
  assert.equal(permitted("native_windows", "release", true), false);
  assert.equal(permitted("native_windows", "held", false), false);
  assert.equal(permitted("native_windows", "metadata", false), false);
  assert.equal(
    permitted("native_windows", "release", false, undefined, false, "catalog-publication"),
    false,
  );
  assert.equal(permitted("site_publication", "release", true, "release_publication"), false);
  assert.equal(permitted("site_publication", "metadata", false), true);
  assert.equal(permitted("site_publication", "metadata", false, "tuf_timestamp"), false);
  for (const name of [
    "independent_admission",
    "protection_observation",
    "attest",
    "payload_signing",
    "tuf_releases",
    "tuf_preview",
    "tuf_stable",
    "tuf_snapshot",
    "tuf_timestamp",
    "release_publication",
  ])
    assert.equal(permitted(name, "release", true, undefined, true), false, name);
  for (const name of ["site_publication", "site_protection_observation"])
    assert.equal(permitted(name, "release", true, undefined, true), true, name);
  // Classification persistence is not maintenance authority. Its failed probe
  // must not prevent the actual coordinator from independently choosing renewal.
  for (const name of ["coordinator", "coordinator_protection_observation"]) {
    assert.equal(permitted(name, "metadata", false, "classification_writer"), true);
    assert.equal(permitted(name, "metadata", false, "tool_attest"), false);
    assert.equal(permitted(name, "metadata", false, "admission"), false);
  }
  const catalogJobs = [
    "catalog_definitions",
    "catalog_policy",
    "catalog_snapshot",
    "catalog_timestamp",
    "catalog_metadata_protection_observation",
  ];
  for (const name of ["catalog_definitions", "catalog_metadata_protection_observation"])
    assert.equal(
      permitted(
        name,
        "catalog",
        false,
        undefined,
        false,
        "catalog-publication",
        "fixed-job",
        "initial-beta-windows-x86_64-v1",
        retainedCatalogReviewRecoveryResources.execution_ref,
      ),
      false,
      name,
    );
  for (const name of catalogJobs) {
    assert.equal(
      permitted(name, "catalog", false, undefined, false, "catalog-publication"),
      true,
      name,
    );
    assert.equal(
      permitted(name, "held", false, undefined, false, "catalog-publication"),
      false,
      name,
    );
    assert.equal(permitted(name, "catalog", false), false, name);
    assert.equal(
      permitted(name, "catalog", false, "tool_attest", false, "catalog-publication"),
      false,
      name,
    );
  }
  for (const name of [
    "classification_writer",
    "classification_protection_observation",
    "independent_admission",
    "protection_observation",
    "attest",
    "payload_signing",
    "tuf_releases",
    "tuf_preview",
    "tuf_stable",
    "tuf_snapshot",
    "tuf_timestamp",
    "release_publication",
  ])
    assert.equal(
      permitted(name, "release", false, undefined, false, "catalog-publication"),
      false,
      name,
    );
  assert.equal(
    permitted(
      "catalog_policy",
      "catalog",
      false,
      "catalog_definitions",
      false,
      "catalog-publication",
    ),
    false,
  );
  assert.equal(
    permitted("catalog_snapshot", "catalog", false, "catalog_policy", false, "catalog-publication"),
    false,
  );
  assert.equal(
    permitted(
      "catalog_timestamp",
      "catalog",
      false,
      "catalog_snapshot",
      false,
      "catalog-publication",
    ),
    false,
  );
  for (const name of ["site_publication", "site_protection_observation"]) {
    assert.equal(
      permitted(name, "catalog", false, undefined, false, "catalog-publication"),
      true,
      name,
    );
    assert.equal(
      permitted(name, "catalog", false, "catalog_timestamp", false, "catalog-publication"),
      false,
      name,
    );
    assert.equal(permitted(name, "catalog", false, undefined, false, "unknown"), false, name);
  }
});
void test("complete held DAG keeps bounded resource and credential ownership across actual callables", async () => {
  const source = await readFile(
    new URL(".github/workflows/application-update-production.yml", root),
    "utf8",
  );
  const workflow = parse(source) as Workflow;
  assert.ok(Buffer.byteLength(source) < maximumProductionControllerWorkflowBytes);
  assert.deepEqual(workflow.on, {
    workflow_dispatch: {
      inputs: {
        publication_purpose: {
          description: "Inert purpose selector; named protected admission remains mandatory",
          required: true,
          type: "choice",
          default: "application",
          options: ["application", "catalog-publication"],
        },
        wake_run_id: {
          description: "Inert automatic wake correlation; grants no admission authority",
          required: true,
          type: "string",
        },
      },
    },
  });
  assert.equal(workflow.concurrency["cancel-in-progress"], false);
  assert.equal(workflow.concurrency.queue, undefined);
  const jobs = workflow.jobs;
  assert.equal(
    workflow["run-name"],
    "Portcove ${{ inputs.publication_purpose == 'catalog-publication' && 'catalog publication' || 'application release' }} wake ${{ inputs.wake_run_id }}",
  );
  const [wakeMinutes] = slice4CapacityResources.wake_job_minutes;
  assert.ok(wakeMinutes);
  const inputs = (name: string) =>
    name.includes("protection_observation") || name === "classification_writer";
  const minutes = (name: string, job: Job, purpose = "application") => {
    if (name === "tool_bootstrap") {
      assert.equal(
        job["timeout-minutes"],
        "${{ inputs.publication_purpose == 'application' && 12 || 8 }}",
      );
      return purpose === "application" ? 12 : 8;
    }
    if (name === "coordinator_protection_observation") {
      const recovery = retainedCatalogReviewRecoveryResources;
      assert.equal(
        job["timeout-minutes"],
        `\${{ github.ref == '${recovery.execution_ref}' && inputs.publication_purpose == 'catalog-publication' && ${recovery.observer_job_minutes} || 5 }}`,
      );
      return purpose === "retained-catalog-review" ? recovery.observer_job_minutes : 5;
    }
    const value = job["timeout-minutes"];
    assert.ok(typeof value === "number" && Number.isSafeInteger(value) && value > 0, name);
    return value;
  };
  assert.deepEqual(
    Object.entries(jobs)
      .filter(([name]) => !name.startsWith("catalog_") && inputs(name))
      .map(([name, job]) => minutes(name, job)),
    slice4CapacityResources.input_job_minutes,
  );
  assert.deepEqual(
    Object.entries(jobs)
      .filter(([name]) => !name.startsWith("catalog_") && !inputs(name))
      .map(([name, job]) => minutes(name, job)),
    slice4CapacityResources.aggregate_job_minutes,
  );
  const requiredJob = (name: string) => {
    const selected = jobs[name];
    assert.ok(selected, `missing fixed job ${name}`);
    return selected;
  };
  const toolAttest = requiredJob("tool_attest");
  assert.deepEqual(toolAttest.needs, ["admission", "tool_bootstrap"]);
  assert.match(toolAttest.if!, /needs\.tool_bootstrap\.result == 'success'/u);
  assert.equal(
    toolAttest.steps.find((step) => step.id === "attest")?.with?.["subject-digest"],
    "${{ format('sha256:{0}', needs.tool_bootstrap.outputs.manifest_sha256) }}",
  );
  assert.equal(toolAttest.steps.find((step) => step.id === "bundle")?.with?.overwrite, false);
  assert.equal(
    Object.entries(jobs)
      .filter(([name]) => !name.startsWith("catalog_"))
      .reduce((total, [name, job]) => total + minutes(name, job), wakeMinutes),
    slice4CapacityResources.declared_job_minutes,
  );
  const catalogReaders = [
      "admission",
      "tool_bootstrap",
      "tool_attest",
      "coordinator",
      "catalog_definitions",
      "catalog_policy",
      "catalog_snapshot",
      "catalog_timestamp",
      "site_publication",
    ],
    catalogObservers = [
      "coordinator_protection_observation",
      "catalog_metadata_protection_observation",
      "site_protection_observation",
    ];
  assert.deepEqual(
    catalogReaders.map((name) => minutes(name, requiredJob(name), "catalog-publication")),
    slice4CapacityResources.catalog_job_minutes,
  );
  assert.deepEqual(
    catalogObservers.map((name) => minutes(name, requiredJob(name), "catalog-publication")),
    slice4CapacityResources.catalog_observer_job_minutes,
  );
  assert.equal(
    [...catalogReaders, ...catalogObservers].reduce(
      (total, name) => total + minutes(name, requiredJob(name), "catalog-publication"),
      wakeMinutes,
    ),
    slice4CapacityResources.catalog_declared_job_minutes,
  );
  assert.equal(
    Math.max(
      slice4CapacityResources.declared_job_minutes,
      slice4CapacityResources.catalog_declared_job_minutes,
    ),
    145,
  );
  assert.equal(slice4CapacityResources.total_job_minutes, 145);
  assert.equal(requiredJob("coordinator")["timeout-minutes"], 5);
  const recovery = retainedCatalogReviewRecoveryResources;
  for (const name of [
    "admission",
    "catalog_definitions",
    "catalog_metadata_protection_observation",
  ]) {
    assert.ok(requiredJob(name).if?.includes(`github.ref != '${recovery.execution_ref}'`), name);
  }
  assert.equal(
    catalogReaders
      .slice(0, 4)
      .reduce(
        (total, name) => total + minutes(name, requiredJob(name), "catalog-publication"),
        wakeMinutes,
      ) +
      minutes(catalogObservers[0]!, requiredJob(catalogObservers[0]!), "retained-catalog-review"),
    recovery.declared_job_minutes,
  );
  assert.ok(recovery.declared_job_minutes < slice4CapacityResources.catalog_declared_job_minutes);
  assert.equal(requiredJob("independent_admission")["timeout-minutes"], 9);
  assert.equal(requiredJob("protection_observation")["timeout-minutes"], 10);
  assert.equal(requiredJob("attest")["timeout-minutes"], 2);
  const fixedClockDependencyJobs = new Set([
    "classification_protection_observation",
    "classification_writer",
    "coordinator",
    "coordinator_protection_observation",
    "independent_admission",
    "protection_observation",
    "payload_signing",
    "tuf_releases",
    "tuf_preview",
    "tuf_stable",
    "tuf_snapshot",
    "tuf_timestamp",
    "release_publication",
    "site_publication",
    "site_protection_observation",
    "catalog_definitions",
    "catalog_policy",
    "catalog_snapshot",
    "catalog_timestamp",
    "catalog_metadata_protection_observation",
  ]);
  for (const [name, job] of Object.entries(jobs)) {
    assert.equal(
      job["runs-on"],
      name === "native_windows" || name === "tool_bootstrap_windows"
        ? "windows-2022"
        : "ubuntu-22.04",
      name,
    );
    if (job.permissions?.actions === "read")
      assert.equal(
        job.permissions.checks,
        "read",
        `${name} needs authenticated producer/job Check readback`,
      );
    for (const match of JSON.stringify(job).matchAll(/needs\.([a-z_][a-z_0-9]*)/gu))
      assert.ok(
        job.needs?.includes(match[1]!),
        `${name} references undeclared producer ${match[1]}`,
      );
    assert.ok(minutes(name, job) > 0);
    const dependencyInstalls = job.steps.filter((step) =>
      /(?:npm|pnpm)(?: --filter portcove-repository)? (?:install|ci)/u.test(step.run ?? ""),
    );
    if (name === "native_windows") {
      assert.equal(dependencyInstalls.length, 1);
      const installation = dependencyInstalls[0]!;
      assert.equal(
        installation.name,
        "Install only the fixed source lockfile before any role credential",
      );
      assert.equal(installation.shell, "pwsh");
      assert.equal(installation.env, undefined);
      assert.equal(
        installation.run,
        "pnpm install --frozen-lockfile --ignore-scripts --ignore-pnpmfile --store-dir \"$env:RUNNER_TEMP/controller-windows-pnpm\"\nif ($LASTEXITCODE -ne 0) { throw 'Public build dependencies refused' }\n",
      );
      const installationIndex = job.steps.indexOf(installation);
      assert.equal(installationIndex, 3);
      assert.deepEqual(
        job.steps.slice(0, installationIndex).map((step) => step.uses),
        [
          "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
          "actions/setup-node@949feb2413d6458794dcd2491c4babbbce0c15c1",
          "pnpm/action-setup@ea17c68df8912ef543352723c149a84f56e3d413",
        ],
      );
      assert.deepEqual(
        job.steps.slice(0, installationIndex).map((step) => step.with),
        [
          { ref: "${{ github.workflow_sha }}", "persist-credentials": false },
          { "node-version-file": ".node-version", "package-manager-cache": false },
          { package_json_file: "package.json", run_install: false },
        ],
      );
      const runtimeIndex = job.steps.findIndex(
        (step) =>
          step.run ===
          "node scripts/release-controller-tool-bootstrap.mts prepare-windows-native-runtime",
      );
      const ownerIndex = job.steps.findIndex(
        (step) =>
          step.uses === "./.github/actions/release-native-windows" &&
          step.with?.stage === "pre-sign",
      );
      assert.ok(runtimeIndex > installationIndex && ownerIndex > runtimeIndex);
    } else if (fixedClockDependencyJobs.has(name)) {
      assert.equal(dependencyInstalls.length, 1, name);
      const install = dependencyInstalls[0]!;
      assert.equal(job.steps.indexOf(install), 3, name);
      const [checkout, pnpm, node] = job.steps;
      assert.equal(checkout?.with?.ref, "${{ github.workflow_sha }}");
      assert.equal(checkout?.with?.["persist-credentials"], false);
      assert.equal(pnpm?.uses, "pnpm/action-setup@ea17c68df8912ef543352723c149a84f56e3d413");
      assert.deepEqual(pnpm?.with, { package_json_file: "package.json", run_install: false });
      assert.equal(node?.with?.["node-version-file"], ".node-version");
      const scrubbed = { GH_TOKEN: "", GITHUB_TOKEN: "", PORTCOVE_RELEASE_READ_TOKEN: "" };
      assert.deepEqual(pnpm?.env, scrubbed);
      assert.deepEqual(install.env, scrubbed);
      assert.match(install.run ?? "", /git rev-parse HEAD.*GITHUB_WORKFLOW_SHA/u);
      assert.match(
        install.run ?? "",
        /git diff --quiet HEAD -- package.json pnpm-lock.yaml pnpm-workspace.yaml .npmrc patches\//u,
      );
      assert.match(
        install.run ?? "",
        /env -i .*--prod --frozen-lockfile --ignore-scripts --ignore-pnpmfile/u,
      );
      if (name === "classification_writer" || name === "classification_protection_observation") {
        assert.equal(job["timeout-minutes"], 2);
        assert.match(
          job.steps[4]?.run ?? "",
          /node scripts\/release-reviewed-inputs.mts probe-production-/u,
        );
        assert.ok(
          job.steps.findIndex((step) => step.uses?.startsWith("actions/create-github-app-token@")) >
            4,
        );
      }
    } else if (name !== "tool_bootstrap" && name !== "tool_bootstrap_windows") {
      assert.equal(dependencyInstalls.length, 0);
    }
    assert.ok(
      !job.steps.some((step) => /gh workflow run|gh api[^\n]*dispatches/u.test(step.run ?? "")),
    );
    assert.ok(!JSON.stringify(job).includes("overwrite: true"));
    for (let index = 0; index < job.steps.length; index++) {
      const step = job.steps[index]!;
      if (step.uses?.startsWith("actions/create-github-app-token@")) {
        const appId = step.with?.["app-id"] ?? "";
        if (appId === "${{ needs.admission.outputs.protection_app_id }}") {
          assert.equal(name, "classification_protection_observation");
          assert.equal(step.with?.["permission-administration"], "write");
        } else if (
          step.id === "storage" ||
          (step.id === "journal" && appId.includes("storage_transport"))
        ) {
          assert.equal(step.with?.["permission-contents"], "write");
          assert.equal(step.with?.["permission-checks"], undefined);
          assert.equal(step.with?.["permission-administration"], undefined);
          assert.equal(step.with?.owner, "boburning");
          assert.equal(step.with?.repositories, "portcove");
          assert.ok(
            (step.with?.["private-key"] ?? "").includes("secrets.PORTCOVE_STORAGE_APP_PRIVATE_KEY"),
          );
          if (step.id === "storage")
            assert.equal(appId, "${{ steps.probe.outputs.storage_app_id }}");
          else assert.match(appId, /steps.authorities.outputs.storage_app_id/);
        } else if (appId.includes("publication_purpose")) {
          assert.match(
            appId,
            /needs\.admission\.outputs\.publication_purpose == 'catalog-publication' && fromJSON\(vars\.PORTCOVE_CATALOG_AUTHORITIES\)\.apps\.([a-z_]+)\.app_id \|\| fromJSON\(vars\.PORTCOVE_RELEASE_AUTHORITIES\)\.apps\.\1\.app_id/u,
          );
          assert.match(
            step.with?.["private-key"] ?? "",
            /\(needs\.admission\.outputs\.publication_purpose == 'catalog-publication' && secrets\.PORTCOVE_CATALOG_[A-Z_]+\) \|\| \(needs\.admission\.outputs\.publication_purpose == 'application' && secrets\.PORTCOVE_[A-Z_]+\)/u,
          );
        } else
          assert.match(
            appId,
            /^\$\{\{ fromJSON\(vars\.PORTCOVE_(?:RELEASE|CATALOG)_AUTHORITIES\)\.apps\.[a-z_]+\.app_id \}\}$/u,
          );
        const installation = job.steps[index + 1];
        assert.equal(
          installation?.env?.[
            step.id === "storage"
              ? "OBSERVED_STORAGE_INSTALLATION"
              : "PORTCOVE_OBSERVED_INSTALLATION_ID"
          ],
          `\${{ steps.${String((step as Step & { id: string }).id)}.outputs.installation-id }}`,
        );
        if (appId === "${{ needs.admission.outputs.protection_app_id }}")
          assert.equal(
            installation?.env?.PORTCOVE_EXPECTED_INSTALLATION_ID,
            "${{ needs.admission.outputs.protection_installation_id }}",
          );
        else if (step.id === "storage")
          assert.equal(
            installation?.env?.EXPECTED_STORAGE_INSTALLATION,
            "${{ steps.probe.outputs.storage_installation_id }}",
          );
        else if (step.id === "journal" && appId.includes("storage_transport"))
          assert.match(
            installation?.env?.PORTCOVE_EXPECTED_INSTALLATION_ID ?? "",
            /steps.authorities.outputs.storage_installation_id/,
          );
        else
          assert.ok(
            installation?.env?.PORTCOVE_EXPECTED_INSTALLATION_ID?.endsWith(".installation_id }}"),
          );
      }
    }
    for (const step of job.steps) {
      if (step.uses && !step.uses.startsWith("./")) assert.match(step.uses, /@[a-f0-9]{40}$/u);
      if (step.with?.["role_key"] && step.with.role_key !== "")
        assert.ok(
          name === "payload_signing" ||
            name.startsWith("tuf_") ||
            [
              "catalog_definitions",
              "catalog_policy",
              "catalog_snapshot",
              "catalog_timestamp",
            ].includes(name),
        );
      if (step.with?.["permission-administration"])
        assert.ok(name.includes("protection_observation"));
      if (step.env?.PORTCOVE_COORDINATOR_JOURNAL_TOKEN)
        assert.equal(step.uses, "./.github/actions/release-controller-job");
    }
    if (job.permissions?.contents === "write")
      assert.ok(
        name === "classification_writer" ||
          job.steps.some((step) => step.uses === "./.github/actions/release-controller-job"),
      );
    if (job.permissions?.actions === "write") assert.equal(name, "coordinator");
    if (job.permissions?.pages === "write") assert.equal(name, "site_publication");
  }
  assert.ok(requiredJob("attest").needs!.includes("independent_admission"));
  assert.ok(requiredJob("payload_signing").needs!.includes("attest"));
  for (const [index, role] of [
    "releases",
    "preview",
    "stable",
    "snapshot",
    "timestamp",
  ].entries()) {
    const job = requiredJob(`tuf_${role}`);
    assert.equal(job.environment, `production-tuf-${role}`);
    assert.equal(job["timeout-minutes"], 2);
    assert.equal(
      job.steps.at(-1)?.with?.role_key,
      `\${{ secrets.PORTCOVE_TUF_${role.toUpperCase()}_KEY }}`,
    );
    if (index > 0)
      assert.ok(
        job.needs!.includes(`tuf_${["releases", "preview", "stable", "snapshot"][index - 1]}`),
      );
  }
  for (const [index, role] of ["definitions", "policy", "snapshot", "timestamp"].entries()) {
    const job = requiredJob(`catalog_${role}`);
    assert.equal(job.environment, `production-catalog-${role}`);
    assert.equal(job["timeout-minutes"], 2);
    assert.equal(
      job.steps.at(-1)?.with?.role_key,
      `\${{ secrets.PORTCOVE_CATALOG_${role.toUpperCase()}_KEY }}`,
    );
    assert.ok(!JSON.stringify(job).includes("secrets.PORTCOVE_TUF_"));
    if (index > 0)
      assert.ok(job.needs!.includes(`catalog_${["definitions", "policy", "snapshot"][index - 1]}`));
  }
  // Match the actual reader ABIs: TUF/site begin at ordinal one; aggregate,
  // coordinator and payload have an initial ordinal-zero admission handshake.
  const observerCalls = (name: string) =>
    requiredJob(name).steps.filter(
      (step) => step.uses === "./.github/actions/release-control-observer",
    );
  for (const name of [
    "coordinator_protection_observation",
    "protection_observation",
    "site_protection_observation",
    "catalog_metadata_protection_observation",
  ]) {
    const steps = requiredJob(name).steps;
    const action = steps.findIndex(
      (step) => step.uses === "./.github/actions/release-control-observer",
    );
    const install = steps.findIndex((step) => step.run?.includes("controller-clock-store"));
    assert.ok(install >= 0 && install < action, name);
    assert.equal(steps[install]?.env?.GH_TOKEN, "");
    assert.equal(steps[install]?.env?.GITHUB_TOKEN, "");
    assert.match(
      steps[install]?.run ?? "",
      /env -i .*--frozen-lockfile --ignore-scripts --ignore-pnpmfile/u,
    );
    assert.match(
      steps[install]?.run ?? "",
      /git diff --quiet HEAD -- package.json pnpm-lock.yaml/u,
    );
  }
  const coordinatorCalls = observerCalls("coordinator_protection_observation");
  assert.equal(coordinatorCalls.length, 1);
  assert.equal(coordinatorCalls[0]?.with?.initial, "true");
  assert.equal(coordinatorCalls[0]?.with?.rounds, "14");
  assert.deepEqual(
    observerCalls("protection_observation").map((step) => [
      step.with?.phase,
      step.with?.initial,
      step.with?.rounds,
    ]),
    [
      ["admission", "true", "14"],
      ["payload", "true", "14"],
      ...["releases", "preview", "stable", "snapshot", "timestamp"].map((role) => [
        `tuf-${role}`,
        "false",
        "3",
      ]),
      ["release-publication", "true", "14"],
    ],
  );
  assert.deepEqual(
    observerCalls("catalog_metadata_protection_observation").map((step) => [
      step.with?.phase,
      step.with?.initial,
      step.with?.rounds,
    ]),
    ["definitions", "policy", "snapshot", "timestamp"].map((role) => [
      `catalog-${role}`,
      "false",
      "3",
    ]),
  );
  assert.equal(observerCalls("site_protection_observation")[0]?.with?.initial, "false");
  assert.equal(observerCalls("site_protection_observation")[0]?.with?.rounds, "5");
  const publisher = requiredJob("release_publication");
  const publicationApp = publisher.steps.findIndex(
    (step) =>
      step.with?.["app-id"] ===
      "${{ fromJSON(vars.PORTCOVE_RELEASE_AUTHORITIES).apps.release_publication.app_id }}",
  );
  const publisherGuard = publisher.steps.findIndex(
    (step) =>
      step.run === "node scripts/release-controller-job-credential-route.mts release-publication",
  );
  const publishingWorker = publisher.steps.find(
    (step) => step.uses === "./.github/actions/release-controller-job",
  );
  assert.ok(publisherGuard >= 0 && publicationApp > publisherGuard);
  assert.equal(publisher.permissions?.contents, "write");
  assert.equal(
    publishingWorker?.env?.PORTCOVE_RELEASE_PUBLICATION_TOKEN,
    "${{ steps.authorities.outputs.credential_transport == 'fixed-job' && github.token || steps.publication.outputs.token }}",
  );
  for (const [name, job] of Object.entries(jobs))
    if (name !== "release_publication")
      assert.ok(!JSON.stringify(job).includes("PORTCOVE_RELEASE_PUBLICATION_TOKEN"));
  assert.ok(requiredJob("release_publication").needs!.includes("tuf_timestamp"));
  assert.ok(requiredJob("site_publication").needs!.includes("release_publication"));
});

void test("held DAG embedded fixed Node programs parse in the actual pinned runtime", async () => {
  const documents = await Promise.all(
    [
      ".github/workflows/application-update-production.yml",
      ".github/actions/release-controller-job/action.yml",
      ".github/actions/release-control-observer/action.yml",
    ].map(
      async (file) =>
        parse(await readFile(new URL(file, root), "utf8")) as {
          jobs?: Record<string, Job>;
          runs: { steps: Step[] };
        },
    ),
  );
  let checked = 0;
  for (const document of documents) {
    const groups = document.jobs
      ? Object.values<Job>(document.jobs).map((job) => job.steps)
      : [document.runs.steps];
    for (const steps of groups)
      for (const step of steps)
        for (const match of String(step.run ?? "").matchAll(
          /node --input-type=module <<'NODE'\n([\s\S]*?)\nNODE/gu,
        )) {
          const result = spawnSync(process.execPath, ["--check", "--input-type=module"], {
            input: match[1],
            encoding: "utf8",
            timeout: 5000,
          });
          assert.equal(result.status, 0, result.stderr);
          checked++;
        }
  }
  assert.ok(checked >= 5, "actual embedded programs must be selected");
});

void test("actual observer installation guard refuses drift before invoking its reader", async () => {
  const workflow = parse(
    await readFile(new URL(".github/workflows/application-update-production.yml", root), "utf8"),
  ) as Workflow;
  const observer = parse(
    await readFile(new URL(".github/actions/release-control-observer/action.yml", root), "utf8"),
  ) as { runs: { steps: Step[] } };
  const guards = observer.runs.steps.filter((step) => step.env?.PORTCOVE_OBSERVED_INSTALLATION_ID);
  assert.equal(guards.length, 15);
  const guard = guards[0]?.run?.split("\n")[0];
  assert.ok(guard);
  for (const step of guards) assert.equal(step.run?.split("\n")[0], guard);
  const direct = Object.values(workflow.jobs)
    .flatMap((job) => job.steps)
    .filter((step) => step.env?.PORTCOVE_OBSERVED_INSTALLATION_ID && step.run?.startsWith("[["));
  assert.ok(direct.length >= 10);
  for (const step of direct) assert.equal(step.run, guard);
  const bash = process.platform === "win32" ? "C:/Program Files/Git/bin/bash.exe" : "/bin/bash";
  for (const [expected, observed, status] of [
    ["123", "123", 0],
    ["123", "124", 1],
    ["", "", 1],
    ["123\n", "123\n", 1],
    ["$(exit 0)", "$(exit 0)", 1],
  ] as const) {
    const result: SpawnSyncReturns<string> = spawnSync(
      bash,
      ["--noprofile", "--norc", "-c", guard],
      {
        env: {
          PORTCOVE_EXPECTED_INSTALLATION_ID: expected,
          PORTCOVE_OBSERVED_INSTALLATION_ID: observed,
        },
        encoding: "utf8",
        timeout: 5000,
      },
    );
    assert.equal(result.status, status, result.stderr);
  }
});

void test("Windows proof stays on one bounded job without a payload dependency cycle or signing-key authority", async () => {
  const workflow = parse(
    await readFile(new URL(".github/workflows/application-update-production.yml", root), "utf8"),
  ) as Workflow;
  const job = workflow.jobs.native_windows!;
  assert.equal(job.name, "Qualify hosted Windows installed continuity");
  assert.equal(job["runs-on"], "windows-2022");
  assert.equal(job["timeout-minutes"], 35);
  assert.equal(job.environment, "production-native-windows");
  assert.deepEqual(job.permissions, {
    contents: "read",
    actions: "read",
    "id-token": "write",
    checks: "read",
  });
  assert.deepEqual(job.needs, [
    "admission",
    "tool_bootstrap",
    "tool_attest",
    "coordinator",
    "independent_admission",
    "attest",
    "tool_bootstrap_windows",
    "tool_attest_windows",
  ]);
  assert.deepEqual(
    job.steps
      .filter((step) => step.uses === "./.github/actions/release-native-windows")
      .map((step) => step.with?.stage),
    ["pre-sign", "post-sign"],
  );
  assert.ok(
    !JSON.stringify(job).includes("secrets.") &&
      !JSON.stringify(job).includes("create-github-app-token"),
  );
  assert.ok(workflow.jobs.release_publication!.needs!.includes("native_windows"));
  const visit = (name: string, stack = new Set<string>()) => {
    assert.ok(!stack.has(name), `dependency cycle at ${name}`);
    const next = new Set([...stack, name]);
    const dependencies = workflow.jobs[name]!.needs;
    for (const dependency of typeof dependencies === "string"
      ? [dependencies]
      : (dependencies ?? []))
      visit(dependency, next);
  };
  for (const name of Object.keys(workflow.jobs)) visit(name);
  const diagnostics = job.steps.filter((step) => step.if === "${{ always() }}");
  assert.equal(diagnostics.length, 2);
  assert.equal(
    diagnostics[0]!.run,
    "node scripts/release-controller-diagnostics.mts native-windows",
  );
  assert.equal(diagnostics[1]!.with?.path, "${{ runner.temp }}/native-public-evidence-windows");
  assert.equal(diagnostics[1]!.with?.["retention-days"], 7);
  assert.equal(diagnostics[1]!.with?.overwrite, false);
});

void test("only the15 fixed storage destinations mint the appointed App after source admission and keep job/effect credentials separate", async () => {
  const workflow = parse(
    await readFile(new URL(".github/workflows/application-update-production.yml", root), "utf8"),
  ) as Workflow;
  const names: string[] = [];
  for (const [name, job] of Object.entries(workflow.jobs)) {
    const storage = job.steps.filter(
      (step) =>
        step.uses?.startsWith("actions/create-github-app-token@") &&
        step.with?.["private-key"]?.includes("secrets.PORTCOVE_STORAGE_APP_PRIVATE_KEY"),
    );
    if (!storage.length) {
      assert.ok(!JSON.stringify(job).includes("PORTCOVE_STORAGE_APP_TOKEN"), name);
      continue;
    }
    names.push(name);
    assert.equal(storage.length, 1, name);
    assert.equal(job.permissions?.contents, "write");
    const mint = storage[0]!;
    const classification = name === "classification_writer";
    const sourceIndex = job.steps.findIndex(
      (step) => step.id === (classification ? "probe" : "authorities"),
    );
    assert.ok(sourceIndex >= 0 && sourceIndex < job.steps.indexOf(mint));
    assert.equal(mint.with?.owner, "boburning");
    assert.equal(mint.with?.repositories, "portcove");
    assert.equal(mint.with?.["permission-contents"], "write");
    assert.equal(mint.with?.["skip-token-revoke"], undefined);
    for (const permission of Object.keys(mint.with ?? {}).filter((key) =>
      key.startsWith("permission-"),
    ))
      assert.equal(permission, "permission-contents");
    const context = (enabled: boolean, key = "new-private-key") => ({
      steps: {
        authorities: {
          outputs: {
            credential_transport: "fixed-job",
            storage_transport: enabled ? "dedicated-app" : "",
            storage_app_id: enabled ? "90001" : "",
            storage_installation_id: enabled ? "90002" : "",
          },
        },
        probe: {
          outputs: {
            eligible: "true",
            storage_app_id: enabled ? "90001" : "",
            storage_installation_id: enabled ? "90002" : "",
          },
        },
        journal: { outputs: { token: "new-storage-token", "installation-id": "90002" } },
        storage: { outputs: { token: "new-storage-token", "installation-id": "90002" } },
      },
      needs: {
        admission: {
          outputs: { publication_purpose: "application", classification_transport: "fixed-job" },
        },
        classification_protection_observation: { outputs: { eligible: "true" } },
      },
      secrets: {
        PORTCOVE_STORAGE_APP_PRIVATE_KEY: key,
        PORTCOVE_COORDINATOR_JOURNAL_APP_PRIVATE_KEY: "must-not-borrow-legacy",
      },
      github: { token: "job-token" },
      fromJSON: JSON.parse,
    });
    const evaluate = (expression: string, enabled: boolean, key?: string): unknown =>
      runInNewContext(expression.slice(3, -2), context(enabled, key));
    assert.equal(evaluate(mint.if!, true), true, name);
    assert.equal(evaluate(mint.if!, false), false, name);
    assert.equal(evaluate(mint.with["app-id"]!, true), "90001", name);
    assert.equal(evaluate(mint.with["private-key"]!, true), "new-private-key", name);
    if (!classification)
      assert.equal(
        evaluate(mint.with["private-key"]!, true, ""),
        false,
        "missing new key must not borrow the legacy App key",
      );
    const consumer = job.steps.find((step) =>
      classification
        ? step.run?.includes("persist-production-request") && step.if?.includes("'fixed-job'")
        : step.uses === "./.github/actions/release-controller-job",
    );
    assert.ok(consumer);
    const credential = classification
      ? consumer.env?.PORTCOVE_STORAGE_APP_TOKEN
      : consumer.with?.storage_token;
    assert.ok(credential, name);
    if (!classification)
      assert.ok(!JSON.stringify(consumer.env ?? {}).includes("PORTCOVE_STORAGE_"), name);
    assert.equal(evaluate(credential, true), "new-storage-token", name);
    if (!classification) assert.equal(evaluate(credential, false), "", name);
    assert.ok(
      consumer.env?.GH_TOKEN === undefined || consumer.env.GH_TOKEN === "${{ github.token }}",
    );
    assert.ok(!JSON.stringify(consumer).includes("PORTCOVE_STORAGE_APP_PRIVATE_KEY"));
  }
  assert.deepEqual(
    names.sort(),
    [
      "classification_writer",
      "coordinator",
      "independent_admission",
      "payload_signing",
      "tuf_releases",
      "tuf_preview",
      "tuf_stable",
      "tuf_snapshot",
      "tuf_timestamp",
      "release_publication",
      "site_publication",
      "catalog_definitions",
      "catalog_policy",
      "catalog_snapshot",
      "catalog_timestamp",
    ].sort(),
  );
});

void test("the dedicated storage token is bound only to the fixed worker launch step", async () => {
  const action = parse(
    await readFile(new URL(".github/actions/release-controller-job/action.yml", root), "utf8"),
  ) as { runs: { steps: Workflow["jobs"][string]["steps"] } };
  const [worker, ...siblings] = action.runs.steps;
  assert.ok(worker);
  assert.ok(worker.run?.includes("scripts/release-controller-job-bootstrap.mts"));
  assert.equal(worker.env?.PORTCOVE_STORAGE_APP_TOKEN, "${{ inputs.storage_token }}");
  assert.equal(worker.env?.PORTCOVE_STORAGE_APP_ID, "${{ inputs.storage_app_id }}");
  assert.equal(
    worker.env?.PORTCOVE_STORAGE_INSTALLATION_ID,
    "${{ inputs.storage_installation_id }}",
  );
  assert.ok(
    !/storage_(?:token|app_id|installation_id)|PORTCOVE_STORAGE_/u.test(JSON.stringify(siblings)),
  );
});
