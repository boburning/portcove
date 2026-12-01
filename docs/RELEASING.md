# Releasing Portcove

## Current release process

The owner set this process on [#534](https://github.com/boburning/portcove/issues/534#issuecomment-6864263340)
on 2026-11-13. It replaces the unattended release engine recorded in the
[historical runbook](archive/retired-release-engine.md).
Releases do not depend on AI review.

A `v*` tag on protected `main` is the release decision. Only the owner or an
agent acting through the owner's account can create `v*` tags.
[`app-release.yml`](../.github/workflows/app-release.yml) classifies the tag and
confirms that the commit is on `main` and that its `CI` run succeeded. It then
calls the shared jobs in
[`app-release-build.yml`](../.github/workflows/app-release-build.yml), which:

1. Refuse inputs that disagree with the version's channel, tag or signing
   environment.
2. Read the [application release profile](../scripts/app-release.mts) at the
   selected source commit. Stamp the version, then build the Windows NSIS installer, Linux AppImage,
   and universal macOS app and DMG. Sign the updater assets with the Tauri
   updater key. macOS builds are ad-hoc signed. Build and smoke-test standalone
   CLI archives from the same source and version for Windows x86-64, Linux
   x86-64, and both Apple Silicon and Intel macOS.
3. Check the complete asset set before publishing the immutable GitHub Release.
   Generate the download chooser from the same profile and the uploaded asset
   inventory when publishing the draft. Recheck the published inventory before
   writing the updater aliases from its signatures. `SHA256SUMS` covers the Desktop packages, updater payloads and
   signatures, and standalone CLI archives.
4. Write `latest.json` to `updates/<channel>/latest.json` of the served site.
   Older feeds are never overwritten by a lower version. The live Pages source
   selects the route ([Pages hosting](#pages-hosting-generations-and-pages-state)):
   a push to the `gh-pages` branch, or a new generation on `pages-state` that
   `pages-deploy.yml` deploys.

| Tag                       | Channel          | Feeds updated         | Approval                   |
| ------------------------- | ---------------- | --------------------- | -------------------------- |
| `vX.Y.Z-preview.N`        | Preview (opt-in) | preview, beta alias¹  | none                       |
| `nightly-X.Y.Z-preview.N` | Preview (opt-in) | preview, beta alias¹  | none; built from `main`    |
| `v0.Y.Z`                  | Beta (default)   | beta, preview         | none                       |
| `v1.Y.Z` and later        | Stable           | stable, beta, preview | owner, on `release-stable` |

¹ See [interim Beta alias](#interim-beta-alias).

Previews are pre-releases of the _next_ version, for example
`0.2.0-preview.1`. That keeps them above every earlier release in SemVer order.
`v*` and `nightly-*` tags name versions in the same sequence. Every new release
must be newer than both, so `0.1.0` can follow `nightly-0.1.0-preview.3`.

If your checkout matches the current `origin/main` and has no uncommitted
changes, run the release command:

```sh
PORTCOVE_RELEASE_NOTES_FILE=notes.md just release 0.1.1
```

The command requires a clean checkout of the exact `origin/main` commit. It also
requires a successful `CI` run on that commit. The version must be greater than
every existing `v*` and `nightly-*` release version. If these checks pass, the
command pushes an annotated tag. The tag message becomes the release notes.

If the owner asks an agent to "review and release X.Y.Z", the request authorizes
the release. Review changes since the last tag. Write the notes. Run the same
command. Only Stable waits for the owner's approval on the
`release-stable` environment.

**Before calling a Beta release supported** on a platform, record its install
evidence, an installed update from the previous version, and preserved saves on
the owning issue. macOS stays labelled experimental until someone confirms a
physical first launch through System Settings → Privacy & Security → Open Anyway.
Windows users see SmartScreen's "More info → Run anyway" step because the
installers have no Authenticode signature yet.

**Who can reach the updater key.** Both environments hold the same updater key,
because installed clients trust exactly one key. A run on a tag executes the
workflow file at the tagged commit, so the environments admit only refs whose
code is reviewed or owner-chosen. The `release` environment admits `v*` tags and
`main`. `release-stable` admits `v*` tags and also needs the owner's approval.
The `release` environment admits a run on `main` whatever event started it. So
the workflow-shape test in `scripts/app-release.test.mts` refuses any workflow
except `app-release-build.yml` that selects `release` or `release-stable`, any
caller of `app-release-build.yml` except `app-release.yml` and
`nightly-preview.yml`, and any external reusable workflow. It also requires the
signing job to restore no package cache. Both callers pass `secrets: inherit`,
because GitHub gives a called workflow its environment's secrets only when the
caller passes them.
The shared build references only the two signing secrets, in its signing step,
so the repository's other secrets never reach the build.
Rulesets let only the owner create `v*` tags, and no one can move or delete one.
Anyone with write access can create a `nightly-*` tag, but such a tag grants no
key access. Only the owner can move or delete one, and only a `nightly-*` tag
that names a preview version counts as an existing version, so a stray
`nightly-9.9.9` cannot block releases. The `release-stable` approval guards Stable against anything that is
not the owner or acting as the owner. It is not a boundary against the owner's
own account, which agents use.

For a preview, run `node scripts/app-release.mts next-preview` in a checkout
with up-to-date release tags to find the next available version. The first
preview tag already exists. If a publish
step fails after the GitHub Release exists, re-run the failed jobs. The publish
job continues only when the release's asset set is identical.

**Nightly previews.** [`nightly-preview.yml`](../.github/workflows/nightly-preview.yml)
runs on `main` when one of three things starts it (owner decision 2026-12-01,
[#9713](https://github.com/boburning/portcove/issues/9713)):

- **Green CI.** When a `CI` run for a push to `main` succeeds,
  [`nightly-preview-due.yml`](../.github/workflows/nightly-preview-due.yml)
  dispatches the nightly with `started_by: ci-due`, but only when the newest
  `nightly-*-preview.*` tag is at least 20 hours old. The dispatcher only
  dispatches: its one job holds `actions: write`, checks out no code and reads
  tag dates from the public repository without a token. When the nightly is
  disabled, for example by the publishing pause, it dispatches nothing and
  posts a notice.
- **Schedule.** The daily 05:37 UTC schedule is a backstop. GitHub delivers this
  repository's schedules 4–13 hours late, so on a day with no green push to
  `main` (no pushes, or red CI) the late schedule starts the preview.
- **By hand.** A manual run on `main` with `started_by` left empty always
  runs, as before. This includes the publishing pause's catch-up line.

A `ci-due` run and a scheduled run first check the same 20-hour gate in the
nightly's `due` job. The check runs inside the nightly's concurrency group, so
of two queued dispatches the second reads the tag the first one pushed. A late
schedule after a CI-started preview does nothing. An unreadable or future-dated
tag list starts no preview: a `ci-due` run and the dispatcher warn, and the next
green `CI` run asks again; a scheduled run fails, which files the failure report.

The gate's clock is the **newest attempt**, the date of the newest
`nightly-*-preview.*` tag. It is not the last verified delivery (owner decision
on #9713). `prepare` pushes the tag before anything is built. So when the build,
the release or the Pages step fails after the tag, later green `CI` runs and the
schedule do nothing until that tag is 20 hours old. The delivered preview can
then be up to about 40 hours old before the next automatic attempt: 20 hours
until the failed attempt, then 20 more. There is no automatic retry. To recover
sooner:

- re-run the failed run's failed jobs, which publishes the same tagged version;
  or
- start Nightly preview by hand, which always runs and tags the next version at
  the newest CI-green commit.

A `ci-due` run is started with the job token, so its completion raises no
`workflow_run`. Two consequences:

- **Attempt clock.** The dispatcher has its own attempt clock as well as the
  tag gate. It dispatches nothing while any nightly it dispatched (as
  `github-actions[bot]`) was created in the last 20 hours, whatever that run's
  status or conclusion. A nightly that fails before `prepare` pushes its tag,
  such as a broken script or a missing branch, therefore runs at most once per
  20 hours. An unreadable run list dispatches nothing. A manual run always runs,
  and the schedule passes only the tag gate.
- **Failure reporting.** On every admitted green `CI` run, the dispatcher
  reads the nightly runs created in the last 48 hours (`REPORT_WINDOW_HOURS`).
  The attempt clock keeps this to at most three of its own runs. It dispatches
  the failure reporter with the run ID of each run that meets all of these:
  - `github-actions[bot]` dispatched it;
  - it concluded `failure`, `cancelled`, `timed_out` or `startup_failure`;
  - its `prepare` job ran (was not skipped). A `startup_failure` has no jobs
    and is reported anyway;
  - no later nightly run of any kind, nor a later attempt of itself, succeeded
    with `prepare` run. Such a run counts as recovery even when it found no new
    commit to publish.

  What follows from these rules:
  - **No masking.** A newer run that its own gate skipped also concludes
    `success`, but it cannot hide an earlier failure. This happens when two
    green `CI` runs dispatch at nearly the same time: the first tags and fails,
    and the queued second reads that tag and skips.
  - **Replaced runs are not reported.** A pending `ci-due` run that GitHub
    replaced in the concurrency group ends `cancelled` with no jobs, so it is
    not a failure.
  - **Repeat bound.** The reporter is dispatched again on each green `CI` run
    until a later real success exists or the run leaves the 48-hour window. Its
    markers keep that to one issue per run.
  - **Read failures.** Each candidate is handled on its own. A failed read or
    dispatch only warns; the report then waits for the next green `CI` run.
  - **Re-run race.** If a person starts a re-run between the dispatcher's read
    and the reporter's read, that reporter run fails red: it refuses a run that
    is no longer completed. The next green `CI` run reads again.

- **Reconcile.** No `workflow_run` reconcile follows it. Under the GitHub
  Actions source its own `pages` job deploys. When that job fails, or under the
  branch source, the next producer run's reconcile (or the six-hourly
  schedule) deploys the feed the run wrote.

Each nightly run walks
back up to 100 first-parent `main` commits and picks the newest one whose newest
`CI` push attempt succeeded. One API page covers up to 100 completed `main`
push runs. A second page covers up to 100 recent runs from the same workflow,
branch and event so a completed run can qualify before GitHub's status filter
returns it. The selector reconciles exact run and attempt identities. A conflict
or an unfinished attempt that supersedes an observed success stops selection
if the first-parent walk reaches that commit before finding an eligible one.
It does nothing when the newest `main` commit already carries a `v*` or
`nightly-*` tag, when it reaches a tagged commit before a CI-green one, or when
none of those commits is CI-green.
Otherwise it pushes one annotated `nightly-X.Y.Z-preview.N` tag at the chosen
commit with `GITHUB_TOKEN`. Then it builds,
signs and publishes exactly that commit through the shared jobs, in the
`release` environment, which admits the run because its ref is `main`. The
release and feed version is `X.Y.Z-preview.N`, and asset names carry only the
version.

- **Version:** a pre-release of the patch after the newest release, or of the
  chosen commit's `Cargo.toml` workspace version when that is higher or nothing has been
  released. N is one more than the highest existing `v*` or `nightly-*` preview
  of that version. `node scripts/app-release.mts next-preview` prints the
  version for the checked-out workspace, which is the nightly's version unless the
  chosen commit predates a workspace version bump.
- **Notes:** the tag message lists the commits since the previous `v*` or
  `nightly-*` tag. At signs are replaced so that subjects cannot mention anyone.
- **Tag integrity:** the publish job refuses a `nightly-*` tag that no longer
  points at the built commit. Publishing the immutable release locks the tag.
  Right before creating any release, the publish job refuses if another `v*` or
  `nightly-*` tag on the remote already names the same version, for example an
  owner tag pushed while a nightly was building.
- **Failures:** if a build or publish job fails, re-run the failed jobs. A full
  re-run skips the already tagged commit, and the next nightly with new commits
  takes the next N.

**Failed-nightly reporting.** [The failure reporter](../.github/workflows/nightly-failure-report.yml)
listens for completed Nightly preview runs independently of the build jobs.
A CI-started (`ci-due`) nightly raises no such event, so `nightly-preview-due.yml`
dispatches the reporter with its run ID (see above). That dispatch reports only
a completed, unsuccessful `nightly-preview.yml` run of this repository's `main`,
and refuses any other run.
A failure or cancellation creates a GitHub issue assigned to the repository
owner. It records the triggering attempt, workflow commit, job outcomes and
available failure evidence. Each further failed attempt adds one comment to
the same issue and reopens it if needed. The original report and manual
diagnosis stay in the issue body. GitHub delivers assignment notifications
according to the owner's notification settings.

Job outcomes link to the relevant logs and annotations. The report identifies
a known hosted-runner acquisition failure when GitHub supplies that annotation.
It reads metadata only and has no checkout, signing inputs or release write
permission. If job metadata is unavailable, the issue still records the run
and attempt. A successful attempt creates no failure report. Verify the
release assets and Preview feed before closing a failure issue.

**Withdrawing a release.** The owner runs
[`withdraw-release.yml`](../.github/workflows/withdraw-release.yml) from `main`
with a `version` such as `0.1.1` and an optional `replacement_note`. The job runs
only when the owner both started and re-ran it (`github.actor_id` and
`github.triggering_actor`). This check is a process guard, not a security
boundary. Repository writers can already edit releases and push `gh-pages`, and
they could run a changed copy of the workflow from a branch. The workflow:

1. Requires a published release of that version, tagged `v<version>` or
   `nightly-<version>`.
2. Adds the version to `updates/withdrawn.json` of the served site (on
   `gh-pages`, or in a new generation that is deployed before step 4).
3. Repoints each feed that serves a withdrawn version to the newest published,
   non-withdrawn release that channel accepts (Preview: any; Beta: any
   non-pre-release, or the newest preview while no Beta or Stable release has
   been published; Stable: 1.0.0 and later). A candidate without all four
   updater signatures is skipped for the next older one. If no release
   qualifies, it deletes that feed.
4. Prefixes the release notes with "⚠️ Withdrawn — do not install." and the
   note. If the release was Latest, the newest non-withdrawn Beta or Stable
   release becomes Latest.

Tags, releases and assets are never deleted. The shared publish job never writes
a feed for a withdrawn version, so re-running a release cannot bring the version
back. Re-running the withdrawal is safe. Installed clients only update to a
version higher than their own. Clients already on a withdrawn version stay on it
until a fix release with a higher version ships.

<a id="interim-beta-alias"></a>
**Interim Beta alias (#1422).** Every released build checks the Beta feed by
default, but no Beta release exists yet. Until one does, a preview publication
also writes the Beta feed, so default installations learn of new previews.

- The publisher writes Beta from a preview only while no `v*` tag names a Beta
  or Stable version, and only if the Beta feed is missing or serves a preview.
- The first Beta release replaces the alias. After that, previews never write
  the Beta feed again.
- The Beta file is a byte-identical copy of the Preview feed, with the same
  signatures. Installed clients accept it because they only require a higher
  version signed by the updater key.
- A nightly never tags a commit from before this rule, because that commit's
  build would refuse the new feed list after the tag exists.
- The alias ends at the first Beta or Stable _tag_, not its publication. If
  that release run fails, the Beta feed stays on the last aliased preview. If
  the only Beta is later withdrawn, the Beta feed is removed. Either way,
  previews never refill it, so default-channel players get no newer version
  until a Beta release publishes.
- The compact listing cutover (#8619) starts only after the first alias
  publication, confirmed by reading `updates/beta/latest.json`
  ([cutover runbook](SIGNED-CATALOG.md#cutover-runbook)).

**Operator steps:** none. Once the change is on `main` and its `CI` run has
succeeded, the next nightly preview writes both feeds. To publish sooner, start
Nightly preview by hand on `main` after that `CI` run succeeds. Then check that
`https://boburning.github.io/portcove/updates/beta/latest.json` and
`.../updates/preview/latest.json` name the same version.

**Rollback:** do not revert the change. A revert changes the feed list the
nightly sends, so a nightly that picks an older commit would fail after
tagging. Instead, change `scripts/app-release.mts` so that `feedAccepts` refuses a
preview on Beta and `replacementCandidates` offers Beta no preview. Merge that
through normal review. Later previews then write only the Preview feed, and a
withdrawal no longer puts a preview on Beta. The Beta file keeps its last preview until a Beta
release replaces it or a withdrawal repoints it. Deleting that file from
`gh-pages` makes default installations stop finding updates again, so that
needs the owner's decision.

**Updater key.** Minisign key ID `F92BD3EA87BB77B0` is held in the `release`
and `release-stable` environments, and the owner keeps an offline backup. If
the key is lost, installed clients cannot be updated. Never rotate it without a
transition release signed by the old key.

**Catalog publication.** [`catalog-publish.yml`](../.github/workflows/catalog-publish.yml)
signs the official catalog bundle in `release/catalog-publication/bundle` and
publishes the complete catalog TUF repository to `gh-pages/catalog/`. Installed
clients verify it against the root compiled into the app
(`crates/portcove-core/catalog/official-definition-root.json`). The owner
decided this on 2026-11-15 (#534), and there is no review gate.

- **Triggers:**
  - A green `CI` push on `main` publishes when the signed bundle inputs change,
    the [public browse inputs or renderer](PUBLIC-CATALOG.md) change, or the
    published timestamp expires within 12 hours. It also publishes when the
    newest scheduled `maintenance-inventory` run retained a game-media receipt
    after the prior publication was planned (`catalog-publish.mts
    media-pending`), so new hero art and screenshots do not wait for the
    renewal. That adds about one signing run and Pages deploy a day (the
    inventory runs daily). Unchanged inputs outside the renewal window skip
    publication. A receipt that completed before the planning time but was not
    read by that run (for example, it finished during the run) waits for the
    renewal, as before.
  - A scheduled or push observer run that produced a catalog observation
    handoff dispatches the publisher with `observation_coalesce`
    (`catalog-publish-after-observation.yml`; the observer itself keeps
    read-only authority). That run publishes when the CI-push conditions hold or
    the published timestamp is about four hours old (it expires within 20
    hours, about 3 h 50 min after planning), or a game-media receipt is pending
    as above, so completed observations are published within about four hours of
    collection on a quiet `main`; this trigger adds at most about six signing runs
    a day, and only when nothing else published. Clients receive them at their
    next scheduled catalog refresh (about every twelve hours). The run name says
    `observation`. Because a newer queued run replaces a pending one, confirm
    that an owner activation dispatch actually ran.
  - The schedule (05:13 and 17:13 UTC) and a manual run always re-sign. This
    renews the timestamp, which lasts 1 day, and the snapshot, definitions and
    policy roles, which last 7 days.
  - Every trigger uses the same bounded CI run reads as nightly previews and
    selects the newest CI-green first-parent `main` commit. A rerun of an older
    CI run follows the current selection.
- **Readback receipt:** after the public timestamp and browse pages match, the
  same publisher can retain a seven-day receipt. It verifies the exact live
  index and the affected immutable targets, records previous and published
  hashes and revisions, and distinguishes definition changes and retained index
  rebinds from descriptive refresh and metadata renewal. A trigger identifies
  the producing workflow event. Human intervention and automatic repair need
  separate evidence. Missing or out-of-bound readback leaves no success receipt.
- **Recovery:** if renewals stop and the published timestamp expires, clients
  keep their last verified catalog. The next successful run publishes again,
  because the expired catalog is still read as authenticated history: its
  signatures, version floors and unchanging published files are checked, but its
  expiry is not. No manual step is needed.
- **Descriptive refresh:** While a signed complete observation is in the first
  half of its recorded freshness window, an equivalent completed provider check
  keeps the exact prior clocks and payload. The next applicable pass can renew
  the observation once half that window has elapsed. Authored guide changes,
  new release facts, and changes to the permitted freshness window bypass this
  deduplication. Existing incomplete collection and failure rules still apply.
- **Minimum supported preview for live listing updates:** Preview 14
  (`0.1.0-preview.14`) for format 15, and Preview 20 (`0.1.0-preview.20`) for
  formats 16 and 17. Listing changes reach only the compact carrier. When a
  successor requires a later reader, older compact readers can select their
  last accepted directory while its provenance remains current. After expiry
  they use their bundled directory until the application updates. Previews
  before 14 keep the frozen legacy listing directory (revision 49), their library, installed
  games, originals, saves, settings and launch, and they still receive
  definition and policy updates. They receive no further listing changes until
  the application is updated. The application updater reads
  `updates/<channel>/latest.json` and does not depend on catalog listings. Older
  previews default to the Beta channel; while no Beta release exists, the
  [interim Beta alias](#interim-beta-alias) offers them the current preview.
  The listing cutover is published only after the first alias publication.
  The bound is raised when a later reader generation replaces the compact
  carrier. Details and the cutover runbook:
  [Signed catalog](SIGNED-CATALOG.md#compact-listing-delivery-and-the-minimum-supported-preview).
- **Late Pages readback:** The existing twice-daily catalog schedule checks the
  previous commit from the pinned Pages branch before selecting the next
  publication source. A seven-day artifact identifies the earlier Pages commit,
  source commit and catalog tree, plus the run that observed them. An exact
  receipt requires the timestamp to match before and after reading active role
  metadata, affected immutable targets, browse samples and any new checkpoint
  objects. The observation records whether Pages still served the exact
  predecessor, reported a higher timestamp during readback, or returned
  incomplete evidence. These outcomes leave the publication unconfirmed and
  allow the next publication to continue. This readback grants no signing or
  publication authority.
- **Signing:**
  - `prepare` builds the CLI and release tools, inspects the bundle with Core,
    reads the published catalog and plans the next version of every online role.
    A first publication starts every role at 1.
  - Each of the definitions, policy, snapshot and timestamp roles is signed by
    [`catalog-sign-role.yml`](../.github/workflows/catalog-sign-role.yml).
    It runs in the role's own `production-catalog-*` environment, which admits
    only `main`, and the role's key reaches only one step. Before reading any
    key, it refuses a commit that is not on `main`.
  - `portcove-release-tools` re-verifies every input and refuses a key that is
    not the role's appointed key.
- **Publishing:** assembly uses no keys. The `publish` job refuses to publish
  if the prior `catalog/` changed since `prepare` read it. Under the branch
  Pages source it pushes `gh-pages`; under the GitHub Actions source it
  advances `pages-state` and the `deploy` job deploys
  ([Pages hosting](#pages-hosting-generations-and-pages-state)). The
  `readback` job then reads the timestamp back from Pages.
- **Offline keys:** the root and Targets keys stay offline with the owner. The
  offline Targets (`release/bootstrap-public-inputs/catalog/offline-targets.json`)
  expire on 2027-01-30 and must be re-signed offline before then. Catalog
  publication stops while they are expired and resumes once a re-signed version
  is merged. Root v1 expires on 2027-10-30.

### Catalog listing-body window

[Design 6.1–6.2](design/CATALOG-DISTRIBUTION-SCALING.md#61-body-window-with-a-listing-floor-ledger-pr-1)
(#1422). The served catalog keeps every signed metadata version but, once
activated, only the listing bodies anyone can still need. Superseded bodies stay
in `gh-pages` Git history. `CATALOG_RETAIN_BODIES` at the top of
`catalog-publish.yml` selects the mode, and changing it is a reviewed change by
the lead (decision L2). The workflow sets `window`:

| Mode     | What a publication does                                                                                                                                                                                                                                                                          |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `all`    | Exactly what it did before the window existed. Every body is served and read.                                                                                                                                                                                                                    |
| `ledger` | Also serves `catalog/history-ledger/listing-floors.json`. The first run derives it from every retained body; later runs re-derive each entry whose body is served and append new ones. Nothing is pruned.                                                                                        |
| `window` | Also prunes listing bodies from the served tree, keeping the current and previous body of each live carrier, the newest body of every listing target, the body the latest signed policy version names for every listing target, both publications' bodies and every pinned publication's bodies. |

- **Ledger.** One entry per distinct listing body: the first policy version
  naming it, its target, SHA-256 and length, and what history verification
  derives from it: revision, decoded SHA-256 and the withdrawal count and
  digest. Each entry must match a retained signed descriptor, and the ledger
  must extend the published one exactly. It is not signed. The newest body of
  each target, which sets every floor, is never pruned, and the verifier refuses
  a pruned body whose entry would sit above it. The verifier also requires, from
  its bytes, the body that the highest signed `official-policy` version naming
  each listing target names, even for a carrier that is no longer current
  (legacy after the compact cutover, compact after a legacy return). Signed
  data alone fixes which body that is, so a `gh-pages` writer without a signing
  key cannot delete it and lower its ledger entry to drop a floor.
- **Fail closed.** A body is pruned only when an earlier publication already
  served its ledger entry and this run re-verified it. Without a published
  ledger, with an unretained pin, with checkpointed history or with any
  mismatch, the run prunes nothing and says why. The publication itself
  continues. Before the publish commit, the run verifies the staged
  `site/catalog` history keylessly against the ledger it serves
  (`verify-definition-history`), so a divergence between the window and the
  verifier stops this run instead of the next one.
- **Report.** The publish step prints and summarizes the mode, ledger size,
  bodies kept and pruned, bytes freed, and the retained repository against its
  805,306,368-byte bound. The commit check prints the Pages tree against its
  900,000,000-byte bound.
- **Pins.** `release/catalog-publication-pins.json` names at most 8 last-good
  publications by `gh-pages` commit (`pages_commit`) or Pages generation
  (`generation`), and policy version. Adding or removing one is
  an ordinary reviewed PR. Check pins with
  `node scripts/catalog-publication-pins.mts verify --repository <gh-pages clone>`.
- **Activation.** Run `ledger` first, then switch to `window` after a run
  publishes the ledger and the next run verifies it. The `window` run after that
  prunes. Turning the window off means `ledger`, then the full restore below,
  then `all`. After switching to `all`, the last ledger stays served unchanged;
  if `ledger` is enabled again, the next run extends that ledger (every served
  body re-derives its own entry), so run the divergence check in restore step 3
  first.
- **Activation precondition: an archived copy.** Before the first `window` run,
  the lead prepares a `git bundle` of the complete `gh-pages` history, verifies
  it and records its SHA-256 on #1422, ready for an owner release-asset upload
  through the existing release route (this change publishes nothing). Run it
  from a directory outside the clone and use one absolute path, so the 64 MB
  bundle never lands inside the `gh-pages` tree where a restore commit could
  pick it up. Pruned
  bodies otherwise exist only in `gh-pages` history; the bundle is what makes a
  restore possible "from nothing" if that history is lost before the first
  compaction, which archives it anyway.

  ```sh
  b="$PWD/gh-pages-$(date -u +%Y%m%d).bundle"
  git -C pages bundle create "$b" refs/heads/gh-pages
  git -C pages bundle verify "$b" && sha256sum "$b"
  ```

- **History checkpoints after pruning.** A history-checkpoint bootstrap derives
  floors from every listing body, so it needs the full restore below first. The
  prepare step refuses a bootstrap while the served ledger names a body the
  served tree lacks: "catalog history bootstrap needs a full restore of the
  pruned listing bodies first".

**Restore from a pinned publication (lead).** Use this when a later run needs
a pruned body: a "file missing" refusal, turning the window off, or a pin added
after its bodies were pruned.

1. Clone `gh-pages` with its history into a scratch directory outside the
   checkout. Pins need their commits; the publisher's own fetch is shallow.

   ```sh
   git clone --single-branch --branch gh-pages https://github.com/boburning/portcove.git pages
   node scripts/catalog-publication-pins.mts verify --repository pages
   ```

2. Pick the pin `P`: the newest one whose readback receipt passed. The verify
   output lists the bodies its policy version names. To restore one
   publication, restore exactly those:

   ```sh
   git -C pages checkout "$P" -- catalog/targets/<sha256>.policy/official/catalog.listings.json
   ```

   A **full restore** (turning the window off, a history bootstrap, or any
   "file missing" refusal) must bring back every pruned listing body, including
   bodies first published after `P` and pruned later, which
   `git checkout "$P" -- catalog/targets` misses. Restore each deleted path from
   the parent of the commit that deleted it. `$PAGES` must be a full,
   non-shallow clone (step 1; `git -C "$PAGES" rev-parse --is-shallow-repository`
   prints `false`): a shallow clone lacks the deleting commits and their
   parents. Run this from the Portcove checkout as a script
   (`PAGES=<scratch clone> bash full-restore.sh`):

   ```sh
   set -euo pipefail
   named=$(mktemp) deletions=$(mktemp)
   node scripts/catalog-body-window.mts --catalog "$PAGES/catalog" --named > "$named"
   git -C "$PAGES" log --no-renames --diff-filter=D --name-only --format='C %H' \
     -- 'catalog/targets/*catalog.listings*' > "$deletions"
   commit=
   while IFS= read -r line; do
     case "$line" in
       "C "*) commit=${line#C } ;;
       "") ;;
       *)
         if ! grep -Fxq "${line#catalog/}" "$named"; then
           echo "not restored (no retained signed metadata names it): $line"
           continue
         fi
         git -C "$PAGES" checkout "$commit^" -- "$line"
         digest=${line#catalog/targets/}
         digest=${digest%%.*}
         if [ "$(sha256sum "$PAGES/$line" | cut -d' ' -f1)" != "$digest" ]; then
           echo "digest differs: $line"
           exit 1
         fi
         ;;
     esac
   done < "$deletions"
   ```

   - `--no-renames` is required: Git otherwise reports a pruned body and a new,
     similar body as one rename and hides the deletion.
   - The loop reads a file, not a pipe, so `exit 1` stops the script, and
     `pipefail` with `-e` stops it if `git log` or the filter fails.
   - Only paths that retained signed metadata names are restored
     (`--named` lists them), and each restored path's content digest must equal
     its name digest. `git checkout` of a content-addressed path cannot change
     bytes the current tree already serves.

3. Verify the history keylessly with `portcove-release-tools
   verify-definition-history <config>`. The config names `trusted_root`,
   `offline_targets`, their SHA-256 values,
   `"initial_root_profile": "single-owner-one-of-one-v1"`, `"repository":
   "pages/catalog"` and, unless every body is back, `"listing_floor_ledger":
   {"prior": "pages/catalog/history-ledger/listing-floors.json"}`. After a full
   restore, verify **without** a ledger: every body must verify from its bytes.
   The report must equal one from a complete tree except for its ledger
   counters.

   **Ledger divergence check (after a full restore, when a ledger is served).**
   Run the same config twice more, writing ledgers beside it:

   - with `"listing_floor_ledger": {"prior":
     "<PAGES>/catalog/history-ledger/listing-floors.json"},
     "listing_floor_ledger_output": "ledger-extended.json"`;
   - with `"listing_floor_ledger": {"prior": null},
     "listing_floor_ledger_output": "ledger-backfill.json"`.

   Require the first run to pass, its report to show `verified_from_ledger: 0`,
   and `cmp ledger-extended.json ledger-backfill.json` to succeed. The served
   file itself is not byte-compared with the backfill: each run derives the
   ledger it serves from the history before its own publication, so the served
   ledger normally lacks the newest publication's body. On any refusal or
   difference, `git -C "$PAGES" rm catalog/history-ledger/listing-floors.json`
   in the same restore commit; the next `ledger` or `window` run then backfills
   from every body.

4. Commit and push normally to `gh-pages`, never with force. Then dispatch an
   ordinary catalog publication run so the newest catalog commit is again a
   publisher commit; the late readback refuses a catalog tree changed outside a
   publication until then.
5. Record the pin, restored paths and verification reports on #1422.

**What clients observe.** Nothing, until the next publication. Clients read
only the bodies the current signed metadata names, and a restored body is named
only by older metadata versions. Revision floors never go backwards. A client
refuses a lower or equal role version, and a lower listing revision or an equal
one with different bytes. A restore therefore never re-serves old metadata or an
old listing as current. To return players to last-good content, revert the
source change on `main`. The next run publishes that content as a new listing
revision above the current floor, at higher role versions, and with every
withdrawal published since; the publisher refuses to drop one.

**Rehearsal, November 23, 2026 (offline, nothing pushed).** This used a scratch
worktree of `gh-pages` at `c912fc37b` (policy 60, 47 legacy bodies) and this
change's release tools:

- **Backfill.** History verification of the complete tree took 3.6 s. The
  backfilled ledger has 47 entries and 21,226 bytes. Every entry was re-derived
  from its body.
- **Window.** It kept 2 bodies (16,776,799 bytes): current and pinned, plus the
  previous body. It pruned 45 bodies (373,854,886 bytes). The retained
  repository fell to 17,272,265 of 805,306,368 bytes.
- **Verification after pruning.** Without the ledger it refused ("public
  repository file missing", as today). With the ledger it took 0.36 s and gave
  the same floors, revisions, policy floors and definition floors as the
  complete tree. 45 entries were verified from the ledger.
- **Restore.** Restoring the publication at `68d132a42` (policy 41) by
  `git checkout` and adding it as a pin left verification unchanged. The window
  then kept 3 bodies. A full restore from the head pin verified without the
  ledger again; no body had been published after that pin (see the next
  rehearsal for that case).
- **Not covered.** Signing a renewal needs the online keys and runs only in
  `catalog-publish.yml`. The keyless publisher context check over the pruned
  tree, and the signed fixture publications in
  `definition_repository::tests::listing_floor_ledger`, cover the rest.

**Full-restore rehearsal after later pruning, November 23, 2026 (offline,
nothing pushed).** A local clone of `gh-pages` at `758583339`, this change's
release tools (release build) and `scripts/catalog-body-window.mts --apply`.
The three publications are the real signed publications that followed the
pin, replayed onto a pruned branch: each run copied that publication's added
and changed `catalog` files, verified history against the previous ledger
(writing the next one), applied the window with the previous ledger, ran the
publish loop's pre-commit check (the staged tree against the ledger it serves)
and committed. The restore used the script in step 2 verbatim.

| Step                                    | Result                                                                                                                                  |
| --------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| Backfill at `345447603` (policy 56)     | 43 entries, all from bodies.                                                                                                            |
| Prune at policy 56, pin `P = 345447603` | Kept 2 bodies, pruned 41 (340,300,907 bytes).                                                                                           |
| Publication 1 (`8b17b76dd`, policy 57)  | Verified: 44 entries, 3 from bodies, 41 from the ledger. Pruned 1.                                                                      |
| Publication 2 (`2441db401`, policy 58)  | Verified: 45 entries, 3 from bodies, 42 from the ledger. Pruned 0.                                                                      |
| Publication 3 (`680c995b8`, policy 59)  | Verified: 46 entries, 4 from bodies, 42 from the ledger. Pruned 1: `f807e3dc…`, first published by policy 57, after the pin.            |
| Old full restore (`checkout "$P"`)      | Refused without a ledger: "catalog public repository file missing: targets/f807e3dc….policy/official/catalog.listings.json".            |
| Corrected full restore                  | 46 of 46 bodies back, digests checked. Verified without a ledger; the report and `catalog/targets` equal those of the real `680c995b8`. |
| Pre-commit checks, publications 1–3     | Each staged tree verified against its served ledger (44, 45 and 46 entries; 2, 3 and 3 bodies served).                                  |
| Divergence check, served ledger (45)    | Extended to 46 entries, 46 from bodies and 0 from the ledger, byte-equal to the backfill; the ledger stays.                             |
| Divergence check, tampered ledger       | One restored body's revision lowered: "does not extend its published predecessor exactly"; the deletion was staged for the restore.     |
| Archive bundle                          | `git bundle` of `gh-pages` (74 commits): 63,868,435 bytes, verifies. Prepared only.                                                     |

The first attempt at the corrected loop, without `--no-renames`, missed 2
bodies: Git reported each as a 61% rename to a new body. The whole rehearsal
took 19 s. Signing was not exercised; the publications were real signed
history, not new signatures.

**Activation rehearsal, November 29, 2026 (offline, nothing pushed).** A full
clone of `gh-pages` at `09c61fcd8` (policy 108; 49 legacy bodies of 407,408,759
bytes and 46 compact bodies of 214,384,558 bytes; retained repository
622,628,778 of 805,306,368 bytes, Pages tree 641,340,474 of 900,000,000) and
release tools from `main`. Each replayed run derived the ledger over its prior
tree, ran `overlayCatalogPages` with the run's mode and the pin store, ran the
pre-commit `verify-definition-history` on the staged tree and checked that the
current timestamp, snapshot and roles resolve every named target.

| Step                                          | Result                                                                                                                               |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Backfill at `09c61fcd8`                       | 95 entries, 43,203 bytes, `a3be3132…`, all from bodies, over legacy and compact formats 15–21; floors equal the no-ledger report.    |
| `ledger`, publishing `a6c309a53` (policy 105) | Backfill of 91 entries; nothing pruned; pre-commit check served 92 of 92 bodies.                                                     |
| `ledger`, publishing `c4acfd52b` (policy 106) | Extended the published ledger to 92 entries; nothing pruned.                                                                         |
| `window`, publishing `41ca9de87` (policy 107) | Pruned 89 bodies (581,646,576 bytes); pre-commit check served 5 of 94, 89 from the ledger.                                           |
| `window`, publishing `09c61fcd8` (policy 108) | Pruned the superseded compact body (5,004,027 bytes); served 5 of 95; the derived ledger is byte-equal to the backfill above.        |
| Window plan on `09c61fcd8` (`--apply`)        | Kept 5 bodies (35,142,714 bytes), pruned 46 legacy (382,243,287) and 44 compact (204,407,316); retained repository 35,978,175 bytes. |

The kept bodies are the current and previous compact bodies, legacy revisions 49
(`9a025755…`, current and latest named) and 48 (`4224a495…`, previous body of the
still-named legacy target), and pinned revision 47 (`0d20ba97…`). The pin
`last-good-compact-before-body-window` (policy 108) also keeps `78db9343…`.
Once `78db9343…` is no longer current, the window serves 6 listing bodies,
three legacy (25,165,472 bytes) and three compact (about 15 MB). That holds the
retained repository near 41 MB, growing only by metadata (a few KB a
publication), and the Pages tree near 60 MB. Publications now arrive about
hourly, so the 16,384-entry ledger cap below is about 680 days away at 24
bodies a day.

**Recovery horizon and compaction.** Apart from the activation bundle, pruned
bodies are recoverable only from
`gh-pages` Git history (the full restore needs the commits that deleted them).
Before an owner history compaction
([design 6.6](design/CATALOG-DISTRIBUTION-SCALING.md#66-git-history-growth-and-compaction)),
re-pin to post-compaction commits and archive the old history as a `git bundle`
release asset. After compaction, restoring a pin that was removed, or any body
pruned before the compaction, needs that bundle (`git fetch <bundle>
'refs/heads/*:refs/bundle/*'` into the scratch clone, then the restore above).

**Operating plan.** Measured on November 23, 2026: `gh-pages` packs to 63.87 MiB
(67.0 MB); policy v1–v60 took 7.69 days (7.8 publications a day); the served
tree has 1,614 files and each publication adds 3 metadata files plus 1 listing
body.

- **History compaction (owner).** The trigger is 2 GiB packed (2,147.5 MB), so
  2,147.5 − 67.0 ≈ 2,080 MB of headroom. Legacy-only growth is about 6.7–6.8 MB
  a day: 2,080 ÷ 6.8 ≈ 306 and 2,080 ÷ 6.7 ≈ 311, so about 310 days. After the
  compact-only cutover, growth is `browse/` 5.5 MB plus compact 17.3–22.2 MB,
  about 22.8–27.7 MB a day: 2,080 ÷ 27.7 ≈ 75 and 2,080 ÷ 22.8 ≈ 91, so a
  compaction about every 75–91 days. The window does not change this: pruned
  bodies stay in history.
- **Before activation.** The archived `gh-pages` bundle above is a precondition
  of the first `window` run.
- **Ledger entry cap, 16,384 (and 8 MiB).** Exceeding either stops every
  publication while `ledger` or `window` is on: the release tools refuse the
  ledger. At about 450–480 bytes an entry the entry cap binds first
  (16,384 × 480 ≈ 7.9 MB, under 8,388,608 bytes). One entry per distinct listing
  body; 47 legacy bodies exist today. At one body per publication (legacy-only or compact-only)
  (16,384 − 47) ÷ 7.8 ≈ 2,094 days, about 5.7 years (mid-2032). While legacy and
  compact are both published, about two bodies a publication, ≈ 1,047 days,
  about 2.9 years (late 2029) if that lasted throughout.
- **Served file bound, 65,536.** With the window, about 3 files a publication:
  (65,536 − 1,614) ÷ (3 × 7.8) ≈ 2,732 days, about 7.5 years. Without it,
  about 4 a publication: ≈ 2,049 days, about 5.6 years.
- **History checkpoints first.** Every retained metadata version is still
  verified and served, and the ledger only grows, so the history-checkpoint
  work (design 6.4–6.5) must land before the earlier of these bounds, about
  late 2029 at the dual-carrier rate.
- **Other bounds.** At most 8 pins. The late readback deepens at most 64
  `gh-pages` commits past the publisher commit, then reports a visible readback
  failure for that run rather than continuing.
- **Root expiry.** The published `catalog/metadata/1.root.json` expires
  2027-10-30T15:29:53Z; the owner re-signs Root before then, independently of
  the window.

### Pages hosting: generations and `pages-state`

[Design](design/PUBLICATION-HOSTING.md) (#1422; owner direction 2026-11-29: one
big-bang cutover, no shadow period, no probation). `scripts/pages-site.mts` is
the one composer. The live Pages API `build_type` selects the route; nothing
else does, so the code is safe before the switch and the switch is the cutover.

| Pages source                    | Producers (catalog publish, feed step, withdrawal)                                                                                                                                                                                                                                                                                                                                                      | Deployer                                                                                                                                                                                                                |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Deploy from a branch (`legacy`) | Push `gh-pages` exactly as before. Then mirror the pushed tree into a generation on `pages-state` and prove **parity**: the generation composed from the previous one plus this producer's change equals the pushed tree file for file. A parity failure fails the run after the publication and never blocks it. Mirroring starts once the site is within the 256 MiB mirror budget (the body window). | GitHub's branch build. `pages-deploy.yml` only dry-runs: it materializes the verified tip from its artifacts, compares it with `gh-pages` and records a checkpoint.                                                     |
| GitHub Actions (`workflow`)     | Never write `gh-pages`. Compose from the verified `pages-state` tip, upload this component's artifact and advance the pointer by a plain fast-forward push (compare-and-swap).                                                                                                                                                                                                                          | `pages-deploy.yml` `deploy` job, the only job with `pages: write` and `id-token: write`, in the `github-pages` environment. Producers call it; a reconcile follows every producer run, with the schedule as a backstop. |
| Switched back (O-H4r)           | Before their change, sync `gh-pages` to the verified tip in one commit (`sync-legacy`), then push as before. No generation-era publication is lost.                                                                                                                                                                                                                                                     | GitHub's branch build.                                                                                                                                                                                                  |

- **Generation.** A header names the previous generation, each component's
  inventory (`[path, length, sha256]` of every file) and facts (catalog
  metadata versions; feed versions and withdrawals; producer run and source
  commit). Its SHA-256 is the generation ID. `site-generation.json` and
  `site-manifest.json` are served markers. Components are `catalog`
  (`catalog/**`, `catalog-history/**`), `updates` (`updates/**`) and the
  composer's `README.md` and `.nojekyll`. A producer changes only its own
  component after the switch.
- **Storage.** Each component is a 90-day artifact
  (`pages-<component>-<run>-<attempt>-<suffix>`). A generation that changes one
  component re-uses the other's artifact, so a compare-and-swap lost to another
  component is recomposed in Git without re-uploading. Producers share no
  concurrency group (a pending job could cancel another producer's whole
  publish job): a feed or withdrawal that loses a race within `updates/`
  re-composes on the new tip, up to three attempts through
  `.github/actions/pages-generation`, then fails with `PAGES_STATE_CONTENDED`
  (a re-run is safe).
- **Artifact volume.** Each catalog publication keeps one catalog component
  artifact, about 61 MB with the body window today (the measured tree), for 90
  days: about 50–140 GB retained at 9–25 publications a day. GitHub documents
  Actions as free for public repositories; whether artifact storage has a cap
  for them is UNKNOWN, so the owner reads the billing page before the switch
  (design O-H6). Feed and withdrawal artifacts are kilobytes.
- **Pages API reads.** Producers read `GET /repos/…/pages` with retries (0, 5
  and 20 seconds). If it stays unreadable while the `pages-state` tip is not
  workflow-era (or absent), they continue under the branch source with a
  `Pages API fallback` warning annotation in the log (the `mode` output is
  captured through `tee`); a workflow-era tip stops the run. The reconciler's
  `pages-api` job reports `Pages API read ok, no fallback` or fails on its own,
  so a fallback never hides behind a green dry run.
- **API budget.** Every GitHub REST call a `pages-site.mts` step makes counts
  against its job: at most 60 for a producer job and 150 for a reconciler job.
  That covers evidence, compare-API ancestry, artifact downloads, `gh-pages`
  sync history, pins and refresh. The Pages source read is counted but never
  refused. Past the budget a call stops with `POINTER_EVIDENCE_DEFERRED` (stale
  checkpoints) instead of an unbounded walk. Each step prints
  `Pages API calls: N in this step, M of B in this job`. The enforced worst case
  is 189 calls per catalog run, 126 per nightly feed and 186 per withdrawal.
  The reconcile that follows each of them costs at most 304 (no rehearsal),
  and a dispatched or scheduled reconcile at most 453. That is against the
  repository's shared 1,000 `GITHUB_TOKEN` requests an hour (register PH-19).
  - **Recovery.** Before the switch a deferred mirror is red after the
    publication (parity `deferred`). The reconcile that starts when that
    producer run completes checkpoints the verified tip with the reconciler
    budget, even while it trails `gh-pages`, and producers resume. If the
    reconciler itself defers, the lead dispatches `pages-deploy.yml` with
    `evidence_budget` (an integer up to 900; anything else fails the run).
  - **Local runs.** A lead's local `pages-site.mts` run has no `RUNNER_TEMP`,
    so it counts per process. Set `PORTCOVE_PAGES_EVIDENCE_BUDGET` (up to 900)
    for a manual `sync-legacy` or `verify`: its default of 60 defers exactly
    when checkpoints are stale, for example after failing deploys.
- **Verification.** Every reader walks `pages-state` from the newest verified
  checkpoint (a `checkpoint` record whose `pages-deployed-<commit>` receipt was
  uploaded by an allowlisted `main` run) or genesis: linkage, monotonic content
  (metadata versions, feed versions except by withdrawal, withdrawals only
  grow) and artifact provenance (`head_branch` `main` and an allowlisted event
  and workflow, or a release tag naming the run commit for `app-release.yml`).
  A known failure is skipped by an automatic `repair` that alarms
  (`POINTER_REPAIRED`); missing evidence is UNKNOWN and stalls visibly
  (`POINTER_EVIDENCE_MISSING`) unless the generation is served, which is then
  rebuilt over HTTPS. A lead-reviewed `release/pages-skip.json` entry on `main`
  lets a repair pass a truly lost commit.
- **Durability.** The reconciler re-uploads component artifacts older than 60
  days (`refresh`), keeps a weekly rolling pin and every chosen generation pin
  as `pages-pin-<16 hex>` prereleases (deterministic `generation-<id>.tar.gz`),
  and checkpoints every verified state so no walk needs an old artifact. Walks
  read history only back to the newest verifiable checkpoint. If neither
  deployments nor dry runs can checkpoint for 90 days, receipts and the
  genesis artifacts expire and walks stay UNKNOWN (a visible stall); recovery
  is a lead-reviewed `release/pages-skip.json` entry, never an automatic skip.
  Refresh and pins run only on the schedule or a dispatch (`called` is false),
  never inside a producer's call, in their own concurrency group.
- **Restore without commits.** Add a pin-store entry by reviewed PR, then the
  lead dispatches `pages-deploy.yml` with `operation: restore` and
  `restore_pin: <name>`. The run copies that pin's listing bodies (from its
  pin release, or from the frozen `gh-pages` commit of a `pages_commit` pin)
  forward into one new generation and deploys it; the body window keeps them
  because the pin is in the store. As before, returning players to last-good
  content is a source revert published as a new revision.
- **Readers.** Catalog `prepare` reads the prior catalog from the generation
  (a deterministic local commit, so the reader gates are unchanged). Catalog
  admission's released-reader selection reads the served generation's feeds,
  verified against the `pages-state` commit that names it. The commit-based
  late readback runs only under the branch source; afterwards the deploy job's
  served-marker read-back and the reconciler replace it.
- **Not supported under the workflow source yet.** Checkpointed catalog history
  (`HISTORY_MODE`), which restores its prior from a `gh-pages` commit; the
  publish job refuses it. It is inactive and never runs beside the window.
- **Flip-back.** A producer under the branch source syncs `gh-pages` to the
  verified tip only when `gh-pages` equals an older generation (it lags). When
  `gh-pages` follows a sync of the tip with a newer legacy publication whose
  mirror has not landed (it is ahead), the producer builds on `gh-pages`. Any
  other tree (diverged) stops the run with `PAGES_GH_PAGES_DIVERGED`; nothing
  overwrites a live publication. "Older generation" means within the newest
  4,096 `pages-state` commits (about 80 days, register PH-20); a later
  flip-back is a reviewed lead sync with `sync-legacy --chain-window <n>`, after
  which producers find `gh-pages` equal to the tip. A flip-back usually follows
  failing deploys, so checkpoints are stale: run the manual sync with
  `PORTCOVE_PAGES_EVIDENCE_BUDGET` set, then dispatch a reconcile with
  `evidence_budget` so its dry run (now equal) checkpoints before producers
  resume.
- **Reconcile driver.** Scheduled events in this repository arrive hours late
  or not at all: the 05:13 catalog run started at 14:13, and `pages-deploy.yml`
  had no scheduled run in its first four hours. So `pages-deploy.yml` also runs
  on `workflow_run` when any producer run completes, whatever its conclusion:
  `Catalog publish`, `Nightly preview`, `App release` and `Withdraw release`.
  The schedule remains only as a backstop, every six hours (#9713). A nightly
  dispatched by `nightly-preview-due.yml` with the job token starts no
  `workflow_run` reconcile (see Nightly previews).
  - **Admission.** Only a run of this repository's own producer files, each
    from its own trigger events, starts a reconcile. The `mode` job requires
    the producer run's head repository to be this one, and its path and event
    to be one of these exact pairs: the per-file provenance rules of
    `producerWorkflows` in `pages-site.mts`, as a test checks.

    | File                                                                        | Events                                                  |
    | --------------------------------------------------------------------------- | ------------------------------------------------------- |
    | `catalog-publish.yml`                                                       | `push`, `schedule`, `workflow_run`, `workflow_dispatch` |
    | `nightly-preview.yml`                                                       | `schedule`, `workflow_dispatch`                         |
    | `app-release.yml`                                                           | `push`                                                  |
    | `withdraw-release.yml`                                                      | `workflow_dispatch`                                     | Every other job |
    | needs `mode`. A fork pull request whose workflow merely carries a           |
    | producer's name, and any pull-request run, therefore get a run whose jobs   |
    | are all skipped: no runner and no API call. This only protects the shared   |
    | token budget. Such a run never gained a write or a deploy beyond what any   |
    | reconcile makes (below): the reconcile runs `main`'s workflow and scripts,  |
    | and reads only the producer run's jobs. Provenance admits only artifacts of |
    | runs whose commit is reachable from `main`: runs from `main`, and the       |
    | reviewed tag exception for `app-release.yml`, a run from a `v*` release     |
    | tag that names the run's commit.                                            |

  - **Writes.** Every reconcile can write, even when the tip is already
    served:
    - Under the workflow source, its `deploy` job deploys only when the tip is
      not served. It still uploads a `pages-deployed-<commit>` receipt artifact
      (kept 90 days) and runs `checkpoint`. That appends a checkpoint record to
      `pages-state` unless the newest checkpoint already names the commit or
      the walk is not verified.
    - Under the branch source, the dry run records its checkpoint the same
      way.
    - Either may also repair a known-bad pointer suffix (it alarms), and
      `refresh` (`pages-maintenance`) may write refresh records and pin
      prereleases.

    A duplicate reconcile therefore adds a receipt artifact and, at most, a
    checkpoint the first one did not record.

  - **Skipped runs.** A producer run attempt whose jobs were all skipped, such
    as a catalog run after pull-request CI, is ignored. One read of the jobs of
    the attempt that triggered the reconcile decides this. A re-run keeps its
    run ID, so a later all-skipped attempt never suppresses the reconcile of an
    earlier attempt that did work. A failed read reconciles anyway, and so
    does a call from an older workflow revision without `--attempt` (a queued
    or re-run reconcile from before this change), with no read. The read never happens inside a
    producer's call of `pages-deploy.yml`: there the event is the caller's,
    such as the CI run that started a catalog run.
  - **Run name.** The run name ends `after producer run <id> attempt <n>`,
    for the lead reading runs. The publishing pause does not rely on it: it
    waits out a quiet period on GitHub's clock after the producers drained
    (REPOSITORY-SETTINGS, "Settled").
  - **Chain depth.** The chain CI → `Catalog publish` → `Pages deploy` is
    within GitHub's three-level `workflow_run` limit.
  - **Source.** The workflow and scripts come from `main` at job start, as for
    the schedule.
  - **Effect.** A checkpoint follows every producer advance. A deferral
    therefore needs about 18 consecutive producer advances whose reconciles
    all failed or never ran, not 18 hours.
  - **Catalog runs dispatched with the job token.** A run started with the
    job token raises no `workflow_run` for other workflows, as GitHub
    documents for job-token events.
    - **What was observed.** On 2026-11-30 the lead saw catalog run
      46326526467, dispatched by `catalog-publish-after-observation.yml`,
      followed by no `pages-deploy.yml` run at all in 18 minutes, not even a
      skipped one. That run was a coalesced no-op: its `publish` job was
      skipped. It shows the event is not raised. It did not exercise the
      fallback below, which runs only when `publish` ran.
    - **The fallback.** Such a run starts its reconcile itself:
      - Its `reconcile` job runs after the readback, whenever the `publish`
        job ran, whatever it concluded, like the `workflow_run` reconcile.
      - It runs only for a `workflow_dispatch` whose origin is
        `github-actions[bot]` (`github.actor`). A person's re-run of such a run
        keeps that origin, and so the fallback, although its
        `github.triggering_actor` is the person.
      - The job dispatches `pages-deploy.yml` on `main` with
        `producer_run=<its run ID>`.
      - The reconcile is a separate run, with the reconciler budget. It never
        rehearses, and its run name ends `after producer run <id>`.
      - The job never stops, delays or alters the publication, which is
        already complete. A failed dispatch only warns, so the publication
        stays green, and the next producer run's reconcile or the schedule
        reconciles it.
    - **Duplicates.** Runs started by a person, by CI or by the schedule get no
      such dispatch; their completion starts the `workflow_run` reconcile. A
      person's re-run of a job-token run may raise `workflow_run` as well
      (UNKNOWN), and then two reconciles follow it. The second adds only the
      writes under "Writes" above: a receipt artifact, and a checkpoint only
      if the first did not record one. Its cost is bounded by PH-19.
    - **Acceptance still open.** Read the first job-token catalog run that
      publishes, changing the served generation. Expect exactly one
      `pages-deploy.yml` run after it: the dispatched one, named
      `after producer run <id>`, and no `workflow_run` reconcile. Its deploy,
      or its dry run before the switch, should checkpoint that generation. A
      second, `workflow_run` reconcile would mean the event is raised after
      all. It is bounded as above, and the guard would then be narrowed by a
      reviewed change. Until this is read, the row below rests on the no-op
      observation and the documented token rule.
  - **Which driver reconciles each publication.** The schedule is a late
    backstop for all of them; none depends on it.

    | Publication                                 | Started by                                | Reconcile driver                                                                                                                                                    | Evidence                                                                                                                                                                                                                                          |
    | ------------------------------------------- | ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
    | Catalog run after CI on `main`              | `workflow_run` of CI (a push)             | `workflow_run` reconcile                                                                                                                                            | Observed: catalog run 46324188991 completed 23:37:49, and reconcile 46324359367 was created 23:37:53.                                                                                                                                             |
    | Catalog run from the observation dispatcher | the job token (`github-actions[bot]`)     | the run's own `reconcile` job (`producer_run`)                                                                                                                      | Observed for a coalesced no-op: no `workflow_run` reconcile after run 46326526467 (its `publish` was skipped). The first publishing case is an open acceptance item (above). One of the two job-token dispatches of a producer, as a test checks. |
    | Catalog run dispatched by the owner account | a person                                  | `workflow_run` reconcile                                                                                                                                            | Verified by the owner on #9634: an owner-origin publication (signed catalog 129) and its `workflow_run` reconcile.                                                                                                                                |
    | Scheduled catalog run, nightly preview      | the schedule (or a person)                | `workflow_run` reconcile                                                                                                                                            | As above: a scheduled run is not a job-token event. Not yet observed.                                                                                                                                                                             |
    | Nightly preview after green CI (`ci-due`)   | the job token (`nightly-preview-due.yml`) | none; its own `pages` job deploys under the GitHub Actions source; if that job fails, or under the branch source, the next producer run's reconcile or the schedule | Inferred from the catalog row: a job-token run raises no `workflow_run`. The other job-token dispatch of a producer (#9713).                                                                                                                      |
    | Tag release (`app-release.yml`)             | the owner's tag push                      | `workflow_run` reconcile (the run has no deploy job)                                                                                                                | As above. Not yet observed.                                                                                                                                                                                                                       |
    | Withdrawal                                  | the owner's dispatch                      | its own called deploy, then the `workflow_run` reconcile                                                                                                            | As above. Not yet observed.                                                                                                                                                                                                                       |

    If a row marked "not yet observed" turns out to start no reconcile, the
    schedule backstops it until a reviewed change gives that publication its
    own dispatch, like the catalog `reconcile` job.
- **Rehearsal.** A dispatched (or scheduled) reconcile also rehearses the
  workflow-source producer path in its own `rehearsal` job, after the dry run's
  receipt and checkpoint: a generation worktree, workflow staging, an artifact
  upload, and the artifact read back through the Actions API and verified
  against its inventory. The recomposition is checked against the generation
  the rehearsal was staged from, not the moving tip; with an unchanged
  inventory that recomposition is only a consistency check, so the download
  and verification carry the evidence. If `pages-state` moved between the
  checkout and staging the rehearsal reports `raced` (a success that does not
  count); only `clean` counts toward the switch gate. It never advances
  `pages-state` or deploys. The reconcile after a producer run never
  rehearses. The gate's read-back is
  `gh run view <id> --log | grep -E "Pages API read ok|Dry run:|Rehearsal: (clean|raced)|Pages API calls"`.
  The `Pages API calls` lines show how much of each job's budget the dry run
  and rehearsal used before the switch.
- **Cancelled deploys.** The `pages` group keeps one pending deploy, so a newer
  one cancels a pending producer-called deploy. The catalog `readback` job and
  the withdrawal `release` job then accept the cancelled deploy only after
  `pages-site.mts readback --generation` proves the served generation is
  theirs or a descendant that contains it. Containment follows each header's
  `previous` from the served generation, so a generation a repair skipped is
  never contained. The proof waits up to 105 minutes, which does not depend on
  the clock:
  - the deploy then running (30);
  - the superseding deploy (30);
  - if that one fails, the reconcile that its producer run's completion
    starts: its mode read (5) and deploy (30);
  - 10 for event latency.

  The window assumes no third deploy is queued in `pages` ahead of these and
  no job waits for a runner. A longer chain fails closed, just like a failing
  reconcile deploy, which has no automatic successor: catalog `readback` turns
  red after the publication, or the withdrawal `release` job fails before its
  mark. Both are recoverable:
  1. Once no `pages-deploy.yml` run is in flight, dispatch
     `gh workflow run pages-deploy.yml --ref main` and wait for its `deploy` job
     to succeed.
  2. Re-run the red run's failed jobs (`gh run rerun <id> --failed`). The
     catalog `readback` repeats its proof, read-only. The withdrawal `release`
     job proves the generation served, then marks the release.

- **Source skew.** A workflow runs from its own revision, but some jobs run
  scripts from another checkout, so every job's source is fixed and checked:

  | Job                                    | Scripts come from                                   | Older source           |
  | -------------------------------------- | --------------------------------------------------- | ---------------------- |
  | Catalog `prepare` (catalog read)       | `main` at job start                                 | —                      |
  | Catalog `publish`, `readback`          | the selected CI-green commit                        | see below              |
  | Nightly feed (`app-release-build.yml`) | the selected nightly commit                         | skipped before tagging |
  | Tag release feed                       | the `v*` tag (workflow and source agree)            | —                      |
  | Withdrawal, `pages-deploy.yml`         | `main` at job start (never older than the workflow) | —                      |

  When the selected catalog source predates the Pages helpers (or a
  subcommand this workflow calls), the publication still pushes `gh-pages`
  exactly as before, with parity `unavailable`, but only under the branch
  source with a pre-switch pointer. `prepare` decides this from the catalog
  read. `publish` then checks out the workflow's own revision (`GITHUB_SHA`)
  as the controller and runs its `legacy-gate` before the first and every
  later push attempt. The gate requires the `pages-state` tip to be absent
  or a complete, digest-verified mirror pointer, and the Pages API itself to
  report the branch source. Unlike `mode`, it never assumes the branch
  source when the API is unreadable: a mirror-era tip persists right after
  the source switch, until the first workflow-era update, so it is no
  evidence. An API outage therefore holds such a publication, and the next
  run retries. A malformed or unknown tip, a workflow-era tip, the Actions
  source or an unreadable API stops the attempt before it writes.
  The gate does not check the fetched `gh-pages` head (`--base` only records
  it in the summary). What protects that head is the push itself: a plain,
  non-forced fast-forward, so a `gh-pages` that moved fails the push and the
  next attempt fetches again and re-runs the gate. Under the Actions
  source, or with a workflow-era pointer after a flip-back, the run stops in
  `prepare`, before signing. An older workflow re-run against newer source
  is safe because no subcommand an earlier workflow calls has been removed.

- **Catalog push retries.** Each retry fetches the new `gh-pages` head with a
  forced refspec. Before #9606 the unforced depth-1 fetch was rejected as
  non-fast-forward on every retry, so the loop never actually retried.

- **Lead operations.** `genesis` and `restore` run only when the owner's account
  started and re-ran them, like a withdrawal (a process guard).
- **Withdrawal parity.** The withdrawal mirror reads `gh-pages` two commits
  deep, so a contiguous withdrawal reports `clean` rather than `raced`.
- **Tag releases.** `app-release.yml` runs from a `v*` tag, which the
  `github-pages` environment does not admit (it admits `main` and the
  controller tags), so it intentionally has no deploy call. Under the workflow
  source its feed advances `pages-state` and is served by the reconcile that
  starts when that `App release` run completes (`workflow_run`, on `main`),
  minutes later. A deploy job in that run would be refused by the
  environment.
- **Cancelled called deploys.** How GitHub concludes a producer run whose
  pending called deploy the `pages` group cancelled is UNKNOWN until the lead
  observes it. Either way, the run's completion starts its reconcile.
  - **Only the deploy job is cancelled.** The run continues with
    `needs.deploy.result == 'cancelled'`. The catalog `readback` and the
    withdrawal `release` job prove the generation and decide the run's
    conclusion as usual, and nothing else is needed.
  - **The caller's run is cancelled.** The catalog `readback` still runs (it
    uses `always()` and only reads), but the run concludes `cancelled` even
    when the readback proved the generation. Judge the publication by the
    `readback` job's result, not the run's conclusion. The withdrawal's
    release mark is skipped (`!cancelled()`, fail-closed); re-run the
    withdrawal once its reconcile has served the generation.

The [cutover runbook](https://github.com/boburning/portcove/pull/9551) and
[repository settings](REPOSITORY-SETTINGS.md#pages-publication-cutover) own the
owner actions.

<a id="release-task-order"></a>
<a id="preflight"></a>
<a id="build-matrix"></a>
<a id="publish"></a>
<a id="retain-evidence"></a>
<a id="upstream-first-release-integration"></a>
<a id="ordinary-application-publication"></a>
<a id="operate-the-protected-path"></a>
<a id="november-4-2026-rehearsal-record"></a>
<a id="inactive-slice-4-input-integration"></a>
<a id="frontend-and-signing-environment-boundary"></a>
<a id="offline-updater-artifact-rehearsal"></a>
<a id="one-key-initial-offline-ceremony"></a>
<a id="version-authority"></a>
<a id="configuration-held-fixed-controller-source-admission"></a>
<a id="dedicated-fixed-job-storage-credential"></a>
<a id="durable-local-coordinator-checkpoints"></a>
<a id="bounded-no-spend-attempt-eligibility-slice-4"></a>
<a id="inactive-remote-checkpoint-transport"></a>
<a id="bounded-remote-checkpoint-recovery"></a>
<a id="inactive-bounded-trusted-assembly"></a>
<a id="bounded-artifact-to-aggregate-integration"></a>
<a id="inactive-assembler-job-identity-verification"></a>
<a id="inactive-aggregate-attestation-binding"></a>
<a id="frozen-source-consistency"></a>
<a id="read-only-release-run-evidence"></a>
<a id="standalone-cli-integration-artifact"></a>
<a id="declared-package-policy"></a>
<a id="windows-application-cutover"></a>
<a id="windows-preflight"></a>
<a id="isolated-windows-installer-checks"></a>
<a id="roadmap-readiness-snapshot"></a>
<a id="tagged-build"></a>
<a id="release-rehearsal"></a>
<a id="post-publication-verification-and-release-channels"></a>
<a id="initial-application-feed-recovery"></a>
<a id="upgrade-acceptance-and-technical-previews"></a>
<a id="optional-signed-catalog-publication"></a>
<a id="glib-development-policy-and-linux-release-authorization"></a>
<a id="metadata-only-renewal-in-the-existing-coordinator-journal"></a>

## Retired unattended release engine

Older links land here. Use the [current release process](#current-release-process)
for a new release. The [archived engine runbook](archive/retired-release-engine.md)
retains the original procedures and evidence.
