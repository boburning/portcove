import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import {
  chmodSync,
  existsSync,
  mkdtempSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import vm from "node:vm";
import { parse } from "yaml";
import { postgresFixture, postgresServer } from "./fixtures/postgres-cluster.mts";
import {
  encodeManagedInterventionEvidence,
  readManagedInterventionEvidence,
} from "./maintenance-interventions.mts";
import {
  clockWindowCrossed,
  coreCapabilitiesMany,
  dueReasons,
  reassessmentDue,
  deferralChanges,
  holdEvidence,
  deliveryFacts,
  releasedClientFacts,
  observeReleasedClient,
  clientEnvironment,
  officialMetadataLocation,
  officialTargetsLocation,
  planReassessment,
  reassessmentTriggers,
  subjectReassessment,
  sourceFreshness,
  managedRouteObservationCoverage,
  membershipDigest,
  subjectFilterSource,
  qualificationSummary,
  publicationEntries,
  publicationFacts,
  acquireCollection,
  readTargetRoutes,
  targetSummary,
  assessmentSubject,
  readAssessmentPlatform,
  acknowledgeDigest,
  acknowledgeRequest,
  buildDigest,
  type DigestEntry,
  renderDigestMarkdown,
  buildReport,
  canonicalJson,
  capabilityResult,
  collectionSql,
  collect,
  main,
  readIssueInventory,
  readSample,
  renderHtml,
  takeIssueCredential,
  writeReport,
  issueFacts,
  type DefinitionDeliveryInspection,
  type SubjectReassessment,
  type InventoryReport,
} from "./maintenance-inventory.mts";
import { reconcileIntakeHandoffReceipts } from "./maintenance-intake-receipts.mts";
import type { UpstreamInput } from "./maintenance-upstream.mts";
import {
  backlogLifecycleReview,
  dependencyWake,
  issueReconsiderations,
  reconsiderationWakeSql,
  wakeSubject,
  targetReconsiderations,
} from "./maintenance-reconsiderations.mts";
import { targetsDigest } from "./release-content-scan.mts";
import { explicitBlockerFields } from "./roadmap-qualification.mts";
import type { HostedRequestStatus, HostedStatusAll } from "./hosted-discovery-intake.mts";
import { GitHubApiError } from "./github-operation.mts";
import { RoadmapClient, type RoadmapConfig, type RoadmapRequestScope } from "./roadmap.mts";
import { migrate, migrationTransaction, readMigrations, runSql } from "./maintenance-store.mts";
import {
  handoffOperationId,
  handoffPolicyVersion,
  handoffSubject,
  readOpenHandoffs,
  recordHandoffOperations,
} from "./maintenance-handoffs.mts";
import {
  catalog as catalogFixture,
  checkpoint,
  exception,
  keyOf,
  progress,
  scope,
} from "./fixtures/upstream-checkpoint-fixture.mts";

const report = (setup: string) => ({
  format_version: 1,
  port_id: "x",
  routes: [
    {
      route: "managed",
      install_id: null,
      features: [
        {
          feature: "setup",
          mode: setup,
          explanation: "e",
          next_step: "n",
          action: null,
          listing_action: null,
        },
      ],
    },
  ],
  observations: [],
  detail_problems: [],
});

void test("maintenance recollects a changed issue inventory once on the same read-only client", async (context) => {
  const complete = {
    repository: "boburning/portcove",
    observed_at: "2026-11-20T03:49:00.000Z",
    evidence: { total: 1 },
    issues: [{ id: "I1", number: 1, title: "Fixture", state: "OPEN" }],
    project_memberships: [
      { project_id: "P1", issue_id: "I1", isArchived: false, fieldValues: null },
    ],
  };
  const diagnostic: unknown[] = [];
  context.mock.method(console, "error", (line: string) => diagnostic.push(JSON.parse(line)));
  for (const [firstCode, secondCode] of [
    ["inventory_changed", undefined],
    ["inventory_changed", "inventory_changed"],
    ["inventory_changed", "transport_failed"],
    ["permission_denied", undefined],
    ["transport_failed", undefined],
  ] as const) {
    diagnostic.length = 0;
    let requests = 0;
    let projectReads = 0;
    let connections = 0;
    const client = {
      _projectContext: { before: true } as { before: true } | undefined,
      _completeProjectContext: { before: true } as { before: true } | undefined,
      async repositoryIssues(options: { projectMemberships?: boolean }) {
        assert.deepEqual(options, { projectMemberships: true });
        if (++requests === 1) throw new GitHubApiError(firstCode, "sensitive first-input fixture");
        assert.equal(client._projectContext, undefined);
        assert.equal(client._completeProjectContext, undefined);
        if (secondCode) throw new GitHubApiError(secondCode, "sensitive second-input fixture");
        return complete;
      },
      projectNumber: () => 1,
      async projectDetails(number: number) {
        assert.equal(number, 1);
        projectReads++;
        return { id: "P1", title: "Portcove Roadmap" };
      },
    };
    const connection = context.mock.method(
      RoadmapClient,
      "connect",
      async (_config: RoadmapConfig, scope: RoadmapRequestScope) => {
        assert.equal(scope.allowMutations, false);
        connections++;
        return client as unknown as RoadmapClient;
      },
    );
    try {
      const result = readIssueInventory({ kind: "explicit", token: "not-a-real-token" });
      if (firstCode === "inventory_changed" && !secondCode) {
        assert.deepEqual(await result, {
          repository: complete.repository,
          observed_at: complete.observed_at,
          total: 1,
          issues: complete.issues,
          memberships: complete.project_memberships,
          roadmap_project_id: "P1",
        });
        assert.equal(projectReads, 1);
      } else {
        if (firstCode === "inventory_changed") {
          await assert.rejects(result, {
            message: `Issue and Project inventory recollection failed (${secondCode}).`,
          });
        } else {
          await assert.rejects(result, { code: firstCode });
        }
        assert.equal(projectReads, 0);
      }
      assert.equal(connections, 1);
      assert.equal(requests, firstCode === "inventory_changed" ? 2 : 1);
      if (firstCode === "inventory_changed") {
        assert.deepEqual(diagnostic, [
          {
            format: 1,
            kind: "maintenance-issue-inventory-recollection",
            first: { code: firstCode },
            second: { status: "pending" },
          },
          {
            format: 1,
            kind: "maintenance-issue-inventory-recollection",
            first: { code: firstCode },
            second: secondCode ? { status: "failed", code: secondCode } : { status: "complete" },
          },
        ]);
      } else assert.deepEqual(diagnostic, []);
    } finally {
      connection.mock.restore();
    }
  }
});

void test("inventory facts hash canonically and Core reports are projected without reinterpretation", () => {
  assert.equal(
    canonicalJson({ b: 1, a: [{ d: 2, c: 3 }] }),
    canonicalJson({ a: [{ c: 3, d: 2 }], b: 1 }),
  );
  assert.equal(
    canonicalJson({ a: undefined, b: [undefined, 1] }),
    JSON.stringify({ b: [null, 1] }),
  );
  assert.deepEqual(capabilityResult({ ok: true, report: report("automatic") }), {
    state: "managed-setup.automatic",
    explanation: {
      report_format: 1,
      routes: [
        {
          route: "managed",
          features: [{ feature: "setup", mode: "automatic", explanation: "e", next_step: "n" }],
        },
      ],
      detail_problems: [],
    },
  });
  assert.equal(
    capabilityResult({ ok: false, error: { code: "not_found", message: "unknown port id" } }).state,
    "unassessed.not_found",
  );
  assert.equal(readSample().format_version, 1);
});

void test("the issue collector reads only its own named credential and removes it from the environment", async () => {
  const environment: NodeJS.ProcessEnv = {
    GH_TOKEN: "workflow-token",
    PORTCOVE_ROADMAP_GH_TOKEN: " project-token\n",
  };
  assert.deepEqual(takeIssueCredential("PORTCOVE_ROADMAP_GH_TOKEN", environment), {
    kind: "explicit",
    token: "project-token",
  });
  assert.deepEqual(environment, { GH_TOKEN: "workflow-token" }, "no child process inherits it");
  // An explicit credential never falls back to the other sources' credential.
  assert.throws(
    () => takeIssueCredential("PORTCOVE_ROADMAP_GH_TOKEN", environment),
    /Set PORTCOVE_ROADMAP_GH_TOKEN to the issue and Project read credential/u,
  );
  const empty: NodeJS.ProcessEnv = { GH_TOKEN: "workflow-token", PORTCOVE_ROADMAP_GH_TOKEN: "" };
  assert.throws(() => takeIssueCredential("PORTCOVE_ROADMAP_GH_TOKEN", empty), /Set PORTCOVE/u);
  assert.equal(Object.hasOwn(empty, "PORTCOVE_ROADMAP_GH_TOKEN"), false);
  assert.throws(() => takeIssueCredential("lower-case", {}), /must name an environment variable/u);

  const database = "PORTCOVE_MAINTENANCE_TEST_ISSUE_OPTION_URL";
  try {
    for (const argv of [
      ["collect", "--cli", "portcove", "--all", "--issues-token-env", "PROJECT_TOKEN"],
      ["report", "--output", "out", "--issues", "--issues-token-env", "PROJECT_TOKEN"],
    ]) {
      process.env[database] = "postgresql://collector@127.0.0.1:9/unused";
      await assert.rejects(
        main([argv[0]!, "--database-env", database, ...argv.slice(1)]),
        /--issues-token-env applies only to collect --issues/u,
      );
      // main consumes the URL so no child process can inherit it.
      assert.equal(Object.hasOwn(process.env, database), false);
    }
  } finally {
    delete process.env[database];
  }
});

void test("digest handoff entries name the agent route or the owner action", () => {
  const entry = (subject_key: string) => ({
    notification_key: `n:${subject_key}`,
    subject_key,
    sequence: 2,
    previous_state: "ready",
    state: "needs-attention",
    returns_to_earlier_result: false,
    recorded_at: "2026-11-29T00:00:00Z",
    handoff_condition: null,
  });
  const markdown = renderDigestMarkdown({
    format: "portcove-maintenance-digest",
    format_version: 1,
    entries: [
      entry("handoff:release-health-condition:release-health"),
      entry("handoff:hosted-intake-holds:hosted-intake"),
      entry("handoff:release-content-finding:port:2ship2harkinian"),
    ],
  });
  assert.match(markdown, /release-health-condition[^\n]*\(agent route: deliver\)/u);
  assert.match(markdown, /hosted-intake-holds[^\n]*\(owner action; dispatch disabled\)/u);
  assert.match(
    markdown,
    /release-content-finding[^\n]*confirmed false positive gets a reviewed \.github\/release-content-accounting\.json entry instead/u,
  );
  assert.match(
    markdown,
    /release-content-finding[^\n]*\(agent route: prepare — [^\n]*prepares the hold PR; a person confirms the finding before it merges\)/u,
  );
});

void test("a hosted acknowledgement never shares the run's migration admission key", () => {
  const environment = { GITHUB_RUN_ID: "42", GITHUB_SHA: "abc", GITHUB_RUN_ATTEMPT: "2" };
  assert.equal(acknowledgeRequest(environment), "github:42:acknowledge:abc:2");
  // The resource policy's default key for the same run's migrate (an inspect operation).
  assert.notEqual(acknowledgeRequest(environment), "github:42:inspect:abc");
  assert.equal(acknowledgeRequest({}), undefined);
});

void test("the hosted workflow runs daily on main with least privilege and a read-only Project credential", (context) => {
  const source = readFileSync(
    new URL("../.github/workflows/maintenance-inventory.yml", import.meta.url),
    "utf8",
  );
  type Step = {
    if?: string;
    name?: string;
    run?: string;
    uses?: string;
    env?: Record<string, string>;
    with?: Record<string, unknown>;
    "timeout-minutes"?: number;
    "continue-on-error"?: boolean;
  };
  type Job = {
    uses?: string;
    if?: string;
    permissions?: unknown;
    secrets?: Record<string, string>;
    outputs?: Record<string, string>;
    "timeout-minutes"?: number;
    steps: Step[];
  };
  const workflow = parse(source) as {
    on: {
      schedule: { cron: string }[];
      workflow_dispatch: { inputs: { purpose: { default: string; options: string[] } } };
    };
    permissions: unknown;
    concurrency: { "cancel-in-progress": boolean };
    jobs: Record<string, Job>;
  };
  assert.deepEqual(workflow.on.schedule, [{ cron: "47 4 * * *" }]);
  assert.equal(workflow.on.workflow_dispatch.inputs.purpose.default, "status");
  assert.deepEqual(workflow.on.workflow_dispatch.inputs.purpose.options, [
    "daily",
    "status",
    "collect-changed",
    "report",
    "recover",
    "verify-recovery",
    "recovery-full",
    "discover",
  ]);
  assert.equal(workflow.concurrency["cancel-in-progress"], false);
  assert.deepEqual(workflow.permissions, { contents: "read" });
  const { collect, "restore-proof": restoreProof } = workflow.jobs;
  const media = collect!.steps.find((step) => step.run?.includes("--media-image-budget-mib"))!;
  assert.match(media.if!, /needs\.due\.outputs\.daily == 'true'/u);
  assert.deepEqual(media.env, { IGDB_CREDENTIALS: "${{ secrets.PORTCOVE_IGDB_CREDENTIALS }}" });
  // The workset bound comes from the one constant the publisher also enforces.
  assert.match(media.run!, /--media-due-limit "\$limit" --media-image-budget-mib 32/u);
  assert.match(media.run!, /scheduled-game-media-bound\.mts/u);
  assert.match(media.run!, /queue\.selected > scheduledGameMediaDueLimit/u);
  assert.doesNotMatch(media.run!, /\b48\b/u);
  assert.match(media.run!, /provider-credentials-unavailable/u);
  assert.match(media.run!, /env -i [^\n]*\n\s*node scripts\/generate-catalog\.mts/u);
  const backup = collect!.steps.find(
    (step) => step.name === "Back up protected state from one production snapshot",
  )!;
  assert.match(
    backup.run!,
    /if \[\[ -f "\$baseline\/manifest\.json" \]\]; then\s+args\+=\(--input "\$baseline"\)/u,
  );
  assert.match(
    backup.run!,
    /if \(\(age > 30 \* 3600\)\); then\s+args\+=\(--recovery-envelope catchup\)/u,
  );
  assert.doesNotMatch(backup.run!, /--recovery-envelope full/u);
  const recoveryUpload = collect!.steps.find(
    (step) => step.name === "Retain the backup for independent restore proof",
  )!;
  assert.ok(collect!.steps.indexOf(media) > collect!.steps.indexOf(recoveryUpload));
  const clock = collect!.steps.find(
    (step) => step.name === "Reserve time for maintenance job output delivery",
  )!;
  const window = collect!.steps.find(
    (step) => step.name === "Admit the game media pass within the remaining job time",
  )!;
  assert.match(clock.run!, /PORTCOVE_GAME_MEDIA_LATEST_START=\$\(\(EPOCHSECONDS \+ 69 \* 60\)\)/u);
  assert.match(window.run!, /EPOCHSECONDS < PORTCOVE_GAME_MEDIA_LATEST_START/u);
  assert.match(window.run!, /deferred without attempts/u);
  const mediaTail = collect!.steps.slice(collect!.steps.indexOf(window));
  assert.ok(mediaTail.every((step) => step["timeout-minutes"]));
  assert.ok(
    69 + mediaTail.reduce((minutes, step) => minutes + step["timeout-minutes"]!, 0) <
      collect!["timeout-minutes"]!,
  );
  assert.match(media.run!, /--media-provider-checkpoint/u);
  const providerSave = collect!.steps.find(
    (step) => step.name === "Retain the provider retry clock even if proposal preparation fails",
  )!;
  assert.match(providerSave.if!, /artwork-provider-admission\.json/u);
  assert.doesNotMatch(providerSave.if!, /steps\.game-media\.(outcome|outputs)/u);
  assert.doesNotMatch(String(providerSave.with?.path), /checkpoint|active\.lock|credentials/u);
  const mediaArtifact = collect!.steps.find((step) =>
    String(step.with?.name).startsWith("maintenance-game-media-"),
  )!;
  assert.match(mediaArtifact.if!, /steps\.game-media\.outcome == 'success'/u);
  assert.doesNotMatch(
    String(mediaArtifact.with?.path),
    /credentials|maintenance-game-media-state/u,
  );
  const mediaSave = collect!.steps.find(
    (step) => step.name === "Retain the due game media checkpoint for the next schedule",
  )!;
  assert.ok(collect!.steps.indexOf(mediaSave) > collect!.steps.indexOf(mediaArtifact));
  assert.match(mediaSave.if!, /steps\.game-media-report\.outcome == 'success'/u);
  assert.deepEqual(Object.keys(workflow.jobs), [
    "due",
    "reconcile-intake-receipts",
    "collect",
    "discover",
    "deliver-digest",
    "resume-intake-audits",
    "restore-proof",
  ]);
  // Digest delivery is the only job that writes an issue comment. It holds no
  // Project or intake credential, posts only a non-empty report-backed digest,
  // reuses a comment whose content marker already exists, and acknowledges with
  // the comment URL as the executor receipt.
  const delivery = workflow.jobs["deliver-digest"]!;
  assert.deepEqual(delivery.permissions, { contents: "read", issues: "write" });
  assert.match(delivery.if!, /needs\.due\.outputs\.daily == 'true'/u);
  assert.match(delivery.if!, /needs\.collect\.outputs\.digest_entries != '0'/u);
  assert.equal(collect!.outputs?.digest_entries, "${{ steps.report.outputs.digest_entries }}");
  assert.match(
    collect!.steps.find((step) => step.name === "Render the report and digest on local PostgreSQL")!
      .run!,
    /digest_entries=\$\(jq -e '\.entries \| length'/u,
  );
  assert.doesNotMatch(JSON.stringify(delivery), /PORTCOVE_ROADMAP_TOKEN|PORTCOVE_IGDB/u);
  const download = delivery.steps.find((step) =>
    step.uses?.startsWith("actions/download-artifact"),
  )!;
  assert.equal(download.with?.name, "${{ needs.collect.outputs.report_artifact }}");
  const upload = collect!.steps.find(
    (step) => step.name === "Retain the report, digest and evidence",
  )!;
  assert.match(String(upload.with?.name), /'maintenance-report'/u);
  assert.match(
    collect!.outputs.report_artifact!,
    /steps\.report\.outcome == 'success' && inputs\.purpose != 'verify-recovery' && format\('maintenance-report-\{0\}-\{1\}', github\.run_id, github\.run_attempt\)/u,
  );
  const post = delivery.steps.find((step) => step.name === "Post the digest once")!;
  assert.match(
    post.run!,
    /node scripts\/maintenance-digest-delivery\.mts "\$DIGEST_DIR" "\$GITHUB_REPOSITORY" "\$DIGEST_ISSUE" "\$RUN_URL"/u,
  );
  assert.match(post.run!, /^receipt=\$\(jq -er \.receipt/mu);
  const acknowledge = delivery.steps.find(
    (step) => step.name === "Acknowledge the delivered notifications",
  )!;
  assert.match(acknowledge.run!, /acknowledge --digest "\$DIGEST_DIR\/digest\.json"/u);
  assert.match(acknowledge.run!, /--receipt "\$RECEIPT"/u);
  assert.equal(acknowledge.env?.RECEIPT, "${{ steps.post.outputs.receipt }}");
  assert.equal(
    acknowledge.env?.PORTCOVE_MAINTENANCE_DATABASE_URL,
    "${{ secrets.PORTCOVE_DISCOVERY_DATABASE_URL }}",
  );
  assert.match(acknowledge.run!, /if \[\[ "\$rc" == 75 \]\]; then/u);
  // Discovery collection is read-only toward GitHub, isolated on its own runner and
  // holds no Roadmap or intake credential.
  const discover = workflow.jobs.discover!;
  assert.deepEqual(discover.permissions, { contents: "read", actions: "read" });
  assert.match(
    discover.if!,
    /needs\.due\.outputs\.daily == 'true' \|\| inputs\.purpose == 'discover'/u,
  );
  assert.ok(discover["timeout-minutes"]! > 0);
  assert.doesNotMatch(
    JSON.stringify(discover),
    /PORTCOVE_ROADMAP_TOKEN|PORTCOVE_DISCOVERY_DATABASE_URL/u,
  );
  for (const step of discover.steps) assert.doesNotMatch(step.run ?? "", /secrets\./u);
  const discoveryStep = discover.steps.find((step) =>
    step.run?.includes("discovery-worker.mts collect"),
  )!;
  const seed = discover.steps.find((step) => step.run?.includes("maintenance-recovery-artifact"))!;
  // An earlier forecast cannot tell whether the seeded pass will fit later.
  assert.equal(seed.if, undefined);
  assert.ok(discover.steps.indexOf(seed) < discover.steps.indexOf(discoveryStep));
  assert.equal(discoveryStep.env!.GH_TOKEN, "${{ github.token }}");
  const previewStep = discover.steps.find((step) => step.run?.includes("--discovery-listings"))!;
  assert.match(previewStep.if!, /needs\.due\.outputs\.daily == 'true'/u);
  assert.match(previewStep.if!, /steps.discover.outcome == 'success'/u);
  assert.match(previewStep.if!, /steps.discover.outputs.listing_preview == 'true'/u);
  assert.match(
    discover.steps[0]?.run ?? "",
    /PORTCOVE_DISCOVERY_JOB_STARTED_EPOCH=\$EPOCHSECONDS/u,
  );
  assert.match(discoveryStep.run!, /PORTCOVE_DISCOVERY_JOB_STARTED_EPOCH \+ 330 \* 60/u);
  assert.match(discoveryStep.run!, /listing_preview_sha256/u);
  assert.match(discoveryStep.run!, /createHash\("sha256"\)/u);
  assert.match(previewStep.run!, /--discovery-deadline-epoch-ms/u);
  assert.match(previewStep.run!, /--discovery-released-validator true/u);
  assert.doesNotMatch(previewStep.run!, /--discovery-stage-source/u);
  assert.deepEqual(previewStep.env, { GH_TOKEN: "${{ github.token }}" });
  const previewGate = discoveryStep.run!.match(/node -e '([^']+)' >> "\$GITHUB_OUTPUT"/u)?.[1];
  assert.ok(previewGate);
  const root = mkdtempSync(path.join(os.tmpdir(), "portcove-scheduled-preview-"));
  context.after(() => rmSync(root, { recursive: true, force: true }));
  const workerOutput = path.join(root, "work", "discovery-worker");
  mkdirSync(workerOutput, { recursive: true });
  const handoff = JSON.stringify({ candidates: [{ id: "retained-candidate" }] });
  const digest = createHash("sha256").update(handoff).digest("hex");
  writeFileSync(path.join(workerOutput, "listing-preview-handoff.json"), handoff);
  const gate = (outcome: string, expectedDigest = digest) => {
    writeFileSync(
      path.join(workerOutput, "result.json"),
      JSON.stringify({ outcome, listing_preview_sha256: expectedDigest }),
    );
    return execFileSync(process.execPath, ["-e", previewGate], { cwd: root, encoding: "utf8" });
  };
  assert.equal(gate("deferred"), "");
  assert.equal(gate("failed"), "");
  assert.equal(gate("complete").trim(), "listing_preview=true");
  assert.throws(
    () => gate("complete", "0".repeat(64)),
    /Current listing preview handoff differs from the collection result/u,
  );
  const resume = workflow.jobs["resume-intake-audits"]!;
  assert.match(resume.if!, /needs\.due\.outputs\.daily == 'true'/u);
  assert.match(resume.if!, /audit_continuations != '\[\]'/u);
  assert.deepEqual(resume.permissions, { contents: "read", issues: "write", actions: "read" });
  assert.equal(
    resume.secrets?.PORTCOVE_NEON_METER_TOKEN,
    "${{ secrets.PORTCOVE_NEON_METER_TOKEN }}",
  );
  const worker = parse(
    readFileSync(
      new URL("../.github/workflows/hosted-discovery-intake.yml", import.meta.url),
      "utf8",
    ),
  ) as { jobs: { intake: Job } };
  const receiptWorker = workflow.jobs["reconcile-intake-receipts"]!;
  assert.equal(
    receiptWorker.uses,
    undefined,
    "read-only receipt job has no reusable permission floor",
  );
  assert.deepEqual(receiptWorker.permissions, { contents: "read", issues: "read" });
  assert.equal(
    receiptWorker.outputs?.receipt_outcome,
    "${{ steps.execute.outputs.receipt_outcome }}",
  );
  assert.equal(receiptWorker.secrets?.PORTCOVE_ROADMAP_TOKEN, undefined);
  assert.equal(resume.uses, "./.github/workflows/hosted-discovery-intake.yml");
  assert.deepEqual(resume.permissions, worker.jobs.intake.permissions);
  assert.doesNotMatch(JSON.stringify(receiptWorker.steps), /secrets.PORTCOVE_ROADMAP_TOKEN/u);
  assert.match(
    JSON.stringify(receiptWorker.steps),
    /"REPOSITORY_TOKEN":"\$\{\{ github.token \}\}"/u,
  );
  const jobConcurrency = (job: Job) =>
    (job as Job & { concurrency: { group: string } }).concurrency.group;
  assert.notEqual(jobConcurrency(receiptWorker), jobConcurrency(worker.jobs.intake));
  const checkout = worker.jobs.intake.steps.find((step) =>
    step.uses?.startsWith("actions/checkout@"),
  );
  assert.equal(
    checkout?.with?.ref,
    "${{ (github.event_name == 'workflow_dispatch' || github.event_name == 'schedule') && github.sha || github.event.repository.default_branch }}",
  );
  assert.equal(
    collect!.if,
    "${{ !cancelled() && github.repository == 'boburning/portcove' && github.ref == 'refs/heads/main' }}",
  );
  assert.deepEqual(collect!.permissions, { contents: "read", actions: "read", issues: "read" });
  assert.deepEqual(restoreProof!.permissions, { contents: "read" });
  for (const job of [collect!, restoreProof!]) assert.ok(job["timeout-minutes"]! > 0);
  assert.doesNotMatch(source, /set -x|set -o xtrace/u);

  // Secrets reach only step environments, never a command line or job-wide environment.
  const steps = [...collect!.steps, ...restoreProof!.steps];
  for (const step of steps) {
    assert.doesNotMatch(step.run ?? "", /secrets\./u, String(step.name ?? step.uses));
    assert.doesNotMatch(
      JSON.stringify(step.with ?? {}),
      /secrets\./u,
      String(step.name ?? step.uses),
    );
  }
  const using = (secret: string) =>
    steps
      .filter((step) =>
        Object.values(step.env ?? {}).some((value) => value.includes(`secrets.${secret}`)),
      )
      .map((step) => step.name);
  assert.deepEqual(using("PORTCOVE_ROADMAP_TOKEN"), [
    "Collect changed sources and periodically reassess all Core subjects",
  ]);
  assert.ok(using("PORTCOVE_DATABASE_URL").length > 1);
  // The secret is exposed to the store commands under their default variable name.
  assert.ok(
    steps.some((step) =>
      (step.env?.PORTCOVE_MAINTENANCE_DATABASE_URL ?? "").includes("secrets.PORTCOVE_DATABASE_URL"),
    ),
  );
  assert.equal(
    restoreProof!.steps.some((step) => step.env),
    false,
    "the restore target is local",
  );
  const collection = collect!.steps.find(
    (step) => step.name === "Collect changed sources and periodically reassess all Core subjects",
  )!;
  assert.equal(collection.env!.PORTCOVE_ROADMAP_GH_TOKEN, "${{ secrets.PORTCOVE_ROADMAP_TOKEN }}");
  assert.equal(collection.env!.GH_TOKEN, "${{ secrets.GITHUB_TOKEN }}");
  assert.equal(collection.env!.PORTCOVE_DISCOVERY_DATABASE_URL, undefined);
  assert.doesNotMatch(collection.run!, /--reconcile-intake/u);
  assert.match(collection.run!, /sources=\(--catalog-only\)/u);
  assert.match(collection.run!, /--issues --issues-token-env PORTCOVE_ROADMAP_GH_TOKEN/u);
  assert.match(
    collection.run!,
    /--artwork-health work\/maintenance-report\/cover-artwork-health\.json/u,
  );
  assert.match(
    collection.run!,
    /--media-artwork-health work\/maintenance-report\/media-artwork-health\.json/u,
  );
  const coverHealth = collect!.steps.find(
    (step) => step.name === "Verify a bounded window of accepted cover and media references",
  )!;
  assert.equal(coverHealth.if, "needs.due.outputs.daily == 'true'");
  assert.equal(coverHealth.env, undefined);
  assert.match(coverHealth.run!, /env -i PATH=/u);
  assert.match(coverHealth.run!, /maintenance-artwork-health\.mts target\/debug\/portcove/u);
  assert.match(coverHealth.run!, /media-artwork-health\.json/u);
  for (const flag of [
    "--all",
    "--release-health",
    "--release-content",
    "--publication",
    "--delivery",
    "--upstream",
    "--hosted-intake",
    "--intake-receipt-revision",
    "--targets",
    "--reassess changed",
  ])
    assert.ok(collection.run!.includes(flag), flag);
  const render = collect!.steps.find(
    (step) => step.name === "Render the report and digest on local PostgreSQL",
  )!;
  assert.equal(render.env, undefined);
  assert.match(render.run!, /--database-env PORTCOVE_MAINTENANCE_LOCAL_URL/u);

  const fence = collect!.steps.find(
    (step) => step.name === "Check that collection kept the reconciled intake fence",
  )!;
  assert.ok(collect!.steps.indexOf(fence) < collect!.steps.indexOf(media));
  // A changed queue revision is an expected, recorded deferral; any other
  // non-verified fence (failed, incomplete or missing) still fails the run.
  assert.match(fence.run ?? "", /if \[\[ "\$fence" == verified \]\]; then\s+exit 0/u);
  assert.match(
    fence.run ?? "",
    /elif \[\[ "\$fence" == deferred && "\$reason" == revision_mismatch \]\]; then/u,
  );
  assert.match(fence.run ?? "", /else\s+echo "::error title=Intake fence failed::[^"]*"\s+exit 1/u);
  assert.match(
    fence.if ?? "",
    /needs\.reconcile-intake-receipts\.outputs\.receipt_outcome == 'verified'/u,
  );
  const evidence = collect!.steps.find((step) => step.name === "Record run evidence")!;
  // Queue visibility reads only the Actions API, so a deferred store, backup or
  // report must not suppress it, and a failed read leaves explicit evidence.
  const throughput = collect!.steps.find(
    (step) => step.name === "Sample hosted Actions throughput",
  )!;
  assert.ok(collect!.steps.indexOf(throughput) < collect!.steps.indexOf(evidence));
  assert.doesNotMatch(throughput.if ?? "", /steps\.backup/u);
  assert.equal(throughput.if, "${{ !cancelled() && needs.due.outputs.daily == 'true' }}");
  assert.ok(throughput["timeout-minutes"]! * 60 > 200);
  assert.match(throughput.run!, /timeout 200 node scripts\/ci-health\.mts --throughput/u);
  assert.equal(throughput["continue-on-error"], true);
  assert.match(throughput.run!, /unavailable: \{reason: "sampling-failed"\}/u);
  assert.equal(evidence.env?.THROUGHPUT_OUTCOME, "${{ steps.throughput.outcome }}");
  assert.match(
    evidence.run!,
    /"observed" if os\.environ\["THROUGHPUT_OUTCOME"\] == "success"\s+else "unavailable" if os\.environ\["THROUGHPUT_OUTCOME"\] == "failure"\s+else "not-run"/u,
  );
  const migration = collect!.steps.find(
    (step) => step.name === "Prepare the production resource ledger",
  )!;
  assert.match(migration.run!, /if \[\[ "\$rc" == 75 \]\]; then echo 'deferred=true'/u);
  assert.equal(
    evidence.env?.MIGRATION_OUTCOME,
    "${{ steps.migrate.outputs.deferred == 'true' && 'deferred' || steps.migrate.outcome }}",
  );
  assert.match(evidence.run!, /receipt = load\(evidence_dir \/ "migrate\.json"\)/u);
  assert.match(evidence.run!, /"migration": migration/u);
  assert.equal(
    evidence.env?.INTAKE_RECEIPT_OUTCOME,
    "${{ needs.reconcile-intake-receipts.outputs.receipt_outcome }}",
  );
  assert.match(
    evidence.run ?? "",
    /"status": os\.environ\["INTAKE_RECEIPT_OUTCOME"\] or "unavailable"/u,
  );
  assert.match(
    evidence.run ?? "",
    /if reason in \("observation_failed", "observation_incomplete", "revision_mismatch"\):\s+collection\["hosted_intake_fence_reason"\] = reason/u,
  );
  const collectorSource = readFileSync(
    new URL("./maintenance-inventory.mts", import.meta.url),
    "utf8",
  );
  const emittedSources = collectorSource.match(/failed_sources: \[([\s\S]*?)^    \],/mu)?.[1];
  const retainedSources = evidence.run?.match(/source_names = \{([^}]+)\}/u)?.[1];
  assert.ok(emittedSources);
  assert.ok(retainedSources);
  const sourceNames = (text: string) =>
    (text.match(/"[a-z-]+"/gu) ?? []).sort((left, right) => left.localeCompare(right));
  assert.deepEqual(sourceNames(retainedSources), sourceNames(emittedSources));
  assert.match(
    evidence.run ?? "",
    /"failed_sources": \[name for name in failed_sources if name in source_names\]/u,
  );
  assert.match(
    evidence.run ?? "",
    /for key in \("artwork_health", "media_artwork_health"\):[\s\S]+?if coverage in \("complete", "partial", "failed"\):\s+collection\[key \+ "_coverage"\] = coverage/u,
  );
  const evidenceUpload = collect!.steps.find(
    (step) => step.name === "Retain the report, digest and evidence",
  )!;
  assert.ok(collect!.steps.indexOf(evidence) < collect!.steps.indexOf(evidenceUpload));
  assert.ok(collect!.steps.indexOf(evidenceUpload) < collect!.steps.indexOf(fence));
  assert.ok(
    collect!.steps.some((step) => step.name === "Retain the backup for independent restore proof"),
  );
  assert.ok(collect!.steps.some((step) => step.name === "Retain the report, digest and evidence"));
  const workerExecute = worker.jobs.intake.steps.find((step) =>
    step.run?.includes("node scripts/hosted-discovery-intake-runner.mts"),
  );
  assert.ok(workerExecute);
  assert.match(
    workerExecute.env!.PORTCOVE_DISCOVERY_DATABASE_URL!,
    /secrets.PORTCOVE_DISCOVERY_DATABASE_URL/u,
  );
  assert.match(workerExecute.env!.HOSTED_INTAKE_MODE!, /inputs.mode/u);
  const uploads = steps.filter((step) => step.uses?.startsWith("actions/upload-artifact@"));
  assert.equal(uploads.length, 4);
  for (const upload of uploads) assert.equal(upload.with!["retention-days"], 30);
});

void test("main definitions come from the committed bundle and never from an HTTP status", () => {
  const inspection = {
    index_sha256: "f".repeat(64),
    definitions: [
      {
        namespace: "official",
        stable_id: "example",
        revision: 1,
        definition_target: "sha256/x.json",
      },
    ],
  };
  assert.deepEqual(publicationFacts({ inspection }).facts.get("definition:official/example"), {
    main: {
      index_sha256: "f".repeat(64),
      revision: 1,
      definition_target: "sha256/x.json",
      policy_target: null,
      policy_revision: null,
      launch_revision: null,
    },
  });
  assert.throws(() => publicationFacts({ inspection: {} }), /Unsupported/u);
  assert.throws(
    () =>
      publicationFacts({
        inspection: { index_sha256: "f", definitions: [{ namespace: "../x", stable_id: "y" }] },
      }),
    /Unsupported definition identity/u,
  );
});

const verifiedDelivery = (
  definitions: { stable_id: string; revision: number; target: string }[],
): DefinitionDeliveryInspection => ({
  format_version: 1,
  metadata_base_url: "https://example.test/metadata/",
  serving: "verified",
  reason: null,
  provenance: { index_sha256: "e".repeat(64), timestamp_version: 7 },
  definitions: definitions.map((definition) => ({
    namespace: "official",
    sha256: "d".repeat(64),
    length: 10,
    ...definition,
  })),
});

const unverifiedDelivery = (
  serving: "not_served" | "incomplete" | "unreachable" | "expired",
): DefinitionDeliveryInspection => ({
  format_version: 1,
  metadata_base_url: "https://example.test/metadata/",
  serving,
  reason: "could not acquire authenticated definition repository",
  provenance: null,
  definitions: [],
});

void test("only Core-verified delivery records published definitions", () => {
  const verified = deliveryFacts(
    verifiedDelivery([{ stable_id: "example", revision: 2, target: "sha256/y.json" }]),
  );
  assert.equal(verified.gaps.length, 0);
  assert.match(verified.revision, /serving=verified;index-sha256=e{64};timestamp=7$/u);
  assert.deepEqual(verified.facts.get("definition:official/example"), {
    published: { revision: 2, target: "sha256/y.json", sha256: "d".repeat(64), length: 10 },
  });
  // Not served, unreachable and expired are the run's gap, never "not published".
  for (const serving of ["not_served", "incomplete", "unreachable", "expired"] as const) {
    const outcome = deliveryFacts(unverifiedDelivery(serving));
    assert.equal(outcome.facts.size, 0);
    assert.equal(outcome.expected, null);
    assert.deepEqual(
      outcome.gaps.map(({ subject_key, code }) => [subject_key, code]),
      [["source:definition-delivery", serving]],
    );
  }
  // A claimed verification without provenance, or facts without verification, is refused.
  assert.throws(() => deliveryFacts({ ...verifiedDelivery([]), provenance: null }), /Unsupported/u);
  assert.throws(
    () =>
      deliveryFacts({
        ...unverifiedDelivery("not_served"),
        definitions: verifiedDelivery([{ stable_id: "x", revision: 1, target: "t" }]).definitions,
      }),
    /Unsupported/u,
  );
  assert.throws(
    () =>
      deliveryFacts(
        verifiedDelivery([
          { stable_id: "x", revision: 1, target: "a" },
          { stable_id: "x", revision: 2, target: "b" },
        ]),
      ),
    /Duplicate/u,
  );
});

void test("publication and delivery preserve long Core definition identities within storage bounds", () => {
  const readBoth = (namespace: string, stable_id: string) => {
    const definition = { namespace, stable_id, revision: 1, target: "sha256/x.json" };
    const delivery = verifiedDelivery([definition]);
    delivery.definitions[0]!.namespace = namespace;
    return [
      () =>
        publicationFacts({
          inspection: {
            index_sha256: "f".repeat(64),
            definitions: [{ ...definition, definition_target: definition.target }],
          },
        }),
      () => deliveryFacts(delivery),
    ];
  };

  const roe = "doom-3-resurrection-of-evil-classic-dude-doom-3-unified-development-engine";
  assert.equal(roe.length, 74);
  const longest = "-".repeat(255);
  for (const [namespace, stableId] of [
    ["official", roe],
    ["official", longest],
    ["n".repeat(33), longest],
  ] as const)
    for (const read of readBoth(namespace, stableId)) {
      const { facts } = read();
      assert.deepEqual([...facts.keys()], [`definition:${namespace}/${stableId}`]);
    }

  for (const invalid of ["", "a".repeat(256), "a/b", "a:b", "A", "é", "x\n"])
    for (const [namespace, stableId] of [
      [invalid, roe],
      ["official", invalid],
    ] as const)
      for (const read of readBoth(namespace, stableId))
        assert.throws(read, /Unsupported definition identity/u);
  for (const read of readBoth("n".repeat(34), longest))
    assert.throws(read, /exceeds the maintenance key bound/u);
});

void test("publication entries compare main with the last verified publication by identity", () => {
  const main = (id: string, revision: number, target: string) => ({
    definition: `definition:official/${id}`,
    facts: { main: { revision, definition_target: target } },
  });
  const published = (id: string, revision: number, target: string) => ({
    definition: `definition:official/${id}`,
    facts: { published: { revision, target } },
  });
  assert.deepEqual(
    publicationEntries(
      [main("same", 1, "a"), main("newer", 2, "c"), main("unpublished", 1, "e")],
      [published("same", 1, "a"), published("newer", 1, "b"), published("withdrawn", 1, "f")],
      true,
    ).map(({ definition, comparison }) => [definition, comparison]),
    [
      ["definition:official/newer", "published-differs-from-main"],
      ["definition:official/same", "published-matches-main"],
      ["definition:official/unpublished", "never-verified-published"],
      ["definition:official/withdrawn", "published-not-on-main"],
    ],
  );
  assert.equal(
    publicationEntries([], [published("only", 1, "a")], false)[0]?.comparison,
    "main-unobserved",
  );
  const absent = (id: string) => ({
    definition: `definition:official/${id}`,
    facts: { absent: true },
  });
  assert.deepEqual(
    publicationEntries([main("pulled", 1, "a")], [absent("pulled"), absent("gone")], true).map(
      ({ definition, comparison, published: value }) => [definition, comparison, value],
    ),
    [["definition:official/pulled", "published-withdrawn", null]],
  );
});

void test("the static report escapes untrusted text and states unknown publication", () => {
  const page = renderHtml({
    format: "portcove-maintenance-inventory",
    format_version: 1,
    generated_at: "2026-11-11T00:00:00.000Z",
    generation: 1,
    scope: "declared-sample",
    publication: { status: "unknown", reason: "<b>none</b>" },
    unsupported_sources: [{ source: "issues", reason: "</script><script>alert(1)</script>" }],
    runs: [
      {
        source: "<i>x</i>",
        coverage: "complete",
        source_revision: "r",
        observed_count: 1,
        expected_count: 1,
        completed_at: "t",
      },
    ],
    subjects: [
      {
        subject_key: "port:</script>",
        state: "s",
        sequence: 1,
        verified_at: "t",
        changed_at: "t",
      },
    ],
  } satisfies InventoryReport);
  assert.equal(page.match(/<\/script>/gu)?.length, 2, "only the page's own two scripts close");
  assert.doesNotMatch(page, /<b>none<\/b>|<i>x<\/i>/u);
  assert.match(page, /unknown/u);
  // The page's own script is valid JavaScript and embeds the tested filter.
  const script = /<script>\n([\s\S]*?)<\/script>/u.exec(page)?.[1] ?? "";
  assert.ok(script.includes(subjectFilterSource));
  assert.doesNotThrow(() => new vm.Script(script));
  for (const id of ["search", "platform", "state", "changed", "attention", "shown"])
    assert.match(page, new RegExp(`id="${id}"`, "u"));
});

const server = postgresServer();

/** A format-2 scan report whose declared targets are exactly its own entries. */
function scanReport<T extends { scanned: object[]; reused_targets: object[]; unscanned: object[] }>(
  lists: T,
) {
  const targets = [...lists.scanned, ...lists.reused_targets, ...lists.unscanned] as {
    id: string;
    platform: string;
  }[];
  return {
    ...lists,
    format_version: 3,
    targets: targets.length,
    targets_sha256: targetsDigest(targets),
  };
}

/** A stub Core CLI answering from responses.json and logging its isolation paths. */
function stubCli(root: string) {
  const responses = path.join(root, "responses.json");
  const cli = path.join(root, "portcove-stub.mjs");
  writeFileSync(
    cli,
    `#!${process.execPath}
  import { createHash } from "node:crypto";
  import { readFileSync } from "node:fs";
  import { appendFileSync, mkdirSync, realpathSync, writeFileSync } from "node:fs";
  import path from "node:path";
  const args = process.argv.slice(2);
  const responses = JSON.parse(readFileSync(${JSON.stringify(responses)}, "utf8"));
  if (args.includes("inspect-proposal")) {
    const input = readFileSync(args.at(-1));
    console.log(JSON.stringify({ command: "catalog.inspect-proposal", ok: true, data: {
      format_version: 1,
      input_sha256: createHash("sha256").update(input).digest("hex"),
      input_bytes: input.length,
      ports: Object.entries(responses.observerDefinitionHashes ?? {}).map(([port_id, hash]) => ({
        port_id, observation_definition_sha256: hash,
      })),
    } }));
    process.exit(0);
  }
  const preferences = process.env.PORTCOVE_PREFERENCES;
  mkdirSync(path.join(path.dirname(preferences), "diagnostics"), { recursive: true });
  const root = path.dirname(path.dirname(preferences));
  appendFileSync(${JSON.stringify(path.join(root, "isolation.log"))}, JSON.stringify([preferences, process.env.PORTCOVE_APPLICATION_RUNTIME_LOCK, args[1], realpathSync(root) === root, path.dirname(process.env.HOME) === root]) + "\\n");
  writeFileSync(path.join(path.dirname(preferences), "diagnostics", "session-01"), "simulated");
  const reply = (envelope) => { console.log(JSON.stringify({ schema_version: 88, ...envelope })); process.exitCode = envelope.ok ? 0 : 1; };
  if (args.includes("capabilities")) {
    reply({ ok: true, data: { schema_version: 88, port_capability_schema: 1,
      platforms: ["windows-x86-64", "linux-x86-64", "macos-x86-64", "macos-aarch64"] }, error: null });
  } else if (args.includes("doctor")) {
    reply({ ok: true, data: { platform: responses.hostPlatform ?? "linux-x86-64" }, error: null });
  } else if (args.includes("inspect-targets")) {
    const ids = args.flatMap((value, index) => (args[index - 1] === "--port" ? [value] : []));
    reply({ ok: true, error: null, data: { format_version: responses.targetsFormat ?? 2, scope: "fixture", platforms: ["linux-x86-64"],
      producer: responses.producer ?? { source_revision: null, features: [], embedded_catalog_sha256: "c".repeat(64), embedded_listings_sha256: "e".repeat(64), catalog_override: false },
      ports: ids.map((id) => ({ port_id: id, presence: responses["targets:" + id] ?? "operational",
        declared_platforms: ["linux-x86-64"], acquisition_hold: null, download_restriction: null,
        targets: (responses["targets:" + id] ?? "operational") === "operational" ? [{ platform: "linux-x86-64",
          routes: [{ action: "install", offered: true, reason: null }, { action: "register_external", offered: false, reason: "route_not_offered" }],
          provider_resolution_required: false, definition_eligibility: "unknown", readiness: "unknown",
          qualification: responses["qualification:" + id] ?? { state: "unqualified", known_failure: false,
            qualified_refs: [], evidence_route: "unrecorded",
            offered_artifact: { state: "provider_resolved", route: "install" }, scopes: [], legacy_coverage: [] } }] : [] })) } });
  } else {
    const id = args.at(-1);
    const data = responses[id];
    if (typeof data === "string") reply({ ok: false, data: null, error: { code: data, message: "host failure" } });
    else if (data) reply({ ok: true, data, error: null });
    else reply({ ok: false, data: null, error: { code: "not_found", message: "unknown port id: " + id } });
  }
  `,
  );
  chmodSync(cli, 0o755);
  return { cli, responses };
}

void test("reads the producing CLI platform independently of the launcher's architecture", async (context) => {
  const root = mkdtempSync(path.join(os.tmpdir(), "portcove-producer-platform-"));
  context.after(() => rmSync(root, { recursive: true, force: true }));
  const { cli, responses } = stubCli(root);
  const supported = ["linux-x86-64", "macos-aarch64", "macos-x86-64"];
  // The simulated CLI can be native or translated independently of this runner.
  for (const hostPlatform of supported) {
    writeFileSync(responses, JSON.stringify({ hostPlatform }));
    assert.equal(await readAssessmentPlatform(cli, supported), hostPlatform);
  }
  writeFileSync(responses, JSON.stringify({ hostPlatform: "macos-arm64" }));
  await assert.rejects(
    readAssessmentPlatform(cli, supported),
    /did not identify a supported host platform/u,
  );
});

void test(
  "unsupported publication facts retain the last good facts and other source updates",
  { skip: server.skip ?? false, timeout: 120_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("store");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    const collectPublication = (id: string, publishedRevision: number) =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        publication: () =>
          Promise.resolve({
            inspection: {
              index_sha256: "f".repeat(64),
              definitions: [
                {
                  namespace: "official",
                  stable_id: id,
                  revision: 1,
                  definition_target: "sha256/a.json",
                },
              ],
            },
          }),
        delivery: () =>
          Promise.resolve(
            verifiedDelivery([
              { stable_id: "example", revision: publishedRevision, target: "sha256/a.json" },
            ]),
          ),
        environment: store.owner,
        runner: "fixture",
      });

    await collectPublication("example", 1);
    await collectPublication("bad/id", 2);
    const failed = JSON.parse(
      runSql(
        store.owner,
        `SELECT json_build_object('coverage', coverage, 'gaps', gaps)
           FROM portcove_maintenance.collection_runs WHERE source = 'definition-publication'
           ORDER BY acquisition DESC LIMIT 1;`,
      ),
    ) as { coverage: string; gaps: { subject_key: string; code: string }[] };
    assert.equal(failed.coverage, "failed");
    assert.deepEqual(
      failed.gaps.map(({ subject_key, code }) => [subject_key, code]),
      [["source:definition-publication", "unavailable"]],
    );
    const inventory = buildReport(store.owner);
    const definition = inventory.publication.definitions?.find(
      (entry) => entry.definition === "definition:official/example",
    );
    assert.ok(definition);
    assert.equal(definition.comparison, "published-differs-from-main");
    assert.deepEqual(definition.facts, {
      main: {
        index_sha256: "f".repeat(64),
        revision: 1,
        definition_target: "sha256/a.json",
        policy_target: null,
        policy_revision: null,
        launch_revision: null,
      },
    });
    assert.deepEqual(definition.published, {
      published: { revision: 2, target: "sha256/a.json", sha256: "d".repeat(64), length: 10 },
    });
  },
);

