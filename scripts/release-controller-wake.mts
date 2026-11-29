import {
  inspectApplicationPublicationPause,
  inspectApplicationSpendingAppointment,
} from "./application-release-policy.mts";
import {
  readWindowsApplicationQualification,
  selectWindowsApplicationQualificationRun,
} from "./application-release-qualification.mts";
import { applicationOpportunityFromRunTitle } from "./application-release-run-title.mts";
import { applicationMetadataMaintenancePriority } from "./release-metadata-contract.mts";
import { constants } from "node:fs";
import { createHash } from "node:crypto";
import { open, writeFile, appendFile } from "node:fs/promises";
import { crc32, inflateRawSync } from "node:zlib";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createWakeProvider } from "./release-wake-provider.mts";
import type { WakeProvider, WakeResponse, WakeWorkflow } from "./release-wake-provider.mts";
import { isRecord, errorMessage } from "./runtime-values.mts";
import {
  inspectControllerExecutionPurpose,
  semanticReviewCheckName,
} from "./release-control-phases.mts";
import {
  maximumProductionControllerWorkflowBytes,
  productionControllerWorkflow,
} from "./production-controller-admission.mts";
import { inspectBoundedZip } from "./bounded-zip.mts";
import type { SigningArchiveDownload } from "./release-signing-handoff.mts";
import { releaseCanonicalDigest as digest } from "./release-canonical.mts";
import { validateOpportunity } from "./release-opportunity.mts";
import { inspectSemanticReviewEvidence } from "./release-semantic-review-evidence.mts";
import { parseVersionClassification } from "../apps/desktop/scripts/release-version-policy.mts";
import timers from "node:timers/promises";

const repository = "boburning/portcove";
const prefix = `repos/${repository}`;
const workflow = ".github/workflows/application-update-wake.yml";
const nativeWorkflow = ".github/workflows/application-release.yml";
export const jobTokenDispatchActor = "41898282";
const manualWakeActor = "43177418";
const manualWakeLogin = "boburning";
const maximumManualWakeWindow = 15 * 60_000;
// Leave five seconds for the outer two-minute job to retain its receipts.
const wakeJobDeadlineMilliseconds = 115_000;

function fixedManualWakeRun(raw: Record<string, unknown>) {
  return (
    raw.event === "workflow_dispatch" &&
    isRecord(raw.actor) &&
    String(raw.actor.id) === manualWakeActor &&
    raw.actor.login === manualWakeLogin &&
    isRecord(raw.triggering_actor) &&
    String(raw.triggering_actor.id) === manualWakeActor &&
    raw.triggering_actor.login === manualWakeLogin &&
    isRecord(raw.repository) &&
    raw.repository.id === 1354613114 &&
    raw.repository.full_name === repository &&
    isRecord(raw.head_repository) &&
    raw.head_repository.id === 1354613114
  );
}
export const jobTokenDispatchTransport = "github-actions-job-v1";
const hash = (bytes: Buffer) => createHash("sha256").update(bytes).digest("hex");
type Api = WakeProvider;
type DispatchRunExpectation = {
  run_id: string;
  revision: string;
  workflow: string;
  display_title: string;
};

function inspectDispatchRunExpectation(expected: DispatchRunExpectation) {
  if (
    ![
      productionControllerWorkflow,
      nativeWorkflow,
      ".github/workflows/job-token-dispatch-fixture.yml",
    ].includes(expected.workflow) ||
    !/^[a-f0-9]{40}$/u.test(expected.revision) ||
    !/^[1-9][0-9]{0,15}$/u.test(expected.run_id) ||
    typeof expected.display_title !== "string" ||
    !expected.display_title ||
    Buffer.byteLength(expected.display_title) > 256
  )
    throw new Error("fixed job-token dispatch expectation required");
}

function inspectDispatchRunIdentity(raw: unknown, expected: DispatchRunExpectation) {
  inspectDispatchRunExpectation(expected);
  if (
    !isRecord(raw) ||
    String(raw.id) !== expected.run_id ||
    !Number.isSafeInteger(raw.id) ||
    raw.head_sha !== expected.revision ||
    raw.path !== expected.workflow ||
    raw.event !== "workflow_dispatch" ||
    raw.run_attempt !== 1 ||
    !isRecord(raw.actor) ||
    String(raw.actor.id) !== jobTokenDispatchActor ||
    !isRecord(raw.triggering_actor) ||
    String(raw.triggering_actor.id) !== jobTokenDispatchActor ||
    !isRecord(raw.repository) ||
    raw.repository.id !== 1354613114 ||
    raw.repository.full_name !== repository ||
    !isRecord(raw.head_repository) ||
    raw.head_repository.id !== 1354613114
  )
    throw new Error("job-token dispatch run, source or actual Actions actor differs");
  return raw;
}

/** Provider run identity only. Neither the Actions actor nor this readback is a
 * semantic result, a coordinator reservation, or permission to execute. */
export function inspectJobTokenDispatchRun(raw: unknown, expected: DispatchRunExpectation) {
  const run = inspectDispatchRunIdentity(raw, expected);
  if (run.display_title !== expected.display_title)
    throw new Error("job-token dispatch run, source or actual Actions actor differs");
  return { run_id: expected.run_id, revision: expected.revision, actor_id: jobTokenDispatchActor };
}

/** Settle only the correlation title, using GETs for the original acknowledged
 * run. Wrong issuer/source/repository/attempt is an immediate refusal. Every
 * response is retained BEFORE validation. There is never another dispatch POST
 * or a renewed deadline, including after unavailable/ambiguous responses. */
export async function observeJobTokenDispatchRun(
  api: Pick<Api, "run">,
  expected: DispatchRunExpectation,
  record: (phase: string, evidence: unknown) => Promise<void>,
  deadline: number,
) {
  expected = structuredClone(expected);
  inspectDispatchRunExpectation(expected);
  if (!Number.isFinite(deadline) || deadline > performance.now() + wakeJobDeadlineMilliseconds)
    throw new Error("original dispatch readback deadline required");
  const active = () => {
    if (performance.now() >= deadline)
      throw new Error("original dispatch readback deadline exhausted; retain original run ID");
  };
  for (let index = 1; index <= 4; index++) {
    active();
    let response: WakeResponse | undefined;
    try {
      await api.run(expected.run_id, async (received) => {
        if (response) throw new Error("duplicate acknowledged-run response");
        const oversized = Buffer.byteLength(JSON.stringify(received.body) ?? "null") > 64 * 1024;
        await record("dispatch-run-readback", {
          run_id: expected.run_id,
          index,
          status: received.status,
          ...(oversized
            ? { oversized: true, body_sha256: digest(received.body) }
            : { body: received.body }),
        });
        response = received;
      });
    } catch {
      if (!response)
        await record("dispatch-run-readback-unavailable", { run_id: expected.run_id, index });
      if (response?.status !== 404)
        throw new Error("acknowledged run readback unavailable; retain original run ID, no POST");
    }
    if (!response) {
      await record("dispatch-run-readback-unavailable", { run_id: expected.run_id, index });
      throw new Error("acknowledged run readback unavailable; retain original run ID, no POST");
    }
    const oversized = Buffer.byteLength(JSON.stringify(response.body) ?? "null") > 64 * 1024;
    active();
    if (oversized || (response.status !== 200 && response.status !== 404))
      throw new Error("acknowledged run readback unavailable or oversized; retain original run ID");
    // A newly acknowledged run can take time to appear at its exact GET URL.
    if (response.status === 200) {
      const run = inspectDispatchRunIdentity(response.body, expected);
      if (run.display_title === expected.display_title) {
        inspectJobTokenDispatchRun(run, expected);
        return run;
      }
      if (
        !["queued", "requested", "waiting", "pending", "in_progress"].includes(String(run.status))
      )
        throw new Error(
          "acknowledged run correlation remains unproven; retain original run ID, no POST",
        );
    }
    if (index === 4)
      throw new Error(
        "acknowledged run correlation remains unproven; retain original run ID, no POST",
      );
    if (performance.now() + 5000 >= deadline)
      throw new Error("original dispatch readback deadline exhausted; retain original run ID");
    await timers.setTimeout(5000);
  }
  throw new Error("dispatch readback exhausted");
}

function sourceBytes(raw: unknown, filename: string) {
  if (
    !isRecord(raw) ||
    raw.type !== "file" ||
    raw.path !== filename ||
    raw.encoding !== "base64" ||
    typeof raw.content !== "string" ||
    raw.content.length > 90000 ||
    typeof raw.size !== "number" ||
    raw.size < 1 ||
    raw.size > 65536 ||
    typeof raw.sha !== "string"
  )
    throw new Error("wake workflow source unavailable");
  const encoded = raw.content.replace(/\n/gu, ""),
    bytes = Buffer.from(encoded, "base64");
  if (
    bytes.toString("base64") !== encoded ||
    bytes.length !== raw.size ||
    createHash("sha1").update(`blob ${bytes.length}\0`).update(bytes).digest("hex") !== raw.sha
  )
    throw new Error("wake workflow source identity differs");
  return bytes;
}
type WakeConfiguration = ReturnType<typeof inspectControllerWakeConfiguration>;
const destinationWorkflow = (config: WakeConfiguration) =>
  config.schema_version === 5 ? nativeWorkflow : productionControllerWorkflow;
const destinationWorkflowName = (config: WakeConfiguration) =>
  config.schema_version === 5 ? "application-release.yml" : "application-update-production.yml";
