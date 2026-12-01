import { isDeepStrictEqual } from "node:util";
import { releaseCanonicalDigest } from "./release-canonical.mts";
import {
  activeRefRuleset,
  controllerTagPatterns,
  hasControllerTagProtection,
  hasReceiptTagProtection,
  receiptTagNamespaces,
  hasOnlyRules,
  matchesControllerTagPattern,
  receiptBareNameRefList,
  receiptNestedNamePatternList,
  receiptTagPatternList,
  releaseOwner,
  releaseReceiptWriter,
} from "./release-ref-rulesets.mts";
import { isRecord } from "./runtime-values.mts";
import {
  admissionBranchPattern,
  isCatalogAdmissionFenceRule,
} from "./discovery-admission-github.mts";
import { GitHubApiError } from "./github-operation.mts";

interface PullParameters extends Record<string, unknown> {
  allowed_merge_methods: string[];
  dismiss_stale_reviews_on_push: boolean;
  require_code_owner_review: boolean;
  require_last_push_approval: boolean;
  required_approving_review_count: number;
  require_extra_approval_for_unattributed_changes: boolean;
  required_review_thread_resolution: boolean;
  required_reviewers?: unknown[];
}
interface StatusCheck extends Record<string, unknown> {
  context: string;
  integration_id?: number | null;
}
interface StatusParameters extends Record<string, unknown> {
  required_status_checks: StatusCheck[];
  strict_required_status_checks_policy: boolean;
  do_not_enforce_on_create: boolean;
}
interface RawRule {
  type: string;
  parameters?: unknown;
}
function record(value: unknown, label = "repository settings"): Record<string, unknown> {
  if (!isRecord(value)) throw new Error(`${label} must be an object`);
  return value;
}
function records(value: unknown, label = "repository settings"): Record<string, unknown>[] {
  if (!Array.isArray(value)) throw new Error(`${label} must be an array`);
  const values: unknown[] = value;
  return values.map((item) => record(item, label));
}
function rules(value: unknown): RawRule[] {
  return records(record(value).rules, "ruleset rules").map((rule) => {
    if (typeof rule.type !== "string") throw new Error("ruleset rule type must be text");
    return { ...rule, type: rule.type };
  });
}
function pullParameters(value: unknown): PullParameters {
  function assertParameters(value: unknown): asserts value is PullParameters {
    const fields = record(value, "pull-request parameters");
    if (
      !Array.isArray(fields.allowed_merge_methods) ||
      !fields.allowed_merge_methods.every((item: unknown) => typeof item === "string") ||
      typeof fields.required_approving_review_count !== "number"
    )
      throw new Error("Malformed pull-request parameters");
    for (const key of [
      "dismiss_stale_reviews_on_push",
      "require_code_owner_review",
      "require_last_push_approval",
      "require_extra_approval_for_unattributed_changes",
      "required_review_thread_resolution",
    ])
      if (typeof fields[key] !== "boolean") throw new Error("Malformed pull-request parameters");
    if (fields.required_reviewers !== undefined && !Array.isArray(fields.required_reviewers))
      throw new Error("Malformed required reviewers");
  }
  assertParameters(value);
  return value;
}
function statusParameters(value: unknown): StatusParameters {
  function assertParameters(value: unknown): asserts value is StatusParameters {
    const fields = record(value, "status-check parameters");
    if (
      typeof fields.strict_required_status_checks_policy !== "boolean" ||
      typeof fields.do_not_enforce_on_create !== "boolean"
    )
      throw new Error("Malformed status-check parameters");
    for (const check of records(fields.required_status_checks, "required status checks")) {
      if (
        typeof check.context !== "string" ||
        (check.integration_id !== undefined &&
          check.integration_id !== null &&
          (typeof check.integration_id !== "number" || !Number.isInteger(check.integration_id)))
      )
        throw new Error("Malformed status-check identity");
    }
  }
  assertParameters(value);
  return value;
}

const expectedChecks = ["catalog", "dependency-review", "frontend", "rust", "rust-quality"];
const repositorySettingNames = [
  "allow_auto_merge",
  "merge_commit_title",
  "merge_commit_message",
] as const;
const expectedBypassActors = [
  {
    actor_id: 5,
    actor_type: "RepositoryRole",
    bypass_mode: "pull_request",
  },
];

function requiredRule(ruleset: unknown, type: string) {
  const matches = rules(ruleset).filter((rule) => rule.type === type);
  if (matches.length !== 1) throw new Error(`ruleset must contain exactly one ${type} rule`);
  const match = matches[0];
  if (!match) throw new Error(`ruleset must contain exactly one ${type} rule`);
  return match;
}

