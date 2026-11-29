import assert from "node:assert/strict";
import test from "node:test";
import {
  deliveredProjectPopularity,
  dueRepositoryPopularitySubjects,
  listingPopularityDefaults,
  listingProjectRepository,
  projectPopularity,
  recordRepositoryPopularityAttempt,
  repositoryPopularityAccounting,
  repositoryPopularityBatchSize,
  repositoryPopularityQuery,
  repositoryPopularitySubjects,
  validateRepositoryPopularityProgress,
  verifiedRepositoryPopularityReads,
} from "./repository-popularity.mts";
import type { RepositoryPopularityProgress } from "./repository-popularity.mts";

const hour = 3_600_000;
const t0 = Date.parse("2026-11-29T00:00:00Z");
const listings = [
  { id: "port-a", project_url: "https://github.com/Owner/Engine" },
  { id: "port-b", project_url: "https://github.com/owner/engine/tree/main" },
  { id: "fork", project_url: "https://github.com/someone/engine-fork" },
  { id: "gitlab", project_url: "https://gitlab.com/owner/project" },
  { id: "bare", project_url: "https://github.com/owner" },
];
const [shared, fork] = repositoryPopularitySubjects(listings) as [
  ReturnType<typeof repositoryPopularitySubjects>[number],
  ReturnType<typeof repositoryPopularitySubjects>[number],
];
const body = (id: number, stars: number, full_name = "Owner/Engine") => ({
  id,
  full_name,
  stargazers_count: stars,
  // Release-relevant fields are irrelevant to this lane.
  archived: false,
});

void test("one subject per project repository; only GitHub project URLs enroll", () => {
  const subjects = repositoryPopularitySubjects(listings);
  assert.deepEqual(
    subjects.map(({ key, port_ids }) => [key, port_ids]),
    [
      ["owner/engine", ["port-a", "port-b"]],
      ["someone/engine-fork", ["fork"]],
    ],
  );
  assert.equal(listingProjectRepository(listings[3]), undefined);
  assert.equal(listingProjectRepository(listings[4]), undefined);
  assert.equal(shared.key, "owner/engine");
  assert.equal(fork.key, "someone/engine-fork");
});

void test("observed, 304 revalidation, failure retention and zero stay distinct", () => {
  const first = recordRepositoryPopularityAttempt(
    shared,
    { status: "observed", etag: 'W/"a"', body: body(7, 0) },
    undefined,
    t0,
    6,
  );
  assert.equal(first.outcome, "observed");
  assert.equal(first.last_success?.stargazers_count, 0);
  const delivered = projectPopularity(shared, first)!;
  assert.equal(delivered.stargazers, 0);
  assert.equal(delivered.status, "observed");
  assert.equal(delivered.fresh_until, "2026-12-06T00:00:00.000Z");

  const revalidated = recordRepositoryPopularityAttempt(
    shared,
    { status: "not-modified" },
    first,
    t0 + 80 * hour,
    6,
  );
  assert.equal(revalidated.last_success?.stargazers_count, 0);
  assert.equal(revalidated.last_success?.observed_at, new Date(t0 + 80 * hour).toISOString());

  const failed = recordRepositoryPopularityAttempt(
    shared,
    { status: "unavailable", reason: "provider-transport" },
    revalidated,
    t0 + 200 * hour,
    6,
  );
  assert.equal(failed.outcome, "unavailable");
  // Last-good count keeps its own clock; it becomes stale, never re-timed.
  assert.equal(failed.last_success?.observed_at, revalidated.last_success?.observed_at);
  assert.equal(failed.etag, 'W/"a"');
  const stale = projectPopularity(shared, failed)!;
  assert.equal(stale.status, "unavailable");
  assert.equal(stale.stargazers, 0);
  const accounting = repositoryPopularityAccounting(
    [shared, fork],
    { [shared.key]: failed },
    t0 + 300 * hour,
  );
  assert.equal(accounting.stale_retained, 1);
  assert.equal(accounting.fresh, 0);
  assert.equal(accounting.never_attempted, 1);
  assert.equal(accounting.enrolled_listings, 3);

  // A first failure has no count and no invented success clock.
  const unknown = recordRepositoryPopularityAttempt(
    fork,
    { status: "unavailable", reason: "provider-not-found" },
    undefined,
    t0,
    6,
  );
  const unknownDelivered = projectPopularity(fork, unknown)!;
  assert.equal(unknownDelivered.stargazers, null);
  assert.equal(unknownDelivered.observed_at, null);
  validateRepositoryPopularityProgress(
    { [shared.key]: failed, [fork.key]: unknown },
    t0 + 300 * hour,
  );
});

void test("a 304 without a retained full representation proves no count", () => {
  const result = recordRepositoryPopularityAttempt(
    shared,
    { status: "not-modified" },
    undefined,
    t0,
    6,
  );
  assert.equal(result.outcome, "unavailable");
  assert.equal(result.reason, "conditional-without-count");
  assert.equal(result.last_success, null);
});

