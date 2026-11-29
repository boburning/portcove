# Holding a class of upstream releases (design, November 29, 2026)

> **Status: PROPOSED design, revision 1.** Nothing here is implemented or
> activated. The [catalog contract](../CATALOG.md#acquisition-restrictions),
> the [signed catalog contract](../SIGNED-CATALOG.md#compact-listing-delivery-and-the-minimum-supported-preview),
> the [definition delivery contract](../DEFINITION-DELIVERY.md) and the
> [architecture](../ARCHITECTURE.md) stay the current contracts until each
> slice below lands through its own pull request. Several slices change what
> Portcove withholds, recommends or shows. The owner sees each change in plain
> language before it merges ([section 9](#9-for-the-owner-what-changes-in-plain-language)).

- **Owning work:** [#9627](https://github.com/boburning/portcove/issues/9627),
  parent [#1422](https://github.com/boburning/portcove/issues/1422). It builds
  on the typed restriction model of
  [#8538](https://github.com/boburning/portcove/issues/8538) and the named
  definition features of [#8496](https://github.com/boburning/portcove/pull/8496).
- **Source:** code read at `main` `48e6291f9`. Core paths are relative to
  `crates/portcove-core/src/`; catalog files are in
  `crates/portcove-core/catalog/`.
- **Measurements:** committed catalog data at `48e6291f9`; the live signed
  compact listing target of policy version 123 (delivery revision 109, listing
  format 21); the frozen legacy target (revision 49, format 11); and the
  2026-11-29 upstream read recorded on #9627. The method and digests are in the
  [appendix](#appendix-measurement-method). Values that these inputs cannot
  settle are marked UNKNOWN.
- **Out of scope:** which holds exist and why, rights decisions, per-game code,
  and widening any download. A pattern, class or heuristic may only withhold.

## 1. Problem in one paragraph

A download hold can name releases only by exact tag (`RestrictionScope.releases`,
`acquisition_restriction.rs` 147–161, compared with `v == r` in `fit()` 789–830).
CPS-2 Recomp publishes test builds faster than anyone can list them: 15
`test-*-windows` builds in 11 days. On 2026-11-29, 32 of the 36 live
release-scoped holds were stale. All 32 are CPS-2 Recomp listings that name the
same 11 tags, and upstream had 4 more. Portcove offered and recommended
`test-2026-11-28-windows` for Final Fight. The picker listed eight test builds
among ten entries, so the release the listing points at (`v1.6.0-beta.2`) fell
out of the window. Separately, 12 of the 32 listings have a Portcove definition
(`user-prepared` provider). For these 12, listing rules never reach release
selection (`service/catalog_download.rs` 954), so even a release that a hold
names can be the recommendation. Only its packages are then withheld.

## 2. Decisions at a glance

| Question                             | Decision                                                                                                                                                                                                                                                                 | Section                                     |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------- |
| How a hold names a class of releases | A new `release_patterns` scope dimension: anchored, case-sensitive tag globs whose only metacharacter is `*`. Hold-only. Core matches them at decision time.                                                                                                             | [3](#3-the-scope)                           |
| Precedence                           | artifacts > releases > **release patterns** > inputs or components > platforms > whole listing. A hold wins a tie. An exact-release or artifact permit can cancel a pattern hold.                                                                                        | [3.5](#35-precedence-and-combination)       |
| Player explanation extent            | The existing `releases` extent and its copy.                                                                                                                                                                                                                             | [3.6](#36-player-explanation)               |
| Released readers                     | Readers that cannot evaluate a pattern never receive one. Every document below the new listing format 23 carries a pattern as its **exact projection**: every matching tag Portcove has seen, never shrinking. A later format-23 raise follows the released-reader gate. | [4](#4-compatibility-with-released-clients) |
| Managed carrier                      | Not used for patterns until a named definition feature makes older readers refuse the entry. CPS-2 does not need it.                                                                                                                                                     | [4.4](#44-the-managed-carrier)              |
| Exact holds that go stale            | A read-only report groups "hold may be stale" outcomes per upstream line. Publication withholds newer builds of a recognisable non-release line until a maintainer reviews them.                                                                                         | [5](#5-stale-exact-holds)                   |
| Recommendation                       | A held release is never recommended, for listing-only and managed listings. The recommendation is the newest unheld release of the player's channel.                                                                                                                     | [6.1](#61-recommendation)                   |
| Picker                               | Held releases are omitted, with one line saying some versions are not listed. The ten-release window counts releases the player can choose.                                                                                                                              | [6.2](#62-release-picker)                   |
| Limits                               | The 64-value scope cap becomes a released-reader fact handled by projection, and is removed for format 23. No new count limit.                                                                                                                                           | [7](#7-limits)                              |

## 3. The scope

### 3.1 What the CPS-2 data needs

The upstream list read on 2026-11-29 (#9627) has 36 releases:

| Line                | Tags                                               | Provider prerelease flag | Core `is_prerelease`  | Assets                           |
| ------------------- | -------------------------------------------------- | ------------------------ | --------------------- | -------------------------------- |
| Test builds         | 15 `test-YYYY-MM-DD-windows[-N]`                   | set                      | true (flag)           | 1 (`CPS2Recomp-windows-x64.zip`) |
| Full betas          | `v1.6.0-beta.2` … `v1.6.0-beta.7`                  | unset                    | true (`-beta` marker) | 10                               |
| Older full releases | include `v1.6.0-beta.1`, `v0.4.0-beta.1`, `v0.3.0` | set                      | true (flag)           | not recorded                     |
| Other releases      | 12 tags not named in the record                    | not recorded             | not recorded          | not recorded                     |

Exactly 15 of the 36 tags start with `test-`, so none of the 12 unnamed tags
does. The live observation at revision 109 agrees on the newest four:
`test-2026-11-28-windows` (flag set), `v1.6.0-beta.7` (flag unset),
`test-2026-11-27-windows-3` and `test-2026-11-27-windows-2` (flag set).

The hold must cover every `test-*` build, including future ones. It must leave
`v1.6.0-beta.7` and later full releases offered. Facts Core reads at decision
time are the tag, the provider flag and the asset list
(`release.rs` `GithubRelease`).

### 3.2 Options

**(a) A tag pattern.** The hold names the line by its tag shape, for example
`test-*`. This holds all 15 test builds and none of the other 21 releases. A
future `test-2026-12-01-windows` is held with no catalog edit. Core already has
two narrower forms of the same idea. Managed routes exclude other streams by
literal prefix (`release.github_other_stream_tag_prefixes`, `types.rs` 823–860).
Reviewed launch contracts accept an exact tag or a literal prefix ending in `*`
(`reviewed_launch_contract.rs` 105–112). A prefix alone is not enough in
general. Of the 236 unheld non-release-line releases outside CPS-2 observed at
revision 109, 98 have their line word after the start of the tag, for example
`v1.2.0-dev.3`, `linux-test-12` or `v2.1.0-hfr-test2`
([section 8](#8-measurements)).

**(b) A classification from Core's existing verdicts.** The hold names
"prereleases" by Core's `is_prerelease` (`release.rs` 3713–3740) or by the
provider flag alone.

- Core's verdict holds the test builds and every `v1.6.0-beta.*` release,
  because their tags carry `-beta`. That fails the acceptance on
  `v1.6.0-beta.7`. The listing's Beta channel would then fall back to the
  newest stable release, and it is UNKNOWN whether any of the 12 unnamed
  releases is stable.
- The flag alone holds the 15 test builds and also `v1.6.0-beta.1`,
  `v0.4.0-beta.1` and `v0.3.0`, which are full releases. It does not
  distinguish lines; it reports how one upstream used a checkbox.

A class is useful as a further dimension where an upstream's flag marks
exactly the unwanted line, but it is not enough for this case.

**(c) An inverse scope.** The listing offers only releases on the full-release
line (`v*`) and holds everything else. On CPS-2 it offers the 21 releases
outside `test-*` and holds the test builds. It also holds any new line, such
as a future `android-*` build, until someone reviews it. Its costs:

- It needs either a pattern **permit** or a new negated hold. A pattern permit
  lets catalog data grant downloads by shape. A negated hold adds a second
  matching rule to every carrier and both validators.
- It is the stricter default. It adds friction for every new line, against the
  owner goal of offering as much as possible with little friction.

**(d) Combinations.** Dimensions are ANDed (`fit()`), so pairing a pattern with
the flag narrows the hold: a test build published without the flag would be
offered. That weakens a hold, so it is not the default. A pattern paired with
`platforms` is useful, for example to hold a Windows-only test line only on
Windows. That already works with the existing platform dimension.

### 3.3 Choice

**Option (a), hold-only.** It is the only option that meets the CPS-2
acceptance with facts Core already has. It keeps catalog data as data: the
pattern is authored, reviewable text, and Core applies one generic rule. It
needs no new subject fact, because `RestrictionSubject.release` already carries
the tag. A permit may not name `release_patterns`, so a pattern can never widen
a download. Options (b) and (c) remain possible later extensions. Each needs an
owner decision ([D1](#d1-how-a-hold-names-a-class-of-releases)).

### 3.4 Grammar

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
- A scope may not set both `releases` and `release_patterns`. ANDing an exact
  tag with a pattern means nothing useful, so each is its own restriction.
- A listing may use `release_patterns` only where it may use `releases`
  (a `release_url` or download asset hints, script lines 185–190).
- Only a hold may set it.

Matching: the whole tag must match. Each `*` matches any run of bytes,
including an empty run and `/`. Literals compare byte for byte, so case
matters, as it does for exact releases and for Git tags. Core uses the standard
two-pointer wildcard algorithm with one backtrack point. Its cost is at most
the product of the two lengths, so at most 255 × 255 steps per value. Catalog
data never supplies a regular expression. A regular expression could take
super-linear time and would need two engines (Rust and TypeScript) to agree.

Examples:

| Upstream shape                                                        | Pattern                                                                                                    |
| --------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| `test-2026-11-28-windows`, `test-2026-11-27-windows-3`                | `test-*`                                                                                                   |
| Only the Windows test builds of a line that also has `test-…-android` | `test-*-windows*`                                                                                          |
| `nightly-2026-11-28`, `nightly-0.9.1`                                 | `nightly-*`                                                                                                |
| `v0.9.0-nightly`, `v1.2.0-dev.3`                                      | `*-nightly`, `*-dev*`                                                                                      |
| `linux-test-12`, `win-test-3`                                         | `*-test-*`                                                                                                 |
| A reused tag such as `nightly`, `continuous` or `latest`              | none: it is one tag, so exact `releases` already covers every build published under it                     |
| A dated tag with no line word, such as `2026.11.28`                   | none: nothing in the tag separates the line. Use exact tags, or a flag class if a later decision adds one. |

A pattern that matches more than intended over-holds. That is safe but adds
friction. The authoring report lists, for each pattern, the observed tags it
matches and the observed tags it leaves, so a reviewer sees the effect before
merge.

### 3.5 Precedence and combination

`RestrictionScope::specificity` (169–183) becomes:

| Rank | Scope                        |
| ---- | ---------------------------- |
| 6    | `artifacts`                  |
| 5    | `releases`                   |
| 4    | `release_patterns`           |
| 3    | `inputs` or `components`     |
| 2    | `platforms`                  |
| 1    | whole listing or integration |

- Values within one dimension are alternatives. Dimensions are ANDed, as today.
- A hold wins a tie. Within a carrier the most specific matching decision wins.
- An exact-release or artifact permit outranks a pattern hold. A maintainer can
  therefore admit one reviewed test build without weakening the pattern.
- A pattern hold outranks a platform permit and a whole-listing permit.
- A pattern hold in either carrier wins across carriers, as every hold does.
- `disjoint_from` treats a pattern and an exact tag as overlapping when the
  pattern matches the tag. Two patterns are treated as overlapping unless
  their leading literals or their trailing literals cannot agree. A
  conservative answer only refuses more permit and hold pairs.

Phases follow the existing `dimension()` rules. The release is known when Core
selects or lists a release, at offer and at the final check. When the release
is deferred, as for a status view, a pattern hold does not withhold the offer,
exactly like an exact-release hold.

### 3.6 Player explanation

A pattern hold reports the existing `releases` extent: "Portcove can't download
some versions of this game." followed by "This doesn't apply to other versions."
(`locales/en/installation.json` 99 and 104). That copy is true for a pattern.
`download_hold_on` (`acquisition_restriction.rs` 595–640) must classify a scope
with `release_patterns` as `Releases`. Without that change it would fall
through to `ReviewedPackagesOnly` and show the wrong lead. The authored
explanation stays the supporting evidence in **Technical details**, as
[Content design](../CONTENT-DESIGN.md#supporting-details-and-evidence) requires.
No new extent is needed.

## 4. Compatibility with released clients

### 4.1 The constraint

- `RestrictionScope` and `PortListing` deny unknown fields. A released reader
  given `release_patterns` refuses the whole directory. It does not skip the
  field.
- One compact listing target serves every compact reader. A directory declares
  one format for the whole snapshot.
- So the issue's "separate tag-list restriction alongside" cannot share a
  document with the pattern. Any reader that sees the pattern refuses the
  document, fallback included. A fallback has to be a **projection at the
  previous format**, published instead of the pattern.

### 4.2 Rule

1. **Projection below format 23.** A listing document at format 22 or lower
   never contains `release_patterns`. The exporter replaces each pattern hold
   with exact `releases` holds. These have the same id stem, operations,
   reason, explanation and tracking issue. They name the union of:
   - every tag the pattern matched in the authored exact list it replaced;
   - every tag it matches in an accepted observation used by this publication;
   - every tag the prior delivered directory projected for the same hold
     (the publisher already reads `--prior`).
     The union never shrinks while the pattern stands, so no released reader
     loses a tag it was given.
2. **Released-reader bounds.** Projected tags are split across restrictions of
   at most 64 tags each (`<id>`, `<id>-2`, …), within the reader's 64
   restrictions per carrier. If they still do not fit, the exporter projects a
   whole-listing download hold for that listing. The publication report then
   names the listing with the typed outcome `projection-over-reader-bound`.
   This fails closed: older readers over-hold rather than lose a hold.
3. **Legacy string.** The format-15 rule stays: `download_block_reason` equals
   the first download hold's explanation. Readers at format 14 or lower
   therefore keep a whole-listing hold.
4. **Format raise.** Listing format 23 carries `release_patterns`. Its entry in
   `liveListingReaderFloors` names the first preview whose Core evaluates
   patterns and advertises format 23. The raise goes through the
   [released-reader gate](../SIGNED-CATALOG.md#released-reader-gate) as an
   owner-dispatched activation, like format 22. Readers limited to format 22
   or lower refuse the format-23 target. They keep their last accepted
   directory while its provenance is current, and then use their bundled
   directory. That last accepted directory holds the projection as of the last
   format-22 publication.
5. **Bundled and embedded directory.** The embedded `listings.json` is read only
   by the binary that ships it. It carries patterns once that binary's Core
   evaluates them, so a new release never depends on delivery for its own
   holds.

Projection is publication-time membership; Core evaluation is decision-time
membership. Before the raise, every reader that still receives updates gets
projected tags refreshed at each publication. After the raise, capable readers
match new builds the moment they read the provider. This answers open question
2 with "both": the pipeline adds tags for older readers, and Core withholds for
capable ones. Neither path can permit anything.

### 4.3 What each released generation does

Maximum listing formats come from `liveListingReaderFloors`
(`scripts/listing-observation-delivery.mts` 1176–1185). The live format is 21,
and Preview 24 (`0.1.0-preview.24`, published 2026-11-29) is the newest
release.

| Generation                       | Target it reads today                                                                       | Today, CPS-2 holds                                                                     | After slice S2 (stale-line withholding)                                   | After slice S3 (patterns authored, projected)          | After slice S4 (format 23 live)                                         |
| -------------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- | ------------------------------------------------------ | ----------------------------------------------------------------------- |
| Preview 13 and earlier           | Frozen legacy target, format 11, revision 49                                                | 12 CPS-2 rows (the 12 with definitions), none held. Final Fight is not in revision 49. | Unchanged                                                                 | Unchanged                                              | Unchanged                                                               |
| Previews 14–21                   | Compact; their maximum is below the live format 21, so each already refuses the live target | Last accepted directory, then bundled                                                  | Unchanged                                                                 | Unchanged                                              | Unchanged                                                               |
| Previews 22–23 (maximum 21)      | Live compact target                                                                         | 11 exact tags                                                                          | Gain generated exact holds for newer same-line builds at each publication | Exact projection of `test-*`                           | Refuse format 23; keep the last format-21 or 22 directory, then bundled |
| Preview 24 (maximum 22)          | Live compact target                                                                         | As Previews 22–23                                                                      | As Previews 22–23                                                         | As Previews 22–23                                      | As Previews 22–23                                                       |
| First preview with the S3 reader | Live compact target                                                                         | n/a                                                                                    | n/a                                                                       | Projection; its embedded directory carries the pattern | Evaluates `test-*` at decision time                                     |

No released generation becomes less restricted at any step. Previews 22–24 can
miss a hold only between an upstream publication and the next catalog
publication plus their next listing refresh. On 2026-11-29,
`test-2026-11-28-windows` was published at 00:57Z and observed at 03:06Z.
Publication after observation runs within four hours, and clients refresh every
12 hours. Preview 13 and earlier still offer test builds on 12 CPS-2 rows, as
they do today. Only an application update changes that.

**Minimum supported preview.** Under the pre-beta compatibility policy, S4
raises the minimum supported preview for live listing updates to the first
preview with the S3 reader. Previews 22–24 then stop receiving listing updates
until the player updates, as happened for earlier raises. Installed games,
saves and settings keep working. That raise is an owner decision
([D2](#d2-compatibility-and-the-minimum-supported-preview)). The chunked
listing work ([#9619](https://github.com/boburning/portcove/issues/9619)) adds
its own Core reader, which must ship before its activation. It does not change
this rule. Shipping both readers in one release avoids a second floor raise.

### 4.4 The managed carrier

`ManagedAcquisitionHold` (`types.rs` 1267–1281) carries only exact artifacts,
and `PortDefinition` accepts unknown fields (`types.rs` 991). A typed pattern
in a definition would be dropped silently by older readers, so it would fail
open. The rule:

- Authoring refuses `release_patterns` in `integration.acquisition_restrictions`
  until a managed slice lands. The generator already refuses typed data the
  legacy struct cannot represent.
- That slice delivers patterns only in a definition entry at schema 4 or later
  that declares a named feature, for example `acquisition-release-patterns`,
  in `required_features`. An older reader reports such an entry as needing a
  newer engine (`EngineCapabilityRequired`) and does not select it.
- Before the first publication, a test must show that such a reader keeps its
  previously selected definition and its holds. A reader that kept no
  definition would lose the hold.
- None of the 32 CPS-2 holds needs this. They are listing restrictions, and
  the 12 CPS-2 definitions carry no managed hold.

## 5. Stale exact holds

Some holds must stay exact, such as the known-defective Super Metroid builds or
OpenGromada `0.1.0` and `0.1.1`. For these, the risk is a newer build of the
same kind that nobody reviewed.

### 5.1 "The same apparent line"

A heuristic decides line membership. It can nominate a release for review and
can withhold it. It never decides that a release is fine.

- **Shape.** Lowercase the tag and split it at `-`, `_`, `.`, `+` and `/`. In
  each token, replace each digit run with `#`. Drop a final all-digit token
  that follows a token containing a letter (a repeat counter).
  `test-2026-11-19-windows-2` → `test.#.#.#.windows`; `v0.4.6` → `v#.#.#`;
  `v1.6.0-beta.7` → `v#.#.#.beta`.
- **Same line.** An observed release is on the line of an exact hold when its
  shape equals the shape of a tag the hold names. Where both provider flags
  are observed, they must also agree. An unobserved flag counts as agreeing,
  which can only add withholding.
- **Newer.** The release was published after the newest release the hold
  names, the rule `restriction-recheck.mts` already uses.
- **Non-release line.** The shape contains a line word: `test`, `testing`,
  `nightly`, `dev`, `devbuild`, `ci`, `snapshot`, `canary`, `experimental`,
  `unstable`, `continuous`, `rolling`, `autobuild`, `daily`, `weekly`, `wip`
  or `prerelease`. Or every tag the hold names has the provider flag set
  while the listing's `release_url` points at a release with it unset.
- A release that any restriction of the listing already names, or that a
  pattern already matches, is not stale.

### 5.2 Outcome and grouped queue

A new read-only script, `scripts/release-line-review.mts`, takes the committed
catalog source and an observer report in the shape
`observerListingObservations` already reads. It never uses the network or
writes catalog data. It returns one entry per upstream repository and line:

```json
{
  "outcome": "hold-may-be-stale",
  "repository": "tmcleroy/cps2recomp",
  "line_shape": "test.#.#.#.windows",
  "non_release_line": true,
  "hold_ids": ["upstream-overlay-test-builds"],
  "reason": "no-useful-route",
  "tracking_issues": [7385],
  "listings": ["final-fight-cps2-recomp", "…32 ids"],
  "newest_named": "test-2026-11-27-windows-3",
  "new_tags": ["test-2026-11-28-windows"],
  "withheld": true
}
```

Other outcomes are `current` (no newer same-line release), `unknown` (the
observation is not complete, or a publication time is missing) and
`review-recorded` (a maintainer reviewed this line up to a given tag). The
report groups by repository and line, so the 32 CPS-2 rows are one entry.
The entry's tracking issue is where the review happens. No new backlog or
status store is created.

### 5.3 Withholding without a per-release edit

The publisher already projects listings for delivery. It also adds a generated
hold for every entry with `withheld: true`:

- id `<hold-id>-line-review`, operations `download`;
- `releases` set to `new_tags`;
- reason `upstream-transition-unreviewed`, an existing code;
- the deciding hold's explanation and tracking issue.

These are exact tags at the live format, so every reader that still receives
updates honours them, Previews 22–24 included. They also count toward the
projection bounds in [section 4.2](#42-rule).

The withholding ends with one reviewed data change for the whole line, never
one per release or per listing. The maintainer does one of:

- converts the hold to a pattern (S3), which ends the queue entry;
- adds the tags to the exact hold;
- records a review acknowledgement for the line up to the reviewed tag.

The acknowledgement lives in the same catalog source as the hold, beside its
`reconsider_when`, so it needs no new authority.

Whether builds of a plain release line are also withheld, for example a
`v0.4.8` after a defective `v0.4.7`, is owner decision
[D3](#d3-which-stale-lines-are-withheld). The recommendation is to withhold only
non-release lines and to report the others.

### 5.4 Who owns which part

The observer and publication pipeline belongs to another lead. The first
slice (S0) only reads the observer's existing report shape and needs no change
to their code. The withholding projection (S2) changes the publisher
(`scripts/listing-observation-delivery.mts`), so it is sequenced with that
lead.

## 6. Recommendation and picker

### 6.1 Recommendation

- `GithubCatalogDownloadScope.listing_rules` is set for every listing with
  restrictions, managed or not. The `listing_only &&` guard on
  `service/catalog_download.rs` 954 goes, and the scope receives the combined
  `EffectiveRestrictions` of both carriers.
- In `select` (`release/catalog_download.rs` 32–102), a release is selectable
  only if:
  - the restrictions do not hold it with the release known;
  - at least one platform-suitable package is not held, judged by its
    provider digest where one is reported.
    A package without a provider digest stays selectable, and the final check
    on the downloaded bytes still applies.
- `select_channel_candidate` is unchanged. It returns the newest selectable
  release of the channel. For Beta it falls back to the newest selectable
  stable release.
- For Final Fight at revision 109, the recommendation becomes `v1.6.0-beta.7`.
  The test builds are prereleases, and `v1.6.0-beta.7` is the newest
  selectable prerelease.

### 6.2 Release picker

`CatalogDownloadRelease` (`service/package_selection.rs` 67–72) gains
`hold: Option<DownloadHoldSummary>`. It is additive, optional and omitted when
`None`. Core sets it from the same evaluation as selection. Transport types are
regenerated with `check-transport-contract.mts --write`. Desktop and Core ship
in one binary, and CLI JSON gains an optional field. No signed format changes.

- **Window.** `RELEASE_LIMIT` (10) counts selectable releases. Core reads
  further provider pages until it has 10 selectable releases, the history
  ends, or it reaches `MAX_RELEASE_WINDOW`. Held releases it passes are
  returned with `hold` set, and the options carry `held_release_count`.
  An observed browse window (four releases) is used only when it yields a
  selectable release. Otherwise Core reads the provider.
- **Presentation (recommended, [D4](#d4-how-the-picker-shows-held-releases)).**
  Desktop omits releases whose `hold` is set. When the count is above zero, it
  shows one line under the list: "Some versions aren't listed because Portcove
  can't download them." **Technical details** shows the authored explanation
  and the tracking issue. If the player's saved or explicit selection is held,
  Core returns it with `hold` set. Desktop shows it selected with "Portcove
  can't download this version." and "Choose another version." Desktop decides
  nothing. It hides or labels what Core marked.
- Choosing a held release is still refused at offer, at **Review download** and
  at the final check, with the explanation, as today.

## 7. Limits

Classes follow the [restriction register](../RESTRICTION-REGISTER.md#how-to-read-this-register).

| Limit                             | Where                                         | Class                                                                   | Purpose                                                                                                          | Typed outcome when exceeded                                                                                                        | Disposition                                                                                                                                                                              |
| --------------------------------- | --------------------------------------------- | ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Pattern length, 255 bytes         | new, Core and authoring                       | 3                                                                       | One scope value, the same bound as an exact release. Bounds matching cost. Working continuation: a second value. | Authoring refusal `release-pattern-invalid`; an invalid carrier is refused as today.                                               | New                                                                                                                                                                                      |
| Patterns per scope                | none                                          | n/a                                                                     | Bounded only by the listing directory's byte budget (class 3, `MAX_LISTING_DIRECTORY_TEXT_BYTES`).               | n/a                                                                                                                                | No count added                                                                                                                                                                           |
| `MAX_SCOPE_VALUES` (64)           | `acquisition_restriction.rs` 16, 1166; script | Register: 4. Readers at format 22 or lower: 1, fixed in their binaries. | Old readers refuse a carrier above it.                                                                           | Projection splits restrictions; the final outcome is `projection-over-reader-bound`, a whole-listing hold.                         | Removed for format 23 and later, where the directory byte budget governs. Kept only in the exporter for formats 22 and lower. It is never the mechanism that keeps a class hold current. |
| `MAX_RESTRICTIONS` (64)           | 15, 1082                                      | Register: 4. Readers at format 22 or lower: 1.                          | As above.                                                                                                        | As above                                                                                                                           | Unchanged for capable readers; its register row stays with #1422.                                                                                                                        |
| `RELEASE_LIMIT` (10)              | `release/catalog_download.rs` 14              | 3 (register)                                                            | The default picker page. Continuation: "show older".                                                             | n/a                                                                                                                                | Kept, and now counts selectable releases                                                                                                                                                 |
| `MAX_RELEASE_WINDOW` (1,000)      | 145                                           | 4 (register PV-08, unassigned)                                          | Ten provider pages per browse                                                                                    | If fewer than 10 selectable releases are found, Core returns them with `release_history_complete: false` and `held_release_count`. | Not changed here. The cursor continuation stays with PV-08.                                                                                                                              |
| Observed releases per listing (4) | `listingReleaseLimit`                         | 4 (register DM-01)                                                      | Observation window                                                                                               | Expansion also unions the prior projection, and capable readers match at decision time.                                            | Not changed here                                                                                                                                                                         |

## 8. Measurements

Method and inputs are in the [appendix](#appendix-measurement-method).

**Release-scoped holds the pattern replaces.** 32 of 36. All are CPS-2 Recomp
listings: 20 listing-only, 12 with a `user-prepared` definition, and all on the
Beta channel. The other 4 are OpenGromada `0.1.0` and `0.1.1`. These are plain
versions, each listing also has a whole-listing hold, and they stay exact. No
release-scoped permit exists. The 5 artifact-scoped listing restrictions are
permits. The managed Super Metroid hold names 8 exact artifacts and stays
exact.

**Listings that change what they offer.**

- On every client that receives the change, all 32 CPS-2 listings stop
  offering the four uncovered test builds: `test-2026-11-18-windows`,
  `-18-windows-2`, `-23-windows` and `-28-windows`. They also stop offering
  later test builds.
- At revision 109, the recommendation of all 32 moves from
  `test-2026-11-28-windows` to `v1.6.0-beta.7`.
- The selection fix ([6.1](#61-recommendation)) also changes managed listings
  whose newest release is wholly held. These are the 12 CPS-2 rows, and Super
  Metroid while `v0.4.6` or `v0.4.7` is its channel's newest release. Whether
  that is true today is UNKNOWN, because managed releases are not in the
  listing observation.

**How widespread non-release lines are.** These counts come from the newest
four observed releases of each of the 2,878 listings with a complete
observation at revision 109. They are lower bounds for full histories.

| Measure                                                                                                   | Including CPS-2                              | Excluding CPS-2                              |
| --------------------------------------------------------------------------------------------------------- | -------------------------------------------- | -------------------------------------------- |
| Observed releases whose tag contains a line word, with no hold                                            | 267 releases, 170 listings, 129 repositories | 236 releases, 139 listings, 128 repositories |
| Listings with both an unheld line build and a plain release in the window                                 | 122 listings, 84 repositories                | 91 listings, 83 repositories                 |
| … where the newest observed release is the unheld line build                                              | 62                                           | 31                                           |
| Listings whose recommendation from the observed window is an unheld line build: stable or default channel | 23 (21 repositories)                         | 23                                           |
| … Beta channel                                                                                            | 36 (5 repositories)                          | 5                                            |

Of the 267 unheld line releases, 210 have the provider flag set. A flagged
build is not recommended on the Stable channel, but it still appears in the
picker. The line words found most often are `test` (106), `nightly` (45),
`build` (36), `dev` (27) and `latest` (17). These counts are heuristic. A
word such as `build` can be an upstream's normal line, and some listings
deliberately offer only nightly builds. The recommendation counts ignore
namespace, stream and package suitability filters, so they approximate what
Core would select. The point stands that CPS-2 is not unique: at least 91
other listings show the same mixed-line shape. This design creates no holds
for them. S0 reports them as grouped queue entries
([D5](#d5-non-release-lines-beyond-cps-2)).

## 9. For the owner: what changes in plain language

**What Portcove withholds.**

- Every CPS-2 Recomp test build is held for new downloads, including builds
  published later, with no catalog edit per build. Full collection releases
  stay available. This is the existing hold made complete, not a new rights
  decision.
- When a hold names exact builds and the project publishes a newer build of
  the same test or nightly kind, Portcove holds that build until a maintainer
  reviews it. One review covers the whole line, not each build. With D3 as
  recommended, plain releases such as a new `v0.4.8` stay available, and the
  maintainer gets a "hold may be stale" entry.

**What Portcove offers and recommends.**

- Portcove never recommends a build it would refuse to download. This applies
  to listings with and without a Portcove definition, and fixes the 12 CPS-2
  games with a definition, where it does not apply today.
- Final Fight recommends `v1.6.0-beta.7` (the newest full collection release at
  revision 109) instead of a test build.

**What Portcove shows.**

- The version list shows only versions Portcove can download. One line says
  that some versions aren't listed. **Technical details** gives the reason.
- Ten downloadable versions are listed by default, so held builds no longer
  push full releases off the list.

**Older applications.**

- Previews 22–24 receive the holds as exact lists, refreshed at every catalog
  publication.
- After the format 23 raise (S4), those previews stop receiving catalog listing
  updates until the player updates the application, as with earlier raises.
  Their games, saves and settings are unaffected.
- Previews 21 and earlier already receive no listing updates, and nothing here
  changes them.

**Residual risks.**

- Between a new upstream build and the next catalog publication, Previews 22–24
  can still offer it, for a few hours up to about a day. Capable clients after
  S4 hold it at once.
- Preview 13 and earlier still offer test builds on 12 CPS-2 rows from their
  frozen directory. Only an application update fixes that.
- An over-broad pattern or line word over-holds. That is safe but adds
  friction. The authoring report shows each pattern's matches before merge.
- A managed package without a provider digest can still be recommended and then
  refused at download, as today.
- About 91 other listings show the same mixed-line shape and are not held by
  this design.

### Decisions that are the owner's

#### D1. How a hold names a class of releases

| Option                                        | What it does                                                | Cost                                                                                                    |
| --------------------------------------------- | ----------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| **(a) Tag patterns, hold-only (recommended)** | Holds `test-*`; future test builds held; full betas offered | One new scope dimension, validator pair and format raise                                                |
| (b) Core prerelease class                     | Holds test builds and every `v1.6.0-beta.*`                 | Fails the Final Fight acceptance                                                                        |
| (c) Inverse "only `v*`"                       | Holds test builds and any future unreviewed line            | A pattern permit or negated hold widens the evaluator's trust surface; adds friction for every new line |

#### D2. Compatibility and the minimum supported preview

| Option                                                  | Effect                                                                                                                                                                     | Cost                                                                                                                                    |
| ------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| **Projection now, format 23 raise later (recommended)** | Previews 22–24 get exact projected holds at once. Capable clients match at decision time after the raise, and the minimum supported preview moves to the first S3 release. | Previews 22–24 stop receiving listing updates after the raise until updated                                                             |
| Projection only, never raise                            | No reader is frozen                                                                                                                                                        | New builds are held only after a publication. The tag lists grow without end and eventually force whole-listing holds on older readers. |
| Raise directly, no projection                           | Simplest code                                                                                                                                                              | Previews 22–24 freeze on stale tag lists until updated                                                                                  |

#### D3. Which stale lines are withheld

| Option                                                             | Effect                                                                                   | Cost                                                                                                      |
| ------------------------------------------------------------------ | ---------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| (i) Withhold every newer same-shape release (the issue's text)     | Strongest safety                                                                         | A new `v0.4.8` waits for review after a defective `v0.4.7` hold, which adds friction to ordinary releases |
| **(ii) Withhold non-release lines, report the rest (recommended)** | Test, nightly and dev lines wait for review; plain releases flow and raise a queue entry | Differs from the issue's acceptance text, which the owner would amend                                     |
| (iii) Report only                                                  | No new withholding                                                                       | Stale exact holds keep offering new builds until someone acts                                             |

#### D4. How the picker shows held releases

| Option                                       | Effect                                                                        |
| -------------------------------------------- | ----------------------------------------------------------------------------- |
| **Omit with one summary line (recommended)** | A short list of choices that all work; the reason is one tap away             |
| Show held rows as unavailable                | Everything visible, but the list fills with versions the player cannot choose |

#### D5. Non-release lines beyond CPS-2

| Option                                                                                                       | Effect                                                                                  | Cost                                                                              |
| ------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| **Queue first (recommended)**                                                                                | S0 lists the about 91 mixed-line listings as grouped entries for review                 | Some line builds stay offered until reviewed                                      |
| Withhold automatically where the listing's `release_url` points at a plain release and a line build is newer | Matches the CPS-2 shape without per-game work; the owner rule lets a heuristic withhold | Over-holds wherever a line word is the upstream's normal line, such as `build-12` |

## 10. Slices

Each slice is one pull request with its own issue acceptance. "Skew" names the
workflows that run changed scripts and the revision each runs from.

**S0. Line review and measurement report (read-only).** Adds
`scripts/release-line-review.mts` and its tests: the shape heuristic, the
outcomes in [5.2](#52-outcome-and-grouped-queue), grouping, and the
catalog-wide counts in [section 8](#8-measurements).
_Owner decision:_ none. _Collides with:_ nothing; it is a new file that reads
the observer's existing report shape. _Acceptance:_ a fixture test gives one
grouped CPS-2 entry with the four uncovered tags, and Super Metroid gives a
non-withholding entry. A run over a real observer report is attached.
_Skew:_ not wired to a workflow in this slice. Later wiring follows the
maintenance workflow: workflow file from the head of `main`, script from the
same checkout.

**S1. Recommendation and picker (Core and Desktop).** The managed-listing guard,
selectable-release rule, `hold` on `CatalogDownloadRelease`,
`held_release_count`, the window counting selectable releases, the
`download_hold_on` classification of pattern scopes (inert until S3) and the
Desktop presentation with new copy keys.
_Owner decision:_ D4, and it can start on the recommended default.
_Collides with:_ the catalog download service and `CatalogDownload.tsx`; check
for open work there at pickup. _Acceptance:_

- catalog-download tests: a held release is never recommended, for listing-only
  and managed listings, including a window filled with held builds;
- Desktop browser tests for the omitted rows, the summary line and a held
  explicit selection;
- a native observation of `final-fight-cps2-recomp` and one managed CPS-2 row
  against the live catalog, recommending an unheld release.
  _Skew:_ none. It ships in the application, and only CI runs its tests.

**S2. Stale-line withholding at publication.** The publisher adds the generated
`-line-review` holds from S0's outcomes at the live format, within the
projection bounds, and the review acknowledgement field.
_Owner decision:_ D3. _Collides with:_ the publication and observer lead
(`scripts/listing-observation-delivery.mts`). The stopgap data PR only adds
tags and does not conflict. _Acceptance:_

- publisher tests: the generated holds are monotone and respect the reader
  bounds, and `projection-over-reader-bound` fails closed;
- a projection test with a format-21 reader shows it never loses a hold;
- read-back of the first live publication: the CPS-2 rows carry the generated
  hold;
- Final Fight natively observed on Preview 24 shows the new test build held.
  _Skew:_ `catalog-publish.yml` runs from the head of `main`, but it runs
  `listing-observation-delivery.mts` after checking out the newest CI-green
  `main` commit. The workflow therefore must not pass a new flag until a green
  commit supports it. Either S2 enables the behaviour by default with no new
  flag, or the workflow waits for a supporting green commit, as the
  cover-replacement step already does.

**S3. Release patterns in Core and authoring.** `release_patterns`, the grammar
and validation in Core and `catalog-acquisition-restrictions.mts`, precedence,
listing format 23 in the ladder (not live), export projection for formats 22
and lower, removal of the 64-value cap at format 23, register rows, the
contract updates to `CATALOG.md`, `SIGNED-CATALOG.md` and
`DEFINITION-DELIVERY.md`, and re-expressing the 32 CPS-2 holds as `test-*`.
_Owner decision:_ D1. _Collides with:_ catalog data, so it follows the stopgap
data PR. Also the format ladder and `types.rs` regions of any open format
work, and the facts job if it regenerates listings.
_Acceptance:_

- Core unit tests for matching, precedence against releases, artifacts and
  permits at offer and at the final check, and disjointness;
- a real-catalog test: the CPS-2 rows hold every `test-*` fixture and offer
  `v1.6.0-beta.7`;
- listing-format tests: a format-22 reader refuses format 23, and a format-22
  export carries the exact projection;
- authoring script tests.
  _Skew:_ `generate-catalog` runs in CI from the candidate. The publisher's
  projection runs from the newest CI-green commit, which holds the authored
  patterns and the projection code together, because they land in one commit.
  The workflow file needs no new input.

**S4. Format 23 activation (owner authority).** Add the `liveListingReaderFloors`
entry once a released preview contains S3, and an owner-dispatched activation
input like `--activate-project-popularity`.
_Owner decision:_ D2 and the activation itself. _Collides with:_ any other
pending format activation (format 22) and the chunked reader (#9619).
_Acceptance:_

- the released-reader gate probe;
- read-back of the first format-23 publication;
- released clients observed: the capable preview reads format 23, and
  Preview 24 refuses it and keeps its last accepted directory;
- a native observation of `final-fight-cps2-recomp` on the capable preview. It
  shows no `test-*` build offered or recommended and a full release
  recommended. It includes a test build published after activation, or a
  local fixture when upstream publishes none in the window.
  _Skew:_ the activation input lives in `catalog-publish.yml` at the head of
  `main`, and the script comes from the CI-green commit. The workflow refuses
  activation until that commit supports format 23.

**S5. Managed carrier patterns (only when needed).** A named definition feature
and the keep-previous-definition test in [4.4](#44-the-managed-carrier).
_Owner decision:_ whether any managed hold needs it. _Collides with:_
definition delivery work. _Skew:_ definition publication follows the same
CI-green rule.

S0 and S1 can start now. S2 waits for D3 and the publication lead. S3 waits
for D1 and the stopgap data PR. S4 waits for D2 and a released S3 reader.

## 11. Answers to the issue's open questions

1. **Compatibility rule.** Projection at the previous format, then a gated
   raise ([4.2](#42-rule)). A fallback restriction cannot share a document with
   the pattern, because older readers refuse unknown scope keys.
2. **Who computes membership.** Both: the pipeline projects exact tags for older
   readers, and Core matches at decision time for capable ones. Neither path
   permits.
3. **Class vocabulary.** A tag pattern. Core's verdict and the provider flag
   alone are refuted by the CPS-2 data ([3.2](#32-options)).
4. **Precedence.** Between exact releases and inputs. An exact-release or
   artifact permit can cancel a pattern hold, and a pattern can never permit.
5. **#8538, #8496 and #9619.** This builds on the typed model on `main`, uses
   #8496's named features for the managed carrier, and is unaffected by the
   chunked format except for release timing.
6. **Stale-line signal.** A shape-equality heuristic in a read-only report fed
   by the observer's output, with withholding at publication
   ([section 5](#5-stale-exact-holds)). The publication receipt's
   package-change prompts stay as review evidence.

## Appendix: measurement method

- **Catalog holds.** `crates/portcove-core/catalog/listings.json` (3,110
  listings) and `catalog.json` (452 definitions) at `48e6291f9`. A
  release-scoped hold is a `hold` with a nonempty `scope.releases`. Listings
  with a definition are those whose id is in `catalog.json`.
- **Live listing target.** Signed timestamp version 123 →
  `123.official-policy.json` → `policy/official/catalog.listings.compact.json`,
  5,404,859 bytes, SHA-256 `66d3b644…2cb23`, which the downloaded file matched.
  Decoded: 19,122,295 bytes, `decoded_sha256` `6bb21e18…5576c`, which also
  matched. Delivery revision 109, listing format 21, 3,075 listings, of which
  2,878 have a `complete` observation with `release_limit` 4. Read on
  2026-11-29 from the public Pages site.
- **Frozen legacy target.** `policy/official/catalog.listings.json`, 8,388,496
  bytes, SHA-256 `9a025755…e80e6e6`, revision 49, format 11, 1,193 listings;
  12 CPS-2 rows, none with `download_block_reason`.
- **Line word.** The tag contains one of `test`, `nightly`, `continuous`,
  `snapshot`, `canary`, `experimental`, `autobuild`, `dev`, `devbuild`, `ci`,
  `rolling`, `latest`, `build`, `pre-release`, `prerelease`, `wip`,
  `unstable`, `daily` or `weekly`. The
  word must sit at the start of the tag or after one of `-`, `_`, `.`, `/` or
  `+`, and be followed by the end, a separator or a digit. Case is ignored.
- **Held.** A release counts as held if a download hold names it exactly, or
  if the listing has a download hold with no scope.
- **Recommendation.** A replica of `is_prerelease` and `select_channel_candidate`
  over the observed window, without the namespace, stream or package
  filters. The channel is the listing's `recommended_download_channel`,
  defaulting to Stable.
- **Prefix reach.** Of the 236 unheld line releases outside CPS-2, 138 have the
  line word at the start of the tag (64 of them are a bare word such as
  `nightly`), and 98 have it later.
- **Upstream CPS-2 list.** The 2026-11-29 read recorded on #9627. This session
  did not repeat it; the live observation agrees on the newest four releases.
