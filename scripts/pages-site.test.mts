// Offline tests for Pages generations and the `pages-state` pointer (#1422;
// design docs/design/PUBLICATION-HOSTING.md section 10). A local bare remote
// stands in for GitHub; artifacts, runs and the served marker are fakes.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  cpSync,
  existsSync,
  linkSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { parse } from "yaml";
import {
  type ArtifactEvidence,
  type ArtifactRef,
  type ArtifactStore,
  type PagesEvidence,
  type Pointer,
  type ProducerComponent,
  type RunEvidence,
  type State,
  advance,
  advanceOrReport,
  ApiBudget,
  chainContains,
  collectEvidence,
  chainWindow,
  checkBounds,
  composeNext,
  composeRecord,
  EvidenceUnknown,
  evidenceBudget,
  generationId,
  gitPort,
  completeSiteBytes,
  inventoryDigest,
  listSite,
  materialize,
  maximumEvidenceBudget,
  materializeVerified,
  parsePointer,
  parseSkipList,
  planStage,
  pointerText,
  producerEvidenceBudget,
  producerWorkflows,
  pushPointer,
  readState,
  recordCheckpoint,
  repairPointer,
  servedStore,
  siteFiles,
  splitComponents,
  syncLegacy,
  syntheticCommit,
  verifyRehearsal,
  walkBound,
  writeMarkers,
} from "./pages-site.mts";

// Tests never use the developer's global Git configuration (signing, negotiation).
process.env.GIT_CONFIG_GLOBAL = "/dev/null";
process.env.GIT_CONFIG_NOSYSTEM = "1";

const git = (cwd: string, ...args: string[]) =>
  execFileSync("git", ["-C", cwd, ...args], {
    encoding: "utf8",
    env: {
      ...process.env,
      GIT_AUTHOR_NAME: "t",
      GIT_AUTHOR_EMAIL: "t@t",
      GIT_COMMITTER_NAME: "t",
      GIT_COMMITTER_EMAIL: "t@t",
    },
  }).trim();

const readJson = <T,>(file: string) => JSON.parse(readFileSync(file, "utf8")) as T;

function write(root: string, file: string, content: string | Buffer) {
  mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
  writeFileSync(path.join(root, file), content);
}

/** A realistic site: signed metadata chain, content-addressed listing bodies
 * (window modes), browse pages, history ledger and update feeds. */
function catalogTree(
  root: string,
  version: number,
  options: { mode?: "all" | "ledger" | "window"; bodies?: number } = {},
) {
  const mode = options.mode ?? "all";
  const catalog = path.join(root, "catalog");
  rmSync(catalog, { recursive: true, force: true });
  for (let v = 1; v <= version; v++) {
    write(
      catalog,
      `metadata/${v}.official-definitions.json`,
      JSON.stringify({ signed: { version: v } }),
    );
    write(
      catalog,
      `metadata/${v}.official-policy.json`,
      JSON.stringify({ signed: { version: v } }),
    );
    write(
      catalog,
      `metadata/${v}.snapshot.json`,
      JSON.stringify({
        signed: {
          version: v,
          meta: {
            "official-definitions.json": { version: v },
            "official-policy.json": { version: v },
          },
        },
      }),
    );
  }
  write(catalog, "metadata/1.root.json", JSON.stringify({ signed: { version: 1 } }));
  write(catalog, "metadata/1.targets.json", JSON.stringify({ signed: { version: 1 } }));
  write(
    catalog,
    "metadata/timestamp.json",
    JSON.stringify({ signed: { version, meta: { "snapshot.json": { version } } } }),
  );
  const bodies = options.bodies ?? version;
  const first = mode === "window" ? Math.max(1, version - 1) : 1;
  for (let v = first; v <= bodies; v++) {
    const digest = String(v).padStart(64, "0");
    write(
      catalog,
      `targets/${digest}.policy/official/catalog.listings.compact.json`,
      `body ${v} `.repeat(200),
    );
  }
  if (mode !== "all")
    write(catalog, "history-ledger/listing-floors.json", JSON.stringify({ entries: bodies }));
  for (let game = 0; game < 40; game++)
    write(catalog, `browse/games/game-${game}/index.html`, `<h1>${game} at ${version}</h1>`);
  write(catalog, "browse/index.html", `<html>${version}</html>`);
  write(catalog, "browse/search-index.json", "[]");
}

function feeds(root: string, preview: string, withdrawn: string[] = [], beta?: string) {
  rmSync(path.join(root, "updates"), { recursive: true, force: true });
  write(root, "updates/preview/latest.json", JSON.stringify({ version: preview }));
  if (beta) write(root, "updates/beta/latest.json", JSON.stringify({ version: beta }));
  if (withdrawn.length) write(root, "updates/withdrawn.json", JSON.stringify(withdrawn));
}

function siteRoot(root: string) {
  for (const [name, bytes] of Object.entries(siteFiles)) write(root, name, bytes);
}

/** Remote with `main` and an empty `pages-state`, a checkout tracking it, and
 * fakes for artifacts, runs and the served site. */
function harness() {
  const base = mkdtempSync(path.join(os.tmpdir(), "pages-site-test-"));
  const remote = path.join(base, "remote.git");
  const checkout = path.join(base, "checkout");
  execFileSync("git", ["init", "--quiet", "--bare", "--initial-branch=main", remote]);
  execFileSync("git", ["init", "--quiet", "--initial-branch=main", checkout]);
  git(checkout, "remote", "add", "origin", remote);
  const mainCommits: string[] = [];
  const mainCommit = () => {
    write(
      checkout,
      "release/catalog-publication-pins.json",
      JSON.stringify({ schema_version: 1, pins: [{ name: "last-good" }] }),
    );
    write(checkout, "counter", String(mainCommits.length));
    git(checkout, "add", "-A");
    git(checkout, "commit", "--quiet", "-m", `main ${mainCommits.length}`);
    git(checkout, "push", "--quiet", "origin", "HEAD:refs/heads/main");
    git(checkout, "fetch", "--quiet", "origin", "+refs/heads/main:refs/remotes/origin/main");
    const sha = git(checkout, "rev-parse", "HEAD");
    mainCommits.push(sha);
    return sha;
  };
  const head = mainCommit();
  const port = gitPort(checkout);
  const artifacts = new Map<number, ArtifactEvidence & { files: string }>();
  const runs = new Map<number, RunEvidence>();
  const tags = new Map<string, string | null>([["main", null]]);
  let served: string | null = null;
  let build: "legacy" | "workflow" = "workflow";
  let nextArtifact = 1;
  let nextRun = 100;
  const evidence: PagesEvidence = {
    artifact: (id) => artifacts.get(id) ?? null,
    run: (id) => runs.get(id) ?? null,
    tagCommit: (tag) => (tags.has(tag) ? tags.get(tag)! : null),
    servedGeneration: () => served,
    buildType: () => build,
  };
  const store: ArtifactStore = {
    download(ref, directory) {
      const artifact = artifacts.get(ref.artifact_id);
      if (!artifact || artifact.expired) throw new EvidenceUnknown("missing");
      cpSync(artifact.files, directory, { recursive: true });
    },
  };
  /** Uploads `out` as an artifact of a fresh run of `workflow`. */
  const upload = (
    out: string,
    run: Partial<RunEvidence> & { id?: number } = {},
    name = "pages-x",
  ) => {
    const id = run.id ?? nextRun++;
    runs.set(id, {
      id,
      path: ".github/workflows/catalog-publish.yml",
      event: "schedule",
      head_branch: "main",
      head_sha: head,
      ...run,
    });
    const artifact = nextArtifact++;
    const files = path.join(base, `artifact-${artifact}`);
    // An empty `out` registers evidence only (never downloaded).
    if (out) cpSync(out, files, { recursive: true });
    const digest = `sha256:${String(artifact).padStart(64, "a")}`;
    artifacts.set(artifact, {
      id: artifact,
      name,
      digest,
      expired: false,
      created_at: new Date().toISOString(),
      run_id: id,
      files,
    });
    return {
      ref: { run_id: id, artifact_id: artifact, name, digest } satisfies ArtifactRef,
      run: id,
    };
  };
  const read = (knownBad?: ReadonlySet<string>) =>
    readState(port, { evidence: async () => evidence, knownBad });
  return {
    base,
    checkout,
    remote,
    port,
    evidence,
    store,
    artifacts,
    runs,
    tags,
    head,
    mainCommit,
    upload,
    read,
    setServed: (value: string | null) => (served = value),
    setBuild: (value: "legacy" | "workflow") => (build = value),
    runFor: (id: number) => ({ producer_run: id, source_commit: runs.get(id)?.head_sha ?? head }),
  };
}
type Harness = ReturnType<typeof harness>;

/** Creates genesis from `site` (both components) as a main run would. */
function genesis(h: Harness, site: string, legacyCommit = "1".repeat(40)) {
  const out = path.join(h.base, "genesis-out");
  const id = 50;
  const staged = planStage({
    mode: "legacy",
    component: "catalog",
    site,
    state: null,
    git: h.port,
    run: { producer_run: id, source_commit: h.head },
    legacyCommit,
    legacyParent: null,
    restorePin: null,
    out,
  });
  assert.equal(staged.parity.status, "unavailable");
  // Genesis stages every component.
  const parts = splitComponents(listSite(site));
  const all = path.join(h.base, "genesis-all");
  rmSync(all, { recursive: true, force: true });
  mkdirSync(all);
  cpSync(path.join(site, "catalog"), path.join(all, "catalog"), { recursive: true });
  cpSync(path.join(site, "updates"), path.join(all, "updates"), { recursive: true });
  writeFileSync(
    path.join(all, "pages-component.json"),
    JSON.stringify({
      schema_version: 1,
      components: { catalog: parts.catalog, updates: parts.updates },
    }),
  );
  const { ref } = h.upload(all, { id }, "pages-genesis-50");
  const facts = {
    catalog: {
      inventory_sha256: inventoryDigest(parts.catalog),
      producer_run: id,
      source_commit: h.head,
      metadata_versions: readVersions(site),
    },
    updates: {
      inventory_sha256: inventoryDigest(parts.updates),
      producer_run: id,
      source_commit: h.head,
      ...readUpdates(site),
    },
  };
  const pointer = composeNext(null, {
    kind: "genesis",
    component: null,
    facts,
    artifact: ref,
    legacy_commit: legacyCommit,
  });
  const commit = pushPointer(h.port, null, pointer, "genesis");
  assert.ok(commit);
  return { pointer, commit: commit };
}

function readVersions(site: string) {
  return staged(site).catalog;
}
function readUpdates(site: string) {
  const s = staged(site).updates;
  return { feed_versions: s.feed_versions, withdrawn: s.withdrawn };
}
function staged(site: string) {
  // Reuse the composer's fact readers through componentFacts in composeNext's inputs.
  const run = { producer_run: 1, source_commit: "0".repeat(40) };
  const parts = splitComponents(listSite(site));
  const catalog = (
    planFacts(site, "catalog", parts) as { metadata_versions: Record<string, number> }
  ).metadata_versions;
  const updates = planFacts(site, "updates", parts) as {
    feed_versions: Record<string, string>;
    withdrawn: string[];
  };
  void run;
  return { catalog, updates };
}
import { componentFacts } from "./pages-site.mts";
function planFacts(
  site: string,
  component: ProducerComponent,
  parts: ReturnType<typeof splitComponents>,
) {
  return componentFacts(site, component, parts[component], {
    producer_run: 1,
    source_commit: "0".repeat(40),
  });
}

/** One post-switch producer run: materialize the verified tip, change one
 * component, stage, upload and advance. */
async function produce(
  h: Harness,
  component: ProducerComponent,
  change: (site: string) => void,
  options: {
    run?: Partial<RunEvidence>;
    restorePin?: string;
    state?: State | null;
    beforeAdvance?: () => Promise<void>;
  } = {},
) {
  const state = options.state ?? (await h.read());
  assert.ok(state?.base, "a verified tip");
  const site = mkdtempSync(path.join(h.base, "site-"));
  materialize(state.base.pointer, h.store, site);
  change(site);
  const out = `${site}-out`;
  const id = options.run?.id ?? 1000 + Math.floor(Math.random() * 1e6);
  const run = { producer_run: id, source_commit: options.run?.head_sha ?? h.head };
  const plan = planStage({
    mode: "workflow",
    component,
    site,
    state,
    git: h.port,
    run,
    legacyCommit: null,
    legacyParent: null,
    restorePin: options.restorePin ?? null,
    out,
  });
  const { ref } = plan.staged.length
    ? h.upload(out, { ...options.run, id }, `pages-${component}-${id}`)
    : { ref: null };
  await options.beforeAdvance?.();
  return advance(h.port, plan, ref, () => h.read(), { sleep: async () => {} });
}

function startSite(h: Harness, mode: "all" | "ledger" | "window" = "window") {
  const site = path.join(h.base, "start");
  siteRoot(site);
  catalogTree(site, 3, { mode });
  feeds(site, "0.1.0-preview.15");
  return site;
}

/** Pushes `pointer` directly, as a writer with `contents: write` could. */
function forge(h: Harness, tip: string, pointer: Pointer) {
  const commit = pushPointer(h.port, tip, pointer, "forged");
  assert.ok(commit);
  return commit;
}

void test("composer: deterministic generations, refused links and paths, bounds", () => {
  const a = mkdtempSync(path.join(os.tmpdir(), "pages-a-"));
  const b = mkdtempSync(path.join(os.tmpdir(), "pages-b-"));
  for (const root of [a, b]) {
    siteRoot(root);
    catalogTree(root, 4);
    feeds(root, "0.1.0-preview.15");
  }
  assert.deepEqual(listSite(a), listSite(b));
  // Markers never enter the inventory they describe.
  writeFileSync(path.join(a, "site-generation.json"), "{}");
  assert.deepEqual(listSite(a), listSite(b));
  symlinkSync("README.md", path.join(a, "catalog", "link"));
  assert.throws(() => listSite(a), /PAGES_LINK_REFUSED/u);
  rmSync(path.join(a, "catalog", "link"));
  linkSync(path.join(a, "README.md"), path.join(a, "catalog", "hard"));
  assert.throws(() => listSite(a), /hard link/u);
  rmSync(path.join(a, "catalog", "hard"));
  write(a, "index.html", "x");
  assert.throws(() => listSite(a), /PAGES_PATH_UNOWNED/u);
  rmSync(path.join(a, "index.html"));
  assert.throws(() => checkBounds([["catalog/x", 900_000_001, "0".repeat(64)]]), /PAGES_BOUND/u);
  // The complete-site application bound warns; refusing it would stop publication
  // whenever the body window is off.
  assert.match(
    checkBounds([["catalog/x", completeSiteBytes + 1, "0".repeat(64)]]).warning ?? "",
    /complete-site application bound/u,
  );
  assert.equal(checkBounds([["catalog/x", 1, "0".repeat(64)]]).warning, null);
});

