import type { AuthoredListing, AuthoredPort } from "./catalog-authoring.mts";
import {
  record as fixtureRecord,
  records as fixtureRecords,
  requiredFixture,
} from "./fixtures/catalog-generator-fixtures.mts";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { gzipSync } from "node:zlib";
import { existsSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { overlayCatalogPages } from "./catalog-pages-overlay.mts";
import { fileURLToPath } from "node:url";
import { parse } from "yaml";
import { observePinnedCatalog } from "./catalog-publication-continuation.mts";
import {
  assemblyConfig,
  bundleTargets,
  contextConfig,
  copyPriorRepository,
  inspectionReport,
  newestGreen,
  planPublication,
  priorVersions,
  publishedAt,
  publishedTargets,
  renewalDue,
  sameTargets,
  scheduledMediaPending,
  signConfig,
  treeDigest,
  limitSignerHistory,
  stageHistoryObjects,
} from "./catalog-publish.mts";
import {
  describeCatalogPublication,
  LateReadbackFailure,
  verifyCatalogPublicationLive,
} from "./catalog-publication-receipt.mts";

const overlaySha256 = (bytes: string) => createHash("sha256").update(bytes).digest("hex");
const overlayTimestamp = "metadata/timestamp.json";
const priorMetadata = "metadata/1.official-definitions.json";
const addedMetadata = "metadata/2.official-definitions.json";
const priorTarget = `targets/${overlaySha256("historic")}.policy/official/catalog.listings.json`;

function overlayFile(root: string, target: string, bytes: string) {
  const destination = path.join(root, target);
  mkdirSync(path.dirname(destination), { recursive: true });
  writeFileSync(destination, bytes);
}

function overlayReport(entries: Record<string, string>) {
  const timestamp = entries[overlayTimestamp];
  assert.ok(timestamp);
  const files = Object.entries(entries).map(([target, bytes]) => ({
    target,
    bytes: Buffer.byteLength(bytes),
    sha256: overlaySha256(bytes),
  }));
  return {
    schema_version: 1,
    authority: "none",
    files,
    repository_sha256: overlaySha256(JSON.stringify(files)),
    timestamp_sha256: overlaySha256(timestamp),
  };
}

void test("Pages overlay reuses retained immutable files and writes only the generation delta", async (t) => {
  const root = mkdtempSync(path.join(os.tmpdir(), "catalog-pages-overlay-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const prior = path.join(root, "prior");
  const next = path.join(root, "repository");
  overlayFile(prior, priorMetadata, "retained metadata");
  overlayFile(prior, priorTarget, "historic");
  overlayFile(prior, overlayTimestamp, "old");
  overlayFile(prior, "browse/retired.html", "retired browse page");
  overlayFile(next, addedMetadata, "new role");
  overlayFile(next, overlayTimestamp, "successor");
  overlayFile(next, "browse/index.html", "browse");
  // Retained bodies need no second read from the assembled copy.
  const result = await overlayCatalogPages(
    prior,
    treeDigest(prior),
    next,
    overlayReport({
      [priorMetadata]: "retained metadata",
      [priorTarget]: "historic",
      [addedMetadata]: "new role",
      [overlayTimestamp]: "successor",
    }),
  );
  const { retention, ...staged } = result;
  assert.deepEqual(staged, {
    changed: [addedMetadata, overlayTimestamp],
    removed: [],
    retainedBytes: 25,
    writtenBytes: 17,
  });
  // Body retention is off by default: nothing is pruned and no ledger is served.
  assert.equal(retention.mode, "all");
  assert.equal(retention.ledger, null);
  assert.deepEqual(retention.pruned, { bodies: 0, bytes: 0 });
  assert.equal(readFileSync(path.join(prior, priorTarget), "utf8"), "historic");
  assert.equal(readFileSync(path.join(prior, overlayTimestamp), "utf8"), "successor");
  assert.equal(readFileSync(path.join(prior, "browse/index.html"), "utf8"), "browse");
  assert.equal(existsSync(path.join(prior, "browse/retired.html")), false);
});

void test("Pages overlay refuses stale input, missing history, immutable replacement and changed assembly", async (t) => {
  const root = mkdtempSync(path.join(os.tmpdir(), "catalog-pages-overlay-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const prior = path.join(root, "prior");
  const next = path.join(root, "repository");
  overlayFile(prior, priorTarget, "historic");
  overlayFile(prior, overlayTimestamp, "old");
  overlayFile(next, overlayTimestamp, "corrupted");
  overlayFile(next, "browse/index.html", "browse");
  overlayFile(prior, priorMetadata, "retained metadata");
  const baseline = treeDigest(prior);
  const expected = overlayReport({
    [priorMetadata]: "retained metadata",
    [priorTarget]: "historic",
    [overlayTimestamp]: "successor",
  });
  await assert.rejects(
    overlayCatalogPages(prior, "0".repeat(64), next, expected),
    /changed since/u,
  );
  await assert.rejects(
    overlayCatalogPages(prior, baseline, next, overlayReport({ [overlayTimestamp]: "successor" })),
    /omits retained file/u,
  );
  await assert.rejects(
    overlayCatalogPages(
      prior,
      baseline,
      next,
      overlayReport({
        [priorMetadata]: "replacement metadata",
        [priorTarget]: "historic",
        [overlayTimestamp]: "successor",
      }),
    ),
    /replaces an immutable file/u,
  );
  await assert.rejects(
    overlayCatalogPages(prior, baseline, next, expected),
    /differs from receipt/u,
  );
  assert.equal(treeDigest(prior), baseline);
});

void test("signer inputs contain only live TUF files and two addressed history objects", (t) => {
  const work = mkdtempSync(path.join(os.tmpdir(), "catalog-thin-inputs-"));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  const prior = path.join(work, "prior");
  const history = path.join(work, "history");
  const object = (body: string) => ({
    bytes: Buffer.byteLength(body),
    sha256: overlaySha256(body),
  });
  const tip = JSON.stringify({ files: [] });
  const active = JSON.stringify({ tip: object(tip) });
  const pointer = JSON.stringify({ active: object(active) });
  const logical = "policy/official/catalog.history-checkpoint.json";
  const pointerSha = overlaySha256(pointer);
  overlayFile(work, "plan.json", JSON.stringify({ schema_version: 1, history: "segmented" }));
  overlayFile(work, "root.json", JSON.stringify({ signed: { version: 1 } }));
  overlayFile(
    prior,
    "metadata/timestamp.json",
    JSON.stringify({
      signed: { version: 2, meta: { "snapshot.json": { version: 2 } } },
    }),
  );
  overlayFile(
    prior,
    "metadata/2.snapshot.json",
    JSON.stringify({
      signed: {
        meta: {
          "targets.json": { version: 1 },
          "official-definitions.json": { version: 2 },
          "official-policy.json": { version: 2 },
        },
      },
    }),
  );
  overlayFile(prior, "metadata/1.root.json", "root");
  overlayFile(prior, "metadata/1.targets.json", "targets");
  overlayFile(
    prior,
    "metadata/2.official-definitions.json",
    JSON.stringify({ signed: { targets: {} } }),
  );
  overlayFile(
    prior,
    "metadata/2.official-policy.json",
    JSON.stringify({
      signed: { targets: { [logical]: { hashes: { sha256: pointerSha } } } },
    }),
  );
  overlayFile(prior, `targets/${pointerSha}.${logical}`, pointer);
  overlayFile(prior, "metadata/1.snapshot.json", "earlier snapshot");
  for (const bytes of [tip, active, "earlier history object"]) {
    overlayFile(history, `sha256/${overlaySha256(bytes)}.json`, bytes);
  }
  limitSignerHistory(work);
  assert.equal(existsSync(path.join(prior, "metadata/1.snapshot.json")), false);
  assert.equal(readFileSync(path.join(prior, `targets/${pointerSha}.${logical}`), "utf8"), pointer);
  assert.equal(
    existsSync(path.join(history, `sha256/${overlaySha256("earlier history object")}.json`)),
    false,
  );
  assert.equal(readFileSync(path.join(history, `sha256/${overlaySha256(tip)}.json`), "utf8"), tip);
});

void test("history staging is append-only and refuses stale publish custody", (t) => {
  const work = mkdtempSync(path.join(os.tmpdir(), "catalog-history-stage-"));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  const source = path.join(work, "next");
  const destination = path.join(work, "prior");
  const old = `sha256/${overlaySha256("earlier")}.json`;
  const next = `sha256/${overlaySha256("successor")}.json`;
  overlayFile(destination, old, "earlier");
  overlayFile(source, next, "successor");
  const guard = treeDigest(destination);
  assert.deepEqual(stageHistoryObjects(source, destination, guard), [next]);
  assert.equal(readFileSync(path.join(destination, old), "utf8"), "earlier");
  assert.throws(() => stageHistoryObjects(source, destination, guard), /changed since/u);
  assert.deepEqual(stageHistoryObjects(source, destination, treeDigest(destination)), []);
  overlayFile(source, next, "different");
  assert.throws(
    () => stageHistoryObjects(source, destination, treeDigest(destination)),
    /immutable bounds/u,
  );
});

void test("public browsing stays inside whole-tree concurrency identity but outside signer prior repository", (t) => {
  const root = temp(t),
    prior = path.join(root, "prior"),
    tuf = path.join(root, "tuf");
  site(prior, {});
  put(prior, "targets/data.json", "immutable target");
  put(prior, "browse/index.html", "<h1>Development catalog</h1>");
  put(prior, "objects/sha256/" + "a".repeat(64) + ".jsonl.gz", "listing object");
  const before = treeDigest(prior);
  copyPriorRepository(prior, tuf);
  assert.equal(existsSync(path.join(tuf, "browse")), false);
  // Listing manifest objects are served extras, never repository content.
  assert.equal(existsSync(path.join(tuf, "objects")), false);
  assert.equal(readFileSync(path.join(tuf, "targets/data.json"), "utf8"), "immutable target");
  assert.equal(
    readFileSync(path.join(tuf, "metadata/timestamp.json"), "utf8"),
    readFileSync(path.join(prior, "metadata/timestamp.json"), "utf8"),
  );
  put(prior, "browse/index.html", "<h1>Changed visitor pages</h1>");
  assert.notEqual(treeDigest(prior), before);
});

// Windows System32 bash.exe launches WSL instead of the Git checkout shell.
const workflowBash = process.platform === "win32" ? "C:/Program Files/Git/bin/bash.exe" : "bash";

const root = fileURLToPath(new URL("../", import.meta.url));
const workflows = path.join(root, ".github", "workflows");

function temp(t: test.TestContext) {
  const dir = mkdtempSync(path.join(os.tmpdir(), "catalog-publish-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}
function put(dir: string, name: string, value: unknown) {
  mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
  writeFileSync(path.join(dir, name), typeof value === "string" ? value : JSON.stringify(value));
}
function site(dir: string, targets: Record<string, string>) {
  put(dir, "metadata/timestamp.json", {
    signed: { version: 9, meta: { "snapshot.json": { version: 7 } } },
  });
  put(dir, "metadata/7.snapshot.json", {
    signed: {
      version: 7,
      meta: {
        "targets.json": { version: 1 },
        "official-definitions.json": { version: 5 },
        "official-policy.json": { version: 4 },
      },
    },
  });
  const entries = (prefix: boolean) =>
    Object.fromEntries(
      Object.entries(targets)
        .filter(([name]) => name.startsWith("policy/") === prefix)
        .map(([name, sha]) => [name, { length: 1, hashes: { sha256: sha } }]),
    );
  put(dir, "metadata/5.official-definitions.json", { signed: { targets: entries(false) } });
  put(dir, "metadata/4.official-policy.json", { signed: { targets: entries(true) } });
}

function receiptSite(
  dir: string,
  rows: { id: string; revision: number }[],
  policyRevision: number,
  listing: string,
) {
  const targets: Record<string, string> = {};
  const digest = (text: string) => createHash("sha256").update(text).digest("hex");
  const payload = (target: string, value: unknown) => {
    const body = JSON.stringify(value);
    const sha = digest(body);
    if (!target) target = `sha256/${sha}.json`;
    targets[target] = sha;
    put(dir, `targets/${sha}.${target}`, body);
    return { target, sha };
  };
  const contents = payload("", { catalog: "unchanged projection" });
  const entries = rows.map(({ id, revision }) => ({
    id,
    revision,
    ...payload("", {
      namespace: "official",
      stable_id: id,
      revision,
      source_contracts: [contents.target],
      execution_contract: contents.target,
      persistence_contract: contents.target,
      artifact_bindings: [],
      evidence_references: [],
    }),
  }));
  const index = payload("definitions/index.json", {
    index_schema: 1,
    definitions: entries.map(({ id, revision, target }) => ({
      namespace: "official",
      stable_id: id,
      revision,
      target,
    })),
  });
  for (const { id, revision, sha } of entries) {
    const policy = payload(`policy/official/${id}.json`, {
      policy_revision: policyRevision,
      grant_id: `reviewed-${id}`,
      decision: { definition_revision: revision, definition_sha256: sha, index_sha256: index.sha },
    });
    payload(`policy/official/${id}.launch.json`, {
      revision: policyRevision,
      policy_sha256: policy.sha,
      assessments: [],
    });
  }
  payload("policy/official/catalog.listings.json", { listing });
  site(dir, targets);
}

void test("catalog publication readback distinguishes initial, revised, retained rebind and descriptive change", async (t) => {
  const dir = temp(t);
  const prior = path.join(dir, "prior");
  const next = path.join(dir, "next");
  const descriptive = path.join(dir, "descriptive");
  receiptSite(
    prior,
    [
      { id: "chameleon", revision: 1 },
      { id: "revised", revision: 1 },
    ],
    1,
    "old",
  );
  const nextRows = [
    { id: "chameleon", revision: 1 },
    { id: "new-entry", revision: 1 },
    { id: "revised", revision: 2 },
  ];
  receiptSite(next, nextRows, 2, "new");
  receiptSite(descriptive, nextRows, 2, "descriptive refresh");
  const change = await describeCatalogPublication(prior, next);
  assert.deepEqual(
    change.changes.map(({ id, kind }) => [id, kind]),
    [
      ["chameleon", "retained-index-rebind"],
      ["new-entry", "initial"],
      ["revised", "revised"],
    ],
  );
  assert.equal(change.listingChanged, true);
  assert.deepEqual(change.changes[0]?.prior?.entry, change.changes[0]?.published?.entry);
  assert.notDeepEqual(change.changes[0]?.prior?.policy, change.changes[0]?.published?.policy);
  const refresh = await describeCatalogPublication(next, descriptive);
  assert.deepEqual(refresh.changes, []);
  assert.deepEqual(
    refresh.targets.map(({ target }) => target),
    ["definitions/index.json", "policy/official/catalog.listings.json"],
  );
});

void test("catalog success readback requires every affected immutable target and a final timestamp match", async (t) => {
  const dir = temp(t);
  receiptSite(dir, [{ id: "chameleon", revision: 1 }], 1, "descriptive");
  const description = await describeCatalogPublication(null, dir);
  const requests: string[] = [];
  const localFetch =
    (fail?: string): typeof fetch =>
    (input) => {
      const url = new URL(input instanceof Request ? input.url : input);
      const suffix = url.pathname.split("/portcove/catalog/")[1]!;
      requests.push(`${suffix}${url.search}`);
      return Promise.resolve(
        new Response(
          fail && (suffix.includes(fail) || url.search.endsWith(fail))
            ? "different"
            : readFileSync(path.join(dir, suffix)),
        ),
      );
    };
  assert.ok((await verifyCatalogPublicationLive(description, "fixture", localFetch())) > 0);
  assert.equal(requests.length, description.targets.length + 2);
  assert.match(requests[0]!, /^metadata\/timestamp\.json\?/u);
  assert.match(requests.at(-1)!, /receipt=fixture-end$/u);
  await assert.rejects(
    verifyCatalogPublicationLive(description, "fixture", localFetch(".launch.json")),
    /readback bytes differ/u,
  );
  await assert.rejects(
    verifyCatalogPublicationLive(description, "fixture", localFetch("-end")),
    /readback bytes differ/u,
  );
});

void test("cover approval receipt brackets exact snapshot and policy bytes with the public timestamp", async (t) => {
  const dir = temp(t);
  receiptSite(dir, [{ id: "chameleon", revision: 1 }], 1, "descriptive");
  const compact = "policy/official/catalog.listings.compact.json";
  const cover = "policy/official/catalog.cover-checkpoint.json";
  const targets = publishedTargets(dir);
  for (const name of [compact, cover]) {
    targets[name] = overlaySha256(name);
    put(dir, "targets/" + targets[name] + "." + name, name);
  }
  site(dir, targets);
  const pathToPolicy = "metadata/4.official-policy.json";
  const pathToSnapshot = "metadata/7.snapshot.json";
  const policy = JSON.parse(readFileSync(path.join(dir, pathToPolicy), "utf8")) as {
    signed: { targets: Record<string, Record<string, unknown>> };
  };
  const source = {
    game_id: 1,
    game_slug: "original",
    cover_id: 1,
    image_id: "originalimage",
    image_sha256: "a".repeat(64),
    match_kind: "underlying-game",
  };
  const packet = "c".repeat(64);
  const journal = {
    format_version: 1,
    approvals: [
      {
        id: "chameleon",
        scope: "f".repeat(64),
        authored: source,
        prior: source,
        candidate: {
          ...source,
          cover_id: 2,
          image_id: "replacementimage",
          image_sha256: "b".repeat(64),
        },
        role: "cover",
        bytes: 20,
        packet,
        source: "d".repeat(40),
        run: "5",
      },
    ],
    consumed_packets: [packet],
  };
  policy.signed.targets[compact]!.custom = { portcove_cover_approvals_v1: journal };
  const policyBytes = JSON.stringify(policy);
  put(dir, pathToPolicy, policyBytes);
  const role = (version: number, bytes: string) => ({
    version,
    length: Buffer.byteLength(bytes),
    hashes: { sha256: overlaySha256(bytes) },
  });
  const snapshot = JSON.stringify({
    signed: {
      version: 7,
      meta: {
        "targets.json": { version: 1 },
        "official-definitions.json": { version: 5 },
        "official-policy.json": role(4, policyBytes),
      },
    },
  });
  put(dir, pathToSnapshot, snapshot);
  put(dir, "metadata/timestamp.json", {
    signed: { version: 9, meta: { "snapshot.json": role(7, snapshot) } },
  });
  const description = await describeCatalogPublication(null, dir);
  assert.deepEqual(description.coverApprovalReadback?.journal.consumed_packets, [packet]);
  assert.deepEqual(
    description.coverApprovalReadback?.metadata.map(({ path: file }) => file),
    [pathToSnapshot, pathToPolicy],
  );
  const requests: string[] = [];
  const localFetch =
    (stale?: string): typeof fetch =>
    (input) => {
      const url = new URL(input instanceof Request ? input.url : input);
      const file = url.pathname.split("/portcove/catalog/")[1]!;
      requests.push(file + url.search);
      return Promise.resolve(
        new Response(file === stale ? "stale role" : readFileSync(path.join(dir, file))),
      );
    };
  await verifyCatalogPublicationLive(description, "approval", localFetch());
  assert.deepEqual(requests.slice(0, 3), [
    "metadata/timestamp.json?receipt=approval",
    pathToSnapshot,
    pathToPolicy,
  ]);
  assert.equal(requests.at(-1), "metadata/timestamp.json?receipt=approval-end");
  for (const stale of [pathToSnapshot, pathToPolicy])
    await assert.rejects(verifyCatalogPublicationLive(description, "approval", localFetch(stale)));
  put(dir, pathToPolicy, policyBytes + " ");
  await assert.rejects(describeCatalogPublication(null, dir), /timestamp chain/u);
});

void test("scheduled catalog readback observes the exact retained publication across an app-only Pages deploy", async (t) => {
  const dir = temp(t);
  const git = (...args: string[]) =>
    execFileSync("git", args, { cwd: dir, encoding: "utf8" }).trim();
  git("init", "-q");
  git("config", "user.name", "github-actions[bot]");
  git("config", "user.email", "41898282+github-actions[bot]@users.noreply.github.com");
  const commit = (message: string) => {
    git("add", "--all");
    git("commit", "-qm", message);
    return git("rev-parse", "HEAD");
  };
  put(dir, "index.html", "application one");
  const root = { signed: { version: 1 } };
  put(dir, "crates/portcove-core/catalog/official-definition-root.json", root);
  const source = commit("Reviewed source");
  git("update-ref", "refs/remotes/origin/main", source);
  const catalog = path.join(dir, "catalog");
  const publisher = `Publish the official catalog from ${source}`;
  const publish = (revision: number, breakBinding?: "policy" | "active" | "tip") => {
    const digest = (bytes: string | Buffer) => createHash("sha256").update(bytes).digest("hex");
    const predecessor =
      revision === 2 ? digest(readFileSync(path.join(catalog, "metadata/timestamp.json"))) : null;
    receiptSite(catalog, [{ id: "chameleon", revision }], revision, `listing-${revision}`);
    put(catalog, "metadata/timestamp.json", {
      signed: { version: revision, meta: { "snapshot.json": { version: 7 } } },
    });
    put(catalog, "browse/index.html", `directory-${revision}`);
    put(catalog, "browse/inputs.json", { revision });
    put(catalog, "browse/search-index.json", [
      { url: "games/chameleon/index.html", reviewed_game: true, projects: ["a", "b"] },
    ]);
    put(catalog, "browse/games/chameleon/index.html", `page-${revision}`);
    if (revision === 2) {
      const object = (data: unknown) => {
        const body = JSON.stringify(data);
        const sha256 = digest(body);
        put(dir, `catalog-history/sha256/${sha256}.json`, body);
        return { bytes: Buffer.byteLength(body), sha256 };
      };
      const tip = object({
        checkpoint_schema: 1,
        files: [],
        through_timestamp_version: breakBinding === "tip" ? 2 : 1,
        through_timestamp_sha256: predecessor,
      });
      const active = object({
        checkpoint_schema: 1,
        tip,
        covered_timestamp_version: 1,
        covered_timestamp_sha256: breakBinding === "active" ? "0".repeat(64) : predecessor,
      });
      object({ checkpoint_schema: 1, files: ["additional sealed segment"] });
      const roles = "metadata/4.official-policy.json";
      const policy = fixtureRecord(JSON.parse(readFileSync(path.join(catalog, roles), "utf8")));
      const policyTargets = fixtureRecord(fixtureRecord(policy.signed).targets);
      const target = (name: string, data: unknown) => {
        const body = JSON.stringify(data);
        const sha256 = digest(body);
        put(catalog, `targets/${sha256}.${name}`, body);
        policyTargets[name] = { length: Buffer.byteLength(body), hashes: { sha256 } };
      };
      target("policy/official/catalog.history-checkpoint.json", {
        checkpoint_schema: 1,
        policy_revision: breakBinding === "policy" ? 2 : 4,
        active,
      });
      const decoded = Buffer.from(
        JSON.stringify({ revision: 2, fixture_summary: "x".repeat(70_000) }),
      );
      target("policy/official/catalog.listings.compact.json", {
        carrier: "gzip-base64-json-v1",
        gzip_base64: gzipSync(decoded, { level: 0 }).toString("base64"),
        decoded_bytes: decoded.length,
        decoded_sha256: digest(decoded),
      });
      put(catalog, roles, policy);
    }
    const writeRole = (file: string, version: number, body: Record<string, unknown>) => {
      const raw = JSON.stringify({ signed: { ...body, version } });
      put(catalog, `metadata/${file}`, raw);
      return { version, length: Buffer.byteLength(raw), hashes: { sha256: digest(raw) } };
    };
    const meta: Record<string, unknown> = {};
    for (const [role, version] of [
      ["targets", 1],
      ["official-definitions", 5],
      ["official-policy", 4],
    ] as const) {
      const file = `${version}.${role}.json`;
      const body =
        role === "targets"
          ? {}
          : fixtureRecord(
              fixtureRecord(JSON.parse(readFileSync(path.join(catalog, "metadata", file), "utf8")))
                .signed,
            );
      meta[`${role}.json`] = writeRole(file, version, body);
    }
    const snapshot = writeRole("7.snapshot.json", 7, { meta });
    writeRole("timestamp.json", revision, { meta: { "snapshot.json": snapshot } });
    put(catalog, "metadata/1.root.json", root);
    return commit(publisher);
  };
  const first = publish(1);
  const firstTimestamp = readFileSync(path.join(catalog, "metadata/timestamp.json"));
  const latest = publish(2);
  put(dir, "index.html", "application two");
  const tip = commit("Publish application");
  const observer = { run: "42", attempt: "2" };
  const localFetch =
    (replace?: (url: URL, suffix: string) => string | Buffer | undefined): typeof fetch =>
    (input) => {
      const url = new URL(input instanceof Request ? input.url : input);
      assert.equal(url.origin, "https://boburning.github.io");
      const sitePath = url.pathname.slice("/portcove/".length);
      const suffix = sitePath.startsWith("catalog/") ? sitePath.slice("catalog/".length) : sitePath;
      return Promise.resolve(
        new Response(replace?.(url, suffix) ?? readFileSync(path.join(dir, sitePath))),
      );
    };

  const result = await observePinnedCatalog(dir, observer, localFetch());
  assert.equal(result?.source_commit, source);
  assert.equal(result?.pages_commit, latest);
  assert.equal(result?.pages_parent_commit, first);
  assert.equal(result?.pinned_pages_tip, tip);
  assert.equal(result?.catalog_tree, git("rev-parse", `${latest}:catalog`));
  assert.equal(result?.observing_run, "42");
  assert.equal(result?.observing_attempt, "2");
  assert.equal(result?.published.versions?.timestamp, 2);
  assert.equal(result?.prior.versions?.timestamp, 1);
  assert.deepEqual(
    result?.changes.map(({ kind }) => kind),
    ["revised"],
  );
  assert.equal(result?.readback.timestamp_rechecked, true);
  assert.equal(result?.published.listings?.target, "policy/official/catalog.listings.compact.json");
  assert.ok(
    result?.readback.immutable_targets.some(
      ({ target }) => target === result.published.listings?.target,
    ),
  );
  assert.equal(result?.readback.history_objects.length, 4);
  assert.equal(result?.readback.role_metadata.length, 5);
  assert.ok((result?.readback.immutable_target_bytes ?? 0) > 65_536);
  assert.deepEqual(
    result?.browse.map(({ path }) => path),
    ["browse/index.html", "browse/inputs.json", "browse/games/chameleon/index.html"],
  );
  await assert.rejects(
    observePinnedCatalog(
      dir,
      observer,
      localFetch((_url, suffix) =>
        suffix === "metadata/timestamp.json" ? firstTimestamp : undefined,
      ),
    ),
    (error) => error instanceof LateReadbackFailure && error.outcome === "awaiting-deployment",
  );
  await assert.rejects(
    observePinnedCatalog(
      dir,
      observer,
      localFetch((url) =>
        url.search.endsWith("-end")
          ? JSON.stringify({
              signed: {
                version: 3,
                meta: {
                  "snapshot.json": { version: 8, length: 1, hashes: { sha256: "a".repeat(64) } },
                },
              },
            })
          : undefined,
      ),
    ),
    (error) =>
      error instanceof LateReadbackFailure &&
      error.outcome === "timestamp-changed-during-observation",
  );
  await assert.rejects(
    observePinnedCatalog(
      dir,
      observer,
      localFetch((_url, suffix) =>
        suffix === "metadata/timestamp.json" ? "unknown timestamp" : undefined,
      ),
    ),
    (error) => error instanceof LateReadbackFailure && error.outcome === "incomplete",
  );
  for (const unavailable of [
    "browse/inputs.json",
    "metadata/7.snapshot.json",
    "metadata/4.official-policy.json",
    "catalog-history/",
  ]) {
    await assert.rejects(
      observePinnedCatalog(
        dir,
        observer,
        localFetch((_url, suffix) => (suffix.startsWith(unavailable) ? "different" : undefined)),
      ),
      /readback bytes differ/u,
    );
  }

  put(catalog, "browse/index.html", "modified by a non-catalog Pages commit");
  commit("Publish application again");
  await assert.rejects(
    observePinnedCatalog(dir, observer, localFetch()),
    /changed outside the timestamp publication/u,
  );
  for (const [corruption, failure] of [
    ["policy", /published policy revision/u],
    ["active", /active history does not bind/u],
    ["tip", /history tip does not bind/u],
  ] as const) {
    git("checkout", "--quiet", "--detach", first);
    publish(2, corruption);
    await assert.rejects(observePinnedCatalog(dir, observer, localFetch()), failure);
  }
});

void test("a first publication starts every role at one; later runs advance every role", (t) => {
  const now = new Date("2026-11-15T12:00:00.000Z");
  const first = planPublication(null, now);
  assert.deepEqual(first.versions, { definitions: 1, policy: 1, snapshot: 1, timestamp: 1 });
  assert.equal(first.prior, false);
  // Lifetimes stay under the release tool's 7-day and 1-day ceilings.
  assert.equal(first.expires.definitions, "2026-11-22T11:50:00.000Z");
  assert.equal(first.expires.snapshot, "2026-11-22T11:50:00.000Z");
  assert.equal(first.expires.timestamp, "2026-11-16T11:50:00.000Z");

  const dir = temp(t);
  assert.equal(priorVersions(dir), null);
  assert.equal(priorVersions(null), null);
  site(dir, {});
  const prior = priorVersions(dir);
  assert.deepEqual(prior, { definitions: 5, policy: 4, snapshot: 7, timestamp: 9 });
  assert.deepEqual(planPublication(prior, now).versions, {
    definitions: 6,
    policy: 5,
    snapshot: 8,
    timestamp: 10,
  });
  put(dir, "metadata/7.snapshot.json", {
    signed: { meta: { "official-policy.json": { version: 0 } } },
  });
  assert.throws(() => priorVersions(dir), /official-definitions|positive/u);
});

void test("a CI-triggered run publishes only when the bundle differs from the published targets", (t) => {
  const dir = temp(t);
  const bundle = path.join(dir, "bundle");
  put(bundle, "definitions/index.json", "{}");
  put(bundle, "policy/official/x.json", "{}");
  const targets = bundleTargets(bundle);
  assert.deepEqual(Object.keys(targets), ["definitions/index.json", "policy/official/x.json"]);
  const published = path.join(dir, "site");
  site(published, targets);
  assert.deepEqual(publishedTargets(published), targets);
  assert.ok(sameTargets(targets, publishedTargets(published)));
  put(bundle, "policy/official/x.json", '{"changed":true}');
  assert.ok(!sameTargets(bundleTargets(bundle), publishedTargets(published)));
  put(bundle, "sha256/new.json", "{}");
  assert.ok(!sameTargets(bundleTargets(bundle), targets));
  assert.deepEqual(publishedTargets(path.join(dir, "none")), {});
});

void test("configs bind one plan, a fresh generation time and only the role's own key", (t) => {
  const work = temp(t);
  for (const name of ["root.json", "offline-targets.json", "inspection.json"])
    put(work, name, name);
  put(
    work,
    "plan.json",
    planPublication({ definitions: 1, policy: 1, snapshot: 1, timestamp: 1 }, new Date()),
  );
  const now = new Date("2026-11-15T12:34:56.000Z");
  const context = contextConfig(work, now);
  assert.equal(context.generated_at, "2026-11-15T12:34:56.000Z");
  assert.equal(context.previous_repository, "prior");
  assert.equal(context.initial_root_profile, "single-owner-one-of-one-v1");
  assert.equal(context.prepared_bundle, "bundle");
  assert.match(context.trusted_root_sha256, /^[0-9a-f]{64}$/u);
  assert.deepEqual(context.versions, { definitions: 2, policy: 2, snapshot: 2, timestamp: 2 });
  assert.deepEqual(signConfig("official-definitions", "/k/private.pk8"), {
    schema_version: 1,
    context: "context.json",
    signing_key: "/k/private.pk8",
    output: "roles/official-definitions.json",
  });
  // Only snapshot and timestamp read earlier roles.
  assert.equal(signConfig("official-policy", "/k").signed_roles, undefined);
  assert.equal(signConfig("snapshot", "/k").signed_roles, "roles");
  assert.equal(signConfig("timestamp", "/k").signed_roles, "roles");
  assert.deepEqual(assemblyConfig, {
    schema_version: 1,
    context: "context.json",
    signed_roles: "roles",
    output: "repository",
  });
});

void test("a scheduled media receipt newer than the prior publication is a publish input", (t) => {
  const dir = temp(t);
  const planned = new Date("2026-11-30T16:53:00.000Z");
  // The publication time is recovered exactly from the timestamp a plan signs.
  put(dir, "metadata/timestamp.json", {
    signed: { expires: planPublication(null, planned).expires.timestamp },
  });
  assert.equal(publishedAt(dir), planned.getTime());
  assert.equal(publishedAt(null), null);
  assert.equal(publishedAt(path.join(dir, "absent")), null);
  const completed = Date.parse("2026-11-30T17:20:00.000Z");
  // A receipt the prior publication could not have consumed publishes once;
  // the next publication is planned after it and stops the repeat.
  assert.equal(scheduledMediaPending(publishedAt(dir), completed), true);
  assert.equal(scheduledMediaPending(Date.parse("2026-11-30T17:31:00.000Z"), completed), false);
  assert.equal(scheduledMediaPending(publishedAt(dir), null), false);
  assert.equal(scheduledMediaPending(null, completed), false);
  put(dir, "metadata/timestamp.json", { signed: {} });
  assert.throws(() => publishedAt(dir), /expiry is malformed/u);
});

void test("the media input fails open and survives an older selected source", (t) => {
  const repository = path.resolve(import.meta.dirname, "..");
  // Without a credential the inventory is unavailable: a warning and `false`,
  // never a failed or forced publication.
  const output = execFileSync(
    process.execPath,
    [path.join(repository, "scripts/catalog-publish.mts"), "media-pending", "--prior", "none"],
    {
      cwd: temp(t),
      encoding: "utf8",
      env: { PATH: process.env.PATH ?? "", GITHUB_ACTIONS: "true" },
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  assert.equal(output.trim(), "false");
  // The publisher runs the selected CI-green source's script, which may
  // predate the subcommand: the decision gates on it instead of failing.
  const workflow = parse(
    readFileSync(path.join(repository, ".github/workflows/catalog-publish.yml"), "utf8"),
  ) as { jobs: Record<string, { steps: { name?: string; run?: string }[] }> };
  const decide = Object.values(workflow.jobs)
    .flatMap((job) => job.steps)
    .find((step) => step.name === "Decide whether to publish")?.run;
  assert.ok(decide);
  assert.match(
    decide,
    /media=false\n\s*if grep -qF 'command === "media-pending"' scripts\/catalog-publish\.mts; then\n\s*media=\$\(node scripts\/catalog-publish\.mts media-pending --prior "\$PRIOR"\)\n\s*fi/u,
  );
  assert.match(decide, /\[ "\$media" = false \]/u);
});

void test("a CI-triggered run also renews a timestamp that expires within the window", (t) => {
  const dir = temp(t);
  const now = new Date("2026-11-15T12:00:00.000Z");
  assert.equal(renewalDue(null, now, 12), true);
  assert.equal(renewalDue(path.join(dir, "absent"), now, 12), true);
  put(dir, "metadata/timestamp.json", { signed: { expires: "2026-11-16T00:30:00Z" } });
  assert.equal(renewalDue(dir, now, 12), false);
  put(dir, "metadata/timestamp.json", { signed: { expires: "2026-11-15T23:30:00Z" } });
  assert.equal(renewalDue(dir, now, 12), true);
  put(dir, "metadata/timestamp.json", { signed: { expires: "2026-11-14T00:00:00Z" } });
  assert.equal(renewalDue(dir, now, 12), true);
  put(dir, "metadata/timestamp.json", { signed: {} });
  assert.throws(() => renewalDue(dir, now, 12), /expiry is malformed/u);
});

function preparePublication(
  t: test.TestContext,
  options: {
    event: string;
    bootstrap?: boolean;
    history?: boolean;
    pointer?: boolean;
    cover?: "valid" | "wrong-proof" | "absent-prior";
  },
) {
  const dir = temp(t);
  const prior = path.join(dir, "site", "catalog");
  site(prior, {
    ...(options.pointer
      ? { "policy/official/catalog.history-checkpoint.json": "c".repeat(64) }
      : { "policy/official/catalog.listings.json": "a".repeat(64) }),
    ...(options.cover && options.cover !== "absent-prior"
      ? { "policy/official/catalog.cover-checkpoint.json": "d".repeat(64) }
      : {}),
  });
  if (options.history) put(dir, "site/catalog-history/sha256/x.json", "{}");
  put(dir, "root.json", "root");
  put(dir, "offline-targets.json", "offline");
  put(dir, "bundle/policy/official/catalog.listings.json", "listing");
  if (options.cover) {
    put(dir, "bundle/policy/official/catalog.listings.compact.json", "compact");
    put(dir, "bundle/policy/official/catalog.cover-checkpoint.json", "checkpoint");
    put(dir, "cover-report.json", {
      target_sha256: overlaySha256("compact"),
      released_cover_proof: {
        listing_wire_sha256: overlaySha256("compact"),
        checkpoint_sha256: overlaySha256(options.cover === "wrong-proof" ? "wrong" : "checkpoint"),
      },
      cover_approvals: { format_version: 1, approvals: [], consumed_packets: [] },
    });
  }
  put(
    dir,
    "inspection.stdout",
    JSON.stringify({
      ok: true,
      error: null,
      command: "catalog.inspect-definition-publication",
      data: { publication_schema: 1 },
    }),
  );
  const work = path.join(dir, "work");
  const stdout = execFileSync(
    process.execPath,
    [
      path.join(root, "scripts", "catalog-publish.mts"),
      "prepare",
      "--work",
      work,
      "--root",
      path.join(dir, "root.json"),
      "--offline-targets",
      path.join(dir, "offline-targets.json"),
      "--bundle",
      path.join(dir, "bundle"),
      "--inspection-stdout",
      path.join(dir, "inspection.stdout"),
      "--prior",
      prior,
      ...(options.bootstrap ? ["--bootstrap-history"] : []),
      ...(options.cover ? ["--cover-approval-report", path.join(dir, "cover-report.json")] : []),
    ],
    {
      encoding: "utf8",
      env: { ...process.env, GITHUB_EVENT_NAME: options.event },
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  const json = (name: string) =>
    JSON.parse(readFileSync(path.join(work, name), "utf8")) as Record<string, unknown>;
  return { work, stdout, plan: json("plan.json"), context: json("context.json") };
}

void test("push and scheduled runs plan the pre-history publication for a pointerless prior", (t) => {
  for (const event of ["workflow_run", "schedule", "workflow_dispatch"]) {
    const { work, stdout, plan, context } = preparePublication(t, { event });
    // Exactly the outputs, plan and signing context publication had before history.
    assert.match(stdout, /^prior_digest=[a-f0-9]{64}\n$/u, event);
    assert.deepEqual(
      plan,
      planPublication(
        { definitions: 5, policy: 4, snapshot: 7, timestamp: 9 },
        new Date(String(plan.planned_at)),
      ),
      event,
    );
    assert.deepEqual(
      Object.keys(context),
      [
        "schema_version",
        "initial_root_profile",
        "generated_at",
        "trusted_root",
        "trusted_root_sha256",
        "offline_targets",
        "offline_targets_sha256",
        "prepared_bundle",
        "inspection",
        "inspection_sha256",
        "previous_repository",
        "versions",
        "expires",
      ],
      event,
    );
    assert.ok(!existsSync(path.join(work, "history")), event);
    // Downstream history commands stay inert without a requested or published history.
    limitSignerHistory(work);
    assert.ok(!existsSync(path.join(work, "thin-prior")), event);
    execFileSync(process.execPath, [
      path.join(root, "scripts", "catalog-publish.mts"),
      "assembly-config",
      "--work",
      work,
    ]);
    assert.deepEqual(
      JSON.parse(readFileSync(path.join(work, "assembly.json"), "utf8")),
      assemblyConfig,
    );
  }
});

void test("full history accepts a cover approval only with its prior checkpoint and exact released proof", (t) => {
  const full = preparePublication(t, { event: "workflow_dispatch", cover: "valid" });
  assert.equal(full.plan.history, undefined);
  assert.match(String(full.plan.cover_approvals_sha256), /^[a-f0-9]{64}$/u);
  for (const cover of ["wrong-proof", "absent-prior"] as const)
    assert.throws(
      () => preparePublication(t, { event: "workflow_dispatch", cover }),
      /Cover approval differs from the exact released-reader publication bundle/u,
    );
});

void test("only an explicit manual owner request bootstraps catalog history", (t) => {
  const manual = preparePublication(t, { event: "workflow_dispatch", bootstrap: true });
  assert.equal(manual.plan.history, "bootstrap");
  assert.equal(manual.context.bootstrap_history, true);
  assert.match(manual.stdout, /^history_mode=bootstrap$/mu);
  for (const event of ["workflow_run", "schedule", "push"])
    assert.throws(
      () => preparePublication(t, { event, bootstrap: true }),
      /owner action from a manual run only/u,
      event,
    );
  assert.throws(
    () => preparePublication(t, { event: "workflow_dispatch", bootstrap: true, history: true }),
    /objects without an authenticated pointer/u,
  );
  // A published pointer continues its archive on every trigger; it is not a new activation.
  const continued = preparePublication(t, { event: "schedule", pointer: true, history: true });
  assert.equal(continued.plan.history, "segmented");
  assert.equal(continued.context.history_store, "history");
});

void test("an observation dispatch only coalesces publication and grants no owner activation", () => {
  const workflow = read("catalog-publish.yml");
  const decide = workflow.jobs.prepare!.steps!.find(({ id }) => id === "decide")!;
  assert.deepEqual(decide.env, {
    OBSERVATION_COALESCE:
      "${{ github.event_name == 'workflow_dispatch' && inputs.observation_coalesce == true }}",
  });
  assert.match(decide.run!, /renewal-due --prior "\$PRIOR" --hours "\$hours"/u);
  assert.match(
    decide.run!,
    /OBSERVATION_COALESCE" = true \]; then\n\s+conditional=true; hours=20/u,
  );
  const source = readFileSync(path.join(workflows, "catalog-publish.yml"), "utf8");
  // The decide step and the run name, which distinguishes these runs from manual ones.
  assert.equal(source.match(/inputs\.observation_coalesce/gu)?.length, 2);
  assert.match(
    source,
    /^run-name: Catalog publish \(\$\{\{ github\.event_name \}\}\$\{\{ inputs\.observation_coalesce && ', observation' \|\| '' \}\}\)$/mu,
  );
  const trigger = read("catalog-publish-after-observation.yml");
  assert.deepEqual(trigger.on, {
    workflow_run: {
      workflows: ["Configured upstream observer"],
      types: ["completed"],
      branches: ["main"],
    },
  });
  assert.deepEqual(trigger.permissions, { contents: "read" });
  const dispatch = trigger.jobs.dispatch!;
  assert.deepEqual(dispatch.permissions, { actions: "write" });
  const [download, request] = dispatch.steps!;
  assert.match(download!.uses!, /^actions\/download-artifact@[0-9a-f]{40}$/u);
  assert.deepEqual(download!.with, {
    pattern: "catalog-upstream-observations-*",
    path: "${{ runner.temp }}/handoff",
    "run-id": "${{ github.event.workflow_run.id }}",
    "github-token": "${{ github.token }}",
  });
  assert.match(
    request!.run!,
    /gh workflow run catalog-publish\.yml --repo "\$REPOSITORY" --ref main -f observation_coalesce=true/u,
  );
  // It passes no owner activation input and never signs or publishes itself.
  assert.doesNotMatch(
    JSON.stringify(dispatch),
    /bootstrap_history|activate_|cover_replacement|secrets\./u,
  );
});

void test("the history bootstrap flag is reachable only from the manual dispatch input", () => {
  const workflow = read("catalog-publish.yml");
  const source = readFileSync(path.join(workflows, "catalog-publish.yml"), "utf8");
  assert.deepEqual(workflow.on.workflow_dispatch, {
    inputs: {
      observation_coalesce: {
        description:
          "Publish completed observations only when the published timestamp is at least four hours old",
        type: "boolean",
        default: false,
      },
      bootstrap_history: {
        description: "Owner activation only - create the first signed catalog history checkpoint",
        type: "boolean",
        default: false,
      },
      activate_cover_checkpoint: {
        description:
          "Owner activation only - admit the first cover checkpoint with authenticated compact listings and released reader support",
        type: "boolean",
        default: false,
      },
      activate_project_covers: {
        description:
          "Owner activation only - enable format 20 project cover observations for a capable released reader",
        type: "boolean",
        default: false,
      },
      activate_landscape_covers: {
        description:
          "Owner activation only - enable projected landscape covers after official reader qualification",
        type: "boolean",
        default: false,
      },
      activate_project_popularity: {
        description:
          "Owner activation only - enable GitHub-star project facts after official reader qualification",
        type: "boolean",
        default: false,
      },
      activate_upstream_mod_support: {
        description:
          "Owner activation only - enable reviewed upstream mod support statements after official reader qualification",
        type: "boolean",
        default: false,
      },
      cover_replacement_packet: {
        description: "Exact independently reviewed cover replacement packet JSON",
        type: "string",
      },
      cover_replacement_sha256: {
        description: "SHA-256 of the exact review packet bytes",
        type: "string",
      },
      cover_replacement_preimages: {
        description: "JSON mapping of all reviewed port IDs to their signed current cover digests",
        type: "string",
      },
    },
  });
  assert.equal(source.match(/--bootstrap-history/gu)?.length, 1);
  assert.equal(source.match(/inputs\.bootstrap_history/gu)?.length, 1);
  assert.equal(source.match(/--activate-cover-checkpoint/gu)?.length, 1);
  assert.equal(source.match(/inputs\.activate_cover_checkpoint/gu)?.length, 1);
  const steps = workflow.jobs.prepare!.steps!;
  const prepare = steps.find(({ id }) => id === "prepare")!;
  const gate =
    "${{ github.event_name == 'workflow_dispatch' && inputs.bootstrap_history == true }}";
  const requests = steps.filter((step) => step.env?.BOOTSTRAP_HISTORY !== undefined);
  assert.equal(requests.length, 1);
  const request = requests[0]!;
  assert.deepEqual(request.env, { BOOTSTRAP_HISTORY: gate });
  assert.match(
    request.run!,
    /if \[ "\$GITHUB_EVENT_NAME" = workflow_dispatch \] && \[ "\$BOOTSTRAP_HISTORY" = true \]; then\n\s*echo "HISTORY_BOOTSTRAP=requested" >> "\$GITHUB_ENV"\n\s*fi/u,
  );
  assert.ok(steps.indexOf(request) < steps.indexOf(prepare));
  assert.equal(prepare.env, undefined);
  assert.match(
    prepare.run!,
    /history_request=\(\)\n\s*if \[ "\$GITHUB_EVENT_NAME" = workflow_dispatch \] && \[ "\$\{HISTORY_BOOTSTRAP:-\}" = requested \]; then\n\s*history_request=\(--bootstrap-history\)\n\s*fi/u,
  );
  assert.match(prepare.run!, /--prior "\$PRIOR" "\$\{history_request\[@\]\}"/u);
  // Without a history mode no history step runs.
  assert.match(
    prepare.run!,
    /if \[ -n "\$history_mode" \]; then\n[^]*?limit-signer-history[^]*?\n\s*fi/u,
  );
  assert.equal(source.match(/HISTORY_BOOTSTRAP=requested/gu)?.length, 1);
  // The readback job reads the publication back after any Pages deployment.
  const publish = [...workflow.jobs.publish!.steps!, ...workflow.jobs.readback!.steps!]
    .map((step) => step.run ?? "")
    .join("\n");
  assert.match(
    publish,
    /if \[ -n "\$HISTORY_MODE" \]; then\n\s*node scripts\/catalog-publish\.mts stage-history/u,
  );
  assert.match(
    publish,
    /if \[ -n "\$HISTORY_MODE" \]; then\n\s*history_readback=\$\(node scripts\/catalog-publish\.mts history-readback/u,
  );
  assert.match(publish, /if \[ "\$HISTORY_MODE" = segmented \]; then\n\s*\[\[/u);
});

void test("signing recreates roles/, which artifact uploads drop when empty", (t) => {
  const work = temp(t);
  for (const name of ["root.json", "offline-targets.json", "inspection.json"])
    put(work, name, name);
  put(work, "plan.json", planPublication(null, new Date()));
  assert.ok(!existsSync(path.join(work, "roles")));
  execFileSync(process.execPath, [
    path.join(root, "scripts", "catalog-publish.mts"),
    "sign-config",
    "--work",
    work,
    "--role",
    "official-definitions",
    "--key",
    path.join(work, "..", "key.pk8"),
  ]);
  assert.ok(existsSync(path.join(work, "roles")));
  const readRecord = (name: string) =>
    JSON.parse(readFileSync(path.join(work, name), "utf8")) as Record<string, unknown>;
  assert.equal(
    readRecord("sign-official-definitions.json").output,
    "roles/official-definitions.json",
  );
  assert.equal(readRecord("context.json").previous_repository, null);
});

void test("inspection keeps only a successful Core report", () => {
  const data = { publication_schema: 1, authority: "none" };
  assert.equal(
    inspectionReport(
      JSON.stringify({
        schema_version: 93,
        ok: true,
        error: null,
        command: "catalog.inspect-definition-publication",
        data,
      }),
    ),
    `${JSON.stringify(data)}\n`,
  );
  for (const envelope of [
    { ok: false, error: { code: "x" }, command: "catalog.inspect-definition-publication", data },
    { ok: true, error: null, command: "catalog.list", data },
    { ok: true, error: null, command: "catalog.inspect-definition-publication", data: null },
  ])
    assert.throws(() => inspectionReport(JSON.stringify(envelope)), /did not succeed/u);
});

void test("renewals pick the newest CI-green first-parent main commit", () => {
  const history = ["c", "b", "a"];
  const lookup = (known: Record<string, string>) => (sha: string) => known[sha] ?? "";
  assert.equal(newestGreen(history, lookup({ b: "success", a: "success" })), "b");
  assert.equal(newestGreen(history, lookup({ c: "failure", a: "success" })), "a");
  assert.equal(newestGreen(history, lookup({ c: "cancelled" })), null);
  function disputed(sha: string) {
    if (sha === "b") throw new Error("unresolved main CI attempt");
    return "success";
  }
  assert.equal(newestGreen(history, disputed), "c");
  assert.throws(() => newestGreen(history.slice(1), disputed), /unresolved main CI attempt/);
});

void test("tree digests change with any catalog file and match for absent trees", (t) => {
  const dir = temp(t);
  const empty = treeDigest(path.join(dir, "absent"));
  assert.equal(treeDigest(path.join(dir, "also-absent")), empty);
  put(dir, "catalog/metadata/timestamp.json", "1");
  const one = treeDigest(path.join(dir, "catalog"));
  assert.notEqual(one, empty);
  put(dir, "catalog/metadata/timestamp.json", "2");
  assert.notEqual(treeDigest(path.join(dir, "catalog")), one);
});

type Step = {
  id?: string;
  name?: string;
  "continue-on-error"?: boolean;
  uses?: string;
  run?: string;
  if?: string;
  env?: Record<string, string>;
  with?: Record<string, unknown>;
};
type Job = {
  if?: string;
  uses?: string;
  secrets?: string;
  environment?: string | { name?: string; deployment?: boolean };
  needs?: string | string[];
  permissions?: Record<string, string>;
  steps?: Step[];
  with?: Record<string, string>;
};
type Workflow = {
  on: Record<string, unknown>;
  permissions?: Record<string, string>;
  concurrency?: unknown;
  jobs: Record<string, Job>;
};
const read = (name: string) => parse(readFileSync(path.join(workflows, name), "utf8")) as Workflow;

void test("the existing Pages readback emits the receipt only after matching live evidence", () => {
  // The readback job runs after publish and, under the GitHub Actions Pages
  // source, after the deploy job (#1422); under the branch source it runs right
  // after the push, as the publish job's readback step did.
  const workflow = read("catalog-publish.yml");
  const job = workflow.jobs.readback! as Job & { needs?: string[] };
  assert.deepEqual(job.needs, ["prepare", "publish", "deploy"]);
  assert.match(
    job.if!,
    /needs\.publish\.result == 'success' &&\s+\(needs\.deploy\.result == 'success' \|\| needs\.deploy\.result == 'skipped' \|\| needs\.deploy\.result == 'cancelled'\)/u,
  );
  assert.deepEqual(job.permissions, { contents: "read" });
  const steps = job.steps!;
  const index = steps.findIndex(({ id }) => id === "readback");
  // A deploy cancelled by a newer pending one is accepted only after the
  // served generation is proven to contain this publication's.
  const proof = steps.findIndex(({ run }) => run?.includes("pages-site.mts readback") ?? false);
  assert.ok(proof >= 0 && proof < index);
  const readback = steps[index]!.run!;
  assert.match(
    readback,
    /\[ "\$actual" = "\$expected" \][^\n]+\[ "\$sample_actual" = "\$sample_expected" \] && \[ "\$history_verified" = true \] && \[ "\$listing_verified" = true \]; then\s+echo [^\n]+\s+if node scripts\/catalog-publication-receipt\.mts/u,
  );
  // Every listing manifest object is read back anonymously; a missing one
  // fails the run rather than warning.
  assert.match(
    readback,
    /listing_readback=\$\(node scripts\/catalog-listing-objects\.mts readback /u,
  );
  assert.match(
    readback,
    /if \[ -n "\$listing_unverified" \]; then\n\s+echo "::error::Pages did not serve the listing manifest[^]*?\n\s+exit 1/u,
  );
  assert.equal(readback.match(/receipt=true/gu)?.length, 1);
  assert.match(readback, /report\.cover_approvals \? "true" : "false"/u);
  assert.match(
    readback,
    /if \[ "\$require_approval_receipt" = true \]; then\n\s+echo "::error::Pages did not serve the exact signed cover approval receipt[^]*?\n\s+exit 1/u,
  );
  assert.match(
    readback,
    /receipt=true[^\n]+\n\s+exit 0\n\s+fi\n\s+echo "::warning::Catalog publication succeeded/u,
  );
  const upload = steps[index + 1]!;
  assert.equal(upload.if, "steps.readback.outputs.receipt == 'true'");
  assert.equal(upload.with?.["retention-days"], 7);
});

void test("compact listing activation selects the released reader and rechecks it before each push", () => {
  const workflow = read("catalog-publish.yml");
  const source = readFileSync(path.join(workflows, "catalog-publish.yml"), "utf8");
  // Only automatic selection decides activation; no route forces or reverses it.
  assert.equal(source.match(/--official-released-reader/gu)?.length, 1);
  assert.doesNotMatch(source, /--compact\b|--return-to-legacy|--released-reader\b/u);
  const prepare = workflow.jobs.prepare!;
  const steps = prepare.steps!;
  const observe = steps.find(({ id }) => id === "observe")!;
  assert.equal(observe.if, "steps.decide.outputs.publish == 'true'");
  assert.match(
    prepare.if!,
    /!inputs\.cover_replacement_packet && !inputs\.cover_replacement_sha256 && !inputs\.cover_replacement_preimages[^]*github\.event_name == 'workflow_dispatch' && github\.actor_id == '43177418' &&[^]*github\.triggering_actor == github\.repository_owner/u,
  );
  assert.match(
    steps.find(({ id }) => id === "prepare")!.run!,
    /--cover-approval-report "\$RUNNER_TEMP\/observation-bundle\/report\.json"/u,
  );
  assert.deepEqual(observe.env, {
    LISTING_MANIFEST: "${{ vars.PORTCOVE_LISTING_MANIFEST }}",
    ACTIVATE_COVER_CHECKPOINT:
      "${{ github.event_name == 'workflow_dispatch' && github.actor_id == '43177418' && github.triggering_actor == github.repository_owner && inputs.activate_cover_checkpoint == true }}",
    ACTIVATE_PROJECT_COVERS:
      "${{ github.event_name == 'workflow_dispatch' && github.actor_id == '43177418' && github.triggering_actor == github.repository_owner && inputs.activate_project_covers == true }}",
    ACTIVATE_LANDSCAPE_COVERS:
      "${{ github.event_name == 'workflow_dispatch' && github.actor_id == '43177418' && github.triggering_actor == github.repository_owner && inputs.activate_landscape_covers == true }}",
    ACTIVATE_PROJECT_POPULARITY:
      "${{ github.event_name == 'workflow_dispatch' && github.actor_id == '43177418' && github.triggering_actor == github.repository_owner && inputs.activate_project_popularity == true }}",
    ACTIVATE_UPSTREAM_MOD_SUPPORT:
      "${{ github.event_name == 'workflow_dispatch' && github.actor_id == '43177418' && github.triggering_actor == github.repository_owner && inputs.activate_upstream_mod_support == true }}",
    PORTCOVE_COVER_REVIEW_PACKET:
      "${{ github.event_name == 'workflow_dispatch' && inputs.cover_replacement_packet || '' }}",
    PORTCOVE_COVER_REVIEW_SHA256:
      "${{ github.event_name == 'workflow_dispatch' && inputs.cover_replacement_sha256 || '' }}",
    PORTCOVE_COVER_REVIEW_PREIMAGES:
      "${{ github.event_name == 'workflow_dispatch' && inputs.cover_replacement_preimages || '' }}",
    PORTCOVE_TRIGGERING_ACTOR: "${{ github.triggering_actor }}",
    PORTCOVE_SCHEDULED_MEDIA_CACHE_FAILED: "${{ steps.media-clock.outcome != 'success' }}",
    PORTCOVE_SCHEDULED_MEDIA_PROVIDER_CHECKPOINT:
      "${{ github.workspace }}/work/catalog-media-provider",
  });
  const mediaClock = steps.find(({ id }) => id === "media-clock")!;
  const mediaClockSave = steps.find(
    ({ name }) => name === "Retain the scheduled media publication retry clock",
  )!;
  assert.ok(steps.indexOf(mediaClock) < steps.indexOf(observe));
  assert.ok(steps.indexOf(mediaClockSave) > steps.indexOf(observe));
  assert.match(mediaClockSave.if!, /!cancelled\(\).*artwork-provider-admission\.json/u);
  assert.match(
    observe.run!,
    /node scripts\/listing-observation-delivery\.mts [^]*--official-released-reader\n/u,
  );
  assert.match(observe.run!, /report\.released_reader_activation/u);
  assert.match(observe.run!, /echo "reader_activation=\$activation" >> "\$GITHUB_OUTPUT"/u);
  assert.doesNotMatch(observe.run!, /\$\{\{/u);
  assert.ok(steps.indexOf(observe) < steps.findIndex(({ id }) => id === "prepare"));
  const outputs = (prepare as Job & { outputs?: Record<string, string> }).outputs!;
  assert.equal(outputs.reader_activation, "${{ steps.observe.outputs.reader_activation }}");
  // The prepare job reads anonymously; activation adds no permission. Reading
  // the live Pages source (#1422) is the only addition, and it is read-only.
  assert.deepEqual(prepare.permissions, { contents: "read", actions: "read", pages: "read" });

  const publish = workflow.jobs.publish! as Job & { env?: Record<string, string> };
  assert.equal(
    publish.env?.CATALOG_READER_ACTIVATION,
    "${{ needs.prepare.outputs.reader_activation }}",
  );
  assert.deepEqual(publish.permissions, { contents: "write", actions: "read", pages: "read" });
  const push = publish.steps!.find((step) => step.run?.includes("for attempt in"))!;
  // Each fresh Pages base is rechecked after the worktree is recreated and
  // before anything is staged or pushed.
  const loop = push.run!;
  // The recheck lives in `stage_catalog`, which every attempt calls after
  // recreating the worktree, and which the generation route calls after
  // materializing the verified tip.
  const worktree = loop.indexOf("git worktree add --quiet --force site");
  const recheck = loop.indexOf("node scripts/catalog-released-reader.mts site");
  const attempt = loop.indexOf("for attempt in");
  const stage = loop.indexOf("stage_catalog", attempt);
  assert.ok(attempt < worktree && worktree < stage);
  assert.ok(stage < loop.indexOf("git -C site push"));
  assert.ok(loop.indexOf("stage_catalog() {") < recheck);
  assert.ok(recheck < loop.indexOf("catalog-pages-overlay.mts"));
  const generation = loop.indexOf(
    "node scripts/pages-site.mts checkout --mode workflow --site site",
  );
  assert.ok(generation > 0 && generation < loop.indexOf("stage_catalog", generation));
  assert.match(
    loop,
    /if \[ -n "\$CATALOG_READER_ACTIVATION" \]; then\n\s*node scripts\/catalog-released-reader\.mts site\n\s*fi/u,
  );
  assert.equal(source.match(/catalog-released-reader\.mts/gu)?.length, 1);
});

void test("a stopped listing publication, pending activation or capacity guard failure fails the run only after publish and readback", () => {
  const workflow = read("catalog-publish.yml");
  const observe = workflow.jobs.prepare!.steps!.find(({ id }) => id === "observe")!;
  assert.match(
    observe.run!,
    /--withdrawals crates\/portcove-core\/catalog\/listing-withdrawals\.json \\\n/u,
  );
  const steps = workflow.jobs.readback!.steps!;
  const stop = steps.findIndex(
    ({ name }) =>
      name ===
      "Fail the run when listing publication stopped or is pending, the capacity guard failed, or Pages parity failed",
  );
  const readback = steps.findIndex(({ id }) => id === "readback");
  // Last: freshness, definitions and policy are published (pushed, or deployed
  // by the needed deploy job) and read back first.
  assert.equal(stop, steps.length - 1);
  assert.ok(workflow.jobs.publish!.steps!.some(({ run }) => run?.includes("git -C site push")));
  assert.ok(readback >= 0 && readback < stop);
  assert.equal(steps[stop]!.if, undefined);
  assert.equal(steps[stop]!["continue-on-error"], undefined);
  // The prepare job measures the staged compact target, after the catalog
  // work exists and before it is uploaded, and never stops preparation itself.
  const prepare = workflow.jobs.prepare!.steps!;
  const measure = prepare.findIndex(
    ({ name }) => name === "Measure the staged compact listing target against the capacity guard",
  );
  assert.ok(prepare.findIndex(({ id }) => id === "prepare") < measure);
  assert.ok(measure < prepare.findIndex((step) => step.with?.name === "catalog-work"));
  assert.match(prepare[measure]!.run!, /catalog-capacity\.mts --check "\$\{observed\[@\]\}"/u);
  assert.match(prepare[measure]!.run!, /--observed-target "\$target"/u);
  assert.match(prepare[measure]!.run!, /\|\| status=\$\?/u);
  assert.match(prepare[measure]!.run!, /catalog-work\/capacity-guard\.json/u);
  const scratch = mkdtempSync(path.join(os.tmpdir(), "portcove-listing-stop-"));
  try {
    const work = path.join(scratch, "catalog-work");
    mkdirSync(work);
    const run = (report: unknown) => {
      writeFileSync(path.join(work, "observation-projection.json"), JSON.stringify(report));
      const summary = path.join(scratch, "summary.md");
      rmSync(summary, { force: true });
      try {
        const stdout = execFileSync(workflowBash, ["-c", steps[stop]!.run!], {
          env: { ...process.env, RUNNER_TEMP: scratch, GITHUB_STEP_SUMMARY: summary },
          encoding: "utf8",
        });
        return { status: 0, stdout, summary: existsSync(summary) };
      } catch (error) {
        const failure = error as { status: number; stdout: string };
        return { status: failure.status, stdout: failure.stdout, summary: existsSync(summary) };
      }
    };
    assert.deepEqual(run({ carrier: "compact" }), { status: 0, stdout: "", summary: false });
    const stopped = run({
      listing_publication_stopped: {
        code: "decoded_bound",
        reason: "Complete compact listing exceeds its decoded byte bound",
        figures: { decoded_bytes: 33554433, decoded_limit: 33554432 },
      },
    });
    assert.equal(stopped.status, 1);
    assert.equal(stopped.summary, true);
    assert.match(
      stopped.stdout,
      /^::error title=Listing publication stopped::Listing publication stopped \(decoded_bound\): Complete compact listing exceeds its decoded byte bound; prior listing targets renewed\. Figures: \{"decoded_bytes":33554433,"decoded_limit":33554432\}$/mu,
    );
    // A released-reader refusal defers a pending cutover: the run fails.
    const pending = run({
      carrier: "legacy-renewal",
      released_reader_unavailable: "Public Portcove API attestations unavailable (403)",
      listing_activation_pending: {
        prior_carrier: "legacy",
        prior_format: 11,
        candidate_format: 15,
        reason: "Public Portcove API attestations unavailable (403)",
      },
    });
    assert.equal(pending.status, 1);
    assert.equal(pending.summary, true);
    assert.match(
      pending.stdout,
      /^::error title=Compact listing activation pending::Compact listing activation pending \(legacy format 11 -> compact format 15\): Public Portcove API attestations unavailable \(403\); prior listing targets renewed\.$/mu,
    );
    // After cutover, a renewal without a pending activation stays green.
    assert.equal(run({ carrier: "compact", changed: false }).status, 0);
    // An unverifiable prior after cutover renews the compact target exactly
    // with no activation pending; listing changes are unpublished, so it fails.
    const unverified = run({
      carrier: "compact",
      changed: false,
      listing_prior_unverified: { prior_carrier: "compact", reason: "timestamp expired" },
    });
    assert.equal(unverified.status, 1);
    assert.equal(unverified.summary, true);
    assert.match(
      unverified.stdout,
      /^::error title=Prior catalog unverified::The prior signed catalog could not be verified \(compact carrier\): timestamp expired; prior listing targets renewed and listing changes not published\.$/mu,
    );
    // The capacity guard measured on the staged target fails the run after
    // readback; a passing guard does not.
    const capacity = path.join(work, "capacity-guard.json");
    writeFileSync(capacity, JSON.stringify({ status: 0, observed_target: true, output: "ok\n" }));
    assert.equal(run({ carrier: "compact" }).status, 0);
    writeFileSync(
      capacity,
      JSON.stringify({
        status: 1,
        observed_target: true,
        output: "FAIL compact listing carrier bytes (modeled): 7000000 of 6410976\n",
      }),
    );
    const short = run({ carrier: "compact" });
    assert.equal(short.status, 1);
    assert.equal(short.summary, true);
    assert.match(
      short.stdout,
      /^::error title=Listing capacity guard failed::The capacity guard failed with the staged compact target's observations; this publication was not blocked\..*%0AFAIL compact listing carrier bytes/mu,
    );
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

void test("late catalog readback stays in the existing read-only scheduled prepare lane", () => {
  const workflow = read("catalog-publish.yml");
  const { permissions, steps } = workflow.jobs.prepare!;
  const index = steps!.findIndex(({ id }) => id === "late-readback");
  const continuation = steps![index]!;
  assert.deepEqual(permissions, { contents: "read", actions: "read", pages: "read" });
  // Commit-based: it runs only while the prior site is the `gh-pages` branch.
  assert.equal(
    continuation.if,
    "github.event_name == 'schedule' && steps.site.outputs.source == 'gh-pages'",
  );
  assert.match(continuation.run!, /catalog-publication-continuation\.mts --site site --output/u);
  assert.equal(steps![index + 1]!.if, "steps.late-readback.outputs.observation == 'true'");
  assert.match(String(steps![index + 1]!.with!.name), /^catalog-publication-late-observation-/u);
  assert.ok(index < steps!.findIndex(({ id }) => id === "commit"));
  assert.ok(index < steps!.findIndex(({ id }) => id === "decide"));
});

void test("catalog keys reach only one signing step per role, from main", async () => {
  const publish = read("catalog-publish.yml");
  const sign = read("catalog-sign-role.yml");
  assert.deepEqual(Object.keys(publish.on).sort(), [
    "schedule",
    "workflow_dispatch",
    "workflow_run",
  ]);
  assert.deepEqual(publish.on.workflow_run, {
    workflows: ["CI"],
    types: ["completed"],
    branches: ["main"],
  });
  assert.deepEqual(publish.permissions, { contents: "read" });
  const eligibleWake =
    "(github.event_name != 'workflow_run' || " +
    "(github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push'))";
  assert.deepEqual(publish.concurrency, {
    group: "${{ " + eligibleWake + " && 'catalog-publish' || 'catalog-publish-ineligible-ci' }}",
    "cancel-in-progress": false,
  });
  assert.ok(publish.jobs.prepare!.if!.replace(/\s+/gu, " ").includes(eligibleWake));
  assert.match(publish.jobs.prepare!.if!, /^github\.ref == 'refs\/heads\/main' && /u);
  assert.match(publish.jobs.prepare!.if!, /workflow_run\.conclusion == 'success'/u);
  assert.match(publish.jobs.prepare!.if!, /workflow_run\.event == 'push'/u);
  const prepareSteps = publish.jobs.prepare!.steps!;
  const preflight = prepareSteps.findIndex((step) =>
    step.run?.includes("check-definition-publication-context"),
  );
  assert.ok(preflight >= 0);
  assert.match(prepareSteps[preflight]!.run!, /catalog-work\/context\.json/u);
  assert.equal(prepareSteps[preflight]!.env, undefined);
  assert.ok(preflight < prepareSteps.findIndex((step) => step.with?.name === "catalog-work"));

  const roles = {
    "sign-definitions": "official-definitions",
    "sign-policy": "official-policy",
    "sign-snapshot": "snapshot",
    "sign-timestamp": "timestamp",
  } as const;
  for (const [id, role] of Object.entries(roles)) {
    const job = publish.jobs[id]!;
    assert.equal(job.uses, "./.github/workflows/catalog-sign-role.yml");
    // A called workflow sees its environment's secrets only when the caller passes them.
    assert.equal(job.secrets, "inherit");
    assert.deepEqual(job.with, { role, commit: "${{ needs.prepare.outputs.commit }}" });
  }
  assert.equal(publish.jobs["sign-definitions"]!.needs, "prepare");
  assert.equal(publish.jobs["sign-policy"]!.needs, "prepare");
  assert.deepEqual(publish.jobs["sign-snapshot"]!.needs, [
    "prepare",
    "sign-definitions",
    "sign-policy",
  ]);
  assert.deepEqual(publish.jobs["sign-timestamp"]!.needs, ["prepare", "sign-snapshot"]);
  // Only the publish job writes repository contents, and it holds no catalog
  // key or Pages authority. Only the reusable deploy job (pages-deploy.yml) may
  // deploy Pages, and it receives no secrets (#1422).
  assert.deepEqual(publish.jobs.publish!.permissions, {
    contents: "write",
    actions: "read",
    pages: "read",
  });
  const deploy = publish.jobs.deploy! as Job & { needs?: string; secrets?: unknown };
  assert.equal(deploy.uses, "./.github/workflows/pages-deploy.yml");
  assert.equal(deploy.secrets, undefined);
  assert.equal(deploy.needs, "publish");
  assert.deepEqual(deploy.permissions, {
    contents: "write",
    actions: "read",
    pages: "write",
    "id-token": "write",
  });
  assert.deepEqual(publish.jobs.readback!.permissions, { contents: "read" });
  assert.doesNotMatch(JSON.stringify(publish), /\bsecrets\./u);
  const currentSource = readFileSync(path.join(workflows, "catalog-publish.yml"), "utf8");
  assert.match(currentSource, /browse_unchanged=\$\(node scripts\/public-catalog.mts unchanged/u);
  assert.match(currentSource, /\[ "\$browse_unchanged" = true \]/u);
  assert.ok(
    currentSource.indexOf("assemble-definition-repository") <
      currentSource.indexOf("Generate public development catalog pages"),
  );
  assert.match(currentSource, /--revision "\$COMMIT"/u);
  assert.match(currentSource, /--prior "\$RUNNER_TEMP\/catalog-work\/prior-browse"/u);
  assert.match(currentSource, /repository\/browse"/u);
  assert.match(currentSource, /browse_expected=.*repository\/browse\/index.html/u);
  assert.match(currentSource, /inputs_actual=.*catalog\/browse\/inputs.json/u);
  assert.match(currentSource, /deadline=\$\(\(SECONDS \+ 900\)\)/u);
  assert.match(
    currentSource,
    /--connect-timeout "\$connect_seconds" --max-time "\$request_seconds"/u,
  );
  assert.match(currentSource, /--max-filesize "\$2"/u);
  assert.doesNotMatch(currentSource, /curl -fsSL "/u);

  assert.deepEqual(Object.keys(sign.on), ["workflow_call"]);
  const job = sign.jobs.sign!;
  // The environment follows the role and can only be one of the four catalog environments.
  assert.deepEqual(job.environment, {
    name: "${{ inputs.role == 'official-definitions' && 'production-catalog-definitions' || inputs.role == 'official-policy' && 'production-catalog-policy' || inputs.role == 'snapshot' && 'production-catalog-snapshot' || 'production-catalog-timestamp' }}",
    deployment: false,
  });
  assert.deepEqual(job.permissions, { contents: "read" });
  const steps = job.steps!;
  const signing = steps.filter(
    (step) => step.env && Object.keys(step.env).some((k) => k.endsWith("_KEY")),
  );
  assert.equal(signing.length, 1);
  // Each key is selected only when the role matches; no other step or job sees secrets.
  for (const [name, value] of Object.entries(signing[0]!.env!))
    assert.match(
      value,
      new RegExp(
        `^\\$\\{\\{ inputs\\.role == '[a-z-]+' && secrets\\.${name} \\|\\| '' \\}\\}$`,
        "u",
      ),
    );
  const withoutSigning = structuredClone(sign);
  for (const step of withoutSigning.jobs.sign!.steps!) if (step.env) delete step.env;
  assert.doesNotMatch(JSON.stringify(withoutSigning), /\bsecrets\b/u);
  // The signing job restores no cache another workflow could write, and keeps no credentials.
  for (const step of steps) {
    if (step.uses?.startsWith("actions/setup-node@"))
      assert.equal(step.with?.["package-manager-cache"], false);
    if (step.uses?.startsWith("actions/checkout@"))
      assert.equal(step.with?.["persist-credentials"], false);
  }
  assert.match(signing[0]!.run!, /trap 'rm -rf "\$RUNNER_TEMP\/role-key"' EXIT/u);
  // The signer refuses a commit that is not on main before any key is read.
  const ancestry = steps.findIndex((step) => step.run?.includes("git merge-base --is-ancestor"));
  assert.ok(ancestry >= 0 && ancestry < steps.indexOf(signing[0]!));
  assert.equal(
    steps.find((step) => step.uses?.startsWith("actions/checkout@"))!.with?.["fetch-depth"],
    0,
  );
  // Every trigger publishes the newest CI-green main commit, never the triggering run's commit.
  assert.doesNotMatch(
    readFileSync(path.join(workflows, "catalog-publish.yml"), "utf8"),
    /workflow_run\.head_sha/u,
  );

  // No other workflow may name a catalog signing environment, except the retired
  // controller workflow, which admits only its controller tag until it is removed.
  const { readdirSync } = await import("node:fs");
  for (const name of readdirSync(workflows).filter((file) => file.endsWith(".yml"))) {
    const exempt = ["catalog-sign-role.yml", "application-update-production.yml"];
    if (exempt.includes(name)) continue;
    assert.doesNotMatch(
      readFileSync(path.join(workflows, name), "utf8"),
      /production-catalog-/u,
      name,
    );
  }
});

void test("a signed upstream mod support statement honors current opt-outs and reviews on retention", async () => {
  const { fixtureListing } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const { upstreamModSupportListingFormat } = await import("./readme-mod-sources.mts");
  const { checkModSupportStatementRegistry } = await import("./mod-support-statements.mts");
  const now = Date.parse("2026-11-29T12:00:00Z");
  const port = { ...fixtureListing, project_url: "https://github.com/fixture/port" };
  const canonical = { format_version: upstreamModSupportListingFormat, listings: [port] };
  const fact = {
    provider: "github" as const,
    repository_id: 42,
    repository: "fixture/port",
    readme_path: "README.md",
    readme_blob_sha: "1".repeat(40),
    line: 7,
    statement_sha256: "a".repeat(64),
    observed_at: "2026-11-29T00:00:00.000Z",
    fresh_until: "2026-12-27T00:00:00.000Z",
  };
  const reviews = (digest: string | undefined) =>
    checkModSupportStatementRegistry({
      format_version: 1,
      method: "fixture",
      statements:
        digest === undefined
          ? []
          : [
              {
                listing: port.id,
                repository: "fixture/port",
                readme_path: "README.md",
                readme_blob_sha: "1".repeat(40),
                line: 7,
                statement_sha256: digest,
              },
            ],
    });
  const current = reviews(fact.statement_sha256);
  const statement = (bytes: Buffer) =>
    requiredFixture(
      fixtureRecords(
        fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
      ).find(({ id }) => id === port.id),
    ).upstream_mod_support;
  const first = projectListingDelivery(canonical, [], null, {
    now,
    upstreamSupportDefaults: () => fact,
    upstreamSupportExcluded: new Set(),
  });
  assert.deepEqual(statement(first.bytes), fact);
  // An unreadable checkpoint keeps the fresh statement of an eligible listing.
  const outage = projectListingDelivery(canonical, [], first.bytes, {
    now,
    upstreamSupportExcluded: new Set(),
    upstreamSupportRegistry: current,
  });
  assert.deepEqual(statement(outage.bytes), fact);
  // A statement the current reviews removed or replaced is not republished.
  for (const changed of [reviews(undefined), reviews("b".repeat(64))])
    assert.equal(
      statement(
        projectListingDelivery(canonical, [], first.bytes, {
          now,
          upstreamSupportExcluded: new Set(),
          upstreamSupportRegistry: changed,
        }).bytes,
      ),
      undefined,
    );
  // A new opt-out removes it even though the checkpoint is unreadable.
  const optedOut = projectListingDelivery(canonical, [], first.bytes, {
    now,
    upstreamSupportExcluded: new Set([port.id]),
    upstreamSupportRegistry: current,
  });
  assert.equal(statement(optedOut.bytes), undefined);
  // Opt-outs that cannot be read retain nothing.
  const unknown = projectListingDelivery(canonical, [], first.bytes, { now });
  assert.equal(statement(unknown.bytes), undefined);
});

void test("exact provider cross-links enrich the signed listing without changing package authority", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const {
    stageModPortalProjection,
    CoreInspectionRefusal,
    ListingPublicationStop,
    projectListingDelivery,
  } = await import("./listing-observation-delivery.mts");
  const { listingModPortalDefaults } = await import("./listing-mod-portal-projection.mts");
  const { observationHash } = await import("./upstream-observer.mts");
  const { thunderstoreRegistryUrl } = await import("./upstream-mod-provider-registry.mts");
  const now = Date.parse("2026-11-26T00:00:00Z");
  const community = {
    community: "current-community",
    game_uuid: "12345678-1111-2222-3333-123456789abc",
    listed: true,
    gamebanana_game: 12345,
  };
  const registry = (
    communities: (Omit<typeof community, "listed"> & { listed: boolean | null })[] = [community],
  ) => ({
    exception: null,
    next_due_at: "2026-11-26T12:00:00Z",
    last_complete: {
      format: 1,
      schema: "0.3.0",
      source: thunderstoreRegistryUrl,
      observed_at: "2026-11-25T00:00:00Z",
      expires_at: "2026-11-27T00:00:00Z",
      response_sha256: "a".repeat(64),
      communities_sha256: observationHash(communities),
      communities,
    },
  });
  const catalog = {
    ports: [
      {
        id: fixtureListing.id,
        mod_provider_bindings: [{ provider: "gamebanana", game_id: 12345 }],
      },
    ],
  };
  const port = { ...fixtureListing };
  const unrelated = {
    ...port,
    id: "other-implementation",
    project_url: "https://github.com/fixture/other",
  };
  const canonical = { format_version: 16, listings: [port, unrelated] };
  const observation = fixturePolicy().listing_update.upstream_observation;
  const packageCandidate = { ...port, upstream_observation: observation };
  const rows = (bytes: Buffer) =>
    fixtureRecords(fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings);
  const row = (bytes: Buffer) => requiredFixture(rows(bytes).find(({ id }) => id === port.id));
  const packageOnly = projectListingDelivery(canonical, [packageCandidate], null);
  const first = projectListingDelivery(canonical, [packageCandidate], null, {
    modPortalDefaults: listingModPortalDefaults(catalog, registry(), new Set(), now),
  });
  assert.equal(first.generated_mod_portals, 1);
  assert.match(
    JSON.stringify(row(first.bytes).mod_portals),
    /thunderstore\.io\/c\/current-community/u,
  );
  assert.deepEqual(
    row(first.bytes).upstream_observation,
    row(packageOnly.bytes).upstream_observation,
  );
  assert.equal(rows(first.bytes).find(({ id }) => id === unrelated.id)?.mod_portals, undefined);

  const outage = projectListingDelivery(canonical, [], first.bytes, {
    modPortalDefaults: listingModPortalDefaults(
      catalog,
      { ...registry(), exception: "unavailable" },
      new Set(),
      now,
    ),
  });
  assert.equal(outage.changed, false);
  assert.equal(outage.retained, 1);
  const ambiguousRegistry = registry([
    {
      ...community,
      community: "another-community",
      game_uuid: "22345678-1111-2222-3333-123456789abc",
    },
    community,
  ]);
  const ambiguous = listingModPortalDefaults(catalog, ambiguousRegistry, new Set(), now);
  assert.equal(ambiguous(port, undefined), undefined);
  assert.ok(ambiguous(port, row(first.bytes)), "provider still confirms the published association");
  const unknownVisibility = listingModPortalDefaults(
    catalog,
    registry([{ ...community, listed: null }]),
    new Set(),
    now,
  );
  assert.equal(unknownVisibility(port, undefined), undefined);
  assert.ok(unknownVisibility(port, row(first.bytes)));
  const conflicting = (identity_conflicts: string[]) =>
    listingModPortalDefaults(
      catalog,
      { ...ambiguousRegistry, exception: "identity-changed", identity_conflicts },
      new Set(),
      now,
    );
  assert.equal(conflicting(["current-community"])(port, row(first.bytes)), undefined);
  assert.ok(conflicting(["another-community"])(port, row(first.bytes)));
  const defaults = listingModPortalDefaults(catalog, registry(), new Set(), now);
  const reviewedGameBanana = {
    id: "verified-mod-community",
    site: "community_site",
    url: "https://gamebanana.com/games/12345",
    name: "GameBanana",
    instructions: "Check the upstream community's setup instructions.",
  };
  const listingOnly = { ...unrelated, mod_portals: [reviewedGameBanana] };
  const listingOnlyDirectory = { format_version: 16, listings: [port, listingOnly] };
  const listingOnlyUpdate = projectListingDelivery(listingOnlyDirectory, [], first.bytes, {
    modPortalDefaults: defaults,
  });
  const publishedListingOnly = requiredFixture(
    rows(listingOnlyUpdate.bytes).find(({ id }) => id === listingOnly.id),
  );
  assert.deepEqual(publishedListingOnly.mod_portals, [
    reviewedGameBanana,
    {
      id: `obs-ts-12345-${community.game_uuid}`,
      site: "community_site",
      url: "https://thunderstore.io/c/current-community/",
      name: "Thunderstore",
      instructions: "Open the community to browse its mods.",
    },
  ]);
  assert.equal(listingOnlyUpdate.generated_mod_portals, 2);
  const staleSeed = {
    id: "obs-gh-thunderstore-7654",
    site: "community_site",
    url: "https://thunderstore.io/c/withdrawn/",
    name: "Thunderstore",
    instructions: "The upstream project lists this community. Follow its setup instructions.",
  };
  const admitted = {
    ...listingOnly,
    id: "github-7654",
    mod_portals: [reviewedGameBanana, staleSeed],
  };
  const registryFallback = projectListingDelivery(
    { format_version: 17, listings: [admitted] },
    [],
    null,
    { modPortalDefaults: defaults },
  );
  assert.deepEqual(rows(registryFallback.bytes)[0]?.mod_portals, publishedListingOnly.mod_portals);
  assert.equal(
    defaults(
      {
        ...port,
        mod_portals: [{ ...reviewedGameBanana, url: "https://gamebanana.com/games/12346" }],
      },
      row(first.bytes),
    ),
    undefined,
    "conflicting maintained identities cannot inherit the previous generated source",
  );
  assert.equal(
    defaults(
      {
        ...listingOnly,
        mod_portals: [{ ...reviewedGameBanana, url: "https://gamebanana.com/mods/12345" }],
      },
      undefined,
    ),
    undefined,
    "a package URL is not a reviewed game identity",
  );
  assert.ok(
    listingModPortalDefaults(catalog, undefined, new Set(), now)(listingOnly, publishedListingOnly),
    "an unavailable registry keeps the last accepted exact association",
  );
  assert.equal(
    listingModPortalDefaults(
      catalog,
      registry(),
      new Set([listingOnly.id]),
      now,
    )(listingOnly, publishedListingOnly),
    undefined,
    "a maintained exclusion also takes precedence for listing-only entries",
  );
  assert.equal(
    defaults(
      { ...port, mod_portals: [{ url: "https://THUNDERSTORE.IO/c/reviewed/" }] },
      row(first.bytes),
    ),
    undefined,
    "an authored provider link takes precedence",
  );
  const bound = { ...listingOnly, id: "github-123" };
  const boundBefore = projectListingDelivery({ format_version: 17, listings: [bound] }, [], null, {
    modPortalDefaults: defaults,
  });
  const renamed = {
    ...bound,
    project_url: "https://github.com/new-owner/renamed-game",
    release_url: "https://github.com/new-owner/renamed-game/releases",
  };
  const withoutRegistry = listingModPortalDefaults(catalog, undefined, new Set(), now);
  const boundAfter = projectListingDelivery(
    { format_version: 17, listings: [renamed] },
    [],
    boundBefore.bytes,
    { modPortalDefaults: withoutRegistry },
  );
  assert.equal(boundAfter.generated_mod_portals, 1);
  assert.equal(rows(boundAfter.bytes)[0]?.project_url, renamed.project_url);
  const retained = requiredFixture(rows(boundBefore.bytes)[0]);
  assert.deepEqual(rows(boundAfter.bytes)[0]?.mod_portals, retained.mod_portals);
  assert.equal(withoutRegistry({ ...renamed, id: "github-456" }, retained), undefined);
  assert.equal(
    withoutRegistry({ ...renamed, original_game: { id: "different-game" } }, retained),
    undefined,
  );
  assert.equal(
    withoutRegistry({ ...listingOnly, project_url: renamed.project_url }, publishedListingOnly),
    undefined,
  );
  const withdrawn = projectListingDelivery(canonical, [], first.bytes, {
    modPortalDefaults: listingModPortalDefaults(
      catalog,
      registry([{ ...community, listed: false }]),
      new Set(),
      now,
    ),
  });
  assert.equal(row(withdrawn.bytes).mod_portals, undefined);
  assert.deepEqual(
    row(withdrawn.bytes).upstream_observation,
    row(packageOnly.bytes).upstream_observation,
  );
  const excluded = listingModPortalDefaults(catalog, registry(), new Set([port.id]), now);
  assert.equal(excluded(port, row(first.bytes)), undefined);

  const capped = projectListingDelivery(canonical, [packageCandidate], null, {
    byteLimit: packageOnly.bytes.length,
    modPortalDefaults: listingModPortalDefaults(catalog, registry(), new Set(), now),
  });
  assert.equal(capped.deferred_mod_portals, 1);
  assert.deepEqual(capped.bytes, packageOnly.bytes);
  const reasons: string[] = [];
  for (const error of [
    new ListingPublicationStop("transport_bound", "encoded candidate too large", {}),
    new CoreInspectionRefusal("Core refused the optional mod website"),
    new ListingPublicationStop(
      "cover_reader_unavailable",
      "Released reader refused the candidate",
      {},
    ),
    new Error("Optional inspection timed out"),
  ]) {
    const accepted = await stageModPortalProjection(
      packageOnly,
      () => first,
      (candidate) => (candidate === first ? Promise.reject(error) : Promise.resolve("base stage")),
      (reason) => reasons.push(reason),
    );
    assert.deepEqual(accepted, { projection: packageOnly, staged: "base stage" });
  }
  assert.deepEqual(reasons, [
    "encoded candidate too large",
    "Core refused the optional mod website",
    "Released reader refused the candidate",
    "Optional inspection timed out",
  ]);
});

void test("signed projection keeps release observations through authored artwork changes", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const artwork = {
    game_id: 70,
    cover_id: 71,
    image_id: "fixturecover",
    image_sha256: "a".repeat(64),
    game_slug: "fixture-game",
    match_kind: "underlying-game",
  };
  const priorListing = { ...fixtureListing, artwork };
  const candidate = fixturePolicy(priorListing).listing_update;
  const directory = (listing: Record<string, unknown>) => ({
    format_version: 15,
    listings: [listing],
  });
  const now = Date.parse("2026-11-10T00:01:00Z");
  const initial = projectListingDelivery(directory(priorListing), [candidate], null, { now });
  const view = (bytes: Buffer) =>
    requiredFixture(
      fixtureRecords(
        fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
      )[0],
    );
  const initialObservation = requiredFixture(view(initial.bytes).upstream_observation);
  const steps = [
    { ...fixtureListing, artwork: { ...artwork, cover_id: 72, image_id: "replacement" } },
    { ...fixtureListing, collection_covers: [artwork] },
    { ...fixtureListing, media: [{ id: "new-scene", role: "screenshot" }] },
  ];
  let previous = initial.bytes;
  for (const listing of steps) {
    const next = projectListingDelivery(directory(listing), [], previous, { now });
    assert.equal(next.changed, true);
    assert.deepEqual(view(next.bytes), { ...listing, upstream_observation: initialObservation });
    previous = next.bytes;
  }

  const current = steps[steps.length - 1]!;
  const pending = projectListingDelivery(directory(current), [candidate], null, { now });
  assert.deepEqual(view(pending.bytes), { ...current, upstream_observation: initialObservation });

  const releaseChanges = [
    { ...current, project_url: "https://github.com/owner/different-game" },
    { ...current, release_url: "https://github.com/owner/other-release-feed/releases" },
    { ...current, download_block_reason: "An upstream package is restricted." },
    { ...current, download_asset_hints: { "linux-x86-64": ["linux", "64"] } },
  ];
  for (const listing of releaseChanges) {
    const next = projectListingDelivery(directory(listing), [candidate], previous, { now });
    assert.deepEqual(view(next.bytes), listing);
  }
});

void test("descriptive edition enrollment preserves independent release observations", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const edition = {
    id: "retail",
    title: "Retail edition",
    system: "super-nintendo",
    evidence_urls: ["https://example.com/retail"],
  };
  const original = {
    format_version: 1,
    id: "fixture-game",
    evidence_urls: ["https://example.com/game"],
    source_editions: [],
  };
  const before = { ...fixtureListing, original_game: original };
  const after = { ...before, original_game: { ...original, source_editions: [edition] } };
  const candidate = fixturePolicy(before).listing_update;
  const now = Date.parse("2026-11-10T00:01:00Z");
  const directory = (listing: Record<string, unknown>) => ({
    format_version: 16,
    listings: [listing],
  });
  const view = (bytes: Buffer) =>
    requiredFixture(
      fixtureRecords(
        fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
      )[0],
    );
  const prior = projectListingDelivery(directory(before), [candidate], null, { now });
  const observed = requiredFixture(view(prior.bytes).upstream_observation);
  const fromSigned = projectListingDelivery(directory(after), [], prior.bytes, { now });
  const fromCompleted = projectListingDelivery(directory(after), [candidate], null, { now });
  for (const result of [fromSigned, fromCompleted])
    assert.deepEqual(view(result.bytes), { ...after, upstream_observation: observed });

  const another = { ...edition, id: "second-edition" };
  const amendments = [
    { ...after, original_game: { ...after.original_game, id: "different-game" } },
    { ...after, project_url: "https://github.com/owner/another" },
    { ...after, download_block_reason: "An upstream package is restricted." },
    { ...after, download_asset_hints: { "linux-x86-64": ["linux"] } },
    {
      ...after,
      original_game: {
        ...original,
        source_editions: [
          {
            ...edition,
            verified_sources: [{ game_id: "game", variant_id: "v", representation_id: "file" }],
          },
        ],
      },
    },
    { ...after, original_game: { ...original, source_editions: [edition, edition] } },
  ];
  for (const changed of amendments)
    assert.deepEqual(
      view(projectListingDelivery(directory(changed), [candidate], prior.bytes, { now }).bytes),
      changed,
    );

  const replaced = {
    ...after,
    original_game: { ...original, source_editions: [{ ...edition, system: "windows" }, another] },
  };
  assert.deepEqual(
    view(
      projectListingDelivery(
        directory(replaced),
        [fixturePolicy(after).listing_update],
        fromSigned.bytes,
        { now },
      ).bytes,
    ),
    replaced,
  );
  const added = { ...after, original_game: { ...original, source_editions: [edition, another] } };
  assert.deepEqual(
    view(projectListingDelivery(directory(added), [], fromSigned.bytes, { now }).bytes),
    { ...added, upstream_observation: observed },
  );

  // Appending original-game evidence, alone or with an added edition, keeps the
  // signed observation. Removing, replacing or reordering evidence does not.
  const cited = {
    ...after,
    original_game: {
      ...after.original_game,
      evidence_urls: [...original.evidence_urls, "https://example.com/game/readme"],
    },
  };
  const citedWithEdition = {
    ...cited,
    original_game: { ...cited.original_game, source_editions: [edition, another] },
  };
  for (const enriched of [cited, citedWithEdition])
    assert.deepEqual(
      view(projectListingDelivery(directory(enriched), [], fromSigned.bytes, { now }).bytes),
      { ...enriched, upstream_observation: observed },
    );
  // Without an added edition, appended evidence keeps editions in their exact order.
  const twoEditions = {
    ...after,
    original_game: { ...original, source_editions: [edition, another] },
  };
  const twoSigned = projectListingDelivery(directory(twoEditions), [], fromSigned.bytes, { now });
  const reordered = {
    ...twoEditions,
    original_game: {
      ...twoEditions.original_game,
      evidence_urls: [...original.evidence_urls, "https://example.com/game/readme"],
      source_editions: [another, edition],
    },
  };
  assert.deepEqual(
    view(projectListingDelivery(directory(reordered), [], twoSigned.bytes, { now }).bytes),
    reordered,
  );
  for (const evidence of [
    [],
    ["https://example.com/other"],
    ["https://example.com/game/readme", "https://example.com/game"],
    ["https://example.com/game", "https://example.com/game"],
  ]) {
    const changed = {
      ...after,
      original_game: { ...after.original_game, evidence_urls: evidence },
    };
    assert.deepEqual(
      view(projectListingDelivery(directory(changed), [], fromSigned.bytes, { now }).bytes),
      changed,
    );
  }
});

void test("scheduled media projects the exact edition, retains signed defaults, and respects later exclusions", async () => {
  const { fixtureListing } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const {
    observeScheduledGameMedia,
    readScheduledGameMediaProposal,
    scheduledGameMediaDefaults,
    scheduledGameMediaProposal,
  } = await import("./listing-scheduled-game-media.mts");
  const { createIgdbInspector } = await import("./inspect-igdb-artwork.mts");
  const original_game: NonNullable<AuthoredListing["original_game"]> = {
    format_version: 1,
    id: "sample-game",
    evidence_urls: ["https://example.org/game"],
    source_editions: [
      {
        id: "sample-pc",
        title: "Sample game",
        system: "pc",
        evidence_urls: ["https://example.org/pc"],
      },
    ],
  };
  const donor = {
    ...fixtureListing,
    availability: "unknown",
    original_game,
  } satisfies AuthoredListing;
  const peer = { ...donor, id: "exact-peer", project_url: "https://github.com/team/exact-peer" };
  const distinct = {
    ...peer,
    id: "different-edition",
    original_game: {
      ...original_game,
      source_editions: original_game.source_editions.map((x) => ({ ...x, system: "dreamcast" })),
    },
  };
  const hidden = { ...peer, id: "explicit-clear", media: [] };
  const canonical = { format_version: 16, listings: [donor, peer, distinct, hidden] };
  const subject = {
    kind: "original" as const,
    game_id: "sample-game",
    source_edition_id: "sample-pc",
  };
  const asset = {
    id: "igdb-logo-original-90",
    role: "logo" as const,
    subject,
    edition_neutral: true,
    caption: "Game logo",
    url: "https://images.igdb.com/igdb/image/upload/t_logo_med_2x/sample.png",
    sha256: "a".repeat(64),
    width: 400,
    height: 200,
    attribution: "Game artwork via IGDB; copyright remains with its rights holders.",
    source_url: "https://www.igdb.com/games/sample-game",
    license: "LicenseRef-IGDB-Terms",
    rights_url: "https://www.twitch.tv/p/en/legal/developer-agreement/",
    igdb: {
      game_id: 80,
      record_id: 90,
      kind: "logo" as const,
      image_id: "sample",
      game_slug: "sample-game",
    },
  };
  const owner = {
    original_game_id: "sample-game",
    source_edition_id: "sample-pc",
    system: "pc",
    evidence_url: "https://example.org/pc",
  };
  const key = JSON.stringify(["sample-game", "sample-pc", "pc"]);
  const reviewed = new Map([
    [key, { ...owner, decision: "match" as const, game_id: 80, slug: "sample-game" }],
  ]);
  const preparation = {
    catalog: {
      ports: [
        {
          id: donor.id,
          name: donor.name,
          project_url: donor.project_url,
          presentation: { media: [asset] },
        },
      ],
    },
    records: [
      {
        port_id: donor.id,
        subject,
        role: asset.role,
        reason: "role-selected",
        image_id: "sample",
        provider_game_id: 80,
      },
    ],
    gone_media_targets: [],
  };
  const emitted = scheduledGameMediaProposal(preparation, [donor.id]);
  assert.deepEqual(emitted.additions, [{ id: donor.id, asset }]);
  const producerListings = canonical.listings;
  const incoming = { proposal: readScheduledGameMediaProposal(emitted), producerListings };
  const defaults = scheduledGameMediaDefaults(
    canonical.listings,
    [],
    reviewed,
    new Set(),
    incoming,
  );
  const signed = projectListingDelivery(canonical, [], null, { gameMediaDefaults: defaults });
  const projected = (
    JSON.parse(signed.bytes.toString()) as { directory: { listings: Record<string, unknown>[] } }
  ).directory.listings;
  const first = projected.find((row) => row.id === donor.id);
  assert.deepEqual(first?.media, defaults(donor));
  assert.deepEqual(projected.find((row) => row.id === peer.id)?.media, defaults(donor));
  assert.match(defaults(donor)[0]!.id, /^auto-igdb-[a-f0-9]{64}$/u);
  assert.equal(defaults(donor)[0]!.edition_neutral, undefined);
  assert.deepEqual(defaults(distinct), []);
  assert.deepEqual(defaults(hidden), []);

  const landscape = {
    ...asset,
    id: "igdb-landscape-cover-original-91",
    role: "landscape_cover" as const,
    caption: "Landscape cover",
    url: "https://images.igdb.com/igdb/image/upload/t_720p/wide.png",
    igdb: {
      ...asset.igdb,
      kind: "artwork" as const,
      image_id: "wide",
      record_id: 91,
      image_type: 4,
      image_type_name: "Key Art With Logo",
    },
  };
  const withLandscape = {
    ...emitted,
    additions: [...emitted.additions, { id: donor.id, asset: landscape }],
  };
  for (const invalid of [
    { ...landscape, width: 200 },
    { ...landscape, igdb: { ...landscape.igdb, image_type_name: "Key Art Without Logo" } },
  ]) {
    assert.throws(() =>
      readScheduledGameMediaProposal({
        ...emitted,
        additions: [{ id: donor.id, asset: invalid }],
      }),
    );
  }
  const landscapeDefaults = scheduledGameMediaDefaults(
    canonical.listings,
    [],
    reviewed,
    new Set(),
    {
      proposal: readScheduledGameMediaProposal(withLandscape),
      producerListings,
    },
  );
  const projectedRoles = (format: number) => {
    const result = projectListingDelivery(canonical, [], null, {
      listingFormatFloor: format,
      compatible: { ...canonical, format_version: format },
      gameMediaDefaults: landscapeDefaults,
    });
    const rows = (
      JSON.parse(result.bytes.toString()) as {
        directory: { listings: { id: string; media?: { role: string }[] }[] };
      }
    ).directory.listings;
    return rows
      .find(({ id }) => id === peer.id)
      ?.media?.map(({ role }) => role)
      .sort();
  };
  assert.deepEqual(projectedRoles(20), ["logo"]);
  assert.deepEqual(projectedRoles(21), ["landscape_cover", "logo"]);

  const { coverBackedMediaMatches, indexSharedCoverRows } =
    await import("./shared-cover-projection.mts");
  const coverDonor = {
    ...donor,
    artwork: {
      match_kind: "underlying-game" as const,
      game_id: 80,
      game_slug: "sample-game",
      cover_id: 55,
      image_id: "samplecover",
      image_sha256: "e".repeat(64),
    },
  };
  const authoredCovers: AuthoredPort[] = [
    { format_version: 1, listing: coverDonor },
    { format_version: 1, listing: peer },
    { format_version: 1, listing: distinct },
    { format_version: 1, listing: hidden, igdb_no_shared_cover: true },
  ];
  const tentative = coverBackedMediaMatches(authoredCovers, new Map());
  const matches = coverBackedMediaMatches(
    authoredCovers,
    new Map(),
    indexSharedCoverRows([coverDonor, peer]),
  );
  assert.deepEqual(
    [...matches].map(([id, value]) => [id, { ...value, confirmedBySignedCover: false }]),
    [...tentative],
  );
  assert.ok([...matches.values()].every(({ confirmedBySignedCover }) => confirmedBySignedCover));
  assert.deepEqual([...matches.keys()], [donor.id, peer.id]);
  const replaced = {
    ...coverDonor,
    artwork: { ...coverDonor.artwork, image_sha256: "f".repeat(64) },
  };
  const withoutSignedCover = coverBackedMediaMatches(
    authoredCovers,
    new Map(),
    indexSharedCoverRows([replaced]),
  );
  assert.equal(withoutSignedCover.get(peer.id)?.confirmedBySignedCover, false);
  const conflictingDonor = { ...peer, artwork: { ...coverDonor.artwork, game_id: 81 } };
  const conflictingMatches = coverBackedMediaMatches(
    [authoredCovers[0]!, { format_version: 1, listing: conflictingDonor }],
    new Map(),
    indexSharedCoverRows([coverDonor, peer]),
  );
  assert.equal(conflictingMatches.get(peer.id)?.claim, null);
  const coverBacked = scheduledGameMediaDefaults(
    [coverDonor, peer, distinct, hidden],
    [],
    new Map(),
    new Set(),
    { proposal: readScheduledGameMediaProposal(withLandscape), producerListings },
    { coverMediaMatches: matches },
  );
  assert.deepEqual(
    coverBacked(peer)
      .map(({ role }) => role)
      .sort(),
    ["landscape_cover", "logo"],
  );
  assert.deepEqual(coverBacked(distinct), []);
  assert.deepEqual(coverBacked({ ...peer, id: "other-consumer" }), []);
  const afterCoverChange = scheduledGameMediaDefaults(
    [coverDonor, peer],
    [{ ...peer, media: coverBacked(peer) }],
    new Map(),
    new Set(),
    { proposal: readScheduledGameMediaProposal(withLandscape), producerListings },
    { coverMediaMatches: withoutSignedCover },
  );
  assert.deepEqual(afterCoverChange(peer), coverBacked(peer));
  assert.deepEqual(afterCoverChange(coverDonor), []);
  const newAssetsWithoutSignedCover = scheduledGameMediaDefaults(
    [coverDonor, peer],
    [],
    new Map(),
    new Set(),
    { proposal: readScheduledGameMediaProposal(withLandscape), producerListings },
    { coverMediaMatches: withoutSignedCover },
  );
  assert.deepEqual(newAssetsWithoutSignedCover(peer), []);

  const deniedByConflict = scheduledGameMediaDefaults(
    [coverDonor, conflictingDonor],
    [],
    new Map(),
    new Set(),
    { proposal: readScheduledGameMediaProposal(withLandscape), producerListings },
    { coverMediaMatches: conflictingMatches },
  );
  assert.deepEqual(deniedByConflict(peer), []);
  const competing = {
    ...incoming,
    proposal: {
      ...emitted,
      additions: [{ id: donor.id, asset: { ...asset, sha256: "b".repeat(64) } }],
    },
  };
  const replay = scheduledGameMediaDefaults(
    canonical.listings,
    projected,
    reviewed,
    new Set(),
    competing,
  );
  assert.deepEqual(replay(peer), defaults(peer));
  const unchanged = projectListingDelivery(canonical, [], signed.bytes, {
    gameMediaDefaults: replay,
  });
  assert.equal(unchanged.changed, false);
  const managed = { ...peer, media: [{ role: "screenshot" }] };
  const managedDefaults = scheduledGameMediaDefaults(
    canonical.listings,
    [],
    reviewed,
    new Set(),
    incoming,
    {
      strict: new Map([
        [
          peer.id,
          { id: peer.id, project_url: peer.project_url, presentation: { media: managed.media } },
        ],
      ]),
    },
  );
  assert.deepEqual(managedDefaults(managed), []);
  const scene = {
    ...asset,
    id: "igdb-screenshot-original-90",
    role: "screenshot" as const,
    caption: "Original game screenshot",
    url: "https://images.igdb.com/igdb/image/upload/t_720p/sample.png",
    igdb: { ...asset.igdb, kind: "screenshot" as const },
  };
  const sceneInput = {
    ...incoming,
    proposal: { ...emitted, additions: [{ id: donor.id, asset: scene }] },
  };
  assert.deepEqual(
    scheduledGameMediaDefaults(canonical.listings, [], reviewed, new Set(), sceneInput)(peer),
    [],
  );
  const gone = createIgdbInspector(
    null,
    () => assert.fail("withdrawn media cannot decode"),
    async () => new Response(null, { status: 410 }),
  );
  const observation = await observeScheduledGameMedia(
    projected,
    competing.proposal,
    (id, role) => gone.inspectMediaImage(id, role),
    Date.now(),
  );
  assert.equal(gone.providerMetrics.image_requests, 1);
  assert.equal(observation.withdrawn.size, 1);
  assert.deepEqual(observation.proposal?.additions, []);
  const art = {
    ...asset,
    id: "auto-igdb-existing",
    role: "key_art" as const,
    caption: "Game key art",
    url: "https://images.igdb.com/igdb/image/upload/t_720p/sample.png",
    igdb: { ...asset.igdb, kind: "artwork" as const },
  };
  const header = {
    ...art,
    id: "igdb-header-original-90",
    role: "header" as const,
    caption: "Game background",
  };
  const incorrect = { ...header, width: 350 };
  let requests = 0;
  const validated = await observeScheduledGameMedia(
    [{ ...donor, media: [art] }],
    {
      ...emitted,
      additions: [
        { id: donor.id, asset: header },
        { id: donor.id, asset: incorrect },
      ],
    },
    async () => {
      requests++;
      return {
        width: 400,
        height: 200,
        bytes: 4,
        sha256: asset.sha256,
        format: "png",
        validator: "portcove-core",
      };
    },
    Date.now(),
    [header],
  );
  assert.equal(requests, 1);
  assert.deepEqual(validated.proposal?.additions, [{ id: donor.id, asset: header }]);
  assert.deepEqual(
    scheduledGameMediaDefaults(
      canonical.listings,
      projected,
      reviewed,
      new Set(),
      undefined,
      observation,
    )(peer),
    [],
  );
  assert.throws(
    () => readScheduledGameMediaProposal({ ...emitted, selected_ids: [] }),
    /Invalid scheduled media proposal/u,
  );
  const denied = scheduledGameMediaDefaults(
    canonical.listings,
    projected,
    new Map([[key, { ...owner, decision: "exclude" as const }]]),
    new Set(),
    incoming,
  );
  assert.deepEqual(denied(peer), []);
  assert.deepEqual(
    scheduledGameMediaDefaults(canonical.listings, [], new Map(), new Set(), incoming)(peer),
    [],
  );
  assert.throws(
    () =>
      readScheduledGameMediaProposal({
        ...emitted,
        additions: [
          { id: donor.id, asset: { ...asset, url: "https://www.example.org/foreign.png" } },
        ],
      }),
    /Invalid scheduled media proposal/u,
  );
});

void test("scheduled project covers require the exact upstream website and stay with that listing", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { prepareScheduledCovers, projectScheduledCovers } =
    await import("./listing-scheduled-cover.mts");
  const { readScheduledGameMediaProposal } = await import("./listing-scheduled-game-media.mts");
  const { createIgdbInspector } = await import("./inspect-igdb-artwork.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const project = {
    ...fixtureListing,
    id: "art-project",
    name: "Art Project",
    availability: "unknown" as const,
  };
  const other = {
    ...project,
    id: "art-other",
    project_url: "https://github.com/test/another-project",
  };
  const authored = [project, other].map((listing) => ({ format_version: 1 as const, listing }));
  const image = {
    sha256: "a".repeat(64),
    bytes: 4,
    width: 240,
    height: 360,
    format: "jpeg" as const,
    validator: "portcove-core" as const,
  };
  let inspections = 0;
  const observation = await prepareScheduledCovers(
    authored,
    new Set([project.id, other.id]),
    new Map(),
    {
      inspectGame: async () => [
        {
          id: 70,
          name: project.name,
          slug: "art-project",
          websites: [{ url: project.project_url }],
          cover: { id: 71, image_id: "projectcover" },
        },
      ],
      inspectImage: async () => {
        inspections++;
        return image;
      },
    },
    async () => 12345,
  );
  assert.equal(inspections, 1);
  assert.deepEqual(
    observation.progress.map(({ port_id, reason }) => [port_id, reason]),
    [
      [project.id, "role-selected"],
      [other.id, "identity-mismatch"],
    ],
  );
  const cover = observation.covers[0]!;
  assert.equal(observation.covers.length, 1);
  assert.equal(cover.artwork.match_kind, "port");
  const proposal = readScheduledGameMediaProposal({
    format_version: 1,
    selected_ids: [project.id, other.id],
    additions: [],
    covers: [cover],
  });
  assert.ok(proposal.covers);
  const options = {
    authored,
    reviewed: new Map(),
    previous: new Map(),
    source: new Map([
      [project.id, project],
      [other.id, other],
    ]),
    incoming: proposal.covers,
    shared: new Map(),
    denied: new Set<string>(),
    inspectRepository: async () => 12345,
    now: Date.now(),
  };
  const fresh = await projectScheduledCovers({ ...options, inspect: async () => image });
  const acceptedArtwork = { ...cover.artwork, observed_github_repository_id: 12345 };
  assert.deepEqual([...fresh.proposals], [[project.id, acceptedArtwork]]);
  const canonical = { format_version: 15, listings: [project, other] };
  const listing19 = projectListingDelivery(canonical, [], null, {
    compatible: { ...canonical, format_version: 19 },
    listingFormatFloor: 19,
    scheduledCovers: fresh.proposals,
  });
  const projectedArt = (bytes: Buffer) =>
    fixtureRecords(
      fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
    ).find((row) => row.id === project.id)?.artwork;
  assert.equal(projectedArt(listing19.bytes), undefined);
  const listing20 = projectListingDelivery(canonical, [], null, {
    compatible: { ...canonical, format_version: 20 },
    listingFormatFloor: 20,
    scheduledCovers: fresh.proposals,
  });
  assert.deepEqual(projectedArt(listing20.bytes), acceptedArtwork);
  const currentlyReused = projectListingDelivery(
    canonical,
    [fixturePolicy(project, { id: 12346, name: "owner/game" }).listing_update],
    listing20.bytes,
    {
      compatible: { ...canonical, format_version: 20 },
      scheduledCovers: fresh.proposals,
    },
  );
  assert.equal(projectedArt(currentlyReused.bytes), undefined);
  const alreadySigned = new Map([[project.id, { ...project, artwork: acceptedArtwork }]]);
  const outage = await projectScheduledCovers({
    ...options,
    previous: alreadySigned,
    incoming: [],
    inspect: async () => {
      throw Error("provider outage");
    },
  });
  assert.deepEqual([...outage.proposals], [[project.id, acceptedArtwork]]);
  const reused = await projectScheduledCovers({
    ...options,
    previous: alreadySigned,
    observedRepositoryIds: new Map([[project.id, 12346]]),
    inspectRepository: async () => 12346,
    inspect: async () => assert.fail("a reused GitHub URL must not inherit the previous cover"),
  });
  assert.equal(reused.proposals.size, 0);
  const removedByMaintainer = await projectScheduledCovers({
    ...options,
    previous: new Map([[project.id, { ...project, artwork: cover.artwork }]]),
    incoming: [],
    inspect: async () => assert.fail("removed authored artwork has no scheduled provenance"),
  });
  assert.equal(removedByMaintainer.proposals.size, 0);
  const moved = await projectScheduledCovers({
    ...options,
    authored: [{ ...authored[0]!, listing: { ...project, project_url: other.project_url } }],
    previous: alreadySigned,
    inspect: async () => assert.fail("the superseded project URL must not apply"),
  });
  assert.equal(moved.proposals.size, 0);
  const gone = createIgdbInspector(
    null,
    () => assert.fail("withdrawn cover cannot decode"),
    async () => new Response(null, { status: 410 }),
  );
  const withdrawn = await projectScheduledCovers({
    ...options,
    previous: alreadySigned,
    incoming: [],
    inspect: (id) => gone.inspectImage(id),
  });
  const publishedWithout = projectListingDelivery(canonical, [], listing20.bytes, {
    compatible: { ...canonical, format_version: 20 },
    scheduledCovers: withdrawn.proposals,
  }).bytes;
  const checkpoint = withdrawn.preservedCheckpoint.finish(publishedWithout)!;
  assert.ok(checkpoint);
  const renamed = { ...project, name: "Renamed project", project_url: other.project_url };
  const recovery = {
    ...options,
    authored: [{ ...authored[0]!, listing: renamed }],
    source: new Map([[project.id, renamed]]),
    incoming: [
      {
        ...cover,
        project: {
          name: renamed.name,
          project_url: renamed.project_url,
          github_repository_id: 12345,
        },
      },
    ],
    priorCheckpoint: { bytes: checkpoint, listing: publishedWithout },
    receiptDigest: `sha256:${"f".repeat(64)}`,
    now: options.now + 2,
    inspect: async () => image,
  };
  const staleRename = await projectScheduledCovers({ ...recovery, receiptStarted: options.now });
  assert.equal(staleRename.proposals.size, 0);
  const freshRename = await projectScheduledCovers({
    ...recovery,
    receiptStarted: options.now + 1,
  });
  assert.deepEqual([...freshRename.proposals], [[project.id, acceptedArtwork]]);
  const wrongProducer = await projectScheduledCovers({
    ...options,
    source: new Map([[project.id, { ...project, name: "Different project" }]]),
    inspect: async () => assert.fail("the producer must bind the same project declaration"),
  });
  assert.equal(wrongProducer.proposals.size, 0);
  assert.throws(
    () =>
      readScheduledGameMediaProposal({
        ...proposal,
        covers: [{ id: project.id, artwork: cover.artwork }],
      }),
    /Invalid scheduled cover proposal/u,
  );
});

void test("scheduled missing covers reuse an exact edition and survive transient provider failures", async (context) => {
  const { fixtureListing } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { prepareScheduledCovers, projectScheduledCovers } =
    await import("./listing-scheduled-cover.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const { checkedAuthoredPort } = await import("./catalog-authoring.mts");
  const { createIgdbInspector } = await import("./inspect-igdb-artwork.mts");
  const game = {
    format_version: 1,
    id: "cover-game",
    evidence_urls: ["https://example.org/game"],
    source_editions: [
      {
        id: "cover-pc",
        system: "pc",
        title: "Cover game",
        evidence_urls: ["https://example.org/edition"],
      },
    ],
  };
  const donor = { ...fixtureListing, original_game: game };
  const peer = { ...donor, id: "cover-peer", project_url: "https://github.com/test/cover-peer" };
  const withheld = { ...peer, id: "cover-opt-out" };
  const edition = game.source_editions[0]!;
  const reviewed = new Map([
    [
      JSON.stringify([game.id, edition.id, edition.system]),
      {
        decision: "match" as const,
        original_game_id: game.id,
        source_edition_id: edition.id,
        system: edition.system,
        evidence_url: edition.evidence_urls[0]!,
        game_id: 70,
        slug: "cover-game",
      },
    ],
  ]);
  const authored = [
    checkedAuthoredPort({ format_version: 1, listing: donor }),
    checkedAuthoredPort({ format_version: 1, listing: peer }),
    checkedAuthoredPort({ format_version: 1, listing: withheld, igdb_no_shared_cover: true }),
  ];
  const image = {
    sha256: "a".repeat(64),
    bytes: 4,
    width: 240,
    height: 360,
    format: "jpeg" as const,
    validator: "portcove-core" as const,
  };
  let games = 0;
  const prepared = await prepareScheduledCovers(
    authored,
    new Set([donor.id, peer.id, withheld.id]),
    reviewed,
    {
      inspectGame: async () => {
        games++;
        return [
          {
            id: 70,
            name: "Cover game",
            slug: "cover-game",
            cover: { id: 71, image_id: "covergame" },
          },
        ];
      },
      inspectImage: async () => image,
    },
  );
  assert.equal(games, 1);
  assert.equal(prepared.covers.length, 1);
  assert.deepEqual(
    prepared.progress.map(({ port_id, reason }) => [port_id, reason]),
    [
      [donor.id, "role-selected"],
      [peer.id, "role-selected"],
    ],
  );
  for (const matches of [
    [],
    [
      { id: 70, name: "Cover game", slug: "cover-game" },
      { id: 70, name: "Cover game", slug: "cover-game" },
    ],
  ]) {
    const unresolved = await prepareScheduledCovers(
      authored,
      new Set([donor.id, peer.id, withheld.id]),
      reviewed,
      {
        inspectGame: async () => matches,
        inspectImage: async () => assert.fail("unresolved identity must not fetch an image"),
      },
    );
    const reason = matches.length ? "identity-ambiguous" : "identity-not-found";
    assert.deepEqual(
      unresolved.progress.map(({ port_id, reason }) => [port_id, reason]),
      [
        [donor.id, reason],
        [peer.id, reason],
      ],
    );
    assert.deepEqual(unresolved.covers, []);
  }

  const otherGame = {
    ...game,
    id: "other-game",
    source_editions: [{ ...edition, id: "other-pc", title: "Other game" }],
  };
  const other = checkedAuthoredPort({
    format_version: 1,
    listing: { ...peer, id: "other-cover", original_game: otherGame },
  });
  const twoReviewed = new Map(reviewed).set(
    JSON.stringify(["other-game", "other-pc", edition.system]),
    {
      ...reviewed.values().next().value!,
      original_game_id: "other-game",
      source_edition_id: "other-pc",
      game_id: 80,
      slug: "other-game",
    },
  );
  const deadline = new AbortController();
  const { setTimeout: wait } = await import("node:timers/promises");
  const partial = await prepareScheduledCovers(
    [...authored, other],
    new Set([donor.id, peer.id, withheld.id, other.listing.id]),
    twoReviewed,
    {
      signal: deadline.signal,
      inspectGame: async (identity) => {
        if (fixtureRecord(identity).game_id === 80) {
          deadline.abort(new DOMException("Cover deadline expired", "TimeoutError"));
          await wait(1, undefined, { signal: deadline.signal });
        }
        return [
          {
            id: 70,
            name: "Cover game",
            slug: "cover-game",
            cover: { id: 71, image_id: "covergame" },
          },
        ];
      },
      inspectImage: async () => image,
    },
  );
  assert.deepEqual(partial.covers, prepared.covers);
  assert.deepEqual(
    partial.progress.map(({ port_id, reason }) => [port_id, reason]),
    [
      ...prepared.progress.map(({ port_id, reason }) => [port_id, reason]),
      [other.listing.id, "batch-provider-budget-exhausted"],
    ],
  );
  const { planDueGameMedia } = await import("./artwork-preparation-progress.mts");
  const root = mkdtempSync(path.join(os.tmpdir(), "portcove-cover-progress-"));
  context.after(() => rmSync(root, { recursive: true, force: true }));
  const ids = [donor.id, peer.id, other.listing.id];
  const now = Date.now();
  const plan = planDueGameMedia(
    root,
    ids.map((id) => ({ id, input_sha256: image.sha256 })),
    3,
    now,
  );
  assert.deepEqual(
    plan.finish(
      [
        ...partial.progress,
        {
          port_id: other.listing.id,
          role: "logo",
          reason: "role-selected",
          subject: { kind: "port", port_id: other.listing.id },
        },
      ],
      null,
      "partial-cover-fixture",
      now,
    ),
    { attempted: 3, deferred: 1 },
  );
  const retainedProgress = fixtureRecord(
    JSON.parse(
      readFileSync(path.join(root, `game-media-progress-${other.listing.id}.json`), "utf8"),
    ),
  );
  assert.equal(retainedProgress.deferred, true);
  assert.deepEqual(Object.values(fixtureRecord(retainedProgress.successful)), [
    new Date(now).toISOString(),
  ]);
  const options = {
    authored,
    reviewed,
    previous: new Map<string, Record<string, unknown>>(),
    source: new Map([[donor.id, donor]]),
    incoming: prepared.covers,
    shared: new Map(),
    denied: new Set<string>(),
    now: Date.now(),
  };
  const first = await projectScheduledCovers({ ...options, inspect: async () => image });
  const artwork = prepared.covers[0]!.artwork;
  assert.deepEqual(first.proposals.get(peer.id), artwork);
  assert.equal(first.proposals.has(withheld.id), false);
  const canonical = { format_version: 16, listings: [donor, peer, withheld] };
  const signed = projectListingDelivery(canonical, [], null, { scheduledCovers: first.proposals });
  const rows = fixtureRecords(
    fixtureRecord(fixtureRecord(JSON.parse(signed.bytes.toString())).directory).listings,
  );
  const previous = new Map(rows.map((row) => [String(row.id), row]));
  const outage = await projectScheduledCovers({
    ...options,
    previous,
    inspect: async () => {
      throw new Error("provider unavailable");
    },
  });
  assert.deepEqual(outage.preserved.get(peer.id), artwork);
  const drift = "b".repeat(64);
  const replacement = [{ id: donor.id, artwork: { ...artwork, image_sha256: drift } }];
  const held = await projectScheduledCovers({
    ...options,
    previous: new Map([[donor.id, { ...donor, artwork }]]),
    incoming: replacement,
    inspect: async () => ({ ...image, sha256: drift }),
  });
  assert.deepEqual(held.proposals.get(donor.id), artwork);
  assert.equal(held.proposals.has(peer.id), false);
  const outageAfterDrift = await projectScheduledCovers({
    ...options,
    incoming: [],
    previous: new Map([[donor.id, { ...donor, artwork }]]),
    inspect: async () => {
      throw new Error("provider unavailable after drift");
    },
  });
  assert.deepEqual(outageAfterDrift.preserved.get(donor.id), artwork);
  assert.equal(outageAfterDrift.proposals.has(peer.id), false);
  const upstreamHold = await projectScheduledCovers({
    ...options,
    held: new Set([artwork.image_id]),
    inspect: async () => image,
  });
  assert.equal(upstreamHold.proposals.size, 0);
  const gone = createIgdbInspector(
    null,
    () => assert.fail("withdrawn cover cannot decode"),
    async () => new Response(null, { status: 410 }),
  );
  const withdrawn = await projectScheduledCovers({
    ...options,
    previous,
    inspect: (id) => gone.inspectImage(id),
  });
  assert.equal(gone.providerMetrics.image_requests, 1);
  assert.equal(withdrawn.proposals.size, 0);
  const listing = projectListingDelivery(canonical, [], signed.bytes, {
    scheduledCovers: withdrawn.proposals,
  }).bytes;
  const checkpoint = withdrawn.preservedCheckpoint.finish(listing);
  assert.ok(checkpoint);
  const recovery = {
    ...options,
    priorCheckpoint: { bytes: checkpoint, listing },
    receiptDigest: `sha256:${"c".repeat(64)}`,
    now: options.now + 2_000,
    inspect: async () => image,
  };
  const replayed = await projectScheduledCovers({ ...recovery, receiptStarted: options.now });
  assert.equal(replayed.proposals.size, 0);
  const restored = await projectScheduledCovers({ ...recovery, receiptStarted: options.now + 1 });
  assert.deepEqual(restored.proposals.get(donor.id), artwork);
  assert.deepEqual(restored.proposals.get(peer.id), artwork);
  assert.deepEqual(restored.preservedCheckpoint.finish(listing), checkpoint);
  assert.deepEqual(restored.checkpointFor([withheld]).finish(listing), checkpoint);
  assert.notDeepEqual(restored.checkpointFor([{ ...donor, artwork }]).finish(listing), checkpoint);
  const conflicting = await projectScheduledCovers({
    ...recovery,
    receiptStarted: options.now + 1,
    source: new Map([
      [donor.id, donor],
      [peer.id, peer],
    ]),
    incoming: [...prepared.covers, { id: peer.id, artwork: { ...artwork, cover_id: 72 } }],
  });
  assert.equal(conflicting.proposals.size, 0);
  assert.deepEqual(conflicting.checkpointFor([{ ...donor, artwork }]).finish(listing), checkpoint);
  const renamed = "renamed-cover-game";
  const rejectedRenameReplay = await projectScheduledCovers({
    ...recovery,
    receiptStarted: options.now,
    reviewed: new Map(
      [...reviewed].map(([scope, decision]) => [scope, { ...decision, slug: renamed }]),
    ),
    incoming: [{ id: donor.id, artwork: { ...artwork, game_slug: renamed } }],
  });
  assert.equal(rejectedRenameReplay.proposals.size, 0);
  assert.equal(
    (await projectScheduledCovers({ ...options, previous, reviewed: new Map() })).proposals.size,
    0,
  );
});

void test("signed projection recomputes shared covers without changing the release observation", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const { checkedAuthoredPort } = await import("./catalog-authoring.mts");
  const { indexSharedCoverRows, projectExactSharedCovers, retainSharedCoverDefaults } =
    await import("./shared-cover-projection.mts");
  const game = {
    format_version: 1,
    id: "shared-game",
    evidence_urls: ["https://example.org/shared-game"],
    source_editions: [
      {
        id: "edition-one",
        system: "pc",
        title: "Shared game",
        evidence_urls: ["https://example.org/shared-edition"],
      },
    ],
  };
  const artwork = {
    game_id: 70,
    cover_id: 71,
    image_id: "sharedcover",
    image_sha256: "a".repeat(64),
    game_slug: "shared-game",
    match_kind: "underlying-game",
  };
  const recipient = { ...fixtureListing, original_game: game };
  const donor = {
    ...fixtureListing,
    id: "artwork-donor",
    name: "Shared cover donor",
    project_url: "https://github.com/fixture/artwork-donor",
    original_game: game,
    artwork,
  };
  const canonical = { format_version: 15, listings: [recipient, donor] };
  const candidate = {
    ...recipient,
    upstream_observation: fixturePolicy().listing_update.upstream_observation,
  };
  const authored = [recipient, donor].map((listing) =>
    checkedAuthoredPort({ format_version: 1, listing }),
  );
  const initial = projectListingDelivery(canonical, [candidate], null);
  const rows = (bytes: Buffer) =>
    fixtureRecords(fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings);
  const row = (bytes: Buffer) => requiredFixture(rows(bytes).find(({ id }) => id === recipient.id));
  const project = (
    previous: Buffer,
    gone = new Set<string>(),
    records = authored,
    holdNewForImages = new Set<string>(),
  ) =>
    projectListingDelivery(canonical, [], previous, {
      sharedCoverDefaults: projectExactSharedCovers({
        live: indexSharedCoverRows(rows(previous)),
        authored: records,
        excludedPortIds: new Set(),
        gone,
        checked: new Map(),
        deriveDefaultsForPublishedRecipients: true,
        holdNewForImages,
      }),
    });
  const admitted = project(initial.bytes);
  assert.deepEqual(row(admitted.bytes).artwork, artwork);
  assert.deepEqual(
    row(admitted.bytes).upstream_observation,
    row(initial.bytes).upstream_observation,
  );
  assert.deepEqual(
    { ...row(admitted.bytes), artwork: undefined },
    { ...row(initial.bytes), artwork: undefined },
  );
  assert.equal(project(admitted.bytes).changed, false);
  const assignedFormat = { ...canonical, format_version: 19 };
  const assign = (records = authored) =>
    projectListingDelivery(assignedFormat, [], initial.bytes, {
      sharedCoverDefaults: projectExactSharedCovers({
        live: indexSharedCoverRows(rows(initial.bytes)),
        authored: records,
        excludedPortIds: new Set(),
        gone: new Set(),
        checked: new Map(),
        deriveDefaultsForPublishedRecipients: true,
      }),
    });
  const assigned = assign();
  const assignedDirectory = fixtureRecord(
    fixtureRecord(JSON.parse(assigned.bytes.toString())).directory,
  );
  assert.equal(assignedDirectory.format_version, 19);
  assert.deepEqual(row(assigned.bytes).artwork, artwork);
  const optedOut = checkedAuthoredPort({ ...authored[0], igdb_no_shared_cover: true });
  const excluded = assign([optedOut, authored[1]!]);
  assert.equal(row(excluded.bytes).artwork, undefined);
  assert.deepEqual(rows(excluded.bytes).find(({ id }) => id === donor.id)?.artwork, artwork);
  const held = new Set([artwork.image_id]);
  assert.equal(row(project(initial.bytes, new Set(), authored, held).bytes).artwork, undefined);
  assert.equal(project(admitted.bytes, new Set(), authored, held).changed, false);

  const decisionScope = {
    original_game_id: game.id,
    source_edition_id: game.source_editions[0]!.id,
    system: game.source_editions[0]!.system,
    evidence_url: "https://example.org/reviewed-cover",
  };
  const withDecision = (decision: unknown) => [
    checkedAuthoredPort({ ...authored[0], igdb_original_media_v1: [decision] }),
    authored[1]!,
  ];
  const approved = { ...decisionScope, decision: "match", game_id: 70, slug: "shared-game" };
  const outsideScope = checkedAuthoredPort({
    format_version: 1,
    listing: {
      ...donor,
      id: "excluded-engine",
      project_url: "https://github.com/example/excluded-engine",
      implementation: {
        format_version: 1,
        methods: [
          {
            kind: "engine-reimplementation",
            evidence_urls: ["https://github.com/scummvm/scummvm"],
          },
        ],
        dependencies: [
          {
            kind: "runtime",
            project_url: "https://github.com/scummvm/scummvm",
            name: "Engine",
            confidence: "confirmed",
            evidence_urls: ["https://github.com/scummvm/scummvm"],
          },
        ],
      },
    },
    igdb_original_media_v1: [{ ...decisionScope, decision: "exclude" }],
  });
  assert.deepEqual(
    row(project(initial.bytes, new Set(), [...withDecision(approved), outsideScope]).bytes).artwork,
    artwork,
  );
  const staleDonor = indexSharedCoverRows(
    rows(initial.bytes).map((listing) =>
      listing.id === donor.id
        ? { ...listing, artwork: { ...artwork, game_slug: "former-slug" } }
        : listing,
    ),
  );
  assert.equal(
    projectExactSharedCovers({
      live: staleDonor,
      authored: withDecision(approved),
      excludedPortIds: new Set(),
      gone: new Set(),
      checked: new Map(),
    }).proposals.has(recipient.id),
    false,
  );
  for (const decision of [
    { ...approved, slug: "corrected-slug" },
    { ...approved, game_id: 72 },
    { ...decisionScope, decision: "exclude" },
  ]) {
    const corrected = withDecision(decision);
    for (const previous of [initial.bytes, admitted.bytes]) {
      const projection = project(previous, new Set(), corrected);
      assert.equal(row(projection.bytes).artwork, undefined);
      assert.deepEqual(
        row(projection.bytes).upstream_observation,
        row(initial.bytes).upstream_observation,
      );
      assert.deepEqual(rows(projection.bytes).find(({ id }) => id === donor.id)?.artwork, artwork);
      assert.equal(project(projection.bytes, new Set(), corrected).changed, false);
    }
  }

  const retain = (previous: Buffer, gone = new Set<string>()) =>
    projectListingDelivery(canonical, [], previous, {
      sharedCoverDefaults: retainSharedCoverDefaults(
        indexSharedCoverRows(rows(previous)),
        canonical.listings,
        gone,
      ),
    });
  assert.equal(retain(admitted.bytes).changed, false);
  assert.equal(retain(initial.bytes).changed, false);
  for (const prevented of [
    project(admitted.bytes, held),
    retain(admitted.bytes, held),
    ...[recipient.id, donor.id].map((excluded) =>
      project(
        admitted.bytes,
        new Set(),
        authored.map((record) =>
          checkedAuthoredPort({
            ...record,
            ...(record.listing.id === excluded ? { igdb_no_shared_cover: true } : {}),
          }),
        ),
      ),
    ),
  ]) {
    assert.equal(row(prevented.bytes).artwork, undefined);
    assert.deepEqual(
      row(prevented.bytes).upstream_observation,
      row(initial.bytes).upstream_observation,
    );
  }
  assert.throws(
    () =>
      checkedAuthoredPort({
        format_version: 1,
        listing: recipient,
        igdb_no_shared_cover: false,
      }),
    /shared cover exclusion must be true/u,
  );
});

void test("observer output is delivered as bounded compatible descriptive data with quiet replay and last-good retention", async () => {
  const { fixtureListing, fixturePolicy, fixtureDelivery } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const policy = fixturePolicy();
  const canonical = { format_version: 11, listings: [fixtureListing] };
  const first = projectListingDelivery(canonical, [policy.listing_update], null);
  assert.deepEqual(first.bytes, fixtureDelivery());
  const generated = readFileSync(
    new URL(
      "../crates/portcove-core/src/testdata/listing-observation-delivery.generated.json",
      import.meta.url,
    ),
  );
  assert.deepEqual(
    first.bytes,
    generated,
    "Core's signed-consumer fixture must be actual maintained producer output",
  );
  const document = fixtureRecord(JSON.parse(first.bytes.toString()));
  const directory = fixtureRecord(document.directory);
  const firstListing = requiredFixture(fixtureRecords(directory.listings)[0]);
  assert.equal(directory.format_version, 11);
  assert.equal(firstListing.implementation, undefined);
  assert.deepEqual(firstListing.download_asset_hints, fixtureListing.download_asset_hints);
  const expectedObservation = fixtureRecord(
    structuredClone(policy.listing_update.upstream_observation),
  );
  const expectedRelease = requiredFixture(fixtureRecords(expectedObservation.releases)[0]);
  const expectedAsset = requiredFixture(fixtureRecords(expectedRelease.assets)[0]);
  assert.equal(expectedAsset.sha256, null);
  delete expectedAsset.sha256;
  assert.deepEqual(firstListing.upstream_observation, expectedObservation);
  const before = structuredClone(canonical);
  for (const candidates of [
    [],
    [policy.listing_update],
    [
      {
        ...policy.listing_update,
        upstream_observation: {
          ...policy.listing_update.upstream_observation,
          status: "incomplete",
          releases: [],
        },
      },
    ],
  ]) {
    const replay = projectListingDelivery(canonical, candidates, first.bytes);
    assert.equal(replay.changed, false);
    assert.equal(replay.revision, first.revision);
    assert.deepEqual(replay.bytes, first.bytes);
  }
  assert.deepEqual(canonical, before);
  const current = {
    ...fixtureListing,
    download_block_reason: "Resolve current original-file requirements",
  };
  const corrected = projectListingDelivery(
    { format_version: 11, listings: [current] },
    [policy.listing_update],
    first.bytes,
  );
  const correctedDocument = fixtureRecord(JSON.parse(corrected.bytes.toString()));
  const row = requiredFixture(
    fixtureRecords(fixtureRecord(correctedDocument.directory).listings)[0],
  );
  assert.equal(row.download_block_reason, current.download_block_reason);
  assert.equal(
    row.upstream_observation,
    undefined,
    "a changed canonical declaration cannot reuse earlier observations",
  );
  assert.equal(corrected.revision, first.revision + 1);
});

void test("compact activation requires both capabilities from the reviewed released reader", async () => {
  const { requireCompactListingReader } = await import("./listing-observation-delivery.mts");
  const { compactListingCarrier } = await import("./listing-directory-carrier.mts");
  const capabilities = (listing_formats: number[], listing_delivery_carriers: string[]) => ({
    ok: true,
    command: "capabilities",
    data: {
      product: "Portcove",
      product_version: "fixture",
      listing_formats,
      listing_delivery_carriers,
    },
  });
  assert.throws(
    () => requireCompactListingReader(capabilities([11, 12, 13], ["json-v1"]), 13),
    /gzip-base64-json-v1 and listing format 13/u,
  );
  assert.throws(
    () => requireCompactListingReader(capabilities([11, 12], [compactListingCarrier]), 13),
    /gzip-base64-json-v1 and listing format 13/u,
  );
  assert.equal(
    requireCompactListingReader(capabilities([11, 12, 13], [compactListingCarrier]), 13),
    "fixture",
  );
});

void test("format 14 edition bindings require both released capabilities and stay out of older projections", async () => {
  const { fixtureListing, fixtureDelivery } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery, requireCompactListingReader } =
    await import("./listing-observation-delivery.mts");
  const { compactListingCarrier, encodeCompactListing, decodeRetainedCompactListing } =
    await import("./listing-directory-carrier.mts");
  const release = (listing_formats: number[], listing_delivery_carriers: string[]) => ({
    ok: true,
    command: "capabilities",
    data: {
      product: "Portcove",
      product_version: "fixture",
      listing_formats,
      listing_delivery_carriers,
    },
  });
  assert.equal(
    requireCompactListingReader(release([12, 13], [compactListingCarrier]), 13),
    "fixture",
  );
  for (const reader of [release([12, 13], [compactListingCarrier]), release([14], ["json-v1"])])
    assert.throws(
      () => requireCompactListingReader(reader, 14),
      /gzip-base64-json-v1 and listing format 14/u,
    );
  assert.equal(
    requireCompactListingReader(release([12, 13, 14], [compactListingCarrier]), 14),
    "fixture",
  );

  const edition = { id: "disc", title: "Original", system: "PlayStation", evidence_urls: [] };
  const original = {
    format_version: 1,
    id: "original",
    source_editions: [edition],
    evidence_urls: [],
  };
  const binding = { game_id: "original", variant_id: "disc", representation_id: "disc-bin" };
  const scene = { id: "scene", role: "screenshot", igdb: { kind: "screenshot" } };
  const legacy = { ...fixtureListing, original_game: original };
  const format13 = { ...legacy, media: [scene] };
  const current = {
    ...format13,
    original_game: {
      ...original,
      source_editions: [{ ...edition, verified_sources: [binding] }],
    },
  };
  const canonical = { format_version: 14, listings: [current] };
  const old = decodedListingDelivery(fixtureDelivery());
  const prior13 = Buffer.from(
    JSON.stringify({
      ...old,
      directory: { format_version: 13, listings: [format13] },
    }),
  );
  const completeSnapshot = (source: unknown, projection: unknown, previous: Buffer) =>
    projectListingDelivery(source, [], previous, { compatible: projection, now: 0 });
  const projected = completeSnapshot(canonical, canonical, prior13);
  const decoded = decodedListingDelivery(
    decodeRetainedCompactListing(encodeCompactListing(projected.bytes)),
  );
  assert.equal(decoded.directory.format_version, 14);
  assert.equal(projected.delivered_records, 1);
  assert.deepEqual(decoded.directory.listings[0]!.original_game, current.original_game);
  assert.deepEqual(decoded.directory.listings[0]!.media, [scene]);
  assert.equal(decoded.revision, old.revision + 1);

  assert.throws(
    () => completeSnapshot(canonical, { format_version: 13, listings: [format13] }, prior13),
    /changed canonical identities or format/u,
  );
  const removed = completeSnapshot(
    { format_version: 13, listings: [format13] },
    { format_version: 14, listings: [format13] },
    projected.bytes,
  );
  const withdrawn = decodedListingDelivery(removed.bytes).directory;
  assert.equal(withdrawn.format_version, 14);
  assert.deepEqual(withdrawn.listings[0]!.original_game, original);
});

void test("format 15 restrictions require the released reader and never reach older readers weaker", async () => {
  const { fixtureListing, fixtureDelivery } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery, requireCompactListingReader } =
    await import("./listing-observation-delivery.mts");
  const { compactListingCarrier, encodeCompactListing, decodeRetainedCompactListing } =
    await import("./listing-directory-carrier.mts");
  const release = (listing_formats: number[]) => ({
    ok: true,
    command: "capabilities",
    data: {
      product: "Portcove",
      product_version: "fixture",
      listing_formats,
      listing_delivery_carriers: [compactListingCarrier],
    },
  });
  assert.throws(
    () => requireCompactListingReader(release([12, 13, 14]), 15),
    /gzip-base64-json-v1 and listing format 15/u,
  );
  assert.equal(requireCompactListingReader(release([13, 14, 15]), 15), "fixture");

  const reason = "Fresh acquisition remains held for the documented permissions.";
  const restrictions = [
    {
      id: "download",
      effect: "hold",
      operations: ["download"],
      reason: "bundled-game-data",
      explanation: reason,
      tracking_issue: 1,
    },
  ];
  // Core exports the legacy string before its typed source; earlier formats
  // keep only the string (catalog/listings.rs export_format).
  const legacy = { ...fixtureListing, download_block_reason: reason };
  const current = { ...legacy, restrictions };
  const canonical = { format_version: 15, listings: [current] };
  const old = decodedListingDelivery(fixtureDelivery());
  const prior14 = Buffer.from(
    JSON.stringify({ ...old, directory: { format_version: 14, listings: [fixtureListing] } }),
  );
  const projected = projectListingDelivery(canonical, [], prior14, {
    compatible: canonical,
    now: 0,
  });
  const decoded = decodedListingDelivery(
    decodeRetainedCompactListing(encodeCompactListing(projected.bytes)),
  );
  assert.equal(decoded.directory.format_version, 15);
  assert.equal(decoded.directory.listings[0]!.download_block_reason, reason);
  assert.deepEqual(decoded.directory.listings[0]!.restrictions, restrictions);

  // The first format beyond the newest one the publisher can project.
  const { upstreamModSupportListingFormat } = await import("./readme-mod-sources.mts");
  assert.throws(
    () =>
      projectListingDelivery(
        { format_version: upstreamModSupportListingFormat + 1, listings: [current] },
        [],
        null,
        { now: 0 },
      ),
    /supported bounded canonical directory/u,
  );
});

void test("summary and manual setup edits preserve an independent signed release observation", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const directory = (listing: Record<string, unknown>) => ({
    format_version: 16,
    listings: [listing],
  });
  const view = (bytes: Buffer) =>
    requiredFixture(
      fixtureRecords(
        fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
      )[0],
    );
  const now = Date.parse("2026-11-10T00:01:00Z");
  const prior = projectListingDelivery(
    directory(fixtureListing),
    [fixturePolicy(fixtureListing).listing_update],
    null,
    { now },
  );
  const observed = requiredFixture(view(prior.bytes).upstream_observation);
  const guide = {
    steps: [{ title: "Get the game", instruction: "Use the upstream release page." }],
    warnings: [],
  };
  for (const edited of [
    { ...fixtureListing, summary: "A rewritten player summary." },
    { ...fixtureListing, manual_setup: guide },
  ])
    assert.deepEqual(
      view(projectListingDelivery(directory(edited), [], prior.bytes, { now }).bytes),
      { ...edited, upstream_observation: observed },
    );
  // Release identity fields still invalidate the signed observation.
  const renamed = { ...fixtureListing, name: "A different listing" };
  assert.deepEqual(
    view(projectListingDelivery(directory(renamed), [], prior.bytes, { now }).bytes),
    renamed,
  );
});

void test("format-16 mod website changes preserve an independent signed release observation", async () => {
  const { fixtureListing, fixtureDelivery } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const prior = fixtureDelivery();
  const observation = decodedListingDelivery(prior).directory.listings[0]!.upstream_observation;
  assert.ok(observation);
  const modPortal = {
    id: "community",
    site: "community_site",
    name: "Game mods",
    url: "https://mods.example.com/",
    instructions: "Read the community requirements.",
  };
  const added = { format_version: 16, listings: [{ ...fixtureListing, mod_portals: [modPortal] }] };
  const first = projectListingDelivery(added, [], prior, { compatible: added, now: 0 });
  assert.equal(first.retained, 1);
  const selected = decodedListingDelivery(first.bytes).directory.listings[0]!;
  assert.deepEqual(selected.upstream_observation, observation);
  assert.deepEqual(selected.mod_portals, [modPortal]);

  const removed = { format_version: 16, listings: [fixtureListing] };
  const second = projectListingDelivery(removed, [], first.bytes, { compatible: removed, now: 0 });
  const withdrawn = decodedListingDelivery(second.bytes).directory.listings[0]!;
  assert.deepEqual(withdrawn.upstream_observation, observation);
  assert.equal(withdrawn.mod_portals, undefined);
});

void test("format-18 setup links preserve release observations and require a supporting reader", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery, requireCompactListingReader } =
    await import("./listing-observation-delivery.mts");
  const { compactListingCarrier } = await import("./listing-directory-carrier.mts");
  const listing = {
    ...fixtureListing,
    original_game: {
      format_version: 1,
      id: "fixture-original",
      source_editions: [],
      evidence_urls: ["https://github.com/owner/game"],
    },
  };
  const prior = projectListingDelivery(
    { format_version: 17, listings: [listing] },
    [fixturePolicy(listing).listing_update],
    null,
  ).bytes;
  const observation = decodedListingDelivery(prior).directory.listings[0]!.upstream_observation;
  assert.ok(observation);
  const target = "separate-official-setup";
  const linked = { ...listing, official_setup_id: target };
  const directory = { format_version: 18, listings: [linked] };
  const projected = projectListingDelivery(directory, [], prior, { compatible: directory, now: 0 });
  assert.equal(projected.retained, 1);
  const delivered = decodedListingDelivery(projected.bytes).directory;
  assert.equal(delivered.format_version, 18);
  assert.equal(delivered.listings[0]!.official_setup_id, target);
  assert.deepEqual(delivered.listings[0]!.upstream_observation, observation);
  const reader = {
    ok: true,
    command: "capabilities",
    data: {
      product: "Portcove",
      product_version: "fixture",
      listing_formats: [16, 17],
      listing_delivery_carriers: [compactListingCarrier],
    },
  };
  assert.throws(() => requireCompactListingReader(reader, 18), /listing format 18/u);
  reader.data.listing_formats.push(18);
  assert.equal(requireCompactListingReader(reader, 18), "fixture");
});

void test("format 17 projects a new repository-bound listing and preserves earlier release facts", async () => {
  const { fixtureListing, fixtureDelivery, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery, requireCompactListingReader } =
    await import("./listing-observation-delivery.mts");
  const { compactListingCarrier, encodeCompactListing, decodeRetainedCompactListing } =
    await import("./listing-directory-carrier.mts");
  const reader = {
    ok: true,
    command: "capabilities",
    data: {
      product: "Portcove",
      product_version: "fixture",
      listing_formats: [15, 16],
      listing_delivery_carriers: [compactListingCarrier],
    },
  };
  assert.throws(() => requireCompactListingReader(reader, 17), /listing format 17/u);
  reader.data.listing_formats.push(17);
  assert.equal(requireCompactListingReader(reader, 17), "fixture");

  const prior = fixtureDelivery();
  const priorRow = decodedListingDelivery(prior).directory.listings[0]!;
  const admitted = {
    ...fixtureListing,
    id: "github-890",
    project_url: "https://github.com/owner/new-port",
  };
  const canonical = { format_version: 17, listings: [fixtureListing, admitted] };
  const candidate = fixturePolicy(admitted, { id: 890, name: "owner/new-port" }).listing_update;
  const reusedPath = fixturePolicy(admitted, { id: 891, name: "owner/new-port" }).listing_update;
  const projected = projectListingDelivery(canonical, [reusedPath, candidate], prior, {
    compatible: canonical,
    now: 0,
  });
  const decoded = decodedListingDelivery(
    decodeRetainedCompactListing(encodeCompactListing(projected.bytes)),
  );
  assert.equal(decoded.directory.format_version, 17);
  assert.deepEqual(
    decoded.directory.listings.find((row) => row.id === priorRow.id),
    priorRow,
  );
  const newRow = decoded.directory.listings.find((row) => row.id === admitted.id);
  assert.ok(newRow);
  assert.partialDeepStrictEqual(newRow.upstream_observation, {
    repository_id: 890,
    status: "complete",
    releases: [
      { assets: [{ url: `${admitted.project_url}/releases/download/v1.0/game-windows-x64.zip` }] },
    ],
  });
  assert.equal(newRow.artwork, undefined);
  assert.equal(newRow.mod_portals, undefined);
  const replay = projectListingDelivery(canonical, [reusedPath], projected.bytes, {
    compatible: canonical,
    now: 0,
  });
  assert.deepEqual(replay.bytes, projected.bytes);

  const badPrior = structuredClone(decoded);
  badPrior.directory.listings.find((row) => row.id === admitted.id)!.upstream_observation =
    reusedPath.upstream_observation;
  const repaired = projectListingDelivery(
    canonical,
    [reusedPath],
    Buffer.from(JSON.stringify(badPrior)),
    {
      compatible: canonical,
      now: 0,
    },
  );
  assert.equal(repaired.delivered_records, 2);
  assert.deepEqual(
    decodedListingDelivery(repaired.bytes).directory.listings.find((row) => row.id === admitted.id),
    admitted,
  );
});

void test("complete format-13 compact snapshots keep authored scenes and format-12 explanations", async () => {
  const { fixtureListing, fixtureDelivery } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const { encodeCompactListing, decodeRetainedCompactListing } =
    await import("./listing-directory-carrier.mts");
  const implementation = { kind: "native_port" };
  const scene = { id: "scene", role: "screenshot", igdb: { kind: "screenshot" } };
  const authored = { ...fixtureListing, implementation, media: [scene] };
  const canonical = { format_version: 13, listings: [authored] };
  const prior = fixtureDelivery();
  const compact = projectListingDelivery(canonical, [], prior, { compatible: canonical, now: 0 });
  assert.equal(compact.delivered_records, 1);
  const decoded = decodedListingDelivery(
    decodeRetainedCompactListing(encodeCompactListing(compact.bytes)),
  );
  assert.equal(decoded.directory.format_version, 13);
  assert.deepEqual(decoded.directory.listings[0]!.media, [scene]);
  assert.deepEqual(decoded.directory.listings[0]!.implementation, implementation);
  const old = decodedListingDelivery(prior);
  assert.deepEqual(
    decoded.directory.listings[0]!.upstream_observation,
    old.directory.listings[0]!.upstream_observation,
  );
  assert.equal(compact.retained, 1);
  assert.equal(decoded.revision, old.revision + 1);
  const changedSource = {
    format_version: 13,
    listings: [{ ...authored, project_url: "https://github.com/other/game" }],
  };
  const changed = projectListingDelivery(changedSource, [], prior, {
    compatible: changedSource,
    now: 0,
  });
  assert.equal(
    decodedListingDelivery(changed.bytes).directory.listings[0]!.upstream_observation,
    undefined,
  );
  const withdrawnScene = {
    format_version: 12,
    listings: [{ ...fixtureListing, implementation }],
  };
  const next = projectListingDelivery(withdrawnScene, [], compact.bytes, {
    compatible: { ...withdrawnScene, format_version: 13 },
    now: 0,
  });
  const nextDirectory = decodedListingDelivery(next.bytes).directory;
  assert.equal(nextDirectory.format_version, 13);
  assert.equal(nextDirectory.listings[0]!.media, undefined);
});

void test("an absent observed digest frees signed capacity without counting a retained observation as new", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const existing = fixturePolicy().listing_update;
  const previous = Buffer.from(
    JSON.stringify({
      listing_delivery_schema: 1,
      revision: 7,
      withdrawn_ids: [],
      directory: { format_version: 11, listings: [existing] },
    }),
  );
  const canonical = { format_version: 11, listings: [fixtureListing] };
  const compact = projectListingDelivery(canonical, [], previous);
  assert.equal(compact.revision, 8);
  assert.equal(compact.updated, 0);
  assert.equal(compact.retained, 1);
  assert.equal(previous.length - compact.bytes.length, Buffer.byteLength(',"sha256":null'));

  const newListing = { ...fixtureListing, id: "another-project" };
  const incoming = fixturePolicy(newListing).listing_update;
  const incomingObservation = fixtureRecord(incoming.upstream_observation);
  const incomingRelease = requiredFixture(fixtureRecords(incomingObservation.releases)[0]);
  const incomingAsset = requiredFixture(fixtureRecords(incomingRelease.assets)[0]);
  incomingAsset.sha256 = "a".repeat(64);
  const directory = { format_version: 11, listings: [fixtureListing, newListing] };
  const bounded = projectListingDelivery(directory, [incoming, existing], previous);
  assert.equal(bounded.delivered_records, 2);
  assert.equal(bounded.updated, 1);
  const delivered = fixtureRecord(fixtureRecord(JSON.parse(bounded.bytes.toString())).directory);
  const newRow = requiredFixture(
    fixtureRecords(delivered.listings).find((row) => row.id === newListing.id),
  );
  assert.deepEqual(newRow.upstream_observation, incomingObservation);
  const oldObservation = fixtureRecord(existing.upstream_observation);
  const oldRelease = requiredFixture(fixtureRecords(oldObservation.releases)[0]);
  assert.equal(requiredFixture(fixtureRecords(oldRelease.assets)[0]).sha256, null);
  const replay = projectListingDelivery(directory, [existing, incoming], bounded.bytes);
  assert.equal(replay.changed, false);
  assert.equal(replay.revision, bounded.revision);
  assert.equal(replay.updated, 0);
  assert.deepEqual(replay.bytes, bounded.bytes);
});

void test("descriptive delivery replaces a mixed historical release window with the bound namespace", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const root = "https://github.com/owner/game/releases";
  const listing = { ...fixtureListing, release_url: `${root}/tag/client%2Fv1` };
  const directory = { format_version: 11, listings: [listing] };
  const observation = fixtureRecord(fixturePolicy().listing_update.upstream_observation);
  const release = requiredFixture(fixtureRecords(observation.releases)[0]);
  const scopedRelease = {
    ...release,
    version: "client/v1",
    release_url: `${root}/tag/client%2Fv1`,
    assets: [],
  };
  const scoped = {
    ...listing,
    upstream_observation: { ...observation, releases: [scopedRelease] },
  };
  const valid = projectListingDelivery(directory, [scoped], null);
  const retained = fixtureRecord(JSON.parse(valid.bytes.toString()));
  const rows = fixtureRecords(fixtureRecord(retained.directory).listings);
  const retainedObservation = fixtureRecord(requiredFixture(rows[0]).upstream_observation);
  const mixed = [
    {
      ...scopedRelease,
      id: Number(release.id) + 1,
      version: "server/v2",
      release_url: `${root}/tag/server%2Fv2`,
    },
    scopedRelease,
  ];
  retainedObservation.releases = mixed;
  const old = Buffer.from(JSON.stringify(retained));
  const rejected = projectListingDelivery(
    directory,
    [{ ...listing, upstream_observation: { ...observation, releases: mixed } }],
    old,
  );
  const check = (bytes: Buffer) =>
    fixtureRecord(
      requiredFixture(
        fixtureRecords(
          fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
        )[0],
      ),
    );
  assert.equal(check(rejected.bytes).upstream_observation, undefined);
  const replacement = projectListingDelivery(directory, [scoped], old);
  assert.deepEqual(fixtureRecord(check(replacement.bytes).upstream_observation).releases, [
    scopedRelease,
  ]);
});

void test("descriptive delivery encodes an exact GitHub slash tag from a retained observation", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const candidate = fixturePolicy().listing_update;
  const observation = fixtureRecord(candidate.upstream_observation);
  const release = requiredFixture(fixtureRecords(observation.releases)[0]);
  const asset = requiredFixture(fixtureRecords(release.assets)[0]);
  const tag = "preview-builds/1.2.0-preview1";
  const root = "https://github.com/owner/game/releases";
  const name = "game-windows-x64.zip";
  const raw = `${root}/download/${tag}/${name}`;
  const encoded = `${root}/download/${encodeURIComponent(tag)}/${name}`;
  const listing = { format_version: 11, listings: [fixtureListing] };
  const deliver = (url: string, version = tag) =>
    projectListingDelivery(
      listing,
      [
        {
          ...candidate,
          upstream_observation: {
            ...observation,
            releases: [
              {
                ...release,
                version,
                release_url: `${root}/tag/${encodeURIComponent(version)}`,
                assets: [{ ...asset, url }],
              },
            ],
          },
        },
      ],
      null,
    );
  const result = deliver(raw);
  assert.deepEqual(result.bytes, deliver(encoded).bytes);
  const plain = `${root}/download/v1.0/${name}`;
  assert.deepEqual(
    deliver(plain.replace("owner/game", "Owner/GAME"), "v1.0").bytes,
    deliver(plain, "v1.0").bytes,
  );
  for (const suffix of ["?", "#"]) {
    const invalid = plain.replace("owner/game", "Owner/GAME") + suffix;
    assert.ok(deliver(invalid, "v1.0").bytes.toString().includes(invalid));
  }
  const directory = fixtureRecord(fixtureRecord(JSON.parse(result.bytes.toString())).directory);
  const published = requiredFixture(fixtureRecords(directory.listings)[0]);
  const publishedObservation = fixtureRecord(published.upstream_observation);
  const publishedRelease = requiredFixture(fixtureRecords(publishedObservation.releases)[0]);
  const expected: Record<string, unknown> = { ...asset, url: encoded };
  delete expected.sha256;
  assert.deepEqual(publishedRelease.assets, [expected]);
  assert.equal(publishedObservation.facts_sha256, observation.facts_sha256);
  assert.equal(publishedObservation.observed_at, observation.observed_at);
  assert.equal(asset.url, `${root}/download/v1.0/${name}`);
  for (const invalid of [
    raw.replace("owner/game", "other/game"),
    raw.replace(tag, "preview-builds/1.2.0-preview2"),
    raw.replace(name, "other.zip"),
    `${raw}?unexpected=1`,
  ]) {
    assert.ok(deliver(invalid).bytes.toString().includes(invalid));
  }
});

void test("only the dynamic listing target is excluded from fixed input comparison", async () => {
  const { sameStaticPublicationTargets } = await import("./catalog-publish.mts");
  const fixed = { "definitions/index.json": "a".repeat(64) };
  assert.equal(
    sameStaticPublicationTargets(fixed, {
      ...fixed,
      "policy/official/catalog.listings.json": "b".repeat(64),
    }),
    true,
  );
  assert.equal(
    sameStaticPublicationTargets(fixed, {
      ...fixed,
      "policy/official/unexpected.json": "b".repeat(64),
    }),
    false,
  );
  assert.equal(
    sameStaticPublicationTargets(
      { ...fixed, "policy/official/catalog.listings.json": "c".repeat(64) },
      { ...fixed, "policy/official/catalog.listings.json": "b".repeat(64) },
    ),
    false,
  );
});

void test("last-good data must be referenced in the verified role and exact physical inventory", async (t) => {
  const { fixtureDelivery } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { verifiedPriorListing, priorListingForRenewal, listingDeliveryTarget } =
    await import("./listing-observation-delivery.mts");
  const { createHash } = await import("node:crypto");
  const prior = temp(t),
    bytes = fixtureDelivery(),
    sha = createHash("sha256").update(bytes).digest("hex");
  const target = `targets/${sha}.${listingDeliveryTarget}`;
  site(prior, { [listingDeliveryTarget]: sha });
  put(prior, target, bytes.toString());
  const report = {
    schema_version: 1,
    authority: "none",
    files: [{ target, sha256: sha, bytes: bytes.length }],
  };
  assert.deepEqual(await verifiedPriorListing(prior, report), bytes);
  const renewal = await priorListingForRenewal(prior, 1);
  assert.deepEqual(renewal.bytes, bytes);
  assert.equal(renewal.changed, false);
  assert.equal(renewal.updated, 0);
  await assert.rejects(verifiedPriorListing(prior, { ...report, files: [] }), /not referenced/u);
  put(prior, target, bytes.toString() + " ");
  await assert.rejects(verifiedPriorListing(prior, report), /bytes differ/u);
  await assert.rejects(priorListingForRenewal(prior, 1), /target digest differs/u);
  site(prior, {});
  assert.equal(
    await verifiedPriorListing(prior, report),
    null,
    "an unreferenced historical target blob is never selected",
  );
});

void test("completed source observations stay bound to current canonical provider, hints and route facts", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { completedListingCandidates, projectListingDelivery } =
    await import("./listing-observation-delivery.mts");
  const { releaseObservationListingFields } = await import("./listing-observation-declaration.mts");
  const { checkpoint, progress, keyOf } =
    await import("./fixtures/upstream-checkpoint-fixture.mts");
  const policy = fixturePolicy(),
    canonical = { format_version: 11, listings: [fixtureListing] };
  const state = checkpoint({
    [keyOf("owner/game")]: progress("owner/game", [], {
      repository_id: 42,
      last_complete_facts_sha256: policy.facts_sha256,
      last_complete_policies: [policy],
    }),
  });
  const input = {
    revision: "existing-observer-run-fixture",
    config_sha256: "a".repeat(64),
    checkpoint: state,
    catalog: { ports: [], listings: [fixtureListing] },
  };
  const retained = completedListingCandidates(input, { ports: [] }, canonical);
  assert.equal(retained.length, 1);
  const compactInput = {
    ...input,
    checkpoint: checkpoint({
      [keyOf("owner/game")]: progress("owner/game", [], {
        repository_id: 42,
        last_complete_facts_sha256: policy.facts_sha256,
        last_complete_policies: [
          { ...policy, listing_update: releaseObservationListingFields(policy.listing_update) },
        ],
      }),
    }),
  };
  const compactCandidates = completedListingCandidates(compactInput, { ports: [] }, canonical);
  assert.equal(compactCandidates.length, 1);
  const now = Date.now();
  assert.deepEqual(
    projectListingDelivery(canonical, compactCandidates, null, { now }),
    projectListingDelivery(canonical, retained, null, { now }),
  );
  const original = {
    format_version: 1,
    id: "original-game",
    evidence_urls: [],
    source_editions: [],
  };
  const listingWithOriginal = { ...fixtureListing, original_game: original };
  const earlierPolicy = fixturePolicy(listingWithOriginal);
  const earlierInput = {
    ...input,
    catalog: { ports: [], listings: [listingWithOriginal] },
    checkpoint: checkpoint({
      [keyOf("owner/game")]: progress("owner/game", [], {
        repository_id: 42,
        last_complete_facts_sha256: earlierPolicy.facts_sha256,
        last_complete_policies: [earlierPolicy],
      }),
    }),
  };
  const laterListing = {
    ...listingWithOriginal,
    original_game: {
      ...original,
      source_editions: [
        { id: "retail", title: "Original retail", system: "super-nintendo", evidence_urls: [] },
      ],
    },
  };
  assert.deepEqual(
    completedListingCandidates(
      earlierInput,
      { ports: [] },
      {
        ...canonical,
        listings: [laterListing],
      },
    ),
    [earlierPolicy.listing_update],
  );

  const moved = { ...fixtureListing, project_url: "https://github.com/new/game" };
  assert.equal(
    completedListingCandidates(input, { ports: [] }, { format_version: 12, listings: [moved] })
      .length,
    0,
  );
  const hinted = { ...fixtureListing, download_asset_hints: { "windows-x86-64": ["changed"] } };
  assert.equal(
    completedListingCandidates(input, { ports: [] }, { format_version: 12, listings: [hinted] })
      .length,
    0,
  );
  assert.equal(
    completedListingCandidates(
      input,
      { ports: [{ id: fixtureListing.id, release: { repository: "owner/game" } }] },
      canonical,
    ).length,
    0,
    "an observation of a listing cannot acquire a new managed-route binding",
  );

  const managed = {
    id: fixtureListing.id,
    channels: ["stable"],
    release: { repository: "owner/game" },
  };
  const managedInput = { ...input, catalog: { ...input.catalog, ports: [managed] } };
  const editionManagedInput = {
    ...earlierInput,
    catalog: {
      ...earlierInput.catalog,
      ports: [{ ...managed, presentation: { original_game: original } }],
    },
  };
  const editionManagedPort = {
    ...managed,
    presentation: { original_game: laterListing.original_game },
  };
  const editionDirectory = { ...canonical, listings: [laterListing] };
  assert.deepEqual(
    completedListingCandidates(
      editionManagedInput,
      { ports: [editionManagedPort] },
      editionDirectory,
    ),
    [earlierPolicy.listing_update],
  );
  assert.deepEqual(
    completedListingCandidates(
      editionManagedInput,
      { ports: [{ ...editionManagedPort, release: { repository: "other/game" } }] },
      editionDirectory,
    ),
    [],
    "descriptive edition enrollment does not authorize a change in the managed release source",
  );

  const artwork = {
    game_id: 70,
    cover_id: 71,
    image_id: "fixturecover",
    image_sha256: "a".repeat(64),
    game_slug: "fixture-game",
    match_kind: "underlying-game",
  };
  const illustrated = { ...fixtureListing, artwork };
  const illustratedDirectory = { ...canonical, listings: [illustrated] };
  const illustratedPort = { ...managed, presentation: { artwork } };
  assert.deepEqual(
    completedListingCandidates(managedInput, { ports: [illustratedPort] }, illustratedDirectory),
    [policy.listing_update],
  );
  assert.deepEqual(
    completedListingCandidates(
      {
        ...managedInput,
        catalog: { ...input.catalog, ports: [illustratedPort], listings: [illustrated] },
      },
      { ports: [managed] },
      canonical,
    ),
    [policy.listing_update],
  );
  const changedRelease = { ...illustratedPort, release: { repository: "owner/other-game" } };
  assert.deepEqual(
    completedListingCandidates(managedInput, { ports: [changedRelease] }, illustratedDirectory),
    [],
  );

  const reusedPath = { ...fixtureListing, id: "github-891" };
  const correctIdentity = { ...fixtureListing, id: "github-42" };
  const matching = fixturePolicy(correctIdentity);
  const mismatch = fixturePolicy(reusedPath);
  const listings = [reusedPath, correctIdentity];
  const gaps: string[] = [];
  const reusedPathInput = {
    ...input,
    catalog: { ports: [], listings },
    checkpoint: checkpoint({
      [keyOf("owner/game")]: progress("owner/game", [], {
        repository_id: 42,
        last_complete_facts_sha256: matching.facts_sha256,
        last_complete_policies: [mismatch, matching],
      }),
    }),
  };
  assert.deepEqual(
    completedListingCandidates(
      reusedPathInput,
      { ports: [] },
      { format_version: 17, listings },
      Date.now(),
      gaps,
    ),
    [matching.listing_update],
  );
  assert.deepEqual(gaps, ["github-891: observer result names a different GitHub repository ID"]);
});

void test("compact publication rebinds the exact decoded directory to its separate retained physical identity", async (t) => {
  const { createHash } = await import("node:crypto");
  const { fixtureDelivery } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { verifiedPriorListing, priorListingForRenewal } =
    await import("./listing-observation-delivery.mts");
  const { compactListingDeliveryTarget, encodeCompactListing, decodeRetainedCompactListing } =
    await import("./listing-directory-carrier.mts");
  const prior = temp(t);
  const decoded = fixtureDelivery();
  const raw = encodeCompactListing(decoded);
  const sha = createHash("sha256").update(raw).digest("hex");
  const target = `targets/${sha}.${compactListingDeliveryTarget}`;
  assert.deepEqual(encodeCompactListing(decoded), raw);
  assert.deepEqual(decodeRetainedCompactListing(raw), decoded);
  assert.deepEqual(
    raw,
    readFileSync(
      new URL(
        "../crates/portcove-core/src/testdata/compact-listing-delivery.generated.json",
        import.meta.url,
      ),
    ),
  );
  site(prior, { [compactListingDeliveryTarget]: sha });
  put(prior, target, raw.toString());
  const report = {
    schema_version: 1,
    authority: "none",
    files: [{ target, sha256: sha, bytes: raw.length }],
  };
  assert.deepEqual(await verifiedPriorListing(prior, report, compactListingDeliveryTarget), raw);
  const renewal = await priorListingForRenewal(prior, 1, compactListingDeliveryTarget);
  assert.deepEqual(renewal.bytes, decoded);
  assert.deepEqual(renewal.wire, raw);
  await assert.rejects(
    verifiedPriorListing(
      prior,
      { ...report, files: [{ target, sha256: "c".repeat(64), bytes: raw.length }] },
      compactListingDeliveryTarget,
    ),
    /not referenced/u,
  );
});

void test("a reviewed compact withdrawal keeps the other delivered listings", async () => {
  const { fixtureDelivery } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const before = decodedListingDelivery(fixtureDelivery());
  const released = before.directory.listings[0]!;
  const wire = (value: unknown) => Buffer.from(JSON.stringify(value));
  const compactOnly = { ...released, id: "compact-only" };
  const newerDirectory = {
    ...before.directory,
    listings: [...before.directory.listings, compactOnly],
  };
  const active = wire({ ...before, directory: newerDirectory, revision: 3 });
  const refreshed = projectListingDelivery(newerDirectory, [], active, {
    revisionFloor: 4,
    compatible: newerDirectory,
    withdrawals: [released.id],
  });
  const actual = decodedListingDelivery(refreshed.bytes);
  assert.equal(actual.revision, 5);
  assert.deepEqual(actual.withdrawn_ids, [released.id]);
  assert.deepEqual(
    actual.directory.listings.map((listing: { id: string }) => listing.id),
    ["compact-only"],
  );
});

void test("compact listing includes the complete canonical snapshot or fails at its true bound", async () => {
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const { compactListingDecodedMaximum, decodeRetainedCompactListing, encodeCompactListing } =
    await import("./listing-directory-carrier.mts");
  const listings = [
    { id: "unobserved-listing", name: "Descriptive listing" },
    { id: "operational-listing", name: "Operational listing" },
    { id: "withdrawn-listing", name: "Withdrawn listing" },
  ];
  const canonical = { format_version: 11, listings };
  const project = (byteLimit: number) =>
    projectListingDelivery(canonical, [], null, {
      byteLimit,
      now: 0,
      withdrawals: ["withdrawn-listing"],
    });
  const complete = project(compactListingDecodedMaximum);
  assert.equal(complete.delivered_records, 2);
  assert.deepEqual(decodedListingDelivery(complete.bytes).directory.listings, [
    listings[1],
    listings[0],
  ]);
  const wire = encodeCompactListing(complete.bytes);
  assert.deepEqual(decodeRetainedCompactListing(wire), complete.bytes);
  assert.deepEqual(project(complete.bytes.length).bytes, complete.bytes);
  assert.throws(() => project(complete.bytes.length - 1), /retaining last-good publication/u);
  assert.throws(() => project(compactListingDecodedMaximum + 1), /compact decoded maximum/u);
});

void test("signed directory retains equivalent completed evidence until its recorded midpoint", async () => {
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const canonical = { format_version: 11, listings: [fixtureListing] };
  const old = fixturePolicy().listing_update;
  const first = projectListingDelivery(canonical, [old], null);
  const observation = {
    ...old.upstream_observation,
    attempted_at: "2026-11-10T03:00:01Z",
    observed_at: "2026-11-10T03:00:00Z",
    fresh_until: "2026-11-10T15:00:00Z",
  };
  const candidate = { ...old, upstream_observation: observation };
  const advance = (hours: number, proposed = candidate) =>
    projectListingDelivery(canonical, [proposed], first.bytes, {
      now: Date.parse(`2026-11-10T0${hours}:00:02Z`),
    });
  assert.deepEqual(advance(3).bytes, first.bytes);
  const renewal = advance(6);
  assert.equal(renewal.revision, first.revision + 1);
  const directory = fixtureRecord(fixtureRecord(JSON.parse(renewal.bytes.toString())).directory);
  const priorDirectory = fixtureRecord(fixtureRecord(JSON.parse(first.bytes.toString())).directory);
  const priorObservation = fixtureRecord(
    fixtureRecords(priorDirectory.listings)[0]?.upstream_observation,
  );
  assert.deepEqual(fixtureRecords(directory.listings)[0]?.upstream_observation, {
    ...priorObservation,
    attempted_at: observation.attempted_at,
    observed_at: observation.observed_at,
    fresh_until: observation.fresh_until,
  });
  for (const changed of [
    { ...observation, facts_sha256: "b".repeat(64) },
    { ...observation, fresh_until: "2026-11-10T14:00:00Z" },
  ]) {
    assert.equal(advance(3, { ...candidate, upstream_observation: changed }).changed, true);
  }
});

function decodedListingDelivery(bytes: Buffer) {
  return JSON.parse(bytes.toString()) as {
    revision: number;
    withdrawn_ids: string[];
    directory: { format_version: number; listings: ({ id: string } & Record<string, unknown>)[] };
  };
}

function launcherWebsiteGameFixture(
  id: string,
  system = "playstation",
  productCode = "SLUS-01212",
) {
  return {
    original_game: {
      id: "fixture-original-game",
      format_version: 1,
      evidence_urls: ["https://github.com/owner/game"],
      source_editions: [
        {
          id: `fixture-${system}`,
          title: "Fixture game edition",
          system,
          evidence_urls: ["https://github.com/owner/game"],
        },
      ],
    },
    catalog: {
      ports: [
        {
          id,
          source_profile: "fixture-profile",
          channels: ["stable"],
          release: { repository: "owner/game" },
        },
      ],
      source_catalog: {
        identities: [
          {
            id: "fixture-profile",
            variants: [{ id: "fixture-usa", product_codes: [productCode] }],
          },
        ],
        contracts: [
          {
            port_id: id,
            role: "game",
            admission_mode: "enforced",
            profile_id: "fixture-profile",
            supported_variant_ids: ["fixture-usa"],
          },
        ],
      },
    },
  };
}

void test("Xbox 360 mod sources require exact title IDs and keep descriptive scope", async () => {
  const { fixtureListing } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const { launcherModGameScopes, verifyLauncherModGameScope } =
    await import("./launcher-mod-game-scope.mts");
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { launcherModSubjects, recordLauncherModAttempt } =
    await import("./upstream-launcher-mod-progress.mts");
  const code = "1234ABCD";
  const { catalog, original_game } = launcherWebsiteGameFixture(
    fixtureListing.id,
    "xbox-360",
    code,
  );
  const donor = { ...fixtureListing, original_game };
  const recipient = {
    ...fixtureListing,
    id: "github-812",
    project_url: "https://github.com/owner/unknown-xbox-project",
    original_game,
    mod_portals: undefined,
  };
  const listings = [donor, recipient];
  const scopes = launcherModGameScopes(catalog, listings);
  const scope = requiredFixture(scopes.get(recipient.id));
  assert.equal(scope.system, "xbox-360");
  assert.deepEqual([...scope.codes], [code]);
  const sources = catalogObservationSources({ ...catalog, listings }).sources;
  const sourcesById = Object.fromEntries(
    sources.map((source) => [
      source.key,
      { repository_id: source.repository === "owner/unknown-xbox-project" ? 812 : 567 },
    ]),
  );
  const subjectFor = (current: typeof scopes) =>
    requiredFixture(
      launcherModSubjects(sources, sourcesById, undefined, current).find(
        ({ port_id }) => port_id === recipient.id,
      ),
    );
  const subject = subjectFor(scopes);
  assert.notEqual(subject.binding, subjectFor(new Map()).binding, "reconsider missing scope");
  const proof = {
    state: "observed" as const,
    repository_id: 812,
    commit: "a".repeat(40),
    tree: "b".repeat(40),
    blob: "c".repeat(40),
    manifest_sha256: "d".repeat(64),
    game_input_ids: [code],
    mod_portals: [
      {
        id: "upstream-gamebanana",
        name: "GameBanana",
        site: "community_site" as const,
        instructions: "The upstream project lists this community. Follow its setup instructions.",
        url: "https://gamebanana.com/games/456",
      },
    ],
  };
  assert.equal(verifyLauncherModGameScope(proof, scope).state, "observed");
  for (const wrong of ["1234ABCE", "1234abcd", "0x1234ABCD"]) {
    assert.equal(
      verifyLauncherModGameScope({ ...proof, game_input_ids: [wrong] }, scope).state,
      "held",
    );
  }
  const now = Date.parse("2026-11-27T12:00:00Z");
  const row = recordLauncherModAttempt(subject.binding, undefined, proof, now, 3600000);
  const build = (selectedCatalog: typeof catalog) =>
    firstPartyListingModDefaults(
      selectedCatalog,
      listings,
      { sources: sourcesById, launcher_mod_sources: { [recipient.id]: row } },
      new Set(),
      now,
    )(recipient, undefined);
  assert.deepEqual(build(catalog), [{ ...proof.mod_portals[0], id: "obs-gh-gamebanana-812" }]);
  const changed = structuredClone(catalog);
  changed.source_catalog.identities[0]!.variants[0]!.product_codes = ["1234ABCE"];
  assert.deepEqual(build(changed), []);
  changed.source_catalog.identities[0]!.variants[0]!.product_codes = ["00000000"];
  assert.equal(launcherModGameScopes(changed, listings).has(recipient.id), false);
});

void test("reciprocal provider proof adds only a descriptive portal and respects authority and withdrawal", async () => {
  const { observationHash } = await import("./upstream-observer.mts");
  const { fixtureListing, fixturePolicy } =
    await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { reciprocalModSubjects, recordReciprocalModAttempt } =
    await import("./reciprocal-mod-progress.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const now = Date.parse("2026-11-10T01:00:00Z");
  const catalog = { ports: [] };
  const canonical = { format_version: 16, listings: [fixtureListing] };
  const { sources } = catalogObservationSources({ ...catalog, listings: canonical.listings });
  const ids = { [requiredFixture(sources[0]).key]: { repository_id: 42 } };
  const communities = [
    {
      community: "fixture-community",
      game_uuid: "12345678-9abc-4def-8123-123456789abc",
      listed: true,
      gamebanana_game: null,
      github_document: { repository: "owner/game", path: null, ref: null },
    },
  ];
  const registry = {
    last_complete: {
      format: 1 as const,
      source:
        "https://thunderstore.io/api/experimental/schema/ecosystem-json-data/latest/" as const,
      schema: "0.3.0" as const,
      observed_at: new Date(now).toISOString(),
      expires_at: new Date(now + 6 * 3600_000).toISOString(),
      response_sha256: "a".repeat(64),
      communities_sha256: observationHash(communities),
      communities,
    },
    next_due_at: new Date(now + 3600_000).toISOString(),
    exception: null,
  };
  const subject = requiredFixture(reciprocalModSubjects(sources, ids, registry).subjects[0]);
  const record = recordReciprocalModAttempt(
    subject,
    {
      state: "observed",
      repository_id: 42,
      commit: "b".repeat(40),
      path: "README.md",
      blob: "c".repeat(40),
      sha256: "d".repeat(64),
      community: subject.community,
    },
    undefined,
    now,
    168,
  );
  const current = {
    sources: ids,
    mod_provider_registry: registry,
    reciprocal_mod_sources: { [fixtureListing.id]: record },
  };
  const projected = (
    state: unknown,
    previous: Buffer | null = null,
    excluded = new Set<string>(),
  ) =>
    projectListingDelivery(canonical, [fixturePolicy().listing_update], previous, {
      now,
      firstPartyModDefaults: firstPartyListingModDefaults(
        catalog,
        canonical.listings,
        state,
        excluded,
        now,
      ),
    });
  const listingFrom = ({ bytes }: { bytes: Buffer }) =>
    requiredFixture(
      fixtureRecords(
        fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
      )[0],
    );
  const positive = projected(current);
  const portals = [
    {
      id: "obs-gh-thunderstore-42",
      site: "community_site",
      url: "https://thunderstore.io/c/fixture-community/",
      name: "Thunderstore",
      instructions: "The upstream project links to this Thunderstore community.",
    },
  ];
  assert.deepEqual(listingFrom(positive).mod_portals, portals);
  const withoutMods = { ...listingFrom(positive) };
  delete withoutMods.mod_portals;
  assert.deepEqual(withoutMods, listingFrom(projected(undefined)));
  assert.deepEqual(listingFrom(projected(undefined, positive.bytes)).mod_portals, portals);
  assert.equal(
    listingFrom(projected(current, positive.bytes, new Set([fixtureListing.id]))).mod_portals,
    undefined,
  );

  const outage = {
    ...current,
    reciprocal_mod_sources: {
      [fixtureListing.id]: recordReciprocalModAttempt(
        subject,
        { state: "unavailable", reason: "provider-outage" },
        record,
        now,
        6,
      ),
    },
  };
  assert.equal(listingFrom(projected(outage)).mod_portals, undefined);
  assert.deepEqual(listingFrom(projected(outage, positive.bytes)).mod_portals, portals);
  const deleted = {
    ...current,
    reciprocal_mod_sources: {
      [fixtureListing.id]: recordReciprocalModAttempt(
        subject,
        { state: "held", reason: "project-document-removed" },
        record,
        now,
        168,
      ),
    },
  };
  assert.equal(listingFrom(projected(deleted, positive.bytes)).mod_portals, undefined);
  const invalid = structuredClone(current);
  invalid.reciprocal_mod_sources[fixtureListing.id]!.last_success!.proof.repository_id = 43;
  assert.equal(listingFrom(projected(invalid, positive.bytes)).mod_portals, undefined);
  const withdrawn = structuredClone(current);
  withdrawn.mod_provider_registry.last_complete.communities[0]!.listed = false;
  withdrawn.mod_provider_registry.last_complete.communities_sha256 = observationHash(
    withdrawn.mod_provider_registry.last_complete.communities,
  );
  assert.equal(listingFrom(projected(withdrawn, positive.bytes)).mod_portals, undefined);
});

void test("signed listing projection accepts only bound first-party websites and handles correction and withdrawal", async () => {
  const { fixtureListing } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { launcherModSubjects, recordLauncherModAttempt } =
    await import("./upstream-launcher-mod-progress.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const { catalog, original_game } = launcherWebsiteGameFixture(fixtureListing.id);
  const port = { ...fixtureListing, original_game, mod_portals: undefined };
  const now = Date.parse("2026-11-26T12:00:00Z");
  const canonical = { format_version: 17, listings: [port] };
  const [source] = catalogObservationSources({ ...catalog, listings: canonical.listings }).sources;
  const ids = { [source!.key]: { repository_id: 567 } };
  const [subject] = launcherModSubjects([source!], ids);
  const binding = requiredFixture(subject).binding;
  const row = recordLauncherModAttempt(
    binding,
    undefined,
    {
      state: "observed",
      repository_id: 567,
      commit: "a".repeat(40),
      tree: "b".repeat(40),
      blob: "c".repeat(40),
      manifest_sha256: "d".repeat(64),
      game_input_ids: ["SLUS-01212"],
      mod_portals: [
        {
          id: "upstream-thunderstore",
          name: "Thunderstore",
          site: "community_site",
          instructions: "The upstream project lists this community. Follow its setup instructions.",
          url: "https://thunderstore.io/c/fixture-community/",
        },
      ],
    },
    now,
    3600000,
  );
  const checkpoint = (value: typeof row) => ({
    sources: ids,
    launcher_mod_sources: { [port.id]: value },
  });
  const project = (state: unknown, previous: Buffer | null, excluded = new Set<string>()) =>
    projectListingDelivery(canonical, [], previous, {
      now,
      firstPartyModDefaults: firstPartyListingModDefaults(catalog, [port], state, excluded, now),
    });
  const read = (bytes: Buffer) =>
    fixtureRecords(
      fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
    )[0];
  const current = project(checkpoint(row), null);
  assert.equal(current.generated_mod_portals, 1);
  assert.deepEqual(read(current.bytes)?.mod_portals, [
    {
      id: "obs-gh-thunderstore-567",
      name: "Thunderstore",
      site: "community_site",
      instructions: "The upstream project lists this community. Follow its setup instructions.",
      url: "https://thunderstore.io/c/fixture-community/",
    },
  ]);
  const proof = requiredFixture(row.last_complete).result;
  assert.equal(proof.state, "observed");
  for (const game_input_ids of [["SLUS-00605"], ["SLUS-01212", "SLUS-00605"], ["SLUS"]]) {
    const switched = recordLauncherModAttempt(
      binding,
      row,
      { ...proof, game_input_ids },
      now,
      3600000,
    );
    assert.equal(read(project(checkpoint(switched), null).bytes)?.mod_portals, undefined);
    assert.equal(read(project(checkpoint(switched), current.bytes).bytes)?.mod_portals, undefined);
  }
  const { game_input_ids: _ids, ...legacyProof } = proof;
  const legacy = recordLauncherModAttempt(binding, row, legacyProof, now, 3600000);
  assert.equal(read(project(checkpoint(legacy), null).bytes)?.mod_portals, undefined);
  assert.deepEqual(project(checkpoint(legacy), current.bytes).bytes, current.bytes);
  const outage = recordLauncherModAttempt(
    binding,
    row,
    {
      state: "unavailable",
      reason: "provider-outage",
    },
    now,
    3600000,
  );
  assert.deepEqual(project(checkpoint(outage), current.bytes).bytes, current.bytes);
  assert.deepEqual(project(undefined, current.bytes).bytes, current.bytes);
  const missingHistory = recordLauncherModAttempt(
    binding,
    undefined,
    { state: "unavailable", reason: "provider-outage" },
    now,
    3600000,
  );
  assert.deepEqual(project(checkpoint(missingHistory), current.bytes).bytes, current.bytes);
  const ambiguous = firstPartyListingModDefaults(
    catalog,
    [port, { ...port, id: "second-implementation" }],
    undefined,
    new Set(),
    now,
  );
  assert.deepEqual(ambiguous(port, read(current.bytes)), []);
  assert.equal(
    read(project(checkpoint(row), current.bytes, new Set([port.id])).bytes)?.mod_portals,
    undefined,
  );
  assert.equal(
    read(project(checkpoint({ ...row, binding: "e".repeat(64) }), current.bytes).bytes)
      ?.mod_portals,
    undefined,
  );
  const absent = recordLauncherModAttempt(
    binding,
    row,
    {
      state: "absent",
      repository_id: 567,
      commit: "f".repeat(40),
      tree: "b".repeat(40),
    },
    now,
    3600000,
  );
  assert.equal(read(project(checkpoint(absent), current.bytes).bytes)?.mod_portals, undefined);
});

void test("admission mod defaults keep one source ID and cannot revive after withdrawal", async () => {
  const { fixtureListing } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { launcherModSubjects, recordLauncherModAttempt } =
    await import("./upstream-launcher-mod-progress.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const seed = {
    id: "obs-gh-gamebanana-12345",
    site: "community_site",
    name: "GameBanana",
    instructions: "The upstream project lists this community. Follow its setup instructions.",
    url: "https://gamebanana.com/games/456",
  };
  const { catalog, original_game } = launcherWebsiteGameFixture("github-12345");
  const port = { ...fixtureListing, id: "github-12345", original_game, mod_portals: [seed] };
  const now = Date.parse("2026-11-26T12:00:00Z");
  const sources = catalogObservationSources({ ...catalog, listings: [port] }).sources;
  const ids = { [requiredFixture(sources[0]).key]: { repository_id: 12345 } };
  const binding = requiredFixture(launcherModSubjects(sources, ids)[0]).binding;
  const catalogFor = (listing: typeof port) => ({
    ...catalog,
    ports: catalog.ports.map((definition) => ({
      ...definition,
      release: { repository: new URL(listing.project_url).pathname.slice(1) },
    })),
  });
  const project = (
    state: unknown,
    previous: Buffer | null,
    excluded = new Set<string>(),
    listing = port,
  ) =>
    projectListingDelivery({ format_version: 17, listings: [listing] }, [], previous, {
      now,
      firstPartyModDefaults: firstPartyListingModDefaults(
        catalogFor(listing),
        [listing],
        state,
        excluded,
        now,
      ),
    });
  const links = (bytes: Buffer) =>
    fixtureRecords(fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings)[0]
      ?.mod_portals;
  const first = project(undefined, null);
  assert.equal(links(first.bytes), undefined);
  const changed = recordLauncherModAttempt(
    binding,
    undefined,
    {
      state: "observed",
      repository_id: 12345,
      commit: "a".repeat(40),
      tree: "b".repeat(40),
      blob: "c".repeat(40),
      manifest_sha256: "d".repeat(64),
      game_input_ids: ["SLUS-01212"],
      mod_portals: [
        {
          ...seed,
          id: "upstream-gamebanana",
          site: "community_site",
          url: "https://gamebanana.com/games/789",
        },
      ],
    },
    now,
    3600000,
  );
  const state = (value: typeof changed) => ({
    sources: ids,
    launcher_mod_sources: { [port.id]: value },
  });
  const second = project(state(changed), first.bytes);
  assert.deepEqual(links(second.bytes), [{ ...seed, url: "https://gamebanana.com/games/789" }]);
  assert.deepEqual(project(undefined, second.bytes).bytes, second.bytes);
  const renamed = { ...port, project_url: "https://github.com/fixture/verified-rename" };
  assert.deepEqual(
    links(project(undefined, second.bytes, new Set(), renamed).bytes),
    links(second.bytes),
  );
  assert.deepEqual(
    links(project(state(changed), second.bytes, new Set(), renamed).bytes),
    links(second.bytes),
  );
  const changedGameCatalog = structuredClone(catalogFor(renamed));
  changedGameCatalog.source_catalog.identities[0]!.variants[0]!.product_codes = ["SLUS-00605"];
  const changedGame = projectListingDelivery(
    { format_version: 17, listings: [renamed] },
    [],
    second.bytes,
    {
      now,
      firstPartyModDefaults: firstPartyListingModDefaults(
        changedGameCatalog,
        [renamed],
        state(changed),
        new Set(),
        now,
      ),
    },
  );
  assert.equal(links(changedGame.bytes), undefined);
  const renamedSource = requiredFixture(
    catalogObservationSources({ ...catalogFor(renamed), listings: [renamed] }).sources[0],
  );
  assert.equal(
    links(
      project(
        { sources: { [renamedSource.key]: { repository_id: 12346 } } },
        second.bytes,
        new Set(),
        renamed,
      ).bytes,
    ),
    undefined,
  );
  const previous = requiredFixture(decodedListingDelivery(second.bytes).directory.listings[0]);
  const oldSlugOwner = { ...port, id: "other-implementation-on-old-slug" };
  assert.deepEqual(
    firstPartyListingModDefaults(
      catalogFor(renamed),
      [renamed, oldSlugOwner],
      state(changed),
      new Set(),
      now,
    )(renamed, previous),
    [],
  );
  assert.deepEqual(
    firstPartyListingModDefaults(
      catalog,
      [renamed],
      undefined,
      new Set(),
      now,
    )(renamed, {
      ...previous,
      mod_portals: [{ ...seed, id: "obs-gh-gamebanana-12346" }],
    }),
    [],
  );
  const unbound = { ...renamed, id: "unbound-legacy-listing" };
  assert.deepEqual(
    firstPartyListingModDefaults(
      catalog,
      [unbound],
      undefined,
      new Set(),
      now,
    )(unbound, {
      ...previous,
      id: unbound.id,
    }),
    [],
  );
  const absent = recordLauncherModAttempt(
    binding,
    changed,
    {
      state: "absent",
      repository_id: 12345,
      commit: "e".repeat(40),
      tree: "f".repeat(40),
    },
    now,
    3600000,
  );
  const withdrawn = project(state(absent), second.bytes);
  assert.equal(links(withdrawn.bytes), undefined);
  assert.equal(links(project(state(absent), second.bytes, new Set(), renamed).bytes), undefined);
  assert.equal(links(project(undefined, withdrawn.bytes, new Set(), renamed).bytes), undefined);
  assert.deepEqual(project(undefined, withdrawn.bytes).bytes, withdrawn.bytes);
  assert.equal(links(project(undefined, null, new Set([port.id])).bytes), undefined);
});

void test("a listing-only port reuses exact edition evidence for its own mod source", async () => {
  const { fixtureListing } = await import("./fixtures/listing-observation-delivery-fixture.mts");
  const { firstPartyListingModDefaults } = await import("./listing-mod-portal-projection.mts");
  const { launcherModGameScopes } = await import("./launcher-mod-game-scope.mts");
  const { launcherModSubjects, recordLauncherModAttempt } =
    await import("./upstream-launcher-mod-progress.mts");
  const { catalogObservationSources } = await import("./catalog-upstream-observer.mts");
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const donorId = fixtureListing.id;
  const { catalog, original_game } = launcherWebsiteGameFixture(donorId);
  const donor = { ...fixtureListing, original_game };
  const recipient = {
    ...fixtureListing,
    id: "github-812",
    project_url: "https://github.com/owner/separate-port",
    original_game,
    mod_portals: undefined,
  };
  const listings = [donor, recipient];
  const scopes = launcherModGameScopes(catalog, listings);
  assert.equal(scopes.get(donorId)?.sharedEditionBinding, undefined);
  assert.deepEqual([...requiredFixture(scopes.get(recipient.id)).codes], ["SLUS-01212"]);
  const sources = catalogObservationSources({ ...catalog, listings }).sources;
  const ids = Object.fromEntries(
    sources.map((source) => [
      source.key,
      { repository_id: source.repository === "owner/separate-port" ? 812 : 567 },
    ]),
  );
  const [subject] = launcherModSubjects(sources, ids, undefined, scopes).filter(
    (row) => row.port_id === recipient.id,
  );
  const binding = requiredFixture(subject).binding;
  const now = Date.parse("2026-11-26T12:00:00Z");
  const proof = {
    state: "observed" as const,
    repository_id: 812,
    commit: "a".repeat(40),
    tree: "b".repeat(40),
    blob: "c".repeat(40),
    manifest_sha256: "d".repeat(64),
    game_input_ids: ["SLUS-01212"],
    mod_portals: [
      {
        id: "upstream-thunderstore",
        name: "Thunderstore",
        site: "community_site" as const,
        instructions: "The upstream project lists this community. Follow its setup instructions.",
        url: "https://thunderstore.io/c/fixture-community/",
      },
    ],
  };
  const row = recordLauncherModAttempt(binding, undefined, proof, now, 3600000);
  const read = (bytes: Buffer) =>
    fixtureRecords(
      fixtureRecord(fixtureRecord(JSON.parse(bytes.toString())).directory).listings,
    ).find((listing) => listing.id === recipient.id);
  const project = (
    input = catalog,
    observed: typeof row | null = row,
    others = listings,
    previous?: Buffer,
  ) =>
    projectListingDelivery({ format_version: 17, listings: others }, [], previous ?? null, {
      now,
      firstPartyModDefaults: firstPartyListingModDefaults(
        input,
        others,
        observed === null
          ? undefined
          : {
              sources: ids,
              launcher_mod_sources: { [recipient.id]: observed },
            },
        new Set(),
        now,
      ),
    });
  const current = project();
  assert.equal(current.generated_mod_portals, 1);
  assert.deepEqual(read(current.bytes)?.mod_portals, [
    { ...proof.mod_portals[0], id: "obs-gh-thunderstore-812" },
  ]);
  const outage = recordLauncherModAttempt(
    binding,
    row,
    { state: "unavailable", reason: "provider-outage" },
    now,
    3600000,
  );
  assert.deepEqual(project(catalog, outage, listings, current.bytes).bytes, current.bytes);
  assert.deepEqual(project(catalog, null, listings, current.bytes).bytes, current.bytes);
  const renamed = { ...recipient, project_url: "https://github.com/owner/renamed-port" };
  assert.deepEqual(
    read(project(catalog, row, [donor, renamed], current.bytes).bytes)?.mod_portals,
    read(current.bytes)?.mod_portals,
  );
  const { game_input_ids: _legacyIds, ...legacyProof } = proof;
  const changedPortal = {
    ...proof.mod_portals[0]!,
    url: "https://thunderstore.io/c/new-fixture-community/",
  };
  for (const replacement of [legacyProof, { ...proof, mod_portals: [changedPortal] }]) {
    const updated = recordLauncherModAttempt(binding, row, replacement, now, 3600000);
    assert.equal(
      read(project(catalog, updated, [donor, renamed], current.bytes).bytes)?.mod_portals,
      undefined,
    );
  }

  const corrected = structuredClone(catalog);
  corrected.source_catalog.identities[0]!.variants[0]!.product_codes = ["SLUS-03434"];
  const [correctedSubject] = launcherModSubjects(
    sources,
    ids,
    undefined,
    launcherModGameScopes(corrected, listings),
  ).filter((item) => item.port_id === recipient.id);
  assert.notEqual(requiredFixture(correctedSubject).binding, binding);
  assert.equal(
    read(project(corrected, row, listings, current.bytes).bytes)?.mod_portals,
    undefined,
  );
  assert.equal(
    read(project(corrected, row, [donor, renamed], current.bytes).bytes)?.mod_portals,
    undefined,
  );

  const otherEdition = {
    ...recipient,
    original_game: {
      ...original_game,
      source_editions: original_game.source_editions.map((edition) => ({
        ...edition,
        id: "other-edition",
      })),
    },
  };
  assert.equal(launcherModGameScopes(catalog, [donor, otherEdition]).has(recipient.id), false);
  assert.equal(
    read(project(catalog, row, [donor, otherEdition], current.bytes).bytes)?.mod_portals,
    undefined,
  );
  assert.equal(
    read(project(catalog, null, [donor, otherEdition], current.bytes).bytes)?.mod_portals,
    undefined,
  );

  const conflictingId = "conflicting-implementation";
  const conflicting = structuredClone(catalog);
  conflicting.ports.push({
    ...conflicting.ports[0]!,
    id: conflictingId,
    source_profile: "conflicting-profile",
  });
  conflicting.source_catalog.contracts.push({
    ...conflicting.source_catalog.contracts[0]!,
    port_id: conflictingId,
    profile_id: "conflicting-profile",
  });
  conflicting.source_catalog.identities.push({
    ...corrected.source_catalog.identities[0]!,
    id: "conflicting-profile",
  });
  const ambiguous = launcherModGameScopes(conflicting, [
    donor,
    recipient,
    { ...donor, id: conflictingId },
  ]);
  assert.equal(ambiguous.has(donorId), true);
  assert.equal(ambiguous.has(conflictingId), true);
  assert.equal(ambiguous.has(recipient.id), false);
});

void test("the scheduled game media receipt honours the shared due-identity bound", async () => {
  const { readScheduledGameMediaProposal } = await import("./listing-scheduled-game-media.mts");
  const { scheduledGameMediaDueLimit } = await import("./scheduled-game-media-bound.mts");
  const ids = (count: number) => Array.from({ length: count }, (_, index) => `subject-${index}`);
  const receipt = (count: number) => ({
    format_version: 1,
    selected_ids: ids(count),
    additions: [],
  });
  assert.equal(scheduledGameMediaDueLimit, 80);
  assert.deepEqual(
    readScheduledGameMediaProposal(receipt(scheduledGameMediaDueLimit)).selected_ids,
    ids(scheduledGameMediaDueLimit),
  );
  assert.throws(() => readScheduledGameMediaProposal(receipt(scheduledGameMediaDueLimit + 1)));
});

void test("a selected source older than the Pages helpers publishes gh-pages as before, or stops before signing (source skew)", (t) => {
  // Run 46287980969: this workflow ran from main's head, but the selected
  // CI-green source predated #9551, so publish failed with MODULE_NOT_FOUND
  // after signing. Before the switch such a source publishes exactly as
  // before (mirror unavailable); otherwise it stops in prepare, before signing.
  const workflow = read("catalog-publish.yml");
  const steps = workflow.jobs.prepare!.steps!;
  const guard = steps.find(({ name }) => name === "Require a compatible CI-green source")!;
  const selected = steps.findIndex(({ id }) => id === "commit");
  assert.ok(selected >= 0 && steps.indexOf(guard) > selected);
  const build = steps.findIndex(({ name }) => name === "Build the catalog tools");
  assert.ok(build > steps.indexOf(guard));
  const run = (cwd: string, site: Record<string, string>) => {
    const output = path.join(temp(t), "out");
    writeFileSync(output, "");
    try {
      const stdout = execFileSync(workflowBash, ["-e", "-c", guard.run!], {
        cwd,
        env: {
          ...process.env,
          HISTORY_BOOTSTRAP: "",
          GITHUB_OUTPUT: output,
          SITE_MODE: "",
          SITE_SOURCE: "",
          SITE_RELATION: "",
          ...site,
        },
        encoding: "utf8",
        stdio: "pipe",
      });
      return { status: 0, stdout, output: readFileSync(output, "utf8") };
    } catch (error) {
      const failure = error as { status: number; stdout: string };
      return {
        status: failure.status,
        stdout: failure.stdout,
        output: readFileSync(output, "utf8"),
      };
    }
  };
  const branch = { SITE_MODE: "legacy", SITE_SOURCE: "gh-pages" };
  const older = mkdtempSync(path.join(os.tmpdir(), "catalog-older-source-"));
  try {
    // An older source: the earlier catalog helpers, no Pages helpers.
    for (const file of [
      "scripts/catalog-pages-overlay.mts",
      "scripts/catalog-definition-reader-gate.mts",
      "scripts/listing-cover-reader-proof.mts",
    ]) {
      mkdirSync(path.dirname(path.join(older, file)), { recursive: true });
      writeFileSync(path.join(older, file), "");
    }
    // Run 46571791250 selected the pre-#9722 tools and reached listing-object
    // staging after building. An incomplete object route must stop at the source guard.
    const assertObjectRouteRefused = () => {
      const refused = run(older, branch);
      assert.equal(refused.status, 1, refused.stdout);
      assert.match(refused.stdout, /supports listing-object staging, overlay and readback/u);
      assert.equal(refused.output, "");
    };
    const objects = path.join(older, "scripts/catalog-listing-objects.mts");
    assertObjectRouteRefused();
    writeFileSync(objects, 'if (command === "stage") {}');
    assertObjectRouteRefused();
    writeFileSync(objects, 'if (command === "stage") {} else if (command === "readback") {}');
    assertObjectRouteRefused();
    writeFileSync(path.join(older, "scripts/catalog-pages-overlay.mts"), '"listing-objects": {}');
    // A publisher without the manifest carrier flags is refused too.
    assertObjectRouteRefused();
    writeFileSync(
      path.join(older, "scripts/listing-observation-delivery.mts"),
      '"return-to-compact": { type: "boolean" }',
    );
    // Branch source, pre-switch pointer: publish as before, mirror unavailable.
    const legacy = run(older, branch);
    assert.equal(legacy.status, 0, legacy.stdout);
    assert.match(legacy.output, /^pages_helpers=false$/mu);
    assert.match(legacy.stdout, /publishing to gh-pages as before/u);
    // The Actions source, or a workflow-era pointer after a flip-back, needs
    // the helpers: stop before signing.
    for (const site of [
      { SITE_MODE: "workflow", SITE_SOURCE: "generation" },
      { ...branch, SITE_RELATION: "equal" },
      { SITE_MODE: "legacy", SITE_SOURCE: "generation" },
    ]) {
      const refused = run(older, site);
      assert.equal(refused.status, 1, JSON.stringify(site));
      assert.match(refused.stdout, /supports Pages generations/u);
    }
    // An older helper that lacks a subcommand this workflow calls counts as
    // missing too (here: no `readback ... --generation tip`).
    mkdirSync(path.join(older, ".github/actions/pages-generation"), { recursive: true });
    writeFileSync(path.join(older, ".github/actions/pages-generation/action.yml"), "");
    writeFileSync(
      path.join(older, "scripts/pages-site.mts"),
      [
        'if (command === "mode") {}',
        'switch (command) { case "checkout": case "sync-legacy": case "readback": }',
        "export function syncLegacy() {}",
        "export function advanceOrReport() {}",
      ].join("\n"),
    );
    assert.match(run(older, branch).output, /^pages_helpers=false$/mu);
    assert.equal(run(older, { SITE_MODE: "workflow", SITE_SOURCE: "generation" }).status, 1);
  } finally {
    rmSync(older, { recursive: true, force: true });
  }
  // This source has every helper the workflow calls.
  const current = run(path.resolve(import.meta.dirname, ".."), {
    SITE_MODE: "workflow",
    SITE_SOURCE: "generation",
  });
  assert.equal(current.status, 0, current.stdout);
  assert.match(current.output, /^pages_helpers=true$/mu);
  // Signing jobs depend on prepare, so a refusal comes before any signing.
  for (const [name, job] of Object.entries(workflow.jobs))
    if (/sign/u.test(name)) assert.ok(([job.needs].flat() as string[]).includes("prepare"), name);
  assert.equal(
    (workflow.jobs.prepare as { outputs?: Record<string, string> }).outputs!.pages_helpers,
    "${{ steps.source.outputs.pages_helpers }}",
  );
});

void test("without the Pages helpers the workflow revision's controller gates every legacy push", () => {
  // The behaviour (a complete, digest-bound pointer; the route changing during
  // a retry) runs against a real remote in pages-site.test.mts. This pins the
  // wiring: the gate comes from GITHUB_SHA, never from the older payload source.
  const workflow = read("catalog-publish.yml");
  const publish = workflow.jobs.publish!;
  const route = publish.steps!.find(({ id }) => id === "route")!.run!;
  assert.match(route, /git worktree add --quiet --detach "\$controller" "\$GITHUB_SHA"/u);
  assert.match(route, /node "\$controller\/scripts\/pages-site\.mts" legacy-gate/u);
  assert.doesNotMatch(route, /curl|legacy_commit/u);
  // F-a: a missing prepare answer fails safe to the gated helperless route.
  assert.equal(
    (publish as { env?: Record<string, string> }).env!.PAGES_HELPERS,
    "${{ needs.prepare.outputs.pages_helpers || 'false' }}",
  );
  assert.match(route, /if \[ "\$\{PAGES_HELPERS:-false\}" != false \]; then/u);
  const step = publish.steps!.find(({ id }) => id === "publish")!;
  assert.match(step.run!, /mode="\$PAGES_MODE"/u);
  assert.match(
    step.run!,
    /if \[ "\$PAGES_HELPERS" != false \]; then[\s\S]*?sync-legacy[\s\S]*?else[\s\S]*?"\$PAGES_CONTROLLER\/scripts\/pages-site\.mts" legacy-gate/u,
  );
  // Every retry fetches the new base with a forced refspec (a depth-1 fetch
  // cannot prove it descends from the previous attempt's).
  assert.match(step.run!, /git fetch --quiet --depth=1 origin \+refs\/heads\/gh-pages:/u);
  assert.equal(
    (publish.steps!.find(({ id }) => id === "generation") as { if?: string }).if,
    "env.PAGES_HELPERS != 'false'",
  );
  // The readback job calls the helper only for a cancelled workflow-source
  // deploy, which a source without the helpers never reaches.
  const proof = workflow.jobs.readback!.steps!.find(({ run }) =>
    run?.includes("pages-site.mts readback"),
  )!;
  assert.equal(proof.if, "needs.deploy.result == 'cancelled'");
});

void test("listing manifest objects are carried in prepare and overlaid in publish", () => {
  const workflow = read("catalog-publish.yml");
  const prepare = workflow.jobs.prepare!.steps!.map(({ run }) => run ?? "").join("\n");
  assert.match(
    prepare,
    /node scripts\/catalog-listing-objects\.mts stage --observation "\$RUNNER_TEMP\/observation-bundle" \\\n\s+--bundle "\$BUNDLE" --work "\$RUNNER_TEMP\/catalog-work"/u,
  );
  const publish = workflow.jobs.publish!.steps!.map(({ run }) => run ?? "").join("\n");
  assert.match(
    publish,
    /catalog-pages-overlay\.mts[^]*?--listing-objects "\$RUNNER_TEMP\/catalog-work\/listing-objects"/u,
  );
});

void test("the owner-set listing manifest variable selects the publisher's carrier flag", () => {
  const workflow = read("catalog-publish.yml");
  const observe = workflow.jobs.prepare!.steps!.find(({ id }) => id === "observe")!;
  assert.equal(
    (observe as { env?: Record<string, string> }).env?.LISTING_MANIFEST,
    "${{ vars.PORTCOVE_LISTING_MANIFEST }}",
  );
  const script = observe.run!;
  const selector = /case "\$\{LISTING_MANIFEST:-\}" in[^]*?esac/u.exec(script)?.[0];
  assert.ok(selector, "the variable is mapped before preparation runs");
  // `node` stands in for the published-manifest probe: it succeeds only when
  // the prior signed policy names the manifest.
  const flags = (value: string, published = true, prior = "site/catalog") =>
    execFileSync(
      "bash",
      [
        "-c",
        `set -euo pipefail; node() { ${published ? "return 0" : "return 1"}; }; cover_options=(); PRIOR=${prior}; LISTING_MANIFEST=${JSON.stringify(value)}\n${selector}\necho "flags:\${cover_options[*]:-}"`,
      ],
      { encoding: "utf8" },
    )
      .split("\n")
      .find((line) => line.startsWith("flags:"))!
      .slice("flags:".length);
  assert.equal(flags(""), "");
  assert.equal(flags("on"), "--manifest");
  assert.equal(flags("return"), "--return-to-compact");
  // A finished return publishes compact alone instead of failing every run.
  assert.equal(flags("return", false), "");
  assert.equal(flags("return", true, "none"), "");
  assert.throws(() => flags("yes"));
  assert.match(
    selector,
    /publishedTargets\(process\.argv\[1\]\), "policy\/official\/catalog\.manifest\.json"/u,
  );
  // The flags reach the publisher in the same invocation.
  assert.ok(
    script.indexOf(selector) < script.indexOf("node scripts/listing-observation-delivery.mts"),
  );
  assert.match(script, /"\$\{cover_options\[@\]\}"/u);
});
