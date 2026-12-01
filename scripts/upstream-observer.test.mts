import { GitHubApiError } from "./github-operation.mts";
import {
  advanceN64BuildJobObservation,
  matchesN64BuildCheckout,
  matchesN64BuildUpload,
  readN64BuildJobObservation,
  reportedN64ExecutableLink,
} from "./upstream-n64-build-job.mts";
import {
  advanceUpstreamArtifactBuildObservation,
  isUpstreamBuildMetadataUrl,
  readUpstreamBuildObservation,
} from "./upstream-github-build-output.mts";
import { createHash } from "node:crypto";
import {
  observeOriginalSource,
  parseSupportedOriginalHashes,
  readOriginalSourceProgress,
  revalidateOriginalSource,
  selectOriginalSourceTarget,
} from "./upstream-original-recognition.mts";
import {
  n64RuntimeHashLinkPath,
  n64RuntimeHashRepository,
  n64RuntimeHashRepositoryId,
  n64RuntimeInputPath,
  n64RuntimeLinkPath,
  n64RuntimeRepository,
  n64RuntimeRepositoryId,
  readN64RuntimeSourceObservation,
} from "./upstream-n64-runtime-input.mts";
import {
  n64RuntimeSourceCache,
  observeN64RuntimeHashSource,
  observeN64RuntimeSource,
} from "./upstream-original-recognition.mts";
import { orderedJsonSha256 } from "./json-values.mts";
import { hostedOpportunityMs } from "./observe-catalog-upstreams.mts";
import { isRecord } from "./runtime-values.mts";
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, rm, writeFile, copyFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";
import test from "node:test";
import {
  ObservationFailure,
  type ProviderObservation,
  observationHash,
  githubDirectPin,
  assetFact,
  observeUpstream,
  readObserverMetadata,
  observerGitHubRateLimit,
  validateObserverConfig,
  compactObserverCache,
  reusableProviderObservation,
  validateObservationContinuation,
  checksumSourcesFromProjections,
  releaseListFact,
  releaseListFacts,
  releaseTextWindow,
  catalogCheckpointBytes,
  modeledCatalogSources,
  releaseTextSourceBytes,
} from "./upstream-observer.mts";
import { listingReleaseLimit } from "./listing-upstream-observation.mts";
import { catalogCheckpointByteLimit } from "./catalog-upstream-observer.mts";
import {
  advanceObservation,
  withCheckpointLock,
  compactObserverCheckpoint,
  observerCheckpointByteLimit,
} from "./observe-configured-upstream.mts";
import { validateHealthAccountingPolicy } from "./check-catalog-repositories.mts";
import {
  healthArtifactHash,
  healthEndpointHash,
  healthPortInputs,
} from "./upstream-health-inputs.mts";
import retainedArtifacts from "./fixtures/upstream-health-retained-artifacts.json" with { type: "json" };

type MonitoringArtifactRule = {
  port_id: string;
  platform: string;
  repository: string;
  port_contract_sha256: string;
  url: string;
};
type RetainedArtifact = (typeof retainedArtifacts.artifacts)[number];
const artifactKey = (id: string, platform: string) => JSON.stringify([id, platform]);

function assertArtifactMonitoringBindings(
  ports: readonly unknown[],
  rules: readonly MonitoringArtifactRule[],
  historical: readonly RetainedArtifact[],
) {
  const retained = new Map<string, RetainedArtifact>();
  for (const row of historical) {
    const key = artifactKey(row.port_id, row.platform);
    assert.ok(!retained.has(key), "duplicate retained artifact projection");
    retained.set(key, row);
  }
  const used = new Set<string>();
  let current = 0;
  for (const rule of rules) {
    const port = requiredFixture(
      ports.find((value) => isRecord(value) && value.id === rule.port_id),
    );
    assert.ok(isRecord(port) && isRecord(port.release));
    const inputs = healthPortInputs(port);
    const release = port.release;
    const currentArtifact = inputs.release.direct[rule.platform];
    if (currentArtifact?.url === rule.url) {
      // The same URL with changed bytes or version cannot fall back to history.
      assert.equal(
        healthArtifactHash(port, rule.platform),
        rule.port_contract_sha256,
        rule.port_id,
      );
      current++;
      continue;
    }
    if (currentArtifact) {
      assert.equal(release.provider, "direct-manifest");
      assert.equal(githubDirectPin(currentArtifact.url).repository, rule.repository);
    } else {
      assert.equal(release.provider, "github");
      assert.equal(release.repository, rule.repository);
      assert.ok(isRecord(release.asset_hints));
      const hints = release.asset_hints[rule.platform];
      assert.ok(Array.isArray(hints) && hints.length > 0);
      assert.ok(hints.every((hint: unknown) => typeof hint === "string" && hint.length > 0));
    }
    const key = artifactKey(rule.port_id, rule.platform);
    const row = requiredFixture(retained.get(key));
    assert.equal(
      healthArtifactHash(
        {
          id: row.port_id,
          release: { provider: row.provider, direct: { [row.platform]: row.artifact } },
        },
        row.platform,
      ),
      rule.port_contract_sha256,
      rule.port_id,
    );
    assert.ok(!used.has(key), "retained projection must be used once");
    used.add(key);
  }
  assert.deepEqual(
    [...used].sort(),
    [...retained.keys()].sort(),
    "unused retained artifact projection",
  );
  return { current, retained: used.size, total: rules.length };
}

import {
  config,
  root,
  time,
  release,
  asset,
  requiredFixture,
  objectFixture,
  incrementFixtureId,
  arrayFixture,
  fixture,
  project,
} from "./fixtures/upstream-observation-fixtures.mts";

void test("the compiled CLI fixture uses the same canonical facts digest", async () => {
  const fixture: unknown = JSON.parse(
    await readFile(
      new URL("../crates/portcove-cli/tests/fixtures/upstream-observation.json", import.meta.url),
      "utf8",
    ),
  );
  assert.ok(isRecord(fixture));
  assert.equal(observationHash(fixture.facts), fixture.facts_sha256);
});

function checksumFixture(redirect = false, changed = false) {
  let reads = 0;
  const body = `${"b".repeat(64)}  fixture-2-windows.zip\n`;
  const server = fixture({
    intercept: (url, options) => {
      if (url === `${root}/releases/assets/3` && redirect)
        return new Response(null, {
          status: 302,
          headers: { location: "https://release-assets.githubusercontent.com/fixture/checksum" },
        });
      if (
        url === `${root}/releases/assets/3` ||
        url.startsWith("https://release-assets.githubusercontent.com/")
      ) {
        if (url.startsWith("https://release-assets"))
          assert.equal(options.headers.Authorization, undefined);
        reads++;
        const text = changed && reads > 1 ? `${"c".repeat(64)}  fixture-2-windows.zip\n` : body;
        return options.headers["If-None-Match"] === '"checksum"' && !changed
          ? new Response(null, { status: 304 })
          : new Response(text, { headers: { "content-type": "text/plain", etag: '"checksum"' } });
      }
      return null;
    },
  });
  server.replies.set(`${root}/releases/1/assets?per_page=100&page=1`, {
    body: [
      { ...asset(), digest: null },
      {
        ...asset(3),
        name: "fixture-2-windows.zip.sha256",
        digest: null,
        browser_download_url: `https://github.com/${config.repository}/releases/download/v1.0.0/fixture-2-windows.zip.sha256`,
      },
    ],
  });
  return { ...server, body };
}
const checksumSelection = async () => [{ release_id: 1, asset_id: 3 }];

void test("checksum continuation retains exact text, charges redirects and reuses revalidated facts", async () => {
  const server = checksumFixture(true);
  const result = await observeUpstream(config, {
    fetch: server.fetch,
    token: "private-test-token",
    selectChecksumSources: checksumSelection,
  });
  assert.deepEqual(result.observation.facts.checksum_sidecars, [
    { release_id: 1, asset_id: 3, text: server.body },
  ]);
  assert.equal(result.observation.consumed.requests, 10);
  assert.equal(server.requests.length, 10);
  assert.deepEqual(
    reusableProviderObservation(config, result.observation, result.cache, undefined, Date.now())
      ?.facts,
    result.observation.facts,
  );
  const compacted = compactObserverCache(result.cache, config);
  assert.deepEqual(
    reusableProviderObservation(config, result.observation, compacted, undefined, Date.now())
      ?.facts,
    result.observation.facts,
  );
});

void test("checksum continuation resumes with finite request budgets and refuses changed text", async () => {
  const bounded = validateObserverConfig({ ...config, budget: { ...config.budget, requests: 2 } });
  const server = checksumFixture();
  let continuation;
  let result;
  for (let turn = 0; turn < 8 && !result; turn++) {
    try {
      result = await observeUpstream(bounded, {
        fetch: server.fetch,
        continuation,
        selectChecksumSources: checksumSelection,
      });
    } catch (error) {
      assert.ok(error instanceof ObservationFailure);
      assert.equal(error.rule, "budget");
      continuation = error.continuation;
    }
  }
  assert.ok(result, "checksum collection and every revalidation must make bounded progress");
  assert.equal(result.observation.facts.checksum_sidecars?.[0]?.text, server.body);
  const mutable = checksumFixture(false, true);
  await assert.rejects(
    observeUpstream(config, { fetch: mutable.fetch, selectChecksumSources: checksumSelection }),
    (error: unknown) =>
      error instanceof ObservationFailure &&
      error.rule === "concurrent-change" &&
      error.continuation?.phase === "restart",
  );
});

void test("checksum redirects make progress with one physical request per turn", async () => {
  const bounded = validateObserverConfig({ ...config, budget: { ...config.budget, requests: 1 } });
  const server = checksumFixture(true);
  let continuation;
  let result;
  for (let turn = 0; turn < 16 && !result; turn++) {
    const before = server.requests.length;
    try {
      result = await observeUpstream(bounded, {
        fetch: server.fetch,
        continuation,
        selectChecksumSources: checksumSelection,
      });
    } catch (error) {
      assert.ok(error instanceof ObservationFailure);
      assert.equal(error.rule, "budget");
      continuation = error.continuation;
      validateObservationContinuation(continuation, bounded);
    }
    assert.ok(
      server.requests.length - before <= 1,
      "redirect continuation must retain physical admission",
    );
  }
  assert.ok(result, "one-request source quanta must finish both redirected reads and revalidation");
  assert.equal(result.observation.facts.checksum_sidecars?.[0]?.text, server.body);
  assert.equal(server.requests.length, 10);
});

void test("checksum dependency changes reset validation without discarding bounded evidence", async () => {
  const bounded = validateObserverConfig({ ...config, budget: { ...config.budget, requests: 5 } });
  // This exercises request-budget continuation, independently of wall-clock adjustments.
  const now = () => Date.parse(time);
  const server = checksumFixture();
  const assets = arrayFixture(
    server.replies.get(`${root}/releases/1/assets?per_page=100&page=1`).body,
  );
  assets.push({
    ...asset(4),
    name: "checksums.txt",
    browser_download_url: `https://github.com/${config.repository}/releases/download/v1.0.0/checksums.txt`,
  });
  const fetcher = async (...args: Parameters<typeof server.fetch>) =>
    args[0] === `${root}/releases/assets/4`
      ? new Response(server.body, { headers: { "content-type": "text/plain" } })
      : server.fetch(...args);
  let continuation;
  try {
    await observeUpstream(bounded, {
      now,
      fetch: fetcher,
      selectChecksumSources: checksumSelection,
    });
    assert.fail("expected a finite validation interruption");
  } catch (error) {
    assert.ok(error instanceof ObservationFailure);
    assert.equal(error.rule, "budget");
    continuation = error.continuation;
  }
  assert.equal(continuation?.phase, "validate");
  let result;
  for (let turn = 0; turn < 4 && !result; turn++) {
    try {
      result = await observeUpstream(bounded, {
        now,
        fetch: fetcher,
        continuation,
        selectChecksumSources: async () => [{ release_id: 1, asset_id: 4 }],
      });
    } catch (error) {
      assert.ok(error instanceof ObservationFailure);
      assert.equal(error.rule, "budget");
      continuation = error.continuation;
    }
  }
  assert.deepEqual(result?.observation.facts.checksum_sidecars, [
    { release_id: 1, asset_id: 4, text: server.body },
  ]);
});

void test("checksum dependency requests are exact, bounded and preserve incomplete holds", async () => {
  assert.deepEqual(
    checksumSourcesFromProjections([
      { checksum_sources: [{ release_id: 1, asset_id: 3 }] },
      { checksum_sources: [{ release_id: 1, asset_id: 3 }] },
      { hold_reasons: ["channel-not-offered"], checksum_sources: [{ release_id: 2, asset_id: 4 }] },
    ]),
    [{ release_id: 1, asset_id: 3 }],
  );
  const server = checksumFixture();
  await assert.rejects(
    observeUpstream(config, {
      fetch: server.fetch,
      selectChecksumSources: async () => [{ release_id: 999, asset_id: 3 }],
    }),
    /outside collected assets/,
  );
  const old = await observeUpstream(config, { fetch: server.fetch });
  const outcome = await advanceObservation(config, null, { project, fetch: server.fetch });
  const refreshed = await advanceObservation(config, outcome.checkpoint, {
    project,
    reprojectFreshFacts: true,
    fetch: server.fetch,
    selectChecksumSources: checksumSelection,
  });
  assert.ok(old.observation.facts.checksum_sidecars === undefined);
  const facts = refreshed.report.observation?.facts;
  assert.ok(isRecord(facts) && Array.isArray(facts.checksum_sidecars));
  assert.equal(facts.checksum_sidecars.length, 1);
});

void test("scheduled observation keeps the configured cadence, read-only authority and bounded recovery cache", async () => {
  const workflow = await readFile(
    new URL("../.github/workflows/configured-upstream-observer.yml", import.meta.url),
    "utf8",
  );
  // Hourly opportunities admit due sources at minute 31, away from the 09:23
  // upstream-health run and the :17 and :43 schedules sharing the token. The
  // opportunity interval must not exceed the configured source cadence.
  const schedule = workflow.match(/cron: ["']([^"']+)["']/u)?.[1];
  assert.equal(schedule, "31 * * * *");
  const hours = schedule.split(" ")[1]!;
  const intervalHours = hours === "*" ? 1 : Number(hours.replace(/^\*\//u, ""));
  assert.ok(Number.isInteger(intervalHours) && intervalHours <= config.cadence_hours);
  // Pushes to main are a second trigger because GitHub skips schedules (#4779);
  // no other branch or pull request event may start an observation.
  assert.match(workflow, /\n  push:\n    branches: \[main\]\n/u);
  // Push runs pass the gap-filling admission gate; only observing jobs share
  // the concurrency slot, so gated runs cannot displace a pending schedule.
  assert.match(
    workflow,
    /\n  observe:\n    needs: admit\n    if: .*needs\.admit\.outputs\.observe == 'true'/u,
  );
  assert.match(
    workflow,
    /\n  report-package-drift:\n    needs: inspect-package-drift\n(?:    #[^\n]*\n)*    if: .*?!cancelled\(\) && needs\.inspect-package-drift\.result == 'success' && github\.repository == 'boburning\/portcove' && github\.ref == 'refs\/heads\/main'/u,
  );
  assert.match(workflow, /\n    concurrency:\n      group: configured-upstream-observer-/u);
  assert.doesNotMatch(workflow, /\nconcurrency:/u);
  assert.match(workflow, /node scripts\/observer-push-admission\.mts/u);
  assert.doesNotMatch(workflow, /\n  pull_request|\n  workflow_run|branches-ignore/u);
  assert.match(workflow, /permissions:\s+contents: read/);
  assert.doesNotMatch(
    workflow,
    /pull_request_target|contents: write|id-token: write|actions: write|secrets\.(?!GITHUB_TOKEN\b)/,
  );
  // The job limit keeps a finite reserve after the observation deadline for
  // checkpoint export, artifact retention and cleanup.
  const jobMinutes = Number(workflow.match(/timeout-minutes: (\d+)/u)?.[1]);
  const deadlineMinutes = Number(workflow.match(/timedelta\(minutes=(\d+)\)/u)?.[1]);
  assert.equal(deadlineMinutes * 60000, hostedOpportunityMs);
  assert.ok(jobMinutes - deadlineMinutes >= 5);
  assert.match(workflow, /shared-key: upstream-observer-cli\s+cache-on-failure: true/);
  assert.match(workflow, /cancel-in-progress: false/);
  assert.match(
    workflow,
    /if:.*!cancelled\(\).*hashFiles\('work\/upstream-observer\/\*\/checkpoint.json'\)/,
  );
  assert.doesNotMatch(workflow, /upstream-observer\/\*\*|\.lock|\.next/);
  assert.match(workflow, /retention-days: 7/);
});

void test("warm collection validates the retained release tail and selected assets once", async () => {
  const server = fixture();
  const first = `${root}/releases?per_page=100&page=1`;
  const tail = `${root}/releases?per_page=100&page=2`;
  const assets = `${root}/releases/1/assets?per_page=100&page=1`;
  server.replies.set(first, {
    body: Array.from({ length: 100 }, (_, index) => release(index + 1)),
    link: `<${tail}>; rel="next"`,
  });
  server.replies.set(tail, { body: [release(101)] });
  const scoped = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
  });
  const options = {
    fetch: server.fetch,
    reuseValidatedPages: true,
    selectAssetReleases: async () => [1],
  };
  const cold = await observeUpstream(scoped, options);
  assert.equal(cold.observation.consumed.requests, 8);
  server.requests.length = 0;
  const warm = await observeUpstream(scoped, { ...options, cache: cold.cache });
  assert.equal(warm.observation.consumed.requests, 6);
  assert.equal(warm.observation.facts_sha256, cold.observation.facts_sha256);
  for (const url of [root, first])
    assert.equal(server.requests.filter((request) => request.url === url).length, 2);
  for (const url of [tail, assets])
    assert.equal(server.requests.filter((request) => request.url === url).length, 1);

  server.replies.get(first).body = Array.from({ length: 100 }, (_, index) => ({
    ...release(index + 1),
    provider_only_counter: index + 1,
  }));
  server.requests.length = 0;
  const sameFacts = await observeUpstream(scoped, { ...options, cache: warm.cache });
  assert.equal(sameFacts.observation.facts_sha256, warm.observation.facts_sha256);
  assert.notEqual(sameFacts.cache.pages[first]?.sha256, warm.cache.pages[first]?.sha256);
  assert.equal(sameFacts.cache.pages[first]?.facts_sha256, warm.cache.pages[first]?.facts_sha256);
  assert.equal(sameFacts.observation.consumed.requests, 6);
  for (const url of [tail, assets])
    assert.equal(server.requests.filter((request) => request.url === url).length, 1);

  server.replies.get(tail).body = [release(101, { prerelease: true })];
  let restart: ObservationFailure["continuation"];
  await assert.rejects(observeUpstream(scoped, { ...options, cache: warm.cache }), (error) => {
    assert.ok(error instanceof ObservationFailure);
    assert.equal(error.rule, "concurrent-change");
    restart = error.continuation;
    assert.equal(restart?.phase, "restart");
    return true;
  });
  server.requests.length = 0;
  const repaired = await observeUpstream(scoped, {
    ...options,
    cache: warm.cache,
    continuation: restart,
  });
  assert.equal(repaired.observation.facts.releases.at(-1)?.prerelease, true);
  for (const url of [tail, assets])
    assert.equal(server.requests.filter((request) => request.url === url).length, 2);
});

void test("a changed release frontier reuses assets only for unchanged release headers", async () => {
  const server = fixture();
  const first = `${root}/releases?per_page=100&page=1`;
  const assetsFor = (id: number) => `${root}/releases/${id}/assets?per_page=100&page=1`;
  server.replies.get(first).body = [release(1), release(2)];
  server.replies.set(assetsFor(2), { body: [] });
  const scoped = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
  });
  const options = { fetch: server.fetch, reuseValidatedPages: true };
  const prior = await observeUpstream(scoped, {
    ...options,
    selectAssetReleases: async () => [1, 2],
  });
  server.replies.get(first).body = [
    release(3),
    release(1),
    release(2, { tag_name: "v2.1.0", prerelease: true }),
  ];
  server.replies.set(assetsFor(3), { body: [] });
  const expanded = { ...options, cache: prior.cache, selectAssetReleases: async () => [1, 2, 3] };
  server.requests.length = 0;
  const refreshed = await observeUpstream(scoped, expanded);
  assert.deepEqual(
    refreshed.observation.facts.releases.map(({ id }) => id),
    [3, 1, 2],
  );
  assert.equal(refreshed.observation.facts.releases[2]?.tag_name, "v2.1.0");
  assert.deepEqual(refreshed.observation.coverage?.asset_release_ids, [1, 2, 3]);
  assert.equal(server.requests.filter(({ url }) => url === assetsFor(1)).length, 1);
  for (const url of [first, assetsFor(2), assetsFor(3)])
    assert.equal(server.requests.filter((request) => request.url === url).length, 2);

  server.replies.get(assetsFor(1)).body = [asset(4)];
  await assert.rejects(observeUpstream(scoped, expanded), (error) => {
    assert.ok(error instanceof ObservationFailure);
    assert.equal(error.rule, "concurrent-change");
    assert.equal(error.continuation?.phase, "restart");
    return true;
  });
});

