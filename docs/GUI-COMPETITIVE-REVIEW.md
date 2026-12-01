# GUI competitive review

> Current-landscape note — December 1, 2026: the
> [December 1 competitive landscape refresh](#competitive-landscape-refresh-2026-12-01)
> supersedes the Quiver-only baselines below for current comparisons. It covers
> Quiver Launcher 4.0.0, RecompLauncher 0.90 Beta 70 and Decomp Buddy 0.34.5.
> Earlier sections remain dated history.

> Current-contract note — November 4, 2026: this is the retained September 1
> assessment. Its implemented-polish list records that historical baseline,
> including the former slash shortcut and Update Center wording. Current search
> uses Ctrl/Command+F in its searchable view; Ctrl/Command+K opens the palette.
> Library / Discover / Activity / Settings and current component behavior are
> specified in [DESIGN-SYSTEM.md](DESIGN-SYSTEM.md) and
> [the current composition contract](INTEGRATED-UI-DESIGN.md). The former
> [implementation contract](UI-UX-IMPLEMENTATION.md) remains historical. Historical
> observations below are preserved, not instructions to restore retired behavior.

This review captures the 2026-09-01 product baseline for Portcove's desktop experience. It uses the direct upstreams at the following inspected commits rather than screenshots or claims copied through a third-party catalog:

- [GithubLauncher](https://github.com/SirDiabo/GithubLauncher) at `6e62a967cb37a2106b0420dc47375ee83cac41d3`
- [Quiver Launcher](https://github.com/tgeorgiadis/quiver-launcher) at `ff1c4efd72c15c9de39007acc8169fbdec5dbc43`
- [RetComM Launcher](https://github.com/TechnicallyComputers/RetComM-Launcher) at `4a30d0615ddbf71c9c62c3bce1e3b6163e42a1bd`

The goal is not visual imitation. Each competitor solves a different part of the launcher problem well; Portcove should combine the best interaction lessons with its stricter release, source, rollback, and automation contracts.

## What the competitors establish

| Product          | Strongest interaction ideas                                                                                                                                                                    | Product pressure on Portcove                                                                                                               |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| GithubLauncher   | Immediate cover-led library, a prominent Continue action, direct download/play affordances, installed filtering, multiple layout presets, and a deliberately short first-run path.             | A launcher must answer “what can I play?” before explaining how it manages releases.                                                       |
| Quiver Launcher  | Search and tag filtering, a community catalog review flow, manual app adoption, visible update badges, mods, top-bar utilities, and explicit keyboard/controller hints.                        | A larger catalog needs fast retrieval and power features that do not bury the basic play loop.                                             |
| RetComM Launcher | Persistent build/queue state, background work, platform shelves, selected-game readiness, ROM/BIOS import, storage-root selection, save/controller management, and detailed disc verification. | Long-running or source-heavy workflows need visible progress, precise readiness, and a useful next action instead of generic failure text. |

The common weakness is density: as catalog, mod, source, build, and settings features accumulate, repository-shaped controls can compete with the game the user intended to launch. Portcove should keep advanced controls available without making them the default reading order.

## Portcove's differentiator

Portcove's GUI should be the clearest view of a stronger underlying contract:

1. **Readiness first.** Every installed card distinguishes a launch-ready port, a missing original source or BIOS, one-time upstream setup, and a staged update.
2. **One primary action.** Play or Install owns the detail surface. Release channels, policies, verification, rollback, and removal remain one deliberate disclosure away.
3. **Trust is visible.** Checksum-qualified releases, local-only source handling, retained rollback, automated qualification, and hands-on evidence are product information rather than hidden implementation details.
4. **Background work is legible.** The Update Center and operation layer own progress and failures; cards stay scannable.
5. **Controller navigation follows space.** D-pad, stick, and arrow input move in the direction the interface is laid out instead of following source order.
6. **The CLI remains the engine.** Playnite, LaunchBox, RetroBat, Batocera, EmuDeck, scripts, and future frontends receive the same lifecycle behavior without scraping GUI state.

## Implemented polish slices

- Library readiness summary for launch-ready, setup-pending, source-blocked, and staged installs.
- Library-specific Ready and Needs setup filters; catalog-specific release-channel filters.
- Art-directed deterministic cards with clearer title, channel, platform, version, and next-action hierarchy while a provenance-safe artwork pipeline remains pending.
- A readiness banner and dominant Play/Install action in the detail drawer.
- Advanced disclosure for release channels, update policy, source replacement, qualification evidence, verification, rollback, and removal.
- Spatial D-pad, analog-stick, and keyboard-arrow focus movement.
- Controller B and keyboard Escape share the same predictable Back behavior.
- Search expanded to project names, summaries, IDs, adapters, and platform identifiers.
- A service-owned readiness contract keeps cards and third-party consumers from inferring launchability from install presence alone.
- Continue is driven by successful process exits shared by the CLI and desktop app; failed starts and non-zero exits never become recent-play history. On Windows the same history fills a "Recently played" taskbar jump-list category whose entries reuse the Continue launch path ([recently played shortcuts](ARCHITECTURE.md#recently-played-shortcuts)).
- The Update Center includes a durable recent-activity ledger for update checks, installs, updates, policy runs, verification, activation, rollback, adoption, removal, source registration, and failures. It reads the same typed core records exposed to external CLI frontends instead of maintaining a GUI-only queue. Long desktop operations refresh the ledger after they begin; port activity opens the relevant detail panel, source activity opens source recovery, and a record still marked running after 24 hours is presented as unfinished without rewriting shared history.
- Successful update checks persist through the Rust core, so CLI checks, desktop restarts, the sidebar badge, catalog cards, and the Update Center share one timestamped view. Version and channel guards suppress stale badges after activation or channel changes.
- Settings groups every missing game source and BIOS required by installed ports, identifies each dependent game and role, and launches the profile-correct file, folder, or ZIP picker. Registration still passes through the same exact core validation and local-only source contract.
- Source-dependent installs remain disabled until every required game source and BIOS has a selected or registered path, replacing a predictable core rejection with an explicit prerequisite. Ports without source requirements stay one-click installable.
- Installation now has an explicit on-demand review step instead of resolving every catalog card in the background. It shows the selected release, verified local reuse or upstream download size, and available volume capacity; a download that cannot fit even its compressed asset is blocked before work starts. The core uses the same plan states and reuses matching staged or retained verified releases instead of downloading them again.
- Settings reads the core storage summary and shows the selected library path plus available containing-volume capacity. The same raw byte counts are available to external frontends through `storage`.
- Port details show the canonical persistent-data root supplied by core status and can open that exact root through a port-ID-scoped desktop command, while `paths` exposes the root and every managed version root to external launchers and backup tools. The GUI does not imply that a particular filename is always the save; backing up the whole root preserves each upstream's reviewed saves, configuration, bindings, mods, and generated state.
- Installed-port maintenance lists recent verified persistent-data snapshots and can create, restore, or delete one through the same core contract as the CLI. Restore and deletion require explicit native confirmation; restore verifies the snapshot before mutation and creates a safety backup of current data. Every outcome appears in shared activity.
- The application shell now uses one semantic N64-inspired dark/light design system, compact typography and geometry, a coherent Lucide icon language, tactile state transitions, a gold focus vocabulary, and a restrained four-color brand motif.
- A searchable `Ctrl/Cmd+K` command palette bridges GUI navigation and operational actions. `Ctrl/Cmd+1–4` navigates the stable shell and `/` focuses catalog search without interfering with fields or dialogs.
- Port details expose the canonical install or launch CLI invocation for copy, keeping terminology and behavior continuous for scripts and external frontends.
- Errors lead with a human explanation and offer copyable details; operations present honest determinate counts when known and descriptive indeterminate stages when not.
- Empty, loading, settings, update, source-health, and detail states now explain context and next action instead of displaying generic placeholders.
- Shared focus trapping, Escape behavior, focus restoration, reduced motion, semantic status labels, and responsive desktop breakpoints make the Tauri interface resilient without turning it into a mobile layout.
- The long-term design, component, and product-vocabulary contract is recorded in [DESIGN-SYSTEM.md](DESIGN-SYSTEM.md).

## Superseded Public beta implementation choice — 2026-09-17

This is a planning decision, not an implemented-polish claim. Reinspection at
main `ad7ed2f2bc1a3f6c86eb6f74c87b02a4c008e159` found a strong semantic theme
and mature interaction surfaces, but presentation still concentrated in a
3,765-nonblank-line global stylesheet and theme validation limited to that file. No newer
issue already owned visual-polish or styling-architecture modernization.

The finite [#917](https://github.com/boburning/portcove/issues/917) outcome keeps
the established alternate-1997-console-studio direction while making the
desktop calmer and more launcher-like: artwork/title/readiness/action lead;
cards shed equal-weight badge noise; sidebar and recurring headers become quieter;
ordinary spacing and depth follow one hierarchy; detail emphasizes one action;
Settings gains scalable logical groups; motion stays tactile and reduced-motion
safe; typography becomes deterministic and offline; and static loading geometry
prevents layout jumps without shimmer.

The 2026-09-17 choice of native CSS plus incremental CSS Modules and no CSS
framework is historical. The owner superseded it on 2026-09-19 with the finite
[#917](https://github.com/boburning/portcove/issues/917) official shadcn/ui Base
UI, Tailwind, semantic-variable, and custom Portcove theme direction. The visual
findings and restrained artwork-first direction remain useful; the former stack
comparison is not an active instruction and should not be reopened absent a
concrete compatibility blocker.

The approved migration checks in only the needed official component source,
starts from the compact Nova style, retains Lucide and React/Vite/Tauri, and uses
a small hierarchy of shared controls, reusable interface patterns, and
feature-owned product components. It still excludes Sass, CSS-in-JS, gradients,
glow, blur-heavy surfaces, ornamental retro effects, Steam imitation, brand
redesign, a second cache/policy backend, and a custom component registry.

#917 is the Required Public beta child; its organizational parent relationship
does not make #200 closure a beta prerequisite. #206 continues to own information
architecture and interaction behavior; #203 owns wording/formatting/safe unknowns;
#208/#527 own artwork/provider facts; semantic domain owners own readiness,
updates, storage, source, recovery, and support state; #29/#44/#47 retain their
input, minimum-width, physical, and intrinsic human qualification. Visual code
renders those authorities and does not become another source of truth.

## Follow-on slices at the 2026-09-01 baseline

These are intentionally separate from this pass because they require new product data or backend contracts:

- A provenance-recorded artwork model with deterministic local fallback art. Do not scrape or redistribute box art without a reviewed license/source field.
- Resumable background jobs, pause/cancel semantics, and crash recovery if a later workflow needs work that must survive process exit; the current durable ledger records truthfully completed, failed, and still-running operations without pretending they are resumable.
- Optional install-root selection after multi-root placement and free-space policy are defined in the core.
- Mod discovery only after package integrity, ownership, conflict, and update semantics are modeled; it is not a decorative GUI feature.

## PortForge evidence — 2026-09-08

This bounded source and release review informs player workflows, not code or
artwork reuse. Inspected revisions:

- [PortForge app](https://github.com/zamiba/portforge-app/tree/a91f2ed5879753ef2b61d36d12b07477a7ca9ea7)
  at `a91f2ed5879753ef2b61d36d12b07477a7ca9ea7`.
- [MediaItems catalog](https://github.com/zamiba/portforge-mediaitems/tree/a721d8abd27552a38513bcc21eebfa6ff6ab8121)
  at `a721d8abd27552a38513bcc21eebfa6ff6ab8121`.
- [Forge engine](https://github.com/zamiba/forge/tree/5030b6d49e60aed79dfa56fa9b9622717932bd54)
  at `5030b6d49e60aed79dfa56fa9b9622717932bd54`; the inspected app declares
  Forge `v0.0.3-alpha`, so current engine source is not automatically evidence
  for every shipped app behavior.

The app's [v0.2.0-alpha release](https://github.com/zamiba/portforge-app/releases/tag/v0.2.0-alpha)
was published on September 7 with Windows, Linux and macOS assets. Its tag
resolves to `fd489ca2bb6a5acea6d1d60dc1aca06d45977b00`, distinct from inspected
main. Release notes and assets establish publication, not tested functionality
on those platforms. No application, recipe or game was run in this review.

| Finding                                       | Inspected implementation evidence                                                                                                                                            | Portcove disposition                                                                                                                                                                                |
| --------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Separately refreshed catalog                  | `app.go::SyncMediaItems` fetches the MediaItems archive, updates local metadata and rebuilds the index.                                                                      | Reinforces #245/#397/#398/#246. Metadata refresh does not prove autonomous upstream observation, protected acceptance or exact publication. Format 1 still cannot deliver new Portcove definitions. |
| File-first and catalog-relevant ROM discovery | `SelectROMFiles`, `GetROMLibrary`, ROM indexing and the ROMs surface expose multiple files, requirements and owned inputs.                                                   | #244 extends completed #36/#180 inspection and #37 intake. Keep source compatibility separate from operation readiness and preserve explicit registration/import.                                   |
| Covers and detail imagery                     | `thumbs.go` creates display-sized cached images; cards and details separate artwork from titles/status.                                                                      | #208/#206 own reviewed/local artwork, bounded decoding/cache behavior, attribution, accessible fallbacks and stable geometry. Competitor cache behavior is not a Portcove resource-safety proof.    |
| Configurable preparation                      | Forge argument/dependency checks and MediaItems build specifications describe options, ordered preparation and declared targets.                                             | #31 proves one useful typed preparation choice through shared core contracts. No unrestricted recipe runner, engine rewrite or cross-compilation claim follows.                                     |
| Defaults and named executables                | `app.go` resolves a declared default version; `GameDetail.vue` presents versions and additional executables.                                                                 | #206/#208 clarify current/default/recommended/installed states. #31 covers validated alternatives when needed by its bounded proof; #40 historical selection and #250 profiles remain separate.     |
| Storage and failed work                       | Storage source/tests expose unavailable locations; `App.vue` retains a bounded visible log and install banner, while `GameDetail.vue` points to `install.log` after failure. | Preserve #38 storage evidence; #206/#202/#203/#204 own visibility, phase wording, diagnostics and accurate recovery actions. No full #248 scheduler prerequisite.                                   |
| Local duration                                | `LaunchVersion` measures elapsed time around the child and adds it to `TotalPlaySeconds`; details display that counter.                                                      | #521 is an optional shared-session follow-on to completed #21. Observed process duration is not active gameplay; unknown/crashed/suspended accounting needs explicit semantics.                     |

The inspected PortForge catalog contains nine `VideoGameFanPort` records. Exact recipe
upstreams reconcile seven to existing owners: Ghostship #53, re:Blue #56, Ship
of Harkinian #58, SpaghettiKart #60, Starship #61, Banjo: Recompiled #65 and
Gen1Recomp #98. Different display names do not establish missing ports.
Only the following two independent implementations needed new intake:

- **Render96 (#519):** the recipe uses Render96ex
  `cd02b8886e0a0498c23b0c1f1e58f0b7c70ccc66`, a Linux source build, optional
  SM64-Reloaded textures and ModelPack 3.25. Direct
  [Render96ex source](https://github.com/Render96/Render96ex/tree/48da5c491c8abfb2f5192b59278c1c269411e533)
  exposes build/backend choices and `--savepath`. Toolchain acquisition,
  generated versus persistent data, content rights and update behavior remain
  research. The ModelPack asset API returned no digest; computing one locally
  would not establish its initial trust. This is a candidate proof, not #31's
  required title or a new support claim.
- **Super Mario Bros. Remastered (#520):** exact upstream is
  [JHDev2006/Super-Mario-Bros.-Remastered-Public](https://github.com/JHDev2006/Super-Mario-Bros.-Remastered-Public/tree/f379a3257ef1cf89cf4bf911f40c9262447da2c6).
  The recipe offers 1.0.2/1.1 RC4, while direct releases already include
  [1.1-stable](https://github.com/JHDev2006/Super-Mario-Bros.-Remastered-Public/releases/tag/1.1-stable).
  RC4/RC5 API records have `prerelease=false`, requiring a deliberate channel
  policy. Current source expects `portable.txt` beside the executable and
  otherwise may fall back to `user://`; the Windows recipe puts it in `config/`.
  The ROM validator hashes Base64 text of a header-stripped bounded input,
  not the whole ROM bytes. Selected-release layout, identity, portable fallback
  and persistent-data behavior need proof before admission.

For **re:Blue (#56)**, the catalog names three required discs with per-disc
alternatives and Windows normal/Vulkan executables. That does not prove safe
region/revision mixing, isolated setup, shared registration, self-copy/relaunch
or save ownership. Preserve existing operational holds while investigating a
finite isolated or partial-management route; a safe local route need not await
a special upstream release, and partial management is not full support.

PortForge's MediaItems catalog is a future bounded discovery source under #177,
with exact source revisions, canonical deduplication and explicit access gaps.
It receives no admission or publication authority. Its artwork rights notice
does not authorize redistribution by Portcove. The applied planning decisions
and review belong to [#518](https://github.com/boburning/portcove/issues/518);
current scheduling remains solely in the live Project. Alpha 2's package handoff
and existing Required commitments are preserved. These observations add no
product implementation, catalog admission or qualification evidence.

## Quiver evidence refresh — 2026-09-21

This refresh is a bounded official-source, release, and catalog review. No
Quiver build was installed or executed, and no runtime, gameplay, save-load,
controller, platform-qualification, or comparative-usability result is claimed.

- [Quiver Launcher v3.4.5](https://github.com/tgeorgiadis/quiver-launcher/releases/tag/v3.4.5)
  was published on September 21 and resolves to
  `425506283e453fcea2e1c8176d6aa965e4b16177`. Its release notes provide Windows
  portable, Linux x64/ARM64 AppImage, and Android packages while describing
  macOS signing as work in progress. They also document local-library loading
  without waiting for network refresh, saved version information, shared
  platform indexing, and prioritized foreground release actions.
- The current [launcher source at that tag](https://github.com/tgeorgiadis/quiver-launcher/tree/425506283e453fcea2e1c8176d6aa965e4b16177)
  documents catalog review/subscription, manual entries, GitHub/GitLab release
  selection and updates, portable library data and backups, provider-backed mod
  workflows, and controller-oriented interaction tests. Source and test presence
  establish implemented intent, not successful operation on every package or
  device.
- The official [community catalog at
  `4d944bed`](https://github.com/tgeorgiadis/quiver-community-app-catalog/tree/4d944bed5181aee6f822d5cbdb2707cb37fc8728)
  contains 165 entries across Nintendo (82), PlayStation (47), Xbox (26), and
  Other Platforms (10), representing 162 distinct repository values. These
  counts describe that pinned catalog snapshot; they do not establish distinct
  original games, independent implementations, supported platforms, integrity,
  readiness, qualification, or gameplay parity.

The overlap is broader than release downloading: catalog discovery and
freshness, local-library continuity, version selection, mods, migration,
controller use, and platform availability all require explicit comparison.
Portcove's response remains outcome-owned rather than competitor-owned:
connected-folder discovery and selected setup stay in #244; ongoing intent and
automation in #965/#966; catalog delivery in #246; adoption in #249; managed
profiles and provider-backed mods in #250/#262; player-ready Playnite and Steam
integration in #910/#292; and reproducible comparative measurement in #255 and
its finite [engineering-protocol child #1042](https://github.com/boburning/portcove/issues/1042).

The comparison protocol must report distinct games and implementations, exact
OS/architecture/channel scope, task effort and waiting, preservation/recovery
outcomes, and end-to-end availability phases. Catalog entries, source tests, and
completed internal issues are evidence inputs, not proof that a new player can
get a game running or preserve progress more easily. Claims remain bounded to
the exact builds, tasks, environments, and evidence categories observed.

## Competitive landscape refresh (2026-12-01)

This refresh replaces the Quiver-only baselines above for current comparisons.
It is a source, release and public-catalog review. No competitor or Portcove
build was installed or run. No gameplay, save-load, controller, packaging or
usability result is claimed for any product. Rows marked _not found_ come from
targeted source searches, so they are not proof that a feature is absent.

### Inspected revisions

| Product         | Release inspected                                                                                                                | Release commit | License and model                                                                                                                                                          |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------- | -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Portcove        | Nightly Preview `nightly-0.1.0-preview.28` (Dec 1, 20:26:45Z); Preview 27 (`24b4eb4462`, Nov 30) is the previous pinned baseline | `b1b91ffc22`   | MIT/Apache-2.0. No account, no telemetry. Main inspected at `c87598f76a`.                                                                                                  |
| Quiver Launcher | `v4.0.0` (Dec 1; first stable of the rebuilt app)                                                                                | `a242f39772`   | BSL 1.1, each version MIT one year after release. Optional account. Official builds send usage data on an opt-out basis; the EU, UK and Switzerland require prior consent. |
| RecompLauncher  | `v0.90.0-beta.70` (Nov 28; every release a prerelease)                                                                           | `ba3954c28d`   | GPL-3.0. Optional account for cloud saves and play time. Usage stats only after a first-run prompt.                                                                        |
| Decomp Buddy    | `v0.34.5` (Nov 29)                                                                                                               | `7b91318a6b`   | GPL-3.0. No account. Optional bring-your-own-key AI. Mirrors listed artifacts where it holds them.                                                                         |

Portcove has no stable or beta release. Its Nightly Previews (Preview 28 published December 1, after this review began) ship Windows
x86-64, Linux x86-64 AppImage and universal macOS desktops, plus CLI archives
for Windows, Linux and both macOS architectures. Two scopes apply and should be read separately. The **initial qualified beta
support scope** is Windows-first: the governance and quality maturity profile
and [#921](https://github.com/boburning/portcove/issues/921)'s October 30
Windows-only acceptance. The **published artifact and acceptance matrix** is
multi-platform: the owner's
[November 13 release model](https://github.com/boburning/portcove/issues/534#issuecomment-6864263340)
and the [November 15 #921 clarification](https://github.com/boburning/portcove/issues/921#issuecomment-6897293852)
keep a tagged Windows x86-64, Linux x86-64 (AppImage) and experimental macOS
release, each Beta-supported only with its own install, update and
save-preservation evidence. `docs/DELIVERY.md` carries the multi-platform
wording. Those later obligations remain in force. Whether the first beta
_claims_ Linux support, or only publishes Linux artifacts, is unresolved and
belongs to the owner on #921.

### Normalized catalog counts

Snapshots were taken on December 1, 2026:

- Portcove: `crates/portcove-core/catalog/{catalog,listings}.json` at main
  `c87598f76a`. The Preview 28 (`b1b91ffc22`) catalog and listing files are byte-identical to that main revision. The Preview 27 release commit `24b4eb4462` has 3,110 listings
  (2,207 game IDs), 480 definitions (411 game IDs), the same 357 managed
  definitions (316 game IDs) and 123 user-prepared routes.
- Quiver: the paginated `api.quiverlauncher.com/api/v1/apps` API, all 28 pages,
  retrieved at about 20:00:27Z.
- RecompLauncher: `recomplauncher.com/pc-catalog.json`, retrieved at about
  20:00:51Z (its own `updated` field reads 19:59:54Z). A separate owner snapshot
  at 20:19:07Z counted 623 Easy Setup entries (344 developer, 279 launcher), so
  this figure moves between observations.
- Decomp Buddy: `tanookistudios.com/decomp-buddy/catalog.json`, retrieved at
  about 20:01:13Z (its `generatedAt` field reads 17:53:09Z). The endpoint has
  since returned HTTP 403 to an independent reviewer, so these figures have not
  been reproduced.

Portcove game counts are distinct non-null `original_game.id` values; records
without an ID are not counted as a game. Quiver's figure counts distinct
`games[].id` across every entry type (its v4 schema allows several games per
project); its legacy primary `gameId` gives 1,852. RecompLauncher and Decomp
Buddy publish no game identity, so their figures are raw title strings. These
rules are not comparable with one another, and none is a canonical game census.

| Measure                                      | Portcove                                                                                                                              | Quiver 4                                           | RecompLauncher                                                     | Decomp Buddy                                           |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------- | ------------------------------------------------------------------ | ------------------------------------------------------ |
| Entries                                      | 3,152 listings; 512 definitions                                                                                                       | 2,766 (2,503 ports, plus games, tools, emulators)  | 2,284                                                              | 5,308                                                  |
| Distinct games (as each catalog labels them) | 2,234 game IDs listed; 436 with a definition                                                                                          | 1,924 `games[].id` (1,854 for ports only)          | 1,771 raw game-name strings (1,764 trimmed and casefolded)         | 4,599 raw title strings                                |
| Install metadata (completion unknown)        | 357 managed definitions (316 game IDs): 171 portable packages, 119 PSX recompilations, 44 portable recompilations and 23 other routes | Release version or asset selector on 2,758 entries | Release data on 2,257 entries                                      | A published plan for all 5,308                         |
| Registration only (player prepares runtime)  | 155 generated user-prepared routes                                                                                                    | Add any program or folder                          | Adopt an existing install                                          | Adopt an existing install (`game:adopt`)               |
| Prepares the player's own game files         | Per definition source profiles; 201 with a game source and 102 with BIOS                                                              | `setupFiles` on 439 entries                        | Easy Setup on 624 at 20:00:51Z (345 by developer, 279 by launcher) | Easy Setup on 2,070                                    |
| Recent intake                                | Reviewed admission                                                                                                                    | Not measured                                       | 1,467 added since November 1                                       | 2,751 listed since November 1; 892 uploaded by its bot |

Competitor counts are listing entries and recipe metadata, not verified playable integrations. A version, asset selector or published plan does not establish downloadable bytes, lawful originals, platform fit, successful preparation or first play, so install completion is unknown for every competitor row. Game-name counts are raw catalog strings, not a canonical census of distinct games.
Many recent competitor additions are automated, and Quiver labels 1,798 entries
as AI-generated or AI-assisted. Portcove's 357 managed definitions are the only
figure here that implies Portcove-reviewed package identity, setup and launch
contracts. Even so, they are Cataloged, not Supported, and not all are
immediately installable: five carry acquisition holds with differing scopes.
Of the 357, 267 declare Portcove-managed saved data and 90 keep external
ownership. The structured `source_catalog.qualification` collection holds 43
records across 17 ports, all Windows x86-64: 18 structural passes, 21 automated
lifecycle passes and 4 known failures, none tagged `hands_on`. The legacy
tested-platform arrays (53 Windows x86-64 definitions) and issue receipts are
separate evidence, not exact-build physical proof.

### Feature matrix

Portcove status: **Preview** means it is available in `nightly-0.1.0-preview.27`
and therefore in Preview 28. Core lifecycle, CLI, profile and Playnite
foundations were present in Preview 27; later provider and Desktop mod UI work,
such as provider mod descriptions ([#9774](https://github.com/boburning/portcove/pull/9774), first in Preview 28), has its own release boundary.
**Scoped** means available only for the named ports or contracts. **Open** means
it is planned on the named issue. The competitor columns record what their
inspected source implements, and the Packages and Linux ARM64 rows record each
release's published assets. Decomp Buddy's `v0.34.5` tag points to
`7b91318a6b`, whose `package.json` still reads 0.34.4; the later main commit
`7a41e3e59c` is its 0.34.5 source update. The files cited here are unchanged
between them, but neither the tag nor the release proves that the binaries were
built from either commit.

| Capability                            | Portcove                                                                                                                                                                                                                                       | Quiver 4.0.0                                                                                              | RecompLauncher beta 70                                                                                                | Decomp Buddy 0.34.5                                                                                                                                                                |
| ------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Download integrity                    | Preview: reviewed SHA-256 identity and signed catalog metadata (TUF)                                                                                                                                                                           | Checksums recorded by the site; updates offered after a 48-hour wait by default (changeable)              | GitHub asset digest                                                                                                   | Mirrored artifacts with checksum and malware-scan gates; coverage and scan completion vary (source-only plans have no binary, and fast-track listings can precede a finished scan) |
| Staged, atomic update                 | Preview: staged activation, journaled recovery                                                                                                                                                                                                 | Activation merges into the live directory; no activation journal found                                    | `swap.rs` journals the old and new trees and recovers an interrupted swap                                             | Stages extraction, then merges; no durable activation journal found                                                                                                                |
| Rollback and retained versions        | Preview: retained builds protected by profile references; Default keeps up to 16                                                                                                                                                               | Roll back by reinstalling an older release (cached or re-downloaded)                                      | Previous tree removed after a successful swap; older versions can be re-downloaded and kept side by side              | Keep the last 1–2 versions; one-click roll back                                                                                                                                    |
| Automatic save backup before update   | Preview for the 267 definitions that declare Portcove-managed saved data; a failed snapshot stops the change; `external-user-owned` roots excluded by contract                                                                                 | Before update, uninstall and after play (failure behavior not inspected)                                  | Attempted before every update; in the inspected path, failure does not stop the update                                | Attempted before every update; in the inspected path, failure does not stop the update                                                                                             |
| Save locations covered                | Declared persistent paths                                                                                                                                                                                                                      | Catalog paths, player choice and paths observed while running                                             | Developer manifest, catalog or player choice                                                                          | Plan facts taken from each project's README                                                                                                                                        |
| Cross-device saves                    | Scoped: one contract (Ship of Harkinian 9.3.1), file and folder transport                                                                                                                                                                      | Account cloud and any sync folder for all backed-up apps                                                  | Account cloud (5 copies, 300 MB); custom backup folder for NAS or Dropbox use                                         | User-chosen sync folder (`savesync.js`), no server                                                                                                                                 |
| Reproducible mod profiles             | Preview: immutable revisions bound to build, originals, mods and saves; 5 ports declare a loader                                                                                                                                               | Not found                                                                                                 | Not found                                                                                                             | Not found                                                                                                                                                                          |
| GameBanana / Thunderstore             | Scoped: 2 provider-bound ports                                                                                                                                                                                                                 | Both, 21 entries declare mods                                                                             | Both (`mods.rs`, `gamebanana.rs`)                                                                                     | Both (`src/main/mods.js`)                                                                                                                                                          |
| Find originals in Steam, GOG or Epic  | Preview: store-location suggestions and reviewed selected-game mappings (`store_install.rs`, `StoreInstallChoices.tsx`); real retail acceptance remains open ([#6361](https://github.com/boburning/portcove/issues/6361))                      | Not found                                                                                                 | Emulator folders and Steam adoption                                                                                   | Steam, GOG and Epic                                                                                                                                                                |
| Import another launcher               | Preview: GitHub Launcher and **Quiver 3.5.1** formats                                                                                                                                                                                          | Quiver 3 importer                                                                                         | Steam and other-launcher adoption                                                                                     | Adopts a chosen existing install; no launcher-library importer found                                                                                                               |
| `recomplauncher.json` setup manifest  | Reads `start.program` as a launch-target hint only (`setup_discovery.rs`)                                                                                                                                                                      | Consumes arguments, environment, settings and prepare                                                     | Defines the format and schema                                                                                         | Not found                                                                                                                                                                          |
| Controller TV / Big Picture mode      | Missing; spatial gamepad navigation in the ordinary window                                                                                                                                                                                     | TV mode, automatic in Steam Deck Game Mode                                                                | Big Picture mode                                                                                                      | Big Picture mode                                                                                                                                                                   |
| Add to Steam                          | Preview: Add or Repair; Remove is open ([#292](https://github.com/boburning/portcove/issues/292))                                                                                                                                              | Yes, with artwork; Proton on Linux                                                                        | Keep Steam in sync                                                                                                    | Install to Steam                                                                                                                                                                   |
| Windows builds on Linux (Wine/Proton) | Not offered                                                                                                                                                                                                                                    | Yes                                                                                                       | Yes                                                                                                                   | Yes                                                                                                                                                                                |
| Packages                              | Windows installer, AppImage, macOS DMG                                                                                                                                                                                                         | Published: Windows setup and portable, AppImage, Flatpak, universal DMG, Android APK                      | Published: Windows setup, AppImage, deb, Arch package, Apple Silicon DMG. Nix and Flatpak are repository recipes only | Published: Windows setup and portable, AppImage, deb, Flatpak, macOS DMG and zip                                                                                                   |
| Linux ARM64                           | Missing                                                                                                                                                                                                                                        | No Linux ARM64 launcher asset in v4.0.0                                                                   | No Linux ARM64 launcher asset in beta 70                                                                              | Linux ARM64 AppImage and deb published (separate from 289 game entries targeting Linux ARM)                                                                                        |
| Languages                             | English and Spanish                                                                                                                                                                                                                            | 10                                                                                                        | 22 locale files                                                                                                       | 6                                                                                                                                                                                  |
| Play time, player reports             | Open ([#521](https://github.com/boburning/portcove/issues/521)); feedback forms only                                                                                                                                                           | Reports and reviews                                                                                       | Play time, reports, achievements                                                                                      | How It Runs reports                                                                                                                                                                |
| Public automation contract            | Preview: versioned CLI JSON, capabilities, typed errors, progress events and idempotent operations                                                                                                                                             | `--launch <app>` shortcut entry                                                                           | `--play <id>`; sandboxed `.rlplugin` pages                                                                            | `cli.js`: set up from a repository URL, update, run, uninstall                                                                                                                     |
| Frontend integration                  | Playnite `.pext`: install, prepare, update, remove and supervised play, with scoped installed observations; no backup, restore or rollback in the plugin; user-ready lifecycle open ([#910](https://github.com/boburning/portcove/issues/910)) | Not found                                                                                                 | LaunchBox metadata reader; shortcuts usable by RetroBat or Playnite                                                   | Not found                                                                                                                                                                          |
| Telemetry and accounts                | None                                                                                                                                                                                                                                           | Opt-out outside EU/UK/CH, consent required there; none without `VITE_USAGE_DATA=1`; optional account sync | Opt-in prompt; optional account; sponsor slots                                                                        | None by default                                                                                                                                                                    |

### What holds up as a differentiator

1. **Reproducible setups.** No competitor binds a setup to an exact build,
   originals, mod package closure and save group. The mechanism is implemented
   in Preview, but [#250](https://github.com/boburning/portcove/issues/250)
   remains an integrated player outcome: native clean and customized switching,
   game-consumed changes, preservation of newer saves, reopening and interrupted
   apply still need acceptance. Five ports declare a loader across three adapter
   families, which is not five qualified ecosystems. Finish one representative
   end-to-end outcome, then validate a materially different loader under
   [#1457](https://github.com/boburning/portcove/issues/1457).
2. **A public lifecycle engine.** Portcove is the only product with a versioned,
   machine-readable lifecycle contract: capability discovery, typed errors,
   progress events, idempotent operations and supervised execution. That is the
   distinction, not having a CLI: Decomp Buddy's `cli.js` also sets up, updates,
   runs and uninstalls games. Portcove's Playnite plugin is implemented and partly
   observed on installed journeys at scoped inputs. Its source (present in
   Preview 27 and 28) exposes install, prepare, update, remove and supervised
   play, but no backup creation, restore or rollback. Those stay routed to
   Desktop until [#910](https://github.com/boburning/portcove/issues/910)
   deliberately exposes them. Ongoing updates and recovery, a second adapter,
   fullscreen and controller use, and final public clean-machine acceptance also
   remain open, so it is not yet a production-ready integration.
3. **Local-first trust without a service.** No account, no telemetry and a
   permissive license now contrast with Quiver 4 (BSL; official builds send
   opt-out usage data outside the EU, UK and Switzerland, where consent comes first) and RecompLauncher (account features, sponsor slots). Signed
   catalog delivery and reviewed artifact identity give stronger catalog
   authentication and replay controls than the competitors' checksum models.
   Whether that makes players safer in practice, and whether they notice,
   needs representative task evidence.
4. **Recovery depth.** Portcove keeps exact retained builds protected by
   profile references, journals activation and stops a version change when its
   save snapshot fails. Quiver 4 rolls back by reinstalling an older release.
   RecompLauncher journals its swap but discards the previous tree afterwards.
   Decomp Buddy keeps one or two old versions without a durable activation
   journal. The competitors' rollback is simpler but useful, and Portcove's is
   less visible to players.

### Where Portcove is behind

1. **No public beta or stable release.** Every competitor ships tagged builds
   with a working update mechanism. Quiver reached 4.0.0 stable on December 1.
2. **Save protection coverage.** Competitors attempt backups for any app with
   a declared or observed path, and sync them through an account or a folder,
   though their pre-update backups do not stop an update when they fail. By
   contract, Portcove's automatic snapshots exclude `external-user-owned` roots
   (90 of 357 managed definitions). Portable saves cover one contract. Extending
   protection to external locations needs player authorization as a separately
   reviewed capability under the existing data-ownership owners. Discovered
   paths must not become write or restore authority.
3. **Couch and Steam Deck.** All three competitors have a controller TV mode.
   Quiver turns it on automatically in Game Mode. Quiver and Decomp Buddy publish
   a Flatpak. Portcove has no TV mode or Flatpak, and its Deck work is a 1.0 item.
4. **Managed breadth.** Portcove has 357 managed definitions. Competitors list
   two to five thousand entries with release or recipe metadata, but how many of
   those complete an install is unknown. Portcove's listings close the discovery
   gap; whether the install gap is as large as the counts suggest is unmeasured.
5. **Linux reach.** There is no Wine or Proton route, no Flatpak and no Linux
   ARM64 build; of the three competitors, only Decomp Buddy publishes Linux
   ARM64 packages. Linux x86-64 is a 0.1.0 build target, but it counts as
   Beta-supported only with its own evidence.
6. **Localization and community signal.** Portcove has two languages and no
   player reports or play time.
7. **Delivery pace.** Several current beta gates are protected-production and
   evidence steps that a first-beta player does not see. Raw line counts
   (Portcove has far more code and documentation, including tests and generated
   data) do not by themselves establish cost of change. The useful follow-up is
   to name specific duplicate or retired machinery that can be removed, and the
   player acceptance each remaining gate protects.

### Assumptions that did not hold

- _Quiver is the reference competitor._ Decomp Buddy now lists more entries
  than Quiver, and both it and RecompLauncher automate more original-file setup.
  RecompLauncher lists fewer entries (2,284) than Quiver (2,766). Comparisons and
  [#1042](https://github.com/boburning/portcove/issues/1042) need all three.
- _Competitors lack integrity and recovery._ Quiver records checksums and, by
  default, waits 48 hours before offering an update (players can change this).
  RecompLauncher journals its update swap, and Decomp Buddy rolls back. Portcove's
  lead is depth, not presence.
- _The Quiver importer covers Quiver users._ The reader targets the Quiver
  3.5.1 `apps.json` format. Quiver 4 stores `library.json` and `installs.json`
  ([#249](https://github.com/boburning/portcove/issues/249)).
- _Catalog size measures preference._ Most competitor growth since October is
  automated intake. Neither side's count measures playable, maintained
  integrations.
- _The September Quiver catalog (165 entries) describes Quiver._ That repository
  is deprecated. The live API lists 2,766 entries.

### Positioning

Portcove should be the **dependable, local-first package manager and
lifecycle engine for native ports**. Its Desktop must be good enough to be
chosen on its own. Two consequences follow:

- Compete on what keeps working after the first play: safe updates, visible
  roll back, fail-closed protection for every Portcove-managed save root, and
  recoverable modded setups. Do not compete on raw listing counts, AI recommendations, social
  features, hosted saves or binary mirrors.
- Treat the CLI contract and Playnite plugin as an ecosystem product.
  Generic documented mechanisms (CLI JSON, Steam shortcuts, desktop entries)
  serve other frontends. A thin MCP adapter adds nothing the JSON CLI lacks
  today, so [#1500](https://github.com/boburning/portcove/issues/1500) stays
  deferred.

### Roadmap dispositions

The live Project owns priority and timing. These are recommendations recorded
on the owning issues, not field changes.

| Finding                                                     | Classification        | Owner                                                                                                                                                                                                |
| ----------------------------------------------------------- | --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ship the Windows beta                                       | Essential parity      | [#921](https://github.com/boburning/portcove/issues/921), [#534](https://github.com/boburning/portcove/issues/534). Owner question: decouple protected catalog canaries                              |
| Fail-closed snapshots for Portcove-managed save roots       | Essential parity      | [#4879](https://github.com/boburning/portcove/issues/4879) keeps its managed scope. Player-authorized external backup is a separate reviewed capability                                              |
| Read Quiver 4 libraries                                     | Competitive advantage | [#249](https://github.com/boburning/portcove/issues/249)                                                                                                                                             |
| Translate `recomplauncher.json` into reviewed facts         | Ecosystem advantage   | [#9504](https://github.com/boburning/portcove/issues/9504)                                                                                                                                           |
| Controller TV mode and Flatpak for Deck                     | Essential parity      | [#214](https://github.com/boburning/portcove/issues/214), [#213](https://github.com/boburning/portcove/issues/213)                                                                                   |
| Broaden portable saves by data, not new mechanisms          | Competitive advantage | [#252](https://github.com/boburning/portcove/issues/252), [#253](https://github.com/boburning/portcove/issues/253)                                                                                   |
| Finish one end-to-end profile outcome, then a second loader | Competitive advantage | [#250](https://github.com/boburning/portcove/issues/250) end-to-end first, then [#1457](https://github.com/boburning/portcove/issues/1457); [#262](https://github.com/boburning/portcove/issues/262) |
| Compare against all three exact releases                    | Quality improvement   | [#1042](https://github.com/boburning/portcove/issues/1042)                                                                                                                                           |
| Playnite user-ready lifecycle                               | Ecosystem advantage   | [#910](https://github.com/boburning/portcove/issues/910)                                                                                                                                             |
| Local play time                                             | Optional enhancement  | [#521](https://github.com/boburning/portcove/issues/521)                                                                                                                                             |
| Saved and shared queries; evidence browsing                 | Optional enhancement  | [#1554](https://github.com/boburning/portcove/issues/1554), [#1555](https://github.com/boburning/portcove/issues/1555)                                                                               |
| MCP adapter, update relay, Android                          | Non-goal for now      | [#1500](https://github.com/boburning/portcove/issues/1500), [#41](https://github.com/boburning/portcove/issues/41), [#410](https://github.com/boburning/portcove/issues/410)                         |
| Hosted artifact mirror for the public                       | Owner question        | [#1306](https://github.com/boburning/portcove/issues/1306)                                                                                                                                           |

### Limitations

Competitor capabilities come from source and documentation at the pinned
release commits. Competitor catalog counts come from live APIs on December 1,
2026 and will change. Portcove counts come from the inspected main revision.
Codebase sizes are line counts of tracked `.rs`, `.ts`, `.tsx`, `.js`, `.mts`
and `.md` files, excluding dependencies, and include tests and generated files.
No row establishes that a feature works on a given device or for a given game.