export function validateRepositorySettings(rulesetValue: unknown, securityValue: unknown) {
  const ruleset = record(rulesetValue),
    security = record(securityValue);
  assertExactKeys(
    security,
    ["schema_version", "repository", "private_vulnerability_reporting", ...repositorySettingNames],
    "repository security configuration",
  );
  if (security.schema_version !== 2)
    throw new Error("repository security schema_version must be 2");
  if (
    typeof security.repository !== "string" ||
    !security.repository.match(/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/)
  ) {
    throw new Error("repository security configuration has an invalid repository");
  }
  if (security.private_vulnerability_reporting !== true) {
    throw new Error("private vulnerability reporting must be enabled");
  }
  if (security.allow_auto_merge !== true) {
    throw new Error("repository auto-merge capability must be enabled");
  }
  if (security.merge_commit_title !== "PR_TITLE" || security.merge_commit_message !== "BLANK") {
    throw new Error("merge commits must use the pull request title with a blank generated body");
  }
  if (ruleset.name !== "Protect main" || ruleset.target !== "branch") {
    throw new Error("ruleset must target branches under the stable Protect main name");
  }
  if (ruleset.enforcement !== "active") throw new Error("ruleset enforcement must be active");
  if (JSON.stringify(ruleset.bypass_actors) !== JSON.stringify(expectedBypassActors)) {
    throw new Error("main protection must define only the pull-request repository-admin bypass");
  }
  const refs =
    isRecord(ruleset.conditions) && isRecord(ruleset.conditions.ref_name)
      ? ruleset.conditions.ref_name
      : undefined;
  if (
    JSON.stringify(refs?.include) !== JSON.stringify(["refs/heads/main"]) ||
    (refs?.exclude !== undefined && (!Array.isArray(refs.exclude) || refs.exclude.length > 0))
  ) {
    throw new Error("ruleset must include only refs/heads/main");
  }
  requiredRule(ruleset, "deletion");
  requiredRule(ruleset, "non_fast_forward");
  const pullRequest = pullParameters(requiredRule(ruleset, "pull_request").parameters);
  if (
    JSON.stringify(pullRequest.allowed_merge_methods) !==
      JSON.stringify(["merge", "squash", "rebase"]) ||
    pullRequest.required_approving_review_count !== 0 ||
    !pullRequest.dismiss_stale_reviews_on_push ||
    pullRequest.require_last_push_approval ||
    pullRequest.require_code_owner_review ||
    pullRequest.require_extra_approval_for_unattributed_changes !== true ||
    !pullRequest.required_review_thread_resolution
  ) {
    throw new Error(
      "pull requests must preserve merge, squash and rebase plus zero approvals, no last-push or CODEOWNERS approval, and resolved review threads",
    );
  }
  const statusChecks = statusParameters(requiredRule(ruleset, "required_status_checks").parameters);
  const contexts = statusChecks.required_status_checks.map((check) => check.context).sort();
  if (
    JSON.stringify(contexts) !== JSON.stringify(expectedChecks) ||
    statusChecks.strict_required_status_checks_policy !== false ||
    !statusChecks.do_not_enforce_on_create
  ) {
    throw new Error(
      `required status checks must be exactly ${expectedChecks.join(", ")} and must allow independently reviewed behind-main heads`,
    );
  }
}

export function projectRuleset(value: unknown) {
  const ruleset = record(value);
  return {
    name: ruleset.name,
    target: ruleset.target,
    enforcement: ruleset.enforcement,
    bypass_actors: ruleset.bypass_actors ?? [],
    conditions: ruleset.conditions,
    rules: rules(ruleset).map((rule) => {
      if (rule.type === "pull_request") {
        const parameters = pullParameters(rule.parameters);
        return {
          type: rule.type,
          parameters: {
            allowed_merge_methods: parameters.allowed_merge_methods,
            dismiss_stale_reviews_on_push: parameters.dismiss_stale_reviews_on_push,
            require_code_owner_review: parameters.require_code_owner_review,
            require_extra_approval_for_unattributed_changes:
              parameters.require_extra_approval_for_unattributed_changes,
            require_last_push_approval: parameters.require_last_push_approval,
            required_approving_review_count: parameters.required_approving_review_count,
            required_reviewers: parameters.required_reviewers ?? [],
            required_review_thread_resolution: parameters.required_review_thread_resolution,
          },
        };
      }
      if (rule.type === "required_status_checks") {
        const parameters = statusParameters(rule.parameters);
        return {
          type: rule.type,
          parameters: {
            do_not_enforce_on_create: parameters.do_not_enforce_on_create,
            required_status_checks: parameters.required_status_checks.map((check) => ({
              context: check.context,
              ...(Number.isInteger(check.integration_id)
                ? { integration_id: check.integration_id }
                : {}),
            })),
            strict_required_status_checks_policy: parameters.strict_required_status_checks_policy,
          },
        };
      }
      return { type: rule.type };
    }),
  };
}

const authorizedStatusCheckChanges = ["strict_required_status_checks_policy"] as const;

function assertExactKeys(value: unknown, expected: readonly string[], label: string) {
  const actual = Object.keys(record(value ?? {}, label)).sort();
  const wanted = [...expected].sort();
  if (!isDeepStrictEqual(actual, wanted)) {
    throw new Error(`${label} has unexpected parameters; refusing the bounded migration`);
  }
}