void test("a truncated fresh asset page retains its warm collection", async () => {
  const server = fixture();
  const headers = `${root}/releases?per_page=100&page=1`;
  const cachedAssets = `${root}/releases/1/assets?per_page=100&page=1`;
  const freshAssets = `${root}/releases/2/assets?per_page=100&page=1`;
  server.replies.get(headers).body = [release(1), release(2)];
  const scoped = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
  });
  const options = { fetch: server.fetch, reuseValidatedPages: true };
  const first = await observeUpstream(scoped, { ...options, selectAssetReleases: async () => [1] });
  server.replies.set(freshAssets, {
    body: [],
    link: `<${root}/releases/2/assets?per_page=100&page=2>; rel="next"`,
  });
  const expanded = { ...options, cache: first.cache, selectAssetReleases: async () => [1, 2] };
  let retained: ObservationFailure["continuation"];
  await assert.rejects(observeUpstream(scoped, expanded), (error) => {
    assert.ok(error instanceof ObservationFailure);
    assert.equal(error.rule, "pagination");
    assert.equal(error.statedCoverage, "partial");
    retained = error.continuation;
    assert.equal(retained?.phase, "collect");
    assert.deepEqual(retained?.tentative_pages, [cachedAssets]);
    assert.ok(!Object.hasOwn(retained.pages, freshAssets));
    return true;
  });
  server.replies.set(freshAssets, { body: [] });
  const resumed = await observeUpstream(scoped, { ...expanded, continuation: retained });
  assert.deepEqual(resumed.observation.coverage?.asset_release_ids, [1, 2]);
});

void test("a temporary provider outage retains warm validation progress", async () => {
  const assets = `${root}/releases/1/assets?per_page=100&page=1`;
  let outage = false;
  const server = fixture({
    intercept: (url) =>
      outage && url === assets ? new Response("Unavailable", { status: 503 }) : null,
  });
  const noRetries = validateObserverConfig({
    ...config,
    budget: { ...config.budget, retries: 0 },
  });
  const options = { fetch: server.fetch, reuseValidatedPages: true };
  const baseline = await observeUpstream(noRetries, options);
  outage = true;
  let retained: ObservationFailure["continuation"];
  await assert.rejects(
    observeUpstream(noRetries, { ...options, cache: baseline.cache }),
    (error) => {
      assert.ok(error instanceof ObservationFailure);
      assert.equal(error.rule, "provider-status");
      assert.equal(error.httpStatus, 503);
      retained = error.continuation;
      assert.equal(retained?.phase, "validate");
      assert.equal(retained?.validation_cursor, 2);
      assert.deepEqual(retained?.tentative_pages, [assets]);
      return true;
    },
  );
  outage = false;
  server.requests.length = 0;
  const resumed = await observeUpstream(noRetries, {
    ...options,
    cache: baseline.cache,
    continuation: retained,
  });
  assert.deepEqual(
    server.requests.map(({ url }) => url),
    [assets],
  );
  assert.equal(resumed.observation.facts_sha256, baseline.observation.facts_sha256);
});

void test("warm checksum transport verifies tentative assets after a budget continuation", async () => {
  const server = checksumFixture(false);
  const assets = `${root}/releases/1/assets?per_page=100&page=1`;
  const checksum = `${root}/releases/assets/3`;
  const options = {
    fetch: server.fetch,
    reuseValidatedPages: true,
    selectChecksumSources: async (observation: ProviderObservation) =>
      observation.facts.releases.some((item) => item.assets.some((value) => value.id === 3))
        ? checksumSelection()
        : [],
  };
  const full = await observeUpstream(config, options);
  let requests = 0;
  let retained: ObservationFailure["continuation"];
  await assert.rejects(
    observeUpstream(config, {
      ...options,
      cache: full.cache,
      admitRequest: () => {
        if (++requests === 3) throw new ObservationFailure("budget", "fixture boundary");
      },
    }),
    (error) => {
      assert.ok(error instanceof ObservationFailure);
      assert.equal(error.rule, "budget");
      retained = error.continuation;
      assert.deepEqual(retained?.tentative_pages, [assets]);
      return true;
    },
  );
  server.replies.get(assets).body = [{ ...asset(), digest: null }];
  server.requests.length = 0;
  let restart: ObservationFailure["continuation"];
  await assert.rejects(
    observeUpstream(config, { ...options, cache: full.cache, continuation: retained }),
    (error) => {
      assert.ok(error instanceof ObservationFailure);
      assert.equal(error.rule, "concurrent-change");
      restart = error.continuation;
      assert.equal(restart?.phase, "restart");
      return true;
    },
  );
  assert.deepEqual(
    server.requests.map(({ url }) => url),
    [assets],
  );
  const refreshed = await observeUpstream(config, {
    ...options,
    cache: full.cache,
    continuation: restart,
  });
  assert.equal(refreshed.observation.facts.checksum_sidecars, undefined);
  assert.ok(!server.requests.some(({ url }) => url === checksum));
});

void test("records exact release and asset facts, conditional cache and changed fixture artifacts", async () => {
  const server = fixture();
  const first = await observeUpstream(config, {
    fetch: server.fetch,
    token: "fixture-token",
  });
  assert.equal(first.observation.authority, "provider-observation-only");
  assert.equal(
    requiredFixture(requiredFixture(first.observation.facts.releases[0]).assets[0]).id,
    2,
  );
  assert.equal(first.observation.consumed.requests, 6);
  assert.equal(first.observation.consumed.conditional_hits, 3);
  assert.ok(
    server.requests.every(
      (request) =>
        request.options.redirect === "manual" &&
        new Headers(request.options.headers).get("authorization")?.endsWith(" fixture-token"),
    ),
  );
  const second = await observeUpstream(config, {
    fetch: server.fetch,
    cache: first.cache,
  });
  assert.equal(second.observation.facts_sha256, first.observation.facts_sha256);
  assert.equal(second.observation.consumed.response_bytes, 0);
  assert.equal(second.observation.consumed.conditional_hits, 6);
  server.replies.get(`${root}/releases/1/assets?per_page=100&page=1`).body = [
    asset(2, "replacement bytes under the same asset identity"),
  ];
  const replaced = await observeUpstream(config, {
    fetch: server.fetch,
    cache: second.cache,
  });
  assert.notEqual(replaced.observation.facts_sha256, first.observation.facts_sha256);
  assert.equal(
    requiredFixture(requiredFixture(replaced.observation.facts.releases[0]).assets[0]).id,
    2,
  );
  server.replies.get(`${root}/releases/1/assets?per_page=100&page=1`).body = [asset(3)];
  const changed = await observeUpstream(config, {
    fetch: server.fetch,
    cache: replaced.cache,
  });
  assert.equal(
    requiredFixture(requiredFixture(changed.observation.facts.releases[0]).assets[0]).id,
    3,
  );
  assert.notEqual(changed.observation.facts_sha256, replaced.observation.facts_sha256);
});

function legacyFixtureCheckpoint<T>(checkpoint: T, server: ReturnType<typeof fixture>): T {
  const raw = structuredClone(checkpoint);
  assert.ok(isRecord(raw));
  const complete = isRecord(raw.last_complete) ? raw.last_complete : null;
  for (const holder of [complete?.cache, raw.continuation]) {
    if (!isRecord(holder) || !isRecord(holder.pages)) continue;
    for (const [url, page] of Object.entries(holder.pages)) {
      assert.ok(isRecord(page));
      const body = structuredClone(server.replies.get(url).body);
      assert.equal(page.sha256, observationHash(body));
      page.body = body;
      delete page.representation;
      delete page.facts_sha256;
    }
  }
  return raw;
}

void test("fact-page migration resumes mid-validation with original identities, ordering and clocks", async () => {
  const server = fixture();
  objectFixture(server.replies.get(root).body).description = "unused repository prose";
  objectFixture(
    arrayFixture(server.replies.get(`${root}/releases?per_page=100&page=1`).body)[0],
  ).body = "unused release prose";
  objectFixture(
    arrayFixture(server.replies.get(`${root}/releases/1/assets?per_page=100&page=1`).body)[0],
  ).uploader = { login: "unused" };
  let requests = 0;
  const partial = await advanceObservation(config, null, {
    fetch: server.fetch,
    project,
    now: () => Date.parse(time),
    admitRequest: () => {
      if (++requests > 4) throw new ObservationFailure("budget", "bounded fixture batch");
    },
  });
  const raw = legacyFixtureCheckpoint(partial.checkpoint, server);
  assert.equal(raw.continuation?.phase, "validate");
  assert.equal(raw.continuation?.validation_cursor, 1);
  const before = structuredClone(raw);
  const projected = compactObserverCheckpoint(raw, config)!;
  assert.deepEqual(raw, before, "migration never mutates the retained input");
  const { pages: oldPages, ...oldPosition } = raw.continuation;
  const { pages: newPages, ...newPosition } = projected.continuation!;
  assert.deepEqual(newPosition, oldPosition);
  assert.deepEqual(Object.keys(newPages), Object.keys(oldPages));
  for (const [url, page] of Object.entries(newPages)) {
    assert.equal(page.sha256, oldPages[url]!.sha256);
    assert.equal(page.etag, oldPages[url]!.etag);
    assert.equal(page.link, oldPages[url]!.link);
    assert.equal(page.facts_sha256, observationHash(page.body));
  }
  assert.ok(JSON.stringify(projected).length < JSON.stringify(raw).length + 512);
  const next = await advanceObservation(config, projected, {
    fetch: server.fetch,
    project,
    now: () => Date.parse(time) + 1000,
  });
  const legacyNext = await advanceObservation(config, raw, {
    fetch: server.fetch,
    project,
    now: () => Date.parse(time) + 1000,
  });
  assert.equal(next.report.transition, "initial-baseline");
  assert.equal(objectFixture(next.report.observation?.batch_consumed).requests, 2);
  assert.equal(objectFixture(next.report.observation?.batch_consumed).conditional_hits, 2);
  assert.deepEqual(next.checkpoint, legacyNext.checkpoint);
  assert.equal(next.checkpoint.last_complete?.observation.started_at, raw.continuation.started_at);
  assert.equal(
    next.checkpoint.last_complete?.observation.validation_started_at,
    raw.continuation.first_validated_at,
  );
});

void test("mixed raw/projected proofs retain original hashes without granting them fact authority", async () => {
  const server = fixture();
  objectFixture(server.replies.get(root).body).description = "historical raw provenance";
  const complete = await advanceObservation(config, null, {
    fetch: server.fetch,
    project,
    now: () => Date.parse(time),
  });
  const raw = legacyFixtureCheckpoint(complete.checkpoint, server);
  const projected = compactObserverCheckpoint(raw, config)!;
  const cache = projected.last_complete!.cache;
  assert.ok(isRecord(cache) && isRecord(cache.pages));
  const pages = structuredClone(cache.pages);
  const rootPage = objectFixture(pages[root]);
  const pending = {
    format: 1,
    config_sha256: observationHash(config),
    started_at: time,
    phase: "collect",
    pages,
    validation_cursor: 0,
    first_validated_at: null,
    last_validated_at: null,
    validation_order_sha256: null,
    consumed: { requests: 0, response_bytes: 0, conditional_hits: 0 },
  };
  assert.ok(
    reusableProviderObservation(
      config,
      projected.last_complete!.observation,
      raw.last_complete!.cache,
      pending,
      Date.parse(time) + 1000,
    ),
  );
  objectFixture(rootPage.body).archived = true;
  rootPage.facts_sha256 = observationHash(rootPage.body);
  validateObservationContinuation(pending, config);
  assert.equal(
    reusableProviderObservation(
      config,
      projected.last_complete!.observation,
      cache,
      pending,
      Date.parse(time) + 1000,
    ),
    null,
  );
  assert.equal(
    rootPage.sha256,
    objectFixture(cache.pages[root]).sha256,
    "historical hash intentionally unchanged",
  );
  const unchanged = await advanceObservation(config, projected, {
    project,
    now: () => Date.parse(time) + 1000,
    reprojectFreshFacts: true,
    fetch: async () => assert.fail("fresh complete projected proof should reuse original clocks"),
  });
  assert.equal(
    unchanged.report.observation?.completed_at,
    projected.last_complete!.observation.completed_at,
  );
});

void test("null-cache migration preserves fresh-read fallback and never invents an empty proof", async () => {
  const server = fixture();
  const first = await advanceObservation(config, null, { fetch: server.fetch, project });
  first.checkpoint.last_complete!.cache = null;
  const migrated = compactObserverCheckpoint(first.checkpoint, config)!;
  assert.equal(migrated.last_complete!.cache, null);
  const requests = server.requests.length;
  const next = await advanceObservation(config, migrated, {
    fetch: server.fetch,
    project,
    reprojectFreshFacts: true,
  });
  assert.equal(next.report.transition, "unchanged");
  assert.equal(server.requests.length - requests, 6);
  assert.throws(() => compactObserverCache(false, config), /cache is not an object/);
});

void test("projected pages refuse altered facts, unsupported schemas and missing asset context", async () => {
  const server = fixture();
  const first = await advanceObservation(config, null, { fetch: server.fetch, project });
  const cache = first.checkpoint.last_complete!.cache;
  assert.ok(isRecord(cache) && isRecord(cache.pages));
  for (const change of [
    (page: Record<string, unknown>) => {
      page.representation = "observer-facts-v2";
    },
    (page: Record<string, unknown>) => {
      page.facts_sha256 = "0".repeat(64);
    },
    (page: Record<string, unknown>) => {
      objectFixture(page.body).archived = true;
    },
    (page: Record<string, unknown>) => {
      objectFixture(page.body).unused = "cannot extend the fixed fact schema";
      page.facts_sha256 = observationHash(page.body);
    },
  ]) {
    const corrupt = structuredClone(cache);
    change(objectFixture(objectFixture(corrupt.pages)[root]));
    assert.throws(
      () => compactObserverCache(corrupt, config),
      /projected page facts or schema differ/,
    );
  }
  const missing = structuredClone(cache);
  delete objectFixture(missing.pages)[`${root}/releases?per_page=100&page=1`];
  assert.throws(() => compactObserverCache(missing, config), /asset release context differs/);
  const raw = legacyFixtureCheckpoint(first.checkpoint, server);
  const bad = objectFixture(objectFixture(raw.last_complete!.cache).pages);
  objectFixture(bad[root]).sha256 = "0".repeat(64);
  assert.throws(() => compactObserverCheckpoint(raw, config), /continued page digest differs/);
});

void test("tiny fact projections cannot admit oversized raw responses or source checkpoints", async () => {
  const server = fixture();
  objectFixture(server.replies.get(root).body).description = "x".repeat(5000);
  let charged = 0;
  await assert.rejects(
    observeUpstream(
      { ...config, budget: { ...config.budget, response_bytes: 1024 } },
      {
        fetch: server.fetch,
        consumeResponseBytes: (bytes) => {
          charged += bytes ?? 0;
        },
      },
    ),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "budget",
  );
  assert.ok(charged > 1024);
  const first = await advanceObservation(config, null, { fetch: server.fetch, project });
  const raw = legacyFixtureCheckpoint(first.checkpoint, server);
  raw.last_complete!.observation.unused = "x".repeat(observerCheckpointByteLimit);
  assert.throws(() => compactObserverCheckpoint(raw, config), /raw source exceeds/);
  const minimal = fixture();
  const complete = await advanceObservation(config, null, { fetch: minimal.fetch, project });
  const nearlyFull = legacyFixtureCheckpoint(complete.checkpoint, minimal);
  nearlyFull.last_complete!.observation.padding = "";
  nearlyFull.last_complete!.observation.padding = "x".repeat(
    observerCheckpointByteLimit - Buffer.byteLength(JSON.stringify(nearlyFull)) - 16,
  );
  assert.ok(Buffer.byteLength(JSON.stringify(nearlyFull)) < observerCheckpointByteLimit);
  await assert.rejects(
    advanceObservation(config, nearlyFull, {
      fetch: async () => assert.fail("unwritable migrated checkpoint reached the provider"),
      project: async () => assert.fail("unwritable migrated checkpoint reached Core"),
    }),
    /projected source exceeds checkpoint write envelope/,
  );
});

