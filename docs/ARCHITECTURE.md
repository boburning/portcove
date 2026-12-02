# Architecture

Before you change code, [find the owning boundary](#find-the-owning-boundary).
Then read the section for that part of the system. Core owns rules that must
persist. Adapters expose the results to the interface. Check the scope of each
dated result. The issue records what the work must achieve.

Library collection layout is a profile-local React preference scoped by the
canonical library browsing key. `useCollectionLayout` owns covers/rows persistence
separately from existing browsing envelopes. Invalid/missing values start at
covers; failed storage keeps the session choice with feedback. It creates no
Core migration or membership authority. Covers and rows reuse identity,
readiness, actions and the shared exclusion selector. Changing layout preserves
query, filters and durable entries.

Desktop Library totals use the unfiltered Core membership projection, including
add-only entries. Header, sidebar and filtered-result denominators share that
total; installation and readiness summaries retain their separate meanings.

Desktop invocation context and action presentation are owned by `features/operations`; see [ADR 0003](adr/0003-ephemeral-desktop-orchestration.md). React combines Core assessments with known local exclusions, retains independent task/readback failures and suppresses outgoing library continuations. Activity consumes existing durable records and exact-ID live progress. This adds no scheduler, durable queue, Core authority or operation database; Tauri application-update trust and native consent remain separate host responsibilities.

The workspace snapshot is one pure local-IPC TanStack Query in
`usePortcoveData`, keyed by library generation and owned by that hook's mounted
client. Subscription readiness enables the query; Query owns snapshot/error/fetch
state, deduplication, polling and focus triggers. Structural sharing plus a narrow
port-ID adapter preserves unchanged statuses across reordering. Each full read
offers the SHA-256 `catalog_digest` the generation already holds; when the catalog
and listing documents serialize to the same digest, Tauri omits both and sets
`catalog_unchanged`, and the hook reuses its held objects by reference instead of
receiving and comparing about 7 MB again. Reads work offline
with retries disabled. Cheap change detection and activity reads precede periodic
full reconciliation; explicit refresh requests a full snapshot. A mutation arriving
during a read joins that read before targeted invalidation requests a fresh one,
without cancelling or overlapping backend IPC. Recovery stays outside query
execution. Activity ordering, pending-change handoff and diagnostic revision guards
remain explicit; query cancellation only stops frontend continuations.

Core keeps routine workspace work proportional to what changed. Each `Catalog`
document value carries its own lazily built port and listing id index, plus its
canonical serialization digest. Nothing in Core can change a document without
first discarding both, so they never outlive the revision they describe. Overlays,
definition delivery and catalog replacement therefore always use fresh ones. No
process-wide cache is involved. Lookups keep linear first-match semantics and the
same unknown-id errors. Provenance, browsing binding and definition fingerprints
reuse the digest without changing their bytes. The status hydration pass reads
pending manual setups once inside the workspace transaction. Mutations still
recheck them. No permission or eligibility decision is cached. The ignored
`scaling_profile_workspace_acquisition` Core test measures this path on
deterministic 1×/5×/10× catalog and 0/100/1,000-installation fixtures. These are
validation scenarios, not product limits.

Mod setup inventory requests share one frontend read lane per port and library
generation, including across component remounts while native work is outstanding.
Refreshes arriving during a read coalesce into one subsequent read; each current
consumer receives its batch's result. Settled results are discarded, and outgoing
components retain their publication fencing. After abandoned-stage cleanup, Core
`preview_mod_setups` checks each current setup's registered installation identity,
manifest, executable presence and current policy without traversing immutable
payloads or historical builds. `present` means those metadata checks passed;
it does not claim current payload integrity. Missing, changed and held metadata
remain distinct. The explicit `mod_setups`, `profile_inventory` and retained-build APIs,
setup mutations, automatic-update execution, deployment and launch retain their
existing verification. Live mod drift is still observed separately. No settled
inventory result or execution authorization is cached by the preview.

Desktop interface enlargement is presentation authority: `InterfaceSizeController`
serializes the existing Tauri WebView zoom API and persists acknowledged choices
within the browser profile, independently of library generations. React owns
pending intent and recovery feedback. No Core library record, durable operation,
installation lock or host scheduler is created for interface scaling. See
[theme ownership](THEME.md#whole-interface-enlargement-and-reflow).

Core owns game release-channel selection and its stored values. See the [CLI release-channel contract](CLI.md#release-channels).

Game-group presentation uses the complete explicitly identified family, with a
stable authored-title/stable-port-ID representative independent of filters and
implementation choice. The representative supplies the game title and accepted
cover only; Core assessments and exact port/install identities still govern
actions. Global command search returns one game for an original-title query and
exact port options for project queries. Its game detail destination respects an
explicit preferred implementation or the sole visible installed implementation;
opening details never persists an implementation choice.

Native grouped file drops retain their paths in ephemeral React state while an
ambiguous group asks for a specific implementation. The continuation binds the
library generation and accepted definition/listing snapshots. Selection then
uses the exact current port's source profile and existing Core source-review
route. Sharing an original-game ID grants no original-file or save compatibility.
A resolved eligible implementation keeps its exact direct drop target.

## Current ownership and deliverables

Game integrations use the [upstream-first ownership contract](CATALOG.md#integration-ownership).
Core coordinates accepted package selection, safe installation, supported
upstream preparation and launch; upstream owns the game engine and its build
implementation. Each runtime has one replacement owner. Non-owning existing
registrations preserve external bytes and expose only their offered operations.
Historical runtime interpretation and recovery survive retirement of new-build
creation; current catalog facts never reinterpret old installations.

Portcove Core, CLI, and Desktop remain in one repository. Shared core services
own game-management behavior. CLI and Desktop are independently usable
interfaces and separately packaged deliverables. Repository separation is not
needed to provide standalone CLI downloads, focused builds, or independent
release scheduling if that is eventually justified.

The dependency direction remains CLI -> core, Tauri backend -> core, and React
-> Tauri IPC. The official desktop application calls core through its Tauri
backend; it does not shell out to a separately installed CLI. Catalog and source
admission, installation, game updates, persistence, per-port locking, recovery,
and launch policy retain one shared authority. Host argument parsing, native
dialogs, process integration, IPC translation, and presentation remain at their
appropriate boundaries. Interfaces need compatible domain outcomes, not
identical presentation.

Core, CLI, and Desktop keep coordinated product versions for now. Coordinated
versions do not make arbitrary separately installed CLI and Desktop versions
compatible: library-schema, locking, migration, and machine-contract protections
still apply. This decision does not publish internal crates, promise a stable
internal Rust API, introduce a daemon/RPC layer, or prevent a focused crate from
being extracted when implementation evidence supports the evolution policy.

Reconsider repository extraction only for demonstrated independent ownership,
access-control requirements, or a genuinely independent product. Download-list
clutter, implementation language, file counts, directory aesthetics, and a wish
for different release timing are not sufficient. Community-maintained clients
may live elsewhere and consume the public CLI contract without becoming official
Portcove maintenance obligations.

The same rule applies to third-party clients. A launch-only integration may
translate a stable Portcove/library identity into its frontend's executable and
argument fields. A library integration may map supported metadata. A lifecycle
integration may present Portcove readiness, progress, errors, cancellation, and
recovery. None may read SQLite, duplicate catalog/admission rules, derive durable
identity from display names or mutable paths, or retain a parallel operation
database. `exec` deliberately transfers its standard streams and final process
status to the game; structured management calls and durable core activity remain
the observation path around it. See [External frontend integration](INTEGRATIONS.md).

### Public domain and transport consumers

Core implementation modules remain private. [The crate facade](../crates/portcove-core/src/lib.rs)
exports selected services and domain types, plus the existing wildcard exports
from `source_assessment`, `source_catalog` and `types`. The disposition of these
exports is **compatibility retained**: their consumers include both Rust adapters
and serialized contracts. A wildcard is not itself a demonstrated invalid state,
and a workspace search or `publish = false` does not prove that narrowing a symbol
is compatible with every external consumer.

| Surface                                    | Actual owner and consumers                                                                                                                                                                                                                                                                       | Retained boundary and replacement condition                                                                                                                                                                                                                                               |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Domain facade and operation results        | `PortcoveService` and the explicitly exported Library, preparation, source, installation, failure and activity types serve internal Core code, CLI handlers and Tauri commands.                                                                                                                  | Core interprets durable state and owns normal/recovery mutations. Keep valid released requests, outcomes and nullable compatibility fields; narrowing requires the exact affected callers and a compatible migration.                                                                     |
| Source assessment/catalog and shared types | The three wildcard modules provide source identities, contracts, evidence, assessments and shared domain values. CLI rendering and `schema.rs`, and Desktop's exported transport outputs, consume these values.                                                                                  | Retain the current exports and strict serialized interpretations. An unused-looking Rust name is not authority to remove a machine field or reinterpret old data. No wildcard replacement is selected by this map.                                                                        |
| CLI machine contract                       | [CLI handlers](../crates/portcove-cli/src/main.rs) translate arguments into Core calls; [schema export](../crates/portcove-cli/src/schema.rs) publishes the advertised JSON schemas. Compiled `machine_contract` fixtures cover the consumer boundary.                                           | CLI envelopes, errors, exit codes and independently versioned events remain distinct from internal Rust visibility. Changes migrate handlers, schema export and applicable compatibility fixtures together.                                                                               |
| Desktop transport and rendering            | Host-private [transport declarations](../apps/desktop/src-tauri/src/transport.rs) describe inputs/events and wrap Core outputs. [The export example](../apps/desktop/src-tauri/examples/export_transport.rs) generates output/input/event declarations consumed through `types.ts` and `api.ts`. | The host owns IPC translation, native confirmation and process integration; React owns presentation and ephemeral interaction. A generated declaration grants no durable authority. Changes must reconcile host registrations, declarations, generated files and actual frontend callers. |
| Application updater                        | The Tauri host owns application update trust, staging, replacement and recovery; CLI/Core game updates retain their separate facade.                                                                                                                                                             | Preserve [updater trust](UPDATER-TRUST.md). Shared transport types do not move application replacement into Core or game-update policy into the host.                                                                                                                                     |

No route is superseded merely by documenting this map. A private replacement must
migrate its actual normal and recovery callers before retiring the old interpreter;
a public change additionally needs its Rust/wire/generated compatibility decision.
Absent external-consumer evidence remains unknown, so current compatibility is
retained rather than assuming a safe removal. This map adds no public API,
serialization format, crate boundary or measured compilation benefit.

## Find the owning boundary

Use this map before changing a subsystem. The linked contracts own their detailed
rules; the sections below explain implemented boundaries and explicitly labeled
planned work. Issue and Project links describe work ownership, not proof that an
outcome is complete. Dated qualification and release records retain their exact
scope; they do not certify later builds.

| Change or question                                      | Owner and entry point                                                                                                                                                                                                                                                                                                       |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Catalog, sources, installation, game updates and launch | Shared core; start with the [library model](#library-model), [install transaction](#install-transaction), [adapter boundary](#adapter-boundary) and [catalog contract](CATALOG.md).                                                                                                                                         |
| Disc-image unpacking (Xbox, Xbox 360, PS2, PSP)         | Core `disc_filesystem` owns the read-only XDVDFS/ISO 9660 readers and their fixed bounds, `disc_product` owns pre-extraction game identification, and the adapter owns staging, verification, swap and marker. CLI and Desktop only present its phases; see [catalog contract](CATALOG.md#disc-image-unpacking).            |
| ROM patching (IPS, BPS, UPS)                            | Core `rom_patch` owns the bounded in-memory IPS/BPS/UPS appliers; the adapter owns member reading, pinned original/patch/output identity checks, atomic replacement and marker. No download route; see [catalog contract](CATALOG.md#rom-patching).                                                                         |
| Application self-update, replacement and recovery       | Tauri host; [updater trust](UPDATER-TRUST.md), [upgrade behavior](UPGRADING.md) and [delivery boundaries](DELIVERY.md). Application, game and catalog updates remain separate.                                                                                                                                              |
| CLI, Desktop IPC and external clients                   | Thin adapters over core; [CLI contract](CLI.md), [external frontend boundary](#external-frontend-contract) and [integration-author route](INTEGRATION-AUTHOR.md).                                                                                                                                                           |
| React presentation and workspace state                  | Desktop frontend; [design system](DESIGN-SYSTEM.md), [desktop library handoff](#desktop-library-handoff-state) and [backup review presentation](#backup-review-presentation). Core assessments retain operation authority.                                                                                                  |
| Source, save, backup and library recovery               | Core; [source import interpretation](#source-import-journal-interpretation), [backup service](#backup-service-ownership), [checked backup restoration](#checked-backup-restore-interpretation) and [library model](#library-model). Machine development storage is separate: [development storage](DEVELOPMENT-STORAGE.md). |
| Artwork, credentials and Steam destinations             | [Shared artwork ownership](#local-artwork-ownership), host credential boundaries and [Steam shortcut boundary](#steam-shortcut-compatibility-boundary); [integration contract](INTEGRATIONS.md) keeps destination and physical-device obligations distinct.                                                                 |
| Independent definitions, authentication and publication | Core admission and selection; [signed catalog authority](#signed-catalog-authority), [signed catalog contract](SIGNED-CATALOG.md) and [definition delivery](DEFINITION-DELIVERY.md). Content inspection is not publication or activation authority.                                                                         |
| Maintainer maintenance inventory and history            | Repository tooling over existing owners; [maintenance inventory store](MAINTENANCE-STORE.md). Operational history only; Core, catalog, issues and the Project keep their authority, and players never depend on it.                                                                                                         |
| Validation, native evidence and review                  | [Quality contract](QUALITY.md), [development tools](DEVELOPMENT-TOOLS.md) and [review/merge contract](CONTRIBUTION-CONVENTIONS.md). Browser, native, installed-package and physical-device results establish different claims.                                                                                              |
| Proposed structural changes                             | [Evolution policy](#evolution-policy) and [planned consolidation](#planned-public-beta-consolidation); a planned interface is not an implemented capability.                                                                                                                                                                |

## Subsystem contracts

Source-only preparation belongs to Core's existing private derivative publisher.
It applies only to declared immutable staged-source outputs with no other setup,
mutable-data, shared-preference or initialization owner. Registered originals are
materialized before new-install manifest sealing. Older affected generations use
the reviewed copy/journal/activation flow; every recorded immutable member must
still verify, and only declared source extras are admitted for repair. Format-3
plans have no setup executable; released format-1/2 serialization remains stable.
Installed interpretation 9 authenticates a separate source-input receipt and marks
source outputs critical. Launch checks those sealed bytes and skips rematerializing
them. Publication and registration revalidate source/definition/host/plan identity;
uncertain tool failure retains private output. Existing mutable-source routes and
their historical readers keep their original ownership.

Core exposes the retained active installation's `LaunchReadiness.preparation_mode`
so Desktop can offer source-only repair without inferring runtime ownership from
adapter names. `not_checked` source metadata permits review or a Core-guarded trial;
it does not establish original-byte identity or compatibility.

## Discovery listings and user-owned setup

`service/capabilities.rs` aggregates existing operation and listing assessments
into an inert per-route feature report. Its cheap workspace projection performs
no additional filesystem, settings, backup or provider reads. Focused detail
reuses the existing backup/protection and retained settings services and checks
installation identity again before returning. CLI and the generation-bound Tauri
adapter expose the same report. Desktop route presentation keeps managed setup,
accepted-package registration and explicit existing-copy selection distinct;
installed Play and pending setup retain their own owners and priority.

Optional recommendation observations and descriptive listing advisories never
grant operations, change recommendation choice or refresh history. Missing or
malformed advice cannot override an otherwise permitted action. A manual update
route and external backup exclusion describe management ownership, not gameplay
failure or the game's ability to save.

Upstream observation, metadata eligibility, accepted artifact integrity,
published definition, installed operability and qualification at a stated scope
are separate evidence states. A later state requires its own evidence; an observed
release or valid definition does not prove the package, runtime or game works.
Completed #245/#254/#397/#398 components remain credited. #177 owns discovery,
#247 scoped release health, #246 production definition delivery, #534 protected
provisioning, #2926 port adoption/maintenance and #251 game-centered comparison.
Canonical port issues retain port-specific facts; GitHub Projects owns planning.

`catalog/ports/<id>.json` is the authored authority for one stable project
identity. Deterministic assembly emits the strict operational catalog and a
separately versioned descriptive listing directory. A listing grants no managed
operation. Core overlays accepted strict presentation without retroactively
applying new listing-admission rules to older accepted contracts. Source-only,
unavailable and unknown projects can remain visible without invented platform,
executable or source requirements.

`service/listings.rs` owns the listing projection and available registration
actions. `service/catalog_download.rs` owns explicit upstream asset review,
bounded transfer, safe optional extraction and durable pending setup. It reuses
the existing GitHub provider and archive checks. A download publishes into a new
user-owned child folder outside the Library and managed outputs; it never runs
an installer. Shared release/package suitability and bounded native executable
discovery supply suggestions; explicit registration and launch revalidate them.
Download availability offers one fresh route per host: Core refuses the listing
download with a typed `CatalogDownloadRefusal` only when the library's own
Install assessment for the host is allowed or waiting for game files, the same
test Desktop uses to prefer Install. Held or already-registered Install keeps the
download. Target inspection reports the refusal per target for a fresh library.
Descriptive listing platforms never refuse a host.
Registering an existing copy and installed copies are unaffected; Desktop and
the CLI show the explanation instead of download choices.
Generic GitHub/GitLab downloaded setup can optionally extract ZIP, tar.gz/tgz,
tar.xz and bounded 7z packages. TAR.XZ uses the pinned in-process LZMA decoder
with a single verified worker. The reader bounds the raw index to 32 KiB before
allocation and requires one unpadded stream with CRC32 or CRC64. It preflights
up to 1,024 plain LZMA2 block headers, at most 128 MiB of decoded bytes per
block and a 160 MiB decoder budget for the verified worker's packed input,
decoded output and decoder state. The official JGR Patch Pack 0.73.5 Linux
archive uses one block of 43,738,084 packed and 121,032,704 decoded bytes.
The reader applies the compression ratio to the
entire indexed output before decoding, including headers and padding. The
existing archive size and TAR metadata limits also apply. It verifies every
indexed block and consumes the TAR terminator and up to one 10 KiB record of
zero padding through the end of the stream before extraction writes. A
malformed stream keeps returning its decode failure on subsequent reads. Input
seeks and reads, TAR scanning and output writes honor the existing
cancellation checkpoint. NativePortable Linux x86-64 managed release admission
uses the same TAR.XZ reader when the retained GitHub declaration and exact
release selection require that format. The managed install transaction retains
ownership of private staging, manifest verification and publication.

7z extraction uses the pinned in-process reader with
encryption and optional codecs disabled, one decoder thread and checksum
verification through final stream completion. Before writes it rejects
unsupported codec chains, links, reparse points, special files and anti-items,
then applies the existing portable-path, collision, size and destination checks.
Each block's actual decode chain is constructed and dropped before extraction,
without extracting entries or retaining multiple dictionaries. This catches
unsupported stream shapes and decoder properties that a codec-name check alone
cannot reject. Final decoding verifies the available payload checksums and
rejects block output beyond its declared size. Callbacks consume every planned
entry exactly once by identity, including
streamless entries that the decoder visits out of header order. Raw reads,
seeks and output writes retain cooperative cancellation; the awaited worker
owns its private tree until it stops. This format capability does not broaden
managed package selection or catalog admission and does not qualify a title.
On Windows x64, bounded PE inspection includes x86 Win32 players through the OS's
WOW64 support, while DLLs and foreign processors remain excluded. A complete
search recommends only one target matching reviewed executable hints or the
listing's game identity; other executable files remain selectable. Discovery
does not execute a suggested game or converter.
The final artifact-policy check and
handoff commit share the policy-admission transaction. Recorded publication
intent and receipts support restart recovery without adopting or deleting an
unproven destination.

The `catalog_downloads` table retains the listing, selected asset, observed
digest and continuation identity. An atomic workspace snapshot includes
listings, action assessments and pending setup. Explicit registration consumes
only the reviewed pending row, and keeps the existing user-selected execution
intent, native-file and path checks.

A finished download also records the player's typed setup stage
(`service/pending_setup_stage.rs`). Only stages the existing flow reaches
exist: `artifact-obtained` (the download), `upstream-setup-opened` (Desktop
opened the setup folder or retained setup guide), `final-selected` (the
player's program choice through `choose_user_selected_runtime`, used by
`external select-preview` and Desktop's preview command),
`registration-reviewed` (authorization of the user-selected registration) and
`invalidated`. Portcove never runs the upstream installer from a pending
setup, so it observes no upstream exit; completion is the player's checked
selection followed by reviewed registration.

Publication keeps record format 1 (GitHub) or 2 (GitLab), which earlier
releases read; `artifact-obtained` is a read-time mapping that is never
written. Format 3 is written only at the first stage change past it, binding
the stage to the retained source address, a definition digest, the artifact's
typed route-fact role and the retained package or publication receipt. The
definition digest covers the retained signed definition entry and contract
bytes when one is selected, else an explicit list of setup fields of the
embedded definition (identity, project address, adapter, platforms, release
provider, repository, rolling tag, package and executable hints), else their
absence for a listing-only project; it never hashes Portcove's own
serialization, so an application update alone keeps it. That list is a
deliberate subset: it does not see later-added managed, curated or direct
routes or changes to `user_prepared` or `reviewed_package_choices_v2`, which is
safe because registration uses the retained listing and stays non-owning. An
earlier release
refuses a format 3 row, as it refuses any unknown record format: its startup
download recovery fails, so it cannot open that library while the row exists.
Running the newer release again and finishing or forgetting that setup removes
the row. Only a player who opened, chose or reviewed a setup carries one.

Each stage change replaces the exact row in one SQLite transaction, under the
port lock, so an interruption leaves the earlier or the later stage. Opening
the folder or guide only records the handoff; a failure to record it is logged
and never fails the open. Choosing and reviewing recheck the bound catalog
facts and the retained file's presence and size. Registration also verifies
the retained package digest, bounded by its recorded size and cancellable.
A changed source, definition, held restriction, artifact role or retained
bytes invalidates the stage with a typed reason and Core's player message.
Only a missing or non-file package, a size or digest mismatch, or a missing or
different receipt counts as changed bytes. Any other read failure, such as
another program holding the file, is a retryable error with Core's player
message that records nothing, as cancellation does.
A newer upstream release never invalidates: Core compares release identity
and publication time as the download candidate does, and reports a newer
version as a notice while registration proceeds. Capability reports and
`setup pending` recheck the catalog facts on read without writing, so a stage
a catalog change invalidated never reads as continuable. Stages grant no
update, removal or runtime ownership of the upstream output.

Relinking preserves registration identity and history. Forgetting pending setup or removing a registration leaves user
files in place. Neither operation grants updates, save migration, backup,
rollback or external deletion.

CLI and Tauri translate these same Core operations; React displays their
assessments and review inputs. Artwork and favorites use the same stable listing
identity, including a retained pending setup or registration after its current
listing disappears. The first directory is bundled with the client.
`listing_delivery.rs` already implements the signed descriptive-directory reader
and its accepted local state; it is not awaiting a second feed implementation.
Its `listing_manifest.rs` submodule reads the chunked listing manifest when
signed policy names it: a digest-keyed object cache, one assembled-document
selection row and a typed `update_required` refusal, all Core-owned. CLI and
Tauri only pass its status and capability through
([chunked manifest reader](SIGNED-CATALOG.md#chunked-listing-manifest-reader)).
Actual protected provisioning/publication and unchanged-client production
acceptance remain with #246/#534 through the existing
[descriptive-directory delivery contract](DEFINITION-DELIVERY.md#descriptive-directory-delivery).
Reader implementation does not establish production delivery.

`service/package_selection.rs` separates release choice from native asset ranking.
The provider selects a channel or explicit release, inventories that release's
assets within its existing bounds, and reports coverage independently of older
history. Optional listing download hints can select a reviewed upstream-owned
player or setup package; operational release hints take precedence. This keeps
package facts in authoring while Core owns ranking and exact download review.
Recommendations are suitability observations, never artifact admission
or execution permission. `service/setup_discovery.rs` inspects native headers and
processor information with entry, depth and candidate bounds; helpers and setup
programs are deprioritized. It never executes a discovered file, traverses links,
or converts an outside executable into an owned installation.

The `native-portable` adapter uses the existing managed transaction and retained
manifest, not `catalog_downloads`. Its release selection shares native suitability
with downloads, while requiring the managed route's expected digest and reviewed
package hints. Installation stages first and uses the existing journaled activation
after restoring declared player data. Complete immutable inventory checks and
retained persistence-coordinate compatibility protect replacement/removal. Setup
can happen in the upstream game's first launch when its output follows that
contract; this does not certify gameplay. External setup reminders/registrations
retain their non-owning interpretation. See [portable authoring](CATALOG.md#managed-native-portable-packages).

Declared native Windows packaged-file limits use the existing runtime-path
authority and authenticated manifest. The destination check includes data members,
not only the player, and runs before publication or player-data synchronization.
Retained reuse, rollback, interrupted publication and portability consume the
creating contract. Native capability4 fences these path semantics independently
of version3's Direct pin. No external-profile or arbitrary save-path ownership is
inferred from the immutable-package envelope.

Ready `staged-source-portable` archives with no original-file, build, setup-helper,
initialization or shared-account preparation use the same stage-before-activation
and retained-coordinate guard. Core collects declared edits made before first Play;
disposable runtime outputs stay with their version. The existing bounded
install/manifest-bound data-restoration receipt distinguishes an initialized copy
from historical unproven data. Without that receipt, collection is additive and
conflicting copies remain recoverable. A live verification allowance for added
mutable paths does not widen that receipt's data authority. At
`persistence_contract_for_install`, missing historical scope or receipt-governed
effective/retained persistent-scope divergence refuses before synchronization.
All-version persistence-authority preflight checks inactive copies in read-only
Restore review and again before canonical publication. Actual restore separately
checks mod conflicts at its existing mutation boundary. Closed legacy coordinate
interpretations remain separate.

Generated-cache maintenance verifies the complete runtime with the existing strict
manifest traversal and its exact retained mutable scope before synchronization,
replacement or removal. New catalog paths cannot enroll populated output from an
older runtime. Unclaimed saves/recovery witnesses, changed immutable files,
redirects, missing retained authority or unidentified roots hold the operation
while preserving runtime and player data. Unlaunched and inactive copies are
included in backup safety checks; absence of Core's launch marker proves no
absence of output. These refusals do not qualify a newer writer or authorize
populated-data adoption. Resume requires a separately supported data transition
or preservation/review of the reported additions.

Library schema 43 retains the existing installation records in removal journals,
bound one-to-one to the original paths. Recovery verifies live or quarantined
bytes against those same manifest identities before renames, database deletion
and cleanup; relocation does not rewrite the manifest. Historical intents may
recover this binding from authenticated database rows while they remain. Once
those rows are gone, a historical journal without retained identities cannot
classify its quarantine safely, even if today's catalog changed or removed the
port. It preserves quarantine and journal for review instead of guessing cleanup
authority. Contractless historical runtimes likewise require review. This is a
conservative recovery hold, not a claim of observed loss or automatic migration.

Forward empty-only expansion stays within the existing ready-archive transaction.
It requires authenticated retained authority, compatible unchanged source/launch
coordinates and patterns, an immutable-manifest/executable-companion check, and
bounded no-follow absence checks for every added path in the old runtime,
canonical root and actual staged/reused destination. Rechecks surround collection,
restoration and activation, including pending recovery. The new installation owns
its new retained scope; old manifests and receipts are never rewritten. A
post-publication refusal may retain an ordinary staged copy, reported by
`staged_install_id`, while the prior active copy remains authoritative. Both
activation and stage-only retry validate that actual destination. Committed
activation recovery finishes the committed version without reapplying an old
absence condition. Transfer/import continue verifying retained-plus-retained
contracts. No new registry, receipt format or lifecycle engine is introduced.
Explicit retained rollback uses that same proof for empty strict-scope changes in
either direction. For a smaller target, validate the smaller retained contract's
immutable permission in reverse, with the larger active copy as the actual target
of the proof. Both real roots and canonical data must lack every changed path.
For a larger retained target, use the ordinary empty-expansion proof with that
actual target. Read-only rollback assessment and locked execution share the
predicate; execution repeats it after collecting current data, before restoring
the target and switching the active pointer. Retained authority and receipt scope are
not widened; ordinary restore completion keeps its existing behavior.
Populated, mixed, aliased or incompatible changes remain held, including a later
return if the older runtime has created a changed path. Existing collection,
backup/restore, interruption recovery and historical transfer authority remain in
place; this grants no populated migration or save-format compatibility.

An archive data-policy successor that only appends shared conventional files
is a separate, structural exception to the empty-path proof. `archive_data`
derives every predecessor from the current contract by removing a trailing run
present in both the persistent and shared path lists, keeps the namespace the
first policy established, and refuses every other policy difference. The update,
activation and rollback guards accept that lineage (rollback in either direction
only toward a retained copy). The forward guard also requires the predecessor's
package manifest to permit the appended paths and its runtime and canonical
copies of each appended file to agree. After the successor copy's ordinary
restore, `prepare_retained_install_data` and rollback copy an appended file from
the active predecessor runtime into that copy only when canonical data lacks it,
so canonical data changes only through later collection; a retry keeps an
identical earlier copy. Rollback records the predecessor copy's appended-file
digests as a baseline, and a forward switch lets canonical data win silently
for files still matching it. Restoring a snapshot
framed by a strict predecessor policy keeps current appended files the snapshot
lacks. Backup framing, fresh-beside and historical transition admission use
the same lineage. See [CATALOG](CATALOG.md#adding-or-changing-a-port).

Trusted verification projections keep the same exact root receipt-metadata
exclusions as catalog-captured qualifications. Import still verifies each
installation's retained scope, immutable identity and independent admission.

Raw Installer activation refuses, and
interrupted publication checks retained contracts and data before changing the
active pointer. New independent definitions of this shape require staged-source
capability 23 and a format-6 retained envelope, including embedded/unscoped
installs; deeper integrations keep their existing preparation contracts. Checked
private data copies preserve exact file modification times or refuse before
publication. New backup manifests bind a separate metadata digest; restore uses
the consent-bound manifest and verifies staged data before collecting current
runtime progress. Historical byte-only backup integrity is not retroactively
strengthened. See [definition compatibility](DEFINITION-DELIVERY.md#implemented-engine-capability-negotiation).

Ready archives can explicitly retain the closed `mod_package_policy` for complete
versioned mod packages. Capability 24 and installed-contract format 7 fence older
readers. `service/psx_mod_data.rs` owns the shared package coexistence algorithm,
including retained-runtime preflight for explicit restore; its historical module
and receipt names do not restrict the policy to PS1. A policy change is a data
contract change, never inferred from a persistent folder or current catalog.

Normal initialized data collection also preflights complete-package conflicts
before copying other declared data and rechecks the captured mod trees immediately
before their normal mirror. A conflict preserves both copies and can leave
post-Play collection pending until deliberate resolution; recovery retries the
same boundary. Collection keeps its existing mirror semantics for deliberate
package removals and ordinary state, rather than resurrecting canonical-only
versions. This does not reserve new namespaces in historical contracts, change
receipts or give older clients the stronger preflight. Collection remains a
resumable sequence, not an atomic transaction across every declared data path.

## Source import journal interpretation

Source import admits publication through the existing atomic cancellation boundary
before registration at the current location or recording prepared copy intent.
Accepted requests prevent registration, destination publication and Move cleanup.
Recovery resumes cancellation only for existing prepublication copy activities;
prepared and published legacy journals retain their completion and ownership
contracts even if they carry an old request bit. Checked private cleanup must
succeed before cancellation settles; otherwise the recoverable work is retained.

Source verification captures one saved registration for its compatibility fields
and nested inspection. Concurrent registration changes may leave that response
older than the latest row, but cannot mix two baselines or rewrite either one.

`PortcoveService` remains the source-operation facade. Its private
`service::sources` module owns inspection, registration, verification and removal
of source references, including their consent fingerprints. Registration and
removal acquire the source and dependent-port locks before checking current
state. Removal forgets a registration and preserves the source files. Import
transactions and their recovery remain with the source-import owner below.

The source-import owner decodes the released lifecycle envelope into a private
profile identity and import phase before normal execution, recovery or cancelled
staging cleanup. The persisted `port_id` column continues to hold the source
profile for this family; SQLite, journal and public representations are unchanged.
Copying, ready-to-publish, published, registered and move-only original cleanup
are distinct internal phases. Contradictory family payloads, profile/path bindings
and copy cleanup states are refused before mutation and retained for diagnosis.

The interpreter is not authorization. Move consent, source revalidation, locks,
capacity, staging containment, publication receipts and quarantine ownership
remain authoritative. Publication precedes source registration; registration
precedes optional original cleanup. Phase writes preserve the existing durable
ordering and interruption recovery, including publication before its phase write.
Windows receipt publication uses one existing canonical parent for both temporary
and final names, preserving long and Unicode paths without replacing an occupied
name unless the core-owned journal writer explicitly permits replacement.

Source-import plan version 2 copies only the admitted original members of a
directory input, preserving their exact names and reporting their stored byte
total for capacity. Normalized optical track sizes are not original-file sizes.
The existing bounded whole-source guard still rejects unsafe or oversized
selected trees and binds original objects through final revalidation. Released
version-1 journals retain whole-selection Copy recovery; explicit Move retains
its separately authorized whole-selection behavior. Neither interpretation grants
authority to copy an unadmitted directory member in a new Copy plan.

## Staged activation interpretation

Normal staged activation and recovery share one private checked activation family.
Preparing and metadata committed retain their released phase encodings; unused
phases, foreign payloads, auxiliary paths and quiescence flags are refused before
mutation. Journal and install owners must agree. Preparing binds the immutable
install identity, including its path, to the live active or staged record; mutable
verified/staged flags may differ during a valid retry.

The family grants no consent or filesystem authority. Review, per-port locking,
post-lock journal reread, retained qualifications, owned paths and critical-file
verification remain authoritative. User data is collected/restored and critical
files rechecked before atomic activation. A checked transition borrows the journal
across that transaction; metadata success precedes the committed phase write,
existing fault point and journal retirement. No fallible read is inserted after
metadata success, and a failed journal write keeps the existing committed error
handling. Metadata-committed recovery only retires the valid journal, including
when a later operation replaced or removed its former install. Malformed records
retain their journal and diagnostics without changing active authority or owned
files. There is no journal, SQLite or public contract migration.

## Output relocation interpretation

Normal relocation and recovery decode the same private checked relocation family.
Copying, prepared, published, metadata committed and cleanup pending map to the
existing stored phases without a journal, SQLite or public contract migration.
The journal owner, reviewed plan and fingerprint, installed-port identities,
original paths and final destination must agree; other family payloads are
refused before mutation. Staging must belong to the reviewed destination and
operation, and existing output-root/marker/symlink guards validate it in every
phase and again before cleanup. Missing staging remains acceptable after
publication, when no staging work is requested; copying and publication still
require it.

This interpretation does not grant consent or filesystem authority. One-use
review, port locking and the post-lock journal reread remain authoritative.
Copies are verified before publication; publication precedes the atomic install
path/output-preference commit; old-copy cleanup follows verified new authority.
Checked forward transitions retain each existing fault boundary, legal recovery
phase and cleanup-pending retry, including completed cleanup before its journal
is retired. Malformed records retain their journal, originals and diagnostic
failure instead of cleaning a foreign directory or recovering under another
port's lock. Existing old/new authority, retained-definition, source/save/backup
and owned-tree checks continue to govern their respective operations.

## Managed removal interpretation

Normal removal and recovery decode the released lifecycle envelope through the
same private removal family. Quarantining, quarantined, metadata committed and
cleanup pending retain their existing stored phases. The unused prepared phase,
foreign family payloads and incompatible identity/quarantine paths are refused
before recovery mutation. No journal, SQLite or public contract migration occurs.

This interpreter is not authorization. Normal removal still consumes one-use
review consent under the port lock and collects promised user data before
quarantine. Existing output-root ownership and filesystem checks determine live,
quarantine and cleanup paths; cleanup resolves them again after metadata commit.
Recovery retains the post-lock journal read and unstarted legacy-intent handling.
Checked forward transitions preserve quarantine, metadata and cleanup ordering;
interrupted operations retain their journal and recover under the existing locks.

## Superseded installation reclamation

`installation_reclamation` in Core inventories a port's registered managed
installations and plans removing only superseded ones that nothing protects. It
reads the existing authorities: `port_settings` active and previous, `staged`,
retained-build references (setups, profiles and their recovery offers), the
selected profile revision, `lifecycle_operations`, open `launch_sessions`,
pending `carried_files`, the setup-switch journal and mod-file preservation.
Folder ownership comes from the same `output_root::removal_paths` check port
removal uses. A candidate folder must hold exactly its verified manifest's files
(`Installer::manifest_differences`, for every adapter, counting mutable and
generated paths), verify unchanged (`verify_managed_with_unknown`) and pass the portable
classification port removal backs up first; TFE recovery data, ReGaiden
graphics exports, links and special files also keep it. Kept folders are not
backed up or touched. It adds no retention
authority, table or library schema change.

The plan digest binds the exact generations, folders and byte counts and the
database facts above. Apply consumes one-use consent, holds the port lock and
recomputes the plan. A per-port JSON record under the library recovery folder,
written before any folder moves, is the crash authority: quarantine via
`removal_paths`, delete the rows in one immediate transaction that rechecks
every protection (moving folders back if one appeared), delete the quarantine,
then mark the record completed. A resume re-verifies every still-registered
planned folder against the record before moving anything and moves everything
back when one differs. A resume that cannot continue keeps the record and
reports `RecoveryRequired`; `abandon_installation_reclamation` moves
quarantined folders of still-registered installations back, reports the rest,
removes only empty quarantine folders and clears the record (fsyncing its
folder). An unreadable record is a per-port hold reported in status and moved
aside on cancellation, never a library-wide failure. The same plan resumes an interrupted record or
replays a completed one. It is not a lifecycle journal kind, so older clients
neither recover nor misread it.

While a record is pending, Library rollback, staged activation, install and
prepared-copy registration, port removal, output relocation, archive-data
transition, library moves, setup reference successors (binding and advancing a
setup), setup switching and profile successors refuse with the plan SHA-256, and launch-session creation refuses for an installation in the
plan. Inventory and `PortStatus.pending_reclamation` report each planned
installation's quarantine and record state. Resume at startup is a follow-up.

Retired recovery offers do not protect an installation, as a deliberate rule:
only a reference's current build and its remaining offers do. Profile revisions
naming a retired build stay inspectable history, as retirement documents.

## Privileged webview boundary

The Tauri host permits application navigation only within its bundled
application origin. Development additionally permits the exact configured
development origin when Tauri is running in development mode. Credentials,
foreign hosts, substituted ports, file/data pages and arbitrary remote content
are refused. Approved external links continue through the catalog-validated
native opener; navigation never grants that opener authority.

Custom commands retain the main-window label gate, and Tauri's origin-aware ACL
rejects remote content without an explicit remote grant. Windows WebView2 browser
permission requests are denied by the host; native file dialogs remain separately
governed by the existing main-window capability and user consent. Failure to
install the Windows permission boundary exits the application. Other platform
permission behavior requires its own native qualification and is not inferred
from Windows results.

The declaration, capability and event-audience review (#1281) kept two choices
and changed one. Command declarations stay on the generated handler list behind
the main-window gate; a per-command manifest would be a second inventory to keep
synchronized with that list and the generated transport schema, and the gate
already rejects every other webview. Capability selection stays explicit: the
`default` capability names only the `main` window, and a host test refuses any
capability file that names another window, `webviews`, `remote` or `platforms`,
or a configured window other than `main`. Events changed: every Portcove event
(`library-changed`, `operation`, `application-update-notice`, `play-request`) is emitted with an
explicit `main` target through one function that shares the invoke gate's label.
Each event has one consumer, in the main window, and none is a global event.
Targeting is a second layer, not the boundary: the frontend's default listeners
use Tauri's `Any` target and still receive every event, so the fixture windows
are kept from receiving operation details by never being granted event listening:
the capability that grants it names only `main`, and the test above pins that
window scoping and refuses any widening key. The transport contract check
requires that targeted call to be the only direct emit call in the host, so no
producer can broadcast around it. The `Any`-target behavior is Tauri's own
(`match_any_or_filter` in its event listener) and is not re-tested here: a host
test using Tauri's mock runtime failed to load in the hosted Windows run
(`0xc0000139`) and was removed.

The optional native compatibility feature can create unprivileged secondary
and loopback-origin windows for boundary qualification. Its remote test window
may navigate so the existing remote ACL can actually be exercised; it never
receives main-window grants. The same opt-in fixture can queue a fixed synthetic reply for an unprivileged
window and recreate that owned window to test queue disposal. Only the main
window can request those fixture operations, and only with the explicit loopback
fixture configured. They grant no core operation or additional capability.
Ordinary production builds exclude these fixtures
and the embedded driver. Qualification evidence is labeled separately from
installed production packages and physical or human observations.

## File coordination and disk-space observations

Core library, migration and application-runtime locks and Desktop update locks
use the pinned Rust standard library's file locking API. Keep each lock on its
existing read/write handle and translate the typed contention result separately
from I/O failures. The supported Unix targets use flock. Windows uses the same
whole-file LockFileEx range as previous releases, so older and newer processes
coordinate on the same files.

Disk-capacity queries use fs4 without its optional locking features. Available
space reflects bytes available to the current caller, including Windows quota
limits. The total field reports the filesystem total returned by the platform.
These observations may change after a check, so writes retain their own errors.

## Repair diagnostic snapshots

One `repair_plan` pass reads the lifecycle-operation journal once and reuses that
read-only operation snapshot while inspecting every catalog port's backup state.
The public single-port backup inventory remains an independent fresh read. The
diagnostic snapshot is not mutation authority and is not an atomic view of the
filesystem: journal changes committed after the initial read appear on the next
pass, while filesystem changes can still be observed as each backup directory is
inspected. Consequently a concurrent change can make one report conservatively
stale, but cannot bypass the normal ownership, symlink, manifest, pending-operation,
or recovery checks used by backup inventory.

## Successor definition content inventory

Core owns the immutable successor index parser and exact target-byte verification
through `DefinitionContentIndex`. It bounds and validates identities, revisions,
content-addressed references and declared bytes before exposing read-only records.
The original index bytes remain available for later authenticated bindings.
This pure content boundary has no network, library or lifecycle side effects and
does not replace the current catalog loader. Authentication, entry interpretation,
independent eligibility and transactional selection remain required before these
bytes can acquire definition authority. The exact initial representation and
limits are documented in [DEFINITION-DELIVERY.md](DEFINITION-DELIVERY.md).

The same core boundary inspects individual indexed entries through
`DefinitionContentIndex::inspect_entry`. It binds the exact bytes and identity,
checks the complete typed port projection and installed capability requirements,
and retains separately labeled in-index contract references. It rejects duplicate
JSON keys before constructing object maps. An inspection cannot construct a
usable catalog, authenticate a publisher, interpret referenced contracts or grant
an operation; existing semantic validators and the remaining loader gates still
own those decisions.

`inspect_catalog_projection` supplies the first referenced-contract interpreter.
It accepts a single terminal `catalog_projection` record shared explicitly by the
source, execution and persistence roles. The complete authoritative catalog is
validated by the existing `Catalog` and source validators, compared without
discarding unknown/default semantics, and bound to the selected entry's complete
port projection. Exact entry and contract bytes remain available. This preserves
one owner of domain rules and a complete source graph rather than introducing
parallel execution/persistence models. Other ports inside that retained graph are
not independently admitted definitions. Unsupported record types or extra target
edges are rejected; this initial format cannot express recursive target graphs.
The result supplies validated semantics only: publisher grants, authentication,
freshness, catalog selection and operation eligibility remain separate boundaries.

## Authenticated successor candidate acquisition

Core acquires an inert `AuthenticatedDefinitionCandidate` from a caller-supplied
trusted root and separate metadata/target HTTPS bases. The loader uses maintained
TUF verification with safe expiration enforcement, bounded root rotation and
consistent snapshots. A terminating `official-definitions` role must have exactly
the `definitions/index.json` and `sha256/*.json` paths; top-level or nested roles
cannot widen that authority. The public transport accepts no URL credentials,
queries, fragments, redirects, ambient proxy configuration or non-HTTPS fetches.

The authenticated index is read within its declared bound, then every indexed
target's signed length and digest is checked before any content fetch begins.
Target reads are streamed into their individual and aggregate index bounds and
verified again against both TUF and the core content inventory. The returned
snapshot keeps all authenticated bytes in memory with metadata versions, earliest
expiration and the index digest. A caller may inspect one supported catalog
projection without interpreting unsupported sibling definitions.

Each candidate also binds the canonical signed body of the root, timestamp,
snapshot, top-level targets and `official-definitions` metadata. The pure replay
evaluator compares those identities with a supplied floor, rejecting any version
downgrade and any changed signed body at an equal version. An exact retry is
distinguished from a monotonic advance. Signature bytes are excluded so a valid
re-signing of unchanged metadata does not create false equivocation.

Acquisition does not write a library, persist replay floors, select a catalog,
grant a publisher, check operation eligibility, install content or activate an
updater. Replay evaluation also has no side effect: a floor must advance in the
later catalog-selection transaction, never merely because a candidate was
downloaded. Those remain later core-owned transactions. The filesystem transport
is available only to disposable signed tests; production construction requires
the restricted HTTPS source type.

## Definition operation eligibility

Core owns the pure definition operation-eligibility decision for availability,
install, preparation and launch. `evaluate_definition_eligibility` consumes facts
established separately by trust policy, capability negotiation, retained-contract,
artifact-integrity, source and mandatory-check authorities. It returns a typed
`eligible`, `hold` or `escalate` outcome with a stable reason. Candidate content
cannot set these facts or interpret its own result as admission.

Known publisher revocation and unknown safety semantics take precedence over all
operations. New admission requires fresh, non-replayed, complete metadata;
retained launch may continue during outage or a rejected refresh, but known
revocation, local corruption, changed recorded identity and failed mandatory
checks still hold it. An explicitly authorized local retained launch may omit
authenticated upstream acquisition without acquiring official publisher authority.
Source failures hold only operations whose existing operation-specific authority
establishes that source requirement. A catalog source profile alone does not make
the source mandatory for every operation. Gameplay remains separate evidence and
is not an input to the decision. The evaluator has no I/O or mutation.

`AuthenticatedDefinitionCandidate::evaluate_availability` composes the acquisition,
entry, capability, complete catalog projection, replay and eligibility boundaries
for one exact identity. Its only independent authority input is a typed publisher
status obtained from installed policy and bound to the authenticated repository
root, namespace and stable ID; that status is not deserializable from candidate
content or reusable across repositories. A successful result carries a non-serializable
`EligibleDefinitionCandidate` proof with the exact projection, authenticated
provenance, replay disposition, proposed floor and identity-bound publisher
observation, including its grant ID and policy revision. Held or escalated content
cannot produce that proof. The proof remains inert until a later library
transaction persists the selected projection and floor together.

SQLite schema 26 adds the successor-selection boundary. Library assessment
reads the installed publisher record and accepted replay floor from one snapshot;
an immediate selection transaction then rechecks that exact policy revision,
grant, root, identity, metadata expiration and the latest floor before writing the
exact definition snapshot and new floor together. Stored state is strictly decoded
and reinterpreted from its original index, entry and contract bytes on every
status read. An exact retry is idempotent, and any failed or interrupted statement
leaves both the prior selection and floor unchanged. The runtime catalog loader
reads that selection with the current embedded or signed baseline in one SQLite
snapshot. It activates only a fresh, still-scoped projection whose selected port
is the sole semantic change; unrelated ports and existing source authority remain
exact, and new source records must be reachable from the selected port. Rejected,
revoked, stale or corrupt selections fall back visibly without hiding baseline
ports. Catalog provenance reports `definition_selected` when activation succeeds.
The loaded catalog also carries the exact selection identity that passed those
checks. Core now compares that identity with current publisher policy and replay
state when it builds API-schema-47 port status. Install, preparation and launch
entry points consume the same decision before publication, persistent-data work
or child-process preparation. Retained launch ignores metadata expiry and an older
replay floor, while new install and retained preparation do not; known revocation,
policy identity drift and invalid retained local state remain holds. CLI and Tauri
receive the same typed operation, outcome and stable reason without reimplementing
policy. SQLite schema 27 advances the library writer protocol so a newly written
successor install retains that identity instead of losing its authenticated
origin during later lifecycle work. Production still has no grant writer.

## Engine template capability ownership

Core owns the installed template/version inventory and pure requirement
negotiation. API schema 45 adds this inventory to the capability document and a
bounded, read-only requirements inspection command. CLI and Tauri delegate to
that same implementation; React does not infer compatibility. This prerequisite
does not load definitions or confer admission or execution permission. The
[definition delivery contract](DEFINITION-DELIVERY.md#implemented-engine-capability-negotiation)
specifies request bounds, version semantics, and independent trust checks.

## Local artwork ownership

Local Logo is an independent choice in library schema 75. It uses the same
bounded static image ingest, content store, revision checks and read-only
thumbnail path as the existing Cover, Detail and Landscape choices. Library
metadata records a Logo selection or reset revision under schema 14.

Library schema 77 records explicit role suppression alongside the choice
revision. Hiding is independent of the selection: a hidden slot keeps its
selected asset and framing stored but never displays or reads them, and
unhiding restores exactly that selection (or automatic artwork when none was
selected). Choosing a new image shows the role; reset clears both. Core keeps a
neutral fallback available and withholds the retained selection and automatic
Cover, companion and collection images. Framing cannot change while hidden.
Metadata schema 16 preserves the hidden state and its retained selection across
export and restore. The destination handoff remains schema 4 and reports no
local original for a hidden role.

Core stores versioned wide and narrow focal points with the selected Detail
asset and its choice revision in library schema 76. Each coordinate is measured
in ten-thousandths of the orientation-corrected image. Replacing the asset or
returning to automatic artwork clears its framing. Exports that include framing
require library metadata schema 15 and restore it against the same admitted
choice. The destination handoff carries the original asset and its choice
revision and omits these presentation points.

A local or SteamGridDB artwork preview uses a bounded, orientation-corrected
derivative and identifies the original by SHA-256. SteamGridDB preview resolves
the exact provider collection for Cover, Detail, Landscape or Logo. Applying a
reviewed selection reads the original again and verifies the reviewed digest and
the expected role revision. Detail can include framing in the same commit.
Preview creates no library choice or stored asset.

Core validates bounded constituent-game `collection_covers` and resolves each requested
member from the current or retained listing, with the expected digest and local Cover
choice revision. Any explicit local choice suppresses the collection. Tauri delegates
through the existing generation guard and remote-thumbnail worker pool. React fits the
available covers using the shared artwork cache, visibility subscriptions and remote
request queue; catalog changes invalidate every member's display identity. Reference
retention and exact-image withdrawal include collection members. This creates no durable
choice, image store or destination-export authority.

The optional destination-artwork handoff (schema 4) is also Core-owned. Read-only
CLI adapters export exact library/port/revision/asset bindings, accepted provenance
and explicit static-role availability. Validated durable local Cover originals
provide portrait bytes and a Detail original displayed wider than tall provides hero-banner
bytes, both unmodified; unavailable originals retain their selection metadata.
Catalog display caches never supply destination bytes, and no role is synthesized,
cropped or resized from another. There is no new durable store or destination writer;
provider provenance is recorded beside the existing assets, as described below.
The [integration contract](INTEGRATION-AUTHOR.md#destination-artwork-handoff) owns
consumer negotiation and preview/replacement/cleanup obligations.

The optional SteamGridDB provider client is also Core-owned (#527; owner decision
2026-11-12: player-supplied keys only). Each player's own key is stored under a
SteamGridDB-scoped operating-system secure-store entry. It is never read back for
display or accepted from process arguments or the environment, and it is sent as a
bearer token only to `https://www.steamgriddb.com/api/v2` by a client that follows
no redirects. Game search and per-role candidate listing request static PNG/JPEG
images with `nsfw`, `humor` and `epilepsy` filtered out. Core rechecks those flags and
the image format for each result,
keeps only image and thumbnail URLs on `https://cdn2.steamgriddb.com`, bounds
responses and counts, and maps missing, rejected, rate-limited (with `Retry-After`),
unavailable and malformed responses to explicit outcomes. Responses do not mark
animation, so the static-only filter relies on the provider until import decodes the
image; the shared decode refuses animated PNGs. Candidates are proposals with author
attribution; they establish no game identity or Steam write. No project key exists.

Choosing a SteamGridDB image goes through the same artwork store and ingestion path
as a local import. Cover takes the portrait role, Detail the hero role and Landscape the
landscape role. Core re-lists the game's first candidate page with the player's key and
selects the requested image, so a client-supplied URL or author is never trusted, and
an image that has left that page is reported as no longer listed. The image is then
fetched from the CDN through a transport method that takes no key, with no redirects,
a 60-second limit and the 16 MiB original cap enforced while reading. Only the image
URL and ordinary request metadata reach the CDN. All network work happens before the
artwork lock or any transaction; the existing revision checks reject a stale choice.
The decoded format and pixel dimensions must match the listing, so a chosen hero is
genuinely wide.

SQLite schema 52 records provenance in `artwork_asset_providers`, keyed by asset,
provider and provider image, and marks assets that exist only because a provider image
was chosen in `artwork_provider_only_assets`. Asset payloads are unchanged, so local
imports keep their stored form and older writers refuse the upgraded library. Records
are per origin and never dropped: a later local import of identical bytes clears only
the provider-only marker, keeping the credit, first filename and import time. A
provider-first asset is named `steamgriddb-<image-id>.<png|jpg>`. Removing an unused
asset removes its provenance. Library metadata that carries provenance uses schema 8,
which older readers refuse; a same-user export copies provider originals like every
other original. `artwork_state` and the handoff expose the credits.

Withdrawal handling is player-triggered (2026-11-13 owner decision).
`check_steamgriddb_listings` takes a
dedicated single-flight lock, then snapshots the stored records and their evidence in
one read transaction, without the artwork lock. It groups the records by game, role
collection, stored size and format and lists the stalest groups first, with every
content flag set to `any`, so a re-tagged image or a later Portcove filter change never
reads as missing. This listing is separate from the picker's lossy one and matches raw
IDs only. An ID on any envelope-valid page is presence evidence. Absence is accepted
only from a listing whose pages echo the request, carry `data` and a stable `total`,
and whose unique IDs equal `total`; an empty narrowed listing is corroborated by the
unfiltered one, so the only image of its size and format can still be found missing.
Everything else, including a game 404, is unknown. Absent images get a keyless
image-server probe. Each check has a request budget (120 API, 60 image server), 250 ms
spacing, a three-minute deadline and a cancel hook checked before every request.

SQLite schema 58 records the evidence in `artwork_provider_listing_checks`, keyed
exactly like `artwork_asset_providers` with a cascading composite foreign key, a
revision taken from a one-row sequence (so no revision is ever reused) and state
constraints; removing an asset also deletes its rows explicitly. Hosts can run the
check in three phases: prepare (single-flight lock and snapshot), the network check,
which holds no library connection or lease, and record. Desktop holds a service only
to prepare and to record, so a library switch, move or import never waits for the
network phase; the check then stops before its next request and reports unrecorded. Attempted results are applied in one immediate transaction under a
briefly retried artwork lock, each only if the row's revision is unchanged since the
snapshot, so a concurrent choice or removal always wins. Choosing an image marks it
listed in the same transaction as its provider record. `not_listed_since` keeps the
first verified absence and is cleared only by an observed listing; unknown results
never move it. A cancelled check records nothing. Evidence travels with a library
move (the database is copied) but not with metadata export or import.

SQLite schema 59 adds withdrawals and evictions. A withdrawal is decided only when a
result is applied, from that result alone: a verified absence plus either a `gone`
probe answer in the same check, or an earlier absence that has stood for 24 hours by
both Portcove's clock and SteamGridDB's `Date` (`not_listed_since_server`). An
observed listing deletes the withdrawal, so `artwork_provider_withdrawals` always
follows the latest verified evidence. In the same transaction, a provider-only asset
whose every record is withdrawn gets an `artwork_evicted_assets` marker, which
requires the provider-only marker. The marker is the authority for every reader:
`artwork_state`, the destination handoff (`selected_original_unavailable`), handoff
bytes and thumbnails never read an evicted original. The original, staged copy and
thumbnail are deleted after the commit without reading them, at most 32 per check;
the rest, and deletions another process refused, are finished at the next check's
preparation, by every artwork-lock mutation and, without a bound, before an export or
move plan, which stops if one still cannot be deleted. A player's own import is never
provider-only and is never evicted. Restoring (choosing the image again, or importing
the same bytes) publishes the original first; only then does the transaction that
writes the choice clear the marker and record the provenance, so a failed restore
changes nothing. Evicted bytes do not count toward artwork storage or the transfer
byte limit. Library metadata schema 10 carries withdrawals and evicted assets;
evicted originals are not part of the transfer inventory.
Desktop's Steam artwork review asks Core, by source hash, which Portcove-owned Steam
files came from an evicted image (`evicted_artwork_sources`, a display fact that
never authorizes removal) and offers a separate, player-confirmed per-role removal;
Steam files are never changed because of an eviction alone.

The CLI's `artwork steamgriddb` commands are thin adapters:
lookups run on a blocking task, and `choose` and `check-listings`, which borrow the
service, run in place on a runtime worker thread (`block_in_place`).

Desktop exposes the same Core functions through thin Tauri commands. Settings →
Integrations saves or removes the player's key; the key is passed to Core once and
never returned to the renderer, and saving it starts no lookups. Each artwork slot's
**Find on SteamGridDB** opens a picker only when asked: it searches from the port
name, lists the slot's role (Cover takes portrait images, Detail takes hero images)
and chooses through Core with the slot's choice revision and library generation.
Opening artwork makes no SteamGridDB request. The webview's content policy blocks
remote images, so candidate previews come from Core: it fetches the thumbnail from
the SteamGridDB CDN without the key (4 MiB, enforced while reading), decodes it with the shared limits and
returns a small re-encoded PNG. Previews share the bounded remote-image admission used
by catalog covers. A newer search or game choice supersedes older results.
SteamGridDB's retry guidance disables search and retry until it passes and pauses
further previews; loaded previews and, for five minutes, failed previews are reused
across picker views. The source details credit the artist and link the SteamGridDB image.

Core owns independent cover, detail and landscape choices, copied local originals, deterministic
generated fallbacks, bounded raster decoding and disposable thumbnails. SQLite
schema 24 records assets and monotonic choice revisions; older writers refuse the
upgraded library. SQLite schema 57 rebuilds `artwork_choices` in place to admit the
`landscape` slot, keeping every row, revision and constraint. API schema 44 exposes selection and integrity metadata through
the CLI and Desktop. The schema-49 `artwork_state` object now includes an additive
core-resolved source and generated-fallback provenance. Catalog and signed-envelope
formats are unchanged. Local filenames, hashes and import times record local
provenance, and provider records credit chosen SteamGridDB images; neither establishes
copyright permission nor upstream authenticity.

Artwork reads, thumbnails, imports, resets and destination handoffs use descriptive
listing identity, including listings without an operational integration. Current
catalog presentation wins. When an imported managed installation is absent, its
digest-validated retained definition may supply presentation only while its exact
admission matches the library's retained active or previous selection. Invalid
manifests and unadmitted managed snapshots cannot fall through to a weaker source.
If no managed installation exists, a validated user-owned registration or pending
setup may retain its listing identity after removal from the current directory.
This private lookup adds no managed definition or lifecycle authority. An artwork
change captures validated presentation once and reports its committed choice
without reopening the retained state. Existing local choices remain authoritative
across listing changes; favorites retain their stable IDs independently.

Imports accept static PNG/JPEG files with at most 16 MiB encoded bytes, 8192 pixels
per dimension, 8 megapixels and 32 MiB decoded pixel storage. Decoder allocation
limits also apply; destination pixel allocation is checked explicitly. A separate
library artwork lock serializes local import/thumbnail decoding, reset, cache
publication/clearing and unused-original removal without holding a game's operation
lock. Remote downloads and verified local reads have separate process-wide
budgets of six workers each. Conversion after a download uses the download
worker's allocation bound. Same-rendition retrieval serializes before allocating
the original or converting it. Expected slot revisions reject stale changes, including
reset/reselect cycles. Missing or changed originals retain the selection and report
unavailability through the artwork API; ordinary lifecycle reads do not read images.

Imports reserve tracked inventory before atomically publishing copied bytes, then
commit the choice. Interruption retains the previous choice and may leave an unused
record or original; retrying the import or explicitly removing that unused asset
resolves it. Inventory includes interrupted imports and is bounded to 4096 assets
and 1 GiB. Each reserved image has at most one fixed file in `artwork-staging`;
retry replaces only a matching partial copy, and explicit unused-image removal
also discards that bounded incomplete copy. No random temporary-file accumulation
is possible across repeated import interruptions. Staging is excluded from payload
exports. Originals remain until explicit unused-image removal. Thumbnail failures
cannot prevent choosing a validated original. On-demand PNG thumbnails fit within
384 by 576 pixels and 1 MiB each, and show the original as displayed: Core applies
its embedded EXIF/PNG orientation to the bounded derivative only, and ignores older
unoriented cache entries (thumbnail format version 1) so they are rebuilt. The
same shared decoder orients IGDB cover and catalog-media derivatives. Recorded
`width` and `height` (local assets and catalog media) remain the stored pixel
axes of the unmodified original, because the destination handoff compares them
with the decoded bytes; the hero role separately refuses an original whose
orientation turns it a quarter turn. Fetched catalog-default IGDB JPEG originals
are limited to 16 MiB each. Their separate 64 MiB cache verifies content hashes and rebuilds missing or corrupt entries. It
shares the existing 64 MiB limit with disposable thumbnails. When the cache
needs space, it considers the oldest recorded filesystem access or publication
time first. Access-time fidelity depends on the volume. A derivative write
protects its source from eviction, and already-returned thumbnails live in
memory. A locked entry can remain for a later pass. One fixed staged file per
kind bounds interrupted writes or cache clearing. Publication of an original
can require up to 16 MiB of additional working space.
Catalog cover retrieval checks validated cached bytes before process-local retry
state. Request timeout/connect failures and HTTP 408, 429 or 5xx responses
retain their network error for 30 seconds after completion. At most 256
requests are tracked by canonical root, durable library, cache epoch and
rendition. A rendition retains failure information separately for up to eight
IGDB source IDs. Idle entries may be evicted and a full active registry
refuses more work. Integrity, decode, filesystem, publication and other HTTP
failures are not retained.

Remote cover and catalog media derivatives are retained on disk and reused
after restart. The cache key includes the admitted original digest, role, fit
bounds, PNG format and orientation recipe version. Media keys also bind the
admitted original dimensions. The cache file carries a source binding and a
checksum tied to the key and PNG bytes to detect damage and misplaced entries.
When a verified publication finds an unreferenced cached original, Core uses
the source bindings to remove its derivatives before removing the original.
A derivative without a readable source binding ages out under the cache budget
or is replaced the next time its rendition is requested. The binding does not confer
admission. Core still resolves the current artwork and verifies the original
digest before reading a derivative. It regenerates a missing or damaged
derivative with the same bounded decoder and atomically replaces the cache
file. Derivatives too large for the existing entry bound with the checksum
are returned to the caller without persistence. Unexpected files or symlink
paths are retained and rejected.

Clearing the cache advances a small durable epoch under the artwork lock
before deleting files. A retrieval bound to the old epoch fails closed before
publishing, including after waiting for a download slot. Another current client
uses the same epoch. This excludes disposable files and retry state from
durable choice or provenance, and leaves installed artwork originals in the
existing store.

Library metadata format 3 exports logical choices and local asset identities with
an explicit `artwork` payload root. Moves and metadata/content imports use existing
reviewed copy, exclusive ownership and recovery machinery, verifying both original
hashes and decoded dimensions before publication. Metadata alone contains no image
payload. Formats 1 and 2 remain importable with empty artwork state and reject
artwork fields; disposable `artwork-cache` files are excluded. Per-game save backups
continue to cover saved data; whole-library backup copies include the artwork root.

Desktop owns native file selection and routes each read/change through a library
generation check. Artwork reads reuse Core's resolved catalog on the same
library lease when SQLite reports the same data version. A later commit,
backward clock movement or expiry of the signed catalog, selected definition,
publisher policy or listing ends reuse. A resolution that used a fallback is
rechecked on the next request. Choice reads stay live. Before publishing a
fetched original or returning a thumbnail, Core revalidates the applicable
listing and Desktop checks the library generation again. React displays core results through a disposable cache for the
visible viewport plus at most 256 inactive previews (bounded by encoded size) per
generation. Local-choice reads run for up to four ports at once while each port's
slots stay ordered; mutations and local thumbnail decoding run alone because Core
refuses a contended artwork lock. IGDB thumbnail retrieval uses a separate
drain of `maximumRemoteRequests` requests, which must equal Core's limit because Core
refuses rather than queues excess work. Cards prefetch 800px vertically ahead of the
viewport and an already-loaded image stays displayed while its card is offscreen.
The selected game's artwork has first priority, followed by the actual
viewport and nearby prefetch. When all six general requests are active,
up to four visible requests can probe the disk without queuing downloads.
An explicitly transient failure retains a matching displayed image and can
retry after 31 seconds and again after a further 62 seconds while visible.
Undispatched requests
are keyed by port/slot, share the inactive-preview retention bound and recheck
current state and viewport interest before IPC. A refreshed choice replaces queued
work, and offscreen queued work is discarded so current covers can proceed.
The native adapter checks verified local bytes in a separate bounded worker
pool. A miss may wait for download admission and repeats the generation and
source lookup when admitted. A dispatched worker retains its permit while
running, including after an IPC waiter cancels. Queued renderer
reads are discarded when their view no longer needs them, and stale completions
cannot replace a changed choice or generation. Visible cards load asynchronously and preserve
the cached image while refreshing. PNG data URLs carry only bounded core thumbnails;
the renderer never reads original files or changes the content-security policy.
Picker cancellation, closing the editor, changing ports or changing libraries
invalidates the pending intent before mutation. Pending picker and queued-change
intent also binds the exact display-cache instance, including catalog changes in
the same library. An already-dispatched change still belongs to core; after it
settles, a replacement cache reads the current choice after any earlier pending
read instead of reusing obsolete catalog results. Controls remain busy during
reconciliation, disclose read failures separately from the committed change and
avoid restoring focus from an obsolete cache. Core still checks the selected slot
revision. Titles, status and actions stay outside portrait/letterboxed covers;
detail images are optional. Reset preserves imported originals. Source information
reports the original filename, dimensions and import time, with author/license
explicitly unavailable for local imports.

Generated fallback style 1 binds a SHA-256 identity, initials and one of six theme
palettes to the exact catalog port ID, display name and slot. It uses no external
image bytes or network access. An available local import resolves ahead of that
fallback. A missing or changed selected import remains the durable choice while core
resolves the fallback; restoring the same bytes resolves the local import again without
substituting another asset. Reset clears only the local choice and resolves a mapped
catalog cover when present, or the same deterministic fallback otherwise.
`resolved_source` describes that core decision, not a promise
that a client decoder rendered the bytes. If thumbnail transport or browser decoding
fails, Desktop publishes the failure through its disposable cache, renders the same
core-provided fallback and discloses that actual rendered source without changing the
durable choice. React consumes the core identity, initials and palette rather than
deriving its own per-card fallback.

The catalog may provide an additive, reviewed IGDB cover mapping with distinct
game, cover and CDN image IDs plus the expected image digest. Core resolves a
valid local choice first. For automatic covers, the port's direct mapping takes
precedence. A listing without a direct mapping can inherit a reviewed
underlying-game cover from the current catalog when the original-game identity
and single declared edition match across listings. Conflicting mappings,
unknown editions and multiple offered editions leave the generated fallback.
An explicit cover collection keeps its members. Artwork readback also checks
the current inherited mapping so a donor change cannot return stale art.
The Desktop host remains a thin adapter. Core
fetches only the fixed IGDB cover CDN path, without Twitch credentials or a
client-side catalog search; a bounded JPEG is checked against the catalog digest
before decoding, and its original bytes are retained in the disposable shared
cache. A shared HTTP client pools connections while retaining redirect refusal,
the five-second connect limit and the fifteen-second request limit. Every cache
read rechecks that digest before reusing or deriving a thumbnail. A missing, changed or
unreachable image falls back in the renderer without blocking library or port
operations. The catalog mapping is presentation data, so a reviewed signed
catalog update can correct it without changing the installed app. An absent
mapping retains the generated fallback. Cached remote originals are named by
their catalog content digest, so a corrected or withdrawn mapping is never
resolved from its earlier bytes. Each remote-original publication, under the
artwork lock, also removes cached IGDB and catalog-media originals and their
identified derivatives when no
currently resolvable port references: the current catalog plus retained
installed, registered and unfinished-setup identities. Local-import thumbnails
and interrupted staging keep their own repair paths. If those references cannot
be established, or an entry cannot be removed, it is retained and only the
64 MiB size bound applies. Each service judges references from its own catalog
snapshot, so processes holding different catalogs may refetch each other's
covers; that costs network only, never a local choice. Provider terms and image withdrawal
remain separate from local file integrity and executable trust.

The [independent definition delivery contract](DEFINITION-DELIVERY.md) keeps
successor definition admission, retained source/execution/persistence contracts
and operation eligibility in core. Successor admission and capability examples
remain test-only design fixtures. The format-1 loader retains its frozen contract;
new installations now retain the admitted catalog content described below.

## Retained installation contracts

An official `user-prepared` release keeps a non-owning registration in library
SQLite, separate from managed installations and their manifests. Core records
the canonical outside path, accepted immutable extracted-tree identity, exact
definition selection, and retained catalog/source contract. Registration and
each launch recheck the tree; launch uses the retained contract so a later
definition cannot silently reinterpret already registered files. The existing
launch supervisor records whether its session uses a managed install or an
external registration. For external sessions it neither writes an install
marker nor collects, backs up, restores, relocates, or removes player-owned
files. CLI and Tauri call the same core preview, authorization, registration,
launch, and registration-only removal operations.

The exact ReGaiden 0.4.1 Windows opt-in also declares a non-owned shared
preference file. Core resolves SDL's roaming directory through Windows without
creating it, fingerprints the current account SID and resolved path in the
review, and requires a separate acknowledgment before issuing registration
authorization. CLI uses an explicit acknowledgment flag and reviewed digest;
Tauri presents a separate native disclosure and positive acceptance. Generic
registration consent cannot authorize the new scope. Retained metadata carries
the accepted account/path, without freezing ordinary preference contents.
Readiness and launch recheck the account, location, safe ancestors and regular
single-link leaf, including immediately before spawning. Core never creates,
migrates, backs up, restores or deletes this shared data. Other runtime copies
can rewrite the same file and discard unknown entries; this contract provides
neither private isolation nor a cross-application lock.

The exact SMB1R 1.1-stable Windows opt-in reuses this non-owning shared-write
boundary for the effective APPDATA/SMB1R directory. It binds account and location,
requires separate consent, accepts only the exact five-file immutable stock tree
and fixed disabled-mods arguments, and has no portable marker or local fallback.
Core does not seed the original or own shared data. A bounded read-only check
requires the exact recognized World original at baserom.nes and constructor-free
settings before launch, including the immediate spawn check. The selected Godot
ConfigFile parser can instantiate objects/load resources: disabling mods alone
is insufficient. The conservative settings filter rejects constructors, unsafe
paths, non-single-link files and excessive bytes/depth/token work. It is not a
Godot parser, sandbox or cross-application lock. Missing/unsafe manual inputs
report preparation_required without offering managed preparation. Staged template
version 10 makes the new executable semantics explicit; versions 1–9 are retained.

The limited vanilla route also rejects Godot loader sidecars (.remap, .import
and .uid), custom levels/autosaves, blueprints, custom-character files and
extra resource packs. These can reach unrestricted Variant parsing or executable
scene loaders even with mods disabled. Existing import directories may remain
empty; generated BaseAssets PNGs and its root pack_info.json remain mutable.
Existing visuals.resource_packs settings must select only BaseAssets. Core
refuses unreviewed inputs without changing them; manual relocation is explicit.
This does not prevent a player from independently importing files while the
game is running and does not qualify the optional editor/import workflow.

For an inspected successor catalog projection, core carries an immutable exact
definition snapshot with the catalog for its selected port only. Catalog clones
share that snapshot; a newly parsed unrelated catalog does not inherit it. This
is origin retention, not another source/execution/persistence authority. The
existing qualification and manifest paths capture it without consulting current
discovery or reconstructing old bytes during preparation or manifest refresh.

Retained-contract format 2 stores the namespace, stable ID and exact index, entry
and shared leaf JSON strings inside the existing schema-6 install manifest.
Format 3 adds the exact authenticated selection identity: definition revision,
repository root, publisher grant and policy revision, metadata role versions and
digests, expiration, and index digest. The admission record must agree with the
snapshot before the catalog can be reused or recaptured. Neither format has a
parallel canonical `catalog_json` authority. On read, core checks bounds, identity,
index-to-content digests and all current supported contract semantics. The existing
immutable manifest digest covers both the snapshot and admission record. Format 1
continues to retain canonical legacy catalog content. Format 2 remains readable as
exact supplied successor content but does not acquire invented authentication.
Pure decode caching is bounded to one exact format/content pair and never caches
filesystem integrity, source admission or revocation decisions. The index and individual definition entry keep 4 MiB bounds. A complete
projection may use 16 MiB. Selection rows have their own 16 MiB serialized bound.

SQLite writer protocols 25 and 27 prevent older clients from discarding exact
successor bytes and authenticated admission provenance respectively. They change
no table layout and use the existing exclusive migration lease. Existing legacy
and format-2 installs remain readable; no historical snapshot or authenticated
provenance is invented for them. An unselected port in a shared projection cannot
inherit the selected definition's identity.

For legacy and embedded catalogs, core captures a canonical, self-contained
projection before publishing a new installation, adoption, or prepared derivative. Schema-6 installation
manifests include the port identity and complete referenced source graph, covered
by the existing immutable manifest digest. Keeping the complete bounded catalog
avoids a second mutable database or a missing sidecar during moves and exports.
This trades repeated catalog bytes per version for a single atomic payload and
an independently readable contract. The retained catalog uses the 16 MiB signed
catalog limit and rejects unknown or discarded semantics. SQLite writer protocol
60 raised that limit from 4 MiB: it rebuilds `catalog_state` with the larger BLOB
checks and makes older clients, which refuse retained content above 4 MiB, refuse
the library before they read or rewrite a manifest. A Core test and the CI size
guard reserve 15% below supported bounds ([size bounds](SIGNED-CATALOG.md#size-bounds-and-older-clients)).
Core memoizes pure decoding of the most recently validated exact content string,
bounded to one catalog. Each read still verifies the current manifest bytes and
digest; the cache contains no filesystem, source-admission, or revocation decision.

Launch, preparation, rollback, staged activation, recovery, verification, output
relocation, and save synchronization resolve each registered version's execution
and persistence definition from that verified manifest. Manifest refresh and
prepared derivatives preserve the original snapshot. Legacy schemas 2–5 keep
their existing catalog-based interpretation; reading them does not manufacture
historical evidence. New manifests always require a complete captured catalog.

SQLite schema 23 is a writer-protocol migration with no table-layout change. Its
migration ledger makes older clients refuse to open the upgraded library. An
upgrade requires exclusive library access, so previously opened clients must
release their shared leases before the protocol advances. API schema 43 adds `invalid_installation` to launch blockers;
an unreadable or corrupt manifest blocks its game without failing the entire
status list. Actual launch still performs immutable-file verification.

Schema 36 retains immutable curated GitHub repository/asset identities and their
first independently admitting policy hash within the existing publisher-policy
transaction. Bounded authenticated transition receipts preserve exact artifact
revocation, distribution withdrawal and future-acceptance loss independently of
current-grant replacement or expiry. Completeness markers prevent missing
identity or transition history from being recreated by policy retry. Acquisition
and cache publication recheck the exact artifact; critical installed verification
derives the artifact from the verified retained manifest and applies its
local-use hold for launch, preparation and recovery callers. A caller's mutable
verification projection cannot omit that authority check. This
history is neither another catalog nor an installed-version deletion rule; the
[definition delivery contract](DEFINITION-DELIVERY.md#exact-definition-availability-policy)
defines the explicit schema-4 capability and remaining qualification obligations.

Retained content is not a new admission authority. Metadata import continues to
check the current platform contract and compares retained execution semantics
with the existing frozen admission rules; a self-consistent hash cannot authorize
new launch arguments. Source registration still uses the admitted current
catalog. Installed launch resolves both registered and explicit source
inputs through the verified version-owned catalog, then rechecks their complete
payload/storage identity after adapter preparation. Legacy manifests retain their
current-catalog fallback. The shared source inspector takes an explicit catalog;
this does not register a new source, replace its baseline or authorize a new
publisher. Managed preparation also uses that version-owned source contract for
verification, its inspection report and the reviewed definition digest. Prepared
receipt validation uses the retained contract, so a later catalog edit cannot
invalidate unchanged prepared inputs. Actual source, setup tool, manifest or
prepared-output changes still fail the existing review and integrity checks.
Installed launch readiness uses the retained source and BIOS profiles too.
Within each status snapshot, source-health results are reused only for identical
profile content; two installed contracts sharing a profile ID cannot inherit each
other's result. Uninstalled sources retain their explicit unchecked state.
API schema 47 exposes successor install, preparation and launch assessments on the
shared port status model. Lifecycle entry points enforce the same core result;
legacy format-1/2 contracts retain their existing behavior because they have no
invented publisher identity. No new publisher, signing grant, or updater is enabled.

Portcove currently has one authority for catalog, source, release, installation, update, rollback, persistence, recovery, and launch behavior: `portcove-core`. The CLI and Tauri backend are thin adapters around it. The React frontend invokes Tauri commands and never owns installation state. External frontends use the public CLI and own only their presentation and platform-facing translation; they do not become another game-management authority.

```text
External frontend / launcher / script
       │ JSON, JSONL, exit codes; raw supervised exec
       ▼
  portcove CLI
       │
React UI ── Tauri IPC ───┤
                         ▼
                  portcove-core
 catalog ─ sources ─ releases ─ lifecycle ─ launch
                         │
                 SQLite + library tree
```

### When a definition changes kind

A game's definition can change between a registration route and a managed
route (design slice 5a, [#9749](https://github.com/boburning/portcove/issues/9749)),
or the game can leave the catalog. Installed state follows the contract saved
when it was registered or installed, never the current definition:

- **Registrations.** A user-selected or accepted-package registration keeps
  launching from its retained contract when the definition becomes managed,
  is restored, or leaves the catalog, also after a restart. Readiness, the
  resolved executable, working directory and arguments, the registration row
  and the player's files inside and outside the selected folder are unchanged.
  Core never converts a registration into a managed install and offers no
  managed install or update for that port while the registration exists.
  Registration-only removal review keeps working without a definition.
- **Managed installs.** When the definition becomes a registration route,
  a managed install keeps launching, verifying, rolling back in both
  directions between its retained versions, answering an update check and
  offering removal review, with install records and version, persistent and
  outside files unchanged. When the port leaves the current catalog, including
  when it is still listed without a definition, the same holds from the saved
  contracts (owner decision on #9749): rollback reaches only a version already
  retained on disk, still under the per-port lock, identity and critical-file
  verification, automatic pre-rollback snapshot and persistent-data
  synchronization of every rollback, and only where launch of that version
  would be permitted: Core assesses it through the same definition entry
  point and launch context as launch, including a grant's launch checks with
  the version's verified launch subject. A revoked or held identity, or a
  restrictive current grant over a retained contract without an identity,
  stays refused. The update check answers
  "no update" from the installed version without reading a provider or
  recording a snapshot, status offers no install or update for that port, and
  removal review and removal behave as for a present port. An id that is
  neither in the catalog nor installed remains unknown. While a client runs on
  its embedded fallback catalog, a game known only from the signed catalog
  takes this path too; its update check answers "no update", and a
  revocation the library already admitted is still honoured.

Two limits remain. A version whose uploader was accepted through
`accepted_uploaders` is re-checked against the current definition, so after
demotion to a route without that list its rollback is held
(`provider_uploader_not_continuous`); no catalog port uses the list today. A
signed managed definition demoted under an availability-only publisher policy
loses retained launch (`publisher_scope_required`), and a library that
established scoped launch checks refuses that policy as a downgrade and keeps
the managed definition. Generated definitions therefore never demote that way
(see the [design](design/AUTOMATIC-MANAGED-ACQUISITION.md)).

The tests that hold these guarantees are
`user_selected::tests::registration_keeps_its_retained_contract_across_promotion_and_demotion`,
`service::tests::prepared_registration_keeps_its_retained_contract_across_promotion`,
`service::tests::rollback_after_catalog_departure_uses_retained_versions`,
`service::tests::rollback_after_catalog_departure_refuses_a_revoked_retained_identity`,
`service::tests::rollback_after_catalog_departure_refuses_a_legacy_contract_under_a_restrictive_grant`,
`native_tar_xz_tests::managed_install_across_demotion` and
`managed_install_with_accepted_uploader_across_demotion` (Linux),
`native_portable::tests::managed_install_across_demotion_windows` (Windows),
and the publisher-policy tests
`demotion_to_an_availability_policy_escalates_retained_managed_launch` and
`curated_demotion_to_an_availability_policy_keeps_the_admitted_managed_definition`.
They are fixtures created through the current Core API; native Windows
behavior of a real game is not covered by them.

## Backup service ownership

The optional `BackupInventory.protection` block is a read-only Core projection,
not a second coverage ledger or an authorization. It identifies each managed or
registered external installation and keeps current catalog, verified retained
and effective checked persistence declarations separate. Collection candidates
are fixed entries and current pattern matches with metadata-only path states;
their presence does not establish recursive readability, copied contents or save
compatibility. Unknown retained contracts and partial registration reads remain
explicit. External runtime data is not automatically adopted. Credential-policy
notices and declared original-file inclusion retain their existing owners.

The latest completed port-scoped backup is selected from existing manifest-backed
history. It is not a claim that current data has been backed up, that the payload
has just been integrity-checked, or that an older game can load newer saves.
Desktop binds the snapshot to the selected port and active/previous/staged/external
installation identities and distinguishes current, pending and failed reads.
Existing assessments, reviewed restore consent, locks and execution remain
authoritative; software rollback remains separate from player-data restoration.

Restore review checks the existing unfinished-restore and backup-deletion guards
before loading the selected snapshot or offering its consent review. Preparing
restore records remain excluded by the execution guard. A restore-only recovery
hold does not hold deletion review of an otherwise usable snapshot. This preview
check supplies no authorization; execution repeats its guards under the port lock.

Restore review is read-only. Its fingerprint binds the selected backup,
canonical player data, installed identities and the active retained collection
contract. A bounded runtime snapshot distinguishes missing entries, directories
and file contents, including data created before first Play where the retained
native-portable or PSX contract permits collection. The existing closed runtime
credential policy validates omitted names and types without opening credential
contents. Canonical-only pattern names belong to the canonical fingerprint;
normal collection removing them does not manufacture a changed runtime state.
The safety-backup consequence reflects the files that collection will leave,
including direct-root and conservative uninitialized PSX behavior. Existing
coordinates use filesystem-resolved spelling, preserving Windows aliases and
distinct names on case-sensitive filesystems.

Execution consumes consent after a read-only state check under the port lock,
then collects current runtime data and makes the safety copy. It checks runtime
facts and the post-collection canonical snapshot again before publication. A
known refusal after preparation durably cancels the still-unpublished operation
before ordinary preparation cleanup, so recovery cannot publish that rejected
copy. Cancellation requires the exact journal/path identity, an intact staged
directory and no previous-data rename. An uncertain cancellation preserves its
journal and payload and reports that cancellation was not confirmed; it never
rewrites the journal from stale in-memory state or claims automatic rollback.

`PortcoveService` remains the public facade for create/list/review/authorize/
restore/delete backup operations. Its stable `BackupAction` and
`BackupActionPreview` DTOs remain at the existing public paths. The private
`service::backups` module owns their implementation, manifest decoding, inventory
classification, payload copying and fingerprint helpers. These helpers and the
persisted manifest representation are not exported. There is no new manager,
crate, public schema or adapter authority.

| Responsibility                                    | Owner and dependency direction                                                                               |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| Public backup methods and review DTOs             | Existing service facade; CLI and Tauri call the same API                                                     |
| Backup orchestration and private representation   | `service/backups.rs`, using library authorization/locking, durability and the existing adoption copy planner |
| Startup recovery and cross-lifecycle coordination | Existing service/recovery machinery; calls the same crate-private backup-directory identity check            |

The existing Cargo-metadata architecture gate retains the core/adapter dependency
rules. Rust module privacy keeps backup implementation helpers inside their owner;
the public API doctest pairs an available action type with a rejected internal
manifest import. Other service responsibilities remain incremental #925 work.

Managed launch input observation belongs to the private
`service::launch_preparation` module. It reads the retained catalog, current
definition restrictions, source identity, readiness, preparation receipt and
immutable installation qualification without collecting/restoring saves or
preparing adapter files. Its private input representation describes current
facts; it grants no mutation or process authority and is not retained across
requests. The existing launch supervisor consumes it immediately under its port
lock and operation checkpoints. Explicit preparation preserves save collection
and restoration, then rechecks the executable, prepares adapter data, rechecks
source identity and refreshes the setup manifest before the unchanged supervised
spawn. External-runtime preparation and durable launch-session ownership remain
with the existing service facade.

Creation locks the port, reconciles collectible user data under its retained
launch/prelaunch contract, writes and syncs a
bounded preparation identity before copying, then writes the private payload and
manifest before publication through the existing backup-directory durability
helpers. New manifests bind their backup ID to that staging name through an
optional field; legacy published manifests remain readable. Restore records
lifecycle intent,
uses the existing port lock and one-use state-bound authorization, validates and
stages the selected payload, and creates the safety backup before replacing live
data. It records payload publication and metadata commit before retiring retained
recovery data. Normal restore and recovery validate the current port, a safe
single-component operation identity, and the exact library-owned recovery,
user-data and previous-data paths before mutation. Unrelated family payloads,
symlink ancestors and existing nondirectory roots are refused; a rejected
preparation cleanup retains its journal and tree for review. The released phase
and replacement flag remain compatible. Deletion rechecks its content-bound review under the port lock,
records the prepared intent, quarantines with no replacement, records publication,
removes only that quarantine, then records metadata commit and retires the journal.
The existing restore/deletion fault points and recovery rules still distinguish
those phases; activity finalization remains separate from payload publication.
Backup inventory probes the per-port lock to distinguish live staging from idle
owned preparation without changing the lock owner payload. Read-only game-settings
views hold a shared port lock: they admit each other, block writers only for the
read, and never replace the owner record. A port writer refused only by shared
readers retries for at most thirty seconds, because one settings view reads status,
the retained catalog and critical files under its shared lock, then reports the
port busy with
`held_by: read_only_views`; a writer refused by another exclusive holder reports
it at once with the last published writer's operation, which is advisory because
inventory probes publish no record. Probes never wait. The detailed backup
durability contract below owns stage classification and filesystem guarantees.

Core settings change-sets review up to 16 declared keys in one logical
configuration file. The retained declaration determines the order and each
key's reset value. The review binds the durable library, exact installation,
materialized setup when present, original bytes, file custody and the entire
postimage. Core recomputes that binding under the port lock before writing.
The canonical file and its optional runtime projection use the existing
journaled publication and recovery path. A pending setup switch holds review.
Settings changes leave Mods revisions and selection under the Mods owner.
Legacy single-setting requests still emit and recover version-one journals.
Pending version-two journals require a change-set-capable client for recovery.
When apply has begun, an error carries the operation ID and the observed
outcome. A verified write with failed readback reports an applied outcome.
If journal state is unavailable, Core reports an unknown outcome.

## Steam shortcut compatibility boundary

The Tauri host owns the operating-system-facing adapter for a deliberately
selected Steam installation and user profile. Its registered
`preview_steam_entry` and `apply_steam_entry` commands derive the installed
port, active library and compatible standalone-CLI identities from the host;
React's `SteamEntryControl` offers Add/Repair/Remove review for one installed
game in its technical actions. The renderer supplies the selected Steam folder,
numeric profile ID, operation and reviewed plan hash, not game-lifecycle
authority. Core continues to own the installed game, update, rollback,
persistence and launch behavior. The Steam-facing route returns to the public
standalone CLI.

Valve documents adding a non-Steam shortcut through the client, but does not
document a supported shortcut-writing API. The host's `steam_entries` writer
therefore labels per-profile `shortcuts.vdf` access as a reverse-engineered
compatibility boundary. Its bounded binary-VDF reader preserves field order,
casing, unknown fields and raw 32-bit values for the supported object/string/int
encoding and fails closed on other encodings or ambiguous keys. It does not depend
on a general VDF package or make unqualified promises about future Steam formats.

Plans bind the exact selected installation/profile, complete file identity,
Portcove library identity, standalone CLI path, selected ports and proposed bytes.
The host observes the Steam process and obtains a separate native confirmation.
After consent it reconstructs the host context, checks the installed game,
library, CLI and complete plan again, and accepts only a closed-client
observation. The writer reacquires a per-profile lock, rejects candidates beyond
its parser limits, and preserves a content-addressed regular-file backup.
Publication
evacuates and rechecks the reviewed source before a no-clobber same-directory
handoff; a concurrent destination or changed source is preserved instead of being
overwritten. A durable journal distinguishes an abandoned pre-commit operation
from a completed replacement. A retained journal blocks ordinary preview/apply;
the writer has a bounded recovery helper, but no renderer recovery command or
automatic replay is claimed. An unrecognized identity preserves the journal,
staged bytes, evacuated original and backup for inspection. The owned entry
marker is narrow reconciliation metadata, not another lifecycle database.
Repair changes only target, working-directory and launch-option routing (or restores
a missing name), preserving Steam/user names, artwork references, tags and unknown
customization. Remove requires the exact marker and never touches the Portcove
installation or library.

The selected-game Desktop flow can mutate an explicitly chosen local shortcut
file after review and confirmation. It does not discover profiles, select a batch,
write artwork, or establish compatibility with a real Steam client or every
profile/version. The [Windows native fixture evidence for the reviewed
journey](https://github.com/boburning/portcove/issues/292#issuecomment-5769276812)
exercises Tauri interaction and an isolated Steam tree, not Steam-client launch,
Stop/return, packaged behavior or Steam Deck. The [Steam integration
contract](INTEGRATIONS.md#steam-and-steam-deck-without-decky) owns the remaining
#292 selected-game and artwork scope, #290 manual Deck route, and separate
platform/device qualification; these are not implied by the controlled writer.

## Public launch observation

The external Playnite example in `integrations/playnite` consumes only the public
standalone CLI and public Playnite SDK. It owns launcher presentation, literal
process arguments, schema checks and a last-launch reference pointer. Core owns
all durable outcomes; the pointer stores no parallel operation or installation
state. A framework-native JSON reader avoids shipping an additional runtime JSON
assembly into Playnite. SDK and framework targeting dependencies are build-only
and lockfile-verified. Desktop remains a direct core adapter.

External launchers may supply a UUID to CLI `exec` and query `launch show` through
core's existing retained launch-request record. CLI input parsing normalizes UUID
syntax; core remains the authority for request reuse, port exclusion, acceptance,
exact process identity, cancellation and terminal save collection. The read uses
`Library::launch_request` before service recovery initialization, so observation
cannot advance a retained operation. API schema 42 exports the nullable core record.
API schema 49 adds explicit `launch recover` for an unfinished request whose
recorded supervisor has exited. The CLI delegates to the same core recovery used
by Desktop startup: live supervisors, spawning ambiguity, missing process-start
identity and changed installs still fail closed, while a recoverable request waits
only its exact child identity, collects from its exact install and finishes failed.
After child exit is verified, recovery persists `Collecting` before copying saves.
A failed copy retains that phase for retry, including sessions whose child exited
before its process-start identity could be recorded. Ambiguous running sessions
still require manual review.
No daemon, adapter job store or machine output inside raw game streams is added.

API schema 50 exposes core's independent operation-event schema version in the
shared capability document. CLI and Tauri continue to serialize the same
core-owned value; external lifecycle clients negotiate it before consuming JSONL,
while launch-only and read-only library clients need not adopt an unused event
channel. This adds no event authority to either adapter and does not couple API
envelope evolution to operation-event evolution.

Event schema 3 adds an exact `source_candidate` notification emitted while
bounded source discovery hashes selected files. It is provisional, carries no
registration authority, and cannot substitute for the completed report or
saved-root snapshot. Desktop renders candidates during a scan, then replaces
them with core's completed snapshot; source import still requires a fresh plan.
Saved-folder inventory, snapshot reads, scans and add/relink/remove intentions carry
an originating library generation. Native workers validate that generation when
acquiring their service; an outgoing lease may finish in its original library,
while queued stale work refuses instead of resolving a replacement library.
Desktop discards picker, preflight and review continuations after their originating
view is disposed. Readable folder inventory remains available when an old scan
payload is unreadable. An explicit fresh scan reaches Core, which retains sole
authority to recover corruption or refuse unsupported saved reports.

The current Desktop workspace owns the ephemeral saved-folder scan observer.
Opening a selected game's details and returning to Settings preserves that
request's progress, provisional matches and cancellation target, and does not
start another scan. Settled or disposed-workspace callbacks cannot populate a
new observer. Library replacement disposes observation without automatically
cancelling core work; this is not a durable scan intent or restart guarantee.
When Core confirms a fresh resumable snapshot, Desktop keeps its earlier matches
visible alongside new events during the next bounded batch. Fresh scans, stale
snapshots and restart-required checkpoints do not carry matches into the live
view. These observations still require ordinary registration and Core plan
revalidation; continuing a scan grants no additional setup authority.
The same workspace retains the last completed one-off search for its exact
folder and file profile. Reviewing it opens the completed report without
another search. The Inbox and saved folders have separate results. Reopened
matches require a fresh Core import plan for the same identity before any
registration. Changing libraries discards the retained one-off report.
Desktop also keeps an ephemeral selection of up to 512 independent ports (the
Core batch bound) for setup review within the current library workspace.
"Select all eligible" adds every currently reviewable port except ports that
share a source profile with another catalog port, even one that is installed
or blocked; those alternative implementations are counted as games needing a
version choice and are selected individually. A matching observed game or BIOS source
must already be registered, and current Core action availability must allow
installation before a selected item can request its existing game-details review.
For a saved scan with more matches than its preview, Core reads the retained
rows that match current registrations by profile, path and digest. The read
checks the expected scan summary, catalog and saved folders in the same
transaction as the match and registration rows. Desktop can include those
games in setup review immediately, while the file results stay paged for
browsing.
The explicit review request is consumed once after the matching detail is active
and calls the existing Core installation planner; leaving that detail invalidates
the request. Applying installation still requires the ordinary review consent.
Details/back preserves the selection; library replacement discards it. A changed
scan, missing registration, unavailable action or failed workspace refresh pauses
the affected review without deleting the choice. Selecting or opening an item
does not register files or apply installation, or imply completed setup. Choosing
Review requests a fresh plan for that item; plans are never batched into consent.
Desktop presents core's optional completed-scan coverage with cumulative batch
counts and explicit unknown remaining-entry counts. A refreshed, matching
snapshot with a resumable frontier offers Continue scan. A retained scan ID
also offers Finish scanning these folders. Core binds Finish to that scan ID,
publishes each bounded batch, and retains those results if the player cancels.
A required restart offers Start new scan. Continuation preserves the fresh
saved snapshot's limits, including a smaller CLI-created batch budget. Limits above Desktop's existing caps are refused with CLI/narrower
folder guidance; a new scan retains Desktop's default budgets. Core revalidates
the actual input and continuation fingerprints before execution.
A skipped raw ISO can carry Core's direct-check profile choices for managed
OpenGOAL. Desktop reuses the reported path and the selected game's ordinary
source review. That check streams the original within the existing runtime
source byte limit. The pinned extractor still validates the disc for setup.
Exhausting the folder frontier does not erase skipped files or imply gameplay
support. Older snapshots retain the ordinary Scan saved folders action.
The Playnite reference client negotiates event schemas 2 and 3 independently
from API schema and validates candidate fields without changing lifecycle state.

Core `windows_runtime` owns the advisory Microsoft runtime prerequisite report.
It reads the current installation's launch program and shipped DLLs with fixed
bounds and without execution, then asks a host-facts seam whether each runtime is
present; only the Windows host answers, so other hosts and unreadable or limited
inputs stay unknown rather than missing. `Library::runtime_prerequisites` is an
on-demand read for one port and stays out of the all-ports status read, which
would otherwise open program files on every refresh. Launch-session views attach
the same report to `dll_not_found` and `dll_init_failed` explanations while the
session's installation is current. CLI and Desktop only present it; the report
never blocks launch, and Core recognizes the official Microsoft download pages it
names as reviewed links. Running Microsoft installers is outside this boundary.
Install and update review move the same report earlier: when an `InstallPlan`
would activate a verified package already on this computer (`use_staged` or
`reuse_retained`), Core runs the assessment over that package's launch program
with its folder as the installation root and this host answering presence, and
attaches it as `runtime_prerequisites`. A download plan has no package on disk
yet and carries none. The field is outside review digests, and it adds no
request, download, process or consent. It never changes activation, success,
rollback, locking or persistent data. Non-Windows hosts and non-Windows programs
carry no report.
The same assessment reads release packages: listing-artifact inspection runs it
over each platform-true Windows player of the extracted, verified package, with
the package root as the installation root and no host asked, and reports each
player's `runtime_requirements` (runtime, architecture and the imported DLL
names or `.runtimeconfig.json` framework read as evidence). It carries no
presence and no link, a partial inspection stays partial, and nothing reads it
for catalog, install or launch decisions. The same inspection nominates
package files whose names look like setup manifests (`manifest_like_members`:
path, size and SHA-256, outside the package root's `mods/`). It hashes them
only; nothing parses or uses their content until a reviewed reader exists
([design slice M0](design/VENDOR-RUNTIMES-AND-SETUP-MANIFESTS.md#12-mergeable-slices)).

API schema 51 exposes one core-owned activity feed. Core reads every current,
failed-needs-attention, and lifecycle-recovery-owned row from the same SQLite
snapshot as a bounded newest-first terminal window, deduplicates by durable
activity UUID, and returns deterministic start/row ordering. Its protected-set ID
lists and completeness fields prevent CLI, Tauri, and React from interpreting a
history limit as complete operation state. Workspace hydration performs the same
read inside its coherent transaction. React may visually bound ordinary terminal
history, but it must retain every core-classified current, attention, or recovery
row. No adapter owns a second activity or recovery authority.
Core retains at most 1,000 ordinary terminal rows across success, cancellation,
and failure; retained failures remain classified as attention-required until the
oldest terminal evidence is retired by that policy. Running rows and
lifecycle-owned recovery rows are protected independently from the terminal
retention bound, so repeated ordinary failures cannot grow the retained terminal
ledger or activity response without limit.

## Public library identity

Core exposes its existing database identity with the effective library root through
`Library::identity_record`. CLI `library identity` and generation-bound Tauri
`get_library_identity` are thin reads of that record under the library lease.
The same ID continues to protect output-root ownership; there is no second identity
store or adapter SQL. Managed moves preserve it, while supported metadata/content
imports retain the destination's independently initialized identity. The identity
command was introduced in API schema 41; metadata and database formats are unchanged. The public ID is opaque and is
not an authentication, trust or qualification claim. See [CLI identity semantics](CLI.md#library-identity).

## Desktop command-line handoff

The native host reports the effective library and discovers a separate CLI beside
Desktop or in absolute PATH directories. Discovery reads file metadata and never
executes that program; it supplies a path, not a version or trust attestation.
The request binds the current library generation. React formats documented CLI
arguments and shell syntax as presentation, including an explicit library root.
It labels missing executables or source inputs as templates and exposes program
and argument-array fields separately. This creates no independent lifecycle
state or command authority: the standalone CLI validates and executes through core.
Desktop continues to call core directly.

## Recently played shortcuts

Core's `PortcoveService::recently_played` projects successful-launch history,
newest first and capped at ten, onto ports in the current catalog that still have
an active installation or registered external runtime. It is a read of the same
`launch_history` that drives Continue; it assesses no readiness and adds no
history authority.

On Windows the Tauri host mirrors up to five of those games into a "Recently
played" category of Portcove's taskbar jump list. It rebuilds the category on a
worker after startup publishes the library, after an observed launch finishes and
after a library selection or transfer, so CLI launches appear at the next of
those points. An empty read removes the category, and a failed read (for example
a library that did not open) clears it rather than keep another library's games.
Entries the player removed from the jump list are not added back. Failures are
logged and never affect startup, play or a library change. Other platforms
compile the refresh as a no-op.

The jump list belongs to a taskbar identity. When the running executable is the
registered current-version NSIS installation (the fail-closed check in
`windows_installation`), Desktop sets its process AppUserModelID to the bundle
identifier `io.github.portcove.portcove` before any window exists. That is the
identity the installer stamps on its Start menu and desktop shortcuts and under
which its uninstaller deletes the jump list. The list is then written under that
ID and each entry carries it, so windows started from an entry group with the
installed shortcuts. Development, fixture and portable runs keep the default
per-executable identity and never write the installed application's list.
Because that check fails closed, an installed run that
finds an ambiguous or stale second registration, a version mismatch, a reparse
point or an unreadable or oversized Uninstall inventory also keeps the
per-executable identity; that run's list then does not appear on the pinned
button, and a debug log names the failing stage. Shipped releases are
current-user NSIS installs. An existing pin created from a window that had no
explicit identity (the installer's post-install launch, an updater relaunch or
starting the executable directly) may show as a separate taskbar button after
this change.

Each entry starts the Desktop executable with exactly `--portcove-play
<port-id>`. Desktop registers no URL scheme, protocol handler or listener for
it, so web content cannot produce the argument; a local program that can start
Desktop with arguments gains nothing beyond the ordinary launch command. The host
accepts only that exact form with a bounded identifier and keeps it as a one-shot
request that the frontend takes once, after the workspace has its catalog and
statuses. A game that can play directly uses the existing Continue launch path;
one that needs attention opens its details; an unknown or removed game opens
nothing. Core's launch path still owns readiness, per-port locking and
executable trust. When the process uses the installed identity, Desktop also
registers Tauri's single-instance plugin first: a later launch, including an entry
used while Portcove is open, passes its arguments to the running window through
the operating system's single-instance channel and exits. The running window
parses them with the same exact-form check, replaces any request the frontend has
not taken, announces `portcove://play-request` and comes to the front; the
frontend takes the request and routes it as at startup, in the library that window
already has open. Development, fixture, portable and isolated runs of a
non-installed executable never register the plugin, so they keep starting independent instances; such a run
started from an entry opens its own window, holds its own shared
application-runtime lease and opens the saved library selection. The plugin keys
its single-instance channel by the bundle identifier only, so an isolated run of the
installed executable (for example one using `PORTCOVE_PREFERENCES` or
`PORTCOVE_LIBRARY`) forwards to an installed instance already running in the same
session instead of opening its own window; isolated native runs should use a
non-installed executable. A forwarding launch completes its diagnostics session
before it exits. Two windows
refreshing at once each commit a complete list, and the last commit wins. The jump
list and forwarding have not been observed on a native Windows taskbar.

## Desktop library handoff state

GitHub authentication status extracts an owned HTTP observation before awaiting
the network. The observation retains its request and credential-source facts,
without retaining the provider or library lease. Pending library-bound work still
blocks an exclusive handoff through Core's existing lease checks.

Desktop retires event progress when a current Core activity snapshot explicitly
reports that exact activity as succeeded, failed or cancelled. Queued events for
that retired identity remain suppressed until the workspace owner ends, even if
the activity later leaves the bounded history window. This only removes stale
progress; it does not synthesize a completion event or mutation outcome. Missing
records, failed reads, running cancellation requests and parent completion do not
establish that another operation stopped. Durable reports and existing execution
guards remain authoritative.

Library selection and transfer share the same adapter initialization lock. Either
in-flight handoff excludes another switch, move, import or recovery transfer before
it can replace the active adapter state. After blocking new adapter readers and
dropping cached leases, both wait up to two seconds for previously dispatched reads
of the actual outgoing library to settle. Explicit recovery paths are not probed
before Core validates them. A transfer's failed wait still follows its existing
reopening and generation invalidation; the subsequent Core operation independently acquires its
exclusive lease and revalidates its plan or recovery state. This wait neither reserves authority nor
retries a mutation. Bootstrap captures the library and its
generation under that same lock; successful selection and every attempted transfer
publish the reopened state and new generation together. A transfer error can follow
committed changes or reopening through a relocation receipt, so it also expires
earlier reviews. Rejected overlapping handoffs leave the owned operation untouched.
Reviews from the previous generation must be requested again. Read-only adapter
commands never hold that lock while Core works: game setting, setting review,
capability and mod setup reads resolve the service at their generation, release the
lock, and reject a result whose generation changed meanwhile, so one slow read cannot
queue every other command behind it. Applying a game setting binds the same way without the afterward check, so a committed change is never reported as refused; a switch cannot redirect it while its service holds the library lease, and waiting on the port lock never stalls other commands. An in-process settings access lock, taken exclusively by an apply or a setting review after releasing the adapter lock, and shared by those reads, keeps a read from meeting either one's exclusive port lock, which would refuse it. Like other reads, one still running after the
two-second drain makes a switch or transfer report the library as in use and restore
the previous state. Within one process, Core admits no new shared port reader while a
writer waits for existing readers, so overlapping read-only views cannot keep a player
action refused as busy; every such wait stays within the writer's thirty-second
yield budget, and readers in other processes are not ordered. Core still owns library leases, copy verification,
persistence, transfer journals and durable library selection; this is host-state
coordination, not another domain authority.

Desktop backup creation and rollback carry the library generation captured by
the detail action. Their blocking workers check that generation before resolving
the Core service and entering the mutation. A delayed action from an earlier
library is rejected with the existing library-changed conflict instead of being
redirected to the newly selected library. Core retains backup and rollback
authorization, locking and durable behavior.

Install, verification and opening the data directory also carry the detail
context's generation into their workers. Launch from game details or the browser
Continue action resolves the library and generation together inside its worker;
the completion observer retains that selected library. A library switch rejects
an obsolete request before it enters these actions, rather than changing their
target. Work already admitted against a captured library retains its existing
Core operation and supervisor lifetime.

## Existing-install adoption review

Core's adoption preview binds both the source copy plan and the destination:
output preference, current active installation, copied persistent paths and current
saved-data identity. It reuses catalog persistence rules and reviewed tree hashing.
Authorization is checked under the existing port lock; the reviewed output root is
used for copying, and destination/saved-data identity is checked again before
publication. Catalog-selected saved data is merged with matching files replaced;
there is no automatic safety backup. Original folders and retained versions remain.
Existing journal recovery may finish verified publication and saved-data transfer.

The shared saved-data transfer checks destination directories, files and their
ancestors before creating directories or copying files. It refuses observable
symbolic links, including dangling links and ordinary Windows junctions, and
continues to skip source links. These checks are non-atomic and ignore metadata
errors; they do not provide race-free containment, hard-link protection or coverage
of every reparse-point class. A refusal after metadata commitment retains the
registered installation, staged saved data and journal for correction and recovery.
Earlier matching regular files may already have been replaced; this is neither an
atomic whole-tree merge nor automatic rollback.

Desktop transports this core preview under the selected library generation and
retains backend-owned native confirmation. Its detailed review names destination,
preserved state, lack of a single undo and interruption behavior. When the preview
includes saved-data paths, the review places a prominent replacement/no-backup
warning and affected paths beside the saved-data destination, and repeats the
warning in native confirmation. Once applying, dismissal and path editing are
disabled because adoption has no supported cancellation. React owns only the
review request and pending UI;
core remains the only copy/persistence/authorization authority. CLI schema 40
versions the extended preview; no crate boundary or dependency changes.
When an unscoped folder matches multiple catalog ports, Desktop offers only the
detected IDs. Choosing one requests a fresh core preview for that ID before the
copy action is enabled; the native confirmation and authorization receive the
ID and fingerprint from the reviewed preview. Path, selected-port, or library
generation changes invalidate that ephemeral choice. Focus moves to the stable
dialog title while a chosen port is re-reviewed, then to its selected-plan
identity; a failed review keeps focus inside the dialog.

## Backup review presentation

Core includes an optional `recovery_review` in backup inventory. Desktop uses
it to offer the historical recovery review for the selected snapshot. The
Windows Ghostship reader looks up the backup and retained install ID in the
library’s qualification records. The locked plan verifies the complete seal
and current contents before consent. Ordinary backup records and retained
plan fingerprints omit the inventory hint.

Core owns backup selection, payload/user-data fingerprints, single-use authorization,
per-port exclusion and journal recovery. Desktop exposes a generation-bound review
that combines the existing core preview with its saved-data path. Its custom restore
and deletion dialogs show affected paths, preserved data, safety-backup behavior,
reversibility and interruption semantics. Explicit application submits the reviewed
fingerprint to a final backend-owned native confirmation that names the selected
backup date, game and catalog ID, affected paths, replacement or permanent-deletion
consequence, and applicable safety-backup branch. Changed data or library selection
requires another review.
Closing a review makes no backup mutation. CLI backup review and authorization keep
their existing core implementation and machine contract.

Ghostship's separately named legacy recovery review consumes Core's qualified
snapshot plan. Ordinary backup restore does not initiate this compound operation.
The host compares the reviewed plan before native consent, then rechecks the
library generation and replans before obtaining Core's one-use authorization.
Core alone creates the fresh retained-runtime derivative, switches its pointer
and restores the qualified snapshot while preserving both existing installations
and independent canonical/runtime safety copies. Unqualified snapshots cannot
produce an apply action. Native decline is cancellation only for this named
nullable command. The operation result, workspace refresh and backup-inventory
readback retain independently attributable outcomes; failed readback cannot undo
a committed recovery. This client path does not supply installed or protected
acceptance or expand the existing recovery's authority.

## Installed-game removal review

Desktop presents uninstall as removal of all Portcove-managed versions and lists
every path returned by core, including retained versions and external output
paths. The review names saved settings that are removed, saved data and backups
that remain, original source and copied-folder preservation, the need to reinstall
or copy again, and the irreversible/interruption behavior. Final native consent
repeats the recognizable port name, every affected folder, and the saved-data
destination.
An explicit apply request is bound to the reviewed install fingerprint and current
library generation, followed by final backend-owned native confirmation. The adapter delegates authorization and removal to core,
which revalidates under its port lock, collects saved data and journals quarantine
before removing metadata. Dismissal makes no removal request; changed inventory
requires a new review. The CLI and core machine contract remain unchanged.

## Source-reference removal and shared review state

`source_reuse.rs` projects a checked saved registration into per-integration
setup choices using the existing inspection report, original-file identity and
catalog source contracts. The reference fingerprint binds the library identity/root, registration,
profile and applicable contracts/port definitions. It is ephemeral review input,
not a registry or permission. Listed variant identity, informational admission,
complete preparation and actual release qualification remain distinct. The new
guard accepts only the selected port's original-game profile, holds the existing
source lock through checked installation, and never re-registers an override.
BIOS keeps its separate selection path. Desktop preserves the generation and
stable port ID, expires changed-source review, and presents moved-file repair
through the existing digest-bound relink plan. Read-only inspection never changes
the source or saved baseline; relink requires identical validated content.

Settings exposes the existing core source-removal preview inline with the original path,
installed dependents and all catalog dependents. The review explains that only the
library reference is removed, other files/state remain, and later use requires
registration under current checks. Both preview and application use the selected
library generation. The adapter checks the fingerprint before backend-owned native
confirmation, then reacquires the current service and delegates authorization and
locked deletion to core. A changed reference or dependency set requires a fresh
review; no renderer request can bypass native consent. Explicit review intent
loads fresh impact. A location/generation change discards the inline intent;
returning to an old identity never revives it. Remove saved location… opens only
the host's final approval. The host resolves requirement and game/port names from
its catalog, shows the exact location, affected-entry count and preserved data,
and points to the full inline affected set when the native summary is bounded.

Backup/installed-game dialogs and the inline saved-location preview share one presentation-only
review lifecycle: stale request rejection, synchronous duplicate-apply exclusion,
neutral native cancellation and renewed review after failure. Each domain keeps
its own core preview, confirmation, action and detailed copy. Source-list refresh
failure after a confirmed removal is reported as a stale view, never a failed
removal that should be retried. No domain state or authorization moves into React.

## Failure and diagnostic authority

Core owns failure presentation, observed mutation outcomes, recovery-action
vocabulary and terminal activity reports. CLI and Tauri serialize the same core
report while preserving original machine error fields. React presents this
information; it does not infer successful rollback or unchanged files from a
failed operation or a particular error code. Unannotated outcomes remain Unknown.
The shared Desktop task handler records and settles each invocation before an
opt-in current caller receives its original task rejection. Application update
panels use that result to present the existing Core failure summary and allow a
fresh retry. Other callers retain the default settled-result behavior; outgoing
library generations and pre-task conflicts do not publish a task rejection.
Independent readback failures remain separate from the original task outcome.
Reviewed-action dialogs retain the structured report through review and execution
failures and expose its original outcome, phase, code and redacted diagnostics
through the shared failure-details control. Their review-again controls load only
a fresh preview; they do not repeat a mutation or restore consumed consent.
Preparation also supplies the observed unsuccessful setup result or unconfirmed
declared completion file as a private cause for the shared safe summary. These
causes are never inferred from diagnostic text, details or error codes; original
machine fields, mutation outcomes and recovery actions remain unchanged. Older
stored reports retain their original presentation.
When preparation has resolved its authoritative definition, the same summary
names its bounded display title and exact port ID. Retained failure/recovery and
cleanup use matching reviewed-plan, installation and activity identities before
reading that retained definition. Unresolved or mismatched targets remain
generic; diagnostic fields never supply a title or target, and display context
does not authorize a recovery action or change an observed mutation outcome.
Reports may carry an optional typed preparation recovery target from that same
resolved definition. Older reports omit it; unknown or malformed optional target
kinds do not hide the original report. The direct Desktop error offers existing
game-detail review only for the explicit review action and a unique matching
port/status in its current workspace. A genuine library generation change ends
that workspace's error owner. This navigation repeats no mutation, restores no
approval and grants no cleanup or resume authority; fresh detail/Core reviews
retain their existing guards. CLI guidance preserves the originating library
selection and identifies a read-only status command. Diagnostic strings never
become a route. The direct notice's Review current state uses only the existing
workspace readback retry, retaining the original failure and repeating no mutation.
Not started, no requested changes, committed and recovery-required observations
must be assigned where the operation owner has matching evidence. These states
do not make blanket claims about diagnostic or lock-file bookkeeping.

SQLite schema 20 records structured failure reports in the existing activity
history update, atomically with terminal status. Older rows remain readable with
no report. Corrupt optional failure details are reported as unreadable without
hiding the activity or preventing ordinary library access. Shared text/field
redaction now lives in core so activity presentation and desktop diagnostic
bundles use one policy. Core owns bounded support collection and archive
publication; host tracing, rotation and the user-requested export command stay
in the desktop adapter. Raw machine error fields retain their established meaning.

SQLite schema 21 adds lazy, per-activity diagnostic captures. Core owns two
bounded output streams, shared redaction, periodic and terminal snapshots, and
retention. Existing setup supervision records snapshots at most every 500 ms;
there is no new scheduler. Raw tool bytes stay in bounded memory and are redacted
as complete retained streams before SQLite writes. The original stream boundary
and byte counts remain distinct. A final capture is complete only after both
streams close; truncation is a separate observation. An interrupted process can
leave an explicitly incomplete snapshot, never an invented complete log.

Each stream retains its first 2 MiB of input bytes. SQLite diagnostic payloads
share a 64 MiB budget: only older terminal captures may be pruned, while their
activity outcomes and retained preparation files remain intact. If running
captures exhaust that budget, setup stops safely and preserves partial work.
Deleting an expired activity cascades to its diagnostic row. Normal activity
lists do not load tool output. CLI and Tauri request one activity ID through
core; desktop requests also bind the selected library generation. Support bundles
include the retained redacted captures, with fixed archive entry names. Source
files and private setup output directories are not copied into the bundle.

Desktop log reads preserve the last loaded capture during a refresh or failed
read, and label it as prior information while current availability is unknown.
Failed and cancelled reads offer a read-only retry, coalesce concurrent requests,
and keep structured technical details folded. A failed read does not assert that
no capture exists or change the activity outcome. Retrying reads only the selected
activity and library generation; it does not restart preparation.

SQLite schema 22 keys captures by activity and phase, preserving schema-21 setup
payloads without changing their bytes. Phase snapshots update only their own row;
source conversion output survives later setup execution. Retention removes all
captures for an expired terminal activity together. Explicit reads return phase
captures in their original start order, and reject mismatched stored identities.
CLI schema 39 versions this array response; Desktop and support bundles consume
the same core data.

PS2 CHD conversion and upstream setup share the existing owned tool supervisor.
The caller constructs a policy-admitted command and supplies cancellation and,
for managed preparation, a phase-bound diagnostic sink. Host-tool and upstream
setup executable policies remain distinct. Cancellation or diagnostic failure
stops the owned process tree before returning. Failed conversion keeps its
temporary output private. The private destination is replaced only after successful
conversion and a cancellation check; its source identity marker is written after
required output-hash verification.
This extends an existing core responsibility without introducing another runner,
scheduler, domain owner, dependency or trust grant.

Runtime-source materialization also carries that Core checkpoint through raw
copies, single-member and file-set ZIP reads, N64 normalization and STFS
extraction. Copy and normalization loops check between bounded 128 KiB chunks;
STFS checks while parsing its bounded table, planning entries and transferring
4 KiB blocks. Multi-disc runtime conversion forwards the selected host tool,
checkpoint and diagnostic sink to each supervised child. Whole-set quiescence is
reported once, after every started child has provided its process-tree proof;
errors without that proof retain private conversion work for safe recovery.
File copies use disposable sibling storage, check exact copied size and sync
before the final cancellation check and replacement. STFS keeps its directory
replacement transaction. Cancellation before publication preserves the previous
runtime and source marker. In-process copies, normalization and extraction clean
their partial output; original sources are read-only. The replacement itself is
not interrupted between rename steps. Cancellation observed after publication
does not undo the replacement or assert completed preparation: final hash checks
and marker acceptance retain their existing authority on retry.

Startup recovery closes an interrupted, unpublished preparation's running
activity only after acquiring its port and activity ownership locks and checking
the recorded activity's operation and port identity. The report preserves private
work, describes the interrupted outcome and offers review before a new attempt.
A stored cancellation request does not prove that every native child stopped,
so recovery does not manufacture a successful cancellation. Existing terminal
reports and incomplete phase captures remain unchanged. The original private
attempt cannot resume; repair guidance names starting a new preparation after
reviewing current inputs. Later validated publication recovery keeps its existing
idempotent behavior.

## Evolution policy

This document records the architecture Portcove tests today; it is not a promise to preserve the initial crate graph forever. The durable requirement is unambiguous ownership, not the name or number of crates. A real implementation need may justify splitting a coherent domain from `portcove-core`, adding a boundary service, or keeping genuinely host-specific orchestration in an adapter.

Make such changes as one reviewed migration: explain the pressure and tradeoffs here, assign one owner to every durable state transition, update `scripts/check-rust-architecture.mts` and its tests, and remove the superseded route. Safety invariants, machine-readable CLI compatibility, and rollback behavior remain hard constraints. File size, a complexity score, or a desire to make a tool green is not sufficient evidence by itself.

In this document, “thin adapter” means that the CLI and desktop do not reimplement catalog, installation, release, source, or library policy. Adapters may own concerns that exist only at their boundary, including argument and IPC translation, native dialogs, credential-store access, process attachment, and presentation-shaped aggregation. If a boundary concern becomes reusable domain behavior, move it behind the shared authority instead of copying it.

Repository-owned Node tools use the credential-scoped Octokit factory in
`scripts/github-client.mts`.
The configured SDK owns bounded metadata transport, attempt accounting and
request evidence. Pure error/result shaping lives in `github-operation.mts`;
`github-cli.mts` owns eligible local credential resolution and retained bounded
attestation verification. These modules cannot depend on domain tooling.

The `capture-port` production REST inventory/intake path and ordinary Aqua,
handoff, postmerge, repository-settings, CI-health and advisory PR readers use
this asynchronous boundary. Roadmap inventories/mutations, body edits, PR delivery,
source provenance, discovery and upstream preparation now use it as well.
Release callers use it for journal, run, artifact and publication metadata.
Fixed workflow operations use a separately configured pinned action. The
[dated source inventory](evidence/github-sdk-source-inventory-2026-11-04.md)
tracks the remaining appointed and held legacy users. Bounded byte transfers
retain their separate owners. Domain owners retain authorization, cache eligibility,
completeness, reconciliation, runtime validation and release policy.

Automation-facing operations retain their versioned result envelopes and
sanitized errors. Project mutations remain quota-aware and readback-gated;
ambiguous writes produce recovery evidence rather than automatic replay. The
migration grants no publication or activation authority.

Core sends GitHub metadata and device requests through its configured Reqwest
clients. The separate device client is anonymous. Core
enforces the metadata body limit and operation deadlines, owns credential and
cache transitions, and applies its existing separate download policy.

The CLI's schema module assembles the transport schema inventory from existing
Rust `JsonSchema`/Serde definitions. Explicit input and output contracts use
Schemars' deserialization and serialization modes; a default accepted on input
does not remove a field from emitted output. This host-facing export performs
no domain validation and opens no library. Crate ownership and architecture
metadata rules remain unchanged.

React's domain transport types are generated from these Rust schemas. The Rust
quality check compares complete output schemas and the explicitly consumed
request input schemas with committed generated snapshots. The frontend check
regenerates TypeScript declarations with a pinned schema compiler and checks
the application against them, including nested arrays, nullable fields and
discriminated variants. Requests retain input defaults; responses retain emitted
presence. Type-only imports add no schema data or validator to the application.
Rust continues to validate runtime values and domain constraints. Tauri owns
bootstrap/error/batch/launch envelopes and its install request in its private
transport module. The desktop package's repository-only schema export example
compiles that exact source module; it does not initialize Tauri, open a library,
or become a product API. Repository tooling checks those schemas independently
and combines their declarations with core types for the frontend. Matching
nested definitions must agree before reuse. Both adapters still call core
directly; neither adapter depends on or executes the other. The module split
changes no domain owner, crate boundary, or architecture metadata rule and does
not by itself prove readiness parity.

The same transport gate now treats the single production `tauri::generate_handler!`
list as the Desktop command exposure inventory. It compares that exact set with
every bare `#[tauri::command]` declaration under the host source tree and every
`invoke` use in shipped non-test frontend TypeScript. Frontend calls must use the
direct import and a literal command name; aliases, indirect calls, missing, extra,
renamed, duplicate, dynamically named, or unsupported command declarations fail closed.
Intentional capability and library-identity reads have typed facade bindings;
obsolete unconsumed single-source verification, bulk reconciliation, and direct
update commands are not registered. Core and CLI operations remain unchanged.
This proves name/declaration/registration/frontend association. The host then
admits that inventory only from the `main` webview and rejects every other
webview before command dispatch; the release metadata gate keeps the Tauri
window and capability definitions aligned with that single context. This does
not replace plugin permission checks, native consent, domain validation, or
readiness evidence.

The core preparation module owns exact input planning for the existing
upstream-managed setup family. It reuses port locks, source assessment, installed
manifest verification, host-tool selection and reviewed tree identity. The CLI and Tauri transport its result and state-bound execution. Plans neither execute tools nor publish readiness;
catalog output ownership is validated separately from existing artifact trust.
This module introduces no job database, process runner, domain owner or crate
dependency. Existing lifecycle execution remains unchanged by planning.

Explicit core preparation copies a fully verified installation to a unique
private directory, materializes its reviewed source, and runs only the admitted
native setup executable with catalog arguments and the narrowly reviewed setup
environment. Generated outputs may be exact files or directories. It checks the
declared generated output ownership and preserves executable, source and save identities before
creating a derivative manifest and receipt. The existing lifecycle journal owns
publication and recovery; no second job database or state owner is introduced.
Publication preserves a separately staged update and retains the original
installation as the previous version. Interrupted private work is retained for
inspection; retry creates a new directory. Validated publication can recover only
while its original inputs and operation identity still match and its journal
records activation. A publication journal that contradicts activation retains
its phase, private and published trees, and installation pointers for review.

Native setup shares process-group handling with fixed host probes. Private
preparation captures bounded diagnostics and observes cancellation while setup
runs. The working directory and process group are not a sandbox. The reviewed
family now prepares through explicit CLI/Tauri operations. Its launch path checks
manifest-bound readiness and full immutable output, then restores user data and
supervises the game; it does not materialize sources or run setup. React owns the
review screen and transient progress only. Its preparation review names the
selected original files and installed version, minimum space before generated
output, preserved installation and rollback path, setup-window close guidance,
and retained-work guidance after cancellation. Tauri rejects a review from
another library generation and translates events through its existing channel
transport.

Preparation receipts bind the generating definition, source, artifact/runtime,
host and default options. Changed identities require a new preparation review.
Already completed legacy installations retain the existing manifest/setup/source
binding without synthesizing historical definition evidence. Missing new receipts
cannot be treated as legacy installs. Tools recorded as generation provenance need
not remain installed to play immutable output. Libultraship definitions may opt
into this same transaction for source-derived, version-owned game data; their
setup process receives the private directory as `SHIP_HOME`, while ordinary
launch still receives canonical per-port user data. Other adapter families retain
their existing behavior. No crate or durable state ownership boundary changes.

Game-update settings and execution are separate. Saving a policy only persists
that setting through core. The desktop uses explicit reviewed updates rather
than bulk reconciliation disguised as a settings action. Core binds each review
to its release, definition, destination, source records, installed/retained state,
host and chosen stage/activate mode. A single-use authorization is revalidated
under the port lock before the existing release-application transaction runs.
Checks, downloads and activation have distinct visible actions; a staged local
copy can be activated offline with its expected active/staged identities. CLI
reconciliation remains an explicit policy-execution operation. Host library
generation checks prevent a desktop review or settings save from crossing into
another selected library. No new durable job or installation authority is added.

## Monorepo and deliverable decision

### Planned Public beta consolidation

[#921](https://github.com/boburning/portcove/issues/921) owns a finite planned
consolidation before Public beta. It preserves this monorepo and the established
dependency direction: CLI to core, Tauri backend to core, and React to Tauri IPC.
`PortcoveService` remains a stable facade where useful. The planned work narrows
private domain seams, public exports, operation-specific lifecycle states, typed
identities/requests/outcomes, durable ordering, and lock/recovery contracts without
introducing universal managers, repositories, dependency injection, one state
machine for unlike workflows, or one crate per feature.

Three component issues completed their scoped consolidation. [#925](https://github.com/boburning/portcove/issues/925)
covers Core domain, persistence and host seams. [#926](https://github.com/boburning/portcove/issues/926)
covers Rust-owned transport exposure and tooling. [#924](https://github.com/boburning/portcove/issues/924)
covers the frontend cache, feature ownership and development scenarios. The
[parent issue](https://github.com/boburning/portcove/issues/921) tracks remaining
acceptance. Use [the ownership map](#find-the-owning-boundary) for current implementation boundaries.

Any internal crate split is an evidenced ownership/dependency decision, not a proxy
for moving files. In particular, a private host updater crate or pure Steam boundary
may be selected only after measurement and must leave application-update trust,
staging, replacement, quiescence and recovery with the Desktop host. SQLite,
released library/install/save/manifest formats, public identifiers and supported
consumer contracts remain compatible through incremental migrations. Temporary
adapters must be removed after their consumers migrate or retained only with an
explicit compatibility reason. The parent records which remaining outcomes need evidence.

`portcove-release-tools` is an unpublished, offline repository tool for checking
application artifact signatures and constructing signed application-update TUF
metadata from an already reconstructed target inventory. It uses maintained
Minisign verification and `tough` signing with externally supplied, distinct role
keys, independently of the desktop's GUI build dependencies. The existing JavaScript
release tooling owns package selection, inventory, and deterministic record
reconstruction. This tool checks exact artifact tuples and creates one staged TUF
bundle; it cannot provision credentials, publish bytes, or activate an updater and
has no catalog, installation or application replacement state.
It is outside the default Cargo members and shipped packages. Architecture rules
forbid dependencies in either direction between it and the player crates, so it
cannot become a second domain authority or a runtime dependency. Disposable test
Payload test signers are development dependencies only. TUF role credentials are
external inputs and are never copied into repository output.

The [application updater design](UPDATER-TRUST.md) assigns application update
trust and replacement to the Tauri host; core retains library/game authority.
The host uses Tauri's updater plugin with the minisign public key compiled into
`tauri.conf.json`. Its single `application_update` module owns the player's
channel (Beta by default, Preview by choice) and automatic-check preference in a
small JSON file beside host preferences, selects that channel's fixed
`latest.json` feed at runtime, and keeps the plugin's last checked update in
process memory. React receives only the version, notes, date, check/install
state and download progress; no URL, signature, key or path crosses IPC.

Automatic checks run in release builds only: once shortly after startup and then
every six hours while the preference is on. A found update is announced through
the existing `application-update-notice` event and never installed without the
player's explicit Download and restart request. That request downloads the
announced package and lets the plugin verify its signature before any bytes are
returned. The update check has a 60-second deadline; the package download has
none. It is abandoned only when no bytes arrive for 60 seconds or the connection
falls below Core's progress floor, so a slow link that keeps delivering finishes.
Because the plugin holds the package in memory until it verifies the signature,
the download also stops as soon as it exceeds its declared `Content-Length` or
the 512 MiB package ceiling (`MAX_PACKAGE_BYTES`, a memory budget).
The plugin holds the package in memory and offers no range continuation, so an
abandoned download starts again on the next request. Package-managed `.deb` and `.rpm` installations refuse checks and
installs and point the player to their package manager. The idle preflight runs
before the download. After verification, `application_update_admission` takes
the library-selection mutex, blocks new backend workers (game launches included)
and refuses if any are running, repeats the idle check, then swaps the open
library for a placeholder, releasing this process's shared library lease, and
trades its shared application runtime lease for Core's exclusive
`ApplicationUpdateExclusivityGuard` and `ApplicationUpdateQuiescenceGuard` (the
exclusive library lease with the idle check repeated under it). These guards are
held across `Update::install`. Any refusal or install failure drops them,
reacquires the shared runtime lease and reopens the same library. On Windows the
plugin flushes diagnostics through `on_before_exit`, starts the per-user NSIS
installer in passive mode and exits the process while the guards are held; on
Linux (AppImage) and macOS the worker block stays committed and the library stays
closed while the exclusive leases are released immediately before the host
restarts into the replaced build, so no queued launch can run in the exiting
process.

Offline release tooling reconstructs the host's record inputs from complete raw
qualified updater inventories, their signature files, frozen run/tree context,
compatibility policy and separately reviewed channel eligibility. It emits one
immutable release record and versioned channel promotion per applicable target,
so compatibility selection remains host-owned. Reconstruction protects existing
release records from mutation or omission and can atomically repair derived channel
output. It holds no runtime, signing, publication or production eligibility
authority; protected automation must authenticate the inputs and sign the distinct
TUF roles without executing candidate tooling with production credentials.

## Library model

Core owns the library's records and the rules for inspecting game files,
managing saved data and transferring or recovering library state. Choose the
subsystem before changing its behavior:

| Task                                            | Owning contract                                                                 |
| ----------------------------------------------- | ------------------------------------------------------------------------------- |
| Open a library or change its schema             | [Database and migrations](#database-and-migrations)                             |
| Coordinate clients, operations and readback     | [Concurrency](#concurrency)                                                     |
| Inspect, register, verify or relink game files  | [Original game files](#original-game-files)                                     |
| Preserve player data and host choices           | [Saves and settings](#saves-and-settings)                                       |
| Create, review or restore a saved-data snapshot | [Backups](#backups) and [backup service ownership](#backup-service-ownership)   |
| Export, move, import or recover a whole library | [Library transfers](#library-transfers) and [library imports](#library-imports) |

The default application-data directory contains:

```text
library/
  portcove.sqlite3
  versions/<port-id>/<artifact-sha256>/
  staging/<operation-id>/
  recovery/<operation-id>/
  user/<port-id>/
  source-inbox/<profile-id>/
  downloads/
  toolchains/
  runtime-sources/<port-id>/
  logs/
```

### Database and migrations

Schema 38 adds exact retained-build references to the existing library database.
`retained_build.rs` owns their Core interface; the installation verifier continues
to own artifact, manifest, immutable-file and retained-contract checks. Each
reference has a stable UUID and a caller-supplied stable setup ID, unique within
its port, plus a monotonic binding revision. The captured build identity contains
the stable installation and port IDs, exact artifact identity, manifest digest,
selected executable, retained-contract digest, actual definition admission when
present, platform, and bundled runtime identity when present. Legacy retained
contracts do not acquire invented successor admission. A missing separate runtime
identity means no separately identified loader; an integrated loader remains bound
by the executable and manifest. Display names, release labels, source-contract IDs,
mutable paths and active/previous selection do not identify a reference.

Binding or rebinding verifies existing local bytes and current local-use policy,
then consumes a single-use, action/target/state-bound approval under the ordinary
port lock. Removal consumes the same kind of reviewed approval but does not require
missing or held bytes to become usable first. Both mutations refuse active launch
sessions and unfinished port lifecycle work, and publish their metadata in one
SQLite transaction. Cancellation or interruption before commit leaves the previous
binding intact; acknowledgement failure after commit reports committed state and
readback supplies the durable outcome. No payload copy or parallel recovery journal
is needed. The revision changes on every binding publication, preventing old
approval from becoming valid again after a same-second or A-to-B-to-A rebind.

References protect inactive as well as active builds. Whole-port removal, its
authorization recheck, the SQLite deletion boundary and every resumed removal
phase refuse referenced builds, including already quarantined paths. A restrictive
foreign key reinforces metadata deletion. Existing install writers cannot replace
a referenced identity, and setup-manifest refresh refuses before rewriting bytes.
Legacy in-place preparation checks reference protection before materializing a
source or running setup; a proven completed same-source setup can still launch.
Explicit reference removal deletes only the reference; it never deletes game files.
A normal update may advance active selection without changing any reference.
Resolution reports missing, changed, held or unavailable exact state and preserves
the reference; it never substitutes another build with the same display version.
A verified resolution is an observation, not launch authorization or a guarantee
that the build remains obtainable from an upstream server.

Owned output relocation preserves the installation ID and reference while updating
its path. Whole-library moves and imports preserve references and their revisions,
check their complete identity against the retained manifest, and include them in
review and recovery verification. Metadata exports with references use format 5;
older supported formats imply an empty reference set, and older readers refuse
format 5 rather than silently discard retention protection. Imports restore
references atomically with installation metadata and preserve the existing
same-host definition-admission authority. These primitives are consumable by
future setup/profile controls; they do not select per-input original game files,
retain mod packages, isolate saved data, browse historical releases, or acquire
new download authority.

SQLite stores source references, settings, install records, active/previous version pointers, successful launch history, timestamped successful update-check snapshots, a typed activity ledger, durable launch requests, and the small set of incomplete cross-store lifecycle operations. An install record keeps its human-readable display version separately from the asset name, verified asset SHA-256 and size, manifest SHA-256, selected executable, and exact concrete path. Database opening takes a library-scoped operating-system migration lock before checking or changing the schema. Migrations are contiguous, postcondition-checked steps. When the database is absent under the migration lock and its new ledger is empty, all pending steps and their history publish in one transaction; a failed step rolls the whole initial schema back. Existing database files retain one transaction per pending version, including empty ledgers left by an interrupted first initialization. A gap, a recorded partial step, or a schema newer than the running build fails with the affected versions instead of guessing. WAL and the busy timeout remain ordinary concurrency aids, not migration locks. Schema-8 migration leaves pre-identity installs explicitly unqualified rather than inventing provenance; they fail current-integrity gates until replaced or re-adopted. Schema 9 introduced active launch sessions. Schema 13 evolves them into retained request records with exact supervisor/child process-start identities, active phase, terminal outcome, child exit code, explanation, and timestamps; migrated sessions without start identity remain blocked for manual review rather than trusting a PID. Schema 14 adds an optional normalized absolute output directory to each port's settings. Core resolves a request override, then that saved setting, then the existing `versions/<port-id>` default. This preference controls future placement only; current installs, central user data, backups, sources, and shared tools keep their recorded locations. Schema 15 assigns the movable library a stable identity and records every claimed external game-output root with its port, marker identity, and filesystem-volume identity. The root marker and SQLite record must agree before core stages or publishes there. External installation preparation lives under that root's private `.staging` directory so verified publication remains a same-filesystem rename; missing or replaced volumes fail instead of falling back to the library drive.

Migration-lock acquisition retries contention for at most ten seconds using a monotonic clock and intervals of at most 50 milliseconds. A timeout returns a busy conflict with retry guidance before SQLite is opened or the schema is changed. The acquisition deadline does not interrupt a migration that has already acquired the exclusive lock. While holding that unchanged lock, Core also attempts to atomically publish `locks/migration.owner.json` so diagnostics can be read on Windows, where the locked file itself cannot be read by another process. This retained record is advisory and may be stale: only the fixed `database_migration` operation and a positive 32-bit PID are reported after a bounded 1 KiB read. The shared stable metadata reader validates the opened regular file and its identity, using a nonblocking, no-follow open on Unix. Missing, invalid, symlinked, oversized, changing or inaccessible metadata is reported as unavailable; failure to publish it does not prevent migration. The OS lock remains the only serialization authority. Owner metadata never authorizes process termination, lock deletion or recovery, and an available lock can be acquired despite a stale record.

Schema 16 adds the reviewed relocation plan to the existing lifecycle journal. Core copies every recorded version for one port into operation-private staging on the destination volume, verifies the copied tree and install manifest, publishes each copy with an atomic same-volume no-replace operation, then changes all install paths and the port output preference in one SQLite transaction. A destination that appears after review is retained and blocks publication; a platform or filesystem without the required primitive fails closed. Before the metadata commit the old paths are authoritative; after it the destination paths are authoritative. Startup resumes every recorded interruption phase. Cleanup verifies that an old tree contains only reviewed content before removing it; changed or undeletable old content is retained with `cleanup_pending`. Sources, central user data, backups, and shared tools are outside relocation ownership.

Schema 17 adds an optional format-1 observed-identity document to each source registration while preserving `profile_id` as the registration key. New registration and relink writes retain versioned digest scopes, safe selected ZIP-member names, file-set or disc components, and validator observations. Existing rows remain usable with no structured observation, which means not evaluated rather than an inferred variant. Verification, install, and launch inspect current bytes through the shared source inspector; stored facts remain the registration baseline and never become a cached admission verdict. Catalog changes therefore neither rewrite source rows nor leave an old classification authoritative. Library metadata format 1 carries the same optional document without source payloads, and imports validate it before hydration.

Schema 18 adds a reviewed source-import plan to the lifecycle journal. Copy and
move stage into an operation-private directory on the Source Inbox volume,
reinspect both the selected original and staged bytes, publish with an atomic
same-volume no-replace operation, and then register the published path. A
destination that arrives after review is preserved as a conflict, and a
platform or filesystem without the required primitive fails closed. Move additionally requires a
single-use state-bound authorization and quarantines the still-matching original
beside its old path only after registration commits. An interrupted operation is
resumed from its durable phase at startup. Before rename, core durably records an
operation-bound receipt beside private staging with the reviewed plan,
destination, and staged filesystem-object identity. If rename succeeds before
the next journal phase is persisted, recovery accepts the visible destination
only when that receipt, object identity, content, admission, path, and operation
lock still agree. A missing or unrelated destination, including a same-content
replacement with another filesystem identity, remains an actionable,
non-destructive conflict. If original cleanup cannot complete,
the verified Inbox copy stays registered and the result reports the exact
retained path rather than claiming a move.

### Concurrency

Every filesystem-mutating operation takes an operating-system advisory lock keyed by library and port. The lock is shared across CLI and desktop processes, fails immediately with a structured conflict instead of waiting indefinitely, and is released automatically if a process exits. A launch retains its lock until the game exits and the exact launched version's mutable data has been collected, so another frontend cannot update, roll back, remove, verify, or launch that port during the save-critical interval. The desktop starts a detached instance of its own native binary in a hidden supervisor mode; Tauri only forwards an identified request and observes that exact durable row. Core commits the request, exact install, supervisor PID/start identity, cancellable preparation phase, and generic activity before the adapter reports acceptance. Immediately before process creation, one conditional SQLite transition closes cancellation; a request wins that transition or child creation proceeds, never both. Core records `spawning` before process creation and then records the child PID/start identity before reporting it, writes the per-version launched marker only after child creation, waits for the child, records successful-exit history separately from in-flight state, and commits the terminal request outcome only after exact-install collection. Terminal rows remain reconnectable evidence but do not block another launch. If a supervisor disappears, the active row continues to block mutation; Desktop startup or explicit CLI recovery waits only a child with the exact recorded start identity, repeats exact-install collection, and records failure rather than success. A crash in the irreducibly ambiguous spawning window remains blocked for manual review, as do PID mismatch, missing legacy identity, and changed install identity. Different ports remain independently operable.

On Windows a game can restart into a successor and exit (for example through `_wexecv`), so the original child alone does not span such a session. Only a definition that declares the reviewed `windows_tracked_handoff` integration field, with a native Windows executable, opts in; delivered definitions must require native-portable capability 28 (35 for Snap64), format-1 signed catalogs cannot carry it, and a legacy installation without a retained definition cannot inherit it on Windows ([definition delivery](DEFINITION-DELIVERY.md)); every other launch on every platform keeps the original child as the whole session, with no job, suspended start or extra wait. For an opted-in managed or external Windows launch, Core resolves the install root to its final path (an unresolvable root fails the launch) and creates the game suspended inside a fresh job object named `Local\Portcove.LaunchSession.<session-id>`, assigns it and only then resumes the thread that holds exactly the creation suspension, composing that flag with the supervised process-group flag. The name accepts only plain session-ID characters, an existing object with that name is refused rather than joined, and the job's protected DACL grants only the current account. The job sets no kill-on-close, memory or UI limits, so closing Portcove leaves the game running, and it nests inside any job that already contains the supervisor; an outer job that forbids nesting fails the launch with that cause named. Ordinary children and successors stay in the job; explicit `CREATE_BREAKAWAY_FROM_JOB` remains permitted (refusing it would make such games' process creation fail) and leaves tracking, as does anything started outside the game's tree through the shell, services or scheduled tasks. After the original child exits, the session stays `running` while any job member whose image (`QueryFullProcessImageNameW`, resolved to its final path and compared case-insensitively) lies inside the session's install root still runs; members elsewhere, such as a browser or Steam client the game opened, never hold it. Each member lifetime (PID and start time) is classified once. A member that cannot be identified, an image that cannot be read or resolved, or a membership list that does not fit holds the session (fail closed). While it waits, Core writes the holding program names and process IDs to the running session record's `message`; today that is visible only through the session record and `launch show --technical-details`, not in Desktop, and the terminal outcome replaces it. The outcome and exit code remain those of the original child, because successor exit codes are not a reliable game result. A named object loses its name when its last handle closes even while members run, so Core leaves an inheritable query-only job handle in the game before resuming it and, every 250 ms while it supervises, shares one with in-install members that lack it. Core starts a separate copy of the Portcove executable before the game runs and waits for it to acknowledge its query-only handle to the same job. The keeper waits on the exact supervisor process identity and uses ordinary Core recovery after supervisor exit. It can hold the job across a successor that does not inherit handles. Recovery requires the recorded child identity and uses exact job membership to apply the same in-install rule before collecting. If Core cannot verify the job, install root, or spawning state, it holds the session for manual review. A failure while preparing the job, sharing its handle or starting its keeper stops launch before game code runs. Linux and macOS keep the original child: an exec-based restart keeps its PID and start identity, process-group signals are unchanged, and a launcher there that spawns a successor and exits is not tracked.

Every open `Library` also holds a shared operating-system lease on `locks/library.lock`, acquired before SQLite initialization and retained by every clone. Whole-library transfer must acquire that lock exclusively, so it cannot proceed while a current CLI, desktop, or launch supervisor owns the library. Per-port locks remain the normal concurrency boundary between independent games.

#### Activity and readback

Management operations create a running activity before work and finish it as succeeded or failed without replacing the command's primary result. Best-effort progress uses a versioned core event envelope containing that activity UUID, a per-operation sequence, millisecond timestamp, typed target, optional parent operation, and terminal result. Nested work receives its own ID and names the parent. SQLite activity is authoritative after disconnect or restart; event delivery is never treated as durable truth. Update snapshots likewise come from the core, allowing a CLI check to repopulate the desktop after restart; consumers validate the snapshot's installed artifact digest, display version, and channel before presenting it as current. Status acquisition is set-oriented and scoped to the requested port identities: settings, related installs, launch history, and update snapshots use four parameterized queries per chunk, capped at 4,000 ports and reduced to the live SQLite connection's variable limit, preserve caller order, and decode no unrelated rows. A single-port service read likewise loads only the source profiles required by that port's current or retained definition. Catalog-wide status uses the same path and reassembles results in catalog order without writing default rows. Required source identities are hashed once per profile during that status request and shared by every installed dependent. Uninstalled registrations are reported as `not_checked` instead of causing catalog browsing to hash source files. Debug diagnostics record both query and decoded-row counts; scale tests cover 250, 500, 1,000, and 5,000 requested ports plus a one-port read beside 5,000 malformed unrelated records.

Desktop workspace hydration is one generation-bound core read model containing the catalog,
statuses, registered sources, and recent activity. Core loads and validates the immutable catalog
for that request immediately before starting one short deferred SQLite read transaction. Sources,
settings, related installs, launch history, update snapshots, and the included activity window all
come from that transaction. A persistent observing connection compares its own `data_version`
before catalog acquisition, at the established read snapshot, and after post-transaction hydration;
a concurrent catalog-selection, policy, or library write retries the complete acquisition once.
Continued churn returns an explicit stale/retry conflict rather than a mixed snapshot. The transaction
is committed before retained manifests, source files, or definition eligibility are inspected, so
filesystem work and validation never extend the database snapshot; a later database write during
that work is detected by the final comparison. Filesystem health remains an observation made during
hydration, not transactional authority, and every later mutation still repeats its operation-time
validation. The Tauri adapter creates one request-scoped read-only service and does not retain
a second service or cancellation owner. Recovery is a separate explicit operation. Host and repair diagnostics remain a
separate generation-bound request so a slow or failed probe cannot withhold essential library state.
React coalesces refresh invalidations, retains stale snapshots explicitly after failure, and treats
events as hints: SQLite readback remains authoritative, active work is polled without overlap, and
idle polling backs off further while the window is hidden. Listener setup and cleanup failures
degrade to visible manual refresh plus polling rather than an unhandled rejection or a second durable
state authority. A read that Core refuses as a retryable stale snapshot, because it overlapped a
write, is read once more before it is reported, so a player's own successful change does not raise a
refresh warning; a second refusal, or any other failure, is reported as before. The hook mounts and
unmounts its scoped QueryClient and removes its exact generation query at disposal. Diagnostic, activity and recovery coordinators remain separately
scoped to each effect lifetime. Strict Mode replay and library changes retire old continuations
and cannot reuse a disposed coordinator.

The `features/workspace` unit owns the workspace cache hook, refresh-failure
presentation and their colocated integration tests. Application composition and
development scenarios import it directly; the former root hook module does not
re-export or retain a competing workspace implementation. `shared` owns the
generic request-coalescing/generation and subscription-lifecycle utilities and
their tests. The existing Fallow gate loads `apps/desktop/.fallowrc.json` and
rejects imports from shared code into feature code, including type-only imports,
re-exports and literal dynamic imports. Isolated tests execute that same policy
with allowed shared/shared and feature/shared controls. Other root modules and
legacy components are not yet classified as shared or feature-owned; this first
boundary does not claim complete frontend coverage. Existing common styles and
failure-detail UI remain in place without a new barrel or compatibility adapter.

The `features/operations` unit owns renderer operation-event subscription,
bounded ancestry-aware event reduction, pending-operation presentation and the
shared `Perform` callback shape used by feature and component actions. Application
composition and direct tests import that owner; the former root hook and reducer
paths are removed rather than retained as compatibility re-exports. Core and the
Tauri host still own durable activity records, cancellation and mutation safety;
this frontend owner only reconciles ephemeral progress and error presentation.

For workspace data, `usePortcoveData` integrates the one TanStack cache with
Core IPC and subscriptions. It enables reads after listener setup settles, retains
a manual-refresh/polling fallback after setup failure, and keeps recovery outside
the query function. Other frontend read owners retain their existing boundaries;
this integration does not imply a broader state migration.

Application-update presentation has one owner in `features/application-update`:
`use-application-update.ts` mirrors the host status event and preferences and
forwards explicit check, preference and install actions; the Settings section and
global notice consume it. Hiding the notice is session-only presentation state.
App imports the feature directly. Host-side feeds, signature checks and library
admission remain authoritative.

The essential workspace owner accepts catalog, status and source collections from
one coherent backend snapshot. TanStack structural sharing retains unchanged
collection references, while the port-ID adapter retains unchanged status records
across reordering. A new library generation has a separate cache even when values
match. Accepted essential changes invalidate diagnostics; activity acceptance keeps
its own request ordering. Cached presentation never authorizes an operation.

`useOperationState` accepts one configuration object used by application and
workspace composition. Its earlier refresh-function shorthand had no production
consumer; the one operation-error test now uses the production form, so the private
normalization branch is removed without changing error precedence when refresh
also fails.

Each ready Desktop library generation also owns one persistent, connection-scoped SQLite
`data_version` observer. Commits from a CLI or another process are checked with that same observing
connection every second while work is running (every three seconds while this window's own
operation events keep arriving), every ten seconds while visible and idle, and not at all while
hidden and idle; focus and visibility return reconcile instead. Query owns these intervals and foreground triggers. A quiet hint
reads activities without unconditionally retrieving a full snapshot. A detected commit remains
pending until separate recovery settles and a fresh essential read follows. Visible sessions
retrieve a full snapshot when the sixty-second fallback is due so non-database observations
also converge. Library replacement creates a new observer baseline and query key; retired
frontend continuations cannot publish into the replacement. These are
readback hints only and never mutation authority.

Visual operation events update React state immediately, while their durable activity readbacks share
one scheduler with polling and foreground hints. Start and finish boundaries are prompt; progress and
message events admit at most one new read per 500 milliseconds without resetting the deadline, and
the coalescer retains at most one follow-up behind an in-flight read. Diagnostic consumers share the
last completed report together with its never-loaded, loading, stale, failed, or fresh presentation.
Every invalidation advances a revision, so an older in-flight report cannot mark later library state
fresh, and Updates can discover recovery work without requiring a prior visit to Settings.

### Original game files

Core resolves newly opened library roots and validated source references to absolute paths before they produce durable records. Relative CLI arguments therefore do not tie a new installation or source to that process's working directory. Existing ambiguous relative records are not guessed or silently rebased; they require qualification from their original base and explicit reinstallation or source relinking.

Each registered source keeps its original path, content identity, storage identity, and registration time. A normal file has the same content and storage identity. A ZIP-backed cartridge records the selected inner member separately from the outer ZIP, a GameCube compressed image records its normalized ISO identity separately from its container, and a PS1 CHD records the normalized Track 01 identity separately from the CHD container. A file-set profile registers one folder or ZIP and derives a stable identity from every exact, top-level member; folder symlinks, nested ZIP members, and ambiguous alternative names are rejected. ZIP-backed file sets also retain the outer container identity. A declared multi-disc profile similarly derives a stable identity from its exact filename-sorted CHD set. Verification reruns the catalog profile checks and compares both fresh identities with the stored baseline without updating SQLite, activity history, or source bytes. It runs on demand and before a registered source is reused for install, update, or launch. Status reports each installed requirement as `current`, `missing`, `unreadable`, or `changed`; `unregistered` and the deliberately deferred `not_checked` state remain distinct. `current` proves only that storage bytes still match the registration baseline and never promotes an informational or extension-only catalog profile into an exact-revision claim. After adapter preparation, core performs a final identity check immediately before process creation; managed PS1 preparation rechecks storage identity after disc materialization and after BIOS use. A persistent source swap therefore fails before launch markers or child creation. Single-profile checks return normal structured failures; bulk checks isolate each profile so one missing or replaced file does not hide the others. Removing a source is a two-step core operation whose preview fingerprint binds the source identity, catalog dependents, and installed-dependent set; a short-lived one-use core authorization is consumed only after locking those ports and recomputing that state. Removal deletes only the SQLite reference.

Source registration is a core-owned mutation. All source writers take a library/profile lock and the locks for every catalog port sharing that game source or BIOS, including registration through install overrides. These fail-fast locks prevent reference changes throughout a dependent launch or lifecycle operation without introducing a wait-order deadlock. Read-only relink planning validates the new location against the current profile and stored content identity; applying the content-bound plan repeats validation under those locks. The old source can be offline, but a changed registration or candidate invalidates the plan. Only SQLite's reference and validation baseline are replaced; source bytes remain untouched. CLI and desktop use this same service boundary.

#### Inspection, source contracts and evidence

Fresh original-file setup checks a recognized edition against the selected
integration's nonempty supported-variant list before registering an override or
inbox candidate, or using a saved registration. A known exclusion fails without
replacing the saved baseline. Saved-source checks reuse the assessment computed
by baseline verification. Unknown informational inputs and contracts without a
listed variant set retain their existing admission; this setup check does not
change generic source registration or installed-runtime launch policy.

`source_assessment` defines the shared source fact contract: existing
`SourceHealth` (including selected bytes without a baseline), classification,
reviewed release-contract result, actual admission/mode/reason, and scoped
evidence are independent. These serializable records are descriptions, not
operation authorizations or a second matcher. Existing validators and lifecycle
checks remain authoritative. Schema export exposes the contract for subsequent
inspection integration; current verification responses retain their existing
fields and read-only behavior.

Launch readiness additionally exposes optional source and BIOS assessments for
the effective retained installed definition and artifact. `Current` byte health
means the registered storage baseline still matches; it does not mean an edition
is compatible. Core reassesses validated registration facts using the existing
file matcher, without a second hash pass or implicit validator execution. Legacy
facts and shapes whose structural proof cannot be reconstructed remain
unevaluated. Confirmed compatibility requires an exact recognized identity, an
enforced contract for the correct port/input role, and applicability to that
installed release and artifact. Missing fields in older responses remain unknown.
Known input rejection prevents launch and is checked again before launch side
effects; unconfirmed compatibility alone permits an explained setup/trial route.
No assessment, clean process exit or launch-history counter proves gameplay.

For catalog-declared canonical N64 inputs, inspection rejects a missing/invalid
byte-order header using canonical facts from the existing bounded hash pass,
including ZIP members. This happens before structural admission and acquisition.
A valid header alone establishes plausible format, never game identity. Other
file kinds do not inherit an N64 requirement from their filename extension.

Evidence relevance compares the exact port, platform, artifact, upstream ref,
contract, source variant/representation and check version. An unspecified legacy
variant or absent artifact/check identity cannot establish exact qualification.
Relevance does not mean success: consumers must retain the evidence kind and
outcome, including failed and not-run observations. Recorded Portcove build and
observation time remain historical attribution; changing an unrelated build
does not erase a fact. Evidence IDs are catalog references, not renderer URLs.
Schema 2 stores exact source qualification under the same core authority. Core
validates each record's port, platform, contract, artifact applicability,
variant, representation, check version, method, outcome, and evidence references
and derives category and all-source claims from exact matches only. Legacy
platform arrays remain historical unscoped facts. Signed format 1 can add
reviewed artifact applicability and exact qualification for existing contracts,
while source meanings and prior facts remain frozen.

The schema-2 source contract models the input to those facts through reusable
identity profiles with logical variants and alternative physical
representations. Per-port contracts select supported variants and an enforced
or informational admission mode. Digests inside one identity record are
conjunctive and carry an explicit byte scope; separate identity records and
representations are alternatives. Evidence, validators, aliases, tombstones,
release applicability, and review URLs use stable validated IDs. The embedded
catalog is schema 2. Core deterministically projects its source authority into
the temporary schema-1 `SourceProfile` view consumed by the existing matcher;
catalog input may not supply a conflicting view. The frozen full schema-1
fixture and contract fingerprints prove that projection preserves every prior
profile and port binding. Profiles with reviewed Alpha 2 variant corrections
retain an explicit `legacy_projection_only` record that contracts cannot select;
this keeps the old matcher unchanged without treating the projection as current
schema-2 identity. The projection retires when #180 moves all consumers to the
shared inspector.

Each current embedded port also carries an additive `presentation` object. Core
owns its installation method, required game/BIOS labels, verification method,
and saves/settings behavior; catalog validation binds every displayed source
requirement to the exact profile and schema-2 contract. CLI and Tauri transport
the same object, while React translates its stable enums into interface copy and
combines it with existing structured project state, platforms, channels, support
tier, and qualification arrays. Older schema-1 and signed schema-2 documents may
omit presentation and remain readable; clients show that absence explicitly.
Signed format 1 may update presentation independently of its frozen installed-code
contract, while core still rejects presentation that disagrees with source
authority. The field adds no lifecycle behavior, qualification, or source authority.

`SourceInspection` is the read-only core result for selected source bytes. Its
observed digests retain algorithm and byte scope, schema-2 digest fields match
conjunctively, representations match as alternatives, and more than one matching
representation is rejected as ambiguous. Ordinary files, cartridge ZIP members,
canonical N64 byte orders, and file sets use this result for discovery,
registration, relink, verification, install overrides, and launch preflight.
GameCube and PlayStation disc sources use the same result through their existing
bounded conversion paths. LIVE/STFS compound inspection also applies the same
bounded parser, path checks, expanded-size limit, and block-chain checks used by
materialization before an exact package identity can be admitted. Pinned
upstream-validator sources record the selected validator contract and a `not_run`
result while preserving preliminary structural admission; they do not claim an
exact identity until the pinned setup tool performs its validation.

File-set inspection records each required top-level member with its stable
catalog member ID, selected filename, byte size, and SHA-1, SHA-256, and CRC32
facts. It matches all digest fields inside one member identity together and
aggregates admitted members with the established source-record algorithm. ZIP
storage identity remains distinct from member and aggregate content identity.

Disc inspection reuses the established bounded GameCube and PlayStation
materializers without changing the selected input. GameCube results retain the
normalized ISO SHA-1/SHA-256 separately from compressed-container storage
identity. PlayStation results retain ordered per-disc track counts, readable
volume IDs, normalized data-track SHA-1/SHA-256, and aggregate versus CHD-set
storage identity. Schema-2 matching requires every configured fact for one
representation and rejects reordered, incomplete, mismatching, or ambiguous
disc sets before a source record becomes usable.

#### Source Inbox and intake

The Source Inbox is the core-owned `source-inbox/<profile-id>` tree inside the
movable library. Profile IDs pass one conservative ASCII portable-component
policy, case aliases and symlink ancestors fail closed, and every scan stays
inside one canonical profile root. Core reuses the shared inspector and returns
typed exact, approval-required, ambiguous, incomplete, or unresolved results.
Only one exact result may be rechecked and registered when install needs that
profile; a saved registration retains precedence. Library metadata format 2
adds the Source Inbox as a reviewed movable content root. Format-1 Alpha 1
metadata remains readable and has no implied Source Inbox content. Explicit
import defaults to copy, while use-current-location performs inspection and
registration without copying. Deterministic digest-suffixed collision paths
prevent an unrelated existing entry from being replaced.

CLI and Tauri expose the same core-owned Source Inbox paths, profile scan,
state-bound import plan, and transactional import result. Adapters may open a
core-validated profile directory with the operating-system file manager and
may collect move confirmation, but they do not choose destinations, classify
candidates, copy bytes, grant reusable authorization, or write registrations.
React retains only transient scan, plan-review, progress, and cancellation
state.

Source inspection problems may include only the registry-owned host-tool ID
needed to continue a check. Desktop maps that ID back to the shared readiness
controls and reuses the selected paths for the retry; tool paths and other
private error details do not cross this presentation contract.

The versioned source-inspection report is the shared explanation boundary for CLI
and desktop. It combines current health and observed facts with the complete
expected profile, every dependent port contract, reviewed evidence metadata,
release applicability, exact evidence records, and explicitly conservative
legacy platform coverage. Its open state code supports additive presentation
states while the report and outer API schema versions guard typed meaning. A
registered inspection returns missing and unreadable states without mutating its
baseline. Evidence navigation accepts a stable evidence ID; core resolves that
ID from the active catalog and revalidates the immutable HTTPS URL at the moment
the Tauri host opens it.

React presents that report without deriving a second source decision. It leads
with the requirement, edition, admission, and per-port result, then exposes full
scoped expected and calculated identities, compound members, qualification, and
reviewed evidence. An absent expected digest stays visibly absent. Inspection
requests are bound to the selected path and active source catalog so an older
response cannot replace newer intent. A saved registered path may display its
current report; a different typed or picked path remains selected and unchecked
until a core operation evaluates it.

Native game-file intake is another read-only route to the same inspector. Core
classifies empty, single-path, directory, multi-path, unsupported, mismatch, and
ambiguous inputs for one requested source profile. Tauri translates only native
external-file events and does not infer identity or perform a mutation. React
temporarily reveals eligible port-card targets, binds each reply to the current
port/profile/path intent, and opens the same detailed evidence before offering
separate copy, current-location, or authorized move actions. A drop by itself
never registers, installs, copies, moves, replaces, or deletes source data.

#### Rebuildable runtime source cache

`runtime-sources` is a lazy, core-owned, rebuildable cache for source bytes that
an upstream process needs only while creating its own persistent runtime data.
It is outside authoritative `user` data. Before an archive-backed Libultraship
first launch, core removes only its exact fixed or UUID-named cache files,
normalizes into a private temporary file, verifies the result against the
admitted source SHA-256 and size, and publishes it with an atomic no-replace
rename. A restart removes an interrupted temporary; recognition of the
catalog-declared generated archive removes the cached ROM. Unknown entries,
links, and non-files fail closed.

The cache is excluded from library metadata content roots, backup content,
library import, and library move. A destination library rebuilds it from its
still-registered source when required. The retained source directory from a
library move may keep an old cache until that retained directory is removed by
the owner; it is never treated as user data or recovery evidence.

#### External runtime locations

External folder relinking reads the retained registration and catalog in one
observation, binds their exact stored bytes and the fully inspected proposed
folder to a distinct reviewed authorization, then rechecks under the port lock.
An immediate transaction refuses a changed row, managed installation or pending
launch and changes only the external location and validated preference binding.
It preserves registration identity, timestamps and the original catalog bytes;
it never re-captures a possibly newer definition. A missing old folder is allowed,
while its structural and account scope remain binding. New-folder shared consent
uses the outer relink fingerprint. No external files or saves are moved or adopted.
Read-only managed planning can show an alternative while the registration stays
usable. Ordinary installation and updates still refuse that ownership conflict;
the UI and adapters do not create another authority.

Core's reviewed external-to-managed transition prepares a separate verified
native-portable copy with no shared-account or managed-preparation contract. It
requires an empty Core data store, no managed version or unfinished download, and
a destination outside the external folder. Its authorization binds the existing
stable installation-review digest, retained definition and exact external-row
bytes; volatile capacity is rechecked without invalidating consent. The existing
installer stages, verifies and journals publication. Schema41 retains the exact
external-registration SHA-256 in that journal and fences older writers. One
immediate SQLite transaction checks the registration, pending launch/download and
managed-version preimages, retires the external row and records the active
verified install. No external files or data are adopted, copied or removed.

Recovery reuses the retained native contract and repeats the separate-path,
empty-data and registration checks, or recognizes the same already committed
install. Conflicting state stays held with both copies preserved. Postcommit
failure carries the publication owner's known install identity through later
journal, activity or database-readback failure; current active state is confirmed
separately. An upstream profile can still be shared when the player explicitly
launches the new copy. A separate runtime is not a save migration or isolated
profile. CLI/API81 and Tauri translate this Core review/apply operation; React
holds only transient review state and keeps committed failure visible until an
explicit current-state refresh.

#### Upstream observations

The [configured upstream observer](UPSTREAM-OBSERVATIONS.md) owns bounded,
read-only provider collection and factual operational checkpoints. It submits
inert observations through the standalone CLI to core's existing release
channel and asset policy. Core validates the exact scope and facts and exports
metadata eligibility separately from authentication, integrity and admission.
The CLI translates this offline command without opening a library. The
observer neither writes catalog support nor owns installed/update state;
existing crate dependency rules remain unchanged.

### Saves and settings

Before launch, catalog-declared persistent paths are synchronized from `user/<port-id>/` into the active version. They are collected from that exact launched version when the child exits and before update, staged activation, rollback, removal, or backup. Synchronization refuses symlink destinations and ancestors. A per-version marker prevents a fresh release's defaults from replacing established user data while still recovering changes after an abnormal exit. Adapters may also use an upstream storage contract: Libultraship receives `SHIP_HOME`, N64 recomp releases get their upstream-supported `portable.txt` marker, and a reviewed catalog entry can declare a portable marker beside its executable together with a narrowly validated source-import variable and fixed arguments. Mutable paths are resolved against the same working directory the adapter launches, including when a release archive contains a wrapper directory.

Catalog `persistent_file_patterns` extends the same core-owned persistence boundary to named save files. Rules are literal nonempty filename prefixes/suffixes in one working directory, with no recursive traversal or general glob syntax. Embedded persistent patterns can explicitly match an empty interior. Indexed definitions and disposable runtime patterns keep the existing nonempty interior contract. A scan streams the directory and admits at most 1,048,576 entries and 65,536 matching regular files (bounds raised on November 22, 2026 from 4,096 and 1,024); beyond either bound the operation refuses instead of protecting a subset, and links, directories, special entries and unsafe filenames fail closed. Collection and restore consider both source and destination names so deleted/restored-away profiles cannot reappear. Manifest schema 5 stores the rules with their resolved directory, preserves immutable executable/bootstrap/runtime checks, records the qualified target platform and each immutable file's executable intent, and rejects changed rules or permissions during import. Schema 2-4 manifests remain readable without silently acquiring executable metadata they never recorded. Signed catalog delivery keeps persistence rules frozen like literal persistence paths. This adds no adapter authority or crate dependency; the existing architecture metadata rules remain unchanged.

Catalog `runtime_mutable_file_patterns` reuses that anchored filename syntax for narrowly reviewed, disposable files created inside the managed runtime working directory. Core projects both pattern classes into the existing manifest `mutable_file_patterns`, with their separately resolved directories, so immutable verification has one fail-closed matching boundary. Only `persistent_file_patterns` participates in enumeration, backup, restore and migration; runtime-only matches never become player-data ownership. Catalog validation refuses unsupported adapters, overlapping declarations, executables, source materialization, Portcove metadata, exact runtime paths and persistent data, while manifest construction and import repeat the resolved executable/runtime checks. An absent field preserves prior catalog serialization and existing manifest schemas require no new authority. External per-user paths remain outside this contract.

Before rollback, retained reuse, or staged activation switches the active pointer, core collects the current launched version and synchronizes its target. A previously launched target also loses persistent entries deleted from canonical data; a never-launched version keeps upstream defaults absent from canonical data. Synchronization failure leaves the old pointer authoritative, and activation recovery repeats the same order. This prevents a stale launch marker from collecting older saves over current progress after a version switch.

Removal consumes its short-lived, one-use, state-bound authorization under the port lock before collecting live data. An admitted operation may finish a large collection after that token's expiry; expiry is never extended for a new request. The recovery journal is published with the exact managed paths before quarantine begins. A rejected request cannot collect live data or create a resumable removal intent. Startup marks legacy empty preparation intents as failed without claiming that versions were removed.

Core also owns the read-only output-destination preview, capacity/ownership assessment, state-bound fingerprint, one-use authorization, port locking, and apply-time revalidation. CLI and Tauri translate the same preview and mutation results. New desktop storage commands bind each request to the active bootstrap generation, while React holds only the typed path entry and transient review state; a library, port, path, or newer-request change discards an old response. The Settings surface reviews whole-library switching separately, and a game page labels its per-port choice “Install folder” and states that it changes future placement without relocating recorded installs.

#### Host preferences and library selection

`HostPreferenceStore` provides bounded format-1 host preference storage and selection provenance without moving a library. CLI and desktop use its platform configuration path outside movable library data and credentials, with an optional absolute preference-file override for portable/test hosts. Selection precedence is an explicit invocation path, saved path, then the platform default. Invalid selected configuration fails visibly; an explicit invocation path or reset remains available when preferences are corrupt or from a future format.

Preference writers serialize through a process lock keyed by the exact preference path before taking the persistent sibling operating-system lock, then publish a flushed sibling atomically using the shared durability helper. The process lock closes platforms where operating-system file locks do not serialize handles owned by one process; the sibling lock preserves the cross-process boundary. Reads never create files. Setting or clearing a library preserves compatible unknown JSON fields and unrelated host preferences; explicit recovery reset replaces the whole document, including damaged or future-format content, with current defaults. Core validates that a saved target is an existing empty directory or recognizable Portcove root, refuses symlinks, filesystem roots, unrelated content, and preference/library overlap, then stores its canonical path without initializing it.

Desktop compares existing library roots through Core validation. Reselecting
the active root keeps the workspace generation and preference bytes when the
canonical choice and startup source already agree. An explicit change to the
startup choice still persists, even when the current library stays open.
The Settings review classifies directory evidence without opening or creating
a library. It discloses the canonical path, recognized database or recovery
records and the startup effect. Before acting, Desktop recomputes the review
against the current generation and preference selection. Core compares the
reviewed preference change again under the host preference lock. Replacing an
invalid preference document requires an explicit full-reset review. A retained
move source prompts the player to pick the current folder, while startup keeps
following the recorded move. Core still opens and validates the chosen library.
Switching roots requires the outgoing library to be idle.

Favorites use the compatible `favorites_by_library` extension in that same
format-1 host preference document. `HostPreferenceStore::favorite_ports` and
`set_favorite` read or change independent canonical port IDs under a selected
library's canonical 32-character lowercase hexadecimal ID obtained from `Library::identity_record`. Display-name
corrections and managed library moves preserve that identity; importing into a
different library does not inherit its favorites. Temporarily absent or retired
catalog IDs remain stored until explicitly unset. The existing locks, atomic
publication and 64 KiB document limit apply, and unrelated preferences and unknown
extensions survive a change. Removing the last choice removes the empty extension;
explicit preference reset clears it with the rest of the document.

Only favorites operations decode this extension. A malformed favorite map reports
an actionable preference error without preventing ordinary library selection,
locale or host-tool preference operations, and those writers preserve it as JSON
data rather than silently deleting it. Reads create no storage, and favorite
changes neither open a library nor confer installation, source or catalog
ownership. These private host choices do not enter public catalog data or trigger
networking or scanning. This is the Core preference foundation for #1552; Desktop
toggles, filter composition, counts and navigation remain separate implementation
and acceptance work under that issue.

Game-first browsing uses existing explicit `original_game.id` relationships;
unknown titles remain standalone port entries. Core keeps one active installation per
port, so a game's "installations" are its grouped ports: the desktop view model
(`gameInstallationRows`) derives each row's ownership, version and location from
`PortStatus` and downloaded setups, with no separate Core aggregate (#9742). Library organization stores an
optional `preferred_port_by_game` map in the existing Core host preference store,
scoped by canonical library identity and guarded by its acknowledged revision.
The choice is advisory: source editions, registrations, release/channel selection,
install records and action permission keep their independent owners. Known stale
choices require deliberate reselection, filtered-out choices remain saved, and
combined filters still require one actual matching implementation. An unambiguous
installed implementation retains its existing supported offline action when
optional preferences or comparison information cannot be read. Every alternative
remains reachable through the existing stable port/install detail routes; no
group selection transfers saves or replaces an installation.

For a live desktop switch, the adapter makes its current state unavailable and drops its cached library/providers. Core then acquires an exclusive lease on the old root; an already-dispatched operation retains a shared lease and makes the switch fail, after which the adapter reopens the old state. Only a successfully opened target is persisted and published as current. A monotonically increasing bootstrap generation remounts React's library-owned state so results from the old workspace cannot populate the new one. This introduces no second library authority or database/catalog migration.

### Backups

Persistent-data backups use the same per-port lock and canonical user root. A backup is copied into a same-volume temporary directory, rejects symlinks or unsupported entries, flushes every copied file plus its identity/count/size/tree-digest manifest, and is then renamed into `backups/<port-id>/<backup-id>`. That rename is an atomic namespace-visibility boundary for running processes. On Linux filesystems that accept directory `fsync`, core also synchronizes the staged directory tree and relevant library/backup parent directories before the rename, then synchronizes the final parent before returning success; a final-parent sync failure attempts to roll the visible snapshot back to private staging. Other platforms and Linux filesystems that reject directory synchronization explicitly do not receive a sudden-power-loss durability claim. New stages write a bounded preparation identity before copying; the final manifest binds its backup ID to that same staging name. Inventory holds a per-port lock probe while classifying private backup stages; the probe may create the normal lock file but does not rewrite its owner payload. An active owner is not called abandoned, an idle owned stage is reported as recovery-required through backup inventory and doctor, and an unowned or mismatched entry remains explicitly ambiguous. The staged manifest distinguishes an interrupted copy from complete-looking but unpublished data; neither stage is a restorable or verified backup. Lock ownership that cannot be checked remains ambiguous, and no stage is cleaned automatically. Inventory still returns published manifest entries alongside structured per-entry problems, and marks unmatched private deletion data or an incomplete deletion journal as recovery-required; one damaged entry cannot hide healthy backups or prevent an unrelated new snapshot. A validated deletion that has already moved its backup out of view (quarantined or later, original absent, and neither a runtime-safety binding nor an unauthorized runtime-safety companion) is the exception: the next backup, restore, deletion or version change attempts to finish it under the port lock before its own unchanged guard, so inventory and the restore and create assessments do not hold those actions for it. If that attempt or a startup recovery attempt fails, the journal records it and inventory holds again until a later startup recovery finishes the deletion. Doctor lists the deletion until it completes. Restore review stays read-only: it refuses only for a pending deletion that the restore could not finish. Restore stages and rehashes the selected tree before mutation, creates an automatic safety backup when current data is non-empty, and records the staged/current/recovery paths before swapping them. Startup can finish either half of an unambiguous process interruption; that journal and same-volume rename boundary do not claim cross-platform power-loss atomicity. Confirmed deletion records the exact bounded original and private quarantine paths before rename, then advances its lifecycle record after quarantine, filesystem removal, and commit. Startup completes an unambiguous authorized deletion, including a partially removed quarantine, but retains ambiguous or out-of-root state for repair review. Backups are intentionally independent of install rollback: they preserve mutable data, while release rollback changes application versions.

#### Unknown player-side files

Managed portable runtimes (native-portable, generated-cache, N64
executable-parent and ready staged-source archive routes) use complete
immutable verification. Since [#5359](https://github.com/boburning/portcove/issues/5359)
Tier 1, `service::native_portable::portable_runtime_unknown_files` is the one
place that splits its result. Hazards hold update, rollback target, removal
review, collection, the persistence contract and backups exactly as before:
changed, missing or permission-changed manifest files and undeclared hazards.
An undeclared file is a hazard when it is a link, reparse point or other non-regular entry; when its name is a program or script (`exe`, `appimage`, `bat`, `cmd`, `ps1`, `sh`, `msi`, `jar`, `vbs`, `lnk`) or code (`dll`, `so`, `so.N`, `dylib`, `asi`, `node`, `ocx`, `cpl`, `sys`, `drv`, `com`, `scr`, `js`, `mjs`, `cjs`, `py`, `pyc`, `pyo`, `pyd`, `pth`, `lua`, `luac`, `psm1`, `wsf`, `hta`, `jse`, `vbe`, `gd`, `gdc`, `pck`, `wasm`, `class`); when it has an executable mode bit; when its first four bytes are an executable signature (PE `MZ`, ELF, Mach-O, universal binary or Java class, or a `#!` interpreter line); or when it is anywhere under the `resources` folder beside the executable of an Electron-shaped package (one that ships `resources/app.asar`, `default_app.asar` or `electron.asar`). Changed, missing or permission-changed package files are hazards too. The extension list and signature sniff live in
`package_layout::is_unknown_file_hazard`; the Electron rule is
`install::electron_resources`, because Electron loads `resources/app`,
`resources/app.asar` or `resources/default_app.asar`, whichever it finds first.
Package recognition and unknown-file matching use ASCII case-insensitive folder
and archive names. Carry exclusions use that same target manifest to exclude
the entire resource folder, including nested additions and ledger removals;
folders outside it do not acquire this exclusion.

Every other undeclared regular file is an unknown player-side file, such as a
settings file a game writes beside itself. `VerificationReport` keeps it out of
`failures` and reports `unknown_file_count` with up to 64 sorted paths; `valid`
still means an exact match. Unknown files do not hold those operations or
launch. An update leaves them in the old version folder; nothing carries them
forward.

Launch-time `verify_critical` applies the same split to the full inventory.
Beside the selected executable it still rejects new programs, libraries and
links, and new names on the reviewed loader-read list in
`install::is_loader_sensitive_name`: `<proxy>.ini` and `<proxy>.cfg` for common
proxy DLLs (`dinput8`, `d3d9`, `d3d11`, `dxgi`, `dsound`, `winmm`, `version`,
`xinput1_3` and similar), `ReShade.ini`, `dxvk.conf`, `enblocal.ini`, the
NES/SNES-recomp developer-listener switch `debug.ini`, and
`*.exe.config`, Mono `*.dll.config`, `*.exe.manifest` and `*.exe.local`,
case-insensitively. Mono's per-assembly configuration can redirect native
library loading; ordinary `.config` files and backup suffixes are not added
to the loader-read list. The
list also covers Godot `override.cfg`, CPython `pyvenv.cfg` and `*._pth`, .NET
`*.runtimeconfig.dev.json`, numbered proxies such as `xaudio2_9` and
`d3dcompiler_47`, and undeclared portable markers (`portable.txt` and the
catalog's `<engine>_portable.ini` names), which would silently move saves into
the version folder where they are never collected. That
list keeps audit finding PCV-REAUD-003 from
[#237](https://github.com/boburning/portcove/pull/237) (#17, #20) and
[SECURITY](../SECURITY.md); the owner narrowed it on November 14, 2026 from
every new `ini`, `cfg` or `toml`. Ordinary settings such as `settings.ini`
beside the executable, and loader names elsewhere, launch. The game-update
acquisition precondition, update reuse and the rollback target check use
`verify_critical_for_replacement`, which starts no process and treats even the
loader-read names as unknown data.

Every backup copies the unknown files of the versions it already checks (the
collectible active version and every generated-cache version) into
`unknown-files/<install-id>/<install-relative path>`, beside `data/`. Removal
first takes an ordinary backup holding the unknown files of every version,
because removal deletes the version folders, and its review lists them
(`PortRemovalPreview.unknown_file_count` and up to 64 paths) and binds them
into the review fingerprint. The manifest records the area as `unknown_files_v1`
(count, size, digest) outside the restorable content digest, and
`BackupRecord.unknown_file_count` exposes the count. Restore copies only `data/`,
so it never writes an unknown file into a declared path, and an older reader
ignores the area. Restoring the area is Tier 2 work.

A removal backup collects every version, and stores identical copies of one
file once. Copies are identical when they share a path relative to each
version's persistence root (from the selected executable, as verification
reads it) and the same SHA-256. Each distinct copy stays in the first
installation's folder (by id), and `unknown-files/index.json` lists every
installation's copy with `stored_in` and `stored_path`. Such a backup is
recorded as `unknown_files_v2`, whose `file_count` counts every copy and
`stored_file_count` what was stored; a backup where nothing collapsed keeps
`unknown_files_v1`. An older reader ignores v2 and shows no unknown files for
that backup. Each stored copy is re-hashed after copying, and each collapsed
copy's game-folder file is re-hashed afterwards too, so no copy changes
unseen during the backup. A write after the backup and before removal moves the
folders is not covered, as in Tier 1. The free-space check, in the removal
review and in execution, counts stored copies, so the copies Tier 2 places in
several versions need no extra space. A backup whose `data/` is
empty, holding only unknown files, cannot be restored (restore and its review
refuse it, and the restore assessment ignores it) and is never the latest
protection in `BackupInventory.protection`.

Output relocation, library transfer copies and managed preparation output
checks still require an exact match and refuse any unknown file. That is
intentionally strict for now: those paths copy or re-derive the whole runtime,
and Tier 1 does not decide how unknown files travel with it.

Tier 2 (T2-2) carries harmless unknown files to the version about to become
active, under the port lock and before the pointer changes, at staged
activation, update reuse, rollback and recovery of an interrupted activation.
Only native-portable, ready staged-source archive and N64 executable-parent
installations take part; generated-cache and every other route never carry.
The library ledger (schema 61, `carried_files` and `carried_file_outcomes`)
records each version's carried or recorded digests and lineage, never bytes.
A copy in the target is replaced or removed only when it is a recorded,
unchanged ancestor of the source's file, or Portcove's own interrupted
placement from that source; every other difference keeps both copies. Paths
the current definition or any retained installation declares, the target's
package members and folders, generated metadata from both active and target
versions, loader-read names, Portcove metadata, unsafe or short names, case
collisions, links and sensitive entries are never carried. Pending rows are
committed before anything is written; copies are staged in each destination's
nearest existing ancestor, without creating missing folders, verified against the plan's approved digests and published only
when all are staged, each after an unchanged-destination and exact-parent
check. Missing folders are created only during publication, so a planning,
staging or verification hold leaves no new empty destination folders. A partial
publication may still leave folders; no directory deletion authority is inferred.
Too little free space (the larger of 1 GiB and 2% kept) carries nothing
and the switch goes ahead; a modified active version carries nothing and
records `source_modified`; a locked or changed file, or a partial earlier carry
the switch cannot finish, holds. The step has no cancellation or progress yet,
and the recorded outcome is exposed by `PortStatus.carried_files` (T2-3)
only while its target is active. The bulk status query joins the known-format
outcome with a byte bound before loading its JSON; malformed and future
disclosure rows do not break status. Complete counts and observed copy/space
bytes are recorded before path examples are truncated. Legacy rows retain
unknown totals. CLI status and Desktop version details show this historical
result, distinguish unavailable source coordinates and never recheck files or
grant a file mutation through the disclosure.

An explicit backup and removal (review and execution) copy every unknown file
and need only the space for the whole backup (owner decision, November 15,
2026): when there are unknown files, the library volume must keep the larger
of 1 GiB and 2% of the volume, capped at 8 GiB (owner decision, November 22, 2026), free after the saves and settings plus the
stored unknown files, or they hold instead of truncating. A removal with no
unknown files takes no backup, and an explicit backup of saves alone, checks
nothing new. The removal review reports the stored unknown bytes as
`PortRemovalPreview.unknown_file_bytes` and binds them into its fingerprint;
Desktop and the CLI say how much those files take in the backup, which stays
until the player deletes it. The caps of 1,024 files, 16 MiB in one file and
64 MiB in total bound the automatic snapshot before a version change, the
restore safety backup and the portable-save import snapshot: past one they copy
none of the unknown files and record `unknown_files_left_in_place_v1`, because
those operations delete nothing and run on every switch. The legacy Ghostship
recovery safety snapshot keeps the caps and holds past one, because its
capacity review is sized for them. Update, rollback, collection and launch are
never held. Declared
persistence, retained-scope receipts and canonical collection are unchanged.

Elsewhere in this document, “atomic rename” describes namespace visibility and the operation's tested process-crash boundary unless an accompanying directory-sync step explicitly extends the claim to supported power-loss durability.

Backup inventory exposes separate Core creation and Restore assessments. Restore
review eligibility requires a usable snapshot, safe owned locations and no
post-Preparing restore or pending backup deletion other than one the restore
itself is expected to finish, as described above. Unreadable history with no
verified snapshot remains held rather than asserting an empty inventory. Damaged
identified snapshots do not hide an unrelated usable snapshot. Allowed means a
selected review may be attempted; it does not grant consent or certify the
selected tree. Desktop consumes only the current Restore assessment, including
failed/pending refreshes, independently of Delete. Doctor remains history-only;
execution preserves its locks, integrity checks and state-bound authorization.

### Portable saves

`portable_saves` owns a small explicit registry of finite portable-save
contracts, the classification of one canonical player-data root, and the
bounded bundle codec. A contract names one game, exact versions, platforms and
the exact files that are portable progress; every other entry has a local role
(device configuration, mods, generated, original-derived, other player data,
Portcove metadata or unknown) and never moves. The registry is Core policy
rather than catalog data because it is a reviewed save-compatibility claim, not
a persistence declaration; move it to catalog data when a second family is
qualified. Bundles carry hex-encoded bytes in a `deny_unknown_fields` JSON
document, so import never extracts an archive or follows a link, and accepts only
contract paths with matching sizes and digests.

`service::portable_saves` is the thin service facade. Export locks the port,
collects runtime data, rechecks the reviewed content digest and publishes a new
file without replacement. Import creates no new lifecycle: under the port lock it
consumes state-bound consent, collects runtime data, rechecks the review, then
uses the backup owner's overlay snapshot to publish an ordinary backup of current
canonical data with the reviewed change applied inside the unpublished stage.
Restore consent for that snapshot is issued while the lock is still held; the
existing restore then repeats its state check, takes the safety backup and owns
journaled recovery. Relations are decided by content digests and a lineage
record kept inside the canonical root, so backups and restores carry it with the
data. Timestamps never select a winner.

`service::portable_save_folder` is the one optional transport: a player-named
existing folder outside the library. It stores immutable content-addressed
bundles, derives branch heads from recorded bases, and records explicit
resolutions as empty `superseded/<digest>` markers; it never overwrites or
deletes folder content. Status, push and pull are explicit requests with no
stored folder, credential or standing apply permission. Pull passes the bundle's
recorded (unauthenticated) folder history to the same import review and apply path, so a transport
adds no new lock, journal or recovery owner. An unavailable folder is an offline
status, not an error for local play.

### Library transfers

[Concurrency](#concurrency) describes the shared library lease that a transfer
must acquire exclusively. [Public library identity](#public-library-identity)
remains stable across a managed move; [library imports](#library-imports) owns
the separate checked destination and historical-admission contract.

`portability` owns the versioned metadata document and its export policy inside core. It uses the library's existing source/install readers inside one SQLite read transaction, with typed settings and history. It exports identities and references, not payloads or credentials; managed paths become relative and the four content categories remain explicit. A metadata file is published from a flushed private sibling file without replacing an existing destination. CLI and Tauri only translate output choices and native picker results.

`library_transfer`, `transfer_copy`, and `library_move` own move planning, copy verification, and authority transitions respectively. An exclusive source lease excludes every current client and launch supervisor. The reviewed plan binds metadata and each managed file's hash, detects portable-path collisions and unsupported entries, and budgets destination space. A versioned journal precedes its identified activity, so interruption before activity creation is recoverable. The original library receives a pending authority marker before copying. A newly created destination holds an exclusive lease and a pending marker while files are individually published without overwrite and SQLite is snapshotted with `VACUUM INTO`. Copied paths are rebased; active, previous, and staged identities remain unchanged. Source and destination inventories, logical metadata, database integrity, and all immutable install manifests are verified before a destination receipt is written.

Publication records the source as moved before clearing the destination's pending marker. Normal library opens follow only matching receipts, stop at pending transfers, and bound relocation chains. Recovery after activation only finalizes bookkeeping; it never copies old data over a destination that could have received new saves. Abort before publication removes the original's gate and retains the incomplete destination under its gate. Neither operation deletes either data tree. Pending transfer activity remains running with an explicit recovery journal, then becomes succeeded or failed on completion or abort. Flushed files and directory synchronization support Linux process/power-loss recovery; Windows/macOS retain process interruption recovery without a directory power-loss guarantee. Tauri owns only the temporary handoff of its cached library/provider handles and reopens the root selected by core. This changes no durable domain ownership or crate dependency rule.

## Library recovery bundles

Core previews a bundle from one existing library and a separate destination.
The review binds the library identity, exact metadata and managed file inventory.
It accounts for managed versions, library user data, source inbox, backups, toolchains
and local artwork. External runtimes and save locations, external original or BIOS
files, unknown save locations and host credentials are excluded. Recorded external
source references can remain in metadata as locations to verify or relink later.
An installation managed by Portcove outside the library root holds the bundle
review because its installation record and runtime could not be restored together.

Creation takes the same exclusive source lease as a library move and rechecks the
review. It writes an authenticated intent in a private sibling directory and copies
into that directory. The destination filesystem must enforce private owner access
for the staging and payload directories. The original library keeps its existing
authority and active preference.
Core verifies the copied inventory and metadata, rechecks the source and publishes
the bundle with an atomic no-replace rename. Staging remains separate from completed
bundles. Recovery reads the exact intent and either completes the staged copy against
the unchanged source or verifies the already-published bundle. A changed source needs
a new review and the old staged files remain available.

Bundle inspection validates the format, installed-contract authority, exact content
and host-authenticated receipt without opening a library. The receipt uses a separate
proof domain from historical installation admissions. A different host cannot use
that receipt to establish local verification or publisher authority. Restore binds
the verified receipt and checked import plan to a new or empty destination outside
both the bundle and its source library. The import journal retains an authenticated
bundle admission tied to the exact transfer and restore plan. Resume checks the
bundle receipt again before publication. After publication, the retained activity
and destination own completion of bookkeeping. The player opens the recovered library through the separate library
selection operation.

In Desktop, open **Settings**, then **Library and storage**. Select **Create
recovery bundle** to review coverage and the destination before copying. After
a restart, review the same destination from the same library. A matching
interrupted intent offers **Resume bundle creation**. If a write fails before
Core can authenticate the journal, the error does not offer a staging resume.
After authentication, copy failure preserves the journal and copied data for
another attempt. When the authenticated
intent matches a publication at that destination, **Verify published bundle**
reads the exact receipt and checks its contents without replaying the copy.
Select **Inspect or restore a bundle** to verify a finished copy and review a
separate restore. If verifying the selected folder fails, Desktop keeps the
folder available to retry and offers the verification details. An occupied
restore folder keeps the verified bundle and returns focus to the destination
field, with a request for a new or empty folder. Core still refuses the occupied
destination and supplies the technical reason. A fresh review of the same
bundle and restore folder rediscovers its authenticated transfer. Resume checks an interrupted copy,
and a completed restore offers a read of its recorded result. After a restore completes, choose the restored folder through library
selection when you are ready to use it. The Settings page keeps the individual
library information export and manual copy controls alongside the bundle flow.

Core reports each failure's outcome at the operation that observed it. The
read-only commands that inspect a bundle, check a published bundle against its
review, or read a recorded restore result report that no files changed. A
restore failure before its journal exists reports that the restore did not
start: nothing was copied, and the destination holds at most an empty folder
with its lease file, which a new review accepts. Once the restore journal or the
authenticated creation intent exists, every failure reports recovery required
and names the resumable folder. This includes a re-check of the bundle inside a
restore, a cancel and a full drive. When the operating system reports a full
drive or quota, Core shows a plain explanation and keeps the operating-system
text in the technical details. An aborted import that is reviewed again reports
no changes.

Portcove never deletes a retained creation staging directory or its `work`
folder. After publication, the staging directory and its `work` folder stay in
the destination's parent until the player removes them. Retained staging may hold
the only copy of data the player needs, so automatic cleanup needs its own
review. No safe cleanup for these directories exists yet; it is an open item.

The opt-in Linux storage-exhaustion test uses an empty 80 MiB tmpfs in
a private mount namespace. It reserves space after Core writes the authenticated
intent, observes the kernel's write failure, then frees the reservation and
resumes the same copy. Run it through the normal resource guard from an
isolated checkout:

```sh
node scripts/dev-storage.mts run -- node scripts/run-rust-tests.mts --guard-command \
  unshare --user --map-root-user --mount --propagation private bash -eu -c '
    test_mount=$(mktemp -d "$PORTCOVE_TEMP_DIR/recovery-enospc.XXXXXXXX")
    cleanup() {
      if mountpoint -q "$test_mount"; then
        umount "$test_mount"
      fi
      rmdir "$test_mount"
    }
    trap cleanup EXIT
    mount -t tmpfs -o size=80m,mode=0700,nosuid,nodev,noexec tmpfs "$test_mount"
    export PORTCOVE_RECOVERY_TEST_MOUNT="$test_mount"
    cargo test --locked -p portcove-core --lib \
      a_full_filesystem_leaves_the_exact_recovery_copy_resumable -- --ignored
  '
```

The test exercises Core copying against a real Linux capacity limit. It
uses the Core unit test's deterministic authority and does not qualify the
production secure store, Windows filesystems or the Desktop presentation.

## Library imports

Library import reads a metadata export and an explicitly selected copy of its content trees without opening or migrating the input database. The destination must be new or contain an empty Portcove library; merging into existing domain state is rejected. Core reviews capacity, portable paths, source references, and active/previous/staged identity, then requires the content-bound plan again under an exclusive destination lease. A bounded destination-owned import journal is also the open gate and is published before database initialization or copying. Metadata hydration uses one SQLite transaction and the same source/install writers as ordinary registration. The shared transfer verifier checks all copied bytes and manifest identities; import additionally rebuilds the current platform executable, mutable-path, and critical-file policy for comparison with each restored manifest. An exact retained definition that records prior authenticated admission remains the authority for its own installed version, including a successor port absent from the running client's embedded catalog. Export first requires the retained identity to match the source library's persisted active or rollback selection transaction, then binds the selection role plus install, manifest and selection identities to a host-local key in operating-system secure storage. Planning and every recovery read verify that receipt before using the digest-bound retained graph; this deliberately proves same-host continuity rather than inventing cross-device trust. Import restores that admitted active/rollback context into the otherwise empty destination before comparing its metadata. A bare definition snapshot, copied catalog, unknown port ID, structurally valid admission object, or self-consistent content hashes cannot create admission, and an unadmitted retained contract for an embedded port must still match the embedded installed-code contract. This preserves frozen source, execution, persistence, artwork and qualification identities without treating the current definition as permission to rewrite historical installs. It establishes consistency with a trusted local backup, not independent publisher authenticity for that backup.

Only a verified import changes its journal to published and becomes openable. The verified and published phases require a host-authenticated proof bound to the transfer and complete reviewed plan, so changing the mutable phase enum cannot skip copy, metadata, inventory, database, artwork or execution-contract verification. Recovery after publication finalizes bookkeeping without reading offline input or replaying old saves. Terminal activity is idempotent, and an interrupted abort cannot later publish as success. Completed journals move under recovery so normal opens do not parse a full historical inventory. CLI abort preserves and gates an incomplete destination; a subsequent import uses another empty root. Desktop Settings restores into the currently configured empty library, releases cached handles for the core operation, obtains native confirmation of the trusted backup and destination, and reopens the same root. Original source references retain their locations and must pass current profile validation or explicit relinking before use. There is no new crate boundary or parallel library authority.

## Source discovery

Core owns opt-in discovery requests, traversal and hashing budgets, candidate validation, and explicit acceptance. Search requires selected roots and profiles; it does not infer personal folders. It skips symlinks and entries outside the canonical selected roots, filters extensions and size before hashing, bounds traversal and hashing, and shares original-file/cartridge-ZIP identity validation with manual registration. Equal source contracts share a hashing pass. Schema-2 scans select extensions from current exact file representations rather than their potentially narrower informational schema-1 projection; the shared inspector also accepts those current extensions when reviewing or importing a candidate. Schema-1 catalogs retain their exact-hash lookup. Only a unique exact identity admitted by the shared inspector becomes a candidate. Complete schema-2 directory file sets also participate: the shared inspector matches required member names, digests and coherent variants from scan-local observations. Member enumeration and hash work share the request-wide budgets; incomplete directories cannot establish unique membership. Ordinary-file and directory-set matching reuse byte observations without sharing admission. File-set ZIPs use the same schema-2 matcher with safe root-level member inventories, bounded/cancellable member and container hashing, and scan-local facts shared across file-set profiles. The original container and normalized file-set aggregate retain distinct identities; old snapshots remain readable but stale when scan coverage changes. Exact schema-2 GameCube ISO/GCM representations also use the bounded raw-file observation and the existing disc matcher without conversion. Applicable profiles share one original-byte hashing pass while admission stays independent. Exact schema-2 STFS LIVE compound inputs also participate, including extensionless packages, as do content-identified LIVE and PIRS packages. A four-byte probe (LIVE, or PIRS only when a selected profile declares a content identity) is bounded by the entry limit and does not hash unrelated inputs; matching packages share one bounded raw hash across applicable ordinary-file and compound profiles. Only an exact compound digest match or a declared content identity triggers the bounded structural and hash-tree validator, once per file. Probe, hashing and validation use one open handle, with canonical-path, object, size and modification-time checks before and after inspection. Structural reads are additional bounded I/O, not hash bytes; no persistent cache or universal concurrent-mutation guarantee is implied. Windows and Linux CISO/GCZ/RVZ/WIA and complete PSX CHD sets participate through the bounded normalized observer described below; original-byte processing allowances and normalized logical identity remain distinct. ZIP-contained STFS is not an admitted LIVE representation. Structural-only inputs and pinned upstream validators can yield separate preliminary selections requiring fresh review; they are not exact candidates. Results are candidates, never registrations. Acceptance runs current validation under the existing source/dependent-port locks and compares the reviewed normalized digest before writing the registry. CLI and Tauri expose this core operation; React holds only the selected search scope and transient result list.

One-off discovery accepts at most eight explicit roots. For saved folders, Core
keeps the deduplicated available scope in one checkpoint and visits up to eight
root trees per batch. Later batches retain the same match inventory and may
continue after reopening the library. Checkpoint, match and I/O limits still
apply. An unavailable saved folder is recorded once for that scan.

Core also provides explicit bounded registered-source observation batches,
separate from query evaluation. Readers cover ordinary raw files, uncompressed
GameCube ISO/GCM inputs and schema-2 directory file sets. Directory sets use the
shared complete-variant matcher, retain opened directory/member identities and
recheck the complete top-level inventory before acceptance. Across a batch,
directory enumeration is bounded to 4,096 entries and 256 KiB of names, and
at most 4,096 opened member/file identities are retained. Incomplete or
incompatible members never establish an admitted set. ZIPs, compound inputs,
validators and helper-driven disc readers remain NotChecked.
Complete set byte observations remain separate from identity admission: unchanged
bytes can be Current while an ambiguous or incompatible identity stays rejected.
Without a complete comparable observation, baseline health remains NotChecked.
It shares the existing identity matcher and complete inspection report, checks
the opened file's location/object/size/mtime before and after reading, and rechecks
retained handles, library identity, catalog and registrations before returning.
Profiles, individual/aggregate hashing, response size and cooperative elapsed
work are bounded. The elapsed limit does not interrupt blocked filesystem calls;
adapters must await the worker before terminal settlement. When it runs out, the
original being read and every later one are reported as `NotChecked` with state
`source_not_checked_yet`, never as missing, unreadable or unsupported, and the
originals already checked keep their results. The batch's own final fences
recheck the retained handles and re-list retained directories (bounded by the
inventory budgets), so they run to completion past the deadline and stop only
for cancellation. A caller with its own deadline, such as the game-file query
refresh, still discards the whole result when that deadline passes. These dated facts
write no registrations and establish neither continuous freshness nor route,
platform or selected-release eligibility. Legacy identity remains unknown.
Public CLI/Desktop transport and complete game-file query predicates remain
separate work under #1551 and the explicit API version boundary.

Explicit saved game-file roots are a separate core-owned input authority. A
catalog-wide foreground scan considers only currently available saved roots and
records unavailable roots as incomplete coverage rather than deletion. The
eight-root scan limit applies to available folders; disconnected saved roots
retain their identities and coverage issues without consuming that limit. When a
selected root contains the current Portcove library, the scan skips that tree
before charging entry or hash budgets and records the omission as a path issue;
a saved root inside the library is refused. The same rule applies to recorded
Portcove-managed custom game-output roots, including their private staging, even
if their volume is temporarily unavailable. The scan does not infer ownership
from arbitrary similarly named directories. The scanner rechecks ownership
before charging directory entries. If more than 64 owned paths
would need omission issues, the scan fails and preserves the prior snapshot so
none are silently omitted. If output ownership changes during traversal, the
scan cannot publish a snapshot; the final registry comparison and snapshot
write share one database transaction. The foreground command returns its own
published snapshot. A later read of the saved scan serves the latest snapshot,
which another invocation may have replaced. After a successful scan, core atomically
replaces one bounded versioned snapshot containing
the exact root identities and states, authoritative catalog digest, discovery report,
limits and completion time. Current format 12 retains the delivered original-file/ZIP, directory/ZIP-file-set, normalized raw GameCube, exact STFS LIVE and pinned-validator preliminary discovery contracts, plus bounded normalized disc observations admitted independently through the existing schema-2 disc matcher. CISO streams the standard GameCube logical extent without materializing a full ISO. Windows decoder inspection copies one bounded original atom into private local staging, preflights fixed container headers/maps/metadata before decoder buffering, applies an OS-enforced job memory cap, supervises output growth and time, and requires positive tree closure before consuming output or cleanup. Output polling is not a hard Windows file-write quota. Original bytes are rehashed before publishing the observation. Complete PSX sets require the pre-enumeration directory handle, all ordered members, checked aggregate sizes and hashes, and final original-byte verification. No scan registers or prepares a source. On Linux, decoder inspection uses a private user/PID namespace with an atomic init pidfd and a bounded private startup gate. Positive terminal waitid(P_PIDFD) joins namespace teardown before consuming output or cleanup, including detached and nested descendants. Per-process address-space and per-file write limits are hard bounds; output-tree polling supplies the separate aggregate/depth/entry bound. Ordinary Unix process groups cannot prove escaped-descendant closure, and other Unix platforms report tool-based normalized discovery as uninspected. Unsupported Linux namespace capabilities fail explicitly without a weaker fallback. Unknown closure retains private inspection paths and aborts publication. Selected converted-disc inspection and registration on Windows/Linux reuse the same immutable observer and closure custody. Explicit selection has no scan batch/hash allowance, while individual originals and decoded discs have a 2 GiB boundary and selected PSX directories have a 16,384-entry bound. One ordered inventory, its held directory object, and final member-byte checks precede admission; storage identity is never computed from a newly enumerated set after decoding. Preliminary NotRun selections remain separate from exact matches and do not establish compatibility. Earlier formats retain their original readable evidence and become stale until rescanned; unknown historical limits are not invented.
Saved scans retain a library-owned bounded continuation for unfinished entry or hash processing. Each explicitly requested batch replenishes those processing allowances and the per-batch match allowance (a scan-wide match ceiling remains explicitly limited), and the cursor keeps metadata only for the unfinished frontier, ending a batch after a finished folder before its storage bound. Matches are stored as local, rebuildable `game_file_scan_matches` rows (never admission) published in the same transaction as the snapshot, which keeps only a bounded preview plus totals; the cursor binds the rows by count, bytes and a chained digest; resume checks the counts, contiguous order, batches and bytes with aggregates rather than re-reading every record (owner decision: consumers re-verify each match from current bytes), a mismatch restarts the scan while preserving the prior report and rows, and Core serves paged reads that refuse a replaced scan. Earlier-batch matches are not rechecked by the continuation; consumers re-verify them before use. The scan-wide match ceiling is 100,000 matches or 256 MiB of records, while cumulative byte measurements include fresh reinspection work. Deferred files and prior-batch file-set members are checked from bytes again; saved hashes do not grant admission. Identical retry results do not duplicate progressive candidate events. An indivisible input that cannot fit a fresh hash allowance remains explicitly limited and offers a bounded larger CLI allowance or deliberate source selection, rather than a repeated no-progress continuation. Candidate/storage, metadata-work, file-size, depth, archive, symlink and path protections remain bounded. One-off discovery starts anew. Cancellation or failure preserves the last published snapshot. No client can submit a continuation as authorization. Self-containment for launch is decided by what launch would still hand the game, not by family: when it would export, copy again or pass the registered original, the original stays required. Otherwise (sealed source-only preparations, prepared upstream/Libultraship installations with a prepared runtime input, managed PS1 raw sets and cartridge builds that read only installed files) launch uses the manifest-verified installed data without requiring or comparing the original, which repair, rebuild and preparation still need, and readiness reports no missing-source blocker. Saved scans also keep a best-effort, library-owned observation cache keyed by exact file metadata with a platform change identity, representation and identity inspector version; it only skips rehashing unchanged files, is never admission, is forgotten when fresh verification disagrees, and drops rows only for files gone from available folders or removed folders.
Reads report whether catalog bytes, roots, availability, relink state and scan
rules still match the recorded inputs. That does not claim the collection stayed byte-identical after
the scan; the snapshot is local evidence, not a watcher, source registration, setup
intent, or permission to mutate or install anything.

Setup review asks Core for the registered matches of every current saved scan,
including a scan that fits entirely in its preview. Core reads the scan, roots,
catalog binding and current registrations in one transaction. Profile, content
digest and source path must match. On Windows only, the existing absolute-path
comparison accepts ordinary and verbatim disk/UNC spellings while preserving
case and path components. Returned matches use the saved registration spelling;
the registration itself is never rewritten. Other copies with the same digest
remain distinct. React consumes this result without deciding filesystem identity,
and installation review still verifies the current source before authorization.

CLI and Tauri expose that same foreground scan, its normal operation events, and
nullable snapshot readback. They accept only core's typed limits and do not add a
second candidate store or freshness decision. Desktop Settings presents the
explicit saved roots and snapshot, including unavailable paths and incomplete
coverage. A player starts scans and separately reviews an exact candidate through
the existing source-import plan; rendering a result never registers it. React
cannot infer a current scan from saved roots or override core's freshness result.
The initial empty-library Catalog offers optional folder connection through that
same Settings component and focuses its Add folder control. Add and relink use
the separately titled game-file folder picker; cancellation saves no root. This
entry point adds no persistent onboarding state or alternate root authority.
Shared dialog presentation marks its navigation scope explicitly. Controller
Back belongs to the top open scope even when it declines dismissal. Closing a
setup review returns focus to its initiating control and must not also navigate
away from game details.
When a native webview does not expose the Gamepad API, polling treats that as no
connected controller and continues; keyboard navigation remains available. This
does not imply physical controller support in that webview.
For an exact candidate, Settings compares profile ID, original path, and scanned
SHA-256 with the current registered-source list. A match is labeled already added
and can open each catalog port using that profile for its authoritative setup
review; it does not imply that a port is installed or playable. A failed workspace
refresh or stale completed scan disables that continuation.
For an exact match already registered with the same profile, original path, and
scanned digest, Settings shows each related port's current setup state from the
core-owned workspace status and action assessments. A missing or failed workspace
read leaves readiness unavailable; a match alone cannot imply that a source is
registered, a port is installed, or installation will succeed. The player still
enters the existing source or game setup review before any mutation.

Preliminary pinned-validator selections retain their separate NotRun presentation.
After deliberate registration, a consistent preliminary record with the same
profile, original path and digest in the current registry can expose related
ports' Core-owned setup guidance and eligible setup reviews. The view repeats
that validation has not run; registration does not establish an exact edition or
compatibility. Stale snapshots, changed or missing registrations, and unavailable
Core actions cannot open a queued setup review. Preliminary choices wait for a
completed scan batch rather than carrying an old observation into an active scan.
The existing 512-port selection bound and independent implementations apply;
each selected port opens its fresh Core plan without automatic registration or
installation.

Core also lists game folders that Steam, GOG and Epic recorded on this host, so
a player can choose the PC original a remake or source port needs. A
`StoreInstallHost` seam supplies Steam client roots, GOG registry installs and
Epic manifest folders; the production host reads default locations and the
Windows registry, and tests use fixture folders. Core reads Steam
`libraryfolders.vdf` and `appmanifest_*.acf` files and Epic `*.item` files with
bounded regular-file reads, skips unsafe or missing locations, canonicalizes and
deduplicates folders (keeping a linked `steamapps` as its resolved folder), drops
filesystem roots, the home folder and ancestors of the library, and reports the
matching saved game-file root identity plus the stores this host could check,
so an unchecked store stays distinct from an empty one. Core unit-test services
default to a host that reads no store.
The result is a read-only suggestion: it adds no saved root, registration, setup
intent or second scanner, and store titles never identify a source. Search and
admission stay with the existing discovery and inspector. Source import refuses
Move for an original inside a recorded store game folder or a Steam library's
`steamapps` folder, for a folder that contains one, and for any path through a
folder named `steamapps`, so Portcove does not remove a store's files; Copy and
Use current location are unchanged. That decision does not use the bounded
suggestion list. Core's ownership check streams every install record of each
store the host can read (Steam libraries and app manifests, GOG registry
entries, Epic manifests) with no count bound and keeps only the first match.
A record whose location does not exist is a definite absence. An unreadable,
oversized, malformed or relative record, or an unreadable registry entry or
manifest folder, makes ownership `not_checked`, which blocks Move with a typed
refusal rather than allowing it. CLI `source roots stores` and the Tauri
`get_store_game_installs` command expose the same Core result, and Desktop **Find
required files** loads it only when the player asks and uses a chosen folder as
the ordinary search folder.
Selected setup may pass an optional known source-profile identity through the
same adapters to Core. Core filters reviewed original-folder hints before
canonicalization; this does not change the store-report shape or file admission.
In particular, the Steam Blake Stone anthology needs that context to choose
one game's child folder. Generic store discovery leaves its hint absent.
Linked or conflicting store locations cannot acquire a hint through this context.

## Install transaction

SQLite schema 28 adds a durable preparation-process quiescence fact. Core clears
it before an admitted external conversion or setup child may spawn and restores
it only after the platform can prove the owned process tree has stopped. Windows
starts the leader suspended, assigns it to a kill-on-close job, and resumes it
only after containment. Unix process groups still stop ordinary descendants but
cannot prove that a helper did not detach with `setsid` or `setpgid`, so a Unix
attempt that started an external tool retains unproven quiescence and is not
eligible for reviewed cleanup. Missing, legacy, or interruption-ambiguous state
likewise refuses cleanup rather than trusting a terminal activity row or a UI
warning.

1. Validate catalog, channel, platform, and required source reference.
2. Query the declared GitHub or GitLab game upstream, or a reviewed pinned direct manifest, and enforce its lifecycle policy.
3. Select a platform asset and require a SHA-256 digest or checksum sidecar.
4. Create a durable SQLite intent tied to the activity UUID, then download into a same-volume operation-specific staging directory.
5. Enforce the declared compressed size and global download ceiling while streaming, then verify SHA-256 before extraction.
6. Preflight the complete ZIP or TAR before writing. TAR/GZIP first walks raw headers so GNU long-name and PAX extension bodies receive independent per-record, cumulative-metadata, and header-count bounds before the TAR parser may buffer them; GNU long-link metadata is rejected before its body is drained. Semantic preflight then validates each represented entry's entry, cumulative-expanded, and compression-ratio bounds before advancing into that member body. Decoded malformed-stream work has a separate hard ceiling. The shared release/toolchain policy accepts regular files and directories only; rejects traversal, links, special files, duplicate/case-folded paths, Windows device names, alternate-data-stream separators, trailing-dot/space aliases, unsafe Unicode, and file/directory collisions; and bounds compressed bytes, expanded bytes, entry bytes/count, compression ratio, path length/depth, and required free space. On Unix, core reduces archive mode metadata to executable intent: directories and executable files become `0755`, data files become `0644`, and ownership plus setuid, setgid, and sticky bits are discarded. Windows extraction behavior is unchanged.
7. Resolve the executable only from catalog-qualified safe-relative hints. Exact paths bind one file; legacy basenames must have exactly one case-insensitive match and ambiguity fails before publication. Hash immutable files into a schema-5 manifest bound to port, install, display version, artifact, target platform, selected executable, executable intent, and critical-file identities; then record the `prepared` postcondition.
8. Atomically claim the vacant version path without replacement, record `payload_published`, commit activation or staging metadata, and record `metadata_committed`. A late destination remains untouched and blocks recovery until the conflict is explicitly resolved. On Windows, a just-exited process, indexer, or scanner can briefly retain a handle that denies renaming its parent directory; publication waits up to two seconds only for the corresponding access, sharing, or lock errors while rechecking that staging still exists and the destination remains vacant. Persistent errors retain private staging and report the exact operation paths and operating-system code for recovery.
9. Remove only the operation-private staging tree. Failed cleanup remains `cleanup_pending` for retry; completed journals are removed because the activity ledger owns terminal history.

Package-shape comparison (#5359). After extraction and the
retained-contract package checks, at the existing reviewed-layout comparison
point and before bundled runtimes, PS1 preparation or source materialization
add content, `package_shape` derives the candidate's package shape and compares
it with the generated reviewed table, the explicit `reviewed_package_layouts`
fingerprint or the active installation's recorded shape
([CATALOG](CATALOG.md#generated-reviewed-package-shapes)). The verdict is
`compatible`, `drifted` with bounded per-part changes, or `unknown` with a
reason (`no_baseline`, `incomplete_comparison`, `observation_failed`). Every
observation or baseline failure, including an unverifiable active manifest,
becomes `unknown`. Core withholds known drift against a reviewed baseline for
the managed portable templates while the candidate is in its private staging
directory. Drift against unreviewed local observations remains diagnostic. A bounded local
observation retains the candidate identity, derivation inputs and observed
shape. Later checks compare the exact candidate observation with the current
applicable baseline. Exact reviewed fallback applies only to first installs.
The provider verifies that the withheld latest package still matches the
observation, then selects the newest independently reviewed artifact for the
same channel and platform. It applies normal acquisition and uploader checks,
and keeps this selection out of the ordinary release cache. A confirmed
setup plan binds the selected package. If the first confirmed attempt detects
drift, the next review shows the fallback. A direct install can retry after
private cleanup under the same port lock. A successful install records its
verdict in the optional
`package_shape` field with the shape, the
derivation version and a provenance (`reviewed` for an exactly listed artifact,
`inherited` when every compared part equals a reviewed or inherited baseline's,
which says nothing about content outside those parts, else `unreviewed`). The
field is additive, does not change the manifest schema version and grants
nothing. Installs record components only and write derivation version 1 (the
component rules version), so earlier builds keep reading them; this build reads
versions 1 and 2. Core stores it as untyped JSON and parses it only when it is
read: a record with a derivation version outside that range, or with a part,
status or reason this build does not know, reads as no record and never makes the manifest, its
verification, launch checks or rollback fail. Manifest rewrites, such as an
archive-data admission, carry the stored value unchanged. An active
installation's recorded shape is eligible as a local fallback baseline when the
platform and retained shape-derivation inputs match. Installations recorded
before this field have no local shape. `portcove installation package-shape
PORT` reads the recorded verdicts without a port lock and distinguishes no
record, an unrecognized record and an unverifiable manifest;
`portcove catalog inspect-package-shape` derives the same shape from verified
archive bytes for the table generator.

Launch-critical verification uses complete immutable-file verification when the
authenticated manifest records a nested executable companion outside the selected
executable's directory, including historical manifests that did not mark that
helper critical. Both explicit verification and launch use the existing bounded,
no-follow inventory in this case. Recorded executable intent and platform-specific
companion names determine this requirement even when the helper is missing.
Retained mutable paths and file patterns preserve their original exclusions;
a newer mutable-path projection cannot excuse changed recorded immutable files
or unexpected executable companions anywhere in that strict inventory.

Install and adoption startup recovery acquire the recorded journal owner's port
lock and reread the journal under that lock. Before interpreting any publication
phase or cleaning a recorded private tree, a present install record must name that
same port. A verified manifest cannot authorize another port's metadata mutation
under the journal owner's lock. A present final destination must also agree with
the embedded install path before publication, registration, save transfer or
cleanup; missing final destinations retain the nullable compatibility contract.
Install and adoption journals must also have no private preparation plan before
any phase or cleanup handling; that plan belongs to preparation recovery. The
same boundary refuses relocation or source-import payloads, removal original
paths, and quarantine intent before publication or private cleanup. Contradictory
intent is retained for review rather than silently discarded by another family.
The independent process-quiescence fact remains valid for managed PS1 installation.
An inconsistent record remains diagnostic and retains its phase, published tree
and private data for review. These checks do not
change legitimate legacy phases or install-less failed-private-cleanup recovery.

The publication consumers deliberately retain one private recovery implementation:

| Family  | Normal owner and commit boundary                                                                                                                                                                                                                                     | Private failure and startup disposition                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Install | `Installer::install` records verified `Prepared` intent, claims the vacant version path, then `Library::register_install` commits active or staged pointers before cleanup.                                                                                          | Unpublished cancellation/failure uses checked private-install cleanup. Non-cancellation failure records install-less `CleanupPending` when cleanup fails and persistence succeeds; refused cancellation cleanup retains `Preparing` intent for review. Startup dispatches to `recover_published_install`. Legacy nullable final destinations and nullable process-quiescence facts remain compatible; explicit unproven managed-worker quiescence refuses deletion.             |
| Adopt   | `PortcoveService::adopt` authorizes and copies under the port lock, verifies the private copy, publishes without replacement, commits activation, then transfers copied saved data and cleans private work.                                                          | Before publication, cleanup must succeed before retiring intent. If deletion fails, the `Preparing` journal and remaining private work are retained; the returned failure records the original error, cleanup error, operation ID and recovery-required state. Diagnostic-persistence or journal-retirement failures are reported separately; an ambiguous retirement does not recreate intent. Startup refuses this unvalidated attempt rather than publishing or deleting it. |
| Prepare | `preparation_execution` binds the reviewed original and plan, validates outputs, then calls its family recovery entry point before the common publication helper. `Library::register_prepared_install` commits replacement of that original; activation is required. | Unvalidated interrupted work is failed and retained. Reviewed cleanup takes activity and port locks and binds proven process quiescence and inventory to the accepted quarantine. Startup's Prepare dispatcher enforces these stronger checks and the exact reviewed destination before shared publication.                                                                                                                                                                     |

These are implemented consumers and deliberately retained compatibility boundaries,
not a second lifecycle interpreter. Core owns the shared publication helper; it is
retained after each family's admission checks so released journal phase encodings,
manifest verification and filesystem/SQLite commit ordering continue to agree.
When diagnostic and activity reporting succeed, adoption records the combined
cleanup failure before restart; startup may replace the journal's current
diagnostic while retaining the original failed activity report. Once adoption
enters `Prepared` or a later publication phase, retained failures report
`RecoveryRequired` and the operation identity to Core,
CLI and Desktop consumers because publication, metadata registration, saved-data
transfer or private cleanup still needs recovery. This includes failures after
install-pointer registration; a failed result does not mean that activation was
rolled back. The returned operation identity does not prove that the best-effort
journal update succeeded. Activity persistence can also fail independently; when
it succeeds, it retains the same failure report through recovery and later opens.
The adoption cleanup fixtures exercise failed deletion, ordinary
successful cleanup and retained startup state with owned inert files; they do not
prove native process, gameplay or physical-device behavior.

### Publication family consumers and retained contracts

The current-to-target boundary is family admission before one Core-owned
publication implementation, not a new universal state machine. Normal Install
reaches `Installer::install` through the service's release application path; CLI
`installation.run` also binds the reviewed plan through `apply_game_install`,
while Desktop `install_port` calls the service's installation facade. Normal
Prepare uses the CLI preparation commands and Desktop `preparation.rs` to call
`plan_preparation`, `authorize_preparation` and `prepare`. Normal Adopt uses CLI
adoption and Desktop `adoption.rs` to preview, authorize and call `adopt`.
These consumers retain their existing request, confirmation and event contracts;
none directly interprets a journal or acquires publication authority from UI state.

On open, `PortcoveService::recover_lifecycle_operations` inventories journals,
locks the recorded port and rereads the same operation identity before dispatch.
Install/Adopt enter `recover_published_install`; Prepare first enters
`preparation::recover`. Diagnostic `repair_plan` and `doctor` read the same durable
intent without authorizing its publication. The following dispositions apply to
this publication family, rather than every lifecycle or exported API:

| Boundary                                  | Disposition and evidence                                                                                                                                                                                                                                                                                                                                                                                                                                   | Retained owner and replacement condition                                                                                                                                                                                                                                                        |
| ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Publication owner and destination         | Implemented: #1394 and [#1497](https://github.com/boburning/portcove/pull/1497) refuse a foreign install owner or contradictory present destination before mutation. Tests cover both writers across publication phases, retained bytes/pointers and corrected idempotent recovery.                                                                                                                                                                        | Core recovery retains nullable legacy destinations. A replacement must migrate normal writers, startup recovery and repair reporting while preserving omitted-destination reads; absence alone is not new destination authority.                                                                |
| Family payload and activation             | Implemented: [#1502](https://github.com/boburning/portcove/pull/1502) and [#1510](https://github.com/boburning/portcove/pull/1510) reject foreign preparation/relocation/import/removal intent in Install/Adopt, including install-less cleanup; [#1504](https://github.com/boburning/portcove/pull/1504) rejects nonactivating Prepare publication. Owned startup fixtures preserve state on refusal and recover after correcting only the contradiction. | Family admission stays in Core. The common helper remains after Prepare's reviewed-plan, original-install and destination checks; its Prepare metadata commit uses `register_prepared_install`, not Install's stage/activate choice.                                                            |
| Private failure and cleanup               | Implemented: [#1512](https://github.com/boburning/portcove/pull/1512) retains failed Adopt cleanup intent and diagnostic activity through restart; successful cleanup retires it. Install cancellation and Prepare reviewed cleanup keep the distinct dispositions above.                                                                                                                                                                                  | Preparing is unvalidated work, not permission to publish. Install-less CleanupPending is a cleanup intent, not an installation. Process-quiescence uncertainty still blocks applicable deletion; terminal activity or held locks alone cannot prove that native children stopped.               |
| Released representation and public facade | Compatibility retained: journal kind/phase/optional payload fields encode released records; public installation/preparation/adoption inputs and results serve CLI, Tauri and generated transport. Private checks replace demonstrated unsafe interpretations without changing those envelopes.                                                                                                                                                             | #925 owns any justified internal replacement and its normal/recovery migration. A public narrowing additionally needs the actual external-consumer inventory and compatibility decision; lack of direct CLI/Tauri use is insufficient. No serialization or crate split is selected by this map. |

The filesystem publication rename precedes SQLite install-pointer registration;
the subsequent journal phase and private cleanup do not combine these into a
single filesystem/database transaction. Recovery verifies retained payloads and
family authority before publication or registration, and keeps ambiguous state
for review. Normal admission/publication and startup recovery retain the per-port lock
and recorded operation identity. Adopt's failed Preparing cleanup runs after
its admission/publication guard is released and is confined to that operation's
private tree and journal; this map adds no lock coverage. Prepare reviewed cleanup
additionally owns its activity lock and accepted quarantine. The cited components retain their original selected/CI and, where
applicable, native evidence scopes; this map adds no combined-tree execution or
power-loss guarantee.

### Other lifecycle persistence dispositions

The selected source-import, backup, removal, relocation and activation families
already have checked private interpreters. Their disposition is **implemented,
with released envelopes compatibility retained**. The normal writer and startup
dispatcher use the same family interpretation; generic optional journal fields
remain storage compatibility, not permission to mutate another family's payload.

| Family and checked owner                                                                                                                                                                | Normal durable order and locks                                                                                                                                                                                                                                                                                                                                           | Recovery, failure and retained compatibility                                                                                                                                                                                                                                                                                                                                                                                                   |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Source import — `source_import::SourceImportOperation`, [#1298](https://github.com/boburning/portcove/pull/1298) / [#1300](https://github.com/boburning/portcove/pull/1300)             | Normal import holds source-dependent locks; copy/validation precedes publication, destination revalidation precedes source registration, and Move-only original cleanup follows registration. Publication ownership receipts bind the staged destination.                                                                                                                | Startup takes source-dependent locks and enters the same `continue_import` interpreter. Copy cannot enter original removal; incompatible payloads and an operation-unbound quarantine are refused. A changed original may be retained with an explicit copied-original-retained outcome. Existing released phases are decoded without manufacturing consent.                                                                                   |
| Backup restore/delete — checked operations in `service/backups.rs`, [#1342](https://github.com/boburning/portcove/pull/1342) / [#1344](https://github.com/boburning/portcove/pull/1344) | Reviewed mutation holds the port lock. Restore verifies staged backup data, creates the applicable safety backup, journals the replacement, swaps live/staged data, synchronizes restored data, then retires private work. Delete journals the authorized original/quarantine, renames without replacement, deletes the quarantined payload, then commits/cleans intent. | `recovery.rs` uses the same checked identities, paths, family payload and legal phases. Foreign/ambiguous paths and unconfirmed deletion are retained/refused; partial accepted deletion can finish. Restore's initial diagnostic intent can be written before lock acquisition: this is not a claim that every journal write is under the mutation lock. Filesystem rename and later metadata/journal updates are separate commit boundaries. |
| Managed removal — `service/removal::RemovalOperation`, [#1377](https://github.com/boburning/portcove/pull/1377)                                                                         | Under the port lock, consume the current removal review, collect applicable saved data, journal exact owned paths, quarantine managed versions, remove registered metadata, then clean quarantine. Failed cleanup can return the completed removal result while retaining cleanup-pending intent.                                                                        | Startup uses the checked envelope and owned quarantine paths; skipped transitions, changed intent and incompatible payloads are refused. An unstarted legacy intent is not promoted into authorized deletion. Non-owning external-registration removal remains a separate metadata-only operation.                                                                                                                                             |
| Game output relocation — `output_relocation::RelocationOperation`, [#1390](https://github.com/boburning/portcove/pull/1390)                                                             | Under the port lock, bind the reviewed plan, verify copied trees and publish vacant destinations before a checked SQLite transaction changes install paths/output settings. Only after verifying the new authority may old owned copies be cleaned.                                                                                                                      | Startup reuses the same checked plan, phase and old/new authority classification. Contradictory paths/payloads, foreign port ownership and changed identities do not grant copy/delete authority. Post-commit cleanup failures retain the new authority and recovery work; they do not imply a rolled-back relocation. Released phases remain compatible.                                                                                      |
| Staged activation — `recovery::ActivationOperation`, [#1393](https://github.com/boburning/portcove/pull/1393)                                                                           | The service verifies the retained install and collects/restores applicable user data under activation's port lock; a checked commit intent is prepared before `Library::activate_staged` changes pointers and the committed phase is persisted.                                                                                                                          | Startup rejects foreign install/family intent and changed identities. A failed committed-phase write retains the checked operation for reconciliation rather than implying that the SQLite pointer change was undone. The legacy committed cleanup-only interpretation remains supported.                                                                                                                                                      |

Startup first inventories candidate journal IDs, acquires the recorded owner's
port or source-dependent locks, then rereads kind, owner and creation identity
before dispatch. Live-worker lock conflicts postpone recovery. Ordinary service
reads do not implicitly advance journals. Family diagnostics and terminal
activity remain distinct from mutation success; best-effort diagnostic persistence
is not a filesystem/SQLite transaction or proof of process quiescence.

The executable controls are the existing source-import legal-phase/quarantine
fixtures; backup foreign-path, incompatible-family and partial-cleanup fixtures;
removal legal-phase/changed-intent fixtures; relocation authority/checked-transition
fixtures; and activation foreign-family/checked-commit/failed-phase-write fixtures.
These retain their actual component and platform evidence. No replacement
interpreter is selected here: the checked family interpretations already replaced
the demonstrated unsafe generic interpretations in both normal and recovery
consumers. A future replacement must preserve valid legacy phases and migrate
these consumers and controls together.

The [setup configuration map](#setup-configuration-dispositions) and
[public consumer map](#public-domain-and-transport-consumers) complete this document's
selected ownership dispositions without a new lifecycle authority. #925 owns a
demonstrated further invalid state, ambiguous owner or material cross-boundary
edit burden; its full acceptance is not established by analysis alone. #1168 owns
offered-route UI semantics, #1282 actual host interruption and #52 application
updater behavior. Independent packaged CLI proof remains with #1499. Existing
source/native/platform limitations remain at those owners, and no combined-tree
execution, arbitrary crash or power-loss guarantee follows from this map.

Adoption uses the same publication state machine and never copies into a final version path directly. Its first step recursively hashes every regular file into a deterministic copy plan, preserves empty directories, and reports symlinks or special entries that will be skipped. The reviewed plan fingerprint is authorized for five minutes and one use; core recomputes it under the port lock and verifies the private copied tree before activation. Persistent data is taken from that verified private copy, never from a source path that can change after copying. Removal runs the publication state machine in reverse: every registered managed version is renamed under `recovery/<operation-id>/` before SQLite metadata is deleted, then quarantine cleanup is retried. Port removal, backup restore, backup deletion, adoption, source-reference removal and retained-preparation cleanup all consume action-, target-, and state-bound core authorizations. Desktop issuance occurs only after a native backend-owned confirmation dialog; renderer state cannot authorize a destructive command. Backup, installed-game removal and retained-preparation cleanup also provide detailed custom reviews before this final confirmation. The Desktop cleanup review distinguishes deletion of unfinished setup's working files from clearing an empty setup record, while showing the recorded path and preserved locations in either case. Core still revalidates the selected action and reviewed state under its operation lock. Startup advances only recorded states whose payload, manifest and path layout are unambiguous. A preparation interrupted before validation remains failed and cannot be resumed. Its exact operation-private tree may be discarded only after an inventory-bound review while the port and original activity are idle. Core records the accepted cleanup before deletion; startup may retry that deletion but cannot reinterpret the original preparation as successful. The action never owns the recorded original installation, source, saved data, backups or logs, and it never deletes an untracked final directory. The read-only doctor repair plan distinguishes retained private preparation from other incomplete journals, cleanup-pending trees, registered paths that are missing and orphaned final directories with proposed review actions.

Staged activation and rollback collect user data from the version being deactivated only when its per-version launch marker proves it has actually run, then change active/previous pointers transactionally. The same guard applies before install, update, removal, and retained-version reuse, so a verified but never-launched release cannot propagate absent files as user-requested deletions. Adoption copies files into a new managed version and leaves the source directory untouched.

Backup restore review binds the library save folder, registered installations and
their roles, and the materialized setup and revision. Core incorporates that
binding into the authorization fingerprint along with the reviewed backup and
saved data. Desktop compares the binding across an explicit history refresh
before offering fresh consent for the same snapshot.

Backup restore publishes its verified canonical snapshot, then synchronizes the declared persistent paths in every registered version before completing the journal. This also removes files absent from the restored snapshot and clears stale launch markers. Active, previous, staged, and retained versions therefore cannot overwrite a restore at the next launch, rollback, activation, or save collection. This costs a bounded pass over each existing managed version; missing versions remain repair items, and unsafe paths fail without following links. Interrupted synchronization is idempotently retried from the published canonical data. Launch and save collection reject an unfinished prepared or published restore, including when the same service instance remains alive after failure. The automatic safety backup preserves the pre-restore canonical data.

Restore consumes its one-use, action/target-bound authorization under the port lock before expensive save collection and fingerprint recomputation. Expiry is an admission deadline; an admitted operation can finish hashing a large tree. The current backup/data fingerprint must still match the reviewed state before any restore publication. Expired or mismatched tokens never begin that work, and changed state consumes the grant and requires a new review.

When an update resolves to an artifact already present in the managed library, Portcove compares the verified digest, asset name, and size rather than the display tag. A republished stable, beta, rolling, or direct-manifest tag therefore remains visibly the same version while becoming a distinct update and content-addressed install. Before active/staged/retained reuse, activation, rollback, recovery, or launch, Portcove validates the manifest identity and rehashes the selected executable plus immutable libraries and bootstrap configuration beside it. The same targeted check enumerates the executable directory and rejects new unmanifested libraries, launchers, scripts, reviewed loader-read configuration names, or symlinks before a child can be created. Catalog-declared mutable paths and exact generated metadata remain explicit exclusions; explicit full verification checks every other immutable file and rejects unexpected immutable additions. Managed operations and launch of full-integrity portable runtimes hold only on hazards and report other additions as [unknown player-side files](#unknown-player-side-files); new loader-read configuration beside the executable stays launch-sensitive.

The desktop process shares one release provider across Tauri commands. Successful release and asset selections are cached in memory for five minutes, but every reuse first revalidates current GitHub or GitLab repository metadata; an observed archive rejects the cached selection, and a temporary network failure remains a network failure. Those selector caches retain at most 1,024 entries; a Core test keeps every platform's embedded provider selector slots within half of that bound. Provider JSON is streamed under a 4 MiB per-response limit and parsed before it may replace the library-scoped SQLite conditional cache, which opportunistically retains at most 512 response bodies, 64 MiB, and seven days. `ETag` and `Last-Modified` requests therefore reuse only the last semantically valid body on `304 Not Modified`. Metadata and authentication calls have ten-second connection, fifteen-second read-idle, and sixty-second overall bounds. Provider metadata redirects are rejected; unauthenticated checksum downloads may follow at most five redirects and are streamed under a 1 MiB limit. Checksum and artifact downloads have connection and read-idle protection but no whole-transfer deadline, so a progressing large transfer on a slow link remains possible and cancellable. A shared progress floor (`transfer_progress`: at least 16 KiB in every 60-second window, about 273 bytes per second) cuts a connection that trickles bytes often enough to defeat the read-idle bound but too slowly to finish; together the two bound a worker's hold time by the file's size, never by a fixed duration. A floor cut ends the transfer like a read-idle stall and keeps eligible received bytes for a later run. Mod-provider downloads (`provider_http`) use the same floor in place of their former size-derived wall-clock allowance; they keep their declared-size and hard-cap checks and, because no digest is known before the download, restart rather than resume. After a 429, a server error or GitHub's throttling 403, `provider_http` pauses that provider's requests in memory for its stated `Retry-After` (read by the one shared parser, in any HTTP form) or 60 seconds, at most 15 minutes. Refusals during the pause record the status that started it, so a server error is never reported as a rate limit, and the failure keeps the provider's full stated wait for the durable unattended retry schedule (at most one day). A provider listing cut off mid-body is a temporary interruption; a complete body that is not the expected document stays lasting. Within one artifact transfer, Core retries after a dropped response body (a reset or early close, or a partial body that ends cleanly short of its known length), never after a read-idle stall, an error status or a first request that fails before any body. At most five retries run with cancellable back-off from half a second to eight seconds; a reconnect that fails with a transport error other than a timeout consumes one of them. When retries run out, the error is the original body interruption with the retry count and last retry error as details, so that exhaustion path classifies for preserved-location failover exactly as it did before retries existed. A reconnect that instead fails fatally (a read-idle stall, or a status such as 404 or 410) returns that error with its own classification, so an unavailable answer on a reconnect can now trigger preserved-location failover. A status that means the server refused the range itself (400, 403, 405, 412 or 501 in answer to a `Range` request) instead discards the received bytes and retries from the start without a range. A retry continues with `Range` only when bytes were received, the first response carried a strong `ETag` (sent as `If-Range`) and the caller supplied an expected SHA-256; a non-empty expected digest is the caller's promise to verify the complete file against it (the catalog download uses the record digest or the known catalog artifact digest). Core appends only a `206` that echoes the same `ETag` and whose `Content-Range` and `Content-Length` continue from the received offset to the end of the same complete length and declared size. A `200` answer, a `416`, a missing or changed validator, an unusable range or a missing expected digest discards the received bytes, truncates the file, reports zero progress and downloads from the start, so different representations are never spliced. The caller's full-file size and SHA-256 verification remains the acceptance for every resumed file. Partial bytes otherwise live only in the operation's private download location (install lifecycle staging, the catalog `.portcove-download-*` temporary directory or the PSX toolchain operation root) and are discarded with it. A release asset downloaded for installation or update may also continue in a later run (#6222). PSX preparation uses the same bounded transfer mechanism for its exact pinned toolchain archive in downloads/psx-toolchain-partial-v1. A library-scoped acquisition lock excludes concurrent toolchain preparation through transfer and publication, and ordinary release downloads do not sweep its partial store. The staging root can be recreated on retry. The complete archive still passes pinned size and SHA-256 verification before extraction and the existing shared cache publication checks. An eligible transfer with an expected SHA-256 writes straight into its entry under `downloads/partial-v1` while holding an exclusive lock on it, and records the asset URL, declared size, expected digest, strong `ETag` and complete length as soon as the first whole response arrives, so bytes received before a failure, a cancellation, a crash or Portcove closing remain. A later transfer of the same exact asset that can take the lock continues from them under the same `Range`/`If-Range` rules, so any mismatch starts over; a refused range request also starts over without one. A verification failure, a weak or missing validator or a drain failure discards the entry; an entry another transfer holds is not used. Release and bundled-runtime archives can also resume into a verified install staging directory outside the library. The external output root retains its independent ownership, volume and capacity checks. On success the store moves the bytes to private staging, or copies them through the locked file across volumes, and removes the entry. Each use of the store removes expired (seven days), leftover and unpaired files and keeps at most four entries and 16 GiB, reserving the full declared size of each active transfer. The byte budget bounds what idle entries keep: a single asset larger than it may still keep its own bytes once idle entries have made room and no other transfer is active, so a large game is not refused durable resume for its size. A later download of another asset can still evict that idle entry when the budget requires, as with any idle entry. When the store bounds or the volume's available space cannot accommodate another transfer after idle entries are evicted, it downloads in private staging without durable resume. An entry is otherwise only removed by its next use, by a later download or by deleting the library's `downloads` folder. The store never publishes, registers or activates anything, and the caller still verifies the complete file. Catalog and definition downloads keep in-transfer resume only. Durable job and queue state beyond that remains #248. GitHub managed-game release discovery reads 100-item pages newest first only until the channel choice is decided (Stable and Rolling by their first match; Preview once the pages read hold both its latest prerelease and latest stable release, or one whose tag has no comparable version, since it takes the newer by version; curated identity checks, reviewed fallbacks and uploader continuity read further, up to the complete history), within the sixty-second request budget; running out reports an incomplete history, never an absent release. GitLab discovery is described under provider enumeration below. Equally scored runnable assets or package links fail as ambiguous, and an aggregate checksum file must name the exact selected asset; only its exact `.sha256` sidecar may contain a bare digest. Core bulk update checking admits at most four provider resolutions at once, starts with the least recently checked games, returns results in the caller's order, records each activity it starts independently, defers the unstarted games of an allowance that reported a rate limit, and never retries a rate-limited item implicitly (see the update-check request cost below); CLI and Tauri only translate those outcomes. React generation-gates overlapping refreshes and tracks pending commands independently, so reverse completion cannot replace newer data or clear an unrelated busy state. Gamepad navigation is scoped to the top modal and a single Back stack closes command palette, adoption, then port detail in visual order. A top-level render boundary reports the component failure to Tauri and presents a reload surface without claiming domain failure. Tauri creates the window before opening the library: a startup worker opens and migrates it, recovers pending work, builds the release providers and observes running launches, and only then publishes the library; automatic update checks start after publication. A panic on the worker publishes a failure instead of leaving the placeholder. Until publication, `get_bootstrap_status` waits, so React keeps its loading surface; domain commands return a `library_initializing` state refusal and library switches or transfers are refused. A selection that replaced the placeholder is never overwritten by the worker. If library opening, migration recovery, or release-provider construction fails, Tauri keeps a typed failed bootstrap state: every domain command returns that error and React shows a retry/recovery surface without exposing library actions.

Provider enumeration reads every list to the provider's end; no page count, package count or whole-operation deadline stands in for "no more results". Each request keeps its own connection, idle-read and request bounds, so a list of any length finishes while responses keep arriving. GitLab release choice walks newest-first 100-item pages only until the channel is decided and looks up a rolling tag with the exact release endpoint first (falling back to history for a tag differing in case). The walk saves its next page after every page in the library's conditional-request cache table, keyed by project, channel and rolling tag and valid only for an unchanged first page (body digest) and `X-Total`. A walk stopped by a temporary failure (throttling, a server error, a transport or body interruption) reports a typed incomplete inventory (`KnownFailureCause::InventoryIncomplete`, presented as `inventory_incomplete`: classified temporary, so unattended setup never spends a lasting attempt on it, and never an absent release) and the next check continues from the saved page; a lasting refusal, such as a 403 without a stated wait, stays lasting. A changed first page between checks, or a changed `X-Total` during a walk, restarts the walk so additions or deletions cannot shift a release past it; page 1 is not re-read mid-walk, so without `X-Total` a change during one walk is caught only by the next check's first-page comparison. Every GitLab list also stops as incomplete when it does not advance: a full page after the first that lists no new identity (what a host or proxy ignoring `page` returns) or a page beyond what the latest `X-Total` allows. This never limits an honest list of any length. Saved progress rows (`portcove-continuation:` keys) are not responses: the 64 MiB response budget never evicts them, so a long walk does not depend on cache capacity; only age pruning (seven days without a check) or the 1,024 newest-rows bound removes one, which costs a restart, never a wrong answer. Whether GitLab sends validators and `X-Total` on every list page is UNKNOWN: Core uses them when present, and GitLab documents that `X-Total` is omitted above 10,000 rows, where deletion during a walk is detected only through the first page. GitLab packages are read through the registry's `package_version` filter for the release's tag (with and without a leading `v`), every matching package is checked with four package-file lists in flight, and package-file and release-link lists are read to their end. Those package, package-file and release-link lists keep no continuation: a request failure there is an ordinary temporary network error (or lasting, by its status) and a retry reads that one release's lists again; only the not-advancing guard raises the typed incomplete cause for them. Thunderstore communities are read from the chunked listing index under the shared progress floor (no whole-read deadline); chunks whose location names their SHA-256 are verified against it and kept in `downloads/provider-listing-v1/thunderstore` (least recently used out beyond 512 MiB), so an interrupted read continues with the chunks it has, and the parsed community is kept in memory for its current chunk list and shared, not copied, by each read (at most four communities and 512 MiB of their listing JSON, oldest out, the most recent always kept), so browsing and update checks parse it once. Quaddicted pages request one row beyond the page and report more results only when that row exists.

Update-check request cost and the running GitHub budget. GitHub's documentation ("Rate
limits for the REST API",
<https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api>, and
"Best practices for using the REST API",
<https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api>)
exempts a `304 Not Modified` answer to a conditional request from the primary rate limit
only when the request was correctly authorized. An anonymous conditional request still
counts against the anonymous per-address allowance (60 an hour, shared with anything else
on that address), and anonymous and signed-in requests draw from different allowances.
`github_request_budget` in Core owns that accounting for the forecast, the running client
budget and bulk checks:

- **Forecast.** `forecast_update_checks` estimates from local state only, under the current
  sign-in. Anonymous ordinary reads count whether or not a validator is cached; a signed-in
  read with a cached validator is expected to cost nothing, so a resource that changed
  upstream costs one more counted request each. Release pages beyond the first count when
  an earlier check persisted them. `sign_in_relief_requests` is the part signing in would
  move to the larger allowance: the anonymous ordinary reads, and none once signed in.
  The ordinary reads of games sharing one repository are counted once (at the costliest of
  them), because a bulk check shares them; saved or explicit package choices read
  game-specific tag and asset pages and are counted per game. It is an estimate, not a
  reservation. The provider desktop and CLI use (`CompositeReleaseProvider`) forwards these
  forecasts to its GitHub provider; before November 2026 it reported nothing for ordinary
  and saved-choice GitHub games.
- **Shared observations.** Within one bulk check, ordinary GitHub metadata for a repository
  that several of its games name is read once per credential and reused in memory for the
  rest of that check only. The shared bodies are bounded at 64 MiB in total; past the bound
  a game reads for itself as it would without sharing.
- **Running budget.** Each provider (shared by clones, so one per desktop process) keeps,
  per credential (anonymous, or an in-memory fingerprint of the token), what GitHub last
  reported in `x-ratelimit-limit`, `-remaining`, `-used`, `-reset` and `-resource` (only
  `core` applies), plus any `retry-after` wait. A throttling answer (429, or 403 with an
  exhausted allowance or `retry-after`) blocks that credential until `retry-after`, the
  reported reset, or a default minute. `retry-after` is read by the one shared parser
  (`temporary_failure::parse_retry_after`, delay-seconds or any HTTP-date, under its one
  ceiling) against the answer's `Date`; the process holds requests back in memory for at
  most one primary window (an hour) and then lets GitHub answer again, while the failure
  keeps the stated time for presentation and the durable retry schedule. A local refusal
  (`ProviderAllowanceExhausted`) classifies as a temporary rate limit and never spends an
  unattended setup attempt. While blocked, or once the allowance
  is known to be spent, Core refuses further requests of that credential locally with a
  `provider_rate_limited` failure and sends nothing. Each sent anonymous or unconditional
  request reserves one request; GitHub's answer then describes the allowance, and a
  request that never got an answer (a transport failure, deadline or cancellation) returns
  its reservation. Answers from an older window cannot raise what is left. The budget is memory only; after a
  restart GitHub's next answer re-establishes it.
- **Managed scoped acquisition** keeps its trust contract: unconditional, unauthenticated,
  never reading or writing the conditional cache, and never sharing observations. It draws
  from (and is gated by) the anonymous allowance, whatever the player's sign-in, so
  signing in never relieves it.

Request counts per check, from
`release::tests::simulated_api_counts_library_checks_by_credential_and_shared_upstreams`,
which drives the real provider, its persisted ETag cache and the bulk check's shared
observations against a simulated API (November 2026). The simulated API answers `304` when
the validator matches and applies the documented rule above to its own log; the rows are
Portcove's request behavior and the counts that rule implies, not a measurement of
GitHub's own quota accounting. Each ordinary game reads its repository document and one
`releases` page. "Before" checks every game independently, as bulk checks did until
November 2026; "after" is one bulk check that shares observations. The test pins the
formulas on a 20-game library. The 100-, 1,000- and 5,000-game rows are derived from the
pinned 20-game formulas, not pinned by a test; a one-off run of the same harness at 100 and
1,000 games agreed with them.

| Library                                           | Credential | Cold: requests / counted | Warm: requests / counted |
| ------------------------------------------------- | ---------- | ------------------------ | ------------------------ |
| 100 games, 100 repositories, before (derived)     | anonymous  | 200 / 200                | 200 / 200                |
| 100 games, 100 repositories, after (derived)      | anonymous  | 200 / 200                | 200 / 200                |
| 100 games, 100 repositories, either (derived)     | signed in  | 200 / 200                | 200 / 0                  |
| 100 games, 4 per repository, before (derived)     | anonymous  | 200 / 200                | 200 / 200                |
| 100 games, 4 per repository, after (derived)      | anonymous  | 50 / 50                  | 50 / 50                  |
| 100 games, 4 per repository, before (derived)     | signed in  | 200 / 50                 | 200 / 0                  |
| 100 games, 4 per repository, after (derived)      | signed in  | 50 / 50                  | 50 / 0                   |
| 1,000 games, 1,000 repositories, either (derived) | anonymous  | 2,000 / 2,000            | 2,000 / 2,000            |
| 1,000 games, 1,000 repositories, either (derived) | signed in  | 2,000 / 2,000            | 2,000 / 0                |
| 1,000 games, 4 per repository, before (derived)   | anonymous  | 2,000 / 2,000            | 2,000 / 2,000            |
| 1,000 games, 4 per repository, after (derived)    | anonymous  | 500 / 500                | 500 / 500                |
| 1,000 games, 4 per repository, before (derived)   | signed in  | 2,000 / 500              | 2,000 / 0                |
| 1,000 games, 4 per repository, after (derived)    | signed in  | 500 / 500                | 500 / 0                  |
| 5,000 games, 4 per repository, after (derived)    | anonymous  | 2,500 / 2,500            | 2,500 / 2,500            |
| 5,000 games, 4 per repository, after (derived)    | signed in  | 2,500 / 2,500            | 2,500 / 0                |

One repository changing between warm checks adds two counted requests when signed in.
UNKNOWN: whether exempt authenticated `304` answers count toward GitHub's secondary
(per-minute or concurrency) limits. The cited pages document only the primary-limit
exemption; GitHub documentation that states it, or an observed throttling answer during a
large signed-in warm check, would settle it. Core already honors any secondary-limit
`retry-after` it receives. Preparing the allowance key for each game before a bulk check
measured about 0.9 ms per game in a debug build (4.4 seconds for 5,000 games), and reading
the durable order took under 2 milliseconds. The
forecast before November 2026 reported an anonymous warm check as 0 counted requests; it
now reports what the table shows. A 100-game anonymous library therefore needs four hourly
windows (200 counted requests at 60 an hour) for one complete check, warm or cold. Signed
in, a cold check fits the much larger signed-in allowance and a warm one is free unless
resources changed.

Bulk checks retain and resume work fairly. `check_updates` starts with the game whose
latest durable check or attempt is oldest, never-attempted games first, and returns
results in the caller's order. A check counts from its successful snapshot
(`update_snapshots.checked_at`) or from the latest check activity in the retained activity
history that reached a verdict (it succeeded, or failed for any reason but a provider rate
limit), so games that always fail cannot take every window. Rate-limited and deferred
checks, cancellations and interrupted checks reached no verdict and keep their place. Once a check fails with a rate limit, games not yet started whose
own checks draw from the allowance that failed (the provider, and for GitHub the anonymous
or signed-in credential the failure records) are not sent: each returns a
`provider_rate_limited` failure with `update_check_deferred`, keeps its earlier snapshot
and stays unknown, never "checked" or "up to date". A listing a rate limit cut short (for example a GitLab
release walk whose page 2 answered 429) is an incomplete inventory that still records the
rate limit and its provider, so the bulk check defers the remaining games of that allowance
in the same way and is presented as that rate limit (`provider_rate_limited`), with the
stopping failure's own facts (spent allowance or throttle, reported or estimated reset,
whose allowance); an incomplete listing is never a verdict for the fair order. The activity
feed does not list a `check_update` stopped by a provider rate limit as needing attention
(it is not checked and resumes after the reset; the desktop and the CLI label it "Not
checked: request limit"). An incomplete listing that no rate limit caused, such as the
guard against a list that never ends, still needs attention and reads "Check incomplete"
in the game's row and in the activity history. Every rate-limited item, deferred or
answered with a limit, carries a typed `UpdateCheckDeferral` (`resets_at`, and whether the
provider reported it) through Tauri's `UpdateCheckOutcome` and the CLI's `deferred` field;
the desktop counts such games as not checked rather than failed and does not fail the batch
for them. Each deferred game shows a muted "Not checked: request limit" note with its
**Resets** time, the provider's refusal only inside the technical details, and the
activity history shows a rate-limited check as not checked rather than failed; the CLI's
human summary also states the latest Resets time. Attempts come from the retained activity
history, which keeps the 1,000 most recent finished activities; a pruned attempt falls back
to the snapshot time or to never attempted. Open constraint: a game whose checks never
succeed therefore regains front priority about once per 1,000 activities. The durable fix
is a per-port last-verdict time with a schema migration and an upgrade test, which this
change does not add. The next bulk check after the reset starts with the deferred games, so a large library completes across allowance windows instead of
re-checking its first games, and the order survives restart because it is read from the
library database. Launching an installed game never reads update-check state or waits for
a check.

Scheduled installed-game checks reuse that path. Core owns a host-wide choice,
`automatic_installed_update_checks` in host preferences, which is on unless the player turns
it off. `check_installed_updates_automatically` refuses without I/O while it is off, skips
(`already_running`) while another installed-game check runs in the process, and otherwise
checks only the managed installations that are due: never checked, a last successful
check older than four hours, or a failed check older than one hour (a `reconnected`
trigger retries failed checks at once). Installations Core would refuse to check (a
pending setup, or an external folder beside the managed one) are left to the player's own
check. An installed-game check that a provider throttled keeps the game waiting until the
stated reset, or 15 minutes when none was stated; a check that reached no verdict for
another reason (a listing cut short without a throttle, or an interrupted check) waits
one hour. Both waits last while Portcove runs; the durable order is unchanged, so the
game goes first afterwards. Only while it holds the check guard and a due game reads
GitHub, Core asks the adapter for the GitHub allowance (`/rate_limit` costs no allowance)
and admits the longest oldest-first prefix of due games whose local forecast fits half of
the remaining allowance, so a scheduled check cannot spend the
allowance the player's own checks and installs need. The result carries the per-game
results it recorded and the next due time. The player's "Check installed ports for
updates" uses the same Core path (`check_installed_updates`): it waits for a scheduled
check that is running, then checks every managed installation. Externally registered and
user-prepared runtimes are never checked; an observation does not give them a Portcove
replacement owner. A scheduled check never downloads, stages or activates anything: the
existing `automatic` update policy keeps its meaning ("Install when I run updates") and
is applied only by an explicit player update run.

A fresh signed observation can bring a game's turn forward (see
[shared observations](UPSTREAM-OBSERVATIONS.md#shared-observations-in-preliminary-package-browsing)):
when the managed selection rules applied to it pick a package whose provider digest
differs from the installed SHA-256, and the observation is newer than the game's
last check, the game is due at once. GitLab installations use GitLab's own selection,
and a direct-manifest installation is due when its signed definition declares a package
digest it lacks and its last check has not seen. An observed change skips only the
success interval; failed-check spacing and throttles still apply, and the live check
alone decides and records the result. Externally owned runtimes are never checked;
their status may carry an informational `external_upstream_release`.

Desktop schedules these checks from the update-center hook. The first request waits about
20 seconds (plus up to 30 seconds of jitter) after the workspace loads; later requests
follow Core's next due time, at least two minutes and at most an hour apart, with the same
jitter. An `online` event or a heartbeat gap that shows the computer slept asks again
after a short settle with the `reconnected` trigger. A scheduled official catalog refresh that
delivered new catalog data asks again soon. While another library task runs the
request waits a minute. Failures stay quiet and back off exponentially to an hour; the
Updates view explains them. Only successful scheduled results replace rows the player is
looking at, and only for the installation selection the check started with; a failed,
throttled or incomplete scheduled check never clears a known update or turns a game "up
to date". Other windows share the process-wide Core guard and durable freshness, so they
find nothing due and contact no provider. Nothing about these checks leaves the device
except the provider requests themselves.

What the table does not cover:

- **Managed-definition ports.** A port resolved under an admitted publisher-policy scope
  deliberately sends no credential and no conditional header and does not read or write the
  ETag cache, so every check of it counts in full against the anonymous allowance (two
  requests per game, curated ports add a tag-commit lookup), signed in or not.
- **Long release histories.** The `releases` list is fetched 100 entries at a time and
  only as far as the choice needs, so most checks read one page; a check that needs older
  history (a channel the first page does not settle, such as Preview with only one kind, a reviewed fallback, uploader continuity) costs one counted
  request per further page when cold.
- **Short-lived caches.** A persisted ETag entry lives seven days from its last use and a
  304 refreshes it, so a library checked at least weekly stays warm; a longer gap makes the
  next check cold again. The in-memory release selection is reused for five minutes, but the
  repository-metadata call is still made, so a repeat check inside that window costs one
  request per game.
- **Channels.** The `releases` URL does not depend on the channel, so checking a second
  channel of the same repository reuses the cached response.

Signed in, cost is therefore dominated by first checks, changed resources and cache loss.
Anonymous, every check counts in full, which is why the useful moment to offer GitHub
sign-in is before a check that would not fit, and only for the ports that sign-in actually
helps.

React retains the latest event for each active operation and its available
ancestor context, plus at most 32 other recent terminal events. Retained
identities reject stale sequence delivery and cannot return from terminal to
progress state. Finished ancestors leave the protected context when their last
active descendant finishes. The current progress surface prefers active work to
newer terminal notifications, so a completed child does not hide its ongoing
parent. Retention uses event timestamps with deterministic ties rather than
arrival order. This library-workspace-scoped cache is presentation only: a
workspace remount clears it, and the core activity ledger and recovery state
remain authoritative for completed, interrupted and failed operations. Evicting
an event never removes durable history or declares recovery successful.

### Local setup revision recovery

Core reviews an exact earlier profile revision against the current head and
materialized selection. A plan verifies the retained runtime and its policy,
stored package bytes and current code consent. It reports original availability
separately from the inputs needed to apply a retained runtime. An exact plan
digest binds the inputs and live effects for the port-locked apply.

Apply appends the earlier setup state as a successor and retains the current
save group. A selected setup uses its existing materialized-revision checkpoint
and restore-pending marker to finish deployment after interruption. Launch holds
before selecting an executable until the selected setup finishes materializing.
Runtime rollback still owns the active executable for Default. A customized
setup can recover an offered exact runtime without changing that pointer.

### Supported setup contract

One contract (Core `setup_capacity`) bounds what a setup may contain at every
stage: draft review, provider closure staging, recipe export, recipe
acquisition and import, revision persistence and reload, deployment and
recovery. A state one stage can create passes every later stage; no stage keeps
a smaller count of its own.

- A setup holds at most 4,096 distinct packages. A revision is validated
  (identity, dependency closure, provider requirement proofs, conflicts) and
  written in one transaction under the port lock; this bounds that operation's
  work. Drafts, recipes, provider plans and Thunderstore closures and direct
  requirements use the same number.
- A stored revision or profile record is parsed whole on every reload, so its
  serialized form is bounded to 16 MiB when it is written. A recipe document has
  twice that budget, because it also names each shared setting's exact package.
  Import review holds a recipe whose setup would not fit one stored revision.
- Staging is bounded per unit of work: each provider file has its own download
  and extraction budget and is staged one at a time, admitted against free space
  on the staging volume with a reserve. The extraction budget is measured after
  the download, while the archive still holds its bytes. A setup draft admits
  the package-store copy it will make before anything changes.
- A provider plan admits the closure before downloading: only provider projects
  the setup does not already hold count as new packages, so a setup at capacity
  can still update the mods it has. Revision validation stays the authority.
- Recipe acquisition stages missing packages in bounded steps. Each staged step
  is recorded beside its private staging, so reopening the recipe resumes. A
  provider plan is stored once by digest and packages reference it, in the
  records, the review and IPC; the review's provider plans have a 64 MiB
  working-set budget, refused by name. A review in use is refreshed against
  the daily pruning of abandoned staging; one with recorded steps is kept for
  30 days. Missing packages are staged dependants first, so a root's plan,
  which stages its whole closure, is reused for its requirements. Steps
  are rechecked by identity and size between steps; apply reads every byte and
  releases a step whose bytes no longer match, so the next review shows it as
  missing rather than ready.
- Thunderstore closures resolve completely and iteratively, with cycle and
  version-conflict detection. A requirement the listing does not offer is an
  explicit failure naming it.
- Every revision of every setup is kept and travels in library metadata.
  Export, import and recovery-bundle review admit that document against the
  library's memory-derived admission budget and refuse it early, naming its size,
  the budget and its basis, when it does not fit. This history is not pruned
  or streamed per revision yet; it is an open constraint (#1422).
- The automatic mod update check log records one result per installed provider
  file of every automatic setup, without a count cap. A log that cannot be read
  whole, or a pass whose results could not be stored, is reported as incomplete
  (`last_automatic_checks_incomplete`), never as "no checks".

### Runtime diagnostic writer

Desktop and CLI use `portcove-diagnostics` for structured JSONL records, approved
field filtering, bounded writing, session retention and independent health.
Each executable installs its own subscriber; Core emits instrumentation and owns
classification without installing a subscriber. The shared crate has no Tauri
dependency. Ordinary Desktop startup and its detached supervision/recovery
helpers start host diagnostics before preferences, the application runtime lease,
library opening or database initialization. CLI starts after pure argument parsing
and before handling its result or accessing preferences and the library.

Location selection uses the `diagnostics` sibling of an absolute
`PORTCOVE_PREFERENCES` location without constructing or reading the preference
store. An absent, invalid or unavailable configured location uses the safe OS
per-user configuration location when available; otherwise logging is unavailable.
After a root is selected, session capacity or writer failure does not switch it.
Library selection and replacement retain the same host root, session UUID and
monotonic clock. Earlier library-local logs are not migrated or searched.

One bootstrap thread performs all diagnostic directory preparation, bounded
session inventory, pruning and startup marker I/O. The caller waits at most 250 ms for
that preparation, then continues with unavailable logging. This is a caller
deadline, not cancellation of a blocked OS call: the bootstrap thread can
outlive the wait and retains any acquired lease until its work returns. Only
a timely result can start the writer; late preparation is discarded without
starting a writer or installing a subscriber. There is no automatic retry.
Logging initialization failure never changes an otherwise valid startup outcome.

The original safely validated host root is retained once selected, separately
from writer readiness. Explicit support export and its folder action read that
immutable selection in their existing blocking worker; they do not reread
preferences, select the current library's log directory or retry logging. A late
bootstrap may make this destination available without enabling a writer or
changing unavailable diagnostic health. Until root preparation succeeds, export
reports the location as unavailable. Core still validates the destination and
owns bounded collection, redaction and atomic archive publication.

Positive-sink qualification fixtures use the diagnostics crate's nondefault
`qualification-fixtures` feature and an exact child-only
`PORTCOVE_DIAGNOSTICS_QUALIFICATION_PREPARED=1` opt-in. They reuse actual location
resolution, session allocation and writers with filesystem preparation outside
the product bootstrap deadline. CLI's test dependency enables that feature for
its real subprocess fixtures; ordinary release dependencies do not. Feature-off
builds ignore the flag, and feature-enabled ordinary/unavailable cases clear it.
Prepared construction reports its actual mode and emits a fixed
boolean `qualification_prepared` startup observation; arbitrary text remains
refused by the shared projection policy. These receipts prove owned sink,
record and lease behavior, not production bootstrap availability or latency.
The separate blocked-bootstrap and ordinary unavailable cases retain the 250 ms
contract, no-late-writer behavior and finite subprocess cleanup.

File filtering defaults to application INFO and dependency WARN. Exactly
`PORTCOVE_DIAGNOSTICS_DEBUG=1`, or CLI `-vv`, enables application DEBUG for that
process without saving a preference. Later sessions use defaults unless opted in
again. CLI's separate stderr layer preserves WARN by default, INFO with `-v`,
and DEBUG with `-vv`; new host-stage observations are excluded from that layer.
Machine JSON/JSONL stdout, raw child stdout/stderr and exit codes retain their
existing contracts. Fixed, private-safe early Desktop stderr summaries remain
available when file logging cannot start.

A dedicated best-effort writer owns file opening, writing, synchronization and
rotation. Producers never perform file I/O or wait for queue capacity. At most
eight producers format concurrently; contended admission or a full 256-record
queue drops the new event. Records are
capped at 32 KiB, for at most 8 MiB of queued payload plus one worker record and
bounded formatting scratch. Limits apply to logger-owned buffers, not the
caller's already-created values or total process memory.

Each event admits at most 16 fields, 64 bytes per field name, 1 KiB per string
value, 4 KiB of aggregate values and a 256-byte target. Oversized values are
omitted whole before scanning or copying, preventing partial credential markers
at clipping boundaries. Redaction runs before enqueue; its expansion and final
JSON escaping are bounded too. Encoded oversize records are dropped whole, so
UTF-8 and JSON are never cut into invalid prefixes. Arbitrary Debug, Display and
error implementations, including tracing's formatted-message arguments, are not
called. Their fields contain a fixed omission marker and increment independent
counters. A closed Core field policy preserves approved numbers and booleans as
JSON scalars, redacts bounded human messages and omits unknown field names and
nested caller values. Logs are redacted, not anonymous; human diagnostic text
can still describe local context.

Envelope schema 1 adds a host-session UUID, process ID, Desktop or CLI surface,
package build, wall-clock observation time and monotonic elapsed milliseconds. Approved
fields carry existing operation/activity/parent IDs, request identity, exact
port/release/install identifiers, selected phases, typed error code and mutation
state, and observed outcomes. Identifiers use a bounded 128-byte ASCII vocabulary;
unrecognized values are omitted, never normalized into a different claimed
identity. The support-bundle projector uses the same scalar policy and budgets.
Unversioned historical records retain their existing projection; unknown envelope
versions are reported as uninterpreted without exporting their payload.

The layer retains at most 256 live span contexts, each with at most eight
approved scalar fields and 512 bytes of values, and projects at most the nearest
four ancestors in parent-to-child order. It does not format span names or
arbitrary objects. Span updates use a nonblocking inner lock. A dropped update
invalidates that context for the span's remaining lifetime, so old identities
cannot later appear current. Missing, contended, malformed or omitted context
clears `context_complete`; that flag describes the diagnostic projection, not
the operation, durable activity or output stream.

Core owns the selected lifecycle observations. Existing operation events provide
start, zero-count phase entry and completion; selected resolved-release,
preparation extraction/setup and accepted/running/finished launch observations
add known context without a second operation registry. The activity completion
boundary reports ordinary typed failures once and separately states whether its
durable activity write succeeded. Launch uses the actual child outcome, including
an unsuccessful child exit returned by successful supervision. Uncertain child
or final persistence evidence remains an unknown observation with the existing
session/activity recovery state retained. A forced terminal setup capture logs
only its existing activity ID, phase, observed byte counts, truncation,
`stream_complete` and actual `capture_recorded` result. Periodic capture writes
and raw output are not copied into runtime records. Completion logs and absent
logs never determine whether a mutation succeeded.

The existing `report_frontend_error` command accepts only versioned closed
metadata: a positive renderer report ID, error-kind enum, bounded message/stack
byte counts and a truncation flag. React inspects at most 1,024 message bytes and
4,096 component-stack bytes; it sends neither text, paths, URLs nor arbitrary
objects. The host refuses unknown fields/versions and out-of-range values,
admits at most four distinct reports per monotonic 60-second process window,
and refuses recursion or lock contention without logging a reporting error.
Renderer IDs supply no Core operation or mutation authority. The render boundary
reports once and absorbs synchronous/rejected reporting failures while keeping
the original recovery display and reload action available.

The root has eight fixed session slots, `session-00` through `session-07`.
Each slot has an independent nonblocking OS lease and retains the existing
`portcove-desktop.jsonl` basename plus five exact rotations; the envelope records
the actual surface. Six files of at most 4 MiB give a 24 MiB budget per session
and a 192 MiB bound on managed runtime payload across the eight slots. Concurrent
Desktop and CLI processes use distinct leased slots. When every slot is active
or unavailable, startup continues with unavailable logging.

The bounded startup retention pass expires inactive sessions whose recorded
start is older than seven days and prunes oldest inactive sessions toward a
64 MiB observed-byte target.
It uses an empty slot first, then reuses the oldest eligible inactive slot.
Only an exclusive OS lease proves a slot is available; PIDs never establish
liveness. Active or inaccessible slots, unknown files, and unmarked namespaces
containing log files are preserved. Safe ancestors, regular single-link files
and held identities are checked before owned reads, writes and cleanup. Lease
files are never removed. A running writer also checks seven-day file expiry at
startup and at most once per minute during subsequent writes, so idle files can
remain until a later retention check. The byte targets describe conforming
managed payload, not unconditional cleanup of unsafe, foreign or inaccessible
bytes; failures remain visible rather than authorizing broader deletion.

A bounded session marker identifies the writer and records a completed close
only after successful final drain and synchronization. A valid inactive marker
without that completion can produce an observation about the previous session
with an unknown cause. Missing or malformed metadata does not establish a crash,
and neither marker state nor a missing log establishes an operation outcome or
authorizes recovery. The writer worker holds its lease through shutdown,
including after the caller's flush deadline, until actual worker completion.

The read-only `get_runtime_diagnostic_health` desktop command (frontend adapter
`desktopApi.runtimeDiagnosticHealth`) returns fixed text built from independent
atomic counters and closed states. It works without a healthy library and does
not read the log or report through tracing. It names admission/drop reasons,
truncated and opaque fields, open/write/rotation/retention/lease errors,
permission/disk-full failures, queue occupancy and flush state. It also reports
the startup session inventory and pruning snapshot, observed inactive bytes,
location fallback and bootstrap timeout separately from live writer counters.
These are sampled observations, not an atomic activity ledger.

The worker synchronizes during idle intervals and at normal shutdown. CLI and
ordinary Desktop helper exits use the bounded guard flush. Tauri's actual
`RunEvent::Exit` callback closes admission and waits at most two seconds;
the preventable `ExitRequested` event does not stop logging. A stalled OS call
cannot be cancelled, so expiry detaches the worker and retains a timed-out
status instead of waiting on a join. Abrupt process/machine exit can lose queued
or unsynchronized records. This changes runtime-log durability only: Core
activity capture, persistent operation outcomes and recovery remain unchanged.

The owned fixture and measurement method is described
in [runtime diagnostic qualification](reference/runtime-diagnostic-qualification.md).

### Support-bundle export classification

Core's `SupportBundleData` owns the privacy projection for user-requested support
ZIPs. Its value is private and cannot be constructed from arbitrary JSON by an
adapter. Core's archive writer serializes only classified startup, doctor,
activity-capture, activity and runtime-log projections plus a closed manifest.
The manifest and the independent startup, doctor and activity documents use
schema version 1. The earlier combined summary projection remains schema 2;
the archive now uses independent documents so one unavailable section cannot
discard the others. These export versions do not change the CLI/domain schema
or persisted records.

Settings and bootstrap recovery expose the same explicit export action. The
host's ordinary guarded blocking worker can export startup/runtime evidence
without constructing a healthy library service. The returned path and manifest
show partial and omitted sections without changing the original startup or
operation failure. Nothing is uploaded automatically, and an exported archive
is not evidence that recovery succeeded.

The schema-1 manifest records product version, OS/architecture, an unknown source
revision when the build supplies none, bounded-recent-diagnostics scope,
library availability, limits, fixed section provenance, exported member names,
status, closed omission reasons and known byte/record counts. Unknown counts
are null. Startup includes only library availability, closed failure code and
mutation state; its arbitrary error text is omitted. The bounded doctor reads
existing platform and volume-size facts. Catalog/install/source counts,
repair inventories and live host-tool probes remain null and explicitly partial:
those reads can enumerate large inventories or hash executable files. They are
not inferred from successful log collection.

Collection admits at most 100 recent activities (128 KiB per SQLite row), 32
capture records (8 MiB per admitted payload group, 16 MiB aggregate raw capture
bytes), and 54 fixed runtime-file candidates: six names in each of the eight
session slots followed by six legacy names at the host root. Runtime reads admit
at most 4 MiB per file, 24 MiB of aggregate raw input and 64 KiB per record.
Structured sections are capped at 8 MiB and all exported payloads at
16 MiB, plus a separately capped 64 KiB manifest and fixed ZIP metadata. Reads,
redaction and serialization are bounded before publication; log records stream
through a bounded buffer. A 30-second cooperative deadline is checked between
sections and log records. It is not a hard timeout for a blocked OS or SQLite
call. Support-only SQLite connections are read-only, use a 250 ms busy timeout,
and enforce consuming read limits; normal readers and capture retention are
unchanged. Main database and existing fixed WAL/SHM/journal sidecars must be
single-link regular files with unchanged held identities. SQLite may still
create or update its own WAL/SHM locking bookkeeping; support reads perform no
logical domain writes. A failed capture attempt conservatively consumes its
entire admitted byte/record reservation, so a corrupt later row cannot reset
the aggregate budget. Capture completeness, observed bytes and stream truncation retain
their original meanings, distinct from export omissions.

Only the active runtime file and five exact rotation names in those fixed
locations are opened through the existing single-link, no-follow regular-file
reader. Session files carry `host_runtime_log` provenance; legacy root files
retain `desktop_runtime_log`. Session markers, lock files and arbitrary directory
entries are never collected. Rotation/read failures,
oversize or malformed records and incomplete trailing records retain available
sections and receive closed reasons; raw errors and filenames cannot become
manifest reasons. Member names never come from stored IDs or paths. A private
same-directory temporary file is finished, synced and closed before an atomic
no-replace rename publishes a unique final ZIP. Unix publication/cleanup uses
the held parent directory; Windows holds its ancestors without delete sharing.
Ordinary failure/unwind removes only that export's temporary file after verifying
its held identity. If identity or cleanup cannot be proven, the private file is
retained; existing user files are never overwritten.
An abrupt process or machine exit can leave a private `.portcove-support-*.tmp`
file. It is not a completed bundle and is never collected or promoted by later
exports; only the exact abandoned file may be removed after confirming the
owning process has exited. There is no directory-wide cleanup or new recovery
authority.

Every participating source DTO is matched exhaustively, including nested failure
presentations, recovery targets, cancellation states and capture streams. There
are no rest patterns that silently admit new fields. A source field or public
enum variant added to an exported class must receive an explicit decision before
the projection compiles. Whole classes intentionally excluded from export remain
excluded when their internal representation grows.

The classification table describes approved projections. The bounded collector
can omit approved classes, including the full doctor/repair/tool inventories,
and reports those unknowns in its manifest and independent documents.

| Data class                        | Export policy                                                                                                                                                                                                                                                                                                                                                                                        |
| --------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Doctor/storage summary            | Platform, counts and volume sizes are public facts. Library root and catalog provenance are omitted. Repair-plan generation time is omitted.                                                                                                                                                                                                                                                         |
| Host-tool status                  | ID, state, source, configuration-variable name and purpose are included; text is re-redacted. Display name, executable path and official URL are omitted.                                                                                                                                                                                                                                            |
| Repair items                      | Kind and operation/port identities are included; messages and proposed actions are re-redacted diagnostic text. Structured paths are omitted.                                                                                                                                                                                                                                                        |
| Activity records                  | Operation, target kind, status, times and cancellation facts are included. IDs and messages are re-redacted. Source/library target IDs are omitted because they can be filesystem locations; port IDs remain available.                                                                                                                                                                              |
| Failure reports and presentations | Closed codes, tones, mutation states, recovery actions and preparation-target identity are projected explicitly. Approved presentation/message/phase text is re-redacted. Arbitrary details and technical-context maps are omitted, including their keys; only omission counts remain.                                                                                                               |
| Activity captures                 | Phase/identity and actual completeness, observed-byte, truncation, timestamp and stream-limit facts remain intact. Captured text is re-redacted. Existing Core readers and independent capture retention remain authoritative.                                                                                                                                                                       |
| Runtime envelope                  | Timestamp, recognized level and re-redacted tracing-module target are projected. Unknown envelope members are omitted and counted.                                                                                                                                                                                                                                                                   |
| Runtime fields                    | Explicit scalar operation/activity/port identities, numeric measurements, booleans, closed auth labels/codes and re-redacted messages are included. Opaque Debug events/targets/errors, parent-option Debug strings, frontend stacks, spans, paths, URLs, environments and every unclassified field are omitted, including their names. Objects/arrays cannot enter through an approved scalar name. |
| Legacy runtime text               | Plain legacy lines are explicitly classified as re-redacted diagnostic text. Malformed JSON-shaped records and non-object JSON are represented by a fixed omission reason instead of being exported as raw text.                                                                                                                                                                                     |
| Archive inputs and names          | Only six canonical runtime names in each of eight fixed session slots and the six legacy root names are eligible. Session markers and locks are excluded. Summary and capture member names are fixed; stored activity IDs cannot form archive paths. Arbitrary prefix-matching files, source inventories/payloads, credential stores, cached responses and the database are excluded.                |

Classification prevents newly introduced structured data from inheriting export
permission from generic serialization. Existing credential-pattern redaction
still protects approved free text at export. That text can retain paths and
other personal context: a redacted bundle is not anonymous. Export and sharing
remain explicit user actions. Projection does not rewrite retained diagnostics,
declare an incomplete capture complete, or grant recovery authority.

Disk-heavy desktop commands run on Tauri's blocking worker pool. Entire mixed async/core operations such as planning, update checks, install, update, and reconciliation enter a worker before constructing the service, then drive their network future from that worker; source hashing, manifest verification, managed-tree copies or removal, adoption, backup review, rollback, activation, folder integration, and launch preparation never occupy the IPC event loop. Cancelling an IPC waiter does not asynchronously kill an in-flight blocking mutation: the worker finishes under the core lifecycle journal and lock, while the durable activity/result remains available after refresh. Their command names, structured errors, and core-service safety boundaries are unchanged.

### Immutable game-update acquisition

Core's `plan_game_update_acquisition` is an optimistic, read-only review for an
already verified managed installation. `authorize_game_update_acquisition` binds
one-use consent to that exact review, and `acquire_game_update` repeats it under
a separate per-port acquisition lock. This operation owns only private archive
bytes and its activity/journal. It does not extract, prepare sources, collect or
restore saves, publish output ownership, register an installation, or activate a
runtime. The supervised launch and all runtime/file mutations retain their
existing exclusive port lock; immutable acquisition can begin before or after a
verified current runtime launches, without interpreting a busy lock as permission.

Library schema 42 stores the typed acquisition payload in the existing
`lifecycle_operations` owner. Its public phases are `acquiring`, `verifying`,
`acquired`, and `attention_required`. At most one retained acquisition exists per
port, with 256 records and 8 GiB of reserved asset bytes per library and a 64 KiB
UTF-8 payload limit per record. Reservations include partial downloads and every
bundled runtime asset and are checked atomically with journal writes. Acquisition
requires independently expected nonzero sizes and SHA-256 identities. Existing
provider, definition, runtime-policy and source requirements still apply. Shared
preference artifact trust is checked during transfer; permission to write that
scope is reviewed afresh only by the later exclusive preparation/apply operation.

A failure during `acquiring` that Core classifies as temporary (an interrupted,
stalled or starved connection, a transport failure, a rate limit or a server
error) releases the exact private reservation in the same process instead of
entering `attention_required`: nothing was verified or published, and eligible
received bytes stay in the partial-download store, so a fresh review of the same
release continues from them without a discard. Cancellation, a lasting failure,
any later phase and every process interruption keep `attention_required` and its
explicit discard route.

Private archives live under `downloads/update-acquisition-v1/<activity-UUID>`.
The journal binds their exact owner, release, platform, definition and ordered
asset identities. Its bounded owner marker is published through an owned pending
file before any archive write; an interrupted exact marker prefix has an explicit
discard route, while foreign marker bytes remain held for review. File data and supported directory publication are synchronized
before completed state is recorded. As with existing filesystem operations,
Windows directory synchronization does not establish sudden-power-loss durability.
The curated byte cache remains optional and keeps its existing admission, size,
copy verification and cancellation rules; it is not the acquisition record or a
source of execution authority. Acquisition does not promote newly transferred
bytes into that cache before archive extraction validates them.

A fresh `GameUpdatePlan` can select the exact acquired identity, includes it and
its retained owner in the review digest, and still requires a new authorization.
Exclusive Apply rechecks current state and acquisition files, takes the archive's
activity-owner lease, and copies verified bytes into its own install staging.
The copy worker is joined before cancellation/cleanup or lease release. Existing
source validation, shared-preference acceptance, preparation, publication,
activation and recovery checks remain in force. The established `apply_game_update`
return contract remains an `InstallRecord`: `activate=false` prepares a staged
runtime, while an acquired archive alone never creates staged or active state.

Recovery checks the acquisition activity-owner lock instead of assuming that a
port lock excludes a live transfer. It preserves completed archives as actionable
work, not broken recovery, and marks interrupted transfer/verification as
attention-required without preparing or activating it. Exact-ID
`discard_game_update_acquisition` holds that same owner lease and validates all
private paths and members before removing only owned files. A live transfer or
Apply lease conflicts; foreign, linked or ambiguous contents are retained for
review. Cancellation retains bounded partial state for this explicit discard
route. Discarding the retained acquisition permits a new download review and
leaves installed runtimes and player data intact. Archive-owner rows remain visible in bounded Core status and workspace
inventories even after the managed install and catalog entry disappear. Such
orphan rows expose only existing metadata and held operations; they do not
synthesize a listing, operational definition, or launch permission. Exact-ID
discard remains available without a current catalog entry. These private byte
records do not broaden metadata export or portable installation authority. A live worker
retains its ordinary shared library lease; an actual whole-library move cannot
acquire exclusive access until every source handle is closed. Move preview and
execution also refuse any retained acquisition journal, including a completed
archive, and return its exact ID with the discard-then-review resume action.
Metadata export/import excludes downloads and acquisition journals. Removing a
managed runtime, or changing a source registration/channel through another
client, never deletes these private archives; later Apply must freshly validate
those changed facts and cannot resurrect a removed installation.

### Update review release notes

`GameUpdatePlan.release_notes` is informational. For GitHub and GitLab ports
the provider reads the release-list pages it already persisted in the
conditional HTTP cache while resolving the offered release; building the notes
sends no request and spends no API budget, so a review works offline with
whatever is cached. A later cached page is joined only when it was confirmed
within five minutes of the first page, so the list is one observation and never
has a silent gap. Entries run from the offered release (inclusive) to the
installed version (exclusive), newest first, under the release-selection rules:
drafts, upcoming releases, releases outside this platform's native stream and
unrelated rolling tags are skipped, a stable channel skips prereleases, and
repeated tags keep their first listing. A rolling channel lists only the offered
tag. At most 20 releases and 4,000 characters per release are kept. `coverage`
says whether the list is complete, shortened, missing the installed version,
limited to the offered release because the installed version is newer, or
limited to a rolling release's current notes. An already active release carries
no notes.

Notes, titles and versions are untrusted upstream text. Core removes complete
HTML comments, control characters and bidirectional or invisible formatting
characters (zero-width joiners stay), keeps at most one blank line in a row,
bounds every value and drops malformed timestamps; Desktop renders the text
escaped, with no Markdown, HTML or embedded links. The only links are the
project's release list page and each release's page, built by Core from the
provider origin and repository and kept only when they pass the reviewed-link
check that Desktop applies before opening any URL; if that check cannot complete,
the link is dropped and the review continues. A release page is offered only for
a plain tag (ASCII letters, digits, `-`, `_`, `.`, `+`) shown exactly as published,
only while the release list itself is openable, and only for the reviewed port's
own release repository. The reviewed-link check accepts exactly
`https://github.com/<repository>/releases/tag/<tag>` or
`https://gitlab.com/<repository>/-/releases/<tag>` for a cataloged port's own
release repository and such a tag; any other path, host, query, fragment or
encoded tag is refused. An uncached or unlisted offered release yields no entries;
with no entries and no openable link the review carries no value, as do direct
manifest and user-prepared ports. The notes are excluded from `plan_sha256`,
so edited upstream text never invalidates a reviewed update.

## Cooperative operation cancellation

Restart recovery retains a structured Core failure for an unrequested interrupted
worker, with unknown mutation state and an action to inspect the current result.
The first terminal outcome, message and failure report remain authoritative on
replay. Desktop offers read-only game review only for a resolved game target;
setup review takes priority when offered. Neither review retries an operation or
grants mutation authority, and unstructured legacy messages remain redacted.

Cancellation belongs to core and uses the existing durable activity UUID. SQLite migration 10 adds optional preparation/finishing state, a request bit, and a service-owner identity to activity history. Each controlled activity holds an OS lock for its lifetime; another process may request cancellation but cannot mistake a live worker for an orphan. Source discovery, update checks, install, update, and reconcile opt in. The CLI signal handler targets only its own service's running and queued work; Tauri forwards a specific activity UUID. Presentation never declares an operation cancelled merely because a request was accepted or an IPC waiter disappeared.

A conditional SQLite write serializes cancellation against the end of preparation. Requests accepted before that boundary stop at cooperative checkpoints. Network waits, download reads, source/download hashing, archive preflight, and archive entry writes check between bounded steps. The awaited blocking archive worker stops before cancellation cleanup can remove its private tree or report completion; conversion, setup, and managed builder workers still finish atomically before their next checkpoint and are never abandoned. Install closes cancellation before recording the recoverable `prepared` intent. Retained/staged activation closes it before collecting data or changing pointers. Launch uses the same activity UUID and closes cancellation as its final pre-spawn action; hashing checks incrementally, and conversion, setup, mutable-data synchronization, manifest refresh, and source revalidation each check before the child boundary. A CLI signal before that boundary requests durable cancellation; after it, the signal is forwarded to the child process group. Publication, restore, migration, and library transfers remain outside the cancellable region.

Accepted install cancellation removes only its identified private staging tree and intent; failed private cleanup is retained for review without permitting publication. Reviewed retained-work cleanup binds the exact inventory fingerprint into a same-volume operation quarantine and atomically isolates that tree before deletion. Startup retries only that accepted snapshot; files later created at the original staging path remain for a new review. Startup holds the activity and port locks before recovering interrupted preparation and preserves canonical user data. Prepared or published work follows the existing lifecycle recovery path. The activity ledger records a distinct `cancelled` terminal status before cancellation is returned, and schema-2 operation events distinguish it from success and failure. CLI API schema 6 exposes cancellation state, request results, and error/exit code `cancelled`/130. No second durable operation authority or crate boundary is introduced.

## GitHub trust and discovery

Portcove works anonymously, with a token supplied by the host process, or with a user credential held by the operating-system secure store. Environment credentials take precedence so launchers and managed deployments remain deterministic. Neither tokens nor device-flow access codes enter the library database, cache, structured output, logs, release downloads, or launched-game environments.

Device authorization uses a public GitHub App client ID and stores the resulting user token only after GitHub validates it. A personal token follows the same validation and storage path. Every token, device-flow, or logout start advances one provider-owned intent identity; a completion may touch secure storage only while that identity is still current, without holding the intent lock across a network wait. Starting newer authentication work invalidates older device sessions, while abandoned sessions are additionally limited to eight entries and fifteen minutes. The GUI and CLI expose authentication status and rate-limit metadata without exposing credential material.

A 401 response when checking an existing credential returns an unauthenticated status with its original credential source and device-login availability. The credential is not deleted or silently replaced. This keeps reconnect/logout available after a saved sign-in expires or is revoked; environment-managed credentials instead explain their external replacement boundary. Other network failures remain errors, and authenticated release requests that receive 401 provide an actionable sign-in message.

Authentication does not grant webhook access to arbitrary upstream repositories. A future optional Portcove update relay may combine webhooks from cooperative upstreams with one centralized conditional poller and publish signed advisory catalog events. Local polling remains authoritative and available without an account or relay; every event must still pass normal repository, channel, asset, and checksum validation before installation.

RetComM is not a Portcove release provider. Its title catalog is used only by a CI audit to confirm that PS1 entries still name the same direct per-game repositories. When RetComM still lists a former path, the audit logs instead of failing only if the port's reviewed `upstream_lineage` accepts a relocation from exactly that path with an unchanged repository identity; the audit grants no lineage authority. The RetComM launcher cannot satisfy a game release request and is explicitly rejected by catalog validation. `retcomm-toolchains` is a separate checksum-pinned build dependency used by the shared PS1 adapter.

Core-managed PS1 rebuilds pass fixed `--cmake-extra` arguments defining both
`CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER` as empty strings.
Each definition is joined to its option in one argument so the SDK parser does
not reinterpret `-D` as another option. This selects direct pinned compilers
instead of optional cache launchers without increasing process, memory, output
or time budgets. The selected kit must support that CLI/CMake pass-through;
unsupported kits remain held without a retry omitting the policy. Qualification
must observe the resulting configure/build commands and actual bounded outcome.
Removing a wrapper alone does not prove complete build fit or quiescence.

Backup deletion uses a private checked operation-family view in normal execution
and recovery. Named original/quarantine/backup identities replace its positional
recovery tuple; checked authorized-to-quarantined-to-deleted transitions retain
the released journal encodings. Unconfirmed preparation still refuses recovery,
and legacy cleanup-pending records still finish partially removed quarantines.
Unrelated family payloads, staging, original paths and activation flags are
rejected before mutation. The view confers no consent or filesystem authority:
existing one-use authorization, locks, exact backup-root/identity and symlink
checks remain required. Deletion already in progress need not retain an intact
backup manifest.

## Adapter boundary

The supervised launch path uses the concrete built-in adapter directly, without
allocating a boxed trait object or storing a registry in the service. The public
`Adapter` trait and `AdapterRegistry::get` return type remain compatible; callers
using that boundary retain the same built-in behavior.

Adapter `launch_spec` and `launch_spec_with_executable` observe current inputs and
assemble paths, environment and arguments without creating directories, copying
sources, writing markers/configuration, cleaning transient data or invoking setup.
Their result describes a proposed launch; it grants no mutation or spawn authority.
The existing supervised service calls explicit `prepare_launch_with_executable`
under its launch locks and cancellation coordinator. Preparation retains the
existing source/cache/marker/setup helpers, then uses that same read-only argument
planner on current facts. No stored plan or cached permission is executed later.
Core still synchronizes saves, checks source identity after preparation, commits
generated manifests and performs the conditional spawning transition. Service
preparation methods are named accordingly; they are not read-only inspections.

Libultraship's transient-source decision is a private read-only plan over the
current supervised launch snapshot: use the original source, materialize an
admitted archive, supply no source argument, or clean transient sources after a
generated archive exists. Planning does not create, extract or delete files.
Explicit preparation checks cancellation before materialization or cleanup and
uses the existing identity-checked staging and owned cleanup helpers. The plan
is consumed immediately under existing service ownership; it is not cached
permission. Source revalidation, save synchronization, executable verification
and process authority remain in the service. All adapter launch-spec branches are
observational; explicit preparation and the full service API still perform
authorized mutations.

### Retained cartridge runtime compatibility

Custom cartridge creation is retired. The small private
[legacy interpreter](../crates/portcove-core/src/cartridge_build.rs) preserves
serialized recipes, exact historical source/launch/persistence interpretations,
immutable original/receipt identity and environment restrictions needed by
existing development installs, backups and recovery. It cannot generate, compile,
download tools or create a new runtime. New creation refuses before network or
staging; public definition capability inventory omits retired creation versions.
Only retained installed snapshots use the private legacy decoding inventory.

CVLoD's exact old staging-junction cleanup remains in
[legacy cleanup](../crates/portcove-core/src/legacy_cartridge_cleanup.rs), with
existing journal ownership and proven quiescence. Shared PSX upstream CLI and
worker supervision remain active. The
[compatibility record](reference/upstream-first-compatibility.md) identifies actual
consumers, historical receipts and retirement conditions. Current definitions
select useful non-owning existing-installation routes or official packages;
they never reinterpret old managed installations.

### Setup configuration dispositions

The seven `AdapterKind` families retain catalog data and existing generic
adapters. Their current configuration disposition is **satisfactory checked
boundaries, compatible public inputs retained**; optional fields alone do not
justify a parallel typed workflow or catalog/schema rewrite.

| Family                                                                    | Checked current configuration and consumers                                                                                                                                                                                                                                                                                                                    | Evidence and retained condition                                                                                                                                                                                                                                                                                                                                                                       |
| ------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| N64 portable, staged-source portable, referenced-disc and generated-cache | `Catalog::from_json` validates source/materialization, executable, persistence and applicable runtime paths. `StandardAdapter::launch_spec_with_executable` observes current paths/environment/arguments; explicit `prepare_launch_with_executable` owns markers, descriptors, caches and source materialization under supervised service ownership.           | [#1368](https://github.com/boburning/portcove/pull/1368) separates planning for all seven families; `every_adapter_launch_plan_preserves_files_and_missing_outputs` and cancellation controls retain files and missing outputs. Existing nullable catalog fields remain compatible; a proposed mode needs its actual valid/invalid combination before another configuration abstraction is justified. |
| Libultraship portable                                                     | The private `LibultrashipSourcePlan` distinguishes original source, admitted archive materialization, no source argument and generated-archive cleanup. The observational plan is consumed immediately by explicit preparation; source identity and service supervision remain authoritative.                                                                  | The existing plan and source-conversion controls are retained. It is not cached consent, and a generated archive does not authorize arbitrary cleanup or source substitution. The same public request/definition shapes remain supported.                                                                                                                                                             |
| Upstream-managed setup                                                    | Catalog validation binds marker/hints/arguments to the admitted disc/materialization contract. For managed preparation, `plan_preparation` checks the active retained definition, reviewed outputs, host artifact and verified install/runtime/source; authorization and execution bind the current plan. Legacy launch setup remains in explicit preparation. | [#1428](https://github.com/boburning/portcove/pull/1428) retains separate service observation/preparation, and existing preparation refusal/cancellation/recovery fixtures retain its stronger admission. Missing outputs, unsupported target or changed admitted inputs remain failures rather than an inferred valid mode. No arbitrary upstream script execution is introduced.                    |
| Managed PS1 recomp                                                        | Private `psx::PreparationConfiguration::from_preparation` requires source paths matching the verified source, a safe single-component executable basename and, for runtime raw-set materialization, a safe relative directory with at least two verified discs. Public `PsxManagedPreparation` remains the compatible input envelope.                          | [#1503](https://github.com/boburning/portcove/pull/1503) implements the checked interpretation before adapter work. Existing invalid-disc/basename/runtime-path/single-disc controls, valid-input control and cancellation/quiescence control are retained; no second configuration authority is selected.                                                                                            |

CLI and Desktop preparation handlers enter the same Core plan/authorize/prepare
facade. Supervised launch enters explicit launch preparation and then the same
observational planner; preparation startup recovery enters its existing checked
family before common publication. Old serialized fields do not skip these
checks. The inspected boundaries select no additional functional repair or crate
split, and do not claim exhaustive arbitrary configuration, upstream-build,
gameplay or native termination qualification. New contradictory inputs require
an exact causal case and compatible normal/recovery consumer migration.

Adapters describe recurring families rather than individual games: libultraship portable releases, N64 recomp portable releases, staged-source portable releases, referenced-disc ports, generated-cache ports, upstream-managed setup, and managed PS1 recomp builds. Port-specific facts stay in `catalog.json`: repository, channels, platform availability, source profile, executable hints, launch behavior, persistent paths, and optional runtime subdirectory and source paths. Source profiles may use exact SHA-1, SHA-256, file-set CRC32, reviewed PS1 ISO-volume allowlists, or a tightly bounded upstream-validator handoff so Portcove can enforce the strongest identity form an upstream actually publishes while continuing to record SHA-256 in local state. A declared runtime subdirectory keeps working-directory, portable-marker, and stored-source behavior inside a stable nested release layout without port-specific code. Runtime source materialization is limited to reviewed generic operations: N64 byte-order normalization, bounded exact copy or ZIP-member extraction, GameCube or PS2 ISO conversion, single-disc PS1 CHD expansion to a multi-BIN/CUE directory, multi-disc PS1 CHD expansion to numbered raw data tracks, and read-only LIVE/PIRS STFS extraction into a new directory. STFS extraction verifies the header SHA-1 and the complete SHA-1 hash tree (top hash, level-2/level-1/level-0 tables and every data block read), honours the contiguous-file flag, refuses CON, two-table and SVOD packages, compares an optional catalog title/content-type binding before extraction, validates a bounded ASCII path table, rejects traversal, case collisions, cyclic or out-of-range block chains, caps depth/count/expanded bytes against available storage, and publishes only after declared inner-file SHA-256 checks pass. An STFS source profile may also identify a package by content (verified hash tree, header title ID and content type, and extracted member SHA-256) beside its exact whole-package identity; a package matching both is admitted by its exact identity. Hash-tree and newer descriptor checks are enforced for content identities and for ports with an STFS binding. For a package proven by its exact whole-package digest they run in an advisory mode: findings are reported as inspection advisories and extraction warnings, the recorded block chain is followed, and only the bounds that prevent unsafe reads and writes refuse. File replacements and directory swaps preserve the prior destination until the staged replacement is ready; schema-2 source sidecars bind reuse to the current storage SHA-256 and size instead of path metadata, forcing restaging even when changed bytes retain the same path, length, and timestamp.

For an observed cartridge ZIP, exact-copy preparation selects the admitted member
by its retained name and content identity, independently of the runtime filename.
It checks the original-container digest and size, streams the member into private
staging, and verifies its digest and size before replacing the destination. Cache
reuse also checks the destination bytes even when the catalog has no additional
runtime hash. Legacy registrations without structured member observations retain
their extension-based selection; a fresh source check is required to establish a
different member-extension/runtime-filename pairing. This copies bytes without
converting the original game format.

Cartridge ZIP inspection and this observed-member copy use a private anonymous
snapshot with a bounded ZIP32 metadata preflight before the ZIP parser allocates.
The limits are 1 GiB of container bytes (or a smaller profile limit), 4,096 entries,
16 MiB of encoded central-directory metadata, 64 extra records per entry and
16,384 extra records in total. Stored and Deflate members are supported; ZIP64,
multipart, encrypted, ambiguous-footer and offset-corrected containers are
rejected with an extracted-original recovery path. Constructor reads cannot fall
back outside the checked metadata region. Snapshot hashing charges actual
container bytes to discovery's shared budget, including failed metadata checks;
selected-member hashing remains separately bounded and charged. Preparation
requires the parser's entry count to match the raw records so duplicate names
cannot hide entries. Preparation validates the complete output namespace before
creating its staged member and preserves the previous destination on cancellation
or validation failure before publication. A later error may leave the newly
verified runtime copy in place without a new success sidecar.

Catalog entries may add fixed launch environment values and one dynamic user-data environment variable. Validation rejects session-critical, Portcove-owned, credential-shaped, duplicate, multiline, or empty values before a process is constructed. The dynamic value always resolves to the canonical per-port library user directory; fixed values express an upstream selector or disable an upstream updater that would otherwise compete with Portcove's verified lifecycle. Reviewed nonpersistent exact paths and bounded filename patterns created by managed portable runtimes remain catalog-owned integrity exclusions and cannot overlap persistent data.

The upstream-managed setup adapter runs only a checksum-verified executable selected by catalog hints, fixed reviewed arguments, and the normalized registered source. It requires a concrete safe-relative marker before producing a game launch specification. Its private setup metadata binds that marker to the staged source SHA-256 and size, so a changed registration reruns validation rather than reusing another disc's output. After setup and the final original-source identity check, the installer rebuilds the immutable manifest over the generated application data, publishes the new manifest bytes, and updates only that exact install record before the child starts. A database-commit failure restores the prior manifest bytes and fails closed. Catalog-declared `runtime_mutable_paths` and `runtime_mutable_file_patterns` identify narrowly reviewed, nonpersistent files that the upstream runtime creates inside this generated tree; they are excluded from immutable verification and backup ownership without becoming executable or source exceptions. The service writes its first-success marker only after all adapter preparation succeeds, so source rejection, partial extraction, or manifest-registration failure cannot be reported as a completed launch.

The managed PS1 adapter downloads a platform-specific, fixed-version toolchain asset, verifies its declared size and SHA-256, and extracts it through the same bounded archive policy into Portcove's private toolchain cache. Its schema-2 marker binds the pinned artifact to the current bytes of bundled Python, CMake, Ninja, and toolchain metadata; cache reuse fails after any critical-file change. It invokes only the reviewed `generate` and `rebuild` commands with toolchain downloads disabled; it does not execute arbitrary catalog scripts. Before adapter mutation or spawn, a private validated configuration binds the exact nonempty disc list to the verified source record and checks the executable basename and optional relative runtime directory. Runtime raw-set requests require a source directory with at least two verified discs, matching the existing materialization contract. Public preparation inputs remain compatible except for the required `PsxManagedPreparation.runtime_track_counts` field, which carries each disc's exact catalog track count for a runtime raw set and is empty otherwise; cancellation, source/BIOS storage identity, and quiescence checks remain authoritative. Installer acquisition and service toolchain provisioning retain their existing ordering. CHD extraction for identity checks is temporary. A title may declare a second exact BIOS source profile; it is validated and recorded independently, supplied only to the reviewed generator, and the staged raw dump is removed after backend generation. By default, the installed runtime mounts the verified original CHD path and Portcove rewrites that path from the registered source before each launch. Reviewed runtime-generated diagnostics may be cataloged as exact nonpersistent mutable paths or bounded nonpersistent filename patterns, but they cannot overlap an executable, source materialization, Portcove metadata, or persistent user data. A cataloged multi-disc title whose runtime cannot read CHD may instead request an immutable numbered raw set during installation. Portcove transactionally extracts all discs, verifies their aggregate normalized identity and size against the registered source record, retains deterministic cue descriptors (each disc's data track stays `disc-NN.bin`; any further track of a disc with one exact multi-track catalog count becomes `disc-NN-tTT.bin`, and each cue's TRACK count is re-checked against that count), writes relative cue paths into the manifest-covered base configuration, and includes every cue and raw track in the critical installation manifest set checked before launch. The original CHDs remain authoritative for repair and re-preparation; because the raw set is self-contained, launch does not require or recheck them. After immutable verification, launch preparation derives one exact core-owned runtime configuration with absolute cue paths for upstreams that cannot resolve relative paths and pins the runtime's memory-card directory to the catalog-owned persistent `saves` path; it never rewrites or regenerates the immutable raw set. Generated compiler intermediates and any unrequested expanded disc files are pruned before activation.

Managed PS1 preparation on Mac uses the pinned pack's interpreter for the selected architecture and Apple's active Command Line Tools or Xcode for Clang and the macOS SDK. Portcove checks the selected developer tools and SDK before running the builder. The Intel and Apple Silicon caches use separate coordinates alongside the legacy wrapper-based cache. Publication reuses a verified pack already published by another operation and preserves unverified content in an occupied Mac coordinate.

V1 deliberately avoids automating arbitrary build scripts or installers. A new adapter is warranted only when several active projects share a deterministic, reviewable workflow.

Initial managed PS1 CHD generation forwards the operation cancellation checkpoint
to the supervised host tool and consumes its positive process-tree quiescence
observer. Each helper's proof is combined with prior preparation quiescence;
later successful builders cannot clear earlier uncertainty. Private extracted
inputs remain retained on cancellation or failure. Multi-disc runtime extraction
retains its existing conservative uncertainty and is not qualified by this
initial-generation boundary.

The Windows tool supervisor retains the leader handle before resuming it and
collects handles for verified members of its exact containment job during execution.
Membership handle storage is bounded to 512 slots. Duplicate handles or failed
creation-time metadata do not establish additional admitted process lifetimes.
After requesting termination it
waits for every retained handle to signal exit, within one shared two-second bound,
and requires zero active processes plus a lifetime process count matching its
complete handle coverage. Only this proof permits its quiescence callback.
Truncated or failed membership queries, missed short-lived children, failed
termination or accounting, and expired waits leave quiescence unproven. A successful
leader exit with incomplete proof holds preparation before further mutation;
closing the job or zero active accounting alone is not exit evidence. Unix
process-group containment retains its conservative rule because descendants can
escape the group.

Unproven Windows closure retains bounded structured diagnostics: the first
membership, termination, retained-handle wait or accounting failure, its actual
Win32 error when available, retained member count, membership completeness,
deadline state, and available active/lifetime counts and wait result. Unavailable
observations stay absent. Cancellation cleanup refusal and the historical producer
qualification receipt preserve only these named proof fields. These diagnostics
never grant cleanup authority or extend the existing deadline; a missed child
lifetime remains a hold even after active accounting reaches zero.

## Child-process boundary

Supervised setup, managed-builder, conversion and fixed host-probe calls carry
a private `NativeToolLaunchSpec` with the native program, literal arguments,
complete filtered environment and optional working directory. Core constructs
the command from that input with ambient inheritance cleared. Tool environment
overlays cannot add credential-shaped names; Windows replacement and removal
compare names using case-insensitive ordinal equality. Raw argument syntax is
available only to the existing Windows junction unit-test fixtures.

Reviewed Windows upstream setup that receives a source argument runs with the
standard Windows heap. The debugger remains attached for process-tree tracking
and settlement throughout setup, including compiler teardown.

On Windows, supervised tools use a private controller whose single owning thread
creates the suspended root, assigns its non-breakaway kill-on-close Job and
resumes the exact creation-returned primary thread. It captures descendant
creation handles before continuing debug events, independently of caller
checkpoints. One PID-and-creation-time store combines those handles with bounded
Job observations for descendants that start their own debugger. Cleanup proof
uses valid returned PIDs from successful partial live snapshots as supplemental
observations; partial snapshots never establish complete lifetime coverage.
Malformed counts and counts above the applicable member bound remain failures.
Ordinary tools and decoders allow up to 512 members and 4,096 debug events.
Managed builders allow up to 2,048 members and 65,536 debug events. Windows
starts managed builders with the standard heap to avoid allocation contention
during compilation and linking while retaining the same debug-event tracking.
Cleanup requires positive retained-handle waits, zero active members and equality between
the Job's lifetime count and retained identities, within one two-second closure
deadline. Missing coverage, API failure or expiry preserves failure. Startup
readiness failures and controller panics project the available locked proof
without an additional wait. Unobserved active counts, root exits or retained-handle
closure stay absent; independently closed fixture handles cannot repair Core's
missing cleanup proof. Startup
exception classification is limited to the admitted native x64 system-module,
initial-thread and one-shot state; application exceptions are forwarded. Fixed
host-tool probes use this same controller and require cleanup proof before
publishing selection. Source and fixture checks do not establish native or
upstream acceptance; those remain separate qualification gates.

`portcove-core::ChildProcessPolicy` is the single construction path for every production child process. Callers select a typed class for games, upstream setup, host tools such as `chdman` and DolphinTool, managed builders, or operating-system integration. All classes begin from the same reviewed session allowlist rather than inheriting the complete Portcove environment. The allowlist preserves cross-platform process discovery, profile/home, temporary-directory, locale, desktop/display, audio/graphics, Steam/Proton, Wine, and dynamic-runtime variables needed by native ports. GitHub variables and other credential-shaped token, secret, password, API-key, cloud-key, SSH-agent, and askpass variables are removed centrally. Catalog/adapter overlays are checked by the same policy and cannot reintroduce a credential-shaped variable.

Inherited `SDL_DYNAMIC_API` is excluded case-insensitively: SDL can load its value
as a native implementation library before validating the entry point. Ordinary
SDL hints retain their existing inheritance. This closes that specific ambient
code-selection path; the process policy is not a filesystem or library sandbox.

Manual host-tool selection crosses that policy only through the core registry's fixed probe. Core rejects nonregular files, symlink paths, scripts, and executables that do not satisfy the host platform; fingerprints the candidate before spawn; rechecks it immediately before and after the probe; supplies only registry-owned arguments; and bounds executable size, combined output, and elapsed time. Timeout, cancellation, and excessive output terminate the probe process tree. A path and SHA-256 fingerprint are published atomically to host preferences only after the expected tool identity and required command markers appear, so failure preserves the previous valid selection and a later byte change becomes `misconfigured`. This fingerprint binds the saved choice to the probed bytes; it does not establish publisher authenticity or prove arbitrary software safe.

Core also owns the fixed host-tool registry and resolution order. Each definition fixes its stable ID, display name, supported platforms, official HTTPS reference, and bounded probe policy. Resolution is environment override, saved host preference, reviewed discovery, then missing. An invalid environment or saved path is reported as misconfigured and blocks lower-priority fallback. Tool paths share the versioned host-preference document outside the movable library; changing them does not modify a library or source tree.

Native game executables receive catalog-owned arguments plus literal caller arguments. Windows `.bat` and `.cmd` launchers are represented as `WindowsBatch`; caller arguments are rejected, and fixed catalog arguments pass a strict metacharacter check before the implicit `cmd.exe` boundary. Setup tools, validators, builders, conversion tools, and host integration require native executables. `scripts/check-child-process-policy.mts` supplements review with a literal `Command::new` spelling check outside reviewed policy/test files, including multiline whitespace. It does not resolve Rust aliases and may match comments or strings; a pass is not proof that every child uses the policy. The typed construction boundary and process behavior tests protect environment filtering, literal arguments and owned-child cleanup.

Supervised native games run in their own process group. The CLI intercepts Ctrl-C and, on Unix, termination. Before child creation it durably cancels its known request ID; if the core has already closed cancellation, the CLI forwards the pending signal after the exact child is recorded and continues waiting so core can complete exact-install save collection. A nonzero exit or signal is a failed launch outcome and never advances successful-launch history, but it does not skip collection. The desktop supervisor is detached from the UI process and uses null standard streams; closing the window therefore cannot become a save-lifecycle decision. Desktop completion observation queries only its exact request primary key and emits one refresh after the durable terminal outcome; it never polls the complete launch-session table per launch.

Game release-channel choices come from catalog/provider classification, not title
or release-name words. A single available channel is read-only in Desktop; multiple
channels use the existing accessible choice dialog. Core rejects unsupported
choices and persists settings under the per-port lock. Desktop binds channel
saving and release checks to the selected library generation, refreshes metadata
after a successful change, and distinguishes a saved choice from a failed release
refresh. Changing channel does not install or activate a version. Current channel
identity invalidates old install/update reviews and mismatched update snapshots.

Lifecycle startup and explicit orphan discovery use the core journal under the existing source-dependent or per-port locks. The initial journal inventory identifies candidate IDs; recovery reloads each record after acquiring its lock and uses its current phase and durable fields. A removed record is not recreated, and a record whose kind, port owner, or creation identity changed is left for a later correctly locked pass. Unchanged failed retries retain the original cause and latest bounded retry diagnostic without rewriting the journal. Core read-only service construction leaves cancellation and lifecycle recovery untouched. Desktop startup and library-generation initialization recover pending work; ordinary status/workspace reads do not. When the desktop change observer sees a library commit with no intervening write from this window, or receives a library-change event, a separate generation-bound discovery call retries newly orphaned CLI work before refreshing the view. A commit that coincides with this window's own operation lifecycle (start, pushed operation events, settled mutation refreshes) is refreshed without a discovery pass; because the observer cannot tell whether an external commit landed in the same interval, one deferred discovery runs on the first probe after this window's writes have been quiet for five seconds. Quiet focus and periodic full reconciliation remain read-only. Live-worker locks still exclude recovery. CLI observation commands open without advancing recovery, while mutating commands retain startup recovery.

Desktop install and adoption reviews are ephemeral, generation-bound presentation state. Port/channel changes invalidate install plans; adoption path, target, dialog closure and newer reviews invalidate copy previews. Late results and request errors cannot replace newer review intent, and an older adoption completion cannot close a reopened dialog. Core still revalidates the content-bound adoption plan before copying.

The `features/installation` unit owns those install-plan and adoption-review
hooks plus their shared generation-bound request primitive and focused tests.
Application composition imports that owner directly; `use-portcove.ts` no longer
owns or re-exports the hooks. The feature stores only ephemeral review intent:
core and the Tauri host still revalidate content-bound plans, authorize adoption
and own every durable install or copy mutation.

The `features/game-details` unit owns the adapter that binds the selected port,
library generation and current inputs to `DetailPanel` actions. Its focused tests
cover exact command arguments, refresh modes, cancellation results, close timing
and backup-list refreshes. The root hook module no longer owns or re-exports that
adapter. This is UI action composition only; core and Tauri remain authoritative
for every lifecycle mutation, review and authorization. The `features/backups`
read owner distinguishes an initial pending or failed read from a successfully
loaded empty inventory. A failed refresh retains the last loaded list with an
explicit stale notice; read-only retry cannot repeat a backup mutation or replace
its reported outcome. Port selection, newer requests and disposal invalidate
older readbacks. Core inventory recovery state and fresh backup-action review
remain authoritative for restore and delete eligibility.

The `features/port-updates` read owner keeps a whole installed-update check's
pending, completed, failed or cancelled outcome separate from individual port
results. Earlier completed results remain available during a later check or
batch failure, with explicit prior-check labels and current-read unavailability.
A batch failure does not invent individual port failures. Retry repeats only the
existing update check, never an install, download or update. Newer requests,
changed installation identity and disposal invalidate older readbacks; current
saved-check identity, release comparisons and fresh update reviews remain owned
by their existing core and presentation authorities.

The `features/app-shell` unit owns the remaining ephemeral application UI state:
primary view, library filter and query, selected detail, source inputs and the
adoption overlay inputs. Changing the primary view resets the library filter;
focused hook tests preserve that composition contract. App imports the feature
directly, and the former root `use-portcove.ts` compatibility module is removed
without a re-export. None of this shell state is persisted or authoritative for
domain behavior.

Source inspection uses the workspace's QueryClient for result, error, loading
state and in-flight sharing. Disabled query observers never start native work on
mount, focus, reconnect or invalidation. Explicit requests use zero stale time,
no retries and zero inactive retention; keys bind profile, hook lifetime and a
fresh registration/catalog/selection baseline identity. Retiring a baseline
removes its queries; abort checks reject frontend continuation after native IPC
completes, without claiming native cancellation. Verification retains its
separate operation and latest-request ownership.

The `features/source-health` read owner records each requested saved-file
inspection as idle, pending, current, failed or cancelled. Mounting, selection
and automatic workspace refresh leave content inspection idle; the user starts a
file check explicitly. Core status observes source metadata and reports
`NotChecked` for an existing original of the recorded size, rather than hashing
its contents. Missing, unreadable and size-changed originals remain visible.
Explicit inspection, verification and launch still verify original bytes. Settings presents a settled
inspection failure separately from verified file identity and offers an explicit
read-only retry for that profile. Healthy sibling inspections and existing source
verification outcomes retain their own meaning. Concurrent reads for one current
profile share the pending request; registration/catalog/selection/library changes
and disposal invalidate older responses and prior reports. Failed inspections provide no current report
and cannot grant registration, setup or mutation authority. Core remains the
owner of source matching, verification and typed diagnostic/recovery facts.

The `features/bootstrap` unit owns the initial bootstrap-status read, normalized
startup failure state and the choose, switch and reset library handoff. A
successful result publishes the returned generation so App remounts all
library-owned state. A private synchronous pending guard prevents overlapping
selection commands and disables the startup recovery selection controls while a
picker or handoff is pending. Cancelling the native picker releases that guard
without switching libraries. Disposed or superseded startup reads and obsolete
picker completions cannot publish state or dispatch another selection; accepted
host snapshots cannot regress the current generation. Already dispatched native
mutations are not cancelled by renderer disposal. Recovery presentation remains
application composition. Tauri
and core still own library opening, lease exclusion, persistence and generation
assignment.

Before the window exists, host-preference construction and application
runtime-lease failures have distinct fixed recovery summaries
and the original semantic error code on stderr. They return a failing process
status through the normal stack, without printing private error messages or
details. Preference document loading and library initialization failures still
use the existing bootstrap recovery window. Shared host diagnostics starts
before these stages and records their typed observations when available; the
fixed stderr summaries also work when logging is unavailable. This early
subprocess diagnostic does not provide a launcher-visible recovery dialog or
create a second log location.

The `features/source-intake` unit owns only the catalog-bound request used to
open the source-intake dialog. Unknown port or profile identities do not open a
request; known BIOS profiles retain their BIOS purpose, and native-drop paths are
passed through unchanged. The dialog still owns inspection and import behavior,
while core and Tauri remain authoritative for source validation and mutation.

## External frontend contract

The CLI is the integration boundary. Consumers should probe `capabilities`, including `product_version`, `failure_isolated_batches`, and `port_operation_locking`, use `--json` for request/response automation or `--jsonl` for progress streams, select an explicit library, and launch through `exec`. `catalog export` supplies the complete versioned port and source-profile document, `activity` supplies a bounded, newest-first durable ledger for frontends that need recent results without replaying progress streams, and `storage` reports the resolved root and containing-volume capacity. `plan` combines release resolution, retained/staged version discovery, registered requirements, and capacity into a typed preflight without changing installed state. `paths` exposes canonical persistent-data and managed-version roots so backup tools do not depend on private layout conventions; `backup create`, `list`, and confirmed `restore` provide a first-party snapshot lifecycle. Bulk check, reconcile, and update operations isolate every installed port; bulk source verification isolates every registered profile. Frontends must inspect each nested outcome rather than treating a completed batch as proof that every item succeeded. `catalog export`, `source verify --all`, `activity`, `storage`, `paths`, `backup list`, and `exec` are network-free; backup create/restore are also network-free but copy local data, `plan` may make a conditional release request, and launch inherits the child's standard streams and exit code.

The CLI's `schema export` is library-free and is also the transport authority for the desktop. The deterministic transport-contract gate compares the Rust schema with TypeScript DTO field names, catalog adapter values, common enums, and event variants before either adapter can ship. Desktop's existing Rust host transport declarations additionally own the exact `portcove://operation`, `portcove://library-changed`, `portcove://application-update-notice` and `portcove://play-request` event names and payload schemas. Tauri producers use one Rust adapter that compiler-checks an explicit payload type; repository tooling binds that type and event constant to the schema exporter, while React subscribes through one generated payload map and typed adapter. An independent compatibility fixture prevents a coherent shared-generator rename or payload substitution from silently changing the released contract. Events remain hints: durable activity, library and updater reads are authoritative after loss, reordering or restart. Filesystem paths are deliberately narrower than native Unix paths in V1: any path crossing durable serialization or a child-process string boundary must be Unicode, and an unrepresentable path is rejected as unsupported rather than lossily rewritten.

## Signed catalog authority

`portcove-core` owns Ed25519 verification, explicit public-key trust, bounded delivery, catalog admission, replay protection, effective selection, and provenance. SQLite migration 11 stores at most 16 public trust keys, the active and previous bounded envelopes, a monotonic highest accepted sequence, and selection revision. One read transaction captures trust and selection consistently. One write transaction publishes the reviewed candidate, advances replay protection, and completes its activity; an interrupted transaction cannot leave a successful catalog without its terminal result. CLI and Tauri only collect consent, translate commands/events, and call core; architecture metadata forbids an independent Ed25519 verifier in either adapter.

Each service command captures one validated catalog and its matching provenance. No startup network fetch occurs. Current trust, strict signature validation, expiry, and the normal catalog validator are checked on every load: active, then a valid previous snapshot, then the embedded baseline. `doctor` reports the provenance actually used by that command; catalog status reports the current selection. An explicit rollback does not lower the replay floor. Selecting the embedded catalog preserves cached updates, and selecting cached metadata revalidates it without admitting an external replay.

Delivery format 1 deliberately freezes the embedded V1 ID set, source profiles, executable/setup/source-materialization contracts, and persistent-data ownership. It permits presentation, release resolution, platform/channel/support metadata, and upstream status updates. Adding/changing a lifecycle contract requires a Portcove application update. This keeps import planning/recovery's embedded safety-contract checks equivalent to the active catalog's contract and prevents expiry or metadata rollback from changing save ownership. A managed library move copies this public trust/replay configuration with SQLite; metadata-only export/import excludes it, so a destination explicitly configures its own trust. No private key or account credential is stored in the catalog database. Publisher infrastructure and custody remain external choices; optional relay events and desktop self-updates are separate contracts.

## Immutable bundled runtimes

`portcove-core::runtime` validates a catalog-declared, checksum-pinned runtime archive for every supported platform. `Installer` owns preparation and publication: the game archive and runtime use the same bounded download, hash, checked extraction, private staging, cancellation, manifest, and journal path. A runtime occupies one otherwise vacant directory in the game working directory; its target and executable cannot overlap source preparation or persistent data. No new crate, durable store, adapter domain authority, or executable downloader is introduced. The existing build-time PS1 toolchain cache retains its separate lifetime; game runtimes belong to each immutable version because they must roll back with it.

SQLite migration 12 adds one optional runtime identity to install rows and invalidates derived update snapshots. The identity records verified-download or explicitly adopted-tree origin, artifact digest/size/name, archive root, mount directory, and runtime executable. Managed storage keys bind both game and runtime identities, while runtime-free installations retain their existing keys. Active, staged, retained, and update decisions compare both identities. Schema-5 manifests bind the runtime identity and actual relative root together with the target platform and executable intent; schema-2 through schema-4 manifests remain readable under the contracts each version originally recorded. Every manifest-tracked immutable game and runtime file is critical, including Java archives and extensionless module data; launch rejects altered, missing, or additional runtime files. A legacy install without the required runtime is blocked before child creation, and the desktop routes setup to a reviewed update.

Adoption requires the complete runtime in the reviewed copied tree and records its own manifest-derived tree digest, never a vendor archive claim. Metadata format 1 carries this additive optional identity and preserves it through move/import; the manifest schema prevents older clients from silently accepting runtime-bearing installs. Import validates the current mount/executable and immutable-file policy but permits an older pinned runtime artifact so restoring or rolling back cannot silently upgrade executable bytes. Existing legacy mutable runtime copies remain in their original retained install or user directory; the new catalog contract never restores them over the verified runtime. API schema 8 exposes the combined download plan and runtime identity; event schema remains 2.

Install qualifications identify exact core-generated source/portable metadata paths as mutable integrity metadata. These paths are derived from the existing adapter naming contract, remain separate from persistent user data, and cannot overlap a bundled runtime. Managed verification and transfer also recognize those exact paths in older manifests without rewriting the manifest or exempting any tracked immutable bytes. There is no wildcard exclusion for source-marker-like filenames.

Post-exit collection compares canonical install and versions-directory paths after refusing symlink ancestors. This preserves the managed-directory boundary across relative library paths and Windows extended paths introduced by a verified move. Persistent files are reused only when both size and complete SHA-256 match; equal timestamps never establish equal content.

Persistent-data synchronization skips a redundant file copy only when lengths and complete SHA-256 content match. Timestamps alone never authorize reuse, and a same-size changed save still replaces its collected copy. Existing ancestor checks, port locking, and deletion propagation remain in force.

The official Shipwright 9.3.1 portable Windows x64 artifact
(`SoH-Dewey-Bravo-Win64.zip`, SHA-256
`429292a0bfbdfcda283b33c1538ecdc49163b9ed53e8702cac80b2489d9fe26c`,
72,980,600 bytes) ignores `SHIP_HOME` and writes `Save` beneath its working
directory. Core's installation persistence contract interprets only that exact
version/artifact route as synchronized persistence; other Libultraship versions,
ports and platforms keep their existing behavior. An explicit dynamic user-data
environment remains authoritative. A runtime-only `Save` interpretation uses the
existing checked additive-mutability rules. Frozen current/retained catalog
contracts and manifests remain unchanged, including during checked import.
`installed_mutability` owns this checked interpretation for both service actions
and transfer destination verification. Its exhaustive operational projection excludes
display name, summary, project URL, presentation, legacy support tier, qualification observations and
upstream maintenance status, plus the two
path lists whose additive changes are proved separately. Release locations,
executable selection, source/preparation settings, platform/channel policy
and all other operational inputs must still match. The selected interpretation is
built from the retained definition; descriptive edits never rewrite retained authority.
Public ordinary and exact-install collection acquire the port lock before selection
or mutation. Supervised launch and stale-session recovery use a private already-locked
exact-install helper under their existing session-wide ownership. Transfer supplies the retained definition
as both baselines, so current catalog changes cannot expand imported authority;
immutable overlap and unexpected files still refuse verification.
The same exact artifact has a persistent `SoHTimeSplitData.json` leaf for
player split lists/bests and a runtime-only `logs/Ship of Harkinian.log` leaf.
Their checked interpretation requires absent or single-link regular files,
refuses linked ancestors and filesystem errors, and checks the canonical
time-split destination as well as the working tree. A directory with either
filename cannot gain prefix mutability for its descendants. Diagnostic logs
are not collected into player backups. Rotated log names and interrupted
time-split temporary files are not inferred or granted by this interpretation;
their release-specific qualification remains separate.
Backup assessment reads the same contract without collecting data;
backup creation, launch preparation, activation, rollback and removal collect
launched working data before replacing or removing it. An existing non-directory
`Save` root on either side holds the operation without overwriting it. Ordinary
changed regular save bytes retain normal synchronization and safety-backup rules.
That exact exception continues to read historical manifests. New official
Shipwright stable Windows 9.x portable ZIP installations retain
`windows_shipwright_persistence` and use the same checked working-directory
mirrors for settings and saves. The retained declaration applies only to the
Windows route. Core validates the stable release and portable asset family
before acquisition, stages before activation, and refuses overlaps with
immutable archive members or incompatible data paths. The launch working
directory and `SHIP_HOME` agree for this route. Independent definitions require
Libultraship template capability version 3. Existing direct-storage installs
retain their creating contracts. A transition between different storage modes
holds the current installation for supported data migration.

The stable Windows rule reflects the upstream portable setup and same-folder
upgrade contract and the measured 9.3.0 and 9.3.1 working-directory behavior.
Core retains the exact archive identity for every install. Another major,
preview build or nonportable package requires separate data review. Mirroring
randomizer files preserves bytes. Upstream does not guarantee that older seeds
run on a newer build. [Windows setup](https://www.shipofharkinian.com/setup-guide/windows)
and [upstream upgrade guide](https://www.shipofharkinian.com/setup-guide/update).

ZIP readers bound metadata before constructing the parser: cartridge sources allow 1 GiB, 4,096 entries and 16 MiB of metadata; file-set ZIPs allow 2 GiB with the same entry and metadata limits; artifacts allow 8 GiB, 100,000 entries and 128 MiB of metadata; runtime archives allow 64 GiB, 4,096 entries and 16 MiB of metadata. A bounded immutable metadata window gates the pinned ZIP parser, including ZIP64 extension allocation. Selected source ZIPs use private temporary snapshots for payload and identity reads. Discovery can reject incomplete member inventories before creating a full snapshot. Direct file sets bound each selected member to 512 MiB and aggregate reads to 2 GiB. Preparation checkpoints reach every verification pass; cancellation retains worker ownership until reads and decoders stop.

ZIP readers decode raw entry names as UTF-8 when valid, otherwise CP437, including archives whose producer omitted the UTF-8 flag. Source inspection retains that decoded member name alongside independently verified content and outer-container identities; multiple matching members remain ambiguous. Installer extraction still rejects every non-ASCII path before writes.

The 7z reader bounds raw and decoded headers to 16 MiB each before buffering,
header nesting to two levels, declared counts and total coders to 100,000,
coder chains and streams per coder to four, UTF-16 names to 2,050 bytes each
and 16 MiB in total, and the estimated decoder chain to 128 MiB before
construction. Expanded output retains the 16 GiB and 200:1 limits, with
the existing 8 GiB per-entry/compressed limits. Supported codecs are Copy,
LZMA/LZMA2 and the compiled BCJ/Delta filters; encrypted and optional
codec packages are refused. These limits apply before the semantic entry
plan and extraction writes; an entry callback alone is not a parser bound.

ZIP entry names from Windows producers are normalized from DOS separators to forward slashes before the shared portable validator and collision inventory run. This is one platform-independent output namespace: mixed-separator aliases collide, and traversal, drive/UNC roots, reserved names, links, special files, and resource limits still fail before extraction writes. Catalog and TAR paths retain their forward-slash requirement.

### Checked backup restore interpretation

The released restore journal remains the storage compatibility envelope. The private
backup owner decodes it into `RestoreOperation`: unverified staging, ready publication,
published data, committed metadata or pending cleanup, exact operation-owned paths,
and an explicit `replaces_existing_data` value for the historical `activate` column.
Normal restore and interrupted recovery use this same interpreter and checked legal
phase transitions; the recovery path does not independently unwrap optional paths or
interpret generic flags. Decoding does not write files or journals and is not authority.
Catalog identity, port locks, one-use consent, original/source preservation and filesystem
revalidation remain required. Typed path snapshots cannot replace symlink/ownership
checks at mutation boundaries. SQLite, public schemas and journal encodings are unchanged.

### Checked lifecycle journal boundary

The released lifecycle row remains the storage codec. Family payload consistency
is checked on reads and writes; unknown or malformed records stay retained and
refuse consequential use. `operation::acquisition` owns immutable acquisition
payload decoding, identity/path validation, legal phase transitions and the
store's transactional capacity limits. The service owns downloading, resource
admission and recovery side effects through a checked acquisition value.
`operation::publication` checks the install/adopt/prepare publication envelope.
Normal writers use an owned journal with narrow preparation, publication, process
proof and cleanup methods; recovery uses a checked borrowed view. Both retain
phase-advance ownership below orchestration. Private cancellation
cleanup retains its separate interpreter. Existing checked restore, activation,
removal, backup deletion, source import and relocation representations retain
their family contracts. No database migration or new durable store is introduced.

### Read-only lifecycle diagnostics

`OperationStore::all` and `get` retain strict decoding and family validation.
Their complete trusted inventories remain required for consequential ownership,
recovery and mutation. A separate bounded diagnostic inventory reuses the same
row decoder and validators, retaining recognized row failures as static typed
observations. It has no mutation adapter. SQLite access/enumeration errors and
unexpected validation failures propagate; they never become empty inventory.

Doctor counts all durable same-port active installation pointers as metadata,
including retained installations absent from the current catalog, without hydrated acquisition
status reads, so malformed acquisition state cannot prevent its own diagnosis.
Repair reporting shows decoded pending work without recovering it. Invalid rows
produce review-only items with synthetic SQLite locators, no owned path and no
execution control. Their identity fields are bounded untrusted observations.
`journal_diagnostics` distinguishes completed enumeration with invalid rows from
failure to enumerate. Unknown ownership suppresses dependent orphan/backup
assessments and marks that coverage incomplete. Codec acceptance alone is never
proof that a family-specific recovery operation is safe. Diagnostic generation
preserves journal rows, timestamps and player/runtime files.

### Route-bound game-file query construction

Core constructs `GameFileQuerySnapshot` from a batch retained by its own worker
and explicit port, platform, channel and route selections. CLI `source query` and
Desktop `refresh_game_file_query` consume this same Core refresh. Adapters must never accept client-authored serialized
inspection reports: context fingerprints detect changes, not forged observations.
Construction reads registration and selected route metadata, checks them again,
and binds the library, catalog, registration set, route definition and instance.
The evaluator performs no filesystem reads, source hashes, release resolution,
planning, setup, persistent writes or executable execution.

Current managed-install and external-registration routes share Core's existing
route exclusions with action presentation. Managed and external launch use their
retained definitions and recorded platform; missing, oversized, changed or legacy
retained context stays unavailable and has no guessed definition digest. Query
manifest reads use the existing stable no-follow object reader, a 32 MiB bound and
immutable manifest verification. Explicit CLI queries accept at most 256 unique
known routes. Desktop browsing can cover its full admitted definition catalog for
one selection. Core reads routes in batches of at most 256 and shares one source
inspection, observation window and cancellation scope. Each request uses identifiers
of at most 128 bytes, a cooperative 30-second budget and a 4 MiB response. These
checks cannot interrupt an individual filesystem call.

A current, admitted exact identity establishes compatible files only when its
variant and complete representation satisfy an enforced source contract bound to
the selected release and artifact. Caller-selected observation age is explicit
and bounded to 1-1800 seconds; expired evidence needs checking. No connected
registration is a distinct missing-input reason. Missing storage without verified
volume availability, stale, changed, ambiguous, unreadable, incomplete or unreviewed
observations need checking. Explicit empty requirements establish no-files-required;
package registration's lack of game inputs says nothing about its separate launch
route. None of these query states grants action, support or release authority.

`refresh_game_file_query` composes inspection and projection in one explicit Core
worker. It derives only the profiles required by complete offered routes and
constructs its own private batch. Empty requirements select no source profiles
and perform no source hashing; the standalone public inspector still requires a
nonempty selection. Missing observations for required profiles remain unavailable.
The original elapsed budget covers route resolution, inspection, projection,
serialization and final acceptance, with the existing byte and response caps.
Inspection retains source handles and directory inventories through projection
and final source fences, then rechecks registration and selected route bindings
before admitting publication. Cancellation or context drift discards the private
result. Adapters must await the blocking worker before terminal settlement; this
Core composition alone does not prove Desktop transport or native cancellation.

The explicit transport request contains selections, limits and observation age,
never client-authored inspection batches. The Core tracked wrapper retains the
existing `verify_source` activity kind with a Library target, so old readers do
not encounter a new durable operation enum. It records and emits a terminal
outcome only after the complete refresh worker returns. Desktop awaits that
worker and rejects its snapshot if the selected library generation changed.
Renderer acceptance must additionally reject obsolete request generations and
events, expired evidence and changed query context; transport alone does not
establish an accepted browsing observation.

Desktop's selected-port detail control explicitly chooses one route, target
platform and channel. It reads the current library identity and requests one
bounded Core refresh; opening details, changing choices and returning to browsing
do not trigger inspection. It binds completion, cancellation controls and events
to a monotonic request-context epoch. Changes to the accepted catalog, sources,
statuses or library generation invalidate an observation even when the player
returns to an earlier selection. Expiry removes current usability without another
refresh; metadata-only history retains the accepted Core time, requested scope and
original sticky expiry. Retries clear current results immediately while retaining
this history through failure or actual cancellation. Context changes clear both.
The [browsing contract](../apps/desktop/src/features/browsing/README.md#game-file-observation-history)
owns presentation and navigation lifetimes. Positive states require their emitted identity, contract and
definition context. The control presents Core reasons without private paths or
an action shortcut; ordinary setup and launch reviews remain authoritative.
The composable catalog game-file group requests one explicit Core refresh for the
complete accepted catalog, capped at 256 unique ports with one request-wide
resource budget. It never chunks a partial selection into apparently complete
coverage. Opening the filter group, changing filters, searching, switching views
or returning from details does not refresh observations. Missing, duplicate,
foreign, expired or changed-context route results invalidate the whole browsing
observation. Selected library, catalog, sources, statuses, library generation,
route, target platform and channel all belong to that context.

Game-file choices compose with OR within their group and AND across other groups.
Distinct-port facet counts exclude the group's own choices. Unavailable context
has unknown counts; a zero count requires complete current coverage. Filter
intent persists per browsing library, while accepted observations do not survive
context invalidation or remount. Details consume the selected port's Core reason,
route, target platform, channel and complete-set identity from this same snapshot.
The independent selected-route check retains its explicitly displayed scope.

Both consumers synchronously enforce observation wall-clock bounds and the
original monotonic deadline. Once invalidated, an observation cannot become
current again after clock rollback; a fresh explicit check creates a new
observation. Timer and visibility notifications refer to their own observation
and cannot expire a replacement result. These browsing observations provide no
setup or launch shortcut and do not establish native UI, game or whole-issue
acceptance.

### Guided manual library recovery

Settings > Library & storage owns one Library recovery composition: prepare a
manual recovery copy, checked restore, and Move as distinct tasks. The guide links
to Activity’s Tasks and History sections and each installed entry’s existing Saves and storage page;
only that page’s current Core assessment grants save-backup eligibility. An empty
or idle Activity view cannot prove process quiescence. Export metadata after
applicable backups; then close games, Portcove and all other clients before copying.
No writes may intervene between the export and content copy; otherwise repeat
both from a matching state. The guide adds no copy API, durable workflow or bundle.

Current schema-3 export declares six content roots: `versions`, `user`,
`source-inbox`, `backups`, `toolchains`, and `artwork`. Copy existing roots with
names and structure intact into one content folder, retaining the metadata export.
External originals/BIOS, external installations/saves and credentials are excluded
and require separate preservation. Retained admission may require the originating
host's secure-storage key; ordinary copying does not mint another host's trust.
The UI reports metadata export only, never a verified backup or a manual checkbox
as verification. Existing content-bound import checks publication into a new/empty
destination; Move separately switches authority and retains its original tree.
The Desktop metadata export checks the starting library generation after the
save picker returns. A support report from Settings checks the generation of the
diagnostics snapshot it collects. Settings retains the last confirmed library information
export and support report while navigating in the same library generation.
Opening Settings again uses the saved receipt and does not rerun either export.
Profile/workspace presentation state cannot change these Core guarantees.

The manual-copy guide must also disclose host-local version credentials before
copy instructions. The [managed RaceWave46 recovery contract](reference/managed-racewave46.md#manual-transfer-recovery)
owns exact refusal handling: sign out and close the affected version; temporary
credential leaves may remain. Privately preserve a specifically refused leaf on
this host outside all Portcove trees before manual removal from its listed transfer
tree, then obtain fresh review/export/copy. Never upload it or silently filter it
into an alleged verified backup. Checked whole-library transfer refuses reserved
credential leaves rather than granting portable sign-in authority.

### Contextual Add games workspace

Library and its legitimate empty state open one in-flow Add games workspace. Its
file route explicitly selects a game/port before the existing profile-scoped
inspection: the current inspector is not a catalog-wide file recognizer. Saved
folder scanning remains the bounded multi-game recognition route, preserving its
512-port ephemeral setup-review selection and current route checks. Find
games, installation copy and supported external routes remain available.
The visible stages connect choosing inputs, recognition/port choice, current
route checks, consequence review, preparation and completion/Play. The existing
details, source-import, installation and preparation contracts own each review;
labels do not turn unknown compatibility or saved-data facts into guarantees.

The workspace remains mounted, hidden when inactive, within the generation-keyed
library workspace. Its drafts, scan observation and return origin survive normal
navigation/details/back; library replacement invalidates outgoing continuations.
Navigation does not cancel a Core worker. Existing cancellation settlement and
valid recovery plans remain authoritative; there is no scheduler or durable queue.
Add games and Settings reuse saved-folder composition with unique instance IDs,
scoped focus queries and return origins. Hidden siblings cannot supply focus or
another instance's heading. Scroll capture/restoration uses the shell's current
scroll-owner helpers, including document flow at enlarged effective widths.

### Progress semantics and activity ownership observations

Core progress producers supply optional `phase_id` and `unit` (`bytes`, `items`,
`ports`, `indeterminate`) on the existing schema-3 best-effort event. These
additive fields preserve older event readers; absent units remain generic
counts. Display wording cannot determine units or terminal success. The CLI
and Desktop consume the producer's semantics.

Activity feeds and workspace snapshots attach an optional `liveness` observation.
For cancellable work, Core probes the existing exact-activity OS lock without
creating or rewriting it: held means `active`, available means `interrupted`.
Uncovered producers, missing locks and failed probes remain `unknown`. This
snapshot is best effort; durable terminal results always win. Desktop uses age
only for the existing uncertain interruption fallback when ownership is unknown.
No heartbeat, new durable operation registry or abandonment deadline is added.

Core readiness also supplies a read-only `setup_contract` projection from the
same effective retained catalog used for launch/source checks. React consumes it
for requirements, guidance and saved-data explanations; current catalog metadata
cannot reinterpret an older installation's paths or setup. Missing older fields
remain unavailable. Existing per-operation assessments and exact artifact records
continue to supply actions and selected-release identity.