export function rulesetMigration(actualRuleset: unknown, desiredRuleset: unknown) {
  if (!actualRuleset)
    throw new Error(
      "Protect main ruleset is not configured; refusing to create replacement protection",
    );
  const actualPullRequestRule = requiredRule(actualRuleset, "pull_request");
  const desiredPullRequestRule = requiredRule(desiredRuleset, "pull_request");
  assertExactKeys(
    actualPullRequestRule.parameters,
    Object.keys(record(desiredPullRequestRule.parameters)),
    "Protect main pull-request rule",
  );
  const actualStatusRule = requiredRule(actualRuleset, "required_status_checks");
  const desiredStatusRule = requiredRule(desiredRuleset, "required_status_checks");
  assertExactKeys(
    actualStatusRule.parameters,
    Object.keys(record(desiredStatusRule.parameters)),
    "Protect main status-check rule",
  );
  for (const check of statusParameters(actualStatusRule.parameters).required_status_checks) {
    const keys = Number.isInteger(check.integration_id)
      ? ["context", "integration_id"]
      : ["context"];
    assertExactKeys(check, keys, `Protect main status check ${check.context ?? "<unnamed>"}`);
  }
  const payload = projectRuleset(actualRuleset);
  const actualStatusChecks = statusParameters(
    requiredRule(payload, "required_status_checks").parameters,
  );
  const desiredStatusChecks = statusParameters(
    requiredRule(desiredRuleset, "required_status_checks").parameters,
  );
  const changes = [];
  for (const name of authorizedStatusCheckChanges) {
    if (actualStatusChecks[name] !== desiredStatusChecks[name]) {
      changes.push({
        path: `required_status_checks.${name}`,
        from: actualStatusChecks[name],
        to: desiredStatusChecks[name],
      });
      actualStatusChecks[name] = desiredStatusChecks[name];
    }
  }
  if (!isDeepStrictEqual(payload, desiredRuleset)) {
    throw new Error(
      "Protect main has unexpected out-of-scope drift; refusing the bounded migration",
    );
  }
  return { payload, changes };
}

export function repositoryApplyPlan({
  rulesets,
  actualRuleset,
  securityStatus,
  repositoryStatus,
  desiredRuleset,
  desiredRepository,
}: {
  rulesets: unknown;
  actualRuleset: unknown;
  securityStatus: unknown;
  repositoryStatus: unknown;
  desiredRuleset: unknown;
  desiredRepository: unknown;
}) {
  const desired = record(desiredRuleset);
  const existing = records(rulesets, "ruleset summaries").find(
    (ruleset) => ruleset.name === desired.name && ruleset.target === desired.target,
  );
  if (!existing)
    throw new Error(
      "Protect main ruleset is not configured; refusing to create replacement protection",
    );
  if (
    isRecord(actualRuleset) &&
    actualRuleset.id !== undefined &&
    actualRuleset.id !== existing.id
  ) {
    throw new Error(
      "Protect main ruleset identity changed during inspection; refusing the bounded migration",
    );
  }
  const migration = rulesetMigration(actualRuleset, desiredRuleset);
  const repository = repositorySettingsMigration(repositoryStatus, desiredRepository);
  return {
    rulesetEndpoint: `rulesets/${String(existing.id)}`,
    rulesetPayload: migration.payload,
    rulesetChanges: migration.changes,
    enablePrivateReporting: record(securityStatus).enabled !== true,
    repositoryChanges: repository.changes,
    repositoryPayload: repository.payload,
  };
}

export function repositorySettingsMigration(actualValue: unknown, desiredValue: unknown) {
  const actual = record(actualValue),
    desired = record(desiredValue);
  assertExactKeys(desired, repositorySettingNames, "desired repository settings");
  const changes = repositorySettingNames
    .filter((name) => actual[name] !== desired[name])
    .map((name) => ({ path: name, from: actual[name], to: desired[name] }));
  return {
    changes,
    payload: Object.fromEntries(changes.map((change) => [change.path, change.to])),
  };
}

export interface RepositorySettingsOperations {
  readRulesets(): Promise<unknown>;
  readRuleset(id: number): Promise<unknown>;
  readRepository(): Promise<unknown>;
  readPrivateReporting(): Promise<unknown>;
  updateRuleset(id: number, payload: unknown): Promise<unknown>;
  updateRepository(payload: unknown): Promise<unknown>;
  enablePrivateReporting(): Promise<unknown>;
}