void test("traverses complete asset pagination and rejects partial, repeated or escaped pages", async () => {
  const server = fixture();
  const page = `${root}/releases/1/assets?per_page=100&page=1`;
  const next = `${root}/releases/1/assets?per_page=100&page=2`;
  server.replies.set(page, {
    body: Array.from({ length: 100 }, (_, index) => asset(index + 1)),
    link: `<${next.replace(config.repository, config.repository.toLowerCase())}>; rel="next"`,
  });
  const download = asset(101);
  const mixedCase = {
    ...download,
    browser_download_url: download.browser_download_url.replace(
      config.repository,
      config.repository.toLowerCase(),
    ),
  };
  server.replies.set(next, { body: [mixedCase] });
  const complete = await observeUpstream(config, { fetch: server.fetch });
  assert.equal(requiredFixture(complete.observation.facts.releases[0]).assets.length, 101);
  assert.throws(
    () =>
      assetFact(
        {
          ...mixedCase,
          browser_download_url: mixedCase.browser_download_url.replace("v1.0.0", "V1.0.0"),
        },
        config,
        "v1.0.0",
      ),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "asset-scope",
  );
  server.replies.get(next).body = [asset(1)];
  await assert.rejects(
    observeUpstream(config, { fetch: server.fetch }),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "pagination",
  );
  server.replies.get(page).body = [asset(1)];
  await assert.rejects(
    observeUpstream(config, { fetch: server.fetch }),
    /nonterminal page is incomplete/,
  );
  server.replies.get(page).link =
    `<${next.replace(config.repository, "other/project")}>; rel="next"`;
  await assert.rejects(
    observeUpstream(config, { fetch: server.fetch }),
    /escaped its configured collection/,
  );
  server.replies.get(page).link =
    '<https://foreign.invalid/private?per_page=100&page=2>; rel="next"';
  await assert.rejects(
    observeUpstream(config, { fetch: server.fetch }),
    /escaped its configured collection/,
  );
});

void test("partial reads and concurrent collection changes never advance the previous cache", async () => {
  const baseline = await observeUpstream(config, { fetch: fixture().fetch });
  const original = structuredClone(baseline.cache);
  const partial = fixture({
    intercept: (url) => (url.includes("/assets?") ? new Response(null, { status: 503 }) : null),
  });
  await assert.rejects(
    observeUpstream(config, {
      fetch: partial.fetch,
      cache: baseline.cache,
      sleep: async () => {},
    }),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "provider-status",
  );
  assert.deepEqual(baseline.cache, original);
  const changing = fixture({
    intercept: (_url, _options, count, replies) => {
      if (count === 4) objectFixture(replies.get(root).body).archived = true;
    },
  });
  await assert.rejects(
    observeUpstream(config, { fetch: changing.fetch }),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "concurrent-change",
  );
});

void test("unrelated GitHub counters do not invalidate exact observed release facts", async () => {
  const baseline = await observeUpstream(config, { fetch: fixture().fetch });
  const changing = fixture({
    intercept: (_url, _options, count, replies) => {
      if (count === 4) {
        objectFixture(replies.get(root).body).stargazers_count = 123;
        objectFixture(
          requiredFixture(
            arrayFixture(replies.get(`${root}/releases?per_page=100&page=1`).body)[0],
          ),
        ).mentions_count = 7;
        objectFixture(
          requiredFixture(
            arrayFixture(replies.get(`${root}/releases/1/assets?per_page=100&page=1`).body)[0],
          ),
        ).download_count = 456;
      }
    },
  });
  const result = await observeUpstream(config, { fetch: changing.fetch });
  assert.equal(result.observation.facts_sha256, baseline.observation.facts_sha256);
  const page = requiredFixture(result.cache.pages[root]);
  assert.equal(objectFixture(page.body).stargazers_count, undefined);
  assert.equal(page.representation, "observer-facts-v1");
  assert.equal(page.sha256, observationHash(changing.replies.get(root).body));
  assert.equal(page.facts_sha256, observationHash(page.body));
  // A release's own text within the kept window is a fact (the generated
  // registration rule reads it): a changed body is a concurrent change.
  const changedText = fixture({
    intercept: (_url, _options, count, replies) => {
      const row = objectFixture(
        requiredFixture(arrayFixture(replies.get(`${root}/releases?per_page=100&page=1`).body)[0]),
      );
      if (count === 1) {
        row.name = "v1.0.0";
        row.body = "Bug fixes";
      }
      if (count === 4) row.body = "Beta 2: changed release text";
    },
  });
  const listingWindow = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
    release_text: "listing-window",
  });
  const everyRelease = async (observation: ProviderObservation) =>
    observation.facts.releases.map((release) => release.id);
  await assert.rejects(
    observeUpstream(listingWindow, { fetch: changedText.fetch, selectAssetReleases: everyRelease }),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "concurrent-change",
  );
  // A configuration without the listing window keeps no text: a body change
  // stays unrelated, so managed sources' facts are unchanged.
  const quietText = fixture({
    intercept: (_url, _options, count, replies) => {
      if (count === 4)
        objectFixture(
          requiredFixture(
            arrayFixture(replies.get(`${root}/releases?per_page=100&page=1`).body)[0],
          ),
        ).body = "Beta 2: changed release text";
    },
  });
  assert.equal(
    (await observeUpstream(config, { fetch: quietText.fetch })).observation.facts_sha256,
    baseline.observation.facts_sha256,
  );
  // The listing window keeps the text in the observation's facts.
  const titled = fixture({
    intercept: (_url, _options, count, replies) => {
      if (count === 1)
        objectFixture(
          requiredFixture(
            arrayFixture(replies.get(`${root}/releases?per_page=100&page=1`).body)[0],
          ),
        ).name = "v1.0.0 Beta";
    },
  });
  const kept = await observeUpstream(listingWindow, {
    fetch: titled.fetch,
    selectAssetReleases: everyRelease,
  });
  assert.deepEqual(kept.observation.facts.releases[0]!.text, {
    title: "v1.0.0 Beta",
    line: null,
    line_complete: true,
  });
  assert.throws(
    () => validateObserverConfig({ ...config, release_text: "listing-window" }),
    /observer configuration|release text/u,
  );
  const changedAsset = fixture({
    intercept: (_url, _options, count, replies) => {
      if (count === 4)
        arrayFixture(replies.get(`${root}/releases/1/assets?per_page=100&page=1`).body)[0] = asset(
          2,
          "changed artifact bytes",
        );
    },
  });
  await assert.rejects(
    observeUpstream(config, { fetch: changedAsset.fetch }),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "concurrent-change",
  );
});

void test("rate limits defer to provider clocks and transport retries stay bounded", async () => {
  const limited = fixture({
    intercept: () => new Response(null, { status: 429, headers: { "retry-after": "120" } }),
  });
  await assert.rejects(
    observeUpstream(config, {
      fetch: limited.fetch,
      now: () => Date.parse(time),
    }),
    (error) =>
      error instanceof ObservationFailure &&
      error.rule === "rate-limit" &&
      error.retryAt === "2026-09-09T12:02:00.000Z",
  );
  assert.equal(limited.requests.length, 1);
  const delays: number[] = [];
  const broken = fixture({
    intercept: () => {
      throw new TypeError("untrusted transport detail", { cause: { code: "ECONNRESET" } });
    },
  });
  await assert.rejects(
    observeUpstream(config, {
      fetch: broken.fetch,
      sleep: async (ms) => delays.push(ms),
    }),
    (error: unknown) =>
      error instanceof ObservationFailure &&
      error.rule === "transport" &&
      !error.message.includes("untrusted"),
  );
  assert.equal(broken.requests.length, 3);
  assert.equal(delays.length, 2);
  assert.ok(delays[0]! >= 0 && delays[0]! <= 500 && delays[1]! >= 0 && delays[1]! <= 1000);
});

void test("budgets, malformed metadata, cache corruption and repository drift fail closed", async () => {
  await assert.rejects(
    observeUpstream(
      { ...config, budget: { ...config.budget, requests: 2 } },
      { fetch: fixture().fetch },
    ),
    (error: unknown) =>
      error instanceof ObservationFailure &&
      error.rule === "budget" &&
      error.message === "observation request count exhausted",
  );
  await assert.rejects(
    observeUpstream(
      { ...config, budget: { ...config.budget, response_bytes: 1 } },
      { fetch: fixture().fetch },
    ),
    (error: unknown) =>
      error instanceof ObservationFailure &&
      error.rule === "budget" &&
      error.message === "provider response exceeds the per-response byte limit",
  );
  await assert.rejects(
    observeUpstream(
      { ...config, budget: { ...config.budget, total_bytes: 1 } },
      { fetch: fixture().fetch },
    ),
    (error: unknown) =>
      error instanceof ObservationFailure &&
      error.rule === "budget" &&
      error.message === "provider response byte budget exhausted",
  );
  const malformed = fixture();
  incrementFixtureId(malformed.replies.get(root).body);
  await assert.rejects(
    observeUpstream(config, { fetch: malformed.fetch }),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "repository-identity",
  );
  objectFixture(malformed.replies.get(root).body).id = config.repository_id;
  objectFixture(
    requiredFixture(
      arrayFixture(malformed.replies.get(`${root}/releases?per_page=100&page=1`).body)[0],
    ),
  ).prerelease = "false";
  await assert.rejects(observeUpstream(config, { fetch: malformed.fetch }), /explicit booleans/);
  const baseline = await observeUpstream(config, { fetch: fixture().fetch });
  incrementFixtureId(requiredFixture(baseline.cache.pages[root]).body);
  await assert.rejects(
    observeUpstream(config, { fetch: fixture().fetch, cache: baseline.cache }),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "invalid-cache",
  );
  assert.throws(
    () => validateObserverConfig({ ...config, arbitrary_scope: true }),
    /unexpected or missing fields/,
  );
});

void test("false prerelease flags and prerelease-only repositories remain observations for shared core policy", async () => {
  const server = fixture();
  server.replies.get(`${root}/releases?per_page=100&page=1`).body = [
    release(1, { tag_name: "1.1-rc5", prerelease: false }),
  ];
  const value = asset();
  value.browser_download_url = value.browser_download_url.replace("v1.0.0", "1.1-rc5");
  server.replies.get(`${root}/releases/1/assets?per_page=100&page=1`).body = [value];
  const result = await observeUpstream(config, { fetch: server.fetch });
  assert.equal(requiredFixture(result.observation.facts.releases[0]).prerelease, false);
  assert.equal(requiredFixture(result.observation.facts.releases[0]).tag_name, "1.1-rc5");
  assert.equal(Object.hasOwn(result.observation, "eligible"), false);
  objectFixture(
    requiredFixture(
      arrayFixture(server.replies.get(`${root}/releases?per_page=100&page=1`).body)[0],
    ),
  ).prerelease = true;
  assert.equal(
    (await observeUpstream(config, { fetch: server.fetch })).observation.facts.releases.length,
    1,
  );
});

void test("malformed retained checkpoint fields fail before observing or projecting", async () => {
  const initial = await advanceObservation(config, null, { fetch: fixture().fetch, project });
  for (const patch of [{ first_complete_at: 42 }, { last_complete: false }, { exception: 0 }]) {
    await assert.rejects(
      advanceObservation(
        config,
        { ...initial.checkpoint, ...patch },
        {
          fetch: async () => assert.fail("malformed checkpoint reached provider"),
          project: () => assert.fail("malformed checkpoint reached Core projection"),
        },
      ),
      (error: unknown) =>
        error instanceof ObservationFailure && error.rule === "invalid-checkpoint",
    );
  }
});

void test("one checkpoint coordinator owns writes and interrupted locks are never stolen", async (t) => {
  await mkdir(fileURLToPath(new URL("../work", import.meta.url)), {
    recursive: true,
  });
  const directory = await mkdtemp(
    fileURLToPath(new URL("../work/observer-lock-test-", import.meta.url)),
  );
  t.after(() => rm(directory, { recursive: true }));
  const state = path.join(directory, "checkpoint.json");
  await withCheckpointLock(state, async () => {
    await assert.rejects(
      withCheckpointLock(state, () => assert.fail("second writer entered")),
      { code: "EEXIST" },
    );
  });
  await assert.rejects(
    withCheckpointLock(state, () => {
      throw new Error("interrupted operation");
    }),
    /interrupted operation/,
  );
  await withCheckpointLock(state, () => writeFile(state, "preserved snapshot"));
  await writeFile(`${state}.lock`, "interrupted coordinator evidence");
  await assert.rejects(
    withCheckpointLock(state, () => assert.fail("stale lock stolen")),
    { code: "EEXIST" },
  );
  assert.equal(await readFile(state, "utf8"), "preserved snapshot");
});

void test("checkpoints preserve the last complete snapshot, deduplicate failures and expose stale unmonitored scope", async () => {
  let clock = Date.parse(time);
  const options = {
    fetch: fixture().fetch,
    project,
    now: () => clock,
    sleep: async () => {},
    catalogIds: [config.port_id, "unmonitored-port"],
  };
  const first = await advanceObservation(config, null, options);
  assert.equal(first.report.transition, "initial-baseline");
  assert.equal(first.report.stale, false);
  assert.deepEqual(first.report.unmonitored_port_ids, ["unmonitored-port"]);
  assert.equal(first.report.availability_objective.baseline, "unknown");
  assert.equal(first.report.clocks.compatible_client_availability_at, null);
  const original = structuredClone(first.checkpoint);
  clock += 13 * 3_600_000;
  const broken = fixture({
    intercept: () => new Response(null, { status: 503 }),
  });
  const failed = await advanceObservation(config, first.checkpoint, {
    ...options,
    fetch: broken.fetch,
  });
  assert.equal(failed.report.stale, true);
  assert.equal(failed.notify_exception, true);
  assert.deepEqual(first.checkpoint, original);
  assert.deepEqual(failed.checkpoint.last_complete, first.checkpoint.last_complete);
  assert.equal(failed.report.attempt_provider_usage?.requests, broken.requests.length);
  assert.equal(
    requiredFixture(failed.report.fallback).facts_sha256,
    requiredFixture(first.report.observation).facts_sha256,
  );
  const repeated = await advanceObservation(config, failed.checkpoint, {
    ...options,
    fetch: broken.fetch,
  });
  assert.equal(repeated.notify_exception, false);
  assert.equal(requiredFixture(repeated.report.exception).occurrences, 2);
  assert.equal(
    requiredFixture(repeated.report.exception).first_seen,
    requiredFixture(failed.report.exception).first_seen,
  );
  const recovered = await advanceObservation(config, repeated.checkpoint, options);
  assert.equal(recovered.report.stale, false);
  assert.equal(recovered.report.transition, "unchanged");
  assert.equal(recovered.report.exception, null);
  assert.equal(recovered.checkpoint.completed_runs, 2);
});

void test("deferred checkpoints honor retry clocks without requests and mismatched core output cannot advance", async () => {
  let clock = Date.parse(time);
  const limited = fixture({
    intercept: () => new Response(null, { status: 429, headers: { "retry-after": "120" } }),
  });
  const options = { fetch: limited.fetch, project, now: () => clock };
  const first = await advanceObservation(config, null, options);
  const second = await advanceObservation(config, first.checkpoint, options);
  assert.equal(second.report.transition, "deferred");
  assert.equal(first.report.attempt_provider_usage?.requests, 1);
  assert.deepEqual(second.report.attempt_provider_usage, {
    requests: 0,
    response_bytes: 0,
    conditional_hits: 0,
  });
  assert.equal(second.notify_exception, false);
  assert.equal(limited.requests.length, 1);
  clock += 120_000;
  const good = await advanceObservation(config, second.checkpoint, {
    ...options,
    fetch: fixture().fetch,
  });
  assert.equal(good.report.transition, "initial-baseline");
  const mismatch = await advanceObservation(config, good.checkpoint, {
    ...options,
    fetch: fixture().fetch,
    project: async (observation: { facts_sha256: string }) => ({
      ...(await project(observation)),
      facts_sha256: "wrong",
    }),
  });
  assert.equal(requiredFixture(mismatch.report.exception).rule, "core-binding");
  assert.equal(
    requiredFixture(mismatch.report.failed_policy_input).facts_sha256,
    observationHash(requiredFixture(mismatch.report.failed_policy_input).facts),
  );
  assert.deepEqual(mismatch.checkpoint.last_complete, good.checkpoint.last_complete);
  await assert.rejects(
    advanceObservation(config, { ...good.checkpoint, config_sha256: "wrong" }, options),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "invalid-checkpoint",
  );
});

void test("stated incomplete Core coverage keeps the cursor and last-good facts", async () => {
  const { acceptedObservationAdvanced, acceptedObservationPosition } =
    await import("./catalog-observer-continuation.mts");
  const options = { fetch: fixture().fetch, project, now: () => Date.parse(time) };
  const good = await advanceObservation(config, null, {
    ...options,
    project: async (observation: { facts_sha256: string }) => ({
      ...(await project(observation)),
      fact_provenance: { coverage: { kind: "complete" } },
    }),
  });
  assert.equal(good.report.transition, "initial-baseline");
  // A selection-scoped asset gap (for example an uncollected reviewed
  // fallback) is a projection hold on an accepted, complete observation.
  const held = await advanceObservation(config, null, {
    ...options,
    fetch: fixture().fetch,
    project: async (observation: { facts_sha256: string }) => {
      const projected = (await project(observation)) as Record<string, unknown>;
      return {
        ...projected,
        projections: [
          {
            channel: "stable",
            channel_candidate: { id: 1 },
            reviewed_fallback: { id: 2 },
            latest_eligible: null,
            hold_reasons: ["reviewed-artifact-excluded", "release-asset-observation-incomplete"],
            route_holds: ["incomplete-coverage"],
          },
        ],
        fact_provenance: { coverage: { kind: "complete" } },
      };
    },
  });
  assert.equal(held.report.transition, "initial-baseline");
  assert.equal(held.checkpoint.completed_runs, 1);
  for (const coverage of [
    { kind: "partial", next_cursor: null },
    { kind: "failed" },
    { kind: "unavailable" },
    { kind: "invented" },
  ]) {
    const held = await advanceObservation(config, good.checkpoint, {
      ...options,
      fetch: fixture().fetch,
      project: async (observation: { facts_sha256: string }) => ({
        ...(await project(observation)),
        fact_provenance: { coverage },
      }),
    });
    assert.equal(held.report.transition, "failed", coverage.kind);
    assert.equal(requiredFixture(held.report.exception).rule, "incomplete-coverage");
    // The observer restates Core's coverage for this source (#8569).
    assert.equal(
      requiredFixture(held.report.exception).coverage?.kind,
      coverage.kind === "invented" ? "failed" : coverage.kind,
    );
    assert.deepEqual(held.checkpoint.last_complete, good.checkpoint.last_complete);
    assert.equal(held.checkpoint.completed_runs, good.checkpoint.completed_runs);
    assert.equal(
      acceptedObservationAdvanced(
        acceptedObservationPosition(good.checkpoint),
        acceptedObservationPosition(held.checkpoint),
      ),
      false,
    );
  }
});

