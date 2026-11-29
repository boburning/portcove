# Holding unreviewed releases of a held line (design, November 29, 2026)

> **Status: PROPOSED design, revision 3.** Nothing here is implemented or
> activated. The [catalog contract](../CATALOG.md#acquisition-restrictions),
> the [signed catalog contract](../SIGNED-CATALOG.md#compact-listing-delivery-and-the-minimum-supported-preview),
> the [definition delivery contract](../DEFINITION-DELIVERY.md) and the
> [architecture](../ARCHITECTURE.md) stay the current contracts until each
> slice below lands through its own pull request. Several slices change what
> Portcove withholds, recommends or shows. The owner sees each change in plain
> language before it merges ([section 10](#10-for-the-owner-what-changes-in-plain-language)).

- **Owning work:** [#9627](https://github.com/boburning/portcove/issues/9627),
  parent [#1422](https://github.com/boburning/portcove/issues/1422). It builds
  on the typed restriction model of
  [#8538](https://github.com/boburning/portcove/issues/8538) and the named
  definition features of [#8496](https://github.com/boburning/portcove/pull/8496).
- **Revisions.**
  - Revision 1 proposed holding every `test-*` build, which was wrong
    ([section 1](#1-what-the-leads-first-diagnosis-got-wrong)).
  - Revision 2 proposed withholding unclassified builds of a held line. It
    relied on a format raise and on publication-time projection. Its
    independent review found that this un-holds older readers when they fall
    back to their bundled directories, and fails open when an observation is
    missing.
  - Revision 3 adopts a form that Core and every format-15 reader already
    enforce: a whole-listing hold of unreviewed releases with exact-release
    permits. It also adds one line definition, a review cadence and an
    over-withholding measure, and lists every recommendation change. The
    review's findings and their dispositions are in the pull request
    description.
- **Source:** code read at `main` `48e6291f9`; CPS-2 holds rechecked at `main`
  `d6e6d0be5` (#9626); bundled directories read at the tags
  `nightly-0.1.0-preview.14` to `.24`. Core paths are relative to
  `crates/portcove-core/src/`; catalog files are in
  `crates/portcove-core/catalog/`.
- **Measurements:**
  - committed catalog data;
  - the live signed compact listing targets of policy versions 123 (delivery
    revision 109) and 128 (delivery revision 113), both listing format 21;
  - the frozen legacy target (revision 49, format 11);
  - the upstream reads recorded on #9627 and by the independent review.

  The method and digests are in the [appendix](#appendix-measurement-method).
  Values these inputs cannot settle are marked UNKNOWN.

- **Out of scope:** which holds exist and why, rights decisions, per-game code,
  and widening any download. A pattern, rule or heuristic may only withhold.

## 1. What the lead's first diagnosis got wrong

The issue, the lead's brief and revision 1 said four test builds were "missed"
by the CPS-2 hold and that the hold should cover every `test-*` build. That was
wrong.

- **Three of the four were eligible on purpose.** `test-2026-11-18-windows`,
  `test-2026-11-18-windows-2` and `test-2026-11-23-windows` extract as a usable
  fresh copy.
  - [#9403](https://github.com/boburning/portcove/pull/9403) held only the
    eleven builds whose release text says to apply them over an existing copy.
  - Core's `cps2_collection_holds_apply_only_to_the_reviewed_overlay_releases`
    test (`acquisition_restriction_tests.rs`) already asserted at `48e6291f9`
    that the three are not held. Revision 1 missed it.
- **Only one tag was stale.** `test-2026-11-28-windows` was the only reviewed
  overlay build missing from the hold, and Portcove recommended it.
  [#9626](https://github.com/boburning/portcove/pull/9626) (`d6e6d0be5`) added
  it. Live revision 113 carries the 12-tag hold on all 32 listings.
- **The tag line does not carry the distinction, and neither does the package
  name or size.**
  - Overlay and fresh builds share the tag shape and the provider prerelease
    flag.
  - Most ship one `CPS2Recomp-windows-x64.zip`, but the overlays
    `test-2026-11-22-windows-2` and `-3` ship `mvsc-windows-x64-*.zip` of about
    6.9 MB (independent review's upstream read).
  - The motivating overlay (177,646,797 bytes) is larger than the full
    `v1.6.0-beta.7` Windows zip (176,255,998 bytes).
  - A reviewer separated the builds by reading each release's text. "Every
    `test-*` release" would over-hold the case that motivated the issue.
- **Corrected sentence for #9627.** Replace "Each has the GitHub prerelease flag
  set and one asset, `CPS2Recomp-windows-x64.zip`" with: "Each has the GitHub
  prerelease flag set and one Windows asset. Most ship
  `CPS2Recomp-windows-x64.zip`; the overlays `test-2026-11-22-windows-2` and
  `-3` ship a single-game `mvsc-windows-x64-*.zip` of about 6.9 MB. The release
  text, not the tag, says whether a build is applied over an existing copy or
  extracted fresh."

What remains true:

- An exact tag list cannot hold a build published after it.
- For the 12 CPS-2 listings that have a definition, a held release can still be
  the recommendation.
- The picker does not mark held releases.
- Held builds can push full releases out of the picker's ten-release window.

## 2. Problem, restated

CPS-2 Recomp's test line mixes overlay builds (12) with usable fresh builds (3).
Neither the tag nor the asset shows which is which. Portcove learns the kind of
each new build only when a reviewer reads its text. Until then, Portcove offers
the build and may recommend it. That gap is the defect.

The goals, from the owner's rules:

- nothing unusable is offered in the gap;
- nothing usable is withheld for long;
- no catalog edit is needed per release or per listing beyond the review
  decision itself.

## 3. Decisions at a glance

| Question                                                 | Decision                                                                                                                                                                                                                                                                                                                  | Section                                         |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- |
| How a listing holds releases nobody has classified       | **Reviewed-only form:** a whole-listing download hold with reason `upstream-transition-unreviewed`, exact holds for reviewed unusable releases, and exact-release permits for reviewed usable ones. Core and every format-15 reader enforce it today: no format raise, no publication lag, no dependence on observations. | [4.1](#41-the-reviewed-only-form)               |
| Which listings use it                                    | Listings with a reviewed held release on a line whose kind the tag cannot show. Today that is the 32 CPS-2 listings.                                                                                                                                                                                                      | [4.5](#45-which-listings-use-it)                |
| The review queue                                         | One grouped entry per upstream repository: unreviewed releases, any rule evidence, and the age of the oldest. One data change per decision covers every listing of that repository.                                                                                                                                       | [4.3](#43-typed-outcomes-and-the-grouped-queue) |
| What may classify                                        | A text or package rule is reviewer evidence and can only keep a release held. A reviewed data change makes it eligible.                                                                                                                                                                                                   | [4.4](#44-classification-evidence)              |
| A line hold that admits new full releases without review | Possible later as listing format 23. It is not chosen now, because older readers would fall back to bundled directories without the holds.                                                                                                                                                                                | [5](#5-the-line-hold-form-deferred)             |
| Recommendation                                           | A held release is never recommended, for listing-only and managed listings.                                                                                                                                                                                                                                               | [7.1](#71-recommendation)                       |
| Picker                                                   | Held releases are omitted, with one summary line. The ten-release window counts selectable releases.                                                                                                                                                                                                                      | [7.2](#72-release-picker)                       |
| Review cadence                                           | An owner decision, written into acceptance; queue age is visible in every entry.                                                                                                                                                                                                                                          | [4.6](#46-review-cadence-and-over-withholding)  |

## 4. Withheld until classified

### 4.1 The reviewed-only form

For CPS-2 the listing restrictions become:

| Restriction                    | Effect             | Scope                                                                                                    | Reason                           | Rank |
| ------------------------------ | ------------------ | -------------------------------------------------------------------------------------------------------- | -------------------------------- | ---- |
| `unreviewed-releases`          | hold, `download`   | whole listing                                                                                            | `upstream-transition-unreviewed` | 1    |
| `upstream-overlay-test-builds` | hold, `download`   | the 12 reviewed overlay tags                                                                             | `no-useful-route` (unchanged)    | 4    |
| `reviewed-releases`            | permit, `download` | exact tags of reviewed usable releases: the 3 fresh test builds and each full release a reviewer accepts | n/a                              | 4    |

How Core evaluates it today (`acquisition_restriction.rs`):

- **Offer with the release deferred**, as in a status view: the possible
  higher-ranked permit clears the offer (`evaluate_carrier`, 860–866). The
  listing shows that some downloads are available.
- **Selection and listing releases** (`release/catalog_download.rs` 39–48, with
  S1 for listings that have a definition): the release is known. A permitted
  tag gets `Permitted` (rank 4 over rank 1). An unpermitted tag gets `Held`. An
  overlay tag gets `Held` with the overlay explanation, because a hold wins a
  tie at rank 4 and no permit names it.
- **Final check:** an artifact fixes its release (`artifact()`, 413–417), so the
  same result holds on the downloaded bytes.
- **A release nobody has seen**, such as next week's test build or the next
  full beta, is `Held` from the moment Core reads it. No observation,
  publication or format change is involved.
- **Recommendation:** `prefers_reviewed_listing_downloads` (671–677) already
  steers selection to the newest explicitly permitted release when a
  whole-listing hold has scoped permits.
- **Player copy:** the existing `reviewed-packages-only` extent
  ([7.3](#73-player-copy)).
- **Older readers:**
  - Previews 14 and later read typed restrictions (format 15). On each reader
    still receiving updates, the form takes effect at the next publication.
  - Readers at format 14 or lower see the legacy string as a whole-listing
    hold. That fails closed; only the frozen legacy target serves them, and it
    is unchanged.

The managed definitions `djultra64-blocksphere`, `f-zero-snes-recomp`,
`open-nectar-pikmin` and `star-fox-enhanced` already use the same shape: a
whole hold with reason `upstream-transition-unreviewed` and exact permits.
Their permits name only `activate`.

### 4.2 One line definition

Revision 2 had a mismatch. The pipeline grouped by tag shape, while Core used
an authored pattern, so a build could be held but never queued. The
reviewed-only form removes it:

- **Withholding** has one definition, and it is Core's: a release of the
  listing's repository that no exact decision names is held. No heuristic
  takes part.
- **The queue** lists exactly the same set: every observed release of the
  repository that no exact hold or permit names. Every withheld release is
  therefore queued, whatever its tag. A renamed line such as `test2-…` or
  `preview-…` is held and queued like any other.
- **Shape** only groups and labels releases inside one queue entry, so a
  reviewer can decide a batch at once. The shape rule: split the tag at `-`,
  `_`, `.`, `+` and `/`; replace digit runs with `#`; drop a trailing counter.
  A shape the repository has not shown before gets the label `new-shape`.
  - `test-2026-11-19-windows-2` → `test.#.#.#.windows`
  - `v1.6.0-beta.7` → `v#.#.#.beta`
- **Who authors a decision:** the maintainer who reviews the queue entry, as a
  reviewed catalog change. Nothing generates a permit, hold or pattern.

### 4.3 Typed outcomes and the grouped queue

A new script, `scripts/release-line-review.mts`, reads:

- the committed catalog source;
- an observer report in the shape `observerListingObservations` reads;
- where present, the observer's `listing_release_text` and the facts job's
  package facts.

It uses no network and writes no catalog data. It returns one entry per
upstream repository that has a reviewed-only listing:

```json
{
  "outcome": "unreviewed-releases",
  "repository": "tmcleroy/cps2recomp",
  "listings": ["final-fight-cps2-recomp", "…32 ids"],
  "hold_ids": ["unreviewed-releases"],
  "tracking_issues": [7385],
  "unreviewed": [
    {
      "tag": "test-2026-11-29-windows",
      "shape": "test.#.#.#.windows",
      "published_at": "…",
      "age_hours": 6,
      "evidence": [{ "rule": "text-applies-over-existing-copy", "judged_line": "…" }]
    }
  ],
  "oldest_unreviewed_age_hours": 6,
  "eligible_wait_hours_p50": 18
}
```

Outcomes:

| Outcome                      | Meaning                                                                                                                                                                                            |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `current`                    | Every observed release is named by an exact decision                                                                                                                                               |
| `unreviewed-releases`        | Some are not; they are held and listed                                                                                                                                                             |
| `unknown`                    | The repository's observation is absent or incomplete, or a release lacks a publication time. With the reviewed-only form, nothing is offered meanwhile, because Core holds everything unpermitted. |
| `line-property-contradicted` | Only for the deferred line form ([5](#5-the-line-hold-form-deferred))                                                                                                                              |

- "Newest" and every age use `published_at`, never array order. On revision
  109 the two orders disagree for 13 listings
  ([section 9](#9-measurements)).
- `age_hours` counts from the later of `published_at` and the time the listing
  first carried the reviewed-only hold. A release Portcove already offered
  before the hold started is not counted as waiting since its publication.
- `eligible_wait_hours_p50` is the median time to a permit for releases later
  found usable. It is the over-withholding measure.

### 4.4 Classification evidence

Rules produce evidence for the reviewer. They never change a decision by
themselves.

| Evidence                                                                                                                                                  | Source                                                              | What the review found on the 15 CPS-2 test builds                                                                                                                                                                                                                                                                                                             |
| --------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Judged release text: the first body line with content, kept by the observer for the newest four releases (`releaseTextFact`, `upstream-observer.mts` 690) | Pipeline                                                            | All 15 state their delivery in that line. Overlays say "unpack/unzip it over your copy" or "in place of the old `mvsc.exe`". Fresh builds say "…into a folder of its own, or over your copy" or "over your copy, or into a new folder". A literal phrase list would miss most overlays. A broad "over your copy" rule would also hold the three fresh builds. |
| Package shape: archive member lists through Core's `inspect-listing-artifact`                                                                             | Pipeline (the facts job reads only the latest stable release today) | Not measured. Sizes do not separate the kinds. The motivating overlay is larger than the full beta's zip, so a "package complete" rule would probably nominate it as usable ([D3](#d3-may-rules-decide)).                                                                                                                                                     |
| Reading the release                                                                                                                                       | Reviewer                                                            | Decides all 15                                                                                                                                                                                                                                                                                                                                                |

A rule is reported with its agreement per direction: how often it says
"applies over an existing copy" when the reviewer said overlay, and how often
it says "fresh" when the reviewer said fresh. Slice S0 records both on the 15
builds.

### 4.5 Which listings use it

The form fits a listing whose repository has a reviewed held release on a line
whose kind the tag cannot show.

| Listings                                         | Fit                                                | Why                                                                                                                                              |
| ------------------------------------------------ | -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| 32 CPS-2 Recomp                                  | Yes                                                | Mixed test line; each new release needs reading                                                                                                  |
| 4 OpenGromada                                    | No change                                          | Each already has a whole-listing hold                                                                                                            |
| Super Metroid (managed, artifact-scoped defects) | No                                                 | A defective `v0.4.7` does not make `v0.4.8` suspect. Its newest observed release, `v0.4.16` (published 2026-11-29), is unheld and stays offered. |
| 91 mixed-line listings with no hold              | No, until a reviewer finds an unusable build there | [D6](#d6-mixed-lines-without-any-hold)                                                                                                           |

The cost is that every new release of a CPS-2 listing waits, full betas
included. At the observed rate, 15 test builds and at least 5 full betas
appeared in 11 days. That is about 1.8 releases a day, at least 3.5 of them full
releases a week ([section 9](#9-measurements)).

### 4.6 Review cadence and over-withholding

- **Where entries surface.** The report runs inside each catalog publication,
  which already reads observations and emits a receipt with package-change
  prompts for held listings (`docs/CATALOG.md` "Acquisition restrictions"). Its
  entries join that receipt. A publication also follows each CI-green push to
  `main`, so surfacing does not depend on scheduled runs alone. Scheduled
  workflows in this repository arrive 7–10 hours late or not at all.
- **Who reviews.** The maintainer of the hold's tracking issue (#7385 for
  CPS-2). The decision is one reviewed catalog change for the repository: add
  tags to the overlay hold or to the permit.
- **How fast.** An owner decision ([D7](#d7-review-cadence)). Releases arrive
  about daily. A usable release then waits for the review, plus CI and
  publication, plus the client's 12-hour listing refresh. A daily review pass
  bounds its wait to about two days. A review within a few hours of the
  receipt bounds it to about one day.
- **What is visible.** Each entry carries `oldest_unreviewed_age_hours`. The
  receipt totals releases waiting, their oldest age, and the median wait of
  releases later permitted.
- **Safety does not depend on cadence.** Under this form, a late review only
  delays a usable release. It never exposes an unusable one.

## 5. The line hold form (deferred)

A line hold would let new full releases flow without review while holding new
test builds. It is not chosen now, and is kept as an option for D4.

### 5.1 What it would be

- A hold scoped by a new `release_patterns` dimension (`test-*`), with reason
  `upstream-transition-unreviewed`.
- The same exact overlay hold and exact permits for usable test builds. Full
  releases need no permit.
- It needs listing format 23, because released readers refuse unknown scope
  keys (`RestrictionScope` and `PortListing` deny unknown fields).

### 5.2 Why it is deferred

- **Bundled fallback un-holds older readers.** A reader that refuses format 23
  keeps its last accepted directory until its provenance expires, then uses
  its bundled directory (`docs/SIGNED-CATALOG.md`, compact delivery). The
  bundled CPS-2 state at each tag:

  | Preview | Bundled CPS-2 hold                                         |
  | ------- | ---------------------------------------------------------- |
  | 14–22   | none on any of the 32 rows                                 |
  | 23, 24  | the 11-tag overlay hold, without `test-2026-11-28-windows` |

  After a format-23 raise, Previews 22–24 would eventually offer the overlay
  build, and Preview 22 every test build. That is a silent un-hold.

- **Projection fails open on gaps.** Before the raise, older readers would need
  the pattern projected to exact tags at publication. At revision 113 none of
  the 32 CPS-2 rows carries an `upstream_observation`. The delivery binds each
  observation to the listing declaration, including its `restrictions`
  (`scripts/listing-observation-delivery.mts` 248–257). #9626's hold edit
  changed all 32 declarations, so their observations wait for re-observation.
  Any hold edit opens such a gap. A burst of more than four releases between
  observations also escapes the window (register DM-01).
- **The reviewed-only form avoids both.** It needs no format change, and Core
  decides with the release list it reads itself.

If the owner later prefers the line form, the conditions are:

- `unknown` or an incomplete window projects the reviewed-only form, a
  whole-listing hold plus permits, never "observed tags only";
- the raise waits until the minimum supported preview's bundled directory
  carries an equivalent hold, or the owner accepts the bundled fallback of
  Previews 22–24 in writing.

### 5.3 Grammar and precedence, kept for that option

- Values follow `pattern = [literal] 1*( "*" [literal] )`, where a literal is
  one or more of `ALPHA / DIGIT / "-" / "_" / "." / "+" / "/"`.
  - Each value is 1–255 bytes, with at least one `*`, none adjacent, and at
    least one literal byte.
  - A permit cannot set it, and a scope cannot combine it with `releases`.
  - Matching is anchored, case-sensitive and uses the two-pointer wildcard
    algorithm: at most 255 × 255 steps per value, with no regular expression
    from catalog data.
- Rank order: artifacts 6, releases 5, release patterns 4, inputs or
  components 3, platforms 2, whole 1. A hold wins a tie, and exact decisions
  outrank a line hold.
- The report then uses the authored pattern as the one line definition, and
  lists every tag the pattern matches that no exact decision names. A
  matching member a reviewer finds usable raises `line-property-contradicted`
  if the line was declared uniform.

### 5.4 Options considered for naming a class

| Option                                                                | On the CPS-2 data                                                                           | Verdict                                                              |
| --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| Tag line `test-*` as a property hold                                  | Holds 12 overlays and 3 usable builds                                                       | Wrong                                                                |
| Core `is_prerelease` (`release.rs` 3713–3740)                         | Holds every test build and every `v1.6.0-beta.*`                                            | Wrong                                                                |
| Provider flag alone                                                   | Holds the test builds plus `v1.6.0-beta.1`, `v0.4.0-beta.1` and `v0.3.0`                    | Wrong                                                                |
| Only reviewed releases offered: whole hold plus exact-release permits | Holds overlays and every unseen release; offers the reviewed fresh builds and full releases | **Chosen.** It needs no pattern permit, since the permits are exact. |
| Line hold plus exact decisions (format 23)                            | As above, but new full releases flow without review                                         | Deferred ([5.2](#52-why-it-is-deferred))                             |
| Generated exact holds at publication                                  | Holds observed unreviewed tags                                                              | Not chosen: it fails open on observation gaps                        |

## 6. Compatibility with released clients

The chosen form changes no format. What each generation does:

| Generation                  | Target it reads                                                                    | Today (revision 113)                                                   | With the reviewed-only form                                               |
| --------------------------- | ---------------------------------------------------------------------------------- | ---------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| Preview 13 and earlier      | Frozen legacy target, format 11, revision 49                                       | 12 CPS-2 rows (those with definitions), none held; Final Fight absent  | Unchanged: the target is frozen                                           |
| Previews 14–21              | Compact; each maximum is below the live format 21, so each refuses the live target | Last accepted directory, then the bundled one, which has no CPS-2 hold | Unchanged. Already exposed; only an application update helps.             |
| Previews 22–23 (maximum 21) | Live compact target                                                                | 12-tag overlay hold                                                    | Holds every unreviewed release at decision time from the next publication |
| Preview 24 (maximum 22)     | Live compact target                                                                | As above                                                               | As above                                                                  |
| Later previews              | Live compact target                                                                | As above                                                               | As above, plus S1's recommendation and picker changes                     |

- No generation becomes less restricted.
- Previews 22–24 keep receiving listing updates, because there is no raise.
- If their provenance later expires for another reason, their bundled
  directories hold less than the live form (as tabled in
  [5.2](#52-why-it-is-deferred)). This design does not cause that, and does
  not fix it.

**64-value cap.** Each scope accepts at most 64 values (`MAX_SCOPE_VALUES`):
class 4 in the register, and class 1 for released readers, which refuse a
carrier above it.

- **Permits.** In the reviewed-only form, the permit list grows by each usable
  release: about 3.5 full releases and 2 fresh builds a week at the observed
  rate. It reaches 64 values in roughly two months.
- **Overlay hold.** It holds 12 tags today. Overlay builds need no exact hold
  in this form, because the whole hold already covers them. The list only
  keeps a specific explanation.
- **Path when a list fills.** A second restriction of the same effect, reason
  and explanation (`reviewed-releases-2`, …). Validation accepts it, and the
  64-restriction carrier limit allows about 60 such lists.
- **Last resort.** Prune permits for releases older than the picker can reach,
  which only withholds.

**The managed carrier.** Not used. `PortDefinition` accepts unknown fields, so
a new definition field would fail open. The four managed whole holds above
already use only fields older readers understand.

## 7. Recommendation and picker

### 7.1 Recommendation

- `GithubCatalogDownloadScope.listing_rules` is set for every listing with
  restrictions. The `listing_only &&` guard on
  `service/catalog_download.rs` 954 goes, and the scope receives the combined
  `EffectiveRestrictions` of both carriers.
- In `select` (`release/catalog_download.rs` 32–102), a release is selectable
  only if:
  - the restrictions do not hold it with the release known;
  - at least one platform-suitable package is not held, judged by its provider
    digest where one is reported. A package without a digest stays
    selectable, and the final check still applies.
- `select_channel_candidate` is unchanged: the newest selectable release of the
  channel. Beta falls back to the newest selectable stable release.

**Every recommendation this changes.** Listings with a definition today pass no
listing rules into selection, and no carrier passes managed rules.

| Listings                                                                                                                                                           | Today                                                                         | After S1                                                            | Visible to the player                                                                           |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- | ------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| 20 CPS-2 listing-only (Final Fight among them)                                                                                                                     | Already skip exactly held tags; #9626 alone moved Final Fight off the overlay | The newest permitted release (`prefers_reviewed_listing_downloads`) | Only through the reviewed-only form                                                             |
| 12 CPS-2 with a definition                                                                                                                                         | Recommend the newest release even when held; its packages are then withheld   | The newest permitted release                                        | Yes: a downloadable release instead of an empty offer                                           |
| 5 with a definition and a whole-listing listing hold (`commander-keen-4-omnispeak`, `grand-theft-auto-san-andreas-unity`, `linewars-ii-sdl3`, `naev`, `teeworlds`) | Select a release internally; the offer is refused as a whole                  | No release                                                          | Expected none, since the offer is already refused when nothing can be permitted. S1 asserts it. |
| 4 managed whole holds (`djultra64-blocksphere`, `f-zero-snes-recomp`, `open-nectar-pikmin`, `star-fox-enhanced`)                                                   | Recommend a release whose download is then refused                            | No release, because their permits name only `activate`              | The empty state shows earlier                                                                   |
| Super Metroid                                                                                                                                                      | Newest release, `v0.4.16`, unheld                                             | Unchanged while the newest is unheld                                | None today                                                                                      |

### 7.2 Release picker

`CatalogDownloadRelease` (`service/package_selection.rs` 67–72) gains
`hold: Option<DownloadHoldSummary>`. It is additive, optional and omitted when
`None`. Transport types are regenerated with `check-transport-contract.mts
--write`, and CLI JSON gains an optional field. No signed format changes.

- **Window.** `RELEASE_LIMIT` (10) counts selectable releases.
  - Core reads further provider pages of 100 releases each. It stops when it
    has 10, when the history ends, or at `MAX_RELEASE_WINDOW` (1,000 releases,
    10 page reads).
  - That is the existing per-browse request budget (register PV-08, class 4).
    Extra reads happen only when held releases fill the first page. CPS-2's 36
    releases fit in one page.
  - Held releases Core passes are returned with `hold` set, and the options
    carry `held_release_count`.
- **Presentation (recommended, [D5](#d5-how-the-picker-shows-held-releases)).**
  Desktop omits releases whose `hold` is set and shows one summary line
  ([7.3](#73-player-copy)). A held saved or explicit selection is shown
  selected, with its own line. Desktop decides nothing; it hides or labels
  what Core marked.
- Choosing a held release is still refused at offer, at **Review download** and
  at the final check.

### 7.3 Player copy

Desktop chooses the lead from the hold's reason and extent
(`DownloadHoldNotice.tsx`). An unreviewed hold is temporary, so its copy says
Portcove hasn't checked yet, not that it can't. New strings, to be reviewed
under [Content design](../CONTENT-DESIGN.md):

| Where          | Reason and extent                                          | Lead                                                                    | Next                                     |
| -------------- | ---------------------------------------------------------- | ----------------------------------------------------------------------- | ---------------------------------------- |
| Listing notice | `upstream-transition-unreviewed`, `reviewed-packages-only` | "Portcove hasn't checked some versions of this game yet."               | "Versions it has checked are available." |
| Picker summary | Any held release omitted                                   | "Some versions aren't listed because Portcove can't download them yet." | **Technical details** gives the reasons  |
| Held selection | `upstream-transition-unreviewed`                           | "Portcove hasn't checked this version yet."                             | "Choose another version."                |
| Held selection | any other reason                                           | "Portcove can't download this version."                                 | "Choose another version."                |

- The authored explanation stays supporting evidence in **Technical
  details**. For the CPS-2 whole hold it reads: "Portcove checks each new
  CPS-2 Recomp release before offering it. Some releases must be applied over
  an existing copy."
- The explanation names no build kind, so it stays true for any new release.

## 8. Limits

Classes follow the [restriction register](../RESTRICTION-REGISTER.md#how-to-read-this-register).

| Limit                                                  | Class                                                         | Typed outcome or continuation                                                                            | Disposition                                                     |
| ------------------------------------------------------ | ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| `MAX_SCOPE_VALUES` (64 per scope list)                 | Register 4. For released readers 1 (fixed in their binaries). | Split into further restrictions of the same effect, then prune unreachable permits                       | Unchanged here. It never decides whether a new release is held. |
| `MAX_RESTRICTIONS` (64 per carrier)                    | Register 4. For released readers 1.                           | Bounds the split path at about 60 lists of 64                                                            | Unchanged; its register row stays with #1422                    |
| `RELEASE_LIMIT` (10)                                   | 3                                                             | "Show older"                                                                                             | Kept; counts selectable releases                                |
| `MAX_RELEASE_WINDOW` (1,000; 10 page reads per browse) | 4 (PV-08, unassigned)                                         | With fewer than 10 selectable releases, `release_history_complete: false` and `held_release_count`       | Not changed here                                                |
| Observed releases and text per listing (4)             | 4 (DM-01)                                                     | Under the reviewed-only form, a release outside the window is held and reported `unknown`, never offered | Not changed here                                                |
| Pattern length 255 bytes (deferred line form only)     | 3                                                             | Authoring refusal `release-pattern-invalid`                                                              | Only if D4 chooses the line form                                |

## 9. Measurements

Method and inputs are in the [appendix](#appendix-measurement-method).

**Release-scoped holds and the form each would use.**

| Holds                                                                                     | Line                                               | Form          |
| ----------------------------------------------------------------------------------------- | -------------------------------------------------- | ------------- |
| 32 CPS-2 Recomp (20 listing-only, 12 with a `user-prepared` definition, all Beta channel) | Mixed test line: 12 overlay, 3 fresh               | Reviewed-only |
| 4 OpenGromada                                                                             | Plain versions; each also has a whole-listing hold | Unchanged     |
| Super Metroid (managed, 8 exact artifacts)                                                | Plain versions                                     | Unchanged     |

**Stale holds.** At `48e6291f9` and live revision 109, each CPS-2 hold lacked
exactly one overlay tag, `test-2026-11-28-windows`. Revision 113 carries it.

**Observation gap.** At revision 113, 0 of the 32 CPS-2 rows carries an
`upstream_observation`. At revision 109, 31 carried a complete one. The cause is
the declaration binding described in [5.2](#52-why-it-is-deferred). How long
re-observation takes is UNKNOWN.

**Review load under the reviewed-only form.**

- Releases of `tmcleroy/cps2recomp` from about 2026-11-18 to 2026-11-28: 15 test
  builds and at least 5 full betas (`v1.6.0-beta.3` to `.7`). That is about 20
  releases in 11 days, roughly 1.8 a day and 12.7 a week.
- Before `test-2026-11-28-windows`, the test builds were 11 overlays and 3
  fresh builds.
- The publication times of `beta.3` to `.6` are UNKNOWN to this document. The
  rate assumes `beta.2` existed by the listing date, 2026-11-18.
- Under the deferred line form, only the test builds wait: about 1.4 a day.

**How widespread mixed lines are.** These counts cover the newest four
releases, by `published_at`, of each of the 2,878 listings with a complete
observation at revision 109. They are lower bounds.

| Measure                                                                                         | Including CPS-2                              | Excluding CPS-2                              |
| ----------------------------------------------------------------------------------------------- | -------------------------------------------- | -------------------------------------------- |
| Unheld observed releases whose tag has a line word                                              | 267 releases, 170 listings, 129 repositories | 236 releases, 139 listings, 128 repositories |
| Listings with both an unheld line-word release and a plain release                              | 122 listings, 84 repositories                | 91 listings, 83 repositories                 |
| … where the newest release by `published_at` is the line-word release                           | 75                                           | 44                                           |
| … the same by array order (for comparison)                                                      | 62                                           | 31                                           |
| Listings whose observed-window recommendation is an unheld line-word release: Stable or default | 23 (21 repositories)                         | 23                                           |
| … Beta                                                                                          | 36 (5 repositories)                          | 5                                            |

- None of the 91 has a held release, so nothing here withholds for them.
  Whether any of their builds is unusable is UNKNOWN; CPS-2 shows the tag
  cannot tell.
- A listing whose normal channel is nightly would, under the reviewed-only
  form, hold every nightly until reviewed. That is why D6 recommends review
  before any such listing adopts it.
- Of the 267 releases, 210 have the provider flag set. The most common words
  are `test` (106), `nightly` (45), `build` (36), `dev` (27) and `latest` (17).
  The counts are heuristic, and the recommendation counts ignore namespace,
  stream and package filters.

## 10. For the owner: what changes in plain language

**What Portcove withholds.**

- For the 32 CPS-2 Recomp games, Portcove offers only releases a maintainer has
  checked. Every new release waits for that check, full collection betas
  included, because nothing in a release's name shows whether it must be
  applied over an existing copy.
- The 12 known overlay builds stay held. The 3 fresh test builds and the
  checked full releases stay available.
- Nothing changes for other listings. 91 listings mix test or nightly builds
  with full releases. They are only reported for review.

**What Portcove recommends.**

- Never a release it would refuse to download. This applies to all listings.
  It changes the 12 CPS-2 games with a definition, which get a downloadable
  recommendation instead of an empty offer.
- 9 managed listings whose downloads are already refused stop naming a release
  internally. Players should see no difference, and S1 tests it.

**What Portcove shows.**

- The version list shows only versions Portcove can download, plus one line
  saying that others aren't listed yet.
- A version waiting for review says Portcove hasn't checked it yet.
- Ten downloadable versions are listed by default.

**Maintainer work.** About two CPS-2 releases a day to check, grouped in one
entry with the release text and its age. One catalog change per decision
covers all 32 games.

**Older applications.**

- Previews 22–24 get the new form at the next publication, with no format
  change, and stay on listing updates.
- Previews 21 and earlier already receive no listing updates, and their
  bundled catalogs carry no CPS-2 hold. They can offer overlay builds today.
  Only an application update changes that.

**Residual risks.**

- A usable new release waits for the review, plus publication and the client's
  refresh. With daily review that is up to about two days.
- Overlay builds can appear in another asset, as with the two `mvsc-…` builds.
  The reviewer reads the text either way.
- If upstream renames its lines, nothing escapes: every unreviewed release is
  held and queued.
- Previews 13 and earlier, and Previews 14–21 once on bundled data, still offer
  CPS-2 overlay builds.

### Decisions that are the owner's

#### D1. Which mechanism holds a new build nobody has classified

The issue's acceptance criteria 1, 3 and 5 need replacing
([section 13](#13-proposed-acceptance-wording-for-9627)).

| Option                                   | Effect                                                                                    | Cost                                                                                                        |
| ---------------------------------------- | ----------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| **(a) Reviewed-only form (recommended)** | Every unreviewed release is held at decision time on every reader still receiving updates | About 1.8 CPS-2 releases a day to review, full betas included                                               |
| (b) Line hold, format 23                 | Only new test builds wait                                                                 | Format raise; older readers lose holds on bundled fallback; projection gaps ([5.2](#52-why-it-is-deferred)) |
| (c) Generated exact holds at publication | No review of full releases                                                                | Fails open after every hold edit and on bursts                                                              |
| (d) Hold every `test-*`                  | No review                                                                                 | Withholds 3 usable builds and every future one                                                              |

#### D2. Which listings adopt the reviewed-only form

| Option                                                                                         | Effect                                                          | Cost                                                    |
| ---------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | ------------------------------------------------------- |
| **Only listings with a reviewed held release on a line the tag cannot classify (recommended)** | CPS-2 now; others only after a reviewer finds an unusable build | A first unusable build elsewhere is offered until found |
| Every listing with any release-scoped hold                                                     | Adds OpenGromada, which is whole-held already                   | None today; more review later                           |

#### D3. May rules decide

| Option                                        | Effect                                                                                                                                                      |
| --------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Evidence only (recommended)**               | Rules sort the queue; a person decides. The CPS-2 text shows why: the same words appear in overlay and fresh builds, and package size points the wrong way. |
| A rule may keep a release held without review | No change in effect: unreviewed releases are already held                                                                                                   |
| A rule may permit                             | Not offered: it would let a heuristic grant a download                                                                                                      |

#### D4. Whether to pursue the line form later

| Option                                                          | Effect                            | Cost                                                                                                                       |
| --------------------------------------------------------------- | --------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| **Not now (recommended)**                                       | No format raise for this          | Full betas keep waiting for review                                                                                         |
| Later, with the two conditions in [5.2](#52-why-it-is-deferred) | Full releases flow without review | A format raise, the minimum supported preview moves, and the bundled-fallback condition must be met or accepted in writing |

#### D5. How the picker shows held releases

| Option                                       | Effect                                                                        |
| -------------------------------------------- | ----------------------------------------------------------------------------- |
| **Omit with one summary line (recommended)** | Every listed version works; the reason is one tap away                        |
| Show held rows as unavailable                | Everything visible, but the list fills with versions the player cannot choose |

#### D6. Mixed lines without any hold

| Option                                                               | Effect                               | Cost                                                     |
| -------------------------------------------------------------------- | ------------------------------------ | -------------------------------------------------------- |
| **Report for review first (recommended)**                            | S0 lists the 91 listings             | Any unusable build there stays offered until found       |
| Adopt the reviewed-only form automatically where a line word appears | Closes the gap without per-game work | Every nightly of a nightly-only listing waits for review |

#### D7. Review cadence

| Option                                                                         | Usable-release wait (review, CI and publication, 12-hour refresh) |
| ------------------------------------------------------------------------------ | ----------------------------------------------------------------- |
| **A review pass within a few hours of each publication receipt (recommended)** | About one day                                                     |
| Daily                                                                          | Up to about two days                                              |
| Weekly                                                                         | Up to about eight days                                            |

## 11. Slices

Each slice is one pull request with its own issue acceptance. "Skew" names the
workflows that run changed scripts and the revision each runs from.

**S0. Review queue report (read-only).** `scripts/release-line-review.mts`:
outcomes, grouping, shapes, ages, the over-withholding measure, the catalog-wide
counts, and the rule agreement on the 15 CPS-2 test builds.

- _Owner decision:_ none.
- _Collides with:_ nothing.
- _Acceptance:_
  - fixture tests cover `current`, `unreviewed-releases`, `unknown` and a
    renamed line;
  - every withheld release is queued;
  - ages use `published_at` bounded by hold start;
  - the rule agreement per direction is attached.
- _Skew:_ none until S2 wires it.

**S1. Recommendation and picker (Core and Desktop).** The combined carriers in
selection, the selectable-release rule, `hold`, `held_release_count`, the
window and the copy in [7.3](#73-player-copy).

- _Owner decision:_ D5; it can start on the default.
- _Collides with:_ the catalog download service and `CatalogDownload.tsx`.
- _Acceptance:_
  - catalog-download tests: no held release is recommended, for listing-only
    and managed listings, including a window filled with held releases;
  - the nine changed managed listings are asserted as in
    [7.1](#71-recommendation);
  - Desktop browser tests for omitted rows, the summary and held selections;
  - a native observation against the live catalog of a CPS-2 row **with a
    definition** (for example `cps2recomp-street-fighter-alpha`), the
    discriminating case, plus `final-fight-cps2-recomp`.
- _Skew:_ none; it ships in the application.

**S2. Queue in the publication receipt.** The publisher runs S0's report and
adds its entries and totals to the receipt.

- _Owner decision:_ D7.
- _Collides with:_ the publication and observer lead
  (`scripts/listing-observation-delivery.mts`, `catalog-publish.yml`).
- _Acceptance:_ a receipt from a live publication shows the CPS-2 entry with
  ages; the review cadence is recorded on #9627.
- _Skew:_ `catalog-publish.yml` runs from the head of `main`, but it runs
  publisher scripts after checking out the newest CI-green `main` commit. The
  report must be optional in the script until a green commit has it, or the
  workflow waits for a supporting commit, as the cover-replacement step does.

**S3. CPS-2 data in the reviewed-only form.** One catalog change: the whole
hold, the unchanged overlay hold, and permits for the 3 fresh builds and each
full release a reviewer accepts. It extends the Core test
`cps2_collection_holds_apply_only_to_the_reviewed_overlay_releases`.

- _Owner decisions:_ D1 and D2.
- _Collides with:_ catalog data, owned by the #9626 author. Sequence after any
  open CPS-2 change.
- _Acceptance:_
  - the Core test: 12 overlays held; the 3 fresh builds and `v1.6.0-beta.7`
    offered; an unseen `test-2099-01-01-windows` and an unseen
    `v1.6.0-beta.99` held, at offer and final check;
  - the legacy projection test;
  - a native run per the replaced criterion 5;
  - read-back of the first publication on Preview 24, including its
    behaviour after provenance expiry: the bundled 11-tag hold is the floor it
    already had.
- _Skew:_ catalog generation runs in CI. Publication runs from the newest
  CI-green commit; no workflow change.

**S4. Line form (only if D4 chooses it).** As [section 5](#5-the-line-hold-form-deferred),
with its two conditions as acceptance.

S0 and S1 can start now. S3 needs D1 and D2, and S2 needs D7.

## 12. Answers to the issue's open questions

1. **Compatibility rule.** No new scope is delivered. The reviewed-only form
   uses fields every format-15 reader evaluates. A future line scope needs a
   raise whose bundled fallback and projection gaps
   [section 5.2](#52-why-it-is-deferred) states.
2. **Who computes membership.** Core alone decides, from exact decisions. The
   pipeline only reports and gathers evidence.
3. **Class vocabulary.** None of tag line, Core's prerelease verdict or the
   provider flag fits CPS-2. The property lives in the release text, which a
   reviewer reads.
4. **Precedence.** The existing rule: exact permits and holds (rank 4) outrank
   a whole hold (rank 1), and a hold wins a tie.
5. **#8538, #8496 and #9619.** This uses #8538's typed model unchanged. It needs
   neither #8496's gate nor anything from #9619.
6. **Stale-line signal.** Under this form nothing goes stale. Every release a
   decision does not name is held and queued. The receipt's package-change
   prompts stay as evidence.

## 13. Proposed acceptance wording for #9627

For the lead to apply after review, replacing criteria 1, 3 and 5:

1. **New releases of a held line.** When a download hold names some releases of
   an upstream line whose kind the tag cannot show, a release of that
   repository that no reviewed decision names is withheld from offer,
   recommendation and download until classified. It is reported as
   `unreviewed-releases`, in one grouped entry per repository. Core decides from
   exact decisions only, and the queue reports the same set. Text or package
   rules are reviewer evidence. Only a reviewed data change makes a release
   eligible. On the CPS-2 data, the 12 reviewed overlay builds stay held;
   `test-2026-11-18-windows`, `-18-windows-2`, `-23-windows` and
   `v1.6.0-beta.7` stay offered; an unseen release is held. Heuristics never
   permit.
2. **Grouped review queue.** For each repository with a reviewed-only listing,
   each publication receipt reports unreviewed releases in one grouped entry,
   with:
   - the hold, reason and tracking issue;
   - the new tags and rule evidence;
   - their age, measured from `published_at`, bounded by the hold's start.

   Outcomes are `current`, `unreviewed-releases` and `unknown`. An absent or
   incomplete observation never offers a release. The owner's review cadence
   is recorded, and queue age and the median wait of later-permitted releases
   are visible.

3. **Final Fight verified.** The 32 CPS-2 holds are expressed in the chosen
   form. A native run against the live catalog, of `final-fight-cps2-recomp`
   and of one CPS-2 row with a definition, shows:
   - no overlay or unreviewed release offered or recommended;
   - the reviewed fresh builds and reviewed full releases offered;
   - a reviewed release recommended on Beta.

   After the first publication carrying the form, a released reader at the
   previous release is read back. It keeps every hold, including after its
   provenance expires, at the level of its bundled directory.

## Appendix: measurement method

- **Catalog holds.** `crates/portcove-core/catalog/listings.json` and
  `catalog.json` at `48e6291f9`, with CPS-2 rechecked at `d6e6d0be5`.
  - A release-scoped hold is a `hold` with a nonempty `scope.releases`.
  - Listings with a definition are those whose id is in `catalog.json`. 17
    definitions carry listing restrictions: 12 CPS-2, plus 5 with a
    whole-listing hold.
- **Managed holds.** The four whole `upstream-transition-unreviewed` holds and
  Super Metroid's artifact holds are in each port's
  `integration.acquisition_restrictions`.
- **Bundled directories.** `git show nightly-0.1.0-preview.N:crates/portcove-core/catalog/listings.json`
  for N = 14 to 24. Each has 32 CPS-2 rows.
  - 14 to 22: no restriction or legacy string on any of them.
  - 23 and 24: each carries one 11-tag hold without `test-2026-11-28-windows`.
- **Live listing targets.** Both read on 2026-11-29 from the public Pages site.
  Each target matched its signed digest, and each decoded body matched its
  `decoded_sha256`.
  - Policy 123 (timestamp 123): `catalog.listings.compact.json`, SHA-256
    `66d3b644…2cb23`. Revision 109, format 21, 3,075 listings, 2,878 with a
    complete observation (`release_limit` 4).
  - Policy 128 (timestamp 128): SHA-256 `74c2e21d…bae9aa8`. Revision 113,
    format 21, 3,110 listings. All 32 CPS-2 rows carry the 12-tag hold and none
    has an observation. `super-metroid-recomp` observes `v0.4.16` to `v0.4.13`.
- **Frozen legacy target.** `catalog.listings.json`, SHA-256 `9a025755…e80e6e6`,
  revision 49, format 11, 1,193 listings; 12 CPS-2 rows, none held.
- **Line word.** One of `test`, `nightly`, `continuous`, `snapshot`, `canary`,
  `experimental`, `autobuild`, `dev`, `devbuild`, `ci`, `rolling`, `latest`,
  `build`, `pre-release`, `prerelease`, `wip`, `unstable`, `daily` or `weekly`.
  The word must sit at the start of the tag or after `-`, `_`, `.`, `/` or `+`,
  and be followed by the end, a separator or a digit. Case is ignored.
- **Held.** A release counts as held if a download hold names it exactly, or
  if the listing has a download hold with no scope.
- **Newest.** By `published_at`, with array order shown for comparison.
- **Recommendation counts.** A replica of `is_prerelease` and
  `select_channel_candidate` over the observed window, in provider order,
  without namespace, stream or package filters.
- **CPS-2 upstream facts.**
  - The 2026-11-29 release-list read recorded on #9627.
  - Asset names and judged text lines from the independent review's upstream
    read; this session could not read the repository.
  - Sizes from the revision-109 observation.
