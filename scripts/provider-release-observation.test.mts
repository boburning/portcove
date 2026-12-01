import { createHash } from "node:crypto";
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  accountProviderQuota,
  observeProviderSource,
  providerReserveBlocked,
  validateProviderProgress,
} from "./provider-release-observation.mts";
import type {
  ProviderSource,
  ProviderProgress,
  ProviderCapacity,
} from "./provider-release-observation.mts";
import { observationHash } from "./upstream-observer.mts";

void test("provider reserve without a reset clock permits a bounded reprobe", () => {
  const now = Date.parse("2026-11-28T12:00:00Z");
  const empty: ProviderCapacity = { remaining: null, limit: null, reset_at: null, retry_at: null };
  for (const retry of [undefined, "86400"]) {
    const quota = { ...empty };
    const headers = new Headers({ "RateLimit-Remaining": "0", "RateLimit-Limit": "100" });
    if (retry) headers.set("Retry-After", retry);
    accountProviderQuota(quota, headers, now);
    const next = now + (retry ? 24 : 1) * 3_600_000;
    assert.equal(providerReserveBlocked(quota, next - 1), true);
    assert.equal(providerReserveBlocked(quota, next), false);
    assert.equal(quota.remaining, null);
  }
  const retained = { ...empty, remaining: 0, limit: 100, retry_at: new Date(now).toISOString() };
  assert.equal(providerReserveBlocked(retained, now), false);
});