const destinationTitle = (config: WakeConfiguration, wakeRun: string, source?: string) =>
  config.schema_version === 5
    ? `Application ${source} wake ${wakeRun}`
    : `Portcove ${config.publication_purpose === "catalog-publication" ? "catalog publication" : "application release"} wake ${wakeRun}`;

function dispatchIntent(
  config: WakeConfiguration,
  wakeRun: string,
  wakeRevision: string,
  qualificationRun?: string,
  qualificationAttempt?: string,
  semanticCheck?: { id: number; sha256: string },
) {
  const native = config.schema_version === 5;
  if (native && !/^[1-9][0-9]{0,15}$/u.test(qualificationRun ?? ""))
    throw new Error("native wake requires the exact qualification run identity");
  if (native && !/^[1-9][0-9]{0,5}$/u.test(qualificationAttempt ?? ""))
    throw new Error("native wake requires the exact qualification attempt");
  return {
    schema_version: 1,
    controller: config,
    endpoint: `${prefix}/actions/workflows/${destinationWorkflowName(config)}/dispatches`,
    body: {
      ref: config.execution_ref.slice("refs/tags/".length),
      inputs: native
        ? {
            mode: "prepare",
            opportunity: wakeRevision,
            qualification_run: qualificationRun,
            qualification_attempt: qualificationAttempt,
            wake_run_id: wakeRun,
          }
        : {
            wake_run_id: wakeRun,
            ...(config.schema_version >= 3
              ? { publication_purpose: config.publication_purpose }
              : {}),
          },
      return_run_details: true,
    },
    wake_run_id: wakeRun,
    wake_revision: wakeRevision,
    ...(native && semanticCheck ? { semantic_check: semanticCheck } : {}),
  };
}

/** Correlation is routing only. Acceptance still belongs to the fixed
 * controller's independent admission and existing reservation machinery. */
export function inspectWakeControllerRun(
  raw: unknown,
  config: ReturnType<typeof inspectControllerWakeConfiguration>,
  wakeRun: string,
  expectedRun: string,
  wakeRevision?: string,
) {
  if (config.schema_version >= 4)
    inspectJobTokenDispatchRun(raw, {
      run_id: expectedRun,
      revision: config.revision,
      workflow: destinationWorkflow(config),
      display_title: destinationTitle(config, wakeRun, wakeRevision),
    });
  if (
    !isRecord(raw) ||
    !Number.isSafeInteger(raw.id) ||
    Number(raw.id) < 1 ||
    String(raw.id) !== expectedRun ||
    raw.head_sha !== config.revision ||
    raw.path !== destinationWorkflow(config) ||
    raw.event !== "workflow_dispatch" ||
    raw.run_attempt !== 1 ||
    raw.display_title !== destinationTitle(config, wakeRun, wakeRevision) ||
    !isRecord(raw.actor) ||
    String(raw.actor.id) !== config.dispatch_actor_id ||
    !isRecord(raw.triggering_actor) ||
    String(raw.triggering_actor.id) !== config.dispatch_actor_id ||
    !isRecord(raw.repository) ||
    raw.repository.id !== 1354613114 ||
    raw.repository.full_name !== repository ||
    !isRecord(raw.head_repository) ||
    raw.head_repository.id !== 1354613114
  )
    throw new Error("wake controller correlation, source or appointed dispatch actor differs");
  return {
    id: Number(raw.id),
    source: config.revision,
    wake_run_id: wakeRun,
    actor_id: config.dispatch_actor_id,
  };
}

async function verifyWakeIntentUpload(
  api: Api,
  environment: NodeJS.ProcessEnv,
  intent: unknown,
  options: {
    artifact: { id: number; sha256: string };
    download?: SigningArchiveDownload;
    directory: string;
    deadline?: number;
    approved_configurations?: readonly ReturnType<typeof inspectControllerWakeConfiguration>[];
  },
) {
  const item = structuredClone(options.artifact);
  if (
    Object.keys(item).sort().join(",") !== "id,sha256" ||
    !Number.isSafeInteger(item.id) ||
    item.id < 1 ||
    !/^[a-f0-9]{64}$/u.test(item.sha256)
  )
    throw new Error("wake original immutable intent artifact missing");
  const read = async () => {
    const raw = await api.artifact(item.id);
    if (
      !isRecord(raw) ||
      raw.id !== item.id ||
      raw.name !== `controller-wake-intent-${environment.GITHUB_RUN_ID}-1` ||
      raw.digest !== `sha256:${item.sha256}` ||
      raw.expired !== false ||
      typeof raw.size_in_bytes !== "number" ||
      !Number.isSafeInteger(raw.size_in_bytes) ||
      raw.size_in_bytes < 22 ||
      raw.size_in_bytes > 1024 ** 2 ||
      !isRecord(raw.workflow_run) ||
      String(raw.workflow_run.id) !== environment.GITHUB_RUN_ID ||
      raw.workflow_run.repository_id !== 1354613114 ||
      raw.workflow_run.head_repository_id !== 1354613114 ||
      raw.workflow_run.head_sha !== environment.GITHUB_SHA
    )
      throw new Error("wake intent artifact provider identity differs");
    return { id: item.id, bytes: raw.size_in_bytes, sha256: item.sha256 };
  };
  const before = await read();
  const now = performance.now();
  const transferDeadline = Math.min(now + 10000, options.deadline ?? Infinity);
  const timeoutMs = Math.floor(transferDeadline - now);
  if (!Number.isFinite(timeoutMs) || timeoutMs < 1)
    throw new Error("wake artifact phase deadline exhausted");
  if (!options.download && !api.intentArchive)
    throw new Error("wake intent archive reader unavailable");
  const archive = options.download
    ? await options.download(`${prefix}/actions/artifacts/${item.id}/zip`, {
        cwd: options.directory,
        maxBytes: before.bytes,
        timeoutMs,
      })
    : await api.intentArchive!(item.id, before.bytes, transferDeadline);
  if (performance.now() >= transferDeadline)
    throw new Error("wake artifact phase deadline exhausted");
  if (archive.length !== before.bytes || hash(archive) !== before.sha256)
    throw new Error("wake intent opaque archive differs");
  const entries = inspectBoundedZip(archive, {
    compressedBytes: 1024 ** 2,
    expandedBytes: 65536,
    files: 1,
    nameBytes: 64,
    allowedPaths: new Set(["controller-wake-intent.json"]),
  }).entries;
  const entry = entries[0];
  if (entries.length !== 1 || !entry || entry.bytes < 1)
    throw new Error("wake intent fixed inventory differs");
  const compressed = archive.subarray(entry.data, entry.dataEnd),
    bytes =
      entry.method === 0
        ? Buffer.from(compressed)
        : inflateRawSync(compressed, { maxOutputLength: entry.bytes });
  const matchedConfiguration = options.approved_configurations?.find((config) => {
    let qualificationRun: string | undefined;
    let qualificationAttempt: string | undefined;
    let semanticCheck: { id: number; sha256: string } | undefined;
    if (config.schema_version === 5) {
      const raw: unknown = JSON.parse(bytes.toString("utf8"));
      if (
        !isRecord(raw) ||
        !isRecord(raw.body) ||
        !isRecord(raw.body.inputs) ||
        typeof raw.body.inputs.qualification_run !== "string" ||
        !/^[1-9][0-9]{0,15}$/u.test(raw.body.inputs.qualification_run) ||
        typeof raw.body.inputs.qualification_attempt !== "string" ||
        !/^[1-9][0-9]{0,5}$/u.test(raw.body.inputs.qualification_attempt)
      )
        return false;
      qualificationRun = raw.body.inputs.qualification_run;
      qualificationAttempt = raw.body.inputs.qualification_attempt;
      if (raw.semantic_check !== undefined) {
        const check = raw.semantic_check;
        if (
          !isRecord(check) ||
          Object.keys(check).sort().join(",") !== "id,sha256" ||
          typeof check.id !== "number" ||
          !Number.isSafeInteger(check.id) ||
          check.id < 1 ||
          typeof check.sha256 !== "string" ||
          !/^[a-f0-9]{64}$/u.test(check.sha256)
        )
          return false;
        semanticCheck = { id: check.id, sha256: check.sha256 };
      }
    }
    return bytes.equals(
      Buffer.from(
        JSON.stringify(
          dispatchIntent(
            config,
            environment.GITHUB_RUN_ID!,
            environment.GITHUB_SHA!,
            qualificationRun,
            qualificationAttempt,
            semanticCheck,
          ),
        ) + "\n",
      ),
    );
  });
  if (
    bytes.length !== entry.bytes ||
    crc32(bytes) !== entry.crc ||
    !(options.approved_configurations
      ? matchedConfiguration !== undefined
      : bytes.equals(Buffer.from(JSON.stringify(intent) + "\n"))) ||
    digest(before) !== digest(await read())
  )
    throw new Error("wake original durable intent changed");
  return matchedConfiguration;
}

/** Read-only bounded recovery before another dispatch. A previous successful
 * fixed wake is the inductive boundary: it checked its predecessors first.
 * Missing/expired history, failed responses and zero run matches are Unknown.
 * Only a provider-observed skipped fixed dispatch step proves no POST occurred. */
interface WakePredecessor {
  configuration: ReturnType<typeof inspectControllerWakeConfiguration>;
  wake_run_id: number;
  receiver_run_id: number;
  intent_artifact_id: number;
  intent_sha256: string;
  receiver_outcome?: "held-tools-only";
}

