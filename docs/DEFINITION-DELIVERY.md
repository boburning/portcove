# Independent definition delivery contract

This document describes the successor design for #245. Signed catalog format 1
keeps its own contract. Use the separate procedures for port admission, publisher
setup, and automatic delivery.

`portcove-core` decides which definitions and lifecycle operations to accept.
The CLI and Tauri expose those results. React and external clients display them.
Use the Project for scheduling.

Completed work in #245, #397, and #398 covers the design, client, and observer.
Completed work in #254 covers authoring tools. Find ongoing discovery and
normalized observations in #177. Find release health and recovery in #247.
Find protected publication and the unchanged-client workflow in #246.
Issue #534 holds publisher setup acceptance. Both production outcomes need
evidence beyond component fixtures.

## Implemented engine capability negotiation

Run `portcove --json capabilities` using the client you intend to support.
Its `engine_templates` lists the exact adapter and contract versions it can
interpret. [Check a client's capabilities](#check-a-clients-capabilities)
before choosing a definition. The source inventory is
[`EngineTemplateCapability::current()`](../crates/portcove-core/src/definition_capabilities.rs).

### Named requirements for indexed entries

Definition entry schema 4 adds a required `required_features` array and an
optional `advisory` object. It keeps the existing integer capability vector,
including all adapter range and historical operational minimum checks. A
schema-4 entry must also name every applicable feature checked by Core's
[feature registry](../crates/portcove-core/src/definition_capabilities.rs).
For example, `port.release.linux_tar_xz` requires `native.linux-tar-xz`.
A reader refuses unfamiliar required names and known operational uses that
omit their feature. An unfamiliar required name, or an entry schema above the
reader's newest, records that one definition as needing a newer Portcove
(`engine_capability_required`) on both manual and scheduled refresh. The
reader checks the schema number before interpreting any other entry field,
and siblings in the same index stay usable. All operational fields still pass the complete typed
entry and catalog projection checks. New operational behavior needs a new
feature name and its validator. When the feature itself is the reader gate,
the validator requires entry schema 4 and the declared feature while the
adapter range can stay the same.

An advisory object may contain up to 64 keys. Each key must have between 1
and 128 UTF-8 bytes. The compact encoded object may occupy up to 16 KiB
within the existing entry byte limit. Readers ignore every advisory value
when deriving installation, launch, release, source, policy, and retained
runtime behavior. New advisory keys need no engine or schema bump.
Duplicate JSON keys and additional top-level entry fields still fail.
The index and signing envelope keep their existing closed schemas.

Schemas 1 through 3 keep their existing shapes and retain their prior behavior.
Each of those entries points to a catalog projection contract of its own
schema. Schema 4 may point to an unchanged catalog projection contract of
schema 1, 2, 3, or 4. A reviewed package and launch contract also needs a
schema-3 projection, which names its single scoped subject. Its launch values
reach players' machines and start a game process, so they follow the strict
[launch value and environment rules](CATALOG.md#package-and-launch-declaration-compatibility):
an environment name is accepted only when it is the reviewed harmless
`PYTHONDONTWRITEBYTECODE` or starts with the prefix derived from the port ID
(its uppercase ASCII letters and digits, a stem over 32 shortened to its
first 24 characters plus the first 8 uppercase SHA-256 hex digits of the ID,
then `_`; a stated
`environment_prefix` other than that derivation is refused), and every
literal text argument and environment value is 1 to 256 characters of
`[A-Za-z0-9._=,+-:]` with no `..`, drive or stream form, device name or
refused runtime option, so it has no path character and a location comes only
from the closed `path` set. These rules bound locations, not every
runtime-specific semantic flag, so review of a contract's literal arguments
remains a publication-time responsibility. The entry's exact
indexed bytes, including the advisory object, remain bound
to authentication, retained identity, and installed contract storage. A
reader limited to entry schemas 1 through 3 refuses a schema-4 entry, so use
schema 4 only after the intended clients have received the reader and the
#246 publication route has qualified it. The normal inspection path can
check a proposed bundle before that rollout.

### Qualification for separately reviewed forges

The `reviewed-forge` release source requires an indexed entry with schema 4
and `release.reviewed-forge-v1`. Its projection carries one typed
`reviewed_forge` selector for the exact subject, stable channel and platform.
It binds the API dialect and root, public web host, asset host allowlist, and
the immutable repository, release and archive identity. Historical readers
refuse the new source. Forge selectors are outside the advisory envelope.

A separate schema-5 publisher policy decision, `managed_forge_v1`, must use
a `reviewed-forge-v1-*` grant ID and repeat the complete reviewed selector in
`selection`. The installed publisher role must authenticate it against the
exact definition and index hashes. Version 1 accepts one stable native portable
archive on one platform. The API and archive requests use reviewed public HTTPS
origins, with no proxy, credentials or redirects. The installer verifies the
signed archive size and SHA-256 using the normal transfer and staging path.
A different release, host or archive needs a new independently reviewed
decision. A schema-5 revocation uses the same grant family.

Deploy compatible readers before publishing any schema-5 policy. Existing
GitHub and GitLab selection keeps its authority and transport. The forge grant
cannot replace an existing publisher scope or authorize curated acquisitions.
No production grants are included, and Naev remains upstream-owned. The
qualification fixture covers both dialects and separately verifies provider
identity, bounded transfer and refusal of changed bytes or a foreign redirect.

Staged-source creation versions 6, 7, 9, 13 and 14 are absent from that inventory. Serialized identifiers
and historical meanings are preserved; version numbers are not reused.

Capability negotiation, new-definition admission and retained-state interpretation
are separate checks. A supported capability does not admit every operation once
associated with it. New indexed entries with `release.managed_build` are refused,
including the retired CVLoD recipe associated with the still-advertised N64
portable version 3 and staged-source version 11 path capability. Advertising those
versions does not restore CVLoD source creation or authorize compilers or scripts.
Shared path capabilities remain available to their other consumers.

Native portable version 3 admits exact `direct-manifest` archives through the
existing native lifecycle. New and retained independent entries using that
combination require minimum version 3. Earlier versions 1/2 retain their GitHub
package meanings and cannot negotiate this variant. Direct pins bind one Stable
version, URL, size and expected SHA-256 per platform; they do not discover newer
upstream versions or inherit another artifact's qualification. Installer, source
preparation and mutable-runtime exclusions remain in force. Capability and API
envelope versions remain separate; advertising version 3 grants no publisher,
installation, protected-delivery or external-profile authority.

Native portable version 4 consumes the Windows `relative-file-max-path` policy.
It checks authenticated immutable package members and actual selected launch
coordinates at their final destination before publication or data synchronization.
It preserves Unicode, counts UTF-16 units with the relative spelling and NUL
headroom, and does not claim a general long-path fix or external-profile coverage.
New and retained independent entries declaring this policy require minimum4;
Direct-only version3 and earlier versions retain their separate meanings. This
capability grants no additional publisher or protected-operation authority.

Native portable version 7 consumes `printable-ascii-max-path` for native archives
with Windows support and no original-source preparation or setup helpers. It
refuses known unsuitable output roots, authenticated package members and selected
launch coordinates using the existing Core path checks. Other declared platforms
are unaffected. Indexed entries declaring this combination require minimum7;
readers advertising only versions1 through6 refuse it. Those earlier contracts
keep their meanings. Retained installations continue to use their creating
definitions, so a new declaration does not retrofit historical manifests. This
capability grants neither upstream Unicode support nor external-profile ownership
or protected publication. See the [runtime path contract](CATALOG.md).

Native portable version 11 consumes the `openrct2-mac-v1` external profile
policy and the official universal OpenRCT2 bundle. New and retained entries
using that policy require version 11. It checks the real account’s external
profile only for the Mac routes. Windows and Linux creating definitions
keep their existing behavior.

Native portable version 12 consumes `recomp-appimage-v1` for the reviewed
direct Linux x86-64 AppImage layout. Fresh and retained entries require
version 12. Linux acquisition binds the provider artifact and launch checks
the effective external profile and AppImage mount and log paths. The same
definition retains its existing Windows executable and data fallback.

Native portable version 13 consumes `openmohaa-unix-v1` for the reviewed
official OpenMoHAA Linux and Mac ZIPs. Fresh and retained entries require
version 13. The Unix routes verify the title-specific launcher and child,
establish executable permissions in staging, and check the effective profile
outside managed runtimes before launch. Windows creating definitions keep
their existing behavior.

Native portable version 15 consumes the `ironwail-linux-v1` and
`vkquake-linux-v1` external profile policies for the official Linux
packages. Fresh and retained entries using either policy require version 15.
The policies preserve the Windows launch contracts. Ironwail checks the
Linux account-based profile outside managed storage. vkQuake keeps the
managed save paths, binds the exact AppImage selection and checks its
temporary mount location.

Native portable version 16 consumes `corsixth-linux-v1` and
`openloco-unix-v1` for their official Linux AppImages and the OpenLoco
Apple Silicon ZIP. Fresh and retained entries require version 16. It binds
the reviewed package and default external profile, with AppImage mount
checks on Linux. The creating Windows definitions retain their rules.

Native portable version 17 consumes `jgrpp-linux-v1` and `openglad-mac-v1`
for the official Linux JGR Patch Pack and Apple silicon OpenGlad archives.
Fresh and retained entries require version 17. JGR additionally declares
the archive file links it needs. These guarded routes check default
external profiles and use the executable's directory for packaged assets.
The previously managed platform contracts retain their creating rules.

Native portable version 19 consumes `portable_marker_file` for an engine whose portable
mode is keyed on a named file that is also its own configuration (for example Raze's
`raze_portable.ini`). Core creates that empty file beside the launch working directory
only when it is missing, never truncates an existing regular file, and refuses a
directory or link. The definition must also declare the same name as a persistent path,
may not combine it with `portable_marker`, and is accepted only for native-portable.
Indexed entries with the declaration require a Native19 lower bound for fresh and
retained reads. The retained operational identity gains the name only when it is
declared, so existing retained contracts keep theirs.

Native portable version 20 consumes `z2rs-desktop-v1` for the official direct
z2rs player. It verifies the selected Unix executable architecture and matches
the exact Mac bundle player through at most one archive wrapper. Launch checks
the effective default profile from the actual child environment. The managed
route holds relative, library-overlapping and custom profile paths, while
Windows and Linux retain the owned `.z2rs-data` fallback. The exact older
Windows layout can use the launch check without rewriting its creating
definition. New entries declaring the policy require version 20.

Native portable version 21 consumes `recomp-direct-v1` for Body Harvest's
official Windows and Linux x86-64 packages. The Linux package selects the
direct AMD64 ELF player. Launch uses the upstream default profile lookup, holds
portable markers and ambiguous or managed-overlapping profiles, and leaves
profile data under player ownership.
The exact retained Windows layout can apply this guard without recapturing its
creating contract. Fresh and retained independent entries declaring the policy
require version 21.

Native portable version 23 consumes `doom3-linux-v1` for the reviewed
direct dhewm3 and DUDE Linux x86-64 packages. It checks the packaged
executable and native modules, starts with the managed base and module
paths, and checks the effective external config and save directories.
It holds a DUDE first launch that would copy a legacy profile. Earlier
creating definitions keep their Windows launch and ownership contracts.
Fresh and retained indexed entries declaring the policy require version 23.

Native portable version 24 consumes `openjk-unix-v1` for the official
OpenJK and OpenJO Linux campaign packages and OpenJO on Intel and Apple
Silicon Macs. It binds the release selector and checked native package
members. Launch checks the upstream-selected external profile and refuses
alternate native modules in that profile. Original assets and Unix saves
stay in the player-owned profile. The Windows routes keep their existing
creating layouts and persistent paths. Fresh and retained indexed entries
declaring this policy require version 24.

Native portable version 25 consumes `linux_portable_data_directory` for an
official Linux x86-64 TAR.GZ player that selects portable storage when a real
directory exists beside its executable. The single basename is a declared
persistent path. Fresh package staging requires an absent or empty directory
and checks the direct ELF player. Launch prepares the directory and rechecks it
at spawn. OpenSC2K's Godot log and temporary autosave locations must resolve
outside the managed library. Launch can reserve an absent user-owned autosave
directory under the system's sticky temporary root. Updates and rollback must
retain the same effective Linux directory contract. Other platforms keep their
creating launch and persistence rules.
Fresh and retained indexed entries declaring this field require version 25.

Native portable version 28 consumes `windows_tracked_handoff`. With it, a
supervised Windows session also waits for its job members whose program lies in
the installation; an older reader would drop the field and collect player data
while a successor still runs. Fresh and retained indexed entries declaring the
field require native-portable version 28 whatever their adapter, listed beside
their own adapter requirement. Format-1 signed catalogs cannot deliver it, and
a legacy installation without a retained definition cannot inherit it from the
current catalog on Windows.

Native portable version 29 is required by fresh indexed entries
that combine a reviewed Unix package layout with
`release.grant_declared_executable`. Core applies the verified grant to the
declared program in private staging before comparing the executable inventory.
Retained entries and Windows-only layout declarations can still use the
earlier grant capability.

Native portable version 30 recognizes `ignore_verified_macos_libraries` in
reviewed macOS package layouts. Fresh and retained entries using that option
require version 30. Core still fingerprints launcher paths and any executable
whose file kind cannot be established as a matching shared library.

Native portable version 31 consumes `vcmi-windows-v1` for the official
VCMI Windows ZIP. Fresh and retained indexed entries declaring it require
version 31. The direct client uses its external Windows Documents profile.
Core refuses the runtime-directory fallback and custom directory configuration.

Native portable version 32 combines a Linux reviewed package layout with the
existing dedicated portable-data directory. Fresh and retained entries using
both require version 32. After validating the data directory, Core excludes an
empty declared directory at the observed package root. Packaged data, aliases
and links remain subject to the portable-data checks.

Native portable version 33 checks reviewed OpenMoHAA Linux and macOS ZIP
layouts after the existing staging preparation grants execute permission to the
verified title launcher and engine. Fresh and retained entries with an OpenMoHAA
Unix layout require version 33. The existing Windows layout and earlier
unfingerprinted Unix entries use their existing capability rules.

Native portable version 35 covers Windows recovery when a Snap64 successor
starts without inheriting the job handle. Fresh and retained indexed Snap64
entries that declare the tracked handoff require version 35. Previously
admitted tracked definitions for other ports retain their original minimum.

Native portable version 36 recognizes `classify_linux_programs_by_format` in
reviewed Linux x86-64 package layouts. Fresh and retained entries using that
option require version 36. Core still fingerprints ELF programs, `#!` scripts,
program and script names, and any library-named file whose header is not a
verified shared object.

Native portable version 18 binds `reviewed_package_layouts` in new
independent entries. A reader without version 18 cannot accept a new
entry that relies on the package-layout gate. Previously admitted
retained entries keep their creating capability and shape rules.

Native portable version 10 adds official sibling packages to verified native
original-file definitions that keep a Windows temporary directory inside their
private profile. Fresh and retained indexed entries declaring that combination
require version 10. The Windows launch environment and creating Windows
contracts retain their prior semantics. The Linux sibling may use a single
exact AppImage asset with the existing standalone installer.

N64 recomp version 5 consumes the same `release.archive_file_links` declaration for
macOS app bundles whose upstream ZIP carries dylib version links, and for macOS or
Linux packages published as one inner ZIP or TAR.GZ inside the downloaded ZIP. Indexed entries with the declaration require an N64 version 5 lower
bound for fresh and retained reads; older readers refuse them, and no other adapter
accepts the declaration.

N64 recomp version 6 consumes `runtime_subdirectory_by_platform`, a map from a declared
platform to the package wrapper folder that replaces `runtime_subdirectory` for that
platform alone. It is accepted only on N64 recompilation definitions and only for their own
platforms; each folder follows the `runtime_subdirectory` safety rules, and the declared
source file must be a persistent path under every platform's folder. Indexed entries with the
map require an N64 version 6 lower bound for fresh and retained reads; older readers refuse
them. See [`docs/qualification/beetle-linux-managed-2026-11-12.md`](qualification/beetle-linux-managed-2026-11-12.md).

Native portable version 14 consumes `release.archive_file_links` for a package
whose archive relies on file links, such as versioned shared-library names. Core
extracts each link as a regular copy of the file it names, following at most eight
links inside the same archive, and refuses every other link shape. Indexed entries
with the declaration require a Native14 lower bound for fresh and retained reads.
Older readers refuse such an entry; other definitions keep their existing package
contracts.

Native portable version 22 consumes `release.grant_declared_executable`, which lets Core
grant execution to the declared program of a package whose archive stores it without an
executable bit, after verifying the file as a binary for the platform. Indexed entries
with the declaration require a Native22 lower bound for fresh and retained reads; older
readers refuse the whole definition. Libultraship portable version 4 and
generated-cache version 2 consume the same declaration for their Unix routes,
with the same lower-bound rule. The declaration is limited to these three adapters.

Generated-cache version 3 consumes `release.tar_xz_platforms` for distinct
declared Mac GitHub player routes. Each route requires a TAR.XZ-specific asset
hint and keeps the existing checked provider resolution, bounded extraction and
creating contract. Fresh and retained entries require the version 3 floor even
when they also declare the version 2 executable grant. The older Native8
`linux_tar_xz` declaration keeps its Linux-only scope.

Native portable version 9 consumes `external_profile_policy` for the reviewed
Dune Dynasty and fheroes2 external profile checks. Both fresh and retained
indexed entries must declare capability 9 when they use this field.

Native portable version 8 consumes `release.linux_tar_xz` for an ordinary
GitHub-backed Linux x86-64 managed native player. It requires a matching
archive-specific hint and the same retained definition and platform as the
verified release selection. It uses the bounded TAR.XZ reader inside the
existing managed publication transaction. Indexed entries with the declaration
require a Native8 lower bound for fresh and retained reads. Older readers and
the other platforms retain their existing package contracts.

Native portable version 5 consumes `windows_temp_directory`: a dedicated,
declared Windows entry-data directory used internally for relative `TEMP`/`TMP`.
Its ASCII basename and `relative-file-max-path` contract preserve the existing
working/data namespace; publishers cannot supply members in that directory.
Read-only inspection stays inert, existing launch preparation validates/creates
the directory, and the fenced spawn path rechecks it. Temporary bytes use the
existing persistence, interruption, backup and removal authority. The upstream
process must preserve the reviewed working directory. Arbitrary catalog
session-environment overrides remain rejected.

Fresh and retained indexed consumption requires a Native5 lower bound, with
normal unsupported-range refusal. Native1–4 and omitted-field serialization
retain their meanings. Legacy retained catalog projection still checks complete
canonical semantics; older readers cannot silently drop the field. This is an
engine capability, separate from CLI/API envelope versions and publisher trust.

Native portable version 6 consumes exact FileSet originals through the existing
source-profile/target fields and SourceOnly preparation authority. Complete typed
source variants and their enforced consumer contract, copied-member identities,
selected executable-parent coordinates and outer receipts remain bound to the
installation. The capability allows immutable copies separate from declared
player data; it grants no source acquisition, per-title conversion or populated
adoption authority. Prepared source/edition changes remain held. New and retained
indexed entries declaring a native source profile require minimum version 6;
older readers refuse the capability range. Native1–5 meanings are unchanged.

Native portable version 2 observes an upstream-owned manual setup completion
record beneath declared player data. New and retained indexed entries using
this optional JSON marker require minimum version 2. Core checks bounded regular
file structure at status and locked launch boundaries; it neither executes setup
nor treats the record as a verified original-game receipt. Earlier retained
definitions without a marker keep their meaning. A marker may be added for a new
runtime only under unchanged already-owned data coordinates; changed markers
remain held. Explicit rollback to an exact retained older contract keeps that
contract's historical semantics and current declared data.

Managed PS1 version 2 stages a replacement before activation and preserves complete
declared `mods/packages/<id>/<version>` packages beside successor defaults. New
indexed PS1 entries require minimum version 2. Retained version-1 entries stay
readable and receive the current conservative restoration safety checks; their
definitions are not rewritten. This admission floor does not fence older programs
reading unscoped legacy manifests. A bounded, install/manifest-bound Core receipt
records completed data restoration before first Play; it establishes no launch,
game-file, mod, publisher or gameplay qualification. See the
[PS1 data boundary](CATALOG.md#managed-ps1-package-and-player-data-restoration).

Managed PS1 version 3 keeps each existing installation's retained persistent
scope when a newer definition only adds `mods/texture-packs`. Indexed PS1
entries that declare it require minimum version 3, so an older reader refuses
the entry instead of treating existing installations as a changed scope. A
format-1 signed catalog built from a catalog with the folder changes those
ports' persistent paths, so an older reader refuses the whole catalog and asks
for a Portcove update, as for earlier persistent-path changes.

Managed PS1 version 4 installs a `psx-raw-set` disc set whose discs carry more
than one track, keeping every track beside the data track. The track counts
live in the source profile, so the catalog projection, not the entry alone,
requires minimum version 4 for an indexed entry whose set has such a disc. An
older reader would refuse the catalog only generically, because its validation
admits a managed set only when every disc has one track.

Staged-source version 22 covers ready managed archives without a source, build,
setup-helper, initialization or shared-account contract. New indexed entries of
that shape now require version 23. They stage and restore declared data before
activation, collect edits made before first Play, and retain current data during
runtime rollback. Raw activation refuses; interrupted activation repeats retained
contract compatibility and data preflight. The same bounded data-restoration
receipt is reused, including its historical metadata filename. A retained copy
without proof of initial restoration uses additive collection and refuses
differing canonical/runtime data. Other staged-source contracts and older
retained readers keep their existing interpretation; advertising version 22
does not grant acquisition, publisher or external-data ownership.

Version 23 also covers a ready archive with one explicit verified raw-file
`copy` whose exact destination is declared persistent. BIOS, source sets,
compilers, setup helpers and richer initialization/account policies remain outside
this ready-archive boundary. Existing raw-copy installations receive conservative
additive collection if initial restoration was not recorded; retained contracts
are not rewritten. Source destination, materialization, identity-profile, expected
runtime hashes and source-environment changes hold replacement before collection.

Version 23 additionally preserves exact declared-file modification times through
collection, synchronization, backup and restore. A destination that rounds a
timestamp refuses before private replacement publication. New ready-archive
installations also retain a format-6 installed contract wrapping their original
embedded/indexed/admitted interpretation, so older programs refuse the unknown
format even for an unscoped install. Existing retained contracts are not rewritten.
New backup manifests bind timestamps with an additional metadata digest while
retaining their byte digest. Restore verifies the consent-bound manifest before
collecting current runtime data; later manifest changes cannot downgrade it to a
historical snapshot. Old backups without that digest retain byte-only historical
integrity: their original timestamps cannot be reconstructed or authenticated.
Older backup readers ignore the optional digest; capability and retained-contract
fences, rather than that optional field alone, protect new metadata-dependent
managed installations.

Version 24 adds the explicit ready-archive `mod_package_policy` value
`versioned-packages-v1`, requiring the exact declared `mods` root. Indexed new
and retained entries require minimum version 24. Embedded, indexed and admitted
installations retain a format-7 envelope wrapping their original interpretation;
older readers refuse it. The policy and envelope must agree, including cached
reads. Existing contracts keep their bytes and meaning. Updates, staged
activation, recovered activation and rollback refuse a policy change. Data
restore preflights complete package conflicts across all retained runtimes before
publishing canonical data. This reuses the PS1 coexistence algorithm and grants
no new publisher, executable, original-file or external-data authority.

Version 25 introduced bounded fresh-data isolation for managed Sonic 3K,
Sonic 1 and Mega Man X2 recipes. Retained entries and exact historical Direct
package readers keep their creating versions and bytes. Current Core applies
its runtime compatibility checks independently of the retained envelope version.

Version 26 extends isolation to fresh Super Metroid recipes and enforces the
archive boundary for all four families, including transitions with identical
persistence scopes. New indexed entries for these ready staged routes must
start their `staged-source-portable` interval at 26 or later; current Core
rejects lower-bound underclaims. Reader 25 cannot enforce this boundary and its
inventory refuses the new requirement. A different verified archive may replace
or reuse a runtime only with original-only data in the active, canonical and
retained target roots. An initialized restore receipt does not prove that shared
player data came from that build.

New guarded backups bind the verified producing archive into their content
integrity stream; older raw-byte verifiers refuse them. Restore checks every
actual retained destination before publication or synchronization. Unknown or
mismatched producing builds cannot restore populated snapshots into a fresh
guarded runtime. Restore journals retain one operation-owned, content-addressed
copy of the reviewed manifest in `original_paths`; older restore readers refuse
that nonempty envelope. Recovery rechecks that input and the phase-owned staged
or published snapshot before mutation. Existing unbound backups keep their
original hashes and exact historical administrative behavior, including SM
v0.3.12. This grants no populated-data migration, state ABI proof, legacy state
readability, native-game or protected-publication acceptance.

Staged-source version 27 adds the explicit `archive_data_compatibility_v1`
contract for ready runtime-local GitHub archives. New installations retain a
format-10 installed envelope that older readers refuse, including embedded and
unscoped contracts. Its bounded `shared_paths`
identify reviewed conventional data that can reach compatible successor runtimes;
all other declared persistent objects remain bound to their producing archive.
`build_specific_progress_paths` identify progress requiring player review before
activation. Automatic maintenance stages such an update and preserves the saved
update preference. Runtime rollback carries current shared data; it does not rewind
saves or establish an older reader's compatibility.

The concrete data policy, original identity and persistent coordinates are hashed
into the canonical namespace; the actual retained archive hash supplies each
build-specific coordinate. New backup content framing authenticates that layout
and refuses readers that would ignore it, including snapshots without an active
runtime. Data-only restore can preserve that opaque layout across catalog changes,
but cannot authorize a fresh runtime to consume it. Historical unpartitioned
contracts retain their own interpretation and do not inherit version 27's policy.

Staged-source version 28 adds optional `archive_data_transition_v1` for a
reviewed one-time transition from an exact historical Direct creating contract
and archive. This declaration is separate from the stable data policy, so adding
it does not change an established version-27 namespace. The existing game-update
review binds the complete retained-installation set, active selection, original,
manifest and restore receipts, player-data preimage and temporary capacity. The
player explicitly chooses the first update; automatic maintenance cannot admit
an old installation into this policy.

The existing lifecycle journal stages the new data layout, then fences every
reviewed retained copy before publishing canonical data. A format-8 installation
manifest preserves the creating contract, provider, artifact, executable and
member identities, and adds only the separately reviewed data admission. Its new
hash is conditionally recorded in the existing installation row. A strict
version-2 restore receipt binds that hash. Older readers refuse these envelopes;
missing or downgraded receipts do not grant data access. Recovery uses its frozen
mapping authority even after catalog changes and holds unexpected data, active
selection, retained-copy or metadata changes. Once cleanup has durably begun,
recovery accepts only unchanged surviving entries from its frozen old-data tree,
so partial deletion can resume while new or modified files remain preserved.
Current conventional data is mirrored
from the initialized active runtime, including deletions; its build-specific data
stays bound to the original archive. Runtime rollback still does not rewind saves.

The corresponding source contract may explicitly declare
`release_policy: integration-contract-v1` once. It requires enforced original
identities, existing evidence, a matching source profile and the provider-bound
version-27 route. Exact historical applicability/evidence remains unchanged;
ordinary future tag/archive identities use the reviewed integration policy.
GitHub resolution retains repository, release and asset IDs in its acquisition
proof and installation manifest. Changed bytes under a retained asset identity
or replacement of its repository identity refuse; a rolling reference with a new
asset identity remains a distinct artifact.

The N64 portable template also advertises version 2, which implements the
catalog-declared fresh Windows D3D12 default. Inventory identities are unique
`(template, contract_version)` pairs; a template may implement several versions.
Negotiation selects the highest supported version inside the requested inclusive
window, or reports the highest installed version with `UnsupportedVersion` if
none fits. Version 1 remains available for unchanged definitions. The staged-source portable
template also advertises version 2 for explicit prepared `library_user_data`
bindings. An indexed entry opting into either behavior must require its template
minimum version 2. Capability contract schema remains 1; parsing a flag alone
does not implement its directory, environment or renderer behavior. These versions
describe the implemented combinations below; they do
not imply support for loading successor definition bundles. A new incompatible
template contract must receive a new version alongside its implementation and
compatibility evidence. Definitions cannot supply engine implementations.

An indexed entry using `n64_windows_initial_d3d12` must require N64 portable
version 2 or later as its minimum. A `[1,2]` window is refused for that entry:
version 1 engines could otherwise silently ignore the safety-relevant default.
This compatibility check supplies no admission, signing or execution authority.

Entries using `n64_runtime_at_executable_parent` require N64 portable minimum
version 4. Earlier engines retain versions 1–3 but cannot interpret the new
runtime coordinates, strict archive selection and pre-Play data preservation.
New captures use retained-contract format 8; format 7 continues to mean versioned
mod packages. Existing retained definitions are never recaptured or migrated by
today's catalog. A change between these coordinates requires a supported explicit
transition; an incompatible update preserves the working installation.

Staged-source portable version 3 implements a user-prepared runtime's declared
`runtime_subdirectory` as its launch working directory. Core verifies the whole
registered tree and requires the executable inside that directory before creating
private user data. The installation root remains the whole prepared tree; absent
a declaration, the working directory remains that root. Indexed entries using
this combination must require minimum version 3; `[1,3]` and `[2,3]` are refused.
Versions 1 and 2 remain supported. Other templates cannot declare a prepared
runtime subdirectory. Capability schema and public envelope shapes are unchanged.
This primitive supplies no title, package, generated-output or native acceptance.

Only the private retained-definition reader can interpret retired staged-source
versions 6, 7, 9, 13 and 14 for the identified existing runtime contracts. Yoshi's
historical version 6 and Dr. Mario NES's historical version 7 retain their exact
meanings there; they are not recipes for new indexed entries. The small cartridge
interpreter preserves installed-runtime launch, original/source and persistence
semantics without retaining generation, compiler acquisition or new builds.
Preserving an installed runtime's contract never re-enables its creation recipe.
The [compatibility record](reference/upstream-first-compatibility.md) identifies
the actual consumers, CVLoD recovery cleanup and concrete retirement conditions.

Staged-source portable version 8 adds the typed `regaiden041-windows` shared
preferences opt-in for the exact reviewed ReGaiden 0.4.1 Windows package.
Indexed entries declaring it must require minimum version 8. Earlier advertised
versions remain negotiable only within their implemented contracts; the retired
creation versions are not public capabilities. Preview, explicit consumer acknowledgment, retained
account/path and launch-time checks are consequential semantics; accepting the
field alone is insufficient. Retained external registrations use the existing
strict installed-contract envelope so older readers refuse lost semantics.

Staged-source portable version 19 covers the constrained reusable TFE initializer,
version-local RetroAchievements credential policy and GBRecompiled shared
preferences policy. Indexed entries using these policies must require minimum
version 19 for direct manifests. Typed retained release facts select the reviewed behavior; artifact,
path, persistence, credential and consent invariants remain in Core. A compatible
release can reuse the policy after focused validation without a new title-specific
capability. A checksum or matching filename alone does not prove compatibility.

Staged-source portable version 20 covers explicit `trust: "user-selected"`
execution. Such indexed entries must require minimum version 20. Explicit native
executable, working directory and bounded literal arguments support registration,
launch and registration-only removal; selected bytes are not authenticated
official packages. This contract grants no update, deletion, migration, backup or
rollback rights over external files. Older readers must refuse its unknown
consequential semantics. See [installation ownership](CATALOG.md#integration-ownership).

Staged-source portable version 21 adds configured GitHub provider resolution to
those three reusable runtime policies. Indexed entries using this combination
must require minimum version 21. Stable project/package rules resolve changing
release facts without definition edits. Core binds the exact retained definition,
platform, channel and resolved artifact before installation, and refreshes the
provider result before applying a review. Older clients refuse this combination;
direct manifests retain version 19. This capability does not authenticate a
publisher, authorize publication or widen the policies' data and consent scope.

### Check a client's capabilities

API schema 45 exposes the inventory as `capabilities.engine_templates`. The CLI
`catalog check-capabilities <file>` and Tauri `check_definition_capabilities`
delegate to the same core negotiation. Tauri `get_engine_capabilities` returns
the core capability document. No library, network, trust grant, or lifecycle
mutation is involved in the requirement check.

The standalone requirement document is deliberately smaller than a definition
bundle: at most 64 KiB, with 1–64 unique requirements. Contract schema 1 accepts
only `capability_contract_schema` and `required_capabilities`. Each requirement
has `template` (1–255 lowercase ASCII letters, digits or hyphens),
`minimum_version` and `maximum_version` (positive inclusive integers, ordered).
Unknown fields, duplicate templates, invalid ranges and unsupported request
schema versions are rejected. For example:

```json
{
  "capability_contract_schema": 1,
  "required_capabilities": [
    {
      "template": "n64-recomp-portable",
      "minimum_version": 1,
      "maximum_version": 1
    }
  ]
}
```

A valid request returns one result per requirement: `supported`,
`unsupported_template`, or `unsupported_version`, retaining the requested range
and the installed version (null for an unknown template). `compatible` means all
requirements matched. Unsupported entries do not erase the other results. The
CLI exits successfully after a valid check even when `compatible` is false;
callers must inspect that value. Malformed requests use the normal error envelope.
Neither successful negotiation nor a supported adapter establishes publisher
trust, source admission, artifact integrity, or permission to install or launch.

Staged-source version 29 admits sibling desktop ZIPs for a ready, original-bound
GitHub archive with partitioned player data and a Windows path policy. Each
platform needs explicit package and executable hints. Windows keeps its
existing path checks. A reviewed Windows predecessor keeps its exact creating
contract, archive and Windows executable hint. Sibling platform hints do not
grant cross-platform adoption or build-specific progress compatibility.

Staged-source version 30 admits the `xdvdfs-directory` and `iso9660-directory`
source materializations with their `runtime_disc_image` declaration (see
[Disc-image unpacking](CATALOG.md#disc-image-unpacking)). An indexed entry that
declares `runtime_disc_image` must require staged-source minimum version 30, so
older readers that cannot unpack a disc image refuse it instead of misreading the
definition. The version adds no source, installation or publisher authority and
does not change versions 2–29. A definition bundled with the application ships with
the build that understands it and needs no separate requirement.

Staged-source version 31 admits `optional_game_source` on such a disc-image port: the
source is offered but not required, so an unregistered source never blocks installing,
updating or launching, and nothing is unpacked or removed until one is registered (see
[Optional game source](CATALOG.md#optional-game-source)). An indexed entry that declares
`optional_game_source` must require staged-source minimum version 31, so an older reader,
which would treat the source as required and hold Play, refuses it instead. The version
adds no source, installation or publisher authority and does not change versions 2–30.

Staged-source version 32 admits `runtime_stfs_package` on an `stfs-directory` port,
together with the `PIRS` container, the verified STFS hash tree and `stfs-content`
source identities that such a port may use (see
[STFS package extraction](CATALOG.md#stfs-package-extraction)). An indexed entry that
declares `runtime_stfs_package` must require staged-source minimum version 32, so an
older reader, which would extract without the header binding, refuses it. A content
identity is valid only for a port that declares the binding, so the same requirement
covers it. The version adds no source, installation or publisher authority and does not
change versions 2–31; NocturneRecomp declares no binding and keeps its requirement.

Staged-source version 33 admits the `rom-patch` source materialization with its
`runtime_rom_patch` declaration (see [ROM patching](CATALOG.md#rom-patching)): an exactly
identified IPS, BPS or UPS patch is applied to an exactly identified original, both
supplied by the player in one file-set source, and the result is used only when it
matches its pinned identity. An indexed entry that declares `runtime_rom_patch` must
require staged-source minimum version 33, so an older reader, which cannot apply a patch,
refuses it instead of copying an unpatched file. The version adds no source, download,
installation or publisher authority and does not change versions 2–32.

Staged-source version 35 admits exact release exclusions in a managed
acquisition hold. Indexed and retained definitions with `excluded_artifacts`
must declare a staged-source minimum version of 35. Earlier readers reject
the capability. Holds that omit this field keep their existing behavior and
capability requirements. The new field grants no additional acquisition authority.

Managed PSX version 6 admits the same exact-artifact exclusion and reviewed
fallback for GitHub release packages. Fresh and retained definitions containing
these exclusions must declare a minimum of `psx-recomp-managed` version 6.
Existing installations keep their executable, original disc and BIOS, settings
and save data until the player chooses a compatible replacement.

Staged-source version 36 admits SNES sources whose dump may carry a 512-byte
copier header (the `snes-copier-header-optional` source representation and its
`snes-headerless-content` digest scope) and the `snes-headerless` source
materialization that writes their content without the header (see [copier
headers](CATALOG.md#snes-copier-headers)). An indexed entry using either must
require staged-source minimum version 36, so an older reader refuses it instead
of copying a headered file whole. Changing an existing source identity record
still cannot ship by indexed definition; converted routes ship in the
application's embedded catalog. The version adds no source, download,
installation or publisher authority.

## Decision and threat model

Use a catalog-specific TUF repository with maintained Rust `tough`, consistent
snapshots and content-addressed definition targets. Authoring can remain in this
repository. A static HTTPS origin suffices; no account, paid service, persistent
device identifier, new source repository or always-running backend is required.
Application-updater and catalog roots, delegates, credentials and target paths
are separate. Catalog authorization cannot replace application code or introduce
engine capabilities. The TUF feasibility tests under the updater trust design
establish the selected library's cryptographic primitives, not catalog admission.

| Alternative                                                         | Decision                                                                                                                             |
| ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Extend the format-1 signature while relaxing its embedded allowlist | Reject: old clients must keep their exact format-1 behavior, and this does not supply scoped delegation or compromise recovery.      |
| Git tags, unsigned manifests or TLS alone                           | Reject as the client trust boundary: mutable hosting/transport state does not establish freshness, replay floors or publisher scope. |
| Sigstore-only observations                                          | Useful optional provenance; not the sole offline catalog/update/recovery policy.                                                     |
| TUF plus core-owned typed definition validation                     | Select: maintained freshness, replay and delegation machinery with separate semantic admission.                                      |

Assume hostile metadata, an untrusted candidate branch, compromised online
publisher or CDN, interrupted writes, malformed archives, mixed client versions
and conflicting definitions. Protect source/execution identity, mutable-data
ownership, exact retained contracts and trusted acceptance. The design does not
claim confinement for launched native programs, protection from a local attacker
rewriting the database, recovery of a replay floor after an entire database
rollback, or a trusted clock when the host clock is wrong.

## Identities and five independent facts

A definition is `(namespace, stable_id, revision, content_sha256)`. Revision is a
positive monotonic integer within that identity; equal revision with different
bytes is a conflict. Display names, upstream tags and download URLs are not
definition identity. Existing official IDs remain externally unchanged: the
internal namespace `official` must not rewrite installed IDs or CLI arguments.

Upstream continuity is recorded by the shared
[catalog lineage policy](CATALOG.md#upstream-lineage-and-alternative-implementations).
Its per-port authoring metadata is deliberately absent from signed definitions
and runtime projections. Stable port/issue identity, upstream lineage, accepted
release identity and acquisition locations remain separate. A reviewed relocation
or successor decision may support a separately reviewed acquisition change; it
does not grant a publisher namespace, accept artifact bytes, clear holds or
reinterpret installed source/execution/persistence contracts. Forks and
alternative implementations retain distinct port identities. Unresolved lineage
retains the existing origin and historical qualification. Consumers must use the
shared decision boundary instead of inferring continuity from names or redirects.

| Identity          | Exact binding                                                                                                                                                                       |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Engine capability | Installed engine capability identifier and supported contract version; capabilities are shipped/reviewed code.                                                                      |
| Definition        | Exact canonical target bytes, definition revision and all referenced source/execution/persistence contract bytes.                                                                   |
| Upstream artifact | Publisher/repository, release ID/tag, asset ID/name, platform, size, SHA-256 and independently established acquisition provenance. A new release is not a new definition by itself. |
| Runtime/tool      | Exact artifact identity, permitted mount/executable, immutable files, host-tool probe identity and required capability.                                                             |
| Evidence          | Check/version, exact inputs and artifact/definition/source/platform identities, environment, observation, outcome and limitations.                                                  |

Core exposes five separate facts, preserving the source and evidence contracts
already defined by #178/#184/#201:

1. Operation eligibility and stable reason codes, scoped to operation, artifact,
   platform and source variant.
2. Publisher/source trust and official, community or local origin.
3. Artifact integrity and digest provenance, including whether acquisition was
   authenticated or bytes were only observed locally.
4. Game-file compatibility and admission: exact identity, representation,
   supported variant and operation requirements.
5. Scoped evidence and health; synthetic lifecycle, real artifact, physical
   platform and gameplay observations retain their distinct scopes.

No aggregate trust score, LLM confidence, popularity, gameplay count, upstream
channel or Project stage substitutes for one of these facts. A signature says
who authorized bytes, not that those bytes are safe or playable.

## Typed engine vocabulary

The first successor maps the existing adapters to supported combinations of the
operations below. It does not require rewriting every adapter or inventing a
general recipe interpreter. Existing catalog data remains the expression of
port-specific facts. A supported combination is a versioned engine template;
listing several individually supported operations does not authorize arbitrary
composition, ordering, output types or widened paths.

| Operation                   | Inputs and outputs                                                                                       | Permitted authority                                                                                                                           |
| --------------------------- | -------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| Resolve/download            | Scoped upstream selector -> exact release/asset and bounded immutable bytes                              | Approved repository identity and explicit asset hosts/redirect rules; no ambient credentials.                                                 |
| Validate/materialize source | Existing source-catalog contract and selected exact input -> admitted representation under owned staging | Read selected source; copy/convert only through implemented validators and declared transformations.                                          |
| Extract/install             | Verified artifact and executable/runtime contract -> staged immutable install                            | Existing archive, symlink, executable ambiguity, lock and atomic-activation protections.                                                      |
| Prepare generated data      | Admitted source plus implemented template/tool identity -> declared validated output manifest            | Existing bounded managed preparation, cancellation and output checks; no downloaded shell/YAML/JavaScript.                                    |
| Launch selected game        | Exact retained install, admitted inputs and typed launch arguments -> observed game session              | Explicit selected-game execution through the existing child-process policy. This is not an OS sandbox.                                        |
| Preserve/restore            | Retained mutable-data contract and explicit operation intent -> verified owned data/backup               | Existing persistent-data manifests, per-port locking, transactional replacement and recovery; no new ownership inferred from path correction. |

Representative capability families are simple portable binaries (`n64-recomp-
portable`), generated data (`generated-cache` and `libultraship-portable`), exact
disc input (`referenced-disc` and `psx-recomp-managed`), staged file sets, and the
bundled-runtime/named-save combinations used by Severed Chains. They are examples,
not a finite catalog whitelist. Upstream-managed setup remains limited to the
exact implemented template, known executable/tool and admitted inputs.

Each newly introduced template requires redistributable success, missing and
malformed input, output validation, interruption/retry and preservation fixtures.
Existing reusable coverage includes exact source/archive validation, transactional
runtime source replacement, managed raw-disc immutability, generated-cache input
contracts, runtime checksum/collision/cancellation failures, and named-save
activation, rollback, restore and reinstall. These tests establish capabilities;
they do not qualify an arbitrary downloaded port artifact or gameplay.

## Admission and escalation

The executable decision examples accompanying this contract now run against the
single production `evaluate_definition_eligibility` implementation in core.
Installed core policy still owns supported schemas/templates and publisher grants;
incoming data cannot declare itself supported, populate the evaluator's independent
facts or approve its own result. The evaluator returns typed `eligible`, `hold` or
`escalate` outcomes with stable reasons for availability, install, prepare and
launch, and has no I/O or mutation of its own.

| Observation within the exact operation scope                                                                                             | Result                                                                                                                                                    |
| ---------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Accepted publisher, supported contract, authenticated exact input and mandatory deterministic checks pass                                | Eligible for automatic definition availability, including a new stable ID and zero gameplay reports.                                                      |
| Existing selector already resolves the next upstream release                                                                             | No definition PR required; observe, authenticate and qualify the distinct new artifact normally.                                                          |
| Safe metadata/relative-path/selector correction within the accepted template and grant                                                   | Admit after deterministic checks; existing installs retain their original definition.                                                                     |
| Same recorded asset identity now yields different bytes                                                                                  | Hold the replacement; retain the pinned identity and verified current install. Never silently repin.                                                      |
| Missing independent expected integrity, unsafe archive, mismatched source, ambiguous executable or failed mandatory check                | Hold/reject only the affected operation/artifact/platform/variant.                                                                                        |
| Optional ROM fixture absent or gameplay missing/stale                                                                                    | Evidence remains Not run/Unknown. Definition availability is not universally blocked. An operation requiring that actual input waits for it.              |
| New publisher authority, ambiguous identity, unsupported template, arbitrary setup code, wider access or unsupported ownership migration | Escalate the exact trust/engineering change; preserve unaffected usable versions.                                                                         |
| New safety-critical field or unsupported contract version                                                                                | Isolate that entry. Unknown fields in a safety-critical contract fail closed; an explicit bounded presentation `extensions` map may carry ignorable data. |

Eligibility never starts installation or migration. User pins, keep-current versus
disabled game updates, explicit operation consent, sessions and busy locks still
govern execution. Channel changes for the application do not opt games into previews.

Publisher grants bind a namespace, upstream repository's stable provider identity,
allowed operations/templates, exact artifact identity scheme, permitted HTTPS
hosts and redirect policy. A domain or organization allowlist alone is inadequate.
Repository transfer/rename or new artifact hosting must be reconciled against the
grant; a reused textual repository name is not continuity of authority.

## Acquisition decision

The runtime accepts an upstream expected SHA-256, reviewed direct-manifest
provenance, or a GitHub curated acquisition record admitted under authenticated
policy schema 4. Read-only
API observations distinguish missing API digests from published checksum assets.
Calculating a digest during download supplies an observed value. It becomes
an expected value for subsequent acquisition only through the applicable
acceptance path. The minimum [#246](https://github.com/boburning/portcove/issues/246)
publication proof is independent of curated acquisition and uses an existing
accepted route. A verified cache may be reused only against its retained
accepted expected identity. Wrong bytes, ambiguous sidecars, missing provenance
and changed asset IDs remain explicit outcomes.

On 2026-09-25 the owner authorized
[#315](https://github.com/boburning/portcove/issues/315)'s policy direction:
an exact artifact from an attributable upstream release may be accepted without
a separately published publisher checksum after the acquisition route receives
independent review under protected catalog authority. The accepted record must
bind upstream/host, release, asset, platform, size, SHA-256, acquisition evidence
and acceptance provenance. A catalog-curated hash verifies integrity against
the accepted bytes. When an upstream signature or attestation is available and
used, check the expected publisher or build identity and the claims binding the
artifact. Authentic software can still be harmful. Installation, execution and
redistribution each require their applicable authority. A new release identity
may enter normal protected acceptance. Different bytes under the same accepted
identity require investigation and must stay held.

If a completed curated transfer matches the admitted length but has a different
SHA-256, Core refuses it before extraction. When cache capacity and authority
allow, it verifies and keeps those replacement bytes under an inactive cache
name. The refusal records both digests and the evidence path, or the reason the
copy could not be retained. Repeated identical observations share the verified
sample. A later ordinary attempt still requires the original accepted bytes.
Incomplete transfers retain their existing bounded recovery rules.

When a reusable local archive fails its independently accepted digest or size,
Core refuses the operation and rechecks the cache object under its existing
lock. It quarantines confirmed bad bytes under an inactive cache name. The
refusal records the evidence path and expected digest. Quarantined bytes retain
their storage accounting. A later normal request can fetch the same approved
identity through its still-current policy and verify the result. This recovery
preserves the older installed runtime and existing player data.

The protected route requires a production canary, verified cache reuse, scoped
refusals and recovery, and repeated eligible progression. The
[acquisition issue](https://github.com/boburning/portcove/issues/315) records the
released Windows evidence and the remaining final 0.1.0 acceptance. Proposal
runners cannot approve their own authority changes or hold signing credentials.
Protected publisher automation may sign or publish only exact independently
authorized inputs, with enforceable workflow separation and exact-input
validation. Routine candidates within established authority do not need a
separate owner stamp. The policy decision accepts no particular artifact and
does not provision credentials or change current protections; existing source,
acquisition, ownership, consent and operation guards apply through protected
rollout and subsequent operation.

## Delivery, compatibility and retention

Core's `DefinitionContentIndex` implements the first structural boundary for the
successor index. Schema 1 has exactly `index_schema`, `definitions` and `contents`.
Each definition has `namespace`, `stable_id`, positive `revision` and `target`;
each content record has `target`, lowercase `sha256` and positive byte `length`.
Namespace and stable ID use 1–255 lowercase ASCII letters, digits or hyphens.
One namespace/stable-ID pair occurs once per snapshot, regardless of revision.
Official stable IDs remain unchanged. Other namespaces cannot acquire official
authority merely by appearing in this inventory.

The initial target spelling is exactly `sha256/<64 lowercase hex digits>.json`,
bound to the record's digest. URLs, aliases and traversal components cannot be
target references. Duplicate content records and definition targets absent from
the content inventory are rejected. Shared contracts may be referenced repeatedly
but occur once in the inventory. Empty snapshots are structurally valid; parsing
one cannot remove catalog availability. Unknown or duplicate fields at every
index boundary fail closed. Index bytes are retained exactly, not reserialized.

The parser enforces a 4 MiB index and a 32 MiB aggregate content bound before
exposing an immutable inventory. It reads every definition identity within the
index byte bound. Released readers also refuse more than 4,096 definitions, so
the publisher keeps that count until they are no longer supported (see
[Reader generations](SIGNED-CATALOG.md#reader-generations)). The general per-target
ceiling is 16 MiB. Individual definition entries keep their 4 MiB limit. This
representation conservatively bounds all listed content, including records
not referenced by a definition. A transport can obtain each target's validated
length before its bounded read and then check supplied bytes against that length
and SHA-256. Repeated reads remain the transport's responsibility.

This pure inspector neither authenticates the index nor interprets entries,
fetches targets, grants publisher scope or changes the selected catalog. Entry
semantics, reference-graph depth/cycle checks, identity agreement with entry
content, replay/revocation policy and transactional loading remain separate
required boundaries. A byte match alone cannot turn a target into a usable port.

`acquire_definition_candidate` now supplies the authenticated acquisition boundary
around that inspector. It accepts a caller-supplied trusted root and credential-free
HTTPS metadata and target bases. Safe expiration checks, at most 32 root updates,
consistent snapshots and separate metadata limits are mandatory. A terminating
`official-definitions` delegation must contain exactly `definitions/index.json`
and `sha256/*.json`; targets in the top-level role, nested delegates, a hash-prefix
form of the named role or broader path patterns fail closed. Redirects and ambient
proxy configuration are disabled.

The loader authenticates and bounds the index, compares every listed target's TUF
length and SHA-256 before fetching content, streams at most eight target reads at a
time, and verifies every completed target against both authenticated metadata and
the index. Its immutable in-memory result includes all target bytes, the loaded
metadata versions, canonical signed-body digests, earliest expiration and exact
index digest. Its replay evaluator rejects a lower role version or different
signed body at an equal version, while distinguishing an exact retry from a
monotonic compatible advance. It can interpret one supported projection while an
unsupported sibling remains isolated. Evaluation does not persist or consume a
floor; that must happen atomically with later catalog selection. This candidate
does not select or replace a catalog, establish publisher grants or operation
eligibility, install content, or provision a production root/repository.

The composed availability assessment accepts an installed-policy publisher status
bound to the authenticated repository root, namespace and stable ID, then derives
the other availability facts from the authenticated candidate. It rechecks expiry
using the core-owned clock at the assessment time, isolates
unsupported capabilities, converts replay/equivocation into the stable
`metadata_replay` hold and keeps malformed policy floors as state errors. Only a
scoped, fresh, supported and replay-compatible projection yields the
non-serializable eligible-candidate proof containing its exact projection,
provenance, replay disposition, proposed floor and identity-bound grant ID/policy
revision. Unscoped, revoked, stale or unsupported entries expose only the typed
eligibility result. This proof still has no selection or persistence authority.

Schema 26 persists the first successor selection state. Core reads the current
publisher policy and replay floor when it assesses a candidate. Consuming the
result opens an immediate SQLite transaction and rechecks the policy revision,
grant ID, repository root, definition identity, metadata expiration and newest
floor before storing the exact interpreted snapshot and proposed floor in the
same row. A repeated exact selection does not advance the state revision. A
policy change, downgrade, equivocation, malformed stored value or failed commit
preserves the previous selected bytes and floor. The runtime loader now consumes
that record from the same SQLite snapshot as the embedded or signed baseline. It
accepts the projection only while the exact publisher grant remains scoped and
fresh and the selected port is the only semantic catalog change. Every unrelated
port and existing source-authority record must remain exact; additions must be
reachable only from the selected port. Failure leaves the baseline catalog usable
and records a visible fallback reason. Production grant provisioning remains a
separate protected boundary.

The successor target bundle has its own versioned schema, independent of source
catalog schema 2 and signed envelope format 1. Its outer index is bounded and
strictly validated before entry processing. Each content-addressed entry includes
stable identity, revision, capability requirements, exact source/execution/
persistence contracts and referenced artifact/evidence identities. Bound entry
count, individual and total bytes, depth, path lengths and fetched references;
reject cycles and missing references. No reference can become an executable URL.
The initial content contract uses a 4 MiB index, at most 4,096 entries, 4 MiB per
entry, 16 MiB per projection target, 32 MiB total fetched definition/contract content, depth 32, at most 1,024
references per entry, and 255 UTF-8 bytes per relative path component. Existing
stricter core path/archive limits still apply. TUF metadata retains the maintained
client's own separate limits. An unsupported larger document cannot evict the
current catalog; raising a client resource bound is a reviewed engine change.

Each entry's required fields are `definition_schema`, `namespace`, `stable_id`,
`revision`, `required_capabilities`, `port`, `source_contracts`,
`execution_contract`, `persistence_contract`, `artifact_bindings` and
`evidence_references`. `port` projects through the existing core `PortDefinition`
schema. Every referenced record is content-addressed and carries its exact bytes,
schema version and identity; a relative target reference must resolve inside the
authenticated index. Capability requirements identify an installed template and
an exact supported version interval, not a candidate-provided implementation.
Presentation extensions are explicitly segregated from these required fields.

`DefinitionContentIndex::inspect_entry(namespace, stable_id, bytes)` implements
the entry inspection boundary. It verifies the indexed target bytes before JSON
decoding and requires a supported entry schema and exact namespace, stable ID
and revision agreement. The port ID must match that stable ID. The initial `port` value must
contain the complete serialization of the existing `PortDefinition`, including
default-valued fields. Comparing its typed projection rejects unknown fields at
every nested port boundary without changing legacy catalog parsing. Object key
order, whitespace and escaped string spellings need not be canonical; the input
bytes remain exact. Duplicate JSON keys, including escaped aliases inside maps
and arrays, are rejected before they can be overwritten. No presentation
extension fields are supported by this initial entry schema.

`required_capabilities` uses the existing requirement vocabulary and must include
the entry's adapter. Valid unsupported versions/templates remain reportable as
incompatible; they grant no capability. `source_contracts`, `artifact_bindings`
and `evidence_references` are ordered arrays of target strings;
`execution_contract` and `persistence_contract` are required target strings.
Every occurrence must resolve inside the index, and all five fields together
contain at most 1,024 references. Shared targets are allowed; role and order remain
available separately in the immutable inspection result.

Inspection failures affect the requested entry only and do not mutate the index.
Successful shape inspection is not semantic validation: even a representable port
still needs the existing catalog/source/execution/persistence checks. Referenced
record interpretation, role/identity agreement, complete graph depth/cycle bounds,
authenticated provenance, replay/revocation handling and atomic catalog selection
remain required. An indexed empty object is not a usable execution contract.

### Initial referenced catalog projection

`DefinitionContentIndex::inspect_catalog_projection` interprets supplied entry
and contract bytes through the existing core validators. Its terminal record has
exactly `contract_schema: 1`, `representation: "catalog_projection"` and `catalog`.
The catalog is an authoritative schema-1, schema-2 or schema-3 document.
Schemas 2 and 3 omit derived `source_profiles`. The catalog loader reconstructs
those profiles from the supplied source graph.
Every field emitted by the authoritative serializer must be present, including
default-valued port fields. Unknown, missing or discarded semantics and duplicate
decoded JSON keys fail closed. Whitespace and object-key order are immaterial;
the original exact bytes are retained separately.

The entry's source array must contain exactly one target, equal to both its
execution and persistence target. The artifact and evidence target arrays must
be empty for this representation. Existing release, runtime, source and scoped
qualification records stay intact inside the catalog; they do not become new
artifact acquisition or publisher authority. This deliberate shared leaf avoids
duplicating durable domain models while retaining the complete legacy graph.
It is not permission to omit source or evidence records from that graph.

The leaf has no outgoing target references. Additional graph fields, distinct
role leaves or record types require a separately implemented versioned contract;
they are rejected rather than silently ignored or traversed. Thus this supported
target graph is exactly one edge deep with one distinct leaf, within the index's
existing byte and reference bounds. As one content target, the projected catalog
has a 16 MiB content bound. Its decoded catalog independently shares the
16 MiB signed-catalog bound ([size bounds](SIGNED-CATALOG.md#size-bounds-and-older-clients)). Source-graph references are checked by the current catalog validators.

All catalog semantics must validate, the selected port must exactly match the
entry, and its installed template requirements must be supported. A failure
affects only that inspection and leaves the index and other inspections unchanged.
Other catalog ports preserve the self-contained legacy graph; their presence does
not admit additional indexed definitions. Package-only settings belong to the
selected port. Older complete projections omit those settings from unrelated
ports. At selection, the effective catalog keeps any package-only settings
already admitted for those ports. `DefinitionCatalogProjection` retains
the exact entry and contract bytes alongside the validated catalog. This is pure
supplied-content interpretation, with no I/O, signing, publisher grant, selection
or installation. Its validated catalog now carries the selected port's exact
snapshot into existing manifest capture. Retained-contract format 2 preserves the
index, entry and shared leaf strings rather than reserializing their semantics.
Reads reinterpret the snapshot and verify its identities and digest bindings;
recapture after preparation or manifest refresh preserves the same bytes. Other
ports in the shared graph do not inherit the selected entry's origin. Format 1
keeps the existing canonical legacy projection without inventing historical data.
After authenticated selection, retained-contract format 3 binds those same exact
bytes to the accepted definition revision, repository root, publisher grant and
policy revision, metadata role identities and expiration. Reads require the
admission record and snapshot to agree exactly, and every existing lifecycle path
recaptures the complete record. Format 2 stays readable as supplied successor
content but gains no invented authentication. Writer protocols 25 and 27 prevent
older clients from dropping exact successor bytes or the authenticated admission
record.
At authenticated selection and reopen, Core composes a sparse schema-3
single-port projection into the schema-3 baseline. An existing identity keeps
its position and a new identity is appended. The projection supplies the
selected port and its source contracts. Core reuses exact shared evidence,
identities and validators in baseline order and refuses conflicting records.
Complete projections, including a catalog that already covers only the selected
port, keep their existing whole-catalog transition checks. The receipt retains
the exact verified projection bytes.

Preview.9 can add a new identity from a legacy single-port schema-2 projection
into a schema-3 baseline. That older compatibility path is limited to a new
identity. Preview.9 also accepts complete projections matching the baseline
schema and scope. Use the compatible representation for each supported reader.
The current reader also carries forward a reviewed layout from a legacy
single-port projection when the same subject is already embedded. The typed
port must match apart from its reviewed layouts and display-only artwork
(`artwork`, `companion_cover`, `collection_covers` and `media`), and neither
side can provide source contracts or qualification for that subject. The
effective port keeps the embedded subject's current display artwork, which
grants no installation, source or execution authority; legacy display fields
are ignored. The retained definition snapshot still holds the exact legacy
bytes, so a later reader of that snapshot alone sees its older display fields.
The usual transition checks still require every previously reviewed platform
to keep its layout check.

Authenticated loading, freshness/revocation, transactional catalog selection and
scoped runtime activation are implemented in core. Production root and grant
provisioning remain required before automatic public delivery can use this path.
API schema 47 composes a format-3 selection or retained admission with current
library-owned publisher policy, replay floor and metadata freshness. Port status
exports typed install, preparation and launch outcomes and stable reasons through
the shared CLI/Tauri contract. The matching lifecycle entry points re-evaluate the
same policy before publication, persistent-data work or child-process preparation.
Retained launch may use its exact verified contract after metadata expiration or a
newer replay floor; preparation and new installation require current metadata.
Known revocation and changed publisher authorization continue to hold retained use.
Library schema 34 records a retained-launch policy-revision interval in the
existing protected admission transaction. A compatible definition correction
preserves that interval only while the authenticated managed authorization is
unchanged: namespace, stable identity, authority/root, grant, schema, template,
repository ID, permitted hosts, redirect bound and operations. An authorization
change or withdrawal starts a new interval; restoring an earlier scope does not
revive its old interval. Existing schema-33 admissions start at their current
revision on upgrade, without inferred historical permission. Only verified
retained Launch can use an older revision in that interval. Install, Update,
Prepare, acquisition and selection retain their exact current-policy checks.

| Client/content combination                            | Required behavior                                                                                                                                               |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Existing client + format 1                            | Unchanged embedded-contract restrictions and normal fallback.                                                                                                   |
| Successor client + existing embedded/format-1 content | Lossless core projection; preserve every current stable ID, source, install, save/config and external command. Representation alone cannot remove availability. |
| Successor client + supported new definition           | Same core loader and lifecycle path; no per-port React or CLI dispatch change.                                                                                  |
| Successor client + unsupported new entry              | Isolate new work, retain exact existing definitions; do not discard the complete usable catalog.                                                                |
| Old CLI + newer library/contract writer               | Apply existing schema/lock/protocol refusal rules. No mixed unsupported writers or invented compatibility.                                                      |

Before staging, installation or adoption can commit, retain all exact referenced
contract bytes and their digest bindings in library-owned immutable storage,
alongside definition revision, artifact, runtime/tool, platform, source identity,
grant/policy version and provenance. Installed, staged, previous, adopted and
rollback-retained versions reference these records transactionally. Neither a URL
nor a current catalog lookup can reconstruct an old version's ownership. Adopted
content records what was verified and what remains unverified; adoption is not a
downloaded-artifact trust upgrade.
An existing explicitly authorized local/adopted launch may remain permitted
against its retained local identity and valid bytes without claiming authenticated
upstream acquisition. That local execution authorization cannot authorize a new
unauthenticated download, suppress corruption/revocation, or silently become an
official publisher grant.

Refresh may update discoverable definitions, but must not reinterpret an existing
install's mutable paths, source mapping or launch contract. Compatible migrations
need an explicitly supported reusable template, old/new exact bindings, preserved
manifest, reversible journal and required consent. Otherwise hold migration and
retain old operation semantics. Remove content only after proving no installation,
staging, previous version, backup/recovery or active operation references it.

## Freshness, compromise and interrupted work

Use an independently provisioned catalog root with two of three offline root
keys. Offline top-level targets delegate bounded official definition and policy
paths to separate online roles; timestamp/snapshot keys are separate again.
Incoming definition targets cannot change publisher grants or engine policy.
Persist accepted metadata versions/replay floors atomically with the selected
snapshot; do not reset floors on rollback or key rotation.

| Failure                                                           | Retained-use and recovery rule                                                                                                                                                          |
| ----------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Offline, outage or expired metadata                               | Stop new admission requiring fresh authority. Preserve verified, permitted installed use against retained contracts and independent local integrity; report stale discovery accurately. |
| Signature/hash/length error, metadata replay or mixed snapshot    | Reject refresh atomically; current selected data and replay floors remain intact.                                                                                                       |
| Partial refresh or process loss before publication                | Incomplete staged bytes have no authority. Retry exact inputs or abandon owned staging after reference/lock checks.                                                                     |
| Interrupted atomic selection commit                               | Recover from the database transaction/journal; never expose a mixture of old/new definitions or consume an uncommitted floor.                                                           |
| Explicit artifact/definition revocation or failed local integrity | Hold affected launch/install operations; ordinary offline fallback cannot bypass an already-known revocation. Preserve files and verified recovery versions.                            |
| Online key compromise                                             | Offline authority rotates/revokes the affected delegate, identifies suspect scope/window and publishes explicit holds. Re-evaluate affected retained use; unaffected entries continue.  |
| Root rotation                                                     | Verify consecutive roots under both old and new thresholds; persist the new floor before accepting delegated updates.                                                                   |
| One root key lost                                                 | Remaining quorum rotates to restored independent custody. No lowered threshold.                                                                                                         |
| Root quorum lost or compromised                                   | Freeze network admission; use a separately authenticated application/root recovery procedure and explicit trust establishment. No online key may replace its own root.                  |

Revocation is learned when authenticated metadata is available; the application
does not claim to know unseen offline revocations. Recovery guidance distinguishes
stale metadata, withdrawn content, permission errors and corrupt local files.

## Protected acceptance and local/community loading

### Exact-definition availability policy

Core can authenticate an independently scoped policy target at
`policy/official/<stable-id>.json`. The direct terminating `official-policy`
delegation has exactly `policy/official/*.json`; its key material must be distinct
from the definition role and top-level metadata keys. Authentication uses the
existing bounded TUF transport, consistent snapshots and expiration enforcement.
Caller-supplied root bytes do not install trust. A library must already contain
the independently provisioned matching authority; there is no caller-selected root
or grant setter. Ordinary unprovisioned libraries remain unscoped.
The existing offline top-level targets authority still appoints and rotates
delegates. This component does not infer offline custody from public key bytes;
that custody remains a protected provisioning obligation. Policy fixtures use a
separate offline delegation signer rather than the timestamp/snapshot signer.

**Fixed-anchor client provisioning.**

`Library::review_definition_authority` reviews only the immutable public root
compiled into the release from `crates/portcove-core/catalog/official-definition-root.json`.
The owner-appointed initial catalog Root v1 is the retained 2,144-byte public
export with SHA-256 `748bf3e9ec10a585ea62beb6228379642de3b33d0f2d94272ce0bd42d6e35e7b`.
Its November 3 source appointment authorizes this fixed client input and an
isolated Windows baseline. It does not authorize new keys, signing, feed
publication or Task activation. A valid public Root alone does not prove private
custody, a public feed or configured native acceptance. Explicit null-input builds
remain supported and report `configured: false` without applying authority.

For a configured build, `catalog definition-authority`
returns a `provisioning_schema: 1` review. `--apply --expected-plan <expected_plan>`
requires explicit confirmation (`--yes` for noninteractive use) and delegates to
Core. No file, URL, key, environment override or qualification option supplies
the anchor. The compiled root is bounded to 1 MiB and must self-verify against
the initial-anchor profile appointed in reviewed source. The selected Slice 4
profile is single-owner-one-of-one-v1: one Root key/signature, distinct Ed25519
Root/Targets/Snapshot/Timestamp material, consistent snapshots and exactly four
top-level roles. The compiled input is the exact separately appointed public Root.
Legacy two-of-three validation remains available for existing anchors and
qualification; downloaded metadata cannot select a lower profile. Existing TUF
acquisition still authenticates rotation, expiry and fresh metadata. This new
initial profile cannot replace an installed anchor or bypass its old quorum.

The reviewed fingerprint binds the library identity and canonical path, compiled
anchor and retained authority/policy/admission/launch/curated state. Core recomputes
it inside an immediate SQLite transaction and inserts only a missing authority.
Conflicting roots, corrupt or incomplete retained baselines and stale reviews
refuse without repair. An exact retry writes nothing. A lost-response retry using
the original plan is accepted only while the inserted authority remains exact
and has no replay floor or dependent history; once admission advances, review
again. Provisioning cannot replace roots, reset floors, clear holds, grant policy,
select definitions or install games. Deleting all history or rolling back the
entire database cannot be detected without an independent witness; this seam
does not claim that protection.

The CLI operator command retains its explicit reviewed-plan confirmation, and
the CLI plan is unchanged. Desktop uses the same Core transaction without a
separate confirmation; see normal official-catalog setup below. Installing the
anchor emits no lifecycle event and selects no definition, policy or installation.

**Normal official-catalog setup.**

The compiled `crates/portcove-core/catalog/official-definition-source.json` contains
only separately appointed credential-free HTTPS metadata and target locations.
The appointed locations are `https://boburning.github.io/portcove/catalog/metadata/`
and `https://boburning.github.io/portcove/catalog/targets/`. A source cannot supply
trust, policy, a key or a publisher grant; unknown fields, unsafe addresses and inputs
over 4,096 bytes refuse. There is no runtime, environment or caller override to
these normal-client defaults. Explicit operator transport commands remain available.

**Official catalog updates are on by default** (owner decision on #534,
2026-11-15). Desktop asks for no separate enablement confirmation. When a library
has no installed authority, the official catalog refresh, the scheduled refresh
and **Check setup availability** first install this release's compiled anchor
through the existing provisioning transaction, using the plan Core has just
reviewed for that library; the transaction rechecks that exact plan. A concurrent
installation of the same anchor is accepted. Changed sources/libraries,
conflicting anchors, corrupt history and advanced initialization preimages still
refuse without repair or floor reset. Only the compiled Root and source are used;
no adapter supplies Root, source bytes or a plan. Desktop therefore installs the
compiled official anchor automatically at the first scheduled check, shortly
after a library loads, unless the player turned automatic updates off. Reviewing
settings alone never installs trust. **Refresh official catalog** and **Check
setup availability** are explicit player actions, so they install the compiled
anchor even while automatic updates are off. `Library::enable_official_catalog`
keeps its exact-plan confirmation for callers that want an explicit step.

Desktop schedules one refresh about 15 seconds after a library has loaded, then
about every twelve hours while it runs. When the scoped signed metadata still names
exactly the admitted compact listing target's digest, the scheduled check renews
the stored listings under the freshly authenticated metadata without reading the
target again; admission is the same as for an equal revision with equal bytes. A
changed digest, a legacy carrier or an absent compact row reads the target
normally, and unreadable stored state fails the check as admission would. The
manual refresh always reads it. The shortcut compares only the signed digest
(within the existing byte bound), not the signed length, and re-runs the compact
parser but not the carrier decoder on the stored decoded bytes; both were
verified when those bytes were first admitted. Observation refreshes change the
compact target on most publications, so most scheduled checks still read it:
about two full reads (roughly 5 MB each) per running client per day. Checks never overlap: Core allows one official
catalog refresh at a time per process, a scheduled check skips while another runs
and a player's refresh waits for it. Desktop also waits while another task holds
the library. The scheduled check authenticates one repository snapshot for both listings and
operational definitions. It checks the listing before recording its ordinary
update-catalog activity. After its admission, newly accepted listing IDs may
join existing known IDs and retained official subjects. For those exact
identities, an independently signed policy can select a compatible indexed
definition or withdraw its scope. Each positive candidate reads only its entry
and execution contract from the shared authenticated index. Policy, launch
assessment and selection use the same admission transactions as the manual check.

Each opportunity allows 120 seconds of network work. A known subject is
**changed** when the library has no admission for it, when the policy role's
signed digest for its policy target differs from the policy bytes the library
last admitted, or when that admitted positive decision no longer matches the
shared verified index (its entry is absent, or its revision, entry digest or, for
decision schema 1, the whole index digest differs). The comparison uses only the
signed metadata and index this check has already verified, and stored admission
rows; it reads nothing more and persists nothing. Changed subjects have no count
bound. They alternate with the day's rotation window of up to 32 unchanged
subjects, a changed subject first, until both are exhausted or the deadline
ends the check. Both queues start at the subject that the day's rotation
reaches first, and that starting subject changes each day, so an early deadline
cannot keep the same later subjects of either queue waiting indefinitely. A
check that completes two visits re-verifies at least one unchanged subject, so a
stream of changes, or a subject whose new policy this reader keeps refusing,
cannot stop the rotation; the rotation cannot delay a change by more than one
visit. A check cut short leaves its unvisited changes classified as changed for
the next check. Stored admissions that cannot be read leave the check as the
plain rotation. A subject whose new policy this reader refuses stays changed,
so every check visits it and the existing admission checks refuse it again (an
older or equivocating policy never rolls a definition back). Each refusal still
finishes its update-catalog activity as failed; its failure details name the
subject, the signed policy digest, the indexed entry digest and whether a
`manual` refresh or a `scheduled` check recorded it. When a scheduled refusal
repeats an earlier scheduled refusal exactly (same code, message and details),
the earlier terminal row is deleted, as activity retention would, so each
distinct refusal keeps one scheduled record instead of one per check and cannot
push other history out of the 1,000 retained rows. The surviving record carries
the time of the most recent check; after a subject is refused, then admitted,
then refused again the same way, only the latest refusal record remains. A
player's manual refresh record is never deleted this way. A different refusal
or a success is recorded as before. Every visit acquires and admits exactly as before. Released
readers up to Preview 17 keep the 32-subject daily window for every subject.
The default test run proves the uncapped order with pure tests over 1,450
subjects and with signed checks that visit 34 changed definitions in one
check. Full admission of 34 in one check is the ignored explicit-acceptance
test, about three minutes in an unoptimized build:
`cargo test -p portcove-core --lib one_scheduled_check_admits_more_changed_definitions_than_the_daily_window -- --ignored`.
Unavailable policy, missing or
unsupported payloads and replay failures leave other subjects eligible for
checking. Missing policy targets do not withdraw retained authority. Exact
settled definition replays skip a new definition activity and selection write.
When neither path verifies, the existing quiet `unavailable` result reports
the listing or repository failure. On a library's first check, the compiled
anchor may already have been installed as described above. A player's manual
refresh still reports its own failures.
Settings shows the latest result, including a player's successful refresh. A failed scheduled check never raises an
error notice.

The **Update the catalog automatically** choice in Settings is host-wide and
stored in host preferences as `official_catalog_automatic_updates`. An absent
value means on, so new installations and existing ones that never changed the
choice are on. Turning updates off stores an explicit `false`. Core then skips
each scheduled refresh before any trust, network or library write. Turning
updates on removes the value and requests a check soon. **Refresh official
catalog** stays available while updates are off.

The built-in catalog and installed games remain available when this optional
source is unconfigured or its refresh fails. A scheduled refresh can admit
signed definition availability within its existing policy scope. It never
installs a game or replaces executable or player data. The configured
Windows/native baseline, authenticated feed and protected progression acceptance
remain separate obligations after this source appointment. Neither compiled input
nor an installed anchor establishes those outcomes.

Selected Desktop details expose **Check setup availability** for the selected port.
The generation-bound private command accepts only its known port ID and operation
channel. Core resolves a retained definition's exact official namespace/stable ID,
or the exact known listing/embedded port ID; it refuses unknown IDs and does not
strip namespace prefixes, infer identities from titles or map related editions.
An accepted format-18 listing can explicitly name a separate official setup
ID. The command also requires that reviewed target ID and refuses a changed or
missing link before authority setup or network work. Before admitting a
positive candidate, Core checks that the authenticated target declares the same
original-game identity. Its own policy, adapter, original-file requirements and
operation checks still decide availability. The external listing, registrations
and managed stable ID stay separate.
It delegates to the existing definition-refresh pipeline using the compiled source
and authority. Like the catalog refresh, it installs only this release's compiled
anchor when the library has none; checking cannot rotate trust, install a game or
replace files.

The detail action supplies the maintained propagating mutation-readback callback
to the existing application-lifetime operation owner. It reloads the current
workspace after success or failure, including a lost response or a later failure after policy/launch-assessment
admission. It retains the original Core phase/change details and any independent
readback failure, without automatic replay or a claim that failure had no effects.
An outgoing library cannot publish into or reload its replacement. Existing
definition-refresh output and cancellation contracts are reused; this private
Desktop command does not change API87, CLI commands or the operation-event window.

**Ordinary refresh.** `PortcoveService::refresh_definition` and the thin
`catalog definition-refresh` CLI use only the fixed installed compiled root.
Credential-free HTTPS locations cannot supply authority. Preflight rejects
unconfigured/unprovisioned roots before transport or activity creation. One TUF
repository supplies policy, candidate and any required launch assessment from the
same authenticated snapshot. A revocation skips candidate acquisition. For a
positive policy, required assessment acquisition settles before the candidate;
after all network work, the existing cancellation/publication seal precedes
synchronous policy admission, assessment admission and opaque eligible selection.

An independently valid narrower policy remains durable if its companion later
fails verification or binding. The error reports the phase and committed policy/
assessment changes; prior selection remains retained. Retry does not rewind
floors, clear holds or replace the installed root. Selection uses the existing
atomic commit and rechecks current authority, so a concurrent revocation defeats
an older eligibility proof. Ordinary selection also validates the transition
against the current format-1/embedded catalog in that same immediate transaction,
including exact retries; a definition cannot remove or change unrelated entries.
Only the selected port can declare a native mod loader in an indexed projection,
and that declaration requires entry and contract schema 3. Legacy full
projections preserve unrelated loaders from the effective baseline. Unindexed
installation captures omit sibling loader declarations while keeping their port
and source records.
For its own port, that transition may keep or narrow a managed acquisition hold
but not remove it or add a reviewed artifact, may replace but not remove a
reviewed package layout, and may keep or remove `release.accepted_uploaders`
but not add an uploader the embedded catalog has not accepted
([uploader continuity](CATALOG.md#release-selection-and-maintenance)). An entry
for a port absent from the embedded catalog therefore cannot accept uploaders.
Core keeps an active selection and any previous selection for each subject. A
refresh changes only the requested subject. On reopen, Core verifies each active
projection and composes its exact port and source records with the other
eligible selections. An expired, withdrawn or damaged selection triggers a
diagnostic for that subject. Previously installed versions retain their own
creating contracts and still require the applicable launch and recovery checks.

Incoming repository metadata must satisfy the library-wide replay floor. An
exact selection already committed for another subject remains usable while its
own policy, metadata and evidence permit the requested operation. A portable
receipt whose older full projection falls outside the current baseline can
retain its historical launch authority. Core excludes it from current selection
and requires its exact subject safety preimage before admitting a successor.
An import that conflicts with another selected subject's source records refuses
before changing either subject. Schema 72
carries forward the old single selection and its predecessor. Older database
writers refuse the migrated library. Preview.9 still has the earlier single
selection behavior.

An existing service keeps its constructor catalog. A new service, such as the
next CLI invocation, consumes the durable selections. See [official catalog
provisioning](SIGNED-CATALOG.md) for the compiled root and the
first refresh of an unconfigured library.

Policy schema 1 authorizes **availability only**, binding the namespace,
stable ID, grant and monotonic policy revision to the exact index, definition
revision, definition bytes and implemented template. Unknown fields or decisions
are refused. It does not grant Install, Update, Prepare, RegisterExternal or
Launch. Schema 2 provides the bounded managed GitHub scope described below. The inert upstream
observation's `provider_authenticated: false` and an exact definition hash cannot
substitute for that acquisition proof.

Policy schema 2 accepts `managed_github` or `revoked` decisions and requires a
`managed-github-v1-` grant ID. That prefix is a refusal discriminator for unsupported
consumers, not proof of authority. A managed decision retains schema 1's exact
definition/index/template bindings and adds a positive numeric `repository_id`,
1–8 unique canonical domain `artifact_hosts`, `max_redirects` from 0 through 5,
and exactly the coupled `install`, `update`, `prepare`, `launch` operation set.
Partial, duplicate, unknown or wider operations and schema/grant mismatches are
refused. The independent installed authority, authenticated policy, exact
candidate and monotonic floors remain mandatory; policy bytes cannot provision
their own authority.

Policy schema 4 adds `decision.curated_acquisition_checks: 1` and also requires
`decision.scoped_launch_checks: 1`. Earlier schemas refuse the curated field,
including null; unknown versions fail closed. A schema-4 grant binds a nonempty
curated record map to the exact independently authenticated definition. Record
claims or a first client download cannot create this grant or install its root.

#### Decision binding schemas

The `policy_schema` number above selects the grant's scope. A separate
top-level `decision_schema` selects how a positive decision (`availability`,
`managed_github`, `managed_forge_v1`) names the exact definition it authorizes.

- **Decision schema 1** is expressed by omitting `decision_schema`. The decision
  names `definition_revision`, `definition_sha256` (the exact indexed entry
  bytes), `template` and the global definitions `index_sha256`.
- **Decision schema 2** is `"decision_schema": 2`. The decision names the same
  fields except `index_sha256`, which it must omit.

Readers interpret both. A decision with `decision_schema: 1`, a non-integer, or
schema 2 with `index_sha256` is invalid. A larger number is refused before typed
parsing as needing a newer Portcove for that one subject. A manual refresh
reports it as `engine_capability_required`; a scheduled refresh skips that
subject. Siblings and that subject's retained last-good admission are
unaffected. A `revoked` decision binds nothing and never carries
`decision_schema`, in this or any later schema, so every released reader can
read a revocation.
The binding form is not authority. Changing it keeps retained launch continuity,
just as a schema-1 rebind at a higher `policy_revision` does. Readers that list
`catalog.policy-decision-v2` in `capabilities.definition_features` accept
schema 2. Earlier readers refuse the unknown field for that subject and keep
their last-good decision.

**What the global index binding protects.** Each property of decision
schema 1 and the mechanism that also enforces it:

| Property                                                                 | Also enforced by                                                                                                                                     | Schema 2                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A decision is paired only with the entry its publisher reviewed          | `namespace`, `stable_id`, `definition_revision`, `definition_sha256` and `template`, all compared on every use                                       | Unchanged                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A removed subject's decision stops being honored                         | The reader resolves a subject only through the verified index it is using; a removed subject has no entry, so nothing can be interpreted or admitted | No entry, no projection, no admission. Schema 1 also made the policy role countersign the whole index, so a definitions-role signature alone could list the subject again only by replaying that exact whole index. Under schema 2 a later index that lists the identical reviewed entry again would honor an unrevoked decision, so a schema-2 publisher revokes (a higher-revision `revoked` decision under the policy role) whenever it removes a subject. Publication inspection accepts policy targets only for indexed subjects, so the revocation is published while the subject is still indexed, and the removal follows in a later publication |
| A revised subject's old decision stops being honored                     | A revision has a new entry digest, which the index names and verifies                                                                                | Unchanged: the entry digest differs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| The entry's contracts are the reviewed ones                              | The entry names its contract leaves by content-addressed targets the index verifies, so the entry digest binds them                                  | Unchanged                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A decision is not combined with a definition from another index          | The projection is interpreted from one verified index                                                                                                | Each use requires the projection's own index digest to equal the index the caller relies on (a fresh candidate or the retained selection), and that index to name this entry digest                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| A revoked subject stays revoked                                          | Revocation is a higher `policy_revision` under the per-subject policy revision floor; it carries no index binding                                    | Unchanged                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| An older index or metadata cannot replace a newer one (replay, rollback) | The definitions-role replay floor on selection, the policy-role replay floor on admission, and authenticated expiry                                  | Unchanged; tested with an unchanged decision presented with an older index                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Concurrent publications are ordered                                      | Monotonic role versions; an equal version with a different signed body is equivocation                                                               | Unchanged; tested with identical decision bytes from two racing bodies                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Freshness                                                                | Earliest authenticated metadata expiry on the candidate, the selection and the policy                                                                | Unchanged                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| An unrelated index change invalidates the decision                       | Nothing else; this is the only additional effect of the global binding                                                                               | Removed: an addition or change of another subject leaves this decision valid, so the publisher re-signs only the changed subject's targets                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |

Only the removal row depends on the publisher: it holds when removal is a
policy-role revocation, which every reader generation honors. With that
procedure no property depends only on the global digest, so no case keeps the
conservative binding. Decision schema 1 keeps its existing behavior, including
stored admissions and selections that libraries already hold.

Schema 2 is safe only because an entry's meaning depends on nothing at index
level: the entry bytes and the contracts they name by digest are the whole
reviewed definition, and the index contributes only membership. A future index
field or `index_schema` that changes what an entry means must either be added
to the decision binding or bump the decision schema.

**Stored decisions a reader cannot interpret.** A stored admission whose exact
authenticated bytes this reader cannot parse refuses only its own subject. An
example is a newer decision schema stored by a later release before an
application rollback. The authority review that runs before every official
refresh still checks that row's digest, provenance and replay floor, then
continues with the other subjects. Bytes that fail those checks still refuse
the review. Curated hold evaluation still reads every retained receipt
strictly and fails closed. Releases before this reader stop every official
refresh on any stored decision they cannot parse.

**Rollout.** A publisher emits schema 2 only after the
[released-reader gate](design/CATALOG-DISTRIBUTION-SCALING.md#4-definitions-policy-decision-schema-2)
verifies a released build that lists `catalog.policy-decision-v2`. That build
is declared the minimum supported preview generation before the first schema-2
decision is emitted. Older previews then refuse each schema-2 decision with a
generic unknown-field parse error. They keep their last-good decisions,
selections and installs, but no further decisions reach them. Once each
stored policy's authenticated expiry passes, `require_fresh` refuses new
acquisition for that subject. Already-installed games keep launching under the
retained contract. Those previews must update the application. The cutover
re-signs every subject once at a higher `policy_revision`, which requires one
re-selection of every subject. After that, an addition or change re-signs only
that subject's policy and launch targets.

Before the first schema-2 emission, every writer that compares or emits
`decision.index_sha256` must handle schema 2. The writers are:

- `crates/portcove-release-tools/src/definition_repository/bundle.rs`
- `scripts/catalog-prepare-publication.mts`
- `scripts/catalog-publication-receipt.mts`
- `scripts/catalog-literal-launch-publication.mts`
- `scripts/n64-original-publication.mts`

The publication receipt check must also refuse a `removed` change unless that
subject already has a higher-revision revocation, so "removal is revocation" is
enforced rather than procedural.

Curated resolution freshly observes the numeric GitHub repository, release and
asset IDs, tag, peeled commit, filename, canonical asset URL and nonzero size.
They must match the accepted record. A present publisher digest must agree; an
absent digest uses the protected record's expected SHA-256. Mutable metadata
bypasses selection and HTTP caches and refuses redirects. Installation refreshes
these identities through the same opaque scope before acquiring artifact bytes,
then uses the existing shared byte verifier and policy checks at publication.
Previously returned resolutions do not confer reusable upstream freshness.

#### Preserved-location failover

The owner approved this narrow exception to fresh upstream observation for
[#1306](https://github.com/boburning/portcove/issues/1306). A curated record
with `record_version: 2` may carry one or two `preserved_locations`. Each is a
canonical `https://<host>/<owner>/<repo>/releases/download/<tag>/<file>` URL
whose file is the record's `<sha256>.asset` or its filename, and whose host the
schema-4 grant's `artifact_hosts` already authorizes. Locations are transport
only: they are excluded from the retained immutable identity, cannot widen a
grant, and never decide acceptance. Version-1 records cannot carry them.
Clients that predate version 2 refuse such a record through
`deny_unknown_fields` and keep their prior admission until it expires, so
publish version-2 records only once the supporting client is the floor.

Failover happens only when the upstream failure is classified _unavailable_
from recorded transport facts, never from message text. Unavailable means a
connect failure, a timeout, or HTTP 404/410 on repository, release, tag or
asset discovery or on the asset bytes. It also covers an accepted release or
asset that is absent from the listing by both ID and tag or name.
Authentication, authorization and rate-limit refusals (401, 403, 407, 429) and
every identity disagreement keep their existing behavior. Mid-stream resets are
not classified as unavailable. A partial match never counts as disappearance:
a moved tag, a reused asset name or a changed ID is a disagreement. A connect
failure counts as unavailable only with a concrete socket-level cause
(refused, reset, aborted, timed out, host or network unreachable). Proxy-tunnel
refusals, including 407, and TLS failures never fail over.
A failover selection carries the requested channel label for the record's
accepted release; curated records are exact per platform, so no channel
choice happens.

Order: scope freshness, retained identity and the curated artifact hold are
checked first. Then the existing upstream observation runs. When it is
unavailable, Core selects the artifact from the authenticated, fresh policy
record alone and makes no upstream request. Installation then re-observes
through the same resolver and reuses a verified cache hit first. Otherwise it
tries the upstream asset URL, then each preserved location in record order. Before every preserved
attempt Core removes private partial bytes and rechecks the hold. The scoped
anonymous client, `artifact_hosts` redirect policy, bounded transfer, bounded
SHA-256 verifier, cache retention and atomic publication are unchanged. A byte
mismatch from a preserved location refuses the install and tries no further
location. Stale or expired policy, revocation, distribution withdrawal and
lost future acceptance refuse before any preserved request.

Only an exactly qualified curated platform uses the shared `downloads/curated-v1`
byte cache; another platform's publisher-digest route remains independent. Cache
hits still refresh upstream metadata, recheck current policy and immutable
admission history, and verify a private copy against the protected size and
SHA-256 before extraction. Copying and hashing bound actual reads and writes,
including growth after a preflight size check. A cached file is never authority.
Cache copying and verification run in an awaited blocking worker. Cooperative
cancellation must join that worker before the installer cleans private staging
or reports its terminal result; interrupted cache partials retain their separate
evidence lifetime. The shared network downloader likewise drains pending Tokio
file writes before returning from cancellation or transfer failure, so a queued
write cannot outlive the transfer result and race private cleanup. The original
transfer error retains precedence; a successful transfer still propagates a drain
failure and must pass the existing size and checksum guards.

The cache uses one existing library OS lock. Retaining a new entry inventories
at most 256 entries and 8 GiB of retained bytes, including interrupted partial
copies, and refuses unexpected members or over-bound inventories. An existing
hit verifies its own bytes and path without auditing unrelated members, then
rechecks the same current scope and artifact policy before reporting retention
success. A hold admitted during hashing refuses reuse and preserves the bytes. Lock
contention or exhausted capacity permits ordinary verified acquisition without
new cache retention. Symlinks and corruption are refused and preserved.
Private `.partial-<UUID>` copies never qualify as hits; no eviction
or automatic failed-evidence cleanup is introduced. Cancellation and policy
checks precede atomic cache publication. A later installation interruption can
retain verified cache bytes without registering an installed version.

Library schema 36 retains the first immutable curated identity and admitting
policy hash under the numeric repository/asset pair, atomically with policy
admission. Changing accepted bytes, size, commit or other immutable coordinates
for that pair fails; advancing evidence or policy cannot silently repin it.
Platform and evidence references do not redefine an artifact's byte identity.
History survives policy replacement and revocation. A separately retained
admission count detects missing history before acquisition or another admission;
an exact retry cannot recreate lost rows. This structural corruption holds fresh
curated acquisition without deleting installations or granting retained Launch.
Existing retained integrity, policy and launch-assessment guards still apply.

Schema 4 can additionally carry an explicit `curated_transitions` fact with
`future_acceptance_lost` and at most 64 distinct artifact transitions. Each
transition binds a nonzero numeric asset ID and accepted SHA-256 within the
grant's numeric repository scope; its status is `revoked`,
`distribution_withdrawn` or explicitly `cleared`. Null, earlier schemas,
unknown fields/statuses and repeated asset IDs are refused. Each affected
artifact must already exist in immutable admission history and have retained
authenticated membership in that policy's namespace, stable ID and independent
authority anchor. A transition cannot accept new arbitrary bytes or exercise
another port's authority merely because it shares an upstream repository.
Membership survives omission from a later definition; a separate completeness
count detects deleted membership. Holds from scopes that independently admitted
the same immutable bytes remain applicable until each scope explicitly clears
its own observation. Future-acceptance loss also refuses new scope membership.

The policy transaction retains the full authenticated transition policy and
original provenance, up to 256 receipts of the existing 64-KiB policy/16-KiB
provenance bounds. A separate completeness count prevents a deleted receipt
from being silently renewed. Capacity exhaustion holds admission and preserves
the receipts. Exact policy-byte renewal retains its original fact receipt;
current policy freshness remains independently required. Omission, later grant
replacement or expiry cannot erase a known hold. A higher explicit `cleared`
fact changes only its own authority/scope's observation; another scope's hold
remains applicable.

Artifact revocation holds acquisition and critical retained use, including the
same verification guard consumed by managed launch and rollback. Distribution
withdrawal holds acquisition across locations and the byte cache but does not
itself revoke permitted local use. Future-acceptance loss refuses previously
unadmitted identities in that scope while leaving exact historical artifacts
under their existing authorization. Existing `publisher_revoked`, missing-scope,
changed-grant, source, integrity and execution checks are unchanged. These facts
do not delete installations, saves or configuration and do not renew authority.
Read-only integrity verification remains distinct from permission to execute.

The shared status model projects these exact artifact guards after existing
publisher, freshness and launch-baseline assessment. API schema 61 distinguishes
artifact revocation from distribution withdrawal for Desktop and CLI consumers;
retained rollback carries the exact revoked-target reason. A status observation
is advisory and execution rechecks authority under its existing operation guards.

Interrupted publication rechecks the exact artifact from the verified manifest
owned by its current phase: the private payload before publication rename and
the published payload before installation registration. Install recovery applies
acquisition holds; adoption and preparation recovery apply local-use holds
alongside their existing publisher and freshness guards. A refusal retains the
payload and operation journal without activating or registering the target.

[#315](https://github.com/boburning/portcove/issues/315) tracks production
acceptance for the lawful exact canary, cache qualification, scoped holds,
interruption and recovery, and the applicable transitions. It identifies which
operations have released-client receipts. Capability and fixture results retain
their tested scope.

### Exact managed Launch assessment format

Policy schema 3 keeps schema 2's exact managed acquisition grant and coupled
operation set and requires `decision.scoped_launch_checks: 1`. Schemas 1 and 2
refuse that field, including an explicit null. A reader that does not implement
schema 3 refuses the grant; adapter template version 1 is not evidence that a
reader supports scoped assessments. Existing schema 1/2 behavior is unchanged.

An independently authenticated companion target is
`policy/official/<stable-id>.launch.json`, under the existing independent
`official-policy` delegation and installed authority. Its dot suffix cannot
alias a valid stable ID's grant target. Acquisition is bounded by the same
64 KiB target limit, metadata transport and freshness controls. The incoming
assessment cannot provision a key, authorize its own grant or execute code.

Assessment schema 1 contains only `assessment_schema`, `namespace`, `stable_id`,
the exact current `policy_sha256`, a positive monotonic `revision`, and at most
128 `assessments`. An accepted empty collection establishes the initial baseline;
missing baseline or missing verified subject holds Launch with unknown safety
semantics, rather than inventing a failed check. Unknown fields, duplicate keys,
unknown operations or formats, malformed identities and duplicate subject/check
decisions are refused before admission.

Each assessment binds `subject`, `check_id`, `check_input_sha256`, its positive
`revision` (at most the collection revision), and `decision`. A subject names the
exact release `version`, `channel`, `platform`, `artifact` (`asset_name`, nonzero
`size`, lowercase SHA-256), and `operation: launch`. A `held` decision includes
`failure_sha256`; a `cleared` decision includes `previous_decision_sha256` and
`correction_sha256`. Check/failure/correction hashes name exact accepted inputs;
they are not optional gameplay observations. Canonical typed decision hashes
are available from the authenticated inspection for an explicit correction.
Authentication alone does not imply library admission.

Admission requires the exact currently installed schema 3 or 4 grant, matching
independent anchor/root, fresh grant and assessment metadata, and the authority
chain replay floor. An immediate transaction binds the collection revision,
individual decisions and complete retained inventory before committing the
authority floor. Equal-revision replacement and replay refuse without changing
the previous decision. Omission never removes a previous hold. Correcting one
check requires its exact currently held decision and leaves other checks active.
Fresh metadata cannot reset a lost initialized baseline or ledger; corruption
and missing initialized state refuse rather than becoming first use.

Managed Launch derives its subject from the registered installation and verified
manifest. Current accepted failures hold that exact subject before child creation
and in shared status. Unaffected subjects and acquisition operations remain
separate; manifests, grants, definitions, user pins, saves and source contracts
are not rewritten by assessment admission. Known holds survive disconnected or
expired metadata. Only a fresh independently accepted exact correction clears
them; Unknown, NotRun, a user report or a grant refresh cannot do so. An initialized
grant cannot downgrade to a managed format that ignores these decisions.

The final managed authority read and child creation share an immediate database
transaction that excludes concurrent admission. A committed hold therefore
precedes the final read or follows child creation; the guard releases before
session writes and child waiting, including on refusal. Explicit publisher
revocation retains its typed refusal even when expressed by schema 2, without
resetting the scoped ledger. A later regrant preserves recorded-identity-change
refusal for the old retained grant and cannot erase its accepted subject holds.

Controlled native fixtures acquire and install two ordinary release archives
containing the already-built host-tool probe. They check the retained manifest
subject, shared status, unaffected next-release launch, exact held-release
refusal and accepted correction followed by successful supervised launch.
Separate database contention controls prove writer exclusion, delayed actual
assessment admission and release after a refused guarded closure. These are
core/native fixture controls, not gameplay, production publication or whole
#246/#315 acceptance.

Launch-consumer fixtures use one authenticated port and the existing test-only
catalog injection; full embedded-compatible discovery remains a separate
qualified control. Late-hold acceptance runs through the public supervisor after
preparation. Controlled stored-provenance expiry and an in-process library reopen
preserve the exact hold, refuse correction while its grant is expired and permit
an unaffected verified subject. This does not establish a physical restart or
expired signed-TUF acquisition.

Library schema 35 retains assessment decisions, inventory identity and an
initialization/revision binding alongside publisher admission. Existing lifetime
leases require exclusive access for migration, preventing upgrade beneath an
older open client; older clients refuse an upgraded library on reopen. An old
reader using a separate unupgraded library cannot enforce an unseen companion
record. Qualification therefore builds the capable reader before publishing its
fixture failure/correction and keeps that reader unchanged thereafter. This
component does not claim a new CLI wire capability, automatic refresh, protected
production signing/publication, or whole #246/#315 acceptance.

Schema 35 builds on schema 34's retained-authorization interval. Signed schema-3
fixtures verify that a compatible definition correction preserves exact-subject
holds, requires a current-policy companion, and clears each hold only through its
explicit correction; narrowing and restoring authorization cannot revive an old
launch identity. A separate single-port historical-upgrade fixture retains a real
ordinary installation and player data, preserves signed admission and authority
bytes, refuses migration with live library users, and conservatively initializes
the old admission's launch floor to its current policy revision. The full
embedded-compatible two-artifact and compatible-correction journey remains a
separate control with ordinary service discovery, retained contracts and player
data. A small signed stored-admission fixture keeps the original identity and
acquisition scope through both compatible corrections and verifies rejection,
replay and idempotence without an installed-payload or embedded-discovery claim.
The six authorization change-and-restoration pairs likewise retain their complete
signed transitions. These fixtures do not establish production publication or
gameplay.

The GitHub resolver observes the numeric repository ID before release cache reuse.
Release requests still use the repository's textual name; this observation does
not claim an immutable ID-addressed route or eliminate concurrent rename races.
Scope-bound cache keys include the authority, policy and exact port definition.
Scoped metadata requests carry no ambient GitHub credential or conditional cache
validator. Checksums and ordinary artifact downloads require credential-free
HTTPS on port 443, an exact admitted host and no fragment; every redirect rechecks
the current admission, URL and explicit hop bound before following it. Artifact
digests, archive safety and executable verification remain separate controls.

Installers consume an opaque resolver proof bound to the exact release, definition
and library. A direct request cannot substitute a serialized release for that
proof. Admission is checked before staging and at publication/registration;
unfinished preparation recovery also checks its retained admission. Revocation or
missing authority/floors preserves refused journals and data. Expired metadata
holds new acquisition while verified retained launch and its save collection can
use the exact installed contract; revocation and corrupt authority still refuse.

This initial scope covers ordinary GitHub artifacts for the existing portable
Libultraship, N64Recomp, staged-source and referenced-disc workflows without bundled
runtimes. Auxiliary toolchains/runtimes, managed adoption, external registration
and restricted library portability are unsupported. No public trust-root setter,
new serialized client field or API schema increment is introduced.

`apply_definition_publisher_policy` requires the exact authenticated candidate
for availability; a `revoked` decision needs no definition candidate. Library
schema 33 stores bounded independent authority and policy admissions. One
immediate transaction updates the authority-wide TUF chain replay floor, the
per-grant revision and exact-byte identity, and the existing publisher status.
Lower metadata or grant versions and equal-version replacement are refused.
An exact retry is idempotent; failure preserves the previous grant and replay
floor. Assessment, selection and runtime loading recheck the installed exact scope
and freshness, including policy changes between assessment and consumption. Runtime
cache validity ends at the earlier definition or policy expiration. An admitted
authority cannot revert to an empty replay floor; advancing another identity does
not invalidate its still-current exact grants. Adoption also checks Install
eligibility before staging and publication, so availability cannot manufacture a
retained lifecycle admission. Existing retained
contracts and independently admitted historical use keep their separate rules;
known revocation remains a refusal.
Uncommitted installation/adoption recovery rechecks the exact manifest-bound
definition before publishing staged bytes and before registering published bytes.
A refused operation keeps its journal and recovery evidence; the current fallback
catalog cannot authorize its retained definition. Committed cleanup remains distinct.

Disposable authority and HTTP/native fixtures exercise this component in isolation.
The [current production catalog publisher](RELEASING.md#current-release-process)
and [workflow](../.github/workflows/catalog-publish.yml) describe today's
isolated role signing, guarded publication and readback.

**Historical controller design.** The following account records the earlier
protected-controller design for #246. It used distinct checks and review under Protect
main ruleset 22155633, including its zero approval count. That rule supplies
routine merge authority, not signing authority. A separately authorized trusted
controller runs from a pinned protected revision and accepts inert candidate data.
It binds exact source/tree, definition/contracts, artifacts/digests, grant/template
policy, trusted test harness, check results/run attempts and review evidence.
Revalidate current scope and exact bytes immediately before signing/publication.
Builds/tests have no production secrets; the signer never executes candidate
scripts, local actions, binaries or instructions. Upstream observation in #398
has no signing, acceptance or trust-grant authority.

Catalog maintenance uses the existing isolated protection observer to read the
coordinator, protection-observer, four catalog-role and Pages environments.
It collects complete deployment-policy pages twice within its original finite
request/time budget and refuses changed or incomplete observations. The
authenticated consumer requires exactly the original admitted controller tag
in all seven environments, with administrator bypass disabled and no manual
reviewer, wait timer, branch wildcard or additional deployment route. Missing
privileged fields remain unknown and hold execution. Application-only admission,
classification, signing and native environments are not catalog prerequisites.
This check preserves the separate pause-writer policy and establishes no key
custody, semantic acceptance or signing permission. Changed observer source must
receive its own reviewed immutable ref/configuration; an earlier frozen tag is
never moved to make it appear qualified.

The controller serializes revisions, makes retries idempotent, publishes immutable
targets before signed snapshot/timestamp metadata, and independently reads back
the full published chain. A new definition, next artifact and safe correction
must each reach an already-built client with zero routine owner action in the
accepted scope. New authority/capability remains an explicit scoped escalation,
not a mandatory queue for ordinary data. Provisioning is not authorized here.

#268 uses the same core parser, validators, retained contracts and operation
eligibility. Local/community definitions have explicit namespaced identity and
provenance. Loading requires consent to that source and exact scope; it grants no
automatic execution or arbitrary script capability. They cannot shadow official
IDs, seize an install, merge saves or win conflicts by display name. An explicit
conflict/migration decision is needed to change an install's source. Unknown or
unsupported management operations remain unavailable with stable reasons; launch
integration does not imply full lifecycle management or sandbox confinement.

## Managed publication tooling

`portcove --json catalog inspect-definition-publication DIRECTORY` inspects an
inert prepared bundle without opening preferences or a Library. The directory
contains `definitions/index.json`, exactly its `sha256/*.json` content, and the
corresponding `policy/official/<stable_id>.json` plus required `.launch.json`
records. Core reuses the definition, capability, publisher and launch parsers;
missing, extra, changed, linked or unsupported content refuses. The bounds are
16,385 files and 32 MiB in total, with 16 MiB indexed projection leaves, 4 MiB indexes and individual
definition entries, and 64 KiB policy records. Its exact file/definition manifest grants no semantic or publisher
acceptance. An empty index is bootstrap preparation, not a delivered definition.

The maintained release inspector requires the fixed API 100 machine envelope
for publication report schema 1. The CLI keeps that response version when its
general API version advances. Inspection validates the exact envelope and report
against the input bytes and keeps the result in the same process. It refuses
unexpected versions and reflected authority.

The release tool provides `sign-offline-definition-targets CONFIG`,
`sign-definition-role ROLE CONFIG` and `assemble-definition-repository CONFIG`.
Catalog Root and offline Targets remain separate from application authority.
Online roles are `official-definitions`, `official-policy`, `snapshot` and
`timestamp`; each signing invocation reads only its one appointed private key.
Keyless assembly uses Tough to authenticate the exact public closure, preserving
immutable history and semantic revision floors. It cannot appoint a publisher or
replace protected acceptance. Version strings in the public tool report preserve
positive u64 identities without JavaScript numeric conversion.

The existing coordinator models a catalog publication as its own bounded subject,
without allocating an application version. Both publishers use the same complete
site and pending-effect owner: a global site cursor advances with one component's
metadata, while the other component's publication provenance remains intact.
Schema 2 site markers name separate application/catalog roots; legacy app markers
remain readable. A marker or byte digest is not a TUF verifier. Actual callers
must authenticate the prior complete site and preserve both histories before the
sole Pages writer. The site's 6,000-file / 256 MiB bound remains independent of
producer and historical-repository bounds. Protected configuration, admission,
source/producer binding and the live controller integration remain required.

Since 2026-11-15 the bundle below is published by
[`catalog-publish.yml`](../.github/workflows/catalog-publish.yml), described in
[Catalog publication](RELEASING.md#current-release-process). The coordinator,
review and journal steps described in the rest of this section are retired.

### Prepare one generated definition

`node scripts/catalog-prepare-publication.mts project --catalog CATALOG --port ID
--projection-template TEMPLATE --validator CORE_CLI` writes Core’s canonical typed
projection to standard output. Use the independently reviewed generated operational
catalog and a CLI that supports `catalog canonical-definition-projection`. The
template supplies the existing projection contract schema and reviewed catalog
source graph, with `representation` set to `catalog_projection` and an empty
`catalog.ports` array. The tool inserts the exact matching managed record. A
listing without an operational definition cannot supply this input.

Use `prepare` with the same inputs and `--prior PRIOR_BUNDLE --reviewed
REVIEW_DIRECTORY --output-parent LOCAL_DIRECTORY` after
the request, index, typed definition entry, policy and applicable launch
records have been independently reviewed. The review directory contains the
existing `request.json` and `bundle/` layout. A newly generated projection
must match the indexed digest exactly. A semantically identical projection
already in the baseline retains its original bytes and digest. Supply
`--projection-producer CORE_CLI` when the frozen released `--validator`
supports bundle inspection but predates canonical projection output. The bridge
fingerprints each executable and sends the completed bundle to the validator.

The index hash binds every retained managed policy. Adding an entry therefore
requires reviewed policy revisions and matching launch records for the other
entries. Their definition content, grant scope and launch assessments remain
intact. Old bindings, equal-revision replacement and missing review files
refuse. The tool runs the existing inert Core inspector on the supplied prior
bundle and candidate before it returns a new local `request.json` and `bundle/`
directory. Its receipt records the exact inputs and output digests with authority
`none`. The protected publisher still establishes the authenticated baseline,
revision floors, signing and public delivery through the existing workflow.

A new reviewed forge subject uses a schema-3 projection template with the exact
`reviewed_forge` selector. Its reviewed indexed entry declares schema 4 and
`release.reviewed-forge-v1`. Supply the separate schema-5 acquisition policy
bytes for the exact selector, entry and complete index. This preparation refuses
a subject already in the embedded operational catalog or prior managed bundle.
A schema-5 policy has no launch record. The tool checks the supplied decision
and preserves its bytes. Provider observations supply no acquisition authority.
The authenticated publication review and released-reader gate still determine
when a first activation can proceed.

### Prepare a literal launch declaration transition

Use the exact current authenticated bundle as `PRIOR`. The candidate changes
only the representation of an existing nonempty launch argument list. Asset
hints, archive layout, runtime executable, data roots, provider scope and
player-forwarded arguments remain the same. The tool refuses a subject whose
launch would change: one with managed initialization, an external profile
policy, a runtime data policy, managed shared preferences, a bundled runtime,
a managed build or a player-prepared runtime, since Core reads or replaces the
static argument list for those declarations. Run the following from the repository with a validated
capable Core CLI and an existing private output directory.

```sh
node scripts/catalog-literal-launch-publication.mts draft --prior "$PRIOR" --port "$PORT" > "$OUT/draft.json"
"$CORE_CLI" --json catalog canonical-definition-projection "$OUT/draft.json" |
  jq -jr 'if .ok then .data else error(.error.message) end' > "$OUT/typed.json"
node scripts/catalog-literal-launch-publication.mts bind --prior "$PRIOR" --port "$PORT"   --projection "$OUT/typed.json" --feature native.package-layouts-v1 --output-parent "$OUT"
```

Repeat `--feature` for every other named feature the current entry needs.
Dungeon Crawl Stone Soup requires only the package layout feature alongside
the new named feature, which the authoring command adds. The Resurrection of
Evil DUDE entry has an external profile policy whose validator requires its
exact static argument list, so the tool refuses it. Recheck the published
index and its selected definition before using these feature lists.

The generated request and bundle are keyless review inputs. For normal
`catalog-prepare-publication.mts prepare`, extract the proposed `catalog` from
the typed projection for `--catalog`, and use the same projection with an
empty `catalog.ports` array for `--projection-template`. Supply the generated
directory as `--reviewed` only after independent review of all bindings. The
existing Core inspector and protected workflow own qualification and signing.
Release and verify the capable reader before this publication step.

Reopen both affected platforms and the retained old installation on the
same released capable binary. Check the previous released reader with the old
bundle, the staged successor and the forward rollback. A refused successor is
expected on the older reader. A rollback must publish a newer index/entry and
rebound policy with the original projection bytes, rather than replaying a
lower revision. Once a transition has been published, take a new authenticated
bundle as `CURRENT`, then prepare its rollback with:

```sh
node scripts/catalog-literal-launch-publication.mts rollback --prior "$CURRENT"   --baseline "$PRIOR" --port "$PORT" --output-parent "$OUT"
```

Run the same independent review and protected publication procedure for the
rollback candidate. Keep the baseline and rollback receipts available to the
unchanged-client evidence for [#246](https://github.com/boburning/portcove/issues/246).

### Stage an observed N64 original-input amendment

Use `catalog-prepare-publication.mts project --port ID --prior PRIOR_BUNDLE
--original-input-checkpoint CHECKPOINT --observer-cli OBSERVER_CORE --validator CORE_CLI` with the complete
configured observer checkpoint and the retained official managed bundle.
The same inputs work with `prepare`, plus the existing
`--reviewed REVIEW_DIRECTORY --output-parent LOCAL_DIRECTORY` options. Both
commands derive the amendment from the current checkout's authored catalog,
observer selection and reviewed package receipts. The source completion must
cover the current scope and remain fresh under the configured observer policy.
Supply the exact Core binary used by the observation. Preparation fingerprints it
and reuses its normalized definition inspection over the current catalog and
listing files to reproduce the collector's scope binding.
The Core producer validates
the resulting projection, and the existing prepare step inspects the complete
prior and proposed bundles.

The amendment requires an existing official schema-4 managed grant. Every
effective package must match the retained curated repository, release, commit,
platform, digest and reviewed runtime layout. Every retained platform needs
curated coverage. Shared packages need evidence for every applicable platform.
The candidate preserves the port,
older input bindings, publisher grant, launch assessments, and the full
existing capability range. The prior minimum must already require capability
10 for an informational original or 11 for an enforced legacy contract.
Preparation holds while the existing range admits an older reader. The existing protected publisher authenticates the
prior publication and controls signing. New curated identities remain on the
independent acquisition admission route.

This preparation mode is opt-in and the scheduled publisher does not invoke it.
The current managed index has one N64 definition, Chameleon Twist JP
Recompiled, with an independently accepted Windows v0.1 archive and a
capability-1 ceiling. Its authored catalog row is descriptive, so the configured
observer supplies no operational original-file fact for that port. Harvest Moon
64 Recompiled has checked input receipts
for its managed selections, but has no entry in the official managed bundle.
Neither supplies an eligible publication candidate for this mode.

### Historical coordinator

The automatic catalog authoring boundary is the fixed inert source subtree
`release/catalog-publication/`: strict `request.json` plus `bundle/` containing
the managed index, checksum-addressed definitions and official policy/launch
records. This is separate from the compiled catalog. The existing coordinator
freezes exact raw Git inputs, actual Core projection, accumulated changes from
the accepted catalog baseline and current component/site identities. The catalog
source readers reconstruct every entry of a complete Git tree and refuse
truncated or mismatched trees. The count bound is GitHub's 100,000-entry
recursive-tree completeness limit; in practice each reader's response byte
bound (8 MiB for application sources, 16 MiB for catalog sources) binds first. Ancestry comparison stays bounded by commit
distance from the accepted baseline (2,048 commits; 3,200 for application
sources), matching the sandboxed history depth. This is an accepted limit (owner
decision, November 22, 2026): release regularly, and revisit it only if a release
approaches that distance. Its neutral
request is consumed by the selected independent whole-opportunity producer;
parser success or persistence does not establish acceptance. Negative results
retain the actual authenticated Check and bounded repair history in the same
journal. An unchanged accepted subtree does not require another review solely
because unrelated main commits arrived.

Four independently isolated catalog online roles feed keyless Tough assembly
and the same complete-site deployment owner as application publication. Recovery
verifies existing public bytes against the original intent and attested roles;
it does not remint clocks or repeat publication. See the dated
[controller connection receipt](qualification/slice4-catalog-controller-connection-2026-10-21.md)
for reviewed implementation and the remaining provisioning/public acceptance.

## Verification boundary

The design fixtures cover decision outcomes, independent evidence dimensions,
unknown semantics, content replacement, source requirements, retained use and
revocation. Core's existing exact-input, archive, runtime, persistence and signed
catalog tests remain required. #397 adds the unchanged-client/new-definition
execution, complete catalog migration and exact retained-content transactions;
#246 adds protected publication refusal/recovery tests and the three end-to-end
delivery cases. Physical/gameplay evidence is required only for a claim that
intrinsically depends on it. The design can be reviewed independently of production
credentials or per-game physical testing.

The #397 client acceptance is executable across the existing test layers. The
authenticated `selected_post_client_definition_loads_as_the_active_catalog`
fixture publishes a definition absent from the embedded client, preserves every
embedded port exactly, retains its complete bytes and admission identity, then
loads the new port through `PortcoveService` with an eligible install assessment.
Unsupported siblings and unknown safety semantics have separate isolation tests.
`authenticated_admission_survives_staging_rollback_activation_and_refresh`
exercises installed, staged and previous format-3 retention through the shared
lifecycle and preserves version-owned settings.
`authenticated_adoption_retains_exact_definition_and_publisher_identity` runs
the real adoption path and verifies its retained port definition and publisher
admission identity after the active catalog changes. The operation assessment
matrix distinguishes stale install/preparation, permitted retained launch, local
integrity failure and explicit revocation. Selection interruption, replay and
policy-change tests prove atomic retry and recovery without consuming an invalid
floor. CLI status calls core directly, while
`desktop_statuses_are_the_exact_core_results` proves the Tauri adapter returns the
same `PortStatus` documents without establishing its own eligibility result.

These tests establish client loading and retained lifecycle behavior without
production credentials. Automatic unchanged-client publication, signed readback
and production refusal/recovery remain #246 acceptance and do not belong to the
client implementation boundary.

The existing compiled adapter-conformance route consumes the signed managed
ordinary-release fixture. It builds and hashes the fixture-capable CLI and Desktop
once before the journey. After fixture authority installation and before policy
admission or definition selection, the same CLI must refuse both `catalog show`
and `installation plan` for the absent independent ID with `not_found`, without
provider requests, activities, installs or catalog/selection changes. It then
starts those same binaries in fresh sessions after the new definition, both owned
artifact acquisitions and compatible corrections. Each owned consumer has a finite
60-second test-harness wait, followed by kill and positive reap on failure before
output cleanup; product deadlines and the lifecycle assertions remain unchanged.
The CLI uses canonical reviewed first-install authority for v1 and reviewed update
authority for v2. Its hidden qualification-only update commands forward Core's
existing plan fingerprint, explicit confirmation, activation and one-use authorization
checks. They do not change the ordinary CLI update command. The fixture records the
exact reviewed releases, digests, install records and selected definition identities.
Complete status documents must equal Core and each other; CLI `catalog show` must
return corrected content. Desktop evidence remains its actual status projection.

The CLI's nondefault `qualification-fixtures` feature forwards Core's existing fixture
feature. Its explicit origin and library flags bind the provider to a canonical literal
loopback HTTP origin and the exact fixture library; malformed, nonloopback and
mismatched bindings refuse before ordinary-origin fallback or provider requests.
Only independently admitted managed scopes can acquire fixture artifacts. The
provider starts anonymous without loading ambient credentials. Default builds reject
these flags and hidden update commands. This route does not alter publisher policy,
trust roots, grant checks, serialization or production provider selection.

Explicit qualification-provider invocations also refuse nonempty `HTTP_PROXY`,
`HTTPS_PROXY` or `ALL_PROXY` environment variables, case-insensitively, before
preferences, library opening, provider construction or requests. `NO_PROXY` does
not waive this conservative refusal. Values are neither printed nor changed;
ordinary invocations preserve their existing proxy behavior. This keeps the
synthetic fixture CLI route isolated without changing production networking.

Stale plans, digest mismatch and redirects outside the bound origin must refuse
without changing selected definitions or retained installation bytes and records.
Authenticated authorization narrowing and restoration cannot revive retained Launch
permission. Existing revoke and invalid-manifest cases remain. Consumer digests stay
unchanged through all phases. The opt-in fixture seam uses canonical policy admission
and selection; it adds no production trust setter or publisher authority.

The separate opt-in compiled CLI acquisition test exercises this component on hosts
without a Desktop SDK. Its report explicitly records that Desktop projection was
not executed; it cannot satisfy the combined adapter-conformance gate. Combined
evidence requires both actual compiled consumers. These fixtures demonstrate
reviewed acquisition of inert loopback artifacts and unchanged-client correction
consumption, without executing any fixture payload. They do not establish a real
production feed, installed GUI behavior, automatic protected publication or native
platform qualification. #246/#534 retain production custody, publication readback,
zero routine owner intervention and operation-delivery acceptance.

## Descriptive directory delivery

A capable reader can refresh `policy/official/catalog.listings.json` in the same
catalog-specific TUF repository. This fixed target uses the independent
`official-policy` delegation and the already installed compiled catalog anchor.
It never installs a managed publisher policy or adds a `PortDefinition`. Network
locations select transport only; they cannot select a trust root. The application
updater, catalog role keys, delegated paths and protected production activation
remain separate and unchanged.

The strict UTF-8 target has `listing_delivery_schema: 1`, a positive safe-integer
`revision`, `withdrawn_ids` and a `directory` containing the existing format-1 or
format-2 `CatalogListingDocument`; `download_block_reason` requires format 2.
The legacy target is bounded to 8 MiB and each listing
uses the existing descriptive validator. The current reader charges each
listing and withdrawal against one measured working-memory element budget per
admission (about 10,400 listings or 616,000 withdrawals); released readers
instead refuse more than 10,000 of either, which the publisher keeps honoring. Unknown fields, duplicate JSON keys, duplicate IDs, conflicting
withdrawals, unsafe links and operational fields are rejected. Setup instructions
and IGDB artwork mappings remain inert descriptions; acquisition, user-selected
execution consent and managed installation retain their existing boundaries.

The compact target uses the same delegation and an 8 MiB authenticated carrier.
A compatible reader verifies the complete decoded digest and accepts up to 32 MiB
of decoded directory data. Compact parsing checks each record separately and
accepts up to 1 MiB per record. Records and withdrawals are charged against the
element budget while they are parsed (released readers: 10,000 each). See
[Reader generations](SIGNED-CATALOG.md#reader-generations). Admission and
local readback keep the same decoded bounds and retain the transport identity.

Ordinary preparation and publication carry complete authored listings, including
acquisition restrictions; package observations and metadata enrichment cannot
resolve a condition. A reviewed Git-authored resolution may remove it in a newer
authenticated snapshot. The reader retains snapshot replacement semantics rather
than making an older restriction an additional policy authority.

Compact preparation projects every canonical listing except explicit withdrawals
and includes the applicable observations. An optional observer candidate that
fails Core validation is excluded and reported, and its row keeps its prior
signed observation. Legacy preparation instead drops every candidate when Core
refuses the set. Capacity exhaustion fails preparation and leaves the last-good
publication in place. Existing legacy readers keep their separately
authenticated 8 MiB target.

Core atomically retains the exact target bytes and authenticated metadata
provenance with the shared installed-authority replay floor. Lower metadata or
feed revisions and changed bytes at an equal feed revision are refused. A newer
metadata version can renew identical target bytes. Acquisition, validation or
cancellation before admission leaves the accepted directory intact. Each service
captures one coherent catalog snapshot; a fresh service sees an admitted refresh.

The selected directory overlays bundled and accepted managed presentation by
stable ID, then orders records by ID. Omitted remote-only records disappear when
the snapshot is replaced. Omitted bundled records remain available. Explicit
withdrawals remove descriptive-only bundled records; managed definitions and
retained runtime contracts remain available through their owning projections.
No previous remote snapshot is automatically restored after a withdrawal.
Local artwork overrides remain higher priority than corrected remote artwork.
Existing external registrations and pending setups retain their captured listing
identity independently of catalog availability.

Cached selected data works offline until its authenticated expiry. Expired,
corrupt or no-longer-authorized cached data falls back to the bundled directory;
the retained revision/replay floor is not lowered. Status exposes the actual
selection, revision, target and authority digests, expiry, counts, withdrawals
and fallback reason. An expired tombstone is not an indefinite new authority over
the bundled fallback. Desktop refreshes the official directory shortly after
startup and about daily unless the player turned automatic updates off; see
[normal official-catalog setup](#exact-definition-availability-policy). There is
no unsigned GitHub JSON fallback.

The existing target can carry listing format8 for supported GitLab descriptive
observations. Exact native tag identities use the existing project/tag reference; GitHub numeric
IDs retain their shape, and older incapable readers refuse the directory while
retaining their last-good selection. This is data compatibility, not a publisher
grant or permission to acquire or execute a package.

Listing format 12 adds optional implementation methods and shared dependencies.
Earlier-format exports omit that inert envelope while preserving setup facts and
acquisition restrictions. A format-12 publication needs compatible reader coverage;
this implementation does not authorize a protected publication or change its keys.

Listing format 13 carries typed IGDB backgrounds and screenshots. It has the
same reader coverage requirement. Exports up to format 12 retain other artwork,
setup facts and acquisition restrictions. The operational catalog schema and
retained runtime contracts continue to carry their existing media.
The observer's managed format-11 delivery keeps its existing reader window.
When that older overlay cannot express a bundled typed scene, a newer reader
keeps the scene only if the project and original-game scope still match and
the combined media passes admission. A format-13 replacement can withdraw it.

Listing format 14 can bind an original edition to a reviewed Core source
identity. A binding names the exact source game, variant and representation.
It is descriptive and applies only to current data verified with exact identity.
Exports through format 13 retain the original editions and omit these bindings.
The strict operational catalog does not carry the bindings.
Both signed carriers use the same directory field rules. An older overlay
keeps bundled bindings only for the same project and original description.
A format-14 replacement can remove those bindings. Carrier support and format
support are advertised separately, so compact transport alone does not
establish format-14 compatibility.

Listing format 15 carries typed [acquisition restrictions](CATALOG.md#acquisition-restrictions).
Its `download_block_reason` must equal the projection of those restrictions, so
a format-14 reader keeps enforcing at least the same download hold, and exports
up to format 14 omit `restrictions` and keep that string. Signed listing
delivery stays at format 11: the observer's projection accepts the format-15
canonical directory as input and still publishes Core's format-11 export. A
delivered listing that repeats the current string for the same project and
game keeps the reader's typed restrictions; any other delivered value replaces
them with a whole-listing download hold, or clears them. Publishing a format-15
signed target is a later, separately gated change.

Managed acquisition holds keep their delivered `managed_acquisition_hold`
form; Core normalizes it to typed decisions when it loads, and the definition
loader accepts a selected definition only when it keeps or adds restriction. A
typed definition field is not deliverable yet. It needs a reader gate that
older applications refuse, planned as a named definition feature under
definition schema 4 once [#8496](https://github.com/boburning/portcove/pull/8496)
lands; until then authoring emits only the legacy hold.

Listing formats 9 (first-listed dates) and 10 (funding links) follow the same rule.
A delivered directory declares one format for the whole snapshot, so publishing at
format 10 stops listing updates for every reader that understands at most format 9:
such a reader refuses the new target and keeps its last accepted directory (or its
bundled one) until its application is updated. A reader at format 10 accepts a
format-9 snapshot; the snapshot replaces its own records by ID, so a record it
delivers without links shows none, while bundled records it omits keep theirs.
Which format a publication uses is a publication decision; this contract does not
change it. `catalog inspect-listings --path listings.json --format-version 9`
omits funding links from a supplied directory eligible for format 9. A directory
containing immutable GitHub repository identities requires format 17 or later.

CLI `catalog listing-refresh --metadata-base-url <https-base>
--targets-base-url <https-base>` performs an explicit refresh under the installed
authority. `catalog listing-status` reports its selection. Tauri delegates the
same operations to Core; settings exposes the automatic-update choice and the
manual refresh, and existing catalog and artwork projections display the resulting
data after a workspace reload. The CLI listing refresh still requires an installed
authority; the CLI does not install the compiled anchor or schedule refreshes.
Real production configuration remains with its existing owner.

Publication inspection schema 2 includes a separately bound listing summary
(target, revision, exact digest and listing/withdrawal counts). The
existing source acquisition, complete-opportunity classification/review, release
tool and policy-role signing route carry it; schema 1 remains byte-compatible
when the target is absent. Listing publication requires the explicit
`official-catalog-listings-v2` compatibility declaration. This supplies no
semantic acceptance or activation authority by itself.

Readers without this new target reader can continue using their existing
repository targets. They need one bootstrap application release to consume
listing delivery; later compatible listing/artwork changes need no executable
build. Library migration 40 makes older executables refuse a newer library
rather than silently lose its selection/replay state. Fixture tests establish
engineering behavior only. #534's actual configured protected publication and
public/native unchanged-binary evidence remain prerequisites to production;
this descriptive milestone does not close #246 or qualify #144's real artifacts.

The controller also requires an explicit source-bound `catalog.descriptive_directory`
appointment with exactly `listing_delivery_schema: 1` and
`target: "policy/official/catalog.listings.json"`. Existing title-limited
`publisher_scope` grants do not authorize this target. A descriptive-only
appointment may use an empty managed scope. No configuration or production
appointment is installed by the reader implementation; #534 retains that protected
setup/activation boundary. Existing infrastructure and Chameleon decisions remain
in effect at their granted scope. Frozen review, preflight, context transfer and
retained readback allow up to 8 MiB only for this exact target and its
content-addressed historical copies; unrelated per-file and aggregate limits
remain in effect.

These are per-file limits, not guaranteed complete-publication capacity. The
unchanged fixed-reader session permits 8 MiB of output in total, including
manifest, encoded current/prior content and changed-source evidence. Attempts
that exhaust that budget refuse complete review and remain held. The transport
fixture exercises a 2 MiB current directory and retained prior copy; it supplies
no actual semantic-review acceptance or production qualification.

### Optional original-file recognition

An indexed projection with `variant_list_recognition_only` binds that
observation to the selected definition and its exact release and artifact.
Libultraship portable version 7 and N64 recomp portable version 9 read the
flag. Existing engine versions retain their original behavior. A definition
that carries the flag declares the applicable capability floor. Older readers
can then decline the definition before using the projection, while supported
readers keep ordinary original-file admission and execution checks.

### Exact N64 Recomp original input

A game source contract can carry `n64_recomp_inputs_v1` for an upstream
N64 Recomp runtime that uses the supported normalized ROM check. Each binding
names the release ref, artifact SHA-256, native game ID and expected XXH3-64.
The native game ID must name the definition's normalized runtime file. The
contract cites upstream support evidence. Indexed projections carrying these
bindings require N64 recomp portable version 10 for the selected definition.

A definition that adds release inputs to an enforced legacy contract requires
N64 recomp portable version 11. Keep the existing accepted variants in the
profile and contract. A file matching one of the profile's published runtime
inputs can be registered as an original. Portcove checks the selected release
and artifact before using that file. A release without an exact binding still
requires an edition in its legacy list. Every port using the migrated profile
must be an N64 Recomp port with an enforced legacy game contract.

The matching release and artifact select the requirement during managed
installation, activation, rollback and launch. Core checks the selected
registration's storage and content identities and compares the upstream digest
after N64 padding and byte-order normalization. Before launch, Core also checks
that the runtime file matches the normalized original's SHA-256 and size. A
bound release needs a checked original. A binding for a different release or
artifact supplies no compatibility verdict. A literal value in upstream source
needs evidence of the applicable runtime check before it can become a binding.
Existing registrations remain available as exact local instances. When the
default no longer fits a retained build, Portcove can recheck a unique matching
saved instance within its bounded lookup. A selected setup with an exact
original binding keeps that original.

### Native mod loader bindings

Indexed definition schema 3 carries the reviewed `mod_loader` declaration.
The entry retains the ordinary requirements for its adapter and other fields.
Existing reader versions continue to reject unrecognized entry schemas, and
legacy signed catalog envelopes cannot appoint a loader.

A binding declares a versioned engine, GitHub release repository, minimum
stable release, applicable platforms, and native settings file. N64 Recomp also
declares the native game. Each loader platform needs executable hints. For the
Libultraship and N64 Recomp contracts, both the `mods` directory and settings
file must be persistent paths, and the reviewed artifact fields below are
refused. Core requires the exact retained installation to match before enabling
managed mods. A stable successor in the declared release series uses the same
loader.

The `daggerfall-unity-data` version 1 contract admits data-only `.dfmod`
bundles for a NativePortable GitHub release. The definition must require
NativePortable capability 41 or later; older readers cannot interpret the
binding. The settings file is `PortableAppdata/Mods/GameData/Mods.json`. The
persistent paths must include `DaggerfallUnity_Data/StreamingAssets/Mods`,
`Portable.txt` and `PortableAppdata`, and may add only
`DaggerfallUnity_Data/StreamingAssets/GameFiles`. The definition declares no
runtime data policy, file patterns or runtime-mutable paths. Each loader
platform needs one executable hint, a Windows `.exe` or Linux `.x86_64` player,
and a reviewed package layout. Portcove does not create `Portable.txt`; the
player's marker is collected from and restored to the active runtime like the
other declared paths.

The binding adds three reviewed facts:

- `reviewed_artifacts` names one release tag and exact ZIP identity (asset
  name, size and SHA-256) for every loader platform. The tag must be in the
  minimum release's major series and no older than the minimum.
- `reviewed_payload_sha256` optionally records, per loader platform, the
  digest of the sorted path, size and SHA-256 rows of the reviewed immutable
  payload.
- `reviewed_repository_id` is the numeric GitHub repository ID. A payload
  digest requires it.

An installation matching a reviewed artifact exactly uses the loader after its
retained files verify. Another release identity can reuse the review only when
its manifest records the same platform, the declared repository and numeric
repository ID, and the installed tag. The installed release must be in the
minimum release's major series and no older than the minimum. Its immutable
payload rows must produce the reviewed digest. The package's shipped mutable roots must also have the
reviewed shape: no `Portable.txt` or `PortableAppdata`, and only the stock
`readme.txt` in `Mods` and `GameFiles`. This comparison grants no new download
or code-execution authority.

Core deploys reviewed bundles only into
`DaggerfallUnity_Data/StreamingAssets/Mods` under the exact retained runtime.
It stages each file in a private directory beside `Mods`, outside Unity's
recursive scan, and publishes it by rename only. A mount boundary fails closed
instead of copying into `Mods`. Removal and replacement require the live file
to match the recorded package. Files the setup does not own, or owned files
that changed, hold the deployment and stay in place for review.

The authored Shipwright and Zelda 64: Recompiled bindings match the existing
native settings and platform contracts. Historical definitions keep their
loader interpretation. Indexed successors preserve the established loader
and native settings so interrupted writes can resume with the same facts.

2 Ship 2 Harkinian 5.0.1 uses `2ship2harkinian.json` and stores the names
without extensions in the `gSettings.EnabledMods` list. Its build enables OTR
and O2R support, and the pinned archive manager gives the last archive
priority. The binding covers the declared managed Windows and Linux targets.
[2Ship mod menu](https://github.com/2ship2harkinian/2ship2harkinian/blob/8a24047fbce8915993804e7819f4df4fa591551f/mm/2s2h/Enhancements/ModMenu/ModMenu.cpp)
[2Ship build flags](https://github.com/2ship2harkinian/2ship2harkinian/blob/8a24047fbce8915993804e7819f4df4fa591551f/CMakeLists.txt)
[Pinned archive manager](https://github.com/kenix3/libultraship/blob/7cb10226e7875ec48ceec2f841d00afd84eef964/src/ship/resource/archive/ArchiveManager.cpp)

Banjo: Recompiled v1.0.2 identifies its native game as `bk` and registers its
application configuration root. Its pinned N64ModernRuntime scans that root's
`mods` directory for NRM packages and reads `enabled_mods` and `mod_order`
from `mods.json`. This establishes the source contract for local NRM packages
on its declared managed platforms. The binding supplies no provider scope or
texture-pack support.
[Banjo v1.0.2 source](https://github.com/BanjoRecomp/BanjoRecomp/blob/ec859632cfa584e2272d32e46051543429a2baf4/src/main/main.cpp)
[Pinned native list implementation](https://github.com/N64Recomp/N64ModernRuntime/blob/ca568b6ad79b9029d14077f0c3ffa757727c5559/librecomp/src/mods.cpp)
[Pinned configuration paths](https://github.com/N64Recomp/N64ModernRuntime/blob/ca568b6ad79b9029d14077f0c3ffa757727c5559/librecomp/src/recomp.cpp)

### Reviewed mod provider bindings

An indexed definition can carry one exact GameBanana game ID and one
Thunderstore community under `mod_provider_bindings`. The port must already
have a reviewed mod loader. Indexed Libultraship and N64 recomp bindings
require template versions 6 and 8 respectively. Legacy signed catalog
envelopes cannot appoint a binding. Before an indexed scope is adopted, an
omitted field keeps the historical scopes recorded in
`crates/portcove-core/catalog/legacy-mod-provider-bindings.json`. That file
records the exact scopes used by older libraries and recipes. Author new or
updated scopes through `mod_provider_bindings`.
An explicit empty list withdraws the provider choices. The library records
which ports have adopted explicit scopes. If that selection expires, is
revoked or is replaced by another port, its historical provider is held until
a fresh authenticated definition appoints an exact scope. Shared profile writes
require library schema 69 or newer. Recipes carrying an explicit scope use
format 4.

When multiple providers are available, select the provider before requesting
a project or planning an install. Desktop offers the choices and the CLI
accepts `--provider`. Core project responses and CLI details include provider
files for inspection. Core offers file review where the port definition and
host platform have a compatible loader. A plan still checks the exact retained
runtime and acquired bytes. A plan or installed reference for a new scope carries its
exact binding. A historical reference with no binding resolves only to its
original recorded scope. Install, update and recipe replay refuse a changed
scope.

Keep newly authored scopes out of public projections until the matching
reader and profile writer are available to the clients using those scopes.

### Catalog-declared mod sources

`port.mod_sources` declares link-out, browse and inspect mod sources. The
[catalog contract](CATALOG.md#declare-mod-sources) lists the kinds, their
authority ceilings and address rules. An indexed entry that carries a
non-empty list must use definition schema 4 and name `mods.sources-v1`. A
schema 1 through 3 entry that carries one is refused. The projection may not
place sources on a sibling port. Legacy signed catalog envelopes cannot
appoint or withdraw a source. They keep the baseline catalog's declaration.

Readers check compatibility per definition:

- A reader without `mods.sources-v1` refuses only the definition that names
  it, as needing a newer engine. Other definitions in the same snapshot stay
  usable. That client keeps its current version of the port, including its
  built-in sources, and receives no newer revision of that port until it
  upgrades.
- A reader with the feature refuses a definition whose source has an unknown
  kind, authority or field. A new kind or authority needs a new feature name.
- A source with an empty `platforms` list must be an external website and
  also name `mods.platform-independent-portals-v1` in the definition's
  required features. Older clients keep their current definition for that port.
- Definitions without `mod_sources` keep their existing schema and remain
  readable by older clients.

No published definition carries `mod_sources` yet. Publish one only with
separate approval, one low-risk port first. Publishing a widely installed port
with sources stops older clients' updates for that port until they upgrade.
Publishing it without sources removes the sources for upgraded clients.