/** The owning policy receives operations, never SDK objects or CLI protocols. */
export async function reconcileRepositorySettings(
  desiredRuleset: unknown,
  desiredSecurity: unknown,
  mode: "--plan" | "--check" | "--apply",
  api: RepositorySettingsOperations,
) {
  validateRepositorySettings(desiredRuleset, desiredSecurity);
  const ruleset = record(desiredRuleset),
    security = record(desiredSecurity);
  const repo = security.repository;
  if (typeof repo !== "string") throw new Error("Invalid configured repository");
  const desiredRepository = Object.fromEntries(
    repositorySettingNames.map((name) => [name, security[name]]),
  );
  const snapshot = async () => {
    const summaries = records(await api.readRulesets());
    const securityStatus = await api.readPrivateReporting();
    const repositoryStatus = await api.readRepository();
    const matches = summaries.filter(
      (item) => item.name === ruleset.name && item.target === ruleset.target,
    );
    if (matches.length !== 1) throw new Error("Protect main ruleset is missing or ambiguous");
    const id = matches[0]!.id;
    if (typeof id !== "number" || !Number.isSafeInteger(id) || id < 1)
      throw new Error("Protect main ruleset has an invalid identity");
    const actual = await api.readRuleset(id);
    return { summaries, securityStatus, repositoryStatus, actual, id };
  };
  const before = await snapshot();
  const plan = repositoryApplyPlan({
    rulesets: before.summaries,
    actualRuleset: before.actual,
    securityStatus: before.securityStatus,
    repositoryStatus: before.repositoryStatus,
    desiredRuleset: ruleset,
    desiredRepository,
  });
  if (mode === "--plan")
    return {
      kind: "plan" as const,
      output: {
        ruleset: plan.rulesetChanges,
        repository: plan.repositoryChanges,
        privateVulnerabilityReporting: plan.enablePrivateReporting
          ? [{ path: "private_vulnerability_reporting", from: false, to: true }]
          : [],
      },
    };
  let observed = before;
  let mutationError: unknown;
  let mutationFailed = false;
  let wrote = false;
  const unknownOutcome = (message: string, readbackError?: unknown) => {
    const provider =
      mutationError instanceof GitHubApiError
        ? mutationError
        : readbackError instanceof GitHubApiError
          ? readbackError
          : undefined;
    return new GitHubApiError("mutation_unknown", message, {
      operation: "repository-settings.apply",
      status: provider?.status ?? null,
      requestId: provider?.requestId ?? null,
      rateLimit: provider?.rateLimit ?? null,
      retryAfter: provider?.retryAfter ?? null,
      responseDate: provider?.responseDate ?? null,
      responseBytes: provider?.responseBytes ?? null,
    });
  };
  if (mode === "--apply") {
    try {
      if (plan.rulesetChanges.length) {
        wrote = true;
        await api.updateRuleset(before.id, plan.rulesetPayload);
      }
      if (plan.repositoryChanges.length) {
        wrote = true;
        await api.updateRepository(plan.repositoryPayload);
      }
      if (plan.enablePrivateReporting) {
        wrote = true;
        await api.enablePrivateReporting();
      }
    } catch (error) {
      mutationFailed = true;
      mutationError = error;
    }
    try {
      observed = await snapshot();
      if (observed.id !== before.id)
        throw new Error("Protect main ruleset identity changed during application");
    } catch (error) {
      if (!wrote) throw error;
      throw unknownOutcome("Repository settings application could not be read back", error);
    }
  }
  const verify = () => {
    if (!isDeepStrictEqual(projectRuleset(observed.actual), projectRuleset(ruleset)))
      throw new Error("Protect main ruleset differs from .github/repository-ruleset.json");
    if (record(observed.securityStatus).enabled !== true)
      throw new Error("private vulnerability reporting is not enabled");
    const drift = repositorySettingsMigration(observed.repositoryStatus, desiredRepository).changes;
    if (drift.length)
      throw new Error(
        `repository settings differ from .github/repository-security.json: ${drift.map((change) => change.path).join(", ")}`,
      );
  };
  try {
    verify();
  } catch (error) {
    if (mutationFailed)
      throw unknownOutcome("Repository settings write outcome remains unconfirmed after readback");
    throw error;
  }
  return { kind: "checked" as const, repository: repo };
}

const releaseBranches = [
  "refs/heads/portcove-production-coordinator-state",
  "refs/heads/portcove-release-inputs",
  "refs/heads/portcove-release-pause",
] as const;

function releaseRuleset(
  name: string,
  target: "branch" | "tag",
  include: readonly string[],
  types: readonly string[],
  actors: readonly object[] = [],
  exclude: readonly string[] = [],
) {
  return {
    name,
    target,
    enforcement: "active",
    bypass_actors: actors,
    conditions: { ref_name: { include, exclude } },
    rules: types.map((type) => ({ type })),
  };
}