function requireHeldToolJobs(raw: unknown, predecessor: WakePredecessor) {
  if (
    !isRecord(raw) ||
    !Array.isArray(raw.jobs) ||
    raw.total_count !== raw.jobs.length ||
    raw.jobs.length > 100
  )
    throw new Error("held wake predecessor job inventory is incomplete");
  const pending = new Set([
    "admission",
    "Prepare trusted application controller tools",
    "Prepare trusted Windows controller tools",
  ]);
  const names = new Set<string>();
  const ids = new Set<number>();
  for (const job of raw.jobs) {
    if (
      !isRecord(job) ||
      typeof job.id !== "number" ||
      !Number.isSafeInteger(job.id) ||
      job.id < 1 ||
      ids.has(job.id) ||
      typeof job.name !== "string" ||
      job.name.length === 0 ||
      names.has(job.name) ||
      job.run_id !== predecessor.receiver_run_id ||
      job.run_attempt !== 1 ||
      job.head_sha !== predecessor.configuration.revision ||
      job.status !== "completed" ||
      job.conclusion !== (pending.delete(job.name) ? "success" : "skipped")
    )
      throw new Error("held wake predecessor did not settle as tools only");
    names.add(job.name);
    ids.add(job.id);
  }
  if (pending.size || !names.has("tool_attest"))
    throw new Error("held wake predecessor job inventory is incomplete");
}

export async function reconcilePreviousWakes(
  config: ReturnType<typeof inspectControllerWakeConfiguration>,
  environment: NodeJS.ProcessEnv,
  api: Api,
  record: (phase: string, evidence: unknown) => Promise<void>,
  options: {
    download?: SigningArchiveDownload;
    directory?: string;
    predecessor?: WakePredecessor;
    deadline?: number;
    approved_configurations?: readonly ReturnType<typeof inspectControllerWakeConfiguration>[];
  } = {},
) {
  const current = await api.run(environment.GITHUB_RUN_ID!);
  const manual = environment.GITHUB_EVENT_NAME === "workflow_dispatch";
  const priorManualAuthorized = [config, ...(options.approved_configurations ?? [])].some(
    (candidate) => candidate.manual_actor_id === manualWakeActor,
  );
  if (
    !isRecord(current) ||
    String(current.id) !== environment.GITHUB_RUN_ID ||
    current.head_sha !== environment.GITHUB_SHA ||
    current.path !== workflow ||
    current.head_branch !== "main" ||
    (manual
      ? config.manual_actor_id !== manualWakeActor ||
        current.run_number !== config.manual_run_number ||
        !fixedManualWakeRun(current)
      : !["push", "schedule"].includes(String(current.event))) ||
    current.run_attempt !== 1 ||
    !Number.isSafeInteger(current.run_number) ||
    typeof current.created_at !== "string" ||
    !Number.isFinite(Date.parse(current.created_at))
  )
    throw new Error("wake current fixed run identity unavailable");
  const end = Date.parse(current.created_at),
    activation = Date.parse(config.activation_started_at);
  if (activation > end) throw new Error("wake activation starts after current run");
  if (manual && (end >= Date.parse(config.manual_expires_at!) || options.predecessor))
    throw new Error("manual wake is outside its single-attempt appointment");
  const start = Math.max(activation, end - 7 * 86400000),
    lower = new Date(start).toISOString();
  const collect = async (workflow: WakeWorkflow, filters: Record<string, string>) => {
    const all: Record<string, unknown>[] = [];
    let total: number | undefined;
    for (let page = 1; page <= 10; page++) {
      const body = await api.runs(workflow, filters, page);
      if (
        !isRecord(body) ||
        typeof body.total_count !== "number" ||
        !Number.isSafeInteger(body.total_count) ||
        body.total_count < 0 ||
        body.total_count >= 1000 ||
        !Array.isArray(body.workflow_runs) ||
        body.workflow_runs.length > 100 ||
        (total !== undefined && total !== body.total_count)
      )
        throw new Error("wake readback inventory incomplete, changed or search-saturated");
      total = body.total_count;
      for (const run of body.workflow_runs as unknown[]) {
        if (
          !isRecord(run) ||
          !Number.isSafeInteger(run.id) ||
          Number(run.id) < 1 ||
          !Number.isSafeInteger(run.run_number) ||
          Number(run.run_number) < 1 ||
          typeof run.created_at !== "string" ||
          !Number.isFinite(Date.parse(run.created_at)) ||
          all.some((item) => item.id === run.id || (manual && item.run_number === run.run_number))
        )
          throw new Error("wake run inventory identity duplicated or missing");
        all.push(run);
      }
      if (all.length === total) return all;
      if (body.workflow_runs.length < 100 || all.length > total)
        throw new Error("wake run inventory truncated");
    }
    throw new Error("wake readback pagination budget exhausted");
  };
  const runs = await collect("application-update-wake.yml", {
    branch: "main",
    created: `${lower}..${current.created_at}`,
  });
  if (
    !runs.some(
      (run) =>
        run.id === current.id &&
        run.run_number === current.run_number &&
        (!manual ||
          (fixedManualWakeRun(run) &&
            run.head_sha === current.head_sha &&
            run.head_branch === current.head_branch &&
            run.path === current.path &&
            run.run_attempt === 1 &&
            run.created_at === current.created_at)),
    )
  )
    throw new Error("wake inventory omitted its known current run");
  const previous = runs
    .filter((run) => Number(run.run_number) < Number(current.run_number))
    .sort((a, b) => Number(b.run_number) - Number(a.run_number));
  for (const run of previous) {
    const manualRun = run.event === "workflow_dispatch";
    const manualApproved = priorManualAuthorized && fixedManualWakeRun(run);
    if (
      run.path !== workflow ||
      run.head_branch !== "main" ||
      (!["push", "schedule"].includes(String(run.event)) && !manualRun) ||
      run.run_attempt !== 1 ||
      run.status !== "completed" ||
      typeof run.head_sha !== "string" ||
      !/^[a-f0-9]{40}$/u.test(run.head_sha)
    )
      throw new Error("prior wake is not positively terminal in the selected automatic boundary");
    if (
      hash(sourceBytes(await api.file(workflow, run.head_sha), workflow)) !==
      config.wake_workflow_sha256
    )
      throw new Error("prior wake source differs; reconcile activation history");
    const readDispatchStep = async () => {
      const jobs = await api.jobs(String(run.id));
      if (
        !isRecord(jobs) ||
        jobs.total_count !== 1 ||
        !Array.isArray(jobs.jobs) ||
        jobs.jobs.length !== 1 ||
        !isRecord(jobs.jobs[0]) ||
        jobs.jobs[0].name !== "Wake fixed application controller" ||
        String(jobs.jobs[0].run_id) !== String(run.id) ||
        jobs.jobs[0].run_attempt !== 1 ||
        jobs.jobs[0].head_sha !== run.head_sha ||
        jobs.jobs[0].status !== "completed" ||
        !Array.isArray(jobs.jobs[0].steps)
      )
        throw new Error("prior wake fixed job readback unavailable");
      if (run.conclusion === "skipped" || jobs.jobs[0].conclusion === "skipped") {
        if (
          run.conclusion === "skipped" &&
          jobs.jobs[0].conclusion === "skipped" &&
          jobs.jobs[0].steps.length === 0
        )
          return null;
        throw new Error("prior wake dispatch step identity unavailable");
      }
      const steps = jobs.jobs[0].steps.filter(
        (step: unknown) =>
          isRecord(step) && step.name === "Dispatch retained immutable controller intent",
      );
      if (steps.length !== 1 || !isRecord(steps[0]) || steps[0].status !== "completed")
        throw new Error("prior wake dispatch step identity unavailable");
      return steps[0];
    };
    const predecessor =
      run.id === options.predecessor?.wake_run_id ? options.predecessor : undefined;
    const nativeStep =
      manual ||
      config.schema_version === 5 ||
      run.conclusion === "skipped" ||
      (manualRun && !manualApproved)
        ? await readDispatchStep()
        : undefined;
    if (predecessor && (run.conclusion !== "success" || nativeStep?.conclusion === "skipped"))
      throw new Error("appointed wake predecessor did not dispatch");
    if (nativeStep === null) {
      await record("prior-wake-no-dispatch-observed", {
        wake_run_id: run.id,
        scope: "provider skipped the fixed job before any step ran",
      });
      continue;
    }
    if (manual)
      throw new Error("prior wake started within the single-attempt manual appointment; no POST");
    if (manualRun && !manualApproved)
      throw new Error("prior manual wake started without the appointed initiator");
    if (nativeStep?.conclusion === "skipped" && run.conclusion === "success") {
      await record("prior-wake-boundary-observed", {
        wake_run_id: run.id,
        scope: "positively skipped native dispatch after history reconciliation",
      });
      return;
    }
    if (run.conclusion === "success") {
      const artifacts = await api.artifacts(String(run.id));
      if (
        !isRecord(artifacts) ||
        typeof artifacts.total_count !== "number" ||
        !Number.isSafeInteger(artifacts.total_count) ||
        artifacts.total_count < 1 ||
        artifacts.total_count > 100 ||
        !Array.isArray(artifacts.artifacts) ||
        artifacts.artifacts.length !== artifacts.total_count
      )
        throw new Error("prior wake intent artifact coverage unavailable");
      const artifactIds = new Set<number>();
      for (const item of artifacts.artifacts as unknown[]) {
        if (
          !isRecord(item) ||
          typeof item.id !== "number" ||
          !Number.isSafeInteger(item.id) ||
          item.id < 1 ||
          typeof item.name !== "string" ||
          artifactIds.has(item.id)
        )
          throw new Error("prior wake artifact inventory identity missing or duplicated");
        artifactIds.add(item.id);
      }
      const matches = artifacts.artifacts.filter(
        (raw: unknown) =>
          isRecord(raw) && raw.name === `controller-wake-intent-${String(run.id)}-1`,
      );
      if (
        matches.length !== 1 ||
        !isRecord(matches[0]) ||
        typeof matches[0].id !== "number" ||
        !Number.isSafeInteger(matches[0].id) ||
        matches[0].id < 1 ||
        typeof matches[0].digest !== "string" ||
        !/^sha256:[a-f0-9]{64}$/u.test(matches[0].digest)
      )
        throw new Error("prior wake exact immutable intent unavailable");
      if (
        predecessor &&
        (matches[0].id !== predecessor.intent_artifact_id ||
          matches[0].digest !== `sha256:${predecessor.intent_sha256}`)
      )
        throw new Error("prior wake predecessor artifact differs");
      const originalConfiguration = await verifyWakeIntentUpload(
        api,
        { ...environment, GITHUB_RUN_ID: String(run.id), GITHUB_SHA: run.head_sha },
        config.schema_version === 5 ? null : dispatchIntent(config, String(run.id), run.head_sha),
        {
          artifact: { id: matches[0].id, sha256: matches[0].digest.slice(7) },
          directory: options.directory ?? process.cwd(),
          ...(predecessor
            ? { approved_configurations: [predecessor.configuration] }
            : config.schema_version === 5
              ? { approved_configurations: options.approved_configurations ?? [config] }
              : options.approved_configurations === undefined
                ? {}
                : { approved_configurations: options.approved_configurations }),
          ...(options.download ? { download: options.download } : {}),
          ...(options.deadline === undefined ? {} : { deadline: options.deadline }),
        },
      );
      if (predecessor) {
        const receiver = await api.run(String(predecessor.receiver_run_id));
        const bound = inspectWakeControllerRun(
          receiver,
          predecessor.configuration,
          String(run.id),
          String(predecessor.receiver_run_id),
          run.head_sha,
        );
        if (predecessor.receiver_outcome === "held-tools-only") {
          if (
            !isRecord(receiver) ||
            receiver.status !== "completed" ||
            receiver.conclusion !== "success"
          )
            throw new Error("held wake predecessor receiver is not a terminal success");
          requireHeldToolJobs(await api.jobs(String(predecessor.receiver_run_id), 1), predecessor);
        } else if (
          !isRecord(receiver) ||
          receiver.status !== "completed" ||
          receiver.conclusion !== "failure"
        )
          throw new Error("prior wake predecessor receiver is not a terminal failure");
        await record("prior-wake-predecessor-receiver-observed", bound);
      }
      await record("prior-wake-boundary-observed", {
        wake_run_id: run.id,
        intent_artifact_id: matches[0].id,
        configuration_sha256: digest(originalConfiguration ?? config),
        publication_purpose: originalConfiguration?.publication_purpose ?? "application",
        scope: "dispatch scheduling only",
      });
      return;
    }
    const step = nativeStep ?? (await readDispatchStep());
    if (step?.conclusion === "skipped") {
      await record("prior-wake-no-dispatch-observed", {
        wake_run_id: run.id,
        provider_step: step,
      });
      continue;
    }
    if (typeof run.created_at !== "string" || !Number.isFinite(Date.parse(run.created_at)))
      throw new Error("prior wake creation identity unavailable");
    const production = await collect(destinationWorkflowName(config), {
      event: "workflow_dispatch",
      head_sha: config.revision,
      created: `>=${run.created_at}`,
    });
    const approved = options.approved_configurations ?? [config];
    const matches = production.filter((item) =>
      approved.some(
        (config) =>
          item.display_title === destinationTitle(config, String(run.id), String(run.head_sha)),
      ),
    );
    if (matches.length !== 1)
      throw new Error("prior wake dispatch remains missing or ambiguous; no later POST");
    const observed = inspectWakeControllerRun(
      await api.run(String(matches[0]!.id)),
      approved.find(
        (config) =>
          matches[0]!.display_title ===
          destinationTitle(config, String(run.id), String(run.head_sha)),
      )!,
      String(run.id),
      String(matches[0]!.id),
      run.head_sha,
    );
    await record("prior-wake-dispatch-readback", observed);
  }
  if (manual) {
    const receivers = await collect(destinationWorkflowName(config), {
      event: "workflow_dispatch",
      head_sha: config.revision,
      created: `>=${config.activation_started_at}`,
    });
    if (receivers.length)
      throw new Error("receiver inventory is not empty within the manual appointment; no POST");
  }
  if (options.predecessor) throw new Error("appointed wake predecessor was not reconciled");
  if (start > activation)
    throw new Error("wake history expired before a successful recovery boundary; no dispatch");
  if (
    digest(runs) !==
    digest(
      await collect("application-update-wake.yml", {
        branch: "main",
        created: `${lower}..${current.created_at}`,
      }),
    )
  )
    throw new Error("wake history changed during reconciliation");
}