function fixture(pages = 9) {
  const source: ProviderSource = {
    key: "b".repeat(64),
    provider: "gitlab",
    repository: "owner/project",
    scope_sha256: "a".repeat(64),
    ports: [{ id: "example", release: { repository: "owner/project" } }],
  };
  let prior: ProviderProgress | undefined,
    now = Date.parse("2026-10-27T00:00:00Z"),
    changed = false,
    quota: number | null = null;
  const calls: string[] = [],
    capacities: Record<string, ProviderCapacity> = {};
  const options = {
    now: () => now,
    deadline: now + 180000,
    maximumRequests: 4,
    maximumBytes: 16 * 1024 * 1024,
    capacities,
    admit: () => {},
    charge: () => {},
    commit: async (value: ProviderProgress) => {
      prior = structuredClone(value);
    },
    project: async (_port: string, observation: Record<string, unknown>) => ({
      facts_sha256: observation.facts_sha256,
    }),
    fetch: (async (input, init) => {
      const url = new URL(input instanceof Request ? input.url : input);
      calls.push(url.href);
      const page = Number(url.searchParams.get("page") ?? 1);
      if (new Headers(init?.headers).has("If-None-Match") && !changed)
        return new Response(null, {
          status: 304,
          headers: {
            "x-page": String(page),
            "x-per-page": "100",
            "x-next-page":
              url.pathname.endsWith("releases") && page < pages ? String(page + 1) : "",
          },
        });
      let body: unknown;
      if (url.pathname.endsWith("releases"))
        body = Array.from({ length: 100 }, (_, index) => ({
          tag_name: `v${(page - 1) * 100 + index + 1 + (changed ? 999 : 0)}`,
          upcoming_release: false,
          released_at: "2026-10-26T00:00:00Z",
          assets: { links: [] },
        }));
      else if (url.pathname.endsWith("packages"))
        body = [{ id: 101, version: "v1", name: "example" }];
      else if (url.pathname.endsWith("package_files"))
        body = [{ id: 301, file_name: "example.zip", size: 100, file_sha256: "a".repeat(64) }];
      else body = { id: 7, path_with_namespace: source.repository, archived: false };
      return new Response(JSON.stringify(body), {
        headers: {
          etag: '"stable"',
          "x-page": String(page),
          "x-per-page": "100",
          "x-next-page": url.pathname.endsWith("releases") && page < pages ? String(page + 1) : "",
          ...(quota === null
            ? {}
            : {
                "ratelimit-remaining": String(quota),
                "ratelimit-limit": "100",
                "ratelimit-reset": String(Math.floor((now + 60000) / 1000)),
              }),
        },
      });
    }) as typeof fetch,
  };
  return {
    source,
    options,
    calls,
    prior: () => prior,
    change: () => {
      changed = true;
    },
    quota: (n: number | null) => {
      quota = n;
    },
    tick: () => {
      now += 61000;
      options.deadline = now + 180000;
    },
  };
}
void test("GitLab collection and conditional verification continue beyond six pages through bounded prefixes", async () => {
  const h = fixture();
  let result;
  for (let run = 0; run < 20; run++) {
    const before = h.calls.length;
    try {
      result = await observeProviderSource(h.source, h.prior(), h.options);
      break;
    } catch (error) {
      assert.equal((error as { rule: string }).rule, "budget");
    }
    assert.ok(h.calls.length - before <= 4);
  }
  assert.ok(result);
  assert.equal(
    result.observations[0]!.facts_sha256,
    observationHash(result.observations[0]!.facts),
  );
  const releaseCalls = h.calls.filter((s) => new URL(s).pathname.endsWith("releases"));
  for (let page = 1; page <= 9; page++)
    assert.equal(
      releaseCalls.filter((s) => new URL(s).searchParams.get("page") === String(page)).length,
      2,
    );
  assert.equal(h.prior()!.validation_cursor, h.prior()!.reads.length);
});
void test("changed inputs, corrupt proofs and changed provider facts refuse partial publication", async () => {
  const h = fixture();
  await assert.rejects(observeProviderSource(h.source, undefined, h.options));
  const before = h.calls.length;
  await assert.rejects(
    observeProviderSource({ ...h.source, scope_sha256: "c".repeat(64) }, h.prior(), h.options),
    /scope changed/u,
  );
  assert.equal(h.calls.length, before);
  const corrupt = structuredClone(h.prior()!);
  corrupt.reads[0]!.sha256 = "0".repeat(64);
  assert.throws(() => validateProviderProgress(corrupt), /Corrupt/u);
  h.change();
  let changed = false;
  for (let i = 0; i < 20; i++) {
    try {
      await observeProviderSource(h.source, h.prior(), h.options);
      assert.fail("changed facts published");
    } catch (error) {
      if ((error as { rule: string }).rule === "provider-changed") {
        changed = true;
        break;
      }
      assert.equal((error as { rule: string }).rule, "budget");
    }
  }
  assert.ok(changed);
  assert.equal(h.prior()!.reads.length, 0);
});
void test("provider reserve survives continuation and resets without fabricating available capacity", async () => {
  const h = fixture(1);
  h.quota(5);
  await assert.rejects(
    observeProviderSource(h.source, undefined, h.options),
    (error: { rule: string }) => error.rule === "provider-quota",
  );
  const count = h.calls.length;
  await assert.rejects(observeProviderSource(h.source, h.prior(), h.options));
  assert.equal(h.calls.length, count);
  h.tick();
  h.quota(null);
  const result = await observeProviderSource(h.source, h.prior(), {
    ...h.options,
    maximumRequests: 20,
  });
  assert.ok(result.observations.length);
  assert.equal(h.options.capacities["https://gitlab.com"]!.remaining, null);
});
void test("cancellation preserves the accepted prefix and never calls Core", async () => {
  const h = fixture(1),
    controller = new AbortController();
  const options = {
    ...h.options,
    signal: controller.signal,
    commit: async (state: ProviderProgress) => {
      await h.options.commit(state);
      controller.abort();
    },
    project: async () => assert.fail("cancelled Core projection"),
  };
  await assert.rejects(
    observeProviderSource(h.source, undefined, options),
    (error: { rule: string }) => error.rule === "cancelled",
  );
  assert.equal(h.prior()!.reads.length, 1);
  assert.equal(h.calls.length, 1);
});
void test("fixed manifest endpoints use bounded HEAD redirects without credentials or executable trust", async () => {
  const h = fixture();
  const source: ProviderSource = {
    ...h.source,
    provider: "direct-manifest",
    ports: [
      { id: "example", release: { direct: { windows: { url: "https://example.org/pin.zip" } } } },
    ],
  };
  let calls = 0;
  const result = await observeProviderSource(source, undefined, {
    ...h.options,
    fetch: async (_input, init) => {
      calls++;
      assert.equal(init?.method, "HEAD");
      assert.equal(new Headers(init?.headers).has("Authorization"), false);
      return calls === 1
        ? new Response(null, {
            status: 302,
            headers: { location: "https://cdn.example.org/pin.zip" },
          })
        : new Response(null, { headers: { "content-length": "123" } });
    },
  });
  assert.equal(calls, 2);
  assert.deepEqual(result.observations[0]!.facts, {
    endpoints: {
      "https://example.org/pin.zip": {
        url: "https://example.org/pin.zip",
        status: 200,
        content_length: 123,
      },
    },
  });
});

