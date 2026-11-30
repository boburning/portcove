# Product

<!-- impeccable:product-schema 1 -->

This record summarizes product truth for design work on Portcove's surfaces: the
Tauri desktop app (`apps/desktop`) and the generated public catalog site
(`scripts/public-catalog.mts`). It points to the repository documents that own
each fact; when they disagree, the linked owner wins.

## Platform

web

The desktop app is a Tauri webview with a React frontend, shipped natively for
Windows (first), Linux and macOS. Its design language is shared across
operating systems rather than adapting per OS. The public catalog is static web
pages.

## Users

**Primary:** a PC player who owns original games and wants community native
ports (decompilations, recompilations, engine recreations) found, installed,
updated and launched from one local library, without learning each project's
own setup.

They usually sit at a desk with mouse and keyboard. Controller input and a
1280×800 handheld-sized window are secondary settings that design must serve
fully: keyboard, mouse and controller have capability parity, and 1280×800 is
a design reference size. Steam Deck/SteamOS itself is unqualified for the
initial beta ([compatibility boundary](docs/DESIGN-SYSTEM.md#compatibility-and-qualification-boundary)).

**Secondary:** port authors, integration writers and catalog contributors, who
use the CLI, integration docs and the public catalog. They are not the audience
the desktop app is designed around.

## Product Purpose

"Install, update, and play native game ports." Portcove keeps community-made
ports in one local library. A player finds a project for a game they own,
checks which edition it needs, supplies their own original game files, and
starts the game from the desktop app or the standalone CLI.

Success means a player reaches **Play** with a working setup and keeps it
working through updates without losing progress
([ROADMAP](docs/ROADMAP.md)).

## Positioning

- A catalog of many ports, with different projects for the same game compared
  side by side by edition, operating system and test results, rather than a
  launcher for one project.
- Rust Core owns game-management policy and recovery: checksums, per-port
  locking, atomic activation, rollback and backups. Desktop and CLI are thin
  adapters over that one authority.
- Upstream-first: Portcove prefers official packages and each project's
  supported setup, and describes launch-only, existing-installation and fully
  managed routes by what each actually offers.
- Local-first: no analytics, telemetry, mandatory accounts or paid
  inference, and no redistribution of copyrighted game data.

## Operating Context

- Four destinations: Library, Discover, Activity and Settings. Add games is a
  contextual task, not a wizard. Commands palette is secondary
  ([Integrated UI design](docs/INTEGRATED-UI-DESIGN.md)).
- Typical journey: empty Library → Browse games → choose a port in Discover →
  select original game files from the player's own copy → review version and
  destination → install → Play.
- Ongoing use: launching from Library, game updates, saves and backups,
  rollback, file checks and recovery, often long after setup.
- Work can run in the background; Activity records the authoritative target
  and outcome.
- The public catalog lets anyone browse and compare projects before installing.

## Capabilities and Constraints

- Ownership boundaries: `portcove-core` owns durable behavior; Tauri owns
  app self-update; React owns presentation and ephemeral state only. UI must
  not invent readiness, trust or recovery decisions
  ([ARCHITECTURE](docs/ARCHITECTURE.md)).
- Catalog support comes from `catalog.json`. Cataloged is not Supported;
  unknown is not failure.
- Game, app, catalog and plugin updates are separate things. A downloaded
  update, a prepared version and the version Play uses are separate states.
- Terminology is fixed by the [glossary](GLOSSARY.md) and
  [Content design](docs/CONTENT-DESIGN.md): "game" vs "port" vs "version",
  original game files, saves and settings, installation you maintain.
- English is the supported display language; layouts must survive
  localization and pseudo-locales including right-to-left
  ([LOCALIZATION](docs/LOCALIZATION.md)).
- Release stage: approaching the first Public beta, targeting Windows x86-64
  and Linux x86-64 first.
- Existing design-system authorities: [DESIGN-SYSTEM](docs/DESIGN-SYSTEM.md),
  [THEME](docs/THEME.md), [Integrated UI design](docs/INTEGRATED-UI-DESIGN.md).

## Brand Commitments

- Name is exactly **Portcove**. The old `PortCove` spelling belongs only to
  retained V1/V2 records.
- Identity is a crab character; the approved future direction is 2D
  illustration. [BRAND-ASSETS](docs/BRAND-ASSETS.md) owns the mascot, wordmark,
  compact symbol and their rules. No implied Nintendo or other platform
  affiliation.
- Voice follows [Content design](docs/CONTENT-DESIGN.md): plain, short
  sentences, the situation before its consequence and next action, and
  evidence-scoped claims. No promotional claims such as "verified ports", and
  no implication that every port installs automatically or has been
  gameplay-tested.

## Evidence on Hand

- README captures of a simulated library of fictional games:
  `docs/media/readme/library.png`, `docs/media/readme/game-details.png`.
- Brand masters and generated assets: `apps/desktop/assets/brand/`.
- Live catalog data: `crates/portcove-core/catalog/catalog.json` and
  `listings.json`; published pages at the public catalog site.
- Dated qualification and evidence records: `docs/evidence/`,
  `docs/qualification/`.
- Absent and not to be fabricated: user counts, testimonials, press, reviews,
  download figures, and gameplay or compatibility claims not backed by
  recorded evidence. Screenshots of real commercial game artwork are used only
  where a listing has reviewed media.

## Product Principles

1. **Next action first.** Lead with the game's identity and what the player
   can do now; keep hashes, paths and test history in details.
2. **Say only what is checked.** Name the object, the property checked and
   its scope. Uncertainty stays visible beside the decision it affects.
3. **Never risk the player's progress.** Saves, settings and working
   installations are preserved; destructive or moving actions are distinct
   and reviewed.
4. **One authority.** Presentation reflects Core's state; it never infers
   ownership, readiness or eligibility from appearance or names.
5. **Local and private by default.** The library works offline, without an
   account, and without uploading anything on its own.

## Accessibility & Inclusion

WCAG 2.2 AA is the engineering target, not a certification claim
([DESIGN-SYSTEM](docs/DESIGN-SYSTEM.md)). This includes text contrast,
non-text contrast, 24×24 minimum pointer targets, visible unobscured focus,
text scaling and reflow, both themes, and reduced motion. Keyboard, mouse and
controller input must have capability parity, including at handheld size.