void test(
  "declared records flow through Core assessment, the store and a static report",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("store");
    migrate(store.owner);
    runSql(
      store.owner,
      `CREATE ROLE collector_login LOGIN IN ROLE portcove_maintenance_collector;
       CREATE ROLE report_login LOGIN IN ROLE portcove_maintenance_report;
       CREATE ROLE executor_login LOGIN NOINHERIT;
       GRANT portcove_maintenance_executor TO executor_login WITH INHERIT FALSE;`,
    );
    const { cli, responses } = stubCli(fixture.root);
    const sample = path.join(fixture.root, "sample.json");
    writeFileSync(
      sample,
      JSON.stringify({ format_version: 1, ports: ["2ship2harkinian", "not-a-catalog-port"] }),
    );
    const respond = (ship: string, other?: string) =>
      writeFileSync(
        responses,
        JSON.stringify({
          "2ship2harkinian": ship === "automatic" || ship === "manual" ? report(ship) : ship,
          ...(other ? { "not-a-catalog-port": other } : {}),
        }),
      );
    const collector = store.as("collector_login");
    const history = () =>
      JSON.parse(
        runSql(
          store.owner,
          `SELECT json_agg(json_build_object('subject', split_part(subject_key, '@', 1), 'sequence', sequence, 'state', state, 'returns', returns_to_earlier_result)
             ORDER BY subject_key, sequence) FROM portcove_maintenance.subject_transitions;`,
        ),
      ) as { subject: string; sequence: number; state: string; returns: boolean }[];

    respond("automatic");
    await collect({ cli, sample, environment: collector, runner: "fixture" });
    await collect({ cli, sample, environment: collector, runner: "fixture" });
    assert.deepEqual(
      history().map(({ subject, state }) => [subject, state]),
      [
        ["port:2ship2harkinian", "managed-setup.automatic"],
        ["port:not-a-catalog-port", "unassessed.not_found"],
      ],
      "an identical repeated pass converges on the same assessments without new transitions",
    );
    respond("manual");
    await collect({ cli, sample, environment: collector, runner: "fixture" });
    respond("automatic");
    await collect({ cli, sample, environment: collector, runner: "fixture" });
    assert.deepEqual(
      history()
        .filter(({ subject }) => subject === "port:2ship2harkinian")
        .map(({ state, returns }) => [state, returns]),
      [
        ["managed-setup.automatic", false],
        ["managed-setup.manual", false],
        ["managed-setup.automatic", true],
      ],
    );

    // Changes-only digest: baselines are quiet, the return to an earlier result is flagged.
    const shipSubject = assessmentSubject("2ship2harkinian", "linux-x86-64");
    const digest = buildDigest(store.as("report_login"));
    assert.deepEqual(
      digest.entries.map(({ subject_key, previous_state, state, returns_to_earlier_result }) => [
        subject_key,
        previous_state,
        state,
        returns_to_earlier_result,
      ]),
      [
        [shipSubject, "managed-setup.automatic", "managed-setup.manual", false],
        [shipSubject, "managed-setup.manual", "managed-setup.automatic", true],
      ],
    );
    assert.match(renderDigestMarkdown(digest), /returns to an earlier result/u);
    assert.throws(() => acknowledgeDigest(collector, digest, "receipt"), /permission denied/u);
    assert.throws(
      () => acknowledgeDigest(store.as("report_login"), digest, "receipt"),
      /permission denied/u,
    );
    const executor = store.as("executor_login");
    assert.throws(() => buildDigest(executor), /permission denied/u);
    const receipt = "https://github.com/boburning/portcove/issues/4129#issuecomment-1";
    assert.deepEqual(acknowledgeDigest(executor, digest, receipt), { delivered: 2 });
    assert.deepEqual(acknowledgeDigest(executor, digest, receipt), { delivered: 0 });
    assert.deepEqual(buildDigest(store.as("report_login")).entries, []);
    assert.equal(
      renderDigestMarkdown(buildDigest(store.owner)),
      "No maintenance changes since the last delivered digest.\n",
    );

    // Host failures are coverage gaps, never subject state.
    const runs = () =>
      JSON.parse(
        runSql(
          store.owner,
          `SELECT json_agg(json_build_object('source', source, 'coverage', coverage, 'observed', observed_count, 'gaps', gaps)
             ORDER BY started_at, source) FROM portcove_maintenance.collection_runs;`,
        ),
      ) as {
        source: string;
        coverage: string;
        observed: number;
        gaps: { subject_key: string; code: string }[];
      }[];
    const before = history().length;
    respond("network");
    await collect({ cli, sample, environment: collector, runner: "fixture" });
    respond("conflict", "conflict");
    await collect({ cli, sample, environment: collector, runner: "fixture" });
    respond("automatic");
    await collect({ cli, sample, environment: collector, runner: "fixture" });
    assert.equal(history().length, before, "failures and recovery create no transitions");
    assert.deepEqual(
      runs()
        .slice(-6)
        .map(({ source, coverage, observed, gaps }) => [
          source.startsWith("core-port-capabilities") ? "core" : source,
          coverage,
          observed,
          gaps.map(({ subject_key, code }) => `${subject_key}:${code}`),
        ]),
      [
        ["catalog-records", "complete", 2, []],
        ["core", "partial", 1, ["port:2ship2harkinian:network"]],
        ["catalog-records", "complete", 2, []],
        [
          "core",
          "failed",
          0,
          ["port:2ship2harkinian:conflict", "port:not-a-catalog-port:conflict"],
        ],
        ["catalog-records", "complete", 2, []],
        ["core", "complete", 2, []],
      ],
    );
    // A temporary directory reached through a symlink still yields real, isolated paths.
    const realTemporary = path.join(fixture.root, "real-tmp");
    const linkedTemporary = path.join(fixture.root, "linked-tmp");
    mkdirSync(realTemporary);
    symlinkSync(realTemporary, linkedTemporary);
    const previousTemporary = process.env.TMPDIR;
    process.env.TMPDIR = linkedTemporary;
    try {
      await collect({ cli, sample, environment: collector, runner: "fixture" });
    } finally {
      if (previousTemporary === undefined) delete process.env.TMPDIR;
      else process.env.TMPDIR = previousTemporary;
    }
    // Every CLI call ran with its own preferences, diagnostics, lock and home, all removed afterwards.
    const isolation = readFileSync(path.join(fixture.root, "isolation.log"), "utf8")
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line) as [string, string, string, boolean, boolean]);
    assert.equal(isolation.length, 8 * 4);
    assert.equal(new Set(isolation.map(([preferences]) => preferences)).size, isolation.length);
    for (const [preferences, lock, , realRoot, isolatedHome] of isolation) {
      assert.ok(
        realRoot && isolatedHome,
        `isolation root is a real path holding HOME: ${preferences}`,
      );
      assert.ok(path.isAbsolute(preferences) && path.dirname(lock) === path.dirname(preferences));
      assert.equal(
        existsSync(path.dirname(path.dirname(preferences))),
        false,
        "isolated state is removed",
      );
    }

    const reader = store.as("report_login");
    const inventory = buildReport(reader, new Date("2026-11-11T00:00:00Z"));
    assert.equal(inventory.publication.status, "unknown");
    assert.ok(inventory.unsupported_sources.some(({ source }) => source === "project"));
    assert.deepEqual(
      (inventory.runs as { source: string; coverage: string; observed_count: number }[]).map(
        ({ source, coverage, observed_count }) => [
          source.startsWith("core-port-capabilities") ? "core" : source,
          coverage,
          observed_count,
        ],
      ),
      [
        ["catalog-records", "complete", 2],
        ["core", "complete", 2],
      ],
    );
    const ship = (
      inventory.subjects as {
        port_key: string;
        explanation: { listing_only: boolean; catalog_record_present: boolean };
        observations: { input_revision: string }[];
      }[]
    ).find(({ port_key }) => port_key === "port:2ship2harkinian")!;
    assert.equal(ship.explanation.catalog_record_present, true);
    assert.equal(ship.explanation.listing_only, false);
    assert.equal(ship.observations.length, 2);
    assert.equal((ship as unknown as { latest_core_run: string }).latest_core_run, "assessed");
    assert.equal(
      (ship as unknown as { identity: { game: string } }).identity.game,
      "The Legend of Zelda: Majora's Mask",
    );
    const absent = (
      inventory.subjects as {
        port_key: string;
        explanation: { catalog_record_present: boolean };
      }[]
    ).find(({ port_key }) => port_key === "port:not-a-catalog-port")!;
    assert.equal(absent.explanation.catalog_record_present, false);
    // The universe comes from the same stored facts: the authored port is an entry, and the
    // id without a catalog record is not invented as one.
    const universe = new Map((inventory.universe ?? []).map((entry) => [entry.key, entry]));
    assert.equal(universe.get("port:2ship2harkinian")?.game, "The Legend of Zelda: Majora's Mask");
    assert.ok(!universe.has("port:not-a-catalog-port"));
    assert.match(renderHtml(inventory), /Games and implementations/u);

    const output = path.join(fixture.root, "report");
    writeReport(inventory, output);
    assert.deepEqual(
      JSON.parse(readFileSync(path.join(output, "inventory.json"), "utf8")),
      JSON.parse(JSON.stringify(inventory)),
    );
    assert.ok(existsSync(path.join(output, "index.html")));
    assert.throws(() => writeReport(inventory, output), /already exists/u);
    // A late producer of an older generation never replaces a newer accepted report.
    assert.ok(inventory.generation > 0);
    writeReport(inventory, path.join(fixture.root, "same"), output);
    assert.throws(
      () =>
        writeReport(
          { ...inventory, generation: inventory.generation - 1 },
          path.join(fixture.root, "late"),
          output,
        ),
      /reflects newer collections/u,
    );
    assert.ok(!existsSync(path.join(fixture.root, "late")));
    assert.throws(
      () => runSql(reader, "DELETE FROM portcove_maintenance.collection_runs;"),
      /permission denied/u,
      "reporting is read-only",
    );
  },
);

void test(
  "complete collection stores changes only, verifies membership and records absence",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const incremental = fixture.start("incremental");
    const direct = fixture.start("direct");
    migrate(incremental.owner);
    migrate(direct.owner);
    const { cli, responses } = stubCli(fixture.root);
    const respond = (setup: string) =>
      writeFileSync(
        responses,
        JSON.stringify({
          "2ship2harkinian": setup.startsWith(":") ? setup.slice(1) : report(setup),
        }),
      );
    const ports = ["2ship2harkinian", "not-a-catalog-port"];
    const count = (environment: NodeJS.ProcessEnv, sql: string) =>
      Number(runSql(environment, sql).trim());
    const runs = () =>
      JSON.parse(
        runSql(
          incremental.owner,
          `SELECT json_agg(json_build_object('source', split_part(source, '-', 1), 'coverage', coverage,
             'observed', observed_count, 'members', member_count,
             'rows', (SELECT count(*) FROM portcove_maintenance.observations o WHERE o.run_id = r.run_id),
             'absent', (SELECT count(*) FROM portcove_maintenance.observations o WHERE o.run_id = r.run_id
                          AND o.payload = portcove_maintenance.absent_payload())) ORDER BY started_at, source)
             FROM portcove_maintenance.collection_runs r;`,
        ),
      ) as {
        source: string;
        coverage: string;
        observed: number;
        members: number;
        rows: number;
        absent: number;
      }[];
    const all = (environment: NodeJS.ProcessEnv, universe: string[]) =>
      collect({ cli, all: true, ports: universe, environment, runner: "fixture", concurrency: 2 });

    respond("automatic");
    await all(incremental.owner, ports);
    await all(incremental.owner, ports);
    respond("manual");
    await all(incremental.owner, ports);
    respond("automatic");
    await all(incremental.owner, ports);
    respond(":network");
    await all(incremental.owner, ["2ship2harkinian"]);
    respond("automatic");
    await all(incremental.owner, ["2ship2harkinian"]);
    assert.deepEqual(
      runs().map(({ source, coverage, observed, members, rows, absent }) => [
        source,
        coverage,
        observed,
        members,
        rows,
        absent,
      ]),
      [
        // First pass: every subject is new.
        ["catalog", "complete", 2, 2, 2, 0],
        ["core", "complete", 2, 2, 2, 0],
        // Unchanged pass: nothing stored, membership still verified.
        ["catalog", "complete", 2, 2, 0, 0],
        ["core", "complete", 2, 2, 0, 0],
        // Core changes only for the changed port, in both directions.
        ["catalog", "complete", 2, 2, 0, 0],
        ["core", "complete", 2, 2, 1, 0],
        ["catalog", "complete", 2, 2, 0, 0],
        ["core", "complete", 2, 2, 1, 0],
        // A partial Core run never records absence; the complete catalog run does.
        ["catalog", "complete", 1, 1, 1, 1],
        ["core", "failed", 0, 0, 0, 0],
        // The next complete Core run records the absence.
        ["catalog", "complete", 1, 1, 0, 0],
        ["core", "complete", 1, 1, 1, 1],
      ],
    );

    // A declared membership that does not match retained observations is refused.
    assert.throws(
      () =>
        runSql(
          incremental.owner,
          `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at)
             VALUES ('forged', 'catalog-records', 'fixture', now());
           UPDATE portcove_maintenance.collection_runs SET coverage = 'complete', completed_at = clock_timestamp(),
             source_revision = 'r', expected_count = 2, member_count = 2, member_digest = '${"0".repeat(64)}'
             WHERE run_id = 'forged';`,
        ),
      /membership differs from its retained observations/u,
    );
    assert.throws(
      () =>
        runSql(
          incremental.owner,
          `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at) VALUES
             ('first', 'parallel', 'fixture', now()), ('second', 'parallel', 'fixture', now());`,
        ),
      /already has a collection run in progress/u,
    );

    // The verified issue and Project inventory joins canonical work to ports.
    let shipState = "OPEN";
    const issues = () =>
      Promise.resolve({
        repository: "boburning/portcove",
        observed_at: "2026-11-11T00:00:00Z",
        total: 2,
        issues: [
          {
            id: "I1",
            number: 59,
            title: "Ship",
            state: shipState,
            body: "<!-- portcove-catalog-id: 2ship2harkinian -->",
          },
          { id: "I2", number: 2, title: "Other", state: "OPEN", body: "" },
        ],
        memberships: [
          {
            project_id: "P1",
            issue_id: "I1",
            isArchived: false,
            fieldValues: { nodes: [{ name: "Ready", field: { name: "Status" } }] },
          },
        ],
      });
    const withIssues = () =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        issues,
        environment: incremental.owner,
        runner: "fixture",
      });
    await withIssues();
    await withIssues();
    shipState = "CLOSED";
    await withIssues();
    assert.deepEqual(
      runs()
        .filter(({ source }) => source === "issues")
        .map(({ coverage, members, rows }) => [coverage, members, rows]),
      [
        ["complete", 2, 2],
        ["complete", 2, 0],
        ["complete", 2, 1],
      ],
    );
    const withWork = buildReport(incremental.owner);
    assert.ok(
      !withWork.unsupported_sources.some(
        ({ source }) => source === "issues" || source === "project",
      ),
    );
    assert.equal(withWork.scope, "complete-authored-catalog");
    const shipWork = (
      withWork.subjects as {
        port_key: string;
        work: {
          number: number;
          state: string;
          canonical: boolean;
          project: { fields: Record<string, string> }[];
        }[];
      }[]
    ).find(({ port_key }) => port_key === "port:2ship2harkinian")!.work;
    assert.deepEqual(
      shipWork.map(({ number, state, canonical, project }) => [
        number,
        state,
        canonical,
        project[0]?.fields.Status,
      ]),
      [[59, "CLOSED", true, "Ready"]],
    );
    assert.match(renderHtml(withWork), /#59 \(canonical\) CLOSED · Ready/u);
    const catalogEntry = withWork.universe?.find(({ key }) => key === "port:2ship2harkinian");
    assert.equal(catalogEntry?.original_game_id, "the-legend-of-zelda-majoras-mask");
    assert.deepEqual(catalogEntry?.relations, [{ type: "canonical-work", key: "issue:59" }]);

    // Full and incremental assessment agree on identical final inputs.
    await all(direct.owner, ["2ship2harkinian"]);
    const current = (environment: NodeJS.ProcessEnv) =>
      runSql(
        environment,
        // The whole applicable assessment agrees, not only its result.
        `SELECT json_agg(json_build_object('subject', c.subject_key, 'result', c.result_digest,
             'state', a.state, 'policy', a.policy_version, 'input', a.input_digest) ORDER BY c.subject_key)
           FROM portcove_maintenance.subject_current c
           JOIN portcove_maintenance.assessments a ON a.assessment_id = c.applicable_assessment_id
          WHERE c.subject_key LIKE 'port:2ship2harkinian@%';`,
      ).trim();
    assert.equal(current(incremental.owner), current(direct.owner));
    assert.equal(
      count(direct.owner, "SELECT count(*) FROM portcove_maintenance.subject_transitions;"),
      1,
    );
  },
);