void test("T-PARITY: a realistic gh-pages tree mirrors through every body-window mode", async () => {
  const h = harness();
  const site = startSite(h, "all");
  // The realistic `gh-pages` repository: one commit per publication.
  const pages = path.join(h.base, "gh-pages");
  cpSync(site, pages, { recursive: true });
  git(pages, "init", "--quiet", "--initial-branch=gh-pages");
  git(pages, "add", "-A");
  git(pages, "commit", "--quiet", "-m", "start");
  const first = genesis(h, pages, git(pages, "rev-parse", "HEAD"));
  let previous = git(pages, "rev-parse", "HEAD");
  h.setBuild("legacy");
  let version = 3;
  for (const mode of ["all", "ledger", "window", "window"] as const) {
    version += 1;
    catalogTree(pages, version, { mode });
    git(pages, "add", "-A");
    git(pages, "commit", "--quiet", "-m", `Publish the official catalog (${mode})`);
    const commit = git(pages, "rev-parse", "HEAD");
    // `isAncestor` reads gh-pages history through the checkout.
    git(h.checkout, "fetch", "--quiet", pages, `+gh-pages:refs/remotes/origin/gh-pages`);
    const state = await h.read();
    const out = path.join(h.base, `out-${version}`);
    const run = h.upload(path.join(h.base, "start"), {}, "pages-unused").run;
    const plan = planStage({
      mode: "legacy",
      component: "catalog",
      site: pages,
      state,
      git: h.port,
      run: h.runFor(run),
      legacyCommit: commit,
      legacyParent: previous,
      restorePin: null,
      out,
    });
    assert.equal(plan.parity.status, "clean", `${mode}: ${plan.parity.detail}`);
    assert.deepEqual(plan.staged, ["catalog"]);
    const { ref } = h.upload(out, { id: run }, `pages-catalog-${run}`);
    const result = await advance(h.port, plan, ref, () => h.read(), { sleep: async () => {} });
    assert.equal(result.result, "advanced");
    // The materialized generation equals the pushed tree, file for file.
    const back = mkdtempSync(path.join(h.base, "back-"));
    materialize((result as { pointer: Pointer }).pointer, h.store, back);
    assert.deepEqual(listSite(back), listSite(pages));
    previous = commit;
  }
  // A feed commit in between, mirrored by the catalog producer, is raced, not failed.
  feeds(pages, "0.1.0-preview.16");
  git(pages, "commit", "--quiet", "-am", "Publish Portcove 0.1.0-preview.16");
  const feedCommit = git(pages, "rev-parse", "HEAD");
  catalogTree(pages, version + 1, { mode: "window" });
  git(pages, "add", "-A");
  git(pages, "commit", "--quiet", "-m", "Publish the official catalog");
  git(h.checkout, "fetch", "--quiet", pages, `+gh-pages:refs/remotes/origin/gh-pages`);
  const state = await h.read();
  const plan = planStage({
    mode: "legacy",
    component: "catalog",
    site: pages,
    state,
    git: h.port,
    run: h.runFor(h.upload(site).run),
    legacyCommit: git(pages, "rev-parse", "HEAD"),
    legacyParent: feedCommit,
    restorePin: null,
    out: path.join(h.base, "raced"),
  });
  assert.equal(plan.parity.status, "raced");
  assert.deepEqual(plan.staged, ["catalog", "updates"]);
  // A contiguous commit that changed another component is a loud parity failure.
  const contiguous = planStage({
    mode: "legacy",
    component: "catalog",
    site: pages,
    state,
    git: h.port,
    run: h.runFor(1),
    legacyCommit: git(pages, "rev-parse", "HEAD"),
    legacyParent: state!.base!.pointer.legacy_commit,
    restorePin: null,
    out: path.join(h.base, "failed"),
  });
  assert.equal(contiguous.parity.status, "failed");
  // A covered commit (already mirrored by a later generation) advances nothing.
  const covered = planStage({
    mode: "legacy",
    component: "catalog",
    site: pages,
    state,
    git: h.port,
    run: h.runFor(1),
    legacyCommit: first.pointer.legacy_commit!,
    legacyParent: null,
    restorePin: null,
    out: path.join(h.base, "covered"),
  });
  assert.equal(covered.parity.status, "covered");
  // Under `all` a site over the complete-site application bound is reported, not mirrored.
  write(pages, "catalog/targets/big.policy/official/x.json", Buffer.alloc(completeSiteBytes));
  const bound = planStage({
    mode: "legacy",
    component: "catalog",
    site: pages,
    state,
    git: h.port,
    run: h.runFor(1),
    legacyCommit: null,
    legacyParent: null,
    restorePin: null,
    out: path.join(h.base, "bound"),
  });
  assert.equal(bound.parity.status, "bound");
});

void test("T-CONCURRENT: producers race the compare-and-swap without losing a change", async () => {
  const h = harness();
  genesis(h, startSite(h));
  // The feed producer pushes while the catalog producer is between upload and push.
  let feedResult: Awaited<ReturnType<typeof produce>> | undefined;
  const catalog = await produce(h, "catalog", (site) => catalogTree(site, 4, { mode: "window" }), {
    beforeAdvance: async () => {
      feedResult = await produce(h, "updates", (site) => feeds(site, "0.1.0-preview.16"));
    },
  });
  assert.equal(feedResult!.result, "advanced");
  assert.equal(catalog.result, "advanced");
  const state = (await h.read())!;
  assert.equal(state.walk.status, "verified");
  const site = mkdtempSync(path.join(h.base, "final-"));
  materialize(state.base!.pointer, h.store, site);
  assert.equal(
    readJson<{ version: string }>(path.join(site, "updates/preview/latest.json")).version,
    "0.1.0-preview.16",
  );
  assert.equal(
    readJson<{ signed: { version: number } }>(path.join(site, "catalog/metadata/timestamp.json"))
      .signed.version,
    4,
  );
  // A same-component race is refused instead of overwriting the other change.
  const before = (await h.read())!;
  await assert.rejects(
    produce(h, "updates", (s) => feeds(s, "0.1.0-preview.17"), {
      state: before,
      beforeAdvance: async () => {
        await produce(h, "updates", (s) => feeds(s, "0.1.0-preview.18"));
      },
    }),
    /PAGES_STATE_CONTENDED/u,
  );
  // A producer may not change another component after the switch.
  await assert.rejects(
    produce(h, "catalog", (s) => feeds(s, "0.1.0-preview.19")),
    /PAGES_COMPONENT/u,
  );
  // The readback accepts a newer served generation that contains its own.
  const tip = h.port.tip()!;
  assert.ok(chainContains(h.port, tip, state.base!.pointer.generation, feedResult!.generation));
  assert.ok(!chainContains(h.port, tip, feedResult!.generation, state.base!.pointer.generation));
});

void test("T-INTERRUPT: a deploy lost after pages-state advanced heals; orphan artifacts are never used", async () => {
  const h = harness();
  const g = genesis(h, startSite(h));
  h.setServed(g.pointer.generation);
  const published = await produce(h, "catalog", (site) => catalogTree(site, 4, { mode: "window" }));
  // The deploy failed: the served marker still names genesis. The reconciler
  // plans the verified tip and the read-back accepts it once served.
  const state = (await h.read())!;
  assert.equal(state.base!.pointer.generation, published.generation);
  assert.notEqual(h.evidence.servedGeneration(), state.base!.pointer.generation);
  const out = mkdtempSync(path.join(h.base, "deploy-"));
  rmSync(out, { recursive: true });
  materializeVerified(state.base!.pointer, out, h.evidence, {
    artifacts: h.store,
    served: h.store,
  });
  writeMarkers(state.base!.pointer, out);
  assert.equal(
    readJson<{ generation: string }>(path.join(out, "site-generation.json")).generation,
    published.generation,
  );
  // An uploaded artifact whose pointer push never happened is never named.
  const orphan = h.upload(out);
  const after = (await h.read())!;
  assert.ok(
    !Object.values(after.base!.pointer.artifacts).some(
      (ref) => ref.artifact_id === orphan.ref.artifact_id,
    ),
  );
  // A checkpoint receipt from a main run advances the checkpoint.
  const receipt = h.upload(
    out,
    { path: ".github/workflows/pages-deploy.yml" },
    `pages-deployed-${after.tip}`,
  ).ref;
  const recorded = await recordCheckpoint(h.port, after.tip, receipt, () => h.read());
  assert.ok(recorded);
  assert.equal((await h.read())!.walk.checkpoint, after.tip);
  // Recording again is a no-op.
  assert.equal(await recordCheckpoint(h.port, after.tip, receipt, () => h.read()), null);
});

void test("T-POISON: forged pointers are refused, repaired automatically, and never deployed", async () => {
  const h = harness();
  const g = genesis(h, startSite(h));
  const one = await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  const two = await produce(h, "updates", (s) =>
    feeds(s, "0.1.0-preview.16", [], "0.1.0-preview.16"),
  );
  const verified = (await h.read())!;
  const v = verified.base!.pointer;
  const older = parsePointer(h.port.history(h.port.tip()!, 10)[1]!.text);
  const forgeries: [string, (tip: string) => Pointer][] = [
    ["older genuine generation", () => ({ ...older, kind: "advance" })],
    ["header digest mismatch", () => ({ ...v, generation: "f".repeat(64) })],
    ["second genesis", () => ({ ...v, kind: "genesis" })],
    [
      "lower catalog versions",
      () => {
        const site = mkdtempSync(path.join(h.base, "low-"));
        catalogTree(site, 2, { mode: "window" });
        const facts = planFacts(site, "catalog", splitComponents(listSite(site)));
        return composeNext(v, {
          kind: "advance",
          component: "catalog",
          facts: { catalog: { ...facts, producer_run: 9 } },
          artifact: v.artifacts.catalog,
          legacy_commit: null,
        });
      },
    ],
    [
      "shrunken withdrawals and lowered feed",
      () =>
        composeNext(v, {
          kind: "advance",
          component: "updates",
          facts: {
            updates: {
              ...v.header.components.updates,
              inventory_sha256: "e".repeat(64),
              feed_versions: { preview: "0.1.0-preview.1" },
            },
          },
          artifact: v.artifacts.updates,
          legacy_commit: null,
        }),
    ],
  ];
  for (const [label, make] of forgeries) {
    const tip = h.port.tip()!;
    const bad = forge(h, tip, make(tip));
    const state = (await h.read())!;
    assert.equal(state.walk.status, "repair", label);
    assert.equal(
      state.base!.pointer.generation,
      v.generation,
      `${label}: nothing composes from the forgery`,
    );
    // The next producer writes a repair on V and publication continues.
    const repaired = await produce(h, "catalog", (s) =>
      catalogTree(s, 5 + forgeries.findIndex(([l]) => l === label), { mode: "window" }),
    );
    assert.equal(repaired.result, "repaired", label);
    const after = (await h.read())!;
    assert.equal(after.walk.status, "verified", label);
    assert.ok(parsePointer(h.port.history(h.port.tip()!, 1)[0]!.text).skipped.includes(bad));
    Object.assign(v, after.base!.pointer);
  }
  void g;
  void one;
  void two;
  // Provenance: a run on another branch, a tag named main, a foreign workflow
  // and a non-allowlisted event are refused; a deleted run is UNKNOWN.
  let feedMinor = 0;
  for (const [label, run, expected] of [
    ["branch", { head_branch: "topic" }, "repair"],
    ["workflow", { path: ".github/workflows/other.yml" }, "repair"],
    ["event", { event: "pull_request" }, "repair"],
  ] as const) {
    const before = (await h.read())!;
    const site = mkdtempSync(path.join(h.base, `prov-${label}-`));
    materialize(before.base!.pointer, h.store, site);
    catalogTree(site, 30, { mode: "window" });
    const out = `${site}-out`;
    const id = 7000 + label.length;
    const plan = planStage({
      mode: "workflow",
      component: "catalog",
      site,
      state: before,
      git: h.port,
      run: { producer_run: id, source_commit: h.head },
      legacyCommit: null,
      legacyParent: null,
      restorePin: null,
      out,
    });
    const { ref } = h.upload(out, { id, ...run }, `pages-catalog-${id}`);
    await advance(h.port, plan, ref, () => h.read(), { sleep: async () => {} });
    assert.equal((await h.read())!.walk.status, expected, label);
    await produce(h, "updates", (s) => {
      feedMinor += 1;
      feeds(s, `0.1.${feedMinor}-preview.1`, [], `0.1.${feedMinor}-preview.1`);
    });
    const healed = (await h.read())!.walk;
    assert.equal(
      healed.status,
      "verified",
      `${label}: ${JSON.stringify(healed.status === "repair" ? healed.reasons : "")}`,
    );
  }
  h.tags.set("main", h.head);
  const withTag = await h.read();
  h.tags.set("main", null);
  assert.equal(
    withTag!.walk.status,
    "unknown",
    JSON.stringify(withTag!.walk.status === "repair" ? withTag!.walk.reasons : ""),
  );
  // Missing evidence never makes a commit skippable.
  const before = (await h.read())!;
  const unknown = await produce(h, "catalog", (s) => catalogTree(s, 40, { mode: "window" }));
  h.runs.delete(parsePointer(h.port.history(h.port.tip()!, 1)[0]!.text).artifacts.catalog.run_id);
  const stalled = (await h.read())!;
  assert.equal(stalled.walk.status, "unknown");
  assert.equal(stalled.base, null);
  await assert.rejects(
    produce(h, "updates", (s) => feeds(s, "0.9.0", [], "0.9.0"), { state: before }),
    /POINTER_EVIDENCE_MISSING/u,
  );
  // A lead-reviewed skip lets a repair pass it.
  const skipped = h.port.tip()!;
  write(
    h.checkout,
    "release/pages-skip.json",
    JSON.stringify({ schema_version: 1, skip: [{ commit: skipped, reason: "lost run" }] }),
  );
  h.mainCommit();
  assert.deepEqual(
    parseSkipList(readFileSync(path.join(h.checkout, "release/pages-skip.json"), "utf8")),
    [skipped],
  );
  const reviewed = await readState(h.port, {
    evidence: async () => h.evidence,
    skipListAt: "refs/remotes/origin/main",
  });
  assert.equal(reviewed!.walk.status, "repair");
  assert.ok(repairPointer(h.port, reviewed!));
  assert.equal(
    (await readState(h.port, {
      evidence: async () => h.evidence,
      skipListAt: "refs/remotes/origin/main",
    }))!.walk.status,
    "verified",
  );
  // A served repair never "contains" the generation it skipped, although the
  // skipped commit is a Git ancestor of the repair (B1): the containment proof
  // of a cancelled deploy follows header.previous, not ancestry.
  const repairedTip = h.port.tip()!;
  const repaired = parsePointer(h.port.history(repairedTip, 1)[0]!.text);
  assert.equal(repaired.kind, "repair");
  assert.equal(chainContains(h.port, repairedTip, repaired.generation, unknown.generation), false);
  assert.equal(
    chainContains(h.port, repairedTip, repaired.generation, before.base!.pointer.generation),
    true,
  );
  assert.equal(chainContains(h.port, repairedTip, repaired.generation, repaired.generation), true);
});

