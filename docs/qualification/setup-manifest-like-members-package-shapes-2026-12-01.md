# Manifest-like files in the reviewed package shapes (December 1, 2026)

Slice M0 of the [vendor-runtime and setup-manifest design](../design/VENDOR-RUNTIMES-AND-SETUP-MANIFESTS.md#12-mergeable-slices),
issue #9782. This record counts, for the 40 reviewed package-shape digests
only, the package files whose names Core's listing-artifact inspection
nominates as manifest-like, with their sizes. It is a local re-inspection of
fixed bytes, not a facts-table entry, a host observation or a reading of the
files: names nominate, contents were hashed and never parsed. Per-entry paths,
sizes and SHA-256 are in the
[JSON companion](setup-manifest-like-members-package-shapes-2026-12-01.json).

## Inputs and method

- Table: `crates/portcove-core/catalog/package-shapes.generated.json` at
  `6490128572` (format 1): 40 entries, 25 ports, 35 distinct digests. The
  entries and digests are the same as in the
  [R0 record](windows-runtime-requirements-package-shapes-2026-12-01.md), and
  each archive was fetched from the download URL that record lists.
- Each distinct archive was downloaded into its own new, empty scratch folder
  outside the repository and checked against the entry's SHA-256 and size.
  All 35 matched. None was executed or committed; all were deleted afterwards.
- Each archive was inspected with this branch's CLI:
  `portcove --json catalog inspect-listing-artifact ARCHIVE --platform PLATFORM --size SIZE --sha256 SHA256`,
  and its `manifest_like_members` recorded. The rule, case-insensitive at any
  depth: base name `portcove-setup.json`, `build-info.json`,
  `release-profile.json` or `game.toml`, a name ending `.execution.json`, or
  `manifest` before a final `.json` or `.toml`; files under the package
  root's `mods/` are left out.
- Counts by entry treat entries that share a digest separately; counts by
  file count each distinct digest once.

## Coverage

| Question                                   | Count    | Status   |
| ------------------------------------------ | -------- | -------- |
| Distinct digests fetched and verified      | 35 of 35 | measured |
| Entries inspected                          | 40 of 40 | measured |
| Digests remaining UNKNOWN                  | 0        | measured |
| Archives that failed extraction/inspection | 0        | measured |

Names inside archives nested in a package are not opened, so they are not
assessed. No package in this set was checked for nested archives.

## Results

| Question                                          | Count              | Status   |
| ------------------------------------------------- | ------------------ | -------- |
| Ports with at least one nominated file            | 6 of 25            | measured |
| Entries with at least one nominated file          | 12 of 40           | measured |
| Distinct digests with at least one nominated file | 12 of 35           | measured |
| Nominated files (each distinct digest once)       | 15                 | measured |
| Files named `portcove-setup.json`, in any case    | 0                  | measured |
| Smallest and largest nominated file               | 313 B and 73,524 B | measured |
| How many of these files map to setup facts        | UNKNOWN            | not read |

By name, each distinct digest once:

| Name rule                             | Files | Ports | Sizes (bytes)            |
| ------------------------------------- | ----- | ----- | ------------------------ |
| `portcove-setup.json`                 | 0     | 0     | none                     |
| `release-profile.json`                | 7     | 1     | 313 (×6), 323            |
| `*manifest*.json` / `*manifest*.toml` | 4     | 3     | 670, 919, 23,745, 73,524 |
| `build-info.json`                     | 2     | 2     | 595, 799                 |
| `*.execution.json`                    | 1     | 1     | 1,238                    |
| `game.toml`                           | 1     | 1     | 10,954                   |

Per port:

| Port                               | Entries | Nominated files (archive case)                                                                                                            |
| ---------------------------------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `ape-escape-recompiled`            | 1       | `ApeEscapeRecomp.execution.json` (1,238), `game.toml` (10,954), `RELEASE_MANIFEST.json` (73,524)                                          |
| `diddy-kong-racing-golden-balloon` | 1       | `GoldenBalloon/tools/character_importer.exe.manifest.json` (919), `GoldenBalloon/tools/validators/gltf_validator.exe.manifest.json` (670) |
| `sonic-the-hedgehog-recomp`        | 1       | `build-info.json` (799)                                                                                                                   |
| `sonic-the-hedgehog-2-recomp`      | 1 of 2  | `build-info.json` (595); the other entry's digest has none                                                                                |
| `super-metroid-recomp`             | 7 of 7  | `<package>/release-profile.json`: 313 bytes in the six Linux and macOS packages (one SHA-256), 323 in the Windows one                     |
| `wave-race-64-racewave46`          | 1       | `package-manifest.json` (23,745)                                                                                                          |

The `ape-escape-recompiled` package also holds 16 `mods/bundled/**/manifest.toml`
files under the package root's `mods/`; they are bundled mod metadata and are
not nominated. The ports and names agree with the design's earlier count from
the shape table's `config_files` (6 of 25).

## Limits

- This covers the 40 reviewed package shapes, not the 452 definitions or the
  listing-only identities; those stay UNKNOWN until the facts worker records
  the field (design slice M2).
- Nothing here reads the files. Whether any of them carries setup facts, and
  which upstream family each format belongs to, stays UNKNOWN until a reviewed
  reader exists (M1 for `portcove-setup.json`; a family-extractor review
  otherwise).
- The manifest document size bound remains for M1 to set; this record gives
  the observed sizes only.