void test("unexpected observer failures retain only their error class", async () => {
  const thrown = [
    [new TypeError("token ghp_secret in provider text"), "TypeError"],
    [Object.assign(new Error("aborted"), { name: "AbortError" }), "AbortError"],
    [Object.assign(new Error("odd"), { name: "not a <name>" }), "unrecognized"],
  ] as const;
  for (const [error, name] of thrown) {
    const outcome = await advanceObservation(config, null, {
      fetch: fixture().fetch,
      project: async () => {
        throw error;
      },
    });
    const exception: unknown = outcome.report.exception;
    assert.ok(isRecord(exception) && typeof exception.details === "string");
    assert.equal(exception.rule, "core-or-observer-failure");
    assert.equal(
      exception.details,
      `Observation or core policy inspection failed (${name}); inspect this run's retained evidence.`,
    );
    assert.doesNotMatch(exception.details, /secret|provider text|aborted|odd/u);
    assert.equal(outcome.notify_exception, true);
  }
});

void test("live monitoring policy retains valid artifact and endpoint contract bindings", async () => {
  const policy = validateHealthAccountingPolicy(
    JSON.parse(
      await readFile(
        new URL("../.github/upstream-health-accounting.json", import.meta.url),
        "utf8",
      ),
    ),
  );
  const catalog: unknown = JSON.parse(
    await readFile(
      new URL("../crates/portcove-core/catalog/catalog.json", import.meta.url),
      "utf8",
    ),
  );
  assert.ok(isRecord(catalog) && Array.isArray(catalog.ports));
  assert.equal(policy.format_version, 2);
  const ports: unknown[] = catalog.ports;
  const portFor = (id: string) => {
    const port = requiredFixture(ports.find((value) => isRecord(value) && value.id === id));
    assert.ok(isRecord(port), id);
    return port;
  };
  assert.equal(retainedArtifacts.format_version, 1);
  assert.equal(retainedArtifacts.source_commit, "3305a4707d5b902fe5565608c3330cecc8b701da");
  const coverage = assertArtifactMonitoringBindings(
    ports,
    policy.pins,
    retainedArtifacts.artifacts,
  );
  assert.equal(coverage.current + coverage.retained, coverage.total);
  for (const rule of policy.source_archives ?? [])
    assert.equal(
      healthArtifactHash(portFor(rule.port_id), rule.platform),
      rule.port_contract_sha256,
      rule.port_id,
    );
  for (const rule of policy.original_conditions) {
    assert.ok(rule.role === "project" || rule.role === "acquisition");
    assert.equal(
      healthEndpointHash(portFor(rule.port_id), rule.role, rule.provider, rule.repository),
      rule.port_contract_sha256,
      rule.port_id,
    );
  }
});

void test("monitoring bindings reject changed active pins and malformed retained scope", async (t) => {
  const policy = validateHealthAccountingPolicy(
    JSON.parse(
      await readFile(
        new URL("../.github/upstream-health-accounting.json", import.meta.url),
        "utf8",
      ),
    ),
  );
  const row = requiredFixture(retainedArtifacts.artifacts[0]);
  const rule = requiredFixture(
    policy.pins.find((value) => value.port_id === row.port_id && value.platform === row.platform),
  );
  const port = {
    id: row.port_id,
    release: {
      provider: "github",
      repository: rule.repository,
      asset_hints: { [row.platform]: ["owned.zip"] },
    },
  };
  assert.deepEqual(assertArtifactMonitoringBindings([port], [rule], [row]), {
    current: 0,
    retained: 1,
    total: 1,
  });
  const active = {
    id: row.port_id,
    release: { provider: row.provider, direct: { [row.platform]: row.artifact } },
  };
  assert.deepEqual(assertArtifactMonitoringBindings([active], [rule], []), {
    current: 1,
    retained: 0,
    total: 1,
  });
  for (const [field, value] of [
    ["sha256", "0".repeat(64)],
    ["size", row.artifact.size + 1],
    ["version", "changed"],
  ] as const)
    await t.test(`changed active ${field} cannot use a matching historical projection`, () => {
      const changed = structuredClone(active);
      Object.assign(changed.release.direct[row.platform]!, { [field]: value });
      assert.throws(
        () => assertArtifactMonitoringBindings([changed], [rule], [row]),
        assert.AssertionError,
      );
    });
  const replacement = structuredClone(active);
  replacement.release.direct[row.platform]!.url = row.artifact.url.replace(
    "/releases/download/",
    "/releases/download/superseding-",
  );
  await t.test(
    "a superseded URL retains its exact historical projection without approving the replacement",
    () => {
      assert.deepEqual(assertArtifactMonitoringBindings([replacement], [rule], [row]), {
        current: 0,
        retained: 1,
        total: 1,
      });
    },
  );
  await t.test("a superseded URL still requires its historical projection", () => {
    assert.throws(
      () => assertArtifactMonitoringBindings([replacement], [rule], []),
      assert.AssertionError,
    );
  });
  for (const repository of ["foreign/project", `${rule.repository}-spoof`])
    await t.test(`a superseded URL rejects changed repository ${repository}`, () => {
      const changed = structuredClone(replacement);
      changed.release.direct[row.platform]!.url = changed.release.direct[row.platform]!.url.replace(
        rule.repository,
        repository,
      );
      assert.throws(
        () => assertArtifactMonitoringBindings([changed], [rule], [row]),
        assert.AssertionError,
      );
    });
  await t.test("same URL provider drift cannot use historical facts", () => {
    const changed = { ...active, release: { ...active.release, provider: "github" } };
    assert.throws(
      () => assertArtifactMonitoringBindings([changed], [rule], [row]),
      assert.AssertionError,
    );
  });
  await t.test("missing retained projection", () => {
    assert.throws(
      () => assertArtifactMonitoringBindings([port], [rule], []),
      assert.AssertionError,
    );
  });
  for (const [name, direct] of [
    ["null", null],
    ["array", []],
    ["string", "invalid"],
  ] as const)
    await t.test(`malformed ${name} direct map cannot use historical facts`, () => {
      const changed = { ...port, release: { ...port.release, direct } };
      assert.throws(
        () => assertArtifactMonitoringBindings([changed], [rule], [row]),
        /Invalid upstream health direct artifacts/u,
      );
    });
  await t.test("malformed other-platform artifact cannot use historical facts", () => {
    const changed = { ...port, release: { ...port.release, direct: { "other-platform": {} } } };
    assert.throws(
      () => assertArtifactMonitoringBindings([changed], [rule], [row]),
      /Invalid upstream health artifact identity/u,
    );
  });
  await t.test("mutated retained bytes", () => {
    const changed = structuredClone(row);
    changed.artifact.sha256 = "0".repeat(64);
    assert.throws(
      () => assertArtifactMonitoringBindings([port], [rule], [changed]),
      assert.AssertionError,
    );
  });
  await t.test("duplicate retained projection", () => {
    assert.throws(
      () => assertArtifactMonitoringBindings([port], [rule], [row, row]),
      /duplicate retained/u,
    );
  });
  await t.test("unused retained projection", () => {
    assert.throws(() => assertArtifactMonitoringBindings([], [], [row]), /unused retained/u);
  });
  for (const [field, value] of [
    ["provider", "user-prepared"],
    ["repository", "foreign/repository"],
  ] as const)
    await t.test(`changed current ${field}`, () => {
      const changed = structuredClone(port);
      changed.release[field] = value;
      assert.throws(
        () => assertArtifactMonitoringBindings([changed], [rule], [row]),
        assert.AssertionError,
      );
    });
  await t.test("missing platform hints", () => {
    const changed = structuredClone(port);
    changed.release.asset_hints[row.platform] = [];
    assert.throws(
      () => assertArtifactMonitoringBindings([changed], [rule], [row]),
      assert.AssertionError,
    );
  });
  await t.test("unknown rule cannot borrow another port's projection", () => {
    assert.throws(
      () => assertArtifactMonitoringBindings([port], [{ ...rule, port_id: "unbound-port" }], [row]),
      assert.AssertionError,
    );
  });
});

void test("collector-only continuation crosses twenty pages without advancing partial projection", async () => {
  const server = fixture();
  // Collector continuation only: this deliberately exceeds Core's existing
  // 1,000-assets-per-release inspection bound and grants no real eligibility.
  const assets = Array.from({ length: 2101 }, (_, index) => asset(index + 2));
  for (let page = 1; page <= 22; page++)
    server.replies.set(`${root}/releases/1/assets?per_page=100&page=${page}`, {
      body: assets.slice((page - 1) * 100, page * 100),
      link:
        page < 22 ? `<${root}/releases/1/assets?per_page=100&page=${page + 1}>; rel="next"` : "",
    });
  const bounded = { ...config, budget: { ...config.budget, requests: 5, pages_per_collection: 2 } };
  let checkpoint: unknown = null;
  let clock = Date.parse(time);
  let projections = 0;
  let persisted = 0;
  let completed: Awaited<ReturnType<typeof advanceObservation>> | undefined;
  for (let batch = 0; batch < 64; batch++) {
    const before = server.requests.length;
    const result = await advanceObservation(bounded, checkpoint, {
      fetch: server.fetch,
      now: () => clock,
      project: (observation) => {
        projections++;
        return project(observation);
      },
      commitContinuation: () => {
        persisted++;
      },
    });
    assert.ok(server.requests.length - before <= 5);
    assert.equal(result.report.attempt_provider_usage?.requests, server.requests.length - before);
    checkpoint = result.checkpoint;
    if (result.report.transition === "initial-baseline") {
      completed = result;
      break;
    }
    assert.equal(result.checkpoint.completed_runs, 0);
    assert.equal(result.report.observation, null);
    assert.equal(result.report.policy, null);
    assert.equal(result.report.continuation?.complete, false);
    assert.equal(projections, 0);
    clock += 24 * 3600000;
  }
  assert.ok(completed);
  assert.equal(projections, 1);
  assert.equal(
    server.requests.length,
    48,
    "each accepted page is collected and validated exactly once",
  );
  assert.equal(objectFixture(completed.report.observation?.consumed).requests, 48);
  const releases = arrayFixture(objectFixture(completed.report.observation?.facts).releases);
  assert.equal(arrayFixture(objectFixture(releases[0]).assets).length, 2101);
  assert.equal(completed.checkpoint.continuation, undefined);
  assert.ok(persisted >= 48);
  assert.equal(completed.report.stale, true, "old validation pages cannot claim current freshness");
});

void test("interruption and cancellation retain completed pages without repeating collection", async () => {
  const server = fixture();
  let interruption = true;
  const interrupted = await advanceObservation(config, null, {
    fetch: server.fetch,
    project,
    commitContinuation: () => {
      if (interruption) {
        interruption = false;
        throw new Error("fixture interruption after durable page");
      }
    },
  });
  assert.equal(interrupted.report.observation, null);
  assert.equal(interrupted.report.continuation?.retained_pages, 1);
  assert.equal(interrupted.report.attempt_provider_usage?.requests, 1);
  assert.ok(requiredFixture(interrupted.report.attempt_provider_usage).response_bytes > 0);
  const recovered = await advanceObservation(config, interrupted.checkpoint, {
    fetch: server.fetch,
    project,
  });
  assert.equal(recovered.report.transition, "initial-baseline");
  assert.equal(
    server.requests.filter((request) => request.url === root).length,
    2,
    "one collection plus required validation",
  );
  const controller = new AbortController();
  const cancelledServer = fixture({
    intercept: (_url, _options, count) => {
      if (count === 2) controller.abort();
    },
  });
  const cancelled = await advanceObservation(config, null, {
    fetch: cancelledServer.fetch,
    signal: controller.signal,
    project,
  });
  assert.equal(cancelled.report.exception?.rule, "cancelled");
  assert.equal(cancelled.report.observation, null);
  const resumed = await advanceObservation(config, cancelled.checkpoint, {
    fetch: cancelledServer.fetch,
    project,
  });
  assert.equal(resumed.report.transition, "initial-baseline");
  assert.equal(cancelledServer.requests.filter((request) => request.url === root).length, 2);
});

void test("malformed uncompleted pages are not retained as permanently replayed cursors", async () => {
  let malformed = true;
  const server = fixture({
    intercept: (url) =>
      url === `${root}/releases?per_page=100&page=1` && malformed
        ? new Response("{}", { headers: { "content-type": "application/json" } })
        : null,
  });
  const failed = await advanceObservation(config, null, { fetch: server.fetch, project });
  assert.equal(failed.report.continuation?.retained_pages, 1);
  malformed = false;
  const recovered = await advanceObservation(config, failed.checkpoint, {
    fetch: server.fetch,
    project,
  });
  assert.equal(recovered.report.transition, "initial-baseline");
  assert.equal(server.requests.filter((request) => request.url === root).length, 2);
});

void test("continued facts refuse changed input bindings, corrupted pages and changed upstream identities", async () => {
  const bounded = { ...config, budget: { ...config.budget, requests: 2 } };
  const server = fixture();
  const partial = await advanceObservation(bounded, null, { fetch: server.fetch, project });
  assert.ok(partial.checkpoint.continuation);
  await assert.rejects(
    advanceObservation(config, partial.checkpoint, {
      fetch: async () => assert.fail("changed config reached provider"),
      project,
    }),
    /different observer configuration/,
  );
  const corrupt = structuredClone(partial.checkpoint);
  objectFixture(corrupt.continuation?.pages[root]).sha256 = "wrong";
  await assert.rejects(
    advanceObservation(bounded, corrupt, {
      fetch: async () => assert.fail("corrupt cursor reached provider"),
      project,
    }),
    /continuation is invalid/,
  );
  incrementFixtureId(server.replies.get(root).body);
  const refused = await advanceObservation(bounded, partial.checkpoint, {
    fetch: server.fetch,
    project,
  });
  assert.equal(refused.report.observation, null);
  assert.equal(refused.report.exception?.rule, "repository-identity");
});

void test("GitHub asset metadata binds the exact slash-tag release and single filename", () => {
  const repository = "BodbDearg/PsyDoom";
  const tag = "releases/1.1.1";
  const name = "PsyDoom_1.1.1_Windows_x86_64.zip";
  const prefix = `https://github.com/${repository}/releases/download`;
  const observed = {
    ...asset(112501908),
    name,
    size: 1540884,
    digest: null,
  };
  for (const path of [tag, "releases%2F1.1.1"]) {
    const browser_download_url = `${prefix}/${path}/${name}`;
    assert.equal(
      assetFact({ ...observed, browser_download_url }, { repository }, tag).browser_download_url,
      browser_download_url,
    );
  }
  for (const browser_download_url of [
    `${prefix}/releases/2.0.0/${name}`,
    `${prefix}/releases/1.1.1/client/${name}`,
    `${prefix}/releases/1.1.1/${name}?download=1`,
    `${prefix.replace(repository, "somewhere/PsyDoom")}/${tag}/${name}`,
  ]) {
    assert.throws(
      () => assetFact({ ...observed, browser_download_url }, { repository }, tag),
      (error) => error instanceof ObservationFailure && error.rule === "asset-scope",
    );
  }
  assert.throws(
    () => githubDirectPin(`${prefix}/${tag}/${name}`),
    /exact GitHub release asset URL/u,
  );
});

void test("a repaired restart can conditionally replace old complete assets after a release tag changes", async () => {
  const server = fixture();
  const assetFor = (releaseId: number, assetId = releaseId, tag = `v${releaseId}.0.0`) => {
    const value = asset(assetId);
    value.browser_download_url = value.browser_download_url.replace("v1.0.0", tag);
    return value;
  };
  server.replies.get(`${root}/releases?per_page=100&page=1`).body = [
    release(1),
    release(2),
    release(3),
  ];
  for (const id of [1, 2, 3])
    server.replies.set(`${root}/releases/${id}/assets?per_page=100&page=1`, {
      body: [assetFor(id)],
    });
  const baseline = await advanceObservation(config, null, { fetch: server.fetch, project });
  server.replies.get(`${root}/releases?per_page=100&page=1`).body = [
    release(1),
    release(2),
    release(3, { tag_name: "v3.1.0" }),
  ];
  server.replies.get(`${root}/releases/2/assets?per_page=100&page=1`).body = [assetFor(2, 1)];
  server.replies.get(`${root}/releases/3/assets?per_page=100&page=1`).body = [
    assetFor(3, 3, "v3.1.0"),
  ];
  const failed = await advanceObservation(config, baseline.checkpoint, {
    fetch: server.fetch,
    project,
  });
  assert.equal(failed.report.continuation?.phase, "restart");
  assert.equal(failed.report.exception?.rule, "invalid-metadata");
  server.replies.get(`${root}/releases/2/assets?per_page=100&page=1`).body = [assetFor(2)];
  const before = server.requests.length;
  const recovered = await advanceObservation(config, failed.checkpoint, {
    fetch: server.fetch,
    project,
  });
  assert.equal(recovered.report.transition, "changed");
  assert.equal(recovered.report.exception, null);
  assert.ok(
    server.requests
      .slice(before)
      .some(
        (request) =>
          request.url.includes("/releases/3/assets?") &&
          new Headers(request.options.headers).get("if-none-match"),
      ),
  );
  assert.notEqual(
    recovered.report.observation?.facts_sha256,
    baseline.report.observation?.facts_sha256,
  );
});

void test("global duplicate identities restart retained pages and can observe a provider repair", async () => {
  const server = fixture();
  server.replies.get(`${root}/releases?per_page=100&page=1`).body = [release(1), release(2)];
  const second = asset();
  second.browser_download_url = second.browser_download_url.replace("v1.0.0", "v2.0.0");
  server.replies.set(`${root}/releases/2/assets?per_page=100&page=1`, { body: [second] });
  const refused = await advanceObservation(config, null, { fetch: server.fetch, project });
  assert.equal(refused.report.exception?.rule, "invalid-metadata");
  assert.equal(refused.report.continuation?.phase, "restart");
  const before = server.requests.length;
  second.id = 3;
  const recovered = await advanceObservation(config, refused.checkpoint, {
    fetch: server.fetch,
    project,
  });
  assert.equal(recovered.report.transition, "initial-baseline");
  assert.ok(server.requests.length > before);
});