void test("T-POISON: repairs may not skip verified, checkpointed or served generations", async () => {
  const h = harness();
  genesis(h, startSite(h));
  await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  const state = (await h.read())!;
  const v = state.base!.pointer;
  // A repair whose previous skips the verified generation is a known failure.
  const repair = composeNext(parsePointer(h.port.history(state.tip, 2)[1]!.text), {
    kind: "repair",
    component: null,
    facts: {},
    artifact: null,
    legacy_commit: null,
    skipped: [],
  });
  forge(h, state.tip, repair);
  assert.equal((await h.read())!.walk.status, "repair");
  assert.equal((await h.read())!.base!.pointer.generation, v.generation);
  // A checkpointed commit can never be skipped by a repair.
  const fresh = await h.read();
  repairPointer(h.port, fresh!);
  const clean = (await h.read())!;
  const receipt = h.upload(
    path.join(h.base, "start"),
    { path: ".github/workflows/pages-deploy.yml" },
    `pages-deployed-${clean.tip}`,
  ).ref;
  await recordCheckpoint(h.port, clean.tip, receipt, () => h.read());
  const known = (await h.read())!;
  assert.equal(known.walk.checkpoint, clean.tip);
  // Forged checkpoint records with a receipt from a branch run do not count.
  const tip = h.port.tip()!;
  const fakeReceipt = h.upload(
    path.join(h.base, "start"),
    { path: ".github/workflows/pages-deploy.yml", head_branch: "topic" },
    `pages-deployed-${tip}`,
  ).ref;
  forge(
    h,
    tip,
    composeRecord(known.base!.pointer, "checkpoint", {
      checkpoint: { commit: tip, receipt: fakeReceipt },
    }),
  );
  assert.equal((await h.read())!.walk.checkpoint, clean.tip);
});

void test("T-STALL: 1,000 publications with every deployment failing keep a fast walk", async () => {
  const h = harness();
  const g = genesis(h, startSite(h));
  let base = g.pointer;
  let tip = h.port.tip()!;
  const site = path.join(h.base, "start");
  // One fast-import builds the 1,000 pointer commits (process spawns per
  // commit would measure the runner, not the walk).
  let stream = `reset refs/heads/stall\nfrom ${tip}\n\n`;
  for (let i = 0; i < 1000; i++) {
    const facts = {
      ...base.header.components.updates,
      inventory_sha256: "",
      feed_versions: { preview: `0.2.${i}` },
    };
    const id = 20_000 + i;
    const { ref } = h.upload("", { id }, `pages-updates-${id}`);
    const pointer = composeNext(base, {
      kind: "advance",
      component: "updates",
      facts: {
        updates: {
          ...facts,
          inventory_sha256: i.toString(16).padStart(64, "0"),
          producer_run: id,
          source_commit: h.head,
        },
      },
      artifact: ref,
      legacy_commit: null,
    });
    const text = Buffer.from(pointerText(pointer));
    stream += `commit refs/heads/stall\ncommitter t <t@t> 0 +0000\ndata 2\np${i % 10}\n`;
    stream += `deleteall\nM 100644 inline current.json\ndata ${text.length}\n${text.toString()}\n`;
    base = pointer;
  }
  execFileSync("git", ["-C", h.checkout, "fast-import", "--quiet"], { input: stream });
  tip = git(h.checkout, "rev-parse", "refs/heads/stall");
  assert.ok(h.port.push(tip));
  const started = performance.now();
  const state = (await h.read())!;
  assert.equal(state.walk.status, "verified");
  assert.equal(state.walk.length, 1001);
  assert.ok(performance.now() - started < 30_000);
  // One successful deployment's receipt moves the checkpoint to the tip.
  const receipt = h.upload(
    site,
    { path: ".github/workflows/pages-deploy.yml" },
    `pages-deployed-${tip}`,
  ).ref;
  await recordCheckpoint(h.port, tip, receipt, () => h.read());
  assert.equal((await h.read())!.walk.length, 2);
});

void test("refresh and checkpoint artifacts from the producer-run reconcile (workflow_run) pass provenance (S1)", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const published = await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  const state = (await h.read())!;
  const pointer = state.base!.pointer;
  const files = mkdtempSync(path.join(h.base, "refresh-"));
  materialize(pointer, h.store, files);
  const out = `${files}-out`;
  const { writeComponents } = await import("./pages-site.mts");
  writeComponents(files, ["catalog"], out);
  const reconcile = { path: ".github/workflows/pages-deploy.yml", event: "workflow_run" };
  const refreshed = h.upload(out, reconcile, "pages-refresh-catalog-1").ref;
  pushPointer(
    h.port,
    state.tip,
    composeRecord(pointer, "refresh", { artifacts: { catalog: refreshed } }),
    "refresh",
  );
  let after = (await h.read())!;
  assert.equal(after.walk.status, "verified");
  assert.equal(after.base!.pointer.generation, published.generation);
  assert.deepEqual(after.base!.pointer.artifacts.catalog, refreshed);
  const checkpointed = after.tip;
  const receipt = h.upload(out, reconcile, `pages-deployed-${checkpointed}`).ref;
  await recordCheckpoint(h.port, checkpointed, receipt, () => h.read());
  after = (await h.read())!;
  // The receipt from the workflow_run reconcile is accepted as a checkpoint.
  assert.equal(after.walk.checkpoint, checkpointed);
  // The same artifacts from an event outside the policy are refused.
  const fresh = harness();
  genesis(fresh, startSite(fresh));
  await produce(fresh, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  const freshState = (await fresh.read())!;
  const freshFiles = mkdtempSync(path.join(fresh.base, "refresh-"));
  materialize(freshState.base!.pointer, fresh.store, freshFiles);
  writeComponents(freshFiles, ["catalog"], `${freshFiles}-out`);
  const foreign = fresh.upload(
    `${freshFiles}-out`,
    { path: ".github/workflows/pages-deploy.yml", event: "pull_request" },
    "pages-refresh-catalog-2",
  ).ref;
  pushPointer(
    fresh.port,
    freshState.tip,
    composeRecord(freshState.base!.pointer, "refresh", { artifacts: { catalog: foreign } }),
    "refresh",
  );
  assert.notEqual((await fresh.read())!.walk.status, "verified");
});

void test("durability: expired artifacts stall unless served; refresh and served rebuild keep a generation recomposable", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const published = await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  const state = (await h.read())!;
  const pointer = state.base!.pointer;
  // A refresh re-uploads the same files under a pages-deploy run.
  const files = mkdtempSync(path.join(h.base, "refresh-"));
  materialize(pointer, h.store, files);
  const out = `${files}-out`;
  const { writeComponents } = await import("./pages-site.mts");
  writeComponents(files, ["catalog"], out);
  const refreshed = h.upload(
    out,
    { path: ".github/workflows/pages-deploy.yml" },
    "pages-refresh-catalog-1",
  ).ref;
  pushPointer(
    h.port,
    state.tip,
    composeRecord(pointer, "refresh", { artifacts: { catalog: refreshed } }),
    "refresh",
  );
  let after = (await h.read())!;
  assert.equal(after.walk.status, "verified");
  assert.equal(after.base!.pointer.generation, published.generation);
  // The hourly reconciler's checkpoint means no walk re-reads the old upload.
  const receipt = h.upload(
    out,
    { path: ".github/workflows/pages-deploy.yml" },
    `pages-deployed-${after.tip}`,
  ).ref;
  await recordCheckpoint(h.port, after.tip, receipt, () => h.read());
  after = (await h.read())!;
  // The original artifact may now expire: the generation is still recomposable.
  h.artifacts.get(pointer.artifacts.catalog.artifact_id)!.expired = true;
  const again = mkdtempSync(path.join(h.base, "again-"));
  rmSync(again, { recursive: true });
  materializeVerified(after.base!.pointer, again, h.evidence, {
    artifacts: h.store,
    served: h.store,
  });
  assert.deepEqual(listSite(again), listSite(files));
  // Without a refresh, an expired artifact is UNKNOWN (a stall), not a repair.
  const stale = await produce(h, "catalog", (s) => catalogTree(s, 5, { mode: "window" }));
  h.artifacts.get(
    parsePointer(h.port.history(h.port.tip()!, 1)[0]!.text).artifacts.catalog.artifact_id,
  )!.expired = true;
  assert.equal((await h.read())!.walk.status, "unknown");
  // A served generation is rebuilt from the served site instead.
  h.artifacts.get(
    parsePointer(h.port.history(h.port.tip()!, 1)[0]!.text).artifacts.catalog.artifact_id,
  )!.expired = false;
  const tip = (await h.read())!.base!.pointer;
  const servedSite = mkdtempSync(path.join(h.base, "served-"));
  materialize(tip, h.store, servedSite);
  writeMarkers(tip, servedSite);
  h.setServed(tip.generation);
  const missing: ArtifactStore = {
    download: () => {
      throw new EvidenceUnknown("gone");
    },
  };
  const fromServed: ArtifactStore = {
    download(ref, directory) {
      const component = (["catalog", "updates"] as const).find(
        (c) => tip.artifacts[c].artifact_id === ref.artifact_id,
      )!;
      const manifest = readJson<{ components: Record<string, [string, number, string][]> }>(
        path.join(servedSite, "site-manifest.json"),
      );
      mkdirSync(directory, { recursive: true });
      for (const [name] of manifest.components[component] ?? [])
        cpSync(path.join(servedSite, name), path.join(directory, name));
      writeFileSync(
        path.join(directory, "pages-component.json"),
        JSON.stringify({ components: { [component]: manifest.components[component] } }),
      );
    },
  };
  const rebuilt = mkdtempSync(path.join(h.base, "rebuilt-"));
  rmSync(rebuilt, { recursive: true });
  materializeVerified(tip, rebuilt, h.evidence, { artifacts: missing, served: fromServed });
  assert.deepEqual(listSite(rebuilt), listSite(servedSite));
  assert.equal(typeof servedStore(tip).download, "function");
  void stale;
});

void test("flip-back: a workflow-era tip syncs gh-pages first and parity stays clean", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const workflowEra = await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  const state = (await h.read())!;
  assert.equal(state.base!.pointer.legacy_commit, null);
  // The legacy producer's worktree after the sync commit equals the tip.
  const pages = mkdtempSync(path.join(h.base, "synced-"));
  materialize(state.base!.pointer, h.store, pages);
  git(pages, "init", "--quiet");
  git(pages, "add", "-A");
  git(
    pages,
    "commit",
    "--quiet",
    "-m",
    `Sync the served site from generation ${workflowEra.generation}`,
  );
  const sync = git(pages, "rev-parse", "HEAD");
  catalogTree(pages, 5, { mode: "window" });
  git(pages, "add", "-A");
  git(pages, "commit", "--quiet", "-m", "Publish the official catalog");
  const plan = planStage({
    mode: "legacy",
    component: "catalog",
    site: pages,
    state,
    git: h.port,
    run: h.runFor(1),
    legacyCommit: git(pages, "rev-parse", "HEAD"),
    legacyParent: sync,
    restorePin: null,
    out: path.join(h.base, "flip"),
  });
  assert.equal(plan.parity.status, "clean");
  const { ref } = h.upload(path.join(h.base, "flip"), { id: 1 }, "pages-catalog-1");
  const result = await advance(
    h.port,
    { ...plan, facts: { catalog: { ...plan.facts.catalog!, producer_run: 1 } } },
    ref,
    () => h.read(),
    { sleep: async () => {} },
  );
  assert.equal(result.result, "advanced");
  assert.equal((await h.read())!.walk.status, "verified");
});

void test("T-RESTORE: a restore needs a pin-store entry on main and only adds catalog files", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const restored = await produce(
    h,
    "catalog",
    (s) =>
      write(
        s,
        "catalog/targets/" + "9".repeat(64) + ".policy/official/catalog.listings.compact.json",
        "restored",
      ),
    { restorePin: "last-good" },
  );
  assert.equal(restored.result, "advanced");
  assert.equal((await h.read())!.walk.status, "verified");
  await produce(
    h,
    "catalog",
    (s) =>
      write(
        s,
        "catalog/targets/" + "8".repeat(64) + ".policy/official/catalog.listings.compact.json",
        "x",
      ),
    { restorePin: "unknown-pin" },
  );
  assert.equal((await h.read())!.walk.status, "repair");
});

void test("synthetic commits are deterministic so Git-based readers see a generation", () => {
  const h = harness();
  const site = startSite(h);
  const a = syntheticCommit(h.checkout, site, "Pages generation x");
  const b = syntheticCommit(h.checkout, site, "Pages generation x");
  assert.equal(a, b);
  assert.equal(
    git(h.checkout, "show", `${a}:updates/preview/latest.json`),
    JSON.stringify({ version: "0.1.0-preview.15" }),
  );
});

void test("pointer documents round-trip and stay small", () => {
  const h = harness();
  const { pointer } = genesis(h, startSite(h));
  assert.deepEqual(parsePointer(pointerText(pointer)), pointer);
  assert.equal(generationId(pointer.header), pointer.generation);
  assert.ok(pointerText(pointer).length < 2048);
  assert.throws(() => parsePointer("{}"), /POINTER_MALFORMED/u);
  assert.throws(
    () => parsePointer(pointerText({ ...pointer, restore_pin: "../x" })),
    /POINTER_MALFORMED/u,
  );
});

void test("release inventory ignores pages-pin prereleases", async () => {
  const { publishedReleases } = await import("./app-release.mts");
  assert.deepEqual(
    publishedReleases([
      {
        id: 1,
        tag_name: "pages-pin-0123456789abcdef",
        draft: false,
        prerelease: true,
        body: "",
        published_at: "",
        name: "",
      } as never,
    ]),
    [],
  );
});

