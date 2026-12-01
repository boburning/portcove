# Game-centered port recommendations

`PortcoveService::compare_game_ports` supplies the same Core-owned result to
`catalog compare` and Desktop's game comparison / **Why this port?** surface.
The pure `assess_port_recommendations` policy remains independently replayable.
Recommendations never install, launch, switch an implementation, change a channel
or pin, register original files, or move saves. Ordinary project pages and permitted
operations remain available when optional recommendation information is unusable.

## Ownership and inputs

Existing catalog `original_game` IDs relate independently catalogable projects.
Names, repository sharing and artwork IDs do not establish that relationship.
An unambiguous source edition is required for a quality recommendation; missing
or contradictory edition identity does not merge editions or hide alternatives.

A request selects a project, optional edition/platform/environment, explicit
capability requirements and optional catalog source-profile IDs. Without an
explicit source context, Core uses this library's registrations. A supplied source
context is labelled hypothetical, not newly verified. Source matching, current
library readiness, operation eligibility and gameplay evidence remain separate.
Selecting an environment explicitly is not hardware qualification.

Applicability follows the kind of fact (policy `balanced-v2`). Performance is
device-specific: it applies only when the request names the environment it was
observed in, so the default `unqualified-host` environment never inherits another
device's performance. Gameplay, stability, controls, setup, maintenance and
capability facts describe the exact release, artifact, source and route on their
platform, so an observation recorded on one device of that platform applies on
any device, including the default. Every other identity must still match; a
different release, artifact, platform, source profile or route stays historical.
Ratings from several devices are not summed: the strongest applies, and
disagreeing ratings remain conflicting. Stability is deliberately platform-level:
a crash or save failure recorded on one device is a regression for every device
of that platform until an applicable observed gameplay fix resolves it, and that
fix, from any device, resolves it everywhere. Capabilities (including controller
and display features) are also platform-level; contradictory capability reports
from different devices are unknown, never satisfied. A failure or regression without a stated
dimension applies platform-wide, so failures reach at least as far as the
successes they would cancel. `balanced-v1` required an exact environment match for
every fact; a report labelled with the old version is refused as unsupported.

Optional `presentation.recommendation` format 1 holds attributable observations,
not a per-port numeric ranking. Each record binds game, edition, independent port,
offered release, exact artifact, platform, environment, source profile and route;
the environment names where it was observed, and applicability follows the rules
above.
Named outcomes map to the six rubrics below; the same accepted facts generate
scores and explanations. Unknown/not-applicable are explicit outcomes. Provenance
must use bounded public HTTPS URLs without credentials or query strings. No
original-file bytes, private paths or private library inventory are uploaded.

The public `recommendation_metadata` schema describes record fields, named outcomes,
evidence kinds, supersession and explicit fixes. Metadata is limited to 128 KiB
and 64 observation/capability records. Missing, malformed or future optional
versions supply no quality evidence, rather than rejecting the ordinary catalog.
Existing authored-catalog review and delivery remain the acceptance boundary:
a typed `gameplay-observed` assertion alone is not proof that gameplay occurred.
Provider text cannot authorize new observations, restrictions or corrections.

Assessment time is an explicit replay input, bounded by the actual collection clock.
Provider attempts and retained release facts use the actual collection clock; a
replay cannot future-date history. Historical assessments do not borrow later
collection results. Unsupported policy versions refuse
pure assessment; the integrated optional query falls back without changing ordinary
operation eligibility. API schema 83 exposes the comparison and context contracts;
old catalog readers can ignore the additive inert presentation field.

## Balanced policy and rubrics

Weights sum to 100 and never change because a dimension is unknown or genuinely
not applicable. Ratings below are scoped assertions supported by attributable
facts, not per-port numeric catalog fields. The metadata normalizer maps the named outcome enums to these levels. No AI
percentage, popularity metric or automatic gameplay inference is involved.