void test("a different repository at the old path is held without history", () => {
  const first = recordRepositoryPopularityAttempt(
    shared,
    { status: "observed", etag: null, body: body(7, 50) },
    undefined,
    t0,
    6,
  );
  // Same-ID rename updates only the display location.
  const renamed = recordRepositoryPopularityAttempt(
    shared,
    { status: "observed", etag: null, body: body(7, 51, "NewOwner/Engine") },
    first,
    t0 + hour,
    6,
  );
  assert.equal(renamed.repository_id, 7);
  assert.equal(projectPopularity(shared, renamed)!.repository, "NewOwner/Engine");
  const replaced = recordRepositoryPopularityAttempt(
    shared,
    { status: "observed", etag: null, body: body(99, 9000) },
    renamed,
    t0 + 2 * hour,
    6,
  );
  assert.equal(replaced.outcome, "held");
  assert.equal(replaced.repository_id, 7);
  assert.equal(replaced.last_success, null);
  assert.equal(projectPopularity(shared, replaced)!.stargazers, null);
  // A later transient failure cannot resurrect the held subject's old count.
  const after = recordRepositoryPopularityAttempt(
    shared,
    { status: "unavailable", reason: "provider-transport" },
    replaced,
    t0 + 200 * hour,
    6,
  );
  assert.equal(after.last_success, null);
  // The identity conflict persists through failures until the pinned ID answers.
  assert.equal(after.outcome, "held");
  validateRepositoryPopularityProgress({ [shared.key]: after }, t0 + 201 * hour);
});

void test("malformed or negative counts never become zero", () => {
  for (const malformed of [
    { id: 7, full_name: "Owner/Engine" },
    { id: 7, full_name: "Owner/Engine", stargazers_count: -1 },
    { id: 7, full_name: "Owner/Engine", stargazers_count: "12" },
    null,
  ]) {
    const result = recordRepositoryPopularityAttempt(
      shared,
      { status: "observed", etag: null, body: malformed },
      undefined,
      t0,
      6,
    );
    assert.equal(result.outcome, "unavailable");
    assert.equal(projectPopularity(shared, result)!.stargazers, null);
  }
});

void test("new projects are scheduled before renewals and nothing starves", () => {
  const observed = recordRepositoryPopularityAttempt(
    shared,
    { status: "observed", etag: null, body: body(7, 1) },
    undefined,
    t0,
    6,
  );
  const progress = { [shared.key]: observed };
  assert.deepEqual(
    dueRepositoryPopularitySubjects([shared, fork], progress, t0 + hour).map(({ key }) => key),
    [fork.key],
  );
  const later = Date.parse(observed.next_due_at) + 1;
  assert.deepEqual(
    dueRepositoryPopularitySubjects([shared, fork], progress, later).map(({ key }) => key),
    [fork.key, shared.key],
  );
});

void test("delivery attaches each listing's own fact and keeps last-good across outages", () => {
  const entry: RepositoryPopularityProgress = recordRepositoryPopularityAttempt(
    shared,
    { status: "observed", etag: null, body: body(7, 12) },
    undefined,
    t0,
    6,
  );
  const defaults = listingPopularityDefaults(
    { repository_popularity: { [shared.key]: entry } },
    listings,
    t0 + hour,
  )!;
  assert.equal(defaults(listings[0]!)?.stargazers, 12);
  assert.equal(defaults(listings[1]!)?.stargazers, 12);
  // The fork has its own identity; it never inherits the parent count.
  assert.equal(defaults(listings[2]!), undefined);
  assert.equal(defaults(listings[3]!), undefined);
  assert.equal(listingPopularityDefaults({}, listings, t0), undefined);

  const prior = { ...listings[0]!, project_popularity: defaults(listings[0]!) };
  // Observer unavailable: prior delivered value is retained unchanged.
  assert.deepEqual(
    deliveredProjectPopularity(listings[0]!, prior, undefined),
    prior.project_popularity,
  );
  // A changed project URL never inherits the earlier repository's count.
  assert.equal(
    deliveredProjectPopularity(
      { ...listings[0]!, project_url: "https://github.com/x/y" },
      prior,
      undefined,
    ),
    undefined,
  );
  // Lost checkpoint then a failed first read: the delivered count survives
  // with its original clocks, under the same repository identity.
  const failedFirst = projectPopularity(
    shared,
    recordRepositoryPopularityAttempt(
      shared,
      { status: "unavailable", reason: "provider-transport" },
      undefined,
      t0 + 10 * hour,
      6,
    ),
  )!;
  const carried = deliveredProjectPopularity(listings[0]!, prior, failedFirst) as Record<
    string,
    unknown
  >;
  assert.equal(carried.stargazers, 12);
  assert.equal(carried.status, "unavailable");
  assert.equal(carried.observed_at, prior.project_popularity!.observed_at);
  assert.equal(carried.attempted_at, failedFirst.attempted_at);
  assert.throws(() =>
    listingPopularityDefaults({ repository_popularity: { "Owner/Engine": entry } }, listings, t0),
  );
});

