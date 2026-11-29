import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { parse } from "yaml";
import {
  applyHandoffEffect,
  applyHandoffEvent,
  contractOperationErrors,
  emptyHandoffModel,
  handoffContracts,
  handoffContractVersion,
  handoffContractOperationId,
  handoffFindingKey,
  handoffWakes,
  registryExecutorPolicy,
  type ContractOperation,
  type GenerationFence,
  type HandoffEffect,
  type HandoffEvent,
  type HandoffKind,
  type HandoffModel,
  type HandoffObservation,
  type RoutineExecutorPlan,
  type StoredContractOperation,
  disabledCapabilities,
  handoffEntry,
  handoffGuidance,
  handoffOperationId,
  handoffRegistry,
  handoffSubject,
  hostedIntakeHandoffs,
  nextAction,
  openHandoffs,
  parseHandoffSubject,
  releaseContentHandoffs,
  releaseHealthHandoffs,
  renderHandoffs,
  upstreamHandoffs,
  withoutHandoff,
} from "./maintenance-handoffs.mts";
import { originalLocationReasons } from "./upstream-location-reasons.mts";
import { renderDigestMarkdown } from "./maintenance-inventory.mts";
import { isRecord } from "./runtime-values.mts";
import { disposableDirectory } from "./fixtures/disposable-directory.mts";
import { readFixtureModuleClosure } from "./fixtures/module-closure.mts";

const repositoryRoot = fileURLToPath(new URL("..", import.meta.url));

void test("every attention kind has one disabled registry entry with an exact reason and resume condition", () => {
  assert.deepEqual(
    handoffRegistry.map(({ kind }) => kind),
    [
      "release-health-relocation",
      "release-health-condition",
      "upstream-observer-exception",
      "hosted-intake-blocked",
      "hosted-intake-holds",
      "release-content-finding",
    ],
  );
  for (const entry of handoffRegistry) {
    assert.equal(entry.dispatch, "disabled", entry.kind);
    assert.ok(["owner-only", "protected", "routine"].includes(entry.authority), entry.kind);
    for (const text of [
      entry.action,
      entry.invocation,
      entry.receipt,
      entry.disabled_reason,
      entry.resume_condition,
    ])
      assert.ok(text.trim().length >= 20, `${entry.kind}: ${text}`);
    // Handoffs are not a backlog: no planning or ownership fields.
    for (const field of ["priority", "owner", "status", "assignee"])
      assert.ok(!(field in entry), `${entry.kind} has no ${field}`);
  }
  // Owner-only executors stay owner-only; definition publication has no handoff.
  assert.deepEqual(
    handoffRegistry.filter(({ authority }) => authority === "owner-only").map(({ kind }) => kind),
    ["release-health-relocation", "hosted-intake-blocked", "hosted-intake-holds"],
  );
  const blocked = handoffEntry("hosted-intake-blocked")!;
  assert.match(blocked.action, /daily maintenance schedule resumes verified pending final audits/u);
  assert.match(blocked.resume_condition, /pending receipt and durable checkpoint must agree/u);
  assert.equal(blocked.dispatch, "disabled");
  assert.ok(!handoffRegistry.some(({ kind }) => kind.includes("publication")));
  assert.deepEqual(
    withoutHandoff.map(([source]) => source),
    ["definition-publication", "core-port-capabilities"],
  );
  assert.ok(disabledCapabilities.some((capability) => capability.startsWith("executor dispatch")));
});

void test("every referenced workflow exists with the registry's name, trigger and inputs", () => {
  for (const entry of handoffRegistry) {
    if (!entry.workflow) continue;
    const workflow = parse(
      readFileSync(path.join(repositoryRoot, entry.workflow.file), "utf8"),
    ) as unknown;
    assert.ok(isRecord(workflow) && isRecord(workflow.on), entry.workflow.file);
    assert.equal(workflow.name, entry.workflow.name, entry.workflow.file);
    const trigger = workflow.on[entry.workflow.trigger];
    assert.ok(trigger !== undefined, `${entry.workflow.file} has ${entry.workflow.trigger}`);
    const basename = path.posix.basename(entry.workflow.file);
    if (entry.workflow.trigger === "workflow_dispatch") {
      const inputs = isRecord(trigger) && isRecord(trigger.inputs) ? trigger.inputs : {};
      assert.deepEqual(
        Object.keys(inputs).filter((name) => entry.workflow!.inputs.includes(name)),
        [...entry.workflow.inputs],
        `${basename} declares every registry input`,
      );
      assert.ok(entry.invocation.includes(`gh workflow run ${basename} --ref main`), entry.kind);
      // The invocation passes exactly the registry's inputs.
      assert.deepEqual(
        [...entry.invocation.matchAll(/ -f ([a-z_]+)=/gu)].map((match) => match[1]),
        [...entry.workflow.inputs],
        entry.kind,
      );
      // Every required input without a default is named.
      for (const [name, input] of Object.entries(inputs))
        if (isRecord(input) && input.required === true && input.default === undefined)
          assert.ok(entry.workflow.inputs.includes(name), `${entry.kind} passes required ${name}`);
    } else {
      // A scheduled report is the receipt; no dispatch invocation is offered.
      assert.equal(entry.workflow.trigger, "schedule", entry.kind);
      assert.ok(!entry.invocation.includes("gh workflow run"), entry.kind);
      assert.match(entry.receipt, /scheduled main/u, entry.kind);
    }
    assert.equal(entry.executor, basename, entry.kind);
  }
  // The owner-only relocation evidence job is gated on the owner as actor and triggering actor.
  const evidence = readFileSync(
    path.join(repositoryRoot, ".github/workflows/upstream-relocation-evidence.yml"),
    "utf8",
  );
  assert.match(evidence, /github\.actor == 'boburning'/u);
  assert.match(evidence, /github\.triggering_actor == 'boburning'/u);
});

void test("subject keys and operation identities are deterministic and within the store's checks", () => {
  const subject = handoffSubject("upstream-observer-exception", "port:alpha@linux-x86-64");
  assert.equal(subject, "handoff:upstream-observer-exception:port:alpha@linux-x86-64");
  assert.match(subject, /^[a-z][a-z0-9-]{0,31}:[!-~]+$/u);
  assert.deepEqual(parseHandoffSubject(subject), {
    kind: "upstream-observer-exception",
    source: "port:alpha@linux-x86-64",
  });
  assert.equal(parseHandoffSubject("port:alpha@linux-x86-64"), null);
  assert.equal(
    handoffOperationId("upstream-observer-exception", "port:alpha@linux-x86-64", 3),
    "handoff.upstream-observer-exception.port:alpha.linux-x86-64.3",
  );
  assert.equal(
    handoffOperationId("upstream-observer-exception", "port:alpha@linux-x86-64", 3, 41),
    "handoff.upstream-observer-exception.port:alpha.linux-x86-64.3.a41",
  );
  assert.match(
    handoffOperationId("release-health-condition", `port:${"a".repeat(190)}`, 12, 7),
    /^handoff\.release-health-condition\.sha256-[0-9a-f]{40}\.12\.a7$/u,
  );
  const long = handoffOperationId("release-health-condition", `port:${"a".repeat(190)}`, 12);
  assert.match(long, /^handoff\.release-health-condition\.sha256-[0-9a-f]{40}\.12$/u);
  assert.equal(long, handoffOperationId("release-health-condition", `port:${"a".repeat(190)}`, 12));
  for (const id of [long, handoffOperationId("hosted-intake-holds", "intake:40", 1)])
    assert.match(id, /^[A-Za-z0-9._:-]{1,200}$/u);
});