/** Separately ratified routing only. No candidate, semantic, signing or release
 * policy is accepted from the default-branch wake-up. */
export function inspectControllerWakeConfiguration(value: unknown) {
  // Schema 5 dispatched the retired application-release workflow (#9530). Its
  // only destination and qualification source no longer exist, so it refuses.
  if (isRecord(value) && value.schema_version === 5)
    throw new Error("native wake retired with the application-release workflow family");
  if (
    !isRecord(value) ||
    typeof value.schema_version !== "number" ||
    ![2, 3, 4].includes(value.schema_version) ||
    Object.keys(value)
      .filter(
        (key) =>
          key !== "manual_actor_id" && key !== "manual_expires_at" && key !== "manual_run_number",
      )
      .sort()
      .join(",") !==
      (value.schema_version >= 4
        ? "activation_started_at,dispatch_actor_id,dispatch_transport,execution_ref,namespace,publication_purpose,revision,schema_version,wake_workflow_sha256,workflow_sha256"
        : value.schema_version === 3
          ? "activation_started_at,dispatch_actor_id,execution_ref,namespace,publication_purpose,revision,schema_version,wake_workflow_sha256,workflow_sha256"
          : "activation_started_at,dispatch_actor_id,execution_ref,revision,schema_version,wake_workflow_sha256,workflow_sha256") ||
    typeof value.execution_ref !== "string" ||
    !/^refs\/tags\/portcove-production-controller-[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/u.test(
      value.execution_ref,
    ) ||
    typeof value.revision !== "string" ||
    !/^[a-f0-9]{40}$/u.test(value.revision) ||
    typeof value.workflow_sha256 !== "string" ||
    !/^[a-f0-9]{64}$/u.test(value.workflow_sha256) ||
    typeof value.wake_workflow_sha256 !== "string" ||
    !/^[a-f0-9]{64}$/u.test(value.wake_workflow_sha256) ||
    typeof value.dispatch_actor_id !== "string" ||
    !/^[1-9][0-9]{0,15}$/u.test(value.dispatch_actor_id) ||
    typeof value.activation_started_at !== "string" ||
    !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/u.test(value.activation_started_at) ||
    !Number.isFinite(Date.parse(value.activation_started_at))
  )
    throw new Error("ratified wake-up controller tuple unavailable");
  const manual =
    Object.hasOwn(value, "manual_actor_id") ||
    Object.hasOwn(value, "manual_expires_at") ||
    Object.hasOwn(value, "manual_run_number");
  if (
    manual &&
    (value.schema_version < 4 ||
      value.manual_actor_id !== manualWakeActor ||
      typeof value.manual_run_number !== "number" ||
      !Number.isSafeInteger(value.manual_run_number) ||
      value.manual_run_number <= 0 ||
      typeof value.manual_expires_at !== "string" ||
      !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/u.test(value.manual_expires_at) ||
      !Number.isFinite(Date.parse(value.manual_expires_at)) ||
      Date.parse(value.manual_expires_at) <= Date.parse(value.activation_started_at) ||
      Date.parse(value.manual_expires_at) - Date.parse(value.activation_started_at) >
        maximumManualWakeWindow)
  )
    throw new Error(
      "manual wake requires an exact separately appointed initiator and finite window",
    );
  if (
    Number(value.schema_version) >= 3 &&
    (typeof value.namespace !== "string" ||
      !/^portcove-[a-z0-9]+(?:-[a-z0-9]+){0,5}$/u.test(value.namespace) ||
      value.namespace.length > 64)
  )
    throw new Error("fixed shared wake namespace required");
  if (
    value.schema_version >= 4 &&
    (value.dispatch_transport !== jobTokenDispatchTransport ||
      value.dispatch_actor_id !== jobTokenDispatchActor)
  )
    throw new Error("fixed job-token dispatch transport and observed Actions actor required");
  const purpose =
    Number(value.schema_version) >= 3
      ? inspectControllerExecutionPurpose(value.publication_purpose)
      : "application";
  if (
    value.schema_version === 5 &&
    (purpose !== "application" ||
      !value.execution_ref.startsWith("refs/tags/portcove-production-controller-windows-"))
  )
    throw new Error("native wake requires its fixed Windows application controller");
  return {
    schema_version:
      value.schema_version === 5
        ? 5
        : value.schema_version === 4
          ? 4
          : value.schema_version === 3
            ? 3
            : 2,
    ...(Number(value.schema_version) >= 3
      ? { publication_purpose: purpose, namespace: String(value.namespace) }
      : {}),
    ...(value.schema_version >= 4 ? { dispatch_transport: jobTokenDispatchTransport } : {}),
    ...(manual
      ? {
          manual_actor_id: manualWakeActor,
          manual_expires_at: String(value.manual_expires_at),
          manual_run_number: Number(value.manual_run_number),
        }
      : {}),
    execution_ref: value.execution_ref,
    revision: value.revision,
    workflow_sha256: value.workflow_sha256,
    wake_workflow_sha256: value.wake_workflow_sha256,
    dispatch_actor_id: value.dispatch_actor_id,
    activation_started_at: value.activation_started_at,
  };
}

/** Operating route for the approved two-App setup. Legacy tuples remain readable
 * for original-intent recovery, but cannot acquire a new credential or dispatch. */
export function requireJobTokenWakeConfiguration(raw: unknown) {
  const value = inspectControllerWakeConfiguration(raw);
  if (value.schema_version < 4 || value.dispatch_transport !== jobTokenDispatchTransport)
    throw new Error("current wake requires the explicitly ratified job-token configuration");
  return value;
}

/** Routing only. The protected source job authenticates the complete App
 * suite inventory, review report and accumulated source before registration. */
export function inspectApplicationWakeCheck(raw: unknown, source: string) {
  if (
    !isRecord(raw) ||
    !Array.isArray(raw.check_runs) ||
    raw.total_count !== raw.check_runs.length ||
    raw.check_runs.length >= 100
  )
    throw new Error("native wake independent Check inventory is incomplete");
  const ids = new Set<number>();
  let latest: Record<string, unknown> | undefined;
  for (const check of raw.check_runs) {
    if (
      !isRecord(check) ||
      !isRecord(check.app) ||
      check.app.id !== 5555053 ||
      check.name !== semanticReviewCheckName ||
      check.head_sha !== source ||
      typeof check.id !== "number" ||
      !Number.isSafeInteger(check.id) ||
      check.id < 1 ||
      ids.has(check.id) ||
      typeof check.external_id !== "string"
    )
      throw new Error("native wake independent Check identity differs");
    ids.add(check.id);
    if (/^portcove-catalog-review(?:-negative)?-v1:[a-f0-9]{64}$/u.test(check.external_id))
      continue;
    if (!/^portcove-release-review(?:-v2|-negative-v1):[a-f0-9]{64}$/u.test(check.external_id))
      throw new Error("native wake independent Check namespace differs");
    if (!latest || check.id > Number(latest.id)) latest = check;
  }
  if (
    !latest ||
    latest.status !== "completed" ||
    latest.conclusion !== "success" ||
    !String(latest.external_id).startsWith("portcove-release-review-v2:") ||
    typeof latest.completed_at !== "string" ||
    !Number.isFinite(Date.parse(latest.completed_at)) ||
    Date.parse(latest.completed_at) > Date.now() ||
    !isRecord(latest.output) ||
    latest.output.annotations_count !== 0 ||
    (latest.output.text != null && latest.output.text !== "") ||
    latest.output.title !== "Portcove independent release review v1" ||
    typeof latest.output.summary !== "string" ||
    Buffer.byteLength(latest.output.summary) > 65536
  )
    return null;
  const report: unknown = JSON.parse(latest.output.summary);
  if (
    !isRecord(report) ||
    report.schema_version !== 2 ||
    Object.keys(report).sort().join(",") !== "opportunity,opportunity_sha256,review,schema_version"
  )
    throw new Error("native wake independent Check report shape differs");
  const opportunity = validateOpportunity(report.opportunity);
  const review = inspectSemanticReviewEvidence(report.review);
  parseVersionClassification(opportunity.classification);
  if (
    opportunity.source_commit !== source ||
    opportunity.classification.change_set_scope !== "portcove-release-net-tree-delta-v1" ||
    review.completed_at !== latest.completed_at ||
    digest(opportunity) !== report.opportunity_sha256 ||
    latest.external_id !== `portcove-release-review-v2:${report.opportunity_sha256}`
  )
    throw new Error("native wake independent Check report differs from the source");
  if (!opportunity.meaningful || opportunity.documentation_only) return null;
  return { id: Number(latest.id), sha256: digest(latest) };
}

/** A wake-up schedules the existing fixed controller; it cannot accept a
 * candidate or advance its coordinator. One invocation sends at most one POST.
 * An acknowledgement proves dispatch acceptance only, never run/publication.
 * Caller must retain intent/ambiguous outcome through the existing job receipt. */
export async function wakeRatifiedController(
  raw: unknown,
  environment: NodeJS.ProcessEnv,
  api: Api,
  record: (phase: string, evidence: unknown) => Promise<void>,
  options:
    | {
        mode: "prepare";
        download?: SigningArchiveDownload;
        deadline?: number;
        predecessor?: WakePredecessor;
        approved_configurations?: readonly ReturnType<typeof inspectControllerWakeConfiguration>[];
      }
    | {
        mode: "dispatch";
        artifact: { id: number; sha256: string };
        download?: SigningArchiveDownload;
        directory: string;
        deadline?: number;
        predecessor?: WakePredecessor;
        approved_configurations?: readonly ReturnType<typeof inspectControllerWakeConfiguration>[];
      },
) {
  environment = { ...environment };
  options =
    options.mode === "dispatch"
      ? { ...options, artifact: structuredClone(options.artifact) }
      : { ...options };
  if (options.predecessor) options.predecessor = structuredClone(options.predecessor);
  if (options.approved_configurations)
    options.approved_configurations = structuredClone(options.approved_configurations);
  let deadline = Math.min(
    performance.now() + wakeJobDeadlineMilliseconds,
    options.deadline ?? Infinity,
  );
  const active = () => {
    if (!Number.isFinite(deadline) || performance.now() >= deadline)
      throw new Error("wake phase deadline exhausted; retain actual effects");
  };
  const provider = api;
  const read = async <T,>(operation: () => Promise<T>, retaining = false) => {
    active();
    const result = await operation();
    if (!retaining) active();
    return result;
  };
  api = {
    repository: () => read(() => provider.repository()),
    ...(provider.applicationChecks
      ? { applicationChecks: (source: string) => read(() => provider.applicationChecks!(source)) }
      : {}),
    run: (id, retain) => read(() => provider.run(id, retain), retain !== undefined),
    jobs: (id, attempt) => read(() => provider.jobs(id, attempt)),
    ref: (name) => read(() => provider.ref(name)),
    compareAncestry: (base, head) => read(() => provider.compareAncestry(base, head)),
    file: (filename, revision) => read(() => provider.file(filename, revision)),
    runs: (workflow, filters, page) => read(() => provider.runs(workflow, filters, page)),
    artifacts: (id) => read(() => provider.artifacts(id)),
    artifact: (id) => read(() => provider.artifact(id)),
    ...(provider.intentArchive
      ? {
          intentArchive: (id, bytes, deadline) =>
            read(() => provider.intentArchive!(id, bytes, deadline)),
        }
      : {}),
    dispatch: (workflow, body, retain) => {
      active();
      return provider.dispatch(workflow, body, retain);
    },
  };
  const config = inspectControllerWakeConfiguration(raw);
  const manual = environment.GITHUB_EVENT_NAME === "workflow_dispatch";
  // The manual catalog wake appoints a protected controller tag and an
  // exact workflow, while application wakes can select a product from main.
  const fixedCatalogWake = manual && config.publication_purpose === "catalog-publication";
  if (
    environment.GITHUB_ACTIONS !== "true" ||
    environment.GITHUB_SERVER_URL !== "https://github.com" ||
    environment.GITHUB_API_URL !== "https://api.github.com" ||
    environment.GITHUB_REPOSITORY !== repository ||
    environment.GITHUB_REPOSITORY_ID !== "1354613114" ||
    (manual
      ? config.manual_actor_id !== manualWakeActor ||
        Date.now() < Date.parse(config.activation_started_at) ||
        Date.now() >= Date.parse(config.manual_expires_at!) ||
        options.predecessor !== undefined ||
        (options.approved_configurations !== undefined &&
          (options.approved_configurations.length !== 1 ||
            digest(options.approved_configurations[0]) !== digest(config))) ||
        environment.GITHUB_ACTOR_ID !== manualWakeActor ||
        environment.GITHUB_ACTOR !== manualWakeLogin ||
        environment.GITHUB_TRIGGERING_ACTOR !== manualWakeLogin
      : config.manual_actor_id !== undefined ||
        !["push", "schedule"].includes(environment.GITHUB_EVENT_NAME ?? "")) ||
    environment.GITHUB_REF !== "refs/heads/main" ||
    environment.GITHUB_REF_TYPE !== "branch" ||
    environment.GITHUB_REF_PROTECTED !== "true" ||
    !/^[a-f0-9]{40}$/u.test(environment.GITHUB_SHA ?? "") ||
    environment.GITHUB_WORKFLOW_SHA !== environment.GITHUB_SHA ||
    environment.GITHUB_WORKFLOW_REF !== `${repository}/${workflow}@refs/heads/main` ||
    environment.GITHUB_RUN_ATTEMPT !== "1" ||
    environment.GITHUB_JOB !== "wake" ||
    environment.RUNNER_ENVIRONMENT !== "github-hosted" ||
    !/^[1-9][0-9]{0,15}$/u.test(environment.GITHUB_RUN_ID ?? "")
  )
    throw new Error("wake-up is outside its fixed default-branch boundary");
  // Two changed-main checks can each add a comparison, workflow read and
  // closing ref read within the same original phase and job deadlines.
  const maximumRequests = config.schema_version === 5 ? 22 : fixedCatalogWake ? 18 : 12;
  let requests = 0;
  const started = performance.now();
  const get = async (operation: () => Promise<unknown>) => {
    if (++requests > maximumRequests || performance.now() - started > wakeJobDeadlineMilliseconds)
      throw new Error("wake-up collection bound exhausted");
    const result = await operation();
    if (performance.now() - started > wakeJobDeadlineMilliseconds)
      throw new Error("wake-up provider read unavailable or late");
    return result;
  };
  const identity = await get(() => api.repository());
  if (
    !isRecord(identity) ||
    identity.id !== 1354613114 ||
    identity.full_name !== repository ||
    identity.default_branch !== "main" ||
    identity.private !== false
  )
    throw new Error("wake-up fixed public repository identity differs");
  if (manual) {
    const initiatingRun = await get(() => api.run(environment.GITHUB_RUN_ID!));
    if (
      !isRecord(initiatingRun) ||
      !fixedManualWakeRun(initiatingRun) ||
      String(initiatingRun.id) !== environment.GITHUB_RUN_ID ||
      initiatingRun.head_sha !== environment.GITHUB_SHA ||
      initiatingRun.head_branch !== "main" ||
      initiatingRun.path !== workflow ||
      initiatingRun.run_attempt !== 1 ||
      initiatingRun.run_number !== config.manual_run_number ||
      initiatingRun.status !== "in_progress" ||
      typeof initiatingRun.created_at !== "string" ||
      !Number.isFinite(Date.parse(initiatingRun.created_at)) ||
      Date.parse(initiatingRun.created_at) < Date.parse(config.activation_started_at) ||
      Date.parse(initiatingRun.created_at) >= Date.parse(config.manual_expires_at!)
    )
      throw new Error("manual wake actual provider initiator differs");
  }
  if (config.schema_version >= 4) {
    const jobs = await get(() => api.jobs(environment.GITHUB_RUN_ID!));
    const job = isRecord(jobs) && Array.isArray(jobs.jobs) ? (jobs.jobs[0] as unknown) : null;
    if (
      !isRecord(jobs) ||
      jobs.total_count !== 1 ||
      !Array.isArray(jobs.jobs) ||
      jobs.jobs.length !== 1 ||
      !isRecord(job) ||
      !Number.isSafeInteger(job.id) ||
      Number(job.id) < 1 ||
      job.name !== "Wake fixed application controller" ||
      String(job.run_id) !== environment.GITHUB_RUN_ID ||
      job.run_attempt !== 1 ||
      job.head_sha !== environment.GITHUB_SHA ||
      job.status !== "in_progress" ||
      typeof job.started_at !== "string" ||
      !Number.isFinite(Date.parse(job.started_at)) ||
      Date.now() < Date.parse(job.started_at) ||
      Date.now() >= Date.parse(job.started_at) + wakeJobDeadlineMilliseconds
    )
      throw new Error("job-token wake requires its exact live hosted job and original budget");
    deadline = Math.min(
      deadline,
      performance.now() + Date.parse(job.started_at) + wakeJobDeadlineMilliseconds - Date.now(),
    );
  }
  const readMain = async () => {
    const current = await get(() => api.ref("heads/main"));
    if (
      !isRecord(current) ||
      current.ref !== "refs/heads/main" ||
      !isRecord(current.object) ||
      current.object.type !== "commit" ||
      typeof current.object.sha !== "string" ||
      !/^[a-f0-9]{40}$/u.test(current.object.sha)
    )
      throw new Error("wake-up main ref unavailable or unsupported");
    return current.object.sha;
  };
  let verifiedMain = environment.GITHUB_SHA!;
  const readRefs = async () => {
    const current = await readMain();
    const controller = await get(() => api.ref(config.execution_ref.slice(5)));
    if (
      (!fixedCatalogWake && current !== environment.GITHUB_SHA) ||
      !isRecord(controller) ||
      controller.ref !== config.execution_ref ||
      !isRecord(controller.object) ||
      controller.object.type !== "commit" ||
      controller.object.sha !== config.revision
    )
      throw new Error("wake-up source/controller ref changed or unsupported");
    if (current === verifiedMain) return;
    const comparison = await get(() => api.compareAncestry(verifiedMain, current));
    if (
      !isRecord(comparison) ||
      comparison.status !== "ahead" ||
      !isRecord(comparison.merge_base_commit) ||
      comparison.merge_base_commit.sha !== verifiedMain
    )
      throw new Error("manual catalog wake main lost its verified ancestry");
    if (
      hash(sourceBytes(await get(() => api.file(workflow, current)), workflow)) !==
      config.wake_workflow_sha256
    )
      throw new Error("manual catalog wake workflow changed on main");
    if ((await readMain()) !== current)
      throw new Error("manual catalog wake main changed during verification");
    verifiedMain = current;
  };
  await readRefs();
  const target = destinationWorkflow(config);
  const maximumWorkflowBytes =
    config.schema_version === 5 ? 128 * 1024 : maximumProductionControllerWorkflowBytes;
  const source = await get(() => api.file(target, config.revision));
  if (
    !isRecord(source) ||
    source.type !== "file" ||
    source.path !== target ||
    source.encoding !== "base64" ||
    typeof source.content !== "string" ||
    source.content.length > Math.ceil(maximumWorkflowBytes / 3) * 4 + 4096 ||
    typeof source.size !== "number" ||
    source.size < 1 ||
    source.size > maximumWorkflowBytes ||
    typeof source.sha !== "string" ||
    !/^[a-f0-9]{40}$/u.test(source.sha)
  )
    throw new Error("wake-up controller source unavailable or oversized");
  const encoded = source.content.replace(/\n/gu, "");
  const bytes = Buffer.from(encoded, "base64");
  if (
    bytes.toString("base64") !== encoded ||
    bytes.length !== source.size ||
    hash(bytes) !== config.workflow_sha256 ||
    createHash("sha1").update(`blob ${bytes.length}\0`).update(bytes).digest("hex") !== source.sha
  )
    throw new Error("wake-up controller source digest differs");
  if (
    hash(sourceBytes(await get(() => api.file(workflow, environment.GITHUB_SHA!)), workflow)) !==
    config.wake_workflow_sha256
  )
    throw new Error("automatic wake workflow bytes differ from selected setup");
  await readRefs();
  const nativeSelection = async () => {
    if (environment.PORTCOVE_APPLICATION_RELEASE_ACTIVE !== "true")
      return { decision: "activation-held" as const };
    if (
      environment.PORTCOVE_APPLICATION_RELEASE_REF !== config.execution_ref ||
      environment.PORTCOVE_APPLICATION_RELEASE_REVISION !== config.revision ||
      environment.PORTCOVE_APPLICATION_RELEASE_WORKFLOW_SHA256 !== config.workflow_sha256
    )
      throw new Error("native wake differs from appointed application release source");
    inspectApplicationSpendingAppointment(environment, "read-only");
    // Routing observation only. Source admission independently verifies the
    // full owner-controlled Git object closure before any production write.
    const pauseRef = async () => {
      const ref = await get(() => api.ref("heads/portcove-release-pause"));
      if (
        !isRecord(ref) ||
        ref.ref !== "refs/heads/portcove-release-pause" ||
        !isRecord(ref.object) ||
        ref.object.type !== "commit" ||
        typeof ref.object.sha !== "string" ||
        !/^[a-f0-9]{40}$/u.test(ref.object.sha)
      )
        throw new Error("native wake publication pause ref unavailable");
      return ref.object.sha;
    };
    const pauseCommit = await pauseRef();
    const pause = inspectApplicationPublicationPause(
      JSON.parse(
        sourceBytes(
          await get(() => api.file("publication.json", pauseCommit)),
          "publication.json",
        ).toString("utf8"),
      ),
    );
    if ((await pauseRef()) !== pauseCommit)
      throw new Error("native wake publication pause changed during readback");
    if (pause.paused) return { decision: "publication-paused" as const };

    const source = environment.GITHUB_SHA!;
    const selected = selectWindowsApplicationQualificationRun(
      await get(() =>
        api.runs(
          "application-release.yml",
          {
            branch: "main",
            head_sha: source,
          },
          1,
        ),
      ),
      source,
    );
    if (selected.decision !== "candidate") return selected;
    const previous = await get(() =>
      api.runs(
        "application-release.yml",
        {
          event: "workflow_dispatch",
          head_sha: config.revision,
          created: `>=${config.activation_started_at}`,
        },
        1,
      ),
    );
    if (
      !isRecord(previous) ||
      !Array.isArray(previous.workflow_runs) ||
      previous.total_count !== previous.workflow_runs.length ||
      previous.workflow_runs.length >= 100
    )
      throw new Error("native production run inventory incomplete");
    const ids = new Set<number>();
    let existing = false;
    for (const run of previous.workflow_runs as unknown[]) {
      if (
        !isRecord(run) ||
        typeof run.id !== "number" ||
        !Number.isSafeInteger(run.id) ||
        run.id < 1 ||
        ids.has(run.id) ||
        run.head_sha !== config.revision ||
        run.path !== nativeWorkflow ||
        run.event !== "workflow_dispatch" ||
        !isRecord(run.repository) ||
        run.repository.id !== 1354613114 ||
        !isRecord(run.head_repository) ||
        run.head_repository.id !== 1354613114 ||
        typeof run.created_at !== "string" ||
        !Number.isFinite(Date.parse(run.created_at)) ||
        Date.parse(run.created_at) < Date.parse(config.activation_started_at) ||
        typeof run.display_title !== "string"
      )
        throw new Error("native production run inventory identity differs");
      ids.add(run.id);
      if (applicationOpportunityFromRunTitle(run.display_title) === source) existing = true;
    }
    if (existing) return { decision: "existing-run" as const };
    if (!api.applicationChecks)
      throw new Error("native wake requires the fixed independent Check reader");
    const check = inspectApplicationWakeCheck(
      await get(() => api.applicationChecks!(source)),
      source,
    );
    if (check === null) return { decision: "semantic-review-held" as const };
    return { ...selected, semantic_check: check };
  };
  const selection = config.schema_version === 5 ? await nativeSelection() : undefined;
  if (selection && selection.decision !== "candidate") {
    if (options.mode !== "prepare")
      throw new Error("native wake selection changed before dispatch");
    await reconcilePreviousWakes(config, environment, api, record, { ...options, deadline });
    await readRefs();
    await record("native-wake-no-intent", selection);
    return { authority: "none", decision: "no-intent" as const };
  }
  const qualificationRun =
    selection?.decision === "candidate" ? String(selection.run_id) : undefined;
  const qualificationAttempt =
    selection?.decision === "candidate" ? String(selection.run_attempt) : undefined;
  const intent = dispatchIntent(
    config,
    environment.GITHUB_RUN_ID!,
    environment.GITHUB_SHA!,
    qualificationRun,
    qualificationAttempt,
    selection?.decision === "candidate" ? selection.semantic_check : undefined,
  );
  const { body } = intent;
  const verifyQualification = async () => {
    if (selection?.decision !== "candidate") return;
    const proof = await readWindowsApplicationQualification(
      api,
      selection.run_id,
      environment.GITHUB_SHA!,
      { deadline, ...(options.download ? { download: options.download } : {}) },
    );
    if (proof.workflow !== nativeWorkflow || proof.attempt !== selection.run_attempt)
      throw new Error("native wake exact qualification proof changed");
    await record("native-wake-qualification", proof);
  };
  if (options.mode === "prepare") await verifyQualification();
  await record("dispatch-intent", intent);
  if (options.mode === "prepare")
    return { authority: "none", decision: "intent-prepared-only" as const, intent };
  // The current upload must match only its selected intent.
  await verifyWakeIntentUpload(api, environment, intent, {
    artifact: options.artifact,
    directory: options.directory,
    ...(options.download ? { download: options.download } : {}),
    deadline,
  });
  await reconcilePreviousWakes(config, environment, api, record, { ...options, deadline });
  await verifyQualification();
  if (selection && digest(await nativeSelection()) !== digest(selection))
    throw new Error("native wake selection changed after retained intent; no POST");
  await readRefs();
  if (manual && Date.now() >= Date.parse(config.manual_expires_at!))
    throw new Error("manual wake appointment expired before dispatch; no POST");
  if (performance.now() - started > wakeJobDeadlineMilliseconds)
    throw new Error("wake-up deadline elapsed before dispatch; no POST");
  // No retry and no replacement destination after an ambiguous provider effect.
  let response: WakeResponse;
  try {
    response = await api.dispatch(destinationWorkflowName(config), body, async (received) => {
      await record("dispatch-response", received);
    });
  } catch {
    await record("dispatch-ambiguous-no-retry", { response: "unavailable" });
    throw new Error("wake-up dispatch requires controller-run readback; no retry");
  }
  if (
    response.status !== 200 ||
    !isRecord(response.body) ||
    !Number.isSafeInteger(response.body.workflow_run_id) ||
    Number(response.body.workflow_run_id) < 1 ||
    response.body.run_url !==
      `https://api.github.com/${prefix}/actions/runs/${String(response.body.workflow_run_id)}` ||
    response.body.html_url !==
      `https://github.com/${repository}/actions/runs/${String(response.body.workflow_run_id)}`
  ) {
    await record("dispatch-not-confirmed-no-retry", { status: response.status ?? null });
    throw new Error("wake-up dispatch was not confirmed; retain original attempt");
  }
  const runId = String(response.body.workflow_run_id);
  await record("dispatch-provider-acknowledged-only", {
    controller_run_id: runId,
    endpoint: response.body.run_url,
  });
  const observed =
    config.schema_version >= 4
      ? await observeJobTokenDispatchRun(
          api,
          {
            run_id: runId,
            revision: config.revision,
            workflow: destinationWorkflow(config),
            display_title: destinationTitle(
              config,
              environment.GITHUB_RUN_ID!,
              environment.GITHUB_SHA,
            ),
          },
          record,
          deadline,
        )
      : await api.run(runId);
  inspectWakeControllerRun(
    observed,
    config,
    environment.GITHUB_RUN_ID!,
    runId,
    environment.GITHUB_SHA,
  );
  const result = {
    authority: "none",
    decision: "dispatch-acknowledged-only" as const,
    controller: config,
    wake_run_id: environment.GITHUB_RUN_ID,
    controller_run_id: runId,
    qualification:
      "No candidate, protected run, provider enforcement, capacity or publication acceptance",
  };
  await record("dispatch-acknowledged", result);
  active();
  return result;
}

/** Fixed scheduling only: data here never authenticates a candidate or effect. */
/** Workflow variables map an unconfigured purpose to the empty string. Only
 * absent/empty is inert; malformed configured JSON must still refuse. */
export function readControllerWakeSetupFromEnvironment(env: NodeJS.ProcessEnv = process.env) {
  const parsed = (value: string | undefined): unknown =>
    value === undefined || value === "" ? null : JSON.parse(value);
  const application = parsed(env.PORTCOVE_CONTROLLER_WAKE);
  const catalog = parsed(env.PORTCOVE_CATALOG_CONTROLLER_WAKE);
  if (!isRecord(application) || !Object.hasOwn(application, "predecessor"))
    return { choices: inspectControllerWakeChoices(application, catalog) };
  const { predecessor: raw, ...active } = application;
  const choices = inspectControllerWakeChoices(active, catalog);
  const current = choices[0]!;
  if (
    catalog !== null ||
    current.schema_version < 4 ||
    !isRecord(raw) ||
    Object.keys(raw).sort().join(",") !==
      (Object.hasOwn(raw, "receiver_outcome")
        ? "configuration,intent_artifact_id,intent_sha256,receiver_outcome,receiver_run_id,wake_run_id"
        : "configuration,intent_artifact_id,intent_sha256,receiver_run_id,wake_run_id") ||
    (Object.hasOwn(raw, "receiver_outcome") && raw.receiver_outcome !== "held-tools-only") ||
    typeof raw.intent_sha256 !== "string" ||
    !/^[a-f0-9]{64}$/u.test(raw.intent_sha256)
  )
    throw new Error("invalid application wake predecessor appointment");
  const positiveId = (value: unknown) => {
    if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 1)
      throw new Error("invalid wake predecessor identity");
    return value;
  };
  const configuration = inspectControllerWakeConfiguration(raw.configuration);
  if (
    configuration.schema_version !== 4 ||
    configuration.publication_purpose !== "application" ||
    configuration.namespace !== current.namespace ||
    configuration.dispatch_actor_id !== current.dispatch_actor_id ||
    configuration.activation_started_at !== current.activation_started_at ||
    configuration.wake_workflow_sha256 !== current.wake_workflow_sha256 ||
    configuration.revision === current.revision ||
    configuration.execution_ref === current.execution_ref
  )
    throw new Error("wake predecessor differs from the appointed application boundary");
  const predecessor: WakePredecessor = {
    configuration,
    wake_run_id: positiveId(raw.wake_run_id),
    receiver_run_id: positiveId(raw.receiver_run_id),
    intent_artifact_id: positiveId(raw.intent_artifact_id),
    intent_sha256: raw.intent_sha256,
    ...(raw.receiver_outcome === "held-tools-only"
      ? { receiver_outcome: raw.receiver_outcome }
      : {}),
  };
  return { choices, predecessor };
}