void test("cancelled complete-validation recovery cannot project and retains the original observation clocks", async () => {
  const server = fixture();
  let clock = Date.parse(time);
  const failed = await advanceObservation(config, null, {
    fetch: server.fetch,
    now: () => clock,
    project: () => {
      throw new Error("fixture projection unavailable");
    },
  });
  assert.equal(failed.report.continuation?.phase, "validate");
  const controller = new AbortController();
  controller.abort();
  clock += 24 * 3600000;
  const cancelled = await advanceObservation(config, failed.checkpoint, {
    now: () => clock,
    signal: controller.signal,
    fetch: async () => assert.fail("cancelled recovery reached provider"),
    project: () => assert.fail("cancelled recovery projected facts"),
  });
  assert.equal(cancelled.report.exception?.rule, "cancelled");
  assert.equal(cancelled.report.observation, null);
  const recovered = await advanceObservation(config, cancelled.checkpoint, {
    now: () => clock,
    fetch: async () => assert.fail("complete validated pages were fetched again"),
    project,
  });
  assert.equal(recovered.report.observation?.completed_at, new Date(time).toISOString());
  assert.equal(recovered.report.stale, true);
  const corrupt = structuredClone(failed.checkpoint);
  assert.ok(corrupt.continuation);
  corrupt.continuation.first_validated_at = null;
  await assert.rejects(
    advanceObservation(config, corrupt, {
      fetch: async () => assert.fail("invalid clocks reached provider"),
      project,
    }),
    /continuation is invalid/,
  );
});

void test("Core-bounded release shapes continue past the former single-run request envelope", async () => {
  const server = fixture();
  for (let page = 1; page <= 3; page++)
    server.replies.set(`${root}/releases?per_page=100&page=${page}`, {
      body: Array.from({ length: 100 }, (_, i) => release((page - 1) * 100 + i + 1)),
      link: page < 3 ? `<${root}/releases?per_page=100&page=${page + 1}>; rel="next"` : "",
    });
  for (let id = 1; id <= 300; id++)
    server.replies.set(`${root}/releases/${id}/assets?per_page=100&page=1`, { body: [] });
  const bounded = { ...config, budget: { ...config.budget, requests: 128 } };
  let checkpoint: unknown = null;
  let projections = 0;
  let complete = false;
  for (let batch = 0; batch < 8; batch++) {
    const before = server.requests.length;
    const result = await advanceObservation(bounded, checkpoint, {
      fetch: server.fetch,
      project: (observation) => {
        projections++;
        return project(observation);
      },
    });
    assert.ok(server.requests.length - before <= 128);
    checkpoint = result.checkpoint;
    if (result.report.transition === "initial-baseline") {
      assert.equal(
        arrayFixture(objectFixture(result.report.observation?.facts).releases).length,
        300,
      );
      complete = true;
      break;
    }
    assert.equal(result.report.observation, null);
  }
  assert.equal(complete, true);
  assert.equal(projections, 1);
  assert.equal(server.requests.length, 608);
  // The projection callback is a fixture; actual compiled-Core and hosted
  // observations remain distinct evidence even though these shapes fit its caps.
});

void test("GitHub starter rows survive scoped continuation but cannot nominate packages", async () => {
  const scoped = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
    budget: { ...config.budget, requests: 4 },
  });
  const server = fixture();
  const page = `${root}/releases/1/assets?per_page=100&page=1`;
  const windows = asset();
  const linux = {
    ...asset(3),
    name: "fixture-3-linux.tar.xz",
    browser_download_url: `https://github.com/${config.repository}/releases/download/v1.0.0/fixture-3-linux.tar.xz`,
  };
  const starter = { ...linux, state: "starter", size: 4096, digest: null };
  server.replies.get(page).body = [starter, windows];
  assert.throws(
    () => assetFact(starter, config, "v1.0.0"),
    /asset size or upload state is invalid/,
  );
  const seen: number[][] = [];
  const options = {
    fetch: server.fetch,
    project,
    selectAssetReleases: async (observation: ProviderObservation) => {
      seen.push(
        observation.facts.releases.flatMap((release) => release.assets.map((row) => row.id)),
      );
      return [1];
    },
  };
  const partial = await advanceObservation(scoped, null, options);
  assert.equal(partial.checkpoint.continuation?.phase, "validate");
  assert.deepEqual(partial.checkpoint.continuation?.pages[page]?.body, [starter, windows]);
  assert.equal(partial.checkpoint.continuation?.pages[page]?.representation, "observer-facts-v2");
  const mislabeled = structuredClone(partial.checkpoint.continuation);
  requiredFixture(mislabeled?.pages[page]).representation = "observer-facts-v1";
  assert.throws(
    () => validateObservationContinuation(mislabeled, scoped),
    /page facts or schema differ/,
  );
  const malformed = structuredClone(partial.checkpoint.continuation);
  const malformedPage = requiredFixture(malformed?.pages[page]);
  objectFixture(arrayFixture(malformedPage.body)[0]).size = -1;
  const matchesRule = (rule: string) => (error: unknown) =>
    error instanceof ObservationFailure && error.rule === rule;
  // Refuse the mismatched retained digest before parsing the malformed row.
  assert.throws(
    () => validateObservationContinuation(malformed, scoped),
    matchesRule("invalid-checkpoint"),
  );
  malformedPage.facts_sha256 = observationHash(malformedPage.body);
  const unknownHeader = structuredClone(malformed);
  objectFixture(unknownHeader?.pages[page]).representation = "observer-facts-v99";
  assert.throws(
    () => validateObservationContinuation(unknownHeader, scoped),
    matchesRule("invalid-checkpoint"),
  );
  // Valid headers and a matching digest still require a valid typed row.
  assert.throws(
    () => validateObservationContinuation(malformed, scoped),
    matchesRule("invalid-metadata"),
  );
  const complete = await advanceObservation(scoped, partial.checkpoint, options);
  assert.equal(complete.report.transition, "initial-baseline");
  const first = requiredFixture(complete.checkpoint.last_complete);
  const firstRelease = objectFixture(
    arrayFixture(objectFixture(first.observation.facts).releases)[0],
  );
  assert.deepEqual(firstRelease.assets, [windows]);
  assert.ok(seen.every((ids) => !ids.includes(starter.id)));
  assert.deepEqual(
    reusableProviderObservation(scoped, first.observation, first.cache, undefined, Date.now())
      ?.facts,
    first.observation.facts,
  );

  const inFlight = await advanceObservation(scoped, complete.checkpoint, options);
  assert.equal(inFlight.checkpoint.continuation?.phase, "validate");
  server.replies.get(page).body = [linux, windows];
  const changed = await advanceObservation(scoped, inFlight.checkpoint, options);
  assert.equal(changed.report.exception?.rule, "concurrent-change");
  assert.equal(changed.checkpoint.continuation?.phase, "restart");
  const late = await advanceObservation(scoped, changed.checkpoint, options);
  const recovered = await advanceObservation(scoped, late.checkpoint, options);
  assert.equal(recovered.report.transition, "changed");
  const next = requiredFixture(recovered.checkpoint.last_complete);
  const nextRelease = objectFixture(
    arrayFixture(objectFixture(next.observation.facts).releases)[0],
  );
  const nextPage = objectFixture(objectFixture(objectFixture(next.cache).pages)[page]);
  assert.equal(nextRelease.id, firstRelease.id);
  assert.equal(nextRelease.tag_name, firstRelease.tag_name);
  assert.deepEqual(nextRelease.assets, [linux, windows]);
  assert.equal(nextPage.representation, "observer-facts-v1");
  assert.notEqual(next.observation.facts_sha256, first.observation.facts_sha256);
  assert.ok(seen.some((ids) => ids.includes(linux.id)));
});

void test("GitHub asset collection still refuses unknown states and malformed starter rows", async () => {
  for (const row of [
    { ...asset(), state: "pending" },
    { ...asset(), state: "starter", size: -1 },
    { ...asset(), state: "starter", browser_download_url: "https://outside.example/fixture.zip" },
  ]) {
    const server = fixture();
    server.replies.get(`${root}/releases/1/assets?per_page=100&page=1`).body = [row];
    await assert.rejects(observeUpstream(config, { fetch: server.fetch }), ObservationFailure);
  }
});

void test("scoped candidate assets reuse complete headers without fetching irrelevant historical assets", async () => {
  const make = () => {
    const server = fixture();
    server.replies.get(`${root}/releases?per_page=100&page=1`).body = [
      release(3),
      release(2),
      release(1),
    ];
    for (const id of [2, 3]) {
      const value = asset(id * 10);
      value.browser_download_url = value.browser_download_url.replace("v1.0.0", `v${id}.0.0`);
      server.replies.set(`${root}/releases/${id}/assets?per_page=100&page=1`, { body: [value] });
    }
    return server;
  };
  const complete = make();
  await observeUpstream(config, { fetch: complete.fetch });
  assert.equal(complete.requests.length, 10);
  const scoped = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: observationHash({ channels: ["stable"] }),
  });
  const server = make();
  const result = await observeUpstream(scoped, {
    fetch: server.fetch,
    selectAssetReleases: async (headers) => {
      assert.equal(headers.format, 2);
      const covered = headers.coverage?.asset_release_ids ?? [];
      assert.ok(
        headers.facts.releases.every(
          (release) => covered.includes(release.id) || release.assets.length === 0,
        ),
      );
      // Only the transport choice is mocked here. Rust tests exercise real Core
      // candidate selection and refusal of incomplete asset coverage.
      return [3];
    },
  });
  assert.equal(server.requests.length, 6);
  assert.equal(result.observation.format, 2);
  assert.deepEqual(result.observation.coverage?.asset_release_ids, [3]);
  assert.deepEqual(
    result.observation.facts.releases.map((release) => release.assets.length),
    [1, 0, 0],
  );
  assert.ok(server.requests.every((request) => !/releases\/[12]\/assets/u.test(request.url)));
  await assert.rejects(
    observeUpstream(scoped, {
      fetch: async () => assert.fail("missing selector reached provider"),
    }),
    /maintained Core channel selector/,
  );
});

void test("platform-stream discovery collects preceding candidates and resumes within the same budgets", async () => {
  const scoped = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
    budget: { ...config.budget, requests: 2 },
  });
  const server = fixture();
  server.replies.get(`${root}/releases?per_page=100&page=1`).body = [release(2), release(1)];
  const linux = asset(20);
  linux.name = "fixture-linux.zip";
  linux.browser_download_url = `https://github.com/${config.repository}/releases/download/v2.0.0/fixture-linux.zip`;
  server.replies.set(`${root}/releases/2/assets?per_page=100&page=1`, { body: [linux] });
  // Transport control only: Core's real platform/channel predicate and unknown
  // coverage semantics have an independent Rust regression.
  const selectAssetReleases = async (observation: ProviderObservation) => {
    const covered = observation.coverage!.asset_release_ids;
    const candidate = observation.facts.releases.find(
      (release) =>
        !covered.includes(release.id) ||
        release.assets.some((asset) => asset.name.includes("windows")),
    );
    return candidate ? [candidate.id] : [];
  };
  let checkpoint: unknown = null;
  let complete = false;
  for (let batch = 0; batch < 12; batch++) {
    const before = server.requests.length;
    const result = await advanceObservation(scoped, checkpoint, {
      fetch: server.fetch,
      project,
      selectAssetReleases,
    });
    assert.ok(server.requests.length - before <= 2);
    checkpoint = result.checkpoint;
    if (result.report.transition === "initial-baseline") {
      assert.deepEqual(
        objectFixture(result.report.observation?.coverage).asset_release_ids,
        [1, 2],
      );
      const facts = objectFixture(result.report.observation?.facts);
      assert.deepEqual(
        arrayFixture(facts.releases).map(
          (release) => arrayFixture(objectFixture(release).assets).length,
        ),
        [1, 1],
      );
      complete = true;
      break;
    }
    assert.equal(result.report.observation, null);
  }
  assert.ok(
    complete,
    "adaptive selection must finish rather than resetting validation on every resume",
  );
});

void test("adaptive multichannel validation resumes in the same canonical page order", async () => {
  const scoped = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
    budget: { ...config.budget, requests: 6 },
  });
  const server = fixture();
  server.replies.get(`${root}/releases?per_page=100&page=1`).body = [
    release(3),
    release(2),
    release(1),
  ];
  for (const id of [3, 2]) {
    const value = asset(id * 10);
    value.browser_download_url = value.browser_download_url.replace("v1.0.0", `v${id}.0.0`);
    server.replies.set(`${root}/releases/${id}/assets?per_page=100&page=1`, { body: [value] });
  }
  const selectAssetReleases = async (observation: ProviderObservation) =>
    observation.coverage!.asset_release_ids.includes(3) ? [2, 1] : [3, 1];
  const first = await advanceObservation(scoped, null, {
    fetch: server.fetch,
    project,
    selectAssetReleases,
  });
  assert.equal(first.checkpoint.continuation?.phase, "validate");
  assert.equal(first.checkpoint.continuation?.validation_cursor, 1);
  assert.deepEqual(first.checkpoint.continuation?.selected_asset_release_ids, [1, 2, 3]);
  const resumed = await advanceObservation(scoped, first.checkpoint, {
    fetch: server.fetch,
    project,
    selectAssetReleases,
  });
  assert.equal(resumed.report.transition, "initial-baseline");
  assert.equal(resumed.report.exception, null);
  assert.deepEqual(
    objectFixture(resumed.report.observation?.coverage).asset_release_ids,
    [1, 2, 3],
  );
});

void test("scoped asset selection resumes bounded batches and automatically rechecks changed Core choices", async () => {
  const scoped = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
    budget: { ...config.budget, requests: 2 },
  });
  const server = fixture();
  server.replies.get(`${root}/releases?per_page=100&page=1`).body = [release(2), release(1)];
  const value = asset(20);
  value.browser_download_url = value.browser_download_url.replace("v1.0.0", "v2.0.0");
  server.replies.set(`${root}/releases/2/assets?per_page=100&page=1`, { body: [value] });
  const first = await advanceObservation(scoped, null, {
    fetch: server.fetch,
    project,
    selectAssetReleases: async () => [1],
  });
  assert.deepEqual(first.checkpoint.continuation?.selected_asset_release_ids, [1]);
  let checkpoint: unknown = first.checkpoint;
  let completed = false;
  for (let batch = 0; batch < 8; batch++) {
    const before = server.requests.length;
    const result = await advanceObservation(scoped, checkpoint, {
      fetch: server.fetch,
      project,
      selectAssetReleases: async () => [2],
    });
    assert.ok(server.requests.length - before <= 2);
    checkpoint = result.checkpoint;
    if (result.report.transition === "initial-baseline") {
      assert.deepEqual(
        objectFixture(result.report.observation?.coverage).asset_release_ids,
        [1, 2],
      );
      completed = true;
      break;
    }
    assert.equal(result.report.observation, null);
  }
  assert.equal(completed, true);
  const refused = await advanceObservation(scoped, null, {
    fetch: fixture().fetch,
    project,
    selectAssetReleases: async () => [1, 1],
  });
  assert.equal(refused.report.exception?.rule, "core-selection");
  assert.equal(refused.report.observation, null);
});

void test("caller opportunity clamps GitHub fetch and refuses late retry without repeating accepted work", async () => {
  const server = fixture();
  let clock = Date.now(),
    calls = 0;
  const deadline = clock + 1000;
  await assert.rejects(
    observeUpstream(config, {
      now: () => clock,
      deadline,
      fetch: async (_url, init) => {
        calls++;
        assert.ok(init?.signal);
        clock = deadline;
        throw new Error("deadline reached");
      },
      sleep: async () => {
        assert.fail("late transport retry");
      },
    }),
    /opportunity exhausted/,
  );
  assert.equal(calls, 1);
  await assert.rejects(
    observeUpstream(config, { deadline: NaN, fetch: server.fetch }),
    /opportunity is unknown/,
  );
});

void test("fair observer admission deferrals preserve the provider read allowance", async (context) => {
  const server = fixture();
  let monotonic = performance.now();
  context.mock.method(performance, "now", () => monotonic);
  const githubScope = {
    deadline: monotonic + 60_000,
    failedReads: new Map<string, import("./github-client.mts").GitHubRequestPolicy>(),
    deferral: { primary: new Map<string, number>(), secondary: 0 },
  };
  let calls = 0;
  const options = {
    githubScope,
    fetch: (...args: Parameters<typeof server.fetch>) => {
      calls++;
      return server.fetch(...args);
    },
  };
  for (let turn = 0; turn < 4; turn++) {
    await assert.rejects(
      observeUpstream(config, {
        ...options,
        admitRequest: () => {
          throw new ObservationFailure("budget", "fair turn deferred");
        },
      }),
      (error: unknown) => error instanceof ObservationFailure && error.rule === "budget",
    );
  }
  assert.equal(calls, 0);
  // A later fair turn can begin after the SDK's default 15-second request
  // timer, while the shared hosted opportunity still has time remaining.
  monotonic += 16_000;
  await observeUpstream(config, options);
  assert.ok(calls > 0);
});

void test("exhausting the shared GitHub deadline before SDK setup is budget continuation", async () => {
  await assert.rejects(
    observeUpstream(config, {
      githubScope: {
        deadline: performance.now() - 1,
        failedReads: new Map(),
        deferral: { primary: new Map(), secondary: 0 },
      },
      fetch: async () => assert.fail("expired setup must not read the provider"),
    }),
    (error: unknown) => error instanceof ObservationFailure && error.rule === "budget",
  );
  await assert.rejects(
    observeUpstream(config, {
      token: "",
      fetch: async () => assert.fail("invalid credentials must not read the provider"),
    }),
    /Required GitHub credential is unavailable/u,
  );
});

void test("continued command cannot renew an exhausted SDK read allowance", async (context) => {
  let monotonic = performance.now();
  context.mock.method(performance, "now", () => monotonic);
  const githubScope = {
    deadline: monotonic + 60_000,
    failedReads: new Map<string, import("./github-client.mts").GitHubRequestPolicy>(),
    deferral: { primary: new Map<string, number>(), secondary: 0 },
  };
  let calls = 0;
  const options = {
    githubScope,
    sleep: async () => {},
    fetch: async () => {
      calls++;
      throw new TypeError("controlled transport", { cause: { code: "ECONNRESET" } });
    },
  };
  await assert.rejects(observeUpstream(config, options), /transport failed/u);
  assert.equal(calls, 3);
  await assert.rejects(observeUpstream(config, options), /transport failed/u);
  assert.equal(
    calls,
    3,
    "collection recovery retains the exhausted policy instead of dispatching again",
  );
  assert.equal(githubScope.failedReads.get(root)?.attempts, 3);
  monotonic += 16_000;
  await assert.rejects(
    observeUpstream(config, options),
    /provider request exceeded its available time/u,
  );
  assert.equal(calls, 3, "waiting for another turn cannot renew a dispatched request's deadline");
});

