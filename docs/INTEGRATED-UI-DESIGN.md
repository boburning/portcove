# Integrated Portcove experience

This contract supersedes the earlier staged UI delivery proposal. The owner requested one integrated product candidate. Base reconciliation: `d7f1b50` (21 October 2026); historical references and earlier evidence retain their original identities. Internal implementation commits are not separate product deliveries.

## Product decisions

- Keep four destinations: Library, Discover, Activity and Settings. Add games is a contextual task. Keep Commands and its shortcut discoverable with quiet secondary treatment; place installation copy with Add games and About/help with Settings rather than competing permanent sidebar actions. Preserve shortcuts, navigation regions and valid return focus. The sidebar's library line states the library drive's free space from a light capacity read (never full diagnostics), with a quiet meter whose fill is the free share; unknown capacity shows nothing, and the meter hides in short windows and the compact rail.
- Identity and the current next action lead. Separate games, stable port IDs and variants. Keep red Play, quiet green checked readiness, blue selection and gold keyboard focus. Keep graphite/warm-light tokens, bundled Geist, Lucide controls and the approved crab assets.
- Keep whole-image 2:3 collection frames, metadata outside artwork, compact wrapping rows and bounded detail/task artwork. Do not infer ownership, readiness, image crops or eligibility from appearance. Unclassified artwork retains its complete source image.
- Use the existing workspace scroll owner and native sizing preference. Constrain reading/forms within the available workspace; never constrain its scrollbar to a stale width. Reflow navigation and task actions with no lost functionality at enlargement.
- Add games offers routes: Browse games (choosing happens in Discover), Scan a folder, or use an existing installation. Requirements determine the route; there is no universal six-step wizard. Preserve checked inputs and drafts across navigation.
- Reviews group inputs, changes and running-work consequences. Focused decisions stay in dialogs; complex inventories and task accounts use workspace/disclosure surfaces. Keep full locations and native approval/plan binding. Keep Move materially distinct from keeping a location or copying files.
- A finished setup or install hands a ready game back with "Title is ready to play." and Play only when current readiness and Core's launch assessment allow it; a successful launch shows no visible notice; one Cancel serves running setup on the game page.
- Running work can be left where the existing invocation owner survives navigation. Continue browsing closes observation, not the task. Activity keeps the authoritative target and outcome; completion never steals focus from another workspace. Cancellation-requested is not cancellation-settled.
- Game updates use one explicit immediate choice across detail, notices and Activity. Compact presentation and future policy do not choose a different action. A changed disposition needs a new plan. A staged update is distinct from the current playable version; game, app and catalog updates remain separate.
- Activity is target-first, with attention/current/recent groupings derived from actual records. A read-only retained-work account exposes facts before a separate cleanup decision. Join only by authoritative operation identity. Do not invent universal retry/resume/rollback actions.
- Saved-data backup, metadata export, manual recovery copy, checked restore and library copy-and-switch have distinct names, included/excluded content and consequences. Keep credential/external-file guidance complete. No new whole-library backup engine is promised.

## Major surface and journey coverage