void test(
  "each host platform keeps its own assessment history, gaps and latest run",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("platforms");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    const ports = ["2ship2harkinian", "not-a-catalog-port"];
    const on = (platform: string, ship: unknown) => {
      writeFileSync(responses, JSON.stringify({ "2ship2harkinian": ship, hostPlatform: platform }));
      return collect({
        cli,
        all: true,
        ports,
        environment: store.owner,
        runner: "fixture",
        releaseHealth: async () => ({
          revision: "hosted-health:shared-by-port",
          report: {
            format_version: 1,
            authority:
              "upstream-monitoring-only; no acquisition, artifact, lineage or publication authority",
            inventory: {
              total_ports: 2,
              fresh_complete_port_ids: ["2ship2harkinian"],
              fresh_partial_port_ids: [],
              stale_port_ids: ["not-a-catalog-port"],
              unmonitored_port_ids: [],
            },
            known_conditions: [],
          },
        }),
      });
    };
    // Identical Core results on alternating hosts: no spurious transitions or notifications.
    await on("linux-x86-64", report("automatic"));
    await on("windows-x86-64", report("automatic"));
    await on("linux-x86-64", report("automatic"));
    assert.equal(
      runSql(store.owner, "SELECT count(*) FROM portcove_maintenance.subject_transitions;").trim(),
      "4",
      "one baseline per port and platform",
    );
    assert.equal(
      runSql(store.owner, "SELECT count(*) FROM portcove_maintenance.notifications;").trim(),
      "0",
    );
    // The latest Core run (Windows, partial) is not the alphabetically first source.
    await on("windows-x86-64", "network");
    const inventory = buildReport(store.owner);
    const status = (inventory.subjects as { subject_key: string; latest_core_run: string }[]).map(
      ({ subject_key, latest_core_run }) => [subject_key, latest_core_run],
    );
    assert.deepEqual(status, [
      ["port:2ship2harkinian@linux-x86-64", "assessed"],
      ["port:2ship2harkinian@windows-x86-64", "gap"],
      ["port:not-a-catalog-port@linux-x86-64", "assessed"],
      ["port:not-a-catalog-port@windows-x86-64", "assessed"],
    ]);
    const [shipLinux, shipWindows, otherLinux, otherWindows] = inventory.subjects as {
      identity: unknown;
      release_health: unknown;
      latest_health_gap: string | null;
      removed: boolean | null;
    }[];
    assert.deepEqual(shipLinux!.identity, shipWindows!.identity);
    assert.ok(shipLinux!.release_health);
    assert.deepEqual(shipLinux!.release_health, shipWindows!.release_health);
    assert.equal(shipLinux!.latest_health_gap, null);
    assert.equal(shipWindows!.latest_health_gap, null);
    assert.equal(otherLinux!.release_health, null);
    assert.equal(otherWindows!.release_health, null);
    assert.equal(otherLinux!.latest_health_gap, "stale");
    assert.equal(otherWindows!.latest_health_gap, otherLinux!.latest_health_gap);
    assert.equal(otherLinux!.removed, otherWindows!.removed);
  },
);

void test(
  "release health records coverage, quiet recurrence and needs-attention conditions",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("health");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    const health =
      (occurrences: number, stale: string[] = []) =>
      () =>
        Promise.resolve({
          revision: `upstream-health-run:${occurrences}`,
          report: {
            format_version: 1,
            authority:
              "upstream-monitoring-only; no acquisition, artifact, lineage or publication authority",
            inventory: {
              total_ports: 1 + stale.length,
              fresh_complete_port_ids: ["2ship2harkinian"],
              fresh_partial_port_ids: [],
              stale_port_ids: stale,
              unmonitored_port_ids: [],
            },
            known_conditions: [
              {
                key: "k1",
                classification: "unclassified-or-actionable",
                accounted_for: false,
                port_id: "2ship2harkinian",
                operation: "observe-availability",
                rule: "provider-redirect",
                occurrences,
              },
            ],
          },
        });
    const collectWith = (releaseHealth: ReturnType<typeof health>) =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        releaseHealth,
        environment: store.owner,
        runner: "fixture",
      });
    await collectWith(health(1));
    await collectWith(health(2));
    await collectWith(health(3, ["mdk-sdl-nemo22"]));
    const healthRuns = JSON.parse(
      runSql(
        store.owner,
        `SELECT json_agg(json_build_object('coverage', coverage, 'expected', expected_count, 'observed', observed_count,
           'rows', (SELECT count(*) FROM portcove_maintenance.observations o WHERE o.run_id = r.run_id),
           'gaps', jsonb_array_length(gaps)) ORDER BY started_at)
           FROM portcove_maintenance.collection_runs r WHERE source = 'release-health';`,
      ),
    ) as { coverage: string; expected: number; observed: number; rows: number; gaps: number }[];
    assert.deepEqual(
      healthRuns.map(({ coverage, expected, observed, rows, gaps }) => [
        coverage,
        expected,
        observed,
        rows,
        gaps,
      ]),
      [
        ["complete", 1, 1, 1, 0],
        // A routine recurrence is the same fact: nothing stored.
        ["complete", 1, 1, 0, 0],
        // A stale port is a gap and makes the run partial.
        ["partial", 2, 1, 0, 1],
      ],
    );
    await collect({
      cli,
      all: true,
      ports: ["2ship2harkinian"],
      publication: () =>
        Promise.resolve({
          inspection: {
            index_sha256: "f".repeat(64),
            definitions: [
              {
                namespace: "official",
                stable_id: "example",
                revision: 1,
                definition_target: "sha256/a.json",
              },
            ],
          },
        }),
      delivery: () =>
        Promise.resolve(
          verifiedDelivery([{ stable_id: "example", revision: 1, target: "sha256/a.json" }]),
        ),
      environment: store.owner,
      runner: "fixture",
    });
    const inventory = buildReport(store.owner);
    assert.ok(!inventory.unsupported_sources.some(({ source }) => source === "release-health"));
    assert.ok(
      !inventory.unsupported_sources.some(({ source }) => source === "definition-publication"),
    );
    assert.ok(
      !inventory.unsupported_sources.some(({ source }) => source === "definition-delivery"),
    );
    assert.equal(inventory.publication.status, "observed");
    assert.equal(inventory.publication.serving?.status, "verified");
    assert.deepEqual(
      inventory.publication.definitions?.map(({ comparison }) => comparison),
      ["published-matches-main"],
    );
    // Not served (HTTP 404 behind the client) and an outage erase no verified publication.
    for (const serving of ["not_served", "unreachable"] as const) {
      const outcome = await collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        delivery: () => Promise.resolve(unverifiedDelivery(serving)),
        environment: store.owner,
        runner: "fixture",
      });
      assert.deepEqual(outcome.delivery, { serving, published: 0 });
      const afterOutage = buildReport(store.owner);
      // A typed "not served" read observes the location; an outage does not.
      const deliveryAge = afterOutage.freshness?.find(
        ({ source }) => source === "definition-delivery",
      );
      const latestDelivery = runSql(
        store.owner,
        `SELECT completed_at FROM portcove_maintenance.collection_runs
          WHERE run_id = portcove_maintenance.latest_run('definition-delivery');`,
      ).trim();
      if (serving === "not_served")
        assert.equal(Date.parse(deliveryAge!.observed_at!), Date.parse(latestDelivery));
      else assert.ok(Date.parse(deliveryAge!.observed_at!) < Date.parse(latestDelivery));
      assert.equal(afterOutage.publication.serving?.status, serving);
      assert.equal(
        afterOutage.publication.serving?.last_verified_at,
        inventory.publication.serving?.last_verified_at,
      );
      assert.deepEqual(
        afterOutage.publication.definitions?.map(({ comparison, published }) => [
          comparison,
          published,
        ]),
        [
          [
            "published-matches-main",
            {
              published: {
                revision: 1,
                target: "sha256/a.json",
                sha256: "d".repeat(64),
                length: 10,
              },
            },
          ],
        ],
      );
      assert.match(
        runSql(
          store.owner,
          `SELECT coverage || ':' || (gaps -> 0 ->> 'code') FROM portcove_maintenance.collection_runs
            WHERE run_id = portcove_maintenance.latest_run('definition-delivery');`,
        ),
        new RegExp(`failed:${serving}`, "u"),
      );
    }
    assert.match(
      renderHtml(buildReport(store.owner)),
      /Latest read: <span class="unknown">unreachable/u,
    );
    // A newer main revision is visible as different from what was last verified.
    await collect({
      cli,
      all: true,
      ports: ["2ship2harkinian"],
      publication: () =>
        Promise.resolve({
          inspection: {
            index_sha256: "f".repeat(64),
            definitions: [
              {
                namespace: "official",
                stable_id: "example",
                revision: 2,
                definition_target: "sha256/b.json",
              },
            ],
          },
        }),
      environment: store.owner,
      runner: "fixture",
    });
    assert.deepEqual(
      buildReport(store.owner).publication.definitions?.map(({ comparison }) => comparison),
      ["published-differs-from-main"],
    );
    // A verified read that no longer indexes a definition withdraws it.
    await collect({
      cli,
      all: true,
      ports: ["2ship2harkinian"],
      delivery: () => Promise.resolve(verifiedDelivery([])),
      environment: store.owner,
      runner: "fixture",
    });
    const withdrawn = buildReport(store.owner);
    // The withdrawal stays visible; it is never relabelled as never published.
    assert.deepEqual(
      withdrawn.publication.definitions?.map(({ comparison }) => comparison),
      ["published-withdrawn"],
    );
    assert.equal(withdrawn.publication.serving?.status, "verified");
    assert.match(renderHtml(inventory), /provider-redirect \(observe-availability\)/u);

    // A failed health read keeps the previous read's per-port gap and says it failed.
    await collectWith(() =>
      Promise.resolve({
        revision: "upstream-health-run:4",
        report: {
          format_version: 1,
          authority:
            "upstream-monitoring-only; no acquisition, artifact, lineage or publication authority",
          inventory: {
            total_ports: 1,
            fresh_complete_port_ids: [],
            fresh_partial_port_ids: [],
            stale_port_ids: ["2ship2harkinian"],
            unmonitored_port_ids: [],
          },
          known_conditions: [],
        },
      }),
    );
    await collectWith(() => Promise.reject(new Error("artifact download refused")));
    const afterHealthFailure = buildReport(store.owner);
    // A failed read is an attempt, never a refresh of the last good read.
    const healthAge = afterHealthFailure.freshness?.find(
      ({ source }) => source === "release-health",
    );
    assert.ok(healthAge?.attempted_at && healthAge.last_good_at);
    assert.ok(Date.parse(healthAge.attempted_at) > Date.parse(healthAge.last_good_at));
    assert.match(renderHtml(afterHealthFailure), /Data age: the oldest last good source read/u);
    const shipHealth = (
      afterHealthFailure.subjects as { port_key: string; latest_health_gap: string | null }[]
    ).find(({ port_key }) => port_key === "port:2ship2harkinian");
    assert.equal(shipHealth?.latest_health_gap, "stale");
    assert.match(
      renderHtml(afterHealthFailure),
      /latest read failed: unavailable; previous read: stale/u,
    );
    await collectWith(health(5));
    const resumedHealth = (
      buildReport(store.owner).subjects as { port_key: string; latest_health_gap: string | null }[]
    ).find(({ port_key }) => port_key === "port:2ship2harkinian");
    assert.equal(resumedHealth?.latest_health_gap, null, "the latest complete run has no port gap");

    // A failed publication-bundle inspection is a failed run; the last facts stay current.
    const bundleFailure = await collect({
      cli,
      all: true,
      ports: ["2ship2harkinian"],
      publication: () => Promise.reject(new Error("bundle export failed")),
      environment: store.owner,
      runner: "fixture",
    });
    assert.deepEqual(bundleFailure.failed_sources, ["definition-publication"]);
    assert.match(
      buildReport(store.owner).publication.reason,
      /definition:official\/example: published-withdrawn \(main revision 2/u,
    );
    assert.equal(
      runSql(
        store.owner,
        `SELECT coverage || ':' || (gaps -> 0 ->> 'subject_key') FROM portcove_maintenance.collection_runs
          WHERE run_id = portcove_maintenance.latest_run('definition-publication');`,
      ).trim(),
      "failed:source:definition-publication",
    );
  },
);

void test(
  "release-health handoffs follow freshly assessed ports across fleet coverage gaps",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("health-handoffs");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    const observe = (complete: string[], stale: string[], redirects: string[]) =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        environment: store.owner,
        runner: "fixture",
        releaseHealth: () =>
          Promise.resolve({
            revision: "upstream-health-run:fixture",
            report: {
              format_version: 1,
              authority: "upstream-monitoring-only",
              inventory: {
                total_ports: complete.length + stale.length,
                fresh_complete_port_ids: complete,
                fresh_partial_port_ids: [],
                stale_port_ids: stale,
                unmonitored_port_ids: [],
              },
              known_conditions: redirects.map((port_id) => ({
                key: port_id,
                port_id,
                provider: "github",
                rule: "provider-redirect",
                accounted_for: false,
                classification: "unclassified-or-actionable",
              })),
            },
          }),
      });
    const handoffs = () =>
      runSql(
        store.owner,
        `SELECT c.subject_key || '=' || a.state || ':' || c.sequence
         FROM portcove_maintenance.subject_current c
         JOIN portcove_maintenance.assessments a USING (assessment_id)
        WHERE starts_with(c.subject_key, 'handoff:release-health-relocation:')
        ORDER BY c.subject_key`,
      )
        .trim()
        .split("\n");
    const prefix = "handoff:release-health-relocation:port:";
    await observe(["alpha"], ["beta"], ["alpha"]);
    assert.deepEqual(handoffs(), [prefix + "alpha=needs-attention:1"]);
    await observe(["beta"], ["alpha"], ["beta"]);
    await observe(["beta"], ["alpha"], []);
    const expected = [prefix + "alpha=needs-attention:1", prefix + "beta=clear:2"];
    assert.deepEqual(handoffs(), expected);
    await observe([], ["alpha", "beta"], []);
    await observe(["beta"], ["alpha"], []);
    assert.deepEqual(handoffs(), expected);
  },
);

void test(
  "release content shows findings from partial runs and opens handoffs only after complete runs",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("content");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    // Synthetic scan records only: no real package, file or game data.
    const scanned = (id: string, tag: string, signals: unknown[] = []) => ({
      key: `r2|github|up/${id}|${tag}|${id}.zip|10`,
      id,
      platform: "linux-x86-64",
      repository: `up/${id}`,
      tag,
      asset: `${id}-${tag}.zip`,
      sha256: "a".repeat(64),
      entries: 2,
      heads_unread: 0,
      heads_truncated: false,
      rules: 2,
      signals,
      signal_count: signals.length,
    });
    const signal = {
      path: "data/header.bin",
      kind: "cartridge-header",
      reason: "synthetic cartridge header",
    };
    const flagged = scanned("2ship2harkinian", "v1", [signal]);
    let run = 0;
    const scan =
      (options: { ship?: "new" | "reused" | "deferred" | "held"; other?: "done" | "deferred" }) =>
      () => {
        const ship = options.ship ?? "new";
        const other = options.other ?? "done";
        return Promise.resolve({
          revision: `release-content-scan-run:${++run}-1@${"c".repeat(40)}#sha256:${"d".repeat(64)}`,
          report: scanReport({
            scanned: [
              ...(ship === "new" ? [flagged] : []),
              ...(other === "done" ? [scanned("mdk-sdl-nemo22", "v3")] : []),
            ],
            reused: ship === "reused" ? 1 : 0,
            reused_targets:
              ship === "reused"
                ? [
                    {
                      id: "2ship2harkinian",
                      platform: "linux-x86-64",
                      key: flagged.key,
                      tag: flagged.tag,
                      asset: flagged.asset,
                      sha256: flagged.sha256,
                    },
                  ]
                : [],
            findings: ship === "new" || ship === "reused" ? [flagged] : [],
            unscanned: [
              ...(ship === "deferred"
                ? [
                    {
                      id: "2ship2harkinian",
                      platform: "linux-x86-64",
                      provider: "github",
                      code: "asset-budget",
                      reason: "asset or byte budget reached; scanned in a later run",
                    },
                  ]
                : []),
              ...(other === "deferred"
                ? [
                    {
                      id: "mdk-sdl-nemo22",
                      platform: "linux-x86-64",
                      provider: "github",
                      code: "time-budget",
                      reason: "time budget reached; scanned in a later run",
                    },
                  ]
                : []),
            ],
          }),
        });
      };
    const collectWith = (releaseContent: () => Promise<{ revision: string; report: unknown }>) =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        releaseContent,
        environment: store.owner,
        runner: "fixture",
      });
    const contentRuns = () =>
      (
        JSON.parse(
          runSql(
            store.owner,
            `SELECT json_agg(json_build_object('coverage', coverage, 'expected', expected_count,
               'rows', (SELECT count(*) FROM portcove_maintenance.observations o WHERE o.run_id = r.run_id),
               'gaps', jsonb_array_length(gaps)) ORDER BY started_at)
               FROM portcove_maintenance.collection_runs r WHERE source = 'release-content';`,
          ),
        ) as { coverage: string; expected: number; rows: number; gaps: number }[]
      ).map(({ coverage, expected, rows, gaps }) => [coverage, expected, rows, gaps]);
    const handoffStates = () =>
      runSql(
        store.owner,
        `SELECT coalesce(string_agg(t.subject_key || '=' || t.state, ',' ORDER BY t.sequence), '')
           FROM portcove_maintenance.subject_transitions t
          WHERE starts_with(t.subject_key, 'handoff:release-content-finding:');`,
      ).trim();
    const ship = (inventory: InventoryReport) =>
      (inventory.subjects as Record<string, unknown>[]).find(
        ({ port_key }) => port_key === "port:2ship2harkinian",
      )!;
    const finding =
      "release content: linux-x86-64 v1 2ship2harkinian-v1.zip (data/header.bin: synthetic cartridge header)";

    // A flagged release on a fully scanned port is a stored fact even while
    // another port's targets keep the run partial; no handoff is recorded yet.
    await collectWith(scan({ other: "deferred" }));
    let inventory = buildReport(store.owner);
    assert.ok(!inventory.unsupported_sources.some(({ source }) => source === "release-content"));
    assert.deepEqual(
      (ship(inventory).release_content as { findings: { asset: string; sha256: string }[] })
        .findings,
      [
        {
          platform: "linux-x86-64",
          repository: "up/2ship2harkinian",
          tag: "v1",
          asset: "2ship2harkinian-v1.zip",
          sha256: "a".repeat(64),
          rules: 2,
          signals: [signal],
          signal_count: 1,
        },
      ],
    );
    let html = renderHtml(inventory);
    assert.ok(html.includes(finding), "the finding is under Needs attention");
    assert.match(html, /<h2>Release content findings<\/h2>/u);
    assert.match(
      html,
      /<td>port:2ship2harkinian<br>2Ship2Harkinian<\/td><td>linux-x86-64: up\/2ship2harkinian v1<br><code>2ship2harkinian-v1\.zip<\/code><br>sha256 <code>a{64}<\/code> · rules 2<\/td><td><code>data\/header\.bin<\/code>: synthetic cartridge header \(cartridge-header\)<\/td><td>stored fact<\/td>/u,
    );
    assert.equal(handoffStates(), "", "a partial run records no handoff");

    // The same package reused from the checkpoint is the same fact: nothing stored.
    await collectWith(scan({ ship: "reused", other: "deferred" }));
    // A deferred port keeps its stored finding; a finding is never cleared by a partial run.
    await collectWith(scan({ ship: "deferred", other: "deferred" }));
    assert.ok(renderHtml(buildReport(store.owner)).includes(finding));
    // A complete run opens the routine handoff, named in the report and digest.
    await collectWith(scan({ ship: "reused" }));
    assert.deepEqual(contentRuns(), [
      ["partial", 2, 1, 1],
      ["partial", 2, 0, 1],
      ["partial", 2, 0, 2],
      ["complete", 2, 1, 0],
    ]);
    assert.equal(
      handoffStates(),
      "handoff:release-content-finding:port:2ship2harkinian=needs-attention",
    );
    inventory = buildReport(store.owner);
    assert.deepEqual(
      inventory.handoffs?.map(({ kind, source_subject, registry }) => [
        kind,
        source_subject,
        registry?.authority,
      ]),
      [["release-content-finding", "port:2ship2harkinian", "routine"]],
    );
    html = renderHtml(inventory);
    assert.match(html, /release-content-finding: A person confirms the flagged files/u);
    assert.match(
      renderDigestMarkdown(buildDigest(store.owner)),
      /`handoff:release-content-finding:port:2ship2harkinian`: none → needs-attention; next action: A person confirms/u,
    );

    // A failed read keeps the stored finding visible and names the failure.
    const failed = await collectWith(() => Promise.reject(new Error("artifact expired")));
    assert.deepEqual(failed.failed_sources, ["release-content"]);
    html = renderHtml(buildReport(store.owner));
    assert.ok(html.includes(finding));
    assert.match(html, /Latest read failed: unavailable; earlier facts stay current\./u);

    // A held listing leaves the scan targets: the next complete run records its
    // absence and clears the handoff.
    await collectWith(scan({ ship: "held" }));
    assert.equal(
      handoffStates(),
      "handoff:release-content-finding:port:2ship2harkinian=needs-attention,handoff:release-content-finding:port:2ship2harkinian=clear",
    );
    inventory = buildReport(store.owner);
    assert.equal(ship(inventory).release_content, null);
    html = renderHtml(inventory);
    assert.ok(!html.includes(finding));
    assert.match(html, /No flagged release packages\./u);
  },
);

void test(
  "a reviewed accounting dismisses a finding: shown as accounted, no attention, its handoff cleared",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("content-accounted");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    // Synthetic scan records only: no real package, file or game data.
    const signal = { path: "test.gba", kind: "rom-or-disc-image", reason: "synthetic test ROM" };
    const record = {
      key: "r2|github|up/ship|v1|ship.zip|10",
      id: "2ship2harkinian",
      platform: "linux-x86-64",
      repository: "up/ship",
      tag: "v1",
      asset: "ship.zip",
      sha256: "b".repeat(64),
      entries: 1,
      heads_unread: 0,
      heads_truncated: false,
      rules: 2,
      signals: [signal],
      signal_count: 1,
    };
    const accounted = {
      reason: "Synthetic homebrew test ROM shipped by upstream, reviewed as original code.",
      evidence: "https://github.com/boburning/portcove/issues/9",
    };
    let run = 0;
    const scanWith = (accounting?: typeof accounted) =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        releaseContent: () =>
          Promise.resolve({
            revision: `release-content-scan-run:${++run}-1@${"c".repeat(40)}#sha256:${"d".repeat(64)}`,
            report: scanReport({
              scanned: [record],
              reused: 0,
              reused_targets: [],
              findings: [accounting ? { ...record, accounted: accounting } : record],
              unscanned: [],
              accounting_unmatched: [],
            }),
          }),
        environment: store.owner,
        runner: "fixture",
      });
    const handoffStates = () =>
      runSql(
        store.owner,
        `SELECT coalesce(string_agg(t.state, ',' ORDER BY t.sequence), '')
           FROM portcove_maintenance.subject_transitions t
          WHERE t.subject_key = 'handoff:release-content-finding:port:2ship2harkinian';`,
      ).trim();
    const attention = "release content: linux-x86-64 v1 ship.zip (test.gba: synthetic test ROM)";
    await scanWith();
    assert.equal(handoffStates(), "needs-attention");
    assert.ok(renderHtml(buildReport(store.owner)).includes(attention));
    // The reviewed entry lands: the open handoff clears on the next complete run.
    await scanWith(accounted);
    assert.equal(handoffStates(), "needs-attention,clear");
    const inventory = buildReport(store.owner);
    assert.deepEqual(inventory.handoffs, []);
    const html = renderHtml(inventory);
    assert.ok(!html.includes(attention), "an accounted finding is not attention");
    assert.ok(
      html.includes(
        `accounted (${accounted.reason}, <a href="${accounted.evidence}">${accounted.evidence}</a>)`,
      ),
    );
    // Accounted from the first complete run: no handoff is ever opened.
    const fresh = fixture.start("content-accounted-fresh");
    migrate(fresh.owner);
    await collect({
      cli,
      all: true,
      ports: ["2ship2harkinian"],
      releaseContent: () =>
        Promise.resolve({
          revision: `release-content-scan-run:9-1@${"c".repeat(40)}#sha256:${"d".repeat(64)}`,
          report: scanReport({
            scanned: [record],
            reused: 0,
            reused_targets: [],
            findings: [{ ...record, accounted }],
            unscanned: [],
            accounting_unmatched: [],
          }),
        }),
      environment: fresh.owner,
      runner: "fixture",
    });
    assert.equal(
      runSql(
        fresh.owner,
        "SELECT count(*) FROM portcove_maintenance.subject_transitions WHERE starts_with(subject_key, 'handoff:');",
      ).trim(),
      "0",
    );
  },
);

void test(
  "packages the scan could not inspect are shown and open the release-content handoff",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("content-unscannable");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    const target = (platform: string, code: string) => ({
      id: "2ship2harkinian",
      platform,
      provider: "github",
      code,
      reason: `synthetic ${code}`,
    });
    await collect({
      cli,
      all: true,
      ports: ["2ship2harkinian"],
      releaseContent: () =>
        Promise.resolve({
          revision: `release-content-scan-run:1-1@${"c".repeat(40)}#sha256:${"d".repeat(64)}`,
          report: scanReport({
            scanned: [],
            reused: 0,
            reused_targets: [],
            findings: [],
            unscanned: [
              target("linux-x86-64", "digest-mismatch"),
              target("windows-x86-64", "no-single-asset"),
            ],
          }),
        }),
      environment: store.owner,
      runner: "fixture",
    });
    const inventory = buildReport(store.owner);
    assert.deepEqual(
      inventory.handoffs?.map(({ kind, condition }) => [kind, condition]),
      [
        [
          "release-content-finding",
          { findings: [], unscannable: [{ platform: "linux-x86-64", code: "digest-mismatch" }] },
        ],
      ],
    );
    const html = renderHtml(inventory);
    assert.ok(html.includes("release content not scannable: linux-x86-64 digest-mismatch"));
    assert.ok(!html.includes("release content not scannable: windows-x86-64"));
    assert.match(html, /<h3>Not scannable<\/h3>/u);
    assert.match(
      html,
      /<td>linux-x86-64<\/td><td><code>digest-mismatch<\/code><\/td><td><span class="unknown">needs attention: a package exists that the scan could not inspect<\/span><\/td><td>release-content-finding: A person downloads and inspects by hand the package the scan could not read \(digest-mismatch\)/u,
    );
    assert.match(
      html,
      /<td>windows-x86-64<\/td><td><code>no-single-asset<\/code><\/td><td>coverage note: no package to scan<\/td><td><\/td>/u,
    );
  },
);

void test(
  "a finding on a port with deferred targets is visible from the latest scan's gap",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("content-gap");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    const signal = { path: "game.iso", kind: "rom-or-disc-image", reason: "disc image" };
    await collect({
      cli,
      all: true,
      ports: ["2ship2harkinian"],
      releaseContent: () =>
        Promise.resolve({
          revision: `release-content-scan-run:1-1@${"c".repeat(40)}#sha256:${"d".repeat(64)}`,
          report: scanReport({
            scanned: [
              {
                key: "k",
                id: "2ship2harkinian",
                platform: "linux-x86-64",
                repository: "up/ship",
                tag: "v2",
                asset: "ship-linux.zip",
                sha256: "e".repeat(64),
                entries: 1,
                heads_unread: 0,
                heads_truncated: false,
                rules: 2,
                signals: [signal],
                signal_count: 1,
              },
            ],
            reused: 0,
            reused_targets: [],
            findings: [
              {
                key: "k",
                id: "2ship2harkinian",
                platform: "linux-x86-64",
                repository: "up/ship",
                tag: "v2",
                asset: "ship-linux.zip",
                sha256: "e".repeat(64),
                entries: 1,
                heads_unread: 0,
                heads_truncated: false,
                rules: 2,
                signals: [signal],
                signal_count: 1,
              },
            ],
            unscanned: [
              {
                id: "2ship2harkinian",
                platform: "windows-x86-64",
                provider: "github",
                code: "scan-failed",
                reason: "asset could not be scanned",
              },
            ],
          }),
        }),
      environment: store.owner,
      runner: "fixture",
    });
    const inventory = buildReport(store.owner);
    const subject = (inventory.subjects as Record<string, unknown>[])[0]!;
    assert.equal(subject.release_content, null, "no stored fact while a target is deferred");
    assert.equal((subject.latest_content_gap as { code: string }).code, "release-content-deferred");
    const html = renderHtml(inventory);
    assert.ok(
      html.includes("release content: linux-x86-64 v2 ship-linux.zip (game.iso: disc image)"),
    );
    assert.match(html, /latest scan; not every target of the listing scanned yet/u);
  },
);

void test(
  "published maintenance report reads retained pending-to-eligible history once per candidate",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("managed-eligibility");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    const port = "2ship2harkinian";
    const source = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim();
    const currentCatalog = execFileSync(
      "git",
      ["show", `${source}:crates/portcove-core/catalog/catalog.json`],
      { maxBuffer: 16 * 1024 * 1024 },
    );
    writeFileSync(
      responses,
      JSON.stringify({
        [port]: report("automatic"),
        producer: {
          source_revision: source,
          features: [],
          embedded_catalog_sha256: createHash("sha256").update(currentCatalog).digest("hex"),
          embedded_listings_sha256: "e".repeat(64),
          catalog_override: false,
        },
        observerDefinitionHashes: { [port]: "d".repeat(64) },
      }),
    );
    const published_at = new Date(Date.now() - 86_400_000).toISOString();
    const previous = progress("owner/alpha", [port]);
    const checkpointRevision = (run: number) =>
      `upstream-observer-run:${run}-1@${source}#sha256:${"f".repeat(64)}`;
    let run = 0;
    const observe = (eligible: boolean) => {
      const candidate = { id: 100, tag: "v2", published_at };
      return collect({
        cli,
        all: true,
        ports: [port],
        targets: true,
        upstream: () =>
          Promise.resolve({
            revision: checkpointRevision(++run),
            config_sha256: scope,
            checkpoint: checkpoint({
              [keyOf("owner/alpha")]: {
                ...previous,
                last_complete_policies: [
                  {
                    ...previous.last_complete_policies[0],
                    projections: [
                      {
                        platform: "linux-x86-64",
                        channel: "stable",
                        channel_candidate: candidate,
                        latest_eligible: eligible
                          ? { release_id: candidate.id, release: { version: candidate.tag } }
                          : null,
                        hold_reasons: eligible ? [] : ["missing-digest"],
                      },
                    ],
                  },
                ],
              },
            }),
            catalog: {
              ports: [{ id: port, channels: ["stable"], release: { repository: "owner/alpha" } }],
            },
          }),
        environment: store.owner,
        runner: "fixture",
      });
    };
    await observe(false);
    const inventory = buildReport(store.owner);
    assert.equal(inventory.managed_intervention_evidence, undefined);
    const routeCoverage = inventory.managed_route_observation_coverage;
    assert.equal(routeCoverage?.offered_managed_platforms, 1);
    assert.equal(routeCoverage.platforms_with_candidate_observed, 1);
    assert.equal(routeCoverage.observer_membership_verified, true);
    const [observed] = routeCoverage.routes ?? [];
    assert.ok(observed?.evidence === "exact-observation");
    assert.equal(observed.port_key, `port:${port}`);
    assert.equal(observed.platform, "linux-x86-64");
    const [observedPending] = observed.candidates;
    assert.ok(observedPending);
    assert.equal(observedPending.state, "pending");
    assert.equal(observedPending.channel, "stable");
    assert.match(
      renderHtml(inventory),
      /recorded candidates that match the current definition for 1 of 1 offered release-following port and platform pairs/u,
    );
    const pending = inventory.managed_release_eligibility;
    assert.equal(pending?.distinct_candidates, 1);
    assert.equal(pending.pending_candidates, 1);
    assert.equal(pending.observed_pending_candidates, 1);
    assert.equal(pending.observed_pending_to_eligible_candidates, 0);
    const candidate_key = createHash("sha256")
      .update(
        JSON.stringify([port, "github", previous.repository_id, 100, "linux-x86-64", "stable"]),
      )
      .digest("hex");
    const { bytes, sha256: inputDigest } = encodeManagedInterventionEvidence([
      {
        candidate_key,
        port_key: `port:${port}`,
        platform: "linux-x86-64",
        channel: "stable",
        observer_revision: checkpointRevision(1),
        definition_sha256: "d".repeat(64),
        client_sha256: "e".repeat(64),
        review_ref: "https://github.com/boburning/portcove/issues/246#issuecomment-8",
        start: published_at,
        end: inventory.generated_at,
        coverage: "complete",
        actions: [],
      },
    ]);
    const reviewedReport = buildReport(
      store.owner,
      new Date(inventory.generated_at),
      readManagedInterventionEvidence(bytes, inputDigest),
    );
    const [reportedSequence] = reviewedReport.managed_intervention_evidence?.sequences ?? [];
    assert.ok(reportedSequence && "matched_observation_states" in reportedSequence);
    assert.deepEqual(reportedSequence.matched_observation_states, ["pending"]);
    assert.equal(reportedSequence.state, "zero-reported");
    assert.equal(reviewedReport.managed_intervention_evidence?.distinct_reported_actions, 0);
    assert.equal(reviewedReport.managed_intervention_evidence?.verified_human_interventions, null);
    assert.deepEqual(reviewedReport.managed_release_eligibility, pending);
    await observe(true);
    const eligibleReport = buildReport(store.owner);
    const eligible = eligibleReport.managed_release_eligibility;
    const [observedEligible] = eligibleReport.managed_route_observation_coverage?.routes ?? [];
    assert.ok(observedEligible?.evidence === "exact-observation");
    assert.deepEqual(observedEligible.candidates, [{ ...observedPending, state: "eligible" }]);
    assert.equal(eligible?.distinct_candidates, 1);
    assert.equal(eligible.eligible_candidates, 1);
    assert.equal(eligible.pending_candidates, 0);
    assert.equal(eligible.observed_pending_candidates, 1);
    assert.equal(eligible.observed_pending_to_eligible_candidates, 1);
    assert.equal(eligible.publication_to_recorded_eligibility_ms?.samples, 1);
    await observe(true);
    const repeated = buildReport(store.owner).managed_release_eligibility;
    assert.equal(repeated?.first_recorded_evidence_at, eligible.first_recorded_evidence_at);
    assert.equal(repeated.observed_pending_to_eligible_candidates, 1);
    assert.deepEqual(
      repeated.publication_to_recorded_eligibility_ms,
      eligible.publication_to_recorded_eligibility_ms,
    );
    const differentCatalog = JSON.parse(readFileSync(responses, "utf8")) as {
      producer: { embedded_catalog_sha256: string };
    };
    differentCatalog.producer.embedded_catalog_sha256 = "0".repeat(64);
    writeFileSync(responses, JSON.stringify(differentCatalog));
    await observe(true);
    const unbound = buildReport(store.owner).managed_route_observation_coverage;
    assert.equal(unbound?.offered_following_platforms, null);
    assert.equal(unbound?.platforms_with_candidate_observed, null);
    assert.equal(unbound?.routes, null);
  },
);