const releaseRulesets = {
  writer: releaseRuleset(
    "Portcove release state writer",
    "branch",
    releaseBranches.slice(0, 2),
    ["update"],
    [{ actor_id: 5632044, actor_type: "Integration", bypass_mode: "always" }],
  ),
  retention: releaseRuleset("Portcove release branch retention", "branch", releaseBranches, [
    "creation",
    "deletion",
    "non_fast_forward",
  ]),
  pause: releaseRuleset(
    "Portcove publication pause owner update",
    "branch",
    [releaseBranches[2]],
    ["update"],
    [releaseOwner],
  ),
  immutable: releaseRuleset("Portcove controller tag immutability", "tag", controllerTagPatterns, [
    "update",
    "deletion",
  ]),
  creator: releaseRuleset(
    "Portcove controller tag creation",
    "tag",
    controllerTagPatterns,
    ["creation"],
    [releaseOwner],
  ),
  // Owner decisions on #534 (2026-11-13, 2026-11-14): only the owner (and agents
  // acting as the owner) may create any `v*` tag, previews included, because a
  // `v*` tag run can reach the updater key. Nightly previews are signed from
  // `main` and use `nightly-*` tags. Update and deletion stay forbidden for all.
  versionCreator: releaseRuleset(
    "Portcove release tag creation",
    "tag",
    ["refs/tags/v*"],
    ["creation"],
    [releaseOwner],
  ),
  // Nightly previews are published under `nightly-*` tags created by GitHub Actions,
  // which cannot be a bypass actor on a user-owned repository, so creation stays
  // open. Only the owner may move or delete one; a published release locks it too.
  nightlyImmutable: releaseRuleset(
    "Portcove nightly tag immutability",
    "tag",
    ["refs/tags/nightly-*"],
    ["update", "deletion"],
    [releaseOwner],
  ),
  // Owner decision on #1422 (2026-11-23): preparation receipts are allocation
  // authority that later commands no longer re-verify against raw commits, so
  // nobody, the owner included, may move or delete one.
  receiptImmutable: releaseRuleset(
    "Portcove release receipt tag immutability",
    "tag",
    receiptTagPatternList,
    ["update", "deletion"],
  ),
  // Creation stays with the existing release state writer App, which already
  // owns the coordinator state branch updated in the same atomic transaction.
  receiptCreator: releaseRuleset(
    "Portcove release receipt tag creation",
    "tag",
    receiptTagPatternList,
    ["creation"],
    [releaseReceiptWriter],
  ),
  // Owner decision on #1422 (2026-11-24): names nested below a receipt name are
  // receipt-shaped but outside the one-component receipt patterns. Nobody, the
  // writer App and owner included, may create one; readers would otherwise
  // refuse the namespace. Release consumers do not require this policy.
  receiptNestedDenial: releaseRuleset(
    "Portcove release receipt nested name denial",
    "tag",
    receiptNestedNamePatternList,
    ["creation"],
  ),
  // Owner decision on #1422 (2026-11-29): a tag named exactly a receipt prefix
  // would block, through Git's directory/file ref conflict, the creation of
  // every receipt below it. Nobody, the writer App and owner included, may
  // create one. Exact refs only. Release consumers do not require this policy.
  receiptBareDenial: releaseRuleset(
    "Portcove release receipt bare name denial",
    "tag",
    receiptBareNameRefList,
    ["creation"],
  ),
  // Publication hosting (docs/design/PUBLICATION-HOSTING.md, O-H3): the Pages
  // pointer branch can be advanced with ordinary pushes by GITHUB_TOKEN, so
  // creation and updates stay open, but nobody may rewrite or delete it.
  pagesState: releaseRuleset(
    "Portcove Pages pointer retention",
    "branch",
    ["refs/heads/pages-state"],
    ["deletion", "non_fast_forward"],
  ),
  // O-H3: a tag named `main` could pose as the branch in run provenance
  // (`head_branch`), so nobody may create one.
  mainTagDenial: releaseRuleset(
    "Portcove main tag denial",
    "tag",
    ["refs/tags/main"],
    ["creation"],
  ),
  // O-H5: once Pages deploys from GitHub Actions, the legacy branch stops
  // changing for everyone. Proposed only for an explicit stage; removing it
  // for a flip-back (O-H4r) is a manual, owner-authorized step.
  legacyPagesFreeze: releaseRuleset(
    "Portcove legacy Pages freeze",
    "branch",
    ["refs/heads/gh-pages"],
    ["update", "deletion", "non_fast_forward"],
  ),
};

/** Publication-hosting policies created after every release stage, one per
 * apply. Their absence is reported as pending rather than as drift. */
const stagedPagesPolicyNames = [
  releaseRulesets.pagesState.name,
  releaseRulesets.mainTagDenial.name,
  releaseRulesets.legacyPagesFreeze.name,
] as const;

/** The explicit stage that alone proposes the legacy Pages freeze. */
export const legacyPagesFreezeStage = "legacy-pages-freeze";

export type ReleaseRulesetPlanOptions = {
  /** Set only when the caller states that the Pages switch is complete. */
  stage?: typeof legacyPagesFreezeStage;
  /** `build_type` from `GET /repos/{owner}/{repo}/pages`, read for the stage. */
  pagesBuildType?: unknown;
};

function releaseRulesetContract(value: unknown) {
  const row = record(value, "release ruleset");
  return {
    name: row.name,
    target: row.target,
    enforcement: row.enforcement,
    conditions: row.conditions,
    rules: row.rules,
    bypass_actors: row.bypass_actors,
  };
}

type ReleaseRulesetPayload = ReturnType<typeof releaseRuleset>;
type ReleaseRulesetMutation =
  | { action: "update"; id: number; payload: ReleaseRulesetPayload }
  | { action: "create"; payload: ReleaseRulesetPayload }
  | { action: "delete"; policies: { id: number; refs: string[] }[]; replacements: number[] };

function sameReleaseRuleset(
  actual: ReturnType<typeof releaseRulesetContract>,
  desired: ReleaseRulesetPayload,
) {
  const { include, exclude } = desired.conditions.ref_name;
  if (!isRecord(actual.conditions) || !isRecord(actual.conditions.ref_name)) return false;
  const actualIncludes = actual.conditions.ref_name.include;
  return (
    actual.name === desired.name &&
    actual.target === desired.target &&
    actual.enforcement === desired.enforcement &&
    isDeepStrictEqual(actual.bypass_actors, desired.bypass_actors) &&
    Array.isArray(actual.rules) &&
    hasOnlyRules(
      actual.rules,
      desired.rules.map(({ type }) => type),
    ) &&
    Object.keys(actual.conditions).length === 1 &&
    Object.keys(actual.conditions.ref_name).length === 2 &&
    isDeepStrictEqual(actual.conditions.ref_name.exclude, exclude) &&
    Array.isArray(actualIncludes) &&
    actualIncludes.length === include.length &&
    include.every((ref) => actualIncludes.includes(ref))
  );
}

/** The catalog admission branch fence (owned by catalog admission, see
 * docs/DAILY-PORT-DISCOVERY.md) shares the repository ruleset inventory. The
 * release planner preserves it only in its exact reviewed shape and never
 * creates, changes, deletes or counts it toward a release policy. */
