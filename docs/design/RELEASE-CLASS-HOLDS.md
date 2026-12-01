# New releases on a held upstream line (decision record, November 30, 2026)

> **Status: DECIDED, revision 10.** The owner decided D1 to D4 on 2026-11-30
> (recorded on [#9627](https://github.com/boburning/portcove/issues/9627#issuecomment-7278507647)
> at 12:29:22Z; the comment says about 12:45 UTC); see [section 4](#4-owner-decisions). Nothing here is
> implemented yet. The
> [catalog contract](../CATALOG.md#acquisition-restrictions) and the
> [signed catalog contract](../SIGNED-CATALOG.md#compact-listing-delivery-and-the-minimum-supported-preview)
> stay current until a slice changes them.

- **Owning work:** [#9627](https://github.com/boburning/portcove/issues/9627),
  parent [#1422](https://github.com/boburning/portcove/issues/1422).
- **Source:** `main` at `48e6291f9` and its head on 2026-11-30, which carries
  #9626 (`d6e6d0be5`). Release tags read at `nightly-0.1.0-preview.22` to
  `.24`. Core paths are relative to `crates/portcove-core/src/`.
- **Revisions 1 to 6** tried to specify every mechanism at once. Each review
  round found new holes, so revision 7 cut scope to one small path and recorded
  the alternatives without repairing them. Revision 8 records the owner's
  decisions. The alternatives and measured costs remain as their basis.

## 1. What happened

- **Only one tag was stale.** CPS-2 Recomp's test line mixes overlay builds,
  which upstream says to unzip over an existing copy, with fresh-extractable
  builds.
  - [#9403](https://github.com/boburning/portcove/pull/9403) held the 11
    reviewed overlay tags on all 32 CPS-2 listings. It deliberately left
    `test-2026-11-18-windows`, `-18-windows-2` and `-23-windows` eligible,
    because they extract as a usable fresh copy.
  - The overlay `test-2026-11-28-windows` was published later. It was not
    held, and Portcove recommended it.
  - [#9626](https://github.com/boburning/portcove/pull/9626) added it. Live
    delivery revision 113 carries the 12-tag hold.
- **The issue's first diagnosis was wrong,** and so were revisions 1 to 3 of
  this design. They counted the three fresh builds as "missed" and proposed
  holding every `test-*` build, which would hold three usable builds. Core's
  test `cps2_collection_holds_apply_only_to_the_reviewed_overlay_releases`
  already asserted their eligibility.
- **Nothing in the tag, asset or size separates the kinds.**
  - Overlays and fresh builds share the tag shape and the provider prerelease
    flag.
  - Two overlays ship a 6.9 MB single-game `mvsc-windows-x64-*.zip`.
  - The motivating overlay is 177,646,797 bytes (178 MB, 169 MiB), larger than
    the full `v1.6.0-beta.7` Windows zip.
  - Only the release text tells them apart.
- **Corrected sentence for #9627:** "Each has the GitHub prerelease flag set and
  one Windows asset. Most ship `CPS2Recomp-windows-x64.zip`; the overlays
  `test-2026-11-22-windows-2` and `-3` ship a single-game
  `mvsc-windows-x64-*.zip` of about 6.9 MB. The release text, not the tag, says
  whether a build is applied over an existing copy or extracted fresh."

The real gap: a new overlay is offered, and may be recommended, until someone
reads its release text and adds its tag. Separately, the client sometimes
recommends a release it then refuses to download.

## 2. Decided path

Keep today's form, exact overlay tags held. Add only what is cheap, sound and
verifiable.

### 2.1 A review report run at each pass (slice S0)

The review pass itself runs a small read-only report on demand: a person, or
an authorized agent session under D2, twice a day. Nothing depends on the
observer, a schedule or the maintenance pipeline, and no other lead's code
changes.

- **Repositories.** Every repository whose listings carry a release-scoped
  download hold, derived from catalog data. Today there are two:
  `tmcleroy/cps2recomp` and `siohaza/OpenGromada`.
- **Read.** The upstream release list, read directly: one provider page of
  100 per repository per pass, which is four reads a day. That is a class 3
  budget: one bounded unit per repository. The report filters by
  `published_at` over the whole page, and reads the next page only while a
  full page still holds a release newer than `--since`. GitHub lists by
  creation time, so a draft published later can sit lower on a page.
- **Output.** Per repository: the hold ids and tracking issue (#7385 for
  CPS-2), and every release that no hold names and that was published since
  `--since`. Each such release shows its tag, `published_at`, age and first
  body line. For CPS-2 every test build states its delivery in that line
  (independent review's read). Each release appears once per report, however
  many of the 32 listings share the repository.
- **Baseline.**
  - The normal input is the previous pass's time, given as `--since`. The
    reviewer carries it in their last review comment on the tracking issue.
    That comment is a convenience, not an authority, and duplicates are
    harmless.
  - Without it, `--since` defaults to 36 hours. That covers one missed pass,
    including an uneven schedule's overnight gap. More than one missed pass
    needs an explicit `--since`.
  - Eligible fresh builds and `v2.0.0` stop appearing once they are older
    than `--since`.
  - A release edited after publication (a replaced asset or an edited body)
    keeps its `published_at` and is out of scope for S0.
- **Access.** The session running it needs network access to the GitHub REST
  API.

**What it does not do.** It withholds nothing. A new overlay is offered as
today until the reviewer adds its tag through the ordinary reviewed data
change. There is no queue state, contiguity contract, generated hold or
pending hold.

### 2.2 Client repairs (slice S1)

The owner decided three repairs (D1). Everything marked _implementation_ is
the lead's choice under delegated authority, not an owner decision. None needs
a format change.

1. **A held release is never the recommended download.** Listing rules reach
   selection for every listing with restrictions, including the 12 CPS-2 rows
   with a `user-prepared` definition. Today the `listing_only &&` guard
   (`service/catalog_download.rs` 954) excludes them, and they recommend a
   held overlay with an empty offer.
2. **Selection falls back** to the newest release of the player's channel that
   has an offerable package. _Implementation:_ this applies only where listing
   rules exist (`listing_rules` is `Some`). Every restricted listing has them,
   and an unrestricted listing holds nothing, so other listings keep today's
   selection.
   Managed artifact holds, such as `super-metroid-recomp`, keep going through
   managed resolution.
   - The release must not be held with its tag known.
   - At least one platform-suitable package (`assess_package_name`) must not
     be held. A package with a provider digest is judged by it. Without a
     digest:
     - under an artifact-scoped hold, it stays offerable, and the final check
       on its bytes refuses a held artifact;
     - under a whole-listing hold with artifact permits, it is held unless a
       permit names its release.
   - Beta falls back to Stable only when no offerable prerelease exists.
     _Superseded by #9702: catalog download selection, managed installation
     and installed-game update checks on Preview take the newer of the latest
     offerable prerelease and stable release, by version, or by list order
     when versions cannot be compared (#9747)._
   - _Implementation:_ an artifact permit counts at selection only when it
     names the known release. Today any artifact permit counts as a possible
     match when the artifact is unknown (`acquisition_restriction.rs`
     `dimension` ~778).
   - _Implementation:_ when the window read has no selectable release, Core
     reads further pages or the existing full discovery
     (`release/catalog_download.rs` ~360–376).
   - _Implementation:_ listing-only rows first browse the observer's
     four-release window (`release/catalog_download_observation.rs` 15–40).
     When `select` finds nothing there, for example four held releases, Core
     already falls back to the live read.
3. **The picker shows held releases as unavailable** (D3), with the player
   explanation, rather than hiding them.
   - `CatalogDownloadRelease` gains an additive
     `hold: Option<DownloadHoldSummary>`.
   - A held release cannot be chosen. Desktop only presents Core's mark.
   - The label and its pairing with the reason line are written in S1 under
     [Content design](../CONTENT-DESIGN.md). They follow the existing download
     hold pattern: a lead from the extent, then the reason line from the
     reason code, with the authored explanation in **Technical details**.
4. _Implementation:_ **the live browse window counts selectable releases.**
   `RELEASE_LIMIT`, 10, is met by releases the player can choose. Held releases
   inside the range read are listed as unavailable in addition. This does not
   apply to the observed four-release window above.

### 2.3 Cost of the gap

- **Rate.** 21 releases were published from 2026-11-16T06:08Z to
  2026-11-30T06:08Z, which is 1.5 a day. 12 overlays came in 11 days.
- **Exposure.** These figures use upstream `published_at` and assume a
  release is detected at the review pass (independent review's measurement):

| Review passes a day | Mean overlay exposure, averaged over pass times | Range by pass time | Worst case |
| ------------------- | ----------------------------------------------- | ------------------ | ---------- |
| One                 | 12 h                                            | 7.0–18.5 h         | 24 h       |
| Two                 | 6.0 h                                           | 4.5–7.5 h          | 12 h       |

- Add merge and publication, which is not measured, and up to 12 hours of
  client listing refresh.
- About 7.4 passes a week find something to review at two passes a day, and
  about 5.4 at one (Poisson at 1.5 a day; clustered arrivals lower it).

**What a player gets from an overlay installed as a fresh copy.**

- _Verified:_ CPS-2 downloads land in a new folder, so no existing copy, setting
  or save is touched. The two 6.9 MB overlays carry one game's program, not a
  collection.
- _UNKNOWN:_ whether a full-size overlay starts as a fresh copy. Its release
  text says to apply it over an existing copy.
- The likely cost is a download of up to 178 MB and a failed or odd setup,
  until the player picks a full release.

## 3. Alternatives not adopted now

- **(a) Hold every unreviewed release now.** A whole-listing hold plus exact
  permits for reviewed packages. Released readers would enforce it.
  - _Cost:_ each new upstream release (about 1.5 a day) empties its channel's
    offer until reviewed:
    - on Preview 22, on all 32 CPS-2 rows;
    - on Previews 22–24, on the 12 rows with a definition;
    - on Previews 23–24, on listing-only rows whose browse window holds no
      reviewed release. Otherwise `prefers_reviewed_listing_downloads` picks a
      permitted release when digests exist.
    - A new stable release such as `v2.0.0` empties Stable on the rows where
      it is selected.
  - _Revisit_ when S1's fallback is in every client still receiving listing
    updates.
- **(b) The same, after S1 ships.** Sound in principle.
  - Previews 22–24, once below the minimum supported preview, fall back to
    bundled directories. Preview 22's has no CPS-2 hold, and 23's and 24's the
    11-tag hold. A bundled floor would have to be set.
  - Every release must be decided from a recorded starting point.
  - _Revisit_ under D4, once S1 has shipped in a released Preview.
- **(c) Generated holds by tag shape.** These hold new test-shaped releases at
  publication.
  - The observer's four-release window, an accidental ceiling (DM-01), would
    decide what stays withheld. A held build that falls out of the window is
    offered again after about two days.
  - It needs a record for releases found eligible, and every hold edit drops
    the CPS-2 observations until re-observed (`listing-observation-declaration.mts`
    hashes `restrictions`).
  - _Revisit_ if DM-01 is replaced and the hash excludes restrictions.
- **(d) A tag-line or class scope** (`test-*`, the prerelease flag, or Core's
  `is_prerelease`):
  - it over-holds the three fresh builds, or every full beta;
  - it needs a listing format raise. Format 23 is already taken by #9599. Older
    readers would then fall back to bundled directories without the current
    holds.
  - _Revisit_ if upstream separates overlay builds by tag or asset name.

## 4. Owner decisions

Decided by the owner on 2026-11-30 and recorded on #9627 at 12:29:22Z.
Sections 2.3 and 3 give the measured costs they rest on.

- **D1. Path: section 2.** Exact-tag holds stay. Two things are added: the
  notification, delivered as an on-demand review report (S0), and the client
  repairs (S1). Nothing is withheld automatically in the gap.
  - Accepted cost: a new overlay stays offered for about 6 hours on average at
    two review passes a day (worst case 12 hours; 24 hours at one pass), plus
    publication and client refresh.
  - Not adopted now: the reviewed-only form, generated holds by tag shape, and
    a tag-line scope.
- **D2. Review twice a day.** An authorized agent session may prepare the
  "hold this tag" data change as an ordinary reviewed pull request: independent
  review, required checks and the normal guarded merge. No pipeline runs it.
- **D3. The picker shows held releases as unavailable,** with the player
  explanation. It does not hide them.
- **D4. Revisit the reviewed-only form** once the client repair (S1) has
  shipped in a released Preview.

## 5. Slices

**S0. Review report.**

- _Contents:_ section 2.1, as a read-only script run on demand by the review
  pass.
- _Inputs:_ committed catalog data, to find the repositories and held tags, and
  the upstream release list.
  - No observer data, schedule or maintenance pipeline is involved, and no
    other lead's code changes.
  - The observer hash issue (each hold edit leaves the CPS-2 rows unobserved
    until re-observed) therefore does not affect it. It is reported to the
    observer lead as a separate finding.
- _Acceptance:_
  - fixture tests: repositories derived from catalog data; releases named by a
    hold are omitted; `--since` filtering; one entry per repository across its
    listings; first body line shown; `published_at` filtering over a whole page,
    with the next page read only while a full page holds something newer,
    including a later-published draft sitting lower on the page; the default
    `--since` of 36 hours covers one missed pass, including a 16-hour
    overnight gap;
  - one live run attached;
  - the cadence recorded on #9627.
- _Skew:_ none. No workflow runs it.

**S1. Selection and picker repairs (Core and Desktop).**

- _Contents:_ section 2.2.
- _Acceptance:_
  - catalog-download unit tests: no held release is recommended, for
    listing-only rows and rows with a definition, including a window filled
    with held releases;
  - the fallback for Beta and Stable;
  - with and without provider digests;
  - the fallback applies only where listing rules exist, and other listings'
    recommendations are unchanged;
  - the observed four-release window falls back to the live read when all
    four are held;
  - an artifact permit naming another release does not count;
  - Desktop browser tests: held releases are listed as unavailable with the
    explanation and cannot be chosen;
  - native observations of `final-fight-cps2-recomp` and of one CPS-2 row with
    a definition (for example `cps2recomp-street-fighter-alpha`) against the
    live catalog: no held release recommended, and an offerable release
    recommended.
- _Changes listed per listing_ in the [appendix](#appendix-facts):
  - the 12 CPS-2 rows with a definition stop recommending held releases;
  - two listings with a definition and artifact permits change their offer,
    not their release;
  - the listing-only rows with permits and the listings refused outright are
    unchanged.
- _No format change._ Transport types are regenerated; CLI JSON gains an
  optional field.
- _Skew:_ none. It ships in the application, and only CI runs its tests.

## 6. Replacement acceptance criteria for #9627

1. **New releases are reported and reviewed.** A new release in a repository
   with a release-scoped download hold is reported at the next review pass,
   with its tag, `published_at`, age and first body line. The report reads the
   upstream release list on demand. It is reviewed within the owner's cadence
   of twice a day (D2), including after one missed pass, using the default
   `--since`.
2. **No format change.** Released readers keep every hold they have today.
3. **Holds stay exact.** CPS-2's 12 reviewed overlay tags stay held. The three
   fresh test builds, `v1.6.0-beta.7`, `v1.5.0` and `v2.0.0` stay offered.
4. **Recommendation and picker.** A held release is never the recommended
   download, for listing-only rows and rows with a definition. Selection falls
   back to the newest offerable release of the channel where listing rules
   exist. The picker shows held releases as unavailable, with the player
   explanation.
5. **Verified natively.** Native runs of `final-fight-cps2-recomp` and of one
   CPS-2 row with a definition against the live catalog show no held release
   recommended and an offerable release recommended.

**Required tests:** the S0 fixture tests; the S1 catalog-download, fallback
(scope, observed window, Beta and Stable), digest and permit-precision tests;
Desktop browser tests for the picker.

## Appendix: facts

- **Released clients.**
  - Preview 22 passes no listing rules to selection, so all 32 rows recommend
    the newest release as-is.
  - Preview 23 passes them for listing-only rows only, and has no hold notice;
    a withheld package shows only in Core's coverage status line,
    "Some upstream files are unavailable through Portcove. …"
    (`service/catalog_download.rs` 119 and 1000 at the tag).
  - Preview 24 adds the download-hold notice (#9524).
  - Previews 14–21 already refuse the live format 21. Their bundled directories
    carry no CPS-2 hold; Preview 13 and earlier read the frozen legacy target.
- **Digests.** All 37 `tmcleroy/cps2recomp` releases and 194 assets carry
  provider digests (independent review). Without a digest, an artifact cannot
  be judged before download (`download_artifact_subject`,
  `service/catalog_download.rs` 26–45), and only the final check refuses it.
- **Recommendation changes from S1.** `require_download_available`
  (`service/catalog_download.rs` 723–736) refuses a listing whose hold no permit
  can cancel, before any selection, so those listings are unchanged.

  | Listings                                                                                                                                                              | Today                                            | After S1                                                                                                                                                                                    |
  | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | 20 CPS-2 listing-only                                                                                                                                                 | Skip exactly held tags                           | Unchanged                                                                                                                                                                                   |
  | 12 CPS-2 with a definition                                                                                                                                            | Newest release, even when held                   | Newest offerable release (repair 1)                                                                                                                                                         |
  | `linewars-ii-sdl3` (definition; whole hold; artifact permits for its only release `v1.0.0`; digests observed)                                                         | `v1.0.0`; listing rules do not reach selection   | Same release. Its offer is judged with listing rules (repair 1), so the permitted packages are offered.                                                                                     |
  | `grand-theft-auto-san-andreas-unity` (definition; whole hold; artifact permits for `v4.0`, already newest; no digests observed)                                       | `v4.0`                                           | Same release. Repair 1 applies listing rules. Without digests its packages are held unless a permit names `v4.0`, which it does, so they are offered and checked on the bytes. S1 tests it. |
  | `chameleon-twist-recompiled`, `openspideyps1-gtteancum-spider-man`, `openspideyps1-gtteancum-spider-man-2-enter-electro` (listing-only; whole hold; artifact permits) | The newest permitted release where digests exist | Unchanged                                                                                                                                                                                   |
  | `commander-keen-4-omnispeak`, `naev`, `teeworlds`; managed whole holds `djultra64-blocksphere`, `f-zero-snes-recomp`, `open-nectar-pikmin`, `star-fox-enhanced`       | Refused before selection                         | Unchanged                                                                                                                                                                                   |

- **Limits kept.**

  | Limit                                         | Class                                     | Notes                                                                                                                                                                             |
  | --------------------------------------------- | ----------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | `RELEASE_LIMIT` (10)                          | 3                                         | Now counts selectable releases                                                                                                                                                    |
  | `MAX_RELEASE_WINDOW` (1,000)                  | 4 (register PV-08)                        | Unchanged; discovery fallback                                                                                                                                                     |
  | Observer window, four releases per listing    | 4 (register DM-01)                        | Not used by S0. S1's observed browse falls back to the live read when it holds no selectable release.                                                                             |
  | `MAX_SCOPE_VALUES` (64 values per scope list) | 4 in the register; 1 for released readers | The overlay list grows by about 1.1 a day, reaching 64 in about seven weeks. A second restriction with the same reason and explanation continues it, and every reader accepts it. |

- **Live data.** Delivery revision 109 (policy 123, SHA-256
  `66d3b644…2cb23`) and revision 113 (policy 128, SHA-256 `74c2e21d…bae9aa8`),
  both listing format 21, read from the public Pages site on 2026-11-29. Each
  target matched its signed digest.
  - Revision 109: 31 of 32 CPS-2 rows observed.
  - Revision 113: none observed; all 32 carry the 12-tag hold.
- **Other mixed lines.** At revision 109, outside CPS-2, 91 listings in 83
  repositories had an unheld test, nightly or dev build beside a plain release
  in their newest four observed releases. These are heuristic counts. None of
  them has a held release, so the review report does not cover them; any
  review is a separate decision.
- **Upstream.**
  - 39 tags read by anonymous `git ls-remote`; `v1.6.0-beta.3` has a tag but
    no release.
  - `v2.0.0` was published 2026-11-30T06:08:22Z (independent review).
  - Release text and `published_at` figures are the independent review's
    reads; this session read upstream through git only.