void test(
  "upstream observations record coverage, quiet recurrence, attention and failed reads",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("upstream");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    // The observer maps its own catalog: the assessed port shares a source key with "alpha".
    const observerCatalog = {
      ports: [
        { id: "2ship2harkinian", channels: ["stable"], release: { repository: "owner/alpha" } },
        catalogFixture.ports[2]!,
      ],
    };
    const observed = (sources: Record<string, unknown>, run: number) => () =>
      Promise.resolve({
        revision: `upstream-observer-run:${run}`,
        config_sha256: scope,
        checkpoint: checkpoint(sources, 9),
        catalog: observerCatalog,
      });
    const collectWith = (upstream: () => Promise<UpstreamInput>) =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        upstream,
        environment: store.owner,
        runner: "fixture",
      });
    const complete = (overrides = {}) => ({
      [keyOf("owner/alpha")]: progress("owner/alpha", ["2ship2harkinian"], overrides),
      [keyOf("owner/gamma")]: progress("owner/gamma", ["gamma"]),
    });
    await collectWith(observed(complete(), 1));
    // Only per-observation clocks and progress moved: nothing is stored.
    await collectWith(
      observed(
        complete({
          attempted_sequence: 9,
          freshness_observed_at: "2026-11-10T16:00:00.000Z",
          next_due_at: "2026-11-10T22:00:00.000Z",
        }),
        2,
      ),
    );
    // An exception is a changed fact; a never-completed source is a gap.
    await collectWith(
      observed(
        {
          [keyOf("owner/alpha")]: progress("owner/alpha", ["2ship2harkinian"], {
            exception_key: exception,
            exception_rule: "repository-unavailable",
          }),
          [keyOf("owner/gamma")]: progress("owner/gamma", [], {
            completed_scope_sha256: null,
            last_complete_facts_sha256: null,
          }),
        },
        3,
      ),
    );
    // A reset scope is a per-port gap; the stored exception facts stay current.
    await collectWith(
      observed(
        complete({
          completed_scope_sha256: null,
          exception_key: exception,
          exception_rule: "repository-unavailable",
        }),
        4,
      ),
    );
    // A failed read observes nothing; the prior facts stay current.
    await collectWith(() => Promise.reject(new Error("artifact download refused")));
    const runs = JSON.parse(
      runSql(
        store.owner,
        `SELECT json_agg(json_build_object('coverage', coverage, 'expected', expected_count, 'observed', observed_count,
           'rows', (SELECT count(*) FROM portcove_maintenance.observations o WHERE o.run_id = r.run_id),
           'gaps', (SELECT coalesce(json_agg(g ->> 'code'), '[]') FROM jsonb_array_elements(gaps) g)) ORDER BY started_at)
           FROM portcove_maintenance.collection_runs r WHERE source = 'upstream-observations';`,
      ),
    ) as {
      coverage: string;
      expected: number | null;
      observed: number;
      rows: number;
      gaps: string[];
    }[];
    assert.deepEqual(
      runs.map(({ coverage, expected, observed: count, rows, gaps }) => [
        coverage,
        expected,
        count,
        rows,
        gaps,
      ]),
      [
        ["complete", 2, 2, 2, []],
        ["complete", 2, 2, 0, []],
        ["partial", 2, 1, 1, ["unobserved"]],
        ["partial", 2, 1, 0, ["scope-changed"]],
        ["failed", null, 0, 0, ["unavailable"]],
      ],
    );
    const inventory = buildReport(store.owner);
    assert.ok(
      !inventory.unsupported_sources.some(({ source }) => source === "upstream-observations"),
    );
    const subject = inventory.subjects[0] as {
      upstream: { sources: { exception_rule: string }[] } | null;
      latest_upstream_gap: { code: string } | null;
    };
    assert.equal(subject.upstream?.sources[0]?.exception_rule, "repository-unavailable");
    // Per-port gaps come from the latest run that did not fail.
    assert.equal(subject.latest_upstream_gap?.code, "scope-changed");
    const page = renderHtml(inventory);
    assert.match(page, /upstream observer exception: repository-unavailable \(owner\/alpha\)/u);
    assert.match(
      page,
      /owner\/alpha: facts ffffffffffff, last change [^;"]+; latest attempt failed: unavailable; previous checkpoint: scope-changed/u,
    );
    // The failed attempt stays in the source table with its own source-level gap.
    assert.match(page, /source:upstream-observer-checkpoint: unavailable/u);
  },
);

void test(
  "hosted intake records requests, quiet recurrence, attention, gaps and failed reads",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("hosted");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    const hold = {
      http_status: 404,
      resume:
        "Use owner process dispatch when the exact repository ID and primary evidence are accessible.",
    };
    const slot = (issue: number | null, overrides = {}) => ({
      candidate_index: 0,
      port_key: "example-game",
      repository_id: 7,
      upstream: "https://github.com/owner/example-game",
      delivery_status: issue ? "delivered" : "prepared",
      linked_issue: issue,
      existing: false,
      hold: null,
      ...overrides,
    });
    // Each request exactly as the executor's status() reports it, clocks included.
    const request = (id: number, observed: string, overrides = {}): HostedRequestStatus => ({
      request_comment: id,
      receipt_comment: id + 1,
      reconciles: null,
      body_request_comment: id,
      status: "complete",
      candidates: 1,
      delivered: 1,
      existing: 0,
      held: 0,
      pending: 0,
      full_doctor_required: false,
      doctor: null,
      last_error: null,
      observed_at: observed,
      slots: [slot(id === 10 ? 1 : null)],
      withdrawn: false,
      superseded_by: [],
      ...overrides,
    });
    const requests = (observed: string) => [
      request(10, observed),
      request(20, observed, {
        status: "blocked",
        delivered: 0,
        pending: 1,
        reconciles: 5,
        last_error: { code: "operation_failed", message: `stopped at ${observed}` },
      }),
      request(30, observed, {
        status: "blocked",
        withdrawn: true,
        delivered: 0,
        pending: 1,
        last_error: { code: "operation_failed", message: "withdrawn by the owner" },
      }),
      request(40, observed, {
        status: "complete_with_holds",
        delivered: 0,
        held: 1,
        pending: 1,
        slots: [slot(null, { hold })],
      }),
    ];
    const queue = (comments: number) => ({
      node_id: "I177",
      comments,
      updated_at: `2026-11-11T0${comments}:00:00Z`,
      comments_sha256: String(comments).repeat(64).slice(0, 64),
    });
    const issues = () =>
      Promise.resolve({
        repository: "boburning/portcove",
        observed_at: "2026-11-11T00:00:00Z",
        total: 1,
        issues: [{ id: "I1", number: 1, title: "Example", state: "OPEN", body: "" }],
        memberships: [
          {
            project_id: "P1",
            issue_id: "I1",
            isArchived: false,
            fieldValues: { nodes: [{ name: "Ready", field: { name: "Status" } }] },
          },
        ],
      });
    const collectWith = (hostedIntake: () => Promise<HostedStatusAll>) =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        issues,
        hostedIntake,
        environment: store.owner,
        runner: "fixture",
      });
    await collectWith(() =>
      Promise.resolve({ queue: queue(1), requests: requests("2026-11-10T00:00:00Z") }),
    );
    // Only receipt clocks, messages and the queue revision moved: nothing is stored.
    await collectWith(() =>
      Promise.resolve({ queue: queue(2), requests: requests("2026-11-11T00:00:00Z") }),
    );
    // A new request is a fact; a request the executor cannot validate is a gap.
    await collectWith(() =>
      Promise.resolve({
        queue: queue(3),
        requests: [
          ...requests("2026-11-11T00:00:00Z").filter(
            ({ request_comment }) => request_comment !== 20,
          ),
          {
            request_comment: 20,
            withdrawn: false,
            superseded_by: [],
            error: { code: "operation_failed", message: "Retained delivery state is incomplete" },
          },
          request(50, "2026-11-11T00:00:00Z", { status: "submitted", receipt_comment: null }),
        ],
      }),
    );
    // Drift and unavailable reads observe nothing; the prior facts stay current.
    await collectWith(() =>
      Promise.reject(new GitHubApiError("inventory_changed", "Hosted request queue changed")),
    );
    await collectWith(() => Promise.reject(new Error("credential unavailable")));
    const runs = JSON.parse(
      runSql(
        store.owner,
        `SELECT json_agg(json_build_object('coverage', coverage, 'expected', expected_count, 'observed', observed_count,
           'revision', source_revision,
           'rows', (SELECT count(*) FROM portcove_maintenance.observations o WHERE o.run_id = r.run_id),
           'gaps', (SELECT coalesce(json_agg(g ->> 'subject_key' || ':' || (g ->> 'code')), '[]') FROM jsonb_array_elements(gaps) g)) ORDER BY started_at)
           FROM portcove_maintenance.collection_runs r WHERE source = 'hosted-intake';`,
      ),
    ) as {
      coverage: string;
      expected: number | null;
      observed: number;
      revision: string;
      rows: number;
      gaps: string[];
    }[];
    assert.deepEqual(
      runs.map(({ coverage, expected, observed, rows, gaps }) => [
        coverage,
        expected,
        observed,
        rows,
        gaps,
      ]),
      [
        ["complete", 4, 4, 4, []],
        ["complete", 4, 4, 0, []],
        ["partial", 5, 4, 1, ["intake:20:invalid-receipt"]],
        ["failed", null, 0, 0, ["source:hosted-intake-queue:inventory-changed"]],
        ["failed", null, 0, 0, ["source:hosted-intake-queue:unavailable"]],
      ],
    );
    assert.equal(
      runs[0]!.revision,
      `hosted-intake:I177:1@2026-11-11T01:00:00Z#sha256:${"1".repeat(64)}`,
    );
    const inventory = buildReport(store.owner);
    assert.ok(!inventory.unsupported_sources.some(({ source }) => source === "hosted-intake"));
    assert.deepEqual(
      inventory.hosted_intake?.map(({ subject_key, issues: work }) => [subject_key, work]),
      [
        ["intake:10", [{ number: 1, state: "OPEN", status: "Ready" }]],
        ["intake:20", []],
        ["intake:30", []],
        ["intake:40", []],
        ["intake:50", []],
      ],
      "a failed read and an invalid request keep the last known facts",
    );
    // Per-request gaps come from the latest run that did not fail.
    assert.deepEqual(
      inventory.hosted_intake?.map(({ subject_key, latest_gap }) => [subject_key, latest_gap]),
      [
        ["intake:10", null],
        ["intake:20", "invalid-receipt"],
        ["intake:30", null],
        ["intake:40", null],
        ["intake:50", null],
      ],
    );
    const page = renderHtml(inventory);
    assert.match(page, /latest attempt failed: unavailable; previous read: invalid-receipt/u);
    assert.doesNotMatch(page, /latest read: /u);
    assert.match(
      page,
      /hosted intake blocked: operation_failed \(receipt comment 21; reconciles request 5\)/u,
    );
    assert.match(page, /hosted intake held candidates \(receipt comment 41\): Use owner process/u);
    assert.doesNotMatch(page, /receipt comment 31/u, "a withdrawn request is never attention");
    assert.match(page, /#1 OPEN · Ready/u);
    assert.match(page, /source:hosted-intake-queue: unavailable/u);
  },
);

void test(
  "handoffs plan once, stay quiet, clear and abandon only after complete runs, and refuse stale fences",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("handoffs");
    migrate(store.owner);
    runSql(
      store.owner,
      `CREATE ROLE collector_login LOGIN IN ROLE portcove_maintenance_collector;
       CREATE ROLE report_login LOGIN IN ROLE portcove_maintenance_report;
       CREATE ROLE executor_login LOGIN IN ROLE portcove_maintenance_executor;`,
    );
    const collector = store.as("collector_login");
    const executor = store.as("executor_login");
    const reader = store.as("report_login");
    const { cli, responses } = stubCli(fixture.root);
    const respond = (ship: unknown) =>
      writeFileSync(responses, JSON.stringify({ "2ship2harkinian": ship }));
    const slot = (overrides = {}) => ({
      candidate_index: 0,
      port_key: "example-game",
      repository_id: 7,
      upstream: "https://github.com/owner/example-game",
      delivery_status: "prepared",
      linked_issue: null,
      existing: false,
      hold: null,
      ...overrides,
    });
    const request = (id: number, overrides = {}): HostedRequestStatus => ({
      request_comment: id,
      receipt_comment: id + 1,
      reconciles: null,
      body_request_comment: id,
      status: "complete",
      candidates: 1,
      delivered: 1,
      existing: 0,
      held: 0,
      pending: 0,
      full_doctor_required: false,
      doctor: null,
      last_error: null,
      observed_at: "2026-11-11T00:00:00Z",
      slots: [slot()],
      withdrawn: false,
      superseded_by: [],
      ...overrides,
    });
    const blocked = (id: number) =>
      request(id, {
        status: "blocked",
        delivered: 0,
        pending: 1,
        last_error: { code: "operation_failed", message: "stopped" },
      });
    const held = (id: number, resume: string) =>
      request(id, {
        status: "complete_with_holds",
        delivered: 0,
        held: 1,
        slots: [slot({ hold: { http_status: 404, resume } })],
      });
    let comments = 0;
    const queue = () => ({
      node_id: "I177",
      comments: ++comments,
      updated_at: "2026-11-11T00:00:00Z",
      comments_sha256: "c".repeat(64),
    });
    const collectWith = (
      requests: HostedRequestStatus[] | Error,
      platform = "linux-x86-64",
      intakeReceiptRevision?: string,
    ) => {
      const previous = JSON.parse(readFileSync(responses, "utf8")) as Record<string, unknown>;
      writeFileSync(responses, JSON.stringify({ ...previous, hostPlatform: platform }));
      return collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        hostedIntake: () =>
          requests instanceof Error
            ? Promise.reject(requests)
            : Promise.resolve({ queue: queue(), requests }),
        intakeReceiptRevision,
        environment: collector,
        runner: "fixture",
      });
    };
    const states = () =>
      JSON.parse(
        runSql(
          store.owner,
          `SELECT coalesce(json_agg(json_build_object('subject', t.subject_key, 'sequence', t.sequence, 'state', t.state,
             'returns', t.returns_to_earlier_result) ORDER BY t.subject_key COLLATE "C", t.sequence), '[]')
             FROM portcove_maintenance.subject_transitions t WHERE starts_with(t.subject_key, 'handoff:');`,
        ),
      ) as { subject: string; sequence: number; state: string; returns: boolean }[];
    const operations = () =>
      JSON.parse(
        runSql(
          store.owner,
          `SELECT coalesce(json_agg(json_build_object('id', operation_id, 'kind', kind, 'state', state, 'fence', fence_sequence,
             'revision', revision, 'executor', executor, 'receipt', receipt_reference, 'receipt_sha256', receipt_sha256)
             ORDER BY operation_id COLLATE "C"), '[]') FROM portcove_maintenance.operations;`,
        ),
      ) as {
        id: string;
        kind: string;
        state: string;
        fence: number;
        revision: number;
        executor: string;
        receipt: string | null;
        receipt_sha256: string | null;
      }[];
    const rowCounts = () =>
      runSql(
        store.owner,
        `SELECT (SELECT count(*) FROM portcove_maintenance.assessments) || '/' ||
                (SELECT count(*) FROM portcove_maintenance.subject_transitions) || '/' ||
                (SELECT count(*) FROM portcove_maintenance.notifications) || '/' ||
                (SELECT count(*) FROM portcove_maintenance.operations);`,
      ).trim();
    const blockedKey = "handoff:hosted-intake-blocked:intake:20";
    const heldKey = "handoff:hosted-intake-holds:intake:40";
    // A handoff plan's identity names its fence and the assessment recorded at that fence.
    const plan = (
      kind: "hosted-intake-blocked" | "hosted-intake-holds",
      request: number,
      fence: number,
    ) =>
      handoffOperationId(
        kind,
        `intake:${request}`,
        fence,
        Number(
          runSql(
            store.owner,
            `SELECT assessment_id FROM portcove_maintenance.subject_transitions
              WHERE subject_key = 'handoff:${kind}:intake:${request}' AND sequence = ${fence};`,
          ).trim(),
        ),
      );

    // A handoff appears: one needs-attention transition and notification; one planned operation.
    respond(report("automatic"));
    await collectWith([request(10), blocked(20), held(40, "first resume")]);
    assert.deepEqual(
      states().map(({ subject, sequence, state }) => [subject, sequence, state]),
      [
        [blockedKey, 1, "needs-attention"],
        [heldKey, 1, "needs-attention"],
      ],
      "a request that never needed attention gets no handoff row",
    );
    assert.throws(() => recordHandoffOperations(reader), /permission denied/u);
    assert.throws(() => recordHandoffOperations(collector), /permission denied/u);
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 0, planned: 2, open: 2 });
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 0, planned: 0, open: 2 });
    assert.deepEqual(
      operations().map(({ id, kind, state, fence, revision, executor: name, receipt }) => [
        id,
        kind,
        state,
        fence,
        revision,
        name,
        receipt,
      ]),
      [
        [
          plan("hosted-intake-blocked", 20, 1),
          "handoff.hosted-intake-blocked",
          "planned",
          1,
          1,
          "hosted-discovery-intake.yml",
          null,
        ],
        [
          plan("hosted-intake-holds", 40, 1),
          "handoff.hosted-intake-holds",
          "planned",
          1,
          1,
          "hosted-discovery-intake.yml",
          null,
        ],
      ],
    );

    // An unchanged rerun records nothing new, and a replayed record plans nothing.
    const settled = rowCounts();
    await collectWith([request(10), blocked(20), held(40, "first resume")]);
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 0, planned: 0, open: 2 });
    assert.equal(rowCounts(), settled);

    // Partial and failed runs never clear, even when the condition looks resolved.
    await collectWith([
      request(10),
      request(20),
      {
        request_comment: 40,
        withdrawn: false,
        superseded_by: [],
        error: { code: "operation_failed", message: "incomplete" },
      },
    ]);
    await collectWith(new Error("credential unavailable"));
    assert.equal(states().length, 2, "a partial or failed run neither clears nor records");
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 0, planned: 0, open: 2 });

    // A complete run without the condition clears it, and the stale plan is abandoned.
    await collectWith([request(10), request(20), held(40, "first resume")]);
    assert.deepEqual(
      states()
        .filter(({ subject }) => subject === blockedKey)
        .map(({ sequence, state }) => [sequence, state]),
      [
        [1, "needs-attention"],
        [2, "clear"],
      ],
    );
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 1, planned: 0, open: 1 });
    const abandoned = operations().find(({ id }) => id === plan("hosted-intake-blocked", 20, 1))!;
    assert.deepEqual(
      [abandoned.state, abandoned.revision, abandoned.receipt, abandoned.receipt_sha256],
      ["abandoned", 2, null, null],
    );

    // A changed condition supersedes the earlier plan; a return is flagged as one.
    await collectWith([request(10), blocked(20), held(40, "second resume")]);
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 1, planned: 2, open: 2 });
    assert.deepEqual(
      states()
        .filter(({ sequence }) => sequence > 1)
        .map(({ subject, sequence, state, returns }) => [subject, sequence, state, returns]),
      [
        [blockedKey, 2, "clear", false],
        [blockedKey, 3, "needs-attention", true],
        [heldKey, 2, "needs-attention", false],
      ],
    );
    assert.deepEqual(
      operations().map(({ id, state, fence }) => [id, state, fence]),
      [
        [plan("hosted-intake-blocked", 20, 1), "abandoned", 1],
        [plan("hosted-intake-blocked", 20, 3), "planned", 3],
        [plan("hosted-intake-holds", 40, 1), "abandoned", 1],
        [plan("hosted-intake-holds", 40, 2), "planned", 2],
      ],
    );

    // A restored or stale worker cannot plan at an earlier fence or revive a superseded plan.
    assert.throws(
      () =>
        runSql(
          executor,
          `INSERT INTO portcove_maintenance.operations (operation_id, kind, subject_key, fence_sequence, executor, created_at, updated_at)
             VALUES ('handoff.hosted-intake-holds.intake:40.1x', 'handoff.hosted-intake-holds', '${heldKey}', 1,
                     'hosted-discovery-intake.yml', now(), now());`,
        ),
      /stale maintenance state/u,
    );
    assert.throws(
      () =>
        runSql(
          executor,
          `UPDATE portcove_maintenance.operations SET state = 'planned', revision = revision + 1
             WHERE operation_id = '${plan("hosted-intake-holds", 40, 1)}';`,
        ),
      /cannot move from abandoned to planned/u,
    );

    // Core owns its assessment: a Core change is a reported transition, never a handoff.
    const steady = [request(10), blocked(20), held(40, "second resume")];
    respond(report("manual"));
    await collectWith(steady);
    respond(report("automatic"));
    await collectWith(steady, "windows-x86-64");
    assert.equal(
      runSql(
        store.owner,
        `SELECT state FROM portcove_maintenance.subject_transitions
           WHERE subject_key = 'port:2ship2harkinian@linux-x86-64' ORDER BY sequence DESC LIMIT 1;`,
      ).trim(),
      "managed-setup.manual",
    );
    assert.ok(
      states().every(({ subject }) => /^handoff:hosted-intake-(blocked|holds):/u.test(subject)),
      "Core transitions create no handoff",
    );

    // A kind no longer in the registry (here, an older store's row) clears only on a
    // complete handoff source run.
    const retiredKey = "handoff:retired-kind:port:2ship2harkinian@linux-x86-64";
    runSql(
      store.owner,
      `INSERT INTO portcove_maintenance.assessments (subject_key, policy_version, input_digest, state, result_digest, explanation, assessed_at)
         VALUES ('${retiredKey}', 'maintenance-handoffs/0', '${"1".repeat(64)}', 'needs-attention', '${"2".repeat(64)}',
                 '{"handoff": "retired-kind"}', now());
       INSERT INTO portcove_maintenance.subject_transitions (subject_key, sequence, assessment_id)
         SELECT subject_key, 1, assessment_id FROM portcove_maintenance.assessments WHERE subject_key = '${retiredKey}';`,
    );
    await collectWith(new Error("credential unavailable"));
    assert.deepEqual(
      states()
        .filter(({ subject }) => subject === retiredKey)
        .map(({ state }) => state),
      ["needs-attention"],
    );
    await collectWith(steady);
    assert.deepEqual(
      states()
        .filter(({ subject }) => subject === retiredKey)
        .map(({ state }) => state),
      ["needs-attention", "clear"],
    );

    const inventory = buildReport(reader);
    assert.ok(
      !(inventory.subjects as { subject_key: string }[]).some(({ subject_key }) =>
        subject_key.startsWith("handoff:"),
      ),
      "handoffs are not inventory subjects",
    );
    assert.deepEqual(
      inventory.handoffs?.map(({ subject_key, operation }) => [
        subject_key,
        operation?.operation_id ?? null,
      ]),
      [
        [blockedKey, plan("hosted-intake-blocked", 20, 3)],
        [heldKey, plan("hosted-intake-holds", 40, 2)],
      ],
    );
    const page = renderHtml(inventory);
    assert.match(page, /<th>Next action<\/th>/u);
    assert.match(
      page,
      /gh workflow run hosted-discovery-intake\.yml --ref main -f mode=process\. Authority: owner-only\. Dispatch disabled: /u,
    );
    assert.ok(page.includes(`operation ${plan("hosted-intake-holds", 40, 2)} planned at fence 2`));
    assert.match(page, /"next_actions":\[\]/u);
    // The changes-only digest carries handoff transitions with the registry action.
    const digest = buildDigest(reader);
    assert.ok(digest.entries.some(({ subject_key }) => subject_key === heldKey));
    assert.match(
      renderDigestMarkdown(digest),
      /`handoff:hosted-intake-holds:intake:40`: none → needs-attention; next action: Resume the held candidates/u,
    );
    assert.deepEqual(
      readOpenHandoffs(reader).map(({ subject_key }) => subject_key),
      [blockedKey, heldKey],
    );

    const proof = {
      run: "881",
      attempt: "1",
      head: "f".repeat(40),
      request_sha256: "a".repeat(64),
      body_sha256: "b".repeat(64),
      published_at: new Date(Date.now() + 3000).toISOString(),
      checkpoint_required: true,
      original_slots: [{ port_key: "example-game", repository_id: 7 }],
    };
    const finish = (overrides = {}) =>
      request(40, {
        executor_receipt: proof,
        slots: [
          slot({
            port_key: "amended-key",
            delivery_status: "existing",
            linked_issue: 123,
            existing: true,
          }),
        ],
        delivered: 0,
        existing: 1,
        ...overrides,
      });
    const reconcile = (row: HostedRequestStatus) =>
      reconcileIntakeHandoffReceipts(executor, async () => ({ queue: queue(), requests: [row] }));
    const missing = await reconcile(finish());
    assert.deepEqual(missing.completed, [], "missing required durable checkpoint");
    assert.equal(missing.pending, 1);
    const changedQueue = await collectWith(
      [request(10), blocked(20), finish()],
      "linux-x86-64",
      "hosted-intake:older-queue",
    );
    assert.equal(changedQueue.hosted_intake?.receipt_fence, "deferred");
    assert.equal(changedQueue.hosted_intake?.receipt_fence_reason, "revision_mismatch");
    assert.equal(changedQueue.hosted_intake?.coverage, "partial");
    assert.equal(
      operations().find(({ id }) => id === plan("hosted-intake-holds", 40, 2))?.state,
      "planned",
      "collector must preserve the original plan while the executor lacks the exact receipt",
    );
    const incompleteQueue = await collectWith(
      [
        request(10),
        {
          request_comment: 40,
          withdrawn: false,
          superseded_by: [],
          error: { code: "operation_failed", message: "invalid receipt fixture" },
        },
      ],
      "linux-x86-64",
      "hosted-intake:older-queue",
    );
    assert.equal(incompleteQueue.hosted_intake?.receipt_fence, "deferred");
    assert.equal(incompleteQueue.hosted_intake?.receipt_fence_reason, "observation_incomplete");
    const unavailableQueue = await collectWith(
      new Error("credential unavailable"),
      "linux-x86-64",
      "hosted-intake:older-queue",
    );
    assert.equal(unavailableQueue.hosted_intake?.receipt_fence, "deferred");
    assert.equal(unavailableQueue.hosted_intake?.receipt_fence_reason, "observation_failed");
    const legacy = { ...proof, checkpoint_required: false };
    assert.deepEqual(
      (
        await reconcile(
          finish({ status: "complete_with_holds", held: 1, pending: 1, executor_receipt: legacy }),
        )
      ).completed,
      [],
    );
    assert.deepEqual(
      (await reconcile(finish({ withdrawn: true, executor_receipt: legacy }))).completed,
      [],
    );
    assert.deepEqual(
      (
        await reconcile(
          finish({
            executor_receipt: {
              ...legacy,
              original_slots: [{ port_key: "other", repository_id: 8 }],
            },
          }),
        )
      ).completed,
      [],
    );
    const receiptBody = "exact authenticated native bot receipt";
    const receiptDigest = createHash("sha256").update(receiptBody).digest("hex");
    runSql(
      store.owner,
      `INSERT INTO portcove_maintenance.discovery_intake_batches(request_comment,request_sha256,revision,receipt_body)
      VALUES(40,'${proof.request_sha256}',1,'${receiptBody}');`,
    );
    assert.deepEqual(
      (await reconcile(finish())).completed,
      [],
      "conflicting database and bot receipt",
    );
    const agreed = finish({ executor_receipt: { ...proof, body_sha256: receiptDigest } });
    const result = await reconcile(agreed);
    assert.equal(result.pending, 0);
    assert.deepEqual(result.completed, [
      {
        operation_id: plan("hosted-intake-holds", 40, 2),
        receipt_reference: "https://github.com/boburning/portcove/issues/177#issuecomment-41",
        receipt_sha256: receiptDigest,
        run: "881",
        attempt: "1",
      },
    ]);
    assert.deepEqual(
      (await reconcile(agreed)).completed,
      [],
      "no duplicate receipt after resumption",
    );
    assert.equal(
      recordHandoffOperations(executor).planned,
      0,
      "same completed fence cannot open another plan",
    );
  },
);