void test("workflows: producers gate on the live Pages source and only the deploy job deploys", () => {
  type Jobs = {
    jobs: Record<
      string,
      { environment?: unknown; permissions?: Record<string, string>; uses?: string }
    >;
  };
  const load = (name: string) =>
    parse(readFileSync(path.join(".github/workflows", name), "utf8")) as Jobs;
  const deploy = load("pages-deploy.yml");
  const deployJobs = Object.entries(
    deploy.jobs as Record<string, { environment?: unknown; permissions?: Record<string, string> }>,
  );
  for (const [name, job] of deployJobs) {
    if (job.permissions?.pages === "write") {
      assert.equal(name, "deploy");
      assert.equal(job.environment, "github-pages");
      assert.equal(job.permissions["id-token"], "write");
    } else assert.equal(job.environment, undefined, name);
  }
  for (const producer of [
    "catalog-publish.yml",
    "nightly-preview.yml",
    "app-release.yml",
    "withdraw-release.yml",
    "app-release-build.yml",
  ]) {
    const workflow = load(producer);
    for (const [name, job] of Object.entries(
      workflow.jobs as Record<string, { permissions?: Record<string, string>; uses?: string }>,
    )) {
      if (job.uses === "./.github/workflows/pages-deploy.yml") continue;
      assert.notEqual(job.permissions?.pages, "write", `${producer} ${name}`);
      assert.notEqual(
        job.permissions?.["id-token"],
        "write",
        `${producer} ${name} must not mint OIDC tokens`,
      );
    }
    assert.ok(existsSync(path.join(".github/workflows", producer)));
  }
});