void test("release health sends only GitHub original-location rules to relocation evidence", () => {
  const condition = (key: string, rule: string, overrides = {}) => ({
    key,
    material_sha256: "m",
    classification: "unclassified-or-actionable",
    accounted_for: false,
    port_id: "alpha",
    operation: "observe-availability",
    rule,
    provider: "github",
    location: "owner/alpha",
    release_ref: null,
    http_status: 404,
    first_seen: "2026-11-01T00:00:00Z",
    resume_condition: "Retry after the provider recovers.",
    ...overrides,
  });
  const handoffs = releaseHealthHandoffs(
    new Map([
      [
        "port:alpha",
        {
          freshness: "fresh-complete",
          conditions: [
            // The monitor's own rules (check-catalog-repositories statusReason).
            condition("k1", "provider-redirect", { http_status: 301 }),
            condition("k2", "inaccessible-or-missing"),
            // A transient transport failure is a condition, never a relocation.
            condition("k3", "transport", { http_status: null }),
            // Non-GitHub original locations are not GitHub relocations.
            condition("k4", "inaccessible-or-missing", { provider: "gitlab" }),
            condition("k5", "transport", { provider: "direct-manifest", http_status: null }),
            // Routine accounted provider conditions stay quiet, as in the report.
            condition("k6", "rate-limit", {
              accounted_for: true,
              classification: "provider-reported-outage",
            }),
          ],
        },
      ],
      ["port:beta", { freshness: "fresh-complete", conditions: [] }],
    ]),
  );
  assert.deepEqual([...originalLocationReasons], ["provider-redirect", "inaccessible-or-missing"]);
  assert.deepEqual(
    handoffs.map(({ kind, source, condition: value }) => [
      kind,
      source,
      (value.conditions as { key: string }[]).map(({ key }) => key),
    ]),
    [
      ["release-health-relocation", "port:alpha", ["k1", "k2"]],
      ["release-health-condition", "port:alpha", ["k3", "k4", "k5"]],
    ],
  );
  // Observation clocks and HTTP status are not part of the condition.
  const [relocation] = handoffs;
  assert.ok(!("first_seen" in (relocation!.condition.conditions as object[])[0]!));
  assert.ok(!("http_status" in (relocation!.condition.conditions as object[])[0]!));
});

void test("upstream exceptions and hosted intake requests become handoffs by their own classification", () => {
  const source = (exception_rule: string | null, exception_key: string | null = "e") => ({
    source_key: `s-${exception_rule}`,
    provider: "github",
    repository: "owner/alpha",
    repository_id: 7,
    last_complete_facts_sha256: null,
    last_change_at: null,
    exception_key,
    exception_rule,
    catalog_definition_sha256: null,
  });
  assert.deepEqual(
    upstreamHandoffs(
      new Map([
        ["port:alpha", { sources: [source("repository-unavailable"), source(null, null)] }],
        // Partial-progress stops are routine continuation.
        ["port:beta", { sources: [source("budget")] }],
      ]),
    ),
    [
      {
        kind: "upstream-observer-exception",
        source: "port:alpha",
        condition: {
          exceptions: [
            {
              source_key: "s-repository-unavailable",
              repository: "owner/alpha",
              exception_key: "e",
              exception_rule: "repository-unavailable",
            },
          ],
        },
      },
    ],
  );
  const hold = { http_status: 404, resume: "Use owner process dispatch." };
  const request = (id: number, overrides = {}) => ({
    request_comment: id,
    receipt_comment: id + 1,
    withdrawn: false,
    reconciles: null,
    superseded_by: [],
    status: "complete",
    blocker: null,
    slots: [
      {
        candidate_index: 0,
        port_key: "game",
        repository_id: 7,
        upstream: "u",
        delivery_status: "delivered",
        linked_issue: 1,
        existing: false,
        hold: null,
      },
    ],
    ...overrides,
  });
  const handoffs = hostedIntakeHandoffs(
    new Map<string, unknown>([
      ["intake:10", request(10)],
      ["intake:20", request(20, { status: "blocked", blocker: { code: "operation_failed" } })],
      ["intake:30", request(30, { status: "blocked", withdrawn: true })],
      [
        "intake:40",
        request(40, {
          status: "complete_with_holds",
          slots: [{ ...request(0).slots[0]!, hold }],
        }),
      ],
      ["intake:50", request(50, { status: "partial" })],
    ]),
  );
  assert.deepEqual(handoffs, [
    {
      kind: "hosted-intake-blocked",
      source: "intake:20",
      condition: {
        request_comment: 20,
        receipt_comment: 21,
        reconciles: null,
        blocker: "operation_failed",
      },
    },
    {
      kind: "hosted-intake-holds",
      source: "intake:40",
      condition: {
        request_comment: 40,
        receipt_comment: 41,
        holds: [{ candidate_index: 0, port_key: "game", repository_id: 7, ...hold }],
      },
    },
  ]);
});