void test(
  "current provenance refreshes quietly, stale collections replace nothing and sources fail alone",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("store");
    migrate(store.owner);
    runSql(
      store.owner,
      "CREATE ROLE collector_login LOGIN IN ROLE portcove_maintenance_collector;",
    );
    const collector = store.as("collector_login");
    const { cli, responses } = stubCli(fixture.root);
    const respond = (data: unknown) =>
      writeFileSync(responses, JSON.stringify({ "2ship2harkinian": data }));
    const subject = assessmentSubject("2ship2harkinian", "linux-x86-64");
    const current = () =>
      JSON.parse(
        runSql(
          store.owner,
          `SELECT json_build_object('sequence', c.sequence, 'transition', c.assessment_id,
             'applicable', c.applicable_assessment_id, 'policy', a.policy_version, 'input', a.input_digest,
             'verified_run', c.verified_run_id, 'changed_at', c.updated_at, 'verified_at', c.verified_at,
             'transitions', (SELECT count(*) FROM portcove_maintenance.subject_transitions t WHERE t.subject_key = c.subject_key),
             'notifications', (SELECT count(*) FROM portcove_maintenance.notifications n WHERE n.subject_key = c.subject_key))
             FROM portcove_maintenance.subject_current c
             JOIN portcove_maintenance.assessments a ON a.assessment_id = c.applicable_assessment_id
            WHERE c.subject_key = '${subject}';`,
        ),
      ) as {
        sequence: number;
        transition: number;
        applicable: number;
        policy: string;
        input: string;
        verified_run: string;
        changed_at: string;
        verified_at: string;
        transitions: number;
        notifications: number;
      };
    const ports = ["2ship2harkinian"];
    let issuesFail = false;
    const issues = () =>
      issuesFail
        ? Promise.reject(new Error("Project read refused"))
        : Promise.resolve({
            repository: "boburning/portcove",
            observed_at: "2026-11-11T00:00:00Z",
            total: 1,
            issues: [
              {
                id: "I1",
                number: 1,
                title: "Ship",
                state: "OPEN",
                body: "<!-- portcove-catalog-id: 2ship2harkinian -->",
              },
            ],
            memberships: [],
          });
    const all = (extra: Partial<Parameters<typeof collect>[0]> = {}) =>
      collect({ cli, all: true, ports, environment: collector, runner: "fixture", ...extra });

    respond(report("automatic"));
    await all();
    const first = current();
    assert.equal(first.sequence, 1);

    // Same result, new inputs: provenance and verification move, history and notifications do not.
    respond({ ...report("automatic"), port_id: "changed-input" });
    await all();
    const newInput = current();
    assert.equal(newInput.sequence, 1);
    assert.equal(newInput.transition, first.transition, "the last material transition is kept");
    assert.notEqual(newInput.applicable, first.applicable);
    assert.notEqual(newInput.input, first.input);
    assert.notEqual(newInput.verified_run, first.verified_run);
    assert.equal(newInput.changed_at, first.changed_at);
    assert.ok(newInput.verified_at > first.verified_at);
    assert.deepEqual([newInput.transitions, newInput.notifications], [1, 0]);

    // A rebuilt Core binary with identical behavior writes no new assessment: the same
    // projection of the same Core output is the same assessment, now verified by the
    // new binary's run, which records its digest.
    const assessmentsBefore = runSql(
      store.owner,
      "SELECT count(*) FROM portcove_maintenance.assessments;",
    ).trim();
    writeFileSync(cli, `${readFileSync(cli, "utf8")}\n// rebuilt\n`);
    await all();
    const newPolicy = current();
    assert.equal(newPolicy.policy, newInput.policy);
    assert.equal(newPolicy.applicable, newInput.applicable);
    assert.notEqual(newPolicy.verified_run, newInput.verified_run);
    assert.equal(
      runSql(store.owner, "SELECT count(*) FROM portcove_maintenance.assessments;").trim(),
      assessmentsBefore,
      "a rebuild with identical behavior adds no rows",
    );
    assert.deepEqual(
      [newPolicy.sequence, newPolicy.transitions, newPolicy.notifications],
      [1, 1, 0],
    );

    // An unchanged pass verifies again and records nothing else.
    await all();
    const again = current();
    assert.equal(again.applicable, newPolicy.applicable);
    assert.notEqual(again.verified_run, newPolicy.verified_run);
    assert.deepEqual([again.sequence, again.transitions, again.notifications], [1, 1, 0]);

    // Reversed completion: an older collection that finishes after a newer one is refused whole.
    respond(report("manual"));
    let entered!: () => void;
    let release!: () => void;
    const reading = new Promise<void>((resolve) => (entered = resolve));
    const gate = new Promise<void>((resolve) => (release = resolve));
    const slow = all({
      issues: async () => {
        entered();
        await gate;
        return issues();
      },
    });
    await reading;
    respond(report("automatic"));
    await all({ issues });
    const newer = current();
    release();
    await assert.rejects(
      slow,
      /newer maintenance collection finished first; this one replaced nothing/u,
    );
    assert.deepEqual(current(), newer, "the late, older result never becomes current");
    assert.equal(
      runSql(
        store.owner,
        "SELECT count(*) FROM portcove_maintenance.subject_transitions WHERE state = 'managed-setup.manual';",
      ).trim(),
      "0",
      "no false A -> B -> A history",
    );

    // Runner clocks are not freshness: a newer ticket with an older clock is the latest run,
    // and a replayed or restored worker's older ticket is refused.
    const stale = acquireCollection(collector);
    const fresh = acquireCollection(collector);
    runSql(
      collector,
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at, acquisition)
         VALUES ('skewed', 'catalog-records', 'fixture', '2000-01-01T00:00:00Z', ${fresh});
       UPDATE portcove_maintenance.collection_runs SET coverage = 'failed', completed_at = clock_timestamp(),
         source_revision = 'skewed' WHERE run_id = 'skewed';`,
    );
    assert.equal(
      runSql(store.owner, "SELECT portcove_maintenance.latest_run('catalog-records');").trim(),
      "skewed",
    );
    assert.throws(
      () =>
        runSql(
          collector,
          `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at, acquisition)
             VALUES ('replayed', 'catalog-records', 'fixture', '2099-01-01T00:00:00Z', ${stale});`,
        ),
      /stale maintenance collection for catalog-records/u,
    );
    assert.throws(
      () =>
        runSql(
          collector,
          `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at, acquisition)
             VALUES ('forged', 'other-source', 'fixture', now(), ${fresh + 1000});`,
        ),
      /unissued acquisition/u,
    );
    assert.throws(
      () =>
        runSql(collector, "SELECT portcove_maintenance.expect_baseline('catalog-records', 'old');"),
      /maintenance baseline changed for catalog-records: expected old, found skewed/u,
    );

    // One failing source keeps its earlier facts and does not discard the others.
    issuesFail = true;
    const outcome = await all({
      issues,
      releaseHealth: () => Promise.reject(new Error("no report")),
    });
    assert.deepEqual(outcome.failed_sources, ["issues-project", "release-health"]);
    const latest = JSON.parse(
      runSql(
        store.owner,
        `SELECT json_object_agg(source, json_build_object('coverage', coverage, 'gap', gaps -> 0 ->> 'subject_key'))
           FROM portcove_maintenance.collection_runs
          WHERE run_id IN (SELECT portcove_maintenance.latest_run(s)
                             FROM unnest(ARRAY['catalog-records', 'issues-project', 'release-health', 'core-port-capabilities-${"linux-x86-64"}']) s);`,
      ),
    ) as Record<string, { coverage: string; gap: string | null }>;
    assert.deepEqual(latest, {
      "catalog-records": { coverage: "complete", gap: null },
      [`core-port-capabilities-${"linux-x86-64"}`]: { coverage: "complete", gap: null },
      "issues-project": { coverage: "failed", gap: "source:issues-project" },
      "release-health": { coverage: "failed", gap: "source:release-health-report" },
    });
    const work = (
      buildReport(store.owner).subjects as { subject_key: string; work: { number: number }[] }[]
    ).find((entry) => entry.subject_key === subject)?.work;
    assert.deepEqual(
      work?.map(({ number }) => number),
      [1],
      "the earlier verified issue facts stay current",
    );

    // Quoting never depends on server or role settings, even though the collection is batched.
    runSql(
      store.owner,
      `DO $$ BEGIN EXECUTE format('ALTER DATABASE %I SET standard_conforming_strings = off', current_database()); END $$;`,
    );
    issuesFail = false;
    respond({ ...report("automatic"), port_id: String.raw`back\slash "quoted" \n` });
    await all({ issues });
    assert.equal(
      runSql(
        store.owner,
        `SELECT o.payload #>> '{report,port_id}' FROM portcove_maintenance.observations o
           WHERE o.run_id = portcove_maintenance.latest_run('core-port-capabilities-${"linux-x86-64"}');`,
      ).trim(),
      String.raw`back\slash "quoted" \n`,
    );
  },
);

void test(
  "migration 0003 binds existing state and handoff plans follow the applicable assessment",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("upgrade");
    // A populated store at migration 0002, as deployed before this change.
    for (const migration of readMigrations().filter(({ version }) => version <= 2))
      runSql(store.owner, migrationTransaction(migration));
    const kind = "upstream-observer-exception";
    const source = "port:alpha@linux-x86-64";
    const subject = handoffSubject(kind, source);
    const legacyId = handoffOperationId(kind, source, 1);
    const digest = (character: string) => character.repeat(64);
    runSql(
      store.owner,
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at)
         VALUES ('upstream-1', 'upstream-observations', 'fixture', '2026-11-12T00:00:00Z');
       UPDATE portcove_maintenance.collection_runs SET coverage = 'partial', completed_at = '2026-11-12T00:01:00Z',
         source_revision = 'r1' WHERE run_id = 'upstream-1';
       INSERT INTO portcove_maintenance.assessments (subject_key, policy_version, input_digest, state, result_digest, explanation, assessed_at, run_id)
         VALUES ('${subject}', '${handoffPolicyVersion}', '${digest("1")}', 'needs-attention', '${digest("2")}',
           '{"handoff":"${kind}","source_subject":"${source}","condition":{"exceptions":[]}}', '2026-11-12T00:01:00Z', 'upstream-1');
       INSERT INTO portcove_maintenance.subject_transitions (subject_key, sequence, assessment_id) VALUES ('${subject}', 1, 1);
       INSERT INTO portcove_maintenance.operations (operation_id, kind, subject_key, fence_sequence, executor, created_at, updated_at)
         VALUES ('${legacyId}', 'handoff.${kind}', '${subject}', 1, 'upstream-observer', now(), now());`,
    );
    assert.deepEqual(
      migrate(store.owner).newly_applied,
      readMigrations()
        .map(({ version }) => version)
        .filter((version) => version > 2),
    );
    assert.equal(
      runSql(
        store.owner,
        `SELECT c.applicable_assessment_id || ':' || c.verified_run_id || ':' || (c.verified_acquisition IS NOT NULL)
             || ':' || o.fence_assessment_id || ':' || r.acquisition
           FROM portcove_maintenance.subject_current c
           JOIN portcove_maintenance.operations o ON o.subject_key = c.subject_key
           JOIN portcove_maintenance.collection_runs r ON r.run_id = 'upstream-1';`,
      ).trim(),
      "1:upstream-1:true:1:1",
      "existing current state, runs and plans are bound by the migration",
    );
    runSql(store.owner, "CREATE ROLE executor_login LOGIN IN ROLE portcove_maintenance_executor;");
    const executor = store.as("executor_login");
    const operations = () =>
      runSql(
        store.owner,
        `SELECT string_agg(operation_id || '=' || state, ' ' ORDER BY operation_id COLLATE "C")
           FROM portcove_maintenance.operations;`,
      ).trim();
    // The legacy plan stays the one open plan: nothing is abandoned or duplicated.
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 0, planned: 0, open: 1 });
    assert.equal(operations(), `${legacyId}=planned`);
    assert.doesNotMatch(
      readOpenHandoffs(store.owner)
        .map(({ operation }) => JSON.stringify(operation))
        .join(),
      /stale/u,
    );

    // The same result under a new policy moves the applicable assessment at the same fence:
    // the old plan is abandoned and replaced in one pass, and a replay changes nothing.
    runSql(
      store.owner,
      `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at)
         VALUES ('upstream-2', 'upstream-observations', 'fixture', now());
       INSERT INTO portcove_maintenance.assessments (subject_key, policy_version, input_digest, state, result_digest, explanation, assessed_at, run_id)
         VALUES ('${subject}', 'maintenance-handoffs/next', '${digest("1")}', 'needs-attention', '${digest("2")}',
           '{"handoff":"${kind}","source_subject":"${source}","condition":{"exceptions":[]}}', now(), 'upstream-2');
       SELECT portcove_maintenance.verify_current(2, 'upstream-2');`,
    );
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 1, planned: 1, open: 1 });
    const replacement = handoffOperationId(kind, source, 1, 2);
    assert.equal(operations(), `${legacyId}=abandoned ${replacement}=planned`);
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 0, planned: 0, open: 1 });
    const [open] = readOpenHandoffs(store.owner);
    assert.equal(open?.assessment_id, 2);
    assert.equal(open?.operation?.operation_id, replacement);
    assert.equal(open?.operation?.fence_assessment_id, 2);
    // A failed run cannot verify anything, before or after it finishes.
    assert.throws(
      () =>
        runSql(
          store.owner,
          `UPDATE portcove_maintenance.collection_runs SET coverage = 'failed', completed_at = clock_timestamp(),
             source_revision = 'r2' WHERE run_id = 'upstream-2';`,
        ),
      /verified maintenance state and cannot finish failed/u,
    );
    runSql(
      store.owner,
      `UPDATE portcove_maintenance.collection_runs SET coverage = 'partial', completed_at = clock_timestamp(),
         source_revision = 'r2' WHERE run_id = 'upstream-2';
       INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at)
         VALUES ('upstream-3', 'upstream-observations', 'fixture', now());
       UPDATE portcove_maintenance.collection_runs SET coverage = 'failed', completed_at = clock_timestamp(),
         source_revision = 'r3' WHERE run_id = 'upstream-3';`,
    );
    assert.throws(
      () => runSql(store.owner, "SELECT portcove_maintenance.verify_current(2, 'upstream-3');"),
      /does not exist or failed/u,
    );

    // The applicable assessment moving X -> Y -> X at one fence replans each time under
    // a new identity, and a dispatched operation keeps the handoff from a second plan.
    let verifier = 3;
    const verifyAs = (assessment: number) => {
      verifier += 1;
      runSql(
        store.owner,
        `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at)
           VALUES ('upstream-${verifier}', 'upstream-observations', 'fixture', now());
         SELECT portcove_maintenance.verify_current(${assessment}, 'upstream-${verifier}');
         UPDATE portcove_maintenance.collection_runs SET coverage = 'partial', completed_at = clock_timestamp(),
           source_revision = 'r${verifier}' WHERE run_id = 'upstream-${verifier}';`,
      );
    };
    verifyAs(1);
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 1, planned: 1, open: 1 });
    verifyAs(2);
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 1, planned: 1, open: 1 });
    const again = `${replacement}.2`;
    assert.equal(
      operations(),
      `${legacyId}=abandoned ${handoffOperationId(kind, source, 1, 1)}=abandoned ${replacement}=abandoned ${again}=planned`,
    );
    runSql(
      executor,
      `UPDATE portcove_maintenance.operations SET state = 'dispatched', revision = 2, updated_at = clock_timestamp()
         WHERE operation_id = '${again}';`,
    );
    verifyAs(1);
    assert.deepEqual(recordHandoffOperations(executor), { abandoned: 0, planned: 0, open: 1 });
    assert.match(operations(), new RegExp(`${again.replaceAll(".", "\\.")}=dispatched$`, "u"));
  },
);

void test(
  "Core per-target route offering is stored per port, reported and fails alone",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("targets");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(
      responses,
      JSON.stringify({
        "2ship2harkinian": report("automatic"),
        "targets:not-a-catalog-port": "not_found",
      }),
    );
    const ports = ["2ship2harkinian", "not-a-catalog-port"];
    const all = (targets: Parameters<typeof collect>[0]["targets"]) =>
      collect({ cli, all: true, ports, targets, environment: store.owner, runner: "fixture" });
    await all(true);
    await all(true);
    const runs = JSON.parse(
      runSql(
        store.owner,
        `SELECT json_agg(json_build_object('coverage', coverage, 'expected', expected_count,
           'rows', (SELECT count(*) FROM portcove_maintenance.observations o WHERE o.run_id = r.run_id),
           'revision', source_revision) ORDER BY acquisition)
           FROM portcove_maintenance.collection_runs r WHERE source = 'core-target-routes';`,
      ),
    ) as { coverage: string; expected: number; rows: number; revision: string }[];
    assert.deepEqual(
      runs.map(({ coverage, expected, rows }) => [coverage, expected, rows]),
      [
        ["complete", 2, 2],
        ["complete", 2, 0],
      ],
      "an unchanged inspection is quiet",
    );
    assert.match(
      runs[0]!.revision,
      /^cli-sha256:[0-9a-f]{64};source=unrecorded;producer-sha256=[0-9a-f]{16};binding=unverified;catalog=unverified$/u,
      "records the assessing Core binary, the unrecorded source and the unverified catalog",
    );
    const inventory = buildReport(store.owner);
    const ship = (inventory.subjects as { port_key: string; target_routes: unknown }[]).find(
      ({ port_key }) => port_key === "port:2ship2harkinian",
    );
    assert.match(
      targetSummary(ship?.target_routes as never) ?? "",
      /^managed install on linux-x86-64; trust eligibility and readiness not assessed$/u,
    );
    assert.equal(qualificationSummary(ship?.target_routes as never), "no recorded qualification");
    assert.match(renderHtml(inventory), /Qualification for the offered artifact \(Core\)/u);
    // An older Core report format is refused, never stored partially.
    writeFileSync(
      responses,
      JSON.stringify({
        "2ship2harkinian": report("automatic"),
        "targets:not-a-catalog-port": "not_found",
        targetsFormat: 1,
      }),
    );
    await assert.rejects(readTargetRoutes(cli, ["2ship2harkinian"]), /unsupported|format/iu);
    assert.match(renderHtml(inventory), /Offered for a fresh library/u);
    // Each subject names when its inputs last changed, from stored observations.
    const shipInputs = (
      inventory.subjects as { port_key: string; reassessment: SubjectReassessment }[]
    ).find(({ port_key }) => port_key === "port:2ship2harkinian")?.reassessment;
    assert.ok(shipInputs?.catalog_changed_at && shipInputs.core_output_changed_at);
    assert.ok(shipInputs.inputs_unchanged_since && shipInputs.last_verified_at);
    assert.match(renderHtml(inventory), /Inputs last changed/u);
    assert.equal(
      targetSummary({
        presence: "not_found",
        declared_platforms: [],
        acquisition_hold: null,
        download_restriction: null,
        targets: [],
      }),
      "not found; no route offered",
    );
    // The producing Core's identity binds every assessment's policy, quietly.
    const head = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim();
    writeFileSync(
      responses,
      JSON.stringify({
        "2ship2harkinian": report("automatic"),
        "targets:not-a-catalog-port": "not_found",
        producer: {
          source_revision: head,
          features: [],
          embedded_catalog_sha256: "d".repeat(64),
          embedded_listings_sha256: "e".repeat(64),
          catalog_override: false,
        },
      }),
    );
    const transitions = () =>
      runSql(store.owner, "SELECT count(*) FROM portcove_maintenance.subject_transitions;").trim();
    const transitionsBefore = transitions();
    await all(true);
    assert.match(
      runSql(
        store.owner,
        `SELECT a.policy_version FROM portcove_maintenance.subject_current c
           JOIN portcove_maintenance.assessments a ON a.assessment_id = c.applicable_assessment_id
          WHERE c.subject_key LIKE 'port:2ship2harkinian@%';`,
      ).trim(),
      /^port-capabilities;api=[0-9]+;projection=[0-9]+$/u,
      "the policy names the projection, never the binary or its build",
    );
    assert.match(
      runSql(
        store.owner,
        `SELECT source_revision FROM portcove_maintenance.collection_runs
          WHERE run_id = portcove_maintenance.latest_run('core-port-capabilities-${"linux-x86-64"}');`,
      ).trim(),
      new RegExp(
        `^cli-sha256:[0-9a-f]{64};source=${head};producer-sha256=[0-9a-f]{16};binding=(verified|unverified)$`,
        "u",
      ),
    );
    assert.equal(transitions(), transitionsBefore, "a new binding is not a material change");
    // The source binding is verified only for a clean checkout's own revision, the
    // compiled catalog and no behavior-changing features. A new Core payload stores
    // a new observation, which carries the binding.
    const clean =
      execFileSync("git", ["status", "--porcelain", "--", "crates", "Cargo.toml", "Cargo.lock"], {
        encoding: "utf8",
      }).trim() === "";
    const binding = async (producer: Record<string, unknown>, variant: string) => {
      writeFileSync(
        responses,
        JSON.stringify({
          "2ship2harkinian": { ...report("automatic"), port_id: variant },
          "targets:not-a-catalog-port": "not_found",
          producer: {
            source_revision: head,
            features: [],
            embedded_catalog_sha256: "d".repeat(64),
            embedded_listings_sha256: "e".repeat(64),
            catalog_override: false,
            ...producer,
          },
        }),
      );
      await all(true);
      const row = runSql(
        store.owner,
        `SELECT json_build_object('binding', o.scope ->> 'cli_source_binding', 'revision', o.input_revision)
             FROM portcove_maintenance.observations o
            WHERE o.run_id = portcove_maintenance.latest_run('core-port-capabilities-${"linux-x86-64"}')
              AND o.subject_key = 'port:2ship2harkinian';`,
      ).trim();
      return (row ? JSON.parse(row) : null) as { binding: string; revision: string } | null;
    };
    assert.equal((await binding({}, "a"))?.binding, clean ? "verified" : "unverified");
    // The same output from a different build writes no observation; the verifying
    // run still states that build's binding, and the report shows it.
    await binding({ features: ["qualification-fixtures"] }, "a");
    const verifiedBy = (
      buildReport(store.owner).subjects as { port_key: string; verified_by: string }[]
    ).find(({ port_key }) => port_key === "port:2ship2harkinian")?.verified_by;
    assert.match(verifiedBy ?? "", /;binding=unverified$/u);
    assert.equal((await binding({ catalog_override: true }, "b"))?.binding, "unverified");
    assert.equal(
      (await binding({ features: ["qualification-fixtures"] }, "c"))?.binding,
      "unverified",
    );
    const malformed = await binding({ source_revision: "x".repeat(150) }, "d");
    assert.equal(malformed?.binding, "unverified");
    assert.match(
      malformed?.revision ?? "",
      /;source=unrecorded;producer-sha256=[0-9a-f]{16};binding=unverified$/u,
      "an invalid revision is never stored",
    );
    // A failed inspection is its own failed run; the earlier facts stay current.
    const failed = await all(() => Promise.reject(new Error("inspection refused")));
    assert.deepEqual(failed.failed_sources, ["core-target-routes"]);
    assert.ok(
      (buildReport(store.owner).subjects as { port_key: string; target_routes: unknown }[]).find(
        ({ port_key }) => port_key === "port:2ship2harkinian",
      )?.target_routes,
    );
  },
);

void test("target routes are read in bounded batches and malformed entries are refused", async (context) => {
  const root = mkdtempSync(path.join(os.tmpdir(), "portcove-targets-"));
  context.after(() => rmSync(root, { recursive: true, force: true }));
  const { cli, responses } = stubCli(root);
  const ids = Array.from({ length: 450 }, (_, index) => `port-${index}`);
  writeFileSync(responses, JSON.stringify({}));
  const { facts, producer } = await readTargetRoutes(cli, [...ids, ids[0]!]);
  assert.equal(facts.size, 450, "every requested port once, across three Core calls");
  assert.deepEqual(producer, {
    source_revision: null,
    features: [],
    embedded_catalog_sha256: "c".repeat(64),
    embedded_listings_sha256: "e".repeat(64),
    catalog_override: false,
  });
  const calls = readFileSync(path.join(root, "isolation.log"), "utf8").trim().split("\n");
  assert.equal(calls.length, 3);
  writeFileSync(responses, JSON.stringify({ "targets:port-7": 5 }));
  await assert.rejects(readTargetRoutes(cli, ids.slice(0, 10)), /unsupported entry for port-7/u);
});

void test("explicit blocker fields are read only when present and substantive", () => {
  const body = (section: string) => `## Dependencies and blockers\n\n${section}\n\n## Other\n`;
  assert.deepEqual(
    explicitBlockerFields(
      body(
        "Blocker: Upstream has not published a usable native player.\nResume condition: Upstream publishes a usable player.",
      ),
    ),
    {
      blocker: "Upstream has not published a usable native player.",
      resume_condition: "Upstream publishes a usable player.",
    },
  );
  assert.equal(explicitBlockerFields(body("Resume condition: TBD")), null);
  assert.equal(explicitBlockerFields(body("Waiting until upstream ships a player.")), null);
  assert.equal(explicitBlockerFields("no section"), null);
  // A cut never splits an astral character into a lone surrogate.
  const long = explicitBlockerFields(body(`Resume condition: ${"a".repeat(499)}🎮 and more text.`));
  assert.equal(Array.from(long!.resume_condition).length, 500);
  assert.ok(long!.resume_condition.endsWith("🎮"));
});

void test("holds and deferrals come only from their owners and episodes stay distinct", () => {
  const issue = (
    number: number,
    status: string,
    state = "OPEN",
    archived = false,
    project_id = "PVT_roadmap",
  ) => [
    `issue:${number}`,
    { number, state, project: [{ project_id, archived, fields: { Status: status } }] },
  ];
  const { conditions, closed } = issueReconsiderations(
    new Map<string, unknown>([
      issue(1, "Deferred"),
      issue(2, "Blocked"),
      issue(3, "Ready"),
      issue(4, "Deferred", "CLOSED"),
      issue(5, "Deferred", "OPEN", true),
      // Another Project's Status is not the planning authority.
      issue(6, "Deferred", "OPEN", false, "PVT_other"),
    ] as [string, unknown][]),
    "PVT_roadmap",
  );
  assert.deepEqual(closed, ["issue:4"]);
  assert.deepEqual(
    conditions.map(({ subject_key, kind, revisit_authority }) => [
      subject_key,
      kind,
      revisit_authority,
    ]),
    [
      ["issue:1", "intentional_deferral", "Project owner of issue #1 (Status: Deferred)"],
      ["issue:2", "technical_hold", "Project owner of issue #2 (Status: Blocked)"],
    ],
  );
  assert.match(conditions[0]!.base, /^reconsider\.intentional_deferral\.issue-1\.[0-9a-f]{12}$/u);
  assert.deepEqual(
    targetReconsiderations(
      new Map<string, unknown>([
        ["port:held", { acquisition_hold: "Held while review completes." }],
        ["port:open", { acquisition_hold: null }],
      ]),
    ).map(({ subject_key, kind, condition }) => [subject_key, kind, condition]),
    [
      [
        "port:held",
        "technical_hold",
        { source: "core-target-routes", acquisition_hold: "Held while review completes." },
      ],
    ],
  );
  const entries = deferralChanges(
    [
      {
        reconsideration_id: "r",
        subject_key: "issue:7",
        kind: "intentional_deferral",
        status: "pending",
        revisit_authority: "Project owner of issue #7 (Status: Deferred)",
        condition: { source: "issues-project" },
        created_at: "2026-11-10T00:00:00Z",
        resolved_at: null,
        resolution: null,
      },
    ],
    [
      {
        subject_key: "port:a@linux-x86-64",
        state: "s",
        changed_at: "2026-11-11T00:00:00Z",
        work: [{ number: 7 }],
      },
      {
        subject_key: "port:b@linux-x86-64",
        state: "s",
        changed_at: "2026-11-09T00:00:00Z",
        work: [{ number: 7 }],
      },
      {
        subject_key: "port:c@linux-x86-64",
        state: "s",
        changed_at: "2026-11-11T00:00:00Z",
        work: [{ number: 8 }],
      },
    ],
  );
  assert.deepEqual(
    entries[0]!.technical_changes?.map(({ subject_key }) => subject_key),
    ["port:a@linux-x86-64"],
  );
});

void test("technical hold evidence uses only linked, current retained facts without changing owners", () => {
  const now = new Date("2026-11-14T11:30:00Z");
  const created_at = "2026-11-10T00:00:00Z";
  const changed_at = "2026-11-14T09:00:00.000Z";
  const verified_at = "2026-11-14T10:00:00Z";
  const upstreamRead = { coverage: "partial", completed_at: verified_at };
  const entry = {
    reconsideration_id: "r",
    subject_key: "issue:7",
    kind: "technical_hold",
    status: "pending" as const,
    revisit_authority: "Canonical Project owner",
    condition: { source: "issues-project", project_status: "Blocked" },
    created_at,
    resolved_at: null,
    resolution: null,
  };
  const heldPort = {
    ...entry,
    reconsideration_id: "port-hold",
    subject_key: "port:a",
    condition: { source: "core-target-routes", acquisition_hold: "Keep exact route held." },
  };
  const deferral = {
    ...entry,
    reconsideration_id: "deferral",
    kind: "intentional_deferral",
    condition: { source: "issues-project", project_status: "Deferred" },
  };
  const readable = {
    port_key: "port:a",
    platform: "linux-x86-64",
    work: [{ number: 7, canonical: true, state: "OPEN" }],
    latest_upstream_gap: null,
    upstream: {
      sources: [
        {
          provider: "github",
          repository_id: 11,
          last_material_facts_change_at: changed_at,
          last_complete_facts_sha256: "a".repeat(64),
        },
        {
          provider: "github",
          repository_id: 12,
          last_material_facts_change_at: "2026-11-09T09:00:00Z",
          last_complete_facts_sha256: "b".repeat(64),
        },
        {
          provider: "github",
          repository_id: 13,
          last_material_facts_change_at: "2026-11-14T12:00:00Z",
          last_complete_facts_sha256: "c".repeat(64),
        },
        {
          provider: "github",
          repository_id: 14,
          last_material_facts_change_at: changed_at,
          last_complete_facts_sha256: "raw-upstream-message",
        },
        {
          provider: "github",
          repository_id: null,
          last_material_facts_change_at: changed_at,
          last_complete_facts_sha256: "e".repeat(64),
        },
        {
          provider: "github",
          repository_id: 15,
          last_change_at: changed_at,
          last_complete_facts_sha256: "e".repeat(64),
        },
        {
          provider: "github",
          repository_id: 16,
          exception_key: "unsupported",
          last_material_facts_change_at: changed_at,
          last_complete_facts_sha256: "f".repeat(64),
        },
      ],
    },
    verified_at,
    in_latest_core_run: true,
    latest_core_gap: null,
    observations: [
      {
        source: "core-port-capabilities-linux-x86-64",
        observed_at: changed_at,
        content_sha256: "d".repeat(64),
        absent: false,
        changes_only: true,
      },
      {
        source: "catalog-records",
        observed_at: changed_at,
        content_sha256: "e".repeat(64),
        absent: false,
        changes_only: true,
      },
    ],
  };
  const other = [
    { ...readable, port_key: "port:b", work: [{ number: 7, canonical: false, state: "OPEN" }] },
    { ...readable, port_key: "port:c", removed: true },
    { ...readable, port_key: "port:d", work: [{ number: 7, canonical: true, state: "CLOSED" }] },
  ];
  const held = [entry, heldPort, deferral, { ...entry, status: "satisfied" as const }];
  const observed = holdEvidence(held, [readable, readable, ...other], {
    completeIssueRead: true,
    upstreamMembershipVerified: true,
    upstreamRead,
    now,
  });
  const evidence = [
    {
      port_key: "port:a",
      source: "core-capabilities",
      platform: "linux-x86-64",
      changed_at,
      content_sha256: "d".repeat(64),
    },
    {
      port_key: "port:a",
      source: "upstream-observations",
      provider: "github",
      repository_id: 11,
      changed_at,
      content_sha256: "a".repeat(64),
    },
  ];
  assert.deepEqual(observed, [
    { ...entry, material_evidence: evidence },
    { ...heldPort, material_evidence: evidence },
    held[2],
    held[3],
  ]);
  assert.deepEqual(
    holdEvidence(held, [readable], {
      completeIssueRead: false,
      upstreamMembershipVerified: true,
      upstreamRead,
      now,
    }),
    [entry, { ...heldPort, material_evidence: evidence }, held[2], held[3]],
  );
  const sample = {
    ...readable,
    observations: readable.observations.map((observation) => ({
      ...observation,
      changes_only: false,
    })),
  };
  assert.deepEqual(
    holdEvidence(held, [sample], {
      completeIssueRead: true,
      upstreamMembershipVerified: true,
      upstreamRead,
      now,
    }),
    [
      { ...entry, material_evidence: [evidence[1]] },
      { ...heldPort, material_evidence: [evidence[1]] },
      held[2],
      held[3],
    ],
  );
  assert.deepEqual(
    holdEvidence(held, [readable], {
      completeIssueRead: true,
      upstreamMembershipVerified: false,
      upstreamRead,
      now,
    }),
    [
      { ...entry, material_evidence: [evidence[0]] },
      { ...heldPort, material_evidence: [evidence[0]] },
      held[2],
      held[3],
    ],
  );
  const gaps = {
    ...readable,
    latest_upstream_gap: { code: "incomplete" },
    latest_core_gap: { code: "unavailable" },
  };
  assert.deepEqual(
    holdEvidence(held, [gaps], {
      completeIssueRead: true,
      upstreamMembershipVerified: true,
      upstreamRead,
      now,
    }),
    held,
  );
  const omitted = { ...readable, in_latest_core_run: false };
  assert.deepEqual(
    holdEvidence(held, [omitted], {
      completeIssueRead: true,
      upstreamMembershipVerified: true,
      upstreamRead: { ...upstreamRead, coverage: "failed" },
      now,
    }),
    held,
  );
  assert.deepEqual(
    holdEvidence(held, [readable], {
      completeIssueRead: true,
      upstreamMembershipVerified: true,
      upstreamRead,
      now: new Date("2026-11-16T00:00:00Z"),
    }),
    held,
  );
});