void test("released-reader selection reads the served generation's feeds, verified against pages-state", async () => {
  const { servedGenerationFeeds } = await import("./catalog-released-reader.mts");
  const h = harness();
  genesis(h, startSite(h));
  await produce(h, "updates", (s) => feeds(s, "0.1.0-preview.16", ["0.1.0-preview.15"]));
  const state = (await h.read())!;
  const served = mkdtempSync(path.join(h.base, "served-"));
  materialize(state.base!.pointer, h.store, served);
  writeMarkers(state.base!.pointer, served);
  const fetcher = (async (url: string) => {
    const file = path.join(served, new URL(url).pathname.replace(/^\/portcove\//u, ""));
    return existsSync(file)
      ? new Response(readFileSync(file))
      : new Response("missing", { status: 404 });
  }) as typeof fetch;
  const result = await servedGenerationFeeds(h.checkout, fetcher);
  assert.equal(result!.revision, state.tip);
  assert.equal(
    readJsonText<{ version: string }>(result!.pagesFile("updates/preview/latest.json")!).version,
    "0.1.0-preview.16",
  );
  assert.equal(result!.pagesFile("catalog/metadata/timestamp.json"), null);
  // A served feed that differs from the generation is refused.
  writeFileSync(path.join(served, "updates/preview/latest.json"), '{"version":"9.9.9"}');
  await assert.rejects(
    servedGenerationFeeds(h.checkout, fetcher),
    /differs from the pages-state generation/u,
  );
  // Under the branch source nothing is served as a generation.
  rmSync(path.join(served, "site-generation.json"));
  assert.equal(await servedGenerationFeeds(h.checkout, fetcher), null);
});

function readJsonText<T>(bytes: Buffer) {
  return JSON.parse(bytes.toString("utf8")) as T;
}

void test("T-RESTORE: generation pins archive deterministically and restore pinned bodies forward", async () => {
  const { archiveGeneration, pinnedBodies, restoreBodies, verifyPinArchive } =
    await import("./pages-site.mts");
  const { parsePublicationPins } = await import("./catalog-publication-pins.mts");
  const h = harness();
  const site = startSite(h);
  // A signed-shaped policy version 3 naming one compact listing body.
  const body = Buffer.from("pinned listing body");
  const { createHash } = await import("node:crypto");
  const bodyDigest = createHash("sha256").update(body).digest("hex");
  const target = "policy/official/catalog.listings.compact.json";
  write(site, `catalog/targets/${bodyDigest}.${target}`, body);
  write(
    site,
    "catalog/metadata/3.official-policy.json",
    JSON.stringify({
      signed: {
        version: 3,
        targets: { [target]: { length: body.length, hashes: { sha256: bodyDigest } } },
      },
    }),
  );
  const { pointer } = genesis(h, site);
  const served = mkdtempSync(path.join(h.base, "pin-"));
  materialize(pointer, h.store, served);
  writeMarkers(pointer, served);
  const a = path.join(h.base, "a.tar.gz");
  const b = path.join(h.base, "b.tar.gz");
  archiveGeneration(served, a);
  archiveGeneration(served, b);
  assert.deepEqual(readFileSync(a), readFileSync(b));
  const extracted = path.join(h.base, "extracted");
  assert.equal(
    generationId(verifyPinArchive(a, pointer.generation, extracted)),
    pointer.generation,
  );
  assert.throws(
    () => verifyPinArchive(a, "f".repeat(64), path.join(h.base, "other")),
    /another generation/u,
  );
  // A tampered archive is refused.
  writeFileSync(path.join(served, "updates/preview/latest.json"), '{"version":"9.9.9"}');
  const tampered = path.join(h.base, "t.tar.gz");
  archiveGeneration(served, tampered);
  assert.throws(
    () => verifyPinArchive(tampered, pointer.generation, path.join(h.base, "t")),
    /differs from its header/u,
  );
  // The generation pin's bodies come back into a site that pruned them.
  const [pin] = parsePublicationPins(
    JSON.stringify({
      schema_version: 1,
      pins: [{ name: "gen", generation: pointer.generation, policy_version: 3, reason: "test" }],
    }),
  );
  const bodies = pinnedBodies(h.checkout, pin!, extracted);
  assert.deepEqual(
    bodies.map(({ path: file }) => file),
    [`targets/${bodyDigest}.${target}`],
  );
  const pruned = mkdtempSync(path.join(h.base, "pruned-"));
  assert.deepEqual(restoreBodies(pruned, bodies), [`targets/${bodyDigest}.${target}`]);
  assert.deepEqual(restoreBodies(pruned, bodies), []);
  assert.deepEqual(
    readFileSync(path.join(pruned, "catalog", `targets/${bodyDigest}.${target}`)),
    body,
  );
  // Existing pages_commit pins stay valid in the same store.
  assert.equal(
    parsePublicationPins(readFileSync("release/catalog-publication-pins.json", "utf8"))[0]!
      .pages_commit?.length,
    40,
  );
  assert.throws(() =>
    parsePublicationPins(
      JSON.stringify({
        schema_version: 1,
        pins: [{ name: "x", generation: "abc", policy_version: 1, reason: "r" }],
      }),
    ),
  );
});

void test("flip-back sync: only a lagging gh-pages is synced; a mirror that failed after the flip-back is never reverted", async () => {
  const { legacyRelation } = await import("./pages-site.mts");
  const h = harness();
  const { pointer: g } = genesis(h, startSite(h));
  // Two workflow-era generations after the switch.
  await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  await produce(h, "catalog", (s) => catalogTree(s, 5, { mode: "window" }));
  const state = (await h.read())!;
  const chain = h.port.history(state.tip, 50).map((entry) => parsePointer(entry.text));
  const tip = chain[0]!;
  const inventories = (p: Pointer) => ({
    catalog: p.header.components.catalog.inventory_sha256,
    updates: p.header.components.updates.inventory_sha256,
    site: p.header.components.site.inventory_sha256,
  });
  // gh-pages frozen at genesis lags the tip: sync.
  assert.equal(legacyRelation(inventories(g), chain, []), "lagging");
  // gh-pages already synced to the tip: nothing to do.
  assert.equal(legacyRelation(inventories(tip), chain, [tip.generation]), "equal");
  // After the flip-back the first legacy producer pushed C1 on top of the sync
  // commit, and its continue-on-error mirror failed: the tip is still
  // workflow-era. gh-pages is ahead, so the next producer must build on it,
  // never overwrite C1 with the older generation.
  const c1 = { ...inventories(tip), catalog: "c".repeat(64) };
  assert.equal(legacyRelation(c1, chain, [tip.generation]), "ahead");
  // gh-pages that matches nothing known (a foreign push, or an unsynced
  // change) stops the run loudly.
  assert.equal(legacyRelation(c1, chain, []), "diverged");
  assert.equal(legacyRelation(c1, [], []), "diverged");
});

void test("the Pages source read retries, and falls back to legacy only while pages-state is not workflow-era", async () => {
  const { liveMode } = await import("./pages-site.mts");
  const h = harness();
  let calls = 0;
  const failing = () => {
    calls += 1;
    return Promise.reject(new Error("Pages API returned 502"));
  };
  // No pages-state: the branch source must still be serving.
  assert.equal(await liveMode(h.port, failing, [0, 0, 0]), "legacy");
  assert.equal(calls, 3);
  assert.equal(await liveMode(h.port, () => Promise.resolve("workflow"), [0]), "workflow");
  // A pre-switch (mirror) tip is not workflow-era: legacy.
  genesis(h, startSite(h));
  assert.equal(await liveMode(h.port, failing, [0]), "legacy");
  // A workflow-era tip with an unreadable API stops the run.
  await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  await assert.rejects(liveMode(h.port, failing, [0]), /502/u);
  // Step 0.5: the result says whether the API was read or the source assumed.
  const { liveModeResult } = await import("./pages-site.mts");
  const fresh = harness();
  assert.deepEqual(await liveModeResult(fresh.port, () => Promise.resolve("legacy"), [0]), {
    mode: "legacy",
    api: "ok",
    reason: "",
  });
  assert.equal((await liveModeResult(fresh.port, failing, [0])).api, "fallback");
});

void test("evidence reads spend a bounded per-job API budget and defer with a typed outcome", async () => {
  const h = harness();
  genesis(h, startSite(h));
  for (let v = 4; v < 9; v++)
    await produce(h, "catalog", (s) => catalogTree(s, v, { mode: "window" }));
  const history = h.port.history(h.port.tip()!, 100);
  let calls = 0;
  const api = (pathname: string) => {
    calls += 1;
    const artifact = /\/actions\/artifacts\/(\d+)$/u.exec(pathname);
    if (artifact) {
      const value = h.artifacts.get(Number(artifact[1]));
      return Promise.resolve(
        value ? { ...value, files: undefined, workflow_run: { id: value.run_id } } : null,
      );
    }
    const run = /\/actions\/runs\/(\d+)$/u.exec(pathname);
    if (run) return Promise.resolve(h.runs.get(Number(run[1])) ?? null);
    return Promise.resolve(null); // refs/tags/main is absent
  };
  const served = () => Promise.resolve(null);
  const cacheFile = path.join(h.base, "evidence-cache.json");
  // One job's budget file, shared by every step (process) of the job.
  const budgetFile = path.join(h.base, "api-budget.json");
  // Six generations without a checkpoint: every artifact, run and the main tag.
  const evidence = await collectEvidence(history, {
    budget: new ApiBudget(100, budgetFile),
    api,
    served,
    cacheFile,
  });
  const first = calls;
  assert.ok(first > 6 && first < 30, `first read spent ${first} calls`);
  assert.equal(new ApiBudget(100, budgetFile).spent, first);
  assert.ok(evidence.artifact(h.artifacts.keys().next().value!));
  // A later step of the same job reuses artifacts and runs: only the tag is
  // re-read, and the count carries across steps.
  const step = () => new ApiBudget(first + 2, budgetFile);
  await collectEvidence(history, { budget: step(), api, served, cacheFile });
  assert.equal(calls, first + 1);
  await collectEvidence(history, { budget: step(), api, served, cacheFile });
  await assert.rejects(
    collectEvidence(history, { budget: step(), api, served, cacheFile }),
    /POINTER_EVIDENCE_DEFERRED/u,
  );
  // A small budget defers the first read too, before any walk.
  await assert.rejects(
    collectEvidence(history, {
      budget: new ApiBudget(3, path.join(h.base, "other-job-budget.json")),
      api,
      served,
      cacheFile: path.join(h.base, "other-job-cache.json"),
    }),
    /POINTER_EVIDENCE_DEFERRED/u,
  );
  // The Pages source read is counted but never refused (it selects the route).
  const spent = new ApiBudget(1, path.join(h.base, "mode-budget.json"));
  spent.charge("first");
  spent.charge("the Pages source", false);
  assert.equal(spent.spent, 2);
  assert.throws(() => spent.charge("evidence"), /POINTER_EVIDENCE_DEFERRED/u);
});

void test("a chain whose producer reads defer heals at the next reconcile checkpoint (B2)", async () => {
  const h = harness();
  genesis(h, startSite(h));
  for (let v = 4; v < 16; v++)
    await produce(h, "catalog", (s) => catalogTree(s, v, { mode: "window" }));
  const api = (pathname: string) => {
    const artifact = /\/actions\/artifacts\/(\d+)$/u.exec(pathname);
    if (artifact) {
      const value = h.artifacts.get(Number(artifact[1]));
      return Promise.resolve(
        value ? { ...value, files: undefined, workflow_run: { id: value.run_id } } : null,
      );
    }
    const run = /\/actions\/runs\/(\d+)$/u.exec(pathname);
    if (run) return Promise.resolve(h.runs.get(Number(run[1])) ?? null);
    return Promise.resolve(null);
  };
  let job = 0;
  const read = (limit: number) =>
    readState(h.port, {
      evidence: (chain) =>
        collectEvidence(chain, {
          budget: new ApiBudget(limit, path.join(h.base, `job-${++job}.json`)),
          api,
          served: () => Promise.resolve(null),
          cacheFile: path.join(h.base, `job-${job}-cache.json`),
        }),
    });
  // A producer job's budget no longer covers the walk: its mirror defers.
  await assert.rejects(read(20), /POINTER_EVIDENCE_DEFERRED/u);
  // The reconciler's larger budget verifies the tip, and its dry run
  // checkpoints it even though gh-pages moved on (the tip trails).
  const reconciled = (await read(150))!;
  assert.equal(reconciled.walk.status, "verified");
  const receipt = h.upload(
    "",
    { path: ".github/workflows/pages-deploy.yml" },
    `pages-deployed-${reconciled.tip}`,
  ).ref;
  assert.ok(await recordCheckpoint(h.port, reconciled.tip, receipt, () => h.read()));
  // The next producer job reads only back to that checkpoint, within budget.
  const healed = (await read(20))!;
  assert.equal(healed.walk.status, "verified");
  assert.equal(healed.walk.checkpoint, reconciled.tip);
});

void test("pre-switch dry runs checkpoint a verified trailing tip; deferred mirrors are red (B2)", () => {
  type Step = { id?: string; name?: string; if?: string; run?: string; uses?: string };
  const workflow = parse(readFileSync(".github/workflows/pages-deploy.yml", "utf8")) as {
    jobs: Record<string, { if?: string; outputs?: Record<string, string>; steps?: Step[] }>;
  };
  const dry = workflow.jobs["dry-run"]!;
  for (const step of dry.steps!.filter(
    (s) => s.id === "receipt" || /receipt|checkpoint/iu.test(s.name ?? ""),
  ))
    assert.equal(step.if, "steps.plan.outputs.checkpoint == 'true'", step.name ?? step.id ?? "");
  assert.match(workflow.jobs.rehearsal!.if!, /needs\.dry-run\.outputs\.checkpoint == 'true'/u);
  assert.match(workflow.jobs.rehearsal!.outputs!.result!, /steps\.verify\.outputs\.rehearsal/u);
  const text = readFileSync("scripts/pages-site.mts", "utf8");
  assert.match(text, /checkpoint: true,\n\s+generation: pointer\.generation/u);
  // Each producer turns a deferred mirror red after the publication.
  assert.match(
    readFileSync(".github/workflows/catalog-publish.yml", "utf8"),
    /\[ "\$\{PAGES_PARITY:-\}" = deferred \]/u,
  );
  for (const name of ["app-release-build.yml", "withdraw-release.yml"])
    assert.match(
      readFileSync(path.join(".github/workflows", name), "utf8"),
      /steps\.generation\.outputs\.parity == 'deferred'/u,
      name,
    );
});

void test("generation steps cannot consume a producer job's remaining budget, and the proof window covers a reconcile (F4, F5)", () => {
  type Step = { uses?: string; "timeout-minutes"?: number; run?: string };
  type Job = { "timeout-minutes"?: number; if?: string; steps: Step[] };
  const jobs = (name: string) =>
    (
      parse(readFileSync(path.join(".github/workflows", name), "utf8")) as {
        jobs: Record<string, Job>;
      }
    ).jobs;
  for (const [name, job, before] of [
    ["catalog-publish.yml", "publish", 30],
    ["app-release-build.yml", "publish", 20],
    ["withdraw-release.yml", "withdraw", 15],
  ] as const) {
    const j = jobs(name)[job]!;
    const caps = j.steps
      .filter((step) => step.uses === "./.github/actions/pages-generation")
      .map((step) => step["timeout-minutes"]!);
    // The job keeps its former limit for its own work, plus every cap and margin.
    assert.ok(
      j["timeout-minutes"]! >= before + caps.reduce((a, b) => a + b, 0) + 5,
      `${name}: ${j["timeout-minutes"]} < ${before} + ${caps.join("+")} + 5`,
    );
  }
  for (const [name, job] of [
    ["catalog-publish.yml", "readback"],
    ["withdraw-release.yml", "release"],
  ] as const) {
    const proof = jobs(name)[job]!.steps.find((step) =>
      step.run?.includes("pages-site.mts readback"),
    )!;
    const seconds = Number(/--timeout (\d+)/u.exec(proof.run!)![1]);
    // Not the clock (S1): the running deploy and the superseding one (2 × 30),
    // then the workflow_run reconcile after its producer run (5 + 30), margin.
    assert.ok(seconds >= (2 * 30 + 5 + 30 + 10) * 60, `${name}: ${seconds}`);
    assert.ok(jobs(name)[job]!["timeout-minutes"]! * 60 > seconds, name);
  }
  // A manual cancel of a withdrawal stops the release mark.
  assert.match(jobs("withdraw-release.yml").release!.if!, /^!cancelled\(\)/u);
});

void test("the reconcile follows every producer run, not the clock, within the proof window's assumptions (S1)", () => {
  type Step = { id?: string; if?: string; run?: string };
  type Job = { "timeout-minutes"?: number; if?: string; steps?: Step[] };
  const load = (name: string) =>
    parse(readFileSync(path.join(".github/workflows", name), "utf8")) as {
      name: string;
      "run-name"?: string;
      on: { workflow_run?: { workflows: string[]; types: string[] }; schedule?: unknown };
      jobs: Record<string, Job>;
    };
  const deploy = load("pages-deploy.yml");
  // Every producer that advances pages-state or gh-pages, by its workflow name.
  const producers = [
    "catalog-publish.yml",
    "nightly-preview.yml",
    "app-release.yml",
    "withdraw-release.yml",
  ].map((file) => load(file).name);
  assert.deepEqual(deploy.on.workflow_run, { workflows: producers, types: ["completed"] });
  assert.ok(deploy.on.schedule, "the schedule stays as a backstop");
  // A run whose jobs were all skipped is ignored; anything unreadable reconciles.
  const mode = deploy.jobs.mode!;
  const producer = mode.steps!.find((step) => step.id === "producer")!;
  // F4: never inside a producer call, where github.event is the caller's.
  assert.equal(producer.if, "github.event_name == 'workflow_run' && inputs.called != true");
  assert.equal(
    producer.run,
    'node scripts/pages-site.mts producer-run --run "$RUN" --attempt "$ATTEMPT"',
  );
  assert.deepEqual((producer as Step & { env?: Record<string, string> }).env, {
    GH_TOKEN: "${{ github.token }}",
    RUN: "${{ github.event.workflow_run.id }}",
    ATTEMPT: "${{ github.event.workflow_run.run_attempt }}",
  });
  assert.equal(
    mode.steps!.find((step) => step.id === "mode")!.if,
    "steps.producer.outputs.relevant != 'false'",
  );
  // No GitHub CLI API calls (github-client.test.mts): the read is budgeted.
  assert.doesNotMatch(readFileSync(".github/workflows/pages-deploy.yml", "utf8"), /\bgh api\b/u);
  assert.match(deploy.jobs["pages-api"]!.if!, /needs\.mode\.outputs\.relevant != 'false'/u);
  // The rehearsal never follows a producer run.
  assert.match(deploy.jobs.rehearsal!.if!, /github\.event_name != 'workflow_run'/u);
  assert.match(deploy.jobs.rehearsal!.if!, /inputs\.producer_run == ''/u);
  // B1: the run name names the producer run, which the publishing pause reads.
  assert.match(
    deploy["run-name"]!,
    /github\.event_name == 'workflow_run' && format\(', after producer run \{0\} attempt \{1\}', github\.event\.workflow_run\.id, github\.event\.workflow_run\.run_attempt\)/u,
  );
  // F1: only this repository's own producer files, each from exactly its own
  // provenance events (per file, not a cross product of two lists).
  const files = Object.keys(producerWorkflows).filter((file) => !file.endsWith("pages-deploy.yml"));
  const gate = mode.if!.replace(/\s+/gu, " ").replace(/\( /gu, "(");
  assert.ok(gate.startsWith("github.ref == 'refs/heads/main' && "), gate);
  assert.ok(
    gate.includes(
      "(github.event_name != 'workflow_run' || inputs.called == true || (github.event.workflow_run.head_repository.full_name == github.repository && (",
    ),
    gate,
  );
  const clauses = [
    ...gate.matchAll(
      /\(github\.event\.workflow_run\.path == '([^']+)' && contains\(fromJSON\('([^']+)'\), github\.event\.workflow_run\.event\)\)/gu,
    ),
  ];
  assert.deepEqual(
    Object.fromEntries(clauses.map((match) => [match[1], JSON.parse(match[2]!) as string[]])),
    Object.fromEntries(files.map((file) => [file, [...producerWorkflows[file]!.events]])),
  );
  // Nothing but these clauses admits a producer run.
  assert.equal(
    gate.replace(clauses.map((match) => match[0]).join(" || "), "<clauses>"),
    "github.ref == 'refs/heads/main' && (github.event_name != 'workflow_run' || inputs.called == true || (github.event.workflow_run.head_repository.full_name == github.repository && (<clauses>)))",
  );
  assert.ok(
    !files.some((file) =>
      producerWorkflows[file]!.events.some((e) => e.startsWith("pull_request")),
    ),
  );
  // Every job runs only after mode succeeded or from its outputs, so the gate
  // on mode stops the whole run.
  for (const [name, job] of Object.entries(deploy.jobs).filter(([name]) => name !== "mode"))
    assert.match(
      String((job as Job & { needs?: unknown }).needs),
      /\bmode\b|dry-run/u,
      `${name} depends on mode`,
    );
  // The proof window (F5) is derived from these limits.
  assert.equal(mode["timeout-minutes"], 5);
  assert.equal(deploy.jobs.deploy!["timeout-minutes"], 30);
  assert.equal(deploy.jobs["dry-run"]!["timeout-minutes"], 30);
});

void test("B3: a job-token catalog run dispatches its own reconcile, after publishing, without blocking it", () => {
  type Step = { run?: string; env?: Record<string, string>; "continue-on-error"?: unknown };
  type Job = {
    if?: string;
    needs?: string[];
    permissions?: Record<string, string>;
    steps?: Step[];
    uses?: string;
  };
  const catalog = parse(readFileSync(".github/workflows/catalog-publish.yml", "utf8")) as {
    jobs: Record<string, Job>;
  };
  const deploy = parse(readFileSync(".github/workflows/pages-deploy.yml", "utf8")) as {
    "run-name": string;
    on: { workflow_dispatch: { inputs: Record<string, { default: unknown }> } };
    jobs: Record<string, Job>;
  };
  const job = catalog.jobs.reconcile!;
  // Only a job-token-origin dispatch (whose completion raises no workflow_run), and
  // only when the publish job ran (whatever it and the readback concluded,
  // like the workflow_run reconcile); never when nothing was due.
  assert.equal(
    job.if!.replace(/\s+/gu, " "),
    "always() && needs.publish.result != 'skipped' && github.event_name == 'workflow_dispatch' && github.actor == 'github-actions[bot]'",
  );
  // The origin binding, evaluated: an initial job-token dispatch and a
  // person's re-run of it (the actor stays the bot; the triggering actor is
  // the person) keep the fallback; a person's own dispatch, a CI-started run
  // and a run whose publish was skipped do not.
  const evaluate = (context: Record<string, string>) =>
    job
      .if!.split("&&")
      .map((clause) => clause.trim())
      .every((clause) => {
        if (clause === "always()") return true;
        const match = /^([\w.-]+) (==|!=) '([^']*)'$/u.exec(clause);
        assert.ok(match, `unexpected clause ${clause}`);
        const value = context[match[1]!];
        assert.notEqual(value, undefined, `no context for ${match[1]}`);
        return match[2] === "==" ? value === match[3] : value !== match[3];
      });
  const run = (
    actor: string,
    triggering: string,
    event = "workflow_dispatch",
    publish = "success",
  ) => ({
    "needs.publish.result": publish,
    "github.event_name": event,
    "github.actor": actor,
    "github.triggering_actor": triggering,
  });
  const bot = "github-actions[bot]";
  assert.equal(evaluate(run(bot, bot)), true, "initial job-token dispatch");
  assert.equal(evaluate(run(bot, "boburning")), true, "a person's re-run of it");
  assert.equal(
    evaluate(run(bot, bot, "workflow_dispatch", "failure")),
    true,
    "publish failed after running",
  );
  assert.equal(evaluate(run("boburning", "boburning")), false, "a person's own dispatch");
  assert.equal(evaluate(run("boburning", bot)), false, "a job-token re-run of a person's dispatch");
  assert.equal(evaluate(run("boburning", "boburning", "workflow_run")), false, "a CI-started run");
  assert.equal(evaluate(run(bot, bot, "workflow_dispatch", "skipped")), false, "a coalesced no-op");
  assert.deepEqual(job.needs, ["publish", "readback"]);
  // A separate run, not a called workflow: its failure cannot fail this run.
  assert.equal(job.uses, undefined);
  assert.deepEqual(job.permissions, { actions: "write" });
  const [step] = job.steps!;
  assert.equal(job.steps!.length, 1);
  assert.match(
    step!.run!,
    /^if gh workflow run pages-deploy\.yml --repo "\$REPOSITORY" --ref main -f operation=reconcile -f producer_run="\$RUN_ID"; then\n/u,
  );
  // A failed dispatch only warns: the publication stays green.
  assert.match(step!.run!, /\n\s*echo "::warning title=Pages reconcile not started::/u);
  assert.doesNotMatch(step!.run!, /\bexit\b/u);
  // The dispatched reconcile names the producer run and never rehearses.
  assert.equal(deploy.on.workflow_dispatch.inputs.producer_run!.default, "");
  assert.match(
    deploy["run-name"],
    /inputs\.producer_run && format\(', after producer run \{0\}', inputs\.producer_run\)/u,
  );
  assert.match(deploy.jobs.rehearsal!.if!, /inputs\.producer_run == ''/u);
  // The only job-token dispatch of any producer (whose completion would raise
  // no workflow_run) is the observation dispatcher's catalog run, which this
  // job covers. Every other producer run is started by a person, CI or the
  // schedule.
  const producerFiles = Object.keys(producerWorkflows)
    .filter((file) => !file.endsWith("pages-deploy.yml"))
    .map((file) => path.basename(file));
  const dispatches = readdirSync(".github/workflows").flatMap((name) =>
    [
      ...readFileSync(path.join(".github/workflows", name), "utf8").matchAll(
        /gh workflow run ([\w.-]+)/gu,
      ),
    ]
      .map((match) => match[1]!)
      .filter((file) => producerFiles.includes(file))
      .map((file) => `${name} -> ${file}`),
  );
  assert.deepEqual(dispatches, ["catalog-publish-after-observation.yml -> catalog-publish.yml"]);
});