export function inspectControllerWakeChoices(application: unknown, catalog: unknown) {
  const configs = [application, catalog]
    .filter((value) => value != null)
    .map(inspectControllerWakeConfiguration);
  if (configs.length < 1) throw new Error("no configured automatic controller purpose");
  if (
    application != null &&
    configs[0]!.schema_version >= 3 &&
    configs[0]!.publication_purpose !== "application"
  )
    throw new Error("application wake purpose differs");
  if (
    catalog != null &&
    !(
      configs.at(-1)!.schema_version >= 3 &&
      configs.at(-1)!.publication_purpose === "catalog-publication"
    )
  )
    throw new Error("catalog wake purpose differs");
  if (configs.length === 2) {
    const [a, b] = configs;
    if (a!.manual_actor_id || b!.manual_actor_id)
      throw new Error("manual wake requires a single appointed purpose");
    if (
      a!.schema_version < 3 ||
      b!.schema_version < 3 ||
      a!.schema_version !== b!.schema_version ||
      (a!.schema_version === 4 && a!.dispatch_actor_id !== b!.dispatch_actor_id) ||
      a!.namespace !== b!.namespace ||
      a!.revision !== b!.revision ||
      a!.execution_ref !== b!.execution_ref ||
      a!.workflow_sha256 !== b!.workflow_sha256 ||
      a!.wake_workflow_sha256 !== b!.wake_workflow_sha256 ||
      a!.activation_started_at !== b!.activation_started_at
    )
      throw new Error("automatic purposes require one shared controller/journal/history boundary");
  }
  return configs;
}
export function selectControllerWakePurpose(
  configs: ReturnType<typeof inspectControllerWakeChoices>,
  runNumber: unknown,
  priority: unknown = null,
) {
  if (typeof runNumber !== "number" || !Number.isSafeInteger(runNumber) || runNumber < 1)
    throw new Error("actual automatic run number required");
  if (priority !== null) {
    const purpose = inspectControllerExecutionPurpose(priority);
    const selected = configs.find(
      (config) => (config.publication_purpose ?? "application") === purpose,
    );
    if (!selected) throw new Error("pending journal purpose is not configured");
    return selected;
  }
  return configs[(runNumber - 1) % configs.length]!;
}
export async function readWakePurposePriority(api: Pick<Api, "ref" | "file">, namespace: string) {
  const ref = `heads/${namespace}-coordinator-state`;
  const before = await api.ref(ref);
  if (
    !isRecord(before) ||
    before.ref !== `refs/heads/${namespace}-coordinator-state` ||
    !isRecord(before.object) ||
    before.object.type !== "commit" ||
    typeof before.object.sha !== "string" ||
    !/^[a-f0-9]{40}$/u.test(before.object.sha)
  )
    throw new Error("wake journal routing ref unavailable");
  const raw = await api.file("state.json", before.object.sha);
  const bytes = sourceBytes(raw, "state.json");
  const state: unknown = JSON.parse(bytes.toString("utf8"));
  if (
    digest(before) !== digest(await api.ref(ref)) ||
    !isRecord(state) ||
    state.schema_version !== 1 ||
    !isRecord(state.input)
  )
    throw new Error("wake journal routing snapshot changed");
  if (
    Object.keys(state).sort().join(",") !== "input,previous,schema_version" ||
    (state.previous !== null &&
      (typeof state.previous !== "string" || !/^[a-f0-9]{40}$/u.test(state.previous)))
  )
    throw new Error("wake routing checkpoint schema malformed");
  const input = state.input;
  if (
    !Object.hasOwn(input, "active_candidate") ||
    (input.active_candidate !== null && !isRecord(input.active_candidate)) ||
    !isRecord(input.controller) ||
    !isRecord(input.controller.capacity_attempt) ||
    !Object.hasOwn(input.controller.capacity_attempt, "operation") ||
    (input.controller.capacity_attempt.operation !== null &&
      !isRecord(input.controller.capacity_attempt.operation))
  )
    throw new Error("wake routing reservation/capacity unavailable");
  for (const key of ["review_request", "catalog_review_request", "catalog_publication"])
    if (input[key] != null && !isRecord(input[key]))
      throw new Error("wake routing subject malformed");
  if (input.active_candidate != null || input.review_request != null) return "application";
  const controller = isRecord(input.controller) ? input.controller : null;
  const capacity =
    controller && isRecord(controller.capacity_attempt) ? controller.capacity_attempt : null;
  const operation = capacity && isRecord(capacity.operation) ? capacity.operation : null;
  if (
    operation &&
    !["pending", "succeeded", "recovered", "capacity-refused", "ambiguous"].includes(
      String(operation.outcome),
    )
  )
    throw new Error("wake routing outcome unknown");
  if (operation && !["succeeded", "recovered"].includes(String(operation.outcome)))
    return operation.catalog_publication != null ? "catalog-publication" : "application";
  if (input.catalog_publication != null) return "catalog-publication";
  if (applicationMetadataMaintenancePriority(input, new Date().toISOString())) return "application";
  if (input.catalog_review_request != null) return "catalog-publication";
  return null;
}
async function main() {
  const mode = process.argv[2];
  if (process.argv.length !== 3 || (mode !== "--prepare" && mode !== "--dispatch"))
    throw new Error("choose fixed wake prepare or dispatch; no candidate arguments");
  if (process.env.NODE_OPTIONS || process.env.NODE_PATH)
    throw new Error("wake refuses injected Node startup configuration");
  const temp = process.env.RUNNER_TEMP;
  if (!temp || !path.isAbsolute(temp)) throw new Error("private runner temporary root unavailable");
  const receipt = await open(
    path.join(temp, `portcove-controller-wake-${mode.slice(2)}.jsonl`),
    "wx",
    0o600,
  );
  try {
    const upperDeadline = performance.now() + wakeJobDeadlineMilliseconds;
    let deadline = performance.now() + 10000;
    const token = process.env.GH_TOKEN ?? "";
    const api = await createWakeProvider({
      credential: { kind: "explicit", token },
      deadline: upperDeadline,
      remainingDeadline: () => deadline,
      maxBytes: 2 * 1024 ** 2,
      apiVersion: "2026-03-10",
    });
    const jobs = await api.jobs(process.env.GITHUB_RUN_ID!);
    if (
      !isRecord(jobs) ||
      jobs.total_count !== 1 ||
      !Array.isArray(jobs.jobs) ||
      jobs.jobs.length !== 1 ||
      !isRecord(jobs.jobs[0]) ||
      jobs.jobs[0].name !== "Wake fixed application controller" ||
      String(jobs.jobs[0].run_id) !== process.env.GITHUB_RUN_ID ||
      jobs.jobs[0].run_attempt !== 1 ||
      jobs.jobs[0].head_sha !== process.env.GITHUB_SHA ||
      jobs.jobs[0].status !== "in_progress" ||
      typeof jobs.jobs[0].started_at !== "string"
    )
      throw new Error("actual wake job start unavailable; no renewed budget");
    const remaining =
      Date.parse(jobs.jobs[0].started_at) + wakeJobDeadlineMilliseconds - Date.now();
    if (!Number.isFinite(remaining) || remaining <= 0 || remaining > wakeJobDeadlineMilliseconds)
      throw new Error("actual wake job original budget exhausted or future-dated");
    deadline = Math.min(upperDeadline, performance.now() + remaining);
    const { choices, predecessor } = readControllerWakeSetupFromEnvironment();
    const selectedFile = path.join(temp, "controller-wake-selected.json");
    let selected: ReturnType<typeof inspectControllerWakeConfiguration>;
    if (mode === "--prepare") {
      const current = await api.run(process.env.GITHUB_RUN_ID);
      if (!isRecord(current) || String(current.id) !== process.env.GITHUB_RUN_ID)
        throw new Error("actual wake run number unavailable");
      const priority =
        choices.length === 2 ? await readWakePurposePriority(api, choices[0]!.namespace!) : null;
      selected = selectControllerWakePurpose(choices, current.run_number, priority);
      requireJobTokenWakeConfiguration(selected);
      await writeFile(selectedFile, JSON.stringify(selected), { flag: "wx", mode: 0o600 });
      if (!process.env.GITHUB_OUTPUT) throw new Error("wake selection output unavailable");
      await appendFile(
        process.env.GITHUB_OUTPUT,
        `dispatch_transport=${jobTokenDispatchTransport}\npublication_purpose=${selected.publication_purpose ?? "application"}\n`,
      );
    } else {
      const handle = await open(
        selectedFile,
        constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK,
      );
      let bytes: Buffer;
      try {
        const before = await handle.stat();
        if (!before.isFile() || before.nlink !== 1 || before.size < 1 || before.size > 65536)
          throw new Error("retained wake selection invalid");
        const buffer = Buffer.alloc(before.size + 1);
        let length = 0;
        for (;;) {
          const part = await handle.read(buffer, length, buffer.length - length, null);
          if (!part.bytesRead) break;
          length += part.bytesRead;
          if (length === buffer.length) break;
        }
        const after = await handle.stat();
        if (
          length !== before.size ||
          after.size !== before.size ||
          after.mtimeMs !== before.mtimeMs ||
          after.ctimeMs !== before.ctimeMs
        )
          throw new Error("retained wake selection changed");
        bytes = buffer.subarray(0, length);
      } finally {
        await handle.close();
      }
      selected = requireJobTokenWakeConfiguration(JSON.parse(bytes.toString("utf8")));
      if (!choices.some((config) => digest(config) === digest(selected)))
        throw new Error("retained selected wake configuration changed");
    }
    const result = await wakeRatifiedController(
      selected,
      process.env,
      api,
      async (phase, evidence) => {
        await receipt.writeFile(JSON.stringify({ schema_version: 1, phase, evidence }) + "\n");
        await receipt.sync();
      },
      mode === "--prepare"
        ? {
            mode: "prepare",
            deadline,
            approved_configurations: choices,
            ...(predecessor ? { predecessor } : {}),
          }
        : {
            mode: "dispatch",
            deadline,
            approved_configurations: choices,
            ...(predecessor ? { predecessor } : {}),
            directory: temp,
            artifact: {
              id: Number(process.env.PORTCOVE_WAKE_INTENT_ARTIFACT_ID),
              sha256: process.env.PORTCOVE_WAKE_INTENT_ARTIFACT_SHA256 ?? "",
            },
          },
    );
    if (mode === "--prepare") {
      if (!process.env.GITHUB_OUTPUT) throw new Error("wake intent output unavailable");
      await appendFile(
        process.env.GITHUB_OUTPUT,
        `intent_ready=${result.decision === "intent-prepared-only"}\n`,
      );
    }
    if (result.decision === "intent-prepared-only") {
      const intent = await open(path.join(temp, "controller-wake-intent.json"), "wx", 0o600);
      try {
        await intent.writeFile(JSON.stringify(result.intent) + "\n");
        await intent.sync();
      } finally {
        await intent.close();
      }
    }
    console.log(JSON.stringify(result));
  } finally {
    await receipt.close();
  }
}
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url))
  main().catch((error) => {
    console.error(errorMessage(error));
    process.exitCode = 1;
  });