function isCatalogAdmissionFence(row: ReturnType<typeof releaseRulesetContract>) {
  const conditions = isRecord(row.conditions) ? row.conditions : undefined;
  const refName = conditions && isRecord(conditions.ref_name) ? conditions.ref_name : undefined;
  return (
    row.target === "branch" &&
    row.enforcement === "active" &&
    Array.isArray(row.bypass_actors) &&
    row.bypass_actors.length === 0 &&
    conditions !== undefined &&
    Object.keys(conditions).length === 1 &&
    refName !== undefined &&
    Object.keys(refName).length === 2 &&
    isDeepStrictEqual(refName.include, [admissionBranchPattern]) &&
    isDeepStrictEqual(refName.exclude, []) &&
    Array.isArray(row.rules) &&
    row.rules.length === 2 &&
    ["update", "deletion"].every((type) =>
      (row.rules as unknown[]).some(
        (rule) =>
          isCatalogAdmissionFenceRule(rule, type) &&
          isRecord(rule) &&
          Object.keys(rule).every((key) => key === "type" || key === "parameters") &&
          (rule.parameters === undefined ||
            (isRecord(rule.parameters) && Object.keys(rule.parameters).length === 1)),
      ),
    )
  );
}

/** Plan one stage. Establish and read back coverage before a later
 * invocation can remove any redundant objects. The two unrelated repository policies are
 * retained as part of the inventory binding. */
