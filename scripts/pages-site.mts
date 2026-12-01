// Pages generations and the `pages-state` pointer (#1422; design
// docs/design/PUBLICATION-HOSTING.md, sections 4.2-4.8 and 5.6). One composer
// shared by every producer, the deploy job and the reconciler.
//
// The live Pages source selects the behaviour. While the Pages API reports
// `build_type: legacy`, producers keep pushing `gh-pages` exactly as before and
// then mirror the pushed tree into a verified generation, proving parity with
// composition from the previous generation. Once the API reports `workflow`,
// producers stop writing `gh-pages`, compose from the verified tip and
// `pages-deploy.yml` deploys the tip. If the source is switched back, producers
// first sync `gh-pages` to the verified tip, so no publication is lost.
// Nothing here signs, changes a key, or changes a served URL or format.
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import {
  type PublicationPin,
  readPublicationPins,
  verifyPublicationPin,
} from "./catalog-publication-pins.mts";
import { priorVersions } from "./catalog-publish.mts";
import { releaseCanonicalJson } from "./release-canonical.mts";
import { errorMessage, isRecord } from "./runtime-values.mts";

export const pagesStateBranch = "pages-state";
export const pagesStateRef = `refs/heads/${pagesStateBranch}`;
/** Composer behaviour version recorded in every header. */
export const composerSchema = 1;
/** Generations built by an older composer are refused (design 4.3 rule 3). */
export const minimumComposerSchema = 1;
/** The served marker counts as a checkpoint only once O-H2b removed `gh-pages`
 * from the `github-pages` environment (design 4.3). The lead turns this on in a
 * reviewed one-line change after O-H2b; until then receipts and genesis count. */
export const servedMarkerCheckpoint = false;
/** Pointer commits a walk may read after the newest verifiable checkpoint.
 * Checkpoints follow every verified deployment and every reconcile (one after
 * each producer run; the schedule is only a backstop), so walks
 * stay a few commits long; the bound is per walk, not over the chain's life. */
export const walkBound = 100_000;
/** The existing complete Pages tree check (catalog-publish.yml). */
export const maximumSiteBytes = 900_000_000;
/** The complete-site bound any future application producer must meet: the
 * retired application controller's 6,000 files / 256 MiB (design 2.1, 7.3). */
export const completeSiteFiles = 6_000;
export const completeSiteBytes = 256 * 1024 ** 2;
/** Artifact age at which the reconciler re-uploads a component (design 4.7). */
export const refreshAfterDays = 60;
export const artifactRetentionDays = 90;
/** Rolling durable pins kept (design 4.7). */
export const rollingPins = 2;
export const rollingPinDays = 7;
export const siteUrl = "https://boburning.github.io/portcove";
export const repository = "boburning/portcove";

export type Component = "catalog" | "updates" | "site";
export const producerComponents = ["catalog", "updates"] as const;
export type ProducerComponent = (typeof producerComponents)[number];
export const markerFiles = ["site-generation.json", "site-manifest.json"] as const;
/** Files owned by the composer. Their bytes are fixed here, so they need no
 * artifact; they equal the files `gh-pages` serves today. */
export const siteFiles: Readonly<Record<string, Buffer>> = {
  ".nojekyll": Buffer.alloc(0),
  "README.md": Buffer.from(
    "Portcove update feeds and catalog. Served by GitHub Pages from this branch.\n",
  ),
};

/** Workflow runs whose artifacts may form a generation (design 4.3 rule 3).
 * `app-release-build.yml` is reusable, so a feed artifact's run is its caller.
 * A tagged release runs from its protected `v*` tag, not from `main`. A
 * `pages-deploy.yml` job called by a producer reports the producer's path. */
export const producerWorkflows: Readonly<
  Record<string, { events: readonly string[]; ref: "main" | "release-tag" }>
> = {
  ".github/workflows/catalog-publish.yml": {
    events: ["push", "schedule", "workflow_run", "workflow_dispatch"],
    ref: "main",
  },
  // `workflow_run`: a green CI push run on `main` starts a due preview (#9713);
  // the run uses the default branch's workflow, so `head_branch` is `main`.
  ".github/workflows/nightly-preview.yml": {
    events: ["schedule", "workflow_dispatch", "workflow_run"],
    ref: "main",
  },
  ".github/workflows/app-release.yml": { events: ["push"], ref: "release-tag" },
  ".github/workflows/withdraw-release.yml": { events: ["workflow_dispatch"], ref: "main" },
  // `workflow_run`: the reconcile that follows each producer run (S1); like the
  // schedule it runs the default branch's workflow, so `head_branch` is `main`.
  ".github/workflows/pages-deploy.yml": {
    events: ["schedule", "workflow_dispatch", "workflow_run"],
    ref: "main",
  },
};

const sha256Pattern = /^[0-9a-f]{64}$/u;
const gitOid = /^[0-9a-f]{40}$/u;
const sha256 = (bytes: Buffer | string) => createHash("sha256").update(bytes).digest("hex");

export class PagesStateError extends Error {
  readonly code: string;
  constructor(code: string, message: string) {
    super(`${code}: ${message}`);
    this.code = code;
  }
}
/** Evidence is absent or unreadable: never a reason to skip anything. */
export class EvidenceUnknown extends Error {}
/** Present, complete evidence proves the commit wrong. */
export class KnownFailure extends Error {}

// ---------------------------------------------------------------------------
// Files, components and inventories

export type FileEntry = [path: string, length: number, sha256: string];

export function componentOf(file: string): Component {
  if (file.startsWith("catalog/") || file.startsWith("catalog-history/")) return "catalog";
  if (file.startsWith("updates/")) return "updates";
  if (file in siteFiles) return "site";
  throw new PagesStateError("PAGES_PATH_UNOWNED", `no component owns ${file}`);
}

const byPath = ([a]: FileEntry, [b]: FileEntry) => (a < b ? -1 : a > b ? 1 : 0);

/** Every regular file under `root` except `.git` and the served markers, sorted.
 * Refuses symlinks, hard links, other file kinds and unowned paths (design 4.1). */
export function listSite(root: string): FileEntry[] {
  const entries: FileEntry[] = [];
  const walk = (dir: string) => {
    for (const name of readdirSync(dir)) {
      const full = path.join(dir, name);
      const relative = path.relative(root, full).split(path.sep).join("/");
      if (relative === ".git") continue;
      const stat = lstatSync(full);
      if (stat.isDirectory()) walk(full);
      else if (stat.isFile()) {
        if (stat.nlink !== 1)
          throw new PagesStateError("PAGES_LINK_REFUSED", `${relative} is a hard link`);
        if ((markerFiles as readonly string[]).includes(relative)) continue;
        componentOf(relative);
        entries.push([relative, stat.size, sha256(readFileSync(full))]);
      } else throw new PagesStateError("PAGES_LINK_REFUSED", `${relative} is not a regular file`);
    }
  };
  if (existsSync(root)) walk(root);
  return entries.sort(byPath);
}

export function inventoryDigest(entries: readonly FileEntry[]) {
  return sha256(releaseCanonicalJson(entries));
}

export function splitComponents(entries: readonly FileEntry[]) {
  const parts: Record<Component, FileEntry[]> = { catalog: [], updates: [], site: [] };
  const seen = new Set<string>();
  for (const entry of entries) {
    if (seen.has(entry[0])) throw new PagesStateError("PAGES_DUPLICATE", `${entry[0]} repeats`);
    seen.add(entry[0]);
    parts[componentOf(entry[0])].push(entry);
  }
  return parts;
}

export function siteInventory(): FileEntry[] {
  return Object.entries(siteFiles)
    .map(([name, bytes]): FileEntry => [name, bytes.length, sha256(bytes)])
    .sort(byPath);
}

/** Site bounds (design 4.1): the 900,000,000-byte Pages check and the
 * 6,000-file / 256 MiB complete-site application bound (design 7.3). */
export function checkBounds(entries: readonly FileEntry[]) {
  const files = entries.length + markerFiles.length;
  const bytes = entries.reduce((sum, [, length]) => sum + length, 0);
  if (bytes > maximumSiteBytes)
    throw new PagesStateError("PAGES_BOUND", `site is ${bytes} of ${maximumSiteBytes} bytes`);
  // No current producer composes a complete site; the `updates` producers
  // (`app-release.yml`, `withdraw-release.yml`) publish components. A future
  // producer composed like the retired controller must meet this bound (design
  // 7.3). Refusing here would stop all publication if the body window were
  // turned off, so it is a warning (design 4.1 listed it as a refusal).
  const warning =
    files > completeSiteFiles || bytes > completeSiteBytes
      ? `site is ${files} files and ${bytes} bytes, over the complete-site application bound of ${completeSiteFiles} files / ${completeSiteBytes} bytes`
      : null;
  return { files, bytes, warning };
}

/** Before the switch each mirrored generation is a 90-day artifact. Mirroring
 * starts once the body window keeps a generation within this budget; above it
 * parity is reported as `bound` and nothing is mirrored (`all`/`ledger` today). */
export const mirrorBudgetBytes = 256 * 1024 ** 2;

// ---------------------------------------------------------------------------
// Component facts, headers and generation IDs (design 4.2)

export type CatalogFacts = {
  inventory_sha256: string;
  producer_run: number;
  source_commit: string;
  metadata_versions: Record<string, number>;
};
export type UpdatesFacts = {
  inventory_sha256: string;
  producer_run: number;
  source_commit: string;
  feed_versions: Record<string, string>;
  withdrawn: string[];
};
export type Header = {
  schema_version: 1;
  composer_schema: number;
  previous: string | null;
  components: { catalog: CatalogFacts; updates: UpdatesFacts; site: { inventory_sha256: string } };
  files_sha256: string;
};

export function catalogMetadataVersions(root: string): Record<string, number> {
  const catalog = path.join(root, "catalog");
  const versions = priorVersions(catalog);
  if (!versions) return {};
  let rootVersion = 0;
  for (const name of readdirSync(path.join(catalog, "metadata"))) {
    const match = /^([1-9][0-9]*)\.root\.json$/u.exec(name);
    if (match) rootVersion = Math.max(rootVersion, Number(match[1]));
  }
  return {
    root: rootVersion,
    timestamp: versions.timestamp,
    snapshot: versions.snapshot,
    "official-definitions": versions.definitions,
    "official-policy": versions.policy,
  };
}

export function updatesFacts(root: string) {
  const feed_versions: Record<string, string> = {};
  const updates = path.join(root, "updates");
  let withdrawn: string[] = [];
  if (existsSync(updates)) {
    for (const channel of readdirSync(updates).sort()) {
      const file = path.join(updates, channel, "latest.json");
      if (!existsSync(file)) continue;
      const feed: unknown = JSON.parse(readFileSync(file, "utf8"));
      if (!isRecord(feed) || typeof feed.version !== "string")
        throw new PagesStateError("PAGES_FEED_INVALID", `updates/${channel} has no version`);
      feed_versions[channel] = feed.version;
    }
    const list = path.join(updates, "withdrawn.json");
    if (existsSync(list)) {
      const parsed: unknown = JSON.parse(readFileSync(list, "utf8"));
      if (!Array.isArray(parsed) || !parsed.every((value) => typeof value === "string"))
        throw new PagesStateError("PAGES_FEED_INVALID", "withdrawn.json is not a version list");
      withdrawn = [...new Set(parsed)].sort();
    }
  }
  return { feed_versions, withdrawn };
}

export function generationId(header: Header) {
  return sha256(releaseCanonicalJson(header));
}

/** The generation's file-list digest: each component inventory hashes its
 * complete `[path, length, sha256]` list, so the ID commits to every file. */
export function filesDigest(components: Header["components"]) {
  return sha256(
    releaseCanonicalJson([
      ["catalog", components.catalog.inventory_sha256],
      ["site", components.site.inventory_sha256],
      ["updates", components.updates.inventory_sha256],
    ]),
  );
}

export function composeHeader(previous: string | null, components: Header["components"]) {
  const header: Header = {
    schema_version: 1,
    composer_schema: composerSchema,
    previous,
    components,
    files_sha256: filesDigest(components),
  };
  return { header, generation: generationId(header) };
}

export type RunIdentity = { producer_run: number; source_commit: string };

export function componentFacts(
  root: string,
  component: ProducerComponent,
  entries: readonly FileEntry[],
  run: RunIdentity,
): CatalogFacts | UpdatesFacts {
  const inventory_sha256 = inventoryDigest(entries);
  return component === "catalog"
    ? { inventory_sha256, ...run, metadata_versions: catalogMetadataVersions(root) }
    : { inventory_sha256, ...run, ...updatesFacts(root) };
}

// ---------------------------------------------------------------------------
// Pointer documents (design 4.3)

export type ArtifactRef = { run_id: number; artifact_id: number; name: string; digest: string };
export type PointerKind = "genesis" | "advance" | "refresh" | "repair" | "checkpoint";
export type Pointer = {
  schema_version: 1;
  kind: PointerKind;
  generation: string;
  header: Header;
  /** Where each producer component's files are kept. */
  artifacts: Record<ProducerComponent, ArtifactRef>;
  /** The producer component an advance changed after the switch, or null. */
  component: ProducerComponent | null;
  /** The `gh-pages` commit whose tree this generation mirrors, before the switch. */
  legacy_commit: string | null;
  restore_pin: string | null;
  /** `repair`: the unverified pointer commits it skips. */
  skipped: string[];
  /** `checkpoint`: the pointer commit a main run verified, and its receipt. */
  checkpoint: { commit: string; receipt: ArtifactRef } | null;
};

const artifactNamePattern = /^pages-[a-z0-9-]{1,200}$/u;

function requireArtifactRef(value: unknown): ArtifactRef {
  if (
    !isRecord(value) ||
    Object.keys(value).sort().join() !== "artifact_id,digest,name,run_id" ||
    !Number.isSafeInteger(value.run_id) ||
    (value.run_id as number) < 1 ||
    !Number.isSafeInteger(value.artifact_id) ||
    (value.artifact_id as number) < 1 ||
    typeof value.name !== "string" ||
    !artifactNamePattern.test(value.name) ||
    typeof value.digest !== "string" ||
    !/^sha256:[0-9a-f]{64}$/u.test(value.digest)
  )
    throw new KnownFailure("POINTER_MALFORMED: artifact reference is malformed");
  return value as ArtifactRef;
}

/** Parses `current.json`; any structural problem is a known failure of that commit. */
export function parsePointer(text: string): Pointer {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    throw new KnownFailure("POINTER_MALFORMED: current.json is not JSON");
  }
  if (
    !isRecord(value) ||
    Object.keys(value).sort().join() !==
      "artifacts,checkpoint,component,generation,header,kind,legacy_commit,restore_pin,schema_version,skipped" ||
    value.schema_version !== 1 ||
    !["genesis", "advance", "refresh", "repair", "checkpoint"].includes(value.kind as string) ||
    typeof value.generation !== "string" ||
    !sha256Pattern.test(value.generation) ||
    !isRecord(value.header) ||
    !isRecord(value.artifacts) ||
    Object.keys(value.artifacts).sort().join() !== "catalog,updates" ||
    !(value.component === null || producerComponents.includes(value.component as never)) ||
    !(
      value.legacy_commit === null ||
      (typeof value.legacy_commit === "string" && gitOid.test(value.legacy_commit))
    ) ||
    !(
      value.restore_pin === null ||
      (typeof value.restore_pin === "string" &&
        /^[a-z0-9][a-z0-9-]{0,63}$/u.test(value.restore_pin))
    ) ||
    !Array.isArray(value.skipped) ||
    !value.skipped.every((commit) => typeof commit === "string" && gitOid.test(commit))
  )
    throw new KnownFailure("POINTER_MALFORMED: current.json does not match schema 1");
  requireArtifactRef(value.artifacts.catalog);
  requireArtifactRef(value.artifacts.updates);
  const header = value.header;
  const components = isRecord(header.components) ? header.components : {};
  const facts = (name: string) => (isRecord(components[name]) ? components[name] : {});
  const catalog = facts("catalog");
  const updates = facts("updates");
  if (
    Object.keys(header).sort().join() !==
      "components,composer_schema,files_sha256,previous,schema_version" ||
    header.schema_version !== 1 ||
    !Number.isSafeInteger(header.composer_schema) ||
    !(
      header.previous === null ||
      (typeof header.previous === "string" && sha256Pattern.test(header.previous))
    ) ||
    typeof header.files_sha256 !== "string" ||
    Object.keys(components).sort().join() !== "catalog,site,updates" ||
    Object.keys(facts("site")).join() !== "inventory_sha256" ||
    !sha256Pattern.test(String(facts("site").inventory_sha256)) ||
    Object.keys(catalog).sort().join() !==
      "inventory_sha256,metadata_versions,producer_run,source_commit" ||
    Object.keys(updates).sort().join() !==
      "feed_versions,inventory_sha256,producer_run,source_commit,withdrawn" ||
    !sha256Pattern.test(String(catalog.inventory_sha256)) ||
    !sha256Pattern.test(String(updates.inventory_sha256)) ||
    !Number.isSafeInteger(catalog.producer_run) ||
    !Number.isSafeInteger(updates.producer_run) ||
    !gitOid.test(String(catalog.source_commit)) ||
    !gitOid.test(String(updates.source_commit)) ||
    !isRecord(catalog.metadata_versions) ||
    !Object.values(catalog.metadata_versions).every((v) => Number.isSafeInteger(v)) ||
    !isRecord(updates.feed_versions) ||
    !Object.values(updates.feed_versions).every((v) => typeof v === "string") ||
    !Array.isArray(updates.withdrawn) ||
    !updates.withdrawn.every((v) => typeof v === "string")
  )
    throw new KnownFailure("POINTER_MALFORMED: generation header does not match schema 1");
  if (value.kind === "checkpoint") {
    const checkpoint = value.checkpoint;
    if (
      !isRecord(checkpoint) ||
      Object.keys(checkpoint).sort().join() !== "commit,receipt" ||
      !gitOid.test(String(checkpoint.commit))
    )
      throw new KnownFailure("POINTER_MALFORMED: checkpoint record is malformed");
    requireArtifactRef(checkpoint.receipt);
  } else if (value.checkpoint !== null)
    throw new KnownFailure("POINTER_MALFORMED: only a checkpoint record names a checkpoint");
  return value as unknown as Pointer;
}