| Family                                 | Intended experience and production owners                                                                                                                                                                          | Exercise                                                                                                                                                                                    |
| -------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Shell, Commands, help                  | Quiet four-destination shell; keyboard/controller regions and route/draft/focus history preserved. `App.tsx`, `Chrome.tsx`, existing app-shell/navigation hooks and `CommandPalette.tsx`.                          | Actual App wide/short/narrow/enlarged resize session, palette, shortcuts, detail return and Settings navigation.                                                                            |
| Library covers/rows                    | Shared retrieval/action semantics; distinct implementations; quiet ordinary status and explicit exceptions. `PortBrowser.tsx`, collection styles, existing identity/action/artwork/favorites/query owners.         | Actual App 12/60-entry mixed fixtures, both themes/views, duplicates/long/Unicode names, loading/failed/unknown/no-results/empty states, filter/reset/selection/bulk and exact Play target. |
| Discovery                              | One purpose and grouped catalog controls; supported routes, qualification and channels remain distinct. `PortBrowser.tsx`, browsing filters and projections.                                                       | Catalog search/filter/reset, declared support, discovery-to-detail/setup and back.                                                                                                          |
| Add games                              | Three understandable intentions with retained selected port/source and drafts. `AddGames.tsx`, `GameFileLibraries.tsx`, existing setup-review selection.                                                           | First-use and contextual Add; managed, folder, copy/external, BIOS/tool and unsupported-route counterexamples.                                                                              |
| Detail and requirements                | Compact identity/current action; current installation and requirements before less frequent management. `DetailPanel.tsx`, qualification, output, external and source controls.                                    | Ready/missing-source/runtime/BIOS/tool/unknown/staged/external fixtures, exact context return, keyboard disclosures and enlarged reading.                                                   |
| Source custody and saved locations     | Keep here/copy are ordinary choices; Move has its own consequences/approval. `SourceIntake.tsx`, `SourceDiscovery.tsx`, `SourceIdentity.tsx`, `SourceRemoval.tsx`, `GameFileSetupReviews.tsx`.                     | Recognized/ambiguous/unrecognized inputs, change/cancel/decline/stale-plan, separate native final approval, exact saved-location scope.                                                     |
| Installation copy and external folders | Copy is not registration; external maintenance remains with its owner. `AdoptionModal.tsx`, `ExternalRuntime.tsx`, existing Core projections.                                                                      | Detection/ambiguity/review/cancel/failure, eligible registration with shared-write facts, unsupported read-only diagnostic, unknown readiness preserving ownership.                         |
| Install/preparation/progress           | Consequences before confirmation; named running work and independent continue/cancel actions. `Preparation.tsx`, `InstallAction`, `OperationProgress.tsx`, `OperationCancellation.tsx`, existing invocation owner. | Two nondefault targets, running → leave → other entry/review → Activity, completion/current readiness, requested/settled cancellation and committed-refresh failure.                        |
| Game updates                           | Same immediate decision across surfaces; refreshed plan on disposition change. `GameUpdates.tsx`, `UpdateCenter.tsx`, detail/update hooks.                                                                         | No candidate/check, candidate install/download, staged versus active, saved future policy, late reviews, cancellation and failure/retry.                                                    |
| Application/catalog updates            | Separate trust owners and clear current decision. Existing application-update feature, `CatalogUpdates.tsx` and Settings.                                                                                          | Choice/check/no-candidate/downloaded/restart/held/failure/cancel and catalog provenance/custom-source review; no release promotion.                                                         |
| Activity, retained work and cleanup    | Target-first tasks, read-only facts, exact separate cleanup and truthful unknowns. `UpdateCenter.tsx`, `RecoveryReview.tsx`, `ActivityDiagnostic.tsx`, `FailureDetails.tsx`.                                       | Mixed current/attention/recent records, retained operation across another review/task, keep-files, exact cleanup scope/exclusions and no synthetic joins.                                   |
| Saved data and retained versions       | Visible owned scope/unknowns, backup/restore consequences and independent retained-version actions. Existing `BackupHistory`, `BackupReview`, removal and game-update feature owners.                              | Empty/failed/stale inventories, managed/external scope, create/restore/remove reviews, native decline and changed preimages.                                                                |
| Library storage/recovery/import        | Distinct metadata, manual copy, checked restore and copy-and-switch language. `LibraryRecovery.tsx`, `LibraryImport.tsx`, `LibraryMove.tsx`, startup recovery.                                                     | Contents/exclusions and full instructions, nonempty disposable review/round-trip where supported, old copy retained, startup resume/keep-original only when offered.                        |
| Settings and integrations              | Consistent restrained rows, category context and local draft/save/reset/validation feedback. `Chrome.tsx`, Appearance/size/language, source/tools, GitHub, Steam and support-bundle owners.                        | Every category, optional-account/device/token states, cancel/save/failure/reset, help/manual copy/OS handoffs and cross-navigation drafts.                                                  |
| Exceptional/shared states              | One local detailed failure account plus appropriate cross-navigation attention. Existing notices, pending-operation and refresh/subscription owners.                                                               | Loading/empty/unreadable/stale/unknown/committed outcomes, multiple independent tasks, keyboard menus/dialogs and live resize.                                                              |

