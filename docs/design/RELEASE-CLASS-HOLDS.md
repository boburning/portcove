# Holding unreviewed releases of a held line (design, November 29, 2026)

> **Status: PROPOSED design, revision 2.** Nothing here is implemented or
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
- **Revision 2** replaces the central example and the chosen mechanism. Revision
  1 took the issue's diagnosis at face value and proposed holding every `test-*`
  build. That would have held three test builds a reviewer had found usable.
  [Section 1](#1-what-the-leads-first-diagnosis-got-wrong) states the errors.
- **Source:** code read at `main` `48e6291f9`. CPS-2 hold data rechecked at
  `main` `d6e6d0be5`, which merged [#9626](https://github.com/boburning/portcove/pull/9626).
  Core paths are relative to `crates/portcove-core/src/`; catalog files are in
  `crates/portcove-core/catalog/`.
- **Measurements:** committed catalog data; the live signed compact listing
  target of policy version 123 (delivery revision 109, listing format 21); the
  frozen legacy target (revision 49, format 11); and the 2026-11-29 upstream
  read recorded on #9627. The method and digests are in the
  [appendix](#appendix-measurement-method). Values these inputs cannot settle
  are marked UNKNOWN.
- **Out of scope:** which holds exist and why, rights decisions, per-game code,
  and widening any download. A pattern, rule or heuristic may only withhold.

## 1. What the lead's first diagnosis got wrong

The issue, the lead's brief and revision 1 of this design all said four test
builds were "missed" by the CPS-2 hold and that the hold should cover every
`test-*` build. That was wrong.

- **Three of the four were eligible on purpose.** `test-2026-11-18-windows`,
  `test-2026-11-18-windows-2` and `test-2026-11-23-windows` are test builds that
  extract as a usable fresh copy. [#9403](https://github.com/boburning/portcove/pull/9403)
  held only the eleven test builds whose release text says to apply them over
  an existing copy, and kept the three fresh-extractable ones "available under
  their own conditions". Core's
  `cps2_collection_holds_apply_only_to_the_reviewed_overlay_releases` test
  (`acquisition_restriction_tests.rs`) already asserted at `48e6291f9` that
  these three tags are not held. Revision 1 read that file's neighbours and
  missed it.
- **Only one tag was stale.** `test-2026-11-28-windows` is an overlay build. It
  was the only reviewed-class release missing from the hold, and it was the one
  Portcove recommended. "32 of 36 holds stale" was true only by that one tag.
  #9626 (merged as `d6e6d0be5`) added it to all 32 listings. On `main`, no
  CPS-2 hold is stale until upstream publishes the next build.
- **The tag line does not carry the distinction.** Overlay and fresh builds
  share the same tag shape, the same single asset name
  (`CPS2Recomp-windows-x64.zip`), the same provider prerelease flag and nearly
  the same size: 177,646,797 bytes for the overlay `test-2026-11-28-windows`
  against 176,255,998 for the full `v1.6.0-beta.7` Windows zip. A reviewer
  separated them by reading each release's own text. A rule "every `test-*`
  release" would over-hold the very case that motivated the issue.
- **The acceptance criterion inherits the error.** "On the CPS-2 Recomp data
  the class holds every `test-*` build" would hold three usable builds. The
  owner needs to amend it ([D1](#d1-which-mechanism-handles-a-new-build-on-a-held-line)).

What remains true: an exact tag list cannot hold a build published after it,
and that is how the overlay build got recommended. A held release can be the
recommendation for the 12 CPS-2 listings that have a definition. The picker
does not mark held releases, and held builds can push full releases out of its
ten-release window.

## 2. Problem, restated

Some upstream lines mix kinds of release the tag cannot tell apart. In CPS-2
Recomp's `test-*` line, 12 builds are overlays and 3 are usable fresh. Each new
build is one or the other, and today Portcove learns which only when a reviewer
reads it. Between upstream publication and that review, Portcove offers the new
build, and may recommend it. The gap is the defect. A rule that holds the whole
line closes the gap only by withholding usable builds for good.

The goals:

- nothing unusable is offered in the gap;
- nothing usable is withheld for long;
- no catalog edit is needed per release.

## 3. Decisions at a glance

| Question                                                 | Decision                                                                                                                                                                                          | Section                                                             |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| What happens to a new build on a line with a held member | It is **withheld until classified**. The typed outcome is `unreviewed-on-partially-held-line`, in one grouped queue entry per upstream line.                                                      | [4](#4-withheld-until-classified)                                   |
| What can classify it                                     | A rule over the release's own text or package can keep it held. Only a person, by one reviewed data change, can make it eligible.                                                                 | [4.3](#43-classification)                                           |
| Where it is enforced                                     | At publication, as generated exact holds, for every released reader still receiving updates. At decision time, in Core, as a line hold with exact-release permits once listing format 23 is live. | [4.4](#44-enforcement), [6](#6-compatibility-with-released-clients) |
| A hold on a whole class                                  | Only for a line where every member shares the held property, established by review and rechecked on every new member. No current hold qualifies.                                                  | [5](#5-when-a-whole-line-may-be-held)                               |
| Scope syntax for a line                                  | `release_patterns`: anchored, case-sensitive tag globs whose only metacharacter is `*`. Hold-only.                                                                                                | [5.2](#52-pattern-grammar)                                          |
| Recommendation                                           | A held release is never recommended, for listing-only and managed listings.                                                                                                                       | [7.1](#71-recommendation)                                           |
| Picker                                                   | Held releases are omitted, with one line saying some versions are not listed. The ten-release window counts selectable releases.                                                                  | [7.2](#72-release-picker)                                           |
| Limits                                                   | The 64-value scope cap becomes a released-reader fact that projection handles, and it is removed at format 23. No new count limit.                                                                | [8](#8-limits)                                                      |

## 4. Withheld until classified

### 4.1 Lines and partially held lines

A heuristic decides line membership. It may nominate and withhold. It never
decides that a release is usable.

- **Shape.** Lowercase the tag and split it at `-`, `_`, `.`, `+` and `/`. In
  each token, replace each digit run with `#`. Drop a final all-digit token
  that follows a token containing a letter (a repeat counter). Join the tokens
  with `.`.
  - `test-2026-11-19-windows-2` → `test.#.#.#.windows`
  - `v0.4.6` → `v#.#.#`
  - `v1.6.0-beta.7` → `v#.#.#.beta`
- **Line.** Releases of one upstream repository with the same shape. Where
  both provider prerelease flags are observed, they must also agree. An
  unobserved flag counts as agreeing, which can only add withholding.
- **Held member.** A release that a download hold of the listing names by exact
  release or artifact.
- **Partially held line.** A line with at least one held member. It is "partial"
  because unheld members can exist: CPS-2's `test.#.#.#.windows` has 12 held
  and 3 reviewed-eligible members.
- **Unreviewed member.** A member of a partially held line that no restriction
  of the listing names and that no review record covers.
  - If the line has no review record yet, only members published after the
    line's newest named member are unreviewed. The publication time is the
    baseline `restriction-recheck.mts` already uses.
  - So existing eligible builds, such as the three fresh CPS-2 test builds,
    stay eligible without a new edit.

### 4.2 Typed outcome and grouped queue

A new read-only script, `scripts/release-line-review.mts`, reads the committed
catalog source and an observer report in the shape `observerListingObservations`
already reads. It may also read the observer's `listing_release_text` and the
facts job's package facts. It uses no network and writes no catalog data. It
returns one entry per upstream repository and line:

```json
{
  "outcome": "unreviewed-on-partially-held-line",
  "repository": "tmcleroy/cps2recomp",
  "line_shape": "test.#.#.#.windows",
  "held_members": 12,
  "eligible_members": 3,
  "hold_ids": ["upstream-overlay-test-builds"],
  "reason": "no-useful-route",
  "tracking_issues": [7385],
  "listings": ["final-fight-cps2-recomp", "…32 ids"],
  "unreviewed": [
    {
      "tag": "test-2026-11-29-windows",
      "published_at": "…",
      "rule": "overlay-statement",
      "rule_evidence": "the release's judged line"
    }
  ],
  "withheld": true
}
```

- `rule` is `overlay-statement`, `package-incomplete`, `package-complete` (a
  nomination for eligibility, [4.3](#43-classification)) or `none`.
- Other outcomes are `current` (no unreviewed member), `unknown` (the
  observation is not complete, or a publication time is missing) and
  `line-property-contradicted` ([section 5](#5-when-a-whole-line-may-be-held)).
- The report groups by repository and line, so the 32 CPS-2 listings are one
  entry. The tracking issue named by the hold is where the review happens.
  There is no new backlog or status store.

### 4.3 Classification

| Evidence                                                                                                                                                                                                             | Where it is evaluated                                                                                                                                                          | What it can decide                                                                                                      | CPS-2 coverage                                                                                                                                                |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Upstream text says to apply the build over an existing copy (words such as "unzip over", "extract over", "overlay", "patch", "replace the files", "requires the previous release" or "requires an existing install") | Pipeline. The observer keeps each release's title and judged first body line for the newest four releases (`listing_release_text`, `upstream-observer.mts` `releaseTextFact`). | Keep it held, as `overlay-statement`                                                                                    | UNKNOWN. Whether the instruction sits in the title or the judged line, rather than later in the body, is not readable from this session. S0 measures it.      |
| The archive lacks a player program, or lacks files that the line's newest reviewed full release's archive of the same name has                                                                                       | Pipeline. The facts job (`listing-package-facts.mts`) reads archives through Core's `inspect-listing-artifact`, but today only for the latest stable release.                  | Keep it held, as `package-incomplete`                                                                                   | UNKNOWN. Sizes do not separate the kinds ([section 1](#1-what-the-leads-first-diagnosis-got-wrong)), and member lists have not been compared. S0 measures it. |
| The archive has a player program and every file of that full release's archive                                                                                                                                       | Pipeline, same inspection                                                                                                                                                      | Nominate as eligible, as `package-complete`. It does not clear the hold ([D3](#d3-may-package-evidence-clear-a-build)). | UNKNOWN; S0 measures it                                                                                                                                       |
| A reviewer reads the release                                                                                                                                                                                         | Person                                                                                                                                                                         | Either outcome, by one data change                                                                                      | All 15 known test builds (12 overlay, 3 fresh)                                                                                                                |

S0 has a labeled set to test against: the 15 CPS-2 test builds and their
reviewed classes. A rule that disagrees with the reviewer on any of them is not
used.

A person records a decision with one reviewed change per line, never per
listing:

- an overlay build joins the exact hold (today's form);
- an eligible build is recorded as reviewed. Before S3 that is an authoring-only
  `reviewed_eligible` list on the hold, which the generator strips. From S3 it
  is an exact-release permit, which outranks the line hold.

### 4.4 Enforcement

- **Publication (S2), for every released reader.** The publisher adds one
  generated hold per queue entry with `withheld: true`:
  - id `<hold-id>-unreviewed`, operations `download`;
  - `releases` set to the unreviewed tags;
  - reason `upstream-transition-unreviewed`, an existing code;
  - the deciding hold's tracking issue;
  - an explanation such as "Portcove hasn't reviewed this new test build yet.
    Choose a reviewed release for a new setup."
    These are exact tags at the live format, so Previews 22–24 honour them. The
    gap shrinks to the time from upstream publication to the next catalog
    publication plus the client's listing refresh.
- **Decision time (S3 and S4), for capable readers.** The hold is authored as a
  line hold:
  - a hold with `release_patterns: ["test-*"]` and reason
    `upstream-transition-unreviewed`;
  - the existing exact hold of the reviewed overlay builds;
  - exact-release permits for the reviewed eligible builds.
    Core's precedence ([5.3](#53-precedence-and-combination)) makes an exact
    permit or hold outrank the line hold. Every unclassified build is held from
    the moment Core sees it, with no publication lag. Here the pattern claims no
    property of the line. It names the line whose new members wait for review.
    Its permits are exact, so data never grants by pattern.

### 4.5 Which lines are withheld

The [measurements](#9-measurements) show which held lines exist today:

- CPS-2's `test.#.#.#.windows`: a non-release line, 32 listings.
- OpenGromada `#.#.#`: a plain version line, 4 listings that also carry a
  whole-listing hold.
- Super Metroid's `v#.#.#`: a plain version line with two known-defective
  versions held by exact artifact, managed.

Withholding a new `v0.4.8` for review because `v0.4.7` was defective would add
friction to ordinary releases. The recommendation
([D2](#d2-which-partially-held-lines-withhold-new-builds)) is:

- withhold unreviewed members of a line whose shape has a line word, or whose
  held members all have the provider flag set while the listing's
  `release_url` names a release with it unset;
- withhold any member a text or package rule marks `overlay-statement` or
  `package-incomplete`;
- report plain lines without withholding.

The line words are `test`, `testing`, `nightly`, `dev`, `devbuild`, `ci`,
`snapshot`, `canary`, `experimental`, `unstable`, `continuous`, `rolling`,
`autobuild`, `daily`, `weekly`, `wip` and `prerelease`.

## 5. When a whole line may be held

### 5.1 Rule

A pattern hold that means "every member of this line has the held property"
fits only when that is true. For CPS-2 it is false.

- **Establish.** A reviewer records, with evidence for every observed member,
  that the property holds. An upstream statement that the line is, for example,
  "patches for existing installs only" counts as evidence.
- **Recheck.** Every new member still goes through classification
  ([4.3](#43-classification)). A member that a rule nominates as complete, or
  that a reviewer finds usable, raises `line-property-contradicted`. The hold
  stays, because that is the safe direction, and a person decides.
- **Coverage today.** None of the 36 release-scoped holds qualifies. CPS-2's
  line is mixed. OpenGromada's two held versions are plain releases of an
  ordinary line. The mechanism is kept for the future: it costs nothing beyond
  the pattern syntax that [section 4.4](#44-enforcement) needs anyway.

### 5.2 Pattern grammar

`RestrictionScope` gains `release_patterns: Vec<String>`. Each value follows
this grammar (RFC 5234 ABNF):

```text
pattern  = [literal] 1*( "*" [literal] )  ; at least one "*"
literal  = 1*tagbyte
tagbyte  = ALPHA / DIGIT / "-" / "_" / "." / "+" / "/"
```

Validation, the same in Core and `scripts/catalog-acquisition-restrictions.mts`:

- Between 1 and 255 bytes, the bound the `releases` dimension already uses.
- At least one `*`, and no two adjacent. A value without `*` belongs in
  `releases`.
- At least one literal byte. A bare `*` means every release, which is a
  whole-listing or platform hold.
- Values are unique within the dimension.
- A scope may not set both `releases` and `release_patterns`.
- A listing may use it only where it may use `releases` (a `release_url` or
  download asset hints, script lines 185–190).
- Only a hold may set it. A permit cannot.

Matching: the whole tag must match. Each `*` matches any run of bytes,
including an empty run and `/`. Literals compare byte for byte, so case
matters, as for exact releases and Git tags. Core uses the standard two-pointer
wildcard algorithm with one backtrack point. Its cost is at most 255 × 255
steps per value. Catalog data never supplies a regular expression. A regular
expression could take super-linear time and would need two engines (Rust and
TypeScript) to agree.

A prefix alone would not reach most lines. Of the 236 unheld line-word releases
outside CPS-2 observed at revision 109, 98 have the line word after the start
of the tag, for example `v1.2.0-dev.3` or `linux-test-12`
([appendix](#appendix-measurement-method)).

| Upstream shape                                      | Pattern                                                                   |
| --------------------------------------------------- | ------------------------------------------------------------------------- |
| `test-2026-11-28-windows`                           | `test-*`                                                                  |
| `nightly-2026-11-28`, `nightly-0.9.1`               | `nightly-*`                                                               |
| `v0.9.0-nightly`, `v1.2.0-dev.3`                    | `*-nightly`, `*-dev*`                                                     |
| `linux-test-12`, `win-test-3`                       | `*-test-*`                                                                |
| A reused tag such as `nightly` or `latest`          | none: exact `releases` already covers every build published under one tag |
| A dated tag with no line word, such as `2026.11.28` | none: nothing in the tag separates the line                               |

### 5.3 Precedence and combination

`RestrictionScope::specificity` (169–183) becomes:

| Rank | Scope                        |
| ---- | ---------------------------- |
| 6    | `artifacts`                  |
| 5    | `releases`                   |
| 4    | `release_patterns`           |
| 3    | `inputs` or `components`     |
| 2    | `platforms`                  |
| 1    | whole listing or integration |

- Values within one dimension are alternatives. Dimensions are ANDed, as
  today.
- Within a carrier the most specific matching decision wins, and a hold wins a
  tie.
- An exact-release or artifact permit outranks a line hold. This is how a
  reviewed eligible build stays offered.
- A line hold outranks a platform permit and a whole-listing permit.
- A hold in either carrier wins across carriers, as today.
- `disjoint_from` treats a pattern and an exact tag as overlapping when the
  pattern matches the tag. Two patterns overlap unless their leading or
  trailing literals cannot agree.
- Phases follow `dimension()`. The release is known when Core selects or lists
  a release. When it is deferred, as for a status view, a line hold does not
  withhold the offer, exactly like an exact-release hold.

### 5.4 Options considered for naming a class

| Option                                          | On the CPS-2 data                                                        | Verdict                                                         |
| ----------------------------------------------- | ------------------------------------------------------------------------ | --------------------------------------------------------------- |
| Tag line `test-*` as a property hold            | Holds 12 overlays and 3 usable fresh builds                              | Wrong. The tag does not carry the property.                     |
| Core `is_prerelease` (`release.rs` 3713–3740)   | Holds every test build and every `v1.6.0-beta.*`                         | Wrong. It also removes the full betas.                          |
| Provider prerelease flag alone                  | Holds all test builds plus `v1.6.0-beta.1`, `v0.4.0-beta.1` and `v0.3.0` | Wrong. It is how one upstream uses a checkbox.                  |
| Inverse "only `v*` is offered"                  | Holds all test builds, usable ones too                                   | Wrong for the same reason, and it needs a pattern permit        |
| Release-text statement (#8664 rule)             | Depends on whether the overlay instruction is in the judged text         | Usable only to withhold, as a rule in [4.3](#43-classification) |
| Package shape                                   | Depends on member lists not yet compared                                 | Usable to withhold, and to nominate eligibility                 |
| Withheld until classified, with exact decisions | Holds only builds nobody has classified                                  | **Chosen**                                                      |

### 5.5 Player explanation

A line hold reports the existing `releases` extent: "Portcove can't download
some versions of this game." followed by "This doesn't apply to other versions."
(`locales/en/installation.json` 99 and 104). That copy is true here.
`download_hold_on` (`acquisition_restriction.rs` 595–640) must classify a scope
with `release_patterns` as `Releases`, or it would fall through to
`ReviewedPackagesOnly` and show the wrong lead. The authored explanation, such
as "Portcove hasn't reviewed this new test build yet", stays supporting
evidence in **Technical details**, as
[Content design](../CONTENT-DESIGN.md#supporting-details-and-evidence) requires.

## 6. Compatibility with released clients

### 6.1 The constraint

- `RestrictionScope` and `PortListing` deny unknown fields. A released reader
  given `release_patterns` refuses the whole directory.
- One compact listing target serves every compact reader, and a directory
  declares one format for the whole snapshot.
- So a fallback cannot sit in the same document as the pattern: any reader
  that sees the pattern refuses the document, fallback included. A fallback has
  to be a **projection at the previous format**, published instead of the
  pattern.

### 6.2 Rule

1. **Projection below format 23.** A listing document at format 22 or lower
   never contains `release_patterns`. The exporter replaces each line hold with
   exact `releases` holds. These keep the id stem, operations, reason,
   explanation and tracking issue. They name every tag the line matches, minus
   tags an exact permit or exact hold already decides, taken from:
   - the accepted observation used by this publication;
   - the prior delivered directory's projection of the same hold (the
     publisher already reads `--prior`).
     A tag leaves the projection only when a reviewed exact decision replaces it.
     A permit that no longer cancels any projected hold is dropped from the
     projection, because readers refuse a permit that cancels nothing.
2. **Released-reader bounds.** Projected tags are split across restrictions of
   at most 64 tags each (`<id>`, `<id>-2`, …), within the reader's 64
   restrictions per carrier. If they still do not fit, the exporter projects a
   whole-listing download hold for that listing, with the typed outcome
   `projection-over-reader-bound` in the publication report. Older readers then
   over-hold rather than lose a hold.
3. **Legacy string.** `download_block_reason` stays the first download hold's
   explanation. Readers at format 14 or lower keep a whole-listing hold.
4. **Format raise.** Listing format 23 carries `release_patterns`. Its
   `liveListingReaderFloors` entry names the first preview whose Core evaluates
   them. The raise goes through the
   [released-reader gate](../SIGNED-CATALOG.md#released-reader-gate) as an
   owner-dispatched activation, like format 22. Readers limited to format 22
   or lower refuse it, keep their last accepted directory while its provenance
   is current, and then use their bundled directory.
5. **Embedded directory.** The embedded `listings.json` is read only by the
   binary that ships it, so it carries line holds once that binary's Core
   evaluates them.

The issue's open question 2 gets the answer "both". The pipeline classifies and
projects exact holds for every reader. Core withholds unclassified line members
at decision time for capable readers. Neither path can permit anything.

### 6.3 What each released generation does

Maximum listing formats come from `liveListingReaderFloors`
(`scripts/listing-observation-delivery.mts` 1176–1185). The live format is 21,
and Preview 24 (published 2026-11-29) is the newest release.

| Generation                       | Target it reads                                                                            | Today                                                                     | After S2 (publication withholding)                                  | After S4 (format 23 live)                                              |
| -------------------------------- | ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------- | ------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| Preview 13 and earlier           | Frozen legacy target, format 11, revision 49                                               | 12 CPS-2 rows (those with definitions), none held. Final Fight is absent. | Unchanged                                                           | Unchanged                                                              |
| Previews 14–21                   | Compact; each maximum is below the live format 21, so each already refuses the live target | Last accepted directory, then bundled                                     | Unchanged                                                           | Unchanged                                                              |
| Previews 22–23 (maximum 21)      | Live compact target                                                                        | Exact overlay list (12 tags once #9626 is published)                      | Plus generated exact holds of unreviewed builds at each publication | Refuse format 23; keep the last earlier-format directory, then bundled |
| Preview 24 (maximum 22)          | Live compact target                                                                        | As Previews 22–23                                                         | As Previews 22–23                                                   | As Previews 22–23                                                      |
| First preview with the S3 reader | Live compact target                                                                        | n/a                                                                       | Projection; its embedded directory carries the line hold            | Withholds unclassified builds at decision time                         |

No released generation becomes less restricted at any step. Previews 22–24
miss a new build only between upstream publication and the next catalog
publication plus their next listing refresh. On 2026-11-29 the overlay build was
published at 00:57Z and observed at 03:06Z. Publication after observation runs
within four hours, and clients refresh every 12 hours. Preview 13 and earlier
still offer every test build on 12 CPS-2 rows. Only an application update
changes that.

**Minimum supported preview.** Under the pre-beta compatibility policy, S4
raises the minimum supported preview for live listing updates to the first
preview with the S3 reader. Previews 22–24 then stop receiving listing updates
until the player updates. Installed games, saves and settings keep working.
This is owner decision [D4](#d4-compatibility-and-the-minimum-supported-preview).
The chunked listing reader ([#9619](https://github.com/boburning/portcove/issues/9619))
must also ship before its own activation. It does not change this rule, and
shipping both readers in one release avoids a second floor raise.

### 6.4 The managed carrier

`ManagedAcquisitionHold` (`types.rs` 1267–1281) carries only exact artifacts,
and `PortDefinition` accepts unknown fields (`types.rs` 991). A typed pattern in
a definition would be dropped silently by older readers, so it would fail open.

- Authoring refuses `release_patterns` in `integration.acquisition_restrictions`
  until a managed slice lands.
- That slice delivers them only in a definition entry at schema 4 or later that
  declares a named feature, such as `acquisition-release-patterns`, in
  `required_features`. An older reader reports such an entry as needing a newer
  engine (`EngineCapabilityRequired`) and does not select it.
- Before the first publication, a test must show that such a reader keeps its
  previously selected definition and its holds.
- Publication-time withholding (S2) of a managed artifact hold's line works
  without this gate. It adds exact listing holds, and a hold from either
  carrier wins.
- None of the CPS-2 holds needs the gate: they are listing restrictions.

## 7. Recommendation and picker

### 7.1 Recommendation

- `GithubCatalogDownloadScope.listing_rules` is set for every listing with
  restrictions. The `listing_only &&` guard on `service/catalog_download.rs`
  954 goes, and the scope receives the combined `EffectiveRestrictions` of
  both carriers.
- In `select` (`release/catalog_download.rs` 32–102), a release is selectable
  only if:
  - the restrictions do not hold it with the release known;
  - at least one platform-suitable package is not held, judged by its provider
    digest where one is reported.
    A package without a provider digest stays selectable, and the final check on
    the downloaded bytes still applies.
- `select_channel_candidate` is unchanged. It returns the newest selectable
  release of the channel. For Beta it falls back to the newest selectable
  stable release.
- For Final Fight, the Beta recommendation at revision 109 was the overlay
  `test-2026-11-28-windows`. With that build held and the rule above, it is
  `v1.6.0-beta.7`, the newest selectable prerelease. A later fresh-extractable
  test build, once reviewed, could again be the Beta recommendation. That is
  intended.

### 7.2 Release picker

`CatalogDownloadRelease` (`service/package_selection.rs` 67–72) gains
`hold: Option<DownloadHoldSummary>`. It is additive, optional and omitted when
`None`. Core sets it from the same evaluation as selection. Transport types are
regenerated with `check-transport-contract.mts --write`. Desktop and Core ship
in one binary, and CLI JSON gains an optional field. No signed format changes.

- **Window.** `RELEASE_LIMIT` (10) counts selectable releases. Core reads
  further provider pages until it has 10, the history ends, or it reaches
  `MAX_RELEASE_WINDOW`. Held releases it passes are returned with `hold` set,
  and the options carry `held_release_count`. An observed browse window (four
  releases) is used only when it yields a selectable release. Otherwise Core
  reads the provider.
- **Presentation (recommended,
  [D5](#d5-how-the-picker-shows-held-releases)).** Desktop omits releases whose
  `hold` is set. When the count is above zero, it shows one line under the
  list: "Some versions aren't listed because Portcove can't download them."
  **Technical details** shows the authored explanation and the tracking issue.
  If the player's saved or explicit selection is held, Core returns it with
  `hold` set. Desktop shows it selected, with "Portcove can't download this
  version." and "Choose another version." Desktop decides nothing; it hides or
  labels what Core marked.
- Choosing a held release is still refused at offer, at **Review download** and
  at the final check, with the explanation.

## 8. Limits

Classes follow the [restriction register](../RESTRICTION-REGISTER.md#how-to-read-this-register).

| Limit                                              | Where                                         | Class                                                                       | Purpose                                                                                                  | Typed outcome when exceeded                                                                                                        | Disposition                                                                                                                        |
| -------------------------------------------------- | --------------------------------------------- | --------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Pattern length, 255 bytes                          | new, Core and authoring                       | 3                                                                           | One scope value, the same bound as an exact release; bounds matching cost. Continuation: a second value. | Authoring refusal `release-pattern-invalid`; an invalid carrier is refused as today                                                | New                                                                                                                                |
| Patterns per scope                                 | none                                          | n/a                                                                         | Bounded only by the directory's byte budget (class 3, `MAX_LISTING_DIRECTORY_TEXT_BYTES`)                | n/a                                                                                                                                | No count added                                                                                                                     |
| `MAX_SCOPE_VALUES` (64)                            | `acquisition_restriction.rs` 16, 1166; script | Register: 4. For readers at format 22 or lower: 1, fixed in their binaries. | Old readers refuse a carrier above it                                                                    | Projection splits restrictions; the last resort is `projection-over-reader-bound`                                                  | Removed for format 23 and later. Kept only in the exporter for formats 22 and lower. It never decides whether a new build is held. |
| `MAX_RESTRICTIONS` (64)                            | 15, 1082                                      | Register: 4. For readers at format 22 or lower: 1.                          | As above                                                                                                 | As above                                                                                                                           | Unchanged for capable readers; its register row stays with #1422                                                                   |
| `RELEASE_LIMIT` (10)                               | `release/catalog_download.rs` 14              | 3 (register)                                                                | Default picker page; continuation "show older"                                                           | n/a                                                                                                                                | Kept; now counts selectable releases                                                                                               |
| `MAX_RELEASE_WINDOW` (1,000)                       | 145                                           | 4 (register PV-08, unassigned)                                              | Ten provider pages per browse                                                                            | With fewer than 10 selectable releases, Core returns them with `release_history_complete: false` and `held_release_count`          | Not changed here                                                                                                                   |
| Observed releases and release text per listing (4) | `listingReleaseLimit`, `releaseTextWindow`    | 4 (register DM-01)                                                          | Observation window                                                                                       | A build that falls out of the window before classification stays in the prior projection; capable readers hold it at decision time | Not changed here. A burst of more than four builds between observations can pass a rule unread, but never unwithheld.              |

## 9. Measurements

Method and inputs are in the [appendix](#appendix-measurement-method).

**Release-scoped holds and the mechanism that covers each.**

| Holds                                                                                              | Line                                             | Withheld until classified (section 4)                                             | Whole-line hold (section 5) | Exact only          |
| -------------------------------------------------------------------------------------------------- | ------------------------------------------------ | --------------------------------------------------------------------------------- | --------------------------- | ------------------- |
| 32 CPS-2 Recomp listings (20 listing-only, 12 with a `user-prepared` definition, all Beta channel) | `test.#.#.#.windows`, mixed: 12 overlay, 3 fresh | Yes, with a line word                                                             | No: the line is mixed       | The reviewed builds |
| 4 OpenGromada listings                                                                             | `#.#.#`, plain; both upstream versions held      | Report only under the recommended D2. Each listing also has a whole-listing hold. | No                          | Yes                 |
| Super Metroid, managed, 8 artifacts                                                                | `v#.#.#`, plain                                  | Report only under the recommended D2                                              | No                          | Yes                 |

So the chosen mechanism covers 32 of the 36 release-scoped listing holds and
reports on the other 4 and the managed hold. A whole-line hold covers none
today. No release-scoped permit exists. The 5 artifact-scoped listing
restrictions are permits.

**Stale holds.** At `48e6291f9` (and live revision 109), each of the 32 CPS-2
holds lacked one overlay tag, `test-2026-11-28-windows`. The three other
unnamed test tags were eligible by review. At `d6e6d0be5` none is stale.
Delivery of that commit was still pending when #7385 was last updated: signed
directory 110 came from earlier source.

**What changes for players.**

- All 32 CPS-2 listings stop offering any test build published after the last
  reviewed one until it is classified. With the recommended rules, an overlay
  build stays held, and a usable build is offered once a reviewer records it.
  The three reviewed fresh test builds stay offered.
- At revision 109, all 32 recommended the overlay build on Beta. After #9626 is
  published, and with S1, they recommend `v1.6.0-beta.7`.
- The selection fix ([7.1](#71-recommendation)) also changes managed listings
  whose newest release is wholly held. These are the 12 CPS-2 rows, and Super
  Metroid while a held version is its channel's newest release. Whether Super
  Metroid is in that state today is UNKNOWN, because managed releases are not
  in the listing observation.

**How widespread mixed lines are.** These counts come from the newest four
observed releases of each of the 2,878 listings with a complete observation at
revision 109. They are lower bounds for full histories.

| Measure                                                                                                        | Including CPS-2                              | Excluding CPS-2                              |
| -------------------------------------------------------------------------------------------------------------- | -------------------------------------------- | -------------------------------------------- |
| Observed releases whose tag contains a line word, with no hold                                                 | 267 releases, 170 listings, 129 repositories | 236 releases, 139 listings, 128 repositories |
| Listings with both an unheld line-word build and a plain release in the window                                 | 122 listings, 84 repositories                | 91 listings, 83 repositories                 |
| … where the newest observed release is the unheld line-word build                                              | 62                                           | 31                                           |
| Listings whose recommendation from the observed window is an unheld line-word build: Stable or default channel | 23 (21 repositories)                         | 23                                           |
| … Beta channel                                                                                                 | 36 (5 repositories)                          | 5                                            |

- These 91 listings have **no held member**, so section 4 does not withhold
  anything for them. Whether any of their builds is unusable is UNKNOWN.
  CPS-2 shows that the tag alone cannot say.
- S0 lists them as grouped review candidates
  ([D6](#d6-mixed-lines-without-any-hold)).
- Of the 267 unheld line-word releases, 210 have the provider flag set.
- The line words found most often are `test` (106), `nightly` (45), `build`
  (36), `dev` (27) and `latest` (17).
- The counts are heuristic. A word such as `build` can be an upstream's normal
  line, and some listings deliberately offer only nightly builds.
- The recommendation counts ignore namespace, stream and package filters.

**Classification coverage.** The text-rule and package-rule coverage of the 15
classified CPS-2 test builds is UNKNOWN, for the reasons in
[4.3](#43-classification). S0 measures it before either rule is used.

## 10. For the owner: what changes in plain language

**What Portcove withholds.**

- When Portcove holds some builds of an upstream line, such as CPS-2 Recomp's
  test builds, any new build of that line is held until it is classified.
  Classification is by a rule that recognises an overlay, or by a maintainer.
  Builds a maintainer found usable stay available. This replaces the issue's
  idea of holding every test build, which would have blocked three usable
  ones.
- With D2 as recommended, plain release lines are only reported. A new
  `v0.4.8` after a defective `v0.4.7` stays available, and a maintainer gets a
  queue entry.

**What Portcove offers and recommends.**

- Portcove never recommends a build it would refuse to download. This applies
  to listings with and without a Portcove definition. It fixes the 12 CPS-2
  games with a definition, where it does not apply today.
- Final Fight recommends the newest full collection release, `v1.6.0-beta.7`
  at revision 109, instead of an overlay build.

**What Portcove shows.**

- The version list shows only versions Portcove can download. One line says
  that some versions aren't listed, and **Technical details** gives the reason.
- Ten downloadable versions are listed by default, so held builds no longer
  push full releases off the list.

**Maintainer work.** One queue entry per upstream line, with the new tags and
any rule's evidence. One reviewed data change per decision covers every listing
of that line. There is no edit per release or per listing.

**Older applications.**

- Previews 22–24 receive the holds as exact lists, refreshed at every catalog
  publication.
- After the format 23 raise (S4), those previews stop receiving listing
  updates until the player updates the application. Their games, saves and
  settings are unaffected.
- Previews 21 and earlier already receive no listing updates.

**Residual risks.**

- Between a new upstream build and the next catalog publication, Previews
  22–24 can still offer it, for a few hours up to about a day. Capable clients
  after S4 hold it at once.
- A usable new build waits for a maintainer unless D3 lets package evidence
  clear it.
- Preview 13 and earlier still offer test builds on 12 CPS-2 rows from their
  frozen directory.
- About 91 other listings show a mixed line with no hold at all. This design
  does not decide whether any of their builds is unusable.

### Decisions that are the owner's

#### D1. Which mechanism handles a new build on a held line

The issue's acceptance criteria "Release classes" and "Final Fight verified"
need amending to the chosen option.

| Option                                          | What it does                                                                     | Cost                                                                                                       |
| ----------------------------------------------- | -------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| **(a) Withheld until classified (recommended)** | New builds wait. Overlays stay held; usable builds are offered after one review. | A queue and one review per new build of a held line                                                        |
| (b) Hold every `test-*` build                   | No review needed                                                                 | Withholds 3 usable builds today, and every future usable test build                                        |
| (c) Exact tags plus a stale signal only         | No new withholding                                                               | A new overlay build is offered and can be recommended until someone edits the catalog: the original defect |

#### D2. Which partially held lines withhold new builds

| Option                                                                                                              | Effect                                                                        | Cost                                                                                 |
| ------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| (i) Every line with a held member                                                                                   | Strongest safety                                                              | Ordinary releases after a defective one wait for review (Super Metroid, OpenGromada) |
| **(ii) Lines with a line word or a prerelease-flag split, plus any build a rule marks as an overlay (recommended)** | Test, nightly and dev lines wait; plain releases flow and raise a queue entry | A defective plain release could be offered until reviewed                            |
| (iii) Report only                                                                                                   | No new withholding                                                            | The CPS-2 gap stays open                                                             |

#### D3. May package evidence clear a build

| Option                                                             | Effect                                    | Cost                                                                                     |
| ------------------------------------------------------------------ | ----------------------------------------- | ---------------------------------------------------------------------------------------- |
| **No, it only nominates (recommended for now)**                    | A person confirms every eligible build    | Usable builds wait for a person                                                          |
| Yes, once S0 shows the rule agrees with every reviewed CPS-2 build | Usable builds are offered without waiting | Machine evidence then grants a download, which the owner rule so far reserves for review |

#### D4. Compatibility and the minimum supported preview

| Option                                                         | Effect                                                                                                                                                             | Cost                                                                        |
| -------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------- |
| **Publication withholding now, format 23 later (recommended)** | Previews 22–24 are covered at publication. Capable clients hold at decision time after the raise, and the minimum supported preview moves to the first S3 release. | Previews 22–24 stop receiving listing updates after the raise until updated |
| Publication withholding only, never raise                      | No reader is frozen                                                                                                                                                | A gap of hours to about a day remains for every client                      |
| Raise directly, no publication withholding                     | Less pipeline work                                                                                                                                                 | Previews 22–24 keep the gap until updated                                   |

#### D5. How the picker shows held releases

| Option                                       | Effect                                                                        |
| -------------------------------------------- | ----------------------------------------------------------------------------- |
| **Omit with one summary line (recommended)** | A short list of choices that all work; the reason is one tap away             |
| Show held rows as unavailable                | Everything visible, but the list fills with versions the player cannot choose |

#### D6. Mixed lines without any hold

| Option                                                                                                        | Effect                                            | Cost                                                                                                         |
| ------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| **Queue for review first (recommended)**                                                                      | S0 lists the about 91 listings as grouped entries | Unusable builds there, if any, stay offered until reviewed                                                   |
| Withhold automatically where the listing's `release_url` names a plain release and a line-word build is newer | Closes the gap without per-game work              | Over-holds wherever a line word is the normal line, and CPS-2 shows the tag cannot tell usable from unusable |

## 11. Slices

Each slice is one pull request with its own issue acceptance. "Skew" names the
workflows that run changed scripts and the revision each runs from.

**S0. Line review report and rule evaluation (read-only).** Adds
`scripts/release-line-review.mts` and its tests: the shape heuristic, the
outcomes in [4.2](#42-typed-outcome-and-grouped-queue), grouping, the
catalog-wide counts, and a rule evaluation over the 15 classified CPS-2 test
builds. The evaluation uses their text, read once from the provider with the
observer's text projection, and their archive member lists, read through Core's
`inspect-listing-artifact`.

- _Owner decision:_ none.
- _Collides with:_ nothing. It is a new file reading existing report shapes.
- _Acceptance:_
  - a fixture test gives one grouped CPS-2 entry that treats the three fresh
    builds as reviewed and a new build as unreviewed;
  - Super Metroid gives a report-only entry;
  - the rule evaluation is attached, with its agreement on all 15 builds.
- _Skew:_ not wired to a workflow here. Later wiring follows the maintenance
  workflow: the workflow file and the script both come from the head of `main`.

**S1. Recommendation and picker (Core and Desktop).** Covers:

- the managed-listing guard and the selectable-release rule;
- `hold` and `held_release_count`, and the window counting selectable releases;
- the `download_hold_on` classification of pattern scopes (inert until S3);
- the Desktop presentation with new copy keys.
- _Owner decision:_ D5; it can start on the recommended default.
- _Collides with:_ the catalog download service and `CatalogDownload.tsx`.
  Check for open work there at pickup.
- _Acceptance:_
  - catalog-download tests: a held release is never recommended, for
    listing-only and managed listings, including a window filled with held
    builds;
  - Desktop browser tests for omitted rows, the summary line and a held
    explicit selection;
  - a native observation of `final-fight-cps2-recomp` and one managed CPS-2
    row against the live catalog, recommending an unheld release.
- _Skew:_ none. It ships in the application, and only CI runs its tests.

**S2. Withholding at publication.** The publisher adds the generated
`-unreviewed` holds from S0's outcomes, within the projection bounds.
Authoring gains the `reviewed_eligible` record.

- _Owner decisions:_ D1, D2 and D3.
- _Collides with:_ the publication and observer lead
  (`scripts/listing-observation-delivery.mts`, and the observer's text
  projection if S0's rule needs more of the body than the judged line).
- _Acceptance:_
  - publisher tests: generated holds never drop an unreviewed tag, respect the
    reader bounds, and fail closed with `projection-over-reader-bound`;
  - a format-21 reader projection test shows it never loses a hold;
  - read-back of the first live publication carrying a generated hold;
  - a native observation on Preview 24 of a new CPS-2 build held. A local
    signed fixture serves if upstream publishes none in the window.
- _Skew:_ `catalog-publish.yml` runs from the head of `main`, but it runs
  `listing-observation-delivery.mts` after checking out the newest CI-green
  `main` commit. The workflow must not pass a new flag until a green commit
  supports it. Either S2 enables the behaviour by default with no new flag, or
  the workflow waits for a supporting green commit, as the cover-replacement
  step already does.

**S3. Line holds in Core and authoring.** Covers:

- `release_patterns`, its grammar and validation in Core and
  `catalog-acquisition-restrictions.mts`, and precedence;
- listing format 23 in the ladder (not live), export projection for formats 22
  and lower, and removal of the 64-value cap at format 23;
- register rows and the contract updates to `CATALOG.md`, `SIGNED-CATALOG.md`
  and `DEFINITION-DELIVERY.md`;
- re-expressing the CPS-2 hold as a `test-*` unreviewed-line hold, the exact
  overlay hold and exact permits for the three fresh builds.
- _Owner decision:_ D1.
- _Collides with:_ catalog data (CPS-2 rows, the #9626 owner) and the format
  ladder and `types.rs` regions of any open format work.
- _Acceptance:_
  - Core unit tests for matching, precedence against releases, artifacts and
    permits at offer and final check, and disjointness;
  - the existing CPS-2 Core test extended: the 12 overlays are held, the 3
    fresh builds and `v1.6.0-beta.7` are offered, and an unseen
    `test-2099-01-01-windows` is held;
  - listing-format tests: a format-22 reader refuses format 23, and a
    format-22 export carries the exact projection with no permit that cancels
    nothing;
  - authoring script tests.
- _Skew:_ `generate-catalog` runs in CI from the candidate. The publisher runs
  from the newest CI-green commit, which holds the authored line hold and the
  projection code together. No new workflow input.

**S4. Format 23 activation (owner authority).** Add the
`liveListingReaderFloors` entry once a released preview contains S3, and an
owner-dispatched activation input.

- _Owner decision:_ D4 and the activation itself.
- _Collides with:_ any other pending format activation (format 22) and the
  chunked reader (#9619).
- _Acceptance:_
  - the released-reader gate probe;
  - read-back of the first format-23 publication;
  - released clients observed: the capable preview reads format 23, and
    Preview 24 refuses it and keeps its last accepted directory;
  - a native observation of `final-fight-cps2-recomp` on the capable preview,
    showing no overlay or unclassified test build offered or recommended, the
    reviewed fresh builds and a full release offered, and a full release
    recommended.
- _Skew:_ the activation input lives in `catalog-publish.yml` at the head of
  `main`, and the script comes from the CI-green commit. The workflow refuses
  activation until that commit supports format 23.

**S5. Managed carrier line holds (only when needed).** The named definition
feature and the keep-previous-definition test in
[6.4](#64-the-managed-carrier).

- _Owner decision:_ whether any managed hold needs one.
- _Collides with:_ definition delivery work.
- _Skew:_ definition publication follows the same CI-green rule.

S0 and S1 can start now. S2 waits for D1–D3 and the publication lead. S3 waits
for D1. S4 waits for D4 and a released S3 reader.

## 12. Answers to the issue's open questions

1. **Compatibility rule.** Exact holds generated at publication for every
   reader, and a gated raise for decision-time line holds
   ([6.2](#62-rule)). A fallback cannot share a document with a pattern,
   because older readers refuse unknown scope keys.
2. **Who computes membership.** Both. The pipeline classifies and projects,
   and Core withholds unclassified members at decision time. Neither path
   permits.
3. **Class vocabulary.** For CPS-2, none of the proposed classes is right: tag
   line, Core's prerelease verdict and the provider flag all fail
   ([5.4](#54-options-considered-for-naming-a-class)). The property is in the
   release's text and package, so the unit is "unclassified member of a held
   line".
4. **Precedence.** Line holds rank between exact releases and inputs. Exact
   decisions, holds or permits, outrank them. A pattern can never permit.
5. **#8538, #8496 and #9619.** This builds on the typed model on `main` and
   uses #8496's named features for the managed carrier. The chunked format
   affects only release timing.
6. **Stale-line signal.** A shape heuristic in a read-only report fed by the
   observer, with withholding at publication ([section 4](#4-withheld-until-classified)).
   The publication receipt's package-change prompts stay as review evidence.

## Appendix: measurement method

- **Catalog holds.** `crates/portcove-core/catalog/listings.json` (3,110
  listings) and `catalog.json` (452 definitions) at `48e6291f9`, with the CPS-2
  rows rechecked at `d6e6d0be5`. A release-scoped hold is a `hold` with a
  nonempty `scope.releases`. Listings with a definition are those whose id is
  in `catalog.json`.
- **Reviewed CPS-2 classes.** 12 overlay tags held by #9626's Core test; 3
  fresh-extractable tags (`test-2026-11-18-windows`, `-18-windows-2`,
  `-23-windows`) asserted not held by the same test and kept eligible by #9403.
- **Live listing target.** Signed timestamp version 123 →
  `123.official-policy.json` → `policy/official/catalog.listings.compact.json`,
  5,404,859 bytes, SHA-256 `66d3b644…2cb23`, matched. Decoded: 19,122,295
  bytes, `decoded_sha256` `6bb21e18…5576c`, matched. Delivery revision 109,
  listing format 21, 3,075 listings, of which 2,878 have a `complete`
  observation with `release_limit` 4. Read on 2026-11-29 from the public Pages
  site.
- **Frozen legacy target.** `policy/official/catalog.listings.json`, 8,388,496
  bytes, SHA-256 `9a025755…e80e6e6`, revision 49, format 11, 1,193 listings;
  12 CPS-2 rows, none with `download_block_reason`.
- **Sizes.** From the revision-109 observation: `test-2026-11-28-windows`
  177,646,797 bytes; `test-2026-11-27-windows-3` 176,080,646;
  `test-2026-11-27-windows-2` 176,048,795; the `v1.6.0-beta.7` Windows zip
  176,255,998.
- **Line word (measurement).** The tag contains one of `test`, `nightly`,
  `continuous`, `snapshot`, `canary`, `experimental`, `autobuild`, `dev`,
  `devbuild`, `ci`, `rolling`, `latest`, `build`, `pre-release`, `prerelease`,
  `wip`, `unstable`, `daily` or `weekly`. The word must sit at the start of the
  tag or after one of `-`, `_`, `.`, `/` or `+`, and be followed by the end, a
  separator or a digit. Case is ignored.
- **Held.** A release counts as held if a download hold names it exactly, or
  if the listing has a download hold with no scope.
- **Recommendation.** A replica of `is_prerelease` and `select_channel_candidate`
  over the observed window, without the namespace, stream or package filters.
  The channel is the listing's `recommended_download_channel`, defaulting to
  Stable.
- **Prefix reach.** Of the 236 unheld line-word releases outside CPS-2, 138
  have the word at the start of the tag (64 of them are a bare word such as
  `nightly`), and 98 have it later.
- **Upstream CPS-2 list.** The 2026-11-29 read recorded on #9627. This session
  could not repeat it; the live observation agrees on the newest four
  releases.