export function pointerText(pointer: Pointer) {
  return `${JSON.stringify(pointer, null, 2)}\n`;
}

// ---------------------------------------------------------------------------
// Ports: Git and GitHub evidence (injected in tests)

export type PointerCommit = { commit: string; parents: string[]; text: string };

export interface PagesGit {
  /** Fetches and returns the remote tip of `pages-state`, or null when absent. */
  tip(): string | null;
  /** Pointer commits from `tip` back to the root, newest first (at most `limit`). */
  history(tip: string, limit: number): PointerCommit[];
  /** Creates a commit whose tree holds only `current.json`. */
  commit(parent: string | null, text: string, message: string): string;
  /** Plain fast-forward push; false when the remote moved (compare-and-swap lost). */
  push(commit: string): boolean;
  /** Whether `commit` is reachable from `refs/remotes/origin/main`. */
  onMain(commit: string): boolean;
  /** `git merge-base --is-ancestor older newer` (pointer or `gh-pages` history). */
  isAncestor(older: string, newer: string): boolean;
  /** Pin-store entry names at a `main` commit. */
  pinNames(commit: string): string[];
  /** Lead-reviewed skips (`release/pages-skip.json`) at a `main` commit. */
  skipList(commit: string): string[];
}

export type RunEvidence = {
  id: number;
  path: string;
  event: string;
  head_branch: string;
  head_sha: string;
};
export type ArtifactEvidence = {
  id: number;
  name: string;
  digest: string;
  expired: boolean;
  created_at: string;
  run_id: number;
};

export interface PagesEvidence {
  /** null: missing, expired or deleted (UNKNOWN). */
  artifact(id: number): ArtifactEvidence | null;
  run(id: number): RunEvidence | null;
  /** A tag's peeled commit, or null when the tag does not exist. */
  tagCommit(tag: string): string | null;
  /** The generation the served `site-generation.json` names, or null. */
  servedGeneration(): string | null;
  buildType(): "legacy" | "workflow";
}

// ---------------------------------------------------------------------------
// Verification (design 4.3)

/** SemVer precedence for feed versions. The publish job runs without installed
 * packages, so this does not import `app-release.mts` (which loads Octokit). */
export function compareVersions(a: string, b: string) {
  const parse = (value: string) => {
    const match = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/u.exec(value);
    if (!match) throw new KnownFailure(`POINTER_NOT_MONOTONIC: ${value} is not a version`);
    return { core: match.slice(1, 4).map(Number), pre: match[4]?.split(".") ?? null };
  };
  const x = parse(a);
  const y = parse(b);
  for (let i = 0; i < 3; i++) if (x.core[i] !== y.core[i]) return x.core[i]! < y.core[i]! ? -1 : 1;
  if (x.pre === null || y.pre === null) return x.pre === y.pre ? 0 : x.pre === null ? 1 : -1;
  for (let i = 0; i < Math.max(x.pre.length, y.pre.length); i++) {
    const p = x.pre[i];
    const q = y.pre[i];
    if (p === undefined) return -1;
    if (q === undefined) return 1;
    const m = /^\d+$/u.test(p);
    const n = /^\d+$/u.test(q);
    if (m && n && Number(p) !== Number(q)) return Number(p) < Number(q) ? -1 : 1;
    if (m !== n) return m ? -1 : 1;
    if (p !== q) return p < q ? -1 : 1;
  }
  return 0;
}

/** Rule 2: content only moves forward between consecutive headers. */
export function checkMonotonic(previous: Header, next: Header) {
  const fail = (message: string): never => {
    throw new KnownFailure(`POINTER_NOT_MONOTONIC: ${message}`);
  };
  const a = previous.components;
  const b = next.components;
  if (
    a.site.inventory_sha256 !== b.site.inventory_sha256 &&
    next.composer_schema <= previous.composer_schema
  )
    fail("site files changed without a composer change");
  if (next.composer_schema < previous.composer_schema) fail("composer schema decreased");
  if (a.catalog.inventory_sha256 === b.catalog.inventory_sha256) {
    if (releaseCanonicalJson(a.catalog) !== releaseCanonicalJson(b.catalog))
      fail("unchanged catalog changed its facts");
  } else {
    for (const [role, version] of Object.entries(a.catalog.metadata_versions))
      if ((b.catalog.metadata_versions[role] ?? 0) < version)
        fail(`catalog ${role} metadata version decreased`);
  }
  if (a.updates.inventory_sha256 === b.updates.inventory_sha256) {
    if (releaseCanonicalJson(a.updates) !== releaseCanonicalJson(b.updates))
      fail("unchanged updates changed their facts");
    return;
  }
  const withdrawn = new Set(b.updates.withdrawn);
  if (!a.updates.withdrawn.every((version) => withdrawn.has(version)))
    fail("withdrawn versions shrank");
  for (const [channel, version] of Object.entries(a.updates.feed_versions)) {
    const now = b.updates.feed_versions[channel];
    // RELEASING's withdrawal rule: a withdrawn version may move down or go away.
    if (withdrawn.has(version)) continue;
    if (now === undefined) fail(`${channel} feed removed without a withdrawal`);
    else if (compareVersions(now, version) < 0) fail(`${channel} feed version decreased`);
  }
  for (const [channel, version] of Object.entries(b.updates.feed_versions))
    if (withdrawn.has(version)) fail(`${channel} serves withdrawn ${version}`);
}

/** Rule 3 for one uploaded artifact: the uploading run's provenance. */
export function checkArtifact(
  ref: ArtifactRef,
  evidence: PagesEvidence,
  git: PagesGit,
): RunEvidence {
  const artifact = evidence.artifact(ref.artifact_id);
  if (!artifact || artifact.expired)
    throw new EvidenceUnknown(`artifact ${ref.artifact_id} is missing, expired or deleted`);
  if (
    artifact.run_id !== ref.run_id ||
    artifact.name !== ref.name ||
    artifact.digest !== ref.digest
  )
    throw new KnownFailure(
      `POINTER_PROVENANCE: artifact ${ref.artifact_id} differs from its pointer`,
    );
  const run = evidence.run(ref.run_id);
  if (!run) throw new EvidenceUnknown(`run ${ref.run_id} is missing`);
  const rule = producerWorkflows[run.path];
  if (!rule)
    throw new KnownFailure(`POINTER_PROVENANCE: ${run.path} is not an allowlisted producer`);
  if (!rule.events.includes(run.event))
    throw new KnownFailure(
      `POINTER_PROVENANCE: event ${run.event} is not allowlisted for ${run.path}`,
    );
  if (rule.ref === "main") {
    if (run.head_branch !== "main")
      throw new KnownFailure(`POINTER_PROVENANCE: run ${run.id} ran from ${run.head_branch}`);
    // `head_branch` cannot tell a branch from a tag of the same name (O-H3).
    if (evidence.tagCommit("main") !== null)
      throw new EvidenceUnknown("refs/tags/main exists, so head_branch is ambiguous");
  } else {
    if (!/^v[0-9][0-9A-Za-z.+-]*$/u.test(run.head_branch))
      throw new KnownFailure(`POINTER_PROVENANCE: ${run.head_branch} is not a release tag`);
    const tagged = evidence.tagCommit(run.head_branch);
    if (tagged === null) throw new EvidenceUnknown(`release tag ${run.head_branch} is missing`);
    if (tagged !== run.head_sha)
      throw new KnownFailure(`POINTER_PROVENANCE: ${run.head_branch} does not name the run commit`);
  }
  if (!git.onMain(run.head_sha))
    throw new KnownFailure(`POINTER_PROVENANCE: ${run.head_sha} is not reachable from main`);
  return run;
}

export type Link = { commit: string; pointer: Pointer };

const same = (a: unknown, b: unknown) => releaseCanonicalJson(a) === releaseCanonicalJson(b);

/** Rules 1-3 for `next` on top of the verified `previous`. */
export function checkLink(previous: Link, next: Link, evidence: PagesEvidence, git: PagesGit) {
  const p = previous.pointer;
  const n = next.pointer;
  if (generationId(n.header) !== n.generation)
    throw new KnownFailure("POINTER_DIGEST: header digest differs from its generation");
  if (filesDigest(n.header.components) !== n.header.files_sha256)
    throw new KnownFailure("POINTER_DIGEST: files digest differs from the components");
  if (n.header.composer_schema < minimumComposerSchema)
    throw new KnownFailure("POINTER_SCHEMA: composer schema is retired");
  if (n.kind === "genesis") throw new KnownFailure("POINTER_GENESIS: a second genesis");
  if (n.kind === "checkpoint" || n.kind === "refresh") {
    if (p.generation !== n.generation || !same(p.header, n.header))
      throw new KnownFailure(`POINTER_LINKAGE: a ${n.kind} record changed the generation`);
    if (n.kind === "checkpoint") {
      if (!same(p.artifacts, n.artifacts))
        throw new KnownFailure("POINTER_LINKAGE: a checkpoint record moved an artifact");
      return;
    }
    for (const component of producerComponents)
      if (!same(p.artifacts[component], n.artifacts[component]))
        checkArtifact(n.artifacts[component], evidence, git);
    return;
  }
  if (n.kind === "advance" && n.header.previous !== p.generation)
    throw new KnownFailure("POINTER_LINKAGE: previous is not the parent's generation");
  checkMonotonic(p.header, n.header);
  const changed = producerComponents.filter(
    (component) =>
      p.header.components[component].inventory_sha256 !==
      n.header.components[component].inventory_sha256,
  );
  // After the switch a producer changes only its own component. A mirror of a
  // `gh-pages` commit carries every component that differs there.
  if (n.legacy_commit === null && changed.some((component) => component !== n.component))
    throw new KnownFailure("POINTER_COMPONENT: a producer changed another component");
  if (n.restore_pin !== null && !changed.includes("catalog"))
    throw new KnownFailure("POINTER_RESTORE: a restore changed no catalog file");
  for (const component of producerComponents) {
    if (!changed.includes(component)) {
      if (!same(p.artifacts[component], n.artifacts[component]))
        throw new KnownFailure(`POINTER_LINKAGE: unchanged ${component} moved its artifact`);
      continue;
    }
    const run = checkArtifact(n.artifacts[component], evidence, git);
    const facts = n.header.components[component];
    if (facts.source_commit !== run.head_sha || facts.producer_run !== run.id)
      throw new KnownFailure(`POINTER_SOURCE: ${component} is not bound to its uploading run`);
    if (n.restore_pin !== null && !git.pinNames(run.head_sha).includes(n.restore_pin))
      throw new KnownFailure("POINTER_RESTORE: the restore pin is not in the pin store on main");
  }
}

export type WalkResult =
  | { status: "verified"; tip: Link; verified: Link; checkpoint: string; length: number }
  | {
      status: "repair";
      tip: Link;
      verified: Link;
      skipped: string[];
      reasons: string[];
      checkpoint: string;
      length: number;
    }
  | {
      status: "unknown";
      tip: Link | null;
      verified: Link;
      reason: string;
      checkpoint: string;
      length: number;
    };

type Walked = {
  commit: string;
  parents: string[];
  pointer: Pointer | null;
  malformed: string | null;
};

/** The window of history read so far holds neither a verifiable checkpoint nor
 * the root: the caller reads a larger window (bounded by `walkBound` commits
 * since the newest verifiable checkpoint). */
export class NeedMoreHistory extends Error {}

function readChain(history: readonly PointerCommit[]) {
  return history.map((entry): Walked => {
    try {
      return {
        ...entry,
        pointer: parsePointer(entry.text),
        malformed: entry.parents.length > 1 ? "POINTER_MERGE: a merge commit" : null,
      };
    } catch (error) {
      return { ...entry, pointer: null, malformed: errorMessage(error) };
    }
  });
}

/** The newest pointer commit a verifiable checkpoint names, else the genesis root. */
function findCheckpoint(chain: readonly Walked[], evidence: PagesEvidence, git: PagesGit) {
  const position = new Map(chain.map((link, index) => [link.commit, index]));
  const markerCheckpoint = servedMarkerCheckpoint && evidence.buildType() === "workflow";
  const served = markerCheckpoint ? evidence.servedGeneration() : null;
  for (const [index, link] of chain.entries()) {
    const pointer = link.pointer;
    if (!pointer || link.malformed) continue;
    if (pointer.kind === "checkpoint" && pointer.checkpoint) {
      const named = position.get(pointer.checkpoint.commit);
      if (named === undefined || named <= index) continue; // must be an ancestor
      try {
        const receipt = pointer.checkpoint.receipt;
        checkArtifact(receipt, evidence, git);
        if (receipt.name === `pages-deployed-${pointer.checkpoint.commit}`)
          return pointer.checkpoint.commit;
      } catch {
        // An unverifiable record is not a checkpoint; an older one or genesis is.
      }
    } else if (served !== null && served === pointer.generation && index > 0) return link.commit;
  }
  const root = chain.at(-1)!;
  if (root.parents.length !== 0) throw new NeedMoreHistory("no checkpoint in the window read");
  if (
    !root.pointer ||
    root.pointer.kind !== "genesis" ||
    root.pointer.header.previous !== null ||
    generationId(root.pointer.header) !== root.pointer.generation ||
    filesDigest(root.pointer.header.components) !== root.pointer.header.files_sha256
  )
    throw new PagesStateError(
      "POINTER_GENESIS",
      "the pointer root is not a valid genesis generation",
    );
  // Genesis is trusted only as a run from main (rule 3).
  for (const component of producerComponents) {
    try {
      const run = checkArtifact(root.pointer.artifacts[component], evidence, git);
      const facts = root.pointer.header.components[component];
      if (facts.source_commit !== run.head_sha || facts.producer_run !== run.id)
        throw new KnownFailure("POINTER_SOURCE: genesis is not bound to its run");
    } catch (error) {
      if (error instanceof KnownFailure)
        throw new PagesStateError("POINTER_GENESIS", `genesis provenance: ${error.message}`);
      throw error;
    }
  }
  return root.commit;
}