void test("a failed final admitted read stays a transport failure rather than automatic budget continuation", async () => {
  const h = fixture(2);
  let count = 0;
  const fetcher = h.options.fetch;
  await assert.rejects(
    observeProviderSource(h.source, undefined, {
      ...h.options,
      maximumRequests: 2,
      fetch: async (...args) => {
        if (++count === 2) throw new Error("original provider socket failure");
        return fetcher(...args);
      },
    }),
    (error: { rule: string }) => error.rule === "provider-transport",
  );
  assert.equal(count, 2);
  assert.equal(h.prior()!.reads.length, 1);
});
void test("numeric GitLab project identity binds before release collection and rejects replacement", async () => {
  const h = fixture(1);
  let identity: number | null = null;
  const bindIdentity = async (id: number) => {
    if (identity !== null && id !== identity) throw new Error("project identity changed");
    identity = id;
  };
  const result = await observeProviderSource(h.source, undefined, {
    ...h.options,
    maximumRequests: 20,
    bindIdentity,
  });
  assert.equal(identity, 7);
  const before = h.calls.length;
  await assert.rejects(
    observeProviderSource(h.source, result.state, {
      ...h.options,
      bindIdentity: async () => {
        throw new Error("project identity changed");
      },
    }),
    /identity changed/u,
  );
  assert.equal(h.calls.length, before);
});

for (const malformed of ["project", "list", "file"] as const) {
  void test(`a malformed ${malformed} response is never accepted and a corrected provider resumes automatically`, async () => {
    const h = fixture(1);
    let broken = true;
    const fetcher = h.options.fetch;
    const options = {
      ...h.options,
      maximumRequests: 20,
      fetch: (async (input, init) => {
        const url = new URL(input instanceof Request ? input.url : input);
        const matching =
          malformed === "project"
            ? !url.search && !url.pathname.endsWith("package_files")
            : malformed === "list"
              ? url.pathname.endsWith("releases")
              : url.pathname.endsWith("package_files");
        if (broken && matching)
          return new Response(
            JSON.stringify(
              malformed === "project"
                ? { id: 7, path_with_namespace: "foreign/project", archived: false }
                : malformed === "list"
                  ? {}
                  : [{ id: 301, file_name: "bad.zip", size: 100, file_sha256: "invalid" }],
            ),
          );
        return fetcher(input, init);
      }) as typeof fetch,
    };
    await assert.rejects(observeProviderSource(h.source, undefined, options));
    const accepted = h.prior()?.reads.length ?? 0;
    assert.equal(accepted, malformed === "project" ? 0 : malformed === "list" ? 1 : 3);
    broken = false;
    const result = await observeProviderSource(h.source, h.prior(), options);
    assert.equal(result.observations.length, 1);
    assert.equal(result.state.reads.length, 4);
  });
}

void test("missing, truncated or contradictory GitLab pagination proof never becomes accepted terminal coverage", async () => {
  for (const fault of ["missing", "wrong-page", "short-nonterminal"] as const) {
    const h = fixture(1);
    let broken = true;
    const fetcher = h.options.fetch;
    const options = {
      ...h.options,
      maximumRequests: 20,
      fetch: (async (input, init) => {
        const url = new URL(input instanceof Request ? input.url : input),
          response = await fetcher(input, init);
        if (broken && url.pathname.endsWith("releases")) {
          const headers = new Headers(response.headers);
          if (fault === "missing") headers.delete("x-next-page");
          if (fault === "wrong-page") headers.set("x-page", "2");
          if (fault === "short-nonterminal") {
            headers.set("x-next-page", "2");
            return new Response(
              JSON.stringify([
                {
                  tag_name: "v1",
                  upcoming_release: false,
                  released_at: "2026-10-26T00:00:00Z",
                  assets: { links: [] },
                },
              ]),
              { headers },
            );
          }
          return new Response(response.body, { headers });
        }
        return response;
      }) as typeof fetch,
    };
    await assert.rejects(
      observeProviderSource(h.source, undefined, options),
      (error: { rule: string }) => error.rule === "provider-pagination",
    );
    assert.equal(h.prior()!.reads.length, 1);
    broken = false;
    const result = await observeProviderSource(h.source, h.prior(), options);
    assert.equal(result.observations.length, 1);
  }
});