void test("observer metadata preserves actual SDK success and failed-stream evidence per request", async () => {
  const { createGitHubClient } = await import("./github-client.mts");
  const text = ' { "id": 17 }\n';
  let globalObservations = 0;
  const sdk = await createGitHubClient({
    credential: { kind: "anonymous" },
    deadline: performance.now() + 5000,
    observe: () => {
      globalObservations++;
    },
    fetch: async () =>
      new Response(text, {
        headers: { "content-type": "application/json", "x-github-request-id": "owned-response" },
      }),
  });
  const response = await readObserverMetadata(sdk, "/repos/owner/repo");
  assert.deepEqual(response.body, { id: 17 });
  assert.equal(response.bodyBytes, Buffer.byteLength(text));
  assert.equal(response.headers.get("x-github-request-id"), "owned-response");
  assert.equal(globalObservations, 1);
  let calls = 0;
  const broken = await createGitHubClient({
    credential: { kind: "anonymous" },
    deadline: performance.now() + 5000,
    fetch: async () => {
      calls++;
      return new Response(
        new ReadableStream({
          start(controller) {
            controller.enqueue(new TextEncoder().encode("prefix"));
          },
          pull(controller) {
            controller.error(new Error("controlled failed body"));
          },
        }),
        { headers: { "content-type": "application/json" } },
      );
    },
  });
  await assert.rejects(
    readObserverMetadata(broken, "/repos/owner/repo"),
    (error: unknown) =>
      error instanceof Error && "responseBytes" in error && error.responseBytes === 6,
  );
  assert.equal(calls, 1);
});

void test("pure observer hashes load in a clean dependency-free checkout without initializing the SDK", async (context) => {
  const root = await mkdtemp(path.join(tmpdir(), "observer-pure-import-"));
  context.after(() => rm(root, { recursive: true, force: true }));
  // Independent closed fixture: the network factory and npm packages are absent.
  for (const file of [
    "upstream-observer.mts",
    "github-operation.mts",
    "json-values.mts",
    "runtime-values.mts",
    "release-text.mts",
  ])
    await copyFile(new URL(file, import.meta.url), path.join(root, file));
  const result = execFileSync(
    process.execPath,
    [
      "--input-type=module",
      "-e",
      'import { observationHash } from "./upstream-observer.mts"; process.stdout.write(observationHash({proof:true}));',
    ],
    { cwd: root, encoding: "utf8", timeout: 20000, maxBuffer: 16384 },
  );
  assert.equal(result, "b582d69203da8050e06ea8c50746b42435449c8af7eefe2025b2bb6eeacaa1d1");
});

void test("push runs observe only to fill schedule gaps and use a reduced request ceiling (#4779)", async () => {
  const { admitObservation, pushCooldownMs } = await import("./observer-push-admission.mts");
  const {
    hostedLauncherModRequestLimit,
    hostedRequestCeiling,
    hostedRequestLimit,
    pushRequestLimit,
  } = await import("./observe-catalog-upstreams.mts");
  assert.equal(hostedRequestCeiling("schedule"), hostedRequestLimit);
  assert.equal(hostedRequestCeiling("workflow_dispatch"), hostedRequestLimit);
  assert.equal(hostedRequestCeiling("push"), pushRequestLimit);
  assert.ok(pushRequestLimit * 2 <= hostedRequestLimit);
  assert.equal(hostedLauncherModRequestLimit(hostedRequestCeiling("schedule")), 180);
  assert.equal(hostedLauncherModRequestLimit(hostedRequestCeiling("push")), 90);
  assert.equal(hostedLauncherModRequestLimit(256), 25);
  assert.equal(hostedLauncherModRequestLimit(9), 0);

  const now = Date.parse("2026-11-10T03:00:00Z");
  const run = (id: number, event: string, minutesAgo: number, extra: object = {}) => ({
    id,
    event,
    head_branch: "main",
    status: "completed",
    conclusion: "success",
    created_at: new Date(now - minutesAgo * 60000).toISOString(),
    ...extra,
  });
  const fixture = (
    runsByEvent: Record<string, ReturnType<typeof run>[]>,
    observed: Record<number, string>,
    overrides: { pushTotal?: number; jobTotal?: number; jobs?: object[] } = {},
  ) => {
    const routes: string[] = [];
    return {
      routes,
      read: async (route: string) => {
        routes.push(route);
        const params = new URLSearchParams(route.split("?")[1]);
        const event = params.get("event");
        if (event) {
          const created = params.get("created");
          assert.equal(created, ">=2026-11-10T02:05:00Z");
          const cutoff = Date.parse(created.slice(2));
          const matching = (runsByEvent[event] ?? []).filter(
            (item) => Date.parse(item.created_at) >= cutoff,
          );
          return {
            total_count: (event === "push" ? overrides.pushTotal : undefined) ?? matching.length,
            workflow_runs: matching.slice(0, Number(params.get("per_page"))),
          };
        }
        const id = Number(route.match(/runs\/(\d+)\/jobs/u)?.[1]);
        const jobs = overrides.jobs ?? [
          { name: "admit", conclusion: "success" },
          {
            name: "observe",
            run_id: id,
            status: "completed",
            conclusion: observed[id] ?? "skipped",
          },
        ];
        return {
          total_count: overrides.jobTotal ?? jobs.length,
          jobs,
        };
      },
    };
  };
  const admit = (event: string, f: ReturnType<typeof fixture>) =>
    admitObservation({ event, currentRun: 1, now, read: f.read });

  // Schedules and manual runs are never gated and make no reads.
  for (const event of ["schedule", "workflow_dispatch"]) {
    const f = fixture({}, {});
    assert.deepEqual(await admit(event, f), { observe: true, reason: "not-push" });
    assert.equal(f.routes.length, 0);
  }
  // No recent observation admits the push run.
  assert.equal((await admit("push", fixture({}, {}))).observe, true);
  // A schedule that observed within the cooldown declines it.
  assert.equal(
    (await admit("push", fixture({ schedule: [run(10, "schedule", 20)] }, { 10: "success" })))
      .observe,
    false,
  );
  // A failed observation still counts; a gated push run that skipped observing does not.
  assert.equal(
    (await admit("push", fixture({ push: [run(11, "push", 10)] }, { 11: "failure" }))).observe,
    false,
  );
  assert.equal((await admit("push", fixture({ push: [run(12, "push", 10)] }, {}))).observe, true);
  // Older, cancelled or current runs are ignored.
  const minutes = pushCooldownMs / 60000 + 5;
  assert.equal(
    (
      await admit(
        "push",
        fixture(
          {
            schedule: [
              run(13, "schedule", minutes),
              run(14, "schedule", 5, { conclusion: "cancelled" }),
            ],
            push: [run(1, "push", 0, { status: "in_progress" })],
          },
          { 13: "success", 14: "success" },
        ),
      )
    ).observe,
    true,
  );
  // An active observer run declines it without reading jobs.
  const active = fixture({ schedule: [run(15, "schedule", 3, { status: "in_progress" })] }, {});
  assert.equal((await admit("push", active)).observe, false);
  assert.ok(active.routes.every((route) => !route.includes("/jobs")));
  // Busy main branches can still be completely read. Inspect the older
  // in-window run even after the original ten-row window would have ended.
  const crowded = Array.from({ length: 16 }, (_, i) => run(30 + i, "push", 2 + i * 3));
  const full = fixture({ push: crowded }, {});
  assert.deepEqual(await admit("push", full), { observe: true, reason: "no-recent-observation" });
  assert.equal(full.routes.filter((route) => route.includes("/jobs")).length, 16);
  assert.deepEqual(await admit("push", fixture({ push: crowded }, { 45: "success" })), {
    observe: false,
    reason: "run 45 observed recently",
  });
  const capped = Array.from({ length: 31 }, (_, i) => run(100 + i, "push", 1 + i));
  await assert.rejects(
    admit("push", fixture({ push: capped }, {})),
    /cooldown history is incomplete/u,
  );
  await assert.rejects(
    admit("push", fixture({ push: crowded }, {}, { pushTotal: 17 })),
    /cooldown history is incomplete/u,
  );
  await assert.rejects(
    admit("push", fixture({ push: [run(22, "push", 19)] }, {}, { jobTotal: 3 })),
  );
  const job = { name: "observe", run_id: 22, status: "completed", conclusion: "skipped" };
  for (const jobs of [[], [job, job], [{ ...job, run_id: 99 }], [{ ...job, conclusion: null }]]) {
    await assert.rejects(
      admit("push", fixture({ push: [run(22, "push", 19)] }, {}, { jobs })),
      /observer job is not conclusively accounted for/u,
    );
  }
  await assert.rejects(
    admit("push", fixture({ push: [run(23, "push", 1), run(23, "push", 1)] }, {})),
  );
  await assert.rejects(
    admit("push", fixture({ push: [run(24, "push", 1)], schedule: [run(24, "schedule", 1)] }, {})),
  );
  const combined = fixture(
    {
      push: crowded,
      schedule: crowded.map((_, i) => run(200 + i, "schedule", 2 + i * 3)),
    },
    {},
  );
  assert.deepEqual(await admit("push", combined), {
    observe: false,
    reason: "combined cooldown history exceeds the job read limit",
  });
  assert.equal(combined.routes.length, 2);
  // Inconsistent records refuse rather than admit.
  await assert.rejects(admit("push", fixture({ push: [run(16, "schedule", 1)] }, {})));
  await assert.rejects(
    admit("push", fixture({ schedule: [run(17, "schedule", 1, { head_branch: "feature" })] }, {})),
  );
});

void test("original recognition binds the selected release and exact source blob", async () => {
  const raw = Buffer.from(JSON.stringify([{ name: "Fixture ROM", sha1: "a".repeat(40) }]));
  const contents = {
    type: "file",
    path: "docs/supportedHashes.json",
    encoding: "base64",
    size: raw.length,
    content: raw.toString("base64"),
    sha: createHash("sha1").update(`blob ${raw.length}\0`).update(raw).digest("hex"),
  };
  const platform = "windows-x86-64";
  const sha256 = "b".repeat(64);
  const current = {
    platform,
    channel: "stable",
    channel_candidate: { id: 31, tag: "1.2.3" },
    latest_eligible: { release_id: 31, release: { version: "1.2.3", asset: { sha256 } } },
  };
  const target = selectOriginalSourceTarget({ projections: [current] }, "sample/runtime", 12);
  assert.ok(target);
  const ref = { ref: "refs/tags/1.2.3", object: { type: "commit", sha: "c".repeat(40) } };
  const paths: string[] = [];
  const observed = await observeOriginalSource(target, async (endpoint) => {
    paths.push(endpoint);
    if (endpoint === "/repos/sample/runtime") return { id: 12, full_name: "sample/runtime" };
    return endpoint.includes("/contents/") ? contents : ref;
  });
  assert.deepEqual(paths, [
    "/repos/sample/runtime/git/ref/tags/1.2.3",
    `/repos/sample/runtime/contents/docs/supportedHashes.json?ref=${ref.object.sha}`,
    "/repos/sample/runtime/git/ref/tags/1.2.3",
    "/repos/sample/runtime",
  ]);
  assert.equal(observed.source_commit, ref.object.sha);
  assert.equal(observed.coverage, "recognition-only");
  assert.deepEqual(observed.artifacts, [{ platform, sha256 }]);
  assert.equal(observed.source_blob_sha1, contents.sha);
  assert.equal(observed.source_sha256, createHash("sha256").update(raw).digest("hex"));
  assert.equal(observed.variants[0]?.sha1, "a".repeat(40));
  assert.throws(
    () => parseSupportedOriginalHashes({ ...contents, sha: "d".repeat(40) }),
    /Git object/,
  );
  assert.equal(
    selectOriginalSourceTarget(
      {
        projections: [
          { ...current, latest_eligible: { ...current.latest_eligible, release_id: 30 } },
        ],
      },
      "sample/runtime",
      12,
    ),
    undefined,
  );
  const previous = {
    state: "observed",
    last_complete: {
      binding: observationHash(target),
      observed_at: "2026-11-20T00:00:00Z",
      fact: observed,
    },
  };
  assert.deepEqual(readOriginalSourceProgress(previous, target), previous);
  assert.equal(
    readOriginalSourceProgress(
      {
        ...previous,
        last_complete: {
          ...previous.last_complete,
          fact: { ...observed, release_id: 30 },
        },
      },
      target,
    ),
    undefined,
  );
  const replies = [ref, contents, { ...ref, object: { ...ref.object, sha: "d".repeat(40) } }];
  await assert.rejects(
    observeOriginalSource(target, async () => replies.shift()),
    /tag changed/,
  );
});

void test("original recognition and provider reads share a bounded retry clock", () => {
  const now = Date.parse("2026-11-20T00:00:00Z");
  const secondary = new GitHubApiError("rate_limited", "fixture throttle", {
    status: 429,
    retryAfter: "300",
  });
  assert.equal(observerGitHubRateLimit(secondary, now).retryAt, "2026-11-20T00:05:00.000Z");
  const unspecified = new GitHubApiError("rate_limited", "fixture quota", { status: 429 });
  assert.equal(observerGitHubRateLimit(unspecified, now).retryAt, "2026-11-20T00:01:00.000Z");
});

function n64RuntimeFixtureBlob(path: string, text: string) {
  const raw = Buffer.from(text);
  return {
    path,
    type: "file",
    encoding: "base64",
    content: raw.toString("base64"),
    size: raw.length,
    sha: createHash("sha1").update(`blob ${raw.length}\0`).update(raw).digest("hex"),
  };
}

void test("N64 release source checks the alternate layout only after an exact 404", async () => {
  const target = {
    repository: "fixture/new-game",
    repository_id: 72,
    release_id: 418,
    release_tag: "release-1",
    artifacts: [{ platform: "windows-x86-64", sha256: "d".repeat(64) }],
  };
  const sha = "a".repeat(40);
  const contents = "/repos/fixture/new-game/contents/";
  const preferred = `${contents}src/main/main.cpp?ref=${sha}`;
  const alternate = `${contents}src/main.cpp?ref=${sha}`;
  const paths: string[] = [];
  const game = `std::vector<recomp::GameEntry> supported_games = {
    { .game_id = u8"fixture.original", .rom_hash = 0x1234567812345678ULL,
      .mod_game_id = "fixture-native" }
  };`;
  let preferredResult: unknown = new GitHubApiError("operation_failed", "file absent", {
    status: 404,
  });
  let alternation = n64RuntimeFixtureBlob("src/main.cpp", game);
  const read = async (endpoint: string) => {
    if (endpoint.startsWith(contents)) {
      paths.push(endpoint);
      if (endpoint === preferred) {
        if (preferredResult instanceof Error) throw preferredResult;
        return preferredResult;
      }
      assert.equal(endpoint, alternate);
      return alternation;
    }
    if (endpoint === "/repos/fixture/new-game")
      return { id: target.repository_id, full_name: target.repository };
    assert.equal(endpoint, "/repos/fixture/new-game/git/ref/tags/release-1");
    return { ref: "refs/tags/release-1", object: { type: "commit", sha } };
  };
  const observed = await observeOriginalSource(target, read, "n64-recomp");
  assert.deepEqual(paths, [preferred, alternate]);
  assert.equal(observed.source_path, "src/main.cpp");
  assert.equal(observed.source_blob_sha1, alternation.sha);
  assert.ok("games" in observed);
  assert.equal(observed.games[0]?.mod_game_id, "fixture-native");
  const progress = {
    state: "observed",
    last_complete: {
      binding: observationHash(target),
      observed_at: "2026-11-20T00:00:00Z",
      fact: observed,
    },
  };
  assert.deepEqual(readOriginalSourceProgress(progress, target, "n64-recomp"), progress);
  assert.equal(
    readOriginalSourceProgress(
      {
        ...progress,
        last_complete: {
          ...progress.last_complete,
          fact: { ...observed, source_path: "elsewhere/main.cpp" },
        },
      },
      target,
      "n64-recomp",
    ),
    undefined,
  );

  alternation = { ...alternation, path: "unexpected/main.cpp" };
  await assert.rejects(
    observeOriginalSource(target, read, "n64-recomp"),
    /metadata is incomplete/u,
  );
  for (const failure of [
    new GitHubApiError("operation_failed", "access denied", { status: 403 }),
    new GitHubApiError("response_limit", "response exceeded its allowance", { status: 404 }),
    new GitHubApiError("cancelled", "request cancelled", { status: 404 }),
    n64RuntimeFixtureBlob("src/main/main.cpp", "int main() { return 0; }"),
  ]) {
    paths.length = 0;
    preferredResult = failure;
    await assert.rejects(observeOriginalSource(target, read, "n64-recomp"));
    assert.deepEqual(paths, [preferred]);
  }
  preferredResult = n64RuntimeFixtureBlob("src/main/main.cpp", game);
  paths.length = 0;
  assert.equal(
    (await observeOriginalSource(target, read, "n64-recomp")).source_path,
    "src/main/main.cpp",
  );
  assert.deepEqual(paths, [preferred]);
});