Already-correct capabilities are retained for their task/domain value, not merely because tests pass. In particular: Core/Tauri authority, source/installation identity, scoped concurrency, trusted update activation, native consent, plan freshness, data protection and settled cancellation stay with their existing owners. This document describes design and exercise coverage; GitHub issues/Project remain the execution-status authority.

## Acceptance and evidence

### Reconciled surfaces retained deliberately

- The current Library action/identity projections, profile-local view preference, exact detail-return hooks, visibility-gated artwork cache and whole-image fitting remain. They preserve duplicate ports, current/staged versions, user artwork and browsing context; the redesign changes composition rather than duplicating their logic.
- Source intake, saved-location removal, installation-copy detection and external-folder controls retain their existing requirement-specific inputs and fresh-plan/native-consent boundaries. They already distinguish keeping, copying, moving, forgetting and unsupported registration. The common shell, quieter review surfaces and intention-led Add route connect them without a universal wizard.
- Backup inventories, restore/removal reviews, retained-version actions and storage controls retain their specialized consequences and eligibility. A generic maintenance dialog would hide material differences. Their shared row/control presentation is tightened, while the recovery guide now distinguishes saves, metadata, manual copy, checked restore and copy-and-switch explicitly.
- Application and catalog updates retain their separate trust, pending/restart and provenance owners. Application preferences now name the saved future default separately from the one-time check. Game-update choices and execution feedback are corrected independently.
- Existing account/device/token, Steam, tool-path, language, diagnostics/manual-copy and help functions remain in their task categories. Mounted panels preserve validation and unsaved drafts; common hierarchy, selection, focus and disclosure changes apply to them without a new settings store.
- Startup recovery remains independent of the normal Library because that Library may be unreadable. Its copied-file recovery choices remain capability-bound, and its own viewport scroll region keeps final actions reachable when enlarged.
- A caught display failure also has its own viewport scroll region. Reload precedes an optional diagnostic disclosure; full selectable diagnostic text stays in a bounded read-only field. This recovery surface does not claim that a task stopped or that reloading undoes its effects.

These are retained production workflows, not placeholders or future redesign slices. Their available acceptance evidence is recorded separately from implementation decisions.

One final integration PR covers the complete candidate. Use focused behavioral checks throughout and required exact-head gates at freeze. Production App captures use matched content/state/artwork/viewport/scale for before/after comparisons; isolated component captures are labeled separately. Inspect individual final renders and recapture material defects.

Check both themes, ordinary/short/wide desktops, browser text enlargement, 320 CSS-pixel reading, native sizing, text spacing, reduced motion, forced colors, names, keyboard/focus/selection and status announcements. Browser/AX/native/installed/physical-controller/actual screen-reader/real-file observations are distinct evidence classes. Record unavailable checks precisely without making them blockers for unrelated software work.