void test("release-content findings and uninspected packages become routine handoffs that never write a hold", () => {
  const finding = (platform: string) => ({
    platform,
    repository: "up/alpha",
    tag: "v1",
    asset: `alpha-${platform}.zip`,
    sha256: "a".repeat(64),
    rules: 2,
    signals: [{ path: "data/x.bin", kind: "cartridge-header", reason: "synthetic header" }],
    signal_count: 1,
  });
  const accounted = {
    reason: "Synthetic homebrew test cartridge, reviewed.",
    evidence: "https://github.com/boburning/portcove/issues/9",
  };
  const handoffs = releaseContentHandoffs(
    new Map<string, unknown>([
      [
        "port:alpha",
        {
          findings: [finding("linux-x86-64"), { ...finding("windows-x86-64"), accounted }],
          unscannable: [],
        },
      ],
      // A port whose only finding is accounted needs nothing.
      ["port:delta", { findings: [{ ...finding("linux-x86-64"), accounted }], unscannable: [] }],
      // Coverage notes are facts, not attention.
      [
        "port:beta",
        {
          findings: [],
          unscannable: [
            { platform: "linux-x86-64", code: "no-release" },
            { platform: "windows-x86-64", code: "no-single-asset" },
          ],
        },
      ],
      // A package the scan could not inspect needs the same review.
      [
        "port:gamma",
        {
          findings: [],
          unscannable: [
            { platform: "linux-x86-64", code: "digest-mismatch" },
            { platform: "macos-arm64", code: "no-release" },
            { platform: "windows-x86-64", code: "unlistable" },
          ],
        },
      ],
    ]),
  );
  assert.deepEqual(handoffs, [
    {
      kind: "release-content-finding",
      source: "port:alpha",
      condition: { findings: [finding("linux-x86-64")], unscannable: [] },
    },
    {
      kind: "release-content-finding",
      source: "port:gamma",
      condition: {
        findings: [],
        unscannable: [
          { platform: "linux-x86-64", code: "digest-mismatch" },
          { platform: "windows-x86-64", code: "unlistable" },
        ],
      },
    },
  ]);
  const entry = handoffEntry("release-content-finding")!;
  assert.equal(entry.source, "release-content");
  assert.equal(entry.authority, "routine");
  assert.equal(entry.workflow?.trigger, "schedule");
  assert.match(entry.action, /download hold to the listing's restrictions/u);
  assert.match(entry.action, /never writes a hold/u);
  assert.match(entry.action, /inspects manually any package the scan could not read/u);
  assert.match(
    entry.receipt,
    /no longer reports the finding or the not-scannable package; a held listing leaves the scan targets/u,
  );
  const text = nextAction({
    subject_key: handoffSubject("release-content-finding", "port:alpha"),
    kind: "release-content-finding",
    source_subject: "port:alpha",
    sequence: 1,
    assessment_id: 3,
    updated_at: "2026-11-13T00:00:00Z",
    condition: handoffs[0]!.condition,
    registry: entry,
    operation: null,
  });
  assert.match(
    text,
    /Authority: routine\. Agent route \(prepare\): .*a person confirms the finding before it merges\. Dispatch disabled: Store-driven dispatch stays disabled\. Confirming game data needs a person/u,
  );
  assert.match(text, /no operation recorded \(fence 1\)/u);
});

void test("open handoffs project onto the registry with their disabled dispatch and operation fence", () => {
  const [open, unknown] = openHandoffs([
    {
      subject_key: "handoff:hosted-intake-holds:intake:40",
      sequence: 2,
      assessment_id: 9,
      updated_at: "2026-11-11T00:00:00Z",
      explanation: { condition: { request_comment: 40 } },
      operation: {
        operation_id: "handoff.hosted-intake-holds.intake:40.1",
        state: "planned",
        fence_sequence: 1,
        fence_assessment_id: 4,
        revision: 1,
        executor: "hosted-discovery-intake.yml",
      },
    },
    {
      subject_key: "handoff:retired-kind:port:x",
      sequence: 1,
      assessment_id: 5,
      updated_at: "2026-11-11T00:00:00Z",
      explanation: {},
      operation: null,
    },
  ]);
  assert.equal(open!.kind, "hosted-intake-holds");
  assert.equal(open!.source_subject, "intake:40");
  const text = nextAction(open!);
  assert.match(text, /gh workflow run hosted-discovery-intake\.yml --ref main -f mode=process/u);
  assert.match(text, /Authority: owner-only\. Dispatch disabled: Process dispatch/u);
  assert.match(text, /Resume: The owner delegates process dispatch/u);
  assert.match(
    text,
    /operation handoff\.hosted-intake-holds\.intake:40\.1 planned at fence 1 \(stale; current 2 on assessment 9\)/u,
  );
  assert.equal(unknown!.registry, null);
  assert.match(nextAction(unknown!), /Unregistered handoff kind retired-kind; dispatch disabled/u);
  assert.match(renderHandoffs([]), /No open handoffs/u);
  assert.match(renderHandoffs([open!]), /^handoff:hosted-intake-holds:intake:40 \(sequence 2\)/u);
});

void test("the maintenance inventory loads without the monitor or its reviewed accounting file", (context) => {
  // Every module the CLI can reach, lazily loaded sources included, stays clear of the monitor.
  const closure = readFixtureModuleClosure(repositoryRoot, ["scripts/maintenance-inventory.mts"]);
  const paths = closure.modules.map((module) => module.path);
  assert.ok(paths.includes("scripts/maintenance-handoffs.mts"));
  assert.ok(paths.includes("scripts/upstream-location-reasons.mts"));
  assert.ok(!paths.includes("scripts/check-catalog-repositories.mts"));
  assert.deepEqual(
    closure.modules
      .filter((module) => module.bytes.includes("upstream-health-accounting"))
      .map((module) => module.path),
    [],
  );
  // Load the eager closure from a copy that has no .github directory at all.
  const root = disposableDirectory(context, path.join(tmpdir(), "portcove-maintenance-load-"));
  const eager = readFixtureModuleClosure(repositoryRoot, ["scripts/maintenance-inventory.mts"], {
    includeDynamicImports: false,
  });
  assert.deepEqual(
    eager.external.filter((name) => !name.startsWith("node:")),
    [],
  );
  for (const module of eager.modules) {
    mkdirSync(path.dirname(path.join(root, module.path)), { recursive: true });
    writeFileSync(path.join(root, module.path), module.bytes);
  }
  writeFileSync(path.join(root, "package.json"), '{"type":"module"}\n');
  const result = spawnSync(
    process.execPath,
    [
      "--input-type=module",
      "--eval",
      'const inventory = await import("./scripts/maintenance-inventory.mts"); const handoffs = await import("./scripts/maintenance-handoffs.mts"); console.log(typeof inventory.main, handoffs.handoffRegistry.length);',
    ],
    { cwd: root, encoding: "utf8", timeout: 30_000, windowsHide: true },
  );
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout.trim(), `function ${handoffRegistry.length}`);
});

void test("accounted release-health conditions follow their recorded resume condition, not new accounting", () => {
  const condition = (key: string, overrides = {}) => ({
    key,
    material_sha256: "m",
    classification: "catalog-declared-unavailable-original",
    accounted_for: true,
    port_id: "alpha",
    operation: "observe-availability",
    rule: "inaccessible-or-missing",
    provider: "direct-manifest",
    location: "https://example.com/alpha.zip",
    release_ref: null,
    http_status: 404,
    first_seen: "2026-11-01T00:00:00Z",
    resume_condition:
      "Recheck original access/location; a 404 does not establish deletion or succession.",
    ...overrides,
  });
  const unaccounted = condition("k2", {
    accounted_for: false,
    classification: "unclassified-or-actionable",
    rule: "transport",
    location: "https://example.com/beta.zip",
    resume_condition: "Recheck provider transport; this attempt did not establish reachability.",
  });
  const handoffs = (conditions: unknown[]) =>
    releaseHealthHandoffs(new Map([["port:alpha", { freshness: "fresh-complete", conditions }]]));
  // The maintained triage keeps the accounted condition visible, so it stays a handoff.
  const [accounted] = handoffs([condition("k1")]);
  assert.equal(accounted?.kind, "release-health-condition");
  const entry = handoffEntry("release-health-condition")!;
  const guidance = handoffGuidance(entry, accounted.condition);
  assert.doesNotMatch(guidance.action, /account for an expected provider condition/u);
  assert.match(
    guidance.action,
    /accounted for by reviewed scope; no new relocation evidence or accounting is needed/u,
  );
  assert.doesNotMatch(guidance.invocation, /accounting or fix PR/u);
  assert.equal(
    guidance.resume_condition,
    "inaccessible-or-missing at https://example.com/alpha.zip: Recheck original access/location; a 404 does not establish deletion or succession.",
  );
  const [open] = openHandoffs([
    {
      subject_key: handoffSubject("release-health-condition", "port:alpha"),
      sequence: 1,
      updated_at: "2026-11-11T00:00:00Z",
      explanation: { condition: accounted.condition },
      operation: null,
    },
  ]);
  const text = nextAction(open!);
  assert.match(
    text,
    /Authority: routine\. Agent route \(deliver\): .*guarded-merges the accounting or fix PR on the normal route\. Dispatch disabled: Store-driven dispatch stays disabled/u,
  );
  assert.match(
    text,
    /Resume: inaccessible-or-missing at https:\/\/example\.com\/alpha\.zip: Recheck/u,
  );
  assert.match(text, /Receipt: The next scheduled main upstream-health report/u);
  // Mixed: the unaccounted condition keeps the registry prescription; the accounted one is named.
  const [mixed] = handoffs([condition("k1"), unaccounted]);
  const both = handoffGuidance(entry, mixed!.condition);
  assert.ok(both.action.startsWith(entry.action));
  assert.match(
    both.action,
    /Already accounted for by reviewed scope \(no new relocation evidence or accounting\): inaccessible-or-missing at https:\/\/example\.com\/alpha\.zip/u,
  );
  assert.equal(both.invocation, entry.invocation);
  assert.equal(both.resume_condition, entry.resume_condition);
  // Unaccounted conditions and every other kind keep their registry entry unchanged.
  const [plain] = handoffs([unaccounted]);
  assert.deepEqual(handoffGuidance(entry, plain!.condition), {
    action: entry.action,
    invocation: entry.invocation,
    resume_condition: entry.resume_condition,
    receipt: entry.receipt,
  });
  assert.deepEqual(
    handoffGuidance(handoffEntry("upstream-observer-exception")!, accounted.condition).action,
    handoffEntry("upstream-observer-exception")!.action,
  );
  // The changes-only digest names the same action from the recorded condition.
  const digestEntry = (handoff_condition: unknown) => ({
    notification_key: "transition:handoff:release-health-condition:port:alpha:1",
    subject_key: handoffSubject("release-health-condition", "port:alpha"),
    sequence: 1,
    previous_state: null,
    state: "needs-attention",
    returns_to_earlier_result: false,
    recorded_at: "2026-11-11T00:00:00Z",
    handoff_condition,
  });
  const digest = (handoff_condition: unknown) =>
    renderDigestMarkdown({
      format: "portcove-maintenance-digest",
      format_version: 1,
      entries: [digestEntry(handoff_condition)],
    });
  assert.match(
    digest(accounted.condition),
    /next action: The monitor records this condition as accounted for/u,
  );
  assert.match(
    digest(plain!.condition),
    /next action: Follow the monitor's recorded resume condition; account for/u,
  );
});