void test("dependency wake requires matching complete owner facts and never changes planning", () => {
  const project = (Status: string, fields: Record<string, string> = {}) => [
    { project_id: "P1", archived: false, fields: { Status, ...fields } },
  ];
  const ref = {
    number: 2,
    node_id: "I2",
    url: "https://github.com/boburning/portcove/issues/2",
  };
  const subject = {
    number: 1,
    node_id: "I1",
    url: "https://github.com/boburning/portcove/issues/1",
    state: "OPEN",
    project: project("Blocked"),
  };
  const issue = (state: string, edgeState: string) =>
    new Map<string, unknown>([
      [
        "issue:1",
        {
          ...subject,
          blocked_by: [{ ...ref, state: edgeState }],
        },
      ],
      ["issue:2", { ...ref, state, project: project("Done") }],
      [
        "issue:3",
        {
          number: 3,
          state: "OPEN",
          project: project("Deferred"),
          blocked_by: [{ ...ref, state: edgeState }],
        },
      ],
      [
        "issue:4",
        {
          number: 4,
          state: "OPEN",
          project: project("Blocked"),
          blocked_by: [{ ...ref, state: edgeState }],
          reconsideration: { blocker: "Upstream", resume_condition: "New release" },
        },
      ],
    ]);
  const open = issue("OPEN", "OPEN");
  const conditions = issueReconsiderations(open, "P1").conditions;
  const blocked = conditions.find(({ subject_key }) => subject_key === "issue:1")!;
  const deferred = conditions.find(({ subject_key }) => subject_key === "issue:3")!;
  const explicit = conditions.find(({ subject_key }) => subject_key === "issue:4")!;
  assert.deepEqual(blocked.condition.dependency_issues, [2]);
  assert.deepEqual(blocked.condition.dependency_refs, [ref]);
  assert.equal(deferred.condition.dependency_issues, undefined);
  assert.equal(explicit.condition.dependency_issues, undefined);
  assert.equal(dependencyWake(blocked.condition, open.get("issue:1"), open, true), "waiting");
  const closed = issue("CLOSED", "CLOSED");
  assert.equal(
    dependencyWake(blocked.condition, closed.get("issue:1"), closed, true),
    "review-ready",
  );
  assert.deepEqual(issueReconsiderations(closed, "P1").conditions[0], blocked);
  assert.equal(dependencyWake(blocked.condition, closed.get("issue:1"), closed, false), "unknown");
  const inconsistent = issue("OPEN", "CLOSED");
  assert.equal(
    dependencyWake(blocked.condition, inconsistent.get("issue:1"), inconsistent, true),
    "unknown",
  );
  const edge = { ...ref, state: "CLOSED" };
  const foreign = { ...edge, node_id: "foreign", url: "https://github.com/other/project/issues/2" };
  for (const [reason, edges] of [
    ["foreign URL with a matching local node ID", [{ ...foreign, node_id: ref.node_id }]],
    ["URL names a different issue number", [{ ...edge, url: subject.url }]],
    ["foreign issue with the same number", [foreign]],
    [
      "foreign issue sharing the owner's number",
      [{ ...foreign, number: 1, url: "https://github.com/other/project/issues/1" }],
    ],
    ["self edge", [{ ...edge, number: 1, node_id: "I1", url: subject.url }]],
    ["duplicate edge", [edge, edge]],
    ["local and foreign issues share the same number", [edge, foreign]],
  ] as const) {
    const current = new Map(closed);
    const owner = { ...subject, blocked_by: edges };
    current.set("issue:1", owner);
    const condition = issueReconsiderations(current, "P1").conditions[0]!.condition;
    assert.deepEqual(
      condition.dependency_issues,
      [...new Set(edges.map(({ number }) => number))],
      reason,
    );
    assert.equal(dependencyWake(condition, owner, current, true), "unknown", reason);
  }
  const legacyCondition = { ...blocked.condition };
  delete legacyCondition.dependency_refs;
  assert.equal(dependencyWake(legacyCondition, closed.get("issue:1"), closed, true), "unknown");
  closed.set("issue:2", { number: 2, node_id: "I2", state: "CLOSED" });
  assert.equal(dependencyWake(blocked.condition, closed.get("issue:1"), closed, true), "unknown");
  closed.delete("issue:2");
  assert.equal(dependencyWake(blocked.condition, closed.get("issue:1"), closed, true), "unknown");
  assert.equal(dependencyWake(deferred.condition, closed.get("issue:3"), closed, true), null);
});

void test("issue inventory keeps repository-qualified evidence for a locally closed dependency", () => {
  const repository = "boburning/portcove";
  const dependency = {
    id: "I2",
    number: 2,
    title: "Dependency",
    state: "CLOSED",
    url: `https://github.com/${repository}/issues/2`,
  };
  const owner = {
    id: "I1",
    number: 1,
    title: "Owner",
    state: "OPEN",
    url: `https://github.com/${repository}/issues/1`,
    blockedBy: {
      nodes: [{ ...dependency, url: "https://github.com/Boburning/Portcove/issues/2" }],
    },
  };
  const facts = issueFacts({
    repository,
    observed_at: "2026-11-25T00:00:00Z",
    total: 2,
    issues: [owner, dependency],
    memberships: [
      {
        project_id: "P1",
        issue_id: owner.id,
        isArchived: false,
        fieldValues: { nodes: [{ name: "Blocked", field: { name: "Status" } }] },
      },
    ],
  });
  const { condition } = issueReconsiderations(facts, "P1").conditions[0]!;
  assert.equal(dependencyWake(condition, facts.get("issue:1"), facts, true), "review-ready");
});

void test("backlog lifecycle cohorts preserve neutral watches and owner planning", () => {
  const neutral = {
    "Work type": "Port",
    "Port stage": "Watchlist",
    Status: "Triage",
    Priority: "None",
    Horizon: "Someday",
    "Target release": "Unscheduled",
  };
  const make = (number: number, fields: Record<string, string>, project_id = "P1") => ({
    number,
    state: "OPEN",
    project: [{ project_id, archived: false, fields }],
  });
  const { Priority: _priority, ...withoutPriority } = neutral;
  const issues = new Map<string, unknown>([
    ["issue:1", make(1, neutral)],
    ["issue:2", make(2, { ...neutral, Priority: "High" })],
    ["issue:3", make(3, { ...neutral, Status: "In progress" })],
    ["issue:4", make(4, { ...neutral, Status: "Blocked" })],
    ["issue:5", make(5, { ...neutral, "Port stage": "Cataloged" })],
    ["issue:6", make(6, neutral, "OTHER")],
    ["issue:7", { ...make(7, neutral), blocked_by: [{ number: 2, state: "OPEN" }] }],
    ["issue:8", { ...make(8, neutral), state: "CLOSED" }],
    ["issue:9", make(9, { ...neutral, "Work type": "Bug" })],
    ["issue:10", make(10, withoutPriority)],
    [
      "issue:11",
      { ...make(11, neutral), project: [{ project_id: "P1", archived: true, fields: neutral }] },
    ],
    ["issue:12", make(12, { ...withoutPriority, Horizon: "Now" })],
  ]);
  const before = structuredClone(issues);
  const review = backlogLifecycleReview(issues, "P1");
  assert.equal(review.scope, "Repository issues and their memberships in the configured Project");
  assert.equal(review.neutral_watchlist, 1);
  assert.equal(review.watchlist_with_planning, 3);
  assert.equal(review.watchlist_unknown_planning, 1);
  assert.equal(review.watchlist_active, 1);
  assert.equal(review.watchlist_other, 1);
  assert.equal(review.other_ports, 1);
  assert.equal(review.unknown_membership, 1);
  assert.equal(
    review.status_stage.reduce((sum, group) => sum + group.count, 0),
    8,
  );
  assert.deepEqual(issues, before);
});

void test(
  "typed reconsiderations follow complete owner reads, stay quiet and keep episodes",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("reconsider");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("automatic") }));
    let status = "Deferred";
    let resume = "Resume condition: The owner reprioritizes native Linux packaging.";
    let issuesFail = false;
    let issueState = "OPEN";
    let hold: string | null = "Held while upstream launcher updates are reviewed.";
    const issues = () =>
      issuesFail
        ? Promise.reject(new Error("GraphQL unavailable"))
        : Promise.resolve({
            repository: "boburning/portcove",
            observed_at: "2026-11-13T00:00:00Z",
            roadmap_project_id: "P1",
            total: 1,
            issues: [
              {
                id: "I1",
                number: 1,
                title: "Ship",
                state: issueState,
                body: `<!-- portcove-catalog-id: 2ship2harkinian -->\n\n## Dependencies and blockers\n\nBlocker: Native packaging is deliberately deferred.\n${resume}\n`,
              },
            ],
            memberships: [
              {
                project_id: "P1",
                issue_id: "I1",
                isArchived: false,
                fieldValues: { nodes: [{ name: status, field: { name: "Status" } }] },
              },
            ],
          });
    const targets = () =>
      Promise.resolve({
        facts: new Map<string, unknown>([
          [
            "port:2ship2harkinian",
            {
              presence: "operational",
              declared_platforms: ["linux-x86-64"],
              acquisition_hold: hold,
              download_restriction: null,
              targets: [],
            },
          ],
        ]),
        producer: null,
      });
    const run = () =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        issues,
        targets,
        environment: store.owner,
        runner: "fixture",
      });
    const rows = () =>
      JSON.parse(
        runSql(
          store.owner,
          `SELECT coalesce(json_agg(json_build_object('id', reconsideration_id, 'kind', kind, 'status', status,
             'outcome', resolution ->> 'outcome', 'authority', resolution ->> 'authority') ORDER BY created_at, reconsideration_id), '[]')
             FROM portcove_maintenance.reconsiderations;`,
        ),
      ) as {
        id: string;
        kind: string;
        status: string;
        outcome: string | null;
        authority: string | null;
      }[];

    await run();
    await run();
    assert.deepEqual(
      rows().map(({ kind, status }) => [kind, status]),
      [
        ["intentional_deferral", "pending"],
        ["technical_hold", "pending"],
      ],
      "recorded once; an unchanged read is quiet",
    );
    const report1 = buildReport(store.owner);
    assert.match(
      String(report1.reconsiderations?.[0]?.condition.resume_condition),
      /reprioritizes native Linux packaging/u,
    );
    assert.match(renderHtml(report1), /Holds and deferrals/u);

    writeFileSync(responses, JSON.stringify({ "2ship2harkinian": report("manual") }));
    await run();
    const changedReport = buildReport(store.owner);
    const changed = changedReport.reconsiderations?.find(
      ({ kind, status }) => kind === "intentional_deferral" && status === "pending",
    );
    assert.deepEqual(
      changed?.technical_changes?.map(({ subject_key }) => subject_key),
      ["port:2ship2harkinian@linux-x86-64"],
    );
    const changedHold = changedReport.reconsiderations?.find(
      ({ kind, status }) => kind === "technical_hold" && status === "pending",
    );
    assert.deepEqual(
      changedHold?.material_evidence?.map(({ port_key, source, platform }) => [
        port_key,
        source,
        platform,
      ]),
      [["port:2ship2harkinian", "core-capabilities", "linux-x86-64"]],
    );
    assert.match(changedHold?.material_evidence?.[0]?.content_sha256 ?? "", /^[a-f0-9]{64}$/u);
    assert.match(renderHtml(changedReport), /Core capability output changed \(linux-x86-64\)/u);
    assert.ok(rows().every(({ status: value }) => value === "pending"));
    await collect({
      cli,
      ports: ["2ship2harkinian"],
      environment: store.owner,
      runner: "same-digest-sample",
    });
    const afterSample = buildReport(store.owner).reconsiderations?.find(
      ({ kind }) => kind === "technical_hold",
    );
    assert.equal(afterSample?.material_evidence, undefined);

    // A failed owner read resolves nothing.
    issuesFail = true;
    status = "Ready";
    await run();
    assert.ok(rows().every(({ status: value }) => value === "pending"));

    // The Project owner lifts the deferral: resolved under its recorded authority.
    issuesFail = false;
    await run();
    const lifted = rows().find(({ kind }) => kind === "intentional_deferral")!;
    assert.deepEqual(
      [lifted.status, lifted.outcome, lifted.authority],
      ["satisfied", "condition-lifted", "Project owner of issue #1 (Status: Deferred)"],
    );
    // Deferred again with the same condition: a new episode, not the old row.
    status = "Deferred";
    await run();
    const deferrals = rows().filter(({ kind }) => kind === "intentional_deferral");
    assert.deepEqual(
      deferrals.map(({ status: value }) => value),
      ["satisfied", "pending"],
    );
    assert.equal(deferrals[1]!.id, `${deferrals[0]!.id}.1`);
    // A changed resume condition withdraws the old condition and records the new one.
    resume = "Resume condition: Upstream publishes a reproducible Linux build.";
    await run();
    assert.deepEqual(
      rows()
        .filter(({ kind }) => kind === "intentional_deferral")
        .map(({ status: value, outcome }) => [value, outcome]),
      [
        ["satisfied", "condition-lifted"],
        ["withdrawn", "condition-changed"],
        ["pending", null],
      ],
    );
    // Lifting the reviewed acquisition hold satisfies the technical hold.
    hold = null;
    await run();
    assert.deepEqual(
      rows()
        .filter(({ kind }) => kind === "technical_hold")
        .map(({ status: value, outcome }) => [value, outcome]),
      [["satisfied", "condition-lifted"]],
    );
    // Closing the issue ends its deferral as closed, never as lifted.
    issueState = "CLOSED";
    await run();
    assert.deepEqual(
      rows()
        .filter(({ kind }) => kind === "intentional_deferral")
        .map(({ status: value, outcome }) => [value, outcome]),
      [
        ["satisfied", "condition-lifted"],
        ["withdrawn", "condition-changed"],
        ["withdrawn", "issue-closed"],
      ],
    );
    issueState = "OPEN";
    await run();
    // Only the recorded authority may reconsider a deferral.
    assert.throws(
      () =>
        runSql(
          store.owner,
          `UPDATE portcove_maintenance.reconsiderations SET status = 'satisfied', resolved_at = now(),
             resolution = '{"authority":"technical viability"}'
             WHERE kind = 'intentional_deferral' AND status = 'pending';`,
        ),
      /only by its recorded authority/u,
    );
  },
);

void test("qualification is worded from Core's states without deciding applicability", () => {
  const target = (qualification: Record<string, unknown>) => ({
    presence: "operational",
    declared_platforms: ["windows-x86-64"],
    acquisition_hold: null,
    download_restriction: null,
    targets: [
      {
        platform: "windows-x86-64",
        routes: [],
        provider_resolution_required: false,
        definition_eligibility: "unknown",
        readiness: "unknown",
        qualification: {
          known_failure: false,
          qualified_refs: [],
          evidence_route: "unrecorded",
          offered_artifact: { state: "provider_resolved", route: "install" },
          scopes: [],
          legacy_coverage: [],
          ...qualification,
        },
      },
    ],
  });
  assert.equal(
    qualificationSummary(
      target({
        state: "reviewed_binding_qualified",
        qualified_refs: ["v1.8.3"],
        known_failure: true,
        scopes: [
          { applicability: "reviewed_release_binding", upstream_ref: "v1.8.3", check_version: "a" },
          { applicability: "reviewed_release_binding", upstream_ref: "v1.8.3", check_version: "b" },
        ],
      }) as never,
    ),
    "qualified for reviewed release v1.8.3 on windows-x86-64 only if the provider resolves it; known failure recorded on windows-x86-64; evidence does not record which route it exercised",
  );
  assert.equal(
    qualificationSummary(
      target({
        state: "offered_artifact_qualified",
        qualified_refs: ["v2"],
        offered_artifact: { state: "fixed", route: "install", upstream_ref: "v2" },
      }) as never,
    ),
    "qualified for the offered artifact v2 on windows-x86-64; evidence does not record which route it exercised",
  );
  assert.equal(
    qualificationSummary(
      target({ state: "historical_only", legacy_coverage: ["automated_tested"] }) as never,
    ),
    "historical qualification only on windows-x86-64; legacy port-wide coverage (automated_tested) on windows-x86-64, not artifact-bound",
  );
  assert.equal(
    qualificationSummary(target({ state: "future_state" }) as never),
    "future_state on windows-x86-64; evidence does not record which route it exercised",
  );
  assert.equal(
    qualificationSummary(target({ state: "unqualified" }) as never),
    "no recorded qualification",
  );
  assert.equal(
    qualificationSummary(target({ state: "applicable_not_passed", known_failure: true }) as never),
    "evidence recorded for what is offered on windows-x86-64, none passed; known failure recorded on windows-x86-64; evidence does not record which route it exercised",
  );
  assert.equal(
    qualificationSummary(target({ state: "structural_only" }) as never),
    "structural checks only on windows-x86-64; evidence does not record which route it exercised",
  );
});

void test("the report page filters subjects by text, platform, state, attention and recency", () => {
  const { subjectMatches } = vm.runInNewContext(`${subjectFilterSource}; ({ subjectMatches })`) as {
    subjectMatches: (subject: unknown, filters: unknown, generatedAt: string) => boolean;
  };
  const generated = "2026-11-13T00:00:00.000Z";
  const quiet = {
    subject_key: "port:alpha@linux-x86-64",
    name: "Alpha",
    game: "Shared Game",
    state: "managed-setup.automatic",
    changed_at: "2026-10-01T00:00:00.000Z",
    work: ["#10 (canonical) OPEN · Ready"],
    offered: "managed install on linux-x86-64",
    attention: [],
    next_actions: [],
  };
  const busy = {
    ...quiet,
    subject_key: "port:beta@windows-x86-64",
    name: "Beta",
    state: "external.registration",
    changed_at: "2026-11-12T12:00:00.000Z",
    attention: ["provider-redirect (observe-availability)"],
  };
  const shown = (filters: Record<string, unknown>) =>
    [quiet, busy]
      .filter((subject) => subjectMatches(subject, filters, generated))
      .map(({ name }) => name);
  assert.deepEqual(shown({}), ["Alpha", "Beta"]);
  // Every token must match somewhere in the row, including linked work and offerings.
  assert.deepEqual(shown({ text: "shared #10 READY" }), ["Alpha", "Beta"]);
  assert.deepEqual(shown({ text: "provider-redirect" }), ["Beta"]);
  assert.deepEqual(shown({ text: "alpha missing-token" }), []);
  assert.deepEqual(shown({ platform: "windows-x86-64" }), ["Beta"]);
  assert.deepEqual(shown({ state: "managed-setup.automatic" }), ["Alpha"]);
  assert.deepEqual(shown({ attention: true }), ["Beta"]);
  // A source-wide failed health read alone does not need every port's attention.
  assert.equal(
    subjectMatches(
      { ...quiet, latest_health_gap: "latest read failed: unavailable" },
      { attention: true },
      generated,
    ),
    false,
  );
  assert.equal(
    subjectMatches({ ...quiet, port_health_gap: "stale" }, { attention: true }, generated),
    true,
  );
  assert.deepEqual(shown({ changedWithinDays: 7 }), ["Beta"]);
  // An unparseable change time never counts as recent.
  assert.deepEqual(
    [{ ...busy, changed_at: "never" }].filter((subject) =>
      subjectMatches(subject, { changedWithinDays: 30 }, generated),
    ).length,
    0,
  );
});

void test("managed observation coverage keeps stale or unverified membership out of current counts", () => {
  type CoverageInput = Parameters<typeof managedRouteObservationCoverage>[0][number];
  type CoverageRun = Parameters<typeof managedRouteObservationCoverage>[1][number];
  const goodHash = "a".repeat(64);
  const oldHash = "b".repeat(64);
  const conflictingKey = "c".repeat(64);
  const target = (platform: string, action = "install") => ({
    platform,
    routes: [{ action, offered: true, reason: null }],
    qualification: {
      state: "unknown",
      qualified_refs: [],
      evidence_route: "unrecorded",
      known_failure: false,
      offered_artifact: { state: "provider_resolved" },
      scopes: [],
      legacy_coverage: [],
    },
    provider_resolution_required: true,
    definition_eligibility: "unknown",
    readiness: "unknown",
  });
  const port = (
    id: string,
    offered: [string, string?][],
    candidates: { platform: string; state: string; channel?: string; candidate_key?: string }[],
  ): CoverageInput => ({
    port_key: `port:${id}`,
    definition_sha256: goodHash,
    targets: {
      presence: "operational",
      declared_platforms: offered.map(([platform]) => platform),
      acquisition_hold: null,
      download_restriction: null,
      targets: offered.map(([platform, action]) => target(platform, action)),
    },
    upstream: {
      sources: [
        {
          catalog_definition_sha256: goodHash,
          managed_release_candidates: candidates.map((candidate) => ({
            candidate_key: goodHash,
            ...candidate,
          })),
        },
      ],
    },
  });
  const ports = [
    port(
      "covered",
      [["linux-x86-64"], ["windows-x86-64"]],
      [
        { platform: "linux-x86-64", channel: "rolling", state: "eligible" },
        { platform: "linux-x86-64", channel: "stable", state: "pending", candidate_key: oldHash },
        { platform: "linux-x86-64", channel: "stable", state: "pending", candidate_key: oldHash },
        {
          platform: "linux-x86-64",
          channel: "beta",
          state: "pending",
          candidate_key: conflictingKey,
        },
        {
          platform: "linux-x86-64",
          channel: "beta",
          state: "eligible",
          candidate_key: conflictingKey,
        },
        {
          platform: "linux-x86-64",
          channel: "beta",
          state: "pending",
          candidate_key: conflictingKey,
        },
      ],
    ),
    port(
      "old",
      [["windows-x86-64"]],
      [{ platform: "windows-x86-64", state: "eligible", channel: "stable" }],
    ),
    port("external", [["linux-x86-64", "register_external"]], []),
  ];
  const fixed = port("fixed", [["windows-x86-64"]], []);
  fixed.targets!.targets[0]!.qualification.offered_artifact.state = "fixed";
  ports.push(fixed);
  const run = (source: string, detail: Partial<CoverageRun> = {}): CoverageRun => ({
    source,
    source_revision: "fixture",
    acquisition: 2,
    completed_at: "2026-11-19T20:00:00Z",
    coverage: "complete",
    expected_count: 4,
    observed_count: 4,
    member_count: 4,
    member_digest: goodHash,
    gaps: [],
    ...detail,
  });
  const catalog = run("catalog-records");
  const targets = run("core-target-routes", {
    source_revision: "cli;source=fixture;binding=verified;catalog=verified",
  });
  const upstream = run("upstream-observations", {
    coverage: "partial",
    observed_count: 1,
    member_count: 1,
    member_digest: membershipDigest(new Map([["port:covered", goodHash]])),
    gaps: [{ subject_key: "port:old", code: "scope-changed" }],
  });
  const members = { "port:covered": goodHash, "port:old": oldHash };
  const coverage = managedRouteObservationCoverage(ports, [catalog, targets, upstream], members);
  assert.equal(coverage.offered_managed_platforms, 4);
  assert.equal(coverage.offered_following_platforms, 3);
  assert.equal(coverage.fixed_managed_platforms, 1);
  assert.equal(coverage.platforms_with_candidate_observed, 1);
  assert.deepEqual(coverage.by_platform, [
    { platform: "linux-x86-64", offered: 1, fixed: 0, candidate_observed: 1 },
    { platform: "windows-x86-64", offered: 3, fixed: 1, candidate_observed: 0 },
  ]);
  assert.deepEqual(coverage.gaps, [
    { reason: "no-managed-candidate", offered_platforms: 1 },
    { reason: "scope-changed", offered_platforms: 1 },
  ]);
  assert.deepEqual(coverage.routes, [
    {
      port_key: "port:covered",
      platform: "linux-x86-64",
      evidence: "exact-observation",
      candidates: [
        { candidate_key: goodHash, channel: "rolling", state: "eligible" },
        { candidate_key: oldHash, channel: "stable", state: "pending" },
        { candidate_key: conflictingKey, state: "ambiguous" },
      ],
    },
    {
      port_key: "port:covered",
      platform: "windows-x86-64",
      evidence: "gap",
      reason: "no-managed-candidate",
    },
    { port_key: "port:fixed", platform: "windows-x86-64", evidence: "fixed" },
    { port_key: "port:old", platform: "windows-x86-64", evidence: "gap", reason: "scope-changed" },
  ]);
  // Older target fixtures omit one of the two operation rows. Absence is unknown.
  assert.equal(coverage.catalog_operation_offers_by_platform, null);
  const withDecisions = structuredClone(ports);
  for (const input of withDecisions) {
    for (const target of input.targets!.targets) {
      for (const action of ["install", "register_external"]) {
        if (target.routes.some((route) => route.action === action)) continue;
        const offered = action === "register_external" && input.port_key === "port:covered";
        target.routes.push({ action, offered, reason: offered ? null : "route_not_offered" });
      }
    }
  }
  const held = structuredClone(withDecisions[0]!.targets!.targets[0]!);
  held.platform = "macos-aarch64";
  for (const route of held.routes) {
    route.offered = false;
    route.reason = "route_not_offered";
  }
  withDecisions[0]!.targets!.targets.push(held);
  withDecisions[0]!.targets!.declared_platforms.push(held.platform);
  const operations = managedRouteObservationCoverage(
    withDecisions,
    [catalog, targets, upstream],
    members,
  );
  assert.deepEqual(operations.catalog_operation_offers_by_platform, [
    {
      platform: "linux-x86-64",
      managed_install_only: 0,
      external_registration_only: 1,
      both_operations: 1,
      neither_operation: 0,
      distinct_offered_pairs: 2,
    },
    {
      platform: "macos-aarch64",
      managed_install_only: 0,
      external_registration_only: 0,
      both_operations: 0,
      neither_operation: 1,
      distinct_offered_pairs: 0,
    },
    {
      platform: "windows-x86-64",
      managed_install_only: 2,
      external_registration_only: 0,
      both_operations: 1,
      neither_operation: 0,
      distinct_offered_pairs: 3,
    },
  ]);
  for (const malformed of [undefined, "false"]) {
    const corrupted = structuredClone(withDecisions);
    Object.assign(corrupted[0]!.targets!.targets[0]!.routes[0]!, { offered: malformed });
    assert.equal(
      managedRouteObservationCoverage(corrupted, [catalog, targets, upstream], members)
        .catalog_operation_offers_by_platform,
      null,
    );
  }
  withDecisions[0]!.targets!.declared_platforms.push("unobserved-platform");
  assert.equal(
    managedRouteObservationCoverage(withDecisions, [catalog, targets, upstream], members)
      .catalog_operation_offers_by_platform,
    null,
  );
  const withoutChannel = managedRouteObservationCoverage(
    [
      port("covered", [["linux-x86-64"]], [{ platform: "linux-x86-64", state: "eligible" }]),
      ...ports.slice(1),
    ],
    [catalog, targets, upstream],
    members,
  );
  assert.equal(withoutChannel.platforms_with_candidate_observed, 1);
  assert.deepEqual(withoutChannel.routes?.[0], {
    port_key: "port:covered",
    platform: "linux-x86-64",
    evidence: "exact-observation",
    candidates: [],
  });
  const changed = managedRouteObservationCoverage(
    [{ ...ports[0]!, definition_sha256: oldHash }, ...ports.slice(1)],
    [catalog, targets, upstream],
    members,
  );
  assert.equal(changed.platforms_with_candidate_observed, 0);
  assert.equal(changed.platforms_with_retained_candidate, 1);
  assert.ok(changed.gaps.some(({ reason }) => reason === "definition-scope-unverified"));
  assert.deepEqual(changed.routes?.[0], {
    port_key: "port:covered",
    platform: "linux-x86-64",
    evidence: "gap",
    reason: "definition-scope-unverified",
  });
  const mismatched = managedRouteObservationCoverage(ports, [catalog, targets, upstream], {
    ...members,
    "port:covered": oldHash,
  });
  assert.equal(mismatched.platforms_with_candidate_observed, null);
  assert.deepEqual(mismatched.gaps, [
    { reason: "observer-membership-unverified", offered_platforms: 3 },
  ]);
  assert.ok(mismatched.routes?.every((route) => route.evidence !== "exact-observation"));
  const failed = managedRouteObservationCoverage(
    ports,
    [catalog, targets, { ...upstream, coverage: "failed" }],
    members,
  );
  assert.deepEqual(failed.gaps, [{ reason: "observer-collection-failed", offered_platforms: 3 }]);
  assert.equal(failed.platforms_with_candidate_observed, null);
  assert.ok(
    failed.routes?.every(
      (route) =>
        route.evidence === "fixed" ||
        (route.evidence === "gap" && route.reason === "observer-collection-failed"),
    ),
  );
  const oldProjection = managedRouteObservationCoverage(
    ports,
    [catalog, { ...targets, acquisition: 1 }, upstream],
    members,
  );
  assert.equal(oldProjection.offered_managed_platforms, null);
  assert.equal(oldProjection.catalog_operation_offers_by_platform, null);
  assert.equal(oldProjection.operational_definitions_without_target_projection, 4);
  assert.equal(oldProjection.routes, null);
});

void test("source freshness ages the last good read against the report and flags stale sources", () => {
  const now = new Date("2026-11-13T12:00:00.000Z");
  assert.deepEqual(
    sourceFreshness(
      [
        {
          source: "fresh",
          attempted_at: "2026-11-13T06:00:00.000Z",
          last_good_at: "2026-11-13T06:00:00.000Z",
        },
        // A later failed attempt does not make the facts fresh.
        {
          source: "failing",
          attempted_at: "2026-11-13T06:00:00.000Z",
          last_good_at: "2026-11-11T00:00:00.000Z",
        },
        { source: "never", attempted_at: "2026-11-13T06:00:00.000Z", last_good_at: null },
      ],
      now,
    ).map(({ source, age_hours, stale }) => [source, age_hours, stale]),
    [
      ["fresh", 6, false],
      ["failing", 60, true],
      ["never", null, true],
    ],
  );
  // A verified-only source is as fresh as its latest serving observation;
  // failed attempts (an outage or a failed tool) never make it fresh.
  assert.deepEqual(
    sourceFreshness(
      [
        {
          source: "definition-delivery",
          attempted_at: "2026-11-13T06:00:00.000Z",
          last_good_at: null,
          observed_at: "2026-11-13T06:00:00.000Z",
        },
        {
          source: "definition-delivery",
          attempted_at: "2026-11-13T11:00:00.000Z",
          last_good_at: "2026-11-03T12:00:00.000Z",
          observed_at: "2026-11-03T12:00:00.000Z",
        },
      ],
      now,
    ).map(({ age_hours, observation_age_hours, verified_only, stale }) => [
      age_hours,
      observation_age_hours,
      verified_only,
      stale,
    ]),
    [
      [null, 6, true, false],
      [240, 240, true, true],
    ],
  );
});

void test("each subject names its assessment inputs, when they last changed and what reassesses it", () => {
  assert.deepEqual(
    subjectReassessment({
      platform: "linux-x86-64",
      assessed_at: "2026-11-10T00:00:00Z",
      verified_at: "2026-11-13T00:00:00Z",
      observations: [
        { source: "catalog-records", observed_at: "2026-11-01T00:00:00Z" },
        { source: "core-port-capabilities-linux-x86-64", observed_at: "2026-11-10T00:00:00Z" },
        // Another host's Core output is never this subject's input.
        { source: "core-port-capabilities-windows-x86-64", observed_at: "2026-11-12T00:00:00Z" },
      ],
    }),
    {
      depends_on: ["catalog-records", "core-port-capabilities-linux-x86-64", "assessment policy"],
      catalog_changed_at: "2026-11-01T00:00:00Z",
      core_output_changed_at: "2026-11-10T00:00:00Z",
      inputs_unchanged_since: "2026-11-10T00:00:00Z",
      last_verified_at: "2026-11-13T00:00:00Z",
    },
  );
  assert.equal(reassessmentTriggers.length, 3);
  // Inputs that returned to an earlier value reuse the older assessment: the
  // latest input change, not the assessment time, bounds "unchanged since".
  assert.equal(
    subjectReassessment({
      platform: "linux-x86-64",
      assessed_at: "2026-11-01T00:00:00Z",
      verified_at: "2026-11-13T00:00:00Z",
      observations: [
        { source: "catalog-records", observed_at: "2026-11-01T00:00:00Z" },
        { source: "core-port-capabilities-linux-x86-64", observed_at: "2026-11-12T00:00:00Z" },
      ],
    }).inputs_unchanged_since,
    "2026-11-12T00:00:00Z",
  );
});

/** A stub Core whose "slow" port outlasts a time budget and "huge" port overflows an output budget. */
function budgetStubCli(context: { after: (cleanup: () => void) => void }) {
  const root = mkdtempSync(path.join(os.tmpdir(), "portcove-batch-budget-"));
  const cli = path.join(root, "portcove");
  // A stub Core: "slow" outlasts the time budget and "huge" overflows the output budget
  // whenever they are in the batch; every other port reports normally.
  writeFileSync(
    cli,
    `#!/usr/bin/env node
const args = process.argv.slice(2);
const ports = args.flatMap((arg, index) => (args[index - 1] === "--port" ? [arg] : []));
const finish = () => {
  const reports = ports.map((port_id) => ({ port_id, ok: true, report: { port_id } }));
  const padding = ports.includes("huge") ? "x".repeat(300000) : "";
  process.stdout.write(JSON.stringify({ ok: true, data: { format_version: 1, reports }, padding }));
};
if (ports.includes("slow")) setTimeout(finish, 5000);
else finish();
`,
  );
  chmodSync(cli, 0o755);
  context.after(() => rmSync(root, { recursive: true, force: true }));
  return cli;
}

void test(
  "a batch over its time or output budget is split down to single ports, and a port that still exceeds it is a gap",
  { timeout: 60_000 },
  async (context) => {
    const cli = budgetStubCli(context);
    const splits: number[] = [];
    let largest = 0;
    const results = await coreCapabilitiesMany(cli, ["a", "b", "slow", "c", "huge", "d"], {
      batch: true,
      concurrency: 1,
      budget: { timeoutMs: 1_500, maxBufferBytes: 100_000 },
      onSplit: (ports) => splits.push(ports),
      onOutputBytes: (bytes) => (largest = Math.max(largest, bytes)),
    });
    for (const id of ["a", "b", "c", "d"])
      assert.deepEqual(results.get(id), { ok: true, report: { port_id: id } }, id);
    assert.equal(results.get("slow")?.error?.code, "batch-time-budget");
    assert.equal(results.get("huge")?.error?.code, "batch-output-budget");
    // 6 -> 3 + 3; [a, b, slow] -> [a, b] + [slow]; [c, huge, d] -> [c, huge] + [d]; [c, huge] -> [c] + [huge].
    assert.deepEqual(splits, [6, 3, 3, 2]);
    assert.ok(largest > 0 && largest < 100_000, String(largest));
  },
);