/** Walks `pages-state` forward from the newest verified checkpoint to the tip. */
export function walkPointer(
  tip: string,
  evidence: PagesEvidence,
  git: PagesGit,
  options: {
    knownBad?: ReadonlySet<string> | undefined;
    skipListAt?: string | undefined;
    /** The history window to walk (newest first); by default up to `walkBound` commits. */
    history?: readonly PointerCommit[] | undefined;
  } = {},
): WalkResult {
  const chain = readChain(options.history ?? git.history(tip, walkBound + 1));
  let checkpoint: string;
  try {
    checkpoint = findCheckpoint(chain, evidence, git);
  } catch (error) {
    if (
      error instanceof NeedMoreHistory &&
      (options.history === undefined || chain.length > walkBound)
    )
      throw new PagesStateError(
        "POINTER_WALK_BOUND",
        `more than ${walkBound} pointer commits since the newest verifiable checkpoint`,
      );
    if (error instanceof EvidenceUnknown) {
      const root = chain.at(-1)!;
      return {
        status: "unknown",
        tip: chain[0]!.pointer ? { commit: chain[0]!.commit, pointer: chain[0]!.pointer } : null,
        verified: { commit: root.commit, pointer: root.pointer! },
        reason: `POINTER_EVIDENCE_MISSING: genesis: ${error.message}`,
        checkpoint: root.commit,
        length: chain.length,
      };
    }
    throw error;
  }
  const forward = chain
    .slice(0, chain.findIndex((link) => link.commit === checkpoint) + 1)
    .reverse();
  const deployed = new Set(
    chain.flatMap((link) =>
      link.pointer?.kind === "checkpoint" && link.pointer.checkpoint
        ? [link.pointer.checkpoint.commit]
        : [],
    ),
  );
  const served = (() => {
    try {
      return evidence.servedGeneration();
    } catch {
      return null;
    }
  })();
  const skipList = options.skipListAt ? git.skipList(options.skipListAt) : [];
  let verified: Link = { commit: forward[0]!.commit, pointer: forward[0]!.pointer! };
  const pending: { commit: string; known: string | null; generation: string | null }[] = [];
  let unknown: string | null = null;
  for (const link of forward.slice(1)) {
    const bad =
      link.malformed ??
      (options.knownBad?.has(link.commit) ? "POINTER_CONTENT: files differ from the header" : null);
    if (bad || !link.pointer) {
      pending.push({
        commit: link.commit,
        known: bad ?? "POINTER_MALFORMED",
        generation: link.pointer?.generation ?? null,
      });
      continue;
    }
    const current: Link = { commit: link.commit, pointer: link.pointer };
    try {
      if (link.pointer.kind === "repair") {
        if (link.pointer.header.previous !== verified.pointer.generation)
          throw new KnownFailure(
            "POINTER_REPAIR: a repair must build on the newest verified generation",
          );
        if (
          !same(
            pending.map(({ commit }) => commit),
            link.pointer.skipped,
          )
        )
          throw new KnownFailure(
            "POINTER_REPAIR: skipped commits differ from the unverified suffix",
          );
        if (!pending.length) throw new KnownFailure("POINTER_REPAIR: a repair skipped nothing");
        for (const entry of pending) {
          const reviewed = skipList.includes(entry.commit);
          if (entry.known === null && !reviewed)
            throw new KnownFailure("POINTER_REPAIR: an unverified commit is not a known failure");
          if (deployed.has(entry.commit))
            throw new KnownFailure("POINTER_REPAIR: a repair may not skip a checkpointed commit");
          if (entry.known === null && entry.generation !== null && entry.generation === served)
            throw new KnownFailure("POINTER_REPAIR: a repair may not skip the served generation");
        }
        // Rule 2 holds from V to the repair; the repair is a new generation on V.
        checkLink(
          verified,
          { commit: link.commit, pointer: { ...link.pointer, kind: "advance" } },
          evidence,
          git,
        );
      } else {
        if (pending.length)
          throw new KnownFailure("POINTER_LINKAGE: builds on an unverified commit");
        checkLink(verified, current, evidence, git);
      }
      verified = current;
      pending.length = 0;
      unknown = null;
    } catch (error) {
      if (error instanceof EvidenceUnknown) {
        unknown ??= `POINTER_EVIDENCE_MISSING: ${link.commit}: ${error.message}`;
        pending.push({ commit: link.commit, known: null, generation: link.pointer.generation });
      } else if (error instanceof KnownFailure) {
        pending.push({
          commit: link.commit,
          known: error.message,
          generation: link.pointer.generation,
        });
      } else throw error;
    }
  }
  const head = chain[0]!;
  const tipLink = head.pointer ? { commit: head.commit, pointer: head.pointer } : verified;
  const length = forward.length;
  if (!pending.length) return { status: "verified", tip: tipLink, verified, checkpoint, length };
  if (pending.some((entry) => entry.known === null && !skipList.includes(entry.commit)))
    return {
      status: "unknown",
      tip: tipLink,
      verified,
      reason: unknown ?? "POINTER_EVIDENCE_MISSING",
      checkpoint,
      length,
    };
  if (pending.some((entry) => deployed.has(entry.commit)))
    throw new PagesStateError(
      "POINTER_REPAIR_REFUSED",
      "a checkpointed commit failed verification",
    );
  return {
    status: "repair",
    tip: tipLink,
    verified,
    skipped: pending.map(({ commit }) => commit),
    reasons: pending.map(({ commit, known }) => `${commit}: ${known ?? "lead-reviewed skip"}`),
    checkpoint,
    length,
  };
}

// ---------------------------------------------------------------------------
// Composition

/** Composes the next generation pointer from `base` (the newest verified link)
 * with the changed components' facts. Components whose inventory equals the base
 * keep the base's facts and artifact. */
export function composeNext(
  base: Pointer | null,
  change: {
    kind: "genesis" | "advance" | "repair";
    component: ProducerComponent | null;
    facts: Partial<Record<ProducerComponent, CatalogFacts | UpdatesFacts>>;
    artifact: ArtifactRef | null;
    legacy_commit: string | null;
    restore_pin?: string | null;
    skipped?: string[];
  },
): Pointer {
  const catalog = (change.facts.catalog ?? base?.header.components.catalog) as
    | CatalogFacts
    | undefined;
  const updates = (change.facts.updates ?? base?.header.components.updates) as
    | UpdatesFacts
    | undefined;
  if (!catalog || !updates)
    throw new PagesStateError("PAGES_INPUT", "a genesis generation needs every component");
  const components = {
    catalog,
    updates,
    site: { inventory_sha256: inventoryDigest(siteInventory()) },
  };
  const artifacts = { ...(base?.artifacts ?? {}) } as Record<ProducerComponent, ArtifactRef>;
  for (const component of producerComponents) {
    const facts = change.facts[component];
    if (!facts) continue;
    if (base && base.header.components[component].inventory_sha256 === facts.inventory_sha256) {
      (components as Record<string, unknown>)[component] = base.header.components[component];
      continue;
    }
    if (!change.artifact)
      throw new PagesStateError("PAGES_INPUT", `${component} changed without an artifact`);
    artifacts[component] = change.artifact;
  }
  if (!artifacts.catalog || !artifacts.updates)
    throw new PagesStateError("PAGES_INPUT", "a generation needs an artifact for every component");
  const { header, generation } = composeHeader(base?.generation ?? null, components);
  return {
    schema_version: 1,
    kind: change.kind,
    generation,
    header,
    artifacts,
    component: change.component,
    legacy_commit: change.legacy_commit,
    restore_pin: change.restore_pin ?? null,
    skipped: change.skipped ?? [],
    checkpoint: null,
  };
}

/** A same-generation record: a checkpoint after verification, or a refresh. */
export function composeRecord(
  base: Pointer,
  kind: "checkpoint" | "refresh",
  detail: {
    checkpoint?: { commit: string; receipt: ArtifactRef };
    artifacts?: Partial<Record<ProducerComponent, ArtifactRef>>;
  },
): Pointer {
  return {
    ...base,
    kind,
    component: null,
    restore_pin: null,
    skipped: [],
    artifacts: { ...base.artifacts, ...(detail.artifacts ?? {}) },
    checkpoint: kind === "checkpoint" ? (detail.checkpoint ?? null) : null,
  };
}

// ---------------------------------------------------------------------------
// Staging and materialization

export type StagedFile = {
  schema_version: 1;
  mode: "legacy" | "workflow";
  component: ProducerComponent;
  /** Components carried by this run's artifact. */
  staged: ProducerComponent[];
  facts: Partial<Record<ProducerComponent, CatalogFacts | UpdatesFacts>>;
  /** Inventories of every component of the staged tree. */
  inventories: Record<Component, string>;
  base_commit: string | null;
  base_generation: string | null;
  legacy_commit: string | null;
  restore_pin: string | null;
  /** Workflow mode: this run's component inventory in the generation it composed from. */
  prior_inventory: string | null;
  parity: Parity;
  /** A pre-switch rehearsal of the workflow path: uploaded, never advanced (F9). */
  rehearsal?: boolean;
  /** Set when pages-state moved between the rehearsal's checkout and staging. */
  rehearsal_raced?: string;
};

export type Parity = {
  status:
    | "clean"
    | "failed"
    | "raced"
    | "covered"
    | "unavailable"
    | "deferred"
    | "bound"
    | "workflow";
  detail: string;
};

/** Copies `components` of `site` into `out` with `pages-component.json`. */
export function writeComponents(
  site: string,
  components: readonly ProducerComponent[],
  out: string,
) {
  const parts = splitComponents(listSite(site));
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  const listed: Partial<Record<ProducerComponent, FileEntry[]>> = {};
  for (const component of components) {
    for (const [name] of parts[component]) {
      const destination = path.join(out, name);
      mkdirSync(path.dirname(destination), { recursive: true });
      copyFileSync(path.join(site, name), destination);
    }
    listed[component] = parts[component];
  }
  writeFileSync(
    path.join(out, "pages-component.json"),
    `${JSON.stringify({ schema_version: 1, components: listed })}\n`,
  );
  return parts;
}

export interface ArtifactStore {
  /** Extracts the artifact into `directory`, which does not exist yet. */
  download(ref: ArtifactRef, directory: string): void;
}

/** Copies one component of an extracted artifact into `site`, verifying each file. */
export function verifyComponent(
  extracted: string,
  component: ProducerComponent,
  inventory: string,
  site: string,
) {
  const manifest: unknown = JSON.parse(
    readFileSync(path.join(extracted, "pages-component.json"), "utf8"),
  );
  const listed =
    isRecord(manifest) && isRecord(manifest.components)
      ? manifest.components[component]
      : undefined;
  if (!Array.isArray(listed) || inventoryDigest(listed as FileEntry[]) !== inventory)
    throw new KnownFailure(`POINTER_CONTENT: ${component} inventory differs from the header`);
  for (const entry of listed as unknown[]) {
    if (!Array.isArray(entry) || entry.length !== 3)
      throw new KnownFailure("POINTER_CONTENT: malformed entry");
    const [name, length, digest] = entry as FileEntry;
    if (
      typeof name !== "string" ||
      componentOf(name) !== component ||
      name.split("/").some((part) => part === ".." || part === "")
    )
      throw new KnownFailure(`POINTER_CONTENT: ${String(name)} is outside ${component}`);
    const source = path.join(extracted, name);
    const stat = lstatSync(source, { throwIfNoEntry: false });
    if (!stat?.isFile()) throw new KnownFailure(`POINTER_CONTENT: ${name} is missing`);
    const bytes = readFileSync(source);
    if (bytes.length !== length || sha256(bytes) !== digest)
      throw new KnownFailure(`POINTER_CONTENT: ${name} differs from its digest`);
    const destination = path.join(site, name);
    mkdirSync(path.dirname(destination), { recursive: true });
    writeFileSync(destination, bytes, { flag: "wx" });
  }
}

