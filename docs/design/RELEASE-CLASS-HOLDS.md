# Holding unreviewed releases of a held line (design, November 30, 2026)

> **Status: PROPOSED design, revision 5.** Nothing here is implemented or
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

    Dispositions are in the pull request description.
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

## 3. Recommendations at a glance

| Question                                | Recommendation                                                                                                                                                                                                                          | Decision | Section                                                    |
| --------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------- |
| How unclassified releases are held      | **Reviewed-only form:** a whole-listing download hold, artifact permits for reviewed usable packages, and the existing exact overlay hold. It uses only shapes already live on the listing carrier, so released readers enforce it now. | D1, D10  | [4.1](#41-the-reviewed-only-form)                          |
| Which reason it carries                 | `package-facts-unresolved`, picked by the copy released clients already show                                                                                                                                                            | D8       | [4.1](#41-the-reviewed-only-form)                          |
| Where it applies                        | Listings with a reviewed held release on a line whose kind the tag cannot show: the 32 CPS-2 listings                                                                                                                                   | D2       | [4.6](#46-where-the-form-applies-and-how-a-line-leaves-it) |
| How a line leaves it                    | Named exit conditions; the report signals each, and the owner decides                                                                                                                                                                   | D9       | [4.6](#46-where-the-form-applies-and-how-a-line-leaves-it) |
| Queue                                   | One grouped entry per repository, with ages, a deterministic `unknown` rule, and a pending hold that keeps every deferred release reported.                                                                                             | —        | [4.3](#43-typed-outcomes-and-the-grouped-queue)            |
| Who drafts review changes and how often | Owner decisions; cadence goes into acceptance                                                                                                                                                                                           | D7, D11  | [4.7](#47-review-cadence-and-authorship)                   |
| Recommendation                          | A held release is never recommended. Every listing this changes is named.                                                                                                                                                               | —        | [7.1](#71-recommendation)                                  |
| Picker                                  | Held releases omitted, with one summary line                                                                                                                                                                                            | D5       | [7.2](#72-release-picker)                                  |
| A later line hold                       | Recommended not now; it needs a new listing format and two conditions                                                                                                                                                                   | D4       | [5](#5-the-line-hold-option-not-recommended-now)           |
| Slice order                             | S3, the CPS-2 data change, after S1 is in a released preview and S2's queue is live, and before the Preview after that one is cut                                                                                                       | D12      | [11](#11-slices)                                           |

## 4. Withheld until classified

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

**Reviewer contract and pending hold.** A covered window alone proves
nothing if reviews skip releases. A release left undecided while newer ones are
decided would leave the four-release window, stay held, and stop being queued.
So:

- **Contract.** A decision change must decide every release published before
  the newest release it decides. Releases it does not decide yet go into an
  exact release hold, `pending-review` (reason `package-facts-unresolved`,
  same explanation). This hold is the persisted queue state. It lives in the
  catalog itself, so no second store exists.
- **The queue always reports** every tag in `pending-review`, observed or not.
- **S0 checks the contract** on each catalog change. A change that decides a
  release while an older observed release stays undecided outside
  `pending-review` fails the check.
- **Window rule.** `window` is `covered` when the oldest observed release, by
  `published_at`, has every package decided or is in `pending-review`. Under
  the contract, every older release is then decided, pending or older than the
  hold. Otherwise `window` is `open`. The entry is then `unknown`, still listed,
  and the reviewer reads the upstream release page until it is covered.
- Nothing is offered meanwhile: Core holds every package that no permit names.
  `unknown` costs only review latency. The observer interface in
  [4.5](#45-observation-gaps-and-the-observer-interface) shortens it.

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
2. For a repository with a reviewed-only listing, extend the release window
   past four until the oldest observed release is covered by exact decisions.
   Provider pagination bounds it, and the extra reads are counted in the
   observer's existing request accounting.

Neither is needed for safety; both shorten `unknown` periods. Until item 1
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

| Option for naming a class            | On the CPS-2 data                                                 | Status                              |
| ------------------------------------ | ----------------------------------------------------------------- | ----------------------------------- |
| Tag line `test-*` as a property hold | Holds 12 overlays and 3 usable builds                             | Fails on CPS-2                      |
| Core `is_prerelease`                 | Holds every test build and every `v1.6.0-beta.*`                  | Fails on CPS-2                      |
| Provider flag alone                  | Holds the test builds plus three full releases                    | Fails on CPS-2                      |
| Reviewed-only form                   | Holds overlays and every unseen release; offers reviewed packages | **Recommended (D1)**                |
| Line hold plus exact decisions       | Only new test builds wait                                         | Recommended not now (D4)            |
| Generated exact holds at publication | Holds observed unreviewed tags                                    | Not recommended: fails open on gaps |

## 6. Compatibility with released clients

### 6.1 What each generation does

| Generation                      | Listing it reads                             | Today (revision 113)                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | With the reviewed-only form (S3)                                                                                                                                                                                                                                                                        |
| ------------------------------- | -------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Preview 13 and earlier          | Frozen legacy target, format 11, revision 49 | 12 CPS-2 rows, none held                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Unchanged                                                                                                                                                                                                                                                                                               |
| Previews 14–21                  | Compact; each refuses the live format 21     | Last accepted directory, then the bundled one, which has no CPS-2 hold                                                                                                                                                                                                                                                                                                                                                                                                                         | Unchanged. Already exposed; only an update helps.                                                                                                                                                                                                                                                       |
| Previews 22 and 23 (maximum 21) | Live target                                  | 12-tag hold. No download-hold notice: its strings and `DownloadHoldNotice.tsx` arrived with #9524, in Preview 24 only. A withheld package appears only in Core's coverage status line, "Some upstream files are unavailable through Portcove. <file>: <authored explanation> … Open upstream setup for those files." (`service/catalog_download.rs` 118–119 and 990/1000 and `CatalogDownload.tsx` 379–383 at the tags). Preview 22 passes no listing rules to selection (independent review). | Reviewed packages offered, everything else held. Players read the authored explanation in that status line. On Preview 23 the 20 listing-only rows can recommend an unreviewed release with an empty Beta offer when the default 10-release page holds no reviewed release ([7.1](#71-recommendation)). |
| Preview 24 (maximum 22)         | Live target                                  | 12-tag hold with the download-hold notice                                                                                                                                                                                                                                                                                                                                                                                                                                                      | Notice: "Portcove can download only reviewed packages for this game." "This doesn't apply to packages Portcove has reviewed." Reason line per D8. Recommendations behave as on Preview 23.                                                                                                              |
| Previews with S1                | Live target                                  | n/a                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Recommend the newest reviewed release                                                                                                                                                                                                                                                                   |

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
  names it is held at selection, so the browse window counts it as held. If no
  reviewed release is in the first page, Core falls back to full discovery
  (~360–376) and finds one.

- **Without S1, on Previews 23 and 24:**
  - the default window is one page of 10 releases;
  - if those 10 hold no reviewed release, selection still returns the newest
    Beta release (an unreviewed one), so the fallback never runs;
  - the 20 listing-only CPS-2 rows then recommend that release with an empty
    Beta offer until a review lands. At about 1.8 releases a day, that happens
    after about 5.5 days without review. A daily cadence avoids it; a weekly
    one does not.
  - Stable is unaffected: it recommends `v1.5.0`.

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

**Releases that must stay offered at S3 activation.** The upstream list has 36
releases. All 24 that are not reviewed overlays must stay offered:

- the 21 that are not test builds, including Stable's `v1.5.0` (#9626's read-back);
- the 3 fresh test builds.

At about four desktop archives per full release, the initial permits need
about 74 desktop archives, or about 85 with the Android package, so two
permit lists. Exact counts come from the observation at activation.

**Review load.**

- Upstream annotated tag dates for full releases (anonymous `git ls-remote`
  and tag fetch, 2026-11-30):

  | Tag             | Date              |
  | --------------- | ----------------- |
  | `v1.6.0-beta.2` | 2026-11-16        |
  | `v1.6.0-beta.4` | 2026-11-20        |
  | `v1.6.0-beta.5` | 2026-11-21        |
  | `v1.6.0-beta.6` | 2026-11-25        |
  | `v1.6.0-beta.7` | 2026-11-27        |
  | `v2.0.0`        | 2026-11-30 02:37Z |

- Tag `v1.6.0-beta.3` (2026-11-19) has no release (independent review).
- Whether `v2.0.0` is a published release is UNKNOWN: git cannot show it. If it
  is, it is the first full release that would wait for review under the form,
  and the newest Stable choice on released clients today.
- That is about 3 full releases a week. With 15 test builds in 11 days, about
  1.8 releases a day arrive, about 1.1 of them overlays.
- Tag dates are not release publication times; the queue uses `published_at`.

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

**What Portcove withholds.**

- For the 32 CPS-2 Recomp games, Portcove offers only packages a maintainer has
  checked. Every new release waits for that check, full collection betas
  included, because nothing in a release's name or file shows whether it must
  be applied over an existing copy.
- Everything offered today stays offered when the change starts, `v1.5.0` and
  the three fresh test builds included. The 12 overlay builds stay held.
- No other listing changes.

**What Portcove recommends** (S1, in new application versions):

- Never a release it would refuse to download.
- The 12 CPS-2 games with a definition get a downloadable recommendation
  instead of an empty offer.
- Linewars II recommends its reviewed `v1.0.0`.
- GTA San Andreas Unity recommends `v4.0` as today. Whether its packages
  become downloadable there depends on the byte check; S1 tests it.
- Seven listings whose downloads are refused outright are unaffected.

**What older applications show.**

- Preview 24 shows "Portcove can download only reviewed packages for this
  game." with the reason "Portcove hasn't confirmed the right package and its
  terms yet." The words "and its terms" don't fit CPS-2; that is the cost of
  using copy Preview 24 already has (D8).
- Previews 22 and 23 show no notice. They show one status line: "Some upstream
  files are unavailable through Portcove." followed by the file name and the
  authored explanation.
- In Previews 22–24:
  - the 12 CPS-2 games with a definition may show an empty download offer
    until a reviewed release is the newest;
  - on Previews 23 and 24, the 20 others can do the same on Beta after about
    5.5 days without review (D7).

  Updating the application removes both.

**Maintainer work.** About two CPS-2 releases a day to check, grouped in one
queue entry with the release text and its age. One change covers all 32
games. Whether an agent session may draft that change is D11.

**How CPS-2 leaves this state.** When upstream separates overlay builds by
name, stops publishing them, or the owner chooses the line option, the queue
says so (D9).

**Residual risks.**

- A usable release waits for review, then publication and the 12-hour refresh.
- After each review decision, the 32 rows lose their observation until they
  are observed again, so the queue shows `unknown` for that time. Nothing is
  offered meanwhile.
- Previews 13 and earlier, and Previews 14–21 on bundled data, still offer
  CPS-2 overlay builds.
- Future activations of formats 22 and 23 send Previews 22–24 to their bundled
  directories eventually. Landing S3 before the Preview after the one that
  ships S1 makes that Preview's bundle carry the form (D12).
- For a provider or asset without digests, the form offers an unreviewed
  package until its bytes are refused, unless S1's Core precision repair is
  in the client. CPS-2's assets all carry digests.

### Decisions that are the owner's

The issue's acceptance criteria 1, 2, 3 and 5 and its required tests need
replacing ([section 13](#13-proposed-acceptance-and-test-wording-for-9627)).

#### D1. How unclassified releases are held

| Option                               | Effect                                                                              | Cost                                                                                               |
| ------------------------------------ | ----------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| **Reviewed-only form (recommended)** | Every unreviewed package is held at decision time on every reader receiving updates | About 1.8 releases a day to review, full betas included                                            |
| Line hold behind a new format        | Only new test builds wait                                                           | Format raise, bundled fallback, projection gaps ([5](#5-the-line-hold-option-not-recommended-now)) |
| Generated exact holds at publication | No review of full releases                                                          | Fails open after every review and on bursts                                                        |
| Hold every `test-*`                  | No review                                                                           | Withholds usable builds for good                                                                   |

#### D2. Where the form applies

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

| Option                                                 | Workload             | Usable-release wait                                                                                                                               |
| ------------------------------------------------------ | -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| Several receipt checks a day                           | Several checks a day | About one day                                                                                                                                     |
| **Daily (recommended unless D11 allows agent drafts)** | One check a day      | Up to about two days                                                                                                                              |
| Weekly                                                 | One check a week     | Up to about eight days. The window is mostly `open`, and on Previews 23 and 24 the listing-only rows show empty Beta offers after about 5.5 days. |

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
    selection and at offer, with and without provider digests.
  - Desktop browser tests;
  - a native observation against the live catalog of a CPS-2 row with a
    definition (for example `cps2recomp-street-fighter-alpha`), the
    discriminating case.
- _Skew:_ none; it ships in the application.

**S2. Queue in the publication receipt.**

- _Owner decision:_ D7.
- _Collides with:_ the publication and observer lead
  (`listing-observation-delivery.mts`, `catalog-publish.yml`,
  `listing-observation-declaration.mts`). The observer interface in
  [4.5](#45-observation-gaps-and-the-observer-interface) is proposed to them.
- _Acceptance:_
  - a live receipt shows the CPS-2 entry with ages and window state;
  - the cadence is recorded on #9627;
  - the re-observation latency after a hold edit is measured and recorded.
- _Skew:_ `catalog-publish.yml` runs from the head of `main` and runs
  publisher scripts from the newest CI-green commit. The report must be
  optional until a green commit has it, or the workflow waits for one, as the
  cover-replacement step does.

**S3. CPS-2 data in the reviewed-only form.**

- _Contents:_ the whole hold, the unchanged overlay hold, artifact permits for
  every package of the 24 releases offered today, and the exit
  `reconsider_when`.
- _Preconditions:_
  - S1 ships in a released Preview, and S2's queue is live;
  - D1, D2, D8, D10 and D12 are decided, and the review cadence (D7) is
    staffed;
  - recommended timing (D12): before the Preview after the one that ships S1
    is cut.
- _Collides with:_ catalog data, owned by the #9626 author.
- _Acceptance:_
  - an equivalence test over all 36 recorded upstream tags: the offered set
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

S0 and S1 can start now. S2 needs D7 and the publication lead. S3 needs S1 in
a released Preview, S2 live and the decisions above.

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
6. **Stale-line signal.** Nothing goes stale in this form. Every unnamed
   package is held and queued, or reported `unknown`.

## 13. Proposed acceptance and test wording for #9627

For the lead to apply after review.

**Replacement for criterion 1 (Release classes).** "New releases of a held
line. When a download hold names some releases of an upstream line whose kind
the tag cannot show, every package of that repository that no reviewed decision
names is withheld from offer, recommendation and download until classified. It
is reported in one grouped entry per repository. Core decides from exact
decisions only, and the queue reports the same set. Text or package rules are
reviewer evidence. Only a reviewed data change makes a package eligible. On the
CPS-2 data:

- the 12 reviewed overlay builds stay held;
- every release offered before the change stays offered, including
  `test-2026-11-18-windows`, `-18-windows-2`, `-23-windows`, `v1.6.0-beta.7`
  and `v1.5.0`;
- an unseen release is held.

Heuristics never permit."

**Replacement for criterion 2 (Compatibility rule).** "The form uses only
restriction shapes that released listing readers already evaluate. No format
changes. Tests show that a reader at the previous release keeps every hold it
had before. After its provenance expires, it keeps at least its bundled
directory's holds."

**Replacement for criterion 3 (Stale exact holds).** "Grouped review queue.
Each publication receipt reports, per repository with a reviewed-only listing:

- the hold, reason and tracking issue;
- the unreviewed tags, with rule evidence and age (from `published_at`,
  bounded by the hold's start);
- every tag in the `pending-review` hold;
- the window state;
- exit signals.

Outcomes are `current`, `unreviewed-releases`, `unknown` and
`exit-candidate`. An absent or incomplete observation, or an open window, never
offers a package. The owner's review cadence is recorded. Queue age and the
median wait of later-permitted releases are visible."

**Replacement for criterion 5 (Final Fight verified).** "The 32 CPS-2 holds are
expressed in the reviewed-only form. A native run against the live catalog, of
`final-fight-cps2-recomp` and of one CPS-2 row with a definition, shows:

- no overlay or unreviewed release offered or recommended;
- the reviewed fresh builds and reviewed full releases offered;
- a reviewed release recommended on Beta.

After the first publication carrying the form, Previews 23 and 24 are read
back. They keep every hold they had, and after provenance expiry at least
their bundled holds."

**Replacement for "Required tests".**

- Core tests that whole hold, release hold and artifact permits decide as stated
  at offer, selection and final check.
- A real-catalog equivalence test of the offered set before and after S3 over
  the 36 recorded tags.
- Queue report tests for every outcome, the window rule, the reviewer-contract
  check and the pending hold.
- Selection and offer tests with and without provider digests, on the released
  code path and with S1's precision repair.
- Catalog-download tests that the recommendation skips held releases for
  listing-only and managed listings, including a window full of held releases.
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
  - Provider digests on all 36 releases and 184 assets: the independent
    review's measurement. This session has git reads only and cannot read the
    releases API.