void test("accounted GitHub relocation conditions follow their reviewed resume condition, not new relocation evidence", () => {
  const reviewed = (key: string, rule: string, overrides = {}) => ({
    key,
    material_sha256: "m",
    classification:
      "reviewed-endpoint-condition; availability-unknown; lineage-separately-recorded",
    accounted_for: true,
    port_id: "alpha",
    operation: "observe-availability",
    rule,
    provider: "github",
    location: `owner/${key}`,
    release_ref: null,
    http_status: rule === "provider-redirect" ? 301 : 404,
    first_seen: "2026-11-01T00:00:00Z",
    resume_condition: `Reconsider exact original-location evidence for ${key}.`,
    ...overrides,
  });
  const handoffs = (conditions: unknown[]) =>
    releaseHealthHandoffs(new Map([["port:alpha", { freshness: "fresh-complete", conditions }]]));
  const entry = handoffEntry("release-health-relocation")!;
  const conditions = [
    reviewed("k1", "provider-redirect"),
    reviewed("k2", "inaccessible-or-missing"),
  ];
  assert.deepEqual(handoffs(conditions), []);
  for (const overrides of [
    { resume_condition: "  " },
    { classification: "unclassified-or-actionable" },
  ])
    assert.equal(handoffs([reviewed("k1", "provider-redirect", overrides)]).length, 1);
  // Retained historical assessments continue to explain their original conditions.
  const guidance = handoffGuidance(entry, { conditions });
  assert.doesNotMatch(guidance.action, /Read bounded relocation evidence/u);
  assert.match(guidance.action, /no new relocation evidence or accounting is needed/u);
  assert.doesNotMatch(guidance.invocation, /upstream-relocation-evidence\.yml/u);
  assert.equal(
    guidance.resume_condition,
    "provider-redirect at owner/k1: Reconsider exact original-location evidence for k1.; inaccessible-or-missing at owner/k2: Reconsider exact original-location evidence for k2.",
  );
  const [open] = openHandoffs([
    {
      subject_key: handoffSubject("release-health-relocation", "port:alpha"),
      sequence: 1,
      updated_at: "2026-11-11T00:00:00Z",
      explanation: { condition: { conditions } },
      operation: null,
    },
  ]);
  const text = nextAction(open!);
  assert.match(
    text,
    /Authority: owner-only\. Agent route \(evidence\): .*may dispatch upstream-relocation-evidence\.yml.*Dispatch disabled: Store-driven dispatch stays disabled/u,
  );
  assert.match(text, /Resume: provider-redirect at owner\/k1: Reconsider/u);
  // Mixed: the unaccounted redirect keeps the registry prescription; the reviewed one is named.
  const [mixed] = handoffs([
    reviewed("k1", "provider-redirect"),
    reviewed("k3", "provider-redirect", {
      accounted_for: false,
      classification: "unclassified-or-actionable",
      resume_condition: "Review the original location and redirect identity separately.",
    }),
  ]);
  const both = handoffGuidance(entry, mixed!.condition);
  assert.ok(both.action.startsWith(entry.action));
  assert.match(
    both.action,
    /Already accounted for by reviewed scope \(no new relocation evidence or accounting\): provider-redirect at owner\/k1: Reconsider exact original-location evidence for k1\.$/u,
  );
  assert.doesNotMatch(both.action, /owner\/k3/u);
  assert.equal(both.invocation, entry.invocation);
  assert.equal(both.resume_condition, entry.resume_condition);
  // None accounted: unchanged.
  const [plain] = handoffs([reviewed("k4", "provider-redirect", { accounted_for: false })]);
  assert.deepEqual(handoffGuidance(entry, plain!.condition), {
    action: entry.action,
    invocation: entry.invocation,
    resume_condition: entry.resume_condition,
    receipt: entry.receipt,
  });
});