/** Writes the generation's files into `site` (a new directory), verified against the header. */
export function materialize(
  pointer: Pointer,
  store: ArtifactStore,
  site: string,
  components: readonly ProducerComponent[] = producerComponents,
) {
  mkdirSync(site, { recursive: true });
  const scratch = mkdtempSync(path.join(os.tmpdir(), "pages-artifact-"));
  try {
    for (const component of components) {
      const directory = path.join(scratch, component);
      store.download(pointer.artifacts[component], directory);
      verifyComponent(
        directory,
        component,
        pointer.header.components[component].inventory_sha256,
        site,
      );
    }
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
  for (const [name, bytes] of Object.entries(siteFiles))
    writeFileSync(path.join(site, name), bytes);
}

/** Writes the served markers after re-checking every component against the header. */
export function writeMarkers(pointer: Pointer, site: string) {
  const files = listSite(site);
  const parts = splitComponents(files);
  for (const component of ["catalog", "updates", "site"] as const)
    if (inventoryDigest(parts[component]) !== pointer.header.components[component].inventory_sha256)
      throw new KnownFailure(`POINTER_CONTENT: ${component} differs from the header`);
  const bounds = checkBounds(files);
  const marker = { schema_version: 1, generation: pointer.generation, header: pointer.header };
  writeFileSync(path.join(site, "site-generation.json"), `${JSON.stringify(marker, null, 2)}\n`);
  writeFileSync(
    path.join(site, "site-manifest.json"),
    `${JSON.stringify({ ...marker, components: parts })}\n`,
  );
  return bounds;
}

const bot = {
  GIT_AUTHOR_NAME: "github-actions[bot]",
  GIT_AUTHOR_EMAIL: "41898282+github-actions[bot]@users.noreply.github.com",
  GIT_COMMITTER_NAME: "github-actions[bot]",
  GIT_COMMITTER_EMAIL: "41898282+github-actions[bot]@users.noreply.github.com",
};

/** A deterministic local commit of `site` in `checkout` (never pushed), so the
 * existing Git-based readers (reader gates, cover proof) read a generation. */
export function syntheticCommit(checkout: string, site: string, message: string) {
  const scratch = mkdtempSync(path.join(os.tmpdir(), "pages-index-"));
  const env = {
    ...process.env,
    ...bot,
    GIT_INDEX_FILE: path.join(scratch, "index"),
    GIT_AUTHOR_DATE: "1970-01-01T00:00:00Z",
    GIT_COMMITTER_DATE: "1970-01-01T00:00:00Z",
  };
  const git = (args: string[], input?: string) =>
    execFileSync("git", ["-C", checkout, ...args], {
      env,
      input,
      encoding: "utf8",
      maxBuffer: 256 * 1024 ** 2,
    }).trim();
  try {
    git(["--work-tree", site, "add", "--all", "--force", "."]);
    return git(["commit-tree", git(["write-tree"]), "-F", "-"], message);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

// ---------------------------------------------------------------------------
// Real ports

function spawn(command: string, args: string[], input?: string, timeout = 300_000) {
  return spawnSync(command, args, { input, encoding: "utf8", maxBuffer: 256 * 1024 ** 2, timeout });
}

export function gitPort(checkout: string, remote = "origin"): PagesGit {
  const git = (args: string[], input?: string) => {
    const result = spawn("git", ["-C", checkout, ...args], input);
    if (result.status !== 0)
      throw new Error(`git ${args[0]} failed: ${String(result.stderr).trim().slice(0, 400)}`);
    return result.stdout.trim();
  };
  // A walk asks the same ancestry questions for every link (one run commit
  // per producer run). Commit-to-commit answers never change, so they are
  // cached for the job (F1): each `pages-site.mts` step reuses them.
  let shallowFlag: boolean | undefined;
  const shallow = () =>
    (shallowFlag ??=
      spawn("git", ["-C", checkout, "rev-parse", "--is-shallow-repository"]).stdout.trim() !==
      "false");
  const ancestryFile = jobFile("pages-ancestry-cache.json");
  const ancestry = new Map<string, boolean>();
  if (ancestryFile && existsSync(ancestryFile)) {
    try {
      for (const [key, value] of JSON.parse(readFileSync(ancestryFile, "utf8")) as [
        string,
        boolean,
      ][])
        if (typeof value === "boolean") ancestry.set(key, value);
    } catch {
      // An unreadable cache is ignored; Git and the API are the source.
    }
  }
  const isAncestor = (older: string, newer: string) => {
    const key = `${older} ${newer}`;
    const known = ancestry.get(key);
    if (known !== undefined) return known;
    const answer = readAncestry(older, newer);
    // Remote-tracking refs move with fetches; cache only commit-to-commit answers.
    if (gitOid.test(newer)) {
      ancestry.set(key, answer);
      if (ancestryFile) writeFileSync(ancestryFile, JSON.stringify([...ancestry]));
    }
    return answer;
  };
  /** `main` resolved to its commit, so `onMain` answers are cacheable. */
  const mainCommit = () => {
    const result = spawn("git", [
      "-C",
      checkout,
      "rev-parse",
      "--verify",
      "--quiet",
      `refs/remotes/${remote}/main^{commit}`,
    ]);
    const oid = result.stdout.trim();
    return result.status === 0 && gitOid.test(oid) ? oid : `refs/remotes/${remote}/main`;
  };
  const readAncestry = (older: string, newer: string) => {
    if (older === newer) return true;
    // A shallow producer checkout (depth-1 `gh-pages`, depth-1 source) asks the
    // compare API instead of fetching hundreds of MiB of `gh-pages` history.
    if (!shallow()) {
      const result = spawn("git", ["-C", checkout, "merge-base", "--is-ancestor", older, newer]);
      if (result.status === 0) return true;
      if (result.status === 1) return false;
    }
    const target = newer.startsWith("refs/remotes/") ? newer.split("/").at(-1)! : newer;
    if (!gitOid.test(older) || !/^[0-9a-f]{40}$|^main$|^gh-pages$/u.test(target))
      throw new EvidenceUnknown(`ancestry of ${older} is unreadable`);
    const token = process.env.GH_TOKEN ?? process.env.GITHUB_TOKEN ?? "";
    const result = curlApi(`the ancestry of ${older}`, [
      "-fsS",
      "--max-time",
      "60",
      "-H",
      `Authorization: Bearer ${token}`,
      "-H",
      "Accept: application/vnd.github+json",
      `${apiBase()}/repos/${repository}/compare/${older}...${target}?per_page=1`,
    ]);
    if (result.status !== 0) throw new EvidenceUnknown(`ancestry of ${older} is unreadable`);
    const status: unknown = (JSON.parse(result.stdout) as { status?: unknown }).status;
    if (status === "ahead" || status === "identical") return true;
    if (status === "behind" || status === "diverged") return false;
    throw new EvidenceUnknown(`ancestry of ${older} is unreadable`);
  };
  const showAt = (commit: string, file: string) => {
    const result = spawn("git", ["-C", checkout, "show", `${commit}:${file}`]);
    return result.status === 0 ? result.stdout : null;
  };
  return {
    tip() {
      const listed = spawn("git", [
        "-C",
        checkout,
        "ls-remote",
        "--exit-code",
        remote,
        pagesStateRef,
      ]);
      if (listed.status === 2) return null;
      if (listed.status !== 0) throw new EvidenceUnknown("pages-state is unreadable");
      git([
        "fetch",
        "--quiet",
        "--no-tags",
        remote,
        `+${pagesStateRef}:refs/remotes/${remote}/${pagesStateBranch}`,
      ]);
      return git(["rev-parse", `refs/remotes/${remote}/${pagesStateBranch}`]);
    },
    history(tip, limit) {
      const lines = git(["rev-list", "--parents", `--max-count=${limit}`, tip])
        .split("\n")
        .filter(Boolean);
      const commits = lines.map((line) => line.split(" "));
      const batch = spawn(
        "git",
        ["-C", checkout, "cat-file", "--batch"],
        commits.map(([commit]) => `${commit}:current.json`).join("\n") + "\n",
      );
      if (batch.status !== 0) throw new Error("pointer history is unreadable");
      const texts: string[] = [];
      let rest = Buffer.from(batch.stdout, "utf8");
      for (let i = 0; i < commits.length; i++) {
        const newline = rest.indexOf(10);
        const headerLine = rest.subarray(0, newline).toString("utf8");
        rest = rest.subarray(newline + 1);
        if (headerLine.endsWith(" missing")) {
          texts.push("");
          continue;
        }
        const size = Number(headerLine.split(" ")[2]);
        texts.push(rest.subarray(0, size).toString("utf8"));
        rest = rest.subarray(size + 1);
      }
      return commits.map(([commit, ...parents], index) => ({
        commit: commit!,
        parents,
        text: texts[index]!,
      }));
    },
    commit(parent, text, message) {
      const blob = git(["hash-object", "-w", "--stdin"], text);
      const tree = git(["mktree"], `100644 blob ${blob}\tcurrent.json\n`);
      return git([
        "-c",
        `user.name=${bot.GIT_AUTHOR_NAME}`,
        "-c",
        `user.email=${bot.GIT_AUTHOR_EMAIL}`,
        "commit-tree",
        tree,
        ...(parent ? ["-p", parent] : []),
        "-m",
        message,
      ]);
    },
    push(commit) {
      const result = spawn("git", [
        "-C",
        checkout,
        "push",
        "--quiet",
        remote,
        `${commit}:${pagesStateRef}`,
      ]);
      if (result.status === 0) return true;
      if (/non-fast-forward|fetch first|rejected|stale info/u.test(String(result.stderr)))
        return false;
      throw new Error(`pages-state push failed: ${String(result.stderr).trim().slice(0, 400)}`);
    },
    onMain: (commit) => isAncestor(commit, mainCommit()),
    isAncestor,
    pinNames(commit) {
      if (spawn("git", ["-C", checkout, "cat-file", "-e", `${commit}^{commit}`]).status !== 0)
        spawn("git", [
          "-C",
          checkout,
          "fetch",
          "--quiet",
          "--no-tags",
          "--depth=1",
          remote,
          commit,
        ]);
      if (spawn("git", ["-C", checkout, "cat-file", "-e", `${commit}^{commit}`]).status !== 0)
        throw new EvidenceUnknown(`main commit ${commit} is unavailable`);
      const text = showAt(commit, "release/catalog-publication-pins.json");
      if (text === null) return [];
      const pins: unknown = JSON.parse(text);
      return isRecord(pins) && Array.isArray(pins.pins)
        ? pins.pins.flatMap((pin) =>
            isRecord(pin) && typeof pin.name === "string" ? [pin.name] : [],
          )
        : [];
    },
    skipList(commit) {
      const text = showAt(commit, "release/pages-skip.json");
      return text === null ? [] : parseSkipList(text);
    },
  };
}

/** `release/pages-skip.json`: lead-reviewed skips of lost generations (design 4.3). */
export function parseSkipList(text: string) {
  const skip: unknown = JSON.parse(text);
  if (
    !isRecord(skip) ||
    Object.keys(skip).sort().join() !== "schema_version,skip" ||
    skip.schema_version !== 1 ||
    !Array.isArray(skip.skip) ||
    skip.skip.length > 64 ||
    !skip.skip.every(
      (entry) =>
        isRecord(entry) &&
        Object.keys(entry).sort().join() === "commit,reason" &&
        gitOid.test(String(entry.commit)) &&
        typeof entry.reason === "string" &&
        entry.reason.trim().length > 0,
    )
  )
    throw new PagesStateError("PAGES_SKIP_INVALID", "release/pages-skip.json is malformed");
  return (skip.skip as { commit: string }[]).map(({ commit }) => commit);
}

/** The REST API root (`GITHUB_API_URL` in Actions). */
export function apiBase() {
  return (process.env.GITHUB_API_URL ?? "https://api.github.com").replace(/\/+$/u, "");
}

/** A REST call through curl: every attempt is charged to the job's budget
 * (PH-19), so retries cannot exceed it. */
export function curlApi(label: string, args: string[], attempts = 3) {
  for (let attempt = 1; ; attempt++) {
    apiBudget().charge(attempt === 1 ? label : `${label} (attempt ${attempt})`);
    const result = spawn("curl", args);
    if (result.status === 0 || attempt >= attempts) return result;
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, attempt * 2000);
  }
}

async function api(pathname: string, init: RequestInit = {}, enforce = true) {
  apiBudget().charge(pathname.split("?")[0]!, enforce);
  const token = process.env.GH_TOKEN ?? process.env.GITHUB_TOKEN;
  return fetch(/^https?:\/\//u.test(pathname) ? pathname : `${apiBase()}${pathname}`, {
    ...init,
    headers: {
      accept: "application/vnd.github+json",
      "x-github-api-version": "2022-11-28",
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      ...(init.headers as Record<string, string> | undefined),
    },
    signal: AbortSignal.timeout(60_000),
  });
}

async function apiJson(pathname: string) {
  let response: Response;
  try {
    response = await api(pathname);
  } catch (error) {
    // A budget deferral stays typed: it is not missing evidence.
    if (error instanceof PagesStateError) throw error;
    throw new EvidenceUnknown(`GitHub API ${pathname} is unreachable: ${errorMessage(error)}`);
  }
  if (response.status === 404 || response.status === 410) return null;
  if (!response.ok) throw new EvidenceUnknown(`GitHub API ${pathname} returned ${response.status}`);
  return (await response.json()) as Record<string, unknown>;
}

/** GitHub REST calls one job may spend (PH-19): producers 60, the reconciler
 * 150 (`PORTCOVE_PAGES_EVIDENCE_BUDGET`), at most `maximumEvidenceBudget`. */
export const producerEvidenceBudget = 60;
export const maximumEvidenceBudget = 900;
export function evidenceBudget(value = process.env.PORTCOVE_PAGES_EVIDENCE_BUDGET) {
  if (value === undefined || value === "") return producerEvidenceBudget;
  const budget = /^[0-9]+$/u.test(value) ? Number(value) : Number.NaN;
  if (!Number.isSafeInteger(budget) || budget < 1 || budget > maximumEvidenceBudget)
    throw new Error(
      `PORTCOVE_PAGES_EVIDENCE_BUDGET must be an integer from 1 to ${maximumEvidenceBudget}, not ${JSON.stringify(value)}`,
    );
  return budget;
}
function jobFile(name: string) {
  return process.env.RUNNER_TEMP ? path.join(process.env.RUNNER_TEMP, name) : undefined;
}
function evidenceCacheFile() {
  return jobFile("pages-evidence-cache.json");
}

/** PH-19: every GitHub REST call of one job, counted across its steps (the
 * file carries the count from one `pages-site.mts` process to the next).
 * Past the limit an enforced call stops with `POINTER_EVIDENCE_DEFERRED`; the
 * Pages source read is counted but never refused, because it selects the
 * route. */
export class ApiBudget {
  private memory = 0;
  private charged = 0;
  readonly limit: number;
  readonly file: string | undefined;
  constructor(limit: number, file: string | undefined) {
    this.limit = limit;
    this.file = file;
  }
  get spent() {
    if (!this.file || !existsSync(this.file)) return this.memory;
    try {
      const value = Number(
        (JSON.parse(readFileSync(this.file, "utf8")) as { calls?: unknown }).calls,
      );
      return Number.isSafeInteger(value) && value >= 0 ? value : 0;
    } catch {
      return 0;
    }
  }
  /** Calls charged by this process. */
  get local() {
    return this.charged;
  }
  /** Refuses up front when `count` more calls would exceed the limit, so a
   * multi-call mutation never starts without the calls to finish it. */
  reserve(count: number, label: string) {
    const remaining = this.limit - this.spent;
    if (count > remaining)
      throw new PagesStateError(
        "POINTER_EVIDENCE_DEFERRED",
        `${label} needs ${count} GitHub API calls and this job has ${Math.max(0, remaining)} of ${this.limit} left`,
      );
  }
  charge(label: string, enforce = true) {
    const spent = this.spent;
    if (enforce && spent >= this.limit)
      throw new PagesStateError(
        "POINTER_EVIDENCE_DEFERRED",
        `this job spent its ${this.limit}-call GitHub API budget before ${label}; checkpoints are stale (run the reconciler, or dispatch it with a larger evidence_budget)`,
      );
    this.memory = spent + 1;
    this.charged += 1;
    if (this.file) writeFileSync(this.file, JSON.stringify({ calls: spent + 1 }));
  }
}
let jobBudget: ApiBudget | undefined;
export function apiBudget() {
  return (jobBudget ??= new ApiBudget(evidenceBudget(), jobFile("pages-api-budget.json")));
}

/** The Pages API's build type. Anything unreadable stops the run (fail closed). */
export async function pagesBuildType(): Promise<"legacy" | "workflow"> {
  const response = await api(`/repos/${repository}/pages`, {}, false);
  if (!response.ok)
    throw new PagesStateError("PAGES_API", `the Pages API returned ${response.status}`);
  const value: unknown = await response.json();
  const type = isRecord(value) ? value.build_type : undefined;
  if (type !== "legacy" && type !== "workflow")
    throw new PagesStateError("PAGES_API", `unrecognised Pages build_type ${String(type)}`);
  return type;
}

/** The generation the served marker names (cache-busted), or null. */
export async function servedGeneration(): Promise<string | null> {
  try {
    const response = await fetch(
      `${siteUrl}/site-generation.json?run=${process.env.GITHUB_RUN_ID ?? "local"}-${Date.now()}`,
      {
        signal: AbortSignal.timeout(30_000),
      },
    );
    if (!response.ok) return null;
    const value: unknown = await response.json();
    return isRecord(value) &&
      typeof value.generation === "string" &&
      sha256Pattern.test(value.generation)
      ? value.generation
      : null;
  } catch {
    return null;
  }
}

/** Evidence for the pointers the walk needs, read up front: the commits after
 * the newest checkpoint whose receipt looks verifiable (or the whole chain back
 * to genesis), never the older history. */
export async function collectEvidence(
  chain: readonly PointerCommit[],
  options: {
    /** With `api`: the budget the injected calls are charged to. */
    budget?: ApiBudget;
    cacheFile?: string | undefined;
    api?: (pathname: string) => Promise<Record<string, unknown> | null>;
    served?: () => Promise<string | null>;
    /** Lead-reviewed skips on main: their own evidence is read last, with what
     * the budget leaves. Evidence that could not be read stays unread (a typed
     * deferral), never "missing", so a skip is honoured only on evidence that
     * was actually read and found absent or failing (PH-19). */
    skip?: ReadonlySet<string>;
  } = {},
): Promise<PagesEvidence> {
  const artifacts = new Map<number, ArtifactEvidence | null>();
  const runs = new Map<number, RunEvidence | null>();
  const tags = new Map<string, string | null>();
  // PH-19: every call is charged to the job's budget (`apiBudget`), so a
  // stale checkpoint ends the read with a typed deferral, never an unbounded
  // walk. Artifact and run facts that exist do not change within a job, so
  // the cache file shares them between its steps.
  const cacheFile = options.cacheFile ?? evidenceCacheFile();
  if (cacheFile && existsSync(cacheFile)) {
    try {
      const cached = JSON.parse(readFileSync(cacheFile, "utf8")) as {
        artifacts?: [number, ArtifactEvidence][];
        runs?: [number, RunEvidence][];
      };
      for (const [id, value] of cached.artifacts ?? []) artifacts.set(id, value);
      for (const [id, value] of cached.runs ?? []) runs.set(id, value);
    } catch {
      // An unreadable cache is ignored; the API is the source.
    }
  }
  const saveCache = () => {
    if (cacheFile)
      writeFileSync(
        cacheFile,
        JSON.stringify({
          artifacts: [...artifacts].filter(([, value]) => value !== null),
          runs: [...runs].filter(([, value]) => value !== null),
        }),
      );
  };
  const spend = async (pathname: string) => {
    try {
      if (!options.api) return await apiJson(pathname);
      options.budget?.charge(pathname);
      return await options.api(pathname);
    } catch (error) {
      saveCache();
      throw error;
    }
  };
  const fetchArtifact = async (ref: ArtifactRef) => {
    if (!artifacts.has(ref.artifact_id)) {
      const value = await spend(`/repos/${repository}/actions/artifacts/${ref.artifact_id}`);
      const run = value && isRecord(value.workflow_run) ? value.workflow_run : {};
      artifacts.set(
        ref.artifact_id,
        value
          ? {
              id: Number(value.id),
              name: String(value.name),
              digest: typeof value.digest === "string" ? value.digest : "",
              expired: value.expired === true,
              created_at: typeof value.created_at === "string" ? value.created_at : "",
              run_id: Number(run.id),
            }
          : null,
      );
    }
    return artifacts.get(ref.artifact_id) ?? null;
  };
  const fetchRun = async (id: number) => {
    if (!runs.has(id)) {
      const value = await spend(`/repos/${repository}/actions/runs/${id}`);
      runs.set(
        id,
        value
          ? {
              id: Number(value.id),
              path: String(value.path).replace(/@.*$/u, ""),
              event: String(value.event),
              head_branch: String(value.head_branch),
              head_sha: String(value.head_sha),
            }
          : null,
      );
    }
    return runs.get(id) ?? null;
  };
  const refs: ArtifactRef[] = [];
  const skippedRefs: ArtifactRef[] = [];
  let stopAt: string | null = null;
  for (const entry of chain) {
    if (entry.commit === stopAt) break;
    let pointer: Pointer;
    try {
      pointer = parsePointer(entry.text);
    } catch {
      continue;
    }
    for (const component of producerComponents)
      (options.skip?.has(entry.commit) ? skippedRefs : refs).push(pointer.artifacts[component]);
    if (stopAt === null && pointer.checkpoint) {
      const receipt = pointer.checkpoint.receipt;
      refs.push(receipt);
      const artifact = await fetchArtifact(receipt);
      const run = artifact && !artifact.expired ? await fetchRun(artifact.run_id) : null;
      if (
        run &&
        producerWorkflows[run.path] &&
        receipt.name === `pages-deployed-${pointer.checkpoint.commit}`
      )
        stopAt = pointer.checkpoint.commit;
    }
  }
  const fetchTags = async () => {
    for (const tag of new Set([
      "main",
      ...[...runs.values()].flatMap((run) =>
        run && /^v[0-9]/u.test(run.head_branch) ? [run.head_branch] : [],
      ),
    ])) {
      if (tags.has(tag)) continue;
      const ref = await spend(`/repos/${repository}/git/ref/tags/${encodeURIComponent(tag)}`);
      const object = ref && isRecord(ref.object) ? ref.object : null;
      let sha = object ? String(object.sha) : null;
      if (object?.type === "tag" && sha) {
        const peeled = await spend(`/repos/${repository}/git/tags/${sha}`);
        sha = peeled && isRecord(peeled.object) ? String(peeled.object.sha) : null;
      }
      tags.set(tag, sha);
    }
  };
  for (const ref of refs) await fetchArtifact(ref);
  for (const artifact of artifacts.values()) if (artifact) await fetchRun(artifact.run_id);
  await fetchTags();
  // Reviewed skips last: their evidence is read when the budget allows, so
  // evidence that returned after the review verifies normally. Whatever stays
  // unread throws the typed deferral when the walker asks for it.
  let deferral: PagesStateError | null = null;
  try {
    for (const ref of skippedRefs) await fetchArtifact(ref);
    for (const ref of skippedRefs) {
      const artifact = artifacts.get(ref.artifact_id);
      if (artifact) await fetchRun(artifact.run_id);
    }
    await fetchTags();
  } catch (error) {
    if (!(error instanceof PagesStateError && error.code === "POINTER_EVIDENCE_DEFERRED"))
      throw error;
    deferral = error;
  }
  saveCache();
  const served = await (options.served ?? servedGeneration)();
  // The build type matters only to the served-marker checkpoint (off until
  // after O-H2b); skipping it saves a Pages API call per walk (F1).
  const build = servedMarkerCheckpoint ? await pagesBuildType() : "legacy";
  return {
    artifact: (id) => {
      if (deferral && !artifacts.has(id)) throw deferral;
      return artifacts.get(id) ?? null;
    },
    run: (id) => {
      if (deferral && !runs.has(id)) throw deferral;
      return runs.get(id) ?? null;
    },
    tagCommit: (tag) => {
      if (!tags.has(tag)) {
        if (deferral) throw deferral;
        throw new EvidenceUnknown(`tag ${tag} was not read`);
      }
      return tags.get(tag)!;
    },
    servedGeneration: () => served,
    buildType: () => build,
  };
}

/** Downloads artifacts through the REST API (needs `actions: read`). */
export function artifactStore(): ArtifactStore {
  return {
    download(ref, directory) {
      mkdirSync(directory, { recursive: true });
      const zip = `${directory}.zip`;
      const token = process.env.GH_TOKEN ?? process.env.GITHUB_TOKEN ?? "";
      const result = curlApi(`artifact ${ref.artifact_id} download`, [
        "-fsSL",
        "--max-time",
        "600",
        "-H",
        `Authorization: Bearer ${token}`,
        "-o",
        zip,
        `${apiBase()}/repos/${repository}/actions/artifacts/${ref.artifact_id}/zip`,
      ]);
      if (result.status !== 0)
        throw new EvidenceUnknown(`artifact ${ref.artifact_id} could not be downloaded`);
      if (`sha256:${sha256(readFileSync(zip))}` !== ref.digest)
        throw new KnownFailure(`POINTER_PROVENANCE: artifact ${ref.artifact_id} digest differs`);
      const unzip = spawn("unzip", ["-q", zip, "-d", directory]);
      rmSync(zip, { force: true });
      if (unzip.status !== 0)
        throw new KnownFailure(`POINTER_CONTENT: artifact ${ref.artifact_id} does not extract`);
    },
  };
}

/** Rebuilds components from the served site over HTTPS (design 4.7). Every file
 * is verified against the header by `verifyComponent`. */
export function servedStore(pointer: Pointer): ArtifactStore {
  return {
    download(ref, directory) {
      const component = producerComponents.find(
        (c) => pointer.artifacts[c].artifact_id === ref.artifact_id,
      );
      if (!component) throw new EvidenceUnknown("no component matches the rebuild");
      const manifest = spawn("curl", [
        "-fsSL",
        "--max-time",
        "120",
        `${siteUrl}/site-manifest.json?rebuild=${Date.now()}`,
      ]);
      if (manifest.status !== 0) throw new EvidenceUnknown("site-manifest.json is unavailable");
      const value: unknown = JSON.parse(manifest.stdout);
      if (
        !isRecord(value) ||
        value.generation !== pointer.generation ||
        !isRecord(value.components)
      )
        throw new EvidenceUnknown("the served manifest names another generation");
      const entries = value.components[component] as FileEntry[];
      mkdirSync(directory, { recursive: true });
      for (const [name] of entries) {
        if (componentOf(name) !== component || name.split("/").includes(".."))
          throw new EvidenceUnknown("bad served path");
        const destination = path.join(directory, name);
        mkdirSync(path.dirname(destination), { recursive: true });
        const fetched = spawn("curl", [
          "-fsSL",
          "--max-time",
          "120",
          "-o",
          destination,
          `${siteUrl}/${name}?rebuild=${Date.now()}`,
        ]);
        if (fetched.status !== 0) throw new EvidenceUnknown(`${name} is not served`);
      }
      writeFileSync(
        path.join(directory, "pages-component.json"),
        JSON.stringify({ schema_version: 1, components: { [component]: entries } }),
      );
    },
  };
}

// ---------------------------------------------------------------------------
// Operations

export type State = {
  tip: string;
  walk: WalkResult;
  evidence: PagesEvidence;
  /** The generation to build on: the tip, or V when a repair is due. */
  base: Link | null;
};

export async function readState(
  git: PagesGit,
  options: {
    evidence?: (
      chain: readonly PointerCommit[],
      options: { skip: ReadonlySet<string> },
    ) => Promise<PagesEvidence>;
    skipListAt?: string | undefined;
    knownBad?: ReadonlySet<string> | undefined;
    /** The first history window read (it grows by four until a checkpoint or the root). */
    window?: number | undefined;
  } = {},
): Promise<State | null> {
  const tip = git.tip();
  if (!tip) return null;
  // Read only back to the newest verifiable checkpoint: windows grow until one
  // holds a checkpoint or the root; `walkBound` bounds commits since it.
  for (
    let window = Math.min(options.window ?? 1024, walkBound);
    ;
    window = Math.min(window * 4, walkBound)
  ) {
    const history = git.history(tip, window + 1);
    const skip = new Set(options.skipListAt ? git.skipList(options.skipListAt) : []);
    const evidence = await (options.evidence ?? collectEvidence)(history, { skip });
    let walk: WalkResult;
    try {
      walk = walkPointer(tip, evidence, git, {
        skipListAt: options.skipListAt,
        knownBad: options.knownBad,
        history,
      });
    } catch (error) {
      if (error instanceof NeedMoreHistory && history.length > window && window < walkBound)
        continue;
      throw error;
    }
    const base =
      walk.status === "unknown" ? null : walk.status === "verified" ? walk.tip : walk.verified;
    return { tip, walk, evidence, base };
  }
}

/** Materializes `pointer`, rebuilding from the served site when its artifacts
 * are gone and the served marker names it. */
export function materializeVerified(
  pointer: Pointer,
  site: string,
  evidence: PagesEvidence,
  stores = { artifacts: artifactStore(), served: servedStore(pointer) },
) {
  try {
    materialize(pointer, stores.artifacts, site);
  } catch (error) {
    if (!(error instanceof EvidenceUnknown) || evidence.servedGeneration() !== pointer.generation)
      throw error;
    rmSync(site, { recursive: true, force: true });
    materialize(pointer, stores.served, site);
  }
}

/** Pushes `pointer` on top of `parent`; null when the compare-and-swap lost. */
export function pushPointer(
  git: PagesGit,
  parent: string | null,
  pointer: Pointer,
  message: string,
) {
  const commit = git.commit(parent, pointerText(pointer), message);
  return git.push(commit) ? commit : null;
}

/** Composes and pushes a repair on the newest verified generation (design 4.3). */
export function repairPointer(git: PagesGit, state: State) {
  if (state.walk.status !== "repair") return null;
  const v = state.walk.verified.pointer;
  const pointer = composeNext(v, {
    kind: "repair",
    component: null,
    facts: {},
    artifact: null,
    legacy_commit: v.legacy_commit,
    skipped: state.walk.skipped,
  });
  return pushPointer(git, state.tip, pointer, `Repair pages-state on generation ${v.generation}`);
}

/** Parity of a pushed `gh-pages` tree with composition from `base` plus this
 * producer's change (the lead's pre-switch verification). */
export function legacyParity(
  base: Pointer,
  inventories: Record<Component, string>,
  component: ProducerComponent,
  contiguous: boolean,
): Parity {
  const differences = (["site", ...producerComponents] as const).filter(
    (c) => c !== component && inventories[c] !== base.header.components[c].inventory_sha256,
  );
  if (!differences.length)
    return {
      status: "clean",
      detail: `generation ${base.generation} plus this ${component} change equals the pushed tree`,
    };
  const detail = `the pushed tree differs from generation ${base.generation} plus this ${component} change in: ${differences.join(", ")}`;
  return contiguous
    ? { status: "failed", detail }
    : { status: "raced", detail: `${detail} (another gh-pages commit came between)` };
}

/** Plans this run's staged artifact (both modes). */
export function planStage(input: {
  mode: "legacy" | "workflow";
  component: ProducerComponent;
  site: string;
  state: State | null;
  git: PagesGit;
  run: RunIdentity;
  legacyCommit: string | null;
  legacyParent: string | null;
  restorePin: string | null;
  out: string;
  priorInventory?: string | null;
  /** Workflow mode before the switch: stage this component even unchanged. */
  rehearse?: boolean;
  /** The generation the rehearsal's site was checked out from. */
  rehearseFrom?: string | null;
}): StagedFile {
  const entries = listSite(input.site);
  const parts = splitComponents(entries);
  const inventories = {
    catalog: inventoryDigest(parts.catalog),
    updates: inventoryDigest(parts.updates),
    site: inventoryDigest(parts.site),
  };
  const result: StagedFile = {
    schema_version: 1,
    mode: input.mode,
    component: input.component,
    staged: [],
    facts: {},
    inventories,
    base_commit: null,
    base_generation: null,
    legacy_commit: input.legacyCommit,
    restore_pin: input.restorePin,
    prior_inventory: null,
    parity: { status: input.mode === "workflow" ? "workflow" : "unavailable", detail: "" },
  };
  if (inventories.site !== inventoryDigest(siteInventory()))
    throw new PagesStateError(
      "PAGES_SITE_FILES",
      "README.md or .nojekyll differ from the composer's",
    );
  const bounds = checkBounds(entries);
  if (input.mode === "legacy" && bounds.bytes > mirrorBudgetBytes) {
    result.parity = {
      status: "bound",
      detail: `the site is ${bounds.bytes} bytes, over the ${mirrorBudgetBytes}-byte mirror budget; mirroring starts once the body window is active`,
    };
    return result;
  }
  const base = input.state?.base?.pointer ?? null;
  if (input.rehearse && base && input.rehearseFrom && input.rehearseFrom !== base.generation) {
    // Another producer advanced after the rehearsal's checkout: nothing about
    // the workflow path is learned, and nothing failed.
    result.rehearsal = true;
    result.rehearsal_raced = `pages-state moved from generation ${input.rehearseFrom} to ${base.generation} after the rehearsal's checkout`;
    return result;
  }
  if (input.mode === "legacy") {
    if (!input.state) {
      result.parity = { status: "unavailable", detail: "pages-state has no genesis yet" };
      return result;
    }
    if (!base) {
      result.parity = {
        status: "unavailable",
        detail:
          input.state.walk.status === "unknown"
            ? input.state.walk.reason
            : "no verified generation",
      };
      return result;
    }
    if (
      base.legacy_commit &&
      input.legacyCommit &&
      input.git.isAncestor(input.legacyCommit, base.legacy_commit)
    ) {
      result.parity = {
        status: "covered",
        detail: `generation ${base.generation} already mirrors ${base.legacy_commit}`,
      };
      return result;
    }
    const contiguous = base.legacy_commit === null || input.legacyParent === base.legacy_commit;
    result.parity = legacyParity(base, inventories, input.component, contiguous);
  } else {
    if (!base)
      throw new PagesStateError("POINTER_EVIDENCE_MISSING", "no verified generation to build on");
    for (const other of producerComponents)
      if (
        other !== input.component &&
        inventories[other] !== base.header.components[other].inventory_sha256
      )
        throw new PagesStateError(
          "PAGES_COMPONENT",
          `this ${input.component} run changed ${other}`,
        );
  }
  result.base_commit =
    input.state!.walk.status === "verified" ? input.state!.tip : input.state!.walk.verified.commit;
  result.base_generation = base.generation;
  result.prior_inventory = base.header.components[input.component].inventory_sha256;
  const changed = producerComponents.filter(
    (c) => inventories[c] !== base.header.components[c].inventory_sha256,
  );
  if (input.rehearse) {
    result.rehearsal = true;
    if (input.mode !== "workflow")
      throw new PagesStateError("PAGES_REHEARSAL", "a rehearsal stages the workflow path");
    if (changed.length)
      throw new PagesStateError(
        "PAGES_REHEARSAL",
        `the generation worktree of ${base.generation} differs from it in ${changed.join(", ")}`,
      );
    changed.push(input.component);
  }
  if (input.restorePin && !changed.includes("catalog"))
    throw new PagesStateError("PAGES_RESTORE", "the restore changed no catalog file");
  result.staged = changed;
  writeComponents(input.site, changed, input.out);
  for (const component of changed)
    result.facts[component] = componentFacts(input.site, component, parts[component], input.run);
  return result;
}

/** F9: the uploaded rehearsal artifact round-trips through the Actions API
 * and verifies against its inventory. The recomposition check is against the
 * generation the rehearsal was staged from (`base_commit`), never the moving
 * tip; with an unchanged inventory it is a consistency check only, and the
 * download and component verification carry the evidence. */
export function verifyRehearsal(
  git: PagesGit,
  staged: StagedFile,
  artifact: ArtifactRef | null,
  store: Pick<ArtifactStore, "download">,
): { base: string; generation: string } {
  if (!staged.rehearsal || staged.rehearsal_raced || !artifact || staged.staged.length !== 1)
    throw new PagesStateError("PAGES_REHEARSAL", "not an uploaded rehearsal stage");
  if (!staged.base_commit || !staged.base_generation)
    throw new PagesStateError("PAGES_REHEARSAL", "the rehearsal stage names no base generation");
  const entry = git.history(staged.base_commit, 1)[0];
  if (!entry || entry.commit !== staged.base_commit)
    throw new PagesStateError(
      "PAGES_REHEARSAL",
      `pointer commit ${staged.base_commit} is not readable`,
    );
  const base = parsePointer(entry.text);
  if (base.generation !== staged.base_generation)
    throw new PagesStateError(
      "PAGES_REHEARSAL",
      `pointer commit ${staged.base_commit} names ${base.generation}, not ${staged.base_generation}`,
    );
  const component = staged.staged[0]!;
  const scratch = mkdtempSync(path.join(os.tmpdir(), "pages-rehearsal-"));
  try {
    store.download(artifact, path.join(scratch, "artifact"));
    verifyComponent(
      path.join(scratch, "artifact"),
      component,
      staged.facts[component]!.inventory_sha256,
      path.join(scratch, "site"),
    );
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
  const next = composeNext(base, {
    kind: "advance",
    component,
    facts: staged.facts,
    artifact,
    legacy_commit: null,
  });
  if (
    next.header.files_sha256 !== base.header.files_sha256 ||
    next.header.previous !== base.generation ||
    releaseCanonicalJson(next.header.components) !== releaseCanonicalJson(base.header.components)
  )
    throw new PagesStateError(
      "PAGES_REHEARSAL",
      `the workflow path recomposed files ${next.header.files_sha256}, not generation ${base.generation}'s ${base.header.files_sha256}`,
    );
  return { base: base.generation, generation: next.generation };
}

/** After a flip-back (O-H4r): brings a lagging `gh-pages` worktree to the
 * verified generation in one commit before a producer's change. One ls-remote
 * decides first, so no evidence is read before the switch (F3). */
export async function syncLegacy(
  git: PagesGit,
  site: string,
  read: () => Promise<State | null>,
  syncs: () => Promise<readonly string[]>,
  window: number = chainWindow,
  store?: ArtifactStore,
): Promise<{ synced: boolean; relation?: string; generation?: string }> {
  if (!rawTipWorkflowEra(git)) return { synced: false };
  const state = await read();
  if (!workflowEra(state)) return { synced: false };
  if (!state?.base)
    throw new PagesStateError(
      "POINTER_EVIDENCE_MISSING",
      "a workflow-era tip must verify before gh-pages is written",
    );
  const relation = legacyRelation(
    siteInventories(site),
    chainPointers(git, state.base.commit, window),
    await syncs(),
  );
  if (relation === "diverged")
    throw new PagesStateError(
      "PAGES_GH_PAGES_DIVERGED",
      `gh-pages matches neither the verified tip, a generation within ${window} pointer commits, nor a sync of the tip; mirror or restore it, or rerun with a reviewed --chain-window`,
    );
  if (relation !== "lagging") return { synced: false, relation };
  const pointer = state.base.pointer;
  const files = path.join(mkdtempSync(path.join(os.tmpdir(), "pages-sync-")), "site");
  materializeVerified(pointer, files, state.evidence, {
    artifacts: store ?? artifactStore(),
    served: servedStore(pointer),
  });
  for (const name of readdirSync(site))
    if (name !== ".git") rmSync(path.join(site, name), { recursive: true, force: true });
  for (const [name] of listSite(files)) {
    mkdirSync(path.dirname(path.join(site, name)), { recursive: true });
    copyFileSync(path.join(files, name), path.join(site, name));
  }
  for (const args of [
    ["add", "--all", "."],
    ["commit", "--quiet", "-m", `Sync the served site from generation ${pointer.generation}`],
  ]) {
    const result = spawn("git", ["-C", site, ...args]);
    if (result.status !== 0) throw new Error(`git ${args[0]} of the sync commit failed`);
  }
  summary(`Synced gh-pages to generation ${pointer.generation} before this publication.`);
  return { synced: true, relation, generation: pointer.generation };
}

/** One advance attempt; `contendedOk` turns a lost race within the component
 * into a `contended` result so the composite action re-stages. */
export async function advanceOrReport(
  git: PagesGit,
  staged: StagedFile,
  artifact: ArtifactRef | null,
  read: () => Promise<State | null>,
  contendedOk: boolean,
  options: Parameters<typeof advance>[4] = {},
): Promise<Awaited<ReturnType<typeof advance>> | { result: "contended" }> {
  if (staged.rehearsal)
    throw new PagesStateError("PAGES_REHEARSAL", "a rehearsal stage never advances pages-state");
  try {
    return await advance(git, staged, artifact, read, options);
  } catch (error) {
    if (contendedOk && error instanceof PagesStateError && error.code === "PAGES_STATE_CONTENDED")
      return { result: "contended" };
    throw error;
  }
}

/** The compare-and-swap advance after this run's artifact is uploaded. */
export async function advance(
  git: PagesGit,
  staged: StagedFile,
  artifact: ArtifactRef | null,
  read: () => Promise<State | null>,
  options: { attempts?: number; sleep?: (ms: number) => Promise<void> } = {},
) {
  const attempts = options.attempts ?? 6;
  const sleep =
    options.sleep ?? ((ms: number) => new Promise((resolve) => setTimeout(resolve, ms)));
  for (let attempt = 1; attempt <= attempts; attempt++) {
    const state = await read();
    if (!state) throw new PagesStateError("PAGES_STATE_ABSENT", "pages-state has no genesis");
    if (!state.base)
      throw new PagesStateError(
        "POINTER_EVIDENCE_MISSING",
        state.walk.status === "unknown" ? state.walk.reason : "unverified",
      );
    const base = state.base.pointer;
    if (
      staged.mode === "legacy" &&
      staged.legacy_commit &&
      base.legacy_commit &&
      git.isAncestor(staged.legacy_commit, base.legacy_commit)
    )
      return { result: "covered" as const, generation: base.generation, commit: state.tip };
    for (const component of producerComponents) {
      if (staged.staged.includes(component)) continue;
      // Every component this run did not stage must equal the new base.
      if (base.header.components[component].inventory_sha256 !== staged.inventories[component]) {
        if (staged.mode === "workflow" && component !== staged.component) continue; // another producer's change
        throw new PagesStateError(
          staged.mode === "legacy" ? "PAGES_MIRROR_INCOMPLETE" : "PAGES_STATE_CONTENDED",
          `${component} on pages-state moved since this run composed it`,
        );
      }
    }
    if (
      staged.mode === "workflow" &&
      base.header.components[staged.component].inventory_sha256 !== staged.prior_inventory
    )
      // Another run changed this component since this run composed from it.
      throw new PagesStateError(
        "PAGES_STATE_CONTENDED",
        `${staged.component} on pages-state moved since this run composed it; re-run this job`,
      );
    const repair = state.walk.status === "repair";
    const pointer = composeNext(base, {
      kind: repair ? "repair" : "advance",
      component: staged.mode === "workflow" ? staged.component : null,
      facts: staged.facts,
      artifact,
      legacy_commit: staged.mode === "legacy" ? staged.legacy_commit : null,
      restore_pin: staged.restore_pin,
      skipped: repair && state.walk.status === "repair" ? state.walk.skipped : [],
    });
    if (pointer.generation === base.generation)
      return { result: "unchanged" as const, generation: base.generation, commit: state.tip };
    const label =
      staged.mode === "legacy" ? `mirror ${staged.legacy_commit}` : `publish ${staged.component}`;
    const commit = pushPointer(
      git,
      state.tip,
      pointer,
      `${repair ? "Repair and " : ""}${label}: generation ${pointer.generation}`,
    );
    if (commit)
      return {
        result: repair ? ("repaired" as const) : ("advanced" as const),
        generation: pointer.generation,
        commit,
        pointer,
      };
    await sleep(attempt * 3000);
  }
  throw new PagesStateError(
    "PAGES_STATE_CONTENDED",
    `pages-state moved on every one of ${attempts} attempts`,
  );
}

/** Appends a checkpoint record naming `commit` (a verified, deployed or dry-run
 * verified pointer commit) with its receipt; skips one that already exists. */
export async function recordCheckpoint(
  git: PagesGit,
  commit: string,
  receipt: ArtifactRef,
  read: () => Promise<State | null>,
) {
  for (let attempt = 1; attempt <= 6; attempt++) {
    const state = await read();
    if (!state?.base)
      throw new PagesStateError("POINTER_EVIDENCE_MISSING", "no verified tip to record on");
    if (state.walk.checkpoint === commit || !git.isAncestor(commit, state.tip)) return null;
    const record = composeRecord(state.base.pointer, "checkpoint", {
      checkpoint: { commit, receipt },
    });
    if (state.walk.status !== "verified") return null;
    const pushed = pushPointer(git, state.tip, record, `Checkpoint ${commit}`);
    if (pushed) return pushed;
  }
  throw new PagesStateError("PAGES_STATE_CONTENDED", "could not record the checkpoint");
}

/** Whether `generation` is `newer` or one of its predecessors by content:
 * the walk follows each header's `previous` from `newer`, never Git ancestry,
 * so a generation that a repair skipped (its successor composes on the last
 * verified generation) is never contained. */
export function chainContains(git: PagesGit, tip: string, newer: string, generation: string) {
  const previous = new Map<string, string | null>();
  for (const entry of git.history(tip, walkBound)) {
    let pointer: Pointer;
    try {
      pointer = parsePointer(entry.text);
    } catch {
      continue;
    }
    // Only a digest-verified edge may establish containment (as checkLink).
    if (generationId(pointer.header) !== pointer.generation) continue;
    if (!previous.has(pointer.generation))
      previous.set(pointer.generation, pointer.header.previous);
  }
  const seen = new Set<string>();
  for (let current: string | null = newer; current && !seen.has(current);) {
    if (current === generation) return true;
    seen.add(current);
    if (!previous.has(current)) return false;
    current = previous.get(current)!;
  }
  return false;
}

// ---------------------------------------------------------------------------
// Generation pins and restore without commits (design 5.6)

export const pinTagPrefix = "pages-pin-";
const rollingMarker = "<!-- portcove-pages-pin: rolling -->";
const chosenMarker = "<!-- portcove-pages-pin: chosen -->";
export const pinTag = (generation: string) => `${pinTagPrefix}${generation.slice(0, 16)}`;
export const pinAsset = (generation: string) => `generation-${generation}.tar.gz`;

/** A deterministic archive of a materialized generation (markers included). */
export function archiveGeneration(site: string, file: string) {
  const result = spawn("tar", [
    "--sort=name",
    "--mtime=@0",
    "--owner=0",
    "--group=0",
    "--numeric-owner",
    "-czf",
    file,
    "-C",
    site,
    ".",
  ]);
  if (result.status !== 0) throw new Error("could not archive the generation");
}

/** Extracts and verifies a pin archive: the manifest names `generation`, its
 * header hashes to it, and every file matches the manifest and the header. */
export function verifyPinArchive(archive: string, generation: string, directory: string) {
  mkdirSync(directory, { recursive: true });
  const listing = spawn("tar", ["-tzvf", archive]);
  if (listing.status !== 0 || /^[^-d]/mu.test(listing.stdout))
    throw new KnownFailure("POINTER_CONTENT: the pin archive holds a link or special file");
  if (spawn("tar", ["-xzf", archive, "-C", directory, "--no-same-owner"]).status !== 0)
    throw new KnownFailure("POINTER_CONTENT: the pin archive does not extract");
  const manifest = JSON.parse(readFileSync(path.join(directory, "site-manifest.json"), "utf8")) as {
    generation?: unknown;
    header?: Header;
  };
  if (
    manifest.generation !== generation ||
    !manifest.header ||
    generationId(manifest.header) !== generation
  )
    throw new KnownFailure("POINTER_CONTENT: the pin archive names another generation");
  const parts = splitComponents(listSite(directory));
  for (const component of ["catalog", "updates", "site"] as const)
    if (
      inventoryDigest(parts[component]) !== manifest.header.components[component].inventory_sha256
    )
      throw new KnownFailure(
        `POINTER_CONTENT: the pin archive's ${component} differs from its header`,
      );
  return manifest.header;
}

/** The listing bodies a pin's signed policy version names, read through Git
 * (`verifyPublicationPin`), from the frozen `gh-pages` commit or a synthetic
 * commit of the pinned generation. */
export function pinnedBodies(checkout: string, pin: PublicationPin, generationSite?: string) {
  let commit = pin.pages_commit;
  if (!commit) {
    if (!generationSite) throw new Error("a generation pin needs its verified files");
    commit = syntheticCommit(
      checkout,
      generationSite,
      `Publish the official catalog from ${"0".repeat(40)}\n\nPages generation pin ${pin.name}`,
    );
  } else if (spawn("git", ["-C", checkout, "cat-file", "-e", `${commit}^{commit}`]).status !== 0) {
    const fetched = spawn("git", [
      "-C",
      checkout,
      "fetch",
      "--quiet",
      "--no-tags",
      "--depth=2",
      "origin",
      commit,
    ]);
    if (fetched.status !== 0) throw new EvidenceUnknown(`gh-pages commit ${commit} is unavailable`);
  }
  const evidence = verifyPublicationPin(checkout, {
    ...pin,
    pages_commit: commit,
  } as PublicationPin);
  return evidence.bodies.map((body) => ({
    ...body,
    bytes: execFileSync(
      "git",
      ["-C", checkout, "cat-file", "blob", `${commit}:catalog/${body.path}`],
      {
        maxBuffer: 64 * 1024 ** 2,
      },
    ),
  }));
}

/** Copies a pin's listing bodies into `site` where they are absent; returns the paths added. */
export function restoreBodies(
  site: string,
  bodies: readonly { path: string; sha256: string; bytes: Buffer }[],
) {
  const added: string[] = [];
  for (const body of bodies) {
    if (sha256(body.bytes) !== body.sha256)
      throw new KnownFailure(`POINTER_CONTENT: ${body.path} differs`);
    const destination = path.join(site, "catalog", body.path);
    if (existsSync(destination)) continue;
    mkdirSync(path.dirname(destination), { recursive: true });
    writeFileSync(destination, body.bytes, { flag: "wx" });
    added.push(body.path);
  }
  return added;
}

type Release = {
  id: number;
  tag_name: string;
  body: string | null;
  created_at: string;
  draft: boolean;
};

/** GitHub answered and refused the request (4xx other than 408): nothing was
 * applied. Any other failure (no response, a timeout, a 5xx) is ambiguous. */
export class ApiRefusal extends Error {
  readonly status: number;
  constructor(message: string, status: number) {
    super(message);
    this.status = status;
  }
}

/** A pin whose final state could not be established: it is neither kept nor
 * deleted, and the job fails so a person checks the release. */
export class PinUncertain extends Error {}

async function releaseApi(
  method: string,
  pathname: string,
  body?: unknown,
  headers: Record<string, string> = {},
) {
  const response = await api(pathname, {
    method,
    ...(body === undefined ? {} : { body: Buffer.isBuffer(body) ? body : JSON.stringify(body) }),
    headers,
  });
  if (!response.ok && !(method === "DELETE" && response.status === 404)) {
    const message = `GitHub ${method} ${pathname.split("?")[0]} returned ${response.status}`;
    if (response.status >= 400 && response.status < 500 && response.status !== 408)
      throw new ApiRefusal(message, response.status);
    throw new Error(message);
  }
  return response.status === 204 || method === "DELETE"
    ? null
    : ((await response.json()) as Record<string, unknown>);
}

/** Pin releases, found through their tags (no whole-release inventory). */
async function pinReleases() {
  const listed = spawn("git", [
    "ls-remote",
    "--tags",
    "--refs",
    "origin",
    `refs/tags/${pinTagPrefix}*`,
  ]);
  if (listed.status !== 0) throw new EvidenceUnknown("pin tags are unreadable");
  const releases: Release[] = [];
  for (const line of listed.stdout.trim().split("\n").filter(Boolean)) {
    const tag = line.split("\t")[1]!.slice("refs/tags/".length);
    const release = await apiJson(`/repos/${repository}/releases/tags/${tag}`);
    if (release) releases.push(release as unknown as Release);
  }
  return releases;
}

/** Calls one pin publication may make: create the draft, upload the asset,
 * publish, read the release back after an ambiguous failure, and delete a
 * draft that never published. */
export const pinPublicationCalls = 5;

/** Publishes a pin release: draft, asset, then publish (immutable releases).
 * Every call is reserved before the draft exists, and a draft whose upload or
 * publication fails is deleted, so no unresumable draft is left behind. */
export async function publishPin(
  generation: string,
  archive: string,
  marker: string,
  note: string,
) {
  apiBudget().reserve(pinPublicationCalls, `the pin of ${generation}`);
  const tag = pinTag(generation);
  let release: Record<string, unknown> | null;
  try {
    release = await releaseApi("POST", `/repos/${repository}/releases`, {
      tag_name: tag,
      target_commitish: "main",
      name: `Pages generation pin ${generation.slice(0, 16)}`,
      body: `${marker}\n${note}\n\nGeneration \`${generation}\`. Not an application release.`,
      draft: true,
      prerelease: true,
      make_latest: "false",
    });
  } catch (error) {
    if (error instanceof ApiRefusal || error instanceof PagesStateError) throw error;
    // The draft may exist without this run knowing its ID; a draft has no
    // tag yet, so the next pin-sync would not see it either.
    throw new PinUncertain(
      `pin ${tag}: creating its draft release ${errorMessage(error)}; a draft for tag ${tag} may exist and must be reconciled`,
    );
  }
  const id = Number(release?.id);
  if (!Number.isSafeInteger(id) || id <= 0 || release?.tag_name !== tag)
    throw new PinUncertain(
      `pin ${tag}: the draft release was created but its response names no matching ID and tag; a draft for tag ${tag} must be reconciled`,
    );
  // GitHub names the upload endpoint in the release (an RFC 6570 template).
  const upload =
    typeof release.upload_url === "string"
      ? release.upload_url.replace(/\{[^}]*\}$/u, "")
      : `https://uploads.github.com/repos/${repository}/releases/${id}/assets`;
  const release_ = `/repos/${repository}/releases/${id}`;
  try {
    await releaseApi("POST", `${upload}?name=${pinAsset(generation)}`, readFileSync(archive), {
      "content-type": "application/gzip",
    });
    await releaseApi("PATCH", release_, { draft: false });
    return "published" as const;
  } catch (error) {
    // A refusal applied nothing. Anything else may have applied: the release
    // is read back, and a published pin is never deleted.
    if (!(error instanceof ApiRefusal || error instanceof PagesStateError)) {
      let back: Record<string, unknown> | null;
      try {
        back = await releaseApi("GET", release_);
      } catch (readError) {
        throw new PinUncertain(
          `pin ${tag}: ${errorMessage(error)}, and release ${id} could not be read back (${errorMessage(readError)}); it was neither kept nor deleted`,
        );
      }
      // Only an exact match of ID and tag with an explicit draft state decides.
      const matches = back !== null && Number(back.id) === id && back.tag_name === tag;
      if (!matches || typeof back?.draft !== "boolean")
        throw new PinUncertain(
          `pin ${tag}: ${errorMessage(error)}, and release ${id} read back without a matching ID, tag and draft state; cleanup is deferred`,
        );
      if (back.draft === false) {
        summary(
          `::warning title=Pages pin::${tag}: ${errorMessage(error)}, but release ${id} reads back published; it is kept.`,
        );
        return "published" as const;
      }
    }
    try {
      await releaseApi("DELETE", release_);
    } catch (cleanupError) {
      throw new PinUncertain(
        `pin ${tag}: ${errorMessage(error)}, and draft release ${id} could not be deleted (${errorMessage(cleanupError)}); it is still pending`,
      );
    }
    throw error;
  }
}

// ---------------------------------------------------------------------------
// CLI

function output(values: Record<string, string | number | boolean>) {
  const lines = Object.entries(values).map(
    ([key, value]) => `${key}=${String(value).replace(/\r?\n/gu, " ")}`,
  );
  for (const line of lines) console.log(line);
  if (process.env.GITHUB_OUTPUT)
    writeFileSync(process.env.GITHUB_OUTPUT, `${lines.join("\n")}\n`, { flag: "a" });
}

function summary(line: string) {
  console.log(line);
  if (process.env.GITHUB_STEP_SUMMARY)
    writeFileSync(process.env.GITHUB_STEP_SUMMARY, `${line}\n`, { flag: "a" });
}

function runIdentity(): RunIdentity {
  const producer_run = Number(process.env.GITHUB_RUN_ID);
  const source_commit = process.env.GITHUB_SHA ?? "";
  if (!Number.isSafeInteger(producer_run) || producer_run < 1 || !gitOid.test(source_commit))
    throw new PagesStateError(
      "PAGES_INPUT",
      "GITHUB_RUN_ID and GITHUB_SHA identify the producer run",
    );
  return { producer_run, source_commit };
}

/** `refs/remotes/origin/main` for pin-store and skip-list reads. A shallow
 * checkout stays shallow: ancestry then uses the compare API. */
function ensureMainHistory(checkout: string) {
  const result = spawn("git", [
    "-C",
    checkout,
    "fetch",
    "--quiet",
    "--no-tags",
    "origin",
    "+refs/heads/main:refs/remotes/origin/main",
  ]);
  if (result.status !== 0) throw new EvidenceUnknown("main is unavailable");
}

/** Adds a worktree of `gh-pages` at `site`, or nothing when the branch is absent. */
function legacyWorktree(checkout: string, site: string) {
  const listed = spawn("git", [
    "-C",
    checkout,
    "ls-remote",
    "--exit-code",
    "--heads",
    "origin",
    "gh-pages",
  ]);
  if (listed.status === 2) return false;
  if (listed.status !== 0)
    throw new Error(`could not read gh-pages (git ls-remote exited ${listed.status})`);
  for (const args of [
    ["fetch", "--quiet", "--depth=1", "origin", "refs/heads/gh-pages:refs/remotes/origin/gh-pages"],
    ["worktree", "add", "--quiet", "--detach", site, "refs/remotes/origin/gh-pages"],
  ]) {
    const result = spawn("git", ["-C", checkout, ...args]);
    if (result.status !== 0) throw new Error(`git ${args[0]} of gh-pages failed`);
  }
  return true;
}

/** Adds a worktree at `site` holding `pointer`'s files as a synthetic local commit. */
function generationWorktree(
  checkout: string,
  site: string,
  pointer: Pointer,
  evidence: PagesEvidence,
) {
  const scratch = mkdtempSync(path.join(os.tmpdir(), "pages-generation-"));
  try {
    const files = path.join(scratch, "site");
    materializeVerified(pointer, files, evidence);
    const commit = syntheticCommit(checkout, files, `Pages generation ${pointer.generation}`);
    const result = spawn("git", [
      "-C",
      checkout,
      "worktree",
      "add",
      "--quiet",
      "--detach",
      site,
      commit,
    ]);
    if (result.status !== 0) throw new Error("could not add the generation worktree");
    return commit;
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

/** Whether the unverified tip (or, when unreadable, possibly the tip) names a
 * generation made after the switch. Used only to decide whether a verification
 * failure under the branch source must stop the run. */
/** The `pages-state` tip's era, read like the maintained reader reads a
 * pointer: a complete schema parse plus the header and files digests. A
 * malformed or digest-mismatched tip is `unknown`, never a mirror. */
export function tipEra(git: PagesGit): "absent" | "mirror" | "workflow" | "unknown" {
  let tip: string | null;
  try {
    tip = git.tip();
  } catch {
    return "unknown";
  }
  if (!tip) return "absent";
  try {
    const pointer = parsePointer(git.history(tip, 1)[0]!.text);
    if (generationId(pointer.header) !== pointer.generation) return "unknown";
    if (filesDigest(pointer.header.components) !== pointer.header.files_sha256) return "unknown";
    return pointer.legacy_commit === null ? "workflow" : "mirror";
  } catch {
    return "unknown";
  }
}

/** S1: whether the completed producer run attempt that started this reconcile
 * did any work, so the reconcile is worth running. The jobs read is scoped to
 * that attempt: a re-run keeps the run ID, and a later all-skipped attempt must
 * not suppress the reconcile of an earlier one that did work (or the reverse).
 * An attempt whose every job was skipped (catalog publication after
 * pull-request CI) did none, and neither did one whose only other job is a
 * successful `due` gate that started nothing (a nightly preview that was not
 * yet due, #9713). An unreadable answer, or more jobs than one page
 * holds, counts as work: the reconcile runs. An older workflow revision (a
 * queued or re-run reconcile from before the attempt was passed) calls
 * without `--attempt`; it cannot be told which attempt it follows, so it
 * reconciles without a read. */
export async function producerRunDidWork(
  run: string,
  attempt: string | undefined,
  read: (pathname: string) => Promise<Record<string, unknown> | null> = apiJson,
) {
  if (!/^[1-9]\d*$/u.test(run)) throw new Error("--run must be a workflow run ID");
  if (attempt === undefined) return true;
  if (!/^[1-9]\d*$/u.test(attempt)) throw new Error("--attempt must be a run attempt number");
  let value: Record<string, unknown> | null;
  try {
    value = await read(
      `/repos/${repository}/actions/runs/${run}/attempts/${attempt}/jobs?per_page=100`,
    );
  } catch (error) {
    if (error instanceof PagesStateError) throw error;
    return true;
  }
  const jobs = value && Array.isArray(value.jobs) ? value.jobs : null;
  const total = value?.total_count;
  if (!jobs || typeof total !== "number" || total > jobs.length) return true;
  return jobs.some(
    (job) =>
      !isRecord(job) ||
      (job.conclusion !== "skipped" && !(job.name === "due" && job.conclusion === "success")),
  );
}

/** Whether a publication whose selected source predates the Pages helpers may
 * push `gh-pages` as before: the Pages API itself reports the branch source,
 * and the tip is absent or a complete pre-switch mirror. An unreadable API
 * refuses. Unlike `mode`, this gate never infers the branch source from a
 * mirror-era tip: that tip persists right after the source switch, until the
 * first workflow-era update, so only a positive read is authoritative (an API
 * outage holds a helperless publication; the next run retries). Checked by
 * the workflow revision's own controller before every push attempt. */
export async function legacyGate(
  git: PagesGit,
  read: () => Promise<"legacy" | "workflow"> = pagesBuildType,
  delays: readonly number[] = [0, 5_000, 20_000],
) {
  // `mode` refuses to fall back over a workflow-era tip (it throws); here that
  // is simply an unreadable source, which the era check below refuses.
  const source = await liveModeResult(git, read, delays).catch(() => null);
  const build = source?.api === "ok" ? source.mode : "unreadable";
  const era = tipEra(git);
  const allowed = build === "legacy" && (era === "absent" || era === "mirror");
  return { allowed, build, era };
}

function rawTipWorkflowEra(git: PagesGit) {
  try {
    const tip = git.tip();
    if (!tip) return false;
    return parsePointer(git.history(tip, 1)[0]!.text).legacy_commit === null;
  } catch {
    return true;
  }
}

/** `legacy` sites must be built on a workflow-era generation after a flip-back. */
function workflowEra(state: State | null) {
  const link = state ? (state.walk.status === "unknown" ? state.walk.verified : state.base) : null;
  return link !== null && link !== undefined && link.pointer.legacy_commit === null;
}

/** The live Pages source, read with retries (F1). When the Pages API stays
 * unreadable, a `pages-state` tip that is not workflow-era (or absent) means
 * the branch source still serves, so the run continues in legacy mode; a
 * workflow-era tip stops the run. */
export async function liveModeResult(
  git: PagesGit,
  read: () => Promise<"legacy" | "workflow"> = pagesBuildType,
  delays: readonly number[] = [0, 5_000, 20_000],
): Promise<{ mode: "legacy" | "workflow"; api: "ok" | "fallback"; reason: string }> {
  let last: unknown;
  for (const delay of delays) {
    if (delay) await new Promise((resolve) => setTimeout(resolve, delay));
    try {
      return { mode: await read(), api: "ok", reason: "" };
    } catch (error) {
      last = error;
    }
  }
  if (!rawTipWorkflowEra(git))
    return { mode: "legacy", api: "fallback", reason: errorMessage(last) };
  throw last;
}

export async function liveMode(
  git: PagesGit,
  read: () => Promise<"legacy" | "workflow"> = pagesBuildType,
  delays: readonly number[] = [0, 5_000, 20_000],
): Promise<"legacy" | "workflow"> {
  const result = await liveModeResult(git, read, delays);
  if (result.api === "fallback") annotateFallback(result.reason);
  return result.mode;
}

/** A visible annotation on stdout and in the step summary: producers capture
 * the `mode` command's stdout through `tee`, so it reaches the log as well. */
function annotateFallback(reason: string) {
  summary(
    `::warning title=Pages API fallback::the Pages source was unreadable (${reason}); pages-state is not workflow-era, so the branch source is assumed`,
  );
}

export type LegacyRelation = "equal" | "lagging" | "ahead" | "diverged";

/** How the `gh-pages` tree relates to a workflow-era tip after a flip-back (S1).
 * `chain` is newest first, the tip first. `synced` lists generations that
 * recent `gh-pages` commits were synced from. Only `lagging` may be synced:
 * `ahead` means a legacy publication followed a sync of this tip and its
 * mirror has not landed yet; `diverged` stops the run. */
export function legacyRelation(
  current: Record<Component, string>,
  chain: readonly Pointer[],
  synced: readonly string[],
): LegacyRelation {
  const tip = chain[0];
  if (!tip) return "diverged";
  const matches = (pointer: Pointer) =>
    (["catalog", "updates", "site"] as const).every(
      (component) => current[component] === pointer.header.components[component].inventory_sha256,
    );
  if (matches(tip)) return "equal";
  if (synced.includes(tip.generation)) return "ahead";
  if (chain.slice(1).some(matches)) return "lagging";
  return "diverged";
}

const syncSubject = /^Sync the served site from generation ([0-9a-f]{64})$/mu;

/** Generations that the newest 100 `gh-pages` commits were synced from. */
async function ghPagesSyncs() {
  const commits = await apiJson(`/repos/${repository}/commits?sha=gh-pages&per_page=100`);
  if (!Array.isArray(commits)) throw new EvidenceUnknown("gh-pages history is unreadable");
  return (commits as unknown[]).flatMap((entry) => {
    const message =
      isRecord(entry) && isRecord(entry.commit) && typeof entry.commit.message === "string"
        ? entry.commit.message
        : "";
    const match = syncSubject.exec(message);
    return match ? [match[1]!] : [];
  });
}

function siteInventories(site: string): Record<Component, string> {
  const parts = splitComponents(listSite(site));
  return {
    catalog: inventoryDigest(parts.catalog),
    updates: inventoryDigest(parts.updates),
    site: inventoryDigest(parts.site),
  };
}

/** Pointer commits a flip-back looks back through for the generation `gh-pages`
 * equals (PH-20). A late flip-back raises it with `--chain-window`. */
export const chainWindow = 4096;

function chainPointers(git: PagesGit, tip: string, limit = chainWindow) {
  return git.history(tip, limit).flatMap((entry) => {
    try {
      return [parsePointer(entry.text)];
    } catch {
      return [];
    }
  });
}

async function main(argv: string[]) {
  const { values, positionals } = parseArgs({
    args: argv,
    allowPositionals: true,
    options: {
      site: { type: "string" },
      out: { type: "string" },
      mode: { type: "string" },
      component: { type: "string" },
      staged: { type: "string" },
      "artifact-id": { type: "string" },
      "artifact-name": { type: "string" },
      "artifact-digest": { type: "string" },
      "restore-pin": { type: "string" },
      commit: { type: "string" },
      generation: { type: "string" },
      timeout: { type: "string" },
      "contended-ok": { type: "boolean" },
      "chain-window": { type: "string" },
      base: { type: "string" },
      rehearse: { type: "boolean" },
      run: { type: "string" },
      attempt: { type: "string" },
    },
  });
  const checkout = path.resolve(".");
  const git = gitPort(checkout);
  const command = positionals[0];
  // A late flip-back past `chainWindow` pointer commits needs a reviewed,
  // explicit window (PH-20); it is bounded by `walkBound`.
  const chainWindowOption = () => {
    if (values["chain-window"] === undefined) return chainWindow;
    const value = Number(values["chain-window"]);
    if (!Number.isSafeInteger(value) || value < 1 || value > walkBound)
      throw new Error(`--chain-window must be an integer from 1 to ${walkBound}`);
    summary(
      `::notice title=Pages chain window::flip-back relation read ${value} pointer commits (reviewed override).`,
    );
    return value;
  };
  if (command === "legacy-gate") {
    const gate = await legacyGate(git);
    output({ allowed: gate.allowed, build: gate.build, era: gate.era, base: values.base ?? "" });
    if (!gate.allowed)
      throw new PagesStateError(
        "PAGES_LEGACY_GATE",
        `the selected source predates the Pages helpers, and the Pages source is ${gate.build} with a ${gate.era} pages-state tip; wait for a CI-green main commit that has them`,
      );
    summary(
      `Pages legacy gate: branch source, ${gate.era} pages-state tip${values.base ? `, fetched gh-pages head ${values.base}` : ""}. Pages parity: unavailable (the selected source predates the Pages helpers).`,
    );
    return;
  }
  if (command === "producer-run") {
    const relevant = await producerRunDidWork(values.run ?? "", values.attempt);
    output({ relevant });
    const attempt =
      values.attempt === undefined
        ? " (attempt not given: reconciled)"
        : ` attempt ${values.attempt}`;
    summary(
      relevant
        ? `Reconcile after producer run ${values.run}${attempt}.`
        : `Reconcile skipped: producer run ${values.run}${attempt} skipped every job.`,
    );
    return;
  }
  if (command === "mode") {
    const result = await liveModeResult(git);
    if (result.api === "fallback") annotateFallback(result.reason);
    output({ mode: result.mode, api: result.api });
    return;
  }
  const mode = (values.mode ?? (await liveMode(git))) as "legacy" | "workflow" | undefined;
  if (mode !== "legacy" && mode !== "workflow")
    throw new Error("--mode must be legacy or workflow");
  ensureMainHistory(checkout);
  const read = () => readState(git, { skipListAt: "refs/remotes/origin/main" });
  const ref = (): ArtifactRef | null => {
    const id = Number(values["artifact-id"]);
    if (!values["artifact-id"]) return null;
    const digest = (values["artifact-digest"] ?? "").replace(/^sha256:/u, "");
    return requireArtifactRef({
      run_id: runIdentity().producer_run,
      artifact_id: id,
      name: values["artifact-name"],
      digest: `sha256:${digest}`,
    });
  };
  switch (command) {
    case "verify": {
      const state = await read();
      if (!state) return output({ status: "absent" });
      output({
        status: state.walk.status,
        tip: state.tip,
        generation: state.base?.pointer.generation ?? "",
        walk: state.walk.length,
      });
      if (state.walk.status === "unknown")
        throw new PagesStateError("POINTER_EVIDENCE_MISSING", state.walk.reason);
      if (state.walk.status === "repair")
        throw new PagesStateError("POINTER_REPAIR_NEEDED", state.walk.reasons.join("; "));
      return;
    }
    case "checkout": {
      // The prior site for a producer: `gh-pages` before the switch, the
      // verified generation after it, and after a flip-back the generation only
      // while `gh-pages` lags it (S1).
      const site = values.site ?? "site";
      if (mode === "legacy" && !rawTipWorkflowEra(git)) {
        const present = legacyWorktree(checkout, site);
        return output({ mode, source: present ? "gh-pages" : "none", sync: false });
      }
      const state = await read();
      if (mode === "legacy" && !workflowEra(state)) {
        const present = legacyWorktree(checkout, site);
        return output({ mode, source: present ? "gh-pages" : "none", sync: false });
      }
      if (!state?.base)
        throw new PagesStateError(
          "POINTER_EVIDENCE_MISSING",
          state?.walk.status === "unknown" ? state.walk.reason : "no verified generation",
        );
      if (mode === "legacy") {
        const present = legacyWorktree(checkout, site);
        const relation = present
          ? legacyRelation(
              siteInventories(site),
              chainPointers(git, state.base.commit, chainWindowOption()),
              await ghPagesSyncs(),
            )
          : "lagging";
        if (relation === "diverged")
          throw new PagesStateError(
            "PAGES_GH_PAGES_DIVERGED",
            "gh-pages matches neither the verified tip, an older generation, nor a sync of the tip",
          );
        if (relation !== "lagging")
          return output({ mode, source: "gh-pages", sync: false, relation });
        if (present) {
          const removed = spawn("git", ["-C", checkout, "worktree", "remove", "--force", site]);
          if (removed.status !== 0) throw new Error("could not replace the gh-pages worktree");
        }
      }
      generationWorktree(checkout, site, state.base.pointer, state.evidence);
      return output({
        mode,
        source: "generation",
        sync: mode === "legacy",
        generation: state.base.pointer.generation,
        pointer: state.base.commit,
      });
    }
    case "sync-legacy":
      return output(
        await syncLegacy(git, values.site ?? "site", read, ghPagesSyncs, chainWindowOption()),
      );
    case "stage": {
      const component = values.component as ProducerComponent;
      if (!values.site || !values.out || !producerComponents.includes(component))
        throw new Error("stage requires --site, --out and --component catalog|updates");
      let state: State | null = null;
      try {
        state = await read();
      } catch (error) {
        if (mode === "workflow") throw error;
        // B2: a deferred mirror is red (after the publication, never blocking
        // it); recovery is a reconcile dispatched with a larger
        // evidence_budget, whose dry run checkpoints the verified tip.
        const deferred =
          error instanceof PagesStateError && error.code === "POINTER_EVIDENCE_DEFERRED";
        const status = deferred ? "deferred" : "unavailable";
        const staged = { parity: { status, detail: errorMessage(error) } };
        writeFileSync(values.staged ?? `${values.out}.json`, JSON.stringify(staged));
        summary(
          deferred
            ? `::error title=Pages parity deferred::${errorMessage(error)}. Recovery: dispatch pages-deploy.yml with evidence_budget (RELEASING, API budget).`
            : `::warning::Pages parity unavailable: ${errorMessage(error)}`,
        );
        return output({ upload: false, parity: status });
      }
      let legacyCommit: string | null = null;
      let legacyParent: string | null = null;
      if (mode === "legacy") {
        legacyCommit = spawn("git", ["-C", values.site, "rev-parse", "HEAD"]).stdout.trim();
        legacyParent =
          spawn("git", ["-C", values.site, "rev-parse", "HEAD^"]).stdout.trim() || null;
      }
      const staged = planStage({
        mode,
        component,
        site: values.site,
        state,
        git,
        run: runIdentity(),
        legacyCommit,
        legacyParent,
        restorePin: values["restore-pin"] ?? null,
        out: values.out,
        rehearse: values.rehearse ?? false,
        rehearseFrom: values.generation ?? null,
      });
      writeFileSync(values.staged ?? `${values.out}.json`, `${JSON.stringify(staged, null, 2)}\n`);
      if (staged.rehearsal_raced) {
        summary(
          `::warning title=Pages rehearsal raced::Rehearsal: raced. ${staged.rehearsal_raced}; this rehearsal does not count toward the switch gate.`,
        );
        return output({ upload: false, rehearsal: "raced" });
      }
      const parity = staged.parity;
      if (parity.status === "failed") summary(`::error title=Pages parity::${parity.detail}`);
      else if (parity.status !== "workflow")
        summary(`Pages parity: ${parity.status}. ${parity.detail}`);
      return output({
        upload: staged.staged.length > 0,
        parity: parity.status,
        components: staged.staged.join(" "),
        artifact: `pages-${staged.staged.join("-") || "none"}-${process.env.GITHUB_RUN_ID}-${process.env.GITHUB_RUN_ATTEMPT ?? "1"}-${Date.now().toString(36)}`,
      });
    }
    case "advance": {
      if (!values.staged) throw new Error("advance requires --staged");
      const staged = JSON.parse(readFileSync(values.staged, "utf8")) as StagedFile;
      if (!staged.schema_version || !staged.staged?.length) return output({ result: "none" });
      const result = await advanceOrReport(
        git,
        staged,
        ref(),
        read,
        values["contended-ok"] ?? false,
      );
      if (result.result === "contended") {
        summary(`pages-state moved within ${staged.component}; re-staging on the new tip.`);
        return output({ result: "contended", contended: true });
      }
      if (result.result === "repaired")
        summary(
          "::warning title=Pages pointer repaired::pages-state carried a known-bad suffix; this run repaired it.",
        );
      summary(`pages-state ${result.result}: generation ${result.generation} at ${result.commit}`);
      return output({
        result: result.result,
        generation: result.generation,
        pointer: result.commit,
        repaired: result.result === "repaired",
      });
    }
    case "deploy-plan": {
      // Workflow mode: the verified tip to deploy. Legacy mode: a dry run of the
      // same materialization, compared file for file with `gh-pages`.
      const out = values.out;
      if (!out) throw new Error("deploy-plan requires --out");
      let state = await read();
      if (!state) return output({ deploy: false, dryrun: false, status: "absent" });
      let repaired = false;
      if (state.walk.status === "repair") {
        repairPointer(git, state);
        repaired = true;
        state = (await read())!;
      }
      if (!state.base)
        throw new PagesStateError(
          "POINTER_EVIDENCE_MISSING",
          state.walk.status === "unknown" ? state.walk.reason : "unverified",
        );
      const pointer = state.base.pointer;
      rmSync(out, { recursive: true, force: true });
      try {
        materializeVerified(pointer, out, state.evidence);
      } catch (error) {
        if (!(error instanceof KnownFailure)) throw error;
        // The tip's files differ from its header: a known failure, repaired next.
        const bad = await readState(git, {
          skipListAt: "refs/remotes/origin/main",
          knownBad: new Set([state.tip]),
        });
        if (bad?.walk.status === "repair") repairPointer(git, bad);
        throw new PagesStateError(
          "POINTER_REPAIRED",
          `the tip's files differ from its header: ${error.message}`,
        );
      }
      const bounds = writeMarkers(pointer, out);
      summary(
        `Pages generation ${pointer.generation}: ${bounds.files} files, ${bounds.bytes} bytes (bounds ${completeSiteFiles} files, ${completeSiteBytes} bytes, ${maximumSiteBytes} bytes); walk ${state.walk.length} commits.`,
      );
      if (bounds.warning) summary(`::warning title=Pages bound::${bounds.warning}`);
      if (bounds.bytes > 0.7 * maximumSiteBytes)
        summary(`::warning title=Pages bound::the site uses over 70% of ${maximumSiteBytes} bytes`);
      const served = state.evidence.servedGeneration();
      if (mode === "legacy") {
        const scratch = mkdtempSync(path.join(os.tmpdir(), "pages-legacy-"));
        const present = legacyWorktree(checkout, path.join(scratch, "site"));
        const head = present
          ? spawn("git", ["-C", path.join(scratch, "site"), "rev-parse", "HEAD"]).stdout.trim()
          : "";
        const legacy = present ? splitComponents(listSite(path.join(scratch, "site"))) : null;
        const equal =
          legacy !== null &&
          (["catalog", "updates", "site"] as const).every(
            (c) => inventoryDigest(legacy[c]) === pointer.header.components[c].inventory_sha256,
          );
        const current = pointer.legacy_commit !== null && pointer.legacy_commit === head;
        if (current && !equal)
          throw new PagesStateError(
            "PAGES_PARITY",
            `generation ${pointer.generation} differs from gh-pages ${head}`,
          );
        summary(
          `Dry run: generation ${pointer.generation} ${equal ? "equals" : "trails"} gh-pages ${head}.`,
        );
        // B2: the verified tip is checkpointed even while it trails gh-pages
        // (mirrors deferred or failed), so walks stay short and producers can
        // mirror again without a code change. `dryrun` (equal) stays the gate.
        return output({
          deploy: false,
          dryrun: equal,
          checkpoint: true,
          generation: pointer.generation,
          pointer: state.base.commit,
          repaired,
        });
      }
      return output({
        deploy: served !== pointer.generation,
        dryrun: false,
        generation: pointer.generation,
        pointer: state.base.commit,
        served: served ?? "",
        repaired,
      });
    }
    case "readback": {
      // The served marker names the deployed generation or a newer one whose
      // chain contains it.
      // `--generation tip`: a dependent whose own attempt advanced nothing
      // waits for the pages-state tip it read (served or contained).
      let generation = values.generation ?? "";
      if (generation === "tip") {
        const tip = git.tip();
        if (!tip) throw new PagesStateError("PAGES_READBACK", "pages-state has no tip");
        generation = parsePointer(git.history(tip, 1)[0]!.text).generation;
      }
      if (!/^[0-9a-f]{64}$/u.test(generation))
        throw new Error("readback requires --generation <64 hex> or tip");
      const deadline = Date.now() + Number(values.timeout ?? "900") * 1000;
      while (Date.now() < deadline) {
        const served = await servedGeneration();
        const tip = git.tip();
        if (
          served &&
          tip &&
          (served === generation || chainContains(git, tip, served, generation))
        ) {
          summary(
            `Pages serves generation ${served}${served === generation ? "" : `, which contains ${generation}`}.`,
          );
          return output({ served });
        }
        await new Promise((resolve) => setTimeout(resolve, 20_000));
      }
      throw new PagesStateError(
        "PAGES_READBACK",
        `Pages did not serve generation ${generation} in time`,
      );
    }
    case "checkpoint": {
      const receipt = ref();
      if (!values.commit || !receipt)
        throw new Error("checkpoint requires --commit and the receipt artifact");
      const pushed = await recordCheckpoint(git, values.commit, receipt, read);
      return output({ checkpoint: pushed ?? "unchanged" });
    }
    case "genesis": {
      // Legacy only, dispatched once by the lead: mirror `gh-pages` as the root.
      if (mode !== "legacy")
        throw new PagesStateError("PAGES_GENESIS", "genesis is created only before the switch");
      if (git.tip()) throw new PagesStateError("PAGES_GENESIS", "pages-state already exists");
      const site = values.site ?? "site";
      if (!values.out) throw new Error("genesis requires --out");
      if (values["artifact-id"]) {
        const staged = JSON.parse(
          readFileSync(values.staged ?? `${values.out}.json`, "utf8"),
        ) as StagedFile;
        const pointer = composeNext(null, {
          kind: "genesis",
          component: null,
          facts: staged.facts,
          artifact: ref(),
          legacy_commit: staged.legacy_commit,
        });
        const commit = pushPointer(
          git,
          null,
          pointer,
          `Genesis: mirror gh-pages ${staged.legacy_commit}`,
        );
        if (!commit)
          throw new PagesStateError("PAGES_GENESIS", "pages-state appeared during genesis");
        return output({ generation: pointer.generation, pointer: commit });
      }
      if (!legacyWorktree(checkout, site))
        throw new PagesStateError("PAGES_GENESIS", "gh-pages is absent");
      const { bytes } = checkBounds(listSite(site));
      if (bytes > mirrorBudgetBytes)
        throw new PagesStateError(
          "PAGES_GENESIS",
          `gh-pages is ${bytes} bytes, over the ${mirrorBudgetBytes}-byte mirror budget; create genesis after the body window is active`,
        );
      const parts = writeComponents(site, producerComponents, values.out);
      const run = runIdentity();
      const staged: StagedFile = {
        schema_version: 1,
        mode: "legacy",
        component: "catalog",
        staged: [...producerComponents],
        facts: {
          catalog: componentFacts(site, "catalog", parts.catalog, run),
          updates: componentFacts(site, "updates", parts.updates, run),
        },
        inventories: {
          catalog: inventoryDigest(parts.catalog),
          updates: inventoryDigest(parts.updates),
          site: inventoryDigest(parts.site),
        },
        base_commit: null,
        base_generation: null,
        legacy_commit: spawn("git", ["-C", site, "rev-parse", "HEAD"]).stdout.trim(),
        restore_pin: null,
        prior_inventory: null,
        parity: { status: "clean", detail: "genesis" },
      };
      if (staged.inventories.site !== inventoryDigest(siteInventory()))
        throw new PagesStateError("PAGES_SITE_FILES", "gh-pages site files differ");
      writeFileSync(values.staged ?? `${values.out}.json`, JSON.stringify(staged, null, 2));
      return output({ upload: true, artifact: `pages-genesis-${run.producer_run}` });
    }
    case "refresh-plan": {
      // Components whose artifact is older than the refresh age (design 4.7).
      const state = await read();
      if (!state?.base || state.walk.status !== "verified") return output({ refresh: "" });
      const pointer = state.base.pointer;
      const old = producerComponents.filter((component) => {
        const artifact = state.evidence.artifact(pointer.artifacts[component].artifact_id);
        return (
          artifact && Date.now() - Date.parse(artifact.created_at) > refreshAfterDays * 86_400_000
        );
      });
      if (!old.length || !values.out) return output({ refresh: "" });
      const files = path.join(os.tmpdir(), `pages-refresh-${pointer.generation}`);
      rmSync(files, { recursive: true, force: true });
      materializeVerified(pointer, files, state.evidence);
      writeComponents(files, old, values.out);
      return output({
        refresh: old.join(" "),
        artifact: `pages-refresh-${old.join("-")}-${process.env.GITHUB_RUN_ID}`,
      });
    }
    case "refresh": {
      const artifact = ref();
      const components = (values.component ?? "").split(" ").filter(Boolean) as ProducerComponent[];
      if (!artifact || !components.every((c) => producerComponents.includes(c)))
        throw new Error("refresh requires the artifact and components");
      for (let attempt = 1; attempt <= 6; attempt++) {
        const state = await read();
        if (!state?.base || state.walk.status !== "verified")
          throw new PagesStateError("POINTER_EVIDENCE_MISSING", "refresh needs a verified tip");
        const record = composeRecord(state.base.pointer, "refresh", {
          artifacts: Object.fromEntries(components.map((c) => [c, artifact])),
        });
        const pushed = pushPointer(
          git,
          state.tip,
          record,
          `Refresh ${components.join(", ")} for generation ${record.generation}`,
        );
        if (pushed) return output({ refreshed: pushed });
      }
      throw new PagesStateError("PAGES_STATE_CONTENDED", "could not record the refresh");
    }
    case "pin-sync": {
      // Chosen generation pins and a weekly rolling pin of the verified tip
      // become `pages-pin-<16 hex>` prereleases (design 4.7, 5.6).
      const state = await read();
      if (!state?.base || state.walk.status !== "verified") return output({ pinned: "" });
      const pins = readPublicationPins("release/catalog-publication-pins.json");
      const releases = await pinReleases();
      const has = (generation: string) =>
        releases.some((r) => r.tag_name === pinTag(generation) && !r.draft);
      const chain = git.history(state.tip, walkBound).flatMap((entry) => {
        try {
          return [parsePointer(entry.text)];
        } catch {
          return [];
        }
      });
      const wanted: { generation: string; marker: string; note: string }[] = [];
      for (const pin of pins)
        if (pin.generation && !has(pin.generation))
          wanted.push({
            generation: pin.generation,
            marker: chosenMarker,
            note: `Chosen pin ${pin.name}: ${pin.reason}`,
          });
      const rolling = releases
        .filter((r) => (r.body ?? "").startsWith(rollingMarker) && !r.draft)
        .sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at));
      const tip = state.base.pointer.generation;
      const newest = rolling[0];
      if (
        !has(tip) &&
        (!newest || Date.now() - Date.parse(newest.created_at) > rollingPinDays * 86_400_000)
      )
        wanted.push({
          generation: tip,
          marker: rollingMarker,
          note: "Weekly rolling pin of the verified pages-state tip.",
        });
      const created: string[] = [];
      for (const pin of wanted) {
        const pointer = chain.find((p) => p.generation === pin.generation);
        if (!pointer) {
          summary(
            `::warning::Generation ${pin.generation} is not on the pages-state chain; its pin cannot be created.`,
          );
          continue;
        }
        const scratch = mkdtempSync(path.join(os.tmpdir(), "pages-pin-"));
        try {
          materializeVerified(pointer, path.join(scratch, "site"), state.evidence);
          writeMarkers(pointer, path.join(scratch, "site"));
          archiveGeneration(
            path.join(scratch, "site"),
            path.join(scratch, pinAsset(pin.generation)),
          );
          await publishPin(
            pin.generation,
            path.join(scratch, pinAsset(pin.generation)),
            pin.marker,
            pin.note,
          );
          created.push(pinTag(pin.generation));
        } catch (error) {
          // A budget deferral stays typed and fails the job (PH-19); a pin in
          // an unknown state fails it too, so a person checks the release.
          if (
            (error instanceof PagesStateError && error.code === "POINTER_EVIDENCE_DEFERRED") ||
            error instanceof PinUncertain
          )
            throw error;
          // A chosen pin older than its artifacts' 90 days cannot be created.
          summary(`::warning::Pin for ${pin.generation} was not created: ${errorMessage(error)}`);
        } finally {
          rmSync(scratch, { recursive: true, force: true });
        }
      }
      // Keep the newest rolling pins; chosen pins are never deleted here.
      const chosen = new Set(
        pins.flatMap((pin) => (pin.generation ? [pinTag(pin.generation)] : [])),
      );
      const keep = created.some((tag) => tag === pinTag(tip)) ? rollingPins - 1 : rollingPins;
      for (const release of rolling.slice(keep)) {
        if (chosen.has(release.tag_name)) continue;
        await releaseApi("DELETE", `/repos/${repository}/releases/${release.id}`);
        await releaseApi("DELETE", `/repos/${repository}/git/refs/tags/${release.tag_name}`);
      }
      summary(
        `Pages pins: ${created.length ? `created ${created.join(", ")}` : "none created"}; ${rolling.length} rolling before this run.`,
      );
      return output({ pinned: created.join(" ") });
    }
    case "restore": {
      // Restore a pin-store entry merged to main: its listing bodies are copied
      // forward into the verified tip's worktree; stage/advance follow.
      const site = values.site ?? "site";
      const name = values["restore-pin"];
      const pin = readPublicationPins("release/catalog-publication-pins.json").find(
        (p) => p.name === name,
      );
      if (!pin)
        throw new PagesStateError(
          "PAGES_RESTORE",
          `${String(name)} is not in the pin store on main`,
        );
      let generationSite: string | undefined;
      if (pin.generation) {
        const scratch = mkdtempSync(path.join(os.tmpdir(), "pages-restore-"));
        const archive = path.join(scratch, pinAsset(pin.generation));
        const fetched = spawn("curl", [
          "-fsSL",
          "--max-time",
          "600",
          "-o",
          archive,
          `https://github.com/${repository}/releases/download/${pinTag(pin.generation)}/${pinAsset(pin.generation)}`,
        ]);
        if (fetched.status !== 0)
          throw new EvidenceUnknown(`pin release ${pinTag(pin.generation)} is unavailable`);
        generationSite = path.join(scratch, "site");
        verifyPinArchive(archive, pin.generation, generationSite);
      }
      const added = restoreBodies(site, pinnedBodies(checkout, pin, generationSite));
      summary(
        `Restore ${pin.name}: ${added.length ? added.join(", ") : "every pinned body is already served"}.`,
      );
      return output({ restored: added.length });
    }
    case "rehearse-verify": {
      if (!values.staged) throw new Error("rehearse-verify requires --staged");
      const staged = JSON.parse(readFileSync(values.staged, "utf8")) as StagedFile;
      const result = verifyRehearsal(git, staged, ref(), artifactStore());
      summary(
        `Rehearsal: clean. The uploaded ${staged.component} artifact round-tripped through the Actions API and verified against generation ${result.base} (the generation it was composed from).`,
      );
      return output({ rehearsal: "clean", generation: result.base });
    }
    default:
      throw new Error(`unknown pages-site command ${String(command)}`);
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    await main(process.argv.slice(2));
  } catch (error) {
    console.log(`::error title=Pages publication::${errorMessage(error).replace(/\r?\n/gu, " ")}`);
    process.exitCode = 1;
  } finally {
    // F2: what this step spent of the job's GitHub API budget (PH-19).
    if (jobBudget?.local)
      summary(
        `Pages API calls: ${jobBudget.local} in this step, ${jobBudget.spent} of ${jobBudget.limit} in this job.`,
      );
  }
}
