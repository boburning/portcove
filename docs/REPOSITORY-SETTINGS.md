# Repository settings

Portcove keeps its review, merge-message and private-reporting expectations in
version control even though GitHub stores the effective settings outside Git.
`.github/repository-ruleset.json` protects exactly `refs/heads/main`;
`.github/repository-security.json` names the repository, requires private
vulnerability reporting and auto-merge capability, and selects the pull request
title with a blank generated body for merge commits. The allowed merge methods
remain merge, squash and rebase. Contribution wording and the advisory checker
are documented in [Contribution conventions](CONTRIBUTION-CONVENTIONS.md).

The `Protect main` ruleset blocks deletion and force-pushes, requires a pull
request and resolved review threads, and requires the `catalog`,
`dependency-review`, `frontend`, `rust`, and `rust-quality` checks from
`.github/workflows/ci.yml` on the current source head. Strict base freshness is
disabled, so an unchanged source with applicable review may merge behind
unrelated `main` advances after the interaction checks in
[Quality](QUALITY.md#routine-merge-freshness). Required approvals are zero;
last-push and mandatory CODEOWNERS approval are disabled.
GitHub's additional-approval setting for unattributed Copilot pull requests is
retained but has no effect when required approvals are zero. The only bypass
actor remains the built-in repository-admin role restricted to pull requests;
it is emergency-only, never the routine solo-maintainer path.

Repository auto-merge capability is enabled, but pull requests are not enrolled
automatically. Routine authorized work uses the exact-head guarded immediate
merge in [Contribution conventions](CONTRIBUTION-CONVENTIONS.md) only after all
mandatory checks, [applicable review under Quality](QUALITY.md#review-scope),
substantive finding repair, resolved threads, and current revision/authority
confirmation. Quality owns review scope, including independent non-writing review
for substantive behavior and higher-consequence boundaries; a Markdown extension
does not make normative policy low risk. Auto-merge remains an explicitly justified deferred exception.
Candidate-controlled workflow changes cannot establish or remove their own
trusted gate. Fully unattended engineering requires a separately implemented
trusted controller and end-to-end negative/recovery proof; this policy change
only removes the second-approver bottleneck.

Validate the local artifacts without GitHub access:

```bash
node scripts/repository-settings.mts --validate
```

An authenticated repository administrator can inspect the exact bounded delta,
reconcile it, and then verify the live settings with:

```bash
node scripts/repository-settings.mts --plan
node scripts/repository-settings.mts --apply
node scripts/repository-settings.mts --check
```

Live metadata and bounded ruleset pagination use the configured Octokit
integration. The command selects an approved environment credential or, for
eligible local tooling, resolves the existing CLI login once. `--validate` and
`--help` remain offline and do not load SDK packages. Domain rules and migration
planning live in `scripts/repository-settings-policy.mts`; command setup and
output stay in `repository-settings.mts`.

Each write has one transport attempt. An ambiguous write is followed by readback;
matching authoritative state can complete the operation, while unavailable or
mismatching evidence remains a typed unknown outcome without replaying the write.
Changing this transport does not authorize applying protection changes.

The main and security live modes fail closed when the stable ruleset is absent or any
out-of-scope rule, check, condition, or bypass actor differs from the checked-in
contract. `--apply` updates the existing stable ruleset identity only for the
authorized review parameters and sends only changed values among
`allow_auto_merge`, `merge_commit_title`, and `merge_commit_message` to the
repository endpoint. It preserves every allowed merge method, required check,
bypass and the separate release-tag ruleset. It refuses to create replacement
protection or apply across unexpected concurrent drift. Do not weaken or delete
a live rule without updating the artifact, regression tests, and rationale
under separately authorized policy scope.

The repository ruleset ID is host-assigned and intentionally absent from the
portable contract. Re-read effective rulesets, classic protection, and
repository settings after every authorized migration; a local artifact is not
live evidence.

The owner-authorized solo-maintainer migration was applied and read back on
2026-09-05. Against ruleset 22155633 it changed only
`required_approving_review_count` from 1 to 0 and
`require_last_push_approval` from true to false; the repository
`allow_auto_merge` property changed from false to true. Effective rules still
show the five strict checks, PR requirement, resolved-thread requirement,
deletion/non-fast-forward protections, and the same PR-only repository-role
bypass. Classic `main` protection remains absent. The separately listed release
tag ruleset 22334556 remained active and outside the update payload. This is live
settings evidence for removal of the approval bottleneck, not evidence that a
trusted unattended controller or zero-intervention merge scenario exists.

The contribution-conventions migration changes only the default presentation
of future merge commits from GitHub's classic merge subject/title body to the
pull request title/blank body. It does not rewrite history, force a merge
method, add a status requirement, or change merge authority. Apply it only from
the merged `main` contract and record the exact live readback on its durable
issue.

## Release controller ref protection

The repository settings tool owns the release policies below, in addition to the
separate Protect main and Protect release tags policies. GitHub's
[ref matching rules](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/creating-rulesets-for-a-repository#using-fnmatch-syntax)
match the three flat tag prefixes `portcove-production-controller-*`,
`portcove-upstream-rehearsal-*`, and `portcove-controller-canary-*`.

| Policy                                      | Effective permission                                                                                                       |
| ------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Portcove controller tag immutability        | Deny updates and deletion across the three tag prefixes, with no bypass.                                                   |
| Portcove controller tag creation            | Allow creation across those prefixes only to the existing repository owner, user ID `43177418`.                            |
| Portcove release state writer               | Allow updates to `portcove-release-inputs` and `portcove-production-coordinator-state` only to App `5632044`.              |
| Portcove release branch retention           | Deny creation, deletion and non-fast-forward updates on both state branches and `portcove-release-pause`, with no bypass.  |
| Portcove publication pause owner update     | Allow updates to `portcove-release-pause` only to the existing repository owner.                                           |
| Portcove release tag creation               | Allow creation of every `v*` tag, previews included, only to the repository owner.                                         |
| Portcove nightly tag immutability           | Deny updates and deletion of `nightly-*` tags to everyone except the repository owner. Creation stays open.                |
| Portcove release receipt tag immutability   | Deny updates and deletion of `portcove-production-prepared/*` and `portcove-production-prepared-source/*`, with no bypass. |
| Portcove release receipt tag creation       | Allow creation of those two receipt namespaces only to App `5632044`, the release state writer.                            |
| Portcove release receipt nested name denial | Deny creation of any name nested at any depth below a receipt name (`<receipt namespace>/*/**/*`), with no bypass.         |
| Portcove release receipt bare name denial   | Deny creation of the exact tags `portcove-production-prepared` and `portcove-production-prepared-source`, with no bypass.  |
| Portcove Pages pointer retention            | Deny deletion and non-fast-forward updates of `pages-state`, with no bypass. Creation and updates stay open.               |
| Portcove main tag denial                    | Deny creation of the tag `main`, with no bypass.                                                                           |
| Portcove legacy Pages freeze                | Deny updates, deletion and non-fast-forward updates of `gh-pages`, with no bypass. Created only by the explicit stage.     |

Protect main and Protect release tags continue as separate repository policies.
Protect release tags still denies updating or deleting any `v*` tag, with no
bypass, so a published version never changes. The release tag creation policy
comes from the owner decisions on #534 (2026-11-13 and 2026-11-14). Agents
acting through the owner's account share the owner's bypass. A `v*` tag run can
reach the updater key in the `release` environment, so no other writer may create
one. Nightly previews are signed from `main` and use `nightly-*` tags, which any
writer can create but which grant no key access: the `release` environment admits
only `v*` tags and `main`. Creation of `nightly-*` tags stays open because
GitHub refuses the GitHub Actions app as a bypass actor on a user-owned
repository, but only the owner can move or delete one, and publishing the
immutable release locks it. `--apply-release-rulesets` widens the earlier
policy, which excluded `v*-preview.*`, in place.
Preparation receipts are the allocation authority for application versions:
each `portcove-production-prepared/v<version>` tag and its
`portcove-production-prepared-source/<source commit>` tag name one raw
prepared commit. The owner decision on #1422 (2026-11-23) lets later commands
rely on that pair identity without re-reading every historical raw commit, on
the condition that nobody, the owner included, can move or delete a receipt.
Coordinator checkpoints create receipts in the same atomic ref transaction
that advances `portcove-production-coordinator-state`, which only App
`5632044` may update, so creation is limited to that App. GitHub matches each
pattern's `*` against one path component, which is exactly one receipt name.
`--check-release-rulesets` fails when either receipt policy is missing or
weaker. Every release consumer that relies on receipt pairs without re-reading
historical raw commits (admission, the coordinator, renewal and review
requests, site completion, the catalog coordinator and the Linux risk gate)
calls `requireReceiptTagProtectionPolicy` through its authenticated control
source before acting, and refuses when the isolated observer's ruleset
inventory lacks either policy, shows a weaker one, or the namespace has no
ratified receipt policy. Exact raw-commit verification remains at allocation
time, for the active reservation, and in the published-source proof.
Every coordinator checkpoint after an allocation re-asserts both receipts with
`beforeOid` equal to `afterOid` inside its signed atomic transaction, so the
immutability policy is applied only because GitHub accepts that same-object
assertion. A probe on 2026-11-23 (recorded on #1422) sent such an `updateRefs`
for a tag under the no-bypass "Portcove controller tag immutability" ruleset
(ID `27037961`, `update` and `deletion`), and GitHub accepted it without moving
the ref. The probe used the owner account's token rather than App `5632044`;
the ruleset has no bypass actor, so the rule applied to that caller the same
way. It did not re-test that a real move or deletion is refused.
Receipt-shaped names nested one or more levels deeper, such as
`portcove-production-prepared/v1.0.0/x`, are outside the one-component
patterns, and readers refuse a namespace that contains one (fail closed). The
owner decision on #1422 (2026-11-24) closes that denial of service: the
separate "Portcove release receipt nested name denial" policy denies creation
of `portcove-production-prepared/*/**/*` and
`portcove-production-prepared-source/*/**/*` to everyone, the writer App and
owner included. GitHub documents ruleset ref matching as Ruby `File.fnmatch`
with `FNM_PATHNAME`: `*` takes one path component, `**/` takes zero or more
whole components, and a trailing `**` acts as `*`. The patterns therefore need
a receipt-shaped component and at least one more, at any depth, and never
match a real receipt. The test matcher follows those documented semantics;
only a live creation probe confirms GitHub's evaluator. `--check-release-rulesets`
fails when this policy is missing or weaker (another enforcement, any bypass
actor, a missing pattern, an exclusion or a rule other than creation). Release
consumers do not require it through `requireReceiptTagProtectionPolicy`:
readers already fail closed on a nested name, and the two receipt policies keep
their exact form, so controllers pinned before this policy ignore it. Adding it
changes the complete ruleset inventory digest, so render held configuration
again as for any ruleset change. Settings tooling older than this policy
reports it as an unrecognized release ruleset.
A tag named exactly a receipt prefix, `portcove-production-prepared` or
`portcove-production-prepared-source`, matched none of those patterns, so any
writer could create one. Git cannot store a ref both as a name and as a
directory of names, so such a tag would block the creation of every receipt
below it. The owner decision on #1422 (2026-11-29) closes that gap: the
separate "Portcove release receipt bare name denial" policy denies creation of
`refs/tags/portcove-production-prepared` and
`refs/tags/portcove-production-prepared-source` to everyone, the writer App
and owner included. Both includes are exact refs: without `*`, `?` or brackets
`File.fnmatch` compares the whole name, so neither matches a real receipt such
as `portcove-production-prepared/v1.0.0`, a nested name, or the sibling
namespace by prefix. No such tag existed on 2026-11-29. Its stage follows the
nested-name denial and precedes every [Pages publication cutover](#pages-publication-cutover)
stage. `--check-release-rulesets` fails while it is missing or weaker (another
enforcement, any bypass actor, a missing or extra include, an exclusion or a
rule other than creation). Release consumers do not require it, the receipt
policies keep their exact form, and the unchanged readers apply its exact
includes only to the two bare names, so controllers pinned before this policy
are unaffected. Render held configuration again after applying it, as for any
ruleset change; settings tooling older than this policy reports it as an
unrecognized release ruleset.
The release planner also preserves the catalog admission branch fence for
`refs/heads/automation/catalog-admission-*`, which catalog admission owns
([daily port discovery](DAILY-PORT-DISCOVERY.md)). It recognises that ruleset
only in its exact reviewed shape (active, no bypass actor or exclusion, update
and deletion only, update fetch-and-merge disabled) and never creates, changes,
deletes or counts it toward a release policy. Any other shape stops the plan as
an unrecognized ruleset for review. The plan lists it under `preserved`.
`--check-release-rulesets` prints `Release rulesets match the contract (N
policies).`, where N counts every live repository ruleset, including Protect
main, Protect release tags and the catalog admission fence. It then prints
`Pending staged policies: ...` for each [Pages publication cutover](#pages-publication-cutover)
policy that does not exist yet. A pending one does not fail the check; a
present one in any other shape does.
`node scripts/release-receipt-validation.mts` is the read-only cutover check:
it verifies every existing pair against its source commit, prepared commit and
preparation intent and prints the covered inventory, its digest and every
discrepancy.
Release observers still bind complete inventory and branch observations.
Protected environments and controller admission still require exact appointments
and the original source and workflow identities.

### Settled migration

Coordinate the closed publication pause, all affected operations, and the
protected writer handoff through [#534](https://github.com/boburning/portcove/issues/534).
Ship compatible readers and identify the exact controller source that will use
them before changing the inventory. Keep the closed pause through the migration
and held-configuration readback.

Retain the complete live ruleset configuration, exact ref identities and
existence checks, including the existing version tags. Review the plan against
that preimage. An absent protected legacy tag stops consolidation of the tag
policies until its creation prohibition has an explicit replacement.

```bash
node scripts/repository-settings.mts --plan-release-rulesets
node scripts/repository-settings.mts --apply-release-rulesets <observation-from-reviewed-plan>
node scripts/repository-settings.mts --check-release-rulesets
```

Apply one stage at a time using the observation from the last reviewed live
plan. Read back the expanded state writer before retiring its duplicate and
the expanded retention rule before retiring its duplicates. Their removals
free slots for the separate immutable and creation policies. Read both tag
policies back and record their GitHub enforcement for disposable refs before
retiring exact legacy policies. Keep the full original
configuration and the per-stage output. After interruption or an uncertain
response, generate a fresh plan from GitHub and reconcile its actual changes
before resuming. The recovery sequence uses the verified shared coverage
within the 75-ruleset capacity.

Obtain fresh observations and render the current held configuration again via
its existing exact-source and purpose-specific appointment path. Prior
protection bindings and receipts retain their original inventory digest.
Record the successful exact successor appointment and fresh preflight before
any protected continuation.

### Appointing a successor

From the owning release operation, use `--check-release-rulesets` before the
owner creates the exact reviewed controller tag. The existing GitHub
`POST /repos/boburning/portcove/git/refs` operation creates only that ref at the
approved source SHA. Verify the returned and freshly observed Git ref, commit
identity, and permanent policy before binding the exact environment selectors
and rendering the held appointment. A creation bypass cannot update or delete
the ref because the independent immutability rule applies to the owner.
Existing scope, pause, review, authority and custody checks still govern each
appointment. The owner procedure requires zero ruleset writes per successor.

### Pages publication cutover

The [publication hosting design](design/PUBLICATION-HOSTING.md#6-owner-actions)
moves GitHub Pages from branch builds of `gh-pages` to GitHub Actions
deployments. Each step below changes live settings, so the lead runs it only
with the owner's authorization for that step, in this order, and keeps every
command's output. The three rulesets have no bypass actor, so the owner and
agents acting as the owner are bound too.

**O-H3, pointer and `main` tag rulesets.** These follow every release stage,
the receipt bare name denial included, one per apply, and use the same settled boundary as any release ruleset stage
(closed publication pause, no active release variables or release runs):

```bash
node scripts/repository-settings.mts --check-release-rulesets
node scripts/repository-settings.mts --plan-release-rulesets
node scripts/repository-settings.mts --apply-release-rulesets <observation>
# repeat plan and apply once more for the main tag denial
node scripts/repository-settings.mts --check-release-rulesets
```

Before O-H3 the check prints 14 policies and lists all three Pages policies as
pending. (Until the receipt bare name denial is applied, the check instead
fails with `Permanent release ruleset migration is pending` and the plan
proposes creating that policy.) The first O-H3 apply creates `Portcove Pages pointer retention`, the second
`Portcove main tag denial`; each apply prints the plan read back after the
write. Afterwards the check prints 16 policies and
`Pending staged policies: Portcove legacy Pages freeze.`

**Publishing pause around the switch.** Merges to `main` continue throughout
the cutover. For the minutes from O-H2a to O-H2b, only the workflows that
publish are paused, so no publication starts under one Pages source and writes
under the other. `scripts/pages-publishing-pause.mts` performs the pause.

- It checks every GitHub answer and fails closed on any failed or unreadable
  one. An unreadable run list never reads as an empty queue.
- Its record is a journal, saved atomically before every change. It holds
  each workflow's initial state, read when `pause` runs rather than taken from
  an earlier review. Each publisher it disables is recorded before the disable
  request, so a response lost after GitHub applied it never loses ownership.
  `resume` re-enables only the publishers in that journal, and enabling is
  idempotent.
- It counts runs in flight with one repository-wide list per non-completed
  status: 6 calls for every workflow at once, polled every 60 seconds. A wait
  is capped at 60 minutes (`--wait-minutes`), and a 30-minute wait costs about
  180 calls on the lead's 5,000-an-hour token (register PH-21). So the token
  cannot run out and leave publishers disabled mid-cutover. A list counts
  only when it is one complete page: every run its `total_count` reports, none
  twice. Runs move between pages as others complete, so a status that spans
  pages falls back to exact per-workflow counts and never reads as drained.
- At every transition it drains `pages-deploy.yml` and records the Pages
  source and `pages-state` tip as an epoch in the record.

| Workflow                                | During the switch                    | Why                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| --------------------------------------- | ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `catalog-publish.yml`                   | paused                               | Writes `gh-pages` (branch source) or `pages-state` (Actions source). Its CI-triggered, scheduled (05:13 and 17:13 UTC) and dispatched runs all stop.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `catalog-publish-after-observation.yml` | paused                               | It only dispatches `catalog-publish.yml`. Left enabled, its dispatches would fail red against the disabled workflow.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `nightly-preview.yml`                   | paused                               | Its feed step (through `app-release-build.yml`) writes `gh-pages` or `pages-state`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `nightly-preview-due.yml`               | enabled                              | It only dispatches `nightly-preview.yml` after green `main` CI (#9713). It reads the nightly's state first and treats a disabled nightly as a notice: it dispatches nothing and stays green, so it needs no pause. This differs from `catalog-publish-after-observation.yml`, whose dispatch would fail red. A dispatch accepted just before the pause disables the nightly starts a nightly run that the pause drains like any other. The pause's catch-up line is a manual run and always runs.                                                                                                                                                                                                                                                                                                                                                                   |
| `app-release.yml`                       | paused                               | A `v*` tag release writes the feed, as above.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `withdraw-release.yml`                  | paused                               | It writes withdrawn feeds, as above.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `application-update-production.yml`     | stays held, never enabled here       | Its own `github-pages` job (`pages: write`) is held separately (`disabled_manually`). The pause refuses to start unless that hold and an empty run queue are verified. It re-verifies both at every check and leaves the hold in place on success and on abort.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `pages-deploy.yml`                      | enabled, drained at every transition | A disabled workflow cannot be dispatched, and the lead dispatches the one intended reconcile after O-H4 (the first deployment). It still writes `pages-state` in several modes: reconcile (a deploy, or a legacy dry run, either of which may repair the pointer), `refresh` and pin-sync (`pages-maintenance` group), `restore` (`pages-catalog-restore`) and `genesis` (no group). Every transition therefore requires it drained, and checks the Pages source and `pages-state` tip below. Nobody dispatches `restore` or `genesis` in the window. A reconcile also starts when any producer run completes (`workflow_run`), seconds to minutes later. With the producers paused no new one starts. The reconcile of a producer run that finished just before or during the pause is waited for by `pause` and `check` (below), then drained like any other run. |
| `app-release-build.yml`                 | enabled                              | It runs only when called by `nightly-preview.yml` or `app-release.yml`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Every other workflow, `ci.yml` included | enabled                              | None writes `gh-pages`, `pages-state` or the `github-pages` environment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |

```bash
# before O-H2a: <rehearsal-commit> is the main commit the gate's clean rehearsal ran on
node scripts/pages-publishing-pause.mts pause --record pause.json --rehearsal-commit <rehearsal-commit>
# before O-H4
node scripts/pages-publishing-pause.mts check --record pause.json
# after the intended reconcile, before O-H2b: <tip> is the checkpoint that reconcile recorded
node scripts/pages-publishing-pause.mts check --record pause.json --after-switch --accept-tip <tip>
# after O-H2b (--accept-tip only for a tip the lead verified)
node scripts/pages-publishing-pause.mts resume --record pause.json [--accept-tip <tip>]
# after any abort, once the branch source serves again
node scripts/pages-publishing-pause.mts resume --record pause.json --abort [--accept-tip <tip>]
# then run exactly the "Catch-up:" lines resume printed
# read-only tag follow-up after restoration completed (pending or unread tags)
node scripts/pages-publishing-pause.mts tags --record pause.json
```

If `pause` stops partway (for example on a lost response), the lead runs
`resume --abort` with the same record: it re-enables only what the journal
owns.

`pause` does the following, and stops at the first failure:

1. It verifies each held writer: the writer reads exactly
   `disabled_manually` (the operator's explicit hold; `disabled_inactivity`
   or any other state stops the pause), and none of its runs is in `requested`, `queued`, `pending`, `waiting`, `action_required` or
   `in_progress`.
2. It records the initial state of every publisher and the `v*` tag
   snapshot.
3. For each active publisher it records the intent in the journal, then
   disables it and reads the state back. A disable that did not take stops
   the pause.
4. It waits until no publisher, held writer or `pages-deploy.yml` run is
   non-completed. Disabling does not cancel runs that are already going.
5. It runs the gate below and records the first epoch.

A publisher that was already disabled is left as it was, and `resume` leaves
it that way too.

`check` repeats the pause and gate verification and records an epoch. The
lead runs it at every settings transition: before O-H2a (the end of `pause`),
before O-H4 and before O-H2b.

**The controller and the Pages tip around each transition.**

- **Settled.** A producer run that completes starts its reconcile
  (`workflow_run`) seconds to minutes later. That can be after a drain read
  that found nothing in flight, so a drain alone does not protect the next
  settings change. The producers whose completion starts one
  (`catalog-publish.yml`, `nightly-preview.yml`, `app-release.yml` and
  `withdraw-release.yml`) are publishers, so once the pause has them disabled
  and idle, no producer run completes again. Right after the first read that
  verifies this, the pause records GitHub's own time, from the `Date` header
  of a rate-limit read that no limit counts, rounded up a second, as
  `producers_drained_at`. Every producer completion, of any run or attempt,
  precedes it. No run inventory is read, so pagination, attempts and
  completion order cannot hide one. A reconcile may then still start until
  `producers_drained_at` plus 10 minutes (PH-21), compared on GitHub's
  clock, never the local one.
  - `pause` waits out the quiet period after the drain.
  - A `check` inside the period fails and names the GitHub time at which it
    ends; the lead repeats the `check` then. A `check` on a record without the
    anchor records it, and the record keeps it even when the `check` fails.
  - An unreadable clock fails the step closed.
  - **Restart.** Whenever `pause` or a `check` sees a producer or held writer
    active or running, or a hold lost, it clears the anchor and saves the
    record. A `check` saves it even when it fails. The next confirmed drain
    takes a fresh anchor, so the full 10 minutes run again from after the last
    producer run.
  - A catalog run started with the job token dispatches its own reconcile
    before it completes (RELEASING, "Reconcile driver"). That reconcile
    therefore exists before the producers drain, and the drain below catches
    it.
  - Nobody re-runs a producer run in the window (a re-run would complete
    after the anchor). A re-run still in flight stops every `check`. One that
    completed between two checks is caught only by the tip read below.
- **Drained.** An epoch then requires no `pages-deploy.yml` run of any mode in
  `requested`, `queued`, `pending`, `waiting`, `action_required` or
  `in_progress`. This is read last, so a reconcile that appeared during the
  earlier reads is caught. A `check` that finds one fails rather than waiting;
  the lead lets it finish and repeats the `check`. A transient answer to one
  of these run lists (no response, 403, 429 or 5xx) is retried twice within
  the step, after 5 and 20 seconds; any other answer, or a third failure,
  fails the step closed (PH-21). Scheduled events in this repository arrive
  hours late or not at all, so no clock time is safe. The lead makes each
  settings change (O-H2a, O-H4, O-H2b) straight after a passing
  `check`, which verified that nothing is in flight and nothing is about to
  start from a completed producer run.
  - **A reconcile in between.** Something can still start between that
    `check` and the change: a scheduled reconcile, or a `workflow_run` event
    later than 10 minutes. The next transition's `check` catches it only in
    two ways:
    - if it is still running, by the drain;
    - if it moved the `pages-state` tip (a checkpoint or repair), by the tip
      read, and the lead reads its run like any other moved tip (below).

    A reconcile that completed in between without moving the pointer leaves
    no mark in the pointer. For example, a deploy can serve content and then
    fail before its checkpoint. A run listing cannot prove that none ran: a
    re-run keeps its run's creation time, and the controller has more runs
    than one listing holds. So before each settings step, the lead
    establishes the interval since the previous `check` from complete
    sources, and treats anything not established as a hold on that
    protected transition:
    - **Served content.** Every run of the `deploy` job, in any attempt, runs
      in the `github-pages` environment and creates a deployment there,
      whether or not it served anything. Every branch build does as well. List
      them newest first:
      `gh api 'repos/boburning/portcove/deployments?environment=github-pages&per_page=100'`.
      Read every one created in the interval, following pages until an entry
      predates it. A deployment beyond the one intended reconcile's holds the
      step until the lead reads the run that made it. One that served
      content, or that cannot be traced to a readable run, stops the cutover
      for investigation on #1422. A page that cannot be read holds the step.
    - **Pointer writes.** The `check` tip read covers them: checkpoints,
      repairs and refresh records all move `pages-state`.
    - **Runs still running.** The `check` drain covers every non-completed
      status.
    - **Runs created in the interval.** List them with
      `gh run list --workflow pages-deploy.yml --created ">=<previous check time, UTC>" --limit 200`.
      The list is complete only with fewer rows than `--limit`. Read each run
      beyond the one intended reconcile. A failure, or a run that cannot be
      read, stops the cutover for investigation on #1422.

- **Source.** Before O-H4 the Pages source must read `legacy`; with
  `--after-switch` it must read `workflow`. A mismatch stops the step.
- **Tip.** The `pages-state` tip must equal the previous epoch's tip. A
  scheduled legacy dry run can record a checkpoint or repair the pointer, and
  the intended reconcile after O-H4 records its checkpoint. A moved tip stops
  the step until the lead reads the run that wrote it and passes that exact tip
  with `--accept-tip`. The lead accepts only the intended reconcile, the
  flip-back checkpoint or a scheduled reconcile whose log shows a checkpoint
  with no repair. A repair (`Alarm on a repaired pointer`) or a write by any
  other mode stops the cutover for investigation on #1422.
- **The one intended reconcile.** After O-H4, the lead dispatches
  `gh workflow run pages-deploy.yml --ref main` once, then waits for it to
  finish. Its `deploy` job deploys the verified tip and records a checkpoint.
  `check --after-switch --accept-tip` then binds that checkpoint as the
  expected tip before O-H2b.

`resume` does the following, and stops at the first failure before it
enables anything. Each completed enable is journaled. A retry after an
interrupted `resume` skips the publishers already restored, even if an operator
has placed a separate hold on one since. It also skips the gate and the epoch,
because the transition was already committed. Once restoration completes,
`resume` refuses, and only the read-only `tags` command follows up. That
command never enables a workflow or repeats a catch-up line.

Each enable is journaled as intent before its request. It is recorded as
restored only after its read-back, and before any other read. If the request
or its read-back fails, the outcome is uncertain: the enable may have applied,
and an operator may have placed a hold since. A retry then refuses until the
lead reads that workflow's state and reruns with either option:

- `--pending restored` counts it as restored and leaves its state alone;
- `--pending retry` enables it again.

1. It validates the journal: every publisher and held writer has an initial
   state, and the pause owns only publishers that were `active` when it
   began.
2. It requires each held writer's exact recorded state and an empty queue. Each
   publisher the pause does not own must keep its initial state, and no
   publisher may have a run in flight.
3. A forward `resume` requires the Actions source and a passing gate. A
   `resume --abort` requires the branch source; there, an invalidated or
   inconclusive gate is a warning, and the pre-switch gate is repeated before
   the next attempt.
4. It drains `pages-deploy.yml` and verifies the tip as above.
5. It re-enables only the publishers in the journal that are not yet
   restored, reads each one back and journals it, then re-verifies the held
   writer. The `v*` tags are read just before and just after the exact
   `app-release.yml` enable:
   - The disabled interval for release tags is proven only from the confirmed
     `app-release.yml` disable, when `pause` reads the tags again, or from the
     start of the pause if it was held before. The interval lasts until its
     enable.
   - A tag that appeared inside that interval belongs to the disabled window,
     because its push event was dropped.
   - Any other delta tag is ambiguous:
     - a tag pushed before the disable was confirmed;
     - a tag present only after the enable;
     - every tag, when the pause stopped before the disable was proven.
6. It saves that tag delta and the catch-up lines as the completed
   restoration, prints the catch-up lines once, and reconciles each tag:
   1. It peels an annotated tag to its commit.
   2. It waits until that exact commit's `app-release.yml` push run reaches a
      terminal state. For an ambiguous tag with no run yet, it waits up to two
      minutes for one to appear.
   3. Whatever the run says, it reads back the release and the feed of the
      tag's own channel
      (`https://boburning.github.io/portcove/updates/<channel>/latest.json`).
      A build can fail a final check after it has published both.

   Each tag gets one verdict:
   - `published`: the run succeeded, the release has assets, and the feed
     names the version.
   - `pending`: the run was still going at the deadline. Read it again later.
   - `check`: the lead reads it before deciding anything. This covers five
     cases:
     - the release and the feed are published but the run is red or absent;
     - only one of the release and the feed shows the version;
     - the run succeeded but nothing is published;
     - an ambiguous tag has no visible run;
     - the feed or another answer was unreadable.
   - `recover`: the feed was read, neither the release nor the feed shows the
     version, and either the run concluded unsuccessfully or the tag belongs
     to the disabled window and has no run. For a failed
     run, read its log and re-run it. For a missing run, take owner recovery:
     re-push the tag where the version-tag rulesets allow it, or tag the next
     version.

   Every verdict except `published` prints `::error`, and `resume` (or
   `tags`) exits with status 2. Run `tags` again for `pending` or ambiguous
   tags.

7. It prints a `Catch-up:` dispatch only for a catalog or nightly publisher it
   re-enabled. A publisher held before the pause gets none.

**The rehearsal gate, bound to live `main`.**

- Each catalog run executes the workflow from `main`'s head and the scripts of
  the newest CI-green commit (source skew, see
  [RELEASING](RELEASING.md#pages-hosting-generations-and-pages-state)).
- Merges during the window move both forward, and both already contain
  #9551 and #9606.
- A merge that touches the reviewed paths invalidates the pre-switch
  rehearsal. They are `pagesPaths` in `scripts/pages-publishing-pause.mts`:
  the Pages workflows and action, `.node-version`, `package.json`,
  `pnpm-lock.yaml`, and the whole import closure of `scripts/pages-site.mts`.
  The closure includes `catalog-publish.mts`, `catalog-publication-pins.mts`,
  `release-canonical.mts`, `runtime-values.mts` and `app-release.mts`
  (`feed-write`, `withdraw`). A test derives the list from the import graph,
  so it cannot drift.
- The lead announces a freeze on exactly those paths on #1422 for the window.
  Other merges continue.
- The gate in `pause`, `check` and `resume` reads live `main` from the API, not
  a local `origin/main`. It then fetches that exact commit and reads its
  history locally, so the lead runs the script from a full clone. Live `main`
  must descend from the rehearsal commit.
- The gate fails on any commit between the rehearsal commit and live `main`
  that touched a reviewed path.
  - It reads every commit in the range with no path filter
    (`git log --full-history -m --no-renames`). A path-limited log would
    simplify away a merged topic that changed a path and then restored it.
  - Merges count against each parent, and renames name both paths.
  - A change that was later reverted still counts, which a net comparison
    would miss.
  - It costs one API call for any number of paths.
- Any unreadable answer makes the gate inconclusive, and that never counts as
  a pass. It stops `pause`, `check` and a forward `resume`; only
  `resume --abort` under the branch source proceeds past it.
- If the gate fails before O-H4, the lead aborts with `resume --abort` and
  repeats the pre-switch gate before the next attempt.
- If it fails after O-H4 (`check --after-switch`), the lead takes the
  flip-back below, then `resume --abort`.
- Re-runs of producer attempts that started before the Pages workflows merged
  (#9551) stay forbidden at any time, because they carry the old workflow and
  push `gh-pages` directly.

**What the pause delays.**

- **CI-triggered catalog runs.** A `workflow_run` trigger that fires while
  `catalog-publish.yml` is disabled is dropped, not queued. Nothing is lost:
  every catalog run publishes the newest CI-green `main`, so the catch-up
  dispatch `resume` prints publishes everything merged meanwhile.
- **Scheduled runs.** Scheduled events here arrive hours late or are
  dropped, so the window is not chosen by the clock. The pause verifies that
  nothing is in flight at every transition, and a scheduled run whose event
  arrives while its workflow is disabled is dropped. `resume` always prints
  the nightly catch-up line for a nightly it re-enabled. A dispatch is
  harmless when a preview already exists, because the nightly does nothing
  when the newest `main` commit is already tagged.
- **Tags.** Tag creation is owner-only, so the owner pushes no `v*` tag in the
  window. `resume` reconciles any tag that appeared anyway (above).
- **Withdrawals.** These are owner-dispatched and wait for the window to end.

**Abort with the publishers paused.**

- **Before O-H2a:** run `resume --abort`. Nothing changed.
- **After O-H2a, before O-H4:** the environment still admits `main`.
  1. Remove that admission through the owner route: the O-H2a abort,
     `gh api -X DELETE repos/boburning/portcove/environments/github-pages/deployment-branch-policies/<main-policy-id>`.
     Then `--check-pages-cutover` must print `Pages cutover stage: legacy.`
  2. If the owner keeps O-H2a for a later attempt instead, record that staged
     state, with its secret exposure (S3e), on #1422.
  3. Run `resume --abort`.
- **After O-H4:** keep the publishers paused through the whole flip-back.
  1. Sync `gh-pages` with `PORTCOVE_PAGES_EVIDENCE_BUDGET` set.
  2. Apply O-H4r and read it back.
  3. Dispatch `pages-deploy.yml` with `evidence_budget` until its dry run
     reports `equals gh-pages` and records a checkpoint. This is the existing
     equal, budgeted dry-run gate in
     [RELEASING](RELEASING.md#pages-hosting-generations-and-pages-state).
  4. Only then run `resume --abort --accept-tip <tip>`, where `<tip>` is
     the `pages-state` commit that checkpoint recorded.

**Environment and source steps.** The Pages cutover modes read
`GET /repos/boburning/portcove/pages` and
`GET /repos/boburning/portcove/environments/github-pages/deployment-branch-policies`
and classify the observed stage from the Pages `build_type` and source and the
environment's branch policies:

| Stage          | Pages source                   | Environment branch policies |
| -------------- | ------------------------------ | --------------------------- |
| `legacy`       | `legacy`, `gh-pages` at `/`    | `gh-pages`                  |
| `O-H2a`        | `legacy`, `gh-pages` at `/`    | `gh-pages` and `main`       |
| `switched`     | `workflow`                     | `gh-pages` and `main`       |
| `O-H2b`        | `workflow`                     | `main`                      |
| `unrecognised` | anything else, or other branch | the check exits non-zero    |

Tag policies on the environment, such as one left by the retired application
controller, are listed under `tagPolicies`, never decide the stage and are never
changed; an apply fails if they differ afterwards. `--plan-pages-cutover` prints the
observed stage and the exact requests of every step allowed from it.
`--apply-pages-cutover <step>` refuses any other starting stage, sends the
step's requests, reads both settings back and prints the classified stage; it
fails unless the expected stage is observed.

```bash
node scripts/repository-settings.mts --check-pages-cutover    # expect: Pages cutover stage: legacy.
node scripts/repository-settings.mts --apply-pages-cutover O-H2a
node scripts/repository-settings.mts --apply-pages-cutover O-H4
node scripts/repository-settings.mts --apply-pages-cutover O-H2b
```

| Step    | From                  | Request                                                                                                                                 | Read back  |
| ------- | --------------------- | --------------------------------------------------------------------------------------------------------------------------------------- | ---------- |
| `O-H2a` | `legacy`              | `POST .../environments/github-pages/deployment-branch-policies` `{"name":"main","type":"branch"}`                                       | `O-H2a`    |
| `O-H4`  | `O-H2a`               | `PUT .../pages` `{"build_type":"workflow"}`                                                                                             | `switched` |
| `O-H2b` | `switched`            | `DELETE .../environments/github-pages/deployment-branch-policies/<gh-pages policy id>`                                                  | `O-H2b`    |
| `O-H4r` | `switched` or `O-H2b` | `POST` the `gh-pages` branch policy if absent, then `PUT .../pages` `{"build_type":"legacy","source":{"branch":"gh-pages","path":"/"}}` | `O-H2a`    |

After O-H4, confirm that the first workflow deployment serves the expected
generation before O-H2b. Each apply ends with `Pages cutover stage: <stage>.`
Equivalent single requests with the GitHub CLI, followed by
`--check-pages-cutover` as the read-back, are:

```bash
gh api -X POST repos/boburning/portcove/environments/github-pages/deployment-branch-policies -f name=main -f type=branch
gh api -X PUT repos/boburning/portcove/pages -f build_type=workflow
gh api -X DELETE repos/boburning/portcove/environments/github-pages/deployment-branch-policies/<gh-pages-policy-id>
```

**O-H5, legacy Pages freeze.** Only after the switch is complete (M6), and
never proposed without the explicit stage:

```bash
node scripts/repository-settings.mts --plan-release-rulesets --stage legacy-pages-freeze
node scripts/repository-settings.mts --apply-release-rulesets <observation> --stage legacy-pages-freeze
node scripts/repository-settings.mts --check-release-rulesets
```

The stage reads the Pages API, binds its `build_type` into the observation, and
refuses unless it is `workflow` or while any earlier stage is pending. The
check then prints 17 policies and no pending policy.

**O-H4r, flip back.** Nothing removes the freeze automatically. If the freeze
exists, the lead removes it first, only with the owner's authorization for the
flip-back, then reads the inventory back:

```bash
gh api repos/boburning/portcove/rulesets --jq '.[] | select(.name == "Portcove legacy Pages freeze") | .id'
gh api -X DELETE repos/boburning/portcove/rulesets/<id>
node scripts/repository-settings.mts --check-release-rulesets  # 16 policies; the freeze is pending again
```

Then the lead pushes the one sync commit of the verified tip to `gh-pages`, and
runs `--apply-pages-cutover O-H4r`, which reads back `O-H2a`: Pages builds from
`gh-pages` at `/` again and both branch policies are present. Removing `main`
from the environment is the separate undo of O-H2a.

## Release protections

Release finalization on 2026-09-05 enabled repository release immutability using
`PUT /repos/boburning/portcove/immutable-releases` (204), then confirmed
`enabled: true`, `enforced_by_owner: false` through GET. Before the change, GET
returned `enabled: false`. These calls used GitHub CLI 2.98.0 and REST API
version `2026-03-10` under the owner's explicit finalization authorization.
See [GitHub's immutable-release API](https://docs.github.com/en/rest/repos/repos#enable-immutable-releases).

The effective repository ruleset **Protect release tags** targets
`refs/tags/v*`, with active enforcement, update and deletion restrictions,
no exclusions, and no bypass actors. Its observed API identity is
[22334556](https://github.com/boburning/portcove/rules/22334556).
The inherited-inclusive ruleset listing previously contained only Protect main.
The new rule has no creation restriction, so the approved initial tag can be
created through the ordinary owner workflow. The existing branch ruleset,
required checks, and its PR-only bypass remain unchanged. No trial tag was used.
See [GitHub's ruleset protections](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets).

Re-read both settings before tagging and publication. The existing
`repository-settings.mts --check` covers the branch/private-reporting contract;
it does not verify these release settings. Inspect the inherited-inclusive
ruleset list and each applicable tag rule separately, preserving stronger rules.
Do not add update/deletion bypasses or weaken branch rules to publish.

The intended flow is draft, attach all assets, review, then publish. Drafts
remain mutable. Enabling the repository setting does not retrofit historical
releases or prove that a particular release is immutable: verify that release
and its attestation after authorized publication. No tag or release was created
while applying these settings.