Primary guidance used for concrete decisions: [WCAG reflow](https://www.w3.org/WAI/WCAG22/Understanding/reflow.html), [APG dialog focus](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/), [Fluent dialog scope](https://fluent2.microsoft.design/components/web/react/core/dialog/usage), [wizard sequencing](https://www.nngroup.com/articles/wizards/). These inform judgment; they do not require a vendor layout or turn an informational notice into a modal task.

### Layout and task state refinements

Library keeps one named Readiness choice at every width. Above 20rem through 32rem
of query-area width, only its decorative prefix is omitted; its accessible label
remains. Below 42rem, navigation uses a compact current-destination header and a
named Base UI Dialog sheet. The existing Commands trigger shares that header
without a duplicate or second toolbar row. The full desktop sidebar and icon rail
remain at desktop widths; resize closes the sheet and restores focus to the
visible destination.
Narrow collection art is capped at 160 CSS pixels; scrolling remains intentional.
Activity rows keep one keyed parent across attention/running/recent grouping so
settlement preserves focus and open diagnostics.

Shared fields use Base UI Field/Fieldset associations, external labels, bounded
wide controls and stacked narrow layouts. Field errors represent a specific
validation result; operation failures remain separate notices. Required theme
selection uses controlled radios, and shared checkboxes retain full label hit areas.
Add games uses an editable Combobox keyed by port ID; search text and the selected
port remain distinct drafts, including a selected port outside filtered results.

Settings uses open rows separated by rules. Wide layouts place an 11.875rem category
column beside a reading column bounded at 47.5rem; below 65rem the categories form
one horizontally scrollable strip. All eight panels stay mounted to preserve
drafts and operations. Category focus reveals the selected heading and its outline
below any sticky category strip, scrolling the existing workspace only as far as needed.

Every production dialog selects its initial field, review heading or safe action
through Base UI initialFocus. The old autofocus markers have no remaining role.
Activity uses mounted Tabs for related task/update panels and reflows timestamps
below their target at narrow widths. Supplemental tooltips preserve accessible
names and existing descriptions. The latest newly settled successful invocation
gets one dismissible Notice; repeat state updates and dismissals do not replay
older completions. Persistent failures and Activity remain authoritative.

Caught render errors have a bounded scroll owner, an early Reload action and
disclosed read-only diagnostics. Error/report identity is preserved; diagnostics
can be scrolled and copied with pointer or keyboard at narrow/enlarged sizes.

Game-update entries keep identity, versions and independent actions inside one
bounded panel. Their facts reflow against the entry's effective width. Activation
reviews show the returned saves/settings location, preserve specific external
notices, and say that keeping an old game version is separate from a save backup;
this review has no save-compatibility assessment. Saved candidates use keeping
language instead of inventing another download.

## Library and detail refinement (22 October 2026)

Library uses one named Readiness picker at every width. Favorites remains an
independent toggle; Filters retains declared dimensions, active chips and reset.
Add games sits beside the Library heading. Scoped Collection commands and the
cover/row choice share the retrieval toolbar. Compact layouts display Rows while
retaining the full Compact rows accessible name. Inactive Favorites and view
choices use quiet controls; selection preserves ordinary font weight and width,
with blue fill and an underline distinct from the gold focus outline. Core projections,
counts, filtering, Steam selection scope and browsing-return owners are unchanged.

Ready text and its check use the semantic success foreground in covers, rows and
detail. Warning, downloaded-update, primary Play, selection and focus retain their
own roles. Whole-image cover limits are 220px ordinarily, 180px when the viewport
is at most 800px high, and 160px at most 680px high. Existing effective-width and
enlargement rules still apply; essential text does not shrink to fit the artwork.

Detail keeps identity and the dominant action first. Hero identity copy uses a
content-sized opaque elevated surface; artwork remains visible outside the copy
and absent artwork does not change its legibility. Matching selected/installed
channels share a Release channel fact; differing channels remain explicit separate
facts. Check for updates is secondary to the game action. The optional future
install-folder editor is disclosed without unmounting its draft/review owner.
Artwork selection and the optional large detail preview live inside Change artwork.
Requirements, backups, retained versions, source tools, qualification, diagnostics
and native plan/consent owners remain available through their existing routes.

Preparation reviews retain full selectable source/install paths and version,
minimum-space uncertainty, activation/rollback consequences and retained-work
facts before confirmation. Short lists replace repeated paragraphs. The running
view, Continue browsing, cancellation, review digest and completion ownership
remain with their existing operation owners. Other route-specific reviews keep
their distinct production contracts.

Interactive development scenarios mount the actual App in a viewport-bound root,
using the production scroll model: the workspace at desktop widths, the document at narrow widths. Review controls collapse into a
small labeled demo desk. `embed=1` hides that desk for a comparison whose parent
must label the simulation; reset and journey changes preserve embedded mode.
Static previews remain inert. Browser fixtures do not establish native, packaged,
real-game, screen-reader or physical-controller acceptance.

## v58 presentation and identity

Discover uses explicit reviewed original-game IDs; absent or ambiguous metadata
keeps projects separate. Counts distinguish known game groups from ungrouped
projects and matching ports. Source-edition systems and target operating systems
are independent facets, joined with every offered Stable/Beta/Rolling channel on
the same eligible port/context. Preview remains the Beta display label.
Contained 2:3 frames stay independent of text height; neighboring cards share
identity, metadata, observation and action bands. Facet choices wrap at natural
widths without stretching to match adjacent groups.

One Filters panel preserves advanced production predicates, active removable
chips and search-preserving Clear. Library keeps exact installation identities,
one compact recent-play strip, existing favorites and host-persisted collections,
hiding and Saved choices. Hiding affects Library; Discover retains the complete
accepted catalog/listing/pending union. Organization writes preserve unknown
records, use canonical library identity and compare revisions within the existing
atomic 64 KiB host preference boundary.

Game Detail keeps the original game, selected port, installation, version,
readiness and primary play or setup action in its header. Overview shows the
game artwork and credits. The other sections use a compact header with the
same identity and actions. A labeled section selector replaces the tab row in
narrow detail panes and uses the same destinations. Game files shows current
requirements and file controls directly. Mods and Game settings each use the active managed
installation. The detail sections stay mounted while the player switches
between tasks. Saves & backups puts effective coverage and current actions
before the history.

Add games owns scan progress, matches, setup reviews and batch installation.
Settings → Game files keeps saved folders, source health, DAT references and
disc tools together. Its scan link opens the active or recorded scan in Add
games and returns to the same Settings action. A game’s Game files section
continues to use the exact port and library generation for checks and relinking.

Discover uses the original-game grouping identity. The chooser shows setup and
file requirements, the comparison basis, freshness, and applicable report
summaries before individual reports. Comparison settings and detailed reports
remain available.

The recent strip uses actual successful launch history and Core launch eligibility.
Dedicated immutable update acquisition owns a bounded archive journal and can
coexist with an eligible launch. Generic update/preparation, Apply and other file
work retain their exclusive Core locks. Downloaded archive, prepared staged
runtime and active installation remain separate; later preparation or Apply needs
a fresh review. React compatibility tags identify the permanent acquisition API,
never an inferred progress phase. The reviewed external-to-managed transition
creates and activates through its existing atomic owner; no pretend prepared-copy
or return transition is displayed. Native, browser and real-file acceptance remain
distinct, and live integration completion/evidence belongs to #3725.

### Full-app prototype composition

Collections are exposed in the desktop sidebar with the same ephemeral selection
owner used by the compact picker. Settings includes a Controls category derived
from the real keyboard registry and existing controller navigation; Steam uses
the single-installation dialog for one eligible target and the batch owner for
multiple targets. The implementation must not imply unsupported native toggles.

Add games presents distinct intake routes without a fabricated fixed step count.
Selected preparation identity comes from the existing task owner. Detail notices,
version comparisons, backup summaries, gallery stages and management rows share
the prototype composition while preserving their independent operational owners.
A downloaded candidate keeps the current installation playable when Core permits
it; presentation never turns a download into consent to apply it.

Renderer comparison fixtures document visual behavior only. Native setup, launch,
update, restore, Steam and interface-size acceptance require their maintained
production checks; a diagnostic fixture is not evidence of successful native work.