void test("N64 runtime reads bind the pinned canonical gitlink and checked blob", async () => {
  const target = {
    repository: "fixture/one",
    repository_id: 72,
    release_id: 418,
    release_tag: "release-1",
    artifacts: [{ platform: "windows-x86-64", sha256: "d".repeat(64) }],
  };
  const tag = "a".repeat(40);
  const revision = "b".repeat(40);
  const compilerPath = "src/main/main.cpp";
  const game = n64RuntimeFixtureBlob(
    compilerPath,
    `
    std::vector<recomp::GameEntry> supported_games = {
      { .game_id = u8"fixture", .rom_hash = 0xfedcba9876543210ULL }
    };`,
  );
  const fact = await observeOriginalSource(
    target,
    async (endpoint) => {
      if (endpoint === "/repos/fixture/one") return { id: 72, full_name: "fixture/one" };
      if (endpoint === `/repos/fixture/one/contents/${compilerPath}?ref=${tag}`) return game;
      assert.equal(endpoint, "/repos/fixture/one/git/ref/tags/release-1");
      return { ref: "refs/tags/release-1", object: { type: "commit", sha: tag } };
    },
    "n64-recomp",
  );
  assert.equal(fact.parser, "n64-recomp-game-entry-v1");
  const requests: string[] = [];
  const source = n64RuntimeFixtureBlob(n64RuntimeInputPath, "int unrelated() { return 0; }");
  const link = {
    path: n64RuntimeLinkPath,
    type: "submodule",
    sha: revision,
    git_url: `https://api.github.com/repos/${n64RuntimeRepository}/git/trees/${revision}`,
    submodule_git_url: `https://github.com/${n64RuntimeRepository}.git`,
  };
  let returnedLink = link;
  let returnedRepoId = n64RuntimeRepositoryId;
  let returnedSource = source;
  const read = async (endpoint: string) => {
    requests.push(endpoint);
    if (endpoint === `/repos/fixture/one/contents/${n64RuntimeLinkPath}?ref=${tag}`)
      return returnedLink;
    if (endpoint === `/repos/${n64RuntimeRepository}`)
      return { id: returnedRepoId, full_name: n64RuntimeRepository };
    assert.equal(
      endpoint,
      `/repos/${n64RuntimeRepository}/contents/${n64RuntimeInputPath}?ref=${revision}`,
    );
    return returnedSource;
  };
  const cache = n64RuntimeSourceCache();
  const runtime = await observeN64RuntimeSource(fact, read, cache);
  assert.ok(runtime.state === "observed");
  assert.equal(runtime.source.revision, revision);
  assert.equal(runtime.source.blob_sha1, source.sha);
  assert.equal(runtime.source.matched_input_blocks, null);
  assert.equal(requests.length, 3);
  assert.deepEqual(await observeN64RuntimeSource(fact, read, cache), runtime);
  assert.equal(requests.length, 3);
  assert.deepEqual(readN64RuntimeSourceObservation(runtime), runtime);
  const recognizedSource = {
    ...runtime.source,
    // The exact code-block fingerprint from the independently checked upstream.
    input_blocks_sha256: "0c7cf4bad35b597ac6fd332cb9110907bf28ab182ab4e526bec3e641f0e21dbc",
    matched_input_blocks: "n64modernruntime-padded-xxh3-call-sites-v1",
  };
  const recognized = { state: "observed", source: recognizedSource };
  assert.deepEqual(readN64RuntimeSourceObservation(recognized), recognized);
  const dependencyFixture = {
    ...recognizedSource,
    hash_source: {
      state: "observed",
      repository: n64RuntimeHashRepository,
      repository_id: n64RuntimeHashRepositoryId,
      revision: "1".repeat(40),
      headers: ["xxh3.h", "xxhash.h"].map((source_path) => ({
        source_path,
        source_blob_sha1: "2".repeat(40),
        source_sha256: "3".repeat(64),
      })),
    },
  };
  assert.deepEqual(readN64RuntimeSourceObservation({ ...recognized, source: dependencyFixture }), {
    ...recognized,
    source: dependencyFixture,
  });
  assert.deepEqual(
    readN64RuntimeSourceObservation({
      ...recognized,
      source: {
        ...dependencyFixture,
        hash_source: { ...dependencyFixture.hash_source, headers: [] },
      },
    }),
    recognized,
  );
  assert.equal(
    readN64RuntimeSourceObservation({
      ...recognized,
      source: { ...recognizedSource, repository_id: n64RuntimeRepositoryId + 1 },
    }),
    undefined,
  );
  assert.equal(
    readN64RuntimeSourceObservation({
      ...runtime,
      source: {
        ...runtime.source,
        matched_input_blocks: "n64modernruntime-padded-xxh3-call-sites-v1",
      },
    }),
    undefined,
  );
  const progress = {
    state: "observed",
    last_complete: {
      binding: orderedJsonSha256(target),
      observed_at: "2026-11-20T00:00:00.000Z",
      fact: { ...fact, runtime_source: runtime },
    },
  };
  assert.deepEqual(readOriginalSourceProgress(progress, target, "n64-recomp"), progress);
  const differentCommit = "9".repeat(40);
  assert.equal(
    readOriginalSourceProgress(
      {
        ...progress,
        last_complete: {
          ...progress.last_complete,
          fact: { ...progress.last_complete.fact, source_commit: differentCommit },
        },
      },
      target,
      "n64-recomp",
    ),
    undefined,
  );
  const annotatedTag = "8".repeat(40);
  const annotated = { ...fact, source_tag_type: "tag", source_tag_sha1: annotatedTag } as const;
  const readAnnotated = async (endpoint: string) => {
    if (endpoint === `/repos/fixture/one/git/tags/${annotatedTag}`)
      return { sha: annotatedTag, object: { type: "commit", sha: tag } };
    assert.equal(endpoint, "/repos/fixture/one/git/ref/tags/release-1");
    return { ref: "refs/tags/release-1", object: { type: "tag", sha: annotatedTag } };
  };
  assert.equal(await revalidateOriginalSource(annotated, readAnnotated), true);
  assert.equal(
    await revalidateOriginalSource({ ...annotated, source_commit: differentCommit }, readAnnotated),
    false,
  );

  const retryCache = n64RuntimeSourceCache();
  assert.deepEqual(
    await observeN64RuntimeSource(
      fact,
      async () => ({ path: n64RuntimeLinkPath, type: "submodule" }),
      retryCache,
    ),
    { state: "unavailable" },
  );
  returnedLink = { ...link, type: "file" };
  assert.deepEqual(await observeN64RuntimeSource(fact, read, retryCache), runtime);
  returnedLink = link;

  returnedSource = { ...source, sha: "e".repeat(40) };
  await assert.rejects(observeN64RuntimeSource(fact, read, n64RuntimeSourceCache()), /Git object/);
  returnedRepoId++;
  await assert.rejects(
    observeN64RuntimeSource(fact, read, n64RuntimeSourceCache()),
    /repository identity/,
  );
  returnedLink = { ...link, submodule_git_url: "https://github.com/fixture/fork" };
  assert.deepEqual(await observeN64RuntimeSource(fact, read, n64RuntimeSourceCache()), {
    state: "unsupported-gitlink",
  });
});

void test("N64 runtime hash-source observer verifies canonical headers before retaining a dependency", async () => {
  const runtime = "a".repeat(40);
  const dependency = "b".repeat(40);
  const link = {
    path: n64RuntimeHashLinkPath,
    type: "submodule",
    sha: dependency,
    git_url:
      "https://api.github.com/repos/" + n64RuntimeHashRepository + "/git/trees/" + dependency,
    submodule_git_url: "https://github.com/" + n64RuntimeHashRepository + ".git",
  };
  const wrapper = n64RuntimeFixtureBlob("xxh3.h", "inline header");
  const implementation = n64RuntimeFixtureBlob("xxhash.h", "/".repeat(300 * 1024));
  let returnedImplementation = { ...implementation, sha: "e".repeat(40) };
  let returnedLink = link;
  const requests: string[] = [];
  const read = async (endpoint: string) => {
    requests.push(endpoint);
    if (endpoint.startsWith("/repos/" + n64RuntimeRepository + "/contents/")) {
      assert.match(endpoint, /\/thirdparty\/xxHash\?ref=[a-f0-9]{40}$/u);
      return returnedLink;
    }
    const hashRepo = "/repos/" + n64RuntimeHashRepository;
    if (endpoint === hashRepo) {
      return { id: n64RuntimeHashRepositoryId, full_name: n64RuntimeHashRepository };
    }
    if (endpoint === hashRepo + "/contents/xxh3.h?ref=" + dependency) return wrapper;
    assert.equal(endpoint, hashRepo + "/contents/xxhash.h?ref=" + dependency);
    return returnedImplementation;
  };
  const cache = n64RuntimeSourceCache();
  await assert.rejects(observeN64RuntimeHashSource(runtime, read, cache), /Git object/);
  returnedImplementation = implementation;
  const source = await observeN64RuntimeHashSource(runtime, read, cache);
  assert.ok(source.state === "observed");
  assert.equal(source.revision, dependency);
  assert.deepEqual(
    source.headers.map((header) => header.source_blob_sha1),
    [wrapper.sha, implementation.sha],
  );
  assert.equal(requests.length, 6);
  assert.deepEqual(await observeN64RuntimeHashSource("c".repeat(40), read, cache), source);
  assert.equal(requests.length, 7);
  returnedLink = { ...link, submodule_git_url: "https://github.com/fixture/alternate" };
  assert.deepEqual(await observeN64RuntimeHashSource("d".repeat(40), read, cache), {
    state: "unsupported-gitlink",
  });
  assert.equal(requests.length, 8);
  returnedLink = { ...link, git_url: "" };
  assert.deepEqual(await observeN64RuntimeHashSource("e".repeat(40), read, cache), {
    state: "unavailable",
  });
  returnedLink = link;
  assert.deepEqual(await observeN64RuntimeHashSource("e".repeat(40), read, cache), source);
  assert.equal(requests.length, 10);
});

function upstreamBuildFixture() {
  const source = "c".repeat(40);
  const windows = "a".repeat(64);
  const mac = "b".repeat(64);
  const target = {
    repository: "fixture/release",
    repository_id: 42,
    source_commit: source,
    artifacts: [{ sha256: windows }, { sha256: mac }, { sha256: mac }],
  };
  const run = {
    id: 301,
    repository: { id: target.repository_id },
    head_repository: { id: target.repository_id },
    head_sha: source,
    event: "push",
    status: "completed",
    conclusion: "success",
    run_attempt: 1,
    workflow_id: 204,
    path: ".github/workflows/release.yml",
    run_started_at: "2026-11-20T12:00:00Z",
    updated_at: "2026-11-20T12:03:00Z",
  };
  const output = (id: number, digest: string) => ({
    id,
    digest: "sha256:" + digest,
    expired: false,
    size_in_bytes: 1000,
    created_at: "2026-11-20T12:01:00Z",
    workflow_run: {
      id: run.id,
      repository_id: target.repository_id,
      head_repository_id: target.repository_id,
      head_sha: source,
    },
  });
  return {
    target,
    run,
    output,
    windows,
    mac,
    now: "2026-11-20T15:00:00Z",
    runEndpoint: "/repos/fixture/release/actions/runs/301",
  };
}

void test("upstream build observation resumes artifact pages and retains positives across failed reads", async () => {
  const { target, run, output, windows, mac, now, runEndpoint } = upstreamBuildFixture();
  const calls: string[] = [];
  let unavailable = false;
  const read = async (endpoint: string) => {
    calls.push(endpoint);
    assert.ok(isUpstreamBuildMetadataUrl(new URL("https://api.github.com" + endpoint)));
    if (endpoint === runEndpoint) return run;
    if (endpoint.includes("head_sha=")) return { total_count: 1, workflow_runs: [run] };
    if (endpoint.endsWith("&page=1"))
      return {
        total_count: 101,
        artifacts: [output(1, windows), ...Array.from({ length: 99 }, (_, n) => ({ id: n + 2 }))],
      };
    assert.ok(endpoint.endsWith("&page=2"));
    if (unavailable) throw new Error("fixture provider deferred");
    return { total_count: 101, artifacts: [output(101, mac)] };
  };
  const first = await advanceUpstreamArtifactBuildObservation(target, undefined, read, now);
  assert.deepEqual(
    first.matches.map((match) => match.sha256),
    [windows],
  );
  assert.deepEqual(first.search, { run_page: 1, run_id: run.id, artifact_page: 2 });
  assert.deepEqual(readUpstreamBuildObservation(first, target), first);
  unavailable = true;
  await assert.rejects(
    advanceUpstreamArtifactBuildObservation(target, first, read, now),
    /fixture provider deferred/,
  );
  assert.equal(first.matches.length, 1);
  unavailable = false;
  const second = await advanceUpstreamArtifactBuildObservation(target, first, read, now);
  assert.deepEqual(
    second.matches.map((match) => [match.sha256, match.artifact_id]),
    [
      [windows, 1],
      [mac, 101],
    ],
  );
  assert.equal(second.search, null, "two exact digests cover all three selected entries");
  assert.deepEqual(readUpstreamBuildObservation(second, target), second);
  assert.equal(
    readUpstreamBuildObservation(second, { ...target, source_commit: "f".repeat(40) }),
    undefined,
  );
  assert.equal(
    readUpstreamBuildObservation({ ...second, matches: first.matches }, target),
    undefined,
  );
  assert.equal(calls.length, 8);
  assert.deepEqual(
    await advanceUpstreamArtifactBuildObservation(target, second, read, now),
    second,
  );
  assert.equal(calls.length, 8);
});

void test("upstream build observation holds fork outputs, stale runs and short inventory pages", async () => {
  const { target, run, output, windows, now, runEndpoint } = upstreamBuildFixture();
  let mode: "fork" | "wrong-output" | "rerun" | "short-page" = "fork";
  const read = async (endpoint: string) => {
    if (endpoint === runEndpoint) return { ...run, run_attempt: 2 };
    if (endpoint.includes("head_sha=")) {
      const rows = [
        { ...run, head_repository: { id: mode === "fork" ? 55 : target.repository_id } },
      ];
      return { total_count: mode === "short-page" ? 2 : 1, workflow_runs: rows };
    }
    const artifact = output(1, windows);
    return {
      total_count: 1,
      artifacts: [
        mode === "wrong-output"
          ? { ...artifact, workflow_run: { ...artifact.workflow_run, id: 300 } }
          : artifact,
      ],
    };
  };
  const fork = await advanceUpstreamArtifactBuildObservation(target, undefined, read, now);
  assert.deepEqual(fork.matches, []);
  assert.notEqual(fork.search, null);
  mode = "wrong-output";
  const wrong = await advanceUpstreamArtifactBuildObservation(target, fork, read, now);
  assert.deepEqual(wrong.matches, []);
  mode = "rerun";
  await assert.rejects(
    advanceUpstreamArtifactBuildObservation(target, wrong, read, now),
    /workflow identity changed/,
  );
  mode = "short-page";
  await assert.rejects(
    advanceUpstreamArtifactBuildObservation(target, wrong, read, now),
    /inventory page is incomplete/,
  );
  assert.equal(
    isUpstreamBuildMetadataUrl(
      new URL("https://api.github.com/repos/fixture/release/actions/runs/301/logs"),
    ),
    false,
  );
});

void test("N64 compile evidence requires ordered runtime object, library and unambiguous executable link", () => {
  const object =
    "[110/501] Building CXX object lib\\N64ModernRuntime\\librecomp\\CMakeFiles\\librecomp.dir\\src\\recomp.cpp.obj";
  const library =
    "[200/501] Linking CXX static library lib\\N64ModernRuntime\\librecomp\\librecomp.lib";
  const link = "[501/501] Linking CXX executable Fixture.exe";
  const log = (...lines: string[]) =>
    Buffer.from(lines.map((line) => "2026-11-20T12:02:00Z " + line).join("\r\n"));
  assert.equal(reportedN64ExecutableLink(log(object, library, link)), "Fixture.exe");
  assert.equal(
    reportedN64ExecutableLink(
      log(
        object.replaceAll("\\", "/").replace(".obj", ".o"),
        library.replaceAll("\\", "/").replace("librecomp.lib", "liblibrecomp.a"),
        "[501/501] Linking CXX executable Fixture.app/Contents/MacOS/Fixture; Performing post-build steps for macOS bundle",
      ),
    ),
    "Fixture",
  );
  assert.equal(reportedN64ExecutableLink(log(library, object, link)), undefined);
  assert.equal(
    reportedN64ExecutableLink(log(object.replace("N64ModernRuntime", "other"), library, link)),
    undefined,
  );
  assert.equal(
    reportedN64ExecutableLink(
      log(object, library, link, "[502/502] Linking CXX executable Other.exe"),
    ),
    undefined,
  );
});

void test("N64 job evidence joins successful checkout and upload steps without persisting their logs", async () => {
  const { target, run, windows, mac } = upstreamBuildFixture();
  const created = "2026-11-20T12:02:00Z";
  const output = {
    sha256: mac,
    artifact_id: 9,
    artifact_created_at: created,
    size: 125,
    run_id: run.id,
    run_attempt: 1 as const,
    workflow_id: run.workflow_id,
    workflow_path: run.path,
    observed_at: "2026-11-20T15:00:00Z",
  };
  const { artifact_created_at: _createdAt, ...legacyOutput } = output;
  const observed = {
    ...target,
    outputs: [{ ...legacyOutput, sha256: windows, artifact_id: 8 }, output],
    runtime_revision: "a".repeat(40),
    hash_revision: "b".repeat(40),
  };
  const encodeLog = (...lines: string[]) =>
    Buffer.from("\uFEFF" + lines.map((line) => created + " " + line).join("\r\n"));
  const checkout = encodeLog(
    "##[group]Run actions/checkout@v4",
    "Syncing repository: " + target.repository,
    "Submodule path 'lib/N64ModernRuntime': checked out '" + observed.runtime_revision + "'",
    "Submodule path 'lib/N64ModernRuntime/thirdparty/xxHash': checked out '" +
      observed.hash_revision +
      "'",
    target.source_commit,
  );
  const finalized = "Artifact Build.zip successfully finalized. Artifact ID 9";
  const uploaded =
    "Artifact Build has been successfully uploaded! Final size is 125 bytes. Artifact ID is 9";
  const upload = encodeLog(
    "##[group]Run actions/upload-artifact@v4",
    "SHA256 digest of uploaded artifact zip is " + mac,
    finalized,
    uploaded,
  );
  assert.ok(matchesN64BuildUpload(upload, output));
  assert.equal(matchesN64BuildUpload(upload, { ...output, size: 124 }), false);
  assert.equal(
    matchesN64BuildUpload(
      encodeLog(
        "##[group]Run echo",
        "SHA256 digest of uploaded artifact zip is " + mac,
        finalized,
        uploaded,
      ),
      output,
    ),
    false,
  );
  assert.ok(matchesN64BuildCheckout(checkout, observed));
  assert.equal(
    matchesN64BuildCheckout(checkout, { ...observed, hash_revision: "d".repeat(40) }),
    false,
  );

  let expire = true;
  const calls: [number, number][] = [];
  const job = {
    id: 45,
    run_id: run.id,
    run_attempt: 1,
    head_sha: run.head_sha,
    status: "completed",
    conclusion: "success",
    steps: [
      { number: 2, name: "Checkout", status: "completed", conclusion: "success" },
      {
        number: 12,
        name: "Archive game",
        status: "completed",
        conclusion: "success",
        started_at: "2026-11-20T12:01:50Z",
        completed_at: created,
      },
    ],
  };
  const read = async (endpoint: string) => {
    assert.ok(isUpstreamBuildMetadataUrl(new URL("https://api.github.com" + endpoint)));
    if (endpoint.endsWith("/artifacts/8"))
      throw new GitHubApiError("request_failed", "expired fixture", { status: 410 });
    return { total_count: 2, jobs: [{ ...job, id: 44, run_attempt: 2 }, job] };
  };
  const readLog = async (id: number, number: number) => {
    calls.push([id, number]);
    if (expire) throw new GitHubApiError("request_failed", "expired fixture", { status: 404 });
    return number === 2 ? checkout : upload;
  };
  const noArtifact = await advanceN64BuildJobObservation(observed, undefined, read, readLog);
  assert.equal(noArtifact.last_artifact, 8);
  assert.deepEqual(calls, []);
  const expiredLog = await advanceN64BuildJobObservation(observed, noArtifact, read, readLog);
  assert.equal(expiredLog.last_artifact, 9);
  assert.deepEqual(expiredLog.matches, []);
  expire = false;
  const visited = await advanceN64BuildJobObservation(observed, expiredLog, read, readLog);
  const kept = await advanceN64BuildJobObservation(observed, visited, read, readLog);
  assert.deepEqual(calls, [
    [45, 12],
    [45, 12],
    [45, 2],
  ]);
  assert.equal(kept.matches[0]?.artifact_id, 9);
  assert.equal(
    kept.matches[0]?.checkout_log_sha256,
    createHash("sha256").update(checkout).digest("hex"),
  );
  assert.deepEqual(readN64BuildJobObservation(kept, observed), kept);
  assert.equal(
    readN64BuildJobObservation(kept, { ...observed, runtime_revision: "f".repeat(40) }),
    undefined,
  );
  assert.ok(!JSON.stringify(kept).includes("successfully finalized"));
  assert.equal(matchesN64BuildUpload(new Uint8Array([0xff]), output), false);

  const twoOutputsAtTheSameClock = {
    ...observed,
    outputs: [{ ...output, sha256: windows, artifact_id: 8 }, output],
  };
  const rateLimited = new GitHubApiError("rate_limited", "fixture deferral", { status: 403 });
  await assert.rejects(
    advanceN64BuildJobObservation(twoOutputsAtTheSameClock, undefined, read, async () => {
      throw rateLimited;
    }),
    (error) => error === rateLimited,
  );
  const oversized = await advanceN64BuildJobObservation(
    twoOutputsAtTheSameClock,
    undefined,
    read,
    async () => {
      throw new GitHubApiError("response_limit", "fixture oversize");
    },
  );
  assert.deepEqual(oversized.matches, []);
  assert.equal(oversized.last_artifact, 8);
  const subsequent = await advanceN64BuildJobObservation(
    twoOutputsAtTheSameClock,
    oversized,
    read,
    readLog,
  );
  assert.equal(subsequent.matches[0]?.artifact_id, 9);
  for (const unavailable of [
    new GitHubApiError("invalid_response", "fixture invalid metadata"),
    new GitHubApiError("request_failed", "fixture unexpected delivery status", { status: 302 }),
  ]) {
    const rotated = await advanceN64BuildJobObservation(
      twoOutputsAtTheSameClock,
      undefined,
      unavailable.code === "invalid_response"
        ? async () => {
            throw unavailable;
          }
        : read,
      async () => {
        throw unavailable;
      },
    );
    assert.equal(rotated.last_artifact, 8);
    assert.deepEqual(rotated.matches, []);
    const found = await advanceN64BuildJobObservation(
      twoOutputsAtTheSameClock,
      rotated,
      read,
      readLog,
    );
    assert.equal(found.matches[0]?.artifact_id, 9);
  }
});

