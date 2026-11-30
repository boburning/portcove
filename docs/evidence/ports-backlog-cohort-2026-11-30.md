# Ports backlog cohort evidence, November 30, 2026

This record accounts for every member of the fixed ports backlog cohort
recorded on [#1422](https://github.com/boburning/portcove/issues/1422). The
machine-readable companion is
[`ports-backlog-cohort-2026-11-30.json`](ports-backlog-cohort-2026-11-30.json).
It lists each delivered issue with its port ID and pull request, and each
remaining issue by bucket. This record changes no catalog data.

## Cohort

- **Selection.** Every open `[Port]` issue without a catalog listing at the
  cutoff, excluding ScummVM routes as agreed: 959 issues.
- **Cutoff.** 2026-11-29T00:00Z, `main` at `c8140502eae4`.
- **Probe.** The upstream repositories were read on November 29, 2026
  through GraphQL. For each, the probe recorded its repository record and its
  five newest releases with up to 40 asset names each.
- **Rules.** Classification uses asset names and repository names only; it is
  a listing filter, not a support claim. A probe found no repository record in
  15 cases.

## Delivered as listings: 322

| Pull request                                             | Rule                                                                                                       | Listed |
| -------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | -----: |
| [#9489](https://github.com/boburning/portcove/pull/9489) | A release asset names Windows, Linux or macOS                                                              |    209 |
| [#9531](https://github.com/boburning/portcove/pull/9531) | Same rule, retried after GitHub backoff                                                                    |      6 |
| [#9601](https://github.com/boburning/portcove/pull/9601) | A plain archive with no mobile, VR, handheld or other-hardware marker                                      |     72 |
| [#9607](https://github.com/boburning/portcove/pull/9607) | Desktop-named assets that the first rule wrongly excluded because the issue title names the source console |     35 |

Each pull request had an independent read-only review. Its blocking findings
were repaired before merge, and four candidates were dropped:

- a PSP converter;
- a PS5-only release;
- a release that is only CI analysis output;
- a dedicated-server-only release.

**Published.** All 322 are in the published signed listing directory: revision
129, policy 143, 3,110 listings, read back on November 30, 2026.

**Tier 3.** None of the 322 carries a download hold.

- The released Preview 27 CLI, verified against its release `SHA256SUMS`,
  refreshed that directory under its fixed authority. It then downloaded the
  Linux package of `hack-infection-piney-apples`, a #9607 listing. The
  SHA-256 equals GitHub's digest for the asset.
- A CLI built from `main` did the same for `danielgomesvieira2000-body-harvest-recomp`,
  a #9489 listing.

## Remaining: 636 plus one closed issue

| Bucket                                                                                        | Issues |
| --------------------------------------------------------------------------------------------- | -----: |
| No releases                                                                                   |    385 |
| Mobile, VR or handheld builds only                                                            |    118 |
| Releases without assets                                                                       |     35 |
| Same repository as an existing listing (multi-game check)                                     |     22 |
| Archived, no release                                                                          |     20 |
| No GitHub repository named in the issue                                                       |     20 |
| Repository missing or renamed                                                                 |     15 |
| Other hardware (PS5, PS2, 32X, LEGO EV3, DS, PortMaster, Batocera, N64 ROM builder, 3DS tool) |     11 |
| Assets without an archive                                                                     |      8 |
| Generic archive dropped by review                                                             |      2 |

The buckets **no releases**, **releases without assets**, **archived** and
**mobile only** change when an upstream publishes. No automatic route revisits
`[Port]` issues yet.

The buckets **same repository**, **no GitHub repository**, **missing or
renamed** and **assets without an archive**, 65 issues in all, need a person
to supply a source relationship or identity binding.