void test(
  "the Core read stops at its deadline and leaves unread ports as gaps",
  { timeout: 60_000 },
  async (context) => {
    const cli = budgetStubCli(context);
    // Past the deadline no process starts at all.
    let processes = 0;
    const none = await coreCapabilitiesMany(cli, ["a", "b"], {
      batch: true,
      concurrency: 1,
      deadlineMs: 0,
      onProcess: () => processes++,
    });
    assert.equal(processes, 0);
    for (const id of ["a", "b"]) assert.equal(none.get(id)?.error?.code, "core-read-deadline");
    // A process running into the deadline is cut at the deadline, not at its own
    // longer budget, and nothing is split or started after it.
    const started = performance.now();
    const cut = await coreCapabilitiesMany(cli, ["a", "slow", "b"], {
      batch: true,
      concurrency: 1,
      budget: { timeoutMs: 30_000, maxBufferBytes: 1_000_000 },
      deadlineMs: 1_500,
    });
    assert.ok(performance.now() - started < 4_000, "the read ends near its deadline");
    for (const id of ["a", "slow", "b"])
      assert.equal(cut.get(id)?.error?.code, "core-read-deadline", id);
    // The fallback that reads one port per process honours the deadline too.
    const fallback = await coreCapabilitiesMany(cli, ["a"], {
      batch: false,
      concurrency: 1,
      deadlineMs: 0,
    });
    assert.equal(fallback.get("a")?.error?.code, "core-read-deadline");
  },
);

void test("selective reassessment reuses only subjects the store did not select", () => {
  const key = "k".repeat(64);
  const now = new Date("2026-11-13T12:00:00Z");
  const base = {
    requested: "changed" as const,
    reuseKey: key,
    history: {
      latest: { coverage: "complete", reuse_key: "o".repeat(64) },
      full_started_at: "2026-11-12T12:00:00Z",
    },
    now,
    due: new Map([["port:c", "scope-changed"]]),
    subjects: [
      { key: "port:a", catalogDigest: "1" },
      { key: "port:b", catalogDigest: "2" },
      { key: "port:c", catalogDigest: "3" },
    ],
    catalogMembers: new Map([
      ["port:a", "1"],
      ["port:b", "changed"],
      ["port:c", "3"],
    ]),
    coreMembers: new Map([
      ["port:a", "x"],
      ["port:b", "y"],
      ["port:c", "z"],
    ]),
  };
  const selective = planReassessment(base);
  assert.equal(selective.reassessment.mode, "selective");
  // A latest run under another base key does not prevent reuse: each subject's
  // own binding decides. The store's selection and the decided baselines both bind.
  assert.deepEqual([...selective.reused], ["port:a"]);
  assert.match(selective.reason, /1 subjects reused.*2 read/u);
  for (const [override, reason] of [
    [{ requested: "full" }, /requested/u],
    [{ reuseKey: null }, /not verified/u],
    [
      { history: { ...base.history, latest: { coverage: "partial", reuse_key: key } } },
      /complete read/u,
    ],
    [{ history: null }, /complete read/u],
    [{ history: { ...base.history, full_started_at: "2026-11-01T00:00:00Z" } }, /7 days/u],
    [{ history: { ...base.history, full_started_at: null } }, /7 days/u],
    [{ due: null }, /selection is unavailable/u],
    [
      {
        due: new Map([
          ["port:a", "clock"],
          ["port:c", "unbound"],
        ]),
      },
      /changed or are due/u,
    ],
    [{ coreMembers: new Map() }, /changed or are due/u],
  ] as const) {
    const plan = planReassessment({ ...base, ...override });
    assert.equal(plan.reassessment.mode, "full", String(reason));
    assert.equal(plan.reused.size, 0);
    assert.match(plan.reason, reason);
  }
  assert.deepEqual(
    dueReasons(
      new Map([
        ["a", "clock"],
        ["b", "clock"],
        ["c", "unbound"],
      ]),
    ),
    {
      clock: 2,
      unbound: 1,
    },
  );
  // A clock-dated observation inside the window is detected (hosted coalescing).
  const catalog = { ports: [{ observations: [{ observed_at: 150 }] }] };
  assert.equal(clockWindowCrossed([catalog], 100, 200), true);
  assert.equal(clockWindowCrossed([catalog], 150, 200), false);
  assert.equal(clockWindowCrossed([catalog], 100, 140), false);
});

void test(
  "a selective run reuses unchanged Core results without re-verifying them",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("selective");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    const head = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim();
    const embedded = (file: string) =>
      createHash("sha256")
        .update(
          execFileSync("git", ["show", `${head}:crates/portcove-core/catalog/${file}`], {
            maxBuffer: 64 * 1024 * 1024,
          }),
        )
        .digest("hex");
    // Scoped keys need the reviewed catalog and listings to be what the binary embeds.
    const producer = {
      source_revision: head,
      features: [],
      embedded_catalog_sha256: embedded("catalog.json"),
      embedded_listings_sha256: embedded("listings.json"),
      catalog_override: false,
    };
    const respond = (core: unknown) =>
      writeFileSync(
        responses,
        JSON.stringify({
          "2ship2harkinian": core,
          "targets:not-a-catalog-port": "not_found",
          producer,
        }),
      );
    const run = (reassess: "full" | "changed") =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        targets: true,
        reassess,
        environment: store.owner,
        runner: "fixture",
      });
    const latestCore = () =>
      JSON.parse(
        runSql(
          store.owner,
          `SELECT row_to_json(r) FROM (SELECT coverage, reassessment, reuse_key, reused_count, observed_count, expected_count
             FROM portcove_maintenance.collection_runs
            WHERE run_id = portcove_maintenance.latest_run('core-port-capabilities-linux-x86-64')) r;`,
        ),
      ) as Record<string, unknown>;
    const verified = () =>
      runSql(
        store.owner,
        `SELECT verified_run_id || ' ' || verified_at FROM portcove_maintenance.subject_current
          WHERE subject_key = 'port:2ship2harkinian@linux-x86-64';`,
      ).trim();
    respond(report("automatic"));
    const first = await run("changed");
    // A clean, committed Core tree is a precondition, asserted rather than skipped.
    assert.notEqual(
      first.reassessment.reuse_key,
      null,
      "reuse needs a verified Core binding: run from a checkout whose Core sources are committed and clean",
    );
    // No earlier complete read: the first run is full and binds each subject's key.
    assert.equal(first.reassessment.mode, "full");
    assert.match(first.reassessment.reason, /complete read/u);
    assert.deepEqual(latestCore(), {
      coverage: "complete",
      reassessment: "full",
      reuse_key: first.reassessment.reuse_key,
      reused_count: 0,
      observed_count: 1,
      expected_count: 1,
    });
    // The stub has no Cargo dep-info: the mechanism is the whole Core tree.
    assert.equal(first.reassessment.mechanism, "whole-tree");
    assert.match(String(first.reassessment.mechanism_reason), /dep-info/u);
    const binding = JSON.parse(
      runSql(
        store.owner,
        `SELECT row_to_json(b) FROM portcove_maintenance.core_reuse_bindings b
          WHERE subject_key = 'port:2ship2harkinian';`,
      ),
    ) as {
      scope_key: string;
      catalog_digest: string;
      content_sha256: string;
      run_id: string;
      visible_until: number | null;
    };
    assert.match(binding.scope_key, /^[0-9a-f]{64}$/u);
    // The store selects only subjects whose key, catalog fact, result or clock moved.
    const source = "core-port-capabilities-linux-x86-64";
    const desired = {
      s: "port:2ship2harkinian",
      k: binding.scope_key,
      c: binding.catalog_digest,
      v: binding.visible_until,
    };
    assert.deepEqual([...reassessmentDue(store.owner, source, [desired])], []);
    assert.deepEqual(
      [
        ...reassessmentDue(store.owner, source, [
          { ...desired, k: "0".repeat(64) },
          { ...desired, s: "port:unbound" },
        ]),
      ],
      [
        ["port:2ship2harkinian", "scope-changed"],
        ["port:unbound", "unbound"],
      ],
    );
    assert.deepEqual(
      [...reassessmentDue(store.owner, source, [{ ...desired, c: "0".repeat(64) }])],
      [["port:2ship2harkinian", "catalog-changed"]],
    );
    // Any other newest visible clock value makes it due, whether the reader's
    // clock is ahead (a later value) or behind (an earlier one or none).
    for (const v of [4_102_444_800, 1, ...(binding.visible_until === null ? [] : [null])])
      assert.deepEqual(
        [...reassessmentDue(store.owner, source, [{ ...desired, v }])],
        [["port:2ship2harkinian", "clock"]],
      );
    // Bindings are written only by their in-progress run and never deleted.
    for (const [statement, pattern] of [
      [
        `UPDATE portcove_maintenance.core_reuse_bindings SET scope_key = repeat('0', 64)
          WHERE subject_key = 'port:2ship2harkinian';`,
        /in-progress run/u,
      ],
      [`DELETE FROM portcove_maintenance.core_reuse_bindings;`, /never deleted/u],
      [`TRUNCATE portcove_maintenance.core_reuse_bindings;`, /never deleted/u],
    ] as const)
      assert.throws(() => runSql(store.owner, statement), pattern);
    const verifiedBefore = verified();
    // Core would now fail on this host; a reused subject is never sent to Core.
    respond("network");
    const second = await run("changed");
    assert.deepEqual(
      [second.reassessment.mode, second.reassessment.reused, second.core_gaps],
      ["selective", 1, 0],
    );
    assert.deepEqual(latestCore(), {
      coverage: "complete",
      reassessment: "selective",
      reuse_key: first.reassessment.reuse_key,
      reused_count: 1,
      observed_count: 1,
      expected_count: 1,
    });
    assert.equal(verified(), verifiedBefore, "reuse never claims a fresh Core verification");
    assert.match(renderHtml(buildReport(store.owner)), /selective: 1 unchanged subjects reused/u);
    // A full read really calls Core: the same failure is now a gap (every subject: failed).
    const third = await run("full");
    assert.equal(third.core_gaps, 1);
    assert.equal(latestCore().coverage, "failed");
    // After a failed run, nothing is reused until a complete read.
    assert.match((await run("changed")).reassessment.reason, /complete read/u);
    // A failed read wrote no binding over the last real read.
    assert.equal(
      runSql(
        store.owner,
        `SELECT run_id FROM portcove_maintenance.core_reuse_bindings
          WHERE subject_key = 'port:2ship2harkinian';`,
      ).trim(),
      binding.run_id,
    );
    // How a run was taken is fixed when it starts, even while it is in progress.
    assert.throws(
      () =>
        runSql(
          store.owner,
          `INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at, reassessment)
             VALUES ('reassessment-fixed', 'reassessment-fixture', 'fixture', now(), 'full');
           UPDATE portcove_maintenance.collection_runs SET reassessment = 'selective'
            WHERE run_id = 'reassessment-fixed';`,
        ),
      /fixed when it starts/u,
    );
  },
);

void test(
  "in dep-info mode a selective run reuses by scoped key, an unchanged read leaves its binding alone, and an older run cannot rebind",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("selective-dep-info");
    migrate(store.owner);
    const { cli, responses } = stubCli(fixture.root);
    const head = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim();
    const embedded = (file: string) =>
      createHash("sha256")
        .update(
          execFileSync("git", ["show", `${head}:crates/portcove-core/catalog/${file}`], {
            maxBuffer: 64 * 1024 * 1024,
          }),
        )
        .digest("hex");
    const producer = {
      source_revision: head,
      features: [],
      embedded_catalog_sha256: embedded("catalog.json"),
      embedded_listings_sha256: embedded("listings.json"),
      catalog_override: false,
    };
    // A fixture dep-info beside the stub CLI naming real, committed build inputs.
    const repository = execFileSync("git", ["rev-parse", "--show-toplevel"], {
      encoding: "utf8",
    }).trim();
    writeFileSync(
      `${cli}.d`,
      `${cli}: ${[
        "crates/portcove-core/src/lib.rs",
        "crates/portcove-core/src/service/capabilities.rs",
        "crates/portcove-core/catalog/catalog.json",
        "crates/portcove-core/catalog/listings.json",
      ]
        .map((file) => path.join(repository, file))
        .join(" ")}\n`,
    );
    const respond = (core: unknown) =>
      writeFileSync(
        responses,
        JSON.stringify({
          "2ship2harkinian": core,
          "targets:not-a-catalog-port": "not_found",
          producer,
        }),
      );
    const run = (reassess: "full" | "changed") =>
      collect({
        cli,
        all: true,
        ports: ["2ship2harkinian"],
        targets: true,
        reassess,
        environment: store.owner,
        runner: "fixture",
      });
    const binding = () =>
      JSON.parse(
        runSql(
          store.owner,
          `SELECT row_to_json(b) FROM portcove_maintenance.core_reuse_bindings b
            WHERE subject_key = 'port:2ship2harkinian';`,
        ),
      ) as Record<string, unknown>;
    respond(report("automatic"));
    const first = await run("changed");
    assert.notEqual(
      first.reassessment.reuse_key,
      null,
      "reuse needs a verified Core binding: run from a checkout whose Core sources are committed and clean",
    );
    assert.equal(first.reassessment.mechanism, "dep-info");
    const bound = binding();
    // An unchanged full read finds the same key, fact, result and clock: the
    // upsert's no-op branch leaves the binding, including its run, untouched.
    await run("full");
    assert.deepEqual(binding(), bound);
    // Core now fails; the subject is reused under its dep-info key without a read.
    respond("network");
    const reused = await run("changed");
    assert.deepEqual(
      [reused.reassessment.mode, reused.reassessment.reused, reused.core_gaps],
      ["selective", 1, 0],
    );
    assert.equal(reused.reassessment.mechanism, "dep-info");
    // A compiled input that differs from the revision falls back to the whole tree.
    writeFileSync(
      `${cli}.d`,
      `${cli}: ${path.join(repository, "crates/portcove-core/src/not-in-the-revision.rs")}\n`,
    );
    respond(report("automatic"));
    assert.equal((await run("changed")).reassessment.mechanism, "whole-tree");
    // The guard refuses a binding from a run that is not newer than the binding's
    // own run, even when admission is bypassed to create such a run.
    const acquisition = Number(
      runSql(
        store.owner,
        `SELECT r.acquisition FROM portcove_maintenance.core_reuse_bindings b
           JOIN portcove_maintenance.collection_runs r ON r.run_id = b.run_id
          WHERE b.subject_key = 'port:2ship2harkinian';`,
      ).trim(),
    );
    assert.throws(
      () =>
        runSql(
          store.owner,
          `ALTER TABLE portcove_maintenance.collection_runs DISABLE TRIGGER collection_runs_admission;
           INSERT INTO portcove_maintenance.collection_runs (run_id, source, runner, started_at, acquisition)
             VALUES ('older-acquisition', 'core-port-capabilities-linux-x86-64', 'fixture', now(), ${acquisition});
           ALTER TABLE portcove_maintenance.collection_runs ENABLE TRIGGER collection_runs_admission;
           UPDATE portcove_maintenance.core_reuse_bindings
              SET run_id = 'older-acquisition',
                  read_at = (SELECT started_at FROM portcove_maintenance.collection_runs
                              WHERE run_id = 'older-acquisition')
            WHERE subject_key = 'port:2ship2harkinian';`,
        ),
      /is newer than run older-acquisition/u,
    );
  },
);

void test(
  "research progress retains precise history, quiet repeats, failures and project opt-outs",
  { skip: server.skip ?? false, timeout: 240_000 },
  async (context) => {
    const { collectProgress } = await import("./upstream-progress.mts");
    const { progressCollectionSql } = await import("./maintenance-progress.mts");
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("progress");
    migrate(store.owner);
    const source = {
      repository: "fixture/project",
      game_key: "fixture-game",
      version: "US",
      provider: "decompdev" as const,
      evidence_url: "https://decomp.dev/fixture/project",
      methodology: "objdiff matched bytes",
      reconsider: {
        condition: "Review the recorded matching milestone hold",
        metric: "matching-code" as const,
        threshold: 90,
      },
    };
    const body = (n: number) =>
      JSON.stringify({
        owner: "fixture",
        repo: "project",
        default_version: "US",
        commit: { sha: "a".repeat(40), timestamp: "2026-11-17T00:00:00Z" },
        measures: { matched_code_percent: n, matched_code: n, total_code: 100 },
      });
    const save = async (n: number, status = 200, optOut = false) => {
      const ticket = acquireCollection(store.owner);
      const collection = await collectProgress([{ ...source, opt_out: optOut }], async () => ({
        status,
        text: body(n),
      }));
      runSql(
        store.owner,
        ["BEGIN;", ...progressCollectionSql(collection, "fixture", ticket), "COMMIT;"].join("\n"),
      );
    };
    const query = (sql: string): unknown => JSON.parse(runSql(store.owner, sql).trim()) as unknown;
    await save(89);
    assert.equal(buildReport(store.owner).progress?.length, 1);
    const original = buildReport(store.owner).progress?.[0]?.checked_at;
    await save(89);
    assert.equal(
      query("SELECT count(*) FROM portcove_maintenance.observations;"),
      1,
      "unchanged content writes no duplicate observations",
    );
    assert.deepEqual(buildDigest(store.owner).entries, []);
    await save(91);
    await save(89);
    assert.equal(query("SELECT count(*) FROM portcove_maintenance.subject_transitions;"), 3);
    assert.equal(buildDigest(store.owner).entries.length, 2);
    assert.equal(buildDigest(store.owner).entries.at(-1)?.returns_to_earlier_result, true);
    const good = buildReport(store.owner).progress?.[0]?.checked_at;
    await save(50, 503);
    assert.equal(
      buildReport(store.owner).progress?.[0]?.checked_at,
      good,
      "failed source does not refresh last good observation",
    );
    assert.equal(buildReport(store.owner).progress?.[0]?.metrics[0]?.numerator, "89");
    assert.ok(original);
    await save(50, 200, true);
    assert.deepEqual(buildReport(store.owner).progress, []);
    assert.deepEqual(
      buildDigest(store.owner).entries,
      [],
      "opt-out suppresses pending historical notifications",
    );
    assert.doesNotMatch(
      renderHtml(buildReport(store.owner)),
      /fixture\/project/u,
      "opted-out progress does not leak through history rendering",
    );
  },
);

void test("scheduled artwork health binds exact current references and keeps unavailable rows out of facts", async () => {
  const { artworkHealthInventory, artworkHealthProducer, projectArtworkHealth } =
    await import("./maintenance-artwork-health.mts");
  const revision = "a".repeat(40);
  const environment = {
    GITHUB_REPOSITORY: "boburning/portcove",
    GITHUB_WORKFLOW_REF:
      "boburning/portcove/.github/workflows/maintenance-inventory.yml@refs/heads/main",
    GITHUB_WORKFLOW_SHA: revision,
    GITHUB_EVENT_NAME: "schedule",
    GITHUB_REF: "refs/heads/main",
    GITHUB_SHA: revision,
    GITHUB_RUN_ID: "10",
    GITHUB_RUN_ATTEMPT: "1",
  };
  const producer = artworkHealthProducer(environment, revision);
  assert.throws(() =>
    artworkHealthProducer({ ...environment, GITHUB_EVENT_NAME: "workflow_dispatch" }, revision),
  );
  // The `purpose: daily` dispatch is the same appointed run (#9713).
  assert.deepEqual(
    artworkHealthProducer(
      {
        ...environment,
        GITHUB_EVENT_NAME: "workflow_dispatch",
        PORTCOVE_MAINTENANCE_DAILY: "true",
      },
      revision,
    ),
    producer,
  );
  assert.throws(() =>
    artworkHealthProducer(
      { ...environment, GITHUB_EVENT_NAME: "push", PORTCOVE_MAINTENANCE_DAILY: "true" },
      revision,
    ),
  );
  assert.throws(() =>
    artworkHealthProducer({ ...environment, GITHUB_WORKFLOW_REF: "another-workflow" }, revision),
  );
  const artwork = (image_id: string, image_sha256: string) => ({
    game_id: 12,
    cover_id: 5,
    image_id,
    image_sha256,
    game_slug: "reviewed-game",
    match_kind: "port",
  });
  const approved = "a".repeat(64);
  const observed = "b".repeat(64);
  const inventory = artworkHealthInventory({
    listings: [
      { id: "good", artwork: artwork("same", approved) },
      { id: "different", artwork: artwork("same", observed) },
      { id: "gone", artwork: artwork("gone", approved) },
      { id: "unavailable", artwork: artwork("unavailable", approved) },
      { id: "without-cover" },
    ],
  });
  assert.equal(inventory.rows, 4);
  assert.equal(inventory.images.size, 3);
  const now = Date.parse("2026-11-18T05:00:00Z");
  const context = { inventory, listingsSha256: approved, cliSha256: observed, producer, now };
  const receipt = {
    format: 1,
    authority: "none",
    producer,
    listings_sha256: approved,
    cli_sha256: observed,
    observed_at: new Date(now).toISOString(),
    images: [
      { image_id: "gone", status: "gone" },
      {
        image_id: "same",
        status: "read",
        content: { sha256: approved, bytes: 10, width: 264, height: 352 },
      },
      { image_id: "unavailable", status: "unavailable" },
    ],
  };
  const admitted = projectArtworkHealth(receipt, context);
  assert.deepEqual(admitted.counts, {
    unchanged: 1,
    mismatch: 1,
    gone: 1,
    unavailable: 1,
    deferred: 0,
  });
  assert.equal(admitted.complete, false);
  assert.deepEqual(
    [...admitted.facts.keys()],
    ["port:gone@gone", "port:good@same", "port:different@same"],
  );
  assert.deepEqual(
    admitted.gaps.map(({ subject_key }) => subject_key),
    ["port:unavailable@unavailable"],
  );
  assert.throws(() => projectArtworkHealth(receipt, { ...context, now: now + 7_200_001 }));
  assert.throws(() => projectArtworkHealth({ ...receipt, listings_sha256: observed }, context));
  assert.throws(() =>
    projectArtworkHealth({ ...receipt, producer: { ...producer, run: "11" } }, context),
  );
  assert.throws(() =>
    projectArtworkHealth({ ...receipt, images: receipt.images.slice(0, 2) }, context),
  );

  for (const status of [["gone"], { status: "deferred" }, 0, null, "unknown"]) {
    const images = [{ ...receipt.images[0], status }, ...receipt.images.slice(1)];
    assert.throws(
      () => projectArtworkHealth({ ...receipt, images }, context),
      /invalid image status/u,
    );
  }

  const budgetIds = ["covera", "coverb", "coverc", "coverd", "covere"];
  const budgetInventory = artworkHealthInventory({
    listings: [
      ...budgetIds.map((id) => ({ id, artwork: artwork(id, approved) })),
      { id: "shared-cover", artwork: artwork("covera", approved) },
    ],
  });
  const budgetContext = { ...context, inventory: budgetInventory };
  const decodedImage = { sha256: approved, bytes: 16 * 1024 * 1024, width: 264, height: 352 };
  const boundaryImages = [
    ...budgetIds
      .slice(0, 4)
      .map((image_id) => ({ image_id, status: "read", content: decodedImage })),
    { image_id: "covere", status: "deferred" },
  ];
  assert.equal(
    projectArtworkHealth({ ...receipt, images: boundaryImages }, budgetContext).counts.unchanged,
    5,
  );
  const overBudgetImages = [
    ...boundaryImages.slice(0, 4),
    { image_id: "covere", status: "read", content: { ...decodedImage, bytes: 1 } },
  ];
  assert.throws(
    () => projectArtworkHealth({ ...receipt, images: overBudgetImages }, budgetContext),
    /exceeds the validated image byte budget/u,
  );

  const sql = collectionSql({
    mode: "all",
    revision,
    cliSha256: observed,
    apiSchema: 1,
    runner: "fixture",
    startedAt: receipt.observed_at,
    platform: "linux-x86-64",
    subjects: [],
    artworkHealth: admitted,
    latest: {
      catalog: new Map(),
      core: new Map(),
      artworkHealth: new Map([["port:unavailable@unavailable", approved]]),
    },
  });
  assert.match(sql, /cover-artwork-health/);
  assert.match(sql, /"status":"gone"/);
  assert.match(sql, /"status":"mismatch"/);
  assert.match(sql, /coverage = 'partial'/);
  assert.doesNotMatch(sql, /VALUES[^\n]*port:unavailable@unavailable/);
});