void test("a producer run that skipped every job did no work; anything unreadable did (S1)", async () => {
  const { producerRunDidWork } = await import("./pages-site.mts");
  const jobs =
    (...conclusions: (string | null)[]) =>
    () =>
      Promise.resolve({
        total_count: conclusions.length,
        jobs: conclusions.map((conclusion) => ({ conclusion })),
      });
  assert.equal(await producerRunDidWork("7", "1", jobs("skipped", "skipped")), false);
  assert.equal(await producerRunDidWork("7", "1", jobs("skipped", "success")), true);
  assert.equal(await producerRunDidWork("7", "1", jobs("skipped", "failure")), true);
  assert.equal(await producerRunDidWork("7", "1", jobs()), false);
  // #9713: a nightly whose `due` gate admitted nothing did no work; a failed
  // gate, or a gate followed by any job that ran, still reconciles.
  const named =
    (...rows: [string, string][]) =>
    () =>
      Promise.resolve({
        total_count: rows.length,
        jobs: rows.map(([name, conclusion]) => ({ name, conclusion })),
      });
  assert.equal(
    await producerRunDidWork("7", "1", named(["due", "success"], ["prepare", "skipped"])),
    false,
  );
  assert.equal(
    await producerRunDidWork("7", "1", named(["due", "failure"], ["prepare", "skipped"])),
    true,
  );
  assert.equal(
    await producerRunDidWork("7", "1", named(["due", "success"], ["prepare", "success"])),
    true,
  );
  assert.equal(await producerRunDidWork("7", "1", named(["prepare", "success"])), true);
  // More jobs than one page, a missing run, a malformed answer or a failed read.
  assert.equal(
    await producerRunDidWork("7", "1", () =>
      Promise.resolve({ total_count: 101, jobs: [{ conclusion: "skipped" }] }),
    ),
    true,
  );
  assert.equal(await producerRunDidWork("7", "1", () => Promise.resolve(null)), true);
  assert.equal(await producerRunDidWork("7", "1", () => Promise.resolve({ jobs: "x" })), true);
  assert.equal(await producerRunDidWork("7", "1", () => Promise.reject(new Error("502"))), true);
  await assert.rejects(producerRunDidWork("../x", "1", jobs()), /workflow run ID/u);
  await assert.rejects(producerRunDidWork("7", "", jobs()), /run attempt number/u);
  // An older workflow revision calls without --attempt: it reconciles, with no read.
  assert.equal(
    await producerRunDidWork("7", undefined, () => Promise.reject(new Error("no read expected"))),
    true,
  );
  assert.equal(await producerRunDidWork("7", undefined, jobs("skipped")), true);
  await assert.rejects(producerRunDidWork("x", undefined, jobs()), /workflow run ID/u);
  await assert.rejects(producerRunDidWork("7", "0", jobs()), /run attempt number/u);
  // Attempt-scoped: a re-run keeps the run ID, and each attempt is judged by
  // its own jobs, in both orders of work and all-skipped attempts.
  const byAttempt =
    (attempts: Record<string, string[]>) =>
    (pathname: string): Promise<Record<string, unknown> | null> => {
      const match = /\/actions\/runs\/7\/attempts\/(\d+)\/jobs\?per_page=100$/u.exec(pathname);
      const conclusions = match ? attempts[match[1]!] : undefined;
      return conclusions
        ? Promise.resolve({
            total_count: conclusions.length,
            jobs: conclusions.map((conclusion) => ({ conclusion })),
          })
        : Promise.reject(new Error(`unexpected ${pathname}`));
    };
  const workThenSkipped = byAttempt({ "1": ["success"], "2": ["skipped", "skipped"] });
  assert.equal(await producerRunDidWork("7", "1", workThenSkipped), true);
  assert.equal(await producerRunDidWork("7", "2", workThenSkipped), false);
  const skippedThenWork = byAttempt({ "1": ["skipped"], "2": ["skipped", "success"] });
  assert.equal(await producerRunDidWork("7", "1", skippedThenWork), false);
  assert.equal(await producerRunDidWork("7", "2", skippedThenWork), true);
});

void test("the API budget is a validated, capped integer (F3)", () => {
  assert.equal(evidenceBudget(undefined), producerEvidenceBudget);
  assert.equal(evidenceBudget(""), producerEvidenceBudget);
  assert.equal(evidenceBudget("150"), 150);
  assert.equal(evidenceBudget(String(maximumEvidenceBudget)), maximumEvidenceBudget);
  for (const bad of ["0", "-1", "1.5", "40x", " 40", String(maximumEvidenceBudget + 1), "1e3"])
    assert.throws(() => evidenceBudget(bad), /must be an integer from 1 to 900/u, bad);
});

void test("onMain answers are cached for the job by the resolved main commit (F1)", async () => {
  const h = harness();
  const temp = mkdtempSync(path.join(h.base, "runner-temp-"));
  const previous = process.env.RUNNER_TEMP;
  process.env.RUNNER_TEMP = temp;
  try {
    const second = h.mainCommit();
    const port = gitPort(h.checkout);
    assert.equal(port.onMain(h.head), true);
    const file = path.join(temp, "pages-ancestry-cache.json");
    // Keyed by the commit `main` resolves to, never by the moving ref name.
    assert.deepEqual(readJson<[string, boolean][]>(file), [[`${h.head} ${second}`, true]]);
    // When main moves, the next step asks again under the new commit.
    const third = h.mainCommit();
    assert.equal(gitPort(h.checkout).onMain(h.head), true);
    assert.deepEqual(readJson<[string, boolean][]>(file), [
      [`${h.head} ${second}`, true],
      [`${h.head} ${third}`, true],
    ]);
  } finally {
    if (previous === undefined) delete process.env.RUNNER_TEMP;
    else process.env.RUNNER_TEMP = previous;
  }
});

void test("released-reader selection treats an unreadable marker as none only under the branch source", async () => {
  const { servedGenerationFeeds } = await import("./catalog-released-reader.mts");
  const h = harness();
  const broken = (() => Promise.reject(new Error("timeout"))) as unknown as typeof fetch;
  // The reader fetches anonymously into its own private repository.
  const reader = path.join(h.base, "reader.git");
  execFileSync("git", ["init", "--quiet", "--bare", reader]);
  git(reader, "remote", "add", "origin", h.remote);
  // No pages-state yet: the branch source serves, so this is no marker.
  assert.equal(await servedGenerationFeeds(reader, broken), null);
  genesis(h, startSite(h));
  assert.equal(await servedGenerationFeeds(reader, broken), null);
  // After the switch an unreadable marker stops selection.
  await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  await assert.rejects(servedGenerationFeeds(reader, broken), /timeout/u);
});

void test("walks read only back to the newest verifiable checkpoint", async () => {
  const h = harness();
  genesis(h, startSite(h));
  for (let v = 4; v < 10; v++)
    await produce(h, "catalog", (s) => catalogTree(s, v, { mode: "window" }));
  const state = (await h.read())!;
  const receipt = h.upload(
    "",
    { path: ".github/workflows/pages-deploy.yml" },
    `pages-deployed-${state.tip}`,
  ).ref;
  await recordCheckpoint(h.port, state.tip, receipt, () => h.read());
  for (let v = 10; v < 14; v++)
    await produce(h, "catalog", (s) => catalogTree(s, v, { mode: "window" }));
  // A window of 2 commits holds no checkpoint: the read grows until it does,
  // and the walk starts at the checkpoint, not at genesis.
  const read = await readState(h.port, { evidence: () => Promise.resolve(h.evidence), window: 2 });
  assert.equal(read!.walk.status, "verified");
  assert.equal(read!.walk.checkpoint, state.tip);
  assert.equal(read!.walk.length, 6);
  // Without any checkpoint the window grows back to genesis.
  const fresh = harness();
  genesis(fresh, startSite(fresh));
  for (let v = 4; v < 9; v++)
    await produce(fresh, "catalog", (s) => catalogTree(s, v, { mode: "window" }));
  const deep = await readState(fresh.port, {
    evidence: () => Promise.resolve(fresh.evidence),
    window: 2,
  });
  assert.equal(deep!.walk.status, "verified");
  assert.equal(deep!.walk.length, 6);
});

void test("a lost race within updates re-composes on the new tip", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const before = (await h.read())!;
  // Attempt 1 loses to another feed producer.
  await assert.rejects(
    produce(h, "updates", (s) => feeds(s, "0.1.0-preview.17"), {
      state: before,
      beforeAdvance: async () => {
        await produce(h, "updates", (s) => feeds(s, "0.1.0-preview.16", [], "0.1.0-preview.16"));
      },
    }),
    /PAGES_STATE_CONTENDED/u,
  );
  // Attempt 2 composes on the new tip and advances, keeping both changes.
  const second = await produce(h, "updates", (s) => {
    const beta = readJson<{ version: string }>(path.join(s, "updates/beta/latest.json")).version;
    feeds(s, "0.1.0-preview.17", [], beta);
  });
  assert.equal(second.result, "advanced");
  const site = mkdtempSync(path.join(h.base, "after-race-"));
  materialize((await h.read())!.base!.pointer, h.store, site);
  assert.equal(
    readJson<{ version: string }>(path.join(site, "updates/preview/latest.json")).version,
    "0.1.0-preview.17",
  );
  assert.equal(
    readJson<{ version: string }>(path.join(site, "updates/beta/latest.json")).version,
    "0.1.0-preview.16",
  );
});

void test("a rehearsal stages the unchanged tip for the workflow path and never advances", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const state = (await h.read())!;
  const site = mkdtempSync(path.join(h.base, "rehearsal-"));
  materialize(state.base!.pointer, h.store, site);
  const out = `${site}-out`;
  const staged = planStage({
    mode: "workflow",
    component: "catalog",
    site,
    state,
    git: h.port,
    run: { producer_run: 77, source_commit: h.head },
    legacyCommit: null,
    legacyParent: null,
    restorePin: null,
    out,
    rehearse: true,
  });
  assert.equal(staged.rehearsal, true);
  assert.deepEqual(staged.staged, ["catalog"]);
  const next = composeNext(state.base!.pointer, {
    kind: "advance",
    component: "catalog",
    facts: staged.facts,
    artifact: h.upload(out).ref,
    legacy_commit: null,
  });
  assert.equal(next.header.files_sha256, state.base!.pointer.header.files_sha256);
  assert.deepEqual(next.header.components, state.base!.pointer.header.components);
  assert.equal(next.header.previous, state.base!.pointer.generation);
  // A rehearsal of a changed tree, or under the branch source, is refused.
  catalogTree(site, 9, { mode: "window" });
  assert.throws(
    () =>
      planStage({
        mode: "workflow",
        component: "catalog",
        site,
        state,
        git: h.port,
        run: { producer_run: 77, source_commit: h.head },
        legacyCommit: null,
        legacyParent: null,
        restorePin: null,
        out,
        rehearse: true,
      }),
    /PAGES_REHEARSAL/u,
  );
});

void test("rehearse-verify checks the composed-from generation; a moved tip is raced, never failed", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const state = (await h.read())!;
  const from = state.base!.pointer.generation;
  const site = mkdtempSync(path.join(h.base, "rehearsal-"));
  materialize(state.base!.pointer, h.store, site);
  const out = `${site}-out`;
  const plan = (current: State, rehearseFrom: string) =>
    planStage({
      mode: "workflow",
      component: "catalog",
      site,
      state: current,
      git: h.port,
      run: { producer_run: 77, source_commit: h.head },
      legacyCommit: null,
      legacyParent: null,
      restorePin: null,
      out,
      rehearse: true,
      rehearseFrom,
    });
  const staged = plan(state, from);
  assert.equal(staged.base_generation, from);
  const { ref } = h.upload(out);
  // Another producer advances after staging: the verification still names the
  // generation the rehearsal composed from, and is clean.
  await produce(h, "updates", (s) => feeds(s, "0.1.0-preview.16", [], "0.1.0-preview.16"));
  const moved = (await h.read())!;
  assert.notEqual(moved.base!.pointer.generation, from);
  assert.deepEqual(verifyRehearsal(h.port, staged, ref, h.store).base, from);
  // Staging after the tip moved past the checkout is raced: nothing staged.
  const raced = plan(moved, from);
  assert.match(raced.rehearsal_raced ?? "", /moved from generation/u);
  assert.deepEqual(raced.staged, []);
  assert.throws(() => verifyRehearsal(h.port, raced, ref, h.store), /PAGES_REHEARSAL/u);
  // A corrupted upload fails: the download and component verification carry
  // the evidence (the recomposition alone is a consistency check).
  const corrupt = h.upload(out);
  writeFileSync(
    path.join(h.artifacts.get(corrupt.ref.artifact_id)!.files, "pages-component.json"),
    "{}",
  );
  assert.throws(() => verifyRehearsal(h.port, staged, corrupt.ref, h.store));
  // A stage naming a different base generation than its pointer commit fails.
  assert.throws(
    () => verifyRehearsal(h.port, { ...staged, base_generation: "f".repeat(64) }, ref, h.store),
    /PAGES_REHEARSAL/u,
  );
  // A rehearsal never advances, with or without --contended-ok.
  await assert.rejects(
    advanceOrReport(h.port, staged, ref, () => h.read(), true),
    /PAGES_REHEARSAL/u,
  );
});

void test("--contended-ok reports a lost race within the component; without it the attempt fails", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const before = (await h.read())!;
  const site = mkdtempSync(path.join(h.base, "contended-"));
  materialize(before.base!.pointer, h.store, site);
  feeds(site, "0.1.0-preview.17");
  const out = `${site}-out`;
  const staged = planStage({
    mode: "workflow",
    component: "updates",
    site,
    state: before,
    git: h.port,
    run: h.runFor(4242),
    legacyCommit: null,
    legacyParent: null,
    restorePin: null,
    out,
  });
  const { ref } = h.upload(out, { id: 4242 }, "pages-updates-4242");
  await produce(h, "updates", (s) => feeds(s, "0.1.0-preview.16", [], "0.1.0-preview.16"));
  const tip = h.port.tip();
  const options = { sleep: async () => {} };
  assert.deepEqual(await advanceOrReport(h.port, staged, ref, () => h.read(), true, options), {
    result: "contended",
  });
  await assert.rejects(
    advanceOrReport(h.port, staged, ref, () => h.read(), false, options),
    /PAGES_STATE_CONTENDED/u,
  );
  assert.equal(h.port.tip(), tip, "a contended attempt pushes nothing");
});

void test("sync-legacy after a flip-back syncs a real lagging gh-pages worktree once, and never reverts one ahead", async () => {
  const h = harness();
  const { pointer: g } = genesis(h, startSite(h));
  // gh-pages, frozen at the switch: a real worktree of the genesis tree.
  const ghPages = path.join(h.base, "gh-pages-tree");
  materialize(g, h.store, ghPages);
  execFileSync("git", ["init", "--quiet", "--initial-branch=gh-pages", ghPages]);
  git(ghPages, "add", "-A");
  git(ghPages, "commit", "--quiet", "-m", "Publish the official catalog");
  git(h.checkout, "fetch", "--quiet", ghPages, "+gh-pages:refs/remotes/origin/gh-pages");
  git(h.checkout, "config", "user.name", "Pages test");
  git(h.checkout, "config", "user.email", "pages@example.invalid");
  const site = path.join(h.base, "site-worktree");
  git(h.checkout, "worktree", "add", "--quiet", "--detach", site, "refs/remotes/origin/gh-pages");
  // Two workflow-era generations, then the flip-back.
  await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  await produce(h, "catalog", (s) => catalogTree(s, 5, { mode: "window" }));
  const tip = (await h.read())!.base!.pointer;
  const read = () => h.read();
  const none = async () => [] as string[];
  // A window too short to reach the genesis generation calls gh-pages diverged.
  await assert.rejects(syncLegacy(h.port, site, read, none, 1, h.store), /--chain-window/u);
  const synced = await syncLegacy(h.port, site, read, none, chainWindow, h.store);
  assert.deepEqual(synced, { synced: true, relation: "lagging", generation: tip.generation });
  assert.equal(
    git(site, "log", "-1", "--format=%s"),
    `Sync the served site from generation ${tip.generation}`,
  );
  const files = mkdtempSync(path.join(h.base, "tip-"));
  materialize(tip, h.store, files);
  const tracked = (root: string) =>
    listSite(root).map(([name, size, sha]) => `${name} ${size} ${sha}`);
  assert.deepEqual(tracked(site), tracked(files));
  // Already synced: nothing to write.
  const head = git(site, "rev-parse", "HEAD");
  assert.deepEqual(await syncLegacy(h.port, site, read, none, chainWindow, h.store), {
    synced: false,
    relation: "equal",
  });
  // A legacy producer pushed on top of the sync and its mirror failed:
  // gh-pages is ahead and is never reverted.
  catalogTree(site, 6, { mode: "window" });
  git(site, "add", "-A");
  git(site, "commit", "--quiet", "-m", "Publish the official catalog");
  const ahead = git(site, "rev-parse", "HEAD");
  assert.notEqual(ahead, head);
  assert.deepEqual(
    await syncLegacy(h.port, site, read, async () => [tip.generation], chainWindow, h.store),
    { synced: false, relation: "ahead" },
  );
  assert.equal(git(site, "rev-parse", "HEAD"), ahead);
  assert.ok(chainWindow <= walkBound);
});