for (const boundary of ["missing", "changed"] as const) {
  void test(`a 304 with ${boundary} pagination proof cannot refresh false terminal coverage`, async () => {
    const h = fixture(1);
    await assert.rejects(
      observeProviderSource(h.source, undefined, { ...h.options, maximumRequests: 2 }),
    );
    const fetcher = h.options.fetch;
    let unconditional = 0;
    const result = observeProviderSource(h.source, h.prior(), {
      ...h.options,
      maximumRequests: 20,
      fetch: async (input, init) => {
        const url = new URL(input instanceof Request ? input.url : input);
        if (url.pathname.endsWith("releases")) {
          if (new Headers(init?.headers).has("If-None-Match"))
            return new Response(null, {
              status: 304,
              headers:
                boundary === "changed"
                  ? { "x-page": "1", "x-per-page": "100", "x-next-page": "2" }
                  : {},
            });
          unconditional++;
          const response = await fetcher(input, init);
          if (boundary === "changed") {
            const headers = new Headers(response.headers);
            headers.set("x-next-page", "2");
            return new Response(response.body, { headers });
          }
          return response;
        }
        return fetcher(input, init);
      },
    });
    if (boundary === "changed") {
      await assert.rejects(result, (error: { rule: string }) => error.rule === "provider-changed");
      assert.equal(h.prior()!.reads.length, 0);
    } else {
      assert.equal((await result).observations.length, 1);
      assert.equal(h.prior()!.validation_cursor, h.prior()!.reads.length);
    }
    assert.equal(unconditional, 1);
  });
}

void test("public GitLab metadata without archive state remains explicitly unknown and cannot erase identity checks", async () => {
  for (const archived of [undefined, null, "false"] as const) {
    const h = fixture(1),
      fetcher = h.options.fetch;
    const operation = observeProviderSource(h.source, undefined, {
      ...h.options,
      maximumRequests: 20,
      fetch: async (input, init) => {
        const url = new URL(input instanceof Request ? input.url : input);
        if (!url.search && !url.pathname.endsWith("package_files"))
          return new Response(
            JSON.stringify({
              id: 7,
              path_with_namespace: h.source.repository,
              ...(archived === undefined ? {} : { archived }),
            }),
            { headers: { etag: '"public-project"' } },
          );
        return fetcher(input, init);
      },
    });
    if (archived === "false") {
      await assert.rejects(
        operation,
        (error: { rule: string }) => error.rule === "provider-metadata",
      );
      assert.equal(h.prior(), undefined);
    } else {
      const result = await operation;
      assert.equal(
        (result.observations[0]!.facts as { project: { archived: unknown } }).project.archived,
        null,
      );
      assert.equal(result.observations.length, 1);
    }
  }
});

