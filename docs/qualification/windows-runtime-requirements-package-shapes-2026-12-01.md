# Windows runtime requirements of the reviewed package shapes (December 1, 2026)

Slice R0 of the [vendor-runtime design](../design/VENDOR-RUNTIMES-AND-SETUP-MANIFESTS.md#12-mergeable-slices),
issue #9748. This record answers the design's UNKNOWN "Definitions whose
Windows player imports each runtime family" for the 40 reviewed package-shape
digests only. It is a local re-inspection of fixed bytes, not a facts-table
entry, a host observation or a launch result. Per-player details are in the
[JSON companion](windows-runtime-requirements-package-shapes-2026-12-01.json).

## Inputs and method

- Table: `crates/portcove-core/catalog/package-shapes.generated.json` at
  `827c387aac` (format 1): 40 entries, 25 ports, 35 distinct digests.
  28 entries (24 ports, 25 distinct digests) are `windows-x86-64`.
- Each distinct archive was downloaded from the port's GitHub release
  (`github.com/{repository}/releases/download/{tag}/{asset_name}`, the
  repository from the port's `release.repository`, the tag from the entry's
  `version`) into a scratch folder outside the repository and checked against
  the entry's SHA-256 and size. All 35 matched. None was executed or
  committed; all were deleted afterwards.
- Each archive was inspected with the branch's CLI:
  `portcove --json catalog inspect-listing-artifact ARCHIVE --platform PLATFORM --size SIZE --sha256 SHA256`.
  Core extracts the verified bytes and, for each Windows desktop player
  (`pe-<arch>`), runs the `windows_runtime` assessment with the package root
  as the installation root and no host asked.
- "Reviewed player" is the inspection player whose SHA-256 equals the entry's
  `player_candidates` digest. The listing inspection has no route, so it also
  reports tools and wrapper paths the reviewed shape excludes.

## Coverage

| Question                                       | Count              |
| ---------------------------------------------- | ------------------ |
| Distinct digests fetched and verified          | 35 of 35           |
| Entries inspected                              | 40 of 40           |
| Digests remaining UNKNOWN                      | 0                  |
| Windows desktop players reported               | 38 (in 28 entries) |
| Of those, inspection `complete`                | 38                 |
| `partial`, `unreadable`, `not_windows_program` | 0                  |

Every Windows inspection was complete, so "none required" below means none
among the static imports and runtime configuration, not an unknown.

## Results

| Runtime family                     | Reviewed players (28) | Entries (28) | Ports (24) | All Windows players (38) |
| ---------------------------------- | --------------------- | ------------ | ---------- | ------------------------ |
| Visual C++ 2015 or later           | 6                     | 6            | 6          | 10                       |
| Visual C++ 2013, 2012 or 2010      | 0                     | 0            | 0          | 0                        |
| DirectX End-User Runtime June 2010 | 0                     | 0            | 0          | 0                        |
| .NET shared framework              | 0                     | 0            | 0          | 0                        |
| None required                      | 22                    | 22           | 18         | 28                       |

The six ports whose reviewed player needs Visual C++ 2015 or later, with the
imported DLLs the package does not ship:

| Port                                         | Asset                                       | Imported runtime DLLs                                                                |
| -------------------------------------------- | ------------------------------------------- | ------------------------------------------------------------------------------------ |
| `doom-3-classic-dhewm3`                      | `dhewm3-1.5.5_win32.zip` (x86)              | `mfc140.dll`, `vcruntime140.dll`                                                     |
| `doom-3-resurrection-of-evil-classic-dhewm3` | same digest                                 | same                                                                                 |
| `dr-mario-64-recomp`                         | `Dr.Mario.64.Recompiled-v1.0.0-Windows.zip` | `msvcp140.dll`, `msvcp140_atomic_wait.dll`, `vcruntime140.dll`, `vcruntime140_1.dll` |
| `the-force-engine-dark-forces`               | `TheForceEngine-v1.22.420.zip`              | `msvcp140.dll`, `vcruntime140.dll`                                                   |
| `wave-race-64-recomp`                        | `WaveRace64Recomp-1.0.2-windows-x64.zip`    | `msvcp140.dll`, `msvcp140_atomic_wait.dll`, `vcruntime140.dll`, `vcruntime140_1.dll` |
| `zelda64-recomp`                             | `Zelda64Recompiled-v1.2.2-Windows.zip`      | `msvcp140.dll`, `msvcp140_atomic_wait.dll`, `vcruntime140.dll`, `vcruntime140_1.dll` |

The other four players needing it are `dhewm3_notools.exe` and `dhewm3ded.exe`,
counted once in each of the two entries that share the dhewm3 digest.

## Limits

- This covers 40 reviewed package shapes, not the 448 Windows definitions or
  the listing-only identities; those stay UNKNOWN until the facts worker
  records the field (design slice M2).
- Static imports and `.runtimeconfig.json` only. Not assessed: delay-loaded
  and dynamically loaded DLLs, a .NET Framework program that imports only
  `mscoree.dll`, and an apphost with no `.runtimeconfig.json` beside it.
- "None required" includes packages that ship their runtime DLLs beside the
  program and statically linked programs; the inspection does not distinguish
  them.
