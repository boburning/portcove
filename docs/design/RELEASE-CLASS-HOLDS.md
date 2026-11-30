# New releases on a held upstream line (decision record, November 30, 2026)

> **Status: PROPOSED, revision 7.** Nothing here is implemented. Every choice
> is a recommendation until the owner decides it in
> [section 4](#4-owner-decisions). The
> [catalog contract](../CATALOG.md#acquisition-restrictions) and the
> [signed catalog contract](../SIGNED-CATALOG.md#compact-listing-delivery-and-the-minimum-supported-preview)
> stay current until a slice changes them.

- **Owning work:** [#9627](https://github.com/boburning/portcove/issues/9627),
  parent [#1422](https://github.com/boburning/portcove/issues/1422).
- **Source:** `main` at `48e6291f9` and its head on 2026-11-30, which carries
  #9626 (`d6e6d0be5`). Release tags read at `nightly-0.1.0-preview.22` to
  `.24`. Core paths are relative to `crates/portcove-core/src/`.
- **Revisions 1 to 6** tried to specify every mechanism at once. Each review
  round found new holes, so revision 7 cuts scope to one small recommended path
  and records the alternatives without repairing them.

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

## 2. Recommended path

Keep today's form, exact overlay tags held. Add only what is cheap, sound and
verifiable.

### 2.1 A notification (slice S0)

When upstream publishes a release in a repository whose listings carry any
release-scoped download hold, the maintenance report lists it once, in one
entry per repository. Each entry has:

- the repository, the hold ids, and the tracking issue (#7385 for CPS-2);
- each new tag with its `published_at` and age;
- the release's first body line, as reviewer evidence. For CPS-2 every test
  build states its delivery there (independent review's read).

**It guarantees** that every release the observer sees is listed once. When
more releases arrived than the observer's window holds (four per listing,
register DM-01), the entry says "window exceeded — read upstream".

**It does not withhold anything.** In the gap between publication and review,
a new overlay is offered as today. There is no queue state machine, no
contiguity contract and no generated or pending hold.

**Review** is a person, or an authorized agent session under D2, preparing the
ordinary reviewed data change that adds the tag to the hold.

### 2.2 Client repairs (slice S1)

These help under every option and need no format change.

1. **A held release is never the recommended download.** Listing rules reach
   selection for every listing with restrictions, including the 12 CPS-2 rows
   with a `user-prepared` definition. Today the `listing_only &&` guard
   (`service/catalog_download.rs` 954) excludes them, and they recommend a
   held overlay with an empty offer.
2. **Selection falls back** to the newest release of the player's channel that
   has an offerable package:
   - The release must not be held with its tag known.
   - At least one platform-suitable package (`assess_package_name`) must not
     be held.
   - A package with a provider digest is judged by it. A package without one
     stays offerable, and the final check on its bytes still refuses a held
     artifact.
   - If the default window has none, Core reads further pages or the existing
     full discovery (`release/catalog_download.rs` ~360–376).
   - Beta falls back to Stable only when no offerable prerelease exists.
   - An artifact permit counts at selection only when it names the known
     release. Today any artifact permit counts as a possible match when the
     artifact is unknown (`acquisition_restriction.rs` `dimension` ~778).
3. **The picker marks or omits held releases** (D3), with the player
   explanation. `CatalogDownloadRelease` gains an additive
   `hold: Option<DownloadHoldSummary>`.
4. **The browse window counts selectable releases.** `RELEASE_LIMIT`, 10, is
   met by releases the player can choose.

### 2.3 Cost of the gap

At the observed rate, 21 releases arrived in 14 days (about 1.6 a day), 12 of
them overlays in 11 days. The figures below use upstream `published_at`
(independent review's measurement):

| Review passes a day | Mean overlay exposure | Range by pass time | Worst case |
| ------------------- | --------------------- | ------------------ | ---------- |
| One                 | About 10–12 h         | 7.0–18.5 h         | 24 h       |
| Two                 | About 5–6 h           | 4.5–7.5 h          | 12 h       |

- Add merge and publication, which is not measured, and up to 12 hours of
  client listing refresh.
- About five review passes a week find something to review.

**What a player gets from an overlay installed as a fresh copy.**

- _Verified:_ CPS-2 downloads land in a new folder, so no existing copy, setting
  or save is touched. The two 6.9 MB overlays carry one game's program, not a
  collection.
- _UNKNOWN:_ whether a full-size overlay starts as a fresh copy. Its release
  text says to apply it over an existing copy.
- The likely cost is a download of up to 178 MB and a failed or odd setup,
  until the player picks a full release.

## 3. Alternatives not recommended now

- **(i) Hold every unreviewed release now.** A whole-listing hold plus exact
  permits for reviewed packages. Released readers would enforce it.
  - _Cost:_ on Previews 22–24, each new upstream release empties its channel's
    offer on the 32 CPS-2 games until reviewed. That is about 1.6 a day. Stable
    empties at once for a new stable release such as `v2.0.0`; Preview 22
    empties Beta after almost every release.
  - _Revisit_ when S1's fallback is in every client still receiving listing
    updates.
- **(iii) The same, after S1 ships.** Sound in principle.
  - Previews 22–24, once below the minimum supported preview, fall back to
    bundled directories. Preview 22's has no CPS-2 hold, and 23's and 24's the
    11-tag hold. A bundled floor would have to be set.
  - Every release must be decided from a recorded starting point.
  - _Revisit_ under D4.
- **(iv) Generated holds by tag shape.** These hold new test-shaped releases at
  publication.
  - The observer's four-release window, an accidental ceiling (DM-01), would
    decide what stays withheld. A held build that falls out of the window is
    offered again after about two days.
  - It needs a record for releases found eligible, and every hold edit drops
    the CPS-2 observations until re-observed (`listing-observation-declaration.mts`
    hashes `restrictions`).
  - _Revisit_ if DM-01 is replaced and the hash excludes restrictions.
- **A tag-line or class scope** (`test-*`, the prerelease flag, or Core's
  `is_prerelease`):
  - it over-holds the three fresh builds, or every full beta;
  - it needs a listing format raise. Format 23 is already taken by #9599. Older
    readers would then fall back to bundled directories without the current
    holds.
  - _Revisit_ if upstream separates overlay builds by tag or asset name.

## 4. Owner decisions

**D1. The path.**

| Option                                                        | Effect                                            |
| ------------------------------------------------------------- | ------------------------------------------------- |
| **Section 2: notification plus client repairs (recommended)** | Overlays exposed for hours, no empty offers added |
| An alternative from section 3                                 | Its stated cost                                   |

**D2. Review cadence and who reviews.**

- **Cadence:** once a day, about 10–12 h mean exposure, or twice a day,
  about 5–6 h. **Recommended: twice a day while CPS-2 is active.**
- **Who:** the owner or a maintainer. Alternatively, an authorized agent
  session may prepare the "hold this tag" change as an ordinary reviewed pull
  request: independent review, required checks and the normal guarded merge,
  never run by the pipeline itself. **Recommended: allow it.** The owner
  confirms that this fits the rule against an AI service in the pipeline.

**D3. Held releases in the picker.**

| Option                                                                        | Effect                                                                      |
| ----------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| **Omit them, with one line saying some versions aren't listed (recommended)** | Every listed version works                                                  |
| Show them as unavailable                                                      | All versions visible, but the list fills with ones the player cannot choose |

**D4. Revisit hold-every-unreviewed-release later?**

**Recommended:** revisit only after S1 has shipped in every Preview that still
receives listing updates, and if the notification shows that review cannot
keep up.

## 5. Slices

**S0. Notification.**

- _Owner of the inputs:_ the observer and maintenance lead.
- _Interface:_ reads the published signed listing target or the observer
  report, in the shape `observerListingObservations` reads.
  - Those give each listing's newest four releases with `published_at` and
    assets, which is enough for tags, ages and the "window exceeded" note.
  - The first body line lives only in the observer checkpoint
    (`listing_release_text`). The first slice reports without it, unless the
    observer lead exposes it.
- _Coordination asked of that lead:_ remove `restrictions` and
  `download_block_reason` from `listingDeclarationHash`. Today each hold edit
  drops the CPS-2 observations: at revision 113, 0 of 32 rows are observed.
  Until that change, the report shows those rows as "not observed".
- _Acceptance:_
  - fixture tests for one grouped entry, a new tag with age, "window exceeded",
    and "not observed";
  - a run over a live target attached;
  - the cadence recorded on #9627.
- _Skew:_ none until wired. If it is added to the publication receipt,
  `catalog-publish.yml` runs from the head of `main` but runs scripts from the
  newest CI-green commit, so the step stays optional until a green commit has
  it.

**S1. Selection and picker repairs (Core and Desktop).**

- _Contents:_ section 2.2.
- _Acceptance:_
  - catalog-download unit tests: no held release is recommended, for
    listing-only rows and rows with a definition, including a window filled
    with held releases;
  - the fallback for Beta and Stable;
  - with and without provider digests;
  - an artifact permit naming another release does not count;
  - Desktop browser tests for D3;
  - native observations of `final-fight-cps2-recomp` and of one CPS-2 row with
    a definition (for example `cps2recomp-street-fighter-alpha`) against the
    live catalog: no held release recommended, and an offerable release
    recommended.
- _Changes listed per listing_ in the [appendix](#appendix-facts):
  - Linewars II recommends its reviewed `v1.0.0`;
  - the 12 CPS-2 rows with a definition stop recommending held releases;
  - seven listings refused outright are unchanged.
- _No format change._ Transport types are regenerated; CLI JSON gains an
  optional field.
- _Skew:_ none. It ships in the application, and only CI runs its tests.

## 6. Replacement acceptance criteria for #9627

1. **New releases are reported and reviewed.** A new release in a repository
   with a release-scoped download hold is reported within one observer pass,
   with its tag, age and evidence. It is reviewed within the owner's recorded
   cadence. A burst beyond the observer's window is reported as such.
2. **No format change.** Released readers keep every hold they have today.
3. **Holds stay exact.** CPS-2's 12 reviewed overlay tags stay held. The three
   fresh test builds, `v1.6.0-beta.7`, `v1.5.0` and `v2.0.0` stay offered.
4. **Recommendation and picker.** A held release is never the recommended
   download, for listing-only rows and rows with a definition. Selection falls
   back to the newest offerable release of the channel. The picker omits or
   marks held releases per D3, with the player explanation. The browse window
   counts selectable releases.
5. **Verified natively.** Native runs of `final-fight-cps2-recomp` and of one
   CPS-2 row with a definition against the live catalog show no held release
   recommended and an offerable release recommended.

**Required tests:** the S0 fixture tests; the S1 catalog-download, fallback,
digest and permit-precision tests; Desktop browser tests for the picker.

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

  | Listings                                                                     | Today                              | After S1                                             |
  | ---------------------------------------------------------------------------- | ---------------------------------- | ---------------------------------------------------- |
  | 20 CPS-2 listing-only                                                        | Skip exactly held tags             | Unchanged                                            |
  | 12 CPS-2 with a definition                                                   | Newest release, even when held     | Newest offerable release                             |
  | `linewars-ii-sdl3` (artifact permits; digests observed)                      | Newest release with an empty offer | Its reviewed `v1.0.0`                                |
  | `grand-theft-auto-san-andreas-unity` (artifact permits; no digests observed) | Newest release with an empty offer | `v4.0`; whether packages are offered is tested in S1 |
  | `commander-keen-4-omnispeak`, `naev`, `teeworlds` and 4 managed whole holds  | Refused before selection           | Unchanged                                            |

- **Limits kept.**

  | Limit                                         | Class                                     | Notes                                                                                                                                                                             |
  | --------------------------------------------- | ----------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | `RELEASE_LIMIT` (10)                          | 3                                         | Now counts selectable releases                                                                                                                                                    |
  | `MAX_RELEASE_WINDOW` (1,000)                  | 4 (register PV-08)                        | Unchanged; discovery fallback                                                                                                                                                     |
  | Observer window, four releases per listing    | 4 (register DM-01)                        | The notification reports when it is exceeded and withholds nothing                                                                                                                |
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
  them has a held release, so the notification does not cover them; any
  review is a separate decision.
- **Upstream.**
  - 39 tags read by anonymous `git ls-remote`; `v1.6.0-beta.3` has a tag but
    no release.
  - `v2.0.0` was published 2026-11-30T06:08:22Z (independent review).
  - Release text and `published_at` figures are the independent review's
    reads; this session read upstream through git only.