void test("release-content guidance follows what the handoff holds", () => {
  const entry = handoffEntry("release-content-finding")!;
  const finding = { platform: "linux-x86-64", asset: "a.zip", sha256: "a".repeat(64), signals: [] };
  const guide = (condition: unknown) => handoffGuidance(entry, condition);
  const flagged = guide({ findings: [finding], unscannable: [] });
  assert.match(flagged.action, /^A person confirms the flagged files against the package\./u);
  assert.doesNotMatch(flagged.action, /relocation/u);
  assert.equal(
    flagged.receipt,
    "The next scheduled main release-content scan report no longer reports the finding; a held listing leaves the scan targets.",
  );
  const inspect = guide({
    findings: [],
    unscannable: [{ platform: "linux-x86-64", code: "digest-mismatch" }],
  });
  assert.match(
    inspect.action,
    /inspects by hand the package the scan could not read \(digest-mismatch\)/u,
  );
  assert.match(inspect.action, /release-content-accounting\.json/u);
  assert.match(inspect.receipt, /no longer reports the not-scannable package/u);
  // An unavailable GitHub release: only confirming it is routine; relocation is owner-only.
  const moved = guide({
    findings: [],
    unscannable: [{ platform: "linux-x86-64", code: "release-unavailable", provider: "github" }],
  });
  assert.match(
    moved.action,
    /The routine part of this handoff is only to confirm that the release is unavailable/u,
  );
  assert.match(
    moved.action,
    /relocation evidence \(upstream-relocation-evidence\.yml\) and any rename are owner-only and follow the port's release-health-relocation handoff and its authority/u,
  );
  assert.doesNotMatch(moved.action, /download hold to the listing's restrictions/u);
  assert.match(
    moved.invocation,
    /^confirm the release read still fails; relocation evidence and the rename follow the owner-only release-health-relocation handoff/u,
  );
  assert.doesNotMatch(moved.invocation, /gh workflow run/u);
  assert.equal(
    moved.receipt,
    "The next scheduled main release-content scan report reads the release (the target is no longer release-unavailable); a held listing leaves the scan targets.",
  );
  // GitLab has no relocation evidence route: a reviewed location change, then the next scan.
  const gitlab = guide({
    findings: [],
    unscannable: [{ platform: "linux-x86-64", code: "release-unavailable", provider: "gitlab" }],
  });
  assert.match(
    gitlab.action,
    /The GitLab release read is redirected or gone: fix the listing's upstream location in a reviewed catalog change, then wait for the next scan\./u,
  );
  assert.doesNotMatch(gitlab.action, /relocation|owner-only/u);
  assert.match(gitlab.invocation, /^a reviewed catalog change to the listing's upstream location/u);
  const both = guide({
    findings: [finding],
    unscannable: [{ platform: "windows-x86-64", code: "release-unavailable", provider: "github" }],
  });
  assert.match(both.action, /confirms the flagged files.*owner-only/u);
  assert.match(both.receipt, /no longer reports the finding and reads the release/u);
  assert.match(
    both.invocation,
    /accounting\.json entry for a confirmed false positive.*; for the unavailable release, confirm/u,
  );
  // A condition stored before the provider was recorded gets neutral wording.
  const unknown = guide({
    findings: [],
    unscannable: [{ platform: "linux-x86-64", code: "release-unavailable" }],
  });
  assert.doesNotMatch(unknown.action, /GitLab/u);
  assert.match(
    unknown.action,
    /^The release read is redirected or gone: confirm it, then fix the listing's upstream location in a reviewed catalog change \(for a GitHub repository through the owner-only release-health-relocation handoff and its authority\)\./u,
  );
  assert.match(unknown.receipt, /reads the release/u);
  // An unreadable condition keeps the registry entry.
  assert.deepEqual(guide(null), {
    action: entry.action,
    invocation: entry.invocation,
    resume_condition: entry.resume_condition,
    receipt: entry.receipt,
  });
});

const digest = (label: string) => createHash("sha256").update(label).digest("hex");
const fenceAt = (sequence: number, overrides: Partial<GenerationFence> = {}): GenerationFence => ({
  sequence,
  assessment_id: 100 + sequence,
  source_generation: `run-${sequence}`,
  policy_generation: "maintenance-handoffs/1",
  ...overrides,
});
const observe = (
  kind: HandoffKind,
  fence: GenerationFence,
  condition = "a",
  state: HandoffObservation["state"] = "needs-attention",
): HandoffObservation => ({
  state,
  deciding: {
    kind,
    subject_key: handoffSubject(kind, "port:example"),
    input_digest: digest(condition),
  },
  fence,
});
const modelled = { dispatch: "modelled" } as const;
/** The operation identity of a handoff's first record for an observation. */
const firstOperation = (observation: HandoffObservation) =>
  handoffFindingKey(observation.deciding, observation.fence.policy_generation);
/** Applies events in order, asserting each outcome; returns the last transition. */
function run(model: HandoffModel, events: readonly HandoffEvent[]) {
  let transition = { model, outcome: "unchanged" as string, effects: [] as readonly unknown[] };
  for (const event of events) transition = applyHandoffEvent(transition.model, event, modelled);
  return transition;
}
const routineKinds = [
  "release-health-condition",
  "upstream-observer-exception",
  "release-content-finding",
];

void test("owner-authorized agent routes stay within each kind's authority", () => {
  const routes = Object.fromEntries(
    handoffRegistry.map((entry) => [entry.kind, entry.agent_route?.scope ?? null]),
  );
  assert.deepEqual(routes, {
    "release-health-relocation": "evidence",
    "release-health-condition": "deliver",
    "upstream-observer-exception": "deliver",
    "hosted-intake-blocked": null,
    "hosted-intake-holds": null,
    "release-content-finding": "prepare",
  });
  // Store-driven dispatch is still disabled for every kind; the route is the
  // agent executor's authority, not a dispatch path in the store.
  for (const entry of handoffRegistry) assert.equal(entry.dispatch, "disabled", entry.kind);
  const content = handoffRegistry.find(({ kind }) => kind === "release-content-finding")!;
  assert.match(
    content.agent_route!.description,
    /prepares the hold PR; a person confirms the finding before it merges/u,
  );
  assert.match(
    content.disabled_reason,
    /prepares the reviewed hold PR, and it merges only after that confirmation/u,
  );
});

void test("every handoff class has a valid executor contract and dispatch stays disabled", () => {
  assert.deepEqual(
    Object.keys(handoffContracts),
    handoffRegistry.map(({ kind }) => kind),
  );
  for (const entry of handoffRegistry) {
    const contract = handoffContracts[entry.kind];
    assert.equal(entry.dispatch, "disabled", entry.kind);
    assert.deepEqual(registryExecutorPolicy(entry.kind), { dispatch: "disabled" });
    assert.equal(contract.kind, entry.kind);
    assert.equal(contract.deciding_facts.source, entry.source, entry.kind);
    assert.ok(
      contract.deciding_facts.store_facts.length && contract.deciding_facts.condition_fields.length,
    );
    assert.ok(contract.wake.when.length >= 20 && contract.receipt.reference.length >= 20);
    // Routine authority, and only it, has a routine plan and a lease.
    assert.equal(contract.plan.mode === "routine", entry.authority === "routine", entry.kind);
    assert.equal(contract.lease !== null, entry.authority === "routine", entry.kind);
    // A valid operation of each class passes the schema; the store's limits are enforced.
    const observation = observe(entry.kind, fenceAt(3));
    const created = applyHandoffEvent(emptyHandoffModel(entry.kind), {
      event_id: "o1",
      type: "observe",
      observation,
    });
    const operation = created.model.operations[0]!;
    assert.deepEqual(contractOperationErrors(operation), [], entry.kind);
    assert.match(operation.operation_id, /^[A-Za-z0-9._:-]{1,200}$/u);
    assert.equal(operation.operation_id, operation.finding_key);
    const invalid: [Partial<ContractOperation> | Record<string, unknown>, string][] = [
      [{ contract_version: "other/1" }, "contract_version"],
      [{ finding_key: "handoff.x.k0" }, "finding_key"],
      [{ operation_id: "handoff.x.k0" }, "operation_id"],
      [{ operation_id: `${operation.finding_key}.1` }, "operation_id"],
      [{ operation_id: `${operation.finding_key}.x` }, "operation_id"],
      [{ operation_id: `${operation.finding_key}.2 ` }, "operation_id"],
      [{ deciding: { ...operation.deciding, input_digest: "abc" } }, "deciding.input_digest"],
      [
        { deciding: { ...operation.deciding, subject_key: "handoff:other:port" } },
        "deciding.subject_key",
      ],
      [{ fence: { ...operation.fence, sequence: 0 } }, "fence.sequence"],
      [{ fence: { ...operation.fence, source_generation: "" } }, "fence.source_generation"],
      [{ state: "dispatched" }, "state"],
      [{ checkpoint: "deploy" }, "checkpoint"],
      [{ state: "completed" }, "receipt.state"],
      [
        {
          state: "completed",
          completed_sequence: 4,
          receipt: { reference: "x".repeat(501), sha256: "nothex", evidence: [""] },
        },
        "receipt.reference",
      ],
    ];
    for (const [patch, error] of invalid)
      assert.ok(
        contractOperationErrors({ ...operation, ...patch }).includes(error),
        `${entry.kind}: ${error}`,
      );
    const leased = {
      ...operation,
      state: "leased",
      lease: { holder: "maintenance-inventory.yml", acquired_at: 1, expires_at: 2, reclaims: 0 },
    };
    assert.equal(
      contractOperationErrors(leased).includes("lease.owner-only"),
      entry.authority !== "routine",
      entry.kind,
    );
  }
});

void test("routine executor plans are inert data with fixed permissions and prohibitions", () => {
  const routine = handoffRegistry.filter(({ authority }) => authority === "routine");
  assert.deepEqual(
    routine.map(({ kind }) => kind),
    routineKinds,
  );
  for (const { kind } of routine) {
    const plan = handoffContracts[kind].plan as RoutineExecutorPlan;
    assert.equal(plan.mode, "routine");
    assert.match(plan.runs_in, /existing scheduled maintenance-inventory\.yml/u);
    assert.deepEqual(
      plan.steps.map(({ id }) => id),
      [
        "read-handoff",
        "check-fence",
        "take-lease",
        "gather-evidence",
        "publish-evidence",
        "await-receipt",
        "record-receipt",
      ],
    );
    assert.ok(plan.steps.every(({ idempotent }) => idempotent));
    // Read-only GitHub permissions; no write scope, Project credential or AI service.
    for (const permission of plan.permissions)
      assert.doesNotMatch(permission, /write|project|secret/iu);
    for (const prohibited of [
      /merge a pull request/u,
      /dispatch any workflow/u,
      /Project credential/u,
      /AI service/u,
      /publish/u,
      /dispatched or pull-request run as the receipt/u,
    ])
      assert.ok(
        plan.never.some((rule) => prohibited.test(rule)),
        `${kind}: ${prohibited}`,
      );
  }
  for (const { kind } of handoffRegistry.filter(({ authority }) => authority !== "routine"))
    assert.equal(handoffContracts[kind].plan.mode, "owner-intake", kind);
  // The contract adds no workflow: every registry workflow already exists and none names the contract.
  const workflows = path.join(repositoryRoot, ".github", "workflows");
  for (const file of readdirSync(workflows))
    assert.doesNotMatch(
      readFileSync(path.join(workflows, file), "utf8"),
      /applyHandoffEvent|handoffContracts/u,
      file,
    );
});

void test("the finding key is deterministic from class, subject and deciding digests", () => {
  const first = observe("release-health-condition", fenceAt(3));
  const reverified = observe(
    "release-health-condition",
    fenceAt(3, { source_generation: "run-9" }),
  );
  assert.equal(
    handoffFindingKey(first.deciding, first.fence.policy_generation),
    handoffFindingKey(reverified.deciding, reverified.fence.policy_generation),
  );
  for (const other of [
    observe("release-health-condition", fenceAt(3), "b").deciding,
    observe("release-content-finding", fenceAt(3)).deciding,
    { ...first.deciding, subject_key: handoffSubject("release-health-condition", "port:other") },
  ])
    assert.notEqual(
      handoffFindingKey(other, "maintenance-handoffs/1"),
      handoffFindingKey(first.deciding, "maintenance-handoffs/1"),
    );
  assert.notEqual(
    handoffFindingKey(first.deciding, "maintenance-handoffs/2"),
    handoffFindingKey(first.deciding, "maintenance-handoffs/1"),
  );
  // Fields are encoded as a JSON array, so a separator inside one value cannot shift into the next.
  assert.notEqual(
    handoffFindingKey(
      { ...first.deciding, subject_key: `${first.deciding.subject_key}\tx` },
      "maintenance-handoffs/1",
    ),
    handoffFindingKey(
      { ...first.deciding, input_digest: `x\t${first.deciding.input_digest}` },
      "maintenance-handoffs/1",
    ),
  );
  assert.equal(handoffContractVersion, "maintenance-handoff-contract/1");
});

void test("the registry policy refuses every executor event; owner-only classes refuse even a modelled one", () => {
  for (const { kind, authority } of handoffRegistry) {
    const fence = fenceAt(1);
    const { model } = applyHandoffEvent(emptyHandoffModel(kind), {
      event_id: "o",
      type: "observe",
      observation: observe(kind, fence),
    });
    const op = model.operations[0]!.operation_id;
    const claim: HandoffEvent = {
      event_id: "c",
      type: "claim",
      operation_id: op,
      holder: "job",
      now: 0,
      fence,
    };
    assert.equal(
      applyHandoffEvent(model, claim).reason,
      authority === "routine" ? "dispatch-disabled" : "owner-only",
      kind,
    );
    if (authority !== "routine")
      assert.equal(applyHandoffEvent(model, claim, modelled).reason, "owner-only", kind);
  }
});

void test("replaying the same event or finding produces no duplicate effect", () => {
  const kind = "upstream-observer-exception";
  const fence = fenceAt(2);
  const op = firstOperation(observe(kind, fence));
  const events: HandoffEvent[] = [
    { event_id: "observe-2", type: "observe", observation: observe(kind, fence) },
    { event_id: "claim-1", type: "claim", operation_id: op, holder: "job-a", now: 1_000, fence },
    {
      event_id: "step-1",
      type: "checkpoint",
      operation_id: op,
      holder: "job-a",
      now: 2_000,
      step: "gather-evidence",
      fence,
    },
  ];
  const once = run(emptyHandoffModel(kind), events);
  for (const event of events) {
    const replay = applyHandoffEvent(once.model, event, modelled);
    assert.equal(replay.outcome, "duplicate", event.event_id);
    assert.deepEqual(replay.effects, []);
    assert.equal(replay.model, once.model);
  }
  // The same finding observed again under a new event id is recognized, not re-planned.
  const again = applyHandoffEvent(
    once.model,
    { event_id: "observe-2b", type: "observe", observation: observe(kind, fence) },
    modelled,
  );
  assert.equal(again.outcome, "unchanged");
  assert.equal(again.model.operations.length, 1);
  // A step already checkpointed under a new event id records nothing.
  const step = applyHandoffEvent(
    once.model,
    {
      event_id: "step-1b",
      type: "checkpoint",
      operation_id: op,
      holder: "job-a",
      now: 2_500,
      step: "gather-evidence",
      fence,
    },
    modelled,
  );
  assert.equal(step.outcome, "unchanged");
  // Completing twice with the same receipt is a duplicate; a different receipt is refused.
  const receipt = {
    reference: "https://github.com/boburning/portcove/actions/runs/1",
    sha256: digest("snapshot"),
    evidence: [],
  };
  const done = run(once.model, [
    {
      event_id: "step-2",
      type: "checkpoint",
      operation_id: op,
      holder: "job-a",
      now: 3_000,
      step: "publish-evidence",
      fence,
    },
    {
      event_id: "step-3",
      type: "checkpoint",
      operation_id: op,
      holder: "job-a",
      now: 3_000,
      step: "await-receipt",
      fence,
    },
    {
      event_id: "done",
      type: "complete",
      operation_id: op,
      holder: "job-a",
      now: 4_000,
      receipt,
      fence,
      cleared_sequence: 3,
    },
  ]);
  assert.equal(done.model.operations[0]!.state, "completed");
  assert.deepEqual(contractOperationErrors(done.model.operations[0]), []);
  assert.equal(
    applyHandoffEvent(
      done.model,
      {
        event_id: "done",
        type: "complete",
        operation_id: op,
        holder: "job-a",
        now: 4_000,
        receipt,
        fence,
        cleared_sequence: 3,
      },
      modelled,
    ).outcome,
    "duplicate",
  );
  // The same receipt delivered under a new event id records nothing.
  const redelivered = applyHandoffEvent(
    done.model,
    {
      event_id: "done-again",
      type: "complete",
      operation_id: op,
      holder: "job-a",
      now: 5_000,
      receipt,
      fence,
      cleared_sequence: 3,
    },
    modelled,
  );
  assert.equal(redelivered.outcome, "unchanged");
  assert.deepEqual(redelivered.effects, []);
  assert.equal(
    applyHandoffEvent(
      done.model,
      {
        event_id: "done-2",
        type: "complete",
        operation_id: op,
        holder: "job-a",
        now: 4_000,
        receipt: { ...receipt, reference: "other run" },
        fence,
        cleared_sequence: 3,
      },
      modelled,
    ).reason,
    "receipt-immutable",
  );
});

void test("a handoff whose generation fence moved is refused, not applied", () => {
  const kind = "release-health-condition";
  const fence = fenceAt(4);
  const op = firstOperation(observe(kind, fence));
  const leased = run(emptyHandoffModel(kind), [
    { event_id: "o", type: "observe", observation: observe(kind, fence) },
    { event_id: "c", type: "claim", operation_id: op, holder: "job", now: 0, fence },
  ]).model;
  for (const moved of [
    fenceAt(5, { assessment_id: fence.assessment_id, source_generation: fence.source_generation }),
    { ...fence, assessment_id: 999 },
    { ...fence, source_generation: "run-later" },
    { ...fence, policy_generation: "maintenance-handoffs/2" },
  ]) {
    for (const event of [
      { event_id: "x1", type: "claim", operation_id: op, holder: "job", now: 1, fence: moved },
      {
        event_id: "x2",
        type: "checkpoint",
        operation_id: op,
        holder: "job",
        now: 1,
        step: "gather-evidence",
        fence: moved,
      },
    ] satisfies HandoffEvent[]) {
      const refused = applyHandoffEvent(leased, event, modelled);
      assert.equal(refused.outcome, "refused");
      assert.equal(refused.reason, "stale-fence");
      assert.equal(refused.model, leased);
    }
  }
  // A newer verification of the same finding re-fences the operation; the old fence is then stale.
  const newer = fenceAt(4, { source_generation: "run-5" });
  const refenced = applyHandoffEvent(
    leased,
    { event_id: "o2", type: "observe", observation: observe(kind, newer) },
    modelled,
  );
  assert.deepEqual(
    refenced.effects.map(({ type }) => type),
    ["refence"],
  );
  assert.equal(refenced.model.operations[0]!.operation_id, leased.operations[0]!.operation_id);
  assert.equal(
    applyHandoffEvent(
      refenced.model,
      {
        event_id: "s",
        type: "checkpoint",
        operation_id: op,
        holder: "job",
        now: 1,
        step: "gather-evidence",
        fence,
      },
      modelled,
    ).reason,
    "stale-fence",
  );
  // A changed finding abandons the open operation and plans a new one.
  const changed = applyHandoffEvent(
    leased,
    { event_id: "o3", type: "observe", observation: observe(kind, fenceAt(5), "b") },
    modelled,
  );
  assert.deepEqual(
    changed.effects.map(({ type }) => type),
    ["abandon", "record-plan"],
  );
  assert.deepEqual(
    changed.model.operations.map(({ state }) => state),
    ["abandoned", "planned"],
  );
});

void test("an expired lease is reclaimed exactly once and never has two holders", () => {
  const kind = "release-content-finding";
  const fence = fenceAt(1);
  const op = firstOperation(observe(kind, fence));
  const ttl = handoffContracts[kind].lease!.ttl_minutes * 60_000;
  const held = run(emptyHandoffModel(kind), [
    { event_id: "o", type: "observe", observation: observe(kind, fence) },
    { event_id: "a", type: "claim", operation_id: op, holder: "job-a", now: 0, fence },
    {
      event_id: "a1",
      type: "checkpoint",
      operation_id: op,
      holder: "job-a",
      now: 10,
      step: "gather-evidence",
      fence,
    },
  ]).model;
  // A live lease refuses another holder.
  assert.equal(
    applyHandoffEvent(
      held,
      { event_id: "b0", type: "claim", operation_id: op, holder: "job-b", now: ttl - 1, fence },
      modelled,
    ).reason,
    "leased",
  );
  // After expiry, the first claim reclaims and resumes after the last checkpoint.
  const reclaim: HandoffEvent = {
    event_id: "b",
    type: "claim",
    operation_id: op,
    holder: "job-b",
    now: ttl,
    fence,
  };
  const reclaimed = applyHandoffEvent(held, reclaim, modelled);
  assert.equal(reclaimed.outcome, "applied");
  const lease = reclaimed.model.operations[0]!.lease!;
  assert.deepEqual([lease.holder, lease.reclaims], ["job-b", 1]);
  assert.equal(reclaimed.model.operations[0]!.checkpoint, "gather-evidence");
  // Replay of the reclaim, and a competing reclaim at the same moment, change nothing.
  assert.equal(applyHandoffEvent(reclaimed.model, reclaim, modelled).outcome, "duplicate");
  assert.equal(
    applyHandoffEvent(
      reclaimed.model,
      { event_id: "c", type: "claim", operation_id: op, holder: "job-c", now: ttl, fence },
      modelled,
    ).reason,
    "leased",
  );
  // The former holder can no longer act.
  assert.equal(
    applyHandoffEvent(
      reclaimed.model,
      {
        event_id: "a2",
        type: "checkpoint",
        operation_id: op,
        holder: "job-a",
        now: ttl + 1,
        step: "publish-evidence",
        fence,
      },
      modelled,
    ).reason,
    "not-holder",
  );
  // An expired holder cannot act either until it reclaims.
  assert.equal(
    applyHandoffEvent(
      held,
      {
        event_id: "a3",
        type: "checkpoint",
        operation_id: op,
        holder: "job-a",
        now: ttl,
        step: "publish-evidence",
        fence,
      },
      modelled,
    ).reason,
    "lease-expired",
  );
  // Steps cannot be skipped.
  assert.equal(
    applyHandoffEvent(
      reclaimed.model,
      {
        event_id: "b1",
        type: "checkpoint",
        operation_id: op,
        holder: "job-b",
        now: ttl + 1,
        step: "await-receipt",
        fence,
      },
      modelled,
    ).reason,
    "checkpoint-order",
  );
});

void test("a completed operation re-opens only when its wake condition holds", () => {
  const receipt = {
    reference: "https://github.com/boburning/portcove/actions/runs/2",
    sha256: null,
    evidence: [],
  };
  const kind = "release-health-condition";
  const fence = fenceAt(1);
  const op = firstOperation(observe(kind, fence));
  const completed = run(emptyHandoffModel(kind), [
    { event_id: "o", type: "observe", observation: observe(kind, fence) },
    { event_id: "c", type: "claim", operation_id: op, holder: "job", now: 0, fence },
    {
      event_id: "s1",
      type: "checkpoint",
      operation_id: op,
      holder: "job",
      now: 1,
      step: "gather-evidence",
      fence,
    },
    {
      event_id: "s2",
      type: "checkpoint",
      operation_id: op,
      holder: "job",
      now: 1,
      step: "publish-evidence",
      fence,
    },
    {
      event_id: "s3",
      type: "checkpoint",
      operation_id: op,
      holder: "job",
      now: 1,
      step: "await-receipt",
      fence,
    },
    // The clear the operation awaits is not an abandonment.
    {
      event_id: "clear",
      type: "observe",
      observation: observe(kind, fenceAt(2), "clear", "clear"),
    },
    {
      event_id: "done",
      type: "complete",
      operation_id: op,
      holder: "job",
      now: 2,
      receipt,
      fence,
      cleared_sequence: 2,
    },
  ]).model;
  assert.equal(completed.operations.at(-1)!.state, "completed");
  const repeatedCompletion = {
    event_id: "repeat-completion",
    type: "complete",
    operation_id: op,
    holder: "job",
    now: 3,
    receipt,
    fence,
    cleared_sequence: 2,
  } as const;
  for (const stale of [
    { ...fence, sequence: fence.sequence + 1 },
    { ...fence, assessment_id: fence.assessment_id + 1 },
    { ...fence, source_generation: `${fence.source_generation}-other` },
    { ...fence, policy_generation: `${fence.policy_generation}-other` },
  ]) {
    assert.deepEqual(
      applyHandoffEvent(completed, { ...repeatedCompletion, fence: stale }, modelled),
      { model: completed, outcome: "refused", reason: "stale-fence", effects: [] },
    );
  }
  assert.equal(applyHandoffEvent(completed, repeatedCompletion, modelled).outcome, "unchanged");
  assert.deepEqual(
    applyHandoffEvent(completed, { ...repeatedCompletion, event_id: "done" }, modelled),
    { model: completed, outcome: "duplicate", effects: [] },
  );
  // A late replay of the deciding observation, or the clear itself, does not re-open it.
  for (const late of [observe(kind, fence), observe(kind, fenceAt(2), "clear", "clear")]) {
    assert.equal(handoffWakes(completed.operations[0]!, late), false);
    const quiet = applyHandoffEvent(
      completed,
      { event_id: `late-${late.state}`, type: "observe", observation: late },
      modelled,
    );
    assert.equal(quiet.outcome, "unchanged");
  }
  // The condition returning after the clear wakes it, with the same identity for the same finding.
  const back = applyHandoffEvent(
    completed,
    { event_id: "back", type: "observe", observation: observe(kind, fenceAt(3)) },
    modelled,
  );
  assert.deepEqual(
    back.effects.map(({ type }) => type),
    ["record-plan"],
  );
  assert.deepEqual(
    back.model.operations.map(({ state }) => state),
    ["completed", "planned"],
  );
  // Same finding key, a new operation identity for the new record.
  const [old, reopened] = back.model.operations as [ContractOperation, ContractOperation];
  assert.equal(reopened.finding_key, old.finding_key);
  assert.equal(old.operation_id, op);
  assert.equal(reopened.operation_id, `${op}.2`);
  assert.equal(reopened.operation_id, handoffContractOperationId(op, 2));
  assert.deepEqual(contractOperationErrors(reopened), []);
  assert.deepEqual(back.effects, [
    { type: "record-plan", operation_id: `${op}.2`, finding_key: op },
  ]);
  // An executor event still addressed to the completed record never acts on the reopened one.
  for (const late of [
    {
      event_id: "late-claim",
      type: "claim",
      operation_id: op,
      holder: "job",
      now: 3,
      fence: fenceAt(3),
    },
    {
      event_id: "late-done",
      type: "complete",
      operation_id: op,
      holder: "job",
      now: 3,
      receipt,
      fence,
      cleared_sequence: 2,
    },
  ] satisfies HandoffEvent[]) {
    const refused = applyHandoffEvent(back.model, late, modelled);
    assert.equal(refused.reason, "superseded-operation", late.event_id);
    assert.equal(refused.model, back.model);
  }
  assert.equal(
    applyHandoffEvent(
      back.model,
      {
        event_id: "nowhere",
        type: "claim",
        operation_id: `${op}.9`,
        holder: "job",
        now: 3,
        fence: fenceAt(3),
      },
      modelled,
    ).reason,
    "no-open-operation",
  );

  // Owner intake wakes only on a changed deciding digest, not on a later sequence of the same one.
  const intake = observe("hosted-intake-holds", fenceAt(1));
  const intakeDone: ContractOperation = {
    ...applyHandoffEvent(emptyHandoffModel("hosted-intake-holds"), {
      event_id: "o",
      type: "observe",
      observation: intake,
    }).model.operations[0]!,
    state: "completed",
    receipt: {
      reference: "https://github.com/boburning/portcove/issues/177#issuecomment-1",
      sha256: digest("body"),
      evidence: [],
    },
    completed_sequence: 1,
  };
  assert.deepEqual(contractOperationErrors(intakeDone), []);
  assert.equal(handoffWakes(intakeDone, observe("hosted-intake-holds", fenceAt(4))), false);
  assert.equal(handoffWakes(intakeDone, observe("hosted-intake-holds", fenceAt(4), "b")), true);
  // A policy generation change wakes any class.
  assert.equal(
    handoffWakes(
      intakeDone,
      observe("hosted-intake-holds", fenceAt(4, { policy_generation: "maintenance-handoffs/2" })),
    ),
    true,
  );
});

/** Every effect of the events, in order, applied to an empty store through the addressing guard. */
function storeOf(kind: HandoffKind, events: readonly HandoffEvent[]) {
  let model = emptyHandoffModel(kind);
  let records: readonly StoredContractOperation[] = [];
  const effects: HandoffEffect[] = [];
  for (const event of events) {
    const transition = applyHandoffEvent(model, event, modelled);
    model = transition.model;
    for (const effect of transition.effects) {
      const applied = applyHandoffEffect(records, effect);
      assert.equal(applied.outcome, "applied", `${event.event_id}: ${effect.type}`);
      records = applied.records;
      effects.push(effect);
    }
  }
  // The store holds exactly the reducer's records.
  assert.deepEqual(
    records,
    model.operations.map(({ operation_id, finding_key, state, receipt }) => ({
      operation_id,
      finding_key,
      state,
      receipt,
    })),
  );
  return { model, records, effects };
}

void test("a delayed effect for a superseded record is refused, never applied to its successor", () => {
  const kind = "release-health-condition";
  const receipt = {
    reference: "https://github.com/boburning/portcove/actions/runs/3",
    sha256: digest("report"),
    evidence: [],
  };
  const fence = fenceAt(1);
  const op = firstOperation(observe(kind, fence));
  const lease = { holder: "job", acquired_at: 0, expires_at: 1, reclaims: 0 };

  // Completed, then woken: the finding's second record is `<key>.2`.
  const reopened = storeOf(kind, [
    { event_id: "o", type: "observe", observation: observe(kind, fence) },
    { event_id: "c", type: "claim", operation_id: op, holder: "job", now: 0, fence },
    {
      event_id: "s1",
      type: "checkpoint",
      operation_id: op,
      holder: "job",
      now: 1,
      step: "gather-evidence",
      fence,
    },
    {
      event_id: "s2",
      type: "checkpoint",
      operation_id: op,
      holder: "job",
      now: 1,
      step: "publish-evidence",
      fence,
    },
    {
      event_id: "s3",
      type: "checkpoint",
      operation_id: op,
      holder: "job",
      now: 1,
      step: "await-receipt",
      fence,
    },
    {
      event_id: "clear",
      type: "observe",
      observation: observe(kind, fenceAt(2), "clear", "clear"),
    },
    {
      event_id: "done",
      type: "complete",
      operation_id: op,
      holder: "job",
      now: 2,
      receipt,
      fence,
      cleared_sequence: 2,
    },
    { event_id: "back", type: "observe", observation: observe(kind, fenceAt(3)) },
  ]);
  assert.deepEqual(
    reopened.records.map(({ operation_id, state }) => [operation_id, state]),
    [
      [op, "completed"],
      [`${op}.2`, "planned"],
    ],
  );
  const toOld = { operation_id: op, finding_key: op };
  for (const [effect, reason] of [
    [{ type: "abandon", ...toOld }, "operation-closed"],
    [{ type: "record-lease", ...toOld, lease }, "operation-closed"],
    [{ type: "record-checkpoint", ...toOld, step: "gather-evidence" }, "operation-closed"],
    [{ type: "refence", ...toOld, fence: fenceAt(3) }, "operation-closed"],
    [
      { type: "record-receipt", ...toOld, receipt: { ...receipt, reference: "other run" } },
      "receipt-immutable",
    ],
    [
      { type: "record-lease", operation_id: op, finding_key: "handoff.other.k0", lease },
      "unknown-operation",
    ],
    [
      { type: "record-lease", operation_id: `${op}.3`, finding_key: op, lease },
      "unknown-operation",
    ],
  ] satisfies [HandoffEffect, string][]) {
    const refused = applyHandoffEffect(reopened.records, effect);
    assert.equal(refused.outcome, "refused", effect.type);
    assert.equal(refused.reason, reason, effect.type);
    assert.equal(refused.records, reopened.records);
  }
  // The completing receipt delivered again, or the plan replayed, changes nothing.
  for (const effect of [
    { type: "record-receipt", ...toOld, receipt },
    { type: "record-plan", operation_id: `${op}.2`, finding_key: op },
  ] satisfies HandoffEffect[])
    assert.equal(applyHandoffEffect(reopened.records, effect).outcome, "unchanged", effect.type);

  // Abandoned when it cleared before completion, then reappearing: the same
  // finding gets `<key>.2`, and a late lease or receipt for the abandoned
  // record is refused rather than landing on the new one.
  const reappeared = storeOf(kind, [
    { event_id: "o", type: "observe", observation: observe(kind, fence) },
    { event_id: "c", type: "claim", operation_id: op, holder: "job", now: 0, fence },
    {
      event_id: "clear",
      type: "observe",
      observation: observe(kind, fenceAt(2), "clear", "clear"),
    },
    { event_id: "back", type: "observe", observation: observe(kind, fenceAt(3)) },
  ]);
  assert.deepEqual(
    reappeared.effects.map(({ type, operation_id }) => [type, operation_id]),
    [
      ["record-plan", op],
      ["record-lease", op],
      ["abandon", op],
      ["record-plan", `${op}.2`],
    ],
  );
  assert.equal(reappeared.model.operations[1]!.finding_key, op);
  for (const effect of [
    { type: "record-lease", ...toOld, lease },
    { type: "record-receipt", ...toOld, receipt },
  ] satisfies HandoffEffect[]) {
    const refused = applyHandoffEffect(reappeared.records, effect);
    assert.equal(refused.reason, "operation-closed", effect.type);
    assert.equal(refused.records, reappeared.records);
  }
  // A repeated abandon of the same record is recognized as already applied.
  assert.equal(
    applyHandoffEffect(reappeared.records, { type: "abandon", ...toOld }).outcome,
    "unchanged",
  );
  // An executor event for the abandoned record is refused by the reducer too.
  assert.equal(
    applyHandoffEvent(
      reappeared.model,
      { event_id: "late", type: "claim", operation_id: op, holder: "job", now: 5, fence },
      modelled,
    ).reason,
    "superseded-operation",
  );
  // The new record is still claimable at its own identity and fence.
  assert.equal(
    applyHandoffEvent(
      reappeared.model,
      {
        event_id: "next",
        type: "claim",
        operation_id: `${op}.2`,
        holder: "job",
        now: 5,
        fence: fenceAt(3),
      },
      modelled,
    ).outcome,
    "applied",
  );
});