void test("normal GitLab observation binds and exports N64 source declarations separately", async () => {
  const { source, options } = fixture(0);
  source.ports[0]!.original_source_family = "n64-recomp";
  options.maximumRequests = 12;
  options.maximumBytes = 24 * 1024 * 1024;
  let commit = "1".repeat(40);
  const bytes = Buffer.from(`std::vector<recomp::GameEntry> supported_games = {
    { .rom_hash = 0xafc33da7101fec88, .game_id = u8"fixture.us" },
  };`);
  const path = "src/main/main.cpp";
  const blobSha = createHash("sha1").update(`blob ${bytes.length}\0`).update(bytes).digest("hex");
  const fetchProvider = options.fetch;
  let fault: string | null;
  let tagReads = 0;
  const fetchFixture: typeof fetch = async (input, init) => {
    const url = new URL(input instanceof Request ? input.url : input);
    const reply = (body: unknown, headers?: Record<string, string>) =>
      new Response(JSON.stringify(body), headers ? { headers } : {});
    if (url.pathname.endsWith("/releases")) {
      return reply(
        [
          {
            tag_name: "v1",
            commit: { id: commit },
            upcoming_release: false,
            released_at: "2026-10-26T00:00:00Z",
            assets: { links: [] },
          },
        ],
        { "x-next-page": "", "x-page": "1", "x-per-page": "100" },
      );
    }
    if (url.pathname.endsWith("owner%2Fproject")) {
      // Public GitLab project metadata can omit archived.
      return reply({ id: 7, path_with_namespace: source.repository });
    }
    if (!url.pathname.includes("/repository/")) return fetchProvider(input, init);
    assert.ok(url.pathname.startsWith("/api/v4/projects/7/repository/"));
    if (url.pathname.endsWith("/tags/v1")) {
      tagReads++;
      return reply({
        name: fault === "alias" ? "1" : "v1",
        commit: { id: fault === "identity" ? "9".repeat(40) : commit },
        target: fault === "move" && tagReads > 1 ? "9".repeat(40) : commit,
      });
    }
    if (url.pathname.endsWith("/tree")) {
      assert.equal(url.searchParams.get("ref"), commit);
      assert.equal(url.searchParams.get("path"), "src/main");
      const entry = { path, type: "blob", mode: "100644", id: blobSha };
      return reply(
        fault === "path-alias" ? [entry, { ...entry, path: "src/main/Main.cpp" }] : [entry],
        fault === "unknown-coverage"
          ? {}
          : { "x-next-page": fault === "partial" ? "2" : "", "x-page": "1", "x-per-page": "100" },
      );
    }
    assert.ok(url.pathname.endsWith(`/blobs/${blobSha}`));
    return reply({
      sha: blobSha,
      content: (fault === "blob" ? Buffer.alloc(bytes.length) : bytes).toString("base64"),
      size: bytes.length,
      encoding: "base64",
    });
  };
  const policy = {
    port_id: "example",
    eligibility_scope: "core-provider-metadata-only",
    provider_identity: { provider: "gitlab", project_id: 7, repository: source.repository },
    projections: [
      {
        channel: "stable",
        channel_candidate: { tag: "v1" },
        latest_eligible: { identity: { project_id: 7, tag: "v1" } },
      },
    ],
  };
  const preview = async (
    problem: string | null,
    prior?: Record<string, unknown>,
    maximumRequests = options.maximumRequests,
  ) => {
    fault = problem;
    tagReads = 0;
    const result = await observeProviderSource(source, undefined, {
      ...options,
      maximumRequests,
      ...(prior ? { priorSourcePolicies: [prior] } : {}),
      fetch: fetchFixture,
      project: async () => policy,
    });
    const [handoff] = result.policies as [
      typeof policy & {
        gitlab_n64_source_declarations_v1: Record<string, unknown>[];
      },
    ];
    assert.deepEqual(handoff.projections, policy.projections);
    assert.equal(handoff.eligibility_scope, policy.eligibility_scope);
    return {
      row: handoff.gitlab_n64_source_declarations_v1[0],
      handoff,
      retry: result.sourceRetryAt,
    };
  };
  for (const problem of [
    "alias",
    "path-alias",
    "move",
    "partial",
    "unknown-coverage",
    "identity",
    "blob",
  ]) {
    assert.deepEqual((await preview(problem)).row, {
      status: "unassessed",
      reason: "source-proof-incomplete",
      tag: "v1",
    });
  }
  const { row: recovered, handoff } = await preview(null);
  assert.equal(recovered!.status, "observed");
  assert.equal(tagReads, 2);
  assert.deepEqual(recovered!.declaration, {
    authority: "source-declaration-only",
    project_id: 7,
    tag: "v1",
    commit_sha: commit,
    tag_target_sha: commit,
    path,
    blob_sha: blobSha,
    source_sha256: createHash("sha256").update(bytes).digest("hex"),
    observed_at: new Date(options.now()).toISOString(),
    entries: [{ game_id: "fixture.us", mod_game_id: null, rom_hash_u64: "afc33da7101fec88" }],
  });
  const deferred = await preview(null, handoff, 4);
  assert.deepEqual(deferred.row, {
    status: "unassessed",
    reason: "budget",
    tag: "v1",
    historical_declaration: recovered!.declaration,
  });
  assert.equal(deferred.retry, options.now() + 3600000);
  const next = await preview(null, deferred.handoff);
  assert.deepEqual(next.row, recovered);
  assert.equal(next.retry, null);
  assert.deepEqual(
    (await preview("partial", { ...handoff, gitlab_n64_source_scope_sha256: "b".repeat(64) })).row,
    { status: "unassessed", reason: "source-proof-incomplete", tag: "v1" },
  );
  commit = "8".repeat(40);
  assert.deepEqual((await preview("partial", handoff)).row, {
    status: "unassessed",
    reason: "source-proof-incomplete",
    tag: "v1",
  });
});
