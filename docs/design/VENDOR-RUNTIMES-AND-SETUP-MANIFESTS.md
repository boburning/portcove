# Vendor-hosted runtime installation and release-shipped setup manifests (design, November 29, 2026)

> **Status: PROPOSED design, revision 1.** Nothing here is implemented or
> activated. The [architecture](../ARCHITECTURE.md), the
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
  `crates/portcove-core/catalog/`.
- **Measurements:** committed data at `c9b9c63ae`, plus three vendor-host
  observations made on 2026-11-29 for this design. The method is in the
  [appendix](#appendix-measurement-method). Unknown coverage is reported as
  UNKNOWN.
- **Decision revisited:** [#6374](https://github.com/boburning/portcove/issues/6374)
  excluded "background transfer, automatic process execution, package manager,
  helper installation". The architecture says "Running Microsoft installers is
  outside this boundary" ([architecture](../ARCHITECTURE.md#public-launch-observation)).
  Mechanism A asks the owner to revisit two parts of that boundary, and only
  those two ([decision A1](#a1-may-portcove-download-and-start-a-microsoft-runtime-installer)).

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
Microsoft hosts and check it before anything runs. The check depends on the
runtime. Frozen installers must match a pinned SHA-256. Installers that
Microsoft re-releases must carry a Microsoft signature, the expected product
identity and at least a minimum version. After the player chooses **Install**
and Windows asks for administrator approval (UAC), Core starts the installer
with fixed arguments. Core then rechecks the host. The installer is Microsoft's
code running with administrator rights, so this is an owner decision
([A1](#a1-may-portcove-download-and-start-a-microsoft-runtime-installer)).
Detection, the existing link and Recheck stay unchanged as the fallback.

**Mechanism B.** An upstream developer may place one small JSON file,
`portcove-setup.json`, inside a release package. Portcove reads it only from
package bytes it has already verified against a pinned SHA-256. It never
fetches the file separately. The file may describe the program to start, the
player's original files the game needs, where saves and settings live, and
the Microsoft runtimes the game needs. It can narrow or describe. It can never
change identity, checksums, tier, rights holds or trust decisions, and it never
runs code. When it disagrees with another authorizing fact, Portcove holds the
route instead of choosing. When it is absent, invalid or from a newer schema,
Portcove uses the catalog exactly as today. A developer "prepare" step that
runs code is a separate owner decision
([B4](#b4-may-a-manifest-name-a-step-that-runs-code)).

**Counts at `c9b9c63ae`.** No committed fact records which Microsoft runtimes
any package imports, so per-runtime counts for A are UNKNOWN. Slice R0
measures them. Release text names a Visual C++, DirectX or .NET runtime for
30 of 452 definitions and 66 of 2,785 listings; prose is an indicator, not a
fact. No release Portcove has observed ships a document in the proposed
format; the format does not exist yet. Four of 25 ports with reviewed package
shapes ship a manifest-like file that a family extractor could read. For
#965: 212 of 452 definitions require a player-supplied original, and 201 of
them have accepted-hash data. For the 2,333 listing-only identities, the
requirement is not structured data and stays UNKNOWN; 1,496 of them name an
accepted original edition.

## 1. Owner goal and invariants

The owner goal is to offer as many ports as possible with as little setup
friction as possible. Work is automatic by default. Exceptions appear in
grouped queues with a reason. Mechanisms are preferred over per-game work.

| Invariant                                           | How this design keeps it                                                                                                                                                                                                                                                                                                                                                                                           |
| --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Core owns durable library and installation behavior | Core owns detection, the vendor table, download, verification, execution, exit mapping, Recheck and the install receipt (A). Core owns the manifest parser and its use at install time (B). CLI and Desktop present Core's offer and pass the player's choice back.                                                                                                                                                |
| CLI and Tauri stay thin                             | Neither adapter downloads, verifies, starts an installer or reads a manifest. Desktop never shells out to the CLI. The UAC prompt comes from Windows when Core starts the installer; the adapter only passes the window handle Core asks for.                                                                                                                                                                      |
| No second durable authority                         | Runtime presence stays a live host read, never stored. The new receipt table records what Core ran, not whether a runtime is present. A manifest's facts enter the existing `FactSource` precedence and the signed catalog; there is no separate manifest store.                                                                                                                                                   |
| Identity and checksum checks never weakened         | A: every vendor file is checked against a pinned SHA-256 or a pinned signer, product and floor before it runs. B: the manifest is only read from package bytes that already matched the catalog's or facts table's SHA-256. A manifest cannot name, change or excuse a package checksum. Its input hashes never admit an original by themselves ([B3](#b3-may-a-manifests-input-hashes-admit-a-players-original)). |
| Executable trust preserved                          | A: Portcove runs only the Microsoft installer it verified, from a private folder it holds open against writes, with fixed arguments. Nothing from an upstream release chooses the URL, file or arguments. B: a manifest never adds an executable step; its program entry is checked like any other authorizing fact and cannot select a tool, installer or builder.                                                |
| Player data never moved or modified                 | A changes only host-wide Microsoft runtimes, never a game folder, save or original. B: manifest data locations can only add protection. They can never remove a path from protection, assign a role that allows deletion or point outside allowed roots.                                                                                                                                                           |
| No AI service in the release or delivery pipeline   | Detection is a PE import read. Verification is SHA-256 and Authenticode. Manifest handling is a deterministic, versioned JSON parser in Core. The facts worker and catalog generation stay pure over committed inputs.                                                                                                                                                                                             |
| No arbitrary limits                                 | Every bound is classified in [section 9](#9-limits-and-their-classes). This design adds no class 4 limit.                                                                                                                                                                                                                                                                                                          |
| Heuristics nominate or withhold only                | PE import names nominate an offer. The host check decides presence. A recheck after the installer exits decides success. Manifest-like file names (slice M0) only nominate a family extractor review. No heuristic supplies a URL, a hash, a program, a data location or an input identity.                                                                                                                        |
| One runtime-replacement owner per installation      | Mechanism A installs host-wide vendor components. They are not the game's runtime, and Windows servicing owns their updates and removal. The game's runtime-replacement owner is unchanged ([5.9](#59-why-this-is-not-a-second-runtime-replacement-owner)).                                                                                                                                                        |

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
presence; other hosts report `unknown`. Launch-session views attach the report
to `dll_not_found` and `dll_init_failed` explanations. #6345 added Recheck for
the same installation. #6374 links the exact Microsoft permalink for the
program's architecture. `is_official_download_page` allows exactly these
destinations.

The **gap**: Core never fetches or runs the installer, and no contract defines
host pinning, publisher checks, elevation, consent or detection before
installation.

### 2.2 Three different things called a "manifest" (item 6)

Three existing names are easy to confuse. Only the third is the subject of
mechanism B.

1. **`direct-manifest` release source** (`ReleaseSource::DirectManifest`,
   `native.direct-manifest-v1`). The catalog itself pins a download URL, size
   and SHA-256 for a package. It is a catalog-authored acquisition route. The
   upstream writes nothing in it.
2. **`bind_upstream_setup_manifest`** (`adapter.rs`). After a supported upstream
   setup finishes, Core writes the SHA-256 of Portcove's own installation
   manifest (`.portcove-manifest.json`) into Portcove's own metadata file
   `.portcove-upstream-setup.json`. That file ties the completed setup output to
   the verified source and installation. It is Portcove's integrity record.
   The upstream writes nothing in it.
3. **`FactSource::ReleaseMetadata`** (`route_facts.rs`). A reserved,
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
`filename-suggestion`. `assign_role` takes the highest-precedence definite
claim. Two authorizing claims that disagree on role make the role unknown and
`contradictory`, which becomes the `contradictory-role` hold. Disagreement on
host makes the host unknown. So "highest precedence" already means "fills an
unknown and wins over non-authorizing hints". It never means "overrides a
reviewed disagreement".

The [facts worker](../CATALOG.md#facts-worker) downloads digest-bound archives,
runs `portcove --json catalog inspect-listing-artifact` and records
`exact-release-structured` facts. At `c9b9c63ae` its committed table
(`listing-package-facts.generated.json`, format 18) has no entries. Generated
registration therefore blocks 2,246 identities as `no-observation`
(`generated-registration.generated.json`).

## 3. Measured counts

All counts are at `c9b9c63ae`. "Definition" means one of the 452 records in
`catalog.json`. "Listing" means one of the 2,785 records in `listings.json`.
Every definition id is also a listing id; 2,333 listings are listing-only.
Windows definitions: 448. Listings naming `windows-x86-64`: 1,262; 1,398
listings name no platform. The method is in the [appendix](#appendix-measurement-method).

### 3.1 Item 5: listings that need a Microsoft runtime

| Question                                                     | Count                                           | Source and coverage                                                                                                                                                                                                  |
| ------------------------------------------------------------ | ----------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Definitions whose Windows player imports each runtime family | **UNKNOWN**                                     | No committed fact records PE imports. Package shapes record program names only. Qualification records list DLL files shipped in packages and say "no … complete imports" (for example `prepared-player-cohort-r42`). |
| Listing-only identities whose player imports each family     | **UNKNOWN**                                     | The facts table is empty.                                                                                                                                                                                            |
| Definitions whose text names a family (prose indicator)      | 30 of 452: Visual C++ 25, DirectX 4, .NET 1     | Case-insensitive patterns over the whole record. Prose is not a fact: it can name a build dependency or a runtime the package already ships.                                                                         |
| Listings whose text names a family (prose indicator)         | 66 of 2,785: Visual C++ 37, DirectX 14, .NET 17 | Same patterns. Of these, 36 are listing-only (Visual C++ 12, DirectX 10, .NET 16).                                                                                                                                   |
| Of the .NET prose mentions, those naming .NET Framework 4.8  | 3                                               | Out of scope for A: .NET Framework 4.8 is a Windows component, and `windows_runtime.rs` does not assess it.                                                                                                          |
| Reviewed package shapes with a Windows program               | 28 shape entries                                | `package-shapes.generated.json`, 40 entries for 25 ports. These are the packages slice R0 can measure first from committed digests.                                                                                  |

**Measurement defined (slice R0).** Core's listing-artifact inspection gains a
read-only `runtime_requirements` result per platform-true Windows player. It
runs the same `assess_program_with` over the extracted, verified package, with
the package root as the installation root. On a non-Windows host every
presence is `unknown`, but the requirement list is still produced; this was
read from `windows_runtime.rs`, where presence and listing are separate. The
facts worker records the result. Counts then come from the facts table and
from re-inspecting the 40 package-shape digests. A `partial` inspection is
reported as partial, never as "no requirement".

### 3.2 Item 6: releases that already ship a manifest-like file

| Question                                                                               | Count                      | Source and coverage                                                                                                                                                                                                                               |
| -------------------------------------------------------------------------------------- | -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Observed releases that ship `portcove-setup.json` (the proposed format)                | 0                          | The format does not exist yet. This is a definitional zero, not a measurement of upstream willingness.                                                                                                                                            |
| Ports with a reviewed package shape that ship a setup-like file in `config_files`      | 4 of 25                    | `ape-escape-recompiled` (`game.toml`, `release_manifest.json`, `apeescaperecomp.execution.json`); `sonic-the-hedgehog-recomp` and `sonic-the-hedgehog-2-recomp` (`build-info.json`); `super-metroid-recomp` (`release-profile.json`). Names only. |
| How many of those files map to mechanism B facts                                       | **UNKNOWN**                | File contents are not committed. Each is an upstream-specific format, so it belongs to a reviewed `family-extractor`, not to `release-metadata` ([6.1](#61-what-counts-as-a-release-shipped-setup-manifest)).                                     |
| Ports whose packages ship bundled mod manifests (`mods/**/manifest.toml`)              | 5 of 25 (14 shape entries) | Mod metadata, not setup data. Excluded.                                                                                                                                                                                                           |
| Listing-only identities                                                                | **UNKNOWN** for all 2,333  | The facts table is empty, so no package member list exists.                                                                                                                                                                                       |
| Listings whose accepted-edition evidence cites an upstream hash list in the repository | 12 (4 are definitions)     | `supportedHashes.json`, `DISC_HASHES.md`, `ROM_CHECKSUMS.md`, `sm64.us.sha1` in `source_editions[].evidence_urls`. Evidence that upstreams publish input hashes, but in repositories, not inside releases.                                        |

**Measurement defined (slice M0).** The inspection reports each package member
whose base name is `portcove-setup.json` or a listed manifest-like name
(`*manifest*.json`, `*manifest*.toml`, `build-info.json`,
`release-profile.json`, `*.execution.json`, `game.toml`), with its path, size
and SHA-256, excluding paths under `mods/`. Names only nominate; nothing is
decided from them. The facts worker records the list. The measured count is
then "identities whose offered archive contains at least one such member",
split by name, with unobserved identities UNKNOWN.

### 3.3 Item 4: context for #965

| Question                                                                   | Count               | Method                                                                                                                                                                                                                                                                                           |
| -------------------------------------------------------------------------- | ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Definitions that require a player-supplied original game                   | 212 of 452          | A `source_catalog.contracts` entry with `role: game` for the definition. 206 of them also name a `source_profile`; the other 6 are known only through their contract.                                                                                                                            |
| … of which also require a player-supplied BIOS                             | 102                 | `role: bios` contracts. No definition requires only a BIOS.                                                                                                                                                                                                                                      |
| … with accepted-hash data today                                            | 201 of 212          | An `enforced` game contract whose profile identity carries a SHA-256, SHA-1 or CRC32 at any representation, member or disc level. 92 of these carry a SHA-256 specifically; the rest carry SHA-1 and CRC32 only.                                                                                 |
| … without accepted-hash data                                               | 11                  | `2ship2harkinian`, `dusklight`, `open-nectar-pikmin`, `opengoal-jak1`, `-jak2`, `-jak3`, `re-blue`, `severed-chains`, `shipwright`, `starship`, `zelda64-recomp`. Six have an `informational` contract with an evidence gap; five have an `enforced` optical-disc profile with no recorded hash. |
| Listing-only identities that require an original                           | **UNKNOWN** (2,333) | No structured field states the requirement. `original_game` names the original for 2,283, but a reimplementation with its own assets also names it.                                                                                                                                              |
| … that name at least one accepted original edition                         | 1,496               | `original_game.source_editions` non-empty. Editions carry title, system and evidence URLs; none carries a hash.                                                                                                                                                                                  |
| … whose text says the player supplies their own original (prose indicator) | 1,008               | Case-insensitive phrase patterns (appendix). An indicator only.                                                                                                                                                                                                                                  |

## 4. Ownership

| Piece                                                                      | Owner                                                                                            | Notes                                                                                                                                     |
| -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------- |
| Runtime detection and the report                                           | Core `windows_runtime` (existing)                                                                | Unchanged meaning. Gains a run over staged package bytes before activation (R1) and in listing inspection (R0).                           |
| Vendor runtime table (hosts, identities, pin modes, arguments, exit codes) | Core, compiled in (recommended, [A5](#a5-where-the-vendor-table-lives))                          | Same place as today's `is_official_download_page` allowlist. A signed catalog section is the alternative.                                 |
| Download, verification, private cache                                      | Core                                                                                             | Reuses Core's HTTP client, proxy and credential rules. No GitHub credential is ever sent to a vendor host.                                |
| Consent record, execution, exit mapping, Recheck, receipt                  | Core                                                                                             | One Core operation, `install_windows_runtime`, under a host-wide lock.                                                                    |
| Elevation prompt                                                           | Windows (UAC)                                                                                    | Core starts the verified file with the `runas` verb. Portcove itself never runs elevated and installs no service.                         |
| Install button, progress and result                                        | Desktop and CLI present Core's offer and result                                                  | React holds only the ephemeral selection.                                                                                                 |
| Host-wide runtime after installation                                       | Microsoft and Windows servicing                                                                  | Portcove never updates, repairs or removes it.                                                                                            |
| Manifest format and its published schema                                   | Core (parser, schema constant), documented in `docs/CATALOG.md` and `docs/INTEGRATION-AUTHOR.md` | One versioned schema. The JSON Schema is generated from Core's types, like the CLI schemas.                                               |
| Manifest facts in the pipeline                                             | Facts worker and its table, reproduced by CI; catalog generation                                 | Owned by the facts lead today. This design only specifies the fields it would need ([6.9](#69-generated-registration-and-the-facts-job)). |
| Manifest facts at installation                                             | Core, from the verified staged package                                                           | Only for the facts and the direction listed in [6.4](#64-what-a-manifest-may-and-may-never-supply).                                       |
| Player-copy index and readiness                                            | #965                                                                                             | Consumes manifest-described inputs as candidate descriptions only ([13](#13-what-passes-to-965)).                                         |

## 5. Mechanism A: vendor-hosted runtime installation

### 5.1 Which runtimes

In scope, matching the families `windows_runtime.rs` already reports:

| Family                               | Architectures   | Vendor artifact                                                                                        | Re-released?                                   |
| ------------------------------------ | --------------- | ------------------------------------------------------------------------------------------------------ | ---------------------------------------------- |
| Visual C++ 2015 and later (v14)      | x86, x64, Arm64 | `VC_redist.{arch}.exe` behind `aka.ms/vc14/vc_redist.{arch}.exe`                                       | Yes. Observed `Last-Modified` 2026-11-06.      |
| Visual C++ 2013, 2012, 2010          | x86, x64        | The final redistributables Microsoft still lists on the Learn page                                     | No; they are out of support and frozen.        |
| DirectX End-User Runtime (June 2010) | not applicable  | `directx_Jun2010_redist.exe` (offline package), not the web installer                                  | No; observed signing certificate expired 2021. |
| .NET (5 and later) shared frameworks | x86, x64, Arm64 | The Windows Desktop Runtime or .NET Runtime installer named by Microsoft's per-channel `releases.json` | Yes, per patch release.                        |

Out of scope:

- .NET Framework 3.5 and 4.x. They are Windows components, and
  `windows_runtime.rs` does not assess them.
- The DirectX web installer `dxwebsetup.exe`. It downloads further files
  that Portcove cannot verify ([14](#14-alternatives-considered)).
- Any other vendor (OpenAL, PhysX, XNA, Vulkan runtimes, codecs). Each would be
  a new owner decision under [A3](#a3-which-runtimes-and-vendors).
- Debug runtimes, the .NET SDK and the ASP.NET Core runtime.

### 5.2 Vendor hosts and how a download is authenticated

**Hosts.** Core follows redirects only within an allowlist. Every hop is HTTPS.
A redirect to any other host stops the download as `vendor-redirect-refused`.

| Host                                  | Role                                                 | Observed 2026-11-29                                                                                                                                  |
| ------------------------------------- | ---------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| `aka.ms`                              | Redirect only; never serves bytes                    | `aka.ms/vc14/vc_redist.x64.exe` → `aka.ms/vs/18/release/vc_redist.x64.exe` → `download.visualstudio.microsoft.com/…/VC_redist.x64.exe`               |
| `download.visualstudio.microsoft.com` | Serves Visual C++ v14 bytes                          | 18,863,624 bytes. The path holds a 64-hex segment equal to the file's SHA-256 (`9c02c9ed…a2b7c9`), which this design observed but does not rely on.  |
| `download.microsoft.com`              | Serves legacy Visual C++ and DirectX June 2010 bytes | `directx_Jun2010_redist.exe`: 100,275,120 bytes, SHA-256 `053f76dc…f89c73b`                                                                          |
| `builds.dotnet.microsoft.com`         | Serves `releases.json` and .NET installers           | `releases-index.json` names `builds.dotnet.microsoft.com/dotnet/release-metadata/{channel}/releases.json`. Each file entry carries a SHA-512 `hash`. |
| `dotnetcli.blob.core.windows.net`     | Serves `releases-index.json`                         | Returned the index (6,968 bytes).                                                                                                                    |

**Two pin modes.** Each table row uses exactly one mode.

1. **Hash pin.** The row names the exact URL, size and SHA-256. Core refuses
   any other bytes (`vendor-digest-mismatch`). The Authenticode signature is
   also checked as defense in depth, using the signature's timestamp, because
   the observed DirectX leaf certificate expired on 2021-03-03 and its
   intermediate on 2026-07-08.
2. **Signer pin.** The row names the permalink, the allowed final hosts and an
   identity the signed file must carry:
   - `WinVerifyTrust` succeeds for the file with whole-chain revocation
     checking.
   - The chain ends at a pinned Microsoft root. The observed v14 chain ends at
     "Microsoft Root Certificate Authority 2011". The leaf is
     `O=Microsoft Corporation, CN=Microsoft Corporation`, with the code-signing
     extended key usage.
   - The intermediate is **not** pinned. On 2026-11-29 the v14 file was signed
     through "Microsoft Code Signing PCA 2024", while the 2010 DirectX file uses
     "PCA 2011". Pinning an intermediate would have broken on that rotation.
   - The PE version resource, which the Authenticode hash covers, must name the
     expected product and original file name, for example `VC_redist.x64.exe`.
     This stops a redirect from serving a different Microsoft-signed program.
   - The product version must be at or above the row's floor. This stops a
     redirect from serving an older signed release with known faults.
   - For .NET, the file's SHA-512 must also equal the `hash` in the channel's
     `releases.json`, fetched from the allowlisted host over TLS. The pinned
     signer check still applies.

**Maintenance cost.** Visual C++ v14 and .NET are re-released, so a hash pin
there needs a new table entry for each vendor release. With a compiled table
([A5](#a5-where-the-vendor-table-lives)) that means an application release. Until
then the permalink serves bytes that no longer match, so nothing runs and the
offer falls back to the browser link. Core reports `vendor-release-newer` when
those bytes still pass the signer, product and floor checks, and
`vendor-digest-mismatch` otherwise ([8](#8-typed-failure-outcomes)). The v14 re-release
rate is UNKNOWN; slice R2 measures it from `Last-Modified` and the URL's digest
segment. A signer pin needs maintenance only when Microsoft changes its root,
leaf subject or product naming. Frozen artifacts (legacy Visual C++,
DirectX June 2010) cost nothing to hash-pin and are pinned by hash.

Recommendation, as decision [A4](#a4-hash-pinning-or-signer-pinning): hash pins
for frozen artifacts; signer pins with product identity and a version floor for
Visual C++ v14; signer pins plus Microsoft's published SHA-512 for .NET.

### 5.3 Detection before installation, and Recheck

Two reads exist and stay distinct:

- **Package bytes, before activation (R1).** During install or update review,
  Core runs the same assessment over the verified staged package, with the
  staged root as the installation root. The review shows "This game also needs
  Microsoft Visual C++ 2015–2022 (x64), which this PC doesn't have." The same
  report is attached to the install plan. It never blocks the install.
- **The installed program (existing).** `Library::runtime_prerequisites` reads
  the active installation on request and after a DLL launch failure.

**Recheck changes.** After an installer exits, Core runs Recheck automatically
for the triggering installation. Success means Recheck now reports the family
`present`. An exit code alone never means success. If the installer reports
success but Recheck still reports `missing`, the outcome is
`installed-still-missing` and the browser link stays available.

An offer to install requires all of: the host affirmatively reports the family
`missing` for the program's architecture; a table row exists for that family
and architecture; and no install of that family is running on the host. A
family that is `unknown` gets the existing link only. A manifest declaration
([6.4](#64-what-a-manifest-may-and-may-never-supply)) can add a family to the
report with `declared_by_release: true`. Its `presence` is still the
host's answer, and an install offer still needs the host to say
`missing`.

### 5.4 Consent and elevation

The installer changes the whole PC and needs administrator rights. Windows
shows UAC each time an unelevated program starts an installer with `runas`,
unless the player has turned UAC off. Portcove cannot and does not skip it.

- **Per-install consent (recommended default).** The notice shows
  **Install Microsoft Visual C++ (x64)**. Choosing it starts the download and
  check, then shows UAC. Windows' UAC names the verified publisher, Microsoft
  Corporation.
- **Standing consent (option, [A2](#a2-per-install-or-standing-consent)).** A
  setting **Get Microsoft runtimes automatically when a game needs them**. With
  it on, Core downloads and checks in the background as soon as a need is
  detected. The player still chooses **Install** and still sees UAC. Standing
  consent never starts an elevated process without a click.
- Core records each consent with its scope (one install, or the setting) in
  the receipt.
- Portcove never runs elevated, never asks to run elevated and installs no
  service or scheduled task. An elevated helper of Portcove's own would be a
  second privileged component with its own update and signing duties
  ([14](#14-alternatives-considered)).

**Supervision.** An unelevated process cannot attach a debugger to an elevated
child or put it in its own Job. So the existing child-process supervision
([architecture](../ARCHITECTURE.md#child-process-boundary)) does not apply to
the elevated step. Core keeps the process handle from
`ShellExecuteExW(SEE_MASK_NOCLOSEPROCESS, "runas")`, waits for it and reads its
exit code. Cancelling in Portcove stops waiting; it cannot stop the vendor
installer. The result says so.

### 5.5 What Portcove executes, and with which arguments

The table row fixes every argument. No upstream, manifest or player input
reaches the command line.

| Family                    | Started program                                                                             | Arguments                      | Elevated       |
| ------------------------- | ------------------------------------------------------------------------------------------- | ------------------------------ | -------------- |
| Visual C++ (all versions) | The verified `VC_redist.{arch}.exe` / `vcredist_{arch}.exe`                                 | `/install /passive /norestart` | Yes            |
| .NET runtime              | The verified `windowsdesktop-runtime-…-win-{arch}.exe` or `dotnet-runtime-…-win-{arch}.exe` | `/install /passive /norestart` | Yes            |
| DirectX June 2010, step 1 | The verified `directx_Jun2010_redist.exe`                                                   | `/Q /T:{private folder}`       | No, supervised |
| DirectX June 2010, step 2 | `DXSETUP.exe` in that folder, after every extracted file matched its pinned SHA-256         | `/silent`                      | Yes            |

`/passive` shows Microsoft's own progress without questions. `/quiet` is the
alternative if the owner prefers no vendor window. The legacy Visual C++ 2010
installer uses a different command syntax (`/passive /norestart`); its row
records that. Slice R2 confirms every argument and exit code on a native
Windows host and records the observation separately from fixtures.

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

**The file Windows runs is the file Core checked.** Core downloads into a
private folder under Portcove's cache. It opens the file with sharing that
denies write and delete, verifies it through that handle and keeps the handle
open until the installer exits. The elevated process reads the same file. No
other process can replace it in between. The cached file is deleted after a
`present` Recheck.

### 5.6 Failure, rollback and offline behaviour

- **Rollback.** Portcove does not roll back a vendor runtime. Microsoft's
  installers are transactional through Windows Installer, and these runtimes
  are designed to be shared and backward-compatible. A failed install leaves
  the host as Windows Installer left it. Portcove changes no game files in
  either case, so there is nothing of Portcove's to roll back.
- **Restart.** `restart-required` asks the player to restart Windows. Recheck
  runs again at the next start and on demand.
- **Offline.** With no network, the offer becomes the existing browser link
  plus "Portcove couldn't reach Microsoft's download." A verified cached file
  may be used offline. A hash-pinned file needs no network. A signer-pinned
  file is re-verified at start. If revocation cannot be checked, the outcome
  is `signature-revocation-unknown` and the browser link stays available.
- **Partial download.** Resumes with the existing temporary-failure rule. The
  check runs on the complete file only.
- **Repeated failure.** The same family, architecture and file SHA-256 failing
  twice is not offered automatically again. The notice shows the last outcome
  and the link. A different vendor file, an application update or Recheck
  reporting `present` clears it.

### 5.7 What is recorded durably, and where

Core adds one library table, `windows_runtime_installs`, in a schema migration.
It is provenance, not authority: presence is always the live host read.

| Field                                                  | Meaning                                                               |
| ------------------------------------------------------ | --------------------------------------------------------------------- |
| `id`, `started_at`, `finished_at`                      | Receipt identity and times                                            |
| `family`, `architecture`                               | The `WindowsRuntime` value and architecture                           |
| `table_row`, `pin_mode`                                | Which compiled row and mode applied                                   |
| `request_url`, `final_url`                             | The permalink and the final allowlisted URL                           |
| `size`, `sha256`                                       | The exact bytes executed                                              |
| `signer_subject`, `root_thumbprint`, `product_version` | What the signature check established                                  |
| `consent`                                              | `per-install` or `standing`, and the triggering port and installation |
| `exit_code`, `outcome`                                 | Raw code and typed outcome                                            |
| `recheck_presence`                                     | `present`, `missing` or `unknown` after exit                          |

Rows are kept. They support repeated-failure suppression and support bundles.
Growth is one row per player-approved installer run; [9](#9-limits-and-their-classes)
classifies it.

### 5.8 Linux, macOS and Proton

- **Linux and macOS native ports.** Out of scope. The families are
  Windows-only. Host libraries come from the system's package manager, which
  #9504 excludes.
- **Windows programs under Wine or Proton.** Out of scope. Runtimes there
  belong to the Wine prefix, which also holds player data. Changing a prefix
  would make Portcove an owner of that prefix. The report stays `unknown` on
  these hosts, as today.
- **Windows on Arm.** In scope for Visual C++ v14 Arm64 and .NET Arm64. An x64
  program on Arm64 needs the x64 runtime; the existing architecture result
  already selects the program's architecture, not the host's.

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

Exactly one file name: `portcove-setup.json`. It counts only in one of two
places:

- the package root; or
- the single top-level folder, when the package has exactly one, which is the
  same root normalization package shapes use.

Any other location is ignored. A second copy in an allowed location makes the
manifest `ambiguous` and both are ignored.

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

1. **Pipeline.** The facts worker's Core inspection reads it from the
   digest-verified archive ([6.9](#69-generated-registration-and-the-facts-job)).
2. **Installation.** Core reads it from the verified staged package, before
   activation, for a managed install or update. It never reads it from an
   active installation folder, which the game may have changed.

Neither path fetches anything. Both read a regular file through the existing
bounded reader. A symlink, junction, device or oversized file is ignored as
`manifest-unreadable`.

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
    { "kind": "settings", "base": "user-config", "path": "Example" }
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
- `program` and `working_directory` are package-relative paths under the
  existing relative-path grammar: no absolute path, drive, `..`, empty segment
  or alternate data stream.
- `windows_runtimes` takes only the `WindowsRuntime` values Core knows.
- `inputs[].accepted[]` gives size and SHA-256. `name` and `place` are hints:
  `place` is relative to the install root.
- `player_data[].kind` is `saves`, `settings` or `generated`. `base` is
  `install`, or one of the closed known folders of the proposed
  [external roots contract](INTEGRATION-CONTRACTS.md#c3-external-roots-and-typed-checks-nativeexternal-roots-v1)
  (`user-config`, `user-data`, `documents`).
- The document is UTF-8 JSON, read within the bound in [9](#9-limits-and-their-classes).

Core generates the JSON Schema from its types and publishes it with the
catalog documentation. The schema is the developer-facing contract.

### 6.4 What a manifest may and may never supply

**May describe or narrow:**

| Fact                            | Effect                                                                                                                                                                                                                                                                                                                                       |
| ------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Program entry per platform      | A `release-metadata` claim that the named member is the `desktop-game-runtime` for that platform. It must be a regular file in the package, its header machine must be platform-true, and no structured fact may classify it as a tool, installer, builder or server. Otherwise the claim is ignored, or it contradicts and the route holds. |
| Working directory               | Inside the package root only.                                                                                                                                                                                                                                                                                                                |
| Windows runtimes                | Adds the family to the report with `declared_by_release: true`. Presence is still the host's answer. It never adds a URL or an installer.                                                                                                                                                                                                    |
| Required inputs and hashes      | Description for the player and for #965's matching. A nomination for a reviewed source contract ([B3](#b3-may-a-manifests-input-hashes-admit-a-players-original)). Never admission by itself.                                                                                                                                                |
| Saves, settings, generated data | Adds protection: the path is preserved across update, backup and removal like a `persistent_paths` entry. It can only add. A path already protected stays protected whatever the manifest says.                                                                                                                                              |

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
- Data roles that allow deletion, or removal of protection from any path.
- Paths outside the package (for programs) or outside the allowed bases (for data).

### 6.5 Verification and the trust boundary

The manifest's authority is the upstream's, and it is bounded by what Portcove
checks independently:

1. The package bytes match a pinned SHA-256 (catalog, curated pin or facts
   pin). The manifest is inside them, so it has exactly the trust of the
   package. It has no signature of its own and needs none.
2. Every fact passes the checks in 6.4. A program claim is cross-checked with
   the package shape and the header machine. Data paths go through the existing
   path-safety rules.
3. The facts table records the manifest's path, size and SHA-256. A changed
   manifest is a changed package, which is already a pin conflict.

### 6.6 Precedence and conflicts

- **Fills unknowns.** Where no other authorizing source has a definite fact,
  the manifest's fact is used.
- **Agreement.** The manifest and another authorizing source agree: the fact
  stands, with `release-metadata` as its recorded source.
- **Disagreement with an authorizing source** (`exact-release-structured`,
  `stable-declaration` or another): today's `assign_role` rule applies. The
  role becomes unknown and `contradictory`, and the route holds as
  `contradictory-role`. The catalog's reviewed choice is never overridden
  silently, and the manifest is never overridden silently either. A person or
  a later release resolves it.
- **Data locations.** Union, never replace. Conflicts cannot arise because
  additions only add protection.
- **Input hashes.** The catalog's enforced contract always decides admission.
  A manifest hash the contract does not accept is recorded as
  `manifest-input-unreviewed` for the review queue; it changes nothing at the
  client.
- **Partial manifest.** Each fact is independent. A manifest naming only a
  Windows program supplies only that. Missing facts fall back to the catalog.
- **Absent, invalid, unsupported or ambiguous manifest.** The catalog applies
  exactly as today. The typed reason is kept in the facts.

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
  `unreadable`, `ambiguous`), path, size, SHA-256, `parser_version` and the
  parsed facts. Program facts become `RoleClaim`s with this source.
- **Installation.** Core's staged-package read builds the same claims for the
  exact package being installed.

### 6.9 Generated registration and the facts job

The facts job and its table are owned by another lead right now. This design
only names what the next facts table format would carry; it changes none of
that code.

- Each archive entry gains `release_metadata` (as in 6.8), `manifest_like`
  (slice M0's nominated names) and `runtime_requirements` (slice R0).
- Catalog generation reads `release_metadata` program claims beside the
  existing `exact-release-structured` players. A manifest naming one of several
  candidate programs resolves `ambiguous-player` for that platform. A manifest
  naming a program that disagrees with the package shape blocks as
  `contradictory-role`. Both reasons already exist.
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
`upstream-managed-setup`), under the child-process boundary. Letting a manifest
name such a step would let release content decide what Portcove runs. That is
an owner decision with options ([B4](#b4-may-a-manifest-name-a-step-that-runs-code)).
Version 1 has no such field, and an unknown field is invalid, so no manifest
can add one by accident.

## 7. Data model

| Item                                                                   | Kind                                  | Writer                         | New?                                                                                                |
| ---------------------------------------------------------------------- | ------------------------------------- | ------------------------------ | --------------------------------------------------------------------------------------------------- |
| Vendor runtime table                                                   | Compiled Core data                    | Reviewed Core change           | New; replaces the URL constants' role                                                               |
| `windows_runtime_installs`                                             | Library table, receipt rows           | Core                           | New, one schema migration                                                                           |
| Standing-consent setting                                               | Library setting                       | Core, from the player's choice | New, only if [A2](#a2-per-install-or-standing-consent) chooses it                                   |
| `RuntimePrerequisite.declared_by_release`                              | New boolean field                     | Core                           | Set when a manifest names the family; `presence` keeps its meaning, and offers still need `missing` |
| Install-plan runtime report                                            | Field on the existing plan            | Core                           | New (R1)                                                                                            |
| `portcove-setup.json` schema                                           | Core types plus generated JSON Schema | Reviewed Core change           | New                                                                                                 |
| Inspection `release_metadata`, `manifest_like`, `runtime_requirements` | CLI JSON result                       | Core                           | New fields on an existing command                                                                   |
| Facts table fields                                                     | Generated JSON                        | Facts worker (other lead)      | Specified here, implemented by that owner                                                           |

## 8. Typed failure outcomes

Every outcome is typed and keeps the browser link as a fallback where it
applies. None changes game files or player data.

| Outcome                                                         | Where              | Cause                                                    | What the player sees                                                             | Automatic recovery                                   |
| --------------------------------------------------------------- | ------------------ | -------------------------------------------------------- | -------------------------------------------------------------------------------- | ---------------------------------------------------- |
| `vendor-unreachable`                                            | Client             | No network, DNS, 5xx, timeout                            | "Portcove couldn't reach Microsoft's download. You can open it in your browser." | Next offer retries; partial bytes resume.            |
| `vendor-redirect-refused`                                       | Client             | A hop left the allowlist                                 | Same as above                                                                    | None needed; link stays. Logged for the table owner. |
| `vendor-release-newer`                                          | Client             | Hash-pinned permalink now serves other bytes             | Same as above                                                                    | An application update with a new row.                |
| `vendor-digest-mismatch`                                        | Client             | Bytes differ from the pin or the published SHA-512       | "The downloaded file didn't match Microsoft's published file, so it wasn't run." | File quarantined; next offer downloads again.        |
| `vendor-signature-refused`                                      | Client             | Signature, root, product, or floor check failed          | Same as above                                                                    | Same.                                                |
| `signature-revocation-unknown`                                  | Client             | Offline revocation check                                 | "Portcove couldn't check the file's signature right now."                        | Next online offer.                                   |
| `elevation-declined`                                            | Client             | UAC declined                                             | "Installation didn't start because Windows permission wasn't given."             | The player can choose **Install** again.             |
| `installer-cancelled`                                           | Client             | Exit 1602                                                | "The Microsoft installer was cancelled."                                         | Same.                                                |
| `installer-busy`                                                | Client             | Exit 1618                                                | "Another installation is running. Try again when it finishes."                   | Offered again at next Recheck.                       |
| `installer-failed`                                              | Client             | Any other non-success code                               | "The Microsoft installer stopped with code {n}."                                 | Suppressed after two identical failures; link stays. |
| `restart-required`                                              | Client             | Exit 3010                                                | "Restart Windows to finish installing."                                          | Recheck at next start.                               |
| `installed-still-missing`                                       | Client             | Success code, Recheck still `missing`                    | "Installation finished, but the game still can't find {runtime}."                | Link stays; repeated-failure rule applies.           |
| `manifest-absent`                                               | Both               | No `portcove-setup.json`                                 | Nothing                                                                          | Not a failure.                                       |
| `manifest-invalid`, `manifest-unreadable`, `manifest-ambiguous` | Both               | Bad JSON, unknown field, oversize, link, two copies      | Nothing; catalog applies                                                         | A later release with a valid manifest.               |
| `manifest-unsupported`                                          | Both               | Unknown major or required feature                        | Nothing; catalog applies                                                         | An application update.                               |
| `contradictory-role`                                            | Generation, client | Manifest program disagrees with another authorizing fact | Existing hold wording                                                            | A person's review or a later release.                |
| `manifest-input-unreviewed`                                     | Generation         | Declared input hash not in the enforced contract         | Nothing at the client                                                            | A reviewed contract change.                          |

## 9. Limits and their classes

Classes follow the [restriction register](../RESTRICTION-REGISTER.md#how-to-read-this-register).

| Limit                                                         | Class                 | Reason and disposition                                                                                                                                                                                                                                             |
| ------------------------------------------------------------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Vendor host allowlist                                         | 2                     | Identity: only Microsoft's hosts serve vendor bytes. Adding a host is a reviewed table change.                                                                                                                                                                     |
| Exact size for hash-pinned files                              | 2                     | Integrity: part of the pin.                                                                                                                                                                                                                                        |
| Maximum size per signer-pinned row                            | 2                     | Containment: a redirect must not stream unbounded bytes into the cache. Each row sets it from the observed size with headroom (for example 4× the 18.9 MB v14 file). A larger genuine release yields `vendor-release-newer` and the link, never a lost game.       |
| Redirect hops per download                                    | 2                     | Containment against redirect loops; the existing HTTP client's bound applies.                                                                                                                                                                                      |
| One vendor installer at a time per host                       | 1                     | Windows Installer runs one installation at a time (exit 1618).                                                                                                                                                                                                     |
| Repeated-failure suppression after two identical failures     | 3                     | Bounded unit: one family, architecture and file. Continuation: a new file, an application update or a `present` Recheck clears it, and the link always remains.                                                                                                    |
| `windows_runtime_installs` growth                             | Lifetime accumulation | One row per player-approved installer run. Not removed; small rows. Reported in support bundles.                                                                                                                                                                   |
| Existing `windows_runtime.rs` bounds                          | Unchanged             | Register rows SC-33 (class 3) and the class 1 and UNKNOWN rows for `SECTION_LIMIT`, `OPTIONAL_HEADER_LIMIT`, `IMPORT_DESCRIPTOR_LIMIT`, `RUNTIME_CONFIG_LIMIT` and others. R0's measurement over real packages supplies the evidence those UNKNOWN rows ask for.   |
| Manifest document size, 64 KiB                                | 2                     | Containment of an untrusted parse, same value as `RUNTIME_CONFIG_LIMIT`. Over the bound is `manifest-unreadable` and the catalog applies, so no supported game is lost. The count of entries is bounded only by the document size; there is no separate count cap. |
| Manifest locations: root or the single top folder             | 2                     | Identity: one unambiguous document per package.                                                                                                                                                                                                                    |
| Closed vocabularies (platforms, runtime families, data bases) | 2                     | Containment: a manifest cannot name a capability Core lacks. They grow with Core.                                                                                                                                                                                  |
| Cached installer kept until a `present` Recheck               | 3                     | Bounded unit: one file per family and architecture. Deleted on success; replaced by the next verified file.                                                                                                                                                        |

No class 4 limit is added.

## 10. Security analysis

| Attacker controls                                          | Can                                                                                                                                                                                                                                                     | Cannot                                                                                                                                                                                                                                                                                                                                                                             |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **An upstream release** (account or CI compromise)         | Ship a manifest naming any program inside its own package. Declare unneeded runtimes, which at worst prompt the player to install genuine Microsoft runtimes the host reports missing. Declare extra data paths to protect. Declare wrong input hashes. | Change an already-pinned package: the bytes would not match the pin. Supply a URL, file or argument that Portcove runs elevated. Select a tool or installer as the player without a `contradictory-role` hold. Remove protection from data, assign a deletable role, write outside the allowed roots. Admit an original by hash. Change tier, rights or holds. Run a prepare step. |
| **A network path** (proxy, DNS, Wi-Fi)                     | Block or delay downloads: `vendor-unreachable`, link remains.                                                                                                                                                                                           | Substitute bytes: TLS to allowlisted hosts, then hash or signature checks. Inject a manifest: manifests are only read from pinned package bytes, never fetched.                                                                                                                                                                                                                    |
| **A vendor URL** (`aka.ms` redirect or a vendor host path) | Serve a different Microsoft-signed file, or deny service.                                                                                                                                                                                               | Run a different Microsoft program: product name and original file name must match. Downgrade: the version floor. Redirect off Microsoft's hosts. Serve unsigned or third-party-signed bytes.                                                                                                                                                                                       |
| **Microsoft's code-signing itself**                        | Everything Windows Update would also allow.                                                                                                                                                                                                             | Out of scope. Hash-pinned frozen rows still refuse new bytes.                                                                                                                                                                                                                                                                                                                      |
| **Another local program as the same user**                 | Delete the cache folder: download repeats.                                                                                                                                                                                                              | Swap the file between check and execution: Core holds it open denying write and delete until exit. UAC also shows the publisher.                                                                                                                                                                                                                                                   |
| **The facts pipeline inputs**                              | Nothing beyond today. A manifest is read by Core's parser inside the reproduced inspection.                                                                                                                                                             | Make generation accept a manifest fact that CI reproduction does not reproduce.                                                                                                                                                                                                                                                                                                    |

**Residual risks.**

- Microsoft's signed installers run with administrator rights by design. A
  flaw in a genuine installer affects the PC. This is the same risk as the
  browser download the player runs today, now with stronger checks.
- An upstream can always ship a harmful game program in a package Portcove
  pins. That risk exists today and is governed by acquisition tiers, the
  waiting period and rights review, not by this design. The manifest adds no
  new way to run code.
- If the owner chooses standing consent, background downloads of about 19 MB
  (v14) to 100 MB (DirectX) may happen without a click. Execution still needs
  a click and UAC.

## 11. For the owner: what changes, in plain language

### 11.1 What changes in what Portcove downloads, executes, verifies or trusts

**Mechanism A, only if A1 is accepted:**

- Portcove will **download** Microsoft runtime installers itself, from
  Microsoft's own sites only: `aka.ms` (redirect), `download.visualstudio.microsoft.com`,
  `download.microsoft.com`, `builds.dotnet.microsoft.com` and
  `dotnetcli.blob.core.windows.net`.
- Portcove will **verify** each file before it runs. A file that never changes
  must match its recorded fingerprint (SHA-256). A file Microsoft updates must
  carry Microsoft's signature, the right product name and at least a minimum
  version. .NET files must also match the fingerprint Microsoft publishes.
- Portcove will **execute** that Microsoft installer after the player clicks
  **Install** and approves Windows' administrator prompt. The installer
  changes the whole PC, not just the game.
- Portcove will **trust** Microsoft's code-signing root for these files. It
  will not trust any other vendor or host.
- Portcove will **record** each installer run in the library.
- Unchanged: detection, the browser link and Recheck still work. Portcove
  never runs as administrator itself and installs no background service.

**Mechanism B:**

- Portcove will **read** one file, `portcove-setup.json`, from inside packages
  it already verified. It downloads nothing new.
- Portcove will **trust** that file only to describe: which program to start,
  which original files are needed, where saves and settings are, and which
  Microsoft runtimes are needed.
- Portcove will **never** let it change fingerprints, identity, rights, holds,
  or trust, run anything, or accept a player's original by itself.
- When the file disagrees with Portcove's reviewed facts, the game waits for
  review instead of Portcove picking a side.

### 11.2 Owner decisions

#### A1. May Portcove download and start a Microsoft runtime installer?

This revisits two non-goals of #6374, "background transfer" and "automatic
process execution", and the architecture sentence "Running Microsoft
installers is outside this boundary". It does not revisit "package manager" or
"helper installation": neither is proposed.

- **Option 1: keep today's link (no change).** Cost: none. The player still
  downloads, runs and returns to Recheck for every missing runtime.
- **Option 2: download and verify, then hand the verified file to Windows to
  open.** Portcove still starts the installer, so this is execution in all but
  name, without the exit-code handling. Not recommended.
- **Option 3: download, verify, start with fixed arguments after a click and
  UAC, then Recheck.** Cost: a new Core operation, a library migration,
  native Windows testing, and Portcove now starts Microsoft code with
  administrator rights.
- **Recommendation: option 3**, because it removes the most setup steps while
  keeping every check and the player's explicit approval.

#### A2. Per-install or standing consent?

- **Per-install (recommended).** Each install starts with a click. Nothing
  downloads before that.
- **Standing setting, off by default.** Downloads and checks happen in the
  background when a need is found; the player still clicks and sees UAC.
  Saves waiting time; uses bandwidth without a click.
- **Standing setting, on by default.** Matches "automatic by default", but
  downloads up to about 100 MB without a click. Not recommended.

#### A3. Which runtimes and vendors?

- **Microsoft only, the four families in [5.1](#51-which-runtimes) (recommended).**
  These are what Core already detects.
- **Also .NET Framework 3.5.** It is a Windows feature turned on through
  Windows, not a download; it needs its own detection first.
- **Other vendors** (OpenAL, PhysX, XNA). Each needs detection, a host
  allowlist and a signer. Not recommended now; reconsider with R0's counts.

#### A4. Hash pinning or signer pinning?

- **Hash pins everywhere.** Strongest; every Microsoft re-release of Visual
  C++ or .NET needs an application release before the install button works
  again (the link still works).
- **Signer pins everywhere.** Least maintenance; trusts any future Microsoft
  file that passes product and floor checks.
- **Mixed (recommended).** Hash pins for frozen files, signer pins with product
  and version floor for Visual C++ v14, signer pins plus Microsoft's published
  SHA-512 for .NET.

#### A5. Where the vendor table lives

- **In Core code (recommended).** Same as today's allowed links. Changes ship
  with application releases; no change to catalog publication.
- **In the signed catalog** (like the tool-artifact section of #4848). Faster
  updates; adds a new kind of signed record that authorizes elevated
  execution, which is a signing-policy change outside #9504.

#### B1. Publish a Portcove setup-manifest format?

- **Yes, `portcove-setup.json` version 1 (recommended).** Cost: a public format
  to keep stable; benefit grows only as upstreams adopt it (0 today).
- **No; only family extractors for upstreams' own files.** Cost: one reviewed
  extractor per format. Four candidates are visible today.
- **Both (recommended in practice).** The format for new adopters; extractors
  where an existing file is worth it.

#### B2. May a manifest supply facts the catalog lacks?

- **Pipeline only.** The manifest feeds facts and the signed catalog; clients
  use only what the signed catalog carries. Safest; a new release's manifest
  helps only after the next catalog publication.
- **Pipeline and client (recommended).** The client also reads the manifest
  from the verified staged package, only for the facts in 6.4, only in the
  direction in 6.4, and holds on disagreement. Helps compatible upstream
  updates without a catalog edit.
- **Client only.** Not recommended: facts would not be reproduced or reviewed.

#### B3. May a manifest's input hashes admit a player's original?

- **No; nominations for review only (recommended).** A person turns them into
  an enforced source contract with the manifest as evidence.
- **Yes, for definitions with no enforced contract.** Faster for the 11
  definitions without hash data, but an upstream alone would decide which
  files Portcove accepts as originals.
- **Yes, everywhere.** Not recommended.

#### B4. May a manifest name a step that runs code?

- **No (recommended for version 1).** Preparation stays catalog-reviewed.
- **Yes, only where the catalog's reviewed integration opts in.** The manifest
  names a package program and literal arguments; Core runs it under the
  child-process boundary, unelevated, writing only inside the staged root.
  Cost: a reviewed opt-in per integration, and a new way for release content to
  choose what runs.
- **Yes, for every generated route.** Not recommended: release content alone
  would decide what Portcove runs.

## 12. Mergeable slices

"Owner review" marks slices that change what Portcove downloads, verifies,
executes or trusts. Those are shown to the owner in plain language before
merge. Every slice runs the required hosted baseline and records native
observations separately from fixtures.

| Slice | Content                                                                                                                                                                                     | Needs decision | Owner review                | Acceptance evidence                                                                                                                                                                             |
| ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------- | --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R0    | Listing-artifact inspection reports `runtime_requirements` per Windows player. Re-inspect the 40 package-shape digests and publish the per-family counts.                                   | None           | No                          | Synthetic PE fixtures per family through `inspect-listing-artifact`; partial inspection stays partial; the dated count record.                                                                  |
| R1    | Install and update review show the runtime report for the staged package before activation. Link only.                                                                                      | None           | No                          | Core plan tests with synthetic packages; CLI and Desktop parity; content design review of the wording.                                                                                          |
| R2    | Compiled vendor table; download over the allowlist; hash and signer verification; private cache held against writes; receipts. No execution.                                                | A1, A3, A4, A5 | Yes                         | Tests: off-allowlist redirect refused; wrong digest; wrong product; below floor; expired-but-timestamped signature accepted; revocation unknown. Native observation of current Microsoft files. |
| R3    | Consent, `runas` start, exit mapping, automatic Recheck, repeated-failure rule, CLI and Desktop **Install**.                                                                                | A1, A2         | Yes                         | Fake-host tests for every exit code; native Windows observation of a real Visual C++ v14 install with UAC accept and decline; library migration test.                                           |
| R4    | DirectX June 2010 two-step install with per-file pins for the extracted set.                                                                                                                | A1, A3         | Yes                         | Pinned extracted-file list; tampered extracted file refused; native observation.                                                                                                                |
| R5    | .NET runtime install from `releases.json` SHA-512 plus signer.                                                                                                                              | A1, A3, A4     | Yes                         | `releases.json` fixtures with mismatched hash; channel selection from `.runtimeconfig.json`; native observation.                                                                                |
| M0    | Inspection reports manifest-like member names, sizes and SHA-256 (nomination only). Publish the adoption count.                                                                             | None           | No                          | Fixtures for each listed name and for excluded `mods/` paths; the dated count record.                                                                                                           |
| M1    | `portcove-setup.json` version 1 parser in Core, generated JSON Schema, inspection `release_metadata`, and `ReleaseMetadata` claims. Documented in `CATALOG.md` and `INTEGRATION-AUTHOR.md`. | B1             | Yes (trust)                 | Parser tests for every rule in 6.3; contradiction with `exact-release-structured` yields `contradictory-role`; oversize, link and duplicate cases.                                              |
| M2    | Facts table fields and generation use of program claims and declared inputs (with the facts lead).                                                                                          | B1, B2         | Yes (trust)                 | Generation tests: `ambiguous-player` resolved; disagreement blocked; CI reproduction of `release_metadata`.                                                                                     |
| M3    | Client reads the manifest from the staged package for managed install and update; data protection is additive.                                                                              | B2             | Yes                         | Tests that a manifest cannot remove protection, cannot point outside roots, cannot change checksums; update with changed manifest.                                                              |
| M4    | Review queue for declared input hashes, grouped by original game.                                                                                                                           | B3             | Only if B3 allows admission | Queue tests; no enforced contract created automatically.                                                                                                                                        |
| M5    | Manifest prepare step, only if B4 chooses an option other than "no".                                                                                                                        | B4             | Yes                         | Specified by its own issue.                                                                                                                                                                     |

**Can start now, without an owner decision:** R0, R1 and M0. They read and
report only. They also produce the counts this design reports as UNKNOWN.

**Documentation per slice:** R1–R5 update `docs/ARCHITECTURE.md` (the
`windows_runtime` paragraph), `docs/CLI.md` and `docs/CONTENT-DESIGN.md` where
wording changes, and add restriction-register rows. M1–M4 update
`docs/CATALOG.md` (artifact roles and fact sources; facts worker) and
`docs/INTEGRATION-AUTHOR.md`.

## 13. What passes to #965

#965 owns the player-copy index, hash reuse and remembered setup intent. This
design gives it two inputs and one count. It creates no new owner.

- **Readiness inputs.** "Waiting on a Microsoft runtime" is a prerequisite
  state #965's readiness already names. A successful R3 install is a
  "newly satisfied prerequisite" event that #965's reconciliation consumes.
- **Manifest-described inputs.** A manifest's declared inputs (label, size,
  SHA-256, name hint) describe candidates for #965's matching. They never admit
  a file; the enforced contract does.
- **Counts:** 212 of 452 definitions require a player-supplied original;
  201 have accepted-hash data (92 with SHA-256); 11 do not. For 2,333
  listing-only identities the requirement is UNKNOWN; 1,496 name an accepted
  edition, none with a hash.
- **Remaining gap for #965 to record** (not owned here): listing-only
  identities have no structured "requires an original" field and no edition
  hashes, so a player's copy cannot be matched to them until a contract or a
  manifest nomination is reviewed.

## 14. Alternatives considered

| Alternative                                                                       | Why not                                                                                                            |
| --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| A Portcove elevated helper or service                                             | A second privileged component with its own signing, update and attack surface. UAC per install is enough.          |
| winget or another package manager                                                 | Excluded by #9504. Adds a third party's source and trust.                                                          |
| Bundling runtimes in Portcove's installer                                         | Excluded by #9504. Ships large, quickly outdated binaries.                                                         |
| App-local runtimes beside the game, or a Portcove-private .NET with `DOTNET_ROOT` | Makes Portcove the owner of a runtime inside or for a game, with security-update duties. Changes game folders.     |
| DirectX web installer `dxwebsetup.exe`                                            | Downloads further files Portcove cannot verify. The offline June 2010 package is frozen and hash-pinnable.         |
| Pinning the Microsoft intermediate certificate                                    | Broke on the observed PCA 2011 → 2024 rotation.                                                                    |
| Manifest as a separate release asset                                              | Not covered by the package pin; a separate fetch of unpinned bytes.                                                |
| Manifest overrides the catalog on conflict                                        | Lets release content silently undo a reviewed decision. Holding on conflict matches `assign_role`.                 |
| Reading upstreams' existing files as `ReleaseMetadata`                            | Each has its own meaning. A reviewed family extractor at its own rank is honest about who wrote the file for what. |

## 15. Open UNKNOWNs

- Per-family runtime requirement counts for definitions and listings (R0).
- How often Microsoft re-releases Visual C++ v14 (R2), which sets hash-pin cost.
- Exact argument syntax and exit codes for each pinned installer on a native
  host, including the legacy Visual C++ 2010 syntax (R2, R3).
- The extracted file list of the DirectX June 2010 package and the signatures
  inside it (R4).
- Upstream adoption of `portcove-setup.json` (M0, then over time).
- Contents of the four manifest-like files observed in package shapes (M0, then
  a family-extractor review if worthwhile).
- Whether a player's UAC policy (for example a standard account without
  administrator credentials) blocks installation; the outcome is
  `elevation-declined` either way, but its frequency is unknown.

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
   2: 40 entries, 25 ports, 28 Windows entries. Setup-like names matched
   `(^|/)(game\.toml|release[-_]manifest\.json|release-profile\.json|build-info\.json|[^/]*\.execution\.json)$`
   over `shape.config_files`. Mod manifests: `manifest.toml` under `mods/`.
6. **Facts table.** `listing-package-facts.generated.json` format 18 has
   `entries: []`. `generated-registration.generated.json` blocked counts were
   read directly.
7. **Originals.** `catalog.json` `source_catalog`: 314 contracts (212 `game`,
   102 `bios`; 308 `enforced`, 6 `informational`), 210 identities. "Accepted
   hash" = an `enforced` game contract whose profile identity has a non-empty
   `sha256`, `sha1` or `crc32` anywhere under `variants`. SHA-256 only: a
   non-empty `sha256` anywhere under `variants`.
8. **Listing editions.** `original_game.source_editions` non-empty, and
   evidence URLs whose last segment matches `hash|sha1|sha256|md5|checksum|\.dat$|verify`.
   Own-original prose: case-insensitive phrases such as "your own copy",
   "original game files", "bring your own", "retail disc".
9. **Vendor observations, 2026-11-29.** `curl -I -L` on the three permalinks;
   one download each of `VC_redist.x64.exe` and `directx_Jun2010_redist.exe`
   into a scratch folder, `sha256sum`, and `openssl pkcs7 -print_certs` over
   the PE certificate table. Neither file was executed. Both were deleted
   afterwards. `releases-index.json` and the 10.0 `releases.json` were read for
   their `hash` fields.