| Dimension                  | Weight | 0                                           | 1                                       | 2                                       | 3                                                              | 4                                             | 5                                                                                       |
| -------------------------- | -----: | ------------------------------------------- | --------------------------------------- | --------------------------------------- | -------------------------------------------------------------- | --------------------------------------------- | --------------------------------------------------------------------------------------- |
| Gameplay                   |    30% | Cannot perform the assessed gameplay        | Major required content unavailable      | Material progression/mechanics defects  | Main assessed loop works with stated limitations               | Assessed progression works with minor defects | Complete assessed scope works without a known material defect                           |
| Stability/save reliability |    20% | Confirmed destructive or unusable behavior  | Frequent assessed crashes/save failures | Material reliability gaps               | Repeatable assessed play and save/load with stated limitations | Repeated reliable sessions and recovery       | Repeated assessed lifecycle and recovery without a known material failure               |
| Performance                |    15% | Unusable in the assessed environment        | Severe sustained interruption           | Material pacing/resource problems       | Playable within stated measured limits                         | Consistent measured performance               | Consistent measured performance meeting the stated target throughout the assessed scope |
| Controls/capabilities      |    15% | Required interaction unusable               | Major interaction gaps                  | Material control limitations            | Assessed interaction works with stated limitations             | Useful assessed controls/accessibility work   | Relevant assessed interaction/capability goals all work                                 |
| Setup/update               |    15% | Assessed route cannot complete              | Major unrecoverable setup problems      | Significant manual/recovery limitations | Repeatable assessed setup with stated limitations              | Repeatable setup, verification and updates    | Assessed setup/update/recovery goals all work                                           |
| Maintenance outlook        |     5% | Explicit abandonment of required continuity | Known unresolved continuity failure     | Material stated continuity limits       | Attributable continuity with stated limitations                | Demonstrated relevant regression handling     | Demonstrated relevant continuity and succession handling                                |