export function planReleaseRulesets(
  inventory: unknown,
  refs: Readonly<Record<string, string>>,
  desiredMain: unknown,
  options: ReleaseRulesetPlanOptions = {},
) {
  if (options.stage !== undefined && options.stage !== legacyPagesFreezeStage)
    throw new Error("Unknown release ruleset stage");
  const details = records(inventory, "complete release ruleset inventory");
  const rows = details
    .map((row) => {
      if (
        typeof row.id !== "number" ||
        !Number.isSafeInteger(row.id) ||
        row.id < 1 ||
        row.source_type !== "Repository" ||
        row.source !== "boburning/portcove"
      )
        throw new Error("Release ruleset migration found an unexpected policy source or ID");
      return { ...releaseRulesetContract(row), id: row.id };
    })
    .sort((a, b) => a.id - b.id);
  if (new Set(rows.map((row) => row.id)).size !== rows.length)
    throw new Error("Release ruleset inventory contains duplicate IDs");
  const find = (desired: ReleaseRulesetPayload) => {
    const matches = rows.filter((row) => row.name === desired.name);
    if (matches.length > 1 || matches.some((row) => !sameReleaseRuleset(row, desired)))
      throw new Error(`Unexpected drift in ${desired.name}`);
    return matches[0];
  };
  const {
    writer,
    retention,
    pause,
    immutable,
    creator,
    versionCreator,
    nightlyImmutable,
    receiptImmutable,
    receiptCreator,
    receiptNestedDenial,
    receiptBareDenial,
    pagesState,
    mainTagDenial,
    legacyPagesFreeze,
  } = releaseRulesets;
  // The 2026-11-13 policy excluded preview tags; it is widened in place to every v* tag.
  const versionRows = rows.filter((row) => row.name === versionCreator.name);
  const narrowVersionCreator =
    versionRows.length === 1 &&
    sameReleaseRuleset(versionRows[0]!, {
      ...versionCreator,
      conditions: { ref_name: { include: ["refs/tags/v*"], exclude: ["refs/tags/v*-preview.*"] } },
    })
      ? versionRows[0]
      : undefined;
  const stable = {
    writer: find(writer),
    retention: find(retention),
    pause: find(pause),
    immutable: find(immutable),
    creator: find(creator),
    versionCreator: narrowVersionCreator ? undefined : find(versionCreator),
    nightlyImmutable: find(nightlyImmutable),
    receiptImmutable: find(receiptImmutable),
    receiptCreator: find(receiptCreator),
    receiptNestedDenial: find(receiptNestedDenial),
    receiptBareDenial: find(receiptBareDenial),
    pagesState: find(pagesState),
    mainTagDenial: find(mainTagDenial),
    legacyPagesFreeze: find(legacyPagesFreeze),
  };
  const main = details.filter((row) => row.name === "Protect main");
  const versionTags = find(
    releaseRuleset("Protect release tags", "tag", ["refs/tags/v*"], ["update", "deletion"]),
  );
  if (
    !stable.pause ||
    main.length !== 1 ||
    rulesetMigration(main[0], desiredMain).changes.length !== 0 ||
    !versionTags
  )
    throw new Error("Pause, main or version-tag policy differs from the existing contract");

  const known = new Set([
    main[0]!.id,
    versionTags.id,
    ...Object.values(stable).map((row) => row?.id),
    narrowVersionCreator?.id,
  ]);
  const oldWriters: { id: number; refs: string[] }[] = [];
  const oldRetention: { id: number; refs: string[] }[] = [];
  const oldTags: { id: number; refs: string[] }[] = [];
  const identities: Record<string, string> = {};
  const retainIdentity = (ref: string) => {
    const sha = refs[ref];
    if (!sha || !/^[a-f0-9]{40}$/u.test(sha))
      throw new Error(`Protected ref is absent or unverified: ${ref}`);
    identities[ref] = sha;
  };
  for (const ref of releaseBranches) retainIdentity(ref);
  for (const ref of Object.keys(refs))
    if (
      /^refs\/tags\/v[^/]*$/u.test(ref) ||
      controllerTagPatterns.some((pattern) => matchesControllerTagPattern(pattern, ref))
    )
      retainIdentity(ref);
  const admissionFences = rows.filter((row) => !known.has(row.id) && isCatalogAdmissionFence(row));
  if (admissionFences.length > 1)
    throw new Error("Multiple catalog admission branch rulesets; preserve them for review");
  for (const row of rows) {
    if (known.has(row.id) || admissionFences.includes(row)) continue;
    const conditions = record(record(row.conditions).ref_name);
    const first: unknown = Array.isArray(conditions.include) ? conditions.include[0] : undefined;
    const policy =
      typeof first === "string" && (row.target === "branch" || row.target === "tag")
        ? activeRefRuleset(row, row.target, first)
        : undefined;
    if (policy && new Set(policy.includes).size === policy.includes.length) {
      const entry = { id: row.id, refs: policy.includes };
      if (
        row.target === "branch" &&
        entry.refs.every((ref) => writer.conditions.ref_name.include.includes(ref)) &&
        hasOnlyRules(policy.rules, ["update"]) &&
        isDeepStrictEqual(policy.actors, writer.bypass_actors)
      ) {
        oldWriters.push(entry);
        continue;
      }
      if (
        row.target === "branch" &&
        entry.refs.every((ref) => retention.conditions.ref_name.include.includes(ref)) &&
        hasOnlyRules(policy.rules, ["creation", "deletion", "non_fast_forward"]) &&
        policy.actors.length === 0
      ) {
        oldRetention.push(entry);
        continue;
      }
      if (
        row.target === "tag" &&
        policy.actors.length === 0 &&
        hasOnlyRules(policy.rules, ["creation", "update", "deletion"]) &&
        entry.refs.every(
          (ref) =>
            !ref.includes("*") &&
            controllerTagPatterns.some((pattern) => matchesControllerTagPattern(pattern, ref)),
        )
      ) {
        for (const ref of entry.refs) retainIdentity(ref);
        oldTags.push(entry);
        continue;
      }
    }
    throw new Error(`Unrecognized release ruleset ${row.id}; preserve it for review`);
  }

  let next: ReleaseRulesetMutation | null = null;
  for (const [desired, existing, legacy] of [
    [writer, stable.writer, oldWriters],
    [retention, stable.retention, oldRetention],
  ] as const) {
    if (!existing) {
      const survivor = legacy[0];
      if (
        !survivor ||
        !desired.conditions.ref_name.include.every((ref) =>
          legacy.some((old) => old.refs.includes(ref)),
        )
      )
        throw new Error(`Incomplete predecessor coverage for ${desired.name}`);
      next ??= { action: "update", id: survivor.id, payload: desired };
    } else if (legacy[0]) {
      next ??= { action: "delete", policies: legacy, replacements: [existing.id] };
    }
  }
  const tagPolicies = [stable.immutable, stable.creator];
  if (!stable.immutable) next ??= { action: "create", payload: immutable };
  else if (!stable.creator) next ??= { action: "create", payload: creator };
  else if (oldTags[0]) {
    if (
      !oldTags.every(({ refs }) =>
        refs.every((ref) => hasControllerTagProtection(tagPolicies, ref)),
      )
    )
      throw new Error("Controller tag replacement coverage is incomplete");
    next ??= {
      action: "delete",
      policies: oldTags,
      replacements: [stable.immutable.id, stable.creator.id],
    };
  }
  if (narrowVersionCreator)
    next ??= { action: "update", id: narrowVersionCreator.id, payload: versionCreator };
  else if (!stable.versionCreator) next ??= { action: "create", payload: versionCreator };
  if (!stable.nightlyImmutable) next ??= { action: "create", payload: nightlyImmutable };
  // Immutability is established and read back before creation is restricted.
  if (!stable.receiptImmutable) next ??= { action: "create", payload: receiptImmutable };
  else if (!stable.receiptCreator) next ??= { action: "create", payload: receiptCreator };
  else if (!stable.receiptNestedDenial) next ??= { action: "create", payload: receiptNestedDenial };
  // Release receipt stages, this one included, precede the publication-hosting
  // stages, so the receipt protection never waits behind a pending Pages stage.
  else if (!stable.receiptBareDenial) next ??= { action: "create", payload: receiptBareDenial };
  // Publication hosting stages follow every release stage, one per apply.
  if (!stable.pagesState) next ??= { action: "create", payload: pagesState };
  else if (!stable.mainTagDenial) next ??= { action: "create", payload: mainTagDenial };
  if (options.stage === legacyPagesFreezeStage) {
    if (options.pagesBuildType !== "workflow")
      throw new Error(
        "The legacy Pages freeze requires the Pages source to be GitHub Actions (build_type workflow)",
      );
    if (next) throw new Error("The legacy Pages freeze is staged last; earlier stages are pending");
    if (!stable.legacyPagesFreeze) next = { action: "create", payload: legacyPagesFreeze };
  }
  if (next?.action === "create" && rows.length >= 75)
    throw new Error("No ruleset slot available after branch consolidation");
  return {
    count: rows.length,
    observation: releaseCanonicalDigest({
      rulesets: details.toSorted((a, b) => Number(a.id) - Number(b.id)),
      identities,
      // The freeze stage is reviewed against the observed Pages source too.
      ...(options.stage ? { stage: options.stage, pagesBuildType: options.pagesBuildType } : {}),
    }),
    next,
    stable,
    // Absent publication-hosting policies; `--check-release-rulesets` reports
    // them without failing.
    pending: stagedPagesPolicyNames.filter(
      (name) => !Object.values(stable).some((row) => row?.name === name),
    ),
    // Recognised non-release policies left exactly as they are.
    preserved: { catalogAdmission: admissionFences.map(({ id }) => id) },
    historical: {
      writer: oldWriters,
      retention: oldRetention,
      tags: oldTags,
    },
    identities,
  };
}