void test("pages-deploy keeps maintenance off producer calls and guards lead-only operations", () => {
  type Job = {
    if?: string;
    concurrency?: { group?: string };
    steps?: { id?: string; run?: string }[];
  };
  const workflow = parse(readFileSync(".github/workflows/pages-deploy.yml", "utf8")) as {
    on: { workflow_call: { inputs: { called: { default: boolean } } } };
    jobs: Record<string, Job>;
  };
  // Inside a call, github.event_name is the caller's: an input tells calls apart.
  assert.equal(workflow.on.workflow_call.inputs.called.default, true);
  assert.match(workflow.jobs.refresh!.if!, /inputs\.called != true/u);
  assert.doesNotMatch(workflow.jobs.refresh!.if!, /event_name != 'workflow_call'/u);
  assert.equal(workflow.jobs.refresh!.concurrency?.group, "pages-maintenance");
  assert.equal(workflow.jobs.deploy!.concurrency?.group, "pages");
  for (const job of ["genesis", "restore"])
    assert.match(
      workflow.jobs[job]!.if!,
      /github\.actor_id == '43177418' && github\.triggering_actor == 'boburning'/u,
    );
  // The rehearsal is its own job, so the dry run's receipt and checkpoint
  // never depend on it (F9); it stages from the generation it checked out.
  const dry = workflow.jobs["dry-run"]!.steps!.map((step) => step.run ?? "").join("\n");
  assert.match(dry, /checkpoint --mode legacy/u);
  assert.doesNotMatch(dry, /rehearse/u);
  const rehearsal = workflow.jobs.rehearsal!;
  assert.match(rehearsal.if!, /needs\.dry-run\.result == 'success'/u);
  const steps = rehearsal.steps!.map((step) => step.run ?? "").join("\n");
  assert.match(steps, /checkout --mode workflow --site rehearsal/u);
  assert.match(steps, /--rehearse/u);
  assert.match(steps, /--generation "\$GENERATION"/u);
  assert.match(steps, /rehearse-verify/u);
  // Step 0.5: the Pages API read is a job result of its own.
  assert.match(workflow.jobs["pages-api"]!.steps![0]!.run!, /API read ok, no fallback/u);
  // The deploy group comment no longer calls a cancelled pending deploy harmless.
  assert.doesNotMatch(readFileSync(".github/workflows/pages-deploy.yml", "utf8"), /harmless/u);
});

void test("dependents of a producer-called deploy accept a cancelled deploy only after a containment readback", () => {
  type Job = { if?: string; steps?: { name?: string; if?: string; run?: string }[] };
  const jobs = (name: string) =>
    (
      parse(readFileSync(path.join(".github/workflows", name), "utf8")) as {
        jobs: Record<string, Job>;
      }
    ).jobs;
  for (const [name, job] of [
    ["catalog-publish.yml", "readback"],
    ["withdraw-release.yml", "release"],
  ] as const) {
    const dependent = jobs(name)[job]!;
    assert.match(dependent.if!, /needs\.deploy\.result == 'cancelled'/u, name);
    const proof = dependent.steps!.find((step) => step.run?.includes("readback --mode workflow"));
    assert.ok(proof, name);
    assert.equal(proof.if, "needs.deploy.result == 'cancelled'", name);
    assert.match(proof.run!, /--generation "\$GENERATION"/u);
  }
});

void test("producers keep the Pages API fallback visible and bound their generation steps", () => {
  type Step = {
    id?: string;
    run?: string;
    "timeout-minutes"?: number;
    uses?: string;
    name?: string;
    if?: string;
  };
  for (const [name, job] of [
    ["catalog-publish.yml", "publish"],
    ["app-release-build.yml", "publish"],
    ["withdraw-release.yml", "withdraw"],
  ] as const) {
    const text = readFileSync(path.join(".github/workflows", name), "utf8");
    assert.doesNotMatch(text, /mode=\$\(node scripts\/pages-site\.mts mode \|/u, name);
    assert.match(
      text,
      /node scripts\/pages-site\.mts mode \| tee "\$RUNNER_TEMP\/pages-mode\.out"/u,
      name,
    );
    const steps = (parse(text) as { jobs: Record<string, { steps: Step[] }> }).jobs[job]!.steps;
    const generations = steps.filter((step) => step.uses === "./.github/actions/pages-generation");
    assert.ok(generations.length > 0, name);
    for (const step of generations)
      assert.ok((step["timeout-minutes"] ?? 0) > 0, `${name} ${step.id}`);
  }
  const build = (
    parse(readFileSync(".github/workflows/app-release-build.yml", "utf8")) as {
      jobs: Record<string, { steps: Step[] }>;
    }
  ).jobs.publish!.steps;
  const feed = build.find((step) => step.id === "feed")!.run!;
  assert.match(feed, /changed\) ;;/u);
  assert.match(feed, /\*\) echo "::error::feed-write returned/u);
  const failure = build.find((step) =>
    step.name?.startsWith("Fail the run when the Pages mirror"),
  )!;
  assert.match(failure.if!, /steps\.feed\.outputs\.mode == 'legacy'/u);
});

// ---------------------------------------------------------------------------
// Fourth critical review of #9606 (findings 1-6)

/** A local GitHub REST stand-in: the Pages build type is read from `buildFile`
 * on every request, so a script under test can flip it mid-run. */
async function pagesApi(buildFile: string) {
  const { createServer } = await import("node:http");
  const calls: string[] = [];
  const server = createServer((request, response) => {
    calls.push(request.url ?? "");
    if (request.url?.endsWith("/pages")) {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ build_type: readFileSync(buildFile, "utf8").trim() }));
      return;
    }
    response.writeHead(404, { "content-type": "application/json" });
    response.end("{}");
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as { port: number };
  return { url: `http://127.0.0.1:${port}`, calls, close: () => server.close() };
}

async function runAsync(
  command: string,
  args: string[],
  options: { cwd: string; env: Record<string, string | undefined> },
) {
  const { execFile } = await import("node:child_process");
  return new Promise<{ status: number; output: string }>((resolve) => {
    execFile(command, args, { ...options, maxBuffer: 64 * 1024 ** 2 }, (error, stdout, stderr) =>
      resolve({
        status: error ? ((error as { code?: number }).code ?? 1) : 0,
        output: `${stdout}${stderr}`,
      }),
    );
  });
}

