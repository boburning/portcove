# Holding unreviewed releases of a held line (design, November 30, 2026)

> **Status: PROPOSED design, revision 6.** Nothing here is implemented or
> activated, and every choice below is a recommendation until the owner decides
> it ([section 10](#10-for-the-owner-what-changes-in-plain-language)). The
> [catalog contract](../CATALOG.md#acquisition-restrictions), the
> [signed catalog contract](../SIGNED-CATALOG.md#compact-listing-delivery-and-the-minimum-supported-preview),
> the [definition delivery contract](../DEFINITION-DELIVERY.md) and the
> [architecture](../ARCHITECTURE.md) stay the current contracts until each
> slice lands through its own pull request.

- **Owning work:** [#9627](https://github.com/boburning/portcove/issues/9627),
  parent [#1422](https://github.com/boburning/portcove/issues/1422), on the
  typed restriction model of [#8538](https://github.com/boburning/portcove/issues/8538).
- **Revisions.**
  - Revision 1 proposed holding every `test-*` build. That was wrong
    ([section 1](#1-what-the-leads-first-diagnosis-got-wrong)).
  - Revision 2 proposed a line hold behind a new listing format. Review found
    that older readers would lose holds when they fall back to their bundled
    directories, and that projection fails open when an observation is
    missing.
  - Revision 3 recommended a reviewed-only form. Its re-review found:
    - wrong recommendation changes;
    - no way to leave the form;
    - activation conditions missing;
    - a queue that could lose releases;
    - released copy that would be false for this case.
  - Revision 4 repaired those findings and built the form only from
    restriction shapes already live on the listing carrier.
  - Revision 5 repairs its third review:
    - which released clients show which copy;
    - the provider-digest dependency at selection and offer, with a proposed
      Core precision repair;
    - a reviewer contract and a pending hold, so no release leaves the queue;
    - the definition of a package;
    - a consistent slice order.

  - Revision 6 answers the fourth review. Section 3 now compares four options
    side by side, with measured costs on the CPS-2 data for each released
    client generation. The recommendation changes:
    - now: the exact overlay hold, plus generated holds of new test builds and a
      grouped queue (option iv);
    - later, once every client receiving updates carries S1: the reviewed-only
      form (option iii).

    It also makes review contiguity checkable and adds `v2.0.0`. Dispositions
    are in the pull request description.
- **Source:** code read at `main` `48e6291f9` and rechecked at the head of `main`
  on 2026-11-30, which carries #9626 (`d6e6d0be5`) and listing format 23 for
  upstream mod support (#9599). Bundled directories were read at the tags
  `nightly-0.1.0-preview.14` to `.24`. Core paths are relative to
  `crates/portcove-core/src/`.
- **Measurements:** committed catalog data; the live signed compact listing
  targets of policy 123 (delivery revision 109) and policy 128 (revision 113),
  both listing format 21; the frozen legacy target (revision 49); and the
  upstream reads recorded on #9627 and by the independent review; and an
  anonymous tag listing of `tmcleroy/cps2recomp` on 2026-11-30. Method and
  digests are in the [appendix](#appendix-measurement-method). Values these
  inputs cannot settle are UNKNOWN.
- **Out of scope:** which holds exist and why, rights decisions, per-game code,
  and widening any download. Rules and heuristics may only withhold.

## 1. What the lead's first diagnosis got wrong

The issue, the lead's brief and revision 1 said four test builds were "missed"
by the CPS-2 hold and that every `test-*` build should be held. That was wrong.

- **Three of the four were eligible on purpose.** `test-2026-11-18-windows`,
  `test-2026-11-18-windows-2` and `test-2026-11-23-windows` extract as a usable
  fresh copy.
  - [#9403](https://github.com/boburning/portcove/pull/9403) held only the
    builds whose release text says to apply them over an existing copy.
  - Core's `cps2_collection_holds_apply_only_to_the_reviewed_overlay_releases`
    test already asserted at `48e6291f9` that the three are not held.
- **Only one tag was stale.** `test-2026-11-28-windows` was the one reviewed
  overlay missing from the hold, and Portcove recommended it. #9626 added it.
  Live revision 113 carries the 12-tag hold on all 32 listings.
- **Neither the tag, the asset nor the size carries the distinction.**
  - Overlay and fresh builds share the tag shape and the provider prerelease
    flag.
  - Most ship `CPS2Recomp-windows-x64.zip`. The overlays
    `test-2026-11-22-windows-2` and `-3` ship `mvsc-windows-x64-*.zip` of about
    6.9 MB (independent review's upstream read).
  - The motivating overlay (177,646,797 bytes) is larger than the full
    `v1.6.0-beta.7` Windows zip (176,255,998 bytes).
  - A reviewer told them apart by reading each release's text.
- **Corrected sentence for #9627.** Replace "Each has the GitHub prerelease flag
  set and one asset, `CPS2Recomp-windows-x64.zip`" with: "Each has the GitHub
  prerelease flag set and one Windows asset. Most ship
  `CPS2Recomp-windows-x64.zip`; the overlays `test-2026-11-22-windows-2` and
  `-3` ship a single-game `mvsc-windows-x64-*.zip` of about 6.9 MB. The release
  text, not the tag, says whether a build is applied over an existing copy or
  extracted fresh."

These problems remain:

- An exact tag list cannot hold a build published after it.
- A held release can be the recommendation for the 12 CPS-2 listings that have
  a definition.
- The picker does not mark held releases.

## 2. Problem, restated

CPS-2 Recomp's test line mixes 12 overlay builds with 3 usable fresh builds.
Only the release text tells them apart, so Portcove learns a new build's kind
only when a reviewer reads it. Until then, Portcove offers the build and may
recommend it.

The goals:

- nothing unusable is offered in that gap;
- nothing usable is withheld for long;
- no catalog edit is needed per release or per listing beyond the review
  decision itself.

## 3. The options, measured

This section decides nothing; D1 is the owner's. Every figure is from the CPS-2
data and the released code. The options:

| Option                                   | What it is                                                                                                                                                                                                                                         |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **(i) Reviewed-only form now**           | A whole-listing hold, artifact permits for reviewed packages and the exact overlay hold ([4.1](#41-the-reviewed-only-form)), delivered now                                                                                                         |
| **(ii) Status quo plus queue**           | Today's exact overlay hold, plus the grouped queue and a fast review path. A new overlay is offered until a reviewer adds its tag.                                                                                                                 |
| **(iii) Reviewed-only form after S1**    | Option (i), delivered only once every client still receiving listing updates carries S1. S1 makes selection fall back to the newest reviewed release of the channel, so a new release becomes a delay, not an empty offer.                         |
| **(iv) Status quo plus generated holds** | Option (ii), plus exact holds generated at each publication for new releases on a held non-release line ([4.8](#48-option-iv-generated-holds-for-new-builds-of-a-held-test-line)). Reviewers add overlay tags, or record fresh builds as eligible. |

### 3.1 Costs on the CPS-2 data

Rates (from [section 9](#9-measurements)): about 1.8 releases a day, of which
about 1.1 are overlays, about 0.27 usable fresh test builds and about 0.4 full
releases.

| Cost                                              | (i)                                                                                                                                                                                                                                                                                                                    | (ii)                                                                                                                                                                                                             | (iii)                                                                | (iv)                                                                                                                                                                                                                                                                       |
| ------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| How long a new overlay is offered                 | Not offered: held at decision time (digests exist)                                                                                                                                                                                                                                                                     | Review wait, plus merge and publication, plus up to 12 hours of client refresh. Review wait from tag times: daily pass mean 10.4 h, max 15.8 h; twice-daily mean 5.4 h, max 10.6 h ([table](#overlay-exposure)). | As (i), on clients with S1                                           | Observation lag (2.1 h measured for `test-2026-11-28-windows`), plus publication (at most four hours after an observer run, which can itself run late), plus up to 12 hours of refresh. During an observation gap or a burst of more than four releases, the same as (ii). |
| Usable releases held                              | Every new release until reviewed: about 1.8 a day, full releases included                                                                                                                                                                                                                                              | None                                                                                                                                                                                                             | As (i), but recommendation falls back to the newest reviewed release | New fresh test builds until reviewed: about 0.27 a day. Full releases are never held.                                                                                                                                                                                      |
| Empty offers on released clients (Previews 22–24) | Beta: Preview 22 on all 32 rows after almost every publication; Previews 23 and 24 on the 12 rows with a definition, and on the 20 listing-only rows when no permitted Beta release is among the newest 10. Stable: every new stable release (today `v2.0.0`) empties Stable at once on Previews 22–24 until reviewed. | As today: Preview 22 and the 12 rows with a definition, while the newest Beta release is a held overlay (true today for `test-2026-11-28-windows`)                                                               | None of (i)'s, once the old previews no longer receive updates       | As (ii), plus while the newest Beta release is a held fresh build awaiting review                                                                                                                                                                                          |
| Review load                                       | Every release, about 1.8 a day, with deadlines that affect what players see                                                                                                                                                                                                                                            | Every overlay, about 1.1 a day; exposure depends on speed                                                                                                                                                        | As (i), but delay only                                               | Every test build, about 1.4 a day. No safety deadline: generated holds hold them meanwhile.                                                                                                                                                                                |
| Needs                                             | S0, S2                                                                                                                                                                                                                                                                                                                 | S0, S2                                                                                                                                                                                                           | S1 in every updating client, then S0, S2, S3                         | S0, S2 with generated holds, the observer hash change ([4.5](#45-observation-gaps-and-the-observer-interface) item 1)                                                                                                                                                      |

### 3.2 What a player gets from an overlay downloaded as a fresh copy

CPS-2 rows are listing downloads or `user-prepared` definitions: Portcove
downloads the archive, and the player sets it up by the listing's manual steps.

- **The 6.9 MB `mvsc-windows-x64-*.zip` overlays** carry one game's program and
  cannot run alone.
- **The full-size overlays** are meant to be unzipped over a configured copy.
  Whether one starts as a fresh copy is UNKNOWN. Its release text says to apply
  it over an existing copy.
- **What a player does not lose.** The download lands in a new folder, so no
  existing copy, setting or save is touched.

The cost is a download of up to about 170 MB and a setup that fails or behaves
unexpectedly, until the player picks a full release.

### 3.3 Recommendation (for the owner's decision D1)

1. **Now: option (iv), with S1.**
   - It removes the review wait from overlay exposure, leaving hours of
     pipeline lag.
   - It never holds a full release.
   - It holds about two usable fresh builds a week until reviewed.
   - It adds no empty offer that (ii) does not already have.

   It needs the observer hash change. Without it, each review edit drops the
   CPS-2 observations, and the generated holds stop until re-observation.

2. **Later: option (iii)**, if the S2 report shows overlays escaping (iv)
   through gaps or renamed lines. Deliver it only once the minimum supported
   preview carries S1.
3. **Not recommended:**
   - (i) now: its empty offers on today's released clients cost more of the
     owner's goal than the hours of overlay exposure it removes.
   - (ii) alone: it leaves exposure tied to review speed.

### 3.4 Other recommendations

| Question                                | Recommendation                                                                                                     | Decision    | Section                                                                                       |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------ | ----------- | --------------------------------------------------------------------------------------------- |
| Queue                                   | One grouped entry per repository, with ages, a checkable contiguity rule and a pending hold                        | —           | [4.3](#43-typed-outcomes-and-the-grouped-queue)                                               |
| Who drafts review changes and how often | Owner decisions; cadence goes into acceptance                                                                      | D7, D11     | [4.7](#47-review-cadence-and-authorship)                                                      |
| Recommendation                          | A held release is never recommended. S1 falls back to the newest reviewed release of the channel.                  | —           | [7.1](#71-recommendation)                                                                     |
| Picker                                  | Held releases omitted, with one summary line                                                                       | D5          | [7.2](#72-release-picker)                                                                     |
| A later line hold                       | Recommended not now                                                                                                | D4          | [5](#5-the-line-hold-option-not-recommended-now)                                              |
| If (i) or (iii) is chosen               | Reason `package-facts-unresolved` (D8), artifact permits (D10), exit conditions (D9), and the Preview timing (D12) | D8–D10, D12 | [4.1](#41-the-reviewed-only-form), [4.6](#46-where-the-form-applies-and-how-a-line-leaves-it) |

## 4. Withheld until classified

Sections 4.1 to 4.7 specify the reviewed-only form, options (i) and (iii).
The queue, contiguity rule, evidence and observer interface (4.2 to 4.5) also
serve option (iv), which section 4.8 specifies.

### 4.1 The reviewed-only form

For each CPS-2 listing, the restrictions become:

| Restriction                                   | Effect             | Scope                                                                          | Reason                        | Rank          |
| --------------------------------------------- | ------------------ | ------------------------------------------------------------------------------ | ----------------------------- | ------------- |
| `unreviewed-releases`                         | hold, `download`   | whole listing                                                                  | `package-facts-unresolved`    | 1             |
| `upstream-overlay-test-builds`                | hold, `download`   | the reviewed overlay tags                                                      | `no-useful-route` (unchanged) | 4 (releases)  |
| `reviewed-packages`, `reviewed-packages-2`, … | permit, `download` | exact artifacts (version, SHA-256, file name) of every reviewed usable package | —                             | 5 (artifacts) |

Every shape here is already live on the listing carrier:

- 158 listings carry a whole-listing hold, 29 of them with
  `package-facts-unresolved`;
- 5 listings combine a whole-listing hold with artifact download permits, for
  example `linewars-ii-sdl3`;
- 36 listings carry a release-scoped hold (32 CPS-2 and 4 OpenGromada).

No new field, reason or permit scope reaches a released reader. What is new
is combining all three in one listing across a repository's whole history.
S3 tests that combination.

How Core evaluates it (`acquisition_restriction.rs`). Ranks come from
`specificity` (170–182): artifacts 5, releases 4, inputs or components 3,
platforms 2, whole 1.

- **Status view, release deferred.** A possible higher-ranked permit clears
  the offer (`evaluate_carrier` 865), so the listing reports that reviewed
  packages are available.
- **Selection filters nothing.** `selectable` (`release/catalog_download.rs`
  39–48) evaluates with the release known and the artifact unknown. With the
  artifact unknown, every artifact permit is a possible match (`dimension`
  ~778). A possible permit at rank 5 outranks both the whole hold (1) and the
  overlay release hold (4), so `evaluate_carrier` returns clear (~878). Every
  release is therefore selectable, overlays and unseen releases included.
- **What does select correctly** is the `prefers_reviewed_listing_downloads`
  branch (`release/catalog_download.rs` ~53–100):
  - it applies when a whole-listing hold has scoped permits (671–677);
  - it picks the newest release with a package that a permit names by its
    provider digest.

  It needs provider digests. Without them it finds nothing, and the ordinary
  choice, the newest release of the channel, stands.

- **Offer per package** (`withhold_restricted_candidates`,
  `service/catalog_download.rs` 682–721) also depends on digests:
  - `download_artifact_subject` (26–45) makes the artifact known only when the
    provider reports a SHA-256;
  - a package with a digest that no permit names is withheld at offer;
  - a package without a digest stays unknown and is offered, overlays
    included, and is refused only at the final check on its bytes.
- **Final check:** an artifact fixes its release (`artifact()`, 413–417).
  Downloaded bytes are refused unless a permit names them. Nothing unreviewed
  is downloaded in any case.

**The digest dependency.** The review measured all 36 releases and 184 assets
of `tmcleroy/cps2recomp` with provider digests, so for CPS-2 the stated
outcome holds on every released client. For a provider or asset without
digests:

- with artifact permits, an unreviewed package is **offered** and recommended
  until the final check refuses it. Nothing unusable is installed, but the
  offer misleads.
- Release permits avoid that: the release is always known, so an unseen
  release falls to the whole hold at selection and offer. Their cost is D10's:
  they admit a re-uploaded package or a re-created tag.
- **Recommended Core precision repair (S1).** When the release is known, an
  artifact permit none of whose artifacts names that release cannot match, so
  it counts as no match, not a possible one. Selection and offer then hold
  overlays and unseen releases whether or not digests exist. Only an unpermitted
  extra package inside a permitted release still waits for the final check.
  Released clients keep the current behaviour, which is correct for CPS-2
  because its digests exist.

**Reason (D8).** Released clients show a reason line chosen by the reason code
(`apps/desktop/src/locales/en/installation.json` 112–124):

- `upstream-transition-unreviewed` reads "The project changed how it publishes
  packages, and Portcove hasn't reviewed the change." That is false for CPS-2.
- `package-facts-unresolved` reads "Portcove hasn't confirmed the right package
  and its terms yet." That is true except for "and its terms". This design
  recommends it and states the mismatch as an owner-visible cost.

A new reason code would need a format change.

**Permit granularity (D10).** Artifact permits name exact bytes, so a package
re-uploaded to a reviewed tag, or a release re-created under the same tag, is
not admitted. Release-scoped permits would admit both. Their cost: one entry
per platform package, about four per full release. The split path in
[6.2](#62-the-64-value-cap) absorbs that. The reviewer's tooling fills
versions and digests from the observation; nothing is typed by hand.

### 4.2 One line definition

- **Package.** An asset that `assess_package_name`
  (`service/package_selection.rs` 98) rates suitable for a supported desktop
  platform. Checksums (`SHA256SUMS.txt`), update notes (`update-*.txt`) and
  other non-package files need no decision, so a full release can be fully
  decided.
- **Withholding** is Core's evaluation of exact decisions alone. No heuristic
  takes part.
- **The queue** lists the same set: every observed release of the repository
  with a package no exact decision names. A renamed line, such as `test2-…` or
  `preview-…`, is held and queued like any other.
- **Shape** only groups releases inside an entry. The rule: split the tag at
  `-`, `_`, `.`, `+` and `/`; replace digit runs with `#`; drop a trailing
  counter. A shape the repository has not shown before is labelled
  `new-shape`.
- **Authorship:** a reviewed catalog change, drafted as decided under D11.
  Nothing generates a permit or hold automatically.

### 4.3 Typed outcomes and the grouped queue

A new script, `scripts/release-line-review.mts`, reads:

- the committed catalog source;
- an observer report in the shape `observerListingObservations` reads;
- where present, `listing_release_text` and the facts job's package facts.

It returns one entry per repository that has a reviewed-only listing:

```json
{
  "outcome": "unreviewed-releases",
  "repository": "tmcleroy/cps2recomp",
  "listings": ["final-fight-cps2-recomp", "…32 ids"],
  "hold_ids": ["unreviewed-releases"],
  "tracking_issues": [7385],
  "window": "covered",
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
  "eligible_wait_hours_p50": 18,
  "exit_signals": []
}
```

| Outcome               | Meaning                                                                                                   |
| --------------------- | --------------------------------------------------------------------------------------------------------- |
| `current`             | Every observed package is named by an exact decision, and the window is `covered`                         |
| `unreviewed-releases` | Some packages are not named; they are held and listed                                                     |
| `unknown`             | The observation is absent or incomplete, a publication time is missing, or the window is `open`           |
| `exit-candidate`      | An exit condition of [4.6](#46-where-the-form-applies-and-how-a-line-leaves-it) is met; the owner decides |

**Contiguity, checkably.** A covered window alone proves nothing. If a
burst of releases A to F arrives between observer passes, the observer sees only
C to F. A decision drafted "from the observation" would then decide C to F, and
A and B would be held but never queued. So:

- **Anchor.** A release decided in an earlier catalog revision, or the hold's
  start if none is decided yet.
- **Contract.** A decision change may decide releases only when its evidence
  reaches back to the anchor: the observation used, or a full upstream read
  attached to the change.
  - Every release between the anchor and the newest release it decides is
    either decided by the change, or named in an exact release hold,
    `pending-review` (reason `package-facts-unresolved`).
  - `pending-review` is the persisted queue state. It lives in the catalog, so
    there is no second store.
- **S0 checks the contract** on each catalog change. It compares the change
  with the prior revision's decisions and with the evidence the change cites.
  It refuses a change whose evidence does not reach the anchor, or that leaves
  a release in that range undecided outside `pending-review`.
- **Window rule.** `window` is `covered` when the observed range includes the
  anchor. Otherwise it is `open`, and the entry is `unknown`: still listed, and
  the reviewer reads upstream back to the anchor.
- **The queue always reports** every tag in `pending-review`, observed or not.

**Why no release leaves the queue.** Take any release R published after the
hold started that no permit or hold names.

- If R is newer than the anchor and inside the observed range, it is listed.
- If R is newer than the anchor and outside the observed range, the range
  does not reach the anchor. The window is then `open`, and the entry says
  releases may be missing until a full read lists them.
- R cannot be older than the anchor. The change that decided the anchor had
  to decide or pend every release before it, back to the previous anchor.

By induction from the hold's start, every unnamed release is listed, pending
or covered by an `open` window. Under options (i) and (iii) Core holds R
throughout. Under option (iv), R is held only if it was observed, which is why
(iv) depends on the observer interface.

**Ages.**

- "Newest" and every age use `published_at`, never array order.
- `age_hours` counts from the later of `published_at` and the time the listing
  first carried the whole hold.
- `eligible_wait_hours_p50` is the median wait of releases later permitted. It
  is the over-withholding measure.

### 4.4 Classification evidence

Rules produce evidence for the reviewer and change no decision (D3).

| Evidence                                                                      | Source                                                                                              | Found on the 15 CPS-2 test builds                                                                                                                                                                                                                                                                                                                            |
| ----------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Judged release text: the first body line with content                         | The observer keeps it for the newest four releases (`releaseTextFact`, `upstream-observer.mts` 690) | All 15 state their delivery there. Overlays say "unpack/unzip it over your copy" or "in place of the old `mvsc.exe`". Fresh builds say "…into a folder of its own, or over your copy" or "over your copy, or into a new folder". A phrase list misses most overlays; a broad "over your copy" rule also holds the fresh builds. (Independent review's read.) |
| Package shape: archive member lists through Core's `inspect-listing-artifact` | Facts job, which today reads only the latest stable release                                         | Not measured. The motivating overlay is larger than the full beta's zip, so a "package complete" rule would probably nominate it as usable.                                                                                                                                                                                                                  |
| Reading the release                                                           | Reviewer                                                                                            | Decides all 15                                                                                                                                                                                                                                                                                                                                               |

S0 reports each rule's agreement per direction, overlay and fresh, on the 15.

### 4.5 Observation gaps and the observer interface

At revision 113, none of the 32 CPS-2 rows carries an `upstream_observation`.
At revision 109, 31 did. The listing declaration hash
(`scripts/listing-observation-declaration.mts`) removes several keys
(`upstream_observation`, `listed_at`, `funding_urls`, `implementation`,
`mod_portals`, `official_setup_id`). It keeps `restrictions` and
`download_block_reason`. So every review decision, which edits restrictions on
all 32 rows, drops their observations until each is observed again.

Interface proposed to the observer lead, who owns that file:

1. Remove `restrictions` and `download_block_reason` from
   `listingDeclarationHash`, as `funding_urls` already is. They do not change
   what the observer collects. The change invalidates retained observations
   once, only for the about 190 listings that carry restrictions.
2. For a repository with a reviewed-only or generated-hold listing, extend the
   release window past four until it includes the anchor (a release decided in
   an earlier catalog revision).
   Provider pagination bounds it, and the extra reads are counted in the
   observer's existing request accounting.

Under options (i) and (iii), neither is needed for safety; both shorten
`unknown` periods. Under option (iv), item 1 is needed. Without it, each review
edit removes the observation that generated holds are computed from. Until item 1
lands, S2's acceptance measures re-observation latency after a review decision.

### 4.6 Where the form applies, and how a line leaves it

| Listings                                                          | Recommendation (D2)                                                      |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------ |
| 32 CPS-2 Recomp                                                   | Use the form                                                             |
| 4 OpenGromada                                                     | No change; each has a whole-listing hold already                         |
| Super Metroid (managed; artifact holds on two defective versions) | No. Its newest observed release, `v0.4.16`, is unheld and stays offered. |
| 91 mixed-line listings with no hold                               | No, until a reviewer finds an unusable build there (D6)                  |

The cost while a line is in the form: every new release waits for review,
full betas included. That is about 1.8 releases a day at the observed rate
([section 9](#9-measurements)).

**Exit (D9).** The whole hold carries `reconsider_when: ["upstream-route-change",
"owner-review"]`. The queue report raises `exit-candidate` when any of these
holds:

1. **Upstream separates the kinds.** Overlays move to their own tag prefix or
   asset name. Then a line or exact rule can express the property, and new full
   releases need no review (D4).
2. **Upstream stops publishing overlays.** No overlay has appeared during the
   owner's chosen quiet period, while every release since the newest overlay
   was reviewed usable.
3. **The owner chooses the line option** under D4.

Leaving is one reviewed data change. It removes the whole hold and the
permits, and keeps the exact overlay hold. The report keeps signalling until
the owner decides. Nothing leaves automatically.

### 4.7 Review cadence and authorship

- **Where entries surface:** in each catalog publication receipt, which already
  carries package-change prompts for held listings. A publication follows each
  CI-green push to `main`. Scheduled workflows here arrive 7–10 hours late or
  not at all, so nothing relies on a schedule. Safety never depends on review
  speed.
- **Workload (D7):** about 1.8 CPS-2 releases a day, plus window reads when an
  entry is `unknown`. At a weekly cadence the window is mostly `open`, because
  about 13 releases arrive between passes and the observer sees four. A pass "within a few hours of each receipt" means
  checking receipts several times a day, because publications follow every
  green push. A daily pass means one check a day. The usable-release wait is
  the review, plus CI and publication, plus the client's 12-hour refresh.
- **Authorship (D11):** whether an agent session may draft the review change.
  - The owner rule excludes an AI service from the pipeline. This design reads
    that as nothing an automated workflow runs on its own. The owner confirms
    or corrects that reading under D11.
  - An agent session that drafts a data pull request is development work under
    the normal review: an independent non-writing reviewer, required CI, and
    the guarded merge with its existing authority.
  - The pipeline never invokes it, and its draft decides nothing until merged.
  - The recommendation is to allow it. It is the largest lever on friction:
    without it, every CPS-2 release costs the owner a manual edit.

### 4.8 Option (iv): generated holds for new builds of a held test line

- **Which listings.** A listing whose exact hold names a release on a
  non-release line: a shape with a line word, such as CPS-2's
  `test.#.#.#.windows`.
- **What is generated.** At each publication, the publisher adds one exact
  release hold, `unreviewed-<hold-id>`, to the delivered listing. It names every
  observed release with that shape that:
  - was published after the anchor;
  - no exact hold names;
  - is not in the hold's authoring-only `reviewed_eligible` list (stripped by
    the generator, read by S0 and the publisher).

  Its reason is `package-facts-unresolved`. Its explanation reads "Portcove
  checks each new CPS-2 Recomp test build before offering it."

- **Binding.** The hold is added after the observation is bound to the
  declaration, so it does not invalidate the observation it was computed from.
- **The heuristic only withholds.** A release outside the shape (full betas,
  `v2.0.0`, a renamed line) is not held. A renamed line is listed by S0 as
  `new-shape`.
- **On released clients** it is an exact release hold (rank 4), which every
  format-15 reader evaluates.
  - Previews 23 and 24 skip it in selection for listing-only rows.
  - Preview 22, and the rows with a definition, can recommend it with an empty
    Beta offer, as they do for held overlays today.
- **It fails open** where the observation is absent, or a burst exceeds the
  observed window. A build is then offered as under (ii). The queue reports
  the open window.
- **Review.** A reviewer adds an overlay to the exact hold, or a fresh build to
  `reviewed_eligible`. Either change removes the tag from the next generated
  hold.

## 5. The line hold option (not recommended now)

A line hold would let new full releases flow without review and hold only new
test builds. This design recommends not pursuing it now (D4).

- **It needs a new listing format.** Released readers refuse unknown scope
  keys. Format 23 is already taken by upstream mod support (#9599), so it would
  be the next free number.
- **Older readers would lose holds on bundled fallback.** A reader that refuses
  a format keeps its last accepted directory until its provenance expires, and
  then uses its bundled directory. Bundled CPS-2 state:

  | Preview | Bundled CPS-2 hold                         |
  | ------- | ------------------------------------------ |
  | 14–22   | none                                       |
  | 23, 24  | 11 tags, without `test-2026-11-28-windows` |

- **Publication-time projection for older readers fails open on gaps**
  ([4.5](#45-observation-gaps-and-the-observer-interface)).
- **Conditions if chosen.** Gaps project the reviewed-only form, never "observed
  tags only". The raise also waits until the minimum supported preview's
  bundled directory carries an equivalent hold, or the owner accepts the
  bundled fallback in writing.
- **Kept for that option:**
  - a hold-only `release_patterns` dimension: anchored, case-sensitive `*`
    globs, 1–255 bytes, two-pointer matching, no regular expressions;
  - patterns ranked between releases and inputs, so artifacts 6, releases 5,
    patterns 4, inputs or components 3, platforms 2, whole 1. That renumbers
    today's artifacts 5 and releases 4.

| Option for naming a class                                                         | On the CPS-2 data                                                     | Status                                                                         |
| --------------------------------------------------------------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| Tag line `test-*` as a property hold                                              | Holds 12 overlays and 3 usable builds                                 | Fails on CPS-2                                                                 |
| Core `is_prerelease`                                                              | Holds every test build and every `v1.6.0-beta.*`                      | Fails on CPS-2                                                                 |
| Provider flag alone                                                               | Holds the test builds plus three full releases                        | Fails on CPS-2                                                                 |
| Reviewed-only form                                                                | Holds overlays and every unseen release; offers reviewed packages     | Options (i) and (iii); (iii) recommended later (D1)                            |
| Line hold plus exact decisions                                                    | Only new test builds wait                                             | Recommended not now (D4)                                                       |
| Generated exact holds of new test-shape releases on top of the exact overlay hold | Holds observed new test builds within hours; full releases unaffected | Option (iv), recommended now (D1). It fails open on gaps, like the status quo. |

## 6. Compatibility with released clients

### 6.1 What each generation does

| Generation              | Listing it reads                             | Today (revision 113)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | With the reviewed-only form (S3)                                                                                                                                                                                                                                                                   |
| ----------------------- | -------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Preview 13 and earlier  | Frozen legacy target, format 11, revision 49 | 12 CPS-2 rows, none held                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | Unchanged                                                                                                                                                                                                                                                                                          |
| Previews 14–21          | Compact; each refuses the live format 21     | Last accepted directory, then the bundled one, which has no CPS-2 hold                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | Unchanged. Already exposed; only an update helps.                                                                                                                                                                                                                                                  |
| Preview 22 (maximum 21) | Live target                                  | 12-tag hold. No download-hold notice: its strings and `DownloadHoldNotice.tsx` arrived with #9524, in Preview 24 only. A withheld package appears only in Core's coverage status line, "Some upstream files are unavailable through Portcove. <file>: <authored explanation> … Open upstream setup for those files." (`service/catalog_download.rs` 118 and 990, `CatalogDownload.tsx` 379–383 at the tag). Its `GithubCatalogDownloadScope` has no listing rules at all, so all 32 rows recommend the newest Beta release as-is. Today that is the held overlay `test-2026-11-28-windows`, with an empty offer. | Under (i): an empty Beta offer on all 32 rows whenever the newest Beta release is unreviewed, which is after almost every publication. Stable empties at each new stable release. Under (iv): as today, plus while a fresh build awaits review.                                                    |
| Preview 23 (maximum 21) | Live target                                  | As Preview 22 for notice and status line (`catalog_download.rs` 119 and 1000 at the tag). Listing rules reach selection for the 20 listing-only rows only.                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Under (i): the 12 rows with a definition as Preview 22. On the 20 listing-only rows, Beta empties when no permitted Beta release is among the newest 10. Stable empties at once on each new stable release ([7.1](#71-recommendation)). Under (iv): exact holds are skipped for listing-only rows. |
| Preview 24 (maximum 22) | Live target                                  | 12-tag hold with the download-hold notice                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | As Preview 23. Its notice under (i): "Portcove can download only reviewed packages for this game." with the reason line per D8.                                                                                                                                                                    |
| Previews with S1        | Live target                                  | n/a                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Recommend the newest reviewed release                                                                                                                                                                                                                                                              |

- **No generation becomes less restricted.** The form only adds holds:
  - at format 14 or lower, the legacy string is a whole-listing hold;
  - at format 15 and later, every unpermitted package is held.
- **Format activations this design does not cause.** Activating listing format
  22 (project popularity) or 23 (upstream mod support) moves readers below
  that format onto their last accepted directory, and then their bundled one.
  Format 22 affects Previews 22–23; format 23 also affects Preview 24.
  - The bundles of 23 and 24 carry the 11-tag hold. Preview 22's carries none.
  - So S3 should land before the Preview after the one that ships S1 is cut
    (D12). That Preview's bundle then carries the reviewed-only form, and it
    becomes the floor its players fall back to.

### 6.2 The 64-value cap

`MAX_SCOPE_VALUES` (64 per scope list) is class 4 in the register, and class 1
for released readers, which refuse a carrier above it.

- **Overlay hold.** A release leaves the queue only when a decision names it,
  so each new overlay joins this list. At about 1.1 a day (12 in 11 days), it
  reaches 64 in about seven weeks.
- **Artifact permits.** About four platform packages per full release, plus one
  per fresh test build: about 16 a week. Each permit list fills in about four
  weeks.
- **Split path.** A further restriction with the same effect, reason and
  explanation (`-2`, `-3`, …). It is valid on every reader. The 64-restriction
  carrier limit allows about 60 lists, which lasts years at these rates.

The cap therefore never decides whether a release is held, and its
classification stands.

### 6.3 The managed carrier

Not used. `PortDefinition` accepts unknown fields, so a new definition field
would fail open. The four managed whole holds
(`djultra64-blocksphere`, `f-zero-snes-recomp`, `open-nectar-pikmin`,
`star-fox-enhanced`) differ from this form: their permits are artifact-scoped
but name only `activate`.

## 7. Recommendation and picker

### 7.1 Recommendation

- Set `GithubCatalogDownloadScope.listing_rules` for every listing with
  restrictions. Remove the `listing_only &&` guard
  (`service/catalog_download.rs` 954), and pass the combined
  `EffectiveRestrictions` of both carriers.
- In `select`, a release is selectable only if:
  - the restrictions do not hold it with the release known;
  - at least one platform-suitable package is not held, judged by its provider
    digest where one is reported.

  A package without a digest stays selectable, and the final check applies.

  In the reviewed-only form the first condition filters nothing on its own,
  because a possible artifact permit clears every release at that step
  ([4.1](#41-the-reviewed-only-form)). S1 relies on the second condition and on
  the Core precision repair. With the repair, a release none of whose permits
  names it is held at selection, so the browse window counts it as held.

- **S1 also makes selection fall back to the newest reviewed release of the
  channel.**
  - If the browse window yields no selectable release of the channel, Core
    reads further pages, or the existing full discovery (~360–376).
  - It then selects the newest release of that channel with a permitted
    package.
  - For Beta it falls back to Stable only when no permitted prerelease exists.
  - A new unreviewed release then delays the newest version without emptying
    the offer. This makes option (iii) a delay rather than an outage.

- **Without S1, on Previews 23 and 24, under options (i) and (iii):**
  - **Beta.** The default window is one page of 10 releases. If no _permitted_
    Beta release is among them, selection still returns the newest Beta
    release, an unpermitted one, so the fallback never runs. The 20
    listing-only rows then show an empty Beta offer until a review lands.
    - Reviewed overlays and stable releases fill slots without helping.
    - On observed data a daily cadence avoids this: the longest run of
      overlays was 5.
    - Ten consecutive unpermitted releases would trigger it at any cadence.
  - **Stable.** `select_channel_candidate` (`release.rs` ~2854–2881 at
    `preview.24`) takes the newest non-beta release. `selectable` clears it,
    and `prefers_reviewed_listing_downloads` finds no permitted stable release
    in the page: `v1.5.0` is 22 positions back. So every new stable release
    empties the Stable offer on the 20 listing-only rows at once, until it is
    reviewed. `v2.0.0` (2026-11-30) would already do so.
  - **Preview 22** has no listing rules in selection, so all 32 rows recommend
    the newest release of the channel as-is.

**Every recommendation S1 changes.** `require_download_available`
(`service/catalog_download.rs` 723–736, early return at 907) refuses a listing
whose download hold cannot be cancelled by any permit, before any selection.

| Listings                                                                                                                   | Today                                                        | After S1                                                                                                                                                                                 |
| -------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 20 CPS-2 listing-only                                                                                                      | Skip exactly held tags                                       | Unchanged until S3, then the newest reviewed release                                                                                                                                     |
| 12 CPS-2 with a definition                                                                                                 | Newest release, held or not; a held one gives an empty offer | Newest unheld release now; the newest reviewed release after S3                                                                                                                          |
| `linewars-ii-sdl3` (definition, whole hold, artifact permits for v1.0.0, provider digests observed)                        | Newest release with an empty offer (independent review)      | Recommends `v1.0.0`: a visible improvement                                                                                                                                               |
| `grand-theft-auto-san-andreas-unity` (definition, whole hold, artifact permits for v4.0, **no** provider digests observed) | Newest release with an empty offer (independent review)      | `v4.0`, the newest release, through ordinary selection. Without digests, its permitted packages are checked on the bytes. Whether the offer becomes non-empty is UNKNOWN; S1 asserts it. |
| `commander-keen-4-omnispeak`, `naev`, `teeworlds`, and the 4 managed whole holds                                           | Refused before selection                                     | Unchanged                                                                                                                                                                                |
| Super Metroid                                                                                                              | `v0.4.16`, unheld                                            | Unchanged                                                                                                                                                                                |

### 7.2 Release picker

`CatalogDownloadRelease` (`service/package_selection.rs` 67–72) gains
`hold: Option<DownloadHoldSummary>`. It is additive and omitted when `None`.
Transport types are regenerated, CLI JSON gains an optional field, and no
signed format changes.

- **Window.** The default window reads one page of 10 releases
  (`release/catalog_download.rs` 350–355). When nothing in it is selectable,
  Core already falls back to full managed discovery (`self.releases()`,
  ~376). S1 changes the count, not the reads:
  - `RELEASE_LIMIT` counts selectable releases;
  - held releases inside the read range come back with `hold` set, and the
    options carry `held_release_count`;
  - the read budget stays the existing one: pages up to `MAX_RELEASE_WINDOW`
    (register PV-08, class 4), plus the existing discovery fallback.
- **Presentation (D5).** Desktop omits held releases and shows one summary
  line. A held saved or explicit selection is shown selected, with its own
  line. Desktop decides nothing.

### 7.3 Player copy

Released clients keep their copy (D8). Clients with S1 get new lines, to be
reviewed under [Content design](../CONTENT-DESIGN.md):

| Where                              | Lead                                                                    | Next                                     |
| ---------------------------------- | ----------------------------------------------------------------------- | ---------------------------------------- |
| Listing notice, reviewed-only form | "Portcove hasn't checked some versions of this game yet."               | "Versions it has checked are available." |
| Picker summary                     | "Some versions aren't listed because Portcove can't download them yet." | **Technical details** gives the reasons  |
| Held selection, not yet reviewed   | "Portcove hasn't checked this version yet."                             | "Choose another version."                |
| Held selection, other holds        | "Portcove can't download this version."                                 | "Choose another version."                |

The authored explanation names no build kind: "Portcove checks each new CPS-2
Recomp release before offering it. Some releases must be applied over an
existing copy."

## 8. Limits

| Limit                             | Class                          | Continuation or typed outcome                     | Disposition                                                                         |
| --------------------------------- | ------------------------------ | ------------------------------------------------- | ----------------------------------------------------------------------------------- |
| `MAX_SCOPE_VALUES` (64)           | Register 4; released readers 1 | Split restrictions ([6.2](#62-the-64-value-cap))  | Unchanged. It never decides whether a release is held.                              |
| `MAX_RESTRICTIONS` (64)           | Register 4; released readers 1 | Bounds the split path at about 60 lists           | Unchanged; its row stays with #1422                                                 |
| `RELEASE_LIMIT` (10)              | 3                              | "Show older"                                      | Counts selectable releases                                                          |
| `MAX_RELEASE_WINDOW` (1,000)      | 4 (PV-08)                      | Existing discovery fallback                       | Not changed                                                                         |
| Observed releases per listing (4) | 4 (DM-01)                      | `window: open` → `unknown`, still held and listed | Observer interface item 2 in [4.5](#45-observation-gaps-and-the-observer-interface) |

## 9. Measurements

Method and inputs are in the [appendix](#appendix-measurement-method).

**Release-scoped holds.**

- 32 CPS-2 listings would use the form: 20 listing-only and 12 with a
  `user-prepared` definition, all on the Beta channel.
- 4 OpenGromada listings and Super Metroid's managed artifact hold are
  unchanged.

**Releases that must stay offered at S3 activation, if (i) or (iii) is
chosen.** The upstream list now has 37 releases. `v2.0.0` was published at
2026-11-30T06:08:22Z, is not a prerelease, and has 10 assets, all with digests
(independent review). All 25 that are not reviewed overlays must stay offered:

- the 22 that are not test builds, including `v2.0.0`, now the newest Stable
  choice, and `v1.5.0`;
- the 3 fresh test builds.

At about four desktop archives per full release, the initial permits need
about 74 desktop archives, or about 85 with the Android package, so two
permit lists. Exact counts come from the observation at activation.

**Review load.**

- Full-release `published_at` (independent review):

  | Release         | Published         |
  | --------------- | ----------------- |
  | `v1.6.0-beta.2` | 2026-11-17T00:52Z |
  | `v1.6.0-beta.4` | 2026-11-21T03:35Z |
  | `v1.6.0-beta.5` | 2026-11-21T20:30Z |
  | `v1.6.0-beta.6` | 2026-11-25T11:37Z |
  | `v1.6.0-beta.7` | 2026-11-28T05:23Z |
  | `v2.0.0`        | 2026-11-30T06:08Z |

- `v1.6.0-beta.1`, a prerelease, dates from 2026-11-15. Tag `v1.6.0-beta.3`
  has no release.
- That is about 3 full releases a week. With 15 test builds in about 11 days,
  about 1.8 releases a day arrive: about 1.1 overlays, about 0.27 fresh builds
  and about 0.4 full releases.

**Overlay exposure.** <a id="overlay-exposure"></a>Hours from each overlay's
tag time to the next review pass. Tag times are commit times from an anonymous
tag fetch, a lower bound on publication. The daily pass is at 08:00Z; the
twice-daily passes are at 08:00Z and 20:00Z.

| Overlay                     | Tag time          | Daily pass | Twice daily |
| --------------------------- | ----------------- | ---------- | ----------- |
| `test-2026-11-19-windows`   | 2026-11-19T16:09Z | 15.8       | 3.9         |
| `test-2026-11-19-windows-2` | 2026-11-19T19:16Z | 12.7       | 0.7         |
| `test-2026-11-19-windows-3` | 2026-11-19T22:07Z | 9.9        | 9.9         |
| `test-2026-11-22-windows`   | 2026-11-22T05:58Z | 2.0        | 2.0         |
| `test-2026-11-22-windows-2` | 2026-11-22T21:23Z | 10.6       | 10.6        |
| `test-2026-11-22-windows-3` | 2026-11-22T21:47Z | 10.2       | 10.2        |
| `test-2026-11-26-windows`   | 2026-11-26T23:43Z | 8.3        | 8.3         |
| `test-2026-11-26-windows-2` | 2026-11-27T02:57Z | 5.0        | 5.0         |
| `test-2026-11-27-windows`   | 2026-11-27T17:25Z | 14.6       | 2.6         |
| `test-2026-11-27-windows-2` | 2026-11-27T17:47Z | 14.2       | 2.2         |
| `test-2026-11-27-windows-3` | 2026-11-27T19:02Z | 13.0       | 1.0         |
| `test-2026-11-28-windows`   | 2026-11-29T00:09Z | 7.8        | 7.8         |

- The means are 10.4 hours daily and 5.4 hours twice daily; the maxima are 15.8
  and 10.6 hours.
- Under option (ii), add merge and publication, which is UNKNOWN: #9626 merged
  at 20:21Z, and the first signed directory containing it was revision 113, at
  an unrecorded time. Then add up to 12 hours of client refresh.
- Under option (iv), the review wait is replaced by observation lag: 2.1 hours
  measured for `test-2026-11-28-windows`.

**Observation gap.** 0 of 32 CPS-2 rows observed at revision 113, against 31
of 32 at revision 109. The cause is in
[4.5](#45-observation-gaps-and-the-observer-interface). Re-observation latency
is UNKNOWN.

**Mixed lines elsewhere** (newest four releases by `published_at`, 2,878
complete observations at revision 109; lower bounds):

| Measure                                                                          | Including CPS-2                              | Excluding CPS-2                              |
| -------------------------------------------------------------------------------- | -------------------------------------------- | -------------------------------------------- |
| Unheld observed releases whose tag has a line word                               | 267 releases, 170 listings, 129 repositories | 236 releases, 139 listings, 128 repositories |
| Listings with both an unheld line-word release and a plain release               | 122 listings, 84 repositories                | 91 listings, 83 repositories                 |
| … where the newest by `published_at` is the line-word release                    | 75                                           | 44                                           |
| … the same by array order (for comparison)                                       | 62                                           | 31                                           |
| Observed-window recommendation is an unheld line-word release: Stable or default | 23 (21 repositories)                         | 23                                           |
| … Beta                                                                           | 36 (5 repositories)                          | 5                                            |

None of the 91 has a held release. A listing whose normal channel is nightly
would wait for review on every nightly under this form, which is why D6
recommends review before adoption.

## 10. For the owner: what changes in plain language

**The choice (D1).** Section 3 compares four options on the CPS-2 data. In
short:

- **Holding only releases someone has checked** (option i) keeps every overlay
  away from players. On today's released apps, though, each new CPS-2 release
  leaves the affected channel with an **empty download offer** until someone
  reviews it. That is about 1.8 releases a day, including full releases such as
  `v2.0.0`, which empties the Stable offer the moment it appears.
- **Keeping today's exact hold and adding generated holds for new test builds**
  (option iv, recommended now) keeps new test builds away from players within
  hours of their publication, without a person. It never holds a full release.
  Usable fresh test builds, about two a week, wait for a check.
- **Holding only checked releases later** (option iii), once every app still
  receiving updates falls back to the newest checked release, turns that empty
  offer into a short delay. That is the recommended later step, if needed.

**What a player meets when an overlay slips through.** A download of up to
about 170 MB that does not set up as a fresh copy. The player's existing copy
and saves are untouched, because the download lands in a new folder.

**What Portcove recommends** (S1, in new application versions):

- Never a release it would refuse to download. When the newest release is
  held, it recommends the newest checked one.
- The 12 CPS-2 games with a definition get a downloadable recommendation
  instead of an empty offer.
- Linewars II recommends its reviewed `v1.0.0`.
- GTA San Andreas Unity keeps `v4.0`; S1 tests whether its packages become
  downloadable.
- Seven listings whose downloads are refused outright are unaffected.

**What Portcove shows.**

- The version list shows only versions Portcove can download, plus one line
  saying others aren't listed yet.
- Preview 24 shows a hold notice.
- Previews 22 and 23 show only a status line: "Some upstream files are
  unavailable through Portcove." followed by the file and its explanation.

**Maintainer work.**

- Under option (iv), about 1.4 test builds a day to check. There is no safety
  deadline, because the generated holds hold them meanwhile.
- Under option (i), about 1.8 releases a day, with player-visible deadlines.
- One change covers all 32 games. Whether an agent session may draft it is
  D11.

**Residual risks under the recommendation (iv).**

- During an observation gap or a burst of more than four releases, a new
  overlay is offered as today until reviewed. The queue shows the gap.
- Without the observer hash change, every review edit opens such a gap.
- A renamed test line is not held, only queued as `new-shape`.
- Preview 22, and the 12 rows with a definition on Previews 23 and 24, show an
  empty Beta offer while the newest release is held, as they do today.
- Previews 13 and earlier, and Previews 14–21 on bundled data, still offer
  CPS-2 overlays. Only an application update helps.
- Future activations of formats 22 and 23 send Previews 22–24 to their bundled
  directories. The next Preview's bundle should carry the current holds.

### Decisions that are the owner's

The issue's acceptance criteria 1, 2, 3 and 5 and its required tests need
replacing ([section 13](#13-proposed-acceptance-and-test-wording-for-9627)).

#### D1. How new CPS-2 releases are handled

The four options and their measured costs are in
[section 3](#3-the-options-measured).

| Option                                                     | Overlay offered for                                  | Usable releases held                | Empty offers on released apps                         | Review load                         |
| ---------------------------------------------------------- | ---------------------------------------------------- | ----------------------------------- | ----------------------------------------------------- | ----------------------------------- |
| (i) Reviewed-only now                                      | Never                                                | Every release, about 1.8 a day      | Many: every new release on its channel until reviewed | About 1.8 a day, deadline-driven    |
| (ii) Status quo plus queue                                 | Review wait plus pipeline: hours to a day and a half | None                                | As today                                              | About 1.1 a day, speed-sensitive    |
| (iii) Reviewed-only after S1 is in every updating app      | Never                                                | As (i), but as a delay              | None added                                            | As (i), delay only                  |
| **(iv) Status quo plus generated holds (recommended now)** | Pipeline lag only, hours; as (ii) during gaps        | Fresh test builds, about 0.27 a day | As today, plus while a fresh build waits              | About 1.4 a day, no safety deadline |

The issue's acceptance criteria 1, 2, 3 and 5 and its required tests need
replacing ([section 13](#13-proposed-acceptance-and-test-wording-for-9627)).

#### D2. Where the chosen form applies

| Option                                                                                         | Cost                                                    |
| ---------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| **Only listings with a reviewed held release on a line the tag cannot classify (recommended)** | A first unusable build elsewhere is offered until found |
| Every listing with a release-scoped hold                                                       | Adds review to listings that do not need it             |

#### D3. What rules may do

| Option                                           | Effect                                 | Cost                                                                                                          |
| ------------------------------------------------ | -------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| **Evidence only (recommended)**                  | Rules sort and annotate the queue      | The reviewer reads each release                                                                               |
| A rule may record an overlay hold without review | Overlays leave the queue automatically | Small, because unreviewed packages are already held. A rule error keeps a usable build held until noticed.    |
| A rule may permit                                | Usable builds flow without review      | A heuristic grants a download. The CPS-2 text shows the same words in both kinds. Not offered by this design. |

#### D4. Whether to pursue the line hold later

**Not now (recommended).** If chosen later, it needs a new listing format and
the conditions in [section 5](#5-the-line-hold-option-not-recommended-now).

#### D5. Picker

**Omit held releases with one summary line (recommended)**, rather than show
unavailable rows.

#### D6. Mixed lines without any hold

**Report for review first (recommended).** Automatic adoption would make every
nightly of a nightly-only listing wait.

#### D7. Review cadence

| Option                  | Workload         | Under (iv), recommended                                      | Under (ii)                                                       | Under (i) on Previews 22–24                                                                                                       |
| ----------------------- | ---------------- | ------------------------------------------------------------ | ---------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| Twice daily             | Two checks a day | Fresh builds wait up to about 12 hours, plus publication     | Overlays offered for a mean of 5.4 h (max 10.6 h), plus pipeline | Each new stable release empties Stable until reviewed, at any cadence. Beta empties on Preview 22 after almost every publication. |
| **Daily (recommended)** | One check a day  | Fresh builds wait up to about a day, plus publication        | Mean 10.4 h (max 15.8 h), plus pipeline                          | As above. On observed data, listing-only Beta stays filled on Previews 23 and 24.                                                 |
| Weekly                  | One check a week | Fresh builds wait up to a week. The window is mostly `open`. | Overlays offered for days                                        | As above, plus listing-only Beta empties on Previews 23 and 24 once ten unpermitted releases accumulate                           |

#### D8. Reason code on released clients

| Option                                       | Released reason line                                                                      | Cost                       |
| -------------------------------------------- | ----------------------------------------------------------------------------------------- | -------------------------- |
| **`package-facts-unresolved` (recommended)** | "Portcove hasn't confirmed the right package and its terms yet."                          | "and its terms" overstates |
| `upstream-transition-unreviewed`             | "The project changed how it publishes packages, and Portcove hasn't reviewed the change." | False for CPS-2            |

#### D9. Exit quiet period

The quiet period for exit condition 2: **30 days without an overlay
(recommended)**, or a number of consecutive usable releases. It is a review
prompt, not a limit.

#### D10. Permit granularity

| Option                                                             | Cost                                            |
| ------------------------------------------------------------------ | ----------------------------------------------- |
| **Artifact permits: version, SHA-256 and file name (recommended)** | About four entries per full release             |
| Release permits                                                    | Admit a re-uploaded package or a re-created tag |

#### D11. May an agent session draft review changes?

The owner also confirms or corrects this design's reading of the no-AI rule
([4.7](#47-review-cadence-and-authorship)).

| Option                                                                                                                                  | Effect                                                |
| --------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------- |
| **Yes, as reviewed data pull requests with independent review and the normal guarded merge; never invoked by a pipeline (recommended)** | Review cost falls to approving a drafted change       |
| No                                                                                                                                      | The owner or a maintainer edits each decision by hand |

#### D12. Preview timing for S3

| Option                                                                               | Effect                                                                              |
| ------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------- |
| **S3 after S1 ships in a Preview, and before the next Preview is cut (recommended)** | The next bundle carries the form, and S1's selection is in clients first            |
| S3 once S1 is merged, before any Preview ships it                                    | Earlier withholding, but released clients show the empty offers above until updated |

## 11. Slices

"Skew" names which workflows run changed scripts and from which revision.

**S0. Queue report (read-only).** `scripts/release-line-review.mts`: outcomes,
the window rule, shapes, ages, exit signals, catalog-wide counts, and the rule
agreement on the 15 test builds.

- _Owner decision:_ none.
- _Collides with:_ nothing.
- _Acceptance:_
  - fixtures for `current`, `unreviewed-releases`, `unknown` from both an
    absent observation and an open window, a renamed line, and
    `exit-candidate`;
  - every held release inside a covered window is queued, and every tag in
    `pending-review` is reported whether observed or not;
  - the reviewer-contract check refuses a decision change that leaves an older
    observed release undecided outside `pending-review`;
  - only platform-suitable packages need decisions; checksum and note files
    do not;
  - ages bounded by hold start.
- _Skew:_ none until S2.

**S1. Recommendation and picker.** Covers:

- the combined carriers in selection, and the selectable rule;
- the Core precision repair for artifact permits on a known release
  ([4.1](#41-the-reviewed-only-form));
- `hold`, `held_release_count`, the window count and the copy.

- _Owner decision:_ D5.
- _Collides with:_ the catalog download service and `CatalogDownload.tsx`.
- _Acceptance:_
  - catalog-download tests: no held release is recommended, for listing-only
    and managed listings, including a window full of held releases;
  - the changes in [7.1](#71-recommendation) asserted per listing;
  - precision-repair tests: with the release known, an artifact permit naming
    other releases is no match. An overlay and an unseen release are held at
    selection and at offer, with and without provider digests;
  - fallback tests: when the newest release of a channel is held, the newest
    release with a permitted package is recommended, for Beta and Stable,
    including when it lies outside the first page.
  - Desktop browser tests;
  - a native observation against the live catalog of a CPS-2 row with a
    definition (for example `cps2recomp-street-fighter-alpha`), the
    discriminating case.
- _Skew:_ none; it ships in the application.

**S2. Queue in the publication receipt, and generated holds (option iv).**

- _Contents:_
  - the S0 report in each receipt;
  - under option (iv), the generated `unreviewed-<hold-id>` holds of
    [4.8](#48-option-iv-generated-holds-for-new-builds-of-a-held-test-line);
  - the authoring-only `reviewed_eligible` list.
- _Owner decisions:_ D1, D2 and D7.
- _Collides with:_ the publication and observer lead
  (`listing-observation-delivery.mts`, `catalog-publish.yml`,
  `listing-observation-declaration.mts`). The observer interface in
  [4.5](#45-observation-gaps-and-the-observer-interface) is proposed to them;
  under option (iv), item 1 is a precondition.
- _Acceptance:_
  - a live receipt shows the CPS-2 entry with ages and window state;
  - under (iv), a fixture and a live publication show a new test-shape release
    held by the generated hold, and `v2.0.0`-like full releases not held;
  - the generated hold leaves the observation binding unchanged;
  - an observation gap is reported `open`;
  - the cadence is recorded on #9627;
  - the re-observation latency after a hold edit is measured and recorded;
  - read-back on Previews 23 and 24 of the generated hold.
- _Skew:_ `catalog-publish.yml` runs from the head of `main` and runs
  publisher scripts from the newest CI-green commit. The report and the
  generated holds must be optional until a green commit has them, or the
  workflow waits for one, as the cover-replacement step does.

**S3. CPS-2 data in the reviewed-only form (only if D1 chooses i or iii).**

- _Contents:_ the whole hold, the unchanged overlay hold, artifact permits for
  every package of the 25 releases offered today, and the exit
  `reconsider_when`.
- _Preconditions:_
  - under (iii), the minimum supported preview for live listing updates
    carries S1; under (i), S1 ships in a released Preview;
  - S2's queue is live;
  - D1, D2, D8, D10 and D12 are decided, and the review cadence (D7) is
    staffed;
  - recommended timing (D12): before the Preview after the one that ships S1
    is cut.
- _Collides with:_ catalog data, owned by the #9626 author.
- _Acceptance:_
  - an equivalence test over all 37 upstream releases: the offered set
    after S3 equals the offered set before S3, at offer and at final check;
  - the 12 overlays held, an unseen `test-2099-01-01-windows` and an unseen
    `v1.6.0-beta.99` held;
  - the legacy projection test;
  - tests for the new combination on the listing carrier: a whole hold, a
    release-scoped hold and download artifact permits together, across a
    whole repository's history. A whole hold with artifact permits alone is
    already live on 5 listings;
  - a recommendation-equivalence test on the Preview 23 and 24 code path
    (listing rules for listing-only rows only, no precision repair). It shows
    the recommended release and offer for each CPS-2 row, with digests;
  - a fixture with an asset that has no provider digest. It shows the package
    offered but refused at the final check on that path, and held at offer
    with S1;
  - a native run per replacement criterion 5;
  - read-back on Previews 23 and 24, including after provenance expiry, of
    holds at least their bundled level.
- _Skew:_ catalog generation runs in CI. Publication runs from the newest
  CI-green commit; no workflow change.

**S4. Line hold (only under D4).** As
[section 5](#5-the-line-hold-option-not-recommended-now), with its conditions as
acceptance.

S0 and S1 can start now. S2 needs D1, D2, D7, the publication lead and, for
option (iv), observer item 1. S3 happens only if D1 chooses (i) or (iii), with
the preconditions above.

## 12. Answers to the issue's open questions

1. **Compatibility.** No new scope is delivered. Every shape the form uses is
   already live on the listing carrier. A later line scope needs a new format
   and the conditions in section 5.
2. **Who computes membership.** Core decides from exact decisions. The pipeline
   reports and gathers evidence.
3. **Class vocabulary.** For CPS-2, none of tag line, Core's prerelease verdict
   or provider flag fits. The property is in the release text.
4. **Precedence.** Existing: artifact permits (rank 5) and release holds
   (rank 4) outrank the whole hold (rank 1), and a hold wins a tie. At
   selection and offer without a digest, a possible artifact permit clears
   both until S1's precision repair ([4.1](#41-the-reviewed-only-form)).
5. **#8538, #8496 and #9619.** Uses #8538 unchanged; needs neither of the
   others.
6. **Stale-line signal.**
   - Under (iv): S0 queues every new release, and the publisher holds new
     test-shape releases.
   - Under (i) or (iii): nothing goes stale. Every unnamed package is held and
     queued, or reported `unknown`.

## 13. Proposed acceptance and test wording for #9627

For the lead to apply after the owner decides D1. The wording below fits the
recommended option (iv); the bracketed variant fits options (i) and (iii).

**Replacement for criterion 1 (Release classes).** "New releases of a held
line. When a download hold names some releases of an upstream line whose kind
the tag cannot show:

- each later release of that repository is reported in one grouped entry per
  repository until a reviewed decision names it;
- releases on a held non-release line are withheld at each publication until
  classified [(i)/(iii): every package that no reviewed decision names is
  withheld at decision time].

Text or package rules are reviewer evidence. Only a reviewed data change makes
a release eligible. Heuristics only withhold. On the CPS-2 data:

- the 12 reviewed overlay builds stay held;
- every release offered before the change stays offered, including
  `test-2026-11-18-windows`, `-18-windows-2`, `-23-windows`, `v1.6.0-beta.7`,
  `v1.5.0` and `v2.0.0`;
- a new observed test build is held;
- a new full release is offered [(i)/(iii): held until reviewed, and S1 clients
  recommend the newest reviewed release instead]."

**Replacement for criterion 2 (Compatibility rule).** "The chosen form uses
only restriction shapes that released listing readers already evaluate. No
format changes. Tests show that a reader at the previous release keeps every
hold it had before. After its provenance expires, it keeps at least its bundled
directory's holds. The empty offers the chosen form causes on released clients
are listed per Preview and accepted by the owner."

**Replacement for criterion 3 (Stale exact holds).** "Grouped review queue.
Each publication receipt reports, per repository with a held line:

- the hold, reason and tracking issue;
- the unreviewed tags, with rule evidence and age (from `published_at`,
  bounded by the hold's start);
- every tag in `pending-review`;
- the window state;
- exit signals.

Outcomes are `current`, `unreviewed-releases`, `unknown` and
`exit-candidate`. The contiguity contract is checked on every decision change.
An open window is reported, never silently `current`. The owner's review
cadence is recorded. Queue age and the median wait of later-permitted releases
are visible."

**Replacement for criterion 5 (Final Fight verified).** "The 32 CPS-2 holds are
expressed in the chosen form. A native run against the live catalog, of
`final-fight-cps2-recomp` and of one CPS-2 row with a definition, shows:

- no reviewed overlay offered or recommended;
- a test build published after the change held [(i)/(iii): every unreviewed
  release held];
- the reviewed fresh builds and the full releases offered;
- an unheld release recommended on Beta and on Stable.

After the first publication carrying the form, Previews 23 and 24 are read
back. They keep every hold they had, and after provenance expiry at least
their bundled holds."

**Replacement for "Required tests".**

- Queue report tests for every outcome, the window rule, the contiguity check
  and the pending hold.
- Under (iv): publisher tests for generated holds, including that they never
  hold a full release, never change the observation binding, and report gaps.
- Catalog-download tests that the recommendation skips held releases for
  listing-only and managed listings, including a window full of held releases.
  They also cover S1's fallback to the newest permitted release on Beta and
  Stable.
- Selection and offer tests with and without provider digests, on the released
  code path and with S1's precision repair.
- Under (i)/(iii): a real-catalog equivalence test of the offered set before
  and after S3 over all 37 releases, and Core tests of whole hold, release hold
  and artifact permits together.
- Desktop browser tests for the picker.
- A legacy-projection test.

The earlier class-matching and projection tests for a new scope are dropped
unless D4 chooses the line hold.

## Appendix: measurement method

- **Catalog.** `crates/portcove-core/catalog/listings.json` and `catalog.json`
  at `48e6291f9`, rechecked at the head of `main` on 2026-11-30.
  - 17 definitions carry listing restrictions: 12 CPS-2, plus
    `commander-keen-4-omnispeak`, `grand-theft-auto-san-andreas-unity`,
    `linewars-ii-sdl3`, `naev` and `teeworlds`.
  - Hold reasons on listings: 158 whole-listing holds, 29 of them
    `package-facts-unresolved`.
  - 5 listings carry artifact download permits, each with a whole-listing
    hold.
  - 36 listings carry a release-scoped hold.
- **Bundled directories.** `git show nightly-0.1.0-preview.N:crates/portcove-core/catalog/listings.json`
  for N = 14 to 24. Each has 32 CPS-2 rows.
  - 14 to 22: no restriction or legacy string on them.
  - 23 and 24: one 11-tag hold without `test-2026-11-28-windows`.
- **Live targets.** Read on 2026-11-29 from the public Pages site. Each target
  matched its signed digest, and each decoded body matched its
  `decoded_sha256`.
  - Policy 123: SHA-256 `66d3b644…2cb23`. Revision 109, format 21, 3,075
    listings. 2,878 have a complete observation (`release_limit` 4), and 31 of
    the 32 CPS-2 rows are observed.
  - Policy 128: SHA-256 `74c2e21d…bae9aa8`. Revision 113, format 21, 3,110
    listings.
    - The 32 CPS-2 rows carry the 12-tag hold; none is observed.
    - Super Metroid observes `v0.4.16` to `v0.4.13`.
    - `linewars-ii-sdl3` v1.0.0 assets carry provider digests;
      `grand-theft-auto-san-andreas-unity` v4.0 assets do not.
- **Frozen legacy target.** SHA-256 `9a025755…e80e6e6`, revision 49, format 11;
  12 CPS-2 rows, none held.
- **Line word, held and newest.**
  - A line word is one of `test`, `nightly`, `continuous`, `snapshot`,
    `canary`, `experimental`, `autobuild`, `dev`, `devbuild`, `ci`,
    `rolling`, `latest`, `build`, `pre-release`, `prerelease`, `wip`,
    `unstable`, `daily` or `weekly`. It sits at the start of the tag or after
    a separator, followed by the end, a separator or a digit.
  - A release counts as held when a download hold names it, or the listing
    has a whole-listing download hold.
  - "Newest" is by `published_at`.
  - Recommendation counts replicate `is_prerelease` and
    `select_channel_candidate` in provider order, without namespace, stream
    or package filters.
- **CPS-2 upstream.**
  - The 2026-11-29 release-list read on #9627.
  - Asset names and judged text from the independent review's upstream read.
  - Sizes from the revision-109 observation.
  - Tags and annotated tag dates from an anonymous `git ls-remote` and tag
    fetch on 2026-11-30: 39 tags, including `v1.6.0-beta.3` and `v2.0.0`.
  - Provider digests on all 36 releases and 184 assets, `published_at` values
    and `v2.0.0`'s publication (2026-11-30T06:08:22Z, 10 assets with digests)
    are from the independent review's upstream reads. This session reads
    upstream through git only; its tag dates are commit times.