void test("credential-free fixed CDN health rotates a complete stable image inventory", async () => {
  const { artworkHealthInventory, artworkHealthWindow, observeArtworkWindow } =
    await import("./maintenance-artwork-health.mts");
  const { createIgdbInspector } = await import("./inspect-igdb-artwork.mts");
  const inventories = artworkHealthInventory({
    listings: Array.from({ length: 140 }, (_, index) => ({
      id: "port-" + index,
      artwork: {
        game_id: index + 1,
        cover_id: index + 1,
        image_id: "cover" + index,
        image_sha256: "a".repeat(64),
        game_slug: "game-" + index,
        match_kind: "port",
      },
    })),
  });
  const day = 86_400_000;
  const windows = [0, 1, 2].map((date) => artworkHealthWindow(inventories, date * day));
  assert.deepEqual(
    windows.map((window) => window.ids.length),
    [64, 64, 12],
  );
  assert.equal(new Set(windows.flatMap((window) => window.ids)).size, 140);
  assert.deepEqual(artworkHealthWindow(inventories, day * 3), windows[0]);

  const inspector = createIgdbInspector(
    undefined,
    () => ({
      format: "jpeg",
      validator: "portcove-core",
      width: 264,
      height: 352,
    }),
    async (url) => {
      assert.match(url, /^https:\/\/images\.igdb\.com\//u);
      if (url.endsWith("/gone.jpg")) return new Response(null, { status: 410 });
      if (url.endsWith("/unavailable.jpg")) return new Response(null, { status: 404 });
      return new Response("jpeg fixture", {
        status: 200,
        headers: { "content-type": "image/jpeg" },
      });
    },
  );
  const results = await observeArtworkWindow(
    ["gone", "unavailable", "read"],
    inspector,
    new AbortController().signal,
  );
  assert.deepEqual(
    results.map(({ status }) => status),
    ["gone", "unavailable", "read"],
  );
  assert.equal(inspector.providerMetrics.authentication_requests, 0);
  assert.equal(inspector.providerMetrics.game_requests, 0);
  assert.equal(inspector.providerMetrics.image_requests, 3);
});

void test(
  "partial CDN windows leave prior good observations intact in the maintenance store",
  { skip: server.skip ?? false, timeout: 240_000 },
  (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("artwork-health");
    migrate(store.owner);
    const revision = "a".repeat(40);
    const earlier = { status: "unchanged", artwork: { image_sha256: "b".repeat(64) } };
    const later = { status: "gone", artwork: { image_sha256: "c".repeat(64) } };
    const insert = (
      artworkHealth: NonNullable<Parameters<typeof collectionSql>[0]["artworkHealth"]>,
      previous = new Map<string, string>(),
    ) =>
      runSql(
        store.owner,
        collectionSql({
          mode: "all",
          revision,
          cliSha256: revision.padEnd(64, "a"),
          apiSchema: 1,
          runner: "fixture",
          startedAt: new Date().toISOString(),
          platform: "linux-x86-64",
          subjects: [],
          artworkHealth,
          latest: { catalog: new Map(), core: new Map(), artworkHealth: previous },
        }),
      );
    insert({
      revision: "scheduled-artwork-health:1-1",
      complete: false,
      expected: 2,
      gaps: [],
      facts: new Map([["port:first@first", earlier]]),
    });
    insert(
      {
        revision: "scheduled-artwork-health:2-1",
        complete: false,
        expected: 2,
        facts: new Map([["port:second@second", later]]),
        gaps: [
          {
            subject_key: "port:first@first",
            code: "unavailable",
            message: "No admitted image observation",
          },
        ],
      },
      new Map([
        ["port:first@first", createHash("sha256").update(canonicalJson(earlier)).digest("hex")],
      ]),
    );
    const restored = {
      ...later,
      status: "unchanged",
      content: { sha256: later.artwork.image_sha256, bytes: 10, width: 264, height: 352 },
    };
    insert(
      {
        revision: "scheduled-artwork-health:3-1",
        complete: false,
        expected: 2,
        gaps: [],
        facts: new Map([["port:second@second", restored]]),
      },
      new Map([
        ["port:second@second", createHash("sha256").update(canonicalJson(later)).digest("hex")],
      ]),
    );
    const rows = runSql(
      store.owner,
      `
      SELECT subject_key || ':' || (payload ->> 'status')
      FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r USING (run_id)
      WHERE r.source = 'cover-artwork-health'
      ORDER BY subject_key, observation_id;
    `,
    )
      .trim()
      .split("\n");
    assert.deepEqual(rows, [
      "port:first@first:unchanged",
      "port:second@second:gone",
      "port:second@second:unchanged",
    ]);
    const latest = runSql(
      store.owner,
      `SELECT m.subject_key || ':' || m.content_sha256
        FROM portcove_maintenance.run_members(
          portcove_maintenance.latest_run('cover-artwork-health')
        ) m
        ORDER BY m.subject_key;`,
    ).trim();
    assert.deepEqual(latest.split("\n"), [
      "port:first@first:" + createHash("sha256").update(canonicalJson(earlier)).digest("hex"),
      "port:second@second:" + createHash("sha256").update(canonicalJson(restored)).digest("hex"),
    ]);
  },
);

void test("scheduled retained media health shares fixed variants while distinguishing exact roles", async () => {
  const { mediaHealthInventory, observeMediaArtworkWindow, projectMediaArtworkHealth } =
    await import("./maintenance-artwork-health.mts");
  const { createIgdbInspector } = await import("./inspect-igdb-artwork.mts");
  const body = "bounded image";
  const digest = createHash("sha256").update(body).digest("hex");
  const asset = (role: string, variant: string, kind: string, name: string, sha256 = digest) => ({
    role,
    sha256,
    url: "https://images.igdb.com/igdb/image/upload/t_" + variant + "/" + name + ".png",
    igdb: { game_id: 8, record_id: 9, image_id: name, kind },
  });
  const inventory = mediaHealthInventory({
    listings: [
      {
        id: "ordinary",
        media: [
          asset("header", "720p", "artwork", "shared"),
          asset("key_art", "720p", "artwork", "shared", "a".repeat(64)),
          asset("logo", "logo_med_2x", "logo", "shared"),
          asset("screenshot", "720p", "screenshot", "unavailable"),
          asset("logo", "720p", "logo", "wrongvariant"),
          { ...asset("logo", "logo_med_2x", "logo", "wronghost"), url: "https://example.invalid/" },
        ],
      },
      {
        id: "excluded",
        implementation: {
          dependencies: [{ kind: "runtime", project_url: "https://github.com/scummvm/scummvm" }],
        },
        media: [asset("logo", "logo_med_2x", "logo", "excluded")],
      },
    ],
  });
  const visited: string[] = [];
  const inspector = createIgdbInspector(
    undefined,
    () => ({ format: "png", validator: "portcove-core", width: 300, height: 200 }),
    async (url) => {
      assert.match(url, /^https:\/\/images\.igdb\.com\//u);
      visited.push(url);
      if (url.endsWith("/t_logo_med_2x/shared.png")) return new Response(null, { status: 410 });
      if (url.endsWith("/t_720p/unavailable.png")) return new Response(null, { status: 404 });
      return new Response(body, { headers: { "content-type": "image/png" } });
    },
  );
  const observed = await observeMediaArtworkWindow(
    inventory,
    inspector,
    new AbortController().signal,
    0,
  );
  assert.equal(visited.length, 3);
  assert.equal(observed.window.eligible, 3);
  assert.equal(observed.image_bytes, Buffer.byteLength(body));
  assert.equal(inspector.providerMetrics.authentication_requests, 0);
  assert.deepEqual(
    observed.images.map(({ target, roles }) => [target, roles]),
    [
      [
        "720p/shared",
        [
          { role: "header", state: "unchanged" },
          { role: "key_art", state: "mismatch" },
        ],
      ],
      ["720p/unavailable", [{ role: "screenshot", state: "unavailable" }]],
      ["logo_med_2x/shared", [{ role: "logo", state: "gone" }]],
    ],
  );
  const producer = { workflow: "fixture", run: "1", attempt: "1", revision: "a".repeat(40) };
  const context = { inventory, listingsSha256: digest, cliSha256: digest, producer, now: 0 };
  const receipt = {
    format: 1,
    authority: "none",
    producer,
    listings_sha256: digest,
    cli_sha256: digest,
    observed_at: new Date(0).toISOString(),
    retry_at: null,
    ...observed,
  };
  const projected = projectMediaArtworkHealth(receipt, context);
  assert.equal(projected.expected, 3);
  assert.equal(projected.complete, false);
  assert.deepEqual(projected.counts, {
    unchanged: 1,
    mismatch: 1,
    gone: 1,
    unavailable: 1,
    deferred: 0,
  });
  assert.deepEqual(
    [...projected.facts.keys()],
    ["artwork:720p/shared", "artwork:logo_med_2x/shared"],
  );
  assert.deepEqual(
    projected.gaps.map(({ subject_key }) => subject_key),
    ["artwork:720p/unavailable"],
  );
  assert.throws(
    () => projectMediaArtworkHealth({ ...receipt, listings_sha256: "b".repeat(64) }, context),
    /Unbound media health report/u,
  );
  assert.throws(
    () => projectMediaArtworkHealth({ ...receipt, images: observed.images.toReversed() }, context),
    /committed image window/u,
  );
  assert.throws(
    () =>
      projectMediaArtworkHealth(
        { ...receipt, images: [{ ...observed.images[0], roles: [] }, ...observed.images.slice(1)] },
        context,
      ),
    /committed artwork roles/u,
  );
  assert.throws(
    () => projectMediaArtworkHealth({ ...receipt, image_bytes: 0 }, context),
    /validated image budget/u,
  );
  const logo = {
    ...observed.images[2],
    status: "read",
    content: { sha256: digest, bytes: Buffer.byteLength(body), width: 568, height: 320 },
    roles: [{ role: "logo", state: "unchanged" }],
  };
  const logoReceipt = { ...receipt, image_bytes: 2 * Buffer.byteLength(body) };
  assert.doesNotThrow(() =>
    projectMediaArtworkHealth(
      { ...logoReceipt, images: [...observed.images.slice(0, 2), logo] },
      context,
    ),
  );
  assert.throws(
    () =>
      projectMediaArtworkHealth(
        {
          ...logoReceipt,
          images: [
            ...observed.images.slice(0, 2),
            { ...logo, content: { ...logo.content, width: 569 } },
          ],
        },
        context,
      ),
    /invalid Core content evidence/u,
  );
  assert.doesNotThrow(() =>
    projectMediaArtworkHealth({ ...receipt, image_bytes: 18 * 1024 * 1024 }, context),
  );
  const closed = await observeMediaArtworkWindow(inventory, inspector, AbortSignal.abort(), 0);
  assert.equal(visited.length, 3);
  assert.ok(closed.images.every(({ status }) => status === "deferred"));
  assert.throws(
    () => projectMediaArtworkHealth({ ...receipt, ...closed }, context),
    /inconsistent image accounting/u,
  );
  assert.doesNotThrow(() =>
    projectMediaArtworkHealth(
      { ...receipt, ...closed, image_requests: 0, image_bytes: 0 },
      context,
    ),
  );
});

void test("scheduled artwork health skips Core validation after the phase deadline", async (context) => {
  const { createCoreImageValidator } = await import("./inspect-igdb-artwork.mts");
  const scratch = mkdtempSync(path.join(os.tmpdir(), "portcove-validator-deadline-"));
  context.after(() => rmSync(scratch, { recursive: true, force: true }));
  const executable = path.join(scratch, "validator-fixture");
  writeFileSync(executable, "this fixture must never execute");
  const validate = createCoreImageValidator(executable, scratch);
  assert.throws(
    () => validate(Buffer.from("ignored"), performance.now() - 1),
    /Core image validation deadline reached/u,
  );
  const root = readdirSync(scratch).find((name) => name.startsWith("core-image-validation-"));
  assert.ok(root);
  assert.deepEqual(readdirSync(path.join(scratch, root)), [
    process.platform === "win32" ? "validator.exe" : "validator",
  ]);
});

void test(
  "scheduled media health retains current facts through a provider outage and unchanged replay",
  { skip: server.skip ?? false, timeout: 240_000 },
  (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("media-health");
    migrate(store.owner);
    const target = "720p/shared";
    const key = "artwork:" + target;
    const first = {
      status: "read",
      target,
      image_id: "shared",
      content: { sha256: "a".repeat(64), width: 400, height: 300, bytes: 10 },
    };
    const contentHash = createHash("sha256").update(canonicalJson(first)).digest("hex");
    const insert = (
      attempt: number,
      facts: ReadonlyMap<string, unknown>,
      previous: ReadonlyMap<string, string>,
    ) =>
      runSql(
        store.owner,
        collectionSql({
          mode: "all",
          revision: "a".repeat(40),
          cliSha256: "a".repeat(64),
          apiSchema: 1,
          runner: "fixture",
          startedAt: new Date().toISOString(),
          platform: "linux-x86-64",
          subjects: [],
          mediaArtworkHealth: {
            revision: `scheduled-media-health:${attempt}-1`,
            complete: facts.size > 0,
            expected: 1,
            facts,
            gaps: facts.size
              ? []
              : [{ subject_key: key, code: "unavailable", message: "provider unavailable" }],
          },
          latest: { catalog: new Map(), core: new Map(), mediaArtworkHealth: previous },
        }),
      );
    const accepted = new Map([[key, first]]);
    const previous = new Map([[key, contentHash]]);
    insert(1, accepted, new Map());
    insert(2, new Map(), previous);
    insert(3, accepted, previous);
    assert.equal(
      runSql(
        store.owner,
        `
      SELECT count(*) FROM portcove_maintenance.observations o
      JOIN portcove_maintenance.collection_runs r USING (run_id)
      WHERE r.source = 'media-artwork-health';
    `,
      ).trim(),
      "1",
    );
    assert.equal(
      runSql(
        store.owner,
        `
      SELECT content_sha256 FROM portcove_maintenance.run_members(
        portcove_maintenance.latest_run('media-artwork-health')
      );
    `,
      ).trim(),
      contentHash,
    );
  },
);

void test("the released client's adopted catalog is one observation; an unknown stays a gap", () => {
  const observation = (overrides: Record<string, unknown> = {}) => ({
    reader: {
      version: "0.1.0-preview.28",
      tag: "nightly-0.1.0-preview.28",
      archive_sha256: "a".repeat(64),
    },
    refresh: { ok: true, code: null, message: null },
    listing: {
      delivery_schema: 1,
      revision: 143,
      selected: true,
      listing_count: 3152,
      fallback_code: null,
      listing_manifest: { selected: true },
    },
    delivery: verifiedDelivery([{ stable_id: "alpha", revision: 3, target: "sha256/a.json" }]),
    ...overrides,
  });
  const verified = releasedClientFacts(observation());
  assert.deepEqual(verified.gaps, []);
  assert.equal(verified.expected, 1);
  assert.equal(
    verified.revision,
    "released-client;version=0.1.0-preview.28;listing=143;timestamp=7",
  );
  assert.deepEqual(verified.facts.get("client:preview"), {
    reader: observation().reader,
    listing: {
      revision: 143,
      selected: true,
      listing_count: 3152,
      carrier: "manifest",
      fallback_code: null,
    },
    definitions: {
      serving: "verified",
      timestamp_version: 7,
      index_sha256: "e".repeat(64),
      revisions: { "definition:official/alpha": 3 },
    },
  });
  // The definition location's serving status is part of the observation: the
  // adopted listing revision is still recorded.
  for (const [delivery, serving] of [
    [unverifiedDelivery("not_served"), "not_served"],
    [
      { ...unverifiedDelivery("expired"), serving: "requires_newer_portcove" },
      "requires_newer_portcove",
    ],
    [null, "unreadable"],
  ] as const) {
    const result = releasedClientFacts(observation({ delivery }));
    assert.deepEqual(result.gaps, [], serving);
    assert.equal(
      result.revision,
      `released-client;version=0.1.0-preview.28;listing=143;definitions=${serving}`,
    );
    const fact = result.facts.get("client:preview") as { definitions: { serving: string } };
    assert.equal(fact.definitions.serving, serving);
  }
  // A 1.x release is a supported identity.
  assert.deepEqual(
    releasedClientFacts(
      observation({
        reader: { version: "1.2.0", tag: "v1.2.0", archive_sha256: "a".repeat(64) },
      }),
    ).gaps,
    [],
  );
  // Each unknown input is that run's gap with no fact, never a zero.
  for (const [overrides, code] of [
    [
      { refresh: { ok: false, code: "listing_unreachable", message: "offline" } },
      "refresh-refused",
    ],
    [{ listing: null }, "listing-unreadable"],
    [{ listing: { revision: "143", selected: true, listing_count: 1 } }, "listing-unreadable"],
    [{ listing: { revision: null, selected: false, listing_count: 0 } }, "listing-unreadable"],
  ] as const) {
    const result = releasedClientFacts(observation(overrides));
    assert.equal(result.facts.size, 0, code);
    assert.equal(result.expected, null);
    assert.equal(result.gaps[0]?.code, code);
    assert.equal(result.gaps[0]?.subject_key, "source:released-client");
  }
  // An unidentifiable reader is refused outright.
  assert.throws(
    () =>
      releasedClientFacts(observation({ reader: { version: "x", tag: "", archive_sha256: "" } })),
    /Unsupported released client identity/u,
  );
});

void test("a released-client run records one observation, or a failed run that keeps the last", () => {
  const base = {
    mode: "all" as const,
    revision: "a".repeat(40),
    cliSha256: "b".repeat(64),
    apiSchema: 1,
    runner: "fixture",
    startedAt: "2026-12-01T00:00:00.000Z",
    platform: "linux-x86-64",
    subjects: [],
  };
  const verified = collectionSql({
    ...base,
    releasedClient: {
      revision: "released-client;version=0.1.0-preview.28;listing=143;timestamp=1",
      facts: new Map([["client:preview", { listing: { revision: 143 } }]]),
      gaps: [],
      expected: 1,
    },
    latest: { catalog: new Map(), core: new Map(), releasedClient: new Map() },
  });
  assert.match(verified, /'released-client'/u);
  assert.match(verified, /client:preview/u);
  assert.match(verified, /coverage = 'complete'/u);
  const failed = collectionSql({
    ...base,
    releasedClient: {
      revision: "released-client;unavailable",
      facts: new Map(),
      gaps: [{ subject_key: "source:released-client", code: "unavailable", message: "offline" }],
      expected: null,
    },
    latest: {
      catalog: new Map(),
      core: new Map(),
      releasedClient: new Map([["client:preview", "c".repeat(64)]]),
    },
  });
  assert.match(failed, /coverage = 'failed'/u);
  // A failed run never records the subject as gone.
  assert.doesNotMatch(failed, /client:preview/u);
  assert.throws(
    () =>
      collectionSql({
        ...base,
        mode: "catalog-only" as never,
        releasedClient: { revision: "r", facts: new Map(), gaps: [], expected: 0 },
      }),
    /requires --all/u,
  );
});

void test("the released client provisions its authority, then refreshes from the appointed location", async () => {
  const plan = "f".repeat(64);
  const run = (refusals: Record<string, string> = {}) => {
    const calls: string[][] = [];
    const runner = async (args: string[]) => {
      calls.push(args);
      const key = args.slice(1).join(" ");
      const refusal = Object.entries(refusals).find(([prefix]) => key.startsWith(prefix));
      if (refusal) return { ok: false, error: { code: refusal[1], message: "refused" } };
      if (key === "definition-authority") return { ok: true, data: { expected_plan: plan } };
      if (key === "listing-status")
        return { ok: true, data: { revision: 143, selected: true, listing_count: 3 } };
      if (key === "inspect-definition-delivery")
        return { ok: true, data: unverifiedDelivery("not_served") };
      return { ok: true, data: {} };
    };
    return { calls, runner };
  };
  const ok = run();
  const observed = await observeReleasedClient(ok.runner);
  assert.deepEqual(ok.calls, [
    ["catalog", "definition-authority"],
    ["catalog", "definition-authority", "--apply", "--expected-plan", plan, "--yes"],
    [
      "catalog",
      "listing-refresh",
      "--metadata-base-url",
      officialMetadataLocation,
      "--targets-base-url",
      officialTargetsLocation,
    ],
    ["catalog", "listing-status"],
    ["catalog", "inspect-definition-delivery"],
  ]);
  assert.deepEqual(observed.refresh, { ok: true, code: null, message: null });
  assert.deepEqual(observed.listing, { revision: 143, selected: true, listing_count: 3 });
  // The first refused step is the observation's refusal; no status is read after it.
  for (const [step, code] of [
    ["definition-authority --apply", "conflict"],
    ["listing-refresh", "usage"],
  ] as const) {
    const refused = run({ [step]: code });
    const result = await observeReleasedClient(refused.runner);
    assert.deepEqual(result.refresh, { ok: false, code, message: "refused" }, step);
    assert.equal(result.listing, null);
    assert.ok(!refused.calls.some((args) => args[1] === "listing-status"));
  }
});

void test("a downloaded client never receives the collector's credentials", () => {
  const environment = clientEnvironment(
    {
      PATH: "/usr/bin",
      HTTPS_PROXY: "http://proxy.test:8080",
      SSL_CERT_FILE: "/etc/ca.pem",
      PORTCOVE_MAINTENANCE_DATABASE_URL: "postgres://secret",
      PORTCOVE_NEON_METER_TOKEN: "secret",
      GH_TOKEN: "secret",
      PORTCOVE_ROADMAP_GH_TOKEN: "secret",
      HOME: "/home/collector",
    },
    "/private/root",
  );
  assert.deepEqual(environment, {
    PATH: "/usr/bin",
    HTTPS_PROXY: "http://proxy.test:8080",
    SSL_CERT_FILE: "/etc/ca.pem",
    TMPDIR: "/private/root",
  });
});

void test("green main CI dispatches the daily maintenance operation only when due, and the run re-checks (#9713)", async () => {
  type Step = {
    id?: string;
    if?: string;
    uses?: string;
    env?: Record<string, string>;
    with: { script: string };
  };
  const dispatcher = parse(
    readFileSync(".github/workflows/maintenance-inventory-due.yml", "utf8"),
  ) as {
    on: Record<string, unknown>;
    permissions: unknown;
    concurrency: { "cancel-in-progress": boolean };
    jobs: Record<string, { if: string; permissions: unknown; steps: Step[] }>;
  };
  const workflow = parse(readFileSync(".github/workflows/maintenance-inventory.yml", "utf8")) as {
    jobs: Record<
      string,
      {
        if?: string;
        needs?: string | string[];
        permissions?: unknown;
        outputs?: Record<string, string>;
        steps?: Step[];
      }
    >;
  };
  assert.deepEqual(dispatcher.on, {
    workflow_run: { workflows: ["CI"], types: ["completed"], branches: ["main"] },
  });
  assert.deepEqual(dispatcher.permissions, {});
  assert.equal(dispatcher.concurrency["cancel-in-progress"], false);
  assert.deepEqual(Object.keys(dispatcher.jobs), ["dispatch"]);
  const job = dispatcher.jobs.dispatch!;
  assert.equal(
    job.if.replace(/\s+/gu, " ").trim(),
    "github.repository == 'boburning/portcove' && github.ref == 'refs/heads/main' && github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push' && github.event.workflow_run.head_branch == 'main' && github.event.workflow_run.head_repository.full_name == github.repository",
  );
  assert.deepEqual(job.permissions, { actions: "write" });
  assert.doesNotMatch(
    JSON.stringify(dispatcher),
    /actions\/checkout|secrets\.|\$\{\{ github\.event\.workflow_run\.[a-z_]+ \}\}/u,
  );
  const [gate, dispatch] = job.steps;
  assert.equal(job.steps.length, 2);
  for (const step of job.steps)
    assert.match(step.uses ?? "", /^actions\/github-script@[a-f0-9]{40}$/u);
  assert.deepEqual(gate!.env, { PERIOD_HOURS: "20", UNREADABLE: "not-due" });
  assert.equal(dispatch!.if, "steps.due.outputs.due == 'true'");

  // The run's own `due` job runs the identical gate before any daily work.
  const due = workflow.jobs.due!;
  assert.equal(Object.keys(workflow.jobs)[0], "due");
  assert.deepEqual(due.permissions, { actions: "read" });
  assert.equal(due.outputs?.daily, "${{ steps.due.outputs.due == 'true' && 'true' || 'false' }}");
  const inRun = due.steps![0]!;
  assert.equal(inRun.if, "(github.event_name == 'schedule' || inputs.purpose == 'daily')");
  assert.deepEqual(inRun.env, {
    PERIOD_HOURS: "20",
    SELF_RUN_ID: "${{ github.run_id }}",
    UNREADABLE: "due",
  });
  assert.equal(inRun.with.script, gate!.with.script);
  const { dailyMaintenanceTitle } = await import("./maintenance-daily-run.mts");
  assert.ok(gate!.with.script.includes(`const title = "${dailyMaintenanceTitle}";`));
  // Every job with daily work needs `due` and reads its output.
  for (const [name, definition] of Object.entries(workflow.jobs)) {
    const text = JSON.stringify(definition);
    if (name === "due" || !text.includes("needs.due.outputs.daily")) continue;
    assert.ok([definition.needs].flat().includes("due"), name);
  }
  for (const name of [
    "reconcile-intake-receipts",
    "collect",
    "discover",
    "deliver-digest",
    "resume-intake-audits",
  ])
    assert.match(
      JSON.stringify(workflow.jobs[name]),
      /needs\.due\.outputs\.daily == 'true'/u,
      name,
    );

  const now = Date.now();
  const hoursAgo = (hours: number) => new Date(now - hours * 3600 * 1000).toISOString();
  const run = (fields: Record<string, unknown>) => ({
    id: 7,
    path: ".github/workflows/maintenance-inventory.yml",
    head_repository: { full_name: "boburning/portcove" },
    head_branch: "main",
    event: "schedule",
    display_title: "Maintenance inventory",
    status: "completed",
    created_at: hoursAgo(1),
    ...fields,
  });
  const execute = async (
    step: Step,
    runs: Record<string, unknown>[] | Error,
    options: {
      env?: Record<string, string>;
      state?: string;
      total?: number;
      worked?: Record<number, string | null>;
    } = {},
  ) => {
    const calls: { listed?: Record<string, unknown>; dispatched?: Record<string, unknown> } = {};
    const notes: string[] = [];
    const outputs: Record<string, string> = {};
    const summary = {
      addRaw: (text: string) => (notes.push(text), summary),
      write: async () => {},
    };
    const github = {
      rest: {
        actions: {
          listWorkflowRuns: async (request: Record<string, unknown>) => {
            calls.listed = JSON.parse(JSON.stringify(request)) as Record<string, unknown>;
            if (runs instanceof Error) throw runs;
            return { data: { total_count: options.total ?? runs.length, workflow_runs: runs } };
          },
          listJobsForWorkflowRun: async ({ run_id }: { run_id: number }) => {
            const conclusion = options.worked?.[run_id] ?? "success";
            return {
              data: {
                jobs:
                  conclusion === null ? [] : [{ name: "reconcile-intake-receipts", conclusion }],
              },
            };
          },
          getWorkflow: async () => ({ data: { state: options.state ?? "active" } }),
          createWorkflowDispatch: async (request: Record<string, unknown>) => {
            calls.dispatched = JSON.parse(JSON.stringify(request)) as Record<string, unknown>;
          },
        },
      },
    };
    const core = {
      summary,
      setOutput: (name: string, value: string) => (outputs[name] = value),
      warning: (text: string) => notes.push(`warning: ${text}`),
      notice: (text: string) => notes.push(`notice: ${text}`),
    };
    await new vm.Script(`(async () => {\n${step.with.script}\n})()`).runInNewContext({
      github,
      context: { repo: { owner: "boburning", repo: "portcove" } },
      core,
      process: { env: options.env ?? step.env ?? {} },
      Date,
      Number,
      Error,
    });
    return { ...calls, notes, due: outputs.due };
  };
  const dispatcherDue = async (
    runs: Record<string, unknown>[] | Error,
    options: Parameters<typeof execute>[2] = {},
  ) => {
    const decided = await execute(gate!, runs, {
      ...options,
      env: { PERIOD_HOURS: "20", UNREADABLE: "not-due" },
    });
    if (decided.due !== "true") return { ...decided, dispatched: undefined };
    return { ...decided, ...(await execute(dispatch!, [], options)) };
  };
  const daily = {
    owner: "boburning",
    repo: "portcove",
    workflow_id: "maintenance-inventory.yml",
    ref: "main",
    inputs: { purpose: "daily" },
  };

  // No daily run that did the work in the period: due.
  assert.deepEqual((await dispatcherDue([])).dispatched, daily);
  const first = await dispatcherDue([]);
  assert.equal(first.listed?.workflow_id, "maintenance-inventory.yml");
  assert.equal(first.listed?.branch, "main");
  for (const other of [
    run({ event: "workflow_dispatch", display_title: "Maintenance inventory / status" }),
    run({ event: "workflow_dispatch", display_title: "Maintenance inventory / discover" }),
    run({ head_branch: "feature" }),
    run({ path: ".github/workflows/other.yml" }),
  ])
    assert.deepEqual((await dispatcherDue([other])).dispatched, daily, JSON.stringify(other));
  // A run that stood down (its intake job skipped) never holds the clock.
  assert.deepEqual(
    (await dispatcherDue([run({})], { worked: { 7: "skipped" } })).dispatched,
    daily,
  );
  // A schedule or daily dispatch that did the work, whatever its outcome, or one in progress: not due.
  for (const recent of [
    run({}),
    run({ event: "workflow_dispatch", display_title: dailyMaintenanceTitle }),
    run({ status: "in_progress" }),
  ])
    assert.equal((await dispatcherDue([recent])).dispatched, undefined, JSON.stringify(recent));
  assert.equal(
    (await dispatcherDue([run({})], { worked: { 7: "failure" } })).dispatched,
    undefined,
  );
  // An unreadable or incomplete list dispatches nothing; a disabled workflow is a notice.
  const unreadable = await dispatcherDue(new Error("offline"));
  assert.equal(unreadable.dispatched, undefined);
  assert.match(
    unreadable.notes.join("\n"),
    /warning: Could not read recent maintenance runs; due=false/u,
  );
  assert.equal((await dispatcherDue([], { total: 101 })).dispatched, undefined);
  const disabled = await dispatcherDue([], { state: "disabled_manually" });
  assert.equal(disabled.dispatched, undefined);
  assert.match(
    disabled.notes.join("\n"),
    /notice: maintenance-inventory\.yml is disabled_manually/u,
  );

  // In the run: a late schedule after a dispatched daily run stands down, and
  // only earlier runs count, so two runs never stand each other down.
  const inside = (
    runs: Record<string, unknown>[] | Error,
    self: number,
    worked?: Record<number, string | null>,
  ) =>
    execute(inRun, runs, {
      env: { PERIOD_HOURS: "20", SELF_RUN_ID: String(self), UNREADABLE: "due" },
      ...(worked ? { worked } : {}),
    }).then(({ due: decided }) => decided);
  const dispatched = run({
    id: 10,
    event: "workflow_dispatch",
    display_title: dailyMaintenanceTitle,
  });
  const schedule = run({ id: 11, status: "in_progress" });
  assert.equal(await inside([schedule, dispatched], 11), "false");
  assert.equal(await inside([schedule, dispatched], 10), "true");
  assert.equal(await inside([schedule, dispatched], 11, { 10: "skipped" }), "true");
  assert.equal(await inside([], 11), "true");
  // An unreadable list runs the operation: a duplicate costs time, a missed day loses it.
  assert.equal(await inside(new Error("offline"), 11), "true");
});

void test(
  "a hold's dependency wake notifies its owner once per change and lifts nothing (A49)",
  { skip: server.skip ?? false, timeout: 240_000 },
  (context) => {
    const fixture = postgresFixture(context, server.directory!);
    const store = fixture.start("hold-wake");
    migrate(store.owner);
    const project = (Status: string) => [{ project_id: "P1", archived: false, fields: { Status } }];
    const url = (number: number) => `https://github.com/boburning/portcove/issues/${number}`;
    const ref = (number: number) => ({ number, node_id: `I${number}`, url: url(number) });
    const issueFacts = (
      dependency: "OPEN" | "CLOSED",
      status = "Blocked",
      second: "OPEN" | "CLOSED" = "CLOSED",
      eighth: "OPEN" | "CLOSED" = "OPEN",
    ) =>
      new Map<string, unknown>([
        [
          "issue:1",
          {
            ...ref(1),
            title: "Held",
            state: "OPEN",
            project: project(status),
            blocked_by: [{ ...ref(2), state: dependency }],
          },
        ],
        [
          "issue:2",
          { ...ref(2), title: "Dependency", state: dependency, project: project("Todo") },
        ],
        [
          "issue:5",
          {
            ...ref(5),
            title: "Held, already ready",
            state: "OPEN",
            project: project("Blocked"),
            blocked_by: [{ ...ref(6), state: second }],
          },
        ],
        [
          "issue:6",
          { ...ref(6), title: "Done dependency", state: second, project: project("Done") },
        ],
        [
          "issue:7",
          {
            ...ref(7),
            title: "Held on two",
            state: "OPEN",
            project: project("Blocked"),
            blocked_by: [
              { ...ref(8), state: eighth },
              { ...ref(9), state: "OPEN" },
            ],
          },
        ],
        [
          "issue:8",
          { ...ref(8), title: "First dependency", state: eighth, project: project("Todo") },
        ],
        [
          "issue:9",
          { ...ref(9), title: "Second dependency", state: "OPEN", project: project("Todo") },
        ],
      ]);
    let attempt = 0;
    const collect = (facts: ReadonlyMap<string, unknown>) => {
      attempt++;
      runSql(
        store.owner,
        collectionSql({
          mode: "all",
          revision: "a".repeat(40),
          cliSha256: "a".repeat(64),
          apiSchema: 1,
          runner: "fixture",
          startedAt: new Date(Date.UTC(2026, 11, 2, 0, attempt)).toISOString(),
          platform: "linux-x86-64",
          subjects: [],
          issues: {
            repository: "boburning/portcove",
            observedAt: new Date(Date.UTC(2026, 11, 2, 0, attempt)).toISOString(),
            facts,
            roadmapProjectId: "P1",
          },
          latest: { catalog: new Map(), core: new Map(), issues: new Map() },
        }),
      );
      return buildDigest(store.owner).entries.filter(({ subject_key }) =>
        subject_key.startsWith("wake:"),
      );
    };
    const changes = (entries: DigestEntry[]) =>
      entries.map(({ subject_key, previous_state, state }) => [subject_key, previous_state, state]);
    const held = "wake:issue:1:technical_hold";
    const ready = "wake:issue:5:technical_hold";

    // First reading: a waiting hold is a quiet baseline; one already ready wakes its owner.
    const first = collect(issueFacts("OPEN"));
    assert.deepEqual(changes(first), [[ready, null, "review-ready"]]);
    const markdown = renderDigestMarkdown({
      format: "portcove-maintenance-digest",
      format_version: 1,
      entries: first,
    });
    assert.match(
      markdown,
      /`wake:issue:5:technical_hold`: none → review-ready; every recorded dependency is closed: review due by Project owner of issue #5 \(Status: Blocked\); nothing is lifted automatically; dependencies: #6 closed/u,
    );
    // Unchanged: nothing new.
    assert.deepEqual(changes(collect(issueFacts("OPEN"))), [[ready, null, "review-ready"]]);
    // The dependency closes: exactly one notification for the held issue.
    assert.deepEqual(changes(collect(issueFacts("CLOSED"))), [
      [ready, null, "review-ready"],
      [held, "waiting", "review-ready"],
    ]);
    assert.equal(changes(collect(issueFacts("CLOSED"))).length, 2);
    // It reopens: one more.
    assert.deepEqual(changes(collect(issueFacts("OPEN"))).at(-1), [
      held,
      "review-ready",
      "waiting",
    ]);
    // The hold itself stays pending throughout: the wake never lifts it.
    assert.equal(
      runSql(
        store.owner,
        `SELECT status FROM portcove_maintenance.reconsiderations
          WHERE subject_key = 'issue:1' AND kind = 'technical_hold' ORDER BY created_at LIMIT 1;`,
      ).trim(),
      "pending",
    );
    // The owner lifts the hold: the wake ends quietly. A new hold whose
    // dependency is already closed wakes the owner again.
    const before = changes(collect(issueFacts("OPEN", "Todo"))).length;
    assert.equal(before, 3);
    assert.equal(
      runSql(
        store.owner,
        `SELECT a.state FROM portcove_maintenance.subject_current c
           JOIN portcove_maintenance.assessments a ON a.assessment_id = c.assessment_id
          WHERE c.subject_key = '${held}';`,
      ).trim(),
      "ended",
    );
    assert.deepEqual(changes(collect(issueFacts("CLOSED"))).at(-1), [
      held,
      "ended",
      "review-ready",
    ]);
    // A new hold that starts waiting after an ended one is a quiet baseline:
    // ending and restarting adds nothing.
    collect(issueFacts("OPEN", "Todo"));
    assert.equal(collect(issueFacts("OPEN")).length, 4);
    // Two dependencies: one closing while the other stays open changes nothing.
    assert.equal(collect(issueFacts("OPEN", "Blocked", "CLOSED", "CLOSED")).length, 4);
    // A dependency edge that disagrees with the linked issue is unknown: one notification.
    const mismatched = issueFacts("OPEN", "Blocked", "CLOSED", "CLOSED");
    mismatched.set("issue:1", {
      ...(mismatched.get("issue:1") as Record<string, unknown>),
      blocked_by: [{ ...ref(2), state: "CLOSED" }],
    });
    assert.deepEqual(changes(collect(mismatched)).at(-1), [held, "waiting", "unknown"]);
    assert.equal(changes(collect(mismatched)).length, 5);
    // Wakes are not ports in the report.
    assert.equal(
      runSql(
        store.owner,
        `SELECT count(*) FROM portcove_maintenance.subject_current WHERE starts_with(subject_key, 'wake:');`,
      ).trim(),
      "3",
    );
  },
);

void test("hold wakes are derived only for dependency-linked technical holds and name their authority (A49)", () => {
  const project = (Status: string) => [{ project_id: "P1", archived: false, fields: { Status } }];
  const url = (number: number) => `https://github.com/boburning/portcove/issues/${number}`;
  const ref = (number: number) => ({ number, node_id: `I${number}`, url: url(number) });
  const facts = new Map<string, unknown>([
    [
      "issue:1",
      {
        ...ref(1),
        state: "OPEN",
        project: project("Blocked"),
        blocked_by: [{ ...ref(2), state: "CLOSED" }],
      },
    ],
    ["issue:2", { ...ref(2), state: "CLOSED", project: project("Done") }],
    // A deferral and a hold with an explicit resume condition carry no wake.
    [
      "issue:3",
      {
        ...ref(3),
        state: "OPEN",
        project: project("Deferred"),
        blocked_by: [{ ...ref(2), state: "CLOSED" }],
      },
    ],
    [
      "issue:4",
      {
        ...ref(4),
        state: "OPEN",
        project: project("Blocked"),
        blocked_by: [{ ...ref(2), state: "CLOSED" }],
        reconsideration: { blocker: "Upstream", resume_condition: "A new release" },
      },
    ],
  ]);
  const { conditions } = issueReconsiderations(facts, "P1");
  const [assessments] = reconsiderationWakeSql({
    run: "issues-project:x",
    conditions,
    issues: facts,
  });
  const rows = JSON.parse(
    /jsonb_array_elements\('(.*)'::jsonb\) d/su.exec(assessments!)![1]!.replaceAll("''", "'"),
  ) as {
    key: string;
    state: string;
    explanation: Record<string, unknown>;
  }[];
  assert.deepEqual(
    rows.map(({ key, state }) => [key, state]),
    [[wakeSubject("issue:1", "technical_hold"), "review-ready"]],
  );
  assert.deepEqual(rows[0]!.explanation, {
    reconsideration_subject: "issue:1",
    kind: "technical_hold",
    revisit_authority: "Project owner of issue #1 (Status: Blocked)",
    dependencies: [{ number: 2, state: "CLOSED" }],
  });
  // The wake never touches the reconsiderations table: it lifts nothing.
  for (const statement of reconsiderationWakeSql({
    run: "issues-project:x",
    conditions,
    issues: facts,
  }))
    assert.doesNotMatch(statement, /portcove_maintenance\.reconsiderations/u);

  const entry = (state: string, previous: string | null): DigestEntry => ({
    notification_key: "transition:wake:issue:1:technical_hold:2",
    subject_key: "wake:issue:1:technical_hold",
    sequence: 2,
    previous_state: previous,
    state,
    returns_to_earlier_result: false,
    recorded_at: "2026-12-02T00:00:00Z",
    wake: rows[0]!.explanation,
  });
  const render = (entries: DigestEntry[]) =>
    renderDigestMarkdown({ format: "portcove-maintenance-digest", format_version: 1, entries });
  assert.match(
    render([entry("review-ready", "waiting")]),
    /waiting → review-ready; every recorded dependency is closed: review due by Project owner of issue #1 \(Status: Blocked\); nothing is lifted automatically; dependencies: #2 closed/u,
  );
  assert.match(
    render([entry("waiting", "review-ready")]),
    /a recorded dependency is open; Project owner of issue #1 \(Status: Blocked\) keeps the hold/u,
  );
  assert.match(
    render([entry("unknown", "waiting")]),
    /dependency readiness is unknown; Project owner of issue #1 \(Status: Blocked\) keeps the hold/u,
  );
});