void test("the legacy gate reads the tip like the maintained reader: complete, digest-bound (finding 1)", async () => {
  const { tipEra, legacyGate } = await import("./pages-site.mts");
  const h = harness();
  assert.equal(tipEra(h.port), "absent");
  const legacy = () => Promise.resolve("legacy" as const);
  assert.deepEqual(await legacyGate(h.port, legacy, [0]), {
    allowed: true,
    build: "legacy",
    era: "absent",
  });
  const { pointer: g } = genesis(h, startSite(h));
  assert.equal(tipEra(h.port), "mirror");
  assert.equal((await legacyGate(h.port, legacy, [0])).allowed, true);
  // The Actions source never authorizes the write, and neither does an
  // unreadable API: a mirror-era tip persists right after the switch, so it
  // is no evidence of the branch source.
  assert.equal(
    (await legacyGate(h.port, () => Promise.resolve("workflow" as const), [0])).allowed,
    false,
  );
  const failing = () => Promise.reject(new Error("502"));
  assert.deepEqual(await legacyGate(h.port, failing, [0]), {
    allowed: false,
    build: "unreadable",
    era: "mirror",
  });
  // A partial pointer that only carries a string legacy_commit is malformed.
  const genesisTip = h.port.tip()!;
  const partial = h.port.commit(
    genesisTip,
    JSON.stringify({ legacy_commit: "1".repeat(40) }),
    "partial",
  );
  assert.ok(h.port.push(partial));
  assert.equal(tipEra(h.port), "unknown");
  assert.equal((await legacyGate(h.port, legacy, [0])).allowed, false);
  // A complete pointer whose header digest differs from its generation.
  const forged = forge(h, partial, { ...g, generation: "f".repeat(64) });
  assert.ok(forged);
  assert.equal(tipEra(h.port), "unknown");
  // A workflow-era tip needs sync-legacy, so it is refused too.
  const fresh = harness();
  genesis(fresh, startSite(fresh));
  await produce(fresh, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  assert.equal(tipEra(fresh.port), "workflow");
  assert.equal((await legacyGate(fresh.port, legacy, [0])).allowed, false);
  // An unreadable API never authorizes a write over a workflow-era tip.
  assert.equal((await legacyGate(fresh.port, failing, [0])).allowed, false);
});

void test("containment never follows an edge whose generation digest does not verify (finding 3)", async () => {
  const h = harness();
  genesis(h, startSite(h));
  const first = await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  const second = await produce(h, "catalog", (s) => catalogTree(s, 5, { mode: "window" }));
  const tip = h.port.tip()!;
  const top = parsePointer(h.port.history(tip, 1)[0]!.text);
  assert.equal(chainContains(h.port, tip, second.generation, first.generation), true);
  // A forged pointer names a generation it does not hash to, claiming the
  // first generation as its predecessor.
  const claimed = "e".repeat(64);
  forge(h, tip, {
    ...top,
    generation: claimed,
    header: { ...top.header, previous: first.generation },
  });
  assert.equal(chainContains(h.port, h.port.tip()!, claimed, first.generation), false);
  assert.equal(chainContains(h.port, h.port.tip()!, claimed, claimed), true);
});

void test("the real REST adapter keeps a budget deferral typed through the legacy stage (finding 4)", async () => {
  const h = harness();
  genesis(h, startSite(h));
  await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  const temp = mkdtempSync(path.join(h.base, "runner-"));
  const build = path.join(temp, "build");
  writeFileSync(build, "legacy");
  const api = await pagesApi(build);
  try {
    const site = mkdtempSync(path.join(h.base, "stage-site-"));
    const env = {
      ...process.env,
      GITHUB_API_URL: api.url,
      GH_TOKEN: "x",
      RUNNER_TEMP: temp,
      GITHUB_OUTPUT: path.join(temp, "output"),
      PORTCOVE_PAGES_EVIDENCE_BUDGET: "1",
    };
    const result = await runAsync(
      process.execPath,
      [
        path.resolve(import.meta.dirname, "pages-site.mts"),
        "stage",
        "--mode",
        "legacy",
        "--component",
        "catalog",
        "--site",
        site,
        "--out",
        path.join(temp, "out"),
        "--staged",
        path.join(temp, "staged.json"),
      ],
      { cwd: h.checkout, env },
    );
    assert.equal(result.status, 0, result.output);
    // Typed: parity `deferred` (red after the publication), not `unavailable`.
    assert.match(readFileSync(path.join(temp, "output"), "utf8"), /^parity=deferred$/mu);
    assert.match(result.output, /title=Pages parity deferred::POINTER_EVIDENCE_DEFERRED/u);
    assert.equal(api.calls.length, 1, "one admitted call, the next refused");
  } finally {
    api.close();
  }
});

void test("a reviewed skip is honoured only on evidence actually read, never on unread evidence (findings 6, 8)", async () => {
  const h = harness();
  genesis(h, startSite(h));
  await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
  await produce(h, "catalog", (s) => catalogTree(s, 40, { mode: "window" }));
  const skipped = h.port.tip()!;
  const skippedRun = parsePointer(h.port.history(skipped, 1)[0]!.text).artifacts.catalog.run_id;
  const api = (pathname: string) => {
    const artifact = /\/actions\/artifacts\/(\d+)$/u.exec(pathname);
    if (artifact) {
      const value = h.artifacts.get(Number(artifact[1]));
      return Promise.resolve(
        value ? { ...value, files: undefined, workflow_run: { id: value.run_id } } : null,
      );
    }
    const run = /\/actions\/runs\/(\d+)$/u.exec(pathname);
    if (run) return Promise.resolve(h.runs.get(Number(run[1])) ?? null);
    return Promise.resolve(null);
  };
  let job = 0;
  let calls = 0;
  const counted = (pathname: string) => {
    calls += 1;
    return api(pathname);
  };
  const read = (limit: number) =>
    readState(h.port, {
      skipListAt: "refs/remotes/origin/main",
      evidence: (chain, { skip }) =>
        collectEvidence(chain, {
          budget: new ApiBudget(limit, path.join(h.base, `skip-job-${++job}.json`)),
          api: counted,
          served: () => Promise.resolve(null),
          cacheFile: path.join(h.base, `skip-job-${job}-cache.json`),
          skip,
        }),
    });
  // A lead-reviewed skip of the newest commit lands on main.
  write(
    h.checkout,
    "release/pages-skip.json",
    JSON.stringify({ schema_version: 1, skip: [{ commit: skipped, reason: "lost run" }] }),
  );
  h.mainCommit();
  // 1. Its evidence is still available: the skip is not used and the commit
  //    verifies, so no repair can drop it.
  calls = 0;
  const available = (await read(1000))!;
  assert.equal(available.walk.status, "verified");
  const full = calls;
  // 2. The run is really gone and the budget can read that: verified absence,
  //    so the reviewed repair is proposed.
  h.runs.delete(skippedRun);
  const repair = (await read(full))!;
  assert.equal(repair.walk.status, "repair");
  assert.deepEqual(repair.walk.status === "repair" ? repair.walk.skipped : [], [skipped]);
  // 3. The budget covers everything but the skipped commit's evidence: that
  //    evidence stays unread, and an unread skip is a typed deferral, never a
  //    repair.
  calls = 0;
  await read(1000);
  const withAbsence = calls;
  for (let limit = withAbsence - 1; limit > 0; limit--) {
    const result = await read(limit).then(
      (state) => state!.walk.status,
      (error: unknown) => (error instanceof Error ? error.message : String(error)),
    );
    assert.notEqual(result, "repair", `limit ${limit}`);
  }
  await assert.rejects(read(withAbsence - 1), /POINTER_EVIDENCE_DEFERRED/u);
});

void test("the helperless push loop re-authorizes every attempt against its base (finding 2)", async () => {
  type Step = { id?: string; run?: string };
  const steps = (
    parse(readFileSync(".github/workflows/catalog-publish.yml", "utf8")) as {
      jobs: { publish: { steps: Step[] } };
    }
  ).jobs.publish.steps;
  const route = steps.find((step) => step.id === "route")!.run!;
  const publish = steps.find((step) => step.id === "publish")!.run!;
  const loop = /for attempt in 1 2 3 4; do[\s\S]*?\n {0}done\n/u.exec(publish)?.[0];
  assert.ok(loop, "the publish step's push loop");
  assert.match(
    loop,
    /legacy-gate \\\n\s+--base "\$\(git rev-parse refs\/remotes\/origin\/gh-pages\)"/u,
  );
  const controller = path.resolve(import.meta.dirname, "..");
  const scenario = async (flip: "none" | "api" | "pointer") => {
    const h = harness();
    genesis(h, startSite(h));
    const mirror = h.port.tip()!;
    let workflowEra = "";
    if (flip === "pointer") {
      // A workflow-era successor, held back until the first attempt.
      await produce(h, "catalog", (s) => catalogTree(s, 4, { mode: "window" }));
      workflowEra = h.port.tip()!;
      git(h.checkout, "push", "--quiet", "--force", "origin", `${mirror}:refs/heads/pages-state`);
    }
    // gh-pages on the remote, and a second writer's clone.
    const other = path.join(h.base, "other");
    execFileSync("git", ["clone", "--quiet", h.remote, other]);
    git(other, "checkout", "--quiet", "--orphan", "gh-pages");
    git(other, "rm", "-r", "--quiet", "--cached", "--ignore-unmatch", ".");
    writeFileSync(path.join(other, "index.html"), "served\n");
    git(other, "add", "index.html");
    git(
      other,
      "-c",
      "user.name=t",
      "-c",
      "user.email=t@example.invalid",
      "commit",
      "--quiet",
      "-m",
      "base",
    );
    git(other, "push", "--quiet", "origin", "gh-pages");
    const temp = mkdtempSync(path.join(h.base, "runner-"));
    const build = path.join(temp, "build");
    writeFileSync(build, "legacy");
    const api = await pagesApi(build);
    const env = {
      ...process.env,
      GITHUB_API_URL: api.url,
      GH_TOKEN: "x",
      RUNNER_TEMP: temp,
      GITHUB_OUTPUT: path.join(temp, "output"),
      PAGES_HELPERS: "false",
      PAGES_CONTROLLER: controller,
      COMMIT: "c".repeat(40),
      GIT_AUTHOR_NAME: "t",
      GIT_AUTHOR_EMAIL: "t@example.invalid",
      GIT_COMMITTER_NAME: "t",
      GIT_COMMITTER_EMAIL: "t@example.invalid",
    };
    try {
      writeFileSync(env.GITHUB_OUTPUT, "");
      const routed = await runAsync("bash", ["-e", "-c", route], { cwd: h.checkout, env });
      assert.equal(routed.status, 0, routed.output);
      assert.match(readFileSync(env.GITHUB_OUTPUT, "utf8"), /^mode=legacy$/mu);
      // The first attempt loses its push to another writer while the route
      // changes; the second attempt must re-check and stop before writing.
      const competing = [
        `git -C ${JSON.stringify(other)} -c user.name=t -c user.email=t@example.invalid commit --quiet --allow-empty -m competing`,
        `git -C ${JSON.stringify(other)} push --quiet origin gh-pages`,
        flip === "api" ? `printf workflow > ${JSON.stringify(build)}` : "",
        flip === "pointer" ? `git push --quiet origin ${workflowEra}:refs/heads/pages-state` : "",
      ].join("\n");
      const script = [
        "set -euo pipefail",
        "attempts=0",
        "stage_catalog() {",
        "  attempts=$((attempts + 1))",
        '  printf "%s\\n" "$attempts" > site/catalog-stub.txt',
        "  git -C site add catalog-stub.txt",
        flip === "none" ? "" : `  if [ "$attempts" = 1 ]; then\n${competing}\n  fi`,
        "}",
        loop,
        'echo "::error::Could not publish the catalog to gh-pages"; exit 1',
      ].join("\n");
      const result = await runAsync("bash", ["-c", script], { cwd: h.checkout, env });
      git(other, "fetch", "--quiet", "origin", "gh-pages");
      const subject = git(other, "log", "-1", "--format=%s", "FETCH_HEAD").trim();
      return { result, subject };
    } finally {
      api.close();
    }
  };
  // No change: the gate passes and the catalog is published as before.
  const clean = await scenario("none");
  assert.equal(clean.result.status, 0, clean.result.output);
  assert.match(
    clean.result.output,
    /Pages legacy gate: branch source, mirror pages-state tip, fetched gh-pages head [0-9a-f]{40}/u,
  );
  // The Pages source switched during the retry: stop, nothing written.
  const api = await scenario("api");
  assert.equal(api.result.status, 1, api.result.output);
  assert.match(api.result.output, /PAGES_LEGACY_GATE: .*Pages source is workflow/u);
  assert.equal(api.subject, "competing");
  // pages-state became workflow-era during the retry: stop, nothing written.
  const pointer = await scenario("pointer");
  assert.equal(pointer.result.status, 1, pointer.result.output);
  assert.match(pointer.result.output, /PAGES_LEGACY_GATE: .*workflow pages-state tip/u);
  assert.equal(pointer.subject, "competing");
});

void test("every curl attempt is charged, so retries cannot exceed the budget (finding 5)", async () => {
  const base = mkdtempSync(path.join(os.tmpdir(), "pages-curl-budget-"));
  const bin = path.join(base, "bin");
  mkdirSync(bin);
  const count = path.join(base, "count");
  writeFileSync(count, "");
  // A transient failure on every attempt.
  writeFileSync(path.join(bin, "curl"), `#!/bin/sh\necho x >> ${JSON.stringify(count)}\nexit 7\n`, {
    mode: 0o755,
  });
  const module = path.resolve(import.meta.dirname, "pages-site.mts");
  const result = await runAsync(
    process.execPath,
    [
      "--input-type=module",
      "-e",
      `const { curlApi } = await import(${JSON.stringify(module)}); curlApi("the probe", ["-fsS", "http://127.0.0.1:9/"]);`,
    ],
    {
      cwd: base,
      env: {
        ...process.env,
        PATH: `${bin}:${process.env.PATH}`,
        RUNNER_TEMP: base,
        PORTCOVE_PAGES_EVIDENCE_BUDGET: "2",
      },
    },
  );
  // Two admitted attempts reach curl; the third is refused before it runs.
  assert.notEqual(result.status, 0);
  assert.match(result.output, /POINTER_EVIDENCE_DEFERRED: .*the probe \(attempt 3\)/u);
  assert.equal(readFileSync(count, "utf8").trim().split("\n").length, 2);
  assert.deepEqual(readJson<{ calls: number }>(path.join(base, "pages-api-budget.json")), {
    calls: 2,
  });
  rmSync(base, { recursive: true, force: true });
});

void test("a pin reserves its publication, keeps a pin that published, and surfaces an unknown state (findings 7, 9)", async () => {
  const { createServer } = await import("node:http");
  const calls: string[] = [];
  // How the fake API answers: an explicit refusal, a lost response after the
  // change applied, or a server error.
  let upload: "ok" | "refuse" | "error" = "ok";
  let patch: "ok" | "lost" = "ok";
  let create: "ok" | "lost" | "malformed" = "ok";
  let readBack: "ok" | "error" | "no-draft" | "wrong-tag" = "ok";
  const tag = `pages-pin-${"a".repeat(16)}`;
  let published = false;
  const server = createServer((request, response) => {
    const route = `${request.method} ${(request.url ?? "").split("?")[0]}`;
    calls.push(route);
    request.resume();
    request.on("end", () => {
      const json = (status: number, body: unknown) => {
        response.writeHead(status, { "content-type": "application/json" });
        response.end(JSON.stringify(body));
      };
      if (route === "POST /repos/boburning/portcove/releases") {
        const { port } = server.address() as { port: number };
        published = false;
        if (create === "lost") request.socket.destroy();
        else if (create === "malformed") json(201, { upload_url: "x" });
        else
          json(201, {
            id: 7,
            tag_name: tag,
            upload_url: `http://127.0.0.1:${port}/uploads/7/assets{?name,label}`,
          });
      } else if (route === "POST /uploads/7/assets") {
        json(upload === "ok" ? 201 : upload === "refuse" ? 422 : 502, {});
      } else if (route === "PATCH /repos/boburning/portcove/releases/7") {
        published = true;
        if (patch === "lost") request.socket.destroy();
        else json(200, {});
      } else if (route === "GET /repos/boburning/portcove/releases/7") {
        if (readBack === "error") json(503, {});
        else if (readBack === "no-draft") json(200, { id: 7, tag_name: tag });
        else if (readBack === "wrong-tag") json(200, { id: 7, tag_name: "other", draft: true });
        else json(200, { id: 7, tag_name: tag, draft: !published });
      } else if (route === "DELETE /repos/boburning/portcove/releases/7") {
        response.writeHead(204);
        response.end();
      } else json(404, {});
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as { port: number };
  const module = path.resolve(import.meta.dirname, "pages-site.mts");
  const base = mkdtempSync(path.join(os.tmpdir(), "pages-pin-budget-"));
  const archive = path.join(base, "generation.tar.gz");
  writeFileSync(archive, "archive");
  const publish = async (left = 5) => {
    calls.length = 0;
    const temp = mkdtempSync(path.join(base, "job-"));
    writeFileSync(path.join(temp, "pages-api-budget.json"), JSON.stringify({ calls: 10 - left }));
    return runAsync(
      process.execPath,
      [
        "--input-type=module",
        "-e",
        `const m = await import(${JSON.stringify(module)}); try { console.log("result=" + await m.publishPin(${JSON.stringify("a".repeat(64))}, ${JSON.stringify(archive)}, "<!-- m -->", "note")); } catch (error) { console.log("error=" + error.constructor.name + ": " + error.message); process.exitCode = 1; }`,
      ],
      {
        cwd: base,
        env: {
          ...process.env,
          GITHUB_API_URL: `http://127.0.0.1:${port}`,
          GH_TOKEN: "x",
          RUNNER_TEMP: temp,
          PORTCOVE_PAGES_EVIDENCE_BUDGET: "10",
        },
      },
    );
  };
  const draft = "POST /repos/boburning/portcove/releases";
  const asset = "POST /uploads/7/assets";
  const publishCall = "PATCH /repos/boburning/portcove/releases/7";
  const get = "GET /repos/boburning/portcove/releases/7";
  const remove = "DELETE /repos/boburning/portcove/releases/7";
  try {
    // Near the limit: four calls left of the five a pin may need. No draft.
    const near = await publish(4);
    assert.match(
      near.output,
      /POINTER_EVIDENCE_DEFERRED: the pin of a{64} needs 5 GitHub API calls and this job has 4 of 10 left/u,
    );
    assert.deepEqual(calls, []);
    // Success: draft, asset, publish.
    const done = await publish();
    assert.match(done.output, /result=published/u);
    assert.deepEqual(calls, [draft, asset, publishCall]);
    // Explicit refusal (422): nothing applied, so the draft is deleted at once.
    upload = "refuse";
    const refused = await publish();
    assert.match(refused.output, /error=ApiRefusal: .*returned 422/u);
    assert.deepEqual(calls, [draft, asset, remove]);
    // Ambiguous (502 on upload): read back; still a draft, so it is deleted.
    upload = "error";
    const failed = await publish();
    assert.match(failed.output, /error=Error: .*returned 502/u);
    assert.deepEqual(calls, [draft, asset, get, remove]);
    // Ambiguous (the publish response is lost after it applied): read back
    // published, so the pin is kept and nothing is deleted.
    upload = "ok";
    patch = "lost";
    const kept = await publish();
    assert.equal(kept.status, 0, kept.output);
    assert.match(kept.output, /reads back published; it is kept/u);
    assert.match(kept.output, /result=published/u);
    assert.deepEqual(calls, [draft, asset, publishCall, get]);
    // Ambiguous and the read-back fails: neither kept nor deleted, surfaced.
    readBack = "error";
    const unknown = await publish();
    assert.match(
      unknown.output,
      /error=PinUncertain: .*could not be read back.*neither kept nor deleted/u,
    );
    assert.deepEqual(calls, [draft, asset, publishCall, get]);
    // Ambiguous, and the read-back lacks an explicit draft state, or names
    // another tag: cleanup is deferred, nothing is deleted.
    patch = "ok";
    upload = "error";
    for (const state of ["no-draft", "wrong-tag"] as const) {
      readBack = state;
      const deferred = await publish();
      assert.match(
        deferred.output,
        /error=PinUncertain: .*without a matching ID, tag and draft state; cleanup is deferred/u,
        state,
      );
      assert.deepEqual(calls, [draft, asset, get], state);
    }
    // The draft's creation itself is ambiguous: surfaced with the tag to
    // reconcile, and nothing else is attempted.
    upload = "ok";
    readBack = "ok";
    create = "lost";
    const lost = await publish();
    assert.match(
      lost.output,
      new RegExp(
        `error=PinUncertain: .*a draft for tag ${tag} may exist and must be reconciled`,
        "u",
      ),
    );
    assert.deepEqual(calls, [draft]);
    create = "malformed";
    const malformed = await publish();
    assert.match(
      malformed.output,
      new RegExp(
        `error=PinUncertain: .*no matching ID and tag; a draft for tag ${tag} must be reconciled`,
        "u",
      ),
    );
    assert.deepEqual(calls, [draft]);
  } finally {
    server.close();
    rmSync(base, { recursive: true, force: true });
  }
  // pin-sync fails the job on a deferral or an uncertain pin.
  assert.match(
    readFileSync(module, "utf8"),
    /error\.code === "POINTER_EVIDENCE_DEFERRED"\) \|\|\s+error instanceof PinUncertain\s+\)\s+throw error;/u,
  );
});