These are bounded rubrics, not claims of universal completeness. A rating of five
covers only its recorded scope. An old, quiet but working project receives no
blanket activity or age penalty. Stars, download totals, commit counts, repository
size, language and recompilation technique are not inputs. Delivered GitHub
stars (`project_popularity`) are a separately labeled project-interest fact
([project popularity](../UPSTREAM-OBSERVATIONS.md#project-popularity-github-stars))
and never reach this assessment.

## Evidence strength

Strength is a reproducible coefficient, not probability of successful play:

| Evidence kind        | Applicable dimensions                        |  Strength |
| -------------------- | -------------------------------------------- | --------: |
| Upstream declared    | Any, as an attributable claim only           |  250/1000 |
| Artifact inspected   | Controls and setup                           |  500/1000 |
| Setup observed       | Setup                                        | 1000/1000 |
| Launch observed      | Setup only; not gameplay or save reliability |  750/1000 |
| Gameplay observed    | Gameplay, stability and controls             | 1000/1000 |
| Performance observed | Performance                                  | 1000/1000 |
| Maintenance observed | Maintenance                                  | 1000/1000 |

Unsupported observation-kind/dimension combinations supply no strength. Future
observations remain inspectable but supply no present strength, duplicate-ID
ambiguity or supersession targets. Unchanged exact-artifact observations do not
decay merely with age. Exact duplicate records are deduplicated; corroborating
ratings use the strongest applicable evidence, never a report-count bonus.
Contradictory ratings, or a rating versus not-applicable, remain conflicting and
cannot support a default. Duplicate IDs carrying different facts are invalid.

A correction must explicitly name the superseded IDs, match their scope (the
environment too for performance) and dimension, be strictly later, and have at
least their evidence strength. Strict
time ordering rules out cycles. A new timestamp alone does not resolve a conflict;
a release-note claim cannot supersede an observed gameplay failure.

## Scores and recommendation gates

The implementation uses exact integer arithmetic. `ranking_score_basis_points`
ranges from 0 to 10000; `evidence_coverage_permille` ranges from 0 to 1000. For each
dimension, the internal estimate is `c * (rating / 5) + (1 - c) * 0.5`, multiplied
by its unchanged weight. Unknown, conflicting and not-applicable dimensions keep
their neutral contribution with zero strength. An entirely unknown result exposes
no score, rather than displaying the neutral internal 50/100.

A default additionally requires allowed existing Core operation eligibility
(or a wait whose only cause is missing original files, below), matching context, every explicit capability requirement satisfied, no
invalid/conflicting current evidence, no unresolved accepted critical regression,
at least 650/1000 weighted coverage, and applicable observed gameplay and stability
each rated at least three. Unknown requirements remain different from unsupported
ones. Missing original files condition advice rather than erase it.
When Core's install check for a not-yet-installed port waits only for
`missing_source`/`missing_bios`, its operation eligibility is
`awaiting-original-files` and lists every declared, still-unregistered game and
BIOS profile, so registering the first never hides a second requirement. Optional
game sources are never listed. The candidate's assessment carries matching
`requires-original-files` conditions and a recommended starting point reports
`recommended_conditions`: "Suggested for this platform and edition; requires
these original files." The report's `source_profile_labels` names each listed
profile. Conditions never satisfy evidence, platform, environment, requirement
or regression gates, and they never change Setup, Install, Update or Play: those
keep their own waiting state and guards. Update and Play waits, a real hold, an
unknown operation, an unreadable source inventory, or a wait with no declared
unregistered profile still withhold a default. An explicit source context remains
hypothetical: selected profiles are not listed as conditions, and a wait they
would only hypothetically satisfy stays unknown rather than allowed. The
`source-not-selected` reason remains readable for compatibility but is no longer
produced; a candidate that previously had only that reason now reports its
evidence gates instead, so `no-suitable-candidate` may become
`insufficient-evidence`. Quality never overrides an integrity, permission, source or operation hold.

Among otherwise eligible options, a two-level gameplay or stability advantage
with no disadvantage in the other playing dimension excludes the materially worse
option from a default. Its listing remains visible. Thus setup and feature polish
cannot compensate for materially worse play.

The initial comparable margin is 500 score basis points (five points out of 100).
A winner also needs that advantage in jointly known dimensions, using the weaker
of the two evidence strengths. Neutral unknowns cannot manufacture an advantage
over another candidate's observed low rating. Close or insufficiently distinguished
options remain comparable; stable scope ordering resolves presentation order, not
an invented quality winner. No hysteresis is implemented.

A lone in-game candidate is assessed without a best-port claim. A justified
starting point among alternatives is distinct from a player selection or installed
port. No suitable candidate and insufficient evidence have distinct outcomes.
Numeric fields are diagnostics, not a public universal ranking.

## Accepted critical regressions

The input separates retained failures from newly observed accepted failures. The
result returns their deterministic union, preserving originals even after a fix.
Future failures remain in that union but affect eligibility only from their
observation time. Correction ambiguity uses the same evaluation-time cutoff.
The shared query retains that union in a bounded extension of the existing host
preference store; the pure engine performs no IO. A failure persists across omission from the latest
collection, elapsed time and a new release/artifact for the same game, edition,
implementation, platform, source profile and route, and for the same environment
only when the regression is a performance one. This means an
unresolved regression prevents a default; it does not assert that every later
artifact is proven broken or create an executable hold.

Only an explicitly accepted, later, exact-artifact gameplay correction can resolve
it for that candidate. A future fix, release note, closed issue, launch-only pass,
new tag or fix on another artifact cannot. Conflicting retained regression IDs
cannot be cleared by one ambiguous correction. Accepted corrections are retained with the original failures. A fix record must
also survive current evidence validation and conflict checks before it can clear
a recommendation exclusion.

## Refresh, failure and unchanged-input behavior

The query consumes current catalog metadata and existing release/update inputs.
Exact direct-manifest and accepted prepared-package identities can be inspected
offline. Other providers are resolved only on explicit refresh or a changed saved
update observation. A saved update is an invalidation signal, not artifact proof;
the existing scoped provider still selects and verifies the release identity.
Its conditional-request, cache, rate and network limits remain in force. Refresh
does not promise an unconditional new network fetch.

Changing quality metadata does not repeat release research. Unchanged release
inputs reuse retained observations; an eight-entry in-memory memo reuses the pure
assessment for identical policy, evidence, context and evaluation time. There is
no new crawler, scheduler, feed, hosted service or persisted derived-score store.
A new artifact receives a distinct identity, so old-artifact evidence stays
inspectable but cannot become current-build gameplay qualification.

Last successful provider resolution, last attempt, upstream publication time and
locally observed offered-identity change time are distinct. Collection failures
retain prior release information with an explicit failed-check state and withhold
a new default. Changed definitions invalidate incompatible release observations.
Historical queries cannot overwrite newer release memory. Compare-and-swap slot
updates and committed readback prevent concurrent refreshes from replacing an
unseen newer observation.

Release slots and accepted failures/corrections live in an indexed SQLite file
(`<preferences file>.recommendations.sqlite3`) beside the host preferences, keyed by library,
release slot, and accepted record digest with a per-game index. There is no
per-library count cap; each row is bounded at 256 KiB and refused, never
truncated, above it. A comparison reads only its own (at most 64) release slots
and its game's accepted failures/corrections, so the size of unrelated history,
or a malformed row of another game, cannot withhold its guidance. Slot updates
remain compare-and-swap inside one immediate transaction with committed readback.

The legacy `recommendation_observations_by_library` JSON extension is imported
by union whenever its content differs from the last imported digest, so a
failure an older app accepted after an upgrade and downgrade is not lost; the
extension is left unchanged for older readers. An unreadable or future legacy record is not
marked imported and withholds history rather than being reset. A future store
version also withholds history. Critical failures are never evicted to make
room, and unavailable history never blocks game operations. This changes no
Library database, installed contract or executable-trust authority. A
comparison that carries metadata regressions or corrections opens one write
transaction (and creates the store on first use). The evidence snapshot ID now
covers only this game's accepted history, so it changes once on upgrade for
unchanged inputs and no longer moves with other games' history.

## Followed projects and comparison interaction

Following a project is explicit and local, independent of Saved and installed
choices. The current offered identity is acknowledged when following from the
comparison, so an existing release is not announced as new. An observed changed
identity can produce a notice; acknowledged identities remain deduplicated even
if another release is acknowledged between two observations of the same artifact.
Pause and skip-release choices reuse the existing organization controls. Unfollowing
removes that project's follow state. No background scheduler or notification
service is implied; notices update when the comparison consumes refreshed inputs.
The Discover **Followed** filter selects exact independent project IDs.

Desktop presents the Core status, unknowns, freshness, explicit context and
attributable evidence alongside visible alternatives. Numeric aggregate scores
remain in developer/CLI diagnostics, not universal best-port badges. Existing
keyboard, focus and controller-navigation behavior remains the interaction path.
Late responses from another project/context/library cannot replace the current
comparison. Unsupported optional responses retain the ordinary comparison.

## Portcove setup qualification

Portcove's own reviewed lifecycle qualification is setup evidence without
authored recommendation metadata. For each candidate, Core combines the
`setup_coverage` of passed `automated_lifecycle` records on the same port,
platform and artifact digest into one `setup-observed` Setup observation. Its
source is the record's reviewed `portcove_qualification` immutable evidence URL.
Install, verify and launch rate 3 (repeatable setup with limitations); with update
and rollback, 4; with backup and restore, removal preservation and interrupted
recovery as well, 5. Fewer steps supply nothing, and `method` prose never sets a
level ([setup coverage](../CATALOG.md#qualification-setup-coverage)).

This covers only Setup (15% weight), so it cannot by itself reach the coverage a
default needs, and launch coverage never counts as gameplay or stability. A newer
release or artifact inherits nothing: it needs its own qualification, and a
candidate from another edition receives none. The cited source is the reviewed
document of the record that supports the highest level on its own. Known failures
recorded beside a passed lifecycle run are not setup evidence and do not lower
this rating; they are represented as regressions instead (below).

The derived observation's ID is `portcove-qualification:<port>:<artifact digest>`.
Authored metadata must not use that prefix (a shared ID makes both records
invalid); an authored setup rating that disagrees makes the dimension conflicting
until it explicitly `supersedes` the derived ID.

## Portcove known failures

A failed `known_failure` record with a reviewed `failure_dimension`
([catalog field](../CATALOG.md#qualification-known-failure-dimension)) is a
material playing regression, like an observed gameplay or stability failure rated
0–2. Core scopes it to the compared game edition, the port, its route and source
profile, and the platform, with ID
`portcove-known-failure:<port>:<check version>:<artifact digest>:<dimension>`.
Several records yielding one ID become one regression, from the latest record, so a
later reproduction is never hidden by a correction of an earlier one.
The originally failing artifact is kept as provenance, and the regression applies
to every artifact of the port: a newer download alone never clears it. Gameplay
and stability are platform-level, so a failure Portcove reproduced on one host
applies to every device on that platform. Only a later verified
`gameplay-observed` correction of that dimension that `fixes` the ID clears it. A
port that does not offer the compared edition, another platform, or a record
without a reviewed dimension or citable document yields nothing.

An unresolved regression withholds a default (`critical-regression`); every
alternative stays listed and operable. These regressions are derived afresh from
the signed catalog on every comparison and are not written to retained history:
signed updates may not rewrite or drop existing qualification records, so the
catalog itself keeps them, and divergent retained copies of one ID could never be
cleared. Authored metadata must not use the `portcove-known-failure:` prefix (its
metadata is invalid if it does). The regression does not lower the setup rating,
and a dimension the reader does not know contributes nothing.

## Bounded calibration and evidence scope

The retained catalog at main `6886393c69588a744789253878ce6962a2a6ea02`
provides real, separate Render96ex and SM64 co-op DX identities related to Super
Mario 64. Their missing source-edition/quality observations must not manufacture
a winner or transfer qualification between implementations. Related implementations
with their own edition data do not supply the missing identity of another project.
SDL Sopwith provides a sparse single-project case; being the only implementation
is not a best-port claim. No new support or gameplay assertion is authored for
these projects by this feature.

Synthetic exact-artifact provider cases exercise a justified winner, comparable
alternatives, insufficient evidence, explicit requirement changes, changed releases,
retained failures and accepted corrections. Named-outcome fixtures cover all six
rubrics. Real CLI JSON and JSONL comparisons use the same Core result. Registered
installation/save fixtures check that metadata and recommendation refreshes cannot
rewrite player state. Browser fixtures exercise keyboard/focus and the production
virtual-controller path; they are not physical-controller or gameplay observations.
Actual execution, independent review and delivery receipts belong on the PR.

The pinned SM64 upstream-identity fixture records a downloaded and hashed coopdx
v1.5.1 Windows package and Render96's pinned source revision, whose complete
GitHub releases response was empty. Its production-query control establishes
independent alternatives, unknown quality and continued user-selected runtime
ownership even when the provider knows a real package. This is artifact/source
identity and refusal calibration; no game was executed and no gameplay,
stability, performance, original-file or managed-replacement claim follows.

Critical failures and accepted corrections retain their assessed dimension.
A successful stability observation cannot clear a gameplay failure, or vice versa.
Legacy retained failures without a dimension remain unresolved rather than being
cleared by a correction whose criterion cannot be checked.