/** `--check-release-rulesets` passes when no stage remains, or when the only
 * remaining stage creates a pending publication-hosting policy. */
export function releaseRulesetCheckPasses(plan: ReturnType<typeof planReleaseRulesets>) {
  const { next, pending } = plan;
  return !next || (next.action === "create" && pending.includes(next.payload.name));
}

/** Fails closed unless every ratified coordinator namespace's receipt tags are
 * immutable for everyone and creatable only by the release state writer. */
export function requireReceiptTagProtection(rulesets: readonly unknown[]) {
  for (const namespace of receiptTagNamespaces)
    if (!hasReceiptTagProtection(rulesets, namespace))
      throw new Error(`Release receipt tag protection is absent or weaker for ${namespace}`);
}

/** Observed Pages publication cutover stage (docs/design/PUBLICATION-HOSTING.md
 * section 6). Tag policies on the environment, such as one left by the retired
 * application controller, are reported and must be preserved; they never decide
 * a stage. */
type PagesCutoverStage = "legacy" | "O-H2a" | "switched" | "O-H2b" | "unrecognised";

export function classifyPagesCutover(pagesValue: unknown, policiesValue: unknown) {
  const pages = record(pagesValue, "Pages site");
  const listing = record(policiesValue, "github-pages deployment branch policies");
  const policies = records(listing.branch_policies, "github-pages deployment branch policies");
  if (listing.total_count !== policies.length)
    throw new Error("github-pages deployment branch policies are incomplete");
  const rows = policies.map((row) => {
    if (
      typeof row.id !== "number" ||
      !Number.isSafeInteger(row.id) ||
      row.id < 1 ||
      typeof row.name !== "string" ||
      (row.type !== "branch" && row.type !== "tag")
    )
      throw new Error("Unexpected github-pages deployment branch policy");
    return { id: row.id, name: row.name, type: row.type };
  });
  const branches = rows.filter((row) => row.type === "branch");
  const names = branches.map((row) => row.name).toSorted();
  const source = isRecord(pages.source) ? pages.source : undefined;
  const legacySource = source !== undefined && source.branch === "gh-pages" && source.path === "/";
  const both = isDeepStrictEqual(names, ["gh-pages", "main"]);
  let stage: PagesCutoverStage = "unrecognised";
  if (pages.build_type === "legacy" && legacySource) {
    if (isDeepStrictEqual(names, ["gh-pages"])) stage = "legacy";
    else if (both) stage = "O-H2a";
  } else if (pages.build_type === "workflow") {
    if (both) stage = "switched";
    else if (isDeepStrictEqual(names, ["main"])) stage = "O-H2b";
  }
  return {
    stage,
    buildType: pages.build_type,
    source: source ?? null,
    branchPolicies: branches.map(({ id, name }) => ({ id, name })),
    tagPolicies: rows.filter((row) => row.type === "tag").map(({ id, name }) => ({ id, name })),
  };
}

export const pagesCutoverSteps = ["O-H2a", "O-H4", "O-H2b", "O-H4r"] as const;
export type PagesCutoverStep = (typeof pagesCutoverSteps)[number];

/** The exact requests of one cutover step, refused from any other starting
 * stage. Paths are relative to `/repos/{owner}/{repo}`. */
export function pagesCutoverStep(
  step: PagesCutoverStep,
  observed: ReturnType<typeof classifyPagesCutover>,
) {
  const policies = "/environments/github-pages/deployment-branch-policies";
  const branch = (name: string) => observed.branchPolicies.find((row) => row.name === name);
  const plan = (
    from: readonly PagesCutoverStage[],
    expect: PagesCutoverStage,
    requests: { method: "POST" | "PUT" | "DELETE"; path: string; body?: unknown }[],
  ) => {
    if (!from.includes(observed.stage))
      throw new Error(
        `Pages cutover step ${step} requires stage ${from.join(" or ")}; observed ${observed.stage}`,
      );
    return { step, from: observed.stage, expect, requests };
  };
  switch (step) {
    case "O-H2a":
      return plan(["legacy"], "O-H2a", [
        { method: "POST", path: policies, body: { name: "main", type: "branch" } },
      ]);
    case "O-H4":
      return plan(["O-H2a"], "switched", [
        { method: "PUT", path: "/pages", body: { build_type: "workflow" } },
      ]);
    case "O-H2b":
      return plan(["switched"], "O-H2b", [
        { method: "DELETE", path: `${policies}/${branch("gh-pages")?.id}` },
      ]);
    case "O-H4r":
      return plan(["switched", "O-H2b"], "O-H2a", [
        // Re-admit the branch build before it becomes the source again.
        ...(branch("gh-pages")
          ? []
          : [
              {
                method: "POST" as const,
                path: policies,
                body: { name: "gh-pages", type: "branch" },
              },
            ]),
        {
          method: "PUT",
          path: "/pages",
          body: { build_type: "legacy", source: { branch: "gh-pages", path: "/" } },
        },
      ]);
  }
}