void test("compact delivery carries stars only at format 22 and retains them across outages", async () => {
  const { projectListingDelivery } = await import("./listing-observation-delivery.mts");
  const listing = {
    id: "engine-a",
    name: "Engine A",
    summary: "Descriptive listing",
    project_url: "https://github.com/owner/engine",
  };
  const subject = repositoryPopularitySubjects([listing])[0]!;
  const entry = recordRepositoryPopularityAttempt(
    subject,
    {
      status: "observed",
      etag: null,
      body: { id: 7, full_name: "owner/engine", stargazers_count: 5 },
    },
    undefined,
    t0,
    6,
  );
  const popularityDefaults = listingPopularityDefaults(
    { repository_popularity: { [subject.key]: entry } },
    [listing],
    t0 + hour,
  )!;
  const read = (bytes: Buffer) =>
    (JSON.parse(bytes.toString()) as { directory: { listings: Record<string, unknown>[] } })
      .directory.listings[0]!;
  const older = projectListingDelivery({ format_version: 21, listings: [listing] }, [], null, {
    now: t0 + hour,
    popularityDefaults,
  });
  assert.equal(read(older.bytes).project_popularity, undefined);
  const current = projectListingDelivery({ format_version: 21, listings: [listing] }, [], null, {
    now: t0 + hour,
    popularityDefaults,
    listingFormatFloor: 22,
    compatible: { format_version: 22, listings: [listing] },
  });
  const delivered = read(current.bytes).project_popularity as Record<string, unknown>;
  assert.equal(delivered.stargazers, 5);
  assert.equal(delivered.repository_id, 7);
  // Observer checkpoint unavailable: the prior delivered fact is retained as-is.
  const retained = projectListingDelivery(
    { format_version: 21, listings: [listing] },
    [],
    current.bytes,
    { now: t0 + 300 * hour, compatible: { format_version: 22, listings: [listing] } },
  );
  assert.deepEqual(read(retained.bytes).project_popularity, delivered);
});

void test("a batched read accepts only the exact public project and its pinned identity", () => {
  const subjects = [
    { key: "owner/engine", slug: "Owner/Engine", pinnedId: null },
    { key: "owner/pinned", slug: "owner/pinned", pinnedId: 7 },
    { key: "owner/moved", slug: "owner/moved", pinnedId: null },
    { key: "owner/swapped", slug: "owner/swapped", pinnedId: 9 },
    { key: "owner/private", slug: "owner/private", pinnedId: null },
    { key: "owner/missing", slug: "owner/missing", pinnedId: null },
    { key: "owner/negative", slug: "owner/negative", pinnedId: null },
    { key: "owner/zero", slug: "owner/zero", pinnedId: null },
  ];
  const query = repositoryPopularityQuery(subjects);
  assert.match(query, /project0: repository\(owner: "Owner", name: "Engine"\)/u);
  assert.match(query, /stargazerCount/u);
  assert.doesNotMatch(query, /defaultBranchRef|issues|pullRequests/u);
  const project = (id: number, name: string, stars: number, isPrivate = false) => ({
    databaseId: id,
    nameWithOwner: name,
    isPrivate,
    stargazerCount: stars,
  });
  const reads = verifiedRepositoryPopularityReads(subjects, {
    project0: project(1, "owner/engine", 42),
    project1: project(7, "owner/pinned", 3),
    // GraphQL follows a rename; only the ID-bound REST path may accept it.
    project2: project(3, "new-owner/moved", 5),
    // The same path now names a different repository than the pinned one.
    project3: project(10, "owner/swapped", 5),
    project4: project(4, "owner/private", 5, true),
    project5: null,
    project6: project(6, "owner/negative", -1),
    project7: project(8, "owner/zero", 0),
  });
  assert.deepEqual([...reads.keys()], ["owner/engine", "owner/pinned", "owner/zero"]);
  assert.deepEqual(reads.get("owner/engine"), {
    id: 1,
    full_name: "owner/engine",
    stargazers_count: 42,
  });
  // A verified body records exactly like a REST read, including a real zero.
  const zero = recordRepositoryPopularityAttempt(
    { key: "owner/zero", slug: "owner/zero", port_ids: ["z"] },
    { status: "observed", etag: null, body: reads.get("owner/zero") },
    undefined,
    t0,
    6,
  );
  assert.equal(zero.outcome, "observed");
  assert.equal(zero.last_success?.stargazers_count, 0);
  assert.equal(verifiedRepositoryPopularityReads(subjects, null).size, 0);
  assert.throws(() => repositoryPopularityQuery([]));
  assert.throws(() =>
    repositoryPopularityQuery(
      Array.from({ length: repositoryPopularityBatchSize + 1 }, (_, index) => ({
        key: `o/r${index}`,
        slug: `o/r${index}`,
        pinnedId: null,
      })),
    ),
  );
  assert.throws(() =>
    repositoryPopularityQuery([{ key: "x", slug: 'o/r") { x } #', pinnedId: null }]),
  );
});