void test("provider outcomes map to stated partial, unavailable or failed coverage", async () => {
  const { statedSourceCoverage, validStatedSourceCoverage, continuationCursor } =
    await import("./catalog-observer-continuation.mts");
  const { providerStatusFailure, partialObservationFailure } =
    await import("./upstream-observer.mts");
  const retryAt = "2026-11-22T12:00:00.000Z";
  const cases: [unknown, string | null, Record<string, unknown>][] = [
    // Only a truncated page retains progress; malformed, escaping or repeating
    // pagination under the same rule is an integrity failure.
    [
      partialObservationFailure("pagination", "nonterminal page is incomplete"),
      "collect:2",
      { kind: "partial", rule: "pagination", next_cursor: "collect:2" },
    ],
    [
      new ObservationFailure("pagination", "pagination link escaped its configured collection"),
      "collect:2",
      { kind: "failed", rule: "pagination" },
    ],
    [
      new ObservationFailure("pagination", "collection repeated an identity across pages"),
      "collect:2",
      { kind: "failed", rule: "pagination" },
    ],
    [
      partialObservationFailure("provider-pagination", "truncated"),
      "reads:1:validate:0",
      { kind: "partial", rule: "provider-pagination", next_cursor: "reads:1:validate:0" },
    ],
    [
      new ObservationFailure("provider-pagination", "GitLab page coverage or cursor is invalid"),
      "reads:1:validate:0",
      { kind: "failed", rule: "provider-pagination" },
    ],
    [
      new ObservationFailure("budget", "spent", retryAt),
      null,
      { kind: "partial", rule: "budget", next_cursor: null, retry_at: retryAt },
    ],
    [
      new ObservationFailure("rate-limit", "quota", retryAt),
      null,
      { kind: "unavailable", rule: "rate-limit", retry_at: retryAt },
    ],
    [
      new ObservationFailure("transport", "timeout"),
      null,
      { kind: "unavailable", rule: "transport" },
    ],
    [providerStatusFailure(502), null, { kind: "unavailable", rule: "provider-status" }],
    [providerStatusFailure(408), null, { kind: "unavailable", rule: "provider-status" }],
    [providerStatusFailure(404), null, { kind: "failed", rule: "provider-status" }],
    [
      new ObservationFailure("invalid-metadata", "bad json"),
      null,
      { kind: "failed", rule: "invalid-metadata" },
    ],
    [new TypeError("unexpected"), null, { kind: "failed", rule: "source-operation-failed" }],
    [
      new ObservationFailure("rate-limit", "bad clock", "not a time"),
      null,
      { kind: "unavailable", rule: "rate-limit" },
    ],
  ];
  for (const [error, cursor, expected] of cases) {
    const stated = statedSourceCoverage(error, cursor);
    assert.deepEqual(stated, expected);
    assert.ok(validStatedSourceCoverage(stated));
  }
  const core = new ObservationFailure("incomplete-coverage", "core");
  core.statedCoverage = "unavailable";
  assert.equal(statedSourceCoverage(core).kind, "unavailable");
  assert.equal(continuationCursor({ phase: "restart", pages: {}, validation_cursor: 0 }), null);
  assert.equal(continuationCursor({ phase: "collect", pages: { a: {}, b: {} } }), "collect:2");
  assert.equal(
    continuationCursor({ phase: "validate", pages: {}, validation_cursor: 3 }),
    "validate:3",
  );
});

void test("provider retry clocks are bounded to the retry horizon", async () => {
  const { boundedProviderRetryTime, boundedRetainedRetryClock, providerRetryHorizonMs } =
    await import("./upstream-observer.mts");
  const now = Date.parse(time);
  const horizon = now + providerRetryHorizonMs;
  const cases: [string | number | null, number | null][] = [
    ["120", now + 120_000],
    // An absurd delta cannot defer a source for centuries.
    ["9999999999", horizon],
    ["9".repeat(400), horizon],
    // A far-future HTTP-date is clamped; a past one means "now".
    ["Wed, 21 Oct 2405 07:28:00 GMT", horizon],
    [new Date(now - 3600_000).toUTCString(), now],
    [new Date(now + 600_000).toUTCString(), now + 600_000],
    // Garbage, negative and fractional values are ignored.
    ["soon", null],
    ["-5", null],
    ["1.5", null],
    ["", null],
    [null, null],
    [Number.NaN, null],
    [Number.POSITIVE_INFINITY, null],
    [now + 10 * providerRetryHorizonMs, horizon],
    [now - 1000, now],
  ];
  for (const [value, expected] of cases)
    assert.equal(boundedProviderRetryTime(now, value), expected, String(value).slice(0, 40));
  assert.equal(boundedRetainedRetryClock(now, null), null);
  const near = new Date(now + 60_000).toISOString();
  assert.equal(boundedRetainedRetryClock(now, near), near);
  assert.equal(
    boundedRetainedRetryClock(now, new Date(horizon).toISOString()),
    new Date(horizon).toISOString(),
  );
  // Beyond the horizon it predates the bound and is discarded, not re-deferred.
  assert.equal(boundedRetainedRetryClock(now, "2405-10-21T07:28:00.000Z"), null);
});

void test("an absurd GitHub Retry-After defers at most the retry horizon", async () => {
  const { providerRetryHorizonMs } = await import("./upstream-observer.mts");
  const now = Date.parse(time);
  for (const retryAfter of ["9999999999", "Wed, 21 Oct 2405 07:28:00 GMT"]) {
    const limited = await advanceObservation(config, null, {
      project,
      now: () => now,
      sleep: async () => {},
      fetch: fixture({
        intercept: () =>
          new Response("{}", { status: 429, headers: { "retry-after": retryAfter } }),
      }).fetch,
    });
    const exception = requiredFixture(limited.report.exception);
    assert.equal(exception.rule, "rate-limit");
    assert.equal(exception.retry_at, new Date(now + providerRetryHorizonMs).toISOString());
    // The bounded clock expires: the source is attempted after the horizon.
    const resumed = await advanceObservation(config, limited.checkpoint, {
      project,
      now: () => now + providerRetryHorizonMs + 1000,
      fetch: fixture().fetch,
    });
    assert.notEqual(resumed.report.transition, "deferred");
    // A checkpoint written with an unbounded clock before the horizon existed
    // is attempted rather than deferred again.
    const legacy = structuredClone(limited.checkpoint);
    requiredFixture(legacy.exception).retry_at = "2405-10-21T07:28:00.000Z";
    const legacyRead = await advanceObservation(config, legacy, {
      project,
      now: () => now + 1000,
      fetch: fixture().fetch,
    });
    assert.notEqual(legacyRead.report.transition, "deferred");
  }
});

void test("a rate-limited single-port observation states unavailable coverage with its retry time", async () => {
  const now = Date.parse(time);
  const good = await advanceObservation(config, null, {
    fetch: fixture().fetch,
    project,
    now: () => now,
  });
  const limited = await advanceObservation(config, good.checkpoint, {
    project,
    now: () => now + 7 * 3600_000,
    sleep: async () => {},
    fetch: fixture({
      intercept: () => new Response("{}", { status: 429, headers: { "retry-after": "900" } }),
    }).fetch,
  });
  const exception = requiredFixture(limited.report.exception);
  assert.equal(exception.rule, "rate-limit");
  assert.deepEqual(exception.coverage, {
    kind: "unavailable",
    rule: "rate-limit",
    retry_at: new Date(now + 7 * 3600_000 + 900_000).toISOString(),
  });
  assert.equal(exception.retry_at, exception.coverage?.retry_at);
  assert.deepEqual(limited.checkpoint.last_complete, good.checkpoint.last_complete);
  // The retained statement survives a checkpoint round trip; an earlier
  // checkpoint without it still parses.
  const roundTrip = await advanceObservation(
    config,
    JSON.parse(JSON.stringify(limited.checkpoint)),
    {
      project,
      now: () => now + 7 * 3600_000 + 1000,
      fetch: fixture().fetch,
    },
  );
  assert.equal(roundTrip.report.transition, "deferred");
  assert.deepEqual(roundTrip.checkpoint.exception?.coverage, exception.coverage);
  const legacy = structuredClone(limited.checkpoint);
  delete requiredFixture(legacy.exception).coverage;
  const legacyRead = await advanceObservation(config, legacy, {
    project,
    now: () => now + 7 * 3600_000 + 1000,
    fetch: fixture().fetch,
  });
  assert.equal(legacyRead.report.transition, "deferred");
});

void test("release lists keep each newest release's own text, bounded to what the release-text rule reads", () => {
  // The text window is the listing observation window, and the per-source
  // text budget is the checkpoint's headroom shared by its modeled sources.
  assert.equal(releaseTextWindow, listingReleaseLimit);
  assert.equal(catalogCheckpointBytes, catalogCheckpointByteLimit);
  assert.equal(
    releaseTextSourceBytes,
    Math.floor(catalogCheckpointByteLimit / 2 / 2 / modeledCatalogSources),
  );
  // Capacity: every modeled source at its full budget, in both copies,
  // stays inside the half of the checkpoint the model leaves as headroom.
  // The measured listing population (#1422 review: about 565 bytes per
  // repository on average, at most about 4.2 KB, ~1,146 repositories) fits
  // each source's share with room to spare.
  assert.ok(releaseTextSourceBytes * modeledCatalogSources * 2 <= catalogCheckpointByteLimit / 2);
  assert.ok(4_200 < releaseTextSourceBytes);
  assert.ok(565 * 1_146 * 2 < catalogCheckpointByteLimit / 16);
  const row = (id: number, published: string, extra: Record<string, unknown> = {}) => ({
    id,
    tag_name: `v${id}`,
    draft: false,
    prerelease: false,
    created_at: published,
    published_at: published,
    name: `Release ${id}`,
    body: `Notes ${id}\nMore notes`,
    ...extra,
  });
  const long = "x".repeat(5000);
  const raw = [
    row(1, "2026-01-01T00:00:00Z"),
    row(2, "2026-02-01T00:00:00Z", { body: `<p>${"<b>x</b>".repeat(800)} beta</p>` }),
    row(3, "2026-03-01T00:00:00Z", { name: null, body: null }),
    row(4, "2026-04-01T00:00:00Z", {
      body: '![banner](b.png)\r\n<img src="a"\r\nalt=x>\r\n## Beta 2 is here\r\nDetails',
    }),
    row(5, "2026-05-01T00:00:00Z", { draft: true, published_at: null }),
    row(6, "2026-06-01T00:00:00Z"),
  ];
  const facts = releaseListFacts(raw, true);
  const text = (id: number) => facts.find((fact) => fact.id === id)!.text;
  // The newest four published releases keep text; a draft and older ones do not.
  assert.equal(text(1), undefined);
  assert.equal(text(5), undefined);
  // Of a body only its judged line is kept: tags (also across lines) and
  // banners never become it, and a long HTML line is judged whole.
  assert.deepEqual(text(6), { title: "Release 6", line: "Notes 6", line_complete: true });
  assert.deepEqual(text(4), { title: "Release 4", line: "Beta 2 is here", line_complete: true });
  assert.deepEqual(text(3), { title: null, line: null, line_complete: true });
  assert.match(text(2)!.line!, / beta$/u);
  // Projection is idempotent: projected rows project to themselves.
  assert.deepEqual(releaseListFacts(facts, true), facts);
  // Without the listing window, no text is kept at all.
  assert.equal("text" in releaseListFact(row(6, "2026-06-01T00:00:00Z"), false), false);
  // A row stating neither field has no text (UNKNOWN, never empty text).
  const { name: _name, body: _body, ...bare } = row(7, "2026-07-01T00:00:00Z");
  assert.equal("text" in releaseListFact(bare), false);
  // A source over its budget keeps no text: every kept row reads as
  // unobserved and states how much it had; the outcome is idempotent too.
  const heavy = releaseListFacts(
    [1, 2, 3, 4].map((id) => row(id, `2026-0${id}-01T00:00:00Z`, { body: long })),
    true,
  );
  for (const fact of heavy) {
    assert.equal(fact.text?.line_complete, false);
    assert.equal(fact.text?.line, null);
    assert.ok((fact.text?.overflow_bytes ?? 0) > releaseTextSourceBytes);
  }
  assert.deepEqual(releaseListFacts(heavy, true), heavy);
  // An over-long title counts against the same budget.
  const titled = releaseListFacts(
    [row(1, "2026-01-01T00:00:00Z", { name: long.repeat(2), body: null })],
    true,
  );
  assert.equal(titled[0]!.text?.title, null);
  // A projected row whose text is not a judged line or a budget overflow is refused.
  for (const text of [
    { title: null, line: "two\nlines", line_complete: true },
    { title: null, line: null, line_complete: false },
    { title: 7, line: null, line_complete: true },
    { title: null, line: null },
    { title: null, line: null, line_complete: false, overflow_bytes: 10 },
  ])
    assert.throws(
      () => releaseListFact({ ...row(8, "2026-08-01T00:00:00Z"), text }),
      /bounded projection/u,
    );
});

void test("only the first release page keeps text, so a source stores one window of it (#1422)", async () => {
  const listingWindow = validateObserverConfig({
    ...config,
    format: 2,
    asset_scope: "core-channel-candidates",
    policy_input_sha256: "a".repeat(64),
    release_text: "listing-window",
  });
  const server = fixture();
  // Page 1 holds one published release behind 99 drafts; the three newest
  // published releases of the window are on page 2.
  server.replies.set(`${root}/releases?per_page=100&page=1`, {
    body: [
      release(1, { name: "v1 Beta", body: "Notes" }),
      ...Array.from({ length: 99 }, (_, index) =>
        release(index + 2, { draft: true, published_at: null }),
      ),
    ],
    link: `<${root}/releases?per_page=100&page=2>; rel="next"`,
  });
  server.replies.set(`${root}/releases?per_page=100&page=2`, {
    body: [101, 102, 103].map((id) => release(id, { name: `v${id} Beta`, body: "Beta notes" })),
    link: "",
  });
  const result = await observeUpstream(listingWindow, {
    fetch: server.fetch,
    selectAssetReleases: async () => [],
  });
  const texts = new Map(
    result.observation.facts.releases.map((fact) => [fact.id, fact.text ?? null]),
  );
  assert.deepEqual(texts.get(1), { title: "v1 Beta", line: "Notes", line_complete: true });
  // Inside the window but on page 2: no text, read as unobserved.
  for (const id of [101, 102, 103]) assert.equal(texts.get(id), null, `release ${id}`);
  const stored = arrayFixture(
    requiredFixture(result.cache.pages[`${root}/releases?per_page=100&page=2`]).body,
  );
  assert.ok(stored.every((row) => !Object.hasOwn(objectFixture(row), "text")));
});

void test("release text outside the window is never read", () => {
  const at = (day: number) => `2026-01-${String(day).padStart(2, "0")}T00:00:00Z`;
  const rows = Array.from({ length: 6 }, (_, index) => {
    const row: Record<string, unknown> = {
      id: index + 1,
      tag_name: `v${index + 1}`,
      draft: false,
      prerelease: false,
      created_at: at(index + 1),
      published_at: at(index + 1),
      name: `Release ${index + 1}`,
    };
    // The two oldest rows' bodies fail if anything reads them.
    Object.defineProperty(row, "body", {
      enumerable: true,
      get: () => {
        if (index < 2) throw new Error(`body ${index + 1} was read`);
        return "Notes";
      },
    });
    return row;
  });
  const facts = releaseListFacts(rows, true);
  assert.deepEqual(
    facts.map((fact) => fact.text?.title ?? null),
    [null, null, "Release 3", "Release 4", "Release 5", "Release 6"],
  );
  assert.ok(releaseListFacts(rows, false).every((fact) => !("text" in fact)));
});
