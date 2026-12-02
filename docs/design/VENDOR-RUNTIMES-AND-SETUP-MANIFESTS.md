# Vendor-hosted runtime installation and release-shipped setup manifests (design, November 29, 2026)

> **Status: PROPOSED design, revision 4.** Nothing here is implemented or
> activated. Every owner decision of
> [11.2](#112-owner-decisions-decided) is decided (2026-11-29 and
> 2026-12-01). The [architecture](../ARCHITECTURE.md), the
> [catalog contract](../CATALOG.md), the [CLI contract](../CLI.md) and the
> [content design contract](../CONTENT-DESIGN.md) stay the current contracts
> until each slice below lands through its own pull request. Several slices
> change what Portcove downloads, verifies, executes or trusts. The owner sees
> each of those changes in plain language before it merges
> ([section 11](#11-for-the-owner-what-changes-in-plain-language)).

- **Owning work:** [#9504](https://github.com/boburning/portcove/issues/9504),
  under [#1422](https://github.com/boburning/portcove/issues/1422). It covers
  items 5 and 6 of the owner direction of 2026-11-24
  ([comment 7137177977](https://github.com/boburning/portcove/issues/1422#issuecomment-7137177977)).
  Item 4, the index of the player's own game copies, stays with
  [#965](https://github.com/boburning/portcove/issues/965)
  ([section 13](#13-what-passes-to-965)). Items 1 to 3 stay with
  [automatic managed acquisition](AUTOMATIC-MANAGED-ACQUISITION.md).
- **Source:** `main` at `c9b9c63ae` (2026-11-29). Core paths are relative to
  `crates/portcove-core/src/`; catalog files are in
  `crates/portcove-core/catalog/`. Line numbers refer to that commit.
- **Measurements:** committed data at `c9b9c63ae`, plus vendor-host
  observations made on 2026-11-29 for this design. The method is in the
  [appendix](#appendix-measurement-method). Unknown coverage is reported as
  UNKNOWN. A vendor fact this design did not fetch is marked UNKNOWN.
- **Decision revisited:** [#6374](https://github.com/boburning/portcove/issues/6374)
  excluded "background transfer, automatic process execution, package manager,
  helper installation". The architecture says "Running Microsoft installers is
  outside this boundary" ([architecture](../ARCHITECTURE.md#public-launch-observation)).
  Mechanism A asks the owner to revisit only those parts of that boundary that
  the chosen option needs ([decision A1](#a1-may-portcove-download-and-start-a-microsoft-runtime-installer)).
  The owner chose option 2, which revisits "background transfer" only;
  "automatic process execution" stays excluded.
- **Revision 2** repairs the independent review of revision 1: the program
  precedence rule today lets a higher-ranked source win silently, so a new
  member-level contradiction rule is defined; manifest data locations and
  input placement gain containment rules; the elevated step's DLL-planting
  risk is stated; pins and revocation are specified; Core's missing
  Authenticode capability and Arm64 host facts become slices; the #965
  counts are relabelled; limits are reclassified; every slice names an owner.
- **Revision 3** repairs the re-review: a manifest choosing the program in
  the pipeline without human review is now an explicit owner decision
  ([B5](#b5-may-a-manifest-choose-the-program-without-a-person)), "candidate
  set" and "selection" are defined, overclaims of a review that does not
  exist for generated identities are removed, and the redirect scope,
  timestamp, migration, argument and folder-reuse details are made precise.
- **Revision 4** (2026-12-01) records the owner's decisions A1 to A5 and B1
  to B5 in [11.2](#112-owner-decisions-decided) and makes the dependent
  statements and the slice table consistent with them. The options and their
  reasoning are unchanged.

## Contents

- [Summary](#summary)
- [1. Owner goal and invariants](#1-owner-goal-and-invariants)
- [2. Where Portcove is today](#2-where-portcove-is-today)
- [3. Measured counts](#3-measured-counts)
- [4. Ownership](#4-ownership)
- [5. Mechanism A: vendor-hosted runtime installation](#5-mechanism-a-vendor-hosted-runtime-installation)
- [6. Mechanism B: release-shipped setup manifest](#6-mechanism-b-release-shipped-setup-manifest)
- [7. Data model](#7-data-model)
- [8. Typed failure outcomes](#8-typed-failure-outcomes)
- [9. Limits and their classes](#9-limits-and-their-classes)
- [10. Security analysis](#10-security-analysis)
- [11. For the owner: what changes, in plain language](#11-for-the-owner-what-changes-in-plain-language)
- [12. Mergeable slices](#12-mergeable-slices)
- [13. What passes to #965](#13-what-passes-to-965)
- [14. Alternatives considered](#14-alternatives-considered)
- [15. Open UNKNOWNs](#15-open-unknowns)
- [Appendix: measurement method](#appendix-measurement-method)

## Summary

**Mechanism A.** Today Core finds missing Microsoft runtimes and links to
Microsoft's download. The player must download, run, accept and come back to
Recheck. This design lets Core fetch the installer itself from a short list of
Microsoft hosts and check it before anything runs. Installers that never change
must match a pinned SHA-256. Installers that Microsoft re-releases must carry a
signature chaining to a Microsoft root pinned by key, the expected product
identity and at least a minimum version. Then either Portcove reveals the
verified file for the player to run, or, after the player chooses **Install**
and approves Windows' administrator prompt (UAC), Core starts it with fixed
arguments and rechecks the host. The owner chose the first
([A1](#a1-may-portcove-download-and-start-a-microsoft-runtime-installer),
option 2, decided 2026-11-29): Portcove reveals the verified file and never
starts it, so the second is not approved.
Core has no Authenticode code today, so signature checking is new work.
Detection, the existing link and Recheck stay unchanged as the fallback.

**Mechanism B.** An upstream developer may place one small JSON file,
`portcove-setup.json`, inside a release package. Portcove reads it only from
package bytes it has already verified against a pinned SHA-256. It never
fetches the file separately. The file may describe the program to start, the
player's original files the game needs, where saves and settings live, and
the Microsoft runtimes the game needs. It can narrow, describe or add
protection. It can never change identity, checksums, tier, rights holds or
trust decisions, and it never runs code. A program it names that disagrees
with another authorizing fact, or that Portcove cannot classify, is withheld;
today's precedence rule would let it win silently, so this design adds a
member-level contradiction rule. A manifest never changes the program from
the client side. In the pipeline, whether a manifest may pick among the
package's detected players without a person was an owner decision
([B5](#b5-may-a-manifest-choose-the-program-without-a-person)); the owner
decided it may not: a person confirms a reviewed enrollment. When
the manifest is absent, invalid or from a newer schema, Portcove uses the
catalog exactly as today. A developer "prepare" step that runs code was a
separate owner decision ([B4](#b4-may-a-manifest-name-a-step-that-runs-code));
version 1 has none.

**Counts at `c9b9c63ae`.** No committed fact records which Microsoft runtimes
any package imports, so per-runtime counts for A are UNKNOWN; slice R0
measures them. Release text names a Visual C++, DirectX or .NET runtime for
30 of 452 definitions and 66 of 2,785 listings; prose is an indicator, not a
fact. No observed release ships a document in the proposed format, which does
not exist yet. Six of 25 ports with reviewed package shapes ship a file that
slice M0's name rule would nominate. For #965: 212 of 452 definitions have a
structured requirement for a player-supplied original, and 201 of those have
accepted-hash data. For the other 240 definitions and all 2,333 listing-only
identities the requirement is UNKNOWN; prose indicators are given in
[3.3](#33-item-4-context-for-965).

## 1. Owner goal and invariants

The owner goal is to offer as many ports as possible with as little setup
friction as possible. Work is automatic by default. Exceptions appear in
grouped queues with a reason. Mechanisms are preferred over per-game work.

| Invariant                                           | How this design keeps it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Core owns durable library and installation behavior | Core owns detection, the vendor table, download, verification, execution, exit mapping, Recheck and the install receipt (A). Core owns the manifest parser and its use at install time (B). CLI and Desktop present Core's offer and pass the player's choice back.                                                                                                                                                                                                                                                                                                                                                                                    |
| CLI and Tauri stay thin                             | Neither adapter downloads, verifies, starts an installer or reads a manifest. Desktop never shells out to the CLI. The UAC prompt comes from Windows when Core starts the installer; the adapter only passes the window handle Core asks for.                                                                                                                                                                                                                                                                                                                                                                                                          |
| No second durable authority                         | Runtime presence stays a live host read, never stored. The new receipt table records what Core ran, not whether a runtime is present. A manifest's facts enter the existing `FactSource` precedence and the signed catalog; there is no separate manifest store.                                                                                                                                                                                                                                                                                                                                                                                       |
| Identity and checksum checks never weakened         | A: every vendor file is checked against a pinned SHA-256, or a key-pinned Microsoft root, product and floor, before it runs or is revealed. B: the manifest is only read from package bytes that already matched the catalog's or facts table's SHA-256. A manifest cannot name, change or excuse a package checksum. Its input hashes never admit an original by themselves ([B3](#b3-may-a-manifests-input-hashes-admit-a-players-original)).                                                                                                                                                                                                        |
| Executable trust preserved                          | A: Portcove reveals only the Microsoft installer it verified (fixed arguments apply only if R3, starting it, is approved later); the remaining DLL-planting risk is stated in [5.5](#55-what-portcove-executes-and-with-which-arguments). B: a manifest never adds an executable step; a program it names is withheld unless it is a structured player candidate that no authorizing selection contradicts. Whether the pipeline may adopt it without human review is decision [B5](#b5-may-a-manifest-choose-the-program-without-a-person); today `ambiguous-player` needs a reviewed enrollment. At the client a manifest never changes the program. |
| Player data never moved or modified                 | A changes only host-wide Microsoft runtimes, never a game folder, save or original. B: manifest data locations can only add preservation, cannot overlap package members, need a per-game folder under an external base, and cannot remove protection or assign a role that allows deletion.                                                                                                                                                                                                                                                                                                                                                           |
| No AI service in the release or delivery pipeline   | Detection is a PE import read. Verification is SHA-256 and Authenticode. Manifest handling is a deterministic, versioned JSON parser in Core. The facts worker and catalog generation stay pure over committed inputs.                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| No arbitrary limits                                 | Every bound is classified in [section 9](#9-limits-and-their-classes). This design adds no class 4 limit. Values not yet measured are UNKNOWN with the slice that settles them.                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Heuristics nominate or withhold only                | PE import names nominate an offer. The host check decides presence. A recheck after the installer exits decides success. Manifest-like file names (slice M0) only nominate a family extractor review. No heuristic supplies a URL, a hash, a program, a data location or an input identity.                                                                                                                                                                                                                                                                                                                                                            |
| One runtime-replacement owner per installation      | Mechanism A installs host-wide vendor components. They are not the game's runtime, and Windows servicing owns their updates and removal. The game's runtime-replacement owner is unchanged ([5.9](#59-why-this-is-not-a-second-runtime-replacement-owner)).                                                                                                                                                                                                                                                                                                                                                                                            |

## 2. Where Portcove is today

### 2.1 Runtime detection (item 5)

`windows_runtime.rs` reads the launch program's PE import table and
`.runtimeconfig.json` without running anything. It follows imports into DLLs
shipped beside the program. It reports each runtime family as `present`,
`missing` or `unknown`:

| `WindowsRuntime` value              | Recognized from                                                                                                                 | Link today                                                               |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| `visual_cpp_2015_or_later`          | `msvcp140*`, `vcruntime140*`, `concrt140`, `vccorlib140`, `vcomp140`, `mfc140*`                                                 | `aka.ms/vc14/vc_redist.{x86,x64,arm64}.exe` (#6374), else the Learn page |
| `visual_cpp_2013`, `_2012`, `_2010` | `msvcp/msvcr/vcomp/mfc/mfcm` 120, 110, 100                                                                                      | The Learn page `latest-supported-vc-redist`                              |
| `directx_june_2010`                 | `d3dx9_24`–`43`, `d3dx10*`, `d3dx11_42/43`, `d3dcompiler_33`–`43`, `xinput1_1`–`3`, `xaudio2_0`–`7`, `x3daudio1_*`, `xapofx1_*` | `microsoft.com/download/details.aspx?id=35`                              |
| `dotnet`                            | A framework named in `.runtimeconfig.json`                                                                                      | `dotnet.microsoft.com/download/dotnet/{major}.{minor}`                   |

The report is advisory and never blocks launch. Only the Windows host answers
presence, and only on a native x64 host or an x86 build on x86
(`assessed_host`, `windows_runtime.rs:1064`); every other host, including
Windows on Arm, reports `unknown`. Launch-session views attach the report to
`dll_not_found` and `dll_init_failed` explanations. #6345 added Recheck for the
same installation. #6374 links the exact Microsoft permalink for the program's
architecture. `is_official_download_page` allows exactly these destinations.

The **gap**: Core never fetches or runs the installer, and no contract defines
host pinning, publisher checks, elevation, consent or detection before
installation. Core also has no Authenticode verification: no crate calls
`WinVerifyTrust`, and the workspace `windows-sys` features (`Cargo.toml:78–93`)
include neither `Win32_Security_WinTrust` nor `Win32_Security_Cryptography`.

### 2.2 Three different things called a "manifest" (item 6)

Three existing names are easy to confuse. Only the third is the subject of
mechanism B.

1. **`direct-manifest` release source** (`ReleaseSource::DirectManifest`,
   `native.direct-manifest-v1`). The catalog itself pins a download URL, size
   and SHA-256 for a package. It is a catalog-authored acquisition route. The
   upstream writes nothing in it.
2. **`bind_upstream_setup_manifest`** (`adapter.rs:2545`). After a supported
   upstream setup finishes, Core writes the SHA-256 of Portcove's own
   installation manifest (`.portcove-manifest.json`) into Portcove's own
   metadata file `.portcove-upstream-setup.json`. That file ties the completed
   setup output to the verified source and installation. It is Portcove's
   integrity record. The upstream writes nothing in it.
3. **`FactSource::ReleaseMetadata`** (`route_facts.rs:116`). A reserved,
   highest-precedence fact source for "machine-readable metadata the release
   itself publishes". Only `route_facts_tests.rs` creates it. Nothing in
   production reads such metadata today.

A PSX route's `game.toml` is a fourth, unrelated case. Core copies it as the
runtime's own configuration. Core does not read it as setup data.

Mechanism B defines what slot 3 reads, where it comes from and what it may
decide. It changes neither 1 nor 2.

### 2.3 How facts reach a route today

Catalog [artifact roles and fact sources](../CATALOG.md#artifact-roles-and-fact-sources)
fix the precedence `release-metadata` > `exact-release-structured` >
`provider-cross-reference` > `family-extractor` > `stable-declaration` >
`filename-suggestion` (`FactSource::rank`, `route_facts.rs:138–147`).

`assign_role` (`route_facts.rs:270`) works on whole assets:

- Two authorizing claims with different **roles** make the role unknown and
  `contradictory`, which becomes the `contradictory-role` hold.
- Disagreement on host makes the host unknown.
- The **player list** comes from the highest-ranked definite claim
  (`route_facts.rs:292`). Nothing compares player lists. So a claim of rank 0
  with the same role but a different program would win over a reviewed
  `stable-declaration` or package shape without any hold.
- `PlayerCandidate` (`route_facts.rs:153`) carries a path, machine and digest,
  but no role. A member that no source classified is not distinguished from a
  member classified as a player.

Today this is harmless because nothing produces `ReleaseMetadata`. Mechanism B
must not switch it on without the member-level rule in
[6.6](#66-precedence-and-conflicts).

The [facts worker](../CATALOG.md#facts-worker) downloads digest-bound archives,
runs `portcove --json catalog inspect-listing-artifact` and records
`exact-release-structured` facts. At `c9b9c63ae` its committed table
(`listing-package-facts.generated.json`, format 18) has no entries. Generated
registration therefore blocks 2,246 identities as `no-observation`
(`generated-registration.generated.json`). The blocked-reason names
`ambiguous-player` and `contradictory-role` exist in
`scripts/catalog-generated-registration.mts`.

## 3. Measured counts

All counts are at `c9b9c63ae`. "Definition" means one of the 452 records in
`catalog.json`. "Listing" means one of the 2,785 records in `listings.json`.
Every definition id is also a listing id; 2,333 listings are listing-only.
Windows definitions: 448. Listings naming `windows-x86-64`: 1,262; 1,398
listings name no platform. The method is in the [appendix](#appendix-measurement-method).

### 3.1 Item 5: listings that need a Microsoft runtime

| Question                                                      | Count                                           | Source and coverage                                                                                                                                                                                                  |
| ------------------------------------------------------------- | ----------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Definitions whose Windows player imports each runtime family  | **UNKNOWN**                                     | No committed fact records PE imports. Package shapes record program names only. Qualification records list DLL files shipped in packages and say "no … complete imports" (for example `prepared-player-cohort-r42`). |
| Listing-only identities whose player imports each family      | **UNKNOWN**                                     | The facts table is empty.                                                                                                                                                                                            |
| Definitions whose text names a family (prose indicator)       | 30 of 452: Visual C++ 25, DirectX 4, .NET 1     | Case-insensitive patterns over the whole record. Prose is not a fact: it can name a build dependency or a runtime the package already ships.                                                                         |
| Listings whose text names a family (prose indicator)          | 66 of 2,785: Visual C++ 37, DirectX 14, .NET 17 | Same patterns. Of these, 36 are listing-only (Visual C++ 12, DirectX 10, .NET 16).                                                                                                                                   |
| Of the .NET listing mentions, those naming .NET Framework 4.8 | 3                                               | Out of scope for A: .NET Framework 4.8 is a Windows component, and `windows_runtime.rs` does not assess it.                                                                                                          |
| Reviewed package shapes with a Windows program                | 28 shape entries                                | `package-shapes.generated.json`, 40 entries for 25 ports. These are the packages slice R0 re-inspects first.                                                                                                         |

**R0 result for the 40 package shapes (December 1, 2026).** The
[dated record](../qualification/windows-runtime-requirements-package-shapes-2026-12-01.md)
inspected all 40 entries: 6 of the 28 reviewed Windows players need Visual C++
2015 or later, and none needs another family. Definitions and listings beyond
those shapes stay UNKNOWN above.

**Measurement defined (slice R0).** Core's listing-artifact inspection gains a
read-only `runtime_requirements` result per platform-true Windows player. It
runs the same `assess_program_with` over the extracted, verified package, with
the package root as the installation root. On a non-Windows host every
presence is `unknown`, but the requirement list is still produced; presence
and listing are separate in `windows_runtime.rs`. R0 then re-inspects the 40
package-shape digests locally and publishes a dated count record. The new
field changes the `inspect-listing-artifact` JSON that another lead's facts
worker reads. That reader (`scripts/listing-package-facts.mts`, near line 2304)
checks only the fields it uses and ignores others, so an added field does not
break it; R0 still follows the CLI schema contract and tells the facts-job
owner. Recording the result in the facts table is that owner's work (M2). A `partial` inspection is reported as partial, never as "no
requirement".

### 3.2 Item 6: releases that already ship a manifest-like file

| Question                                                                    | Count                      | Source and coverage                                                                                                                                                                                                                                                                                                                                                       |
| --------------------------------------------------------------------------- | -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Observed releases that ship `portcove-setup.json` (the proposed format)     | 0                          | The format does not exist yet. This is a definitional zero, not a measurement of upstream willingness.                                                                                                                                                                                                                                                                    |
| Ports with a reviewed package shape that ship a file M0's name rule matches | 6 of 25                    | `ape-escape-recompiled` (`game.toml`, `release_manifest.json`, `apeescaperecomp.execution.json`); `sonic-the-hedgehog-recomp` and `-2-recomp` (`build-info.json`); `super-metroid-recomp` (`release-profile.json`); `wave-race-64-racewave46` (`package-manifest.json`); `diddy-kong-racing-golden-balloon` (two `tools/*.exe.manifest.json`, tool metadata). Names only. |
| How many of those files map to mechanism B facts                            | **UNKNOWN**                | File contents are not committed. Each is an upstream-specific format, so it belongs to a reviewed `family-extractor`, not to `release-metadata` ([6.1](#61-what-counts-as-a-release-shipped-setup-manifest)).                                                                                                                                                             |
| Ports whose packages ship bundled mod manifests (`mods/**/manifest.toml`)   | 5 of 25 (14 shape entries) | Mod metadata, not setup data. Excluded.                                                                                                                                                                                                                                                                                                                                   |
| Listing-only identities                                                     | **UNKNOWN** for all 2,333  | The facts table is empty, so no package member list exists.                                                                                                                                                                                                                                                                                                               |
| Listings whose accepted-edition evidence cites an upstream hash list        | 12 (4 are definitions)     | `supportedHashes.json`, `DISC_HASHES.md`, `ROM_CHECKSUMS.md`, `sm64.us.sha1` in `source_editions[].evidence_urls`. Evidence that upstreams publish input hashes, but in repositories, not inside releases.                                                                                                                                                                |

**Measurement defined (slice M0).** Core's inspection reports each package
member, outside `mods/`, whose base name is `portcove-setup.json` in any case
or matches the case-insensitive pattern in the
[appendix](#appendix-measurement-method) item 5 (`*manifest*.json`,
`*manifest*.toml`, `build-info.json`, `release-profile.json`,
`*.execution.json`, `game.toml`), with its path, size and SHA-256. Names only
nominate; nothing is decided from them. M0 re-inspects the 40 shape digests
locally and publishes the dated count. Like R0, it adds fields the facts
worker ignores today, and it tells the facts-job owner. Facts-table fields wait
for M2.

### 3.3 Item 4: context for #965

| Question                                                                          | Count              | Method                                                                                                                                                                                                                                                                                |
| --------------------------------------------------------------------------------- | ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Definitions with a **structured** requirement for a player-supplied original game | 212 of 452         | A `source_catalog.contracts` entry with `role: game` for the definition. 206 of them also name a `source_profile`.                                                                                                                                                                    |
| … of which also require a player-supplied BIOS                                    | 102                | `role: bios` contracts. No definition requires only a BIOS.                                                                                                                                                                                                                           |
| … with accepted-hash data today                                                   | 201 of 212         | An `enforced` game contract whose profile identity carries a SHA-256, SHA-1 or CRC32 at any representation, member or disc level. 92 carry a SHA-256 specifically.                                                                                                                    |
| … without accepted-hash data                                                      | 11                 | `2ship2harkinian`, `dusklight`, `re-blue`, `shipwright`, `starship`, `zelda64-recomp` have an `informational` contract with an evidence gap; `open-nectar-pikmin`, `opengoal-jak1`, `-jak2`, `-jak3`, `severed-chains` have an `enforced` optical-disc profile with no recorded hash. |
| Other definitions                                                                 | 240: **UNKNOWN**   | No structured requirement. Prose indicators over the definition and its listing: 161 match the broad pattern, 112 the strict pattern (appendix item 8). Examples include `star-fox-64-starfox64recomp`, `wolfenstein-3d-reflectionhle`, the gemrb ports and the `cps2recomp-*` ports. |
| Listing-only identities                                                           | 2,333: **UNKNOWN** | No structured field states the requirement. `original_game` names the original for 2,283, but a reimplementation with its own assets also names it. Prose indicators: 1,008 broad, 509 strict.                                                                                        |
| … that name at least one accepted original edition                                | 1,496              | `original_game.source_editions` non-empty. Editions carry title, system and evidence URLs; none carries a hash.                                                                                                                                                                       |

The independent review of revision 1 reported 186 and 92 for the 240 with its
own patterns. The difference is the pattern set; neither is a fact. The
patterns used here are exact in the appendix, so the figures are reproducible.

## 4. Ownership

| Piece                                                                      | Owner                                                                                                  | Notes                                                                                                                                                                        |
| -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Runtime detection and the report                                           | Core `windows_runtime` (existing)                                                                      | Unchanged meaning. Gains a run over staged package bytes before activation (R1), in listing inspection (R0) and Arm64 host facts (R6).                                       |
| Vendor runtime table (hosts, identities, pin modes, arguments, exit codes) | Core, compiled in (decided, [A5](#a5-where-the-vendor-table-lives))                                    | Same place as today's `is_official_download_page` allowlist. A signed catalog section is the alternative.                                                                    |
| Authenticode verification                                                  | Core, new Windows-only module                                                                          | New `unsafe` Win32 code and new `windows-sys` features ([5.2](#52-vendor-hosts-and-how-a-download-is-authenticated)).                                                        |
| Download, verification, private cache                                      | Core                                                                                                   | Reuses Core's HTTP client and the custom redirect-policy pattern of `definition_acquisition.rs` with a new vendor scope. No GitHub credential is ever sent to a vendor host. |
| Consent record, execution, exit mapping, Recheck, receipt                  | Core                                                                                                   | One Core operation, `install_windows_runtime`, under a host-wide lock.                                                                                                       |
| Elevation prompt                                                           | Windows (UAC)                                                                                          | Core starts the verified file with the `runas` verb only in R3, which is not approved (A1 chose option 2). Portcove itself never runs elevated and installs no service.      |
| Install button, progress and result                                        | Desktop and CLI present Core's offer and result                                                        | React holds only the ephemeral selection.                                                                                                                                    |
| Host-wide runtime after installation                                       | Microsoft and Windows servicing                                                                        | Portcove never updates, repairs or removes it.                                                                                                                               |
| Manifest format and its published schema                                   | Core (parser, schema constant), documented in `docs/CATALOG.md` and `docs/INTEGRATION-AUTHOR.md`       | One versioned schema. The JSON Schema is generated from Core's types, like the CLI schemas.                                                                                  |
| Member-level contradiction rule                                            | Core `route_facts`                                                                                     | New ([6.6](#66-precedence-and-conflicts)).                                                                                                                                   |
| Manifest facts in the pipeline                                             | Facts worker (`scripts/listing-package-facts.mts`) and its table, reproduced by CI; catalog generation | Owned by the facts lead today. This design only specifies the fields it would need ([6.9](#69-generated-registration-and-the-facts-job)).                                    |
| Manifest facts at installation                                             | Core, from the verified staged package                                                                 | Only the facts and directions in [6.4](#64-what-a-manifest-may-and-may-never-supply).                                                                                        |
| Player-copy index and readiness                                            | #965                                                                                                   | Consumes manifest-described inputs as candidate descriptions only ([13](#13-what-passes-to-965)).                                                                            |

## 5. Mechanism A: vendor-hosted runtime installation

### 5.1 Which runtimes

In scope, matching the families `windows_runtime.rs` already reports:

| Family                               | Architectures                 | Vendor artifact                                                                                        | Re-released?                                                                                                             |
| ------------------------------------ | ----------------------------- | ------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------ |
| Visual C++ 2015 and later (v14)      | x86, x64; Arm64 only after R6 | `VC_redist.{arch}.exe` behind `aka.ms/vc14/vc_redist.{arch}.exe`                                       | Yes. Observed `Last-Modified` 2026-11-06.                                                                                |
| Visual C++ 2013, 2012, 2010          | x86, x64                      | The final redistributables Microsoft lists on the Learn page                                           | Assumed frozen (out of support). Hosts, URLs and files are **UNKNOWN**: not fetched for this design (R2).                |
| DirectX End-User Runtime (June 2010) | not applicable                | `directx_Jun2010_redist.exe` (offline package), not the web installer                                  | Assumed frozen; the observed leaf certificate expired 2021-03-03. Whether Microsoft will ever replace it is **UNKNOWN**. |
| .NET (5 and later) shared frameworks | x86, x64; Arm64 only after R6 | The Windows Desktop Runtime or .NET Runtime installer named by Microsoft's per-channel `releases.json` | Yes, per patch release.                                                                                                  |

**Arm64.** An offer needs the host to report the family `missing`. Today
`assessed_host` answers only on native x64 (and x86 builds on x86), so a
Windows on Arm host reports `unknown` and gets the link only. Slice R6 adds
Arm64 host facts (the Arm64, x64-emulation and x86 system folders and .NET
roots). Until R6 lands, Arm64 is detected but never offered an install.

Out of scope:

- .NET Framework 3.5 and 4.x. They are Windows components, and
  `windows_runtime.rs` does not assess them.
- The DirectX web installer `dxwebsetup.exe`. It downloads further files
  that Portcove cannot verify ([14](#14-alternatives-considered)).
- Any other vendor (OpenAL, PhysX, XNA, Vulkan runtimes, codecs). Each would be
  a new owner decision under [A3](#a3-which-runtimes-and-vendors).
- Debug runtimes, the .NET SDK and the ASP.NET Core runtime.

### 5.2 Vendor hosts and how a download is authenticated

**Hosts.** `definition_acquisition.rs` `redirect_policy` (line 256) is a
method on a GitHub artifact scope: it requires a non-zero repository id and a
current scope, and takes its hop limit from the scope's `max_redirects`, which
validation caps at 5 (line 148). It cannot be reused as is. R2 adds a new
vendor scope with the same custom-policy pattern: the allowlisted hosts below,
HTTPS on every hop, and a hop bound of 5, the same cap ([9](#9-limits-and-their-classes)).
A hop to any other host, or past the bound, stops the download as
`vendor-redirect-refused`.

| Host                                  | Role                                       | Observed 2026-11-29                                                                                                                                                                |
| ------------------------------------- | ------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `aka.ms`                              | Redirect only; never serves bytes          | `aka.ms/vc14/vc_redist.x64.exe` → `aka.ms/vs/18/release/vc_redist.x64.exe` → `download.visualstudio.microsoft.com/…/VC_redist.x64.exe`                                             |
| `download.visualstudio.microsoft.com` | Serves Visual C++ v14 bytes                | 18,863,624 bytes. The path holds a 64-hex segment equal to the file's SHA-256 (`9c02c9ed…a2b7c9`). Observed, not relied on.                                                        |
| `download.microsoft.com`              | Serves DirectX June 2010 bytes             | `directx_Jun2010_redist.exe`: 100,275,120 bytes, SHA-256 `053f76dc…f89c73b`. Legacy Visual C++ files on this host: **UNKNOWN**, not fetched.                                       |
| `builds.dotnet.microsoft.com`         | Serves `releases.json` and .NET installers | `releases-index.json` names `builds.dotnet.microsoft.com/dotnet/release-metadata/{channel}/releases.json`. Each file entry carries a SHA-512 `hash`. Installer bytes: not fetched. |
| `dotnetcli.blob.core.windows.net`     | Serves `releases-index.json`               | Returned the index (6,968 bytes).                                                                                                                                                  |

**Root pins.** Roots are pinned by the SHA-256 of their SubjectPublicKeyInfo,
never by name. A certificate whose name matches but whose key differs fails.
The observed chains end at "Microsoft Root Certificate Authority 2011"; its
key digest is recorded in the table by slice R2 from the Windows root store
and Microsoft's published root list. The intermediate is **not** pinned. On
2026-11-29 the v14 file was signed through "Microsoft Code Signing PCA 2024",
while the 2010 DirectX file uses "PCA 2011". Pinning an intermediate would have
broken on that rotation.

**Two pin modes.** Each table row uses exactly one mode.

1. **Hash pin.** The row names the exact URL, size and SHA-256. The SHA-256 is
   the authority: other bytes are refused. Core also checks that the file
   carries a valid Authenticode signature whose leaf is
   `O=Microsoft Corporation`, chaining to a pinned root key, evaluated at the
   signature's timestamp. That catches a row recorded from the wrong file.
   Whether the DirectX June 2010 file carries a timestamp countersignature is
   UNKNOWN until R2 reads it; its leaf expired on 2021-03-03. If a hash-pinned
   file has no timestamp, an expired chain does not block: Core checks the
   signer identity and the Authenticode digest only, records
   `signature_time: none` in the receipt, and the SHA-256 pin remains the
   authority. For
   these rows **revocation is not checked and its absence never blocks**:
   the exact bytes were reviewed when the row was written, and the observed
   DirectX intermediate (PCA 2011) expired on 2026-07-08, so its revocation
   data may no longer be served. A hash-pinned row therefore works offline.
2. **Signer pin.** The row names the permalink, the allowed final hosts and an
   identity the signed file must carry:
   - `WinVerifyTrust` succeeds for the file with whole-chain revocation
     checking. If revocation cannot be determined, the file is not run
     (`signature-revocation-unknown`).
   - The chain ends at a pinned root key. The leaf is
     `O=Microsoft Corporation, CN=Microsoft Corporation`, with the
     code-signing extended key usage.
   - The PE version resource, which the Authenticode hash covers, must name
     the expected product and original file name, for example
     `VC_redist.x64.exe`. This stops a redirect from serving a different
     Microsoft-signed program.
   - The product version must be at or above the row's floor. This stops a
     redirect from serving an older signed release with known faults.
   - For .NET, the file's SHA-512 must also equal the `hash` in the channel's
     `releases.json`. That file comes from the same Microsoft origin as the
     installer, so it adds only a consistency check (truncation, a stale
     mirror). It adds nothing against an attacker who controls that origin.
     The signer pin is the defense.

**New capability.** Core has no Authenticode code today (2.1). Slice R2 adds
the `windows-sys` features `Win32_Security_WinTrust` and
`Win32_Security_Cryptography`, new `unsafe` calls to `WinVerifyTrust` and the
signer and chain readers, root key extraction, and version-resource reading.
Off Windows the module refuses; mechanism A is Windows-only.

**Maintenance cost.** Visual C++ v14 and .NET are re-released, so a hash pin
there needs a new table entry for each vendor release. With a compiled table
([A5](#a5-where-the-vendor-table-lives)) that means an application release.
Until then the permalink serves bytes that no longer match, so nothing runs and
the offer falls back to the browser link with `vendor-pin-outdated`. The v14
re-release rate is UNKNOWN; slice R2 measures it from `Last-Modified` and the
URL's digest segment. A signer pin needs maintenance only when Microsoft
changes its root key, leaf subject or product naming. Frozen artifacts cost
nothing to hash-pin.

Decided as [A4](#a4-hash-pinning-or-signer-pinning) (2026-12-01): hash pins
for frozen artifacts; signer pins with product identity and a version floor for
Visual C++ v14 and .NET.

### 5.3 Detection before installation, and Recheck

Two reads exist and stay distinct:

- **Package bytes, before activation (R1).** During install or update review,
  Core runs the same assessment over the verified staged package, with the
  staged root as the installation root. The review shows "This game also needs
  Microsoft Visual C++ 2015–2022 (x64), which this PC doesn't have." The same
  report is attached to the install plan. It never blocks the install.
- **The installed program (existing).** `Library::runtime_prerequisites` reads
  the active installation on request and after a DLL launch failure.

**Recheck changes.** Under the A1 decision (option 2) Portcove does not start
the installer and gets no exit code: the player runs the revealed file and
then chooses Recheck. The automatic Recheck below belongs to R3, which is not
approved. After an installer exits, Core runs Recheck automatically
for the triggering installation. Success means Recheck now reports the family
`present`. An exit code alone never means success. If the installer reports
success but Recheck still reports `missing`, the outcome is
`installed-still-missing` and the browser link stays available.

An offer to install requires all of: the host affirmatively reports the family
`missing` for the program's architecture; a table row exists for that family
and architecture; and no install of that family is running on the host. A
family that is `unknown` gets the existing link only. A manifest declaration
([6.4](#64-what-a-manifest-may-and-may-never-supply)) adds the family to the
report with `declared_by_release: true`. Its `presence` is still the host's
answer, and an offer still needs the host to say `missing`.

### 5.4 Consent and elevation

The installer changes the whole PC and needs administrator rights. Windows
shows UAC each time an unelevated program starts an installer with `runas`,
unless the player has turned UAC off. Portcove cannot and does not skip it.

The owner decided per-install consent (A2) and option 2 of A1: the
player's choice starts the download and check, and Portcove then reveals the
verified file; UAC appears when the player runs it. The elevated start and
its supervision below describe R3, which is not approved.

- **Per-install consent (decided).** The notice shows
  **Install Microsoft Visual C++ (x64)**. Under A1 option 2, choosing it
  downloads and checks the file, then reveals it in File Explorer; Portcove
  shows no UAC prompt. The player runs the file, Windows' UAC names the
  verified publisher, Microsoft Corporation, and the player then chooses
  Recheck.
- **Standing consent (option not chosen, [A2](#a2-per-install-or-standing-consent)).** A
  setting **Get Microsoft runtimes automatically when a game needs them**.
  With it on, Core downloads and checks in the background only for a family
  the host reports `missing` for a program of an installed or staged game.
  A manifest declaration alone never starts a download, so a package cannot
  cause background downloads of up to about 100 MB (DirectX) by declaring
  runtimes. The player still chooses **Install** and still sees UAC.
- Core records each consent with its scope (one install, or the setting) in
  the receipt.
- Portcove never runs elevated, never asks to run elevated except through the
  installer start itself, and installs no service or scheduled task. An
  elevated helper of Portcove's own would be a second privileged component
  with its own update and signing duties ([14](#14-alternatives-considered)).

**Supervision.** An unelevated process cannot attach a debugger to an elevated
child or put it in its own Job. So the existing child-process supervision
([architecture](../ARCHITECTURE.md#child-process-boundary)) does not apply to
the elevated step. Core keeps the process handle from
`ShellExecuteExW(SEE_MASK_NOCLOSEPROCESS, "runas")`, waits for it and reads its
exit code. Cancelling in Portcove stops waiting; it cannot stop the vendor
installer. The result says so.

### 5.5 What Portcove executes, and with which arguments

Under the A1 decision (option 2) Portcove starts none of these programs; the
player runs the revealed file. The arguments and exit codes below apply only
if R3 is approved later. The table row fixes every argument. No upstream,
manifest or player input reaches the command line.

| Family                    | Started program                                                                             | Proposed arguments (only with R3)            | Elevated                                                  |
| ------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------- | --------------------------------------------------------- |
| Visual C++ v14            | The verified `VC_redist.{arch}.exe`                                                         | `/install /passive /norestart`               | Yes                                                       |
| Visual C++ 2010–2013      | The verified legacy redistributable                                                         | **UNKNOWN** until R2 observes each installer | Yes                                                       |
| .NET runtime              | The verified `windowsdesktop-runtime-…-win-{arch}.exe` or `dotnet-runtime-…-win-{arch}.exe` | `/install /passive /norestart`               | Yes                                                       |
| DirectX June 2010, step 1 | The verified `directx_Jun2010_redist.exe`                                                   | `/Q /T:{folder}`                             | **UNKNOWN**: whether it requests elevation (only with R3) |
| DirectX June 2010, step 2 | `DXSETUP.exe` in that folder, after the exact extracted set matched its pins                | `/silent`                                    | Yes                                                       |

Nothing was executed for this design, so every argument above is a proposal
from the installers' documented conventions. `/passive` is meant to show
Microsoft's own progress without questions; `/quiet` is the alternative if the
owner prefers no vendor window. Only if R3 is approved later do slices R3 to
R5 confirm every argument and exit code on a native Windows host and record
the observation separately from fixtures; under option 2, R2, R4 and R5 never
start an installer.

**Exit codes.** Standard Windows Installer and Burn codes map to typed outcomes.
Any other code is `installer-failed` with the code kept.

| Exit code                     | Meaning                                    | Outcome                          |
| ----------------------------- | ------------------------------------------ | -------------------------------- |
| 0                             | Success                                    | Recheck decides                  |
| 3010                          | Success, restart required                  | `restart-required`, then Recheck |
| 1638                          | A same or newer version is already present | Recheck decides                  |
| 1618                          | Another installation is in progress        | `installer-busy`                 |
| 1602                          | The player cancelled the installer         | `installer-cancelled`            |
| 1223 (from `ShellExecuteExW`) | The player declined UAC                    | `elevation-declined`             |

**Where the elevated step runs, and what remains.** The elevated installer
loads DLLs from its own folder before system folders for some names. Any
folder the player's own account can write is a folder another program running
as the player can plant a DLL in. Without an elevated component of its own,
Portcove cannot create a folder the player's account cannot write. So:

- Each run uses a new, randomly named, empty folder under Portcove's cache.
  A file downloaded earlier is reused only by copying it into the new run
  folder and verifying it again there through a held handle. It opens the installer with sharing that denies write and
  delete, verifies through that handle and keeps it open until exit.
- Immediately before the start, Core checks that the folder holds exactly the
  expected set: the installer alone, or for DirectX step 2 exactly the pinned
  extracted set, each file hash-verified and held open with the same sharing.
  Any extra or changed entry refuses the start (`vendor-folder-changed`).
- This narrows but does not close the window: a file can be added after the
  check and before the installer loads it. Whether a directory handle can block
  that is UNKNOWN until R2 tests it on Windows. Whether Microsoft's v14 and .NET
  bundles copy themselves to a protected location before loading DLLs is also
  UNKNOWN until R2 observes it.
- **Residual risk, stated for the owner:** a program already running as the
  player can try to turn Portcove's elevated start into administrator code
  execution. The 2010–2013 redistributables and DirectX's `DXSETUP.exe` are the
  likeliest to be affected. The browser handoff has the same exposure when the
  player runs a download from the Downloads folder; Portcove's start adds the
  fact that Portcove asked for the prompt. Option 2 of
  [A1](#a1-may-portcove-download-and-start-a-microsoft-runtime-installer)
  avoids Portcove starting it.

The cached files are deleted after a `present` Recheck.

### 5.6 Failure, rollback and offline behaviour

- **Rollback.** Portcove does not roll back a vendor runtime. Microsoft's
  installers use Windows Installer transactions, and these runtimes are
  designed to be shared and backward-compatible. A failed install leaves the
  host as Windows Installer left it. Portcove changes no game files in either
  case, so there is nothing of Portcove's to roll back.
- **Restart.** `restart-required` asks the player to restart Windows. Recheck
  runs again at the next start and on demand.
- **Offline.** With no network, the offer becomes the existing browser link
  plus "Portcove couldn't reach Microsoft's download." A file downloaded
  earlier may be used offline: it is copied into a fresh run folder and
  verified again through a held handle (5.5). For a hash-pinned row that needs
  no network, because revocation is never checked (5.2). A signer-pinned file
  is re-verified the same way; if
  revocation cannot be checked, the outcome is `signature-revocation-unknown`
  and the browser link stays available.
- **Partial download.** Resumes with the existing temporary-failure rule. The
  check runs on the complete file only.
- **Repeated failure.** After a failure, Core does not re-offer the same family,
  architecture and file SHA-256 automatically (for example after a
  standing-consent download). The notice shows the last outcome, **Install**
  stays available for the player to try again, and the link stays available. A
  different vendor file, an application update or a `present` Recheck clears it.

### 5.7 What is recorded durably, and where

Core adds one library table, `windows_runtime_installs`, in a schema migration that slice R2 owns, because R2 already writes receipts.
It is provenance, not authority: presence is always the live host read.

| Field                                                  | Meaning                                                               |
| ------------------------------------------------------ | --------------------------------------------------------------------- |
| `id`, `started_at`, `finished_at`                      | Receipt identity and times                                            |
| `family`, `architecture`                               | The `WindowsRuntime` value and architecture                           |
| `table_row`, `pin_mode`                                | Which compiled row and mode applied                                   |
| `request_url`, `final_url`                             | The permalink and the final allowlisted URL                           |
| `size`, `sha256`                                       | The exact bytes executed or revealed                                  |
| `signer_subject`, `root_key_sha256`, `product_version` | What the signature check established                                  |
| `consent`                                              | `per-install` or `standing`, and the triggering port and installation |
| `exit_code`, `outcome`                                 | Raw code and typed outcome                                            |
| `recheck_presence`                                     | `present`, `missing` or `unknown` after exit                          |

Rows are kept. They support repeated-failure suppression and support bundles.
One row is written per player-approved installer run or reveal. Under the A1
decision (option 2) every row is a reveal, so it has no exit code.

### 5.8 Linux, macOS and Proton

- **Linux and macOS native ports.** Out of scope. The families are
  Windows-only. Host libraries come from the system's package manager, which
  #9504 excludes.
- **Windows programs under Wine or Proton.** Out of scope. Runtimes there
  belong to the Wine prefix, which also holds player data. Changing a prefix
  would make Portcove an owner of that prefix. The report stays `unknown` on
  these hosts, as today.
- **Windows on Arm.** Detected today, reported `unknown`. Offers need slice R6
  ([5.1](#51-which-runtimes)). An x64 program on Arm64 needs the x64 runtime;
  the existing architecture result already selects the program's
  architecture, not the host's.

### 5.9 Why this is not a second runtime-replacement owner

The [integration ownership](../CATALOG.md#integration-ownership) rule says each
installation has one owner for replacing **its** runtime: the game's own
program and files. Mechanism A installs host-wide Microsoft components outside
every game folder. After installation:

- Windows servicing and Microsoft own their updates and removal. Portcove never
  updates, repairs or uninstalls them.
- Portcove's installation manifest, rollback, backup and removal never include
  them.
- A game installation's owner (Portcove, the player or upstream) does not
  change.

Portcove is a one-time, consented facilitator, like the browser download it
replaces. The alternative that **would** make Portcove an owner is placing a
private runtime inside or beside a game folder. This design rejects it
([14](#14-alternatives-considered)).

## 6. Mechanism B: release-shipped setup manifest

### 6.1 What counts as a release-shipped setup manifest

Exactly one file name, matched byte for byte: `portcove-setup.json`. It counts
only in one of two places:

- the package root; or
- the single top-level folder, when the package has exactly one, which is the
  same root normalization package shapes use.

Any other location is ignored. In an allowed location, a second entry whose
name equals `portcove-setup.json` ignoring case (for example
`Portcove-Setup.json`) makes the manifest `manifest-ambiguous`, and both are
ignored, because case-distinct names collide on Windows. A single entry whose
name differs only in case is not a manifest; M0 reports it as a nomination.

Only that file produces `FactSource::ReleaseMetadata`. An upstream's own
existing file (`release_manifest.json`, `build-info.json`, a `game.toml`) is
not a Portcove manifest. If it is worth reading, a reviewed, versioned
`FactSource::FamilyExtractor` for that one family reads it, at its lower rank.
That keeps ReleaseMetadata's meaning simple: the developer wrote this file for
Portcove, under Portcove's published schema.

A sidecar release asset is not accepted in version 1. A separate asset is a
separate download whose bytes the package pin does not cover
([14](#14-alternatives-considered)).

### 6.2 Where it is read

1. **Pipeline.** Core's listing-artifact inspection reads it from the
   digest-verified archive ([6.9](#69-generated-registration-and-the-facts-job)).
2. **Installation.** Core reads it from the verified staged package, before
   activation, for a managed install or update. It never reads it from an
   active installation folder, which the game may have changed.

Neither path fetches anything. Both read a regular file through the existing
bounded reader. A symlink, junction, device or special file is
`manifest-unreadable`; a file over the size bound is `manifest-too-large`
([9](#9-limits-and-their-classes)). Both outcomes are recorded and shown in
inspection and facts, never silently dropped.

### 6.3 Schema, version 1

```json
{
  "portcove_setup_manifest": 1,
  "required_features": [],
  "platforms": {
    "windows-x86-64": {
      "program": "bin/Example.exe",
      "working_directory": "bin",
      "windows_runtimes": ["visual_cpp_2015_or_later"]
    },
    "linux-x86-64": { "program": "bin/example" }
  },
  "inputs": [
    {
      "id": "base-game",
      "label": "Example Game (PC, 1.1)",
      "accepted": [{ "size": 123456789, "sha256": "…64 hex…", "name": "DATA.PAK" }],
      "place": "data/DATA.PAK"
    }
  ],
  "player_data": [
    { "kind": "saves", "base": "install", "path": "saves" },
    { "kind": "settings", "base": "user-config", "path": "ExampleGame" }
  ]
}
```

Field rules:

- `portcove_setup_manifest` is the major version, an integer. Version 1 is
  this table.
- `required_features` lists named additions within version 1, like
  definition `required_features` ([#8496](https://github.com/boburning/portcove/pull/8496)).
  A reader that does not know a listed feature ignores the whole manifest as
  `manifest-unsupported`.
- Unknown fields make the manifest `manifest-invalid`, so a typo is never
  silently dropped.
- Platform keys are Portcove's platform names. Unknown keys are ignored.
- Every path uses the existing relative-path grammar: no absolute path, drive,
  `..`, empty segment, `.` segment or alternate data stream. A path that
  resolves through a symlink or junction in the staged package is refused.
- `program` and `working_directory` are package-relative.
- `windows_runtimes` takes only the `WindowsRuntime` values Core knows.
- `inputs[].accepted[]` gives size and SHA-256. `name` is a hint for the
  player. `place` is install-root-relative, must not equal, contain or lie
  inside any package member or any protected data path, and in version 1 is
  descriptive only: placement of originals still comes from the catalog's
  reviewed contract.
- `player_data[].kind` is `saves`, `settings` or `generated`. `base` is
  `install`, or one of the closed known folders of the proposed
  [external roots contract](INTEGRATION-CONTRACTS.md#c3-external-roots-and-typed-checks-nativeexternal-roots-v1)
  (`user-config`, `user-data`, `documents`).
- `player_data[].path` is non-empty. With `base: install` it must not equal,
  contain or lie inside any package member (the reviewed shape's programs,
  DLLs and other files); a location that overlaps the package is refused,
  because preserving it would carry old binaries across a verified update.
  The reviewed `persistent_overlap` of a package shape (`package_shape.rs:149`)
  stays a reviewed catalog decision, never a manifest one. With an external
  base the first segment must be a per-game folder name; the base itself is
  never accepted.
- The document is UTF-8 JSON, read within the bound in [9](#9-limits-and-their-classes).

Core generates the JSON Schema from its types and publishes it with the
catalog documentation. The schema is the developer-facing contract.

### 6.4 What a manifest may and may never supply

**May describe, narrow or add protection:**

| Fact                            | Effect                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Program entry per platform      | A `release-metadata` claim that one named member is the player for that platform. It is used only if the member is a regular file, its header machine is platform-true, and an `exact-release-structured` source lists it as a player candidate (outside tool, installer and server locations). A member no structured source classified is **withheld**, never treated as safe. Disagreement and adoption without a person follow [6.6](#66-precedence-and-conflicts) and [B5](#b5-may-a-manifest-choose-the-program-without-a-person). |
| Working directory               | Inside the package root only.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Windows runtimes                | Adds the family to the report with `declared_by_release: true`. Presence is still the host's answer. It never adds a URL, an installer or a download.                                                                                                                                                                                                                                                                                                                                                                                    |
| Required inputs and hashes      | Description for the player and for #965's matching. A nomination for a reviewed source contract ([B3](#b3-may-a-manifests-input-hashes-admit-a-players-original)). Never admission by itself.                                                                                                                                                                                                                                                                                                                                            |
| Saves, settings, generated data | Adds preservation: an `install`-based location is preserved across update and removal like a `persistent_paths` entry. An external location is never deleted by Portcove. Inclusion of an external location in backup or export needs the reviewed catalog ([9](#9-limits-and-their-classes)). A path already protected stays protected whatever the manifest says.                                                                                                                                                                      |

**May never supply or override:**

- Identity: the port id, listing id, repository, release, tag or version.
- Any checksum or size of the package itself, or of any other release asset.
- Acquisition tier, waiting period, pins or the [rights basis](../CATALOG.md#rights-basis-for-upstream-hosted-packages).
- Typed restrictions or holds of any kind, or their removal.
- Trust decisions: executable trust, runtime-replacement owner, integration
  route, the vendor runtime table, signer pins.
- Anything that runs code: setup, preparation, build, conversion, scripts,
  hooks, launch arguments or environment variables. A prepare step is decision
  [B4](#b4-may-a-manifest-name-a-step-that-runs-code).
- Data roles that allow deletion, removal of protection from any path, a data
  location overlapping package members, or a whole external base.
- Paths outside the package (for programs) or outside the allowed bases (for
  data).
- At the client, a program different from the one the signed catalog or the
  current installation already selected ([6.6](#66-precedence-and-conflicts)).

### 6.5 Verification and the trust boundary

The manifest's authority is the upstream's, and it is bounded by what Portcove
checks independently:

1. The package bytes match a pinned SHA-256 (catalog, curated pin or facts
   pin). The manifest is inside them, so it has exactly the trust of the
   package. It has no signature of its own and needs none.
2. Every fact passes the checks in 6.3 and 6.4. A program claim is
   cross-checked with structured player candidates and the header machine.
   Paths go through the existing path-safety rules plus the overlap rules.
3. The facts table records the manifest's path, size and SHA-256. A changed
   manifest is a changed package, which is already a pin conflict.

### 6.6 Precedence and conflicts

**Candidate set and selection.** Two kinds of program facts exist and must
not be confused:

- A **candidate set** is the list of players an `exact-release-structured`
  claim found in the package, outside tool, installer and server locations.
  It says which members could be the player. It does not choose one.
- A **selection** names exactly one member as the player for a platform. Today
  a selection comes from a reviewed `stable-declaration` (a reviewed selector
  or curated pin), a reviewed `route_facts_v1` enrollment, or a candidate set
  with exactly one program. A manifest program claim is a selection.

**New member-level contradiction rule (slice M1, Core `route_facts`).** Today
`assign_role` compares only whole-asset roles (2.3). M1 adds:

- A manifest member inside the candidate set is agreement with the set.
- A manifest member equal to another authorizing selection is agreement.
- A manifest member that differs from another authorizing selection (for
  example a `stable-declaration`) makes the player unknown and adds a new hold,
  `contradictory-player`. No rank wins.
- A manifest member outside the candidate set, or with no candidate set at
  all, is withheld: it adds no player and supplies no hold by itself.
- `FilenameSuggestion` and other non-authorizing claims never contradict and
  never win.

**A manifest choosing among several candidates.** When the candidate set has
several programs and no other selection exists, the identity is
`ambiguous-player` today. [CATALOG](../CATALOG.md#generated-user-selected-registration)
allows only a reviewed `route_facts_v1` enrollment to offer such a release,
because a second program can be a launcher or a second title. A manifest
naming one candidate could resolve this in catalog generation **without any
person reviewing it**. Whether it may was owner decision
[B5](#b5-may-a-manifest-choose-the-program-without-a-person); the owner chose
"reviewed enrollment". So the manifest's choice is a nomination in the
review queue and generation keeps `ambiguous-player` until a person enrolls
it.

**Program change between releases.** For a definition with a reviewed
selection, a later manifest naming a different program is
`contradictory-player` in generation and waits for a person. For a generated
identity with no reviewed selection, the outcome follows B5, decided as
reviewed enrollment: the change needs a person. At the client, Core
accepts a manifest program claim only when it equals the program the signed
catalog or the current installation already selected; otherwise the client
ignores it and records `manifest-program-unreviewed`. So the client read never
changes what runs.

**Data locations.** Union, never replace, under the overlap and per-game
folder rules of 6.3. A manifest location that the rules refuse is recorded as
`manifest-location-refused` and has no effect; other facts still apply.

**Input hashes.** The catalog's enforced contract always decides admission. A
manifest hash the contract does not accept is recorded as
`manifest-input-unreviewed` for the review queue; it changes nothing at the
client.

**Partial manifest.** Each fact is independent. A manifest naming only a
Windows program supplies only that. Missing facts fall back to the catalog.

**Absent, invalid, unsupported, too large or ambiguous manifest.** The catalog
applies exactly as today. The typed reason is recorded and visible in
inspection and the facts table.

### 6.7 Versioning

- A new major version is a new integer. Core ignores a major it does not know
  (`manifest-unsupported`) and uses the catalog.
- Additions within a major are named features. Old readers ignore manifests
  that require them. New readers read old manifests.
- The parser version is part of the facts provenance (`parser`,
  `parser_version`), so a parser change re-derives facts, as for other parsers.
- A developer who wants older Portcove releases to keep working ships a
  manifest without new features. The fallback is always the catalog.

### 6.8 Producing `FactSource::ReleaseMetadata`

`FactSource::ReleaseMetadata { document }` is produced only by Core's manifest
reader. `document` becomes `"{package-relative path}@{sha256}"`, so a fact
names the exact manifest bytes. Two places produce it:

- **Inspection** (`catalog inspect-listing-artifact`) adds `release_metadata`
  to its result: `status` (`absent`, `valid`, `invalid`, `unsupported`,
  `unreadable`, `too-large`, `ambiguous`), path, size, SHA-256,
  `parser_version`, the parsed facts and each refused fact with its reason.
  Program facts become `RoleClaim`s with this source, subject to 6.6.
- **Installation.** Core's staged-package read builds the same claims for the
  exact package being installed, subject to 6.6's client rule.

### 6.9 Generated registration and the facts job

The facts job and its table are owned by another lead right now
(`scripts/listing-package-facts.mts`). This design only names what the next
facts table format would carry; it changes none of that code. Slices R0 and M0
stop at Core inspection and local re-inspection.

- Each archive entry would gain `release_metadata` (as in 6.8),
  `manifest_like` (M0's nominated names) and `runtime_requirements` (R0).
- Catalog generation would read `release_metadata` program claims beside the
  existing `exact-release-structured` players, under 6.6. Whether a manifest
  naming one of several candidates resolves `ambiguous-player` without a
  person is [B5](#b5-may-a-manifest-choose-the-program-without-a-person),
  decided: it does not, and a person enrolls it. A
  manifest naming a different program from another authorizing selection
  blocks with the new `contradictory-player` reason, which M1 adds to
  Core and M2 adds to `scripts/catalog-generated-registration.mts`.
- Generated registration stays registration-only. A manifest never turns it
  into a managed route; that stays the work of
  [automatic managed acquisition](AUTOMATIC-MANAGED-ACQUISITION.md).
- Declared inputs with hashes become queue rows for source-contract review,
  grouped by original game. They never create an enforced contract
  automatically ([B3](#b3-may-a-manifests-input-hashes-admit-a-players-original)).
- CI reproduction re-reads the same digest and must produce the same
  `release_metadata` result, like every other fact.

### 6.10 A developer "prepare" step

Many upstreams need a step after extraction: extract assets from the original,
build a cache, convert a disc. Portcove already runs reviewed upstream
preparation for some definitions (`setup_executable_hints`, `setup_arguments`,
`upstream-managed-setup`), under the child-process boundary. That boundary
gives Job and debugger supervision of the process tree. It does **not** confine
which files a tool writes. Letting a manifest name such a step would let
release content decide what Portcove runs. That was an owner decision with
options ([B4](#b4-may-a-manifest-name-a-step-that-runs-code)); the owner
decided no for version 1. Version 1 has no such field, and an unknown field
is invalid, so no manifest can add one by
accident. Open PR #9513 (guided download and registration for self-updating
upstreams) is adjacent to this topic and does not depend on it.

## 7. Data model

| Item                                                                   | Kind                                  | Writer                         | New?                                                                                                |
| ---------------------------------------------------------------------- | ------------------------------------- | ------------------------------ | --------------------------------------------------------------------------------------------------- |
| Vendor runtime table                                                   | Compiled Core data                    | Reviewed Core change           | New; replaces the URL constants' role                                                               |
| `windows_runtime_installs`                                             | Library table, receipt rows           | Core                           | New, one schema migration                                                                           |
| Standing-consent setting                                               | Library setting                       | Core, from the player's choice | Not added: [A2](#a2-per-install-or-standing-consent) chose per-install consent                      |
| `RuntimePrerequisite.declared_by_release`                              | New boolean field                     | Core                           | Set when a manifest names the family; `presence` keeps its meaning, and offers still need `missing` |
| Install-plan runtime report                                            | Field on the existing plan            | Core                           | New (R1)                                                                                            |
| `contradictory-player` hold                                            | New `RouteHold` value                 | Core                           | New (M1)                                                                                            |
| `portcove-setup.json` schema                                           | Core types plus generated JSON Schema | Reviewed Core change           | New                                                                                                 |
| Inspection `release_metadata`, `manifest_like`, `runtime_requirements` | CLI JSON result                       | Core                           | New fields on an existing command                                                                   |
| Facts table fields                                                     | Generated JSON                        | Facts worker (other lead)      | Specified here, implemented by that owner                                                           |

## 8. Typed failure outcomes

Every outcome is typed and keeps the browser link as a fallback where it
applies. None changes game files or player data.

| Outcome                                                                               | Where              | Cause                                                                                         | What the player sees                                                             | Automatic recovery                                                                |
| ------------------------------------------------------------------------------------- | ------------------ | --------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `vendor-unreachable`                                                                  | Client             | No network, DNS, 5xx, timeout                                                                 | "Portcove couldn't reach Microsoft's download. You can open it in your browser." | Next offer retries; partial bytes resume.                                         |
| `vendor-redirect-refused`                                                             | Client             | A hop left the allowlist or exceeded the redirect policy                                      | Same as above                                                                    | None needed; link stays. Logged for the table owner.                              |
| `vendor-pin-outdated`                                                                 | Client             | A hash-pinned permalink now serves other bytes that pass the signer, product and floor checks | Same as above                                                                    | An application update with a new row.                                             |
| `vendor-digest-mismatch`                                                              | Client             | Bytes differ from a hash pin and fail the signer checks, or differ from `releases.json`       | "The downloaded file didn't match Microsoft's published file, so it wasn't run." | File deleted; next offer downloads again.                                         |
| `vendor-oversize`                                                                     | Client             | A signer-pinned download exceeded its row's size bound                                        | Same as `vendor-unreachable`                                                     | An application update with a new bound.                                           |
| `vendor-signature-refused`                                                            | Client             | Signature, root key, product, or floor check failed                                           | Same as `vendor-digest-mismatch`                                                 | Same.                                                                             |
| `signature-revocation-unknown`                                                        | Client             | Revocation could not be checked for a signer-pinned file                                      | "Portcove couldn't check the file's signature right now."                        | Next online offer.                                                                |
| `vendor-folder-changed`                                                               | Client             | The run folder held an unexpected or changed entry before the start                           | "The installer folder changed before it could start, so it wasn't run."          | A fresh folder on the next attempt.                                               |
| `elevation-declined`                                                                  | Client             | UAC declined                                                                                  | "Installation didn't start because Windows permission wasn't given."             | The player can choose **Install** again.                                          |
| `installer-cancelled`                                                                 | Client             | Exit 1602                                                                                     | "The Microsoft installer was cancelled."                                         | Same.                                                                             |
| `installer-busy`                                                                      | Client             | Exit 1618                                                                                     | "Another installation is running. Try again when it finishes."                   | Offered again at next Recheck.                                                    |
| `installer-failed`                                                                    | Client             | Any other non-success code                                                                    | "The Microsoft installer stopped with code {n}."                                 | Not re-offered automatically for the same file; manual **Install** and link stay. |
| `restart-required`                                                                    | Client             | Exit 3010                                                                                     | "Restart Windows to finish installing."                                          | Recheck at next start.                                                            |
| `installed-still-missing`                                                             | Client             | Success code, Recheck still `missing`                                                         | "Installation finished, but the game still can't find {runtime}."                | Link stays; repeated-failure rule applies.                                        |
| `manifest-absent`                                                                     | Both               | No `portcove-setup.json`                                                                      | Nothing                                                                          | Not a failure.                                                                    |
| `manifest-invalid`, `manifest-unreadable`, `manifest-too-large`, `manifest-ambiguous` | Both               | Bad JSON, unknown field, link or special file, over the bound, two case variants              | Nothing at the client; recorded in inspection and facts; catalog applies         | A later release with a valid manifest.                                            |
| `manifest-unsupported`                                                                | Both               | Unknown major or required feature                                                             | Same                                                                             | An application update.                                                            |
| `manifest-location-refused`                                                           | Both               | A data location or `place` broke a path rule                                                  | Same; other facts apply                                                          | A later release.                                                                  |
| `manifest-program-unreviewed`                                                         | Client             | Manifest names a program other than the signed catalog's or installation's selection          | Nothing; the selected program runs                                               | A signed catalog change.                                                          |
| `contradictory-role`, `contradictory-player`                                          | Generation, client | Authorizing sources disagree on role or on the player member                                  | Existing hold wording                                                            | A person's review or a later release.                                             |
| `manifest-input-unreviewed`                                                           | Generation         | Declared input hash not in the enforced contract                                              | Nothing at the client                                                            | A reviewed contract change.                                                       |

## 9. Limits and their classes

Classes follow the [restriction register](../RESTRICTION-REGISTER.md#how-to-read-this-register).

| Limit                                                               | Class       | Reason and disposition                                                                                                                                                                                                                                                                                                                       |
| ------------------------------------------------------------------- | ----------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Vendor host allowlist                                               | 2           | Identity: only Microsoft's hosts serve vendor bytes. Adding a host is a reviewed table change.                                                                                                                                                                                                                                               |
| Exact size for hash-pinned files                                    | 2           | Integrity: part of the pin.                                                                                                                                                                                                                                                                                                                  |
| Size bound per signer-pinned row                                    | 2           | Containment: a redirect must not stream unbounded bytes into the cache. Each row's value is set by R2 from observed vendor sizes; the value is UNKNOWN until then. Over the bound is `vendor-oversize` and the link remains, so no game is lost.                                                                                             |
| Redirects per download, 5                                           | 2           | Containment against redirect loops, in a new vendor scope using the custom-policy pattern of `definition_acquisition.rs` `redirect_policy`. The value equals that scope's validated cap (line 148); every observed chain used 2 hops. Past the bound is `vendor-redirect-refused` and the link remains.                                      |
| One vendor installer at a time per host                             | 1           | Windows Installer runs one installation at a time (exit 1618).                                                                                                                                                                                                                                                                               |
| No automatic re-offer of an identical failed file                   | Not a limit | No count: one failure of a file stops only automatic re-offers of that same file. The player's manual **Install** and the link are always available.                                                                                                                                                                                         |
| `windows_runtime_installs` growth                                   | Not a limit | One row per player-approved run or reveal; nothing is refused at any size. Rows are small and reported in support bundles.                                                                                                                                                                                                                   |
| Existing `windows_runtime.rs` bounds                                | Unchanged   | Register row SC-33 (class 3) and the class 1 and UNKNOWN rows for `SECTION_LIMIT`, `OPTIONAL_HEADER_LIMIT`, `IMPORT_DESCRIPTOR_LIMIT`, `RUNTIME_CONFIG_LIMIT` and others. R0's re-inspection of real packages supplies the evidence those UNKNOWN rows ask for.                                                                              |
| Manifest document size                                              | UNKNOWN     | A bound is needed to contain an untrusted parse (class 2 purpose). No value is proposed until M0 measures sizes of real manifest-like files; M1 sets it with that evidence and adds a register row. Over the bound is `manifest-too-large`, visible in inspection and facts, and the catalog applies. Entry counts are bounded only by size. |
| Manifest locations: root or the single top folder                   | 2           | Identity: one unambiguous document per package.                                                                                                                                                                                                                                                                                              |
| Closed vocabularies (platforms, runtime families, data bases)       | 2           | Containment: a manifest cannot name a capability Core lacks. They grow with Core.                                                                                                                                                                                                                                                            |
| External data locations need a per-game folder; backup needs review | 2           | Containment of backup and export scope: a manifest cannot put a whole known folder (for example all of AppData) into Portcove's preservation or backups. Inclusion in backup follows the reviewed catalog, so there is no numeric bound.                                                                                                     |
| Downloaded installer kept until a `present` Recheck                 | 3           | Bounded unit: the latest verified file per family and architecture. Each run copies it into a new run folder and verifies it again through a held handle (5.5). Deleted on success; replaced by the next download.                                                                                                                           |

No class 4 limit is added.

## 10. Security analysis

| Attacker controls                                        | Can                                                                                                                                                                                                                                                                                                                                                                | Cannot                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **An upstream release** (account or CI compromise)       | Ship a manifest naming a structured player candidate in its own package. In the pipeline, that choice is only a nomination: the owner chose B5's reviewed enrollment, so a person decides among several candidates. Declare unneeded runtimes, which only add a `declared_by_release` mark. Declare per-game data folders to preserve. Declare wrong input hashes. | Change an already-pinned package: the bytes would not match the pin. Supply a URL, file or argument Portcove runs elevated. Start a download. Select an unclassified member, or override another authorizing selection, without a hold. Change the program from the client side. Remove protection, overlap package files, claim a whole known folder, or write outside allowed roots. Admit an original by hash. Change tier, rights or holds. Run a prepare step. |
| **A network path** (proxy, DNS, Wi-Fi)                   | Block or delay downloads: `vendor-unreachable`, link remains.                                                                                                                                                                                                                                                                                                      | Substitute bytes: TLS to allowlisted hosts, then hash or signature checks. Inject a manifest: manifests are only read from pinned package bytes, never fetched.                                                                                                                                                                                                                                                                                                     |
| **A vendor URL or origin** (`aka.ms` redirect, CDN path) | Serve a different Microsoft-signed file, or deny service. For .NET, serve a matching `releases.json` hash for whatever it serves.                                                                                                                                                                                                                                  | Run a different Microsoft program: product name and original file name must match. Downgrade: the version floor. Redirect off Microsoft's hosts. Serve unsigned or third-party-signed bytes: the root is pinned by key. Change a hash-pinned file.                                                                                                                                                                                                                  |
| **Microsoft's code-signing itself**                      | Everything Windows Update would also allow.                                                                                                                                                                                                                                                                                                                        | Out of scope. Hash-pinned frozen rows still refuse new bytes.                                                                                                                                                                                                                                                                                                                                                                                                       |
| **Another program running as the player**                | Delete the cache folder: the download repeats. Try to plant a DLL in the run folder after Core's exact-set check, which an elevated installer may load ([5.5](#55-what-portcove-executes-and-with-which-arguments)). Already read and change the player's own files and games.                                                                                     | Replace a held-open installer or extracted file. Add an entry before Core's check without `vendor-folder-changed`. Make Portcove start an installer without the player's click and UAC.                                                                                                                                                                                                                                                                             |
| **The facts pipeline inputs**                            | Nothing beyond today. A manifest is read by Core's parser inside the reproduced inspection.                                                                                                                                                                                                                                                                        | Make generation accept a manifest fact that CI reproduction does not reproduce.                                                                                                                                                                                                                                                                                                                                                                                     |

**Residual risks.**

- **Elevation that Portcove initiates.** With A1 option 3, Portcove asks
  Windows for an administrator prompt. Players may learn to approve prompts
  that appear after Portcove actions. The prompt names Microsoft as the
  verified publisher, and Portcove only asks after a click. The owner chose
  option 2, so this risk does not arise unless R3 is approved later.
- **DLL planting.** A program already running as the player may turn the
  elevated installer start into administrator code execution through DLLs in
  the run folder (5.5). It is narrowed, not closed. Under option 2 the
  player starts the revealed file, with the same exposure as a browser
  download. The legacy Visual C++
  installers and `DXSETUP.exe` are the likeliest to be exposed.
- **Vulnerable genuine installers.** A genuine Microsoft installer with a flaw
  affects the PC. The version floor excludes known-bad versions only once a
  row records them; frozen legacy installers cannot be fixed by Microsoft.
- **Upstream code.** An upstream can always ship a harmful game program in a
  package Portcove pins. That risk exists today and is governed by acquisition
  tiers, the waiting period and rights review. The manifest adds no new way to
  run code.
- **Standing consent bandwidth.** If chosen, background downloads of about
  19 MB (v14) to 100 MB (DirectX) may happen without a click, only for families
  the host reports missing. The owner chose per-install consent (A2), so this
  does not arise.

## 11. For the owner: what changes, in plain language

### 11.1 What changes in what Portcove downloads, executes, verifies or trusts

**Mechanism A, under A1 option 2 (decided 2026-11-29):**

- Portcove will **download** Microsoft runtime installers itself, from
  Microsoft's own sites only: `aka.ms` (redirect),
  `download.visualstudio.microsoft.com`, `download.microsoft.com`,
  `builds.dotnet.microsoft.com` and `dotnetcli.blob.core.windows.net`.
- Portcove will **verify** each file before anyone runs it. A file that never
  changes must match its recorded fingerprint (SHA-256). A file Microsoft
  updates must carry a Microsoft signature from a pinned Microsoft key, the
  right product name and at least a minimum version. This needs new
  signature-checking code in Portcove.
- Portcove **shows** the checked file in File Explorer and the player runs
  it. Portcove never starts it (option 3, where Portcove starts it after the
  player clicks **Install** and approves Windows' administrator prompt, was
  not chosen). The installer changes the whole PC, not just the game.
- Portcove will **trust** Microsoft's code-signing root for these files. It
  will not trust any other vendor or host.
- Portcove will **record** each revealed file in the library.
- **Risks that remain:** another program already running on the player's
  account could try to use the installer's administrator rights by placing
  files beside it. A genuine Microsoft installer can itself have flaws. The
  administrator prompt comes from the player running the file, not from a
  Portcove action.
- Unchanged: detection, the browser link and Recheck still work. Portcove
  never runs as administrator itself and installs no background service.

**Mechanism B:**

- Portcove will **read** one file, `portcove-setup.json`, from inside packages
  it already verified. It downloads nothing new.
- Portcove will **trust** that file only to describe: which program to start,
  which original files are needed, where saves and settings are, and which
  Microsoft runtimes are needed.
- Portcove will **never** let it change fingerprints, identity, rights, holds
  or trust, run anything, or accept a player's original by itself. Read on a
  player's PC, it never changes which program runs.
- **Decided choice:** when a package has several possible game programs, a
  manifest could pick one during catalog generation without anyone reviewing
  it. Today that needs a person, and decision B5 keeps it that way: the
  manifest's choice is a nomination for a person's review.
- When the file disagrees with Portcove's reviewed facts, the game waits for
  review instead of Portcove picking a side.

### 11.2 Owner decisions, decided

The owner decided A1 and B5 on 2026-11-29 and the others on 2026-12-01. The
options and reasoning below are the record of what was considered. Every
decision follows the recommendation except A1.

#### A1. May Portcove download and start a Microsoft runtime installer?

This revisits parts of #6374's non-goals and the architecture sentence
"Running Microsoft installers is outside this boundary". It does not revisit
"package manager" or "helper installation": neither is proposed.

- **Option 1: keep today's link (no change).** Cost: none. The player still
  finds, downloads, runs and returns to Recheck for every missing runtime.
- **Option 2: download and verify, then reveal the file for the player to
  run.** Revisits "background transfer" only. Portcove never starts the
  installer, so Portcove never initiates an administrator prompt. Cost: the
  verification work and receipts table (library migration) of R2, one extra
  player step, and no exit code, so the
  player chooses Recheck afterwards. DLL planting remains possible when the
  player runs it, as with a browser download.
- **Option 3: download, verify, start with fixed arguments after a click and
  UAC, then Recheck.** Revisits "background transfer" and "automatic process
  execution". Cost: R2 (including its library migration) and R3, native Windows testing,
  and Portcove now asks Windows to run Microsoft code with administrator
  rights, with the residual risks in [10](#10-security-analysis).
- **Recommendation: option 3**, because it removes the most setup steps while
  keeping every check and the player's explicit approval. Option 2 is the
  lower-risk step if the owner prefers Portcove never to initiate elevation;
  it is also R3's prerequisite, so choosing it first loses no work.
- **Decided 2026-11-29: option 2.** Portcove downloads and verifies, then
  reveals the file for the player to run; it never starts the installer.
  This differs from the recommendation (option 3), so R3 (start with
  elevation) is not approved and stays unscheduled.

#### A2. Per-install or standing consent?

- **Per-install (recommended).** Each install starts with a click. Nothing
  downloads before that.
- **Standing setting, off by default.** Downloads and checks happen in the
  background when the host reports a runtime missing for an installed or
  staged game; the player still clicks and sees UAC. A manifest declaration
  alone never downloads. Saves waiting time; uses bandwidth without a click.
- **Standing setting, on by default.** Matches "automatic by default", but
  downloads up to about 100 MB without a click. Not recommended.
- **Decided 2026-12-01: per-install consent.**

#### A3. Which runtimes and vendors?

- **Microsoft only, the four families in [5.1](#51-which-runtimes) (recommended).**
  These are what Core already detects. Arm64 offers wait for R6.
- **Also .NET Framework 3.5.** It is a Windows feature turned on through
  Windows, not a download; it needs its own detection first.
- **Other vendors** (OpenAL, PhysX, XNA). Each needs detection, a host
  allowlist and a signer. Not recommended now; reconsider with R0's counts.
- **Decided 2026-12-01: Microsoft only, the four families in 5.1.**

#### A4. Hash pinning or signer pinning?

- **Hash pins everywhere.** Strongest; every Microsoft re-release of Visual
  C++ or .NET needs an application release before the install button works
  again (the link still works).
- **Signer pins everywhere.** Least maintenance; trusts any future Microsoft
  file that passes root key, product and floor checks.
- **Mixed (recommended).** Hash pins for frozen files, signer pins with product
  and version floor for Visual C++ v14 and .NET.
- **Decided 2026-12-01: mixed.** Hash pins for frozen files; signer pins with
  product and version floor for Visual C++ v14 and .NET.

#### A5. Where the vendor table lives

- **In Core code (recommended).** Same as today's allowed links. Changes ship
  with application releases; no change to catalog publication.
- **In the signed catalog** (like the tool-artifact section of #4848). Faster
  updates; adds a new kind of signed record that authorizes elevated
  execution, which is a signing-policy change outside #9504.
- **Decided 2026-12-01: in Core code.**

#### B1. Publish a Portcove setup-manifest format?

- **Yes: `portcove-setup.json` version 1, and add family extractors for
  existing upstream files only where measured adoption justifies one
  (recommended).** Cost: a public format to keep stable; benefit grows only as
  upstreams adopt it (0 today).
- **No format; only family extractors for upstreams' own files.** Cost: one
  reviewed extractor per format. Six candidates are visible today.
- **Format only, no extractors.** Leaves existing upstream files unused.
- **Decided 2026-12-01: yes.** `portcove-setup.json` version 1, plus family
  extractors only where measured adoption justifies one.

#### B2. May a manifest supply facts the catalog lacks?

- **Pipeline only.** The manifest feeds facts and the signed catalog; clients
  use only what the signed catalog carries. Safest; a new release's manifest
  helps only after the next catalog publication.
- **Pipeline, plus a narrow client read (recommended).** The client also reads
  the manifest from the verified staged package, but only to add data
  preservation, mark declared runtimes and describe inputs. It never changes
  the program: a program claim is used at the client only when it equals the
  signed catalog's selection. A new program reaches players only through the
  signed catalog, under B5's rule for the pipeline.
- **Client only.** Not recommended: facts would not be reproduced or reviewed.
- **Decided 2026-12-01: pipeline, plus the narrow client read.**

#### B3. May a manifest's input hashes admit a player's original?

- **No; nominations for review only (recommended).** A person turns them into
  an enforced source contract with the manifest as evidence.
- **Yes, for definitions with no enforced contract.** Faster for the 11
  definitions without hash data, but an upstream alone would decide which
  files Portcove accepts as originals.
- **Yes, everywhere.** Not recommended.
- **Decided 2026-12-01: no; nominations for review only.**

#### B4. May a manifest name a step that runs code?

- **No (recommended for version 1).** Preparation stays catalog-reviewed.
- **Yes, only where the catalog's reviewed integration opts in.** The manifest
  names a package program and literal arguments; Core runs it unelevated under
  the child-process boundary. That boundary supervises the process tree but
  does not confine where it writes. Confining writes would need a new
  mechanism (for example a restricted token or an AppContainer) with its own
  design. Cost: a reviewed opt-in per integration, that new mechanism, and a
  new way for release content to choose what runs.
- **Yes, for every generated route.** Not recommended: release content alone
  would decide what Portcove runs.
- **Decided 2026-12-01: no for version 1.** M5 is not scheduled.

#### B5. May a manifest choose the program without a person?

When a package holds several possible game programs, Portcove today offers it
only after a person writes a reviewed enrollment, because one of them may be a
launcher or a second game. A manifest could name one, and catalog generation
could adopt that choice with no person involved.

- **Require a reviewed enrollment (recommended).** The manifest's choice goes
  to the review queue as a nomination, grouped with its package. A person
  confirms it once per identity; later releases that keep the same program
  need nothing new. Cost: a person's time per affected identity; the benefit
  of manifests for these identities arrives only after review.
- **Adopt it automatically.** Generation adopts a manifest's choice when it is
  inside the detected candidate set and no other selection exists. Cost: the
  upstream alone decides which of its programs Portcove registers or offers,
  including after a change in a later release. A wrong or hostile choice can
  only pick a program the package already contains and Core already found as a
  player, but that can be a launcher or another title.
- **Adopt it automatically only for registration-only routes.** The player
  keeps choosing to run what they registered, and nothing is managed. Cost: the
  same upstream choice, limited to routes where the player already owns the
  setup; managed routes still need review.
- **Decided 2026-11-29: require a reviewed enrollment.**

## 12. Mergeable slices

"Owner review" marks slices that change what Portcove downloads, verifies,
executes or trusts. Those are shown to the owner in plain language before
merge. Every slice runs the required hosted baseline and records native
observations separately from fixtures. Each slice gets its own issue under
#9504. The "Owning boundary" column names the subsystem that owns the change
and, where it is not this design's lead, who should own the issue.

| Slice | Content                                                                                                                                                                                                                                                                                                                            | Owning boundary                                                                                                                | Decisions                                    | Owner review                | Acceptance evidence                                                                                                                                                                                                                                                                                                                                                        |
| ----- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------- | --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R0    | Core inspection reports `runtime_requirements` per Windows player. Local re-inspection of the 40 package-shape digests and a dated count record. No facts-table change.                                                                                                                                                            | Core `windows_runtime` (`assess_program_with`) and `catalog inspect-listing-artifact`; CLI JSON contract                       | None                                         | No                          | Synthetic PE fixtures per family through `inspect-listing-artifact`; partial inspection stays partial; the dated count record.                                                                                                                                                                                                                                             |
| R1    | Install and update review show the runtime report for the staged package before activation. Link only.                                                                                                                                                                                                                             | Core install transaction (install plan); Desktop and CLI presentation                                                          | None                                         | No                          | Core plan tests with synthetic packages; CLI and Desktop parity; content design review. Coordinate with open desktop PRs #9521 and #9523, which change adjacent setup and notice views.                                                                                                                                                                                    |
| R6    | Arm64 host facts: system folders and .NET roots for Arm64, x64 emulation and x86 on Windows on Arm.                                                                                                                                                                                                                                | Core `windows_runtime` host-facts seam (`SystemRuntimeHost`)                                                                   | None                                         | No                          | Fake-host tests; a native Windows on Arm observation recorded separately.                                                                                                                                                                                                                                                                                                  |
| R2    | Authenticode module (new `windows-sys` features, `unsafe` Win32), compiled vendor table, download over the allowlist, hash and signer verification, per-run folder with exact-set check and held handles, receipts with their library migration. Under A1 (option 2, decided): reveal the verified file; Portcove never starts it. | New Core vendor-runtime module (Windows-only Authenticode, vendor scope, cache); library schema and migration; critical review | Decided: A1 option 2, A2, A3, A4, A5         | Yes                         | Tests: off-allowlist redirect refused; wrong digest; wrong product; below floor; root key mismatch with matching name; expired-but-timestamped hash-pinned file accepted offline; signer-pinned revocation unknown refused; extra folder entry refused. Native observation of current Microsoft files, re-release rate, and whether a directory handle blocks added files. |
| R3    | Consent, `runas` start, exit mapping, automatic Recheck, failure suppression, CLI and Desktop **Install**. Uses R2's receipts table.                                                                                                                                                                                               | Core lifecycle operation `install_windows_runtime`; Desktop and CLI presentation                                               | Not approved: A1 chose option 2; unscheduled | Yes                         | Fake-host tests for every exit code; native Windows observation of a real Visual C++ v14 install with UAC accept and decline.                                                                                                                                                                                                                                              |
| R4    | DirectX June 2010 package: under A1 (option 2, decided), download, verify and reveal it for the player to run. The two-step started install with an exact, pinned extracted set applies only if R3 is approved.                                                                                                                    | Core vendor-runtime module (DirectX row and extracted-set pins)                                                                | Decided: A1 option 2, A3                     | Yes                         | Pinned extracted-file list (only with R3); extra or tampered extracted file refused; observation of step 1's elevation request (only with R3); native observation.                                                                                                                                                                                                         |
| R5    | .NET runtime download with signer pin and `releases.json` consistency check; under A1 (option 2, decided), the verified file is revealed, not started.                                                                                                                                                                             | Core vendor-runtime module (.NET rows, `releases.json` reader)                                                                 | Decided: A1 option 2, A3, A4                 | Yes                         | `releases.json` fixtures with mismatched hash; channel selection from `.runtimeconfig.json`; native observation.                                                                                                                                                                                                                                                           |
| M0    | Core inspection reports manifest-like member names, sizes and SHA-256 (nomination only). Local re-inspection of the 40 shape digests and a dated count record. No facts-table change.                                                                                                                                              | Core `catalog inspect-listing-artifact`; CLI JSON contract                                                                     | None                                         | No                          | Fixtures for each listed name, case variants and excluded `mods/` paths; the dated count record including sizes.                                                                                                                                                                                                                                                           |
| M1    | `portcove-setup.json` version 1 parser, generated JSON Schema, inspection `release_metadata`, `ReleaseMetadata` claims, the member-level contradiction rule and `contradictory-player`. Docs in `CATALOG.md` and `INTEGRATION-AUTHOR.md`.                                                                                          | Core `route_facts` (`assign_role`, `RouteHold`) and a new Core manifest parser                                                 | Decided: B1                                  | Yes (trust)                 | Parser tests for every rule in 6.3; withheld unclassified member; two authorizing sources naming different members hold; overlap, external-base and case-variant refusals; size bound with typed outcome.                                                                                                                                                                  |
| M2    | Facts table fields and generation use of program claims (under B5) and declared inputs.                                                                                                                                                                                                                                            | `scripts/listing-package-facts.mts` and `scripts/catalog-generated-registration.mts`; issue owned by the facts-job lead        | Decided: B1, B2, B5                          | Yes (trust)                 | Generation tests: `ambiguous-player` kept until a reviewed enrollment (B5); `contradictory-player` blocked; CI reproduction of `release_metadata`.                                                                                                                                                                                                                         |
| M3    | Client reads the manifest from the staged package for managed install and update, under 6.6's narrow client rule.                                                                                                                                                                                                                  | Core install transaction (staged-package read, persistent paths)                                                               | Decided: B2                                  | Yes                         | Tests that a manifest cannot change the program, remove protection, overlap package files, claim a whole known folder, or change checksums; update with a changed manifest.                                                                                                                                                                                                |
| M4    | Review queue for declared input hashes, grouped by original game.                                                                                                                                                                                                                                                                  | Catalog source-contract review tooling (`catalog-shared` contracts)                                                            | Decided: B3                                  | No (B3 allows no admission) | Queue tests; no enforced contract created automatically.                                                                                                                                                                                                                                                                                                                   |
| M5    | Manifest prepare step, only if B4 chooses an option other than "no". Not scheduled: B4 decided no for version 1.                                                                                                                                                                                                                   | Core child-process boundary plus a new write-confinement design; its own issue                                                 | Not scheduled: B4 decided no                 | Yes                         | Specified by its own issue.                                                                                                                                                                                                                                                                                                                                                |

**Can start now:** no slice waits for an owner decision. R0, R1, R6 and M0
read and report only, and R0 and M0 also produce the counts this design
reports as UNKNOWN. R2 and M1 can start now as well. R4 and R5 extend R2's
vendor-runtime module, and M2 to M4 use M1's parser, so they follow those
slices. R3 is not approved and M5 is not scheduled.

**Documentation per slice:** R1–R6 update `docs/ARCHITECTURE.md` (the
`windows_runtime` paragraph), `docs/CLI.md` and `docs/CONTENT-DESIGN.md` where
wording changes, and add restriction-register rows. M1–M4 update
`docs/CATALOG.md` (artifact roles and fact sources; facts worker) and
`docs/INTEGRATION-AUTHOR.md`.

## 13. What passes to #965

#965 owns the player-copy index, hash reuse and remembered setup intent. This
design gives it inputs and counts. It creates no new owner.

- **Readiness inputs.** #965 names a generic waiting-on-prerequisite state. A
  Microsoft runtime is advisory and never blocks launch, and runtime presence
  is never stored ([5.7](#57-what-is-recorded-durably-and-where)). So this
  design emits no "prerequisite satisfied" event. #965's reconciliation may
  read the live report on its own triggers (startup, manual refresh); whether
  to present a runtime as a prerequisite at all is #965's decision.
- **Manifest-described inputs.** A manifest's declared inputs (label, size,
  SHA-256, name hint) describe candidates for #965's matching. They never admit
  a file; the enforced contract does.
- **Counts:** 212 of 452 definitions have a structured requirement for a
  player-supplied original; 201 of those have accepted-hash data (92 with
  SHA-256); 11 do not. For the other 240 definitions and the 2,333
  listing-only identities the requirement is UNKNOWN, with prose indicators
  in [3.3](#33-item-4-context-for-965). 1,496 listing-only identities name an
  accepted edition, none with a hash.
- **Remaining gap for #965 to record** (not owned here): 240 definitions and
  all listing-only identities have no structured "requires an original" field,
  and listing editions carry no hashes, so a player's copy cannot be matched
  to them until a contract or a manifest nomination is reviewed. The lead
  posts the note on #965.

## 14. Alternatives considered

| Alternative                                                                       | Why not                                                                                                                                       |
| --------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| A Portcove elevated helper or service                                             | A second privileged component with its own signing, update and attack surface. It would also be the only way to get an admin-only run folder. |
| winget or another package manager                                                 | Excluded by #9504. Adds a third party's source and trust.                                                                                     |
| Bundling runtimes in Portcove's installer                                         | Excluded by #9504. Ships large, quickly outdated binaries.                                                                                    |
| App-local runtimes beside the game, or a Portcove-private .NET with `DOTNET_ROOT` | Makes Portcove the owner of a runtime inside or for a game, with security-update duties. Changes game folders.                                |
| DirectX web installer `dxwebsetup.exe`                                            | Downloads further files Portcove cannot verify. The offline June 2010 package is hash-pinnable.                                               |
| Pinning roots or intermediates by name                                            | A name is not an identity. The intermediate also rotated (PCA 2011 → 2024).                                                                   |
| Manifest as a separate release asset                                              | Not covered by the package pin; a separate fetch of unpinned bytes.                                                                           |
| Manifest overrides the catalog on conflict, or wins by rank                       | Lets release content silently undo a reviewed decision. Today's rank rule would do exactly that for players; 6.6 replaces it with a hold.     |
| Reading upstreams' existing files as `ReleaseMetadata`                            | Each has its own meaning. A reviewed family extractor at its own rank is honest about who wrote the file for what.                            |

## 15. Open UNKNOWNs

- Per-family runtime requirement counts for definitions and listings beyond
  the 40 package shapes ([measured by R0](../qualification/windows-runtime-requirements-package-shapes-2026-12-01.md)).
- How often Microsoft re-releases Visual C++ v14 (R2), which sets hash-pin cost.
- Legacy Visual C++ 2010–2013 hosts, URLs, files, argument syntax and exit
  codes (R2).
- Exact argument syntax and exit codes for each pinned installer on a native
  host (R2, R3, R5). Needed only if R3 is approved later: under the A1
  decision, Portcove starts no installer.
- Whether DirectX step 1 requests elevation, the extracted file list and the
  signatures inside it (R4, needed only for a started install); whether
  Microsoft will ever replace the June 2010
  package.
- Whether a directory handle can stop files being added to the run folder, and
  whether Microsoft's bundles copy themselves to a protected location before
  loading DLLs (R2).
- The root key digests to pin (R2).
- Size bounds for signer-pinned rows (R2) and for the manifest document (M1;
  M0 [measured the sizes](../qualification/setup-manifest-like-members-package-shapes-2026-12-01.md) of the 15 manifest-like files in the 40 package
  shapes: 313 B to 73,524 B).
- Upstream adoption of `portcove-setup.json` beyond the 40 package shapes
  (none of those ships one, [measured by M0](../qualification/setup-manifest-like-members-package-shapes-2026-12-01.md); then over time).
- Contents of the manifest-like files observed in package shapes (M0
  [recorded names, sizes and SHA-256 only](../qualification/setup-manifest-like-members-package-shapes-2026-12-01.md); a family-extractor review if
  worthwhile).
- How often a player's account cannot approve UAC (for example a standard
  account without administrator credentials); the outcome is
  `elevation-declined` either way. Relevant only if R3 is approved later.

## Appendix: measurement method

1. **Source.** `git rev-parse origin/main` = `c9b9c63ae512bf703147440bdcaae49f8d6fbf8c`.
   All files read from that tree with Python's standard JSON reader.
2. **Definitions and listings.** `catalog.json` `ports` (452) and
   `listings.json` `listings` (2,785). Listing-only = listing id not a
   definition id (2,333). Windows definitions: `"windows-x86-64"` in
   `platforms` (448).
3. **Runtime prose indicators.** The JSON serialization of each record,
   case-insensitive: Visual C++ `visual\s*c\+\+|vc_?redist|msvc(p|r)1\d\d|vcruntime`;
   DirectX `directx|d3dx9|xinput1_|dxsetup`; .NET
   `\.net (framework|runtime|desktop|\d)|dotnet|\.net\s+\d|windowsdesktop`.
   The 17 .NET listing matches were read by hand: three name .NET Framework
   4.8, and several name an SDK used only to build.
4. **Import facts.** Searched `docs/qualification/*.json` for
   `vcruntime140`, `msvcp140` and `d3dx9_`. All hits are DLL files listed in a
   package with "bounded header only; no execution, complete imports" scopes.
   No committed file records imports.
5. **Package shapes.** `package-shapes.generated.json` format 1, shape version
   2: 40 entries, 25 ports, 28 Windows entries. M0's name rule, applied to
   `shape.config_files` outside `mods/`, case-insensitive:
   `(^|/)([^/]*manifest[^/]*\.(json|toml)|build-info\.json|release-profile\.json|[^/]*\.execution\.json|game\.toml)$`
   (6 ports). Mod manifests: `manifest.toml` under `mods/`.
6. **Facts table.** `listing-package-facts.generated.json` format 18 has
   `entries: []`. `generated-registration.generated.json` blocked counts were
   read directly.
7. **Originals.** `catalog.json` `source_catalog`: 314 contracts (212 `game`,
   102 `bios`; 308 `enforced`, 6 `informational`), 210 identities. "Accepted
   hash" = an `enforced` game contract whose profile identity has a non-empty
   `sha256`, `sha1` or `crc32` anywhere under `variants`. SHA-256 only: a
   non-empty `sha256` anywhere under `variants`.
8. **Own-original prose indicators.** Case-insensitive, over the JSON
   serialization of the listing record (for a definition: the definition
   record and its listing record together).
   Broad: `your own (copy|original|game|legally|purchased|retail|files|data|rom|disc|iso)|own (legally|legal) |original (game )?(files|data|disc|rom|iso|assets)|bring your own|game files from|retail (copy|disc|files|data)|requires? (the|a|an) (original|retail|legal)`.
   Strict: `your own (copy|original)|bring your own|original game (files|data)|retail (copy|disc)`.
   Results: 240 definitions without a game contract, broad 161, strict 112;
   2,333 listing-only, broad 1,008, strict 509.
9. **Listing editions.** `original_game.source_editions` non-empty, and
   evidence URLs whose last segment matches
   `hash|sha1|sha256|md5|checksum|\.dat$|verify`.
10. **Vendor observations, 2026-11-29.** `curl -I -L` on the v14 x64 permalink
    and the DirectX URL; one download each of `VC_redist.x64.exe` and
    `directx_Jun2010_redist.exe` into a scratch folder, `sha256sum`, and
    `openssl pkcs7 -print_certs` over the PE certificate table. Neither file
    was executed; both were deleted afterwards. `releases-index.json` and the
    10.0 `releases.json` were read for their `hash` fields. Not fetched: the
    x86 and Arm64 v14 files, legacy Visual C++ files, and any .NET installer.
11. **Code facts.** `route_facts.rs:116,138–147,153,270,292`;
    `windows_runtime.rs:1064`; `adapter.rs:2545`;
    `definition_acquisition.rs:148,256`; `Cargo.toml:78–93`; `package_shape.rs:149`.
